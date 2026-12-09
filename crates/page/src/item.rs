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
        if self.has("fit") {
            self.get("fit")
        } else {
            "Straight duct"
        }
    }

    pub fn tile(&self) -> Option<&'static Tile> {
        catalog::tile_of(self.get("fit"))
    }

    /// A field's value, or what its row shows when it is cleared.
    pub fn shown(&self, k: &str) -> String {
        if self.has(k) {
            self.get(k).to_string()
        } else {
            field_fallback(self, k)
        }
    }

    /// A field's inches (0 when it does not read as a number).
    pub fn inches(&self, k: &str) -> f64 {
        parse_in(self.get(k))
    }
}

/// The seed item every new job starts from (the classic `seedItem`).
pub fn seed_item(id: &str) -> Item {
    let mut it = Item {
        id: id.to_string(),
        f: BTreeMap::new(),
    };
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
    let api = t.map_or("", |t| t.api);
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
        // the heel radius and the upper opening default to the width
        "heelR" | "de" => it.get("w").to_string(),
        // arms default to the heel radius: a straight leg of 0
        "armA" | "armB" => it.shown_or("heelR", "w"),
        "band" => "2".into(),
        // the branch height defaults to the trunk depth (a full-height branch)
        "bd" => it.shown_or("bd", "d"),
        // "0 = auto" / "0 = plate only" / "0 = flat wall": a cleared field posts 0
        "bl" if catalog::BRANCH_AUTO_APIS.contains(&api) => "0".into(),
        "len" if catalog::LEN_AUTO_APIS.contains(&api) => "0".into(),
        "dia2" if api == "shoe_tap" => "0".into(),
        "angle" if api == "shoe_tap" => "45".into(),
        "bc" | "cd" => "6".into(),
        _ => catalog::fdv(key).to_string(),
    }
}

/// A field a choice row hides on this item (the classic `g2Hidden`): neither shown nor
/// posted.
pub fn g2_hidden(it: &Item, key: &str) -> bool {
    let Some(t) = it.tile() else { return false };
    let Some((_, sel, on)) = t.gate.iter().find(|g| g.0 == key) else {
        return false;
    };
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
        out.insert(
            k.into(),
            if k == "angle" {
                num(js_parse_float(&v).filter(|x| !x.is_nan()).unwrap_or(0.0))
            } else {
                num(parse_in(&v))
            },
        );
    }
    for k in keys.iter().filter(|k| {
        k.starts_with("g_") && **k != "g_collar_dia" && **k != "g_collar_face" && !g2_hidden(it, k)
    }) {
        let v = it.shown(k).trim().to_string();
        if v.is_empty() {
            continue;
        }
        let val = if t.sels.iter().any(|s| s.key == *k) {
            if v.bytes().all(|b| b.is_ascii_digit()) {
                json!(js_parse_int(&v).unwrap_or(0))
            } else {
                json!(v)
            }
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
        let face = {
            let f = it.shown("g_collar_face");
            if f.is_empty() { "top".to_string() } else { f }
        };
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
    for (k, e) in [
        ("w2", "width2"),
        ("d2", "depth2"),
        ("offx", "offset_x"),
        ("offy", "offset_y"),
    ] {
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
    } else if let Some(dk) = ["dia", "g_main_dia", "g_dia_a"]
        .into_iter()
        .find(|k| has(k))
    {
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
    if head.is_empty() {
        t.name.to_string()
    } else {
        head
    }
}

impl Item {
    fn shown_or(&self, a: &str, b: &str) -> String {
        if self.has(a) {
            self.get(a).to_string()
        } else {
            self.get(b).to_string()
        }
    }
}

/// The size words of a square elbow's row (the classic `sqElbowProfile` `dims`): the
/// arms and heel radius, or the sq throat and heel elbow's openings, legs and turn. `None`
/// when the tile is not of that family, or the sizes are degenerate or refused.
fn sq_elbow_dims(it: &Item, t: &Tile) -> Option<String> {
    let w = or_num(it.inches("w"), 8.0);
    if t.api == "elbow_sq_throat_heel" {
        let bc = or_num(parse_in(it.get("bc")), 6.0);
        let cd = or_num(parse_in(it.get("cd")), 6.0);
        let de = or_num(parse_in(it.get("w2")), w);
        let ang = or_num(
            js_parse_float(if it.has("ang") { it.get("ang") } else { "90" })
                .filter(|v| !v.is_nan())
                .unwrap_or(90.0),
            90.0,
        )
        .clamp(15.0, 90.0);
        let ang_txt = format!("{ang:.prec$}\u{b0}", prec = usize::from(ang % 1.0 != 0.0));
        let mut s = format!("W1 {}", frac(w));
        if (de - w).abs() > 1e-6 {
            s += &format!(" -> W2 {}", frac(de));
        }
        s += &format!(" \u{b7} legs {} / {}", frac(bc), frac(cd));
        if (ang - 90.0).abs() > 1e-6 {
            s += &format!(" \u{b7} {ang_txt}");
        }
        return Some(s);
    }
    if !tile_has(t, "heelR") {
        return None;
    }
    let rh = or_num(parse_in(it.get("heelR")), w);
    let s = sq_leg_s(it, w);
    let leg = s + rh - w;
    if s <= 1e-9 && (rh - w).abs() <= 1e-9 {
        return None;
    }
    if rh <= 0.0 || leg < -1e-9 {
        return None;
    }
    Some(format!(
        "arms {} \u{b7} Rh {} \u{b7} 90\u{b0}",
        frac(rh + s),
        frac(rh)
    ))
}

/// A custom part's drawing as the item keeps it (the classic `it.dxf`): JSON text.
pub fn dxf_of(it: &Item) -> Option<Value> {
    serde_json::from_str(it.get("dxf")).ok()
}

/// A custom part's size words (the classic `dxfSizeText`): `24-1/2 x 12`.
pub fn dxf_size_text(it: &Item) -> String {
    let size = dxf_of(it).and_then(|d| d.get("size").cloned());
    match size.as_ref().and_then(Value::as_array) {
        Some(a) if a.len() >= 2 => {
            let s = |v: &Value| {
                frac(v.as_f64().unwrap_or(0.0))
                    .trim_end_matches('"')
                    .to_string()
            };
            format!("{} x {}", s(&a[0]), s(&a[1]))
        }
        _ => String::new(),
    }
}

/// The size words of an item's row (the classic `dimsFor`, for the tiles built here).
pub fn dims_for(it: &Item) -> String {
    let t = it.tile();
    let g = t.map(|t| t.family).unwrap_or("straight");
    let api = t.map_or("", |t| t.api);
    let dg = |k: &str| it.shown(k);
    let (w, d, len) = (it.get("w"), it.get("d"), it.get("len"));
    if let Some(t) = t
        && t.dxf
    {
        let sz = dxf_size_text(it);
        return format!("DXF {}", if sz.is_empty() { "\u{2014}" } else { &sz });
    }
    if let Some(t) = t
        && t.g2
    {
        return gap2_dims(it, t);
    }
    if let Some(t) = t
        && t.boot
    {
        return format!(
            "W1 {} -> W2 {} \u{b7} D {} \u{b7} L {} \u{b7} STR {}",
            dg("d"),
            dg("d2"),
            dg("w"),
            dg("len"),
            frac(boot_str(it))
        );
    }
    match g {
        "blank" => format!("{w}\" \u{d7} {len}\" blank"),
        _ if api == "flex_section" => format!("{w}\u{d7}{d} flex connector"),
        "elbow" => match t.and_then(|t| sq_elbow_dims(it, t)) {
            Some(sq) => format!("{w}\u{d7}{d} \u{b7} {sq}"),
            None if api == "elbow_sq_throat_heel" => {
                format!("{w}\u{d7}{d} \u{b7} sq throat & heel")
            }
            None => format!(
                "{w}\u{d7}{d} \u{b7} R{} \u{b7} {}\u{b0}",
                dg("throat"),
                dg("angle")
            ),
        },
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
        _ if api == "shoe_tap" => {
            let main = js_parse_float(&dg("dia2"))
                .filter(|v| !v.is_nan())
                .unwrap_or(0.0);
            let st = eff_shoe_style(it);
            format!(
                "\u{f8}{} shoe{}{} \u{b7} {st}",
                dg("dia"),
                if st == "boot" {
                    String::new()
                } else {
                    format!(" {}\u{b0}", dg("angle"))
                },
                if main > 0.0 {
                    format!(" on \u{f8}{} main", dg("dia2"))
                } else {
                    " on a flat wall".to_string()
                }
            )
        }
        "tap" => format!("{w}\u{d7}{d} tap \u{d7} {len}"),
        "endcap" => format!("{w} \u{d7} {d} cap"),
        "frame" => format!("{w} \u{d7} {d} opening \u{b7} {}\" band", dg("band")),
        "curb" if t.is_some_and(|t| t.corner == Some("end_flange")) => format!(
            "{w}\u{d7}{d} curb \u{b7} wall {} \u{b7} hem {} / {} in \u{b7} {} end flanges",
            dg("wall"),
            dg("hem"),
            dg("top"),
            dg("endFl")
        ),
        "curb" => format!(
            "{w}\u{d7}{d} curb \u{b7} wall {} \u{b7} {} out / {} in{}",
            dg("wall"),
            dg("base"),
            dg("top"),
            if js_parse_float(&dg("ret")).is_some_and(|v| v != 0.0 && !v.is_nan()) {
                format!(" / {} return", dg("ret"))
            } else {
                " / no return".to_string()
            }
        ),
        "curbadp" => format!(
            "{w}\u{d7}{d} -> {}\u{d7}{} adapter \u{b7} legs {} / {}{} \u{b7} Z",
            dg("w2"),
            dg("d2"),
            dg("legOut"),
            dg("legIn"),
            if js_parse_float(&dg("rise")).is_some_and(|v| v != 0.0 && !v.is_nan()) {
                format!(" \u{b7} rise {}", dg("rise"))
            } else {
                String::new()
            }
        ),
        "panel" => format!("{w} \u{d7} {d} plate"),
        "flatpanel" => {
            let n = it_breaks(it);
            format!(
                "{w} \u{d7} {len} panel{}",
                if n > 0 {
                    format!(" \u{b7} {n} break{}", if n > 1 { "s" } else { "" })
                } else {
                    String::new()
                }
            )
        }
        "cone" => format!(
            "\u{f8}{} -> \u{f8}{} \u{d7} {len}{}",
            dg("dia"),
            dg("dia2"),
            if api == "ecc_cone_reducer" {
                " \u{b7} ecc"
            } else {
                ""
            }
        ),
        "rwrap" => format!("\u{f8}{} \u{d7} {len}", dg("dia")),
        "gore" => format!(
            "\u{f8}{} \u{b7} {}\u{b0} \u{b7} {}-gore",
            dg("dia"),
            dg("angle"),
            dg("gores")
        ),
        "fish" => format!(
            "\u{f8}{} on \u{f8}{}{}",
            dg("dia"),
            dg("dia2"),
            if api == "round_lateral" {
                format!(" lateral {}\u{b0}", dg("angle"))
            } else {
                String::new()
            }
        ),
        "disc" => format!(
            "\u{f8}{}{}",
            dg("dia"),
            if api == "round_damper" {
                " damper"
            } else {
                " cap"
            }
        ),
        "oval" => oval_dims(it, api),
        "pants" if api == "tee_rect" || api == "cross_rect" => {
            let bh = dg("bd");
            let bullhead = (parse_in(&bh) - parse_in(d)).abs() < 1e-6;
            format!(
                "{w}\u{d7}{d} run \u{b7} {} {}\u{d7}{bh}{}",
                if api == "cross_rect" {
                    "2 branches"
                } else {
                    "branch"
                },
                dg("w2"),
                if bullhead { " bullhead" } else { "" }
            )
        }
        "pants" => format!("{w}\u{d7}{d} -> 2\u{d7}{}", dg("w2")),
        "rtee" => format!(
            "\u{f8}{} on \u{f8}{}{}",
            dg("dia"),
            dg("dia2"),
            if api == "round_cross" {
                " cross"
            } else {
                " tee"
            }
        ),
        "plate" => format!("{w}\u{d7}{d} plate + \u{f8}{}", dg("dia")),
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

fn it_breaks(it: &Item) -> usize {
    panel_breaks(it).len()
}

/// The flat oval family's row words (the classic `dimsFor` oval branch).
fn oval_dims(it: &Item, api: &str) -> String {
    let (w, d, len) = (it.get("w"), it.get("d"), it.get("len"));
    let dg = |k: &str| it.shown(k);
    match api {
        "oval_elbow" => format!(
            "{w}\u{d7}{d} oval \u{b7} {}\u{b0} \u{b7} {}-gore \u{b7} {}",
            dg("angle"),
            dg("gores"),
            if parse_in(w) > parse_in(d) {
                "hard way"
            } else {
                "easy way"
            }
        ),
        "oval_cap" => format!("{w}\u{d7}{d} oval cap"),
        "oval_tee" | "oval_tap" => format!(
            "\u{f8}{} on {w}\u{d7}{d} oval{}",
            dg("dia"),
            if api == "oval_tap" { " (tap)" } else { " tee" }
        ),
        "oval_to_round" => format!("{w}\u{d7}{d} oval -> \u{f8}{} \u{d7} {len}", dg("dia")),
        "oval_reducer" | "rect_to_oval" => format!(
            "{w}\u{d7}{d} -> {}\u{d7}{} oval \u{d7} {len}",
            dg("w2"),
            dg("d2")
        ),
        _ => format!("{w}\u{d7}{d} oval \u{d7} {len}"),
    }
}

/// Where the round of an eccentric square to round sits, in words.
pub fn round_pos_text(it: &Item) -> String {
    let word = |mode: &str, e: &str, plus: &str, minus: &str| {
        let v = if it.has(e) { it.get(e) } else { "0" };
        if mode == format!("flat_{plus}") || mode == format!("flat_{minus}") {
            format!("flat {}", if mode.ends_with(plus) { plus } else { minus })
        } else if mode == format!("past_{plus}") || mode == format!("past_{minus}") {
            format!(
                "{} past {}",
                frac(parse_in(v)),
                if mode.ends_with(plus) { plus } else { minus }
            )
        } else {
            String::new()
        }
    };
    let rxm = if it.has("rxm") {
        it.get("rxm")
    } else {
        "central"
    };
    let rym = if it.has("rym") {
        it.get("rym")
    } else {
        "central"
    };
    let parts: Vec<String> = [
        word(rxm, "rxe", "right", "left"),
        word(rym, "rye", "back", "front"),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    if parts.is_empty() {
        "central".into()
    } else {
        parts.join(", ")
    }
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
    let rxm = if it.has("rxm") {
        it.get("rxm").to_string()
    } else {
        "central".into()
    };
    let rym = if it.has("rym") {
        it.get("rym").to_string()
    } else {
        "central".into()
    };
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
    let pure = (w2 == 0.0 || w2 == it.inches("w"))
        && (d2 == 0.0 || d2 == it.inches("d"))
        && ((offx != 0.0) != (offy != 0.0))
        && it.inches("len") > 6.5;
    if pure {
        "Panels + cheeks"
    } else {
        "4 panels (tab + pocket)"
    }
}

/// The straight's construction as it will be cut (the classic `effStrCon`): the seeded
/// Two L pieces is the pinwheel while both ends are flanges.
pub fn eff_str_con(it: &Item) -> String {
    let stored = if it.has("construction") {
        it.get("construction")
    } else {
        "Two L pieces"
    };
    if stored != "Two L pieces" {
        return stored.to_string();
    }
    let (a, b) = (
        catalog::map_conn(it.get("connIn")),
        catalog::map_conn(it.get("connOut")),
    );
    let fl = |k: &str| k == "tdf" || k == "tdc";
    if fl(a) && fl(b) {
        "Pinwheel (4 broke panels)".into()
    } else {
        "Two L pieces".into()
    }
}

/// A number for the engine as JavaScript would post it (a whole number without a point).
pub fn num(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

/// The item's own `fit_params` (an object the file carried: the keys its tile has no field
/// for), laid over what the tile posts: a later one wins. True when the item has some.
fn merge_own_fit_params(it: &Item, fp: &mut Map<String, Value>) -> bool {
    match serde_json::from_str::<Value>(it.get("fit_params")) {
        Ok(Value::Object(own)) => {
            fp.extend(own);
            true
        }
        _ => false,
    }
}

/// A split four-panel face as the engine is asked (the classic `fsplitPost`): only on the
/// 4 panels construction, only the faces that say how.
fn fsplit_post(it: &Item) -> Option<Value> {
    let f = match serde_json::from_str::<Value>(it.get("fsplit")) {
        Ok(Value::Object(f)) => f,
        _ => return None,
    };
    if eff_str_con(it) != "4 panels (tab + pocket)" {
        return None;
    }
    let mut o = Map::new();
    for k in ["width", "depth"] {
        let Some(mode) = f
            .get(k)
            .and_then(|x| x.get("mode"))
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
        else {
            continue;
        };
        if mode == "at" {
            let at: Vec<Value> = f[k]
                .get("at")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|x| match x {
                            Value::Number(_) => x.clone(),
                            Value::String(s) => js_parse_float(s).map_or(Value::Null, num),
                            _ => Value::Null,
                        })
                        .collect()
                })
                .unwrap_or_default();
            o.insert(k.into(), json!({"mode": "at", "at": at}));
        } else {
            o.insert(k.into(), json!({"mode": mode}));
        }
    }
    if o.is_empty() {
        return None;
    }
    if let Some(s) = f
        .get("stands")
        .filter(|s| !s.is_null() && **s != json!(false) && **s != json!("") && **s != json!(0))
    {
        o.insert("stands".into(), s.clone());
    }
    Some(Value::Object(o))
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The engine's item of a takeoff item (the classic `apiItem`).
pub fn api_item(it: &Item) -> Map<String, Value> {
    let mm = it.tile();
    let pin = |s: &str| parse_in(s);
    let or = |k: &str, d: &str| {
        if it.has(k) {
            it.get(k).to_string()
        } else {
            d.to_string()
        }
    };
    let mut o = Map::new();
    let is_t = mm.is_some_and(|t| t.family == "trans4");
    let is_boot = mm.is_some_and(|t| t.boot);
    // only the plain transition and offset tile has the wrap choices; the ogee, the
    // pinwheel and the boot have their own fixed builds
    let is_plain = mm.is_some_and(|t| t.api == "transition_rect");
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
        o.insert(
            "width2".into(),
            num(if transition {
                pin(&or("w2", it.get("w")))
            } else {
                it.inches("w")
            }),
        );
        o.insert(
            "depth2".into(),
            num(if transition {
                pin(&or("d2", it.get("d")))
            } else {
                it.inches("d")
            }),
        );
        // the boot posts no offset_y: the engine's flat-back lock works it out
        o.insert(
            "offset_x".into(),
            num(if is_boot { 0.0 } else { pin(&or("offx", "0")) }),
        );
        if !is_boot {
            o.insert("offset_y".into(), num(pin(&or("offy", "0"))));
        }
        let con = if it.has("transCon") {
            it.get("transCon").to_string()
        } else {
            trans_con_default(it).to_string()
        };
        if is_plain {
            let pc = match con.as_str() {
                "Wrap w/ breaks" => "wrap_breaks",
                "Panels + cheeks" => "panels_cheeks",
                "4 panels (book)" => "four_piece",
                _ => "four_panel_pitts",
            };
            o.insert("piece_construction".into(), json!(pc));
        }
        // the boot's construction follows its straight collar
        if is_boot {
            let pc = if it.has("piece_construction") {
                it.get("piece_construction").to_string()
            } else if boot_str(it) > 0.0 {
                "two_piece_u_str".to_string()
            } else {
                "two_piece_u_scoop".to_string()
            };
            o.insert("piece_construction".into(), json!(pc));
        }
        if is_plain && con == "Wrap w/ breaks" {
            for (key, dk, dirk) in [
                ("wrap_lip_lead", "lipLeadDepth", "lipLeadDir"),
                ("wrap_lip_trail", "lipTrailDepth", "lipTrailDir"),
            ] {
                let depth = pin(&or(dk, "0"));
                if depth > 0.0 {
                    o.insert(key.into(), json!({"depth": num(depth), "direction": if it.get(dirk) == "Down" { "down" } else { "up" }}));
                }
            }
        }
    }
    let typ = if is_t {
        mm.map(|t| t.api)
            .filter(|a| matches!(*a, "ogee_offset" | "boot_rect" | "offset_pinwheel"))
            .unwrap_or("transition_rect")
    } else {
        mm.map(|t| t.api).unwrap_or("straight_rect")
    };
    o.insert("type".into(), json!(typ));
    o.insert("name".into(), json!(it.id));
    if let Some(t) = mm
        && t.boot
    {
        let mut fp = Map::new();
        fp.insert("straight".into(), num(boot_str(it)));
        merge_own_fit_params(it, &mut fp);
        o.insert("fit_params".into(), Value::Object(fp));
    } else if let Some(t) = mm
        && t.api == "offset_pinwheel"
    {
        o.insert("fit_params".into(), Value::Object(opw_fit(it)));
    } else if let Some(t) = mm
        && t.g2
    {
        let mut fp = gap2_fit(it, t);
        merge_own_fit_params(it, &mut fp);
        o.insert("fit_params".into(), Value::Object(fp));
    } else if let Some(t) = mm
        && t.family != "straight"
        && t.family != "trans4"
    {
        let fb = |k: &str| field_fallback(it, k);
        let mut fp = Map::new();
        fp.insert("dia".into(), num(pin(&or("dia", &fb("dia")))));
        fp.insert("dia2".into(), num(pin(&or("dia2", &fb("dia2")))));
        fp.insert("throat".into(), num(pin(&or("throat", &fb("throat")))));
        fp.insert(
            "angle".into(),
            num(js_parse_float(&or("angle", &fb("angle")))
                .filter(|v| !v.is_nan())
                .unwrap_or(0.0)),
        );
        fp.insert(
            "gores".into(),
            json!(js_parse_int(&or("gores", &fb("gores"))).unwrap_or(0)),
        );
        // the tile's own extra keys, in the classic's order (a later one wins)
        for part in [
            sq_elbow_fit(it, t),
            panel_fit(it, t),
            frame_fit(it, t),
            curb_fit(it, t),
            new_fittings_fit(it, t),
        ] {
            fp.extend(part);
        }
        if t.api == "ecc_square_to_round" {
            fp.insert("offset_x".into(), num(pin(&or("offx", "0"))));
            fp.insert("offset_y".into(), num(pin(&or("offy", "0"))));
        }
        if t.seam_on && it.has("seamOn") && it.get("seamOn") != "depth" {
            fp.insert("seam_on".into(), json!(it.get("seamOn")));
        }
        merge_own_fit_params(it, &mut fp);
        o.insert("fit_params".into(), Value::Object(fp));
    } else {
        // a straight or a transition posts the item's own `fit_params` and nothing else
        let mut fp = Map::new();
        if merge_own_fit_params(it, &mut fp) {
            o.insert("fit_params".into(), Value::Object(fp));
        }
    }
    o.insert("width".into(), num(it.inches("w")));
    o.insert(
        "depth".into(),
        num(if typ == "blank" || typ == "panel" {
            0.0
        } else {
            it.inches("d")
        }),
    );
    if let Some(t) = mm
        && t.g2
    {
        gap2_top(it, t, &mut o);
    }
    // the oval reducer and the rect to oval read their B end at the top level
    if mm.is_some_and(|t| t.api == "oval_reducer" || t.api == "rect_to_oval") {
        o.insert("width2".into(), num(pin(&or("w2", it.get("w")))));
        o.insert("depth2".into(), num(pin(&or("d2", it.get("d")))));
    }
    o.insert("length".into(), num(it.inches("len")));
    o.insert("diameter".into(), num(pin(&or("dia", "12"))));
    o.insert("width_a".into(), num(it.inches("w")));
    o.insert("width_b".into(), num(pin(&or("w2", it.get("w")))));
    let conn_in = it.get("connIn");
    o.insert("end".into(), json!(catalog::map_conn(conn_in)));
    o.insert(
        "qty".into(),
        json!(js_parse_int(it.get("qty")).filter(|v| *v != 0).unwrap_or(1)),
    );
    let gauge = it.get("gauge");
    o.insert(
        "gauge".into(),
        json!(if gauge == "Auto" { "auto" } else { gauge }),
    );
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
    if let Some(f) = fsplit_post(it) {
        o.insert("face_split".into(), f);
    }
    // MANUAL SEGMENTING: the cut lines drawn on this item's oversize pieces
    if let Ok(Value::Object(c)) = serde_json::from_str::<Value>(it.get("segCuts"))
        && !c.is_empty()
    {
        o.insert("segmenting".into(), json!("manual"));
        o.insert("segment_cuts".into(), Value::Object(c));
    }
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
    o.insert(
        "gauge_table".into(),
        json!(or("mat", "Galvanized").to_uppercase()),
    );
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
    // a custom part: the drawing itself rides the item (never a file path)
    if mm.is_some_and(|t| t.dxf) {
        let d = dxf_of(it);
        let part = |k: &str| d.as_ref().and_then(|d| d.get(k)).cloned();
        let size = part("size")
            .and_then(|v| v.as_array().cloned())
            .filter(|a| a.len() >= 2);
        o.insert("outline".into(), part("outline").unwrap_or(json!([])));
        o.insert("holes".into(), part("holes").unwrap_or(json!([])));
        o.insert("mirror".into(), json!(it.get("mirror") == "Turned over"));
        o.insert("part_name".into(), json!(it.get("partName").trim()));
        let side = |i: usize| size.as_ref().map_or(json!(0), |a| a[i].clone());
        o.insert("width".into(), side(0));
        o.insert("depth".into(), side(1));
        o.insert("length".into(), json!(0));
        o.insert("fit_params".into(), json!({}));
    }
    o
}

/// JavaScript's `a || b` on numbers: `b` when `a` is 0 or not a number.
pub(crate) fn or_num(a: f64, b: f64) -> f64 {
    if a == 0.0 || a.is_nan() { b } else { a }
}

/// The boot's straight collar (the classic `bootStr`): a blank is the preset 6", a typed 0
/// is zero (the U and scoop family).
pub fn boot_str(it: &Item) -> f64 {
    if !it.has("str") {
        return parse_in(catalog::fdv("str"));
    }
    parse_in(it.get("str")).max(0.0)
}

/// The shoe tap's style (the classic `effShoeStyle`): a boot on a round main, tilted on a
/// flat wall, unless the row says.
pub fn eff_shoe_style(it: &Item) -> String {
    if it.has("shoeStyle") {
        return it.get("shoeStyle").to_string();
    }
    let main = if it.has("dia2") { it.get("dia2") } else { "0" };
    if parse_in(main) > 0.0 {
        "boot"
    } else {
        "tilted"
    }
    .to_string()
}

/// The offset pinwheel's one axis (the classic `opwFit`): the engine takes a single
/// `offset` and its axis; both Offset X and Y typed is posted flagged, not summed.
pub fn opw_fit(it: &Item) -> Map<String, Value> {
    let ox = parse_in(if it.has("offx") { it.get("offx") } else { "0" });
    let oy = parse_in(if it.has("offy") { it.get("offy") } else { "0" });
    let axis_x = ox.abs() > 1e-9 && oy.abs() <= 1e-9;
    let mut fp = Map::new();
    fp.insert(
        "offset".into(),
        num(if axis_x { ox.abs() } else { oy.abs() }),
    );
    fp.insert("offset_axis".into(), json!(if axis_x { "x" } else { "y" }));
    if ox.abs() > 1e-9 && oy.abs() > 1e-9 {
        fp.insert("offset_both_axes".into(), json!(true));
    }
    fp
}

/// The straight leg of a square throat elbow (the classic `sqLegS`): the arm less the heel
/// radius, however the item is dimensioned; no silent clamp - the engine refuses a negative.
pub(crate) fn sq_leg_s(it: &Item, w: f64) -> f64 {
    let rh = or_num(parse_in(it.get("heelR")), w);
    if it.has("armA") {
        return parse_in(it.get("armA")) - rh;
    }
    if it.has("armB") {
        return parse_in(it.get("armB")) - rh;
    }
    parse_in(if it.has("legS") { it.get("legS") } else { "0" })
}

fn tile_has(t: &Tile, k: &str) -> bool {
    t.fields.iter().any(|f| f.0 == k)
}

/// The square elbow family's extra `fit_params` (the classic `sqElbowFit`), only for the
/// tiles whose rows expose those fields.
fn sq_elbow_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let w = it.inches("w");
    let mut out = Map::new();
    if tile_has(t, "heelR") {
        out.insert(
            "heel_radius".into(),
            num(or_num(parse_in(it.get("heelR")), w)),
        );
        out.insert("throat".into(), num(0.0));
        out.insert("angle".into(), num(90.0));
    }
    if tile_has(t, "armA") || tile_has(t, "legS") {
        out.insert("throat_leg".into(), num(sq_leg_s(it, w)));
    }
    if tile_has(t, "bc") {
        out.insert(
            "throat_vertical".into(),
            num(or_num(parse_in(it.get("bc")), 6.0)),
        );
        out.insert("angle".into(), num(90.0));
    }
    if tile_has(t, "cd") {
        out.insert(
            "throat_horizontal".into(),
            num(or_num(parse_in(it.get("cd")), 6.0)),
        );
    }
    if tile_has(t, "de") {
        out.insert("upper_width".into(), num(or_num(parse_in(it.get("de")), w)));
    }
    if t.api == "elbow_sq_throat_heel" {
        out.insert("upper_width".into(), num(or_num(parse_in(it.get("w2")), w)));
        // posted as typed (blank = 90): the engine takes 15 to 90 and refuses the rest by name
        let ang = js_parse_float(it.get("ang"))
            .filter(|v| !v.is_nan())
            .unwrap_or(90.0);
        out.insert("angle_deg".into(), num(ang));
    }
    out
}

/// The flat panel's break marks (the classic `panelBreaks`): inches across the width, the
/// ones that read as a number above 0.
pub fn panel_breaks(it: &Item) -> Vec<f64> {
    it.get("breaks")
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(parse_in)
        .filter(|v| *v > 0.0)
        .collect()
}

fn panel_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let mut out = Map::new();
    if tile_has(t, "breaks") {
        let b: Vec<Value> = panel_breaks(it).into_iter().map(num).collect();
        out.insert("breaks".into(), Value::Array(b));
    }
    out
}

/// The screen frame's band (the classic `frameFit`).
fn frame_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let mut out = Map::new();
    if tile_has(t, "band") {
        let b = if it.has("band") { it.get("band") } else { "2" };
        out.insert("band".into(), num(or_num(parse_in(b), 2.0)));
    }
    out
}

/// The curb family's `fit_params` (the classic `curbFit`): every field posted by name,
/// falling back to what the grid shows; a blank return or flange posts 0, a real value.
fn curb_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let n = |k: &str, d: &str| {
        let v = parse_in(if it.has(k) { it.get(k) } else { d });
        if v.is_finite() { v } else { 0.0 }
    };
    let mut out = Map::new();
    if t.api == "curb" {
        if t.corner == Some("end_flange") {
            out.insert("wall".into(), num(n("wall", "12")));
            out.insert("hem".into(), num(n("hem", "0.5")));
            out.insert("top_flange".into(), num(n("top", "2")));
            out.insert("end_flange".into(), num(n("endFl", "1.125")));
            out.insert("base_flange".into(), num(0.0));
            out.insert("return".into(), num(0.0));
            out.insert("corner".into(), json!("end_flange"));
            out.insert("end_flange_on".into(), json!("depth"));
            return out;
        }
        out.insert("wall".into(), num(n("wall", "12")));
        out.insert("base_flange".into(), num(n("base", "3")));
        out.insert("top_flange".into(), num(n("top", "2")));
        out.insert(
            "return".into(),
            num(if tile_has(t, "ret") {
                n("ret", "1")
            } else {
                0.0
            }),
        );
        out.insert("corner".into(), json!("miter"));
    }
    if t.api == "curb_adapter" {
        let w2 = if it.has("w2") {
            it.get("w2")
        } else {
            it.get("w")
        };
        let d2 = if it.has("d2") {
            it.get("d2")
        } else {
            it.get("d")
        };
        out.insert("w2".into(), num(n("w2", w2)));
        out.insert("d2".into(), num(n("d2", d2)));
        out.insert("band_outer".into(), num(n("legOut", "2")));
        out.insert("band_inner".into(), num(n("legIn", "2")));
        out.insert("rise".into(), num(n("rise", "0")));
        out.insert("direction".into(), json!("z"));
    }
    out
}

/// The other new fittings' `fit_params` (the classic `newFittingsFit`), by the tile's api.
fn new_fittings_fit(it: &Item, t: &Tile) -> Map<String, Value> {
    let api = t.api;
    let pin = |s: &str| parse_in(s);
    let or_s = |k: &str, d: &str| {
        if it.has(k) {
            it.get(k).to_string()
        } else {
            d.to_string()
        }
    };
    let int_or = |s: &str, d: i64| js_parse_int(s).filter(|v| *v != 0).unwrap_or(d);
    let mut out = Map::new();
    if api == "gore_elbow" {
        out.insert("pieces".into(), json!(int_or(&or_s("gores", "5"), 5)));
    }
    if api == "rect_tap" {
        out.insert("tap_width".into(), num(pin(it.get("w"))));
        out.insert("tap_depth".into(), num(pin(it.get("d"))));
        out.insert("insertion_depth".into(), num(pin(it.get("len"))));
    }
    if api == "shoe_tap" {
        out.insert("dia".into(), num(pin(&or_s("dia", "12"))));
        let ang = js_parse_float(&or_s("angle", "45")).filter(|v| *v != 0.0 && !v.is_nan());
        out.insert("angle_deg".into(), num(ang.unwrap_or(45.0)));
        out.insert("straight_extra".into(), num(pin(it.get("len"))));
        out.insert("trunk_dia".into(), num(pin(&or_s("dia2", "0"))));
        out.insert("style".into(), json!(eff_shoe_style(it)));
    }
    if api == "tee_rect" || api == "cross_rect" {
        // a plan-view tee: the branch leaves the side of the run; its height across that face
        // is Branch height (the trunk depth: a full-height, bullhead branch), its width along
        // the run is Branch width
        let bd = if it.has("bd") {
            it.get("bd")
        } else {
            it.get("d")
        };
        let w2 = if it.has("w2") {
            it.get("w2")
        } else {
            it.get("w")
        };
        out.insert("branch_width".into(), num(pin(bd)));
        out.insert("branch_depth".into(), num(pin(w2)));
        out.insert("branch_length".into(), num(pin(&or_s("bl", "12"))));
        out.insert("branch_face".into(), json!("depth1"));
    }
    if catalog::BRANCH_AUTO_APIS.contains(&api) {
        out.insert("branch_length".into(), num(pin(&or_s("bl", "0"))));
    }
    if api == "oval_elbow" {
        out.insert("pieces".into(), json!(int_or(&or_s("gores", "5"), 5)));
    }
    if api == "oval_cap" {
        out.insert("collar".into(), num(pin(&or_s("len", "0"))));
    }
    if api == "elbow_sq_throat_heel" || api == "radius_elbow" {
        // the vaned tile's cleared Vane count posts the 3 its grid shows
        let vc = if it.has("vaneCount") {
            it.get("vaneCount").to_string()
        } else if tile_has(t, "vaneCount") {
            field_fallback(it, "vaneCount")
        } else {
            "0".to_string()
        };
        let vc = js_parse_int(&vc).unwrap_or(0);
        if vc > 0 {
            out.insert("vanes".into(), json!(true));
            out.insert("vane_count".into(), json!(vc));
        }
    }
    out
}

/// Whether the engine can be asked to cut the item at all: a type it builds.
pub fn cuttable(it: &Item, a: &Map<String, Value>) -> bool {
    // an EST tile is display only, whatever type it posts as
    it.tile().is_some_and(|t| !t.est)
        && a.get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| almostcam_engine::pipeline::SUPPORTED_TYPES.contains(&t))
}

/// Whether the item goes to the engine (the classic `postable`): a type it cuts, and the
/// sizes its tile shows filled in.
pub fn postable(it: &Item, a: &Map<String, Value>) -> bool {
    if !cuttable(it, a) {
        return false;
    }
    let t = it.tile();
    let keys: Vec<&str> = t
        .map(|t| t.fields.iter().map(|f| f.0).collect())
        .unwrap_or_else(|| vec!["w", "d", "len"]);
    // a custom part posts once it holds a drawing
    if t.is_some_and(|t| t.dxf) {
        return a
            .get("outline")
            .and_then(Value::as_array)
            .is_some_and(|o| !o.is_empty());
    }
    let n = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let typ = a.get("type").and_then(Value::as_str).unwrap_or("");
    if keys.contains(&"w") && !crate::units::pos(n("width")) {
        return false;
    }
    if keys.contains(&"d") && !crate::units::pos(n("depth")) {
        return false;
    }
    if keys.contains(&"len") && !catalog::NO_LENGTH_APIS.contains(&typ) {
        let ok = if catalog::LEN_AUTO_APIS.contains(&typ) {
            n("length") >= 0.0
        } else {
            n("length") > 0.0
        };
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
        for (k, v) in [
            ("w", "20"),
            ("d", "12"),
            ("dia", "10"),
            ("rxm", "central"),
            ("rym", "past_back"),
            ("rye", "2"),
        ] {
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
        assert!(
            !postable(&tap, &api_item(&tap)),
            "the engine does not cut a tap_rect"
        );
    }
}
