//! The report pack - the lists a shop prints beside the shop ticket, PDF and CSV (every
//! CSV file starts with the UTF-8 byte-order mark):
//!
//! - sheet cut list: every sheet in cut order with its pieces and each piece's drawing /
//!   change order;
//! - fitting count: how many of each fitting, size, gauge and connectors;
//! - fitting weight: every item's weight each and in all, by its own pieces' net area
//!   (holes out) x the material's lb / sq ft; totals by system and by floor;
//! - metal by gauge: per material + gauge the coil pulled off, the pieces' outlines, what
//!   ships (net area) and the scrap, in square feet and pounds;
//! - reinforcing: angle and tie rod per item from its own `reinforce` or the spec;
//! - turning vanes per elbow: count, radii, blade, developed length, rail;
//! - bought out: items marked BOUGHT OUT, vane sets on rails, TDC / TDF corners, the
//!   job's own `purchased` lines;
//! - change orders: every item that carries a change order, grouped.
//!
//! It reads ONE run, the shop ticket's own model (`reports::build_model`): nothing is
//! estimated here. "pack" is one PDF holding every list.

use crate::pdf::wrap_text;
use crate::report_pdf::{Anchor, Col, Doc, GREY, INK, MX, PW, ReportFile, RULE, STRIPE, check_kind, cont_header, header, kpis, table_head};
use crate::reports::{ReportInputs, build_model, csv_file, csv_text, fin, mat_short, py_title, stock_of};
use almostcam_engine::job::{Item, validate_item};
use almostcam_engine::nest::py_round;
use almostcam_engine::patterns::vanes::vane_positions;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::run::{JobRun, blank_net_area, is_buyout};
use almostcam_engine::scopes::{self, nat, scope_of};
use almostcam_engine::standards::truthy;
use almostcam_engine::{Blank, Standards, accessories, specs};
use serde_json::{Map, Value, json};

/// The eight lists, in the pack's order.
pub const PACK_KINDS: [&str; 8] = ["sheet_cut_list", "fitting_count", "fitting_weight", "metal_by_gauge", "reinforcing", "vanes", "bought_out", "change_order"];

/// A list's (or the pack's) title.
pub fn title(kind: &str) -> &'static str {
    match kind {
        "sheet_cut_list" => "SHEET CUT LIST",
        "fitting_count" => "FITTING COUNT",
        "fitting_weight" => "FITTING WEIGHT",
        "metal_by_gauge" => "METAL BY GAUGE",
        "reinforcing" => "REINFORCING",
        "vanes" => "TURNING VANES",
        "bought_out" => "BOUGHT OUT",
        "change_order" => "CHANGE ORDERS",
        _ => "REPORT PACK",
    }
}

/// What the eight lists print, off one run.
pub struct Pack<'a> {
    /// The shop ticket's model.
    pub base: Value,
    /// The ticket's item rows with each item's scope, net area, weight each and in all,
    /// and whether it is bought out.
    pub items: Vec<Value>,
    /// Each item as the run settled it, by name.
    pub raw: Vec<(String, Item)>,
    /// The ticket's sheets, each piece with its item's drawing and change order.
    pub sheets: Vec<Value>,
    /// Metal per material + gauge.
    pub metal: Vec<Value>,
    pub by_item: Vec<(String, Vec<&'a Blank>)>,
    pub std: &'a Standards,
    pub job: Map<String, Value>,
}

fn s(v: &Value) -> String {
    py_str(v)
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn fx(v: f64, n: usize) -> String {
    format!("{v:.n$}")
}

/// A float the Python reads with `float()`, finite, else `None`.
fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(specs::py_float).filter(|x| x.is_finite())
}

/// A sum that starts at a whole 0, as the Python's `sum()` does.
fn total(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(0.0, |a, b| a + b)
}

/// The material's pounds per square foot at a gauge (0 when the standards have none).
fn lb_sqft(std: &Standards, material: &str, gauge: &str) -> f64 {
    let g = std.block("materials").get(material).and_then(|m| m.get("gauges")).and_then(|g| g.get(gauge));
    match g.filter(|g| truthy(Some(g))).and_then(|g| g.get("lb_sqft")).filter(|v| truthy(Some(v))) {
        Some(v) => specs::py_float(v).unwrap_or(0.0),
        None => 0.0,
    }
}

impl Pack<'_> {
    fn raw_of(&self, name: &str) -> Item {
        self.raw.iter().rev().find(|r| r.0 == name).map(|r| r.1.clone()).unwrap_or_default()
    }
    fn blanks_of(&self, name: &str) -> &[&Blank] {
        self.by_item.iter().find(|b| b.0 == name).map(|b| b.1.as_slice()).unwrap_or(&[])
    }
}

/// The job with a `scope_filter` applied to its items (a filtered job reports the items
/// it cut, nothing else) and without `only`.
pub fn report_job(job: &Map<String, Value>) -> Map<String, Value> {
    let mut job = job.clone();
    job.remove("only");
    if let Some(flt) = job.get("scope_filter").filter(|v| truthy(Some(v))).and_then(Value::as_object).cloned()
        && let Some(items) = job.get_mut("items").and_then(Value::as_array_mut)
    {
        items.retain(|i| i.as_object().is_some_and(|o| scopes::matches(o, Some(&flt))));
    }
    job
}

/// Everything the eight lists print, off one run of the job (`report_job` of it).
pub fn build<'a>(job: &Map<String, Value>, std: &'a Standards, run: &'a JobRun, inp: &ReportInputs) -> Pack<'a> {
    let job = report_job(job);
    let base = build_model(&job, std, run, inp);
    let mut by_item: Vec<(String, Vec<&Blank>)> = Vec::new();
    for b in &run.blanks {
        let nm = b.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default();
        match by_item.iter_mut().find(|x| x.0 == nm) {
            Some(x) => x.1.push(b),
            None => by_item.push((nm, vec![b])),
        }
    }
    let mut items = Vec::new();
    let mut raw_items: Vec<(String, Item)> = Vec::new();
    let empty = Vec::new();
    let raws = job.get("items").and_then(Value::as_array).unwrap_or(&empty);
    for (row, raw) in base["items"].as_array().unwrap_or(&empty).iter().zip(raws) {
        let it: Item = match raw.as_object() {
            Some(o) => specs::resolve_item(o, std, Some(&job)).ok().and_then(|(r, _)| validate_item(&r, std).ok()).unwrap_or_else(|| o.clone()),
            None => Map::new(),
        };
        let name = s(&row["name"]);
        let bl = by_item.iter().find(|b| b.0 == name).map(|b| b.1.as_slice()).unwrap_or(&[]);
        let (mat, ga) = match bl.first() {
            Some(b) => stock_of(b),
            None => (it.get("material").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "galvanized".into()), s(&row["gauge"])),
        };
        let net = total(bl.iter().map(|b| blank_net_area(b)));
        let lb = lb_sqft(std, &mat, &ga);
        let mut r = row.as_object().cloned().unwrap_or_default();
        r.insert("scope".into(), Value::Object(scope_of(&it)));
        r.insert("net_sqft".into(), json!(py_round(net / 144.0, 3)));
        let w = py_round(net / 144.0 * lb, 2);
        r.insert("weight_lb".into(), json!(w));
        let q = row["qty"].as_i64().filter(|q| *q != 0).unwrap_or(1).max(1);
        r.insert("each_lb".into(), json!(py_round(w / q as f64, 2)));
        let bo = is_buyout(&it);
        r.insert("buyout".into(), json!(bo));
        if bo {
            r.insert("status".into(), json!("bought out"));
        }
        items.push(Value::Object(r));
        raw_items.push((name, it));
    }
    // metal by gauge
    let coil = run.coil_width;
    // (stock, the row, [total, used, shipped] square inches)
    type Metal = ((String, String), Map<String, Value>, [f64; 3]);
    let mut metal: Vec<Metal> = Vec::new();
    for sh in &run.sheets {
        let k = sh.stock.clone().unwrap_or_else(|| {
            let m = if run.material.is_empty() { "galvanized".to_string() } else { run.material.clone() };
            (m, base["sheets"].get(0).map(|x| s(&x["gauge"])).unwrap_or_default())
        });
        let width = sh.stock_width.filter(|w| *w != 0.0).unwrap_or(coil);
        let at = match metal.iter().position(|g| g.0 == k) {
            Some(i) => i,
            None => {
                let mut g = Map::new();
                g.insert("material".into(), json!(py_title(&k.0.replace('_', " "))));
                g.insert("short".into(), json!(mat_short(&k.0)));
                g.insert("gauge".into(), json!(k.1));
                g.insert("sheets".into(), json!(0));
                g.insert("pieces".into(), json!(0));
                metal.push((k.clone(), g, [0.0; 3]));
                metal.len() - 1
            }
        };
        let g = &mut metal[at];
        g.1["sheets"] = json!(g.1["sheets"].as_i64().unwrap_or(0) + 1);
        g.2[0] += sh.used_length() * width;
        for pl in &sh.placements {
            g.2[1] += pl.blank.outline.signed_area().abs();
            g.2[2] += blank_net_area(&pl.blank);
            g.1["pieces"] = json!(g.1["pieces"].as_i64().unwrap_or(0) + 1);
        }
    }
    let mut metal_rows = Vec::new();
    for ((m, ga), g, a) in metal {
        let lb = lb_sqft(std, &m, &ga);
        let mut row = g;
        for (k, v) in ["total", "used", "shipped"].iter().zip(a) {
            row.insert(format!("{k}_in2"), json!(v));
            row.insert(format!("{k}_sqft"), json!(py_round(v / 144.0, 2)));
            row.insert(format!("{k}_lb"), json!(py_round(v / 144.0 * lb, 1)));
        }
        let rf = |row: &Map<String, Value>, k: &str| f(&row[k]);
        row.insert("scrap_sqft".into(), json!(py_round(rf(&row, "total_sqft") - rf(&row, "used_sqft"), 2)));
        row.insert("scrap_lb".into(), json!(py_round(rf(&row, "total_lb") - rf(&row, "used_lb"), 1)));
        row.insert("lb_sqft".into(), json!(lb));
        row.insert("yield_pct".into(), json!(if a[0] != 0.0 { py_round(100.0 * a[1] / a[0], 1) } else { 0.0 }));
        metal_rows.push(Value::Object(row));
    }
    // sheets with the pieces' scope
    let scope_by = |item: &str| items.iter().rev().find(|i| s(&i["name"]) == item).map(|i| i["scope"].clone());
    let mut sheets = Vec::new();
    for sh in base["sheets"].as_array().unwrap_or(&empty) {
        let mut s2 = sh.clone();
        let pieces: Vec<Value> = sh["pieces"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .map(|p| {
                let mut p = p.clone();
                let sc = scope_by(&s(&p["item"]));
                let tag = |k: &str| sc.as_ref().and_then(|x| x.get(k)).cloned().unwrap_or(json!(""));
                p["drawing"] = tag("drawing");
                p["change_order"] = tag("change_order");
                p
            })
            .collect();
        s2["pieces"] = Value::Array(pieces);
        sheets.push(s2);
    }
    Pack { base, items, raw: raw_items, sheets, metal: metal_rows, by_item, std, job }
}

/// One list: the PDF's columns, rows and figure boxes, the CSV's heading and rows (the
/// same rows), notes printed under both, and the words for an empty list.
pub struct Table {
    pub cols: Vec<Col>,
    pub rows: Vec<Vec<String>>,
    pub notes: Vec<String>,
    pub csv_head: Vec<&'static str>,
    pub csv_rows: Vec<Vec<Value>>,
    pub kpis: Vec<(String, String)>,
    pub empty: &'static str,
}

fn cols(c: &[(&str, f64, &str)]) -> Vec<Col> {
    c.iter().map(|(n, w, a)| (n.to_string(), *w, Anchor::of(a))).collect()
}

fn kp(c: &[(&str, String)]) -> Vec<(String, String)> {
    c.iter().map(|(a, b)| (a.to_string(), b.clone())).collect()
}

fn short_of(material: &Value) -> String {
    mat_short(&s(material).to_lowercase().replace(' ', "_"))
}

fn sheet_cut_list(m: &Pack) -> Table {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    for sh in &m.sheets {
        for p in sh["pieces"].as_array().into_iter().flatten() {
            rows.push(vec![
                s(&sh["n"]),
                s(&sh["program"]),
                s(&sh["gauge"]),
                short_of(&sh["material"]),
                s(&p["piece"]),
                s(&p["item"]),
                format!("{} x {}", fin(f(&p["across"])), fin(f(&p["along"]))),
                s(&p["drawing"]),
                s(&p["change_order"]),
                "[ ]".into(),
            ]);
            csv_rows.push(vec![sh["n"].clone(), sh["program"].clone(), sh["gauge"].clone(), sh["material"].clone(), sh["coil_in"].clone(), sh["util"].clone(), p["piece"].clone(), p["item"].clone(), p["across"].clone(), p["along"].clone(), p["drawing"].clone(), p["change_order"].clone()]);
        }
    }
    let npieces: usize = m.sheets.iter().map(|x| x["pieces"].as_array().map_or(0, Vec::len)).sum();
    Table {
        cols: cols(&[("SHEET", 40.0, "r"), ("PROGRAM", 92.0, "l"), ("GA", 26.0, "c"), ("MAT", 44.0, "l"), ("PIECE", 130.0, "l"), ("ITEM", 120.0, "l"), ("BLANK ACROSS x ALONG", 126.0, "l"), ("DRAWING", 70.0, "l"), ("CO", 52.0, "l"), ("", 30.0, "c")]),
        rows,
        notes: Vec::new(),
        csv_head: vec!["sheet", "program", "gauge", "material", "coil_used_in", "utilisation_pct", "piece", "item", "blank_across_in", "blank_along_in", "drawing", "change_order"],
        csv_rows,
        kpis: kp(&[("SHEETS", m.sheets.len().to_string()), ("PIECES", npieces.to_string()), ("COIL USED", format!("{} ft", fx(total(m.sheets.iter().map(|x| f(&x["coil_in"]))) / 12.0, 0)))]),
        empty: "Nothing was nested - no sheets.",
    }
}

/// `int(v or 1)` of a whole count.
fn int_or_1(v: &Value) -> i64 {
    match v {
        Value::Number(n) => match n.as_i64() {
            Some(0) => 1,
            Some(i) => i,
            None => {
                let x = n.as_f64().unwrap_or(0.0);
                if x == 0.0 { 1 } else { x.trunc() as i64 }
            }
        },
        v if !truthy(Some(v)) => 1,
        v => py_str(v).trim().parse().unwrap_or(1),
    }
}

fn int_of(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| f(v).trunc() as i64)
}

fn cut(i: &Value) -> bool {
    i["status"] == "cut"
}

fn fitting_count(m: &Pack) -> Table {
    type Key = [String; 7];
    let mut groups: Vec<(Key, i64, i64, Vec<String>)> = Vec::new();
    for i in m.items.iter().filter(|i| cut(i)) {
        let k: Key = ["fitting", "size", "gauge", "material", "conn_a", "conn_b", "seam"].map(|x| s(&i[x]));
        let at = match groups.iter().position(|g| g.0 == k) {
            Some(p) => p,
            None => {
                groups.push((k, 0, 0, Vec::new()));
                groups.len() - 1
            }
        };
        let g = &mut groups[at];
        g.1 += int_or_1(&i["qty"]);
        g.2 += int_of(&i["pieces"]);
        g.3.push(s(&i["name"]));
    }
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by(|a, b| {
        let (x, y) = (&groups[*a].0, &groups[*b].0);
        x[0].cmp(&y[0]).then_with(|| nat(&x[1]).cmp(&nat(&y[1])))
    });
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    for &o in &order {
        let (k, q, p, names) = &groups[o];
        rows.push(vec![k[0].clone(), k[1].clone(), k[2].clone(), mat_short(&k[3].to_lowercase().replace(' ', "_")), k[4].clone(), k[5].clone(), k[6].clone(), q.to_string(), p.to_string(), names.join(", ")]);
        let mut r: Vec<Value> = k.iter().map(|x| json!(x)).collect();
        r.extend([json!(q), json!(p), json!(names.join(" "))]);
        csv_rows.push(r);
    }
    let mut by_type: Vec<(String, i64)> = Vec::new();
    for g in &groups {
        match by_type.iter_mut().find(|t| t.0 == g.0[0]) {
            Some(t) => t.1 += g.1,
            None => by_type.push((g.0[0].clone(), g.1)),
        }
    }
    by_type.sort();
    let notes = if by_type.is_empty() { Vec::new() } else { vec![by_type.iter().map(|(t, n)| format!("{t} {n}")).collect::<Vec<_>>().join("  ")] };
    Table {
        cols: cols(&[("FITTING", 100.0, "l"), ("SIZE", 110.0, "l"), ("GA", 26.0, "c"), ("MAT", 44.0, "l"), ("CONN A", 56.0, "l"), ("CONN B", 56.0, "l"), ("SEAM", 64.0, "l"), ("QTY", 36.0, "r"), ("PCS", 36.0, "r"), ("ITEMS", 152.0, "l")]),
        rows,
        notes,
        csv_head: vec!["fitting", "size", "gauge", "material", "connector_a", "connector_b", "seam", "qty", "pieces", "items"],
        csv_rows,
        kpis: kp(&[("KINDS", groups.len().to_string()), ("FITTINGS", groups.iter().map(|g| g.1).sum::<i64>().to_string()), ("PIECES", groups.iter().map(|g| g.2).sum::<i64>().to_string())]),
        empty: "No fitting was cut.",
    }
}

fn add_to(acc: &mut Vec<(String, f64)>, k: String, v: f64) {
    match acc.iter_mut().find(|a| a.0 == k) {
        Some(a) => a.1 += v,
        None => acc.push((k, 0.0 + v)),
    }
}

fn fitting_weight(m: &Pack) -> Table {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    let mut by_sys: Vec<(String, f64)> = Vec::new();
    let mut by_floor: Vec<(String, f64)> = Vec::new();
    for i in m.items.iter().filter(|i| cut(i)) {
        let sc = &i["scope"];
        rows.push(vec![s(&i["name"]), s(&i["fitting"]), s(&i["size"]), s(&i["gauge"]), short_of(&i["material"]), s(&i["qty"]), fx(f(&i["each_lb"]), 2), fx(f(&i["weight_lb"]), 1), s(&sc["system"]), s(&sc["floor"])]);
        csv_rows.push(vec![i["name"].clone(), i["fitting"].clone(), i["size"].clone(), i["gauge"].clone(), i["material"].clone(), i["qty"].clone(), i["net_sqft"].clone(), i["each_lb"].clone(), i["weight_lb"].clone(), sc["system"].clone(), sc["floor"].clone(), sc["drawing"].clone(), sc["change_order"].clone()]);
        let or_dash = |v: &Value| if truthy(Some(v)) { s(v) } else { "-".into() };
        add_to(&mut by_sys, or_dash(&sc["system"]), f(&i["weight_lb"]));
        add_to(&mut by_floor, or_dash(&sc["floor"]), f(&i["weight_lb"]));
    }
    let all = total(m.items.iter().filter(|i| cut(i)).map(|i| f(&i["weight_lb"])));
    let line = |head: &str, mut v: Vec<(String, f64)>| {
        v.sort_by_key(|a| nat(&a.0));
        format!("{head}  {}", v.iter().map(|(k, w)| format!("{k} {} lb", fx(*w, 0))).collect::<Vec<_>>().join("   "))
    };
    let mut notes = Vec::new();
    if !by_sys.is_empty() {
        notes.push(line("BY SYSTEM:", by_sys));
    }
    if !by_floor.is_empty() {
        notes.push(line("BY FLOOR:", by_floor));
    }
    notes.push("Weight = each piece's NET area (holes out) x the material's lb / sq ft from the shop standards.".into());
    let n = rows.len();
    Table {
        cols: cols(&[("ITEM", 120.0, "l"), ("FITTING", 96.0, "l"), ("SIZE", 110.0, "l"), ("GA", 26.0, "c"), ("MAT", 44.0, "l"), ("QTY", 34.0, "r"), ("EACH LB", 58.0, "r"), ("TOTAL LB", 62.0, "r"), ("SYSTEM", 90.0, "l"), ("FLOOR", 92.0, "l")]),
        rows,
        notes,
        csv_head: vec!["item", "fitting", "size", "gauge", "material", "qty", "net_sqft", "each_lb", "total_lb", "system", "floor", "drawing", "change_order"],
        csv_rows,
        kpis: kp(&[("ITEMS", n.to_string()), ("WEIGHT", format!("{} lb", fx(all, 0)))]),
        empty: "No fitting was cut.",
    }
}

fn metal_by_gauge(m: &Pack) -> Table {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    for g in &m.metal {
        let v = |k: &str| f(&g[k]);
        rows.push(vec![
            format!("{} ga {}", s(&g["gauge"]), s(&g["short"])),
            s(&g["sheets"]),
            s(&g["pieces"]),
            fx(v("total_sqft"), 1),
            fx(v("total_lb"), 0),
            fx(v("used_sqft"), 1),
            fx(v("used_lb"), 0),
            fx(v("shipped_sqft"), 1),
            fx(v("shipped_lb"), 0),
            fx(v("scrap_sqft"), 1),
            format!("{}%", fx(v("yield_pct"), 0)),
        ]);
        csv_rows.push(["gauge", "material", "sheets", "pieces", "total_sqft", "total_lb", "used_sqft", "used_lb", "shipped_sqft", "shipped_lb", "scrap_sqft", "scrap_lb", "yield_pct", "lb_sqft"].iter().map(|k| g[*k].clone()).collect());
    }
    let sum = |k: &str| total(m.metal.iter().map(|g| f(&g[k])));
    Table {
        cols: cols(&[("GAUGE", 104.0, "l"), ("SHEETS", 50.0, "r"), ("PCS", 40.0, "r"), ("TOTAL SF", 66.0, "r"), ("TOTAL LB", 62.0, "r"), ("USED SF", 62.0, "r"), ("USED LB", 58.0, "r"), ("SHIPPED SF", 72.0, "r"), ("SHIPPED LB", 70.0, "r"), ("SCRAP SF", 64.0, "r"), ("YIELD", 50.0, "r")]),
        rows,
        notes: vec!["TOTAL = metal pulled off the coil (each sheet's length x its width). USED = the pieces' cut outlines. SHIPPED = what leaves the shop: the pieces' net area, holes out. SCRAP = total - used.".into()],
        csv_head: vec!["gauge", "material", "sheets", "pieces", "total_sqft", "total_lb", "used_sqft", "used_lb", "shipped_sqft", "shipped_lb", "scrap_sqft", "scrap_lb", "yield_pct", "lb_per_sqft"],
        csv_rows,
        kpis: kp(&[("TOTAL", format!("{} lb", fx(sum("total_lb"), 0))), ("SHIPPED", format!("{} lb", fx(sum("shipped_lb"), 0))), ("SCRAP", format!("{} sf", fx(sum("scrap_sqft"), 0)))]),
        empty: "Nothing was nested - no metal used.",
    }
}

/// One reinforcing line of an item (its qty included): kind (angle | tie rod | spec),
/// what, length (in, `None` for the spec's words) and count.
#[derive(Clone, Debug, PartialEq)]
pub struct ReinfLine {
    pub kind: String,
    pub what: String,
    pub length: Option<f64>,
    pub count: i64,
}

/// Is the item's `reinforce.angle` off (false, 0, "0", "no", "false")?
fn angle_off(v: Option<&Value>) -> bool {
    match v {
        None => false,
        Some(Value::Bool(b)) => !b,
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::String(t)) => matches!(t.as_str(), "0" | "no" | "false"),
        _ => false,
    }
}

/// An item's reinforcing: its own `reinforce` {spacing, sides, tie_rods, rod_span}
/// (also read from `fit_params`), else the spec's per-side sets, then the reinforcing
/// words the spec engine put on its pieces.
pub fn reinforcing_lines(it: &Item, blanks: &[&Blank]) -> Vec<ReinfLine> {
    let mut out = Vec::new();
    let q = num(it.get("qty")).filter(|x| *x != 0.0).map_or(1, |x| x.trunc() as i64);
    let r = it.get("reinforce").and_then(Value::as_object).or_else(|| it.get("fit_params").and_then(|f| f.get("reinforce")).and_then(Value::as_object));
    let (w, d, l) = (num(it.get("width")), num(it.get("depth")), num(it.get("length")));
    let nz = |v: Option<f64>| v.filter(|x| *x != 0.0);
    let mut line = |kind: &str, what: String, length: Option<f64>, count: i64| out.push(ReinfLine { kind: kind.into(), what, length, count });
    match (r, nz(w), nz(d), nz(l)) {
        (Some(r), Some(w), Some(d), Some(l)) => {
            if let Some(sp) = nz(num(r.get("spacing"))).filter(|x| *x > 0.0) {
                let n = (((l / sp - 1e-9).ceil() as i64) - 1).max(0);
                let sides = r.get("sides").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "all".into()).to_lowercase();
                if n != 0 && !angle_off(r.get("angle")) {
                    if sides == "all" || sides == "width" {
                        line("angle", format!("angle across W at {} on centre", fin(sp)), Some(w), 2 * n * q);
                    }
                    if sides == "all" || sides == "depth" {
                        line("angle", format!("angle across D at {} on centre", fin(sp)), Some(d), 2 * n * q);
                    }
                }
                let rods = num(r.get("tie_rods")).filter(|x| *x != 0.0).map_or(0, |x| x.trunc() as i64);
                if n != 0 && rods != 0 {
                    let by_depth = r.get("rod_span").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "depth".into()).to_lowercase() == "depth";
                    line("tie rod", format!("{rods} per station"), Some(if by_depth { d } else { w }), rods * n * q);
                }
            }
        }
        (Some(_), ..) => {}
        (None, ..) => {
            // the spec's reinforcing, read through the one accessory model - the same
            // sets the shop ticket's accessories count and cut
            for st in accessories::reinforce_from_spec(it) {
                let g = |k: &str| st.get(k).cloned().unwrap_or(Value::Null);
                let sets = (num(Some(&g("sets"))).unwrap_or(0.0) * q as f64 - 1e-9).ceil() as i64;
                if sets <= 0 {
                    continue;
                }
                let side = match g("side").as_str() {
                    Some("width") => "W".to_string(),
                    Some("depth") => "D".to_string(),
                    _ => if truthy(Some(&g("side"))) { s(&g("side")) } else { String::new() },
                };
                let angle = s(&g("angle"));
                let kind = s(&g("kind"));
                if kind == "ring" || (!angle.is_empty() && g("shape") == "oval") {
                    line("angle", format!("{kind} ring class {} {angle}", s(&g("class"))).trim().to_string(), num(Some(&g("perimeter"))), sets);
                } else if !angle.is_empty() {
                    line("angle", format!("{angle} class {} across {side} ({kind})", s(&g("class"))), num(Some(&g("dim"))), 2 * sets);
                }
                let rods = num(Some(&g("rods"))).unwrap_or(0.0);
                let across = num(Some(&g("across"))).unwrap_or(0.0);
                if rods != 0.0 && across != 0.0 {
                    line("tie rod", format!("{} per {kind} set on {side}", rods.trunc() as i64), Some(across), rods.trunc() as i64 * sets);
                }
            }
        }
    }
    let mut words: Vec<String> = Vec::new();
    for b in blanks {
        for w in b.meta.get("reinforcing").and_then(Value::as_array).into_iter().flatten() {
            let w = s(w);
            if !words.contains(&w) {
                words.push(w);
            }
        }
    }
    for w in words {
        line("spec", w, None, q);
    }
    out
}

fn reinforcing(m: &Pack) -> Table {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    let mut tot: Vec<((String, f64), i64)> = Vec::new();
    for i in m.items.iter().filter(|i| cut(i)) {
        let name = s(&i["name"]);
        let sc = &i["scope"];
        for ln in reinforcing_lines(&m.raw_of(&name), m.blanks_of(&name)) {
            let l = ln.length.filter(|x| *x != 0.0);
            rows.push(vec![name.clone(), s(&i["size"]), ln.kind.to_uppercase(), ln.what.clone(), l.map(fin).unwrap_or_default(), ln.count.to_string(), s(&sc["system"])]);
            csv_rows.push(vec![json!(name), i["size"].clone(), json!(ln.kind), json!(ln.what), l.map_or(json!(""), |x| json!(x)), json!(ln.count), sc["system"].clone(), sc["drawing"].clone()]);
            if let Some(l) = l {
                match tot.iter_mut().find(|t| t.0.0 == ln.kind && t.0.1 == l) {
                    Some(t) => t.1 += ln.count,
                    None => tot.push(((ln.kind.clone(), l), ln.count)),
                }
            }
        }
    }
    tot.sort_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)));
    let notes = if tot.is_empty() { Vec::new() } else { vec![format!("CUT TOTALS:  {}", tot.iter().map(|((k, l), n)| format!("{} {}\" x {n}", k.to_uppercase(), fin(*l))).collect::<Vec<_>>().join("   "))] };
    let count = |k: &str| tot.iter().filter(|t| t.0.0 == k).map(|t| t.1).sum::<i64>().to_string();
    Table {
        cols: cols(&[("ITEM", 120.0, "l"), ("SIZE", 110.0, "l"), ("KIND", 64.0, "l"), ("WHAT", 260.0, "l"), ("LENGTH", 66.0, "l"), ("COUNT", 50.0, "r"), ("SYSTEM", 62.0, "l")]),
        kpis: kp(&[("LINES", rows.len().to_string()), ("ANGLE PCS", count("angle")), ("TIE RODS", count("tie rod"))]),
        rows,
        notes,
        csv_head: vec!["item", "size", "kind", "what", "length_in", "count", "system", "drawing"],
        csv_rows,
        empty: "No reinforcing on this job - an item gets it from the spec or from its own reinforce (spacing, sides, tie rods).",
    }
}

/// One elbow's vane set: count, radius of each, blade (the duct depth), angle, the
/// developed length of each, one rail's length.
#[derive(Clone, Debug, PartialEq)]
pub struct VaneSet {
    pub count: i64,
    pub radii: Vec<f64>,
    pub blade: f64,
    pub angle: f64,
    pub developed: Vec<f64>,
    pub rail: f64,
}

/// An elbow's vane set, `None` when it carries none; a count, throat or width the vanes
/// cannot take is refused as the vane maker refuses it.
pub fn vane_sets(it: &Item, std: &Standards) -> Result<Option<VaneSet>, String> {
    let fp = it.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    if !truthy(fp.get("vanes")) {
        return Ok(None);
    }
    let (w, d) = (num(it.get("width")), num(it.get("depth")));
    let cnt = num(fp.get("vane_count")).filter(|x| *x != 0.0).map_or(0, |x| x.trunc() as i64);
    let (Some(w), Some(d)) = (w.filter(|x| *x != 0.0), d.filter(|x| *x != 0.0)) else { return Ok(None) };
    if cnt == 0 {
        return Ok(None);
    }
    let rt = num(fp.get("throat")).filter(|x| *x != 0.0).unwrap_or(0.0);
    let ang = num(fp.get("angle")).filter(|x| *x != 0.0).unwrap_or(90.0);
    if cnt < 1 {
        return Err("vane count must be >= 1".into());
    }
    let radii = vane_positions(rt, w, cnt as usize)?;
    let rail = if it.get("type").map(py_str).as_deref() == Some("elbow_sq_throat_heel") { almostcam_engine::geometry::py_hypot(w, num(fp.get("upper_width")).filter(|x| *x != 0.0).unwrap_or(w)) } else { w };
    let developed = radii.iter().map(|r| r * std.arc_radians(ang)).collect();
    Ok(Some(VaneSet { count: cnt, radii, blade: d, angle: ang, developed, rail }))
}

/// Did the engine cut this elbow's vane blades (VANE-k pieces)? Else the set is bought
/// on rails.
fn vanes_cut(m: &Pack, name: &str) -> bool {
    m.blanks_of(name).iter().any(|b| b.name.contains("VANE"))
}

fn vanes(m: &Pack) -> Result<Table, String> {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    let (mut tv, mut tr) = (0i64, 0i64);
    for i in &m.items {
        let name = s(&i["name"]);
        let Some(vs) = vane_sets(&m.raw_of(&name), m.std)? else { continue };
        let q = int_or_1(&i["qty"]);
        let c = vanes_cut(m, &name);
        rows.push(vec![name.clone(), s(&i["size"]), q.to_string(), vs.count.to_string(), (vs.count * q).to_string(), fin(vs.blade), vs.radii.iter().map(|r| fin(*r)).collect::<Vec<_>>().join(", "), fin(vs.rail), (2 * q).to_string(), if c { "CUT" } else { "BUY" }.into()]);
        for (k, (r, dl)) in vs.radii.iter().zip(&vs.developed).enumerate() {
            csv_rows.push(vec![json!(name), i["size"].clone(), json!(q), json!(k + 1), json!(py_round(*r, 4)), json!(vs.blade), json!(py_round(*dl, 4)), json!(py_round(vs.rail, 4)), json!(2 * q), json!(if c { "cut" } else { "buy" })]);
        }
        tv += vs.count * q;
        tr += 2 * q;
    }
    Ok(Table {
        cols: cols(&[("ITEM", 110.0, "l"), ("SIZE", 100.0, "l"), ("QTY", 34.0, "r"), ("VANES", 44.0, "r"), ("TOTAL", 44.0, "r"), ("BLADE", 56.0, "l"), ("RADII", 196.0, "l"), ("RAIL", 56.0, "l"), ("RAILS", 44.0, "r"), ("", 48.0, "c")]),
        notes: if rows.is_empty() { Vec::new() } else { vec!["BLADE = the vane's length between the cheeks (the duct depth); RAIL = one runner's length; two rails per elbow.".into()] },
        kpis: kp(&[("ELBOWS", rows.len().to_string()), ("VANES", tv.to_string()), ("RAILS", tr.to_string())]),
        rows,
        csv_head: vec!["item", "size", "qty", "vane", "radius_in", "blade_in", "developed_in", "rail_in", "rails", "cut_or_buy"],
        csv_rows,
        empty: "No elbow on this job carries turning vanes.",
    })
}

fn bought_out(m: &Pack) -> Result<Table, String> {
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    let mut add = |what: String, size: String, qty: Value, unit: String, why: String, item: String| {
        rows.push(vec![what.clone(), size.clone(), s(&qty), unit.clone(), item.clone(), why.clone()]);
        csv_rows.push(vec![json!(what), json!(size), qty, json!(unit), json!(item), json!(why)]);
    };
    for i in &m.items {
        let name = s(&i["name"]);
        if truthy(Some(&i["buyout"])) {
            add(s(&i["fitting"]), s(&i["size"]), i["qty"].clone(), "ea".into(), "marked BOUGHT OUT - not cut".into(), name.clone());
        }
        let vs = if cut(i) { vane_sets(&m.raw_of(&name), m.std)? } else { None };
        if let Some(vs) = vs.filter(|_| !vanes_cut(m, &name)) {
            add("Turning vane set on rails".into(), format!("{} rail, {} vanes x {}", fin(vs.rail), vs.count, fin(vs.blade)), json!(int_or_1(&i["qty"])), "set".into(), "vanes on rails".into(), name.clone());
        }
    }
    for k in ["tdc", "tdf"] {
        let c = &m.base["corners"][k];
        if truthy(Some(c)) {
            add(format!("{} corner", k.to_uppercase()), String::new(), c.clone(), "ea".into(), "4 per connector end".into(), String::new());
        }
    }
    for p in m.job.get("purchased").and_then(Value::as_array).into_iter().flatten() {
        let Some(p) = p.as_object().filter(|p| truthy(p.get("name"))) else { continue };
        let or = |k: &str, d: &str| p.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| d.into());
        add(s(&p["name"]), or("size", ""), p.get("qty").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!(1)), or("unit", "ea"), or("note", "typed on the job"), String::new());
    }
    Ok(Table {
        cols: cols(&[("WHAT", 170.0, "l"), ("SIZE", 180.0, "l"), ("QTY", 44.0, "r"), ("UNIT", 40.0, "l"), ("ITEM", 120.0, "l"), ("WHY", 178.0, "l")]),
        kpis: kp(&[("LINES", rows.len().to_string())]),
        rows,
        notes: Vec::new(),
        csv_head: vec!["what", "size", "qty", "unit", "item", "why"],
        csv_rows,
        empty: "Nothing on this job is bought out.",
    })
}

fn change_order(m: &Pack) -> Table {
    let tagged: Vec<(Map<String, Value>, &Value)> = m
        .items
        .iter()
        .filter(|i| truthy(Some(&i["scope"]["change_order"])))
        .map(|i| {
            let mut o = i.as_object().cloned().unwrap_or_default();
            o.insert("change_order".into(), i["scope"]["change_order"].clone());
            (o, i)
        })
        .collect();
    let groups = scopes::group_items(&tagged, "change_order").unwrap_or_default();
    let mut rows = Vec::new();
    let mut csv_rows = Vec::new();
    let mut notes = Vec::new();
    for (co, its) in &groups {
        let lb = total(its.iter().map(|i| f(&i["weight_lb"])));
        let pcs: i64 = its.iter().map(|i| int_of(&i["pieces"])).sum();
        let nc = its.iter().filter(|i| i["status"] == "not cut").count();
        let bo = its.iter().filter(|i| i["status"] == "bought out").count();
        let mut n = format!("{co}: {} item(s), {pcs} piece(s), {} lb", its.len(), fx(lb, 0));
        if nc > 0 {
            n.push_str(&format!(", {nc} NOT CUT"));
        }
        if bo > 0 {
            n.push_str(&format!(", {bo} bought out"));
        }
        notes.push(n);
        for i in its {
            let sc = &i["scope"];
            rows.push(vec![co.clone(), s(&i["name"]), s(&i["fitting"]), s(&i["size"]), s(&i["qty"]), s(&i["pieces"]), fx(f(&i["weight_lb"]), 1), s(&sc["drawing"]), s(&sc["system"]), if cut(i) { "cut".into() } else { s(&i["status"]).to_uppercase() }]);
            csv_rows.push(vec![json!(co), i["name"].clone(), i["fitting"].clone(), i["size"].clone(), i["gauge"].clone(), i["material"].clone(), i["qty"].clone(), i["pieces"].clone(), i["weight_lb"].clone(), sc["drawing"].clone(), sc["floor"].clone(), sc["system"].clone(), i["status"].clone(), i.get("reason").cloned().unwrap_or(json!(""))]);
        }
    }
    let lb = total(rows.iter().map(|r| r[6].parse::<f64>().unwrap_or(0.0)));
    Table {
        cols: cols(&[("CO", 70.0, "l"), ("ITEM", 120.0, "l"), ("FITTING", 96.0, "l"), ("SIZE", 110.0, "l"), ("QTY", 34.0, "r"), ("PCS", 34.0, "r"), ("LB", 50.0, "r"), ("DRAWING", 76.0, "l"), ("SYSTEM", 76.0, "l"), ("", 66.0, "l")]),
        kpis: kp(&[("CHANGE ORDERS", groups.len().to_string()), ("ITEMS", rows.len().to_string()), ("WEIGHT", format!("{} lb", fx(lb, 0)))]),
        rows,
        notes,
        csv_head: vec!["change_order", "item", "fitting", "size", "gauge", "material", "qty", "pieces", "weight_lb", "drawing", "floor", "system", "status", "why_not_cut"],
        csv_rows,
        empty: "No item carries a change order tag.",
    }
}

/// One of the eight lists.
pub fn list(m: &Pack, kind: &str) -> Result<Table, String> {
    match kind {
        "sheet_cut_list" => Ok(sheet_cut_list(m)),
        "fitting_count" => Ok(fitting_count(m)),
        "fitting_weight" => Ok(fitting_weight(m)),
        "metal_by_gauge" => Ok(metal_by_gauge(m)),
        "reinforcing" => Ok(reinforcing(m)),
        "vanes" => vanes(m),
        "bought_out" => bought_out(m),
        "change_order" => Ok(change_order(m)),
        _ => Err(format!("{kind} is not a list of the report pack")),
    }
}

/// A list as CSV text: the title line, its heading, its rows and each note after an
/// empty line.
pub fn csv_text_of(m: &Pack, kind: &str) -> Result<String, String> {
    let t = list(m, kind)?;
    let b = &m.base;
    let mut head = title(kind).to_lowercase();
    if let Some(c) = head.get(..1) {
        head = c.to_uppercase() + &head[1..];
    }
    let mut rows: Vec<Vec<Value>> = vec![vec![json!(head), json!(format!("job {}", s(&b["job"]))), b["proj"].clone(), b["date"].clone()], vec![], t.csv_head.iter().map(|h| json!(h)).collect()];
    rows.extend(t.csv_rows);
    for n in t.notes {
        rows.push(vec![]);
        rows.push(vec![json!(n)]);
    }
    Ok(csv_text(&rows))
}

/// Draws one list under the header; the y below it.
fn table(doc: &mut Doc, b: &Value, title: &str, t: &Table, y: f64) -> f64 {
    let tw: f64 = t.cols.iter().map(|c| c.1).sum();
    let scale = 1f64.min((PW - 2.0 * MX) / tw);
    let cols: Vec<Col> = t.cols.iter().map(|(n, w, a)| (n.clone(), w * scale, *a)).collect();
    let total_w: f64 = cols.iter().map(|c| c.1).sum();
    let mut y = y;
    if !t.kpis.is_empty() {
        y = kpis(doc, y, &t.kpis);
    }
    if t.rows.is_empty() {
        doc.text(MX, y + 16.0, t.empty, 12.0, true, GREY, Anchor::L);
        y += 28.0;
    } else {
        y = table_head(doc, y, &cols, 9.0);
        let size = 10.0;
        for (k, row) in t.rows.iter().enumerate() {
            let lines: Vec<Vec<String>> = cols.iter().zip(row).enumerate().map(|(j, ((_, w, _), txt))| wrap_text(txt, w - 8.0, size, j == 0, 2)).collect();
            let h = 6.0 + lines.iter().map(Vec::len).max().unwrap_or(0) as f64 * 12.0;
            if y + h > crate::report_pdf::BOTTOM {
                doc.new_page();
                y = cont_header(doc, b, title);
                y = table_head(doc, y, &cols, 9.0);
            }
            if k % 2 == 1 {
                doc.fill(MX, y, total_w, h, STRIPE);
            }
            let mut x = MX;
            for (j, ((_, w, al), ls)) in cols.iter().zip(&lines).enumerate() {
                for (li, ln) in ls.iter().enumerate() {
                    let yy = y + 13.0 + li as f64 * 12.0;
                    match al {
                        Anchor::R => doc.text(x + w - 4.0, yy, ln, size, j == 0, INK, Anchor::R),
                        Anchor::C => doc.text(x + w / 2.0, yy, ln, size, j == 0, INK, Anchor::C),
                        Anchor::L => doc.text(x + 4.0, yy, ln, size, j == 0, INK, Anchor::L),
                    }
                }
                x += w;
            }
            y += h;
        }
        doc.line(MX, y, MX + total_w, y, RULE, 0.5);
        y += 10.0;
    }
    for n in &t.notes {
        for ln in wrap_text(n, PW - 2.0 * MX, 10.0, false, 4) {
            if y + 14.0 > crate::report_pdf::BOTTOM {
                doc.new_page();
                y = cont_header(doc, b, title);
            }
            doc.text(MX, y + 10.0, &ln, 10.0, false, INK, Anchor::L);
            y += 13.5;
        }
    }
    y
}

/// The lists' pages, each list on a page of its own, and the footer's name for them.
pub fn pdf_doc(m: &Pack, kinds: &[&str]) -> Result<(Doc, String), String> {
    let mut doc = Doc::default();
    for (n, kind) in kinds.iter().enumerate() {
        if n > 0 {
            doc.new_page();
        }
        let t = list(m, kind)?;
        let y = header(&mut doc, &m.base, title(kind));
        table(&mut doc, &m.base, title(kind), &t, y);
    }
    let label = if kinds.len() > 1 { title("pack") } else { title(kinds[0]) }.to_lowercase();
    Ok((doc, crate::report_pdf::footer(&m.base, &label)))
}

/// A list, or the whole pack ("pack"), as a file: `<job>-<kind>.pdf` / `.csv` (the CSV
/// with the UTF-8 byte-order mark; the pack's CSV is every list's, one after another).
pub fn write(m: &Pack, kind: &str, fmt: &str) -> Result<ReportFile, String> {
    check_kind(kind, fmt)?;
    if kind != "pack" && !PACK_KINDS.contains(&kind) {
        return Err(format!("report kind must be one of {}, not {}", crate::report_pdf::KINDS.join(", "), crate::report_pdf::py_repr_str(kind)));
    }
    let kinds: Vec<&str> = if kind == "pack" { PACK_KINDS.to_vec() } else { vec![kind] };
    let file = format!("{}-{}.{fmt}", almostcam_post::programs::safe_file_stem(&s(&m.base["job"])), kind.replace('_', "-"));
    let (bytes, pages) = if fmt == "csv" {
        let texts = kinds.iter().map(|k| csv_text_of(m, k)).collect::<Result<Vec<_>, _>>()?;
        (csv_file(&texts.join("\r\n")), None)
    } else {
        let (doc, footer) = pdf_doc(m, &kinds)?;
        (crate::pdf::assemble(&doc.objects(Some(&footer))), Some(doc.pages.len()))
    };
    Ok(ReportFile { file, bytes, kind: kind.into(), format: fmt.into(), pages })
}

/// Any report kind of a job's run as a file: the shop ticket and the cut list off the
/// ticket's model, the pack's lists off `build`.
pub fn report(job: &Map<String, Value>, std: &Standards, run: &JobRun, inp: &ReportInputs, kind: &str, fmt: &str) -> Result<ReportFile, String> {
    check_kind(kind, fmt)?;
    if matches!(kind, "shop_ticket" | "cut_list") {
        let mut j = job.clone();
        j.remove("only");
        return crate::report_pdf::write_report(&build_model(&j, std, run, inp), kind, fmt);
    }
    write(&build(job, std, run, inp), kind, fmt)
}
