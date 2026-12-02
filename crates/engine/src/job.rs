//! The job reader: the AlmostCAM items file and the front door every item passes.
//!
//! A job is `{"job": "1001", "proj": "...", "items": [ {...}, ... ]}` - the engine job
//! AlmostCAD writes for AlmostCAM. A saved job document
//! `{"format": ..., "schema_version": 1, "engine": {<engine job>}, "ui": {...}}` is read
//! too (its `engine` part). Each item is a set of named fields: `type` (default
//! `straight_rect`), sizes in inches (`width`, `depth`, `length`, ...), connectors
//! (`end_a`, `end_b`), `seam`, `gauge`, `qty`, `fit_params` {...} and so on.
//!
//! `validate_item` is the front door: a number written as text ("20", "20-1/2",
//! "3 1/2\"") becomes the number, a blank size means "not given", and anything else is
//! refused with one sentence naming the item and the field.

use crate::standards::{Obj, Standards};
use serde_json::{Map, Value};

pub type Item = Map<String, Value>;

/// Why an item (or a job) cannot be cut: one sentence for the person, and its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct JobError {
    pub message: String,
    pub kind: ErrorKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ErrorKind {
    /// The item itself is wrong or cannot be built.
    Job,
    /// The pieces cannot be laid out on the table (a hand layout, a piece wider than
    /// the coil).
    Nest,
    /// No item of the job can be cut (each one named in the message).
    ItemsFailed,
    /// The item cannot be cut at its size on this table.
    Stock,
    /// It would cut another way; the person is asked first. `ask` is the question's
    /// object: `field`, `value` (a word, or an object such as a face split's request),
    /// `label`, `reason`, and whatever else the question shows (a face split's faces,
    /// modes and preview).
    Question { ask: Value },
}

impl JobError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), kind: ErrorKind::Job }
    }
    pub fn stock(message: impl Into<String>) -> Self {
        Self { message: message.into(), kind: ErrorKind::Stock }
    }
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for JobError {}

/// A job: its number, project and items (each still as written).
#[derive(Clone, Debug, Default)]
pub struct Job {
    pub job: String,
    pub proj: String,
    pub items: Vec<Item>,
    /// Gauge given for the whole job (an item without one takes it).
    pub gauge: Option<String>,
    /// The engine job as written (its `layout`, `start_remnant`, `post`, `feed` ...).
    pub doc: Map<String, Value>,
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

impl Job {
    /// Read a job file's text: an engine job or a saved job document.
    pub fn from_json(text: &str) -> Result<Self, JobError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let doc: Value = serde_json::from_str(text).map_err(|e| JobError::new(format!("that is not a job file - it is not valid JSON ({e})")))?;
        Self::from_value(&doc)
    }

    pub fn from_value(doc: &Value) -> Result<Self, JobError> {
        let Some(obj) = doc.as_object() else {
            return Err(JobError::new("that is not a job - a job file is a set of named values with an items list"));
        };
        let engine = if obj.get("items").is_some_and(Value::is_array) {
            obj
        } else if let Some(eng) = obj.get("engine") {
            if let Some(v) = obj.get("schema_version").and_then(Value::as_i64)
                && v > 1
            {
                return Err(JobError::new(format!("saved by a newer program (schema {v}) - update this program")));
            }
            eng.as_object()
                .filter(|e| e.get("items").is_some_and(Value::is_array))
                .ok_or_else(|| JobError::new("the engine job in this job file (engine) must be a set of values with an items list"))?
        } else {
            return Err(JobError::new(
                "that file is not a job - it has no items list and no engine section (a job looks like {\"job\": \"1001\", \"items\": [ ... ]})",
            ));
        };
        let mut items = Vec::new();
        for (k, it) in engine["items"].as_array().into_iter().flatten().enumerate() {
            match it.as_object() {
                Some(o) => items.push(o.clone()),
                None => return Err(JobError::new(format!("item {} is not an item - a job item is a set of named fields", k + 1))),
            }
        }
        let gauge = match engine.get("gauge") {
            None | Some(Value::Null) => None,
            Some(v) => Some(text_of(Some(v))).filter(|s| !s.trim().is_empty()),
        };
        Ok(Self { job: text_of(engine.get("job")), proj: text_of(engine.get("proj")), items, gauge, doc: engine.clone() })
    }
}

/// The name an unnamed item gets in a job: "item <its place in the job>" - stable,
/// unique in the job, and what the reports and item errors call it.
pub fn default_item_name(index: usize) -> String {
    format!("item {}", index + 1)
}

/// Top-level fields that carry a number, and the words for them.
const NUM_TOP: &[(&str, &str)] = &[
    ("width", "width"),
    ("depth", "depth"),
    ("length", "length"),
    ("width2", "width at side B"),
    ("depth2", "depth at side B"),
    ("diameter", "diameter"),
    ("width_a", "width at side A"),
    ("width_b", "width at side B"),
    ("offset_x", "offset X"),
    ("offset_y", "offset Y"),
    ("end_a_flange", "side A flange depth"),
    ("end_b_flange", "side B flange depth"),
    ("end_flange", "flange depth"),
];

/// `fit_params` fields that are a number on every fitting that reads them.
const NUM_FIT: &[(&str, &str)] = &[
    ("dia", "diameter"),
    ("dia1", "diameter"),
    ("dia2", "second diameter"),
    ("dia3", "third diameter"),
    ("throat", "throat radius"),
    ("angle", "angle"),
    ("angle_deg", "angle"),
    ("gores", "gores"),
    ("pieces", "pieces"),
    ("heel_radius", "heel radius"),
    ("throat_leg", "throat leg"),
    ("throat_vertical", "throat leg A"),
    ("throat_horizontal", "throat leg B"),
    ("upper_width", "width at side B"),
    ("straight", "straight collar"),
    ("offset", "offset"),
    ("offset_x", "offset X"),
    ("offset_y", "offset Y"),
    ("band", "band width"),
    ("wall", "wall height"),
    ("base_flange", "base flange"),
    ("top_flange", "top flange"),
    ("return", "return"),
    ("hem", "hem"),
    ("end_flange", "end flange"),
    ("w2", "inner width"),
    ("d2", "inner depth"),
    ("band_outer", "skirt leg"),
    ("band_inner", "collar leg"),
    ("rise", "shelf rise"),
    ("branch_width", "branch width"),
    ("branch_depth", "branch depth"),
    ("branch_length", "branch length"),
    ("branch_offset", "branch offset"),
    ("tap_width", "tap width"),
    ("tap_depth", "tap depth"),
    ("insertion_depth", "insertion depth"),
    ("straight_extra", "straight extra"),
    ("trunk_dia", "main diameter"),
    ("vane_count", "vane count"),
    ("collar_height", "collar height"),
    ("collar_lap", "collar lap"),
    ("ring_width", "ring width"),
    ("miter", "miter"),
    ("shoe_height", "shoe height"),
    ("shoe_lead", "shoe lead"),
];

/// Sizes that are never below 0 on any fitting.
const NOT_NEGATIVE: &[&str] = &[
    "width",
    "depth",
    "length",
    "diameter",
    "width2",
    "depth2",
    "width_a",
    "width_b",
    "dia",
    "dia1",
    "dia2",
    "dia3",
    "trunk_dia",
    "straight_extra",
    "branch_length",
    "end_a_flange",
    "end_b_flange",
    "end_flange",
];

const SCOPE_KEYS: &[(&str, &str)] =
    &[("drawing", "drawing"), ("floor", "floor"), ("system", "system"), ("change_order", "change order"), ("user1", "user 1"), ("user2", "user 2")];
const SCOPE_MAX_LEN: usize = 60;

/// "20", " 20.5 ", "3-1/2", "3 1/2", "1/2" (a trailing inch mark is fine) as a number.
pub fn text_number(s: &str) -> Option<f64> {
    let t: String = s.trim().replace(['"', '\u{2033}'], "");
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        // Python's float() refuses words such as "inf" spelled with letters other than these
        return Some(v);
    }
    let (neg, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let all_digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    let frac = |n: &str, d: &str| -> Option<f64> {
        if !all_digits(n) || !all_digits(d) {
            return None;
        }
        let (n, d): (f64, f64) = (n.parse().ok()?, d.parse().ok()?);
        Some(if d == 0.0 { f64::NAN } else { n / d })
    };
    let v = if let Some((whole, rest)) = body.split_once([' ', '-']) {
        // whole and a fraction: "3-1/2", "3 1/2", "3  1/2"
        let rest = rest.trim_start_matches([' ', '-']);
        if !all_digits(whole) {
            return None;
        }
        let (n, d) = rest.split_once('/')?;
        whole.parse::<f64>().ok()? + frac(n, d)?
    } else {
        let (n, d) = body.split_once('/')?;
        frac(n, d)?
    };
    Some(if neg { -v } else { v })
}

fn kind_word(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "yes or no",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "a set of fields",
    }
}

/// A value meant to be a number: `Ok(Some)`, `Ok(None)` (not given) or a refusal.
fn clean_number(name: &str, label: &str, v: &Value) -> Result<Option<f64>, JobError> {
    let f = match v {
        Value::Null => return Ok(None),
        Value::Bool(b) => return Err(JobError::new(format!("{name}: {label} must be a number in inches, not {b}"))),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            if s.trim().is_empty() {
                return Ok(None);
            }
            match text_number(s) {
                Some(f) => f,
                None => {
                    return Err(JobError::new(format!(
                        "{name}: {label} '{s}' is not a number - type it in inches (20, 20.5 or 20-1/2)"
                    )));
                }
            }
        }
        other => return Err(JobError::new(format!("{name}: {label} must be a number in inches, not {}", kind_word(other)))),
    };
    if !f.is_finite() {
        return Err(JobError::new(format!(
            "{name}: {label} is not a size (it is not a finite number) - type it in inches (20, 20.5 or 20-1/2)"
        )));
    }
    Ok(Some(f))
}

fn not_negative(name: &str, key: &str, label: &str, v: f64) -> Result<f64, JobError> {
    if NOT_NEGATIVE.contains(&key) && v < 0.0 {
        return Err(JobError::new(format!("{name}: {label} {} is a negative size - type it as a positive number of inches", fmt_g(v))));
    }
    Ok(v)
}

fn clean_qty(name: &str, q: Option<&Value>) -> Result<i64, JobError> {
    let shown = q.map(|v| v.to_string()).unwrap_or_default();
    let bad = || JobError::new(format!("{name}: quantity {shown} is not a number of pieces - order 1 or more whole pieces"));
    let f = match q {
        None | Some(Value::Null) => return Ok(1),
        Some(Value::String(s)) if s.trim().is_empty() => return Ok(1),
        Some(Value::String(s)) => text_number(s).ok_or_else(bad)?,
        Some(Value::Number(n)) => n.as_f64().ok_or_else(bad)?,
        _ => return Err(bad()),
    };
    if !f.is_finite() || f != f.trunc() || f < 1.0 {
        return Err(bad());
    }
    Ok(f as i64)
}

/// A number the way Python's `%g` writes it (six significant digits, no trailing
/// zeros): 20, 20.5, 0.3125. Used in names and sentences.
pub fn fmt_g(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "nan".into() } else if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let sci = format!("{v:.5e}");
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if !(-4..6).contains(&exp) {
        let m = mant.trim_end_matches('0').trim_end_matches('.');
        return format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let decimals = (5 - exp).max(0) as usize;
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// The item as the engine reads it (a cleaned copy), or one sentence saying what is
/// wrong with it.
pub fn validate_item(item: &Item, std: &Standards) -> Result<Item, JobError> {
    let mut out = item.clone();
    match out.get("name") {
        None | Some(Value::Null) => {
            out.remove("name");
        }
        Some(Value::String(s)) if s.trim().is_empty() => {
            out.remove("name");
        }
        Some(Value::String(_)) => {}
        Some(other) => {
            let t = match other {
                Value::Number(n) => n.to_string(),
                o => o.to_string(),
            };
            out.insert("name".into(), Value::String(t));
        }
    }
    let name = out.get("name").and_then(Value::as_str).unwrap_or("item").to_string();
    for (k, label) in NUM_TOP {
        if let Some(v) = out.get(*k).cloned() {
            match clean_number(&name, label, &v)? {
                None => {
                    out.remove(*k);
                }
                Some(f) => {
                    out.insert((*k).into(), num_value(not_negative(&name, k, label, f)?));
                }
            }
        }
    }
    match out.get_mut("fit_params") {
        None | Some(Value::Null) => {}
        Some(Value::Object(fp)) => {
            for (k, label) in NUM_FIT {
                if let Some(v) = fp.get(*k).cloned() {
                    match clean_number(&name, label, &v)? {
                        None => {
                            fp.remove(*k);
                        }
                        Some(f) => {
                            fp.insert((*k).into(), num_value(not_negative(&name, k, label, f)?));
                        }
                    }
                }
            }
            let typ = item.get("type").and_then(Value::as_str).unwrap_or("straight_rect");
            if matches!(typ, "radius_elbow" | "elbow_sq_throat_heel") {
                check_vanes(&name, fp)?;
            }
        }
        Some(other) => return Err(JobError::new(format!("{name}: fit_params must be a set of named fields, not {}", kind_word(other)))),
    }
    let qty = clean_qty(&name, out.get("qty"))?;
    out.insert("qty".into(), Value::from(qty));
    for (k, label) in SCOPE_KEYS {
        match out.get(*k).cloned() {
            None => {}
            Some(Value::Null) => {
                out.remove(*k);
            }
            Some(Value::String(s)) => {
                if s.chars().count() > SCOPE_MAX_LEN {
                    return Err(JobError::new(format!("{name}: {label} is {} characters - keep it to {SCOPE_MAX_LEN}", s.chars().count())));
                }
            }
            Some(Value::Number(n)) => {
                let t = n.as_f64().map(fmt_g).unwrap_or_else(|| n.to_string());
                out.insert((*k).into(), Value::String(t));
            }
            Some(other) => return Err(JobError::new(format!("{name}: {label} must be a word or a number, not {}", kind_word(&other)))),
        }
    }
    if let Some(cuts) = out.get("cutouts").filter(|v| !v.is_null()) {
        let Some(list) = cuts.as_array() else {
            return Err(JobError::new(format!("{name}: cutouts must be a list of {{shape, x, y, w, h | dia}}")));
        };
        for (i, c) in list.iter().enumerate() {
            crate::patterns::cutouts::cutout_path(c, &name, i + 1).map_err(JobError::new)?;
        }
    }
    match out.get("gauge").cloned() {
        None | Some(Value::Null) => {
            out.remove("gauge");
        }
        Some(Value::String(s)) if s.trim().is_empty() => {
            out.remove("gauge");
        }
        Some(Value::Number(n)) => {
            if let Some(f) = n.as_f64()
                && f == f.trunc()
            {
                out.insert("gauge".into(), Value::String(format!("{}", f as i64)));
            }
        }
        _ => {}
    }
    if let Some(dv) = out.get("drive_on") {
        let ok = match dv {
            Value::Null => true,
            Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "" | "auto" | "width" | "depth"),
            _ => false,
        };
        if !ok {
            return Err(JobError::new(format!("{name}: drive side {dv} is not one - choose auto (the shorter side), width or depth")));
        }
    }
    for (k, what, table) in [
        ("end_a", "end treatment for side A", "ends"),
        ("end_b", "end treatment for side B", "ends"),
        ("end", "end treatment", "ends"),
        ("seam", "seam", "seams"),
    ] {
        let Some(v) = out.get(k) else { continue };
        if v.is_null() {
            continue;
        }
        let known = std.block(table);
        let ok = v.as_str().is_some_and(|s| known.contains_key(s) && !s.starts_with('_'));
        if !ok {
            let shown = v.as_str().map(|s| format!("'{s}'")).unwrap_or_else(|| v.to_string());
            return Err(JobError::new(format!(
                "{name}: unknown {what} {shown} - it is not in the shop standards (use one of: {})",
                std.pickable(table).join(", ")
            )));
        }
    }
    if let Some(mat) = out.get("material").filter(|v| !v.is_null()) {
        let raw = match mat {
            Value::String(s) => s.clone(),
            o => o.to_string(),
        };
        if !raw.trim().is_empty() {
            let key = raw.trim().to_lowercase().replace(' ', "_");
            let mut known: Vec<String> = std.block("materials").keys().filter(|k| !k.starts_with('_')).cloned().collect();
            known.extend(std.block("gauge_tables").keys().filter(|k| !k.starts_with('_')).cloned());
            known.sort();
            known.dedup();
            if !known.contains(&key) {
                return Err(JobError::new(format!("{name}: material '{raw}' is not in the shop standards (use one of: {})", known.join(", "))));
            }
        }
    }
    Ok(out)
}

fn check_vanes(name: &str, fp: &Obj) -> Result<(), JobError> {
    if !crate::standards::truthy(fp.get("vanes")) {
        return Ok(());
    }
    match fp.get("vane_count").and_then(Value::as_f64) {
        None => Err(JobError::new(format!(
            "{name}: turning vanes are on but no vane count was given - type how many vanes (1 or more), or turn the vanes off"
        ))),
        Some(vc) if vc != vc.trunc() || vc < 1.0 => Err(JobError::new(format!(
            "{name}: vane count {} is not a number of vanes - type a whole number, 1 or more, or turn the vanes off",
            fmt_g(vc)
        ))),
        _ => Ok(()),
    }
}

/// A number as JSON (whole numbers stay floats, like the item reader makes them).
pub fn num_value(f: f64) -> Value {
    serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
}

// --- reading fields off a cleaned item --------------------------------------

/// `item[key]` as text (`default` when absent or null).
pub fn item_str<'a>(item: &'a Item, key: &str, default: &'a str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or(default)
}

/// `item[key]` as a number (`None` when absent, null or not a number).
pub fn item_num(item: &Item, key: &str) -> Option<f64> {
    item.get(key).and_then(crate::standards::as_f64)
}

/// The item's `fit_params` (empty when it has none).
pub fn fit_params(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sizes_typed_as_shop_fractions_read_as_numbers() {
        assert_eq!(text_number("20-1/2"), Some(20.5));
        assert_eq!(text_number("3 1/2\""), Some(3.5));
        assert_eq!(text_number("1/4"), Some(0.25));
        assert_eq!(text_number("-1/2"), Some(-0.5));
        assert_eq!(text_number(" 12 "), Some(12.0));
        assert_eq!(text_number("abc"), None);
        assert_eq!(text_number("1/2/3"), None);
    }

    #[test]
    fn numbers_in_names_read_like_the_shop_writes_them() {
        assert_eq!(fmt_g(20.0), "20");
        assert_eq!(fmt_g(20.5), "20.5");
        assert_eq!(fmt_g(0.3125), "0.3125");
        assert_eq!(fmt_g(1.0 / 3.0), "0.333333");
        assert_eq!(fmt_g(1234567.0), "1.23457e+06");
        assert_eq!(fmt_g(-4.0), "-4");
    }

    #[test]
    fn the_front_door_cleans_and_refuses() {
        let std = Standards::neutral();
        let it: Item = json!({"name": "A", "width": "20-1/2", "depth": "", "qty": "2", "gauge": 22}).as_object().unwrap().clone();
        let out = validate_item(&it, &std).unwrap();
        assert_eq!(item_num(&out, "width"), Some(20.5));
        assert!(!out.contains_key("depth"), "a blank size is not given");
        assert_eq!(out["qty"], json!(2));
        assert_eq!(out["gauge"], json!("22"));
        for bad in [json!({"width": -3}), json!({"qty": 0}), json!({"end_a": "nope"}), json!({"width": true}), json!({"drive_on": "up"})] {
            let it: Item = bad.as_object().unwrap().clone();
            assert!(validate_item(&it, &std).is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn a_saved_document_reads_its_engine_job() {
        let doc = json!({"format": "x", "schema_version": 1, "engine": {"job": "7", "items": [{"width": 10}]}, "ui": {"items": []}});
        let j = Job::from_value(&doc).unwrap();
        assert_eq!(j.job, "7");
        assert_eq!(j.items.len(), 1);
        assert!(Job::from_json("[1,2]").is_err());
    }
}
