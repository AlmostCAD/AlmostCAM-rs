//! The JOB table at the bottom of the Takeoff: the totals line, the SHOW / SORT / SET scope
//! bar and a row per item. The rules are the classic's (`paper.js` `visible`, `tagOf`,
//! `bulkSet`, `vals`, `rowVals`, and `index.html` `jobTotals`, `jobRows`, `itemEstimate`,
//! `pieceSf`): the engine's own blanks give each item's square feet, the standards' weights
//! and estimating rates give its pounds and dollars, and nothing is invented here.

use crate::catalog::SCOPES;
use crate::item::{Item, api_item, cuttable, dims_for};
use crate::takeoff::Takeoff;
use almostcam_engine::Standards;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};

/// A scope tag's words: runs of white space made one space, the ends trimmed.
pub fn tidy(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn label_of(key: &str) -> &'static str {
    SCOPES.iter().find(|s| s.0 == key).map_or("", |s| s.1)
}

/// An item's tag as the engine reads it: floor and system fall back to the location written
/// as `FLOOR / SYS` (the classic `tagOf`).
pub fn tag_of(it: &Item, k: &str) -> String {
    let v = tidy(it.get(k));
    if !v.is_empty() || (k != "floor" && k != "system") {
        return v;
    }
    let loc = it.get("location");
    match loc.find('/') {
        None => {
            if k == "floor" {
                tidy(loc)
            } else {
                String::new()
            }
        }
        Some(i) => tidy(if k == "floor" {
            &loc[..i]
        } else {
            &loc[i + 1..]
        }),
    }
}

/// A word with its digit runs padded, so A-2 sorts before A-10 (the classic `natKey`).
fn nat_key(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut digits = String::new();
    let flush = |d: &mut String, out: &mut String| {
        if !d.is_empty() {
            out.push_str(&format!("{:0>10}", &d[d.len().saturating_sub(10)..]));
            d.clear();
        }
    };
    for c in lower.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            flush(&mut digits, &mut out);
            out.push(c);
        }
    }
    flush(&mut digits, &mut out);
    out
}

/// The job table's own choices, never saved: the SHOW filter, the SORT, CO VIEW, the ticked
/// rows and the SET (the classic `initialPp`).
#[derive(Debug, Clone, PartialEq)]
pub struct JobTable {
    pub open: bool,
    pub f_key: String,
    pub f_val: String,
    pub sort: String,
    pub co_view: bool,
    pub checked: BTreeSet<String>,
    pub bulk_key: String,
    pub bulk_val: String,
}

impl Default for JobTable {
    fn default() -> Self {
        Self {
            open: true,
            f_key: "change_order".into(),
            f_val: String::new(),
            sort: String::new(),
            co_view: false,
            checked: BTreeSet::new(),
            bulk_key: "change_order".into(),
            bulk_val: String::new(),
        }
    }
}

impl JobTable {
    /// The items the filter passes, in the sort's order (CO VIEW: the items with a change
    /// order, by change order).
    pub fn visible<'a>(&self, items: &'a [Item]) -> Vec<&'a Item> {
        let mut out: Vec<&Item> = items.iter().collect();
        if self.co_view {
            out.retain(|it| !tag_of(it, "change_order").is_empty());
        }
        if !self.f_val.is_empty() {
            out.retain(|it| {
                let have = tag_of(it, &self.f_key);
                if self.f_val == "-" {
                    have.is_empty()
                } else {
                    have.to_lowercase() == self.f_val.to_lowercase()
                }
            });
        }
        let sk = if self.co_view {
            "change_order"
        } else {
            self.sort.as_str()
        };
        if !sk.is_empty() {
            let mut keyed: Vec<(usize, &Item, String, String)> = out
                .iter()
                .enumerate()
                .map(|(i, it)| (i, *it, tag_of(it, sk), String::new()))
                .collect();
            for k in &mut keyed {
                k.3 = nat_key(&k.2);
            }
            // an item with the tag comes before one without; then the natural order; then the takeoff's
            keyed.sort_by(|a, b| {
                a.2.is_empty()
                    .cmp(&b.2.is_empty())
                    .then_with(|| {
                        if a.2.is_empty() {
                            std::cmp::Ordering::Equal
                        } else {
                            a.3.cmp(&b.3)
                        }
                    })
                    .then(a.0.cmp(&b.0))
            });
            out = keyed.into_iter().map(|k| k.1).collect();
        }
        out
    }

    /// The values the SHOW filter offers for a tag: each distinct value once, in natural order.
    pub fn values(items: &[Item], k: &str) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for it in items {
            let v = tag_of(it, k);
            if !v.is_empty() && seen.insert(v.to_lowercase()) {
                out.push(v);
            }
        }
        out.sort_by_key(|a| nat_key(a));
        out
    }

    /// How many ticked items still exist.
    pub fn n_checked(&self, items: &[Item]) -> usize {
        self.checked
            .iter()
            .filter(|k| items.iter().any(|i| &i.id == *k))
            .count()
    }

    /// The text of the SET button.
    pub fn bulk_button(&self, items: &[Item]) -> String {
        let n = self.n_checked(items);
        if n > 0 {
            format!("SET ON {n} TICKED")
        } else {
            "SET ON SELECTED".into()
        }
    }

    /// The `CO VIEW (n)` label.
    pub fn co_label(items: &[Item]) -> String {
        format!(
            "CO VIEW ({})",
            items
                .iter()
                .filter(|i| !tag_of(i, "change_order").is_empty())
                .count()
        )
    }

    /// The `x of y shown` words, empty when every item shows.
    pub fn shown_words(&self, items: &[Item]) -> String {
        let n = self.visible(items).len();
        if n == items.len() {
            String::new()
        } else {
            format!("{n} of {} shown", items.len())
        }
    }

    /// SHOW ALL: the filter, the sort and CO VIEW off.
    pub fn clear(&mut self) {
        self.f_val.clear();
        self.sort.clear();
        self.co_view = false;
    }

    /// SET: one tag set (or cleared, when the value is empty) on the ticked items, else on
    /// the selected one. The words to say, and whether they are a refusal.
    pub fn bulk_set(&self, t: &mut Takeoff) -> (String, bool) {
        let mut ids: Vec<String> = self
            .checked
            .iter()
            .filter(|k| t.items.iter().any(|i| &i.id == *k))
            .cloned()
            .collect();
        if ids.is_empty()
            && let Some(s) = &t.sel
        {
            ids.push(s.clone());
        }
        if ids.is_empty() {
            return ("Tick the items to set first.".into(), true);
        }
        let v = tidy(&self.bulk_val);
        let n = v.chars().count();
        let label = label_of(&self.bulk_key);
        if n > 60 {
            return (format!("{label} is {n} characters - keep it to 60."), true);
        }
        for it in &mut t.items {
            if ids.contains(&it.id) {
                if v.is_empty() {
                    it.f.remove(&self.bulk_key);
                } else {
                    it.set(&self.bulk_key, &v);
                }
            }
        }
        let k = ids.len();
        let said = if v.is_empty() {
            format!("{label} cleared")
        } else {
            format!("{label} set to {v}")
        };
        (
            format!("{said} on {k} {}.", if k == 1 { "item" } else { "items" }),
            false,
        )
    }
}

/// What the engine's blank says of one item, cached by the item's posted fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BlankInfo {
    /// Square feet of every piece, one of the item (qty 1): the engine's net area where it
    /// gives one, else the piece's box.
    pub sf1: f64,
    /// The gauge the spec engine resolved an Auto gauge to ("" when it did not).
    pub auto_gauge: String,
    /// The engine cut the item.
    pub ok: bool,
    /// The pieces the engine says will not fit the stock: (name, W, H) each.
    pub no_fit: Vec<(String, f64, f64)>,
}

/// The cache key of an item's blank: the posted fields without the quantity and the name.
pub fn blank_key(a: &Map<String, Value>) -> String {
    let mut a = a.clone();
    a.remove("qty");
    a.remove("name");
    serde_json::to_string(&Value::Object(a)).unwrap_or_default()
}

/// One item as the classic page posts it to a one-item engine call (`engItem`, `/api/blank` and
/// `/api/split`): the item, the job's spec riding on it (`job_defaults`), and the job's machine
/// and, with a machine, its stock, so every fit and piece count reads the stock the job is cut
/// from (a table's sheet), never the coil by default.
pub fn eng_item(it: &Item, job_spec: &str, machine: &str, stock: &str) -> Map<String, Value> {
    let mut a = api_item(it);
    if !job_spec.is_empty() {
        a.insert("job_defaults".into(), json!({"spec": job_spec}));
    }
    if !machine.is_empty() {
        a.insert("machine".into(), json!(machine));
        if !stock.is_empty() {
            a.insert("stock".into(), json!(stock));
        }
    }
    a
}

/// The item cut once by the engine: the engine's whole blank answer (`/api/blank`) with the job's
/// spec riding on the item as the classic posts it, or why there is none (the engine's refusal; empty
/// for an item the engine does not cut).
pub fn blank_run(it: &Item, std: &Standards, job_spec: &str) -> Result<Value, String> {
    blank_run_on(it, std, job_spec, "", "")
}

/// [`blank_run`] on the job's machine and stock (what the classic's `fetchBlank` posts).
pub fn blank_run_on(it: &Item, std: &Standards, job_spec: &str, machine: &str, stock: &str) -> Result<Value, String> {
    let a = eng_item(it, job_spec, machine, stock);
    if !cuttable(it, &a) {
        return Err(String::new());
    }
    almostcam_labels::page::blank(&a, std).map_err(|e| e["error"].as_str().unwrap_or("").to_string())
}

/// The item cut once by the engine: the engine's whole blank answer, or none for an item the
/// engine does not cut or refuses.
pub fn blank_doc(it: &Item, std: &Standards) -> Option<Value> {
    blank_run(it, std, "").ok()
}

/// The item cut once by the engine: its pieces' square feet and what Auto resolved to.
pub fn blank_info(it: &Item, std: &Standards) -> BlankInfo {
    info_of(blank_doc(it, std).as_ref())
}

/// What the table keeps of the engine's blank answer.
pub fn info_of(doc: Option<&Value>) -> BlankInfo {
    let Some(d) = doc else {
        return BlankInfo::default();
    };
    let mut sf1 = 0.0;
    let mut no_fit = Vec::new();
    for b in d["blanks"].as_array().into_iter().flatten() {
        let (w, h) = (
            b["W"].as_f64().unwrap_or(0.0),
            b["H"].as_f64().unwrap_or(0.0),
        );
        if b["fits"] == Value::Bool(false) {
            no_fit.push((b["name"].as_str().unwrap_or("").to_string(), w, h));
        }
        if w != 0.0 && h != 0.0 {
            let area = b["area"].as_f64().filter(|x| *x > 0.0).unwrap_or(w * h);
            sf1 += area / 144.0;
        }
    }
    let auto_gauge = match &d["auto"]["fields"]["gauge"]["value"] {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    BlankInfo {
        sf1,
        auto_gauge,
        ok: !d["blanks"].as_array().is_none_or(Vec::is_empty),
        no_fit,
    }
}

/// The standards' key of a material word (the classic `mapMat`).
pub fn map_mat(v: &str) -> &'static str {
    match v {
        "Stainless" => "stainless",
        "Black Iron" => "black_iron",
        "Aluminum" => "aluminum",
        _ => "galvanized",
    }
}

/// An item's money and weight: square feet and pounds in all (quantity counted), minutes of
/// shop time, and the dollars (metal, accessories, labor).
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    pub sf: f64,
    pub lb: f64,
    pub mins: f64,
    pub metal: f64,
    pub acc: f64,
    pub labor: f64,
    pub total: f64,
}

fn qty_of(it: &Item) -> f64 {
    crate::units::js_parse_int(it.get("qty"))
        .filter(|q| *q != 0)
        .unwrap_or(1) as f64
}

/// A number in the standards' `estimating` block (0 when absent).
pub fn rate(std: &Standards, k: &str) -> f64 {
    std.block("estimating")
        .get(k)
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(crate::units::js_parse_float))
        })
        .unwrap_or(0.0)
}

/// The gauge an item is cut in: its own, or what Auto resolved to ("" while unknown).
pub fn item_gauge(it: &Item, bk: &BlankInfo) -> String {
    if it.get("gauge") != "Auto" {
        it.get("gauge").to_string()
    } else {
        bk.auto_gauge.clone()
    }
}

/// The item row's gauge word: `24`, `16 (auto)`, `Auto` (the classic `itemGaugeWord`).
pub fn gauge_word(it: &Item, bk: &BlankInfo) -> String {
    if it.get("gauge") != "Auto" {
        return it.get("gauge").to_string();
    }
    let g = item_gauge(it, bk);
    if g.is_empty() {
        "Auto".into()
    } else {
        format!("{g} (auto)")
    }
}

/// The pounds a square foot of the item's stock weighs, when the standards give it.
pub fn lb_per_sf(it: &Item, bk: &BlankInfo, std: &Standards) -> Option<f64> {
    std.block("materials")
        .get(map_mat(it.get("mat")))?
        .get("gauges")?
        .get(item_gauge(it, bk))?
        .get("lb_sqft")?
        .as_f64()
        .filter(|w| *w != 0.0)
}

/// The item's pounds in all, when its weight is known.
pub fn item_lb(it: &Item, bk: &BlankInfo, std: &Standards) -> Option<f64> {
    lb_per_sf(it, bk, std).map(|w| bk.sf1 * qty_of(it) * w)
}

/// The on-screen estimate (the classic `itemEstimate`): none until the standards carry the
/// rates and the engine has cut the item.
pub fn item_estimate(it: &Item, bk: &BlankInfo, std: &Standards) -> Option<Estimate> {
    std.block("estimating").get("material_per_lb")?;
    if bk.sf1 == 0.0 {
        return None;
    }
    let q = qty_of(it);
    let sf = bk.sf1 * q;
    let w1 = lb_per_sf(it, bk, std)?;
    let lb = sf * w1;
    let rate_lb = std
        .block("estimating")
        .get("material_per_lb")?
        .get(map_mat(it.get("mat")))?
        .as_f64()?;
    let metal = lb * rate_lb;
    let acc = rate(std, "accessory_per_conn_end") * 2.0 * q;
    let mins = rate(std, "labor_min_per_piece") * q + rate(std, "labor_min_per_sf") * sf;
    let labor = (mins / 60.0) * rate(std, "labor_rate_per_hour");
    Some(Estimate {
        sf,
        lb,
        mins,
        metal,
        acc,
        labor,
        total: metal + acc + labor,
    })
}

/// JS `toFixed`.
fn fixed(x: f64, n: usize) -> String {
    format!("{x:.n$}")
}

/// The words on the JOB line: `3 items · 14 sf · 52 lb · $390 est` (the classic `jobTotals`).
pub fn job_totals(items: &[Item], infos: &[BlankInfo], std: &Standards) -> String {
    let (mut sf, mut lb, mut dollars) = (0.0, 0.0, 0.0);
    let (mut lb_ok, mut d_ok) = (true, true);
    for (it, bk) in items.iter().zip(infos) {
        let isf = bk.sf1 * qty_of(it);
        sf += isf;
        match item_lb(it, bk, std) {
            Some(l) => lb += l,
            None if isf != 0.0 => lb_ok = false,
            None => {}
        }
        match item_estimate(it, bk, std) {
            Some(e) => dollars += e.total,
            None if isf != 0.0 => d_ok = false,
            None => {}
        }
    }
    let mut s = format!("{} items \u{b7} {} sf", items.len(), fixed(sf, 0));
    if lb_ok && lb != 0.0 {
        s += &format!(" \u{b7} {} lb", fixed(lb, 0));
    }
    if dollars != 0.0 && d_ok {
        s += &format!(" \u{b7} ${} est", js_round(dollars));
    }
    s
}

fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// One row of the table, as the classic shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub fit: String,
    pub dims: String,
    pub qty: String,
    pub mat: String,
    pub conn: String,
    pub sf: String,
    pub loc: String,
    pub dwg: String,
    pub co: String,
    pub cost: String,
}

/// An item's row (the classic `jobRows`).
pub fn row_of(it: &Item, bk: &BlankInfo, std: &Standards) -> Row {
    let isf = bk.sf1 * qty_of(it);
    let phase = it.get("phase");
    let loc = [
        it.get("system").to_string(),
        if phase.is_empty() {
            String::new()
        } else {
            format!("P{}", strip_p(phase))
        },
        it.get("tag").to_string(),
        it.get("location").to_string(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" \u{b7} ");
    let (ci, co) = (it.get("connIn"), it.get("connOut"));
    let mat = it.get("mat");
    let dash = || "\u{2014}".to_string();
    Row {
        id: it.id.clone(),
        fit: if it.get("fit").is_empty() {
            "Straight duct".into()
        } else {
            it.get("fit").into()
        },
        dims: dims_for(it),
        qty: if it.has("qty") {
            it.get("qty").into()
        } else {
            "1".into()
        },
        mat: format!(
            "{} {}",
            gauge_word(it, bk),
            if mat == "Galvanized" { "Galv" } else { mat }
        ),
        // a custom part has no connectors
        conn: if it.tile().is_some_and(|t| t.dxf) {
            dash()
        } else if ci == co {
            ci.to_string()
        } else {
            format!("{ci} / {co}")
        },
        sf: if isf != 0.0 { fixed(isf, 1) } else { dash() },
        loc: if loc.is_empty() { dash() } else { loc },
        dwg: Some(tag_of(it, "drawing"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(dash),
        co: Some(tag_of(it, "change_order"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(dash),
        cost: item_estimate(it, bk, std).map_or_else(dash, |e| js_round(e.total).to_string()),
    }
}

/// The phase without a leading P or p (`replace(/^P/i, '')`).
fn strip_p(s: &str) -> &str {
    s.strip_prefix(['P', 'p']).unwrap_or(s)
}

/// The blanks the table has asked the engine for, by item: what the table keeps of each, the
/// engine's whole answer and, when it refused, its words.
#[derive(Default)]
pub struct BlankCache {
    map: HashMap<String, (BlankInfo, Option<Value>, String)>,
    /// The job's spec (what an Auto field falls back to), posted with each item.
    pub job_spec: String,
    /// The machine the job is cut on and its stock, posted with each item (`engItem`).
    pub machine: String,
    pub stock: String,
}

impl BlankCache {
    fn entry(&mut self, it: &Item, std: &Standards) -> &(BlankInfo, Option<Value>, String) {
        let a = eng_item(it, &self.job_spec, &self.machine, &self.stock);
        let key = blank_key(&a);
        let (job_spec, machine, stock) = (self.job_spec.clone(), self.machine.clone(), self.stock.clone());
        self.map.entry(key).or_insert_with(|| match blank_run_on(it, std, &job_spec, &machine, &stock) {
            Ok(doc) => (info_of(Some(&doc)), Some(doc), String::new()),
            Err(e) => (BlankInfo::default(), None, e),
        })
    }

    /// The item's blank info, asked of the engine the first time only.
    pub fn of(&mut self, it: &Item, std: &Standards) -> BlankInfo {
        self.entry(it, std).0.clone()
    }

    /// The engine's whole blank answer for the item (none when it does not cut or refused).
    pub fn doc(&mut self, it: &Item, std: &Standards) -> Option<Value> {
        self.entry(it, std).1.clone()
    }

    /// The engine's refusal of the item, when it refused ("" otherwise).
    pub fn refusal(&mut self, it: &Item, std: &Standards) -> String {
        self.entry(it, std).2.clone()
    }
}
