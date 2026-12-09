//! The Shop Standards tab's model: the rows a standards file gives (a row per key), the
//! checks a typed value must pass, and SAVE & LOCK, CANCEL and UNDO as the classic page's
//! `loadStandards`, `stdRowError`, `saveStandards`, `cancelStandards` and
//! `undoStandardsSave` do them (`index.html`). Nothing here holds a shop number: every value
//! shown is the file's.
//!
//! The file is written by `almostcam_labels::standards_save` (the checks the classic server
//! makes before it writes), so this tab and `/api/standards` accept and refuse alike.

use crate::speclib::Draft;
use crate::units::parse_in;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::PathBuf;

/// Whether a row's number was confirmed by the shop on cut parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Measured,
    Verify,
    Info,
}

impl Flag {
    /// The tag's word.
    pub fn word(self) -> &'static str {
        match self {
            Flag::Measured => "MEASURED",
            Flag::Info => "INFO",
            Flag::Verify => "VERIFY",
        }
    }
}

/// One row: a key of the file, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub val: String,
    pub unit: String,
    pub flag: Flag,
    /// A text row (the company card): no number checks, no status.
    pub text: bool,
    pub path: Vec<String>,
}

/// A card of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
}

// ---------------------------------------------------------------- reading the file

/// The value at `path` (a name for a set of values, a position for a list).
pub fn get<'a>(v: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut cur = v;
    for k in path {
        cur = match cur {
            Value::Object(o) => o.get(k)?,
            Value::Array(a) => a.get(k.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// JavaScript's truthiness of a stored value.
pub fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// A number the way JavaScript writes it (`12`, `0.3125`).
pub fn js_num(f: f64) -> String {
    if f == 0.0 {
        "0".into()
    } else if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21 {
        format!("{f:.0}")
    } else {
        format!("{f}")
    }
}

/// A stored number as a value that writes the way a page's JSON writes it (a whole number
/// without a point).
pub fn num_value(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
    }
}

/// `String(v ?? '')`.
pub fn js_string(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_num(n.as_f64().unwrap_or(0.0)),
        Some(Value::Array(a)) => a.iter().map(|x| js_string(Some(x))).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// The page's `stdShow`: a number rounded to six places, anything else as its text.
pub fn show(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => js_num((n.as_f64().unwrap_or(0.0) * 1e6).round() / 1e6),
        other => js_string(other),
    }
}

/// A number typed the way a shop writes it: `5/16`, `1-1/4`, `1 1/4`, `.5`, `0.3125`, with a
/// unit word after it (`in`, `ipm`, `deg`, `min`) or a `$` before it; `None` when it is not
/// a number (the classic's `inchStrict`).
pub fn inch_strict(s: &str) -> Option<f64> {
    let mut t = s.trim();
    if let Some(r) = t.strip_prefix('$') {
        t = r.trim_start();
    }
    let lower = t.to_ascii_lowercase();
    let mut cut = 0usize;
    for suf in ["\"", "\u{2033}", "in.", "in", "inches", "inch", "ipm", "deg", "\u{b0}", "min"] {
        if lower.ends_with(suf) && suf.len() > cut {
            cut = suf.len();
        }
    }
    let t = t[..t.len() - cut].trim();
    if t.is_empty() {
        return None;
    }
    let (sign, t) = match t.chars().next() {
        Some('-') => (-1.0, t[1..].trim()),
        Some('\u{2212}') => (-1.0, t['\u{2212}'.len_utf8()..].trim()),
        Some('+') => (1.0, t[1..].trim()),
        _ => (1.0, t),
    };
    if !is_plain_number(t) {
        return None;
    }
    if let Some(i) = t.rfind('/')
        && t[i + 1..].chars().all(|c| c == '0')
    {
        return None;
    }
    let v = parse_in(t);
    v.is_finite().then_some(sign * v)
}

/// `^(?:\d+(?:\.\d*)?|\.\d+|\d+\/\d+|\d+[\s-]+\d+\/\d+)$`.
fn is_plain_number(t: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if t.contains('/') {
        let Some((head, den)) = t.split_once('/') else { return false };
        if !digits(den) {
            return false;
        }
        if digits(head) {
            return true;
        }
        // a whole number, a gap of spaces or hyphens, the numerator
        let nstart = head.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + head[i..].chars().next().map_or(1, char::len_utf8));
        let (rest, num) = head.split_at(nstart);
        let whole = rest.trim_end_matches(|c: char| c.is_whitespace() || c == '-');
        return digits(num) && digits(whole) && whole.len() < rest.len();
    }
    if let Some((a, b)) = t.split_once('.') {
        return (a.is_empty() && digits(b)) || (digits(a) && (b.is_empty() || digits(b)));
    }
    digits(t)
}

/// The nearest enclosing block's flag (`measured` / `verify` set in the file), never
/// assumed: no flag found reads VERIFY.
fn flag_of(d: &Value, path: &[String]) -> Flag {
    for i in (1..path.len()).rev() {
        let Some(o) = get(d, &path[..i]).and_then(Value::as_object) else { continue };
        if o.get("measured") == Some(&Value::Bool(true)) {
            return Flag::Measured;
        }
        if o.get("verify") == Some(&Value::Bool(true)) || js_truthy(o.get("_verify")) {
            return Flag::Verify;
        }
        if o.get("verify") == Some(&Value::Bool(false)) || o.get("measured") == Some(&Value::Bool(false)) {
            return if o.get("measured") == Some(&Value::Bool(false)) { Flag::Verify } else { Flag::Measured };
        }
    }
    Flag::Verify
}

fn p(path: &[&str]) -> Vec<String> {
    path.iter().map(|s| s.to_string()).collect()
}

fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// The cards the file gives, in the file's order (`loadStandards`).
pub fn groups(d: &Value) -> Vec<Group> {
    let row = |label: &str, path: Vec<String>, unit: &str| Row {
        label: label.to_string(),
        val: js_string(get(d, &path)),
        unit: unit.to_string(),
        flag: flag_of(d, &path),
        text: false,
        path,
    };
    let trow = |label: &str, path: Vec<String>| Row {
        label: label.to_string(),
        val: js_string(get(d, &path)),
        unit: String::new(),
        flag: Flag::Info,
        text: true,
        path,
    };
    let feeds = d.get("cam").and_then(|c| c.get("feeds_by_gauge")).and_then(Value::as_object);
    let mut feed_keys: Vec<&String> = feeds.map(|f| f.keys().filter(|k| !k.starts_with('_')).collect()).unwrap_or_default();
    feed_keys.sort_by(|a, b| {
        let (x, y) = (a.parse::<f64>().unwrap_or(f64::NAN), b.parse::<f64>().unwrap_or(f64::NAN));
        y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal)
    });
    let feed_rows: Vec<Row> = feed_keys
        .iter()
        .map(|ga| Row {
            label: format!("{ga} ga"),
            val: js_string(feeds.and_then(|f| f.get(*ga))),
            unit: "ipm".into(),
            flag: if js_truthy(feeds.and_then(|f| f.get("_verify"))) { Flag::Verify } else { Flag::Measured },
            text: false,
            path: p(&["cam", "feeds_by_gauge", ga]),
        })
        .collect();
    let mut seg = Vec::new();
    for sk in keys(d.get("segmenting").and_then(|s| s.get("seams"))) {
        let lab = d["segmenting"]["seams"][&sk].get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(&sk).to_string();
        for (word, key) in [("male allowance", "male"), ("female allowance", "female"), ("notch depth", "notch")] {
            seg.push(row(&format!("{lab} \u{2014} {word}"), p(&["segmenting", "seams", &sk, key]), "in"));
        }
    }
    if d.get("segmenting").is_some_and(|s| js_truthy(Some(s))) {
        seg.push(row("Most segmenting cuts each way", p(&["segmenting", "max_cuts"]), ""));
    }
    for kk in keys(d.get("accessories").and_then(|s| s.get("kinds"))) {
        let lab = d["accessories"]["kinds"][&kk].get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(&kk).to_string();
        seg.push(row(&format!("{lab} \u{2014} stick length"), p(&["accessories", "kinds", &kk, "stock_lengths", "0"]), "in"));
        seg.push(row(&format!("{lab} \u{2014} kerf"), p(&["accessories", "kinds", &kk, "kerf"]), "in"));
        seg.push(row(&format!("{lab} \u{2014} add per cut"), p(&["accessories", "kinds", &kk, "add"]), "in"));
    }
    let mut mat = Vec::new();
    for mk in ["stainless", "black_iron", "aluminum"] {
        let Some(m) = d.get("materials").and_then(|m| m.get(mk)).filter(|m| js_truthy(Some(m))) else { continue };
        let mut gs: Vec<String> = keys(m.get("gauges"));
        gs.sort_by(|a, b| {
            let (x, y) = (a.parse::<f64>().unwrap_or(f64::NAN), b.parse::<f64>().unwrap_or(f64::NAN));
            y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal)
        });
        let lab = m.get("label").and_then(Value::as_str).unwrap_or(mk);
        for ga in gs {
            let feed = m["gauges"][&ga].get("feed").filter(|v| !v.is_null());
            if feed.is_none() {
                continue;
            }
            mat.push(Row {
                label: format!("{lab} {ga} ga"),
                val: js_string(feed),
                unit: "ipm".into(),
                flag: Flag::Verify,
                text: false,
                path: p(&["materials", mk, "gauges", &ga, "feed"]),
            });
        }
    }
    let g = |title: &str, rows: Vec<Row>| Group { title: title.to_string(), rows };
    vec![
        g(
            "COMPANY / SHOP INFO \u{2014} HEADER & LABELS",
            vec![
                trow("Company name", p(&["company", "name"])),
                trow("Header line (machine)", p(&["company", "machine"])),
                trow("Address", p(&["company", "address"])),
                trow("City / State / ZIP", p(&["company", "city_state_zip"])),
                trow("Phone", p(&["company", "phone"])),
                trow("Email", p(&["company", "email"])),
                trow("Website", p(&["company", "website"])),
            ],
        ),
        g(
            "SEAM ALLOWANCES",
            vec![
                row("Pittsburgh pocket", p(&["seams", "pittsburgh", "allow_a"]), "in"),
                row("Pittsburgh tab", p(&["seams", "pittsburgh", "allow_b"]), "in"),
                row("Snaplock female", p(&["seams", "button_punch", "allow_a"]), "in"),
                row("Snaplock male", p(&["seams", "button_punch", "allow_b"]), "in"),
                row("LG Pittsburgh pocket", p(&["seams", "lg_pittsburgh", "allow_a"]), "in"),
                row("LG Pittsburgh tab", p(&["seams", "lg_pittsburgh", "allow_b"]), "in"),
            ],
        ),
        g(
            "END CONNECTORS",
            vec![
                row("Slip & Drive edge", p(&["ends", "s_and_drive", "allow"]), "in"),
                row("TDC flange (1-7/8)", p(&["ends", "tdc", "allow"]), "in"),
                row("TDF flange (1-1/4)", p(&["ends", "tdf", "allow"]), "in"),
                row("2\" pocket", p(&["ends", "pocket_2", "allow"]), "in"),
                row("3/4\" edge", p(&["ends", "edge_3_4", "allow"]), "in"),
                row("Pocket lock", p(&["ends", "pocket_lock", "allow"]), "in"),
                row("Bar slip", p(&["ends", "bar_slip", "allow"]), "in"),
                row("Hammer lock", p(&["ends", "hammer_lock", "allow"]), "in"),
                row("Clinch lock", p(&["ends", "clinch_lock", "allow"]), "in"),
                row("1/2\" hem", p(&["ends", "hem_half", "allow"]), "in"),
                row("Flange seam setback \u{2014} TDC & TDF (Pittsburgh)", p(&["ends", "tdf", "seam_setback"]), "in"),
            ],
        ),
        g(
            "NOTCHING",
            vec![
                row("S&D notch splay", p(&["ends", "s_and_drive", "notch_splay_deg"]), "deg"),
                row("Flange entry chamfer \u{2014} TDC & TDF", p(&["ends", "tdf", "notch_chamfer_45"]), "in"),
                row("Seam relief taper", p(&["cam", "taper_deg"]), "deg"),
                row("Witness nick depth", p(&["cam", "witness_nick_depth"]), "in"),
            ],
        ),
        g(
            "NESTING & MACHINE",
            vec![
                row("Coil width", p(&["cam", "coil_width"]), "in"),
                row("Table length (longest part)", p(&["cam", "max_nest_x"]), "in"),
                row("Edge margin", p(&["cam", "sheet_margin"]), "in"),
                row("Coil side hold-off (0 = use the full coil)", p(&["cam", "coil_edge_margin"]), "in"),
                row("Part gap", p(&["cam", "part_gap"]), "in"),
                row("Allow rotation (1=on 0=off)", p(&["cam", "allow_rotation"]), ""),
                row("True-shape nesting (1=on 0=column)", p(&["cam", "nest_true_shape"]), ""),
                row("Free-angle sweep step (0=edges only)", p(&["cam", "nest_angle_step_deg"]), "deg"),
                row("Kerf (info)", p(&["cam", "kerf"]), "in"),
            ],
        ),
        g("NEST \u{2014} SEGMENTING SEAM & ACCESSORY STOCK", seg),
        g(
            "ESTIMATING \u{2014} SHOP RATES ($ ESTIMATES ONLY, NEVER CUT GEOMETRY)",
            vec![
                row("Galvanized", p(&["estimating", "material_per_lb", "galvanized"]), "$/lb"),
                row("Stainless", p(&["estimating", "material_per_lb", "stainless"]), "$/lb"),
                row("Black iron", p(&["estimating", "material_per_lb", "black_iron"]), "$/lb"),
                row("Aluminum", p(&["estimating", "material_per_lb", "aluminum"]), "$/lb"),
                row("Shop labor rate", p(&["estimating", "labor_rate_per_hour"]), "$/hr"),
                row("Labor per piece", p(&["estimating", "labor_min_per_piece"]), "min"),
                row("Labor per sq ft", p(&["estimating", "labor_min_per_sf"]), "min"),
                row("Accessories per connector end", p(&["estimating", "accessory_per_conn_end"]), "$"),
            ],
        ),
        g("FEED RATES BY GAUGE \u{2014} GALV (VULCAN)", feed_rows),
        g("MATERIAL FEEDS", mat),
    ]
}

/// The order the cards are shown in: the numbers that drive the cut first, the $ rates
/// next, the company card last (`stdRank`); cards of one rank keep the file's order.
pub fn order(gs: &[Group]) -> Vec<usize> {
    let rank = |t: &str| ["SEAM", "END", "NOTCH", "NEST", "FEED", "MATERIAL", "ESTIMAT", "COMPANY"].iter().position(|p| t.starts_with(p)).unwrap_or(8);
    let mut ix: Vec<usize> = (0..gs.len()).collect();
    ix.sort_by_key(|&i| (rank(&gs[i].title), i));
    ix
}

// ---------------------------------------------------------------- the checks

/// The range a row's number must be in (a check, not a shop number).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Rule {
    pub flag: bool,
    pub max: Option<f64>,
    pub gt: bool,
    pub why: &'static str,
    pub fmt: &'static str,
}

pub fn rule(r: &Row) -> Rule {
    let last = r.path.last().map(String::as_str).unwrap_or("");
    let prev = r.path.len().checked_sub(2).map(|i| r.path[i].as_str()).unwrap_or("");
    if last == "allow_rotation" || last == "nest_true_shape" {
        return Rule { flag: true, ..Rule::default() };
    }
    if r.unit == "deg" {
        return Rule { max: Some(90.0), ..Rule::default() };
    }
    if r.unit == "ipm" {
        return Rule { gt: true, max: Some(2000.0), why: "a feed over 2000 inches per minute", ..Rule::default() };
    }
    if last == "coil_width" {
        return Rule { gt: true, max: Some(120.0), why: "a coil wider than 120 inches", ..Rule::default() };
    }
    if last == "max_nest_x" {
        return Rule { gt: true, max: Some(600.0), why: "a table longer than 600 inches", ..Rule::default() };
    }
    if last == "0" && prev == "stock_lengths" {
        return Rule { gt: true, max: Some(480.0), why: "a stick longer than 480 inches (40 ft)", fmt: "a fraction or a decimal", ..Rule::default() };
    }
    if r.unit == "in" {
        return Rule { max: Some(12.0), why: "an allowance, notch, setback or margin over 12 inches", fmt: "a fraction or a decimal", ..Rule::default() };
    }
    Rule::default()
}

/// Why a row's typed value cannot be saved, in the classic's words; empty when it can.
/// `saved` is what the file holds for it (the example the words give); `in_file` whether the
/// file has the key at all (a key the file does not have, left blank, is left out of the
/// save, not refused: the engine's neutral file carries no company or rate keys).
pub fn row_error(r: &Row, saved: &str, in_file: bool) -> String {
    if r.text || r.path.is_empty() {
        return String::new();
    }
    let raw = r.val.trim();
    let rl = rule(r);
    let unit_w = match r.unit.as_str() {
        "in" => "inches",
        "ipm" => "inches per minute",
        "deg" => "degrees",
        "$/lb" => "dollars per pound",
        "$/hr" => "dollars per hour",
        "min" => "minutes",
        "$" => "dollars",
        _ => "",
    };
    let sv = inch_strict(saved.trim());
    let ex = match sv {
        Some(v) if !saved.trim().is_empty() && v >= 0.0 && !(rl.gt && v == 0.0) && rl.max.is_none_or(|m| v <= m) => saved.trim().to_string(),
        _ => String::new(),
    };
    let like = if rl.flag {
        "type 1 for on or 0 for off".to_string()
    } else {
        format!(
            "type {}{}{}",
            if rl.fmt.is_empty() { "a number" } else { rl.fmt },
            if unit_w.is_empty() { String::new() } else { format!(" of {unit_w}") },
            if ex.is_empty() { String::new() } else { format!(" (the file holds {ex})") }
        )
    };
    if raw.is_empty() {
        return if in_file { format!("Blank \u{2014} {like}.") } else { String::new() };
    }
    let Some(v) = inch_strict(raw) else {
        return format!("\u{201c}{raw}\u{201d} is not a number \u{2014} {like}.");
    };
    if rl.flag {
        return if v == 0.0 || v == 1.0 { String::new() } else { format!("{raw} is not 1 or 0 \u{2014} {like}.") };
    }
    if v < 0.0 {
        return format!("{raw} is below zero \u{2014} {like}.");
    }
    if rl.gt && v == 0.0 {
        return format!("0 cannot cut \u{2014} {like}.");
    }
    if let Some(m) = rl.max
        && v > m
    {
        let why = if rl.why.is_empty() { String::new() } else { format!(" ({} is a typing slip)", rl.why) };
        return format!("{raw} is more than {}{why} \u{2014} {like}.", js_num(m));
    }
    String::new()
}

/// The id a row's field has (`stdFid`).
pub fn fid(r: &Row) -> String {
    let j: String = r.path.join("-").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    format!("jd-std-{j}")
}

// ---------------------------------------------------------------- the tab's state

/// A message under the head: what was saved or refused.
#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub error: bool,
    pub text: String,
    pub undo: bool,
    /// UNDO puts back typed values a CANCEL discarded (not the file before a save).
    pub discard: bool,
}

impl Msg {
    fn ok(text: String) -> Self {
        Msg { error: false, text, undo: false, discard: false }
    }
    fn err(text: String) -> Self {
        Msg { error: true, text, undo: false, discard: false }
    }
}

/// The Shop Standards tab: the file as read, the rows as typed and what the head says.
#[derive(Debug, Clone)]
pub struct StdUi {
    /// What the file holds.
    pub data: Value,
    pub groups: Vec<Group>,
    pub locked: bool,
    pub touched: HashSet<String>,
    /// SAVE & LOCK was tried: every refusal shows.
    pub tried: bool,
    pub msg: Option<Msg>,
    /// The file as it was before the last save (UNDO).
    prev: Option<Value>,
    /// The rows as typed when CANCEL discarded them (UNDO).
    discard: Option<Vec<Group>>,
    /// UNLOCK SHOP STANDARDS?'s window is open.
    pub confirm: bool,
    /// The tab a person tried to leave for with typed, unsaved numbers.
    pub leave: Option<crate::ui::Tab>,
    /// The file the standards are written to.
    pub path: Option<PathBuf>,
    /// The field to move the keyboard to (`stdFid` of a refused row).
    pub focus: Option<String>,
    /// A card to scroll to and put the keyboard on (its title starts with this).
    pub goto: Option<String>,
    /// The spec and library cards' draft.
    pub lib: Draft,
}

impl StdUi {
    /// The tab on a standards file's content.
    pub fn load(data: &Value) -> Self {
        let mut data = data.clone();
        if let Some(o) = data.as_object_mut() {
            let c = o.entry("company").or_insert_with(|| Value::Object(Map::new()));
            if !c.is_object() {
                *c = Value::Object(Map::new());
            }
        }
        Self {
            groups: groups(&data),
            lib: Draft::load(&data),
            data,
            locked: true,
            touched: HashSet::new(),
            tried: false,
            msg: None,
            prev: None,
            discard: None,
            confirm: false,
            leave: None,
            path: None,
            focus: None,
            goto: None,
        }
    }

    /// A row's saved value, as a field shows it (`stdSaved`).
    pub fn saved(&self, r: &Row) -> String {
        let v = get(&self.data, &r.path);
        if r.text { js_string(v) } else { show(v) }
    }

    /// Whether the file has the row's key.
    pub fn in_file(&self, r: &Row) -> bool {
        get(&self.data, &r.path).is_some_and(|v| !v.is_null())
    }

    pub fn error(&self, r: &Row) -> String {
        row_error(r, &self.saved(r), self.in_file(r))
    }

    /// Whether what is typed differs from the file (`5/16` over a saved `0.3125` does not).
    pub fn dirty(&self, r: &Row) -> bool {
        if r.path.is_empty() {
            return false;
        }
        let raw = r.val.trim();
        let saved = self.saved(r);
        if r.text {
            return raw != saved.trim();
        }
        let o = match get(&self.data, &r.path) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::Null) => Some(0.0),
            _ => None,
        };
        match (inch_strict(raw), o) {
            (Some(n), Some(o)) => (n - o).abs() > 1e-9,
            _ => raw != saved,
        }
    }

    fn rows(&self) -> impl Iterator<Item = &Row> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }

    /// The rows typed over and the draft's changes, as a count and their rows.
    pub fn dirty_rows(&self) -> Vec<Row> {
        let mut out: Vec<Row> = self.rows().filter(|r| self.dirty(r)).cloned().collect();
        out.extend(self.lib.dirty_rows().into_iter().map(|label| Row { label, val: String::new(), unit: String::new(), flag: Flag::Info, text: true, path: Vec::new() }));
        out
    }

    pub fn dirty_count(&self) -> usize {
        if self.locked { 0 } else { self.dirty_rows().len() }
    }

    /// The head's state word.
    pub fn state_word(&self) -> &'static str {
        if self.locked { "LOCKED" } else { "EDITING" }
    }

    pub fn dirty_words(&self) -> String {
        let n = self.dirty_count();
        format!("{n} {}", if n == 1 { "UNSAVED CHANGE" } else { "UNSAVED CHANGES" })
    }

    pub fn cancel_title(&self) -> String {
        let n = self.dirty_count();
        if n > 0 {
            format!("Put back the saved values ({n} {}) and lock again", if n == 1 { "typed change" } else { "typed changes" })
        } else {
            "Lock again - nothing was changed".into()
        }
    }

    /// UNLOCK EDITING (the question answered yes).
    pub fn unlock(&mut self) {
        self.locked = false;
        self.confirm = false;
        self.msg = None;
        self.tried = false;
        self.touched.clear();
    }

    /// A row's field was left.
    pub fn touch(&mut self, id: &str) {
        self.touched.insert(id.to_string());
    }

    /// A refusal shows once the field was left or a save was tried, never while unlocked
    /// rows are first typed in.
    pub fn show_error(&self, r: &Row) -> String {
        let e = self.error(r);
        if !e.is_empty() && !self.locked && (self.tried || self.touched.contains(&fid(r))) { e } else { String::new() }
    }

    /// The words under a row that is typed over: what the file holds.
    pub fn was(&self, r: &Row) -> String {
        if self.locked || !self.dirty(r) {
            return String::new();
        }
        let saved = self.saved(r);
        let unit = if r.unit.is_empty() { String::new() } else { format!(" {}", r.unit) };
        let body = if r.text {
            format!("\u{201c}{saved}\u{201d}")
        } else if saved.is_empty() {
            "(blank)".into()
        } else {
            format!("{saved}{unit}")
        };
        format!("Was {body} \u{2014} not saved yet")
    }

    /// The read-back of a typed fraction (`5/16 = 0.3125 in`).
    pub fn hint(&self, r: &Row) -> String {
        let raw = r.val.trim();
        if r.text || !self.error(r).is_empty() || !raw.contains('/') {
            return String::new();
        }
        match inch_strict(raw) {
            Some(n) => format!("{raw} = {}{}", js_num((n * 1e6).round() / 1e6), if r.unit.is_empty() { String::new() } else { format!(" {}", r.unit) }),
            None => String::new(),
        }
    }

    /// The words of the question asked on leaving with typed numbers: (title, text, rows).
    pub fn leave_words(&self) -> (String, String, Vec<String>) {
        let dirty = self.dirty_rows();
        let n = dirty.len();
        let tab_word = match self.leave {
            Some(crate::ui::Tab::Takeoff) => "the Takeoff",
            Some(crate::ui::Tab::Nest) => "the Nest",
            Some(crate::ui::Tab::Cut) => "Cut Programs",
            Some(crate::ui::Tab::Estimate) => "the Estimate",
            Some(crate::ui::Tab::Files) => "Job Files",
            _ => "the page you picked",
        };
        let title = format!("SAVE {n} CHANGED SHOP NUMBER{}?", if n == 1 { "" } else { "S" });
        let text = format!(
            "You typed {} on Shop Standards that {} not saved. SAVE & LOCK writes {} to your shop\u{2019}s standards file; DISCARD CHANGES puts the saved values back. Then you go to {tab_word}.",
            if n == 1 { "a change".to_string() } else { format!("{n} changes") },
            if n == 1 { "is" } else { "are" },
            if n == 1 { "it" } else { "them" },
        );
        let mut rows: Vec<String> = dirty
            .iter()
            .take(6)
            .map(|r| {
                if r.path.is_empty() {
                    return r.label.clone();
                }
                let (saved, typed) = (self.saved(r), r.val.trim().to_string());
                if r.text {
                    format!("{}: \u{201c}{saved}\u{201d} -> \u{201c}{typed}\u{201d}", r.label)
                } else {
                    format!(
                        "{}: {} -> {}{}",
                        r.label,
                        if saved.is_empty() { "(blank)".to_string() } else { saved },
                        if typed.is_empty() { "(blank)".to_string() } else { typed },
                        if r.unit.is_empty() { String::new() } else { format!(" {}", r.unit) }
                    )
                }
            })
            .collect();
        if n > 6 {
            rows.push(format!("and {} more", n - 6));
        }
        (title, text, rows)
    }

    /// SAVE & LOCK: check every row, write the file, say what changed. The file's new
    /// content when it was written.
    pub fn save(&mut self) -> Option<Value> {
        let rows: Vec<Row> = self.rows().cloned().collect();
        let bad: Vec<&Row> = rows.iter().filter(|r| !self.error(r).is_empty()).collect();
        if !bad.is_empty() {
            let names: Vec<&str> = bad.iter().map(|r| r.label.as_str()).collect();
            self.tried = true;
            self.focus = Some(fid(bad[0]));
            self.msg = Some(Msg::err(not_saved(&names)));
            return None;
        }
        let sl_bad = self.lib.invalid();
        if !sl_bad.is_empty() {
            let names: Vec<&str> = sl_bad.iter().map(String::as_str).collect();
            self.tried = true;
            self.msg = Some(Msg::err(not_saved(&names)));
            return None;
        }
        let mut d = self.data.clone();
        struct Changed {
            label: String,
            old: String,
            v: String,
            typed: String,
            text: bool,
            lib: bool,
        }
        let mut changed: Vec<Changed> = Vec::new();
        for r in &rows {
            if r.path.is_empty() {
                continue;
            }
            let old = get(&self.data, &r.path);
            let v = if r.text {
                Value::String(r.val.trim().to_string())
            } else if r.val.trim().is_empty() && old.is_none_or(Value::is_null) {
                // a key the file does not have, left blank: nothing to write
                continue;
            } else {
                num_value(inch_strict(&r.val).unwrap_or(0.0))
            };
            let same = match (old, &v) {
                (Some(Value::Number(a)), Value::Number(b)) => a.as_f64() == b.as_f64(),
                (Some(Value::Null) | None, Value::String(s)) => s.is_empty(),
                (Some(o), v) => o == v,
                (None, _) => false,
            };
            if !same {
                changed.push(Changed { label: r.label.clone(), old: show(old), v: show(Some(&v)), typed: r.val.trim().to_string(), text: r.text, lib: false });
            }
            set_path(&mut d, &r.path, v.clone());
            // TDC and TDF are separate connectors that share the flange seam setback and
            // 45-degree entry chamfer: kept in lockstep
            if !r.text && r.path.len() == 3 && r.path[0] == "ends" && r.path[1] == "tdf" && (r.path[2] == "seam_setback" || r.path[2] == "notch_chamfer_45") {
                set_path(&mut d, &["ends".into(), "tdc".into(), r.path[2].clone()], v);
            }
        }
        for t in self.lib.merge(&mut d) {
            changed.push(Changed { label: t, old: String::new(), v: String::new(), typed: String::new(), text: true, lib: true });
        }
        let Some(path) = self.path.clone() else {
            self.locked = false;
            self.msg = Some(Msg::err("Not saved \u{2014} this window has no standards file to write to. Your values are still on this page.".into()));
            return None;
        };
        let (status, body) = almostcam_labels::standards_save::save_answer(&d, &path);
        if status != 200 || body.get("error").is_some() {
            let e = body.get("error").map(|e| js_string(Some(e))).unwrap_or_else(|| format!("status {status}"));
            self.locked = false;
            self.msg = Some(Msg::err(format!("Not saved \u{2014} {e}")));
            return None;
        }
        let d0 = std::mem::replace(&mut self.data, d.clone());
        self.prev = Some(d0);
        self.lib.saved(&d);
        let one = |c: &Changed| -> String {
            if c.lib {
                c.label.clone()
            } else if c.text {
                format!("{} \u{201c}{}\u{201d} -> \u{201c}{}\u{201d}", c.label, c.old, c.v)
            } else {
                format!("{} {} -> {}{}", c.label, c.old, c.v, if c.typed != c.v { format!(" (typed {})", c.typed) } else { String::new() })
            }
        };
        let n = changed.len();
        let text = if n > 0 {
            format!(
                "Saved {n} {}: {}{}",
                if n == 1 { "change" } else { "changes" },
                changed.iter().take(5).map(one).collect::<Vec<_>>().join(" \u{b7} "),
                if n > 5 { format!(" \u{b7} and {} more", n - 5) } else { String::new() }
            )
        } else {
            "Saved \u{2014} nothing had changed.".into()
        };
        for g in &mut self.groups {
            for r in &mut g.rows {
                if !r.path.is_empty() {
                    r.val = show(get(&d, &r.path));
                }
            }
        }
        self.locked = true;
        self.tried = false;
        self.touched.clear();
        self.msg = Some(Msg { error: false, text, undo: n > 0, discard: false });
        Some(d)
    }

    /// CANCEL: every row back to what the file holds, locked again; UNDO puts the typing back.
    pub fn cancel(&mut self) {
        let dirty = self.dirty_rows().len();
        self.lib.reset();
        self.discard = if dirty > 0 { Some(self.groups.clone()) } else { None };
        let text = format!("Discarded {dirty} unsaved {} \u{2014} the values are as saved.", if dirty == 1 { "change" } else { "changes" });
        let saved: Vec<Vec<String>> = self.groups.iter().map(|g| g.rows.iter().map(|r| if r.path.is_empty() { r.val.clone() } else { self.saved(r) }).collect()).collect();
        for (g, vs) in self.groups.iter_mut().zip(saved) {
            for (r, v) in g.rows.iter_mut().zip(vs) {
                r.val = v;
            }
        }
        self.locked = true;
        self.touched.clear();
        self.tried = false;
        self.msg = (dirty > 0).then_some(Msg { error: false, text, undo: true, discard: true });
    }

    /// UNDO of a CANCEL: the typed values back, unlocked.
    pub fn undo_discard(&mut self) {
        let Some(g) = self.discard.take() else { return };
        self.groups = g;
        self.lib.undo_reset();
        self.locked = false;
        self.msg = Some(Msg::ok("Your typed values are back \u{2014} not saved yet.".into()));
    }

    /// UNDO of a save: the file as it was before it, written back. The content written.
    pub fn undo_save(&mut self) -> Option<Value> {
        let prev = self.prev.clone()?;
        let path = self.path.clone()?;
        let (status, body) = almostcam_labels::standards_save::save_answer(&prev, &path);
        if status != 200 || body.get("error").is_some() {
            let e = body.get("error").map(|e| js_string(Some(e))).unwrap_or_else(|| format!("status {status}"));
            self.msg = Some(Msg::err(format!("Could not put the old values back \u{2014} {e}")));
            return None;
        }
        self.prev = None;
        let (locked, path) = (self.locked, self.path.clone());
        *self = Self::load(&prev);
        self.locked = locked;
        self.path = path;
        self.msg = Some(Msg::ok("Put back the values from before the save.".into()));
        Some(prev)
    }

    /// The message's UNDO button: shown while there is something to put back.
    pub fn undo_ready(&self) -> bool {
        self.msg.as_ref().is_some_and(|m| m.undo && if m.discard { self.discard.is_some() } else { self.prev.is_some() })
    }

    /// The message's UNDO pressed. The file's new content when a save was undone.
    pub fn undo(&mut self) -> Option<Value> {
        if self.msg.as_ref().is_some_and(|m| m.discard) {
            self.undo_discard();
            None
        } else {
            self.undo_save()
        }
    }
}

fn not_saved(names: &[&str]) -> String {
    let n = names.len();
    format!(
        "Not saved \u{2014} {n} {} fixing first: {}{}. Nothing was written.",
        if n == 1 { "value needs" } else { "values need" },
        names.iter().take(6).copied().collect::<Vec<_>>().join(", "),
        if n > 6 { format!(" and {} more", n - 6) } else { String::new() }
    )
}

/// Set a value at a path, making the sets and lists on the way (a list where the next
/// step is a position).
pub fn set_path(root: &mut Value, path: &[String], v: Value) {
    let Some((k, rest)) = path.split_first() else {
        *root = v;
        return;
    };
    let pos = k.parse::<usize>().ok();
    if let (Value::Array(a), Some(ix)) = (&mut *root, pos) {
        while a.len() <= ix {
            a.push(Value::Null);
        }
        fill(&mut a[ix], rest, v);
        return;
    }
    if !root.is_object() {
        *root = Value::Object(Map::new());
    }
    if let Some(o) = root.as_object_mut() {
        fill(o.entry(k.clone()).or_insert(Value::Null), rest, v);
    }
}

/// The slot reached: the value when the path ends, else the container the next step needs.
fn fill(slot: &mut Value, rest: &[String], v: Value) {
    let Some(next) = rest.first() else {
        *slot = v;
        return;
    };
    if slot.is_null() {
        *slot = if next.parse::<usize>().is_ok() { Value::Array(Vec::new()) } else { Value::Object(Map::new()) };
    }
    set_path(slot, rest, v);
}
