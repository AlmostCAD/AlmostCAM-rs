//! An engine job's items put back on the takeoff (the classic `fromApiItem`, `mapEngineJob`
//! and `applyMapped` of its job-files code): the inverse of [`crate::item::api_item`], per
//! tile.
//!
//! An engine item (a saved job's `engine.items`, a drawing-set reader's job, a table's rows)
//! is put back on the takeoff as the tile that posts it:
//!
//! 1. every tile whose payload `type` is the item's type is a candidate;
//! 2. a tile's inverse map is read off the page's own code, not written down: each field is
//!    set to a number nobody uses on a throwaway item (the same `set_fit`, `set_field` and
//!    `api_item`) and the payload paths that moved are that field's;
//! 3. the candidate is built, run through `api_item` and diffed against the engine item key
//!    by key: keys the takeoff does not post (or posts differently) are listed, and
//!    `fit_params` it has no field for ride along in the item's own `fit_params`;
//! 4. the candidate with the fewest lost keys wins;
//! 5. the page then asks the engine whether the winner cuts what the original cuts (the key
//!    list is the reason, the engine's answer is the verdict: `job_import::compare_items`).
//!
//! Nothing is dropped silently: an item no tile can take comes back with a reason.

use crate::catalog::{self, SPEC_AUTO, Tile};
use crate::item::{Item, api_item, cuttable, derive_round_pos, js_number_text, postable};
use crate::takeoff::Takeoff;
use crate::units::parse_in;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// What an engine key reads as on the takeoff, per field (the classic `REV`).
const REV_CONN: &[(&str, &str)] = &[
    ("s_and_drive", "Slip & Drive"),
    ("tdc", "TDC"),
    ("tdf", "TDF"),
    ("pocket_2", "2\" Pocket"),
    ("pocket_lock", "Pocket Lock"),
    ("bar_slip", "Bar Slip"),
    ("hammer_lock", "Hammer Lock"),
    ("clinch_lock", "Clinch Lock"),
    ("ductmate", "Ductmate"),
    ("hem_half", "1/2\" Hem"),
    ("edge_3_4", "3/4\" Edge"),
    ("flange_out", "Flange out"),
    ("flange_in", "Flange in"),
    ("raw", "Raw"),
];
const REV_LOCK: &[(&str, &str)] = &[
    ("pittsburgh", "Pittsburgh"),
    ("lg_pittsburgh", "Large Pittsburgh"),
    ("button_punch", "Button punch snaplock"),
    ("butt_weld", "Butt weld"),
    ("grooved", "Grooved"),
    ("lap_weld", "Lap weld"),
    // the plain inch mark: the window's font has no double prime (docs/page-parity.md)
    ("sq2r_half_lap", "1/2\" Lap (sq2r)"),
];
const REV_MAT: &[(&str, &str)] = &[
    ("galvanized", "Galvanized"),
    ("stainless", "Stainless"),
    ("black_iron", "Black Iron"),
    ("aluminum", "Aluminum"),
];
const REV_DRIVE: &[(&str, &str)] = &[
    ("width", "Width sides"),
    ("depth", "Depth sides"),
    ("auto", "Auto (smaller side)"),
];
const REV_CON: &[(&str, &str)] = &[
    ("one_piece", "One-piece wrap"),
    ("four_panel", "4 panels (tab + pocket)"),
    ("pinwheel", "Pinwheel (4 broke panels)"),
    ("two_L", "Two L pieces"),
];
const REV_TRANS: &[(&str, &str)] = &[
    ("wrap_breaks", "Wrap w/ breaks"),
    ("panels_cheeks", "Panels + cheeks"),
    ("four_piece", "4 panels (book)"),
    ("four_panel_pitts", "4 panels (tab + pocket)"),
];

/// The takeoff's words for an engine construction key (a straight's `two_L`).
pub fn rev_con(key: &str) -> Option<&'static str> {
    rev(REV_CON, key)
}

fn rev(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|r| r.0 == key).map(|r| r.1)
}

/// The words of the fields the tile has no label for (the classic `FIELD_WORDS`).
fn field_words(k: &str) -> Option<&'static str> {
    Some(match k {
        "w" => "Width",
        "d" => "Depth",
        "len" => "Length",
        "w2" => "Width B",
        "d2" => "Depth B",
        "offx" => "Offset X",
        "offy" => "Offset Y",
        "dia" => "Diameter",
        "dia2" => "Second diameter",
        "throat" => "Throat radius",
        "angle" => "Angle",
        "gores" => "Gores",
        "bd" => "Branch height",
        "bl" => "Branch length",
        "bc" => "Throat leg A",
        "cd" => "Throat leg B",
        "ang" => "Angle",
        "str" => "Straight collar",
        "band" => "Band",
        "wall" => "Wall",
        "base" => "Base flange",
        "top" => "Top flange",
        "ret" => "Return",
        "hem" => "Hem",
        "endFl" => "End flange",
        "legOut" => "Skirt leg",
        "legIn" => "Collar leg",
        "rise" => "Shelf rise",
        "vaneCount" => "Vane count",
        _ => return None,
    })
}

/// Fields with a rule of their own (not "this field = that payload number").
const SPECIAL_KEYS: &[&str] = &["rxm", "rxe", "rym", "rye", "armA", "armB", "legS", "breaks"];

// ------------------------------------------------------------------ small JS-like helpers

fn is_auto(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => {
            let t = s.trim().to_lowercase();
            t == "auto" || t == "auto (spec)"
        }
        _ => false,
    }
}

fn num_of(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// A value as JavaScript's `String(v)` writes it.
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n
            .as_f64()
            .map(js_number_text)
            .unwrap_or_else(|| n.to_string()),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_string(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `Math.round(v * 1e6) / 1e6` as the takeoff's fields hold a number.
fn fmt_in(v: f64) -> String {
    js_number_text((v * 1e6 + 0.5).floor() / 1e6)
}

fn fmt_val(v: &Value) -> String {
    match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x.as_f64() {
                Some(n) => fmt_in(n),
                None => js_string(x),
            })
            .collect::<Vec<_>>()
            .join(", "),
        Value::Number(n) => n.as_f64().map(fmt_in).unwrap_or_else(|| n.to_string()),
        other => js_string(other),
    }
}

fn num_like(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            t.parse::<f64>().ok().filter(|x| x.is_finite())
        }
        _ => None,
    }
}

/// The classic `sameVal`: numbers within a hair, arrays item by item, words without case.
fn same_val(a: Option<&Value>, b: Option<&Value>) -> bool {
    let (a_null, b_null) = (a.is_none_or(Value::is_null), b.is_none_or(Value::is_null));
    match (a, b) {
        (None, None) => return true,
        (Some(Value::Null), Some(Value::Null)) => return true,
        _ => {}
    }
    if a_null || b_null {
        return false;
    }
    let (a, b) = (a.unwrap_or(&Value::Null), b.unwrap_or(&Value::Null));
    if let (Some(x), Some(y)) = (num_like(Some(a)), num_like(Some(b))) {
        return (x - y).abs() <= 1e-9 * 1f64.max(x.abs()).max(y.abs());
    }
    if let (Value::Array(x), Value::Array(y)) = (a, b) {
        return x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_val(Some(p), Some(q)));
    }
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return x.to_lowercase() == y.to_lowercase();
    }
    a == b
}

fn same_str(a: &str, b: &str) -> bool {
    match (
        num_like(Some(&Value::String(a.into()))),
        num_like(Some(&Value::String(b.into()))),
    ) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

fn get_path<'a>(o: &'a Value, path: &str) -> Option<&'a Value> {
    let mut v = o;
    for part in path.split('.') {
        v = v.as_object()?.get(part)?;
    }
    Some(v)
}

/// `{a: {b: 1}}` as `{"a.b": 1}`; arrays stay whole (the classic `flat`).
fn flat(o: &Value) -> Vec<(String, Value)> {
    fn walk(o: &Map<String, Value>, pre: &str, out: &mut Vec<(String, Value)>) {
        for (k, v) in o {
            let p = if pre.is_empty() {
                k.clone()
            } else {
                format!("{pre}.{k}")
            };
            match v {
                Value::Object(m) => walk(m, &p, out),
                _ => out.push((p, v.clone())),
            }
        }
    }
    let mut out = Vec::new();
    if let Value::Object(m) = o {
        walk(m, "", &mut out);
    }
    out
}

fn flat_get<'a>(f: &'a [(String, Value)], p: &str) -> Option<&'a Value> {
    f.iter().find(|x| x.0 == p).map(|x| &x.1)
}

/// The engine reads a round diameter under three spellings.
fn alias(p: &str) -> &'static [&'static str] {
    match p {
        "diameter" => &["dia", "fit_params.dia"],
        "dia" => &["diameter", "fit_params.dia"],
        "fit_params.dia" => &["diameter", "dia"],
        _ => &[],
    }
}

/// A value of the engine item at a path, or at one of its spellings (not null).
fn pick<'a>(o: &'a Value, p: &str) -> Option<&'a Value> {
    if let Some(v) = get_path(o, p).filter(|v| !v.is_null()) {
        return Some(v);
    }
    alias(p)
        .iter()
        .find_map(|a| get_path(o, a).filter(|v| !v.is_null()))
}

/// The key as the engine item says it, null included (JavaScript `!== undefined`).
fn said<'a>(e: &'a Value, k: &str) -> Option<&'a Value> {
    e.as_object().and_then(|m| m.get(k))
}

fn said_text(e: &Value, k: &str) -> Option<String> {
    said(e, k).map(js_string)
}

// ------------------------------------------------------------------ the standards' words

/// An engine key as the takeoff says it: Auto (spec), a built-in word, or the library label
/// of a key the shop added (`None` = not known here).
fn lib_word(
    std: Option<&Value>,
    grp: &str,
    table: &'static [(&'static str, &'static str)],
    key: Option<&Value>,
) -> Option<String> {
    let key = key?;
    if key.is_null() || key.as_str() == Some("") {
        return None;
    }
    if is_auto(Some(key)) {
        return Some(SPEC_AUTO.into());
    }
    let k = js_string(key);
    if let Some(w) = rev(table, &k) {
        return Some(w.into());
    }
    let e = std?.get(grp)?.get(&k)?;
    if !e.is_object() || e.get("hidden").is_some_and(truthy) {
        return None;
    }
    Some(
        match e
            .get("label")
            .and_then(Value::as_str)
            .filter(|l| !l.is_empty())
        {
            Some(l) => l.to_string(),
            None => k,
        },
    )
}

// ------------------------------------------------------------------ the tiles' inverse maps

/// What a tile does with each of its fields, read off its own code.
struct TileInfo {
    tile: &'static Tile,
    keys: Vec<&'static str>,
    /// Field -> the payload paths that moved with it, the field's own first.
    rank: HashMap<&'static str, Vec<String>>,
    typ: String,
}

fn fresh_item(tile: &Tile) -> Takeoff {
    let mut t = Takeoff::new();
    t.set_fit(tile.name);
    t
}

fn tile_info(tile: &'static Tile) -> Arc<TileInfo> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, Arc<TileInfo>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(i) = cache.lock().ok().and_then(|c| c.get(tile.name).cloned()) {
        return i;
    }
    let keys: Vec<&'static str> = tile.fields.iter().map(|f| f.0).collect();
    let mut info = TileInfo {
        tile,
        keys: keys.clone(),
        rank: HashMap::new(),
        typ: String::new(),
    };
    let base = fresh_item(tile);
    let a0 = Value::Object(api_item(&base.items[0]));
    info.typ = a0
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let f0 = flat(&a0);
    let mut moved: HashMap<&str, Vec<String>> = HashMap::new();
    let mut hits: HashMap<String, usize> = HashMap::new();
    for (i, k) in keys.iter().enumerate() {
        if SPECIAL_KEYS.contains(k) {
            continue;
        }
        let mut t = fresh_item(tile);
        t.set_field(k, &js_number_text(1000.0 + i as f64 * 8.0 + 0.125));
        let f1 = flat(&Value::Object(api_item(&t.items[0])));
        let m: Vec<String> = f1
            .iter()
            .filter(|(p, v)| {
                let v0 = flat_get(&f0, p);
                !same_val(Some(v), v0) || v0.is_none()
            })
            .map(|(p, _)| p.clone())
            .collect();
        for p in &m {
            *hits.entry(p.clone()).or_insert(0) += 1;
        }
        moved.insert(k, m);
    }
    for k in &keys {
        let Some(m) = moved.get(k) else { continue };
        let mut ranked: Vec<(usize, usize, &String)> =
            m.iter().enumerate().map(|(j, p)| (hits[p], j, p)).collect();
        ranked.sort_by_key(|x| (x.0, x.1));
        info.rank
            .insert(k, ranked.into_iter().map(|x| x.2.clone()).collect());
    }
    let info = Arc::new(info);
    if let Ok(mut c) = cache.lock() {
        c.insert(tile.name, info.clone());
    }
    info
}

fn field_label(info: &TileInfo, k: &str) -> String {
    info.tile
        .fields
        .iter()
        .find(|f| f.0 == k)
        .and_then(|f| f.1)
        .map(str::to_string)
        .or_else(|| field_words(k).map(str::to_string))
        .unwrap_or_else(|| k.to_string())
}

// ------------------------------------------------------------------ the pieces of one mapping

/// A key of the engine item the takeoff does not post as it was.
#[derive(Debug, Clone, PartialEq)]
pub struct Lost {
    pub key: String,
    pub was: Value,
    /// What the takeoff posts there (`None`: nothing).
    pub now: Option<Value>,
}

impl Lost {
    /// The classic `lostText`: `key: was -> now`.
    pub fn text(&self) -> String {
        format!(
            "{}: {} -> {}",
            self.key,
            self.was,
            self.now
                .as_ref()
                .map_or("not posted".to_string(), Value::to_string)
        )
    }
}

/// A field the takeoff states where the engine item left it to the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub key: String,
    pub field: String,
    pub now: Value,
}

/// The takeoff item a tile makes of an engine item, with what it could not carry.
#[derive(Debug, Clone)]
pub struct Built {
    pub item: Item,
    pub api: Map<String, Value>,
    pub lost: Vec<Lost>,
    pub added: Vec<Added>,
    /// The `fit_params` the tile has no field for, carried in the item.
    pub pass: Vec<String>,
    pub notes: Vec<String>,
    pub preset_miss: usize,
    pub cuttable: bool,
    pub postable: bool,
    pub size_fit: f64,
}

/// The winning tile for one engine item.
#[derive(Debug, Clone)]
pub struct Mapped {
    pub built: Built,
    pub tile: &'static str,
    pub score: f64,
}

/// One engine item put back on the takeoff, or why it cannot be.
#[derive(Debug, Clone)]
pub enum FromApi {
    Item(Box<Mapped>),
    No { why: String, tile: Option<String> },
}

/// The engine accepts a few spellings the takeoff does not post. The one that means
/// something else on the takeoff: a flat oval elbow's centreline `radius` is the takeoff's
/// Throat radius + half the width.
fn norm_engine(tile: &Tile, e: &Value) -> (Value, Vec<String>) {
    let fp = e.get("fit_params").filter(|f| f.is_object());
    if tile.api == "oval_elbow"
        && let Some(fp) = fp
        && let Some(radius) = num_of(fp.get("radius"))
        && num_of(fp.get("throat")).is_none()
        && let Some(width) = num_of(e.get("width"))
    {
        let mut out = e.clone();
        let throat = ((radius - width / 2.0) * 1e6).round() / 1e6;
        let throat = throat.max(0.0);
        if let Some(m) = out.get_mut("fit_params").and_then(Value::as_object_mut) {
            m.remove("radius");
            m.insert("throat".into(), crate::item::num(throat));
        }
        let note = format!(
            "centreline radius {} is shown as Throat radius {}",
            fmt_val(&Value::from(radius)),
            fmt_val(&Value::from(throat))
        );
        return (out, vec![note]);
    }
    (e.clone(), Vec::new())
}

/// The drawing's size and area (the classic `dxfMeasure`): the outline's box, and its area
/// less the holes'.
pub fn dxf_measure(outline: &[Value], holes: &[Value]) -> ([f64; 2], f64) {
    let mut bb = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    fn grow(bb: &mut [f64; 4], x: f64, y: f64) {
        bb[0] = bb[0].min(x);
        bb[1] = bb[1].min(y);
        bb[2] = bb[2].max(x);
        bb[3] = bb[3].max(y);
    }
    let rad = std::f64::consts::PI / 180.0;
    let run = |segs: &[Value], edge: bool, bb: &mut [f64; 4]| -> f64 {
        let mut a = 0.0;
        for s in segs {
            let n = |i: usize| s.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
            match s.get(0).and_then(Value::as_str) {
                Some("L") => {
                    if edge {
                        grow(bb, n(1), n(2));
                        grow(bb, n(3), n(4));
                    }
                    a += (n(1) * n(4) - n(3) * n(2)) / 2.0;
                }
                Some("C") => {
                    let (cx, cy, r) = (n(1), n(2), n(3));
                    if edge {
                        grow(bb, cx - r, cy - r);
                        grow(bb, cx + r, cy + r);
                    }
                    a += std::f64::consts::PI * r * r;
                }
                _ => {
                    let (cx, cy, r, a0, a1) = (n(1), n(2), n(3), n(4), n(5));
                    let (x0, y0) = (cx + r * (a0 * rad).cos(), cy + r * (a0 * rad).sin());
                    let (x1, y1) = (cx + r * (a1 * rad).cos(), cy + r * (a1 * rad).sin());
                    if edge {
                        grow(bb, x0, y0);
                        grow(bb, x1, y1);
                        let lo = (a0.min(a1) / 90.0).ceil() as i64;
                        let hi = (a0.max(a1) / 90.0).floor() as i64;
                        for k in lo..=hi {
                            let t = k as f64 * std::f64::consts::FRAC_PI_2;
                            grow(bb, cx + r * t.cos(), cy + r * t.sin());
                        }
                    }
                    let th = (a1 - a0) * rad;
                    a += (x0 * y1 - x1 * y0) / 2.0 + 0.5 * r * r * (th - th.sin());
                }
            }
        }
        a.abs()
    };
    let out = run(outline, true, &mut bb);
    let hole_area: f64 = holes
        .iter()
        .map(|h| run(h.as_array().map_or(&[][..], Vec::as_slice), false, &mut bb))
        .sum();
    let r6 = |x: f64| (x * 1e6 + 0.5).floor() / 1e6;
    ([r6(bb[2] - bb[0]), r6(bb[3] - bb[1])], r6(out - hole_area))
}

/// The round position of an eccentric square to round, said the shop's way.
fn round_pos(it: &mut Item, ox: f64, oy: f64) {
    let dia = if it.has("dia") {
        it.get("dia").to_string()
    } else {
        "12".into()
    };
    let r = parse_in(&dia) / 2.0;
    let (w, d) = (parse_in(it.get("w")), parse_in(it.get("d")));
    let tol = 1e-6;
    let axis = |off: f64, half: f64, plus: &str, minus: &str| -> (String, String) {
        if off.abs() < tol {
            return ("central".into(), "0".into());
        }
        let v = if off > 0.0 {
            off - half + r
        } else {
            -off - half + r
        };
        let side = if off > 0.0 { plus } else { minus };
        if v.abs() < tol {
            return (format!("flat_{side}"), "0".into());
        }
        (format!("past_{side}"), fmt_in(v))
    };
    let x = axis(ox, w / 2.0, "right", "left");
    let y = axis(oy, d / 2.0, "back", "front");
    it.set("rxm", &x.0);
    it.set("rxe", &x.1);
    it.set("rym", &y.0);
    it.set("rye", &y.1);
}

/// The takeoff item the tile makes of the engine item, with the keys it could not carry
/// (the classic `buildFor`).
fn build_for(info: &TileInfo, e0: &Value, id: &str, std: Option<&Value>) -> Built {
    let tile = info.tile;
    let (e, notes) = norm_engine(tile, e0);
    let mut sh = fresh_item(tile);
    // 1. the tile's own fields, in the tile's order (set_field also runs the derived updates)
    for k in &info.keys {
        if SPECIAL_KEYS.contains(k) {
            continue;
        }
        for p in info.rank.get(k).into_iter().flatten() {
            if let Some(v) = pick(&e, p) {
                sh.set_field(k, &fmt_val(v));
                break;
            }
        }
    }
    let mut it = sh.items[0].clone();
    let fp = e
        .get("fit_params")
        .filter(|f| f.is_object())
        .cloned()
        .unwrap_or(Value::Object(Map::new()));
    // 2. the item-level words
    it.id = id.to_string();
    if let Some(v) = said_text(&e, "qty") {
        it.set("qty", &v);
    }
    // SPEC ENGINE: a field the engine job leaves on "auto" is the takeoff's Auto (spec); a
    // shop-added library key is named by its library label
    if let Some(g) = said(&e, "gauge") {
        it.set(
            "gauge",
            &if is_auto(Some(g)) {
                "Auto".to_string()
            } else {
                js_string(g)
            },
        );
    }
    if let Some(m) = e
        .get("material")
        .and_then(Value::as_str)
        .and_then(|m| rev(REV_MAT, m))
    {
        it.set("mat", m);
    }
    let ea = if said(&e, "end_a").is_some() {
        said(&e, "end_a")
    } else {
        said(&e, "end")
    };
    if let Some(w) = lib_word(std, "ends", REV_CONN, ea) {
        it.set("connIn", &w);
    }
    if let Some(w) = lib_word(std, "ends", REV_CONN, said(&e, "end_b")) {
        it.set("connOut", &w);
    }
    if let Some(w) = lib_word(std, "seams", REV_LOCK, said(&e, "seam")) {
        it.set("lock", &w);
    }
    if let Some(w) = e
        .get("drive_on")
        .and_then(Value::as_str)
        .and_then(|d| rev(REV_DRIVE, d))
    {
        it.set("driveOn", w);
    }
    if is_auto(e.get("construction")) {
        it.set("construction", SPEC_AUTO);
    } else if let Some(w) = e
        .get("construction")
        .and_then(Value::as_str)
        .and_then(|c| rev(REV_CON, c))
    {
        it.set("construction", w);
    }
    if let Some(s) = e
        .get("spec")
        .filter(|s| !s.is_null() && !js_string(s).is_empty() && !is_auto(Some(s)))
    {
        it.set("spec", &js_string(s));
    }
    for (k, ek) in [
        ("pressure", "pressure"),
        ("piece", "piece"),
        ("location", "location"),
    ] {
        if let Some(v) = said_text(&e, ek) {
            it.set(k, &v);
        }
    }
    // system / phase / tag are the takeoff's own job-table tags (a label, never part of the cut)
    for k in ["system", "phase", "tag"] {
        if let Some(v) = said_text(&e, k) {
            it.set(k, &v);
        }
    }
    // SCOPE TAGS: labels of the work, carried as they are
    for k in ["drawing", "floor", "change_order", "user1", "user2"] {
        if let Some(v) = said(&e, k).filter(|v| !v.is_null()) {
            it.set(k, &js_string(v));
        }
    }
    for k in ["liner", "special"] {
        if let Some(v) = said_text(&e, k) {
            it.set(k, &v);
        }
    }
    if let Some(v) = said(&e, "end_a_flange") {
        it.set("flangeA", &fmt_val(v));
    }
    if let Some(v) = said(&e, "end_b_flange") {
        it.set("flangeB", &fmt_val(v));
    }
    if let Some(v) = said(&e, "end_flange")
        && !it.f.contains_key("flangeA")
    {
        it.set("flangeA", &fmt_val(v));
    }
    // 3. the words only some tiles have
    if tile.api == "transition_rect"
        && let Some(w) = e
            .get("piece_construction")
            .and_then(Value::as_str)
            .and_then(|c| rev(REV_TRANS, c))
    {
        it.set("transCon", w);
    }
    for (ek, dk, wk) in [
        ("wrap_lip_lead", "lipLeadDepth", "lipLeadDir"),
        ("wrap_lip_trail", "lipTrailDepth", "lipTrailDir"),
    ] {
        if let Some(l) = e.get(ek).filter(|l| l.is_object()) {
            it.set(dk, &l.get("depth").map_or("undefined".to_string(), fmt_val));
            it.set(
                wk,
                if l.get("direction").and_then(Value::as_str) == Some("down") {
                    "Down"
                } else {
                    "Up"
                },
            );
        }
    }
    // a custom part carries its drawing: the engine item's outline + holes become the
    // takeoff item's own (never the tile's sample plate)
    if tile.dxf
        && let Some(outline) = e
            .get("outline")
            .and_then(Value::as_array)
            .filter(|o| !o.is_empty())
    {
        let holes = e
            .get("holes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let (size, area) = dxf_measure(outline, &holes);
        let d = serde_json::json!({"outline": outline, "holes": holes, "size": size, "area": area, "uf": 1, "autoF": 1, "file": ""});
        it.set("dxf", &d.to_string());
        it.set("dxfSample", "false");
        it.set("dxfUnits", "auto");
        let turned = e.get("mirror").is_some_and(truthy);
        it.set("mirror", if turned { "Turned over" } else { "As drawn" });
        it.set(
            "partName",
            &e.get("part_name")
                .filter(|p| truthy(p))
                .map_or(String::new(), js_string),
        );
        it.set("w", &js_number_text(size[0]));
        it.set("d", &js_number_text(size[1]));
    }
    if tile.shoe_style
        && let Some(s) = fp.get("style").filter(|s| truthy(s))
    {
        it.set("shoeStyle", &js_string(s));
    }
    if tile.seam_on
        && let Some(s) = fp.get("seam_on").filter(|s| truthy(s))
    {
        it.set("seamOn", &js_string(s));
    }
    // a split four-panel face (standing seam): the item's own request rides back in
    let fsp = e
        .get("face_split")
        .filter(|f| f.is_object())
        .or_else(|| fp.get("face_split").filter(|f| f.is_object()));
    if tile.api == "straight_rect"
        && let Some(f) = fsp
    {
        it.set("fsplit", &f.to_string());
    }
    let keys = &info.keys;
    if keys.contains(&"breaks")
        && let Some(b) = fp.get("breaks").filter(|b| b.is_array())
    {
        it.set("breaks", &fmt_val(b));
    }
    if keys.contains(&"armA")
        && let Some(leg) = num_of(fp.get("throat_leg"))
    {
        let rh = num_of(fp.get("heel_radius")).unwrap_or_else(|| parse_in(it.get("w")));
        let s = fmt_in(leg + rh);
        it.set("armA", &s);
        it.set("armB", &s);
    }
    if tile.round_pos {
        let pick_off = |k: &str| {
            num_of(fp.get(k))
                .or_else(|| num_of(e.get(k)))
                .unwrap_or(0.0)
        };
        round_pos(&mut it, pick_off("offset_x"), pick_off("offset_y"));
    }
    derive_round_pos(&mut it);
    // 4. the engine's fit_params this tile has no field for ride in the item
    let mut a = api_item(&it);
    let mut fa = flat(&Value::Object(a.clone()));
    let fe = flat(&e);
    let mut pass: Vec<String> = Vec::new();
    let mut extra: Vec<(String, Value)> = Vec::new();
    for (p, v) in &fe {
        let Some(sub) = p.strip_prefix("fit_params.") else {
            continue;
        };
        if flat_get(&fa, p).is_none() {
            extra.push((sub.to_string(), v.clone()));
        }
    }
    if !extra.is_empty() {
        // arrays and objects keep their own shape (the flat split an object apart)
        let mut collapsed: Vec<(String, Value)> = Vec::new();
        for (k, v) in extra {
            if let Some((top, _)) = k.split_once('.') {
                let whole = fp.get(top).cloned().unwrap_or(Value::Null);
                if let Some(slot) = collapsed.iter_mut().find(|c| c.0 == top) {
                    slot.1 = whole;
                } else {
                    collapsed.push((top.to_string(), whole));
                }
            } else if let Some(slot) = collapsed.iter_mut().find(|c| c.0 == k) {
                slot.1 = v;
            } else {
                collapsed.push((k, v));
            }
        }
        let mut merged: Map<String, Value> =
            serde_json::from_str(it.get("fit_params")).unwrap_or_default();
        for (k, v) in &collapsed {
            merged.insert(k.clone(), v.clone());
        }
        pass = collapsed.into_iter().map(|c| c.0).collect();
        it.set("fit_params", &Value::Object(merged).to_string());
        a = api_item(&it);
        fa = flat(&Value::Object(a.clone()));
    }
    // 5. what is still different
    let mut lost = Vec::new();
    for (p, v) in &fe {
        if p == "name" || v.is_null() {
            continue;
        }
        // carried as the takeoff's own tag
        if matches!(p.as_str(), "system" | "phase" | "tag") && it.get(p) == js_string(v) {
            continue;
        }
        let mut va = flat_get(&fa, p);
        if va.is_none() {
            va = alias(p).iter().find_map(|al| flat_get(&fa, al));
        }
        if !same_val(Some(v), va) {
            lost.push(Lost {
                key: p.clone(),
                was: v.clone(),
                now: va.cloned(),
            });
        }
    }
    // what the takeoff says on a field the engine item did not (the engine's own default
    // was used there)
    let mut added = Vec::new();
    for k in &info.keys {
        let paths = info.rank.get(k).cloned().unwrap_or_default();
        if paths.is_empty() || paths.iter().any(|p| pick(&e, p).is_some()) {
            continue;
        }
        let p0 = &paths[0];
        let Some(v) = flat_get(&fa, p0).filter(|v| !v.is_null()) else {
            continue;
        };
        added.push(Added {
            key: p0.clone(),
            field: field_label(info, k),
            now: v.clone(),
        });
    }
    let preset_miss = tile
        .preset
        .iter()
        .filter(|(k, v)| it.f.get(*k).is_some_and(|have| !same_str(v, have)))
        .count();
    let width = e.get("width");
    let depth = e.get("depth");
    let same_dims =
        same_val(e.get("width2").or(width), width) && same_val(e.get("depth2").or(depth), depth);
    let size_fit = if tile.same_size {
        if same_dims { -1.0 } else { 1.0 }
    } else {
        0.0
    };
    Built {
        cuttable: cuttable(&it, &a),
        postable: postable(&it, &a),
        item: it,
        api: a,
        lost,
        added,
        pass,
        notes,
        preset_miss,
        size_fit,
    }
}

/// JavaScript truthiness of a value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// One engine item put back on the takeoff: the tile that posts it, the item and what the
/// tile could not carry (the classic `JF.fromApiItem`). `std` is the standards' data, for the
/// words of a shop's own connectors and seams.
pub fn from_api_item(e: &Value, id: &str, std: Option<&Value>) -> FromApi {
    let no = |why: String| FromApi::No { why, tile: None };
    if !e.is_object() {
        let what = match e {
            Value::Array(_) => "a list",
            Value::String(_) => "string",
            Value::Number(_) => "number",
            Value::Bool(_) => "boolean",
            _ => "object",
        };
        return no(format!("it is not an item ({what})"));
    }
    let typ = e
        .get("type")
        .filter(|t| truthy(t))
        .map(js_string)
        .unwrap_or_default();
    if typ.is_empty() {
        return no("it has no type".into());
    }
    let mut best: Option<Mapped> = None;
    let (mut any_tile, mut saw_est) = (false, false);
    for (order, tile) in catalog::all_tiles().enumerate() {
        let info = tile_info(tile);
        if info.typ != typ {
            continue;
        }
        if tile.est {
            saw_est = true;
            continue;
        }
        any_tile = true;
        let built = build_for(&info, e, id, std);
        let score = if built.postable { 0.0 } else { 1e6 }
            + built.lost.len() as f64 * 1000.0
            + built.pass.len() as f64 * 10.0
            + built.preset_miss as f64
            + built.size_fit * 0.5
            + order as f64 * 1e-3;
        if best.as_ref().is_none_or(|b| score < b.score) {
            best = Some(Mapped {
                built,
                tile: tile.name,
                score,
            });
        }
    }
    let Some(best) = best else {
        return no(if saw_est && !any_tile {
            format!(
                "the takeoff shows \"{typ}\" as an estimate only (it cannot be cut from the takeoff yet)"
            )
        } else {
            format!("the takeoff has no fitting that posts \"{typ}\"")
        });
    };
    if !best.built.cuttable {
        return FromApi::No {
            why: format!(
                "the cut engine does not build \"{typ}\" yet, so the takeoff keeps it as an estimate only"
            ),
            tile: Some(best.tile.into()),
        };
    }
    if !best.built.postable {
        return FromApi::No {
            why: format!(
                "the takeoff would not post it - a size the \"{}\" fitting needs is missing or zero",
                best.tile
            ),
            tile: Some(best.tile.into()),
        };
    }
    FromApi::Item(Box::new(best))
}

// ------------------------------------------------------------------ a whole engine job

/// An engine item no tile could take.
#[derive(Debug, Clone, PartialEq)]
pub struct Unmapped {
    pub name: String,
    pub typ: String,
    pub reason: String,
}

/// An item put on the takeoff with keys that did not come across as they were.
#[derive(Debug, Clone)]
pub struct Keyed {
    pub name: String,
    pub id: String,
    pub lost: Vec<Lost>,
    pub pass: Vec<String>,
    pub notes: Vec<String>,
    pub tile: String,
}

/// The engine item and the engine item the takeoff would post for it (what the engine is
/// asked to compare).
#[derive(Debug, Clone)]
pub struct Pair {
    pub name: String,
    pub a: Value,
    pub b: Value,
}

/// Every item of an engine job mapped onto the takeoff.
#[derive(Debug, Clone, Default)]
pub struct JobMap {
    pub items: Vec<Item>,
    pub next_id: u32,
    pub unmapped: Vec<Unmapped>,
    pub keyed: Vec<Keyed>,
    pub pairs: Vec<Pair>,
    pub tiles: BTreeMap<String, usize>,
    /// By engine item name: the fields the takeoff states that the engine item left open.
    pub added: BTreeMap<String, Vec<Added>>,
    /// Engine item name -> the takeoff id it got.
    pub id_of: BTreeMap<String, String>,
    pub job_spec: String,
}

/// Map every item of an engine job onto the takeoff (the classic `JF.mapEngineJob`).
pub fn map_engine_job(eng: &Value, std: Option<&Value>) -> JobMap {
    let mut out = JobMap::default();
    let list: &[Value] = eng
        .get("items")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let mut used: Vec<String> = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let nm = match e.get("name") {
            Some(n) if e.is_object() && !js_string(n).is_empty() => js_string(n),
            _ => format!("item {}", i + 1),
        };
        let mut id = nm.clone();
        let mut k = 2;
        while used.contains(&id) {
            id = format!("{nm} ({k})");
            k += 1;
        }
        match from_api_item(e, &id, std) {
            FromApi::No { why, .. } => out.unmapped.push(Unmapped {
                name: nm,
                typ: if e.is_object() {
                    e.get("type").map(js_string).unwrap_or_default()
                } else {
                    String::new()
                },
                reason: why,
            }),
            FromApi::Item(m) => {
                used.push(id.clone());
                out.id_of.insert(nm.clone(), id.clone());
                *out.tiles.entry(m.tile.to_string()).or_insert(0) += 1;
                if !m.built.lost.is_empty() || !m.built.pass.is_empty() || !m.built.notes.is_empty()
                {
                    out.keyed.push(Keyed {
                        name: nm.clone(),
                        id: id.clone(),
                        lost: m.built.lost.clone(),
                        pass: m.built.pass.clone(),
                        notes: m.built.notes.clone(),
                        tile: m.tile.to_string(),
                    });
                }
                out.added.insert(nm.clone(), m.built.added.clone());
                out.pairs.push(Pair {
                    name: nm,
                    a: e.clone(),
                    b: Value::Object(m.built.api.clone()),
                });
                out.items.push(m.built.item);
            }
        }
    }
    let mut max_n = 1u32;
    for it in &out.items {
        if let Some(n) = it.id.strip_prefix("A-").and_then(|d| {
            (!d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                .then(|| d.parse::<u32>().ok())
                .flatten()
        }) {
            max_n = max_n.max(n + 1);
        }
    }
    out.next_id = max_n.max(out.items.len() as u32 + 1);
    let spec = eng
        .get("job_defaults")
        .filter(|d| d.is_object())
        .and_then(|d| d.get("spec"));
    out.job_spec = spec
        .filter(|s| !is_auto(Some(s)) && truthy(s))
        .map(js_string)
        .unwrap_or_default();
    out
}

/// A takeoff that holds a job map's items (the classic `applyMapped`): the first item that
/// the report does not ask about is selected.
pub fn apply_mapped(t: &mut Takeoff, rep: &JobMap, doc: &Value, avoid: &[String]) {
    let skip: Vec<&String> = avoid.iter().filter_map(|nm| rep.id_of.get(nm)).collect();
    let sel = rep
        .items
        .iter()
        .find(|i| !skip.contains(&&i.id))
        .or_else(|| rep.items.first())
        .map(|i| i.id.clone());
    t.items = rep.items.clone();
    t.sel = sel;
    t.next_id = rep.next_id;
    t.kept_ui.remove("layout");
    if rep.job_spec.is_empty() {
        t.kept_ui.remove("jobSpec");
    } else {
        t.kept_ui
            .insert("jobSpec".into(), Value::String(rep.job_spec.clone()));
    }
    let eng = doc.get("engine");
    let text = |v: Option<&Value>| {
        v.filter(|v| !v.is_null())
            .map(js_string)
            .filter(|s| !s.is_empty())
    };
    let job = text(doc.get("job")).or_else(|| text(eng.and_then(|e| e.get("job"))));
    if let Some(j) = job.or_else(|| (!t.job_number.is_empty()).then(|| t.job_number.clone())) {
        t.job_number = j;
    } else {
        t.job_number = "1001".into();
    }
    t.proj = match doc.get("proj") {
        Some(v) if !v.is_null() => js_string(v),
        _ => text(eng.and_then(|e| e.get("proj"))).unwrap_or_default(),
    };
    t.toast = None;
    t.item_errs.clear();
    t.server_err.clear();
}
