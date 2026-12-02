//! The spec engine: pressure-class specifications and the fields an item leaves on Auto.
//!
//! A spec (standards block `specs.<key>`) is one way the shop builds duct for one pressure
//! class: a signed pressure (in. w.g.), a material, a seam, and tables by size - `rect`
//! rows by the largest side of a rectangular opening (gauge, transverse joint, joint and
//! intermediate reinforcing, `unreinf` = the gauge at which a side needs none), `round`
//! rows by diameter, `oval` rows by the major width, `styles` rows by perimeter (how a
//! straight is built, unlined / lined).
//!
//! A field left on `"auto"` is settled with one precedence: explicit item field >
//! fitting standard (`fitting_standards.<type>`) > spec > job default > the fitting's
//! own default; each Auto field reports what it settled on and why. The gauge is read
//! opening by opening and the heaviest wins. An item with no Auto field and no spec is
//! left as it is. Nothing here is a shop number: every table comes from the standards
//! file (the neutral one ships none; a shop's own file loads its specs over it).

use crate::job::Item;
use crate::job::fmt_g;
use crate::nest::py_round;
use crate::pipeline::py_str;
use crate::standards::{Standards, truthy};
use serde_json::{Map, Value, json};

/// The fields a takeoff may leave on Auto.
pub const AUTO_FIELDS: &[&str] = &["gauge", "seam", "end_a", "end_b", "construction", "material"];

/// The key the report rides under on a resolved item.
pub const REPORT_KEY: &str = "_auto";

fn field_word(f: &str) -> &str {
    match f {
        "end_a" => "Side A connector",
        "end_b" => "Side B connector",
        o => o,
    }
}

fn style_construction(st: &str) -> Option<&'static str> {
    Some(match st {
        "one_piece" => "one_piece",
        "two_L" | "U" => "two_L",
        "four_panel" => "four_panel",
        "pinwheel" => "pinwheel",
        _ => return None,
    })
}

fn style_word(st: &str) -> &str {
    match st {
        "one_piece" => "1-piece wrap",
        "two_L" => "L (two pieces)",
        "U" => "U + flat panel",
        "four_panel" => "4 pieces",
        "pinwheel" => "pinwheel (4 broke panels)",
        o => o,
    }
}

// --- small readers -------------------------------------------------------------------

/// A value the spec engine reads as "auto".
pub fn is_auto(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| s.trim().eq_ignore_ascii_case("auto"))
}

/// Python's `v in (None, "")`.
fn blank(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

/// Python's `float(v)` (None where it raises).
pub fn py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A positive, finite number, or None.
fn pos(v: Option<&Value>) -> Option<f64> {
    v.and_then(py_float).filter(|f| f.is_finite() && *f > 0.0)
}

fn g(v: f64) -> String {
    fmt_g(v)
}

/// A pressure as the shop types it - `2" wg`, `+2`, `-1/2" wg`, `2 in. w.g.`, 2, -0.5 -
/// as signed in. w.g.; None when blank or unreadable.
pub fn parse_pressure(v: Option<&Value>) -> Option<f64> {
    let t = match v? {
        Value::Number(n) => return n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) => s.trim().to_string(),
        _ => return None,
    };
    let c: Vec<char> = t.chars().collect();
    let mut i = 0;
    let mut sign = 1.0;
    if let Some(&s) = c.first()
        && matches!(s, '+' | '-' | '\u{2212}')
    {
        if s != '+' {
            sign = -1.0;
        }
        i = 1;
    }
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    let digits = |from: usize| {
        let mut k = from;
        while k < c.len() && c[k].is_ascii_digit() {
            k += 1;
        }
        k
    };
    let txt = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let frac = |a: usize| -> Option<(f64, f64, usize)> {
        let e = digits(a);
        if e == a || c.get(e) != Some(&'/') {
            return None;
        }
        let e2 = digits(e + 1);
        if e2 == e + 1 {
            return None;
        }
        Some((txt(a, e).parse().ok()?, txt(e + 1, e2).parse().ok()?, e2))
    };
    let e = digits(i);
    if e > i {
        // whole number, a run of spaces / dashes, a fraction
        let mut s = e;
        while s < c.len() && (c[s].is_whitespace() || c[s] == '-') {
            s += 1;
        }
        if s > e
            && let Some((a, b, _)) = frac(s)
        {
            return if b == 0.0 { None } else { Some(sign * (txt(i, e).parse::<f64>().ok()? + a / b)) };
        }
        if let Some((a, b, _)) = frac(i) {
            return if b == 0.0 { None } else { Some(sign * a / b) };
        }
        let mut end = e;
        if c.get(e) == Some(&'.') && digits(e + 1) > e + 1 {
            end = digits(e + 1);
        }
        return txt(i, end).parse::<f64>().ok().map(|v| sign * v);
    }
    if c.get(i) == Some(&'.') && digits(i + 1) > i + 1 {
        return txt(i, digits(i + 1)).parse::<f64>().ok().map(|v| sign * v);
    }
    None
}

/// The pressure in words: "+2 in. w.g.", "-1/2 in. w.g.", "no pressure class".
pub fn pressure_words(p: Option<f64>) -> String {
    let Some(p) = p else { return "no pressure class".into() };
    let a = p.abs();
    let num = if (a - 0.5).abs() < 1e-9 { "1/2".to_string() } else { g(a) };
    format!("{}{num} in. w.g.", if p >= 0.0 { "+" } else { "-" })
}

/// Every spec the standards hold, by key.
pub fn specs_of(std: &Standards) -> Map<String, Value> {
    std.block("specs").iter().filter(|(k, v)| !k.starts_with('_') && v.is_object() && !matches!(k.as_str(), "verify" | "measured")).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// The shop's default spec, when the standards name one that exists.
pub fn default_spec_key(std: &Standards) -> Option<String> {
    std.block("specs").get("_default").and_then(Value::as_str).filter(|k| specs_of(std).contains_key(*k)).map(str::to_string)
}

// --- gauges ----------------------------------------------------------------------------

fn table_key(std: &Standards, material: Option<&Value>) -> Option<String> {
    let m = material.filter(|v| truthy(Some(v)))?;
    let key = py_str(m).trim().to_lowercase().replace(' ', "_");
    std.block("gauge_tables").contains_key(&key).then_some(key)
}

/// A gauge's thickness (bigger = heavier); the gauge number read backwards when the
/// table does not list it.
fn gauge_rank(std: &Standards, gauge: &Value, material: Option<&Value>) -> f64 {
    let tk = table_key(std, material);
    match std.thickness(&py_str(gauge), tk.as_deref()) {
        Ok(t) => t,
        Err(_) => py_float(gauge).map(|f| if f == 0.0 { 0.0 } else { 1.0 / f }).unwrap_or(0.0),
    }
}

/// The heavier of two gauges (the first on a tie).
pub fn heavier(std: &Standards, g1: &Value, g2: &Value, material: Option<&Value>) -> Value {
    if blank(Some(g1)) {
        return g2.clone();
    }
    if blank(Some(g2)) {
        return g1.clone();
    }
    if gauge_rank(std, g2, material) > gauge_rank(std, g1, material) + 1e-12 { g2.clone() } else { g1.clone() }
}

// --- openings ----------------------------------------------------------------------------

/// The shape of an item's main body: `rect`, `round` or `oval`.
pub fn item_shape(item: &Item) -> &'static str {
    let typ = item_type(item);
    if typ.contains("oval") {
        return "oval";
    }
    if typ.starts_with("s2r") || typ.contains("square_to_round") {
        return "rect";
    }
    if ["round", "gore", "cone", "conical", "spiral", "helix", "tangential", "flex"].iter().any(|w| typ.contains(w)) {
        return "round";
    }
    "rect"
}

fn item_type(item: &Item) -> String {
    item.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into())
}

fn fit(item: &Item) -> Map<String, Value> {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// One opening a size table can be read for.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// `A`, `B` or `branch`.
    pub end: &'static str,
    pub shape: &'static str,
    /// rect (W, D); round (dia); oval (major, minor).
    pub dims: Vec<f64>,
}

/// Every opening of an item that a size table can be read for.
pub fn openings(item: &Item) -> Vec<Opening> {
    let fp = fit(item);
    let typ = item_type(item);
    let shape = item_shape(item);
    let op = |end, shape, dims: Vec<f64>| Opening { end, shape, dims };
    let mut out = Vec::new();
    let (w, d) = (pos(item.get("width")), pos(item.get("depth")));
    if shape == "round" {
        let own = matches!(typ.as_str(), "straight_round" | "round_collar" | "round_coupling" | "round_cap" | "round_damper" | "flex_section");
        let mut dias = vec![
            ("A", if own { pos(item.get("diameter")) } else { None }),
            ("A", pos(fp.get("dia"))),
            ("B", pos(fp.get("dia2"))),
            ("branch", pos(fp.get("dia3"))),
            ("A", pos(fp.get("trunk_dia"))),
        ];
        if !dias.iter().any(|(_, d)| d.is_some()) {
            dias.push(("A", pos(item.get("diameter"))));
        }
        for (end, d) in dias {
            if let Some(d) = d {
                out.push(op(end, "round", vec![d]));
            }
        }
        return out;
    }
    if shape == "oval" {
        if let (Some(w), Some(d)) = (w, d) {
            out.push(op("A", "oval", vec![w.max(d), w.min(d)]));
        }
        if let (Some(w2), Some(d2)) = (pos(item.get("width2")), pos(item.get("depth2"))) {
            out.push(op("B", "oval", vec![w2.max(d2), w2.min(d2)]));
        }
        if let Some(dia) = pos(fp.get("dia")) {
            out.push(op("branch", "round", vec![dia]));
        }
        return out;
    }
    if let (Some(w), Some(d)) = (w, d) {
        out.push(op("A", "rect", vec![w, d]));
    }
    let w2 = pos(item.get("width2")).or(pos(fp.get("upper_width"))).or(if typ == "drop_cheek_elbow" { pos(item.get("width_b")) } else { None });
    let d2 = pos(item.get("depth2"));
    if (w2.is_some() || d2.is_some())
        && let (Some(w), Some(d)) = (w, d)
    {
        out.push(op("B", "rect", vec![w2.unwrap_or(w), d2.unwrap_or(d)]));
    }
    if let Some(dia) = pos(fp.get("dia"))
        && (typ.contains("round") || typ.starts_with("s2r"))
    {
        out.push(op("B", "round", vec![dia]));
    }
    let bw = pos(fp.get("branch_width")).or(pos(fp.get("tap_width")));
    let bd = pos(fp.get("branch_depth")).or(pos(fp.get("tap_depth")));
    if let (Some(bw), Some(bd)) = (bw, bd) {
        out.push(op("branch", "rect", vec![bw, bd]));
    }
    out
}

fn opening_words(op: &Opening) -> String {
    if op.shape == "round" { format!("{}\" dia", g(op.dims[0])) } else { format!("{} x {}", g(op.dims[0]), g(op.dims[1])) }
}

fn end_word(end: &str) -> &str {
    match end {
        "A" => "Side A",
        "B" => "Side B",
        "branch" => "the branch",
        o => o,
    }
}

// --- table lookups ---------------------------------------------------------------------

/// The first row (rows sorted by `max`) whose max reaches `size`.
pub fn table_row<'a>(spec: &'a Map<String, Value>, table: &str, size: f64) -> Option<&'a Map<String, Value>> {
    let mut rows: Vec<(&Map<String, Value>, f64)> = spec.get(table).and_then(Value::as_array).map(|a| a.iter().filter_map(|r| r.as_object()).filter_map(|r| pos(r.get("max")).map(|m| (r, m))).collect()).unwrap_or_default();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows.into_iter().find(|(_, m)| size <= m + 1e-9).map(|(r, _)| r)
}

fn row_for_opening<'a>(spec: &'a Map<String, Value>, op: &Opening) -> (Option<&'a Map<String, Value>>, &'static str, f64) {
    match op.shape {
        "rect" => {
            let size = op.dims[0].max(op.dims[1]);
            (table_row(spec, "rect", size), "rect", size)
        }
        "oval" => (table_row(spec, "oval", op.dims[0]), "oval", op.dims[0]),
        _ => (table_row(spec, "round", op.dims[0]), "round", op.dims[0]),
    }
}

fn row_max(r: &Map<String, Value>) -> f64 {
    r.get("max").and_then(py_float).unwrap_or(0.0)
}

/// Whether the item is lined (its `liner` says anything but none).
pub fn is_lined(item: &Item) -> bool {
    let v = item.get("liner").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default().trim().to_lowercase();
    !matches!(v.as_str(), "" | "no liner" | "none" | "no" | "unlined" | "0" | "false")
}

/// The opening's perimeter.
pub fn perimeter(op: &Opening) -> f64 {
    match op.shape {
        "round" => std::f64::consts::PI * op.dims[0],
        "oval" => 2.0 * (op.dims[0] - op.dims[1]) + std::f64::consts::PI * op.dims[1],
        _ => 2.0 * (op.dims[0] + op.dims[1]),
    }
}

// --- picking the spec ----------------------------------------------------------------

/// (spec key, source, why) - the item's own spec, the spec of its pressure class, the
/// job's, the shop's default; or none.
pub fn pick_spec(item: &Item, std: &Standards, job: &Map<String, Value>) -> Result<Option<(String, String, String)>, String> {
    let specs = specs_of(std);
    let want = item.get("spec");
    if !blank(want) && !is_auto(want) {
        let w = want.unwrap();
        if !w.as_str().is_some_and(|k| specs.contains_key(k)) {
            let mut keys: Vec<&String> = specs.keys().collect();
            keys.sort();
            let names = if keys.is_empty() { "none - add one in Shop Standards".to_string() } else { keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ") };
            let name = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "item".into());
            return Err(format!("{name}: spec {} is not in the shop standards (the specs are: {names})", crate::patterns::face_split::py_repr(w)));
        }
        return Ok(Some((w.as_str().unwrap().to_string(), "item".into(), "picked on the item".into())));
    }
    let p = parse_pressure(item.get("pressure"));
    let js = job.get("spec").and_then(Value::as_str);
    if let Some(p) = p {
        let mat = item.get("material").filter(|v| !blank(Some(v)) && !is_auto(Some(v))).map(|m| py_str(m).trim().to_lowercase().replace(' ', "_"));
        let mut hits: Vec<&String> = specs.iter().filter(|(_, s)| parse_pressure(s.get("pressure")).is_some_and(|sp| (sp - p).abs() < 1e-9)).map(|(k, _)| k).collect();
        if let Some(m) = &mat {
            let same: Vec<&String> = hits.iter().copied().filter(|k| specs[k.as_str()].get("material").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default().to_lowercase() == *m).collect();
            if !same.is_empty() {
                hits = same;
            }
        }
        if !hits.is_empty() {
            hits.sort();
            let k = js.filter(|j| hits.iter().any(|h| h.as_str() == *j)).map(str::to_string).unwrap_or_else(|| hits[0].clone());
            return Ok(Some((k, "pressure".into(), format!("the item's pressure class {}", pressure_words(Some(p))))));
        }
    }
    let tail = if p.is_some() { format!(" (no spec is set up for {})", pressure_words(p)) } else { String::new() };
    if let Some(js) = js.filter(|j| !j.is_empty() && !is_auto(Some(&json!(j))) && specs.contains_key(*j)) {
        return Ok(Some((js.to_string(), "job".into(), format!("the job's spec{tail}"))));
    }
    if let Some(d) = default_spec_key(std) {
        return Ok(Some((d, "default".into(), format!("the shop's default spec{tail}"))));
    }
    Ok(None)
}

/// The shop's per-fitting-type defaults (`fitting_standards.<type>`).
pub fn fitting_standard(std: &Standards, typ: &str) -> Map<String, Value> {
    std.block("fitting_standards").get(typ).and_then(Value::as_object).cloned().unwrap_or_default()
}

// --- what the spec answers ----------------------------------------------------------------

type Answer = (Option<Value>, String);

/// The gauge of the heaviest opening.
pub fn spec_gauge(spec: &Map<String, Value>, item: &Item, std: &Standards) -> Answer {
    let ops = openings(item);
    if ops.is_empty() {
        return (None, "the item has no opening sizes to read".into());
    }
    let mut best: Option<(String, &Opening, &Map<String, Value>, &str)> = None;
    let mut missing = Vec::new();
    for op in &ops {
        let (row, table, size) = row_for_opening(spec, op);
        let Some(row) = row.filter(|r| !blank(r.get("gauge"))) else {
            missing.push(format!("{} {} ({table} table stops before {}\")", end_word(op.end), opening_words(op), g(size)));
            continue;
        };
        let gv = py_str(&row["gauge"]);
        let take = match &best {
            None => true,
            Some((b, ..)) => heavier(std, &json!(b), &json!(gv), spec.get("material")) == json!(gv) && gv != *b,
        };
        if take {
            best = Some((gv, op, row, table));
        }
    }
    let Some((b, op, row, table)) = best else { return (None, format!("the spec has no row for {}", missing.join("; "))) };
    let mut words = format!("{} {} is the heaviest - {table} row up to {}\" = {b} ga", end_word(op.end), opening_words(op), g(row_max(row)));
    if ops.len() > 1 {
        words = format!("{} openings checked; {words}", ops.len());
    }
    if !missing.is_empty() {
        words += &format!("; not in the spec: {}", missing.join("; "));
    }
    (Some(json!(b)), words)
}

/// The transverse joint of one end.
pub fn spec_joint(spec: &Map<String, Value>, item: &Item, end: &str) -> Answer {
    let all = openings(item);
    let mut ops: Vec<&Opening> = all.iter().filter(|o| o.end == end).collect();
    if ops.is_empty() && end == "B" {
        ops = all.iter().filter(|o| o.end == "A").collect();
    }
    let Some(op) = ops.first() else { return (None, format!("no {} opening", end_word(end))) };
    let (row, table, _) = row_for_opening(spec, op);
    let Some(row) = row else { return (None, format!("no {table} row for {}", opening_words(op))) };
    let j = row.get("joint");
    if blank(j) {
        return (None, format!("the {table} row up to {}\" names no joint", g(row_max(row))));
    }
    (Some(json!(py_str(j.unwrap()))), format!("{} {}: {table} row up to {}\"", end_word(end), opening_words(op), g(row_max(row))))
}

/// How a straight is built, by perimeter: (construction, why).
pub fn spec_style(spec: &Map<String, Value>, item: &Item) -> Answer {
    let ops: Vec<Opening> = openings(item).into_iter().filter(|o| o.shape == "rect").collect();
    if ops.is_empty() {
        return (None, "not a rectangular duct".into());
    }
    let per = ops.iter().map(perimeter).fold(f64::NEG_INFINITY, f64::max);
    let mut rows: Vec<(&Map<String, Value>, f64)> = spec.get("styles").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).filter_map(|r| pos(r.get("max_perimeter")).map(|m| (r, m))).collect()).unwrap_or_default();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    let lined = is_lined(item);
    for (r, m) in rows {
        if per <= m + 1e-9 {
            let st = r.get(if lined { "lined" } else { "unlined" });
            if blank(st) {
                return (None, "the style row names no style".into());
            }
            let st = st.unwrap();
            let Some(con) = st.as_str().and_then(style_construction) else {
                return (None, format!("style {} is not one the engine cuts", crate::patterns::face_split::py_repr(st)));
            };
            let s = st.as_str().unwrap();
            let mut why = format!("perimeter {}\" {} - style row up to {}\" = {}", g(py_round(per, 3)), if lined { "lined" } else { "unlined" }, g(m), style_word(s));
            if s == "U" {
                why += " (the U + flat panel straight is not built yet - cut as L)";
            }
            return (Some(json!(con)), why);
        }
    }
    (None, format!("no style row for a {}\" perimeter", g(py_round(per, 3))))
}

// --- reinforcing -------------------------------------------------------------------------

/// Rods across one side: equally spaced, no gap wider than `rod_sep`.
pub fn rod_count(side: f64, rod_sep: f64) -> i64 {
    if rod_sep <= 0.0 || rod_sep.is_nan() {
        return 0;
    }
    1.max((side / rod_sep - 1e-9).ceil() as i64 - 1)
}

fn angle_for(std: &Standards, cls: &str, given: Option<&Value>) -> Value {
    if let Some(v) = given.filter(|v| truthy(Some(v))) {
        return v.clone();
    }
    if cls.is_empty() {
        return json!("");
    }
    json!(std.block("reinforcing").get("angles").and_then(Value::as_object).and_then(|a| a.get(cls)).map(py_str).unwrap_or_default())
}

fn sets_and_spots(length: f64, spacing: f64) -> (i64, Vec<f64>) {
    let sets = if length != 0.0 { 0.max((length / spacing - 1e-9).ceil() as i64 - 1) } else { 0 };
    (sets, (0..sets).map(|k| py_round(length * (k + 1) as f64 / (sets + 1) as f64, 4)).collect())
}

/// Joint and intermediate reinforcing for every side of every rectangular opening (a
/// flat oval's flat sides as rectangular duct of the major width). A side whose row
/// needs none at the item's gauge gets none.
pub fn reinforcing(spec: &Map<String, Value>, item: &Item, std: &Standards, gauge: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let length = pos(item.get("length")).unwrap_or(0.0);
    let allow_rods = truthy(spec.get("allow_rods"));
    let alt = spec.get("rod_spacing").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(60.0);
    let mat = spec.get("material");
    let mut seen_oval = false;
    for op in openings(item) {
        let sides: Vec<(&str, f64)> = match op.shape {
            "oval" => {
                if seen_oval {
                    continue;
                }
                seen_oval = true;
                vec![("flat sides", op.dims[0])]
            }
            "rect" => vec![("width", op.dims[0]), ("depth", op.dims[1])],
            _ => continue,
        };
        for (side, dim) in sides {
            let Some(row) = table_row(spec, "rect", dim) else { continue };
            let un = row.get("unreinf");
            if let Some(gv) = gauge.filter(|v| !blank(Some(v)))
                && !blank(un)
                && heavier(std, gv, &json!(py_str(un.unwrap())), mat) == json!(py_str(gv))
            {
                continue;
            }
            let empty = Map::new();
            let jr = row.get("joint_reinf").and_then(Value::as_object).unwrap_or(&empty);
            let ir = row.get("inter").and_then(Value::as_object).unwrap_or(&empty);
            if !truthy(jr.get("class")) && !truthy(ir.get("class")) {
                continue;
            }
            let mut ent = json!({"end": op.end, "side": side, "dim": dim, "row_max": row_max(row), "shape": op.shape});
            if op.shape == "oval" {
                ent["perimeter"] = json!(py_round(perimeter(&op), 4));
                ent["basis"] = json!("flat sides as rectangular duct of the major width");
            }
            let sep_of = |r: &Map<String, Value>| {
                let mut sep = r.get("rod_sep").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0);
                if sep == 0.0 && allow_rods && truthy(r.get("rod_alt")) {
                    sep = alt;
                }
                sep
            };
            if truthy(jr.get("class")) {
                let sep = sep_of(jr);
                ent["joint"] = json!({"class": jr["class"], "angle": angle_for(std, "", jr.get("angle")),
                    "rods": rod_count(dim, sep),
                    "rod_class": if sep != 0.0 { jr.get("rod_alt").cloned().unwrap_or(json!("")) } else { json!("") }});
            }
            let spacing = ir.get("spacing").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0);
            if truthy(ir.get("class")) && spacing > 0.0 {
                let sep = sep_of(ir);
                let (sets, at) = sets_and_spots(length, spacing);
                let cls = py_str(&ir["class"]);
                ent["inter"] = json!({"class": ir["class"], "angle": angle_for(std, &cls, ir.get("angle")),
                    "rods": rod_count(dim, sep), "spacing": spacing, "sets": sets, "at": at});
            }
            out.push(ent);
        }
    }
    out
}

/// The least severe negative-pressure ring schedule at least as severe as |p|.
fn ring_table(std: &Standards, p: f64) -> Option<(f64, Map<String, Value>)> {
    let rf = std.block("reinforcing");
    let blocks = rf.get("round_negative").and_then(Value::as_object)?;
    let mut best: Option<(f64, Map<String, Value>)> = None;
    for (k, b) in blocks {
        let Some(c) = py_float(&json!(k)) else { continue };
        let Some(b) = b.as_object() else { continue };
        if c + 1e-9 < p.abs() {
            continue;
        }
        if best.as_ref().is_none_or(|(bc, _)| c < *bc) {
            best = Some((c, b.clone()));
        }
    }
    best
}

/// Stiffener rings on round duct under negative pressure: none on positive pressure;
/// none when the gauge meets the row's unstiffened gauge; else the widest ring spacing
/// whose gauge the item meets, its ring class, size and attachments per ring. The
/// body's largest round opening governs. (entries, warnings)
pub fn round_rings(spec: &Map<String, Value>, item: &Item, std: &Standards, gauge: Option<&Value>) -> (Vec<Value>, Vec<String>) {
    let p = match parse_pressure(spec.get("pressure")) {
        Some(p) if p < 0.0 => p,
        _ => return (vec![], vec![]),
    };
    let Some(gv) = gauge.filter(|v| !blank(Some(v))) else { return (vec![], vec![]) };
    let rops: Vec<Opening> = openings(item).into_iter().filter(|o| o.shape == "round").collect();
    let Some(op) = rops.iter().fold(None::<&Opening>, |a, o| if a.is_none_or(|a| o.dims[0] > a.dims[0]) { Some(o) } else { a }) else { return (vec![], vec![]) };
    let dia = op.dims[0];
    let rf = std.block("reinforcing");
    let Some((cls_p, blk)) = ring_table(std, p) else {
        return (vec![], vec![format!("no ring schedule for {} in. w.g. round in the standards (reinforcing.round_negative) - reinforce it by hand", g(p))]);
    };
    let table = blk.get("table").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let Some(row) = table_row(&blk, "rows", dia) else {
        return (vec![], vec![format!("{}\" dia is past the ring schedule ({table}) - consult the industrial round duct standard", g(dia))]);
    };
    let mat = spec.get("material");
    let un = row.get("unstiff");
    if !blank(un) && heavier(std, gv, &json!(py_str(un.unwrap())), mat) == json!(py_str(gv)) {
        return (vec![], vec![]);
    }
    let feet: Vec<f64> = rf.get("ring_spacing_ft").filter(|v| truthy(Some(v))).and_then(Value::as_array).map(|a| a.iter().filter_map(py_float).collect()).unwrap_or_else(|| vec![20.0, 12.0, 10.0, 6.0, 5.0]);
    let cells = row.get("rings").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut pick = None;
    for (ft, cell) in feet.iter().zip(&cells) {
        if let Some(c) = cell.as_array().filter(|c| c.len() == 2)
            && heavier(std, gv, &json!(py_str(&c[0])), mat) == json!(py_str(gv))
        {
            pick = Some((*ft, py_str(&c[1])));
            break;
        }
    }
    let Some((ft, cls)) = pick else {
        return (vec![], vec![format!("{}\" dia round at {} ga has no ring solution at -{} in. w.g. ({table}) - use a heavier gauge", g(dia), py_str(gv), g(cls_p))]);
    };
    let spacing = ft * 12.0;
    let length = pos(item.get("length")).unwrap_or(0.0);
    let (sets, at) = sets_and_spots(length, spacing);
    let mut atts: Vec<(f64, &Map<String, Value>)> = rf.get("ring_attachments").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).filter_map(|a| pos(a.get("max")).map(|m| (m, a))).collect()).unwrap_or_default();
    atts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let attach = atts.iter().find(|(m, _)| dia <= m + 1e-9).map(|(_, a)| pos(a.get("count")).unwrap_or(0.0) as i64).unwrap_or(0);
    let size = rf.get("rings").and_then(Value::as_object).and_then(|r| r.get(&cls)).map(py_str).unwrap_or_default();
    (
        vec![json!({"end": op.end, "side": "ring", "dim": dia, "shape": "round", "row_max": row_max(row),
            "perimeter": py_round(perimeter(op), 4), "basis": format!("{table}, -{} in. w.g.", g(cls_p)),
            "inter": {"class": cls, "angle": size, "rods": 0, "ring": true, "spacing": spacing, "sets": sets,
                      "attach": attach, "at": at}})],
        vec![],
    )
}

/// One line per reinforced side, in shop words.
pub fn reinforcing_words(r: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    let s = |v: &Value| py_str(v);
    let int = |v: &Value| v.as_i64().unwrap_or(0);
    for e in r {
        let i = e.get("inter").filter(|v| truthy(Some(v)));
        if let Some(i) = i.filter(|i| truthy(i.get("ring"))) {
            let sets = int(&i["sets"]);
            let mut t = format!("{} {}\" dia: {sets} stiffener ring{} class {}", end_word(e["end"].as_str().unwrap_or("")), g(e["dim"].as_f64().unwrap_or(0.0)), if sets != 1 { "s" } else { "" }, s(&i["class"]));
            if truthy(i.get("angle")) {
                t += &format!(" angle ring {}", s(&i["angle"]));
            }
            t += &format!(" every {} ft", g(i["spacing"].as_f64().unwrap_or(0.0) / 12.0));
            if truthy(i.get("attach")) {
                t += &format!(", {} attachments each", s(&i["attach"]));
            }
            if sets == 0 {
                t += " (none falls inside this piece - joints no farther apart)";
            }
            out.push(format!("{t} ({})", e.get("basis").map(py_str).unwrap_or_default()));
            continue;
        }
        let mut bits = Vec::new();
        if let Some(j) = e.get("joint").filter(|v| truthy(Some(v))) {
            let mut t = format!("joint class {}", s(&j["class"]));
            if truthy(j.get("angle")) {
                t += &format!(" + angle {}", s(&j["angle"]));
            }
            let rods = int(&j["rods"]);
            if rods != 0 {
                t += &format!(", {rods} tie rod{}", if rods > 1 { "s" } else { "" });
                if truthy(j.get("rod_class")) {
                    t += &format!(" (class {} with rods)", s(&j["rod_class"]));
                }
            }
            bits.push(t);
        }
        if let Some(i) = i {
            let sets = int(&i["sets"]);
            let mut t = format!("{sets} intermediate set{} class {}", if sets != 1 { "s" } else { "" }, s(&i["class"]));
            if truthy(i.get("angle")) {
                t += &format!(" angle {}", s(&i["angle"]));
            }
            let rods = int(&i["rods"]);
            if rods != 0 {
                t += &format!(" + {rods} rod{}", if rods > 1 { "s" } else { "" });
            }
            t += &format!(" every {}\"", g(i["spacing"].as_f64().unwrap_or(0.0)));
            bits.push(t);
        }
        if !bits.is_empty() {
            let dim = g(e["dim"].as_f64().unwrap_or(0.0));
            let what = if e.get("shape").and_then(Value::as_str) == Some("oval") { format!("{dim}\" oval flat sides") } else { format!("{} {dim}\"", s(&e["side"])) };
            out.push(format!("{} {what}: {}", end_word(e["end"].as_str().unwrap_or("")), bits.join("; ")));
        }
    }
    out
}

// --- max gauge of a seam / connector ------------------------------------------------------

fn too_heavy(std: &Standards, entry: &Map<String, Value>, gauge: Option<&Value>, material: Option<&Value>) -> bool {
    let mg = entry.get("max_gauge");
    match gauge {
        Some(gv) if !blank(mg) && !blank(Some(gv)) => gauge_rank(std, gv, material) > gauge_rank(std, mg.unwrap(), material) + 1e-12,
        _ => false,
    }
}

fn entry<'a>(std: &'a Standards, group: &str, key: &Value) -> Option<&'a Map<String, Value>> {
    key.as_str().and_then(|k| std.block(group).get(k)).and_then(Value::as_object)
}

fn gauge_text(gauge: Option<&Value>) -> String {
    gauge.map(py_str).unwrap_or_else(|| "None".into())
}

/// An Auto seam / connector heavier than its max gauge takes the entry's `next` (the
/// shop's choice for heavier metal), else stays with a warning.
fn max_gauge_swap(std: &Standards, group: &str, key: Option<Value>, gauge: Option<&Value>, material: Option<&Value>, report: &mut Value, field: &str) -> Option<Value> {
    let key = key?;
    if blank(Some(&key)) {
        return Some(key);
    }
    let mut seen: Vec<Value> = Vec::new();
    let mut cur = key;
    while let Some(ent) = entry(std, group, &cur).filter(|e| too_heavy(std, e, gauge, material)) {
        let label = ent.get("label").cloned().unwrap_or_else(|| cur.clone());
        let mg = ent.get("max_gauge").map(py_str).unwrap_or_else(|| "None".into());
        let nxt = ent.get("next").filter(|v| truthy(Some(v)));
        let Some(nxt) = nxt.filter(|n| !seen.contains(n) && n.as_str().is_some_and(|k| std.block(group).contains_key(k))) else {
            report["warnings"].as_array_mut().unwrap().push(json!(format!("{} {} is rated to {mg} ga and this item is {} ga - VERIFY", field_word(field), py_str(&label), gauge_text(gauge))));
            break;
        };
        seen.push(cur.clone());
        if let Some(f) = report["fields"].get_mut(field) {
            let why = format!("{}; {} stops at {mg} ga, so its next choice", f["why"].as_str().unwrap_or(""), py_str(&label));
            f["why"] = json!(why);
        }
        cur = nxt.clone();
    }
    if let Some(f) = report["fields"].get_mut(field) {
        f["value"] = cur.clone();
    }
    Some(cur)
}

// --- the resolver ---------------------------------------------------------------------------

/// Whether the item has an Auto field or names a spec (and was not resolved yet).
pub fn needs_resolving(item: &Item) -> bool {
    if item.contains_key(REPORT_KEY) {
        return false;
    }
    AUTO_FIELDS.iter().any(|k| is_auto(item.get(*k))) || !blank(item.get("spec"))
}

/// The job-level defaults an item's Auto field falls back to (`job.defaults`, the job's
/// spec and gauge).
pub fn job_defaults(job: &Map<String, Value>) -> Map<String, Value> {
    let mut d = job.get("defaults").and_then(Value::as_object).cloned().unwrap_or_default();
    for k in ["spec", "gauge"] {
        if !blank(job.get(k)) && !d.contains_key(k) {
            d.insert(k.into(), job[k].clone());
        }
    }
    d.into_iter().filter(|(_, v)| !blank(Some(v)) && !is_auto(Some(v))).collect()
}

/// (item to build, report). An item with nothing on Auto and no spec comes back as it is
/// with no report; otherwise a copy whose Auto fields hold real values, the report under
/// `_auto`: spec, fields (value, source, why), reinforcing (+ its words), warnings.
pub fn resolve_item(item: &Item, std: &Standards, job: Option<&Map<String, Value>>) -> Result<(Item, Option<Value>), String> {
    if let Some(r) = item.get(REPORT_KEY) {
        return Ok((item.clone(), Some(r.clone())));
    }
    let mut jd = job.map(job_defaults).unwrap_or_default();
    if let Some(own) = item.get("job_defaults").and_then(Value::as_object) {
        for (k, v) in own {
            if !blank(Some(v)) && !is_auto(Some(v)) && !jd.contains_key(k) {
                jd.insert(k.clone(), v.clone());
            }
        }
    }
    if !needs_resolving(item) {
        return Ok((item.clone(), None));
    }
    let mut out = item.clone();
    out.remove("job_defaults");
    let typ = item_type(&out);
    let mut report = json!({"spec": null, "fields": {}, "reinforcing": [], "reinforcing_words": [], "warnings": []});
    let picked = pick_spec(&out, std, &jd)?;
    let specs = specs_of(std);
    let spec: Option<(String, Map<String, Value>)> = picked.as_ref().and_then(|(k, ..)| specs.get(k).and_then(Value::as_object).map(|s| (k.clone(), s.clone())));
    if let (Some((key, sp)), Some((_, src, why))) = (&spec, &picked) {
        report["spec"] = json!({"key": key, "label": sp.get("label").cloned().unwrap_or(json!(key)), "source": src, "why": why,
            "pressure": sp.get("pressure").cloned().unwrap_or(Value::Null), "verify": truthy(sp.get("verify"))});
        out.insert("spec".into(), json!(key));
    } else if is_auto(out.get("spec")) {
        out.remove("spec");
    }
    let fstd = fitting_standard(std, &typ);
    let label = spec.as_ref().map(|(k, s)| py_str(s.get("label").unwrap_or(&json!(k))));
    let settle = |field: &str, answer: &dyn Fn(&Map<String, Value>) -> Answer, report: &mut Value| -> Option<Value> {
        let rec = |v: Value, src: &str, why: String| json!({"value": v, "source": src, "why": why});
        if let Some(v) = fstd.get(field).filter(|v| !blank(Some(v)) && !is_auto(Some(v))) {
            report["fields"][field] = rec(v.clone(), "fitting standard", format!("the shop's fitting standard for {typ}"));
            return Some(v.clone());
        }
        let miss = match &spec {
            Some((_, sp)) => {
                let (val, w) = answer(sp);
                if let Some(val) = val.filter(|v| !blank(Some(v))) {
                    report["fields"][field] = rec(val.clone(), "spec", format!("spec {}: {w}", label.as_deref().unwrap_or("")));
                    return Some(val);
                }
                w
            }
            None => "no spec applies".to_string(),
        };
        if let Some(jv) = jd.get(field).filter(|v| !blank(Some(v)) && !is_auto(Some(v))) {
            report["fields"][field] = rec(jv.clone(), "job default", format!("the job's default ({miss})"));
            return Some(jv.clone());
        }
        report["fields"][field] = rec(Value::Null, "fitting default", format!("the fitting's own default ({miss})"));
        None
    };
    let put = |out: &mut Item, k: &str, v: Option<Value>| match v {
        Some(v) => {
            out.insert(k.into(), v);
        }
        None => {
            out.remove(k);
        }
    };
    // material first: the gauge table depends on it
    if is_auto(out.get("material")) {
        let v = settle("material", &|sp| (sp.get("material").cloned(), "the spec's material".into()), &mut report);
        put(&mut out, "material", v);
    }
    if is_auto(out.get("gauge")) {
        let snap = out.clone();
        let v = settle("gauge", &|sp| spec_gauge(sp, &snap, std), &mut report);
        put(&mut out, "gauge", v.map(|v| json!(py_str(&v))));
    }
    let gauge = out.get("gauge").cloned();
    let mat = out.get("material").cloned();
    if is_auto(out.get("seam")) {
        let v = settle(
            "seam",
            &|sp| match sp.get("seam").filter(|v| truthy(Some(v))) {
                Some(s) => (Some(s.clone()), "the spec's seam".into()),
                None => (None, "the spec names no seam".into()),
            },
            &mut report,
        );
        let v = max_gauge_swap(std, "seams", v, gauge.as_ref(), mat.as_ref(), &mut report, "seam");
        put(&mut out, "seam", v);
    }
    for (fld, end) in [("end_a", "A"), ("end_b", "B")] {
        if is_auto(out.get(fld)) {
            let snap = out.clone();
            let v = settle(fld, &|sp| spec_joint(sp, &snap, end), &mut report);
            let v = max_gauge_swap(std, "ends", v, gauge.as_ref(), mat.as_ref(), &mut report, fld);
            put(&mut out, fld, v);
        }
    }
    if is_auto(out.get("end")) {
        let v = out.get("end_a").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!("s_and_drive"));
        out.insert("end".into(), v);
    }
    if is_auto(out.get("construction")) {
        let snap = out.clone();
        let v = settle("construction", &|sp| spec_style(sp, &snap), &mut report);
        put(&mut out, "construction", v);
    }
    // an explicit seam / connector heavier than it can be formed: say so
    for (fld, grp) in [("seam", "seams"), ("end_a", "ends"), ("end_b", "ends")] {
        let Some(k) = out.get(fld).filter(|v| truthy(Some(v))) else { continue };
        if report["fields"].get(fld).is_some() {
            continue;
        }
        if let Some(ent) = entry(std, grp, k).filter(|e| too_heavy(std, e, gauge.as_ref(), mat.as_ref())) {
            let label = ent.get("label").cloned().unwrap_or_else(|| k.clone());
            let w = format!(
                "{} {} is rated to {} ga and this item is {} ga - VERIFY it forms, or pick another",
                field_word(fld),
                py_str(&label),
                ent.get("max_gauge").map(py_str).unwrap_or_default(),
                gauge_text(gauge.as_ref())
            );
            report["warnings"].as_array_mut().unwrap().push(json!(w));
        }
    }
    if let Some((_, sp)) = &spec {
        let r = if item_shape(&out) == "round" {
            let (r, w) = round_rings(sp, &out, std, gauge.as_ref());
            report["warnings"].as_array_mut().unwrap().extend(w.into_iter().map(Value::String));
            r
        } else {
            reinforcing(sp, &out, std, gauge.as_ref())
        };
        report["reinforcing_words"] = json!(reinforcing_words(&r));
        report["reinforcing"] = Value::Array(r);
        if truthy(sp.get("verify")) {
            let w = format!("spec {} is a VERIFY starter - check its rows against your own construction standard before cutting production", label.as_deref().unwrap_or(""));
            report["warnings"].as_array_mut().unwrap().push(json!(w));
        }
    }
    out.insert(REPORT_KEY.into(), report.clone());
    Ok((out, Some(report)))
}

/// `{field: "value - why"}` for the takeoff's Auto hints.
pub fn auto_summary(report: Option<&Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(f) = report.and_then(|r| r.get("fields")).and_then(Value::as_object) {
        for (k, v) in f {
            let val = v.get("value").filter(|x| !x.is_null()).map(py_str).unwrap_or_else(|| "fitting default".into());
            out.insert(k.clone(), json!(format!("{val} - {}", v.get("why").map(py_str).unwrap_or_default())));
        }
    }
    out
}

// --- liner allowance ------------------------------------------------------------------------

/// A lined item cuts each of its connectors / its seam with that entry's liner allowance
/// added (`ends.<key>.liner_allow` on the band, `seams.<key>.liner_allow_a` /
/// `liner_allow_b` on the strips). None when nothing changes (unlined, or no entry
/// carries an allowance).
pub fn lined_standards(item: &Item, std: &Standards) -> Option<Standards> {
    if !is_lined(item) {
        return None;
    }
    let ends = std.block("ends");
    let mut keys: Vec<String> = Vec::new();
    for k in ["end_a", "end_b", "end"] {
        if let Some(s) = item.get(k).and_then(Value::as_str)
            && ends.get(s).and_then(Value::as_object).is_some_and(|e| pos(e.get("liner_allow")).is_some())
            && !keys.iter().any(|x| x == s)
        {
            keys.push(s.to_string());
        }
    }
    let sk = item.get("seam").and_then(Value::as_str);
    let seam = sk.and_then(|k| std.block("seams").get(k)).and_then(Value::as_object);
    let seam_hit = seam.is_some_and(|s| pos(s.get("liner_allow_a")).is_some() || pos(s.get("liner_allow_b")).is_some());
    if keys.is_empty() && !seam_hit {
        return None;
    }
    let mut other = std.clone();
    let num = |v: Option<&Value>| v.filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0);
    for k in &keys {
        let e = &mut other.data["ends"][k.as_str()];
        let add = num(e.get("allow")) + num(e.get("liner_allow"));
        e["allow"] = json!(add);
    }
    if seam_hit {
        let s = &mut other.data["seams"][sk.unwrap()];
        for (a, l) in [("allow_a", "liner_allow_a"), ("allow_b", "liner_allow_b")] {
            let v = num(s.get(a)) + pos(s.get(l)).unwrap_or(0.0);
            s[a] = json!(v);
        }
    }
    Some(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressures_read_as_the_shop_types_them() {
        let p = |s: &str| parse_pressure(Some(&json!(s)));
        assert_eq!(p("2\" wg"), Some(2.0));
        assert_eq!(p("-1/2\" wg"), Some(-0.5));
        assert_eq!(p("+1 1/2"), Some(1.5));
        assert_eq!(p("3-1/4 in"), Some(3.25));
        assert_eq!(p("\u{2212} .5"), Some(-0.5));
        assert_eq!(p("1/0"), None);
        assert_eq!(p("wg"), None);
        assert_eq!(p("4.5.6"), Some(4.5));
        assert_eq!(pressure_words(Some(-0.5)), "-1/2 in. w.g.");
        assert_eq!(pressure_words(Some(3.0)), "+3 in. w.g.");
        assert_eq!(rod_count(30.0, 0.0), 0);
        assert_eq!(rod_count(30.0, 12.0), 2);
        assert_eq!(rod_count(5.0, 12.0), 1);
    }
}
