//! The N-piece wrap: a round or flat-oval development the table cannot cut in one piece
//! is cut in N pieces round its girth, joined by the item's own longitudinal seam (each
//! piece allow_a on its low edge, allow_b on its high edge).
//!
//! The count is picked with the nest's own rule (`piece_fits_stock`): build it in one
//! piece; every blank class (`meta.girth_class`: BODY, GORE ...) whose pieces do not fit
//! gets the next count - 2, 3, 4 ... on a round, 2, 4, 6 ... on a flat oval
//! (`meta.girth_even`) - until everything fits. Refused by name only when no count can
//! fit: a piece the split cannot help, a length past the table in every direction, or
//! more than [`GIRTH_MAX`] pieces round one girth. An explicit `girth_pieces` is built as
//! asked and refused, naming the count that would fit, when it does not.

use crate::blank::{Blank, shop_inches};
use crate::job::{Item, JobError};
use crate::outline_check::is_finite;
use crate::pipeline::{ItemOutput, piece_fits_stock, py_str, stock_limit_text, stock_limits};
use crate::standards::{Standards, as_f64, truthy};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The most pieces round one girth (a software cap, not a shop number).
pub const GIRTH_MAX: usize = 12;

/// `n` seam positions evenly spaced round a girth `p`, the first at `theta`.
pub fn equal_positions(p: f64, n: usize, theta: f64) -> Vec<f64> {
    let pitch = p / n as f64;
    let mut v: Vec<f64> = (0..n).map(|k| (theta + k as f64 * pitch).rem_euclid(p)).collect();
    v.sort_by(f64::total_cmp);
    v
}

/// The net girth of each piece (seam k to seam k + 1, round the girth).
pub fn piece_widths(p: f64, seams: &[f64]) -> Vec<f64> {
    let n = seams.len();
    (0..n)
        .map(|k| {
            let w = (seams[(k + 1) % n] - seams[k]).rem_euclid(p);
            if w == 0.0 { p } else { w }
        })
        .collect()
}

/// A piece's mark on its name and label: PC 1/2.
pub fn girth_mark(k: usize, n: usize) -> String {
    format!("PC {k}/{n}")
}

pub fn split_warning(n: usize, seam_label: &str) -> String {
    format!(
        "FIRST ARTICLE: {n}-piece wrap - the girth is split into {n} pieces joined by {n} {seam_label} seams (one allowance pair per joint). No reference cut part exists for a multi-piece round / oval wrap - VERIFY the seam positions and the fit on the first article."
    )
}

fn r9(v: f64) -> Value {
    crate::job::num_value(crate::nest::py_round(v, 9))
}

/// The girth meta every split piece carries.
pub fn piece_meta(b: &mut Blank, k: usize, n: usize, t0: f64, t1: f64, p: f64, seams: &[f64], seam_a: f64, seam_b: f64) {
    b.set("girth_piece", k);
    b.set("girth_pieces", n);
    b.meta.insert("girth_from".into(), r9(t0));
    b.meta.insert("girth_to".into(), r9(t1));
    b.meta.insert("girth_net".into(), r9(t1 - t0));
    b.meta.insert("girth_total".into(), r9(p));
    b.meta.insert("girth_seams".into(), Value::Array(seams.iter().map(|s| r9(*s)).collect()));
    b.set_f64("seam_allow_a", seam_a);
    b.set_f64("seam_allow_b", seam_b);
}

/// The piece count asked for one blank class: `girth_pieces` is a whole number (every
/// splittable blank), a map {class: n} (the automatic pick), or empty / "auto" (one).
pub fn requested_pieces(value: Option<&Value>, cls: &str) -> Result<usize, String> {
    let v = match value {
        Some(Value::Object(m)) => m.get(cls),
        v => v,
    };
    match v {
        None | Some(Value::Null) => Ok(1),
        Some(Value::String(s)) if s.is_empty() || s == "auto" => Ok(1),
        Some(Value::String(s)) => s.trim().parse::<i64>().map(|n| n.max(0) as usize).map_err(|_| format!("girth pieces '{s}' is not a whole number")),
        Some(Value::Number(n)) => Ok(n.as_f64().map(|f| f.trunc().max(0.0) as usize).unwrap_or(1)),
        Some(o) => Err(format!("girth pieces {o} is not a whole number")),
    }
}

/// What the item asks round its girth (`fit_params.girth_pieces`, else `girth_pieces`).
fn girth_request(item: &Item) -> Option<Value> {
    let fp = item.get("fit_params").and_then(Value::as_object);
    if is_reducer(item)
        && let Some(p) = fp.and_then(|f| f.get("pieces")).filter(|v| !(v.is_null() || v.as_str() == Some("")))
    {
        return Some(p.clone());
    }
    fp.and_then(|f| f.get("girth_pieces")).or_else(|| item.get("girth_pieces")).cloned()
}

/// A reducer's piece count is its own `fit_params.pieces` when it gives one.
fn is_reducer(item: &Item) -> bool {
    let typ = item.get("type").and_then(Value::as_str).unwrap_or("");
    crate::patterns::reducers::REDUCER_TYPES.iter().any(|(t, _, _)| *t == typ)
}

/// The item a builder reads: a top-level ask carried into `fit_params`, and the
/// automatic counts {class: n} when there are any.
fn girth_item(item: &Item, counts: &BTreeMap<String, usize>) -> Item {
    let mut it = item.clone();
    let mut fp: Map<String, Value> = item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let blank = |v: Option<&Value>| v.is_none_or(|v| v.is_null() || v.as_str() == Some(""));
    if !blank(item.get("girth_pieces")) && blank(fp.get("girth_pieces")) {
        fp.insert("girth_pieces".into(), item["girth_pieces"].clone());
        it.insert("fit_params".into(), Value::Object(fp.clone()));
    }
    if !counts.is_empty() {
        fp.insert("girth_pieces".into(), Value::Object(counts.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect()));
        it.insert("fit_params".into(), Value::Object(fp));
    }
    it
}

fn piece_label(b: &Blank) -> String {
    match b.name.split_once(" #") {
        Some((_, rest)) => rest.split_once(' ').map(|(_, p)| p).unwrap_or(rest).to_string(),
        None => b.name.clone(),
    }
}

fn girth_refusal(item: &Item, b: &Blank, std: &Standards, why: &str) -> String {
    let name = item.get("name").filter(|v| truthy(Some(v))).or_else(|| item.get("type")).map(py_str).unwrap_or_else(|| "item".into());
    let (w, h) = b.size();
    format!("{name}: cannot be cut - {why} {} is {} x {} - {}.", piece_label(b), shop_inches(w.max(h)), shop_inches(w.min(h)), stock_limit_text(std))
}

/// Why no girth split can make this piece fit (`None` = keep splitting).
fn girth_dead_end(item: &Item, b: &Blank, std: &Standards) -> Option<String> {
    let (across, along) = stock_limits(std);
    if b.meta.get("girth_class").is_none_or(|v| !truthy(Some(v))) {
        if matches!(b.meta.get("piece").and_then(Value::as_str), Some("DISC" | "PLATE" | "FLANGE RING")) {
            return Some(format!("the largest plate this table cuts is {} across; a cap this size needs a pieced plate, which is not built.", shop_inches(across)));
        }
        return Some("this piece is cut in one piece only (it is not a rolled wrap that can be split round its girth) and it is too big for the table.".into());
    }
    let axis = b.meta.get("girth_axis").and_then(Value::as_str);
    if let Some(axis @ ("x" | "y")) = axis {
        let (w, h) = b.size();
        let fixed = if axis == "x" { h } else { w };
        if fixed > along + 1e-6 {
            let l = item.get("length").and_then(as_f64).unwrap_or(0.0);
            if l > 0.0 && fixed - l >= 0.0 && along - (fixed - l) > 0.0 {
                return Some(format!(
                    "split the run into joints of {} or less (the longest joint this table cuts with these ends; pieces round the girth do not shorten a {} length).",
                    shop_inches(along - (fixed - l)),
                    shop_inches(fixed)
                ));
            }
            return Some(format!("its {} length is past the table in every direction, and pieces round the girth do not shorten it.", shop_inches(fixed)));
        }
    }
    None
}

/// Each split piece's label mark: `meta.item.piece` "<piece or name> PC k/n" and
/// `meta.item.special` "... | GIRTH PC k OF n - n-PC WRAP". The collar, coupling, cap
/// and gored elbow label from the item's name only (their pieces carry no piece word or
/// special of their own before the split).
fn label_pieces(out: &mut ItemOutput, item: &Item) {
    let typ = item.get("type").and_then(Value::as_str).unwrap_or("");
    let thin = matches!(typ, "round_collar" | "round_coupling" | "round_cap" | "gore_elbow");
    let word = |k: &str| item.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let base = if thin || word("piece").is_empty() { word("name") } else { word("piece") };
    let sp = if thin { String::new() } else { word("special").trim().to_string() };
    for b in &mut out.blanks {
        let (Some(k), Some(n)) = (b.meta.get("girth_piece").and_then(Value::as_u64), b.meta.get("girth_pieces").and_then(Value::as_u64)) else { continue };
        if k == 0 || n == 0 {
            continue;
        }
        let tag = format!("GIRTH PC {k} OF {n} - {n}-PC WRAP");
        let mut it = b.meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default();
        it.insert("piece".into(), format!("{base} PC {k}/{n}").trim().to_string().into());
        it.insert("special".into(), if sp.is_empty() { tag } else { format!("{sp} | {tag}") }.into());
        b.meta.insert("item".into(), Value::Object(it));
    }
}

fn annotate(out: &mut ItemOutput, item: &Item, counts: &BTreeMap<String, usize>, why: &str, auto: bool) {
    if counts.is_empty() {
        return;
    }
    label_pieces(out, item);
    let used = counts.iter().map(|(c, n)| format!("{c} {n} pieces")).collect::<Vec<_>>().join(", ");
    let lead = if auto { "cut as an N-PIECE WRAP" } else { "N-PIECE WRAP as asked" };
    out.notes.insert(0, format!("N-PIECE WRAP: {lead} ({used}) - {why}"));
    out.warnings.push(format!("girth split into pieces ({used}): {why} - VERIFY / FIRST ARTICLE"));
}

fn counts_of(out: &ItemOutput) -> BTreeMap<String, usize> {
    let mut c = BTreeMap::new();
    for b in &out.blanks {
        if let (Some(cls), Some(n)) = (b.meta.get("girth_class").and_then(Value::as_str), b.meta.get("girth_pieces").and_then(Value::as_u64)) {
            c.insert(cls.to_string(), n as usize);
        }
    }
    c
}

/// Build the item (`build` reads `fit_params.girth_pieces`), splitting round the girth
/// until every piece fits the table.
pub fn girth_dispatch(item: &Item, std: &Standards, build: &dyn Fn(&Item, &Standards) -> Result<ItemOutput, JobError>) -> Result<ItemOutput, JobError> {
    let req = girth_request(item);
    let explicit = req.as_ref().is_some_and(|v| !(v.is_null() || v.as_str() == Some("") || v.as_str() == Some("auto")));
    if explicit {
        let mut out = build(&girth_item(item, &BTreeMap::new()), std)?;
        if !out.blanks.iter().all(|b| is_finite(&b.outline)) {
            return Ok(out);
        }
        let bad: Vec<&Blank> = out.blanks.iter().filter(|b| !piece_fits_stock(b, std)).collect();
        if let Some(first) = bad.first() {
            let mut auto = item.clone();
            let reducer = is_reducer(item);
            if let Some(fp) = auto.get_mut("fit_params").and_then(Value::as_object_mut) {
                fp.remove("girth_pieces");
                if reducer {
                    fp.remove("pieces");
                }
            }
            auto.remove("girth_pieces");
            let hint = match girth_dispatch(&auto, std, build) {
                Ok(o) => {
                    let fits = counts_of(&o);
                    if fits.is_empty() {
                        "one piece fits.".to_string()
                    } else {
                        format!("pieces round the girth that fit: {}.", fits.iter().map(|(c, n)| format!("{c} {n}")).collect::<Vec<_>>().join(", "))
                    }
                }
                Err(e) => format!("no piece count fits ({}).", e.message),
            };
            let req = req.as_ref().map(py_str).unwrap_or_default();
            return Err(JobError::stock(girth_refusal(item, first, std, &format!("{req} piece(s) round the girth do not fit; {hint}"))));
        }
        let counts = counts_of(&out);
        annotate(&mut out, item, &counts, "piece count set on the item", false);
        return Ok(out);
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut single: Option<Blank> = None;
    for _ in 0..4 * GIRTH_MAX {
        let mut out = build(&girth_item(item, &counts), std)?;
        if !out.blanks.iter().all(|b| is_finite(&b.outline)) {
            return Ok(out);
        }
        if single.is_none() {
            single = out.blanks.iter().fold(None::<&Blank>, |best, b| match best {
                Some(x) if x.size().0.max(x.size().1) >= b.size().0.max(b.size().1) => Some(x),
                _ => Some(b),
            }).cloned();
        }
        let bad: Vec<&Blank> = out.blanks.iter().filter(|b| !piece_fits_stock(b, std)).collect();
        if bad.is_empty() {
            if let Some(s) = single.filter(|_| !counts.is_empty()) {
                let (w, h) = s.size();
                let why = format!("the single development {} is {} x {} - {}", piece_label(&s), shop_inches(w.max(h)), shop_inches(w.min(h)), stock_limit_text(std));
                annotate(&mut out, item, &counts, &why, true);
            }
            return Ok(out);
        }
        let mut bump: BTreeMap<String, usize> = BTreeMap::new();
        for b in &bad {
            if let Some(dead) = girth_dead_end(item, b, std) {
                return Err(JobError::stock(girth_refusal(item, b, std, &dead)));
            }
            let cls = b.meta.get("girth_class").map(py_str).unwrap_or_default();
            let cur = counts.get(&cls).copied().unwrap_or(1);
            let even = truthy(b.meta.get("girth_even"));
            let nxt = if cur == 1 { 2 } else { cur + if even { 2 } else { 1 } };
            let e = bump.entry(cls).or_insert(0);
            *e = (*e).max(nxt);
        }
        for (cls, n) in bump {
            if n > GIRTH_MAX {
                let b = bad.iter().find(|x| x.meta.get("girth_class").map(py_str).as_deref() == Some(cls.as_str())).copied().unwrap_or(bad[0]);
                return Err(JobError::stock(girth_refusal(
                    item,
                    b,
                    std,
                    &format!("it still does not fit in {} pieces round the girth, and more than {GIRTH_MAX} pieces round one girth is not built.", counts.get(&cls).copied().unwrap_or(1)),
                )));
            }
            counts.insert(cls, n);
        }
    }
    Err(JobError::stock(format!("{}: no girth split fits", item.get("name").map(py_str).unwrap_or_else(|| "item".into()))))
}


/// Circular distance between two girth positions.
fn cdist(a: f64, b: f64, p: f64) -> f64 {
    let d = (a - b).rem_euclid(p);
    d.min(p - d)
}

/// Circular distance from `s` to the arc [lo, hi] (0 inside it).
pub(crate) fn dist_to_interval(s: f64, lo: f64, hi: f64, p: f64) -> f64 {
    let span = if hi - lo < p { (hi - lo).rem_euclid(p) } else { p };
    if (s - lo).rem_euclid(p) <= span + 1e-12 {
        return 0.0;
    }
    cdist(s, lo, p).min(cdist(s, hi, p))
}

/// Turn an evenly spaced seam set as far from the `keepout` arcs (lo, hi; a point is
/// (s, s)) as it will go: (the first seam's position, the smallest seam-to-keepout
/// distance). Ties keep the seam nearest `prefer`.
pub fn best_theta(p: f64, n: usize, keepout: &[(f64, f64)], prefer: f64, steps: usize) -> (f64, f64) {
    let pitch = p / n as f64;
    if keepout.is_empty() {
        return (prefer.rem_euclid(p), f64::INFINITY);
    }
    let score = |th: f64| {
        let mut best = f64::INFINITY;
        for k in 0..n {
            for &(lo, hi) in keepout {
                best = best.min(dist_to_interval((th + k as f64 * pitch).rem_euclid(p), lo, hi, p));
            }
        }
        best
    };
    let mut cands = Vec::new();
    if keepout.iter().all(|(lo, hi)| (hi - lo).abs() < 1e-12) {
        let mut ts: Vec<f64> = keepout.iter().map(|(lo, _)| crate::nest::py_round((lo - prefer).rem_euclid(pitch), 12)).collect();
        ts.sort_by(f64::total_cmp);
        ts.dedup();
        for (i, t) in ts.iter().enumerate() {
            let nxt = ts[(i + 1) % ts.len()] + if i == ts.len() - 1 { pitch } else { 0.0 };
            cands.push((prefer + (t + nxt) / 2.0).rem_euclid(pitch));
        }
    }
    for i in 0..steps {
        cands.push((prefer + pitch * i as f64 / steps as f64).rem_euclid(pitch));
    }
    cands.push(prefer.rem_euclid(pitch));
    let mut best: Option<((f64, f64), f64, f64)> = None;
    for th in cands {
        let sc = score(th);
        let key = (crate::nest::py_round(sc, 9), -cdist(th, prefer.rem_euclid(pitch), pitch));
        if best.is_none_or(|b| key > b.0) {
            best = Some((key, th, sc));
        }
    }
    let (_, th, sc) = best.expect("at least one candidate");
    (th.rem_euclid(p), sc)
}

/// Round gore: `n` equal pieces, seams turned as far as possible from the throat and
/// the heel.
pub fn gore_positions(p: f64, n: usize, heel_s: f64, throat_s: f64) -> Vec<f64> {
    let (th, _) = best_theta(p, n, &[(heel_s, heel_s), (throat_s, throat_s)], 0.0, 2880);
    equal_positions(p, n, th)
}

/// y of the polyline at x (points sorted by x, x inside the range).
fn interp(pts: &[(f64, f64)], x: f64) -> f64 {
    let (mut lo, mut hi) = (0, pts.len() - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if pts[mid].0 <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let ((x0, y0), (x1, y1)) = (pts[lo], pts[hi]);
    if x1 - x0 <= 1e-15 {
        return y0;
    }
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// The stretch s0 -> s1 of a periodic polyline given over one period (x from 0 to p),
/// in local x = s - s0: the development's own vertices inside the stretch kept exactly,
/// the two seam points interpolated on its polyline.
pub fn cut_periodic(pts: &[(f64, f64)], s0: f64, s1: f64, p: f64) -> Result<Vec<(f64, f64)>, String> {
    if s1 - s0 > p + 1e-9 || s1 <= s0 {
        return Err("a piece spans more than one girth".into());
    }
    let mut ext = pts.to_vec();
    ext.extend(pts[1..].iter().map(|&(x, y)| (x + p, y)));
    let a = s0.rem_euclid(p);
    let b = a + (s1 - s0);
    let mut out = vec![(0.0, interp(&ext, a))];
    for &(x, y) in &ext {
        if a + 1e-9 < x && x < b - 1e-9 {
            out.push((x - a, y));
        }
    }
    out.push((b - a, interp(&ext, b)));
    Ok(out)
}
