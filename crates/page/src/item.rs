//! One takeoff item as the classic page keeps it: every field a string as typed (sizes in
//! inches, fractions kept), the engine's item worked out of it when the job is posted.

use crate::catalog::{self, SPEC_AUTO, Tile};
use crate::units::{frac, js_parse_float, js_parse_int, parse_in};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// One item: its id (`A-01` ...) and its fields by the classic page's keys (`fit`, `w`,
/// `d`, `len`, `qty`, `gauge`, `mat`, `connIn`, `connOut`, `driveOn`, `lock`,
/// `construction`, `pressure`, `piece`, `location`, `liner`, `special` and the fitting's
/// own: `throat`, `angle`, `dia` ...).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub id: String,
    pub f: BTreeMap<String, String>,
}

impl Item {
    /// A field as typed ("" when it is not set).
    pub fn get(&self, k: &str) -> &str {
        self.f.get(k).map(String::as_str).unwrap_or("")
    }

    pub fn has(&self, k: &str) -> bool {
        !self.get(k).is_empty()
    }

    pub fn set(&mut self, k: &str, v: &str) {
        self.f.insert(k.to_string(), v.to_string());
    }

    /// The item's fitting (none set: a straight duct).
    pub fn fit(&self) -> &str {
        if self.has("fit") { self.get("fit") } else { "Straight duct" }
    }

    pub fn tile(&self) -> Option<&'static Tile> {
        catalog::tile_of(self.get("fit"))
    }

    /// A field's value, or what its row shows when it is cleared.
    pub fn shown(&self, k: &str) -> String {
        if self.has(k) { self.get(k).to_string() } else { field_fallback(self, k) }
    }

    /// A field's inches (0 when it does not read as a number).
    pub fn inches(&self, k: &str) -> f64 {
        parse_in(self.get(k))
    }
}

/// The seed item every new job starts from (the classic `seedItem`).
pub fn seed_item(id: &str) -> Item {
    let mut it = Item { id: id.to_string(), f: BTreeMap::new() };
    for (k, v) in [
        ("w", "20"),
        ("d", "12"),
        ("len", "59"),
        ("qty", "1"),
        ("gauge", "24"),
        ("mat", "Galvanized"),
        ("connIn", "Slip & Drive"),
        ("connOut", "Slip & Drive"),
        ("driveOn", "Auto (smaller side)"),
        ("lock", "Pittsburgh"),
        ("construction", "Two L pieces"),
        ("pressure", "2\" wg"),
        ("piece", "101"),
        ("location", ""),
        ("liner", "No Liner"),
        ("special", ""),
    ] {
        it.set(k, v);
    }
    it
}

/// What a cleared field shows and posts (the classic `fieldFallback`): Side B falls back to
/// Side A, a fitting field to the page's default; W, D and a plain length to nothing.
pub fn field_fallback(it: &Item, key: &str) -> String {
    let t = it.tile();
    // a gap2 tile's cleared field shows (and posts) the tile's own preset
    if let Some(t) = t
        && t.g2
        && !["w", "d", "len", "w2", "d2"].contains(&key)
        && let Some(p) = t.preset_of(key)
    {
        return p.to_string();
    }
    match key {
        "w2" => it.shown_or("w2", "w"),
        "d2" => it.shown_or("d2", "d"),
        "len" if t.is_some_and(|t| catalog::LEN_AUTO_APIS.contains(&t.api)) => "0".into(),
        _ => catalog::fdv(key).to_string(),
    }
}

/// A field a choice row hides on this item (the classic `g2Hidden`): neither shown nor
/// posted.
pub fn g2_hidden(it: &Item, key: &str) -> bool {
    let Some(t) = it.tile() else { return false };
    let Some((_, sel, on)) = t.gate.iter().find(|g| g.0 == key) else { return false };
    it.shown(sel) != *on
}

/// A gap2 tile's `fit_params` (the classic `gap2Fit`): the general dia / dia2 / throat /
/// angle where the tile has them, every shown `g_` field by its kind (a blank one is the
/// engine's own default) and every choice under its key less the `g_`, and the collars.
pub fn gap2_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let mut out = Map::new();
    let keys: Vec<&str> = t.keys().collect();
    for k in ["dia", "dia2", "throat", "angle"] {
        if !keys.contains(&k) || g2_hidden(it, k) {
            continue;
        }
        let v = it.shown(k);
        out.insert(k.into(), if k == "angle" { num(js_parse_float(&v).filter(|x| !x.is_nan()).unwrap_or(0.0)) } else { num(parse_in(&v)) });
    }
    for k in keys.iter().filter(|k| k.starts_with("g_") && **k != "g_collar_dia" && **k != "g_collar_face" && !g2_hidden(it, k)) {
        let v = it.shown(k).trim().to_string();
        if v.is_empty() {
            continue;
        }
        let val = if t.sels.iter().any(|s| s.key == *k) {
            if v.bytes().all(|b| b.is_ascii_digit()) { json!(js_parse_int(&v).unwrap_or(0)) } else { json!(v) }
        } else {
            match catalog::g2_kind(k) {
                "int" => json!(js_parse_int(&v).unwrap_or(0)),
                "deg" => num(js_parse_float(&v).filter(|x| !x.is_nan()).unwrap_or(0.0)),
                _ => num(parse_in(&v)),
            }
        };
        out.insert(k[2..].to_string(), val);
    }
    if let Some(kind) = t.collars {
        let dia = parse_in(&it.shown("g_collar_dia"));
        let face = { let f = it.shown("g_collar_face"); if f.is_empty() { "top".to_string() } else { f } };
        let c = if dia <= 0.0 {
            json!([])
        } else if kind == "pair" {
            json!([{"face": "left", "shape": "round", "dia": num(dia)}, {"face": "right", "shape": "round", "dia": num(dia)}])
        } else {
            json!([{"face": face, "shape": "round", "dia": num(dia)}])
        };
        out.insert("collars".into(), c);
    }
    out
}

/// A gap2 tile's B end and offsets at the item's top level (the classic `gap2Top`), only on
/// the tiles that list them.
pub fn gap2_top(it: &Item, t: &Tile, o: &mut Map<String, Value>) {
    let keys: Vec<&str> = t.keys().collect();
    for (k, e) in [("w2", "width2"), ("d2", "depth2"), ("offx", "offset_x"), ("offy", "offset_y")] {
        if keys.contains(&k) {
            o.insert(e.into(), num(parse_in(&it.shown(k))));
        }
    }
}

/// The size words of a gap2 tile's row (the classic `gap2Dims`).
fn gap2_dims(it: &Item, t: &Tile) -> String {
    let ks: Vec<&str> = t.keys().filter(|k| !g2_hidden(it, k)).collect();
    let has = |k: &str| ks.contains(&k);
    let dg = |k: &str| it.shown(k);
    let mut head = if has("w") && has("d") {
        format!("{}\u{d7}{}", dg("w"), dg("d"))
    } else if let Some(dk) = ["dia", "g_main_dia", "g_dia_a"].into_iter().find(|k| has(k)) {
        format!("\u{f8}{}", dg(dk))
    } else if has("w") {
        dg("w")
    } else {
        String::new()
    };
    if has("w2") && has("d2") {
        head += &format!(" -> {}\u{d7}{}", dg("w2"), dg("d2"));
    } else if has("g_width_b") {
        head += &format!(" -> {}", dg("g_width_b"));
    } else if has("dia2") && has("dia") {
        head += &format!(" -> \u{f8}{}", dg("dia2"));
    } else if has("w") && has("d") && has("dia") {
        head += &format!(" -> \u{f8}{}", dg("dia"));
    }
    if has("len") && parse_in(&dg("len")) > 0.0 {
        head += &format!(" \u{d7} {}", dg("len"));
    }
    if head.is_empty() { t.name.to_string() } else { head }
}

impl Item {
    fn shown_or(&self, a: &str, b: &str) -> String {
        if self.has(a) { self.get(a).to_string() } else { self.get(b).to_string() }
    }
}

/// The size words of an item's row (the classic `dimsFor`, for the tiles built here).
pub fn dims_for(it: &Item) -> String {
    let t = it.tile();
    let g = t.map(|t| t.family).unwrap_or("straight");
    let dg = |k: &str| it.shown(k);
    let (w, d, len) = (it.get("w"), it.get("d"), it.get("len"));
    if let Some(t) = t
        && t.g2
    {
        return gap2_dims(it, t);
    }
    match g {
        "blank" => format!("{w}\" \u{d7} {len}\" blank"),
        _ if t.is_some_and(|t| t.api == "flex_section") => format!("{w}\u{d7}{d} flex connector"),
        "elbow" => format!("{w}\u{d7}{d} \u{b7} R{} \u{b7} {}\u{b0}", dg("throat"), dg("angle")),
        "s2r" => {
            let mut s = format!("{w}\u{d7}{d} -> \u{f8}{} \u{d7} {len}", dg("dia"));
            if t.is_some_and(|t| t.round_pos) {
                s += &format!(" \u{b7} round {}", round_pos_text(it));
            }
            if t.is_some_and(|t| t.seam_on) && it.has("seamOn") && it.get("seamOn") != "depth" {
                s += &format!(" \u{b7} seam on {}", it.get("seamOn"));
            }
            s
        }
        "tap" => format!("{w}\u{d7}{d} tap \u{d7} {len}"),
        "endcap" => format!("{w} \u{d7} {d} cap"),
        "panel" => format!("{w} \u{d7} {d} plate"),
        "cone" => format!("\u{f8}{} -> \u{f8}{} \u{d7} {len}", dg("dia"), dg("dia2")),
        "rwrap" => format!("\u{f8}{} \u{d7} {len}", dg("dia")),
        "gore" => format!("\u{f8}{} \u{b7} {}\u{b0} \u{b7} {}-gore", dg("dia"), dg("angle"), dg("gores")),
        "disc" => format!("\u{f8}{}{}", dg("dia"), if t.is_some_and(|t| t.api == "round_damper") { " damper" } else { " cap" }),
        "trans4" => {
            let far = if t.is_some_and(|t| t.same_size) {
                String::new()
            } else {
                let w2 = if it.has("w2") { it.get("w2") } else { w };
                let d2 = if it.has("d2") { it.get("d2") } else { d };
                format!(" -> {w2}\u{d7}{d2}")
            };
            format!("{w}\u{d7}{d}{far} \u{d7} {len}")
        }
        _ => format!("{w}\u{d7}{d} \u{d7} {len}"),
    }
}

/// Where the round of an eccentric square to round sits, in words.
pub fn round_pos_text(it: &Item) -> String {
    let word = |mode: &str, e: &str, plus: &str, minus: &str| {
        let v = if it.has(e) { it.get(e) } else { "0" };
        if mode == format!("flat_{plus}") || mode == format!("flat_{minus}") {
            format!("flat {}", if mode.ends_with(plus) { plus } else { minus })
        } else if mode == format!("past_{plus}") || mode == format!("past_{minus}") {
            format!("{} past {}", frac(parse_in(v)), if mode.ends_with(plus) { plus } else { minus })
        } else {
            String::new()
        }
    };
    let rxm = if it.has("rxm") { it.get("rxm") } else { "central" };
    let rym = if it.has("rym") { it.get("rym") } else { "central" };
    let parts: Vec<String> = [word(rxm, "rxe", "right", "left"), word(rym, "rye", "back", "front")].into_iter().filter(|s| !s.is_empty()).collect();
    if parts.is_empty() { "central".into() } else { parts.join(", ") }
}

/// The centre shift of an eccentric square to round's round, worked out of its position
/// words (the classic `deriveRoundPos`): sets `offx` / `offy`.
pub fn derive_round_pos(it: &mut Item) {
    if !it.tile().is_some_and(|t| t.round_pos) {
        return;
    }
    let r = parse_in(if it.has("dia") { it.get("dia") } else { "12" }) / 2.0;
    let axis = |mode: &str, e: &str, half: f64, plus: &str, minus: &str| {
        let v = parse_in(if e.is_empty() { "0" } else { e });
        if mode == format!("flat_{plus}") {
            half - r
        } else if mode == format!("flat_{minus}") {
            r - half
        } else if mode == format!("past_{plus}") {
            half + v - r
        } else if mode == format!("past_{minus}") {
            r - half - v
        } else {
            0.0
        }
    };
    let rxm = if it.has("rxm") { it.get("rxm").to_string() } else { "central".into() };
    let rym = if it.has("rym") { it.get("rym").to_string() } else { "central".into() };
    let ox = axis(&rxm, it.get("rxe"), it.inches("w") / 2.0, "right", "left");
    let oy = axis(&rym, it.get("rye"), it.inches("d") / 2.0, "back", "front");
    let f = |x: f64| js_number_text((x * 10000.0).round() / 10000.0);
    it.set("offx", &f(ox));
    it.set("offy", &f(oy));
}

/// A number as JavaScript's `String(x)` writes it for the values a page holds.
pub fn js_number_text(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    format!("{x}")
}

/// The default wrap construction of a plain transition or offset (the classic
/// `transConDefault`): a pure single-axis offset is panels and cheeks, the rest four panels.
pub fn trans_con_default(it: &Item) -> &'static str {
    let p = |k: &str| parse_in(if it.has(k) { it.get(k) } else { "0" });
    let (w2, d2, offx, offy) = (p("w2"), p("d2"), p("offx"), p("offy"));
    let pure = (w2 == 0.0 || w2 == it.inches("w")) && (d2 == 0.0 || d2 == it.inches("d")) && ((offx != 0.0) != (offy != 0.0)) && it.inches("len") > 6.5;
    if pure { "Panels + cheeks" } else { "4 panels (tab + pocket)" }
}

/// The straight's construction as it will be cut (the classic `effStrCon`): the seeded
/// Two L pieces is the pinwheel while both ends are flanges.
pub fn eff_str_con(it: &Item) -> String {
    let stored = if it.has("construction") { it.get("construction") } else { "Two L pieces" };
    if stored != "Two L pieces" {
        return stored.to_string();
    }
    let (a, b) = (catalog::map_conn(it.get("connIn")), catalog::map_conn(it.get("connOut")));
    let fl = |k: &str| k == "tdf" || k == "tdc";
    if fl(a) && fl(b) { "Pinwheel (4 broke panels)".into() } else { "Two L pieces".into() }
}

/// A number for the engine as JavaScript would post it (a whole number without a point).
pub fn num(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 { json!(x as i64) } else { json!(x) }
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The engine's item of a takeoff item (the classic `apiItem`).
pub fn api_item(it: &Item) -> Map<String, Value> {
    let mm = it.tile();
    let pin = |s: &str| parse_in(s);
    let or = |k: &str, d: &str| if it.has(k) { it.get(k).to_string() } else { d.to_string() };
    let mut o = Map::new();
    let is_t = mm.is_some_and(|t| t.family == "trans4");
    let fit_norm = match mm {
        Some(t) if t.family == "trans4" => {
            if t.same_size {
                "Offset"
            } else {
                "Transition"
            }
        }
        _ => "",
    };
    if is_t {
        let transition = fit_norm == "Transition";
        o.insert("width2".into(), num(if transition { pin(&or("w2", it.get("w"))) } else { it.inches("w") }));
        o.insert("depth2".into(), num(if transition { pin(&or("d2", it.get("d"))) } else { it.inches("d") }));
        o.insert("offset_x".into(), num(pin(&or("offx", "0"))));
        o.insert("offset_y".into(), num(pin(&or("offy", "0"))));
        let con = if it.has("transCon") { it.get("transCon").to_string() } else { trans_con_default(it).to_string() };
        let pc = match con.as_str() {
            "Wrap w/ breaks" => "wrap_breaks",
            "Panels + cheeks" => "panels_cheeks",
            "4 panels (book)" => "four_piece",
            _ => "four_panel_pitts",
        };
        o.insert("piece_construction".into(), json!(pc));
        if con == "Wrap w/ breaks" {
            for (key, dk, dirk) in [("wrap_lip_lead", "lipLeadDepth", "lipLeadDir"), ("wrap_lip_trail", "lipTrailDepth", "lipTrailDir")] {
                let depth = pin(&or(dk, "0"));
                if depth > 0.0 {
                    o.insert(key.into(), json!({"depth": num(depth), "direction": if it.get(dirk) == "Down" { "down" } else { "up" }}));
                }
            }
        }
    }
    let typ = if is_t { "transition_rect" } else { mm.map(|t| t.api).unwrap_or("straight_rect") };
    o.insert("type".into(), json!(typ));
    o.insert("name".into(), json!(it.id));
    if let Some(t) = mm
        && t.g2
    {
        o.insert("fit_params".into(), Value::Object(gap2_fit(it, t)));
    } else if let Some(t) = mm
        && t.family != "straight"
        && t.family != "trans4"
    {
        let fb = |k: &str| field_fallback(it, k);
        let mut fp = Map::new();
        fp.insert("dia".into(), num(pin(&or("dia", &fb("dia")))));
        fp.insert("dia2".into(), num(pin(&or("dia2", &fb("dia2")))));
        fp.insert("throat".into(), num(pin(&or("throat", &fb("throat")))));
        fp.insert("angle".into(), num(js_parse_float(&or("angle", &fb("angle"))).filter(|v| !v.is_nan()).unwrap_or(0.0)));
        fp.insert("gores".into(), json!(js_parse_int(&or("gores", &fb("gores"))).unwrap_or(0)));
        if t.api == "gore_elbow" {
            fp.insert("pieces".into(), json!(js_parse_int(&or("gores", "5")).filter(|v| *v != 0).unwrap_or(5)));
        }
        if t.api == "ecc_square_to_round" {
            fp.insert("offset_x".into(), num(pin(&or("offx", "0"))));
            fp.insert("offset_y".into(), num(pin(&or("offy", "0"))));
        }
        if t.seam_on && it.has("seamOn") && it.get("seamOn") != "depth" {
            fp.insert("seam_on".into(), json!(it.get("seamOn")));
        }
        o.insert("fit_params".into(), Value::Object(fp));
    }
    o.insert("width".into(), num(it.inches("w")));
    o.insert("depth".into(), num(if typ == "blank" || typ == "panel" { 0.0 } else { it.inches("d") }));
    if let Some(t) = mm
        && t.g2
    {
        gap2_top(it, t, &mut o);
    }
    o.insert("length".into(), num(it.inches("len")));
    o.insert("diameter".into(), num(pin(&or("dia", "12"))));
    o.insert("width_a".into(), num(it.inches("w")));
    o.insert("width_b".into(), num(pin(&or("w2", it.get("w")))));
    let conn_in = it.get("connIn");
    o.insert("end".into(), json!(catalog::map_conn(conn_in)));
    o.insert("qty".into(), json!(js_parse_int(it.get("qty")).filter(|v| *v != 0).unwrap_or(1)));
    let gauge = it.get("gauge");
    o.insert("gauge".into(), json!(if gauge == "Auto" { "auto" } else { gauge }));
    o.insert("seam".into(), json!(catalog::map_lock(it.get("lock"))));
    o.insert("end_a".into(), json!(catalog::map_conn(conn_in)));
    o.insert("end_b".into(), json!(catalog::map_conn(it.get("connOut"))));
    let flange = |k: &str| {
        let v = pin(&or(k, "1"));
        num(if v == 0.0 { 1.0 } else { v })
    };
    if catalog::is_raw_flange(conn_in) {
        o.insert("end_a_flange".into(), flange("flangeA"));
    }
    if catalog::is_raw_flange(it.get("connOut")) {
        o.insert("end_b_flange".into(), flange("flangeB"));
    }
    if typ == "flex_section" && catalog::is_raw_flange(conn_in) {
        o.insert("end_flange".into(), flange("flangeA"));
    }
    let con = if it.get("construction") == SPEC_AUTO {
        "auto"
    } else {
        match eff_str_con(it).as_str() {
            "One-piece wrap" => "one_piece",
            "4 panels (tab + pocket)" => "four_panel",
            "Pinwheel (4 broke panels)" => "pinwheel",
            _ => "two_L",
        }
    };
    o.insert("construction".into(), json!(con));
    o.insert(
        "drive_on".into(),
        json!(match it.get("driveOn") {
            "Width sides" => "width",
            "Depth sides" => "depth",
            _ => "auto",
        }),
    );
    o.insert("bend_model".into(), json!("none"));
    o.insert("material".into(), json!(catalog::map_mat(it.get("mat"))));
    o.insert("gauge_table".into(), json!(or("mat", "Galvanized").to_uppercase()));
    for k in ["pressure", "piece", "location"] {
        if let Some(v) = it.f.get(k) {
            o.insert(k.into(), json!(v));
        }
    }
    if it.has("spec") {
        o.insert("spec".into(), json!(it.get("spec")));
    }
    o.insert("liner".into(), json!(or("liner", "No Liner")));
    o.insert("special".into(), json!(it.get("special")));
    if it.get("cutOn") == "coil_line" {
        o.insert("route".into(), json!("coil_line"));
    }
    if it.has("buyout") {
        o.insert("buyout".into(), json!(true));
    }
    for (k, _, _) in catalog::SCOPES {
        let v = tidy(it.get(k));
        if !v.is_empty() {
            o.insert((*k).into(), json!(v));
        }
    }
    o
}

/// Whether the engine can be asked to cut the item at all: a type it builds.
pub fn cuttable(it: &Item, a: &Map<String, Value>) -> bool {
    it.tile().is_some() && a.get("type").and_then(Value::as_str).is_some_and(|t| almostcam_engine::pipeline::SUPPORTED_TYPES.contains(&t))
}

/// Whether the item goes to the engine (the classic `postable`): a type it cuts, and the
/// sizes its tile shows filled in.
pub fn postable(it: &Item, a: &Map<String, Value>) -> bool {
    if !cuttable(it, a) {
        return false;
    }
    let t = it.tile();
    let keys: Vec<&str> = t.map(|t| t.fields.iter().map(|f| f.0).collect()).unwrap_or_else(|| vec!["w", "d", "len"]);
    let n = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let typ = a.get("type").and_then(Value::as_str).unwrap_or("");
    if keys.contains(&"w") && !crate::units::pos(n("width")) {
        return false;
    }
    if keys.contains(&"d") && !crate::units::pos(n("depth")) {
        return false;
    }
    if keys.contains(&"len") && !catalog::NO_LENGTH_APIS.contains(&typ) {
        let ok = if catalog::LEN_AUTO_APIS.contains(&typ) { n("length") >= 0.0 } else { n("length") > 0.0 };
        if !ok {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_straight_posts_what_the_classic_page_posts() {
        let it = seed_item("A-01");
        let a = api_item(&it);
        assert_eq!(
            Value::Object(a.clone()),
            json!({"type": "straight_rect", "name": "A-01", "width": 20, "depth": 12, "length": 59, "diameter": 12, "width_a": 20, "width_b": 20,
                   "end": "s_and_drive", "qty": 1, "gauge": "24", "seam": "pittsburgh", "end_a": "s_and_drive", "end_b": "s_and_drive",
                   "construction": "two_L", "drive_on": "auto", "bend_model": "none", "material": "galvanized", "gauge_table": "GALVANIZED",
                   "pressure": "2\" wg", "piece": "101", "location": "", "liner": "No Liner", "special": ""})
        );
        assert!(postable(&it, &a));
        assert_eq!(dims_for(&it), "20\u{d7}12 \u{d7} 59");
    }

    #[test]
    fn a_flanged_straight_is_a_pinwheel_and_a_pure_offset_is_panels_and_cheeks() {
        let mut it = seed_item("A-01");
        it.set("connIn", "TDC");
        it.set("connOut", "TDF");
        assert_eq!(eff_str_con(&it), "Pinwheel (4 broke panels)");
        assert_eq!(api_item(&it)["construction"], json!("pinwheel"));
        let mut off = seed_item("A-02");
        off.set("fit", "Offset");
        off.set("offy", "8");
        assert_eq!(trans_con_default(&off), "Panels + cheeks");
        assert_eq!(api_item(&off)["piece_construction"], json!("panels_cheeks"));
        assert_eq!(api_item(&off)["type"], json!("transition_rect"));
    }

    #[test]
    fn an_eccentric_round_sits_where_its_words_say() {
        let mut it = seed_item("A-01");
        it.set("fit", "Ecc sq-to-round");
        for (k, v) in [("w", "20"), ("d", "12"), ("dia", "10"), ("rxm", "central"), ("rym", "past_back"), ("rye", "2")] {
            it.set(k, v);
        }
        derive_round_pos(&mut it);
        assert_eq!((it.get("offx"), it.get("offy")), ("0", "3"));
        assert_eq!(round_pos_text(&it), "2\" past back");
        let fp = &api_item(&it)["fit_params"];
        assert_eq!(fp["offset_y"], json!(3));
    }

    #[test]
    fn an_item_with_no_size_is_not_posted() {
        let mut it = seed_item("A-01");
        it.set("w", "");
        assert!(!postable(&it, &api_item(&it)));
        let mut tap = seed_item("A-02");
        tap.set("fit", "Tap");
        assert!(!postable(&tap, &api_item(&tap)), "the engine does not cut a tap_rect");
    }
}
