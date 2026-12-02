//! The 1-D stock optimizer: duct accessories cut from stick stock (angle, tie rod, vane
//! rail, flange and Slip & Drive cleats).
//!
//! The kind's stock settings (`accessories.kinds.<kind>`): `stock_lengths` (the sticks
//! the shop buys), `kerf` (lost per cut), `add` (added to every cut), `end_trim` (squared
//! off each new stick), `min_drop` (a drop at least this long is a remnant, shorter is
//! scrap), `overlap` (a cut longer than the longest stick is spliced from equal pieces
//! overlapping this much). The cuts are packed best-fit decreasing on the longest stick;
//! when that takes more sticks than the lower bound, a bounded exact search looks for
//! fewer; each stick is then cut from the shortest listed length that holds its cuts.
//! Kerf is charged after every cut but one that ends at the stick's end. No shop number
//! lives here.

use crate::job::fmt_g;
use crate::nest::py_round;
use serde_json::{Map, Value, json};

const EPS: f64 = 1e-9;

fn f(v: Option<&Value>) -> f64 {
    v.and_then(crate::specs::py_float).filter(|x| x.is_finite()).unwrap_or(0.0)
}

/// A kind's stock settings, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Longest first, each once.
    pub stock_lengths: Vec<f64>,
    pub kerf: f64,
    pub add: f64,
    pub end_trim: f64,
    pub min_drop: f64,
    pub overlap: f64,
}

impl Settings {
    pub fn to_value(&self) -> Value {
        json!({"stock_lengths": self.stock_lengths, "kerf": self.kerf, "add": self.add, "end_trim": self.end_trim,
               "min_drop": self.min_drop, "overlap": self.overlap})
    }
}

/// The settings of a kind's stock block, or the sentence saying none is set.
pub fn settings(cfg: &Map<String, Value>) -> Result<Settings, String> {
    let mut lengths: Vec<f64> = cfg.get("stock_lengths").and_then(Value::as_array).map(|a| a.iter().map(|x| f(Some(x))).filter(|l| *l > 0.0).collect()).unwrap_or_default();
    if lengths.is_empty() {
        return Err("no stock length is set - add the stick length in Shop Standards > Accessory stock".into());
    }
    lengths.sort_by(|a, b| b.total_cmp(a));
    lengths.dedup();
    Ok(Settings {
        stock_lengths: lengths,
        kerf: f(cfg.get("kerf")).max(0.0),
        add: f(cfg.get("add")),
        end_trim: f(cfg.get("end_trim")).max(0.0),
        min_drop: f(cfg.get("min_drop")).max(0.0),
        overlap: f(cfg.get("overlap")).max(0.0),
    })
}

/// One cut: length, label, input order.
type Cut = (f64, String, usize);

fn splice(length: f64, label: &str, cap: f64, overlap: f64) -> Result<Vec<(f64, String)>, String> {
    if length <= cap + EPS {
        return Ok(vec![(length, label.to_string())]);
    }
    if cap <= overlap + 1.0 {
        return Err(format!("{label}: {length:.3}\" cannot be spliced from {cap:.3}\" of usable stick with a {overlap:.3}\" overlap"));
    }
    let n = ((length - overlap) / (cap - overlap) - 1e-9).ceil() as usize;
    let piece = (length + (n - 1) as f64 * overlap) / n as f64;
    Ok((1..=n).map(|k| (piece, format!("{label} (SPLICE {k}/{n})"))).collect())
}

fn need(used: f64, length: f64, kerf: f64, cap: f64) -> Option<f64> {
    if used + length > cap + EPS {
        return None;
    }
    Some(cap.min(used + length + kerf))
}

fn order(cuts: &[Cut]) -> Vec<Cut> {
    let mut o = cuts.to_vec();
    o.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
    o
}

type Bin = (f64, Vec<Cut>);

fn bfd(cuts: &[Cut], cap: f64, kerf: f64) -> Vec<Bin> {
    let mut bins: Vec<Bin> = Vec::new();
    for c in order(cuts) {
        let mut best: Option<(usize, f64)> = None;
        for (i, b) in bins.iter().enumerate() {
            let Some(u) = need(b.0, c.0, kerf, cap) else { continue };
            let rem = cap - u;
            if best.is_none_or(|(_, r)| rem < r - EPS) {
                best = Some((i, rem));
            }
        }
        match best {
            None => bins.push((need(0.0, c.0, kerf, cap).unwrap_or(cap), vec![c])),
            Some((i, _)) => {
                bins[i].0 = need(bins[i].0, c.0, kerf, cap).unwrap_or(cap);
                bins[i].1.push(c);
            }
        }
    }
    bins
}

fn exact(cuts: &[Cut], cap: f64, kerf: f64, k: usize, node_limit: usize) -> Option<Vec<Bin>> {
    let order = order(cuts);
    let mut bins: Vec<Bin> = vec![(0.0, Vec::new()); k];
    let mut nodes = 0usize;
    fn go(i: usize, order: &[Cut], bins: &mut Vec<Bin>, nodes: &mut usize, cap: f64, kerf: f64, limit: usize) -> bool {
        if i == order.len() {
            return true;
        }
        *nodes += 1;
        if *nodes > limit {
            return false;
        }
        let c = &order[i];
        let mut tried: Vec<f64> = Vec::new();
        for bi in 0..bins.len() {
            let key = py_round(bins[bi].0, 6);
            if tried.contains(&key) {
                continue;
            }
            let Some(u) = need(bins[bi].0, c.0, kerf, cap) else { continue };
            tried.push(key);
            let old = bins[bi].0;
            bins[bi].0 = u;
            bins[bi].1.push(c.clone());
            if go(i + 1, order, bins, nodes, cap, kerf, limit) {
                return true;
            }
            bins[bi].1.pop();
            bins[bi].0 = old;
            if *nodes > limit {
                return false;
            }
        }
        false
    }
    go(0, &order, &mut bins, &mut nodes, cap, kerf, node_limit).then_some(bins)
}

fn fits_all(cs: &[Cut], cap: f64, kerf: f64) -> bool {
    let mut used = 0.0;
    let mut o = cs.to_vec();
    o.sort_by(|a, b| b.0.total_cmp(&a.0));
    for c in o {
        match need(used, c.0, kerf, cap) {
            Some(u) => used = u,
            None => return false,
        }
    }
    true
}

/// The cut plan of `cuts` [(length before `add`, label)] on the kind's stock:
/// `{sticks: [{stock, cuts: [{length, label}], used, drop, drop_kind}], sticks_n,
/// stock_total, cut_total, waste_pct, by_stock, method, settings, lower_bound}`.
pub fn optimize(cuts: &[(f64, String)], cfg: &Map<String, Value>, node_limit: usize) -> Result<Value, String> {
    let st = settings(cfg)?;
    let longest = st.stock_lengths[0];
    let cap = longest - st.end_trim;
    if cap <= 0.0 {
        return Err("the end trim is as long as the stick".into());
    }
    let mut expanded: Vec<Cut> = Vec::new();
    for (ln, lab) in cuts {
        let l = if ln.is_finite() { *ln } else { 0.0 } + st.add;
        if l <= 0.0 {
            continue;
        }
        for (piece, plab) in splice(l, lab, cap, st.overlap)? {
            let n = expanded.len();
            expanded.push((py_round(piece, 6), plab, n));
        }
    }
    if expanded.is_empty() {
        return Ok(json!({"sticks": [], "sticks_n": 0, "stock_total": 0.0, "cut_total": 0.0, "waste_pct": 0.0, "by_stock": {},
            "method": "none", "settings": st.to_value(), "lower_bound": 0}));
    }
    let mut bins = bfd(&expanded, cap, st.kerf);
    let mut method = "best-fit decreasing";
    let total_cut: f64 = expanded.iter().map(|c| c.0).sum();
    let lb = (total_cut / cap - 1e-9).ceil() as usize;
    if bins.len() > lb {
        for k in lb..bins.len() {
            if let Some(ex) = exact(&expanded, cap, st.kerf, k, node_limit) {
                bins = ex.into_iter().filter(|b| !b.1.is_empty()).collect();
                method = "exact (fewer sticks than best-fit)";
                break;
            }
        }
    }
    let mut sticks: Vec<(f64, f64, Value)> = Vec::new();
    for (used, cs) in bins {
        let need_len = used + st.end_trim;
        let stock = st.stock_lengths.iter().copied().filter(|s| s + EPS >= need_len && fits_all(&cs, s - st.end_trim, st.kerf)).fold(None::<f64>, |a, s| Some(a.map_or(s, |a| a.min(s)))).unwrap_or(longest);
        let cs = order(&cs);
        let drop = (stock - st.end_trim - cs.iter().map(|c| c.0).sum::<f64>() - st.kerf * cs.len().saturating_sub(1) as f64).max(0.0);
        let kind = if drop >= st.min_drop - EPS && drop > 0.0 {
            "remnant"
        } else if drop <= EPS {
            "none"
        } else {
            "scrap"
        };
        let pieces: Vec<Value> = cs.iter().map(|c| json!({"length": py_round(c.0, 4), "label": c.1})).collect();
        sticks.push((stock, drop, json!({"stock": stock, "cuts": pieces, "used": py_round(stock - drop, 4), "drop": py_round(drop, 4), "drop_kind": kind})));
    }
    sticks.sort_by(|a, b| b.0.total_cmp(&a.0).then(py_round(a.1, 4).total_cmp(&py_round(b.1, 4))));
    let total: f64 = sticks.iter().map(|s| s.0).sum();
    let mut by = Map::new();
    for s in &sticks {
        let k = fmt_g(s.0);
        let n = by.get(&k).and_then(Value::as_i64).unwrap_or(0) + 1;
        by.insert(k, json!(n));
    }
    let n = sticks.len();
    Ok(json!({"sticks": sticks.into_iter().map(|s| s.2).collect::<Vec<_>>(), "sticks_n": n,
        "stock_total": py_round(total, 3), "cut_total": py_round(total_cut, 3),
        "waste_pct": if total != 0.0 { py_round((total - total_cut) / total * 100.0, 1) } else { 0.0 },
        "by_stock": by, "method": method, "settings": st.to_value(), "lower_bound": lb}))
}
