//! Accessories: what a job needs beside the metal, in one model, two views.
//!
//! COUNTS ([`rollup`]) - connector hardware from the library (`ends.<key>.accessories`,
//! `count` items per connector end, `perimeter` items per foot of the end's perimeter;
//! hardware serving a whole joint is entered half per mating end), each connector's
//! `cost` / `labor_min` per end and each seam's `cost_per_ft` / `labor_min_per_ft`; and
//! the spec engine's reinforcing (rings and their attachments, angles by the foot, tie
//! rods), or an item's own `reinforce` entry, which wins over the spec.
//!
//! CUT LIST ([`job_cuts`], [`cut_lists`]) - what is cut from stick stock, packed by
//! [`crate::stock_1d`]: Slip & Drive cleats (drives on the blanks' drive pair, slips on
//! the other), flange cleats, angle frames, reinforcing angle (spec angles grouped by
//! size, kind `angle:<size>`) and tie rods, vane rails, and accessories typed on an item
//! or the job. The stock of each kind is `accessories.kinds.<kind>`; the neutral
//! standards ship none, so a kind with no stock says so by name. Estimating and
//! shop-ticket data only: nothing here touches a cut.

use crate::blank::Blank;
use crate::job::{Item, default_item_name, validate_item};
use crate::nest::py_round;
use crate::pipeline::py_str;
use crate::run::JobRun;
use crate::specs::{self, py_float};
use crate::standards::{Standards, truthy};
use serde_json::{Map, Value, json};

/// The stick kinds in the order the cut list prints them.
pub const KIND_ORDER: &[&str] = &["drive_cleat", "slip_cleat", "tdc_cleat", "angle", "tie_rod", "vane_rail"];
const SD: &[&str] = &["s_and_drive", "drive", "s_slip"];
const TD: &[&str] = &["tdc", "tdf"];

/// Rectangular items whose connector ends are counted (cleats, corners).
pub const RECT_END_TYPES: &[&str] = &["straight_rect", "transition_rect", "radius_elbow", "elbow_sq_throat_heel", "ogee_offset", "offset_pinwheel", "tee_rect", "cross_rect", "drop_cheek_elbow"];

/// A finite number, else 0.
pub fn num(v: Option<&Value>) -> f64 {
    v.and_then(py_float).filter(|x| x.is_finite()).unwrap_or(0.0)
}

/// A finite number, or None.
pub fn num_or_none(v: Option<&Value>) -> Option<f64> {
    v.and_then(py_float).filter(|x| x.is_finite())
}

/// `(end key, W, D)` for the two ends of a rectangular duct item; none for round work
/// (no cleats, no corners to count).
pub fn rect_openings(it: &Item) -> Vec<(String, f64, f64)> {
    let typ = it.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into());
    if !RECT_END_TYPES.contains(&typ.as_str()) {
        return vec![];
    }
    let fp = it.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let (Some(w), Some(d)) = (num_or_none(it.get("width")).filter(|x| *x != 0.0), num_or_none(it.get("depth")).filter(|x| *x != 0.0)) else { return vec![] };
    let nz = |v: Option<&Value>| num_or_none(v).filter(|x| *x != 0.0);
    let (w2, d2) = match typ.as_str() {
        "transition_rect" => (nz(it.get("width2")).unwrap_or(w), nz(it.get("depth2")).unwrap_or(d)),
        "elbow_sq_throat_heel" => (nz(fp.get("upper_width")).unwrap_or(w), d),
        "drop_cheek_elbow" => (nz(it.get("width_b")).unwrap_or(w), d),
        _ => (w, d),
    };
    let end = |k: &str| it.get(k).filter(|v| truthy(Some(v))).or_else(|| it.get("end").filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_else(|| "s_and_drive".into());
    vec![(end("end_a"), w, d), (end("end_b"), w2, d2)]
}

/// The perimeter of each connector end, A and B.
pub fn end_perimeters(item: &Item) -> Map<String, Value> {
    let mut out = Map::new();
    for op in specs::openings(item) {
        if matches!(op.end, "A" | "B") && !out.contains_key(op.end) {
            out.insert(op.end.into(), json!(specs::perimeter(&op)));
        }
    }
    if let (Some(a), false) = (out.get("A").cloned(), out.contains_key("B")) {
        out.insert("B".into(), a);
    }
    out
}

// --- the one reading of the spec's reinforcing --------------------------------------

/// The spec engine's per-side reinforcing (`item._auto`) as per-side entries: side, dim,
/// across (the other dimension - a tie rod's span), perimeter, shape, end, spec, kind
/// (joint | inter | ring), sets, angle, class, rods (per set), attach (rings). Joint
/// reinforcing is half per mating end: an opening that serves both ends of the item is
/// one set, an opening at one end half a set.
pub fn reinforce_from_spec(item: &Item) -> Vec<Map<String, Value>> {
    let mut out = Vec::new();
    let Some(rep) = item.get(specs::REPORT_KEY).and_then(Value::as_object) else { return out };
    let spec = rep.get("spec").and_then(|s| s.get("label")).filter(|v| truthy(Some(v))).cloned().unwrap_or(json!("spec"));
    let ops = specs::openings(item);
    let has_b = ops.iter().any(|o| o.end == "B");
    let mut dims: Vec<(&str, Vec<f64>)> = Vec::new();
    for o in &ops {
        match dims.iter_mut().find(|d| d.0 == o.end) {
            Some(d) => d.1 = o.dims.clone(),
            None => dims.push((o.end, o.dims.clone())),
        }
    }
    for e in rep.get("reinforcing").and_then(Value::as_array).into_iter().flatten() {
        let Some(e) = e.as_object() else { continue };
        let dim = num(e.get("dim"));
        let end = e.get("end").and_then(Value::as_str).unwrap_or("");
        let od = dims.iter().find(|d| d.0 == end).map(|d| d.1.clone()).unwrap_or_default();
        let shape = e.get("shape").and_then(Value::as_str);
        let across = match shape {
            Some("rect") if od.len() == 2 => {
                if e.get("side").and_then(Value::as_str) == Some("width") { od[1] } else { od[0] }
            }
            Some("oval") if od.len() == 2 => od[1],
            _ => 0.0,
        };
        let mut base = Map::new();
        for (k, v) in [
            ("side", e.get("side").cloned().unwrap_or(Value::Null)),
            ("dim", json!(dim)),
            ("across", json!(across)),
            ("perimeter", json!(num(e.get("perimeter")))),
            ("shape", e.get("shape").cloned().unwrap_or(Value::Null)),
            ("end", e.get("end").cloned().unwrap_or(Value::Null)),
            ("spec", spec.clone()),
        ] {
            base.insert(k.into(), v);
        }
        let with = |extra: Value| {
            let mut m = base.clone();
            if let Some(x) = extra.as_object() {
                m.extend(x.clone());
            }
            m
        };
        let empty = Map::new();
        let i = e.get("inter").and_then(Value::as_object).unwrap_or(&empty);
        let word = |v: Option<&Value>| v.filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
        if truthy(i.get("ring")) {
            out.push(with(json!({"kind": "ring", "sets": num(i.get("sets")), "angle": word(i.get("angle")), "class": i.get("class").cloned().unwrap_or(Value::Null), "rods": 0, "attach": num(i.get("attach"))})));
            continue;
        }
        let j = e.get("joint").and_then(Value::as_object).unwrap_or(&empty);
        if truthy(j.get("class")) {
            let ends = if end == "A" && !has_b { 2.0 } else { 1.0 };
            out.push(with(json!({"kind": "joint", "sets": 0.5 * ends, "angle": word(j.get("angle")), "class": j["class"], "rods": num(j.get("rods"))})));
        }
        if truthy(i.get("class")) && num(i.get("sets")) > 0.0 {
            out.push(with(json!({"kind": "inter", "sets": num(i.get("sets")), "angle": word(i.get("angle")), "class": i["class"], "rods": num(i.get("rods"))})));
        }
    }
    out
}

/// An item's own reinforcing entry (`reinforce` or `fit_params.reinforce`), when given.
pub fn hand_reinforce(it: &Item) -> Option<Map<String, Value>> {
    let r = match it.get("reinforce") {
        Some(Value::Object(o)) => Some(o.clone()),
        _ => it.get("fit_params").and_then(|f| f.get("reinforce")).and_then(Value::as_object).cloned(),
    };
    r.filter(|r| !r.is_empty())
}

fn angle_on(r: &Map<String, Value>) -> bool {
    match r.get("angle") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !matches!(s.as_str(), "0" | "no" | "false"),
        _ => true,
    }
}

/// What one piece's reinforcing takes, as count lines (name, unit, qty, from): rings and
/// their attachments (ea), angles by the foot (a rectangular side's two faces, an oval's
/// or round's girth), tie rods (ea). A hand entry is counted as the cut list cuts it.
pub fn reinforcing_lines(item: &Item) -> Vec<(String, String, f64, Value)> {
    let mut out = Vec::new();
    if let Some(r) = hand_reinforce(item) {
        let (w, d, l) = (num(item.get("width")), num(item.get("depth")), num(item.get("length")));
        let sp = num(r.get("spacing"));
        if w != 0.0 && d != 0.0 && l != 0.0 && sp > 0.0 {
            let n = 0.max((l / sp - 1e-9).ceil() as i64 - 1);
            let sides = r.get("sides").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "all".into()).to_lowercase();
            if n != 0 && angle_on(&r) {
                let run = if matches!(sides.as_str(), "all" | "width") { 2.0 * w } else { 0.0 } + if matches!(sides.as_str(), "all" | "depth") { 2.0 * d } else { 0.0 };
                if run != 0.0 {
                    out.push(("Reinforcing angle (by hand)".into(), "ft".into(), n as f64 * run / 12.0, json!("item")));
                }
            }
            let rods = num(r.get("tie_rods")) as i64;
            if n != 0 && rods != 0 {
                out.push(("Tie rod".into(), "ea".into(), (n * rods) as f64, json!("item")));
            }
        }
        return out;
    }
    for s in reinforce_from_spec(item) {
        let n = num(s.get("sets"));
        if n <= 0.0 {
            continue;
        }
        let spec = s["spec"].clone();
        let angle = s["angle"].as_str().unwrap_or("").to_string();
        let class = py_str(&s["class"]);
        if s["kind"] == "ring" {
            out.push((format!("Stiffener ring class {class} {angle}").trim().to_string(), "ea".into(), n, spec.clone()));
            let attach = num(s.get("attach"));
            if attach != 0.0 {
                out.push(("Ring attachment (screw / rivet / tack)".into(), "ea".into(), n * attach, spec));
            }
            continue;
        }
        let run = if matches!(s["shape"].as_str(), Some("oval" | "round")) { num(s.get("perimeter")) } else { 2.0 * num(s.get("dim")) };
        if !angle.is_empty() {
            out.push((format!("Angle {angle} (class {class})"), "ft".into(), n * run / 12.0, spec.clone()));
        }
        let rods = num(s.get("rods"));
        if rods != 0.0 {
            out.push(("Tie rod".into(), "ea".into(), n * rods, spec));
        }
    }
    out
}

/// Count lines by (name, unit), in the order first seen.
type Lines = Vec<((String, String), Map<String, Value>)>;

/// Accessory totals of the items (already resolved): `{lines: [{name, unit, qty, cost,
/// from}], conn_ends: {key: ends}, cost, labor_min}`.
pub fn rollup(items: &[Item], std: &Standards) -> Value {
    let ends = std.block("ends");
    let seams = std.block("seams");
    let mut lines: Lines = Vec::new();
    let mut conn_ends = Map::new();
    let (mut cost, mut labor) = (0.0, 0.0);
    fn line<'a>(lines: &'a mut Lines, name: &str, unit: &str) -> &'a mut Map<String, Value> {
        let k = (name.to_string(), unit.to_string());
        let i = match lines.iter().position(|l| l.0 == k) {
            Some(i) => i,
            None => {
                let mut m = Map::new();
                m.insert("name".into(), json!(name));
                m.insert("unit".into(), json!(unit));
                m.insert("qty".into(), json!(0.0));
                m.insert("cost".into(), json!(0.0));
                m.insert("from".into(), json!([]));
                lines.push((k, m));
                lines.len() - 1
            }
        };
        &mut lines[i].1
    }
    fn add_from(m: &mut Map<String, Value>, v: Value) {
        let f = m.get_mut("from").and_then(Value::as_array_mut).unwrap();
        if !f.contains(&v) {
            f.push(v);
        }
    }
    let bump = |m: &mut Map<String, Value>, k: &str, by: f64| {
        let v = m[k].as_f64().unwrap_or(0.0) + by;
        m.insert(k.into(), json!(v));
    };
    for it in items {
        let qty = 1.max({
            let q = num(it.get("qty")) as i64;
            if q == 0 { 1 } else { q }
        }) as f64;
        let per = end_perimeters(it);
        for (end, fld) in [("A", "end_a"), ("B", "end_b")] {
            let key = it.get(fld).filter(|v| truthy(Some(v))).or_else(|| if fld == "end_a" { it.get("end") } else { None });
            let Some(key) = key.and_then(Value::as_str).filter(|k| !specs::is_auto(Some(&json!(k)))) else { continue };
            let Some(e) = ends.get(key).and_then(Value::as_object) else { continue };
            let n0 = conn_ends.get(key).and_then(Value::as_i64).unwrap_or(0);
            conn_ends.insert(key.into(), json!(n0 + qty as i64));
            cost += num(e.get("cost")) * qty;
            labor += num(e.get("labor_min")) * qty;
            let p_ft = per.get(end).and_then(Value::as_f64).unwrap_or(0.0) / 12.0;
            for acc in e.get("accessories").and_then(Value::as_array).into_iter().flatten() {
                let Some(acc) = acc.as_object().filter(|a| truthy(a.get("name"))) else { continue };
                let how = acc.get("per").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "count".into());
                let n = num(acc.get("qty")) * qty * if how == "perimeter" { p_ft } else { 1.0 };
                if n <= 0.0 {
                    continue;
                }
                let unit = acc.get("unit").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| if how == "perimeter" { "ft".into() } else { "ea".into() });
                let m = line(&mut lines, &py_str(&acc["name"]), &unit);
                bump(m, "qty", n);
                bump(m, "cost", n * num(acc.get("cost")));
                add_from(m, e.get("label").cloned().unwrap_or_else(|| json!(key)));
            }
        }
        for (name, unit, n, frm) in reinforcing_lines(it) {
            let m = line(&mut lines, &name, &unit);
            bump(m, "qty", n * qty);
            add_from(m, frm);
        }
        if let Some(s) = it.get("seam").and_then(Value::as_str).and_then(|k| seams.get(k)).and_then(Value::as_object)
            && (num(s.get("cost_per_ft")) != 0.0 || num(s.get("labor_min_per_ft")) != 0.0)
        {
            let l = num(it.get("length")) / 12.0;
            let con = it.get("construction").and_then(Value::as_str);
            let n_seams = match con {
                Some("four_panel") => 4.0,
                Some("one_piece") => 1.0,
                _ => 2.0,
            };
            cost += num(s.get("cost_per_ft")) * l * n_seams * qty;
            labor += num(s.get("labor_min_per_ft")) * l * n_seams * qty;
        }
    }
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for (_, mut ln) in lines {
        let c = ln["cost"].as_f64().unwrap_or(0.0) + 0.0;
        cost += c;
        let q = ln["qty"].as_f64().unwrap_or(0.0);
        let qv = if ln["unit"] != "ea" { json!(py_round(q, 2)) } else { json!((q - 1e-9).ceil() as i64) };
        ln.insert("qty".into(), qv);
        ln.insert("cost".into(), json!(py_round(c, 2)));
        out.push(ln);
    }
    out.sort_by_key(|l| l["name"].as_str().unwrap_or("").to_lowercase());
    json!({"lines": out, "conn_ends": conn_ends, "cost": py_round(cost, 2), "labor_min": py_round(labor, 1)})
}

// --- the cut list (stick stock) ----------------------------------------------------------

/// The cuts of every item the run cut, by kind, in the order the items give them.
pub fn job_cuts(job: &Map<String, Value>, run: &JobRun, std: &Standards) -> Vec<(String, Vec<(f64, String)>)> {
    let cfg = std.block("accessories");
    let both = cfg.get("cleat_ends").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "both".into()).to_lowercase() != "a";
    let mut by_item: Vec<(String, Vec<&Blank>)> = Vec::new();
    for b in &run.blanks {
        if truthy(b.meta.get("filler")) {
            continue;
        }
        let nm = b.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default();
        match by_item.iter_mut().find(|x| x.0 == nm) {
            Some(x) => x.1.push(b),
            None => by_item.push((nm, vec![b])),
        }
    }
    let mut out: Vec<(String, Vec<(f64, String)>)> = Vec::new();
    let mut add = |kind: &str, length: Option<f64>, label: String, n: i64| {
        let Some(l) = length.filter(|l| *l > 0.0) else { return };
        let i = match out.iter().position(|x| x.0 == kind) {
            Some(i) => i,
            None => {
                out.push((kind.to_string(), Vec::new()));
                out.len() - 1
            }
        };
        for _ in 0..n.max(0) {
            out[i].1.push((l, label.clone()));
        }
    };
    let empty = Vec::new();
    let items = job.get("items").and_then(Value::as_array).unwrap_or(&empty);
    for (idx, raw) in items.iter().enumerate() {
        let Some(rawo) = raw.as_object() else { continue };
        let Ok((it, _)) = specs::resolve_item(rawo, std, Some(job)) else { continue };
        let Ok(it) = validate_item(&it, std) else { continue };
        let name = it.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| default_item_name(idx));
        let Some(bl) = by_item.iter().find(|x| x.0 == name).map(|x| &x.1).filter(|b| !b.is_empty()) else { continue };
        let q = num_or_none(it.get("qty")).filter(|q| *q >= 1.0).map(|q| q as i64).unwrap_or(1);
        let drive_on = bl[0].meta.get("drive_on").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
        for (k, (end, w, d)) in rect_openings(&it).into_iter().enumerate() {
            if k == 1 && !both && SD.contains(&end.as_str()) {
                continue;
            }
            let side = if k == 0 { "A" } else { "B" };
            if SD.contains(&end.as_str()) {
                let (drv, slp) = if drive_on == "depth" { (d, w) } else { (w, d) };
                add("drive_cleat", Some(drv), format!("{name} {side} DRIVE"), 2 * q);
                add("slip_cleat", Some(slp), format!("{name} {side} SLIP"), 2 * q);
            } else if TD.contains(&end.as_str()) {
                let up = end.to_uppercase();
                add("tdc_cleat", Some(w), format!("{name} {side} {up} W"), 2 * q);
                add("tdc_cleat", Some(d), format!("{name} {side} {up} D"), 2 * q);
            } else if end == "flange_angle" {
                add("angle", Some(w), format!("{name} {side} FRAME W"), 2 * q);
                add("angle", Some(d), format!("{name} {side} FRAME D"), 2 * q);
            }
        }
        let r = hand_reinforce(&it);
        let nz = |k: &str| num_or_none(it.get(k)).filter(|x| *x != 0.0);
        let (w, d, l) = (nz("width"), nz("depth"), nz("length"));
        if let (Some(r), Some(w), Some(d), Some(l)) = (&r, w, d, l) {
            if let Some(sp) = num_or_none(r.get("spacing")).filter(|s| *s > 0.0) {
                let n = 0.max((l / sp - 1e-9).ceil() as i64 - 1);
                let sides = r.get("sides").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "all".into()).to_lowercase();
                if angle_on(r) {
                    if matches!(sides.as_str(), "all" | "width") {
                        add("angle", Some(w), format!("{name} REINF W"), 2 * n * q);
                    }
                    if matches!(sides.as_str(), "all" | "depth") {
                        add("angle", Some(d), format!("{name} REINF D"), 2 * n * q);
                    }
                }
                let rods = num_or_none(r.get("tie_rods")).filter(|x| *x != 0.0).unwrap_or(0.0) as i64;
                let depth = r.get("rod_span").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "depth".into()).to_lowercase() == "depth";
                add("tie_rod", Some(if depth { d } else { w }), format!("{name} TIE ROD"), rods * n * q);
            }
        } else if r.is_none() {
            for s in reinforce_from_spec(&it) {
                let sets = (num(s.get("sets")) * q as f64 - 1e-9).ceil() as i64;
                if sets <= 0 {
                    continue;
                }
                let angle = s["angle"].as_str().unwrap_or("").to_string();
                let kind = if angle.is_empty() { "angle".to_string() } else { format!("angle:{angle}") };
                let what = match s["kind"].as_str() {
                    Some("joint") => "JOINT",
                    Some("inter") => "REINF",
                    _ => "RING",
                };
                let side = match s["side"].as_str() {
                    Some("width") => "W".to_string(),
                    Some("depth") => "D".to_string(),
                    _ => s.get("side").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default().to_uppercase(),
                };
                let class = py_str(&s["class"]);
                if s["kind"] == "ring" || (!angle.is_empty() && s["shape"] == "oval") {
                    add(&kind, Some(num(s.get("perimeter"))), format!("{name} {what} {side} {class}"), sets);
                } else if !angle.is_empty() {
                    add(&kind, Some(num(s.get("dim"))), format!("{name} {what} {side} {class}"), 2 * sets);
                }
                let (rods, across) = (num(s.get("rods")), num(s.get("across")));
                if rods != 0.0 && across != 0.0 {
                    add("tie_rod", Some(across), format!("{name} TIE ROD {side}"), rods as i64 * sets);
                }
            }
        }
        let fp = it.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
        if truthy(fp.get("vanes"))
            && let Some(w) = w
        {
            let rail = if it.get("type").and_then(Value::as_str) == Some("elbow_sq_throat_heel") {
                let w2 = num_or_none(fp.get("upper_width")).filter(|x| *x != 0.0).unwrap_or(w);
                crate::geometry::py_hypot(w, w2)
            } else {
                w
            };
            add("vane_rail", Some(rail), format!("{name} VANE RAIL"), 2 * q);
        }
        let typed = it.get("accessories").filter(|v| truthy(Some(v))).or_else(|| rawo.get("accessories").filter(|v| truthy(Some(v))));
        for a in typed.and_then(Value::as_array).into_iter().flatten() {
            let Some(a) = a.as_object().filter(|a| truthy(a.get("kind"))) else { continue };
            let kind = py_str(&a["kind"]);
            let label = a.get("label").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| format!("{name} {kind}").to_uppercase());
            let n = num_or_none(a.get("qty")).filter(|x| *x != 0.0).unwrap_or(1.0) as i64;
            add(&kind, num_or_none(a.get("length")), label, n * q);
        }
    }
    for a in job.get("accessories").and_then(Value::as_array).into_iter().flatten() {
        let Some(a) = a.as_object().filter(|a| truthy(a.get("kind"))) else { continue };
        let kind = py_str(&a["kind"]);
        let label = a.get("label").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| kind.to_uppercase());
        let n = num_or_none(a.get("qty")).filter(|x| *x != 0.0).unwrap_or(1.0) as i64;
        add(&kind, num_or_none(a.get("length")), label, n);
    }
    out
}

/// The accessory cut lists: `[{kind, label, cuts, plan | error}]` in [`KIND_ORDER`], then
/// any other kind the job named.
pub fn cut_lists(job: &Map<String, Value>, run: &JobRun, std: &Standards) -> Vec<Value> {
    let cfg = std.block("accessories");
    let empty = Map::new();
    let kinds = cfg.get("kinds").and_then(Value::as_object).unwrap_or(&empty);
    let mut cuts = job_cuts(job, run, std);
    let rank = |k: &str| {
        let base = k.split(':').next().unwrap_or(k);
        (KIND_ORDER.iter().position(|x| *x == base).unwrap_or(KIND_ORDER.len()), k.to_string())
    };
    cuts.sort_by_key(|a| rank(&a.0));
    let mut out = Vec::new();
    for (k, list) in cuts {
        let mut kc = kinds.get(&k);
        let mut size = "";
        if kc.is_none()
            && let Some((base, sz)) = k.split_once(':')
        {
            size = sz;
            kc = kinds.get(base);
        }
        let mut label = kc.and_then(|c| c.get("label")).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| k.split(':').next().unwrap_or("").replace('_', " ").to_uppercase());
        if !size.is_empty() {
            label = format!("{label} {size}");
        }
        let n = list.len();
        let Some(kc) = kc.and_then(Value::as_object) else {
            out.push(json!({"kind": k, "label": label, "cuts": n, "error": format!("no stock is set for {k} - add it under accessories.kinds in Shop Standards")}));
            continue;
        };
        match crate::stock_1d::optimize(&list, kc, 20000) {
            Ok(plan) => out.push(json!({"kind": k, "label": label, "cuts": n, "plan": plan})),
            Err(e) => out.push(json!({"kind": k, "label": label, "cuts": n, "error": e})),
        }
    }
    out
}
