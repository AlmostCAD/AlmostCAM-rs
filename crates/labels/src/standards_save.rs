//! `POST /api/standards`: the shop's SAVE & LOCK. A standards file is checked before
//! anything is written - every value the file in use holds as a number must still be a
//! number, nothing negative but a spec's pressure and a corner design's angle, no feed
//! newly set to 0, every section the engine reads present, the connector / seam library
//! and the specs whole (`check_library`), and a plain straight joint must still cut and
//! nest with the new numbers - then written atomically, the file it replaces kept as
//! `<name>.bak`. Each refusal is the UI server's sentence word for word.

use almostcam_engine::job::fmt_g;
use almostcam_engine::notch_designer::{KINDS, check_design};
use almostcam_engine::pipeline::py_str;
use almostcam_engine::pyjson::float_repr;
use almostcam_engine::specs::parse_pressure;
use almostcam_engine::standards::{Standards, truthy};
use serde_json::{Map, Value, json};
use std::path::Path;

/// A refused save: the page's 400 body {error, kind} - kind "standards" for a value out
/// of range, "job" for the rest.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveError {
    pub message: String,
    pub kind: &'static str,
}

impl SaveError {
    fn job(m: impl Into<String>) -> Self {
        Self { message: m.into(), kind: "job" }
    }
    fn range(m: impl Into<String>) -> Self {
        Self { message: m.into(), kind: "standards" }
    }
    /// The page's 400 body.
    pub fn body(&self) -> Value {
        json!({"error": self.message, "kind": self.kind})
    }
}

/// Top-level sections the range checks leave alone (the page's own and the shop's name).
const NO_RANGE: [&str; 2] = ["ui", "company"];
/// Sections every standards file must carry - the engine reads each one.
pub const SECTIONS: [&str; 6] = ["gauge_tables", "seams", "ends", "cam", "bend", "dxf"];
/// The duct styles a spec row may name, in the order a refusal lists them.
const STYLES: [&str; 5] = ["one_piece", "two_L", "four_panel", "U", "pinwheel"];

/// One step of a key's path: a name, or a list position.
#[derive(Clone, Debug)]
enum Step {
    Key(String),
    Index(usize),
}

impl Step {
    fn word(&self) -> String {
        match self {
            Step::Key(k) => k.clone(),
            Step::Index(i) => i.to_string(),
        }
    }
}

/// Python's `repr` of a JSON value.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) if n.is_f64() => float_repr(n.as_f64().unwrap_or(0.0)),
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            let mut out = String::from(quote);
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == quote => {
                        out.push('\\');
                        out.push(c);
                    }
                    c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push(quote);
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_repr(&json!(k)), py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// Python's `str` of a JSON value (`str(24.0)` is "24.0").
fn py_text(v: &Value) -> String {
    match v {
        Value::Number(n) if n.is_f64() => float_repr(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => py_repr(v),
        o => py_str(o),
    }
}

/// (what the value should be, how to type it), from the key's own name.
fn noun(path: &[Step]) -> (&'static str, &'static str) {
    let full = path.iter().map(Step::word).collect::<Vec<_>>().join(".").to_lowercase();
    let last = path.last().map(|s| s.word().to_lowercase()).unwrap_or_default();
    if full.contains("feed") {
        ("a feed rate", "type a number like 180")
    } else if last.ends_with("_deg") || last.contains("angle") || last.ends_with("deg") {
        ("an angle", "type degrees like 15")
    } else if full.starts_with("estimating") || last.contains("rate") || last.contains("cost") {
        ("a rate", "type a number like 0.85")
    } else {
        ("a size", "type a number of inches like 5/16 or 0.3125")
    }
}

/// The key's path as the refusal names it: `cam.feeds_by_gauge.24`, `specs.x.rect[0].max`.
fn path_text(path: &[Step]) -> String {
    let mut out = String::new();
    for s in path {
        match s {
            Step::Index(i) => out += &format!("[{i}]"),
            Step::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out += k;
            }
        }
    }
    out
}

/// A value as the refusal shows it.
fn shown(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::String(s) => {
            let t: String = if s.chars().count() <= 24 { s.clone() } else { s.chars().take(21).collect::<String>() + "..." };
            py_repr(&json!(t))
        }
        Value::Bool(b) => b.to_string(),
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "a set of values".into(),
        Value::Number(n) => fmt_g(n.as_f64().unwrap_or(0.0)),
    }
}

fn is_number(v: &Value) -> bool {
    v.is_number()
}

/// Every leaf of a file with its path (the page's own sections left out).
fn leaves<'a>(v: &'a Value, path: &mut Vec<Step>, out: &mut Vec<(Vec<Step>, &'a Value)>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                if path.is_empty() && NO_RANGE.contains(&k.as_str()) {
                    continue;
                }
                path.push(Step::Key(k.clone()));
                leaves(x, path, out);
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                path.push(Step::Index(i));
                leaves(x, path, out);
                path.pop();
            }
        }
        _ => out.push((path.clone(), v)),
    }
}

/// The value at a path (Python's `o[k]` step by step; a text indexed by position gives
/// its letter), or `None` where there is none.
fn get(v: &Value, path: &[Step]) -> Option<Value> {
    let mut cur = v.clone();
    for s in path {
        cur = match (&cur, s) {
            (Value::Object(o), Step::Key(k)) => o.get(k)?.clone(),
            (Value::Array(a), Step::Index(i)) => a.get(*i)?.clone(),
            (Value::String(t), Step::Index(i)) => json!(t.chars().nth(*i)?.to_string()),
            _ => return None,
        };
    }
    Some(cur)
}

/// Standards values that may be below zero: a spec's pressure and a corner design's
/// angles.
pub fn negative_allowed(path: &[String]) -> bool {
    let last = path.last().map(String::as_str);
    (path.len() >= 3 && path[0] == "specs" && last == Some("pressure")) || (path.iter().any(|p| p == "corner_designer") && last == Some("angle"))
}

/// A feed rate key (`cam.default_feed`, `cam.feeds_by_gauge.<ga>`, a material gauge's
/// `feed`, a machine's `feeds`): 0 is no feed at all.
fn is_feed_path(path: &[String]) -> bool {
    path.last().is_some_and(|l| l == "feed" || l == "default_feed") || path.iter().any(|p| p == "feeds_by_gauge" || p == "feeds")
}

/// The range checks: where the file in use (`cur`) holds a number the new value must be
/// one too; no new number may be negative (but a spec's pressure or a corner design's
/// angle) and no feed newly 0.
pub fn check_values(data: &Value, cur: &Value) -> Result<(), SaveError> {
    let refuse = |path: &[Step], v: &Value| {
        let (n, how) = noun(path);
        SaveError::range(format!("{}: {} is not {n} - {how}", path_text(path), shown(v)))
    };
    let mut old = Vec::new();
    leaves(cur, &mut Vec::new(), &mut old);
    for (path, v) in old {
        if !is_number(v) {
            continue;
        }
        match get(data, &path) {
            None => {}
            Some(n) if is_number(&n) => {}
            Some(n) => return Err(refuse(&path, &n)),
        }
    }
    let mut new = Vec::new();
    leaves(data, &mut Vec::new(), &mut new);
    for (path, v) in new {
        let Some(x) = v.as_f64().filter(|_| is_number(v)) else { continue };
        let words: Vec<String> = path.iter().map(Step::word).collect();
        let was = get(cur, &path);
        let same_as_before = was.as_ref().is_some_and(|w| match w {
            Value::Number(n) => n.as_f64() == Some(x),
            Value::Bool(b) => (if *b { 1.0 } else { 0.0 }) == x,
            _ => false,
        });
        if !x.is_finite() || (x < 0.0 && !negative_allowed(&words)) || (x <= 0.0 && is_feed_path(&words) && !same_as_before) {
            return Err(refuse(&path, v));
        }
    }
    Ok(())
}

/// Python's `v in (None, "")`.
fn unset(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

/// Python's `v or []` walked as a list (a text or a set of values walks its letters /
/// keys, which are never sets of values).
fn walk(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Object(o)) => o.keys().map(|k| json!(k)).collect(),
        Some(Value::String(s)) => s.chars().map(|c| json!(c.to_string())).collect(),
        _ => Vec::new(),
    }
}

/// A positive finite number (`specs._num`), or `None`.
fn pos_num(v: Option<&Value>) -> Option<f64> {
    v.and_then(almostcam_engine::specs::py_float).filter(|f| f.is_finite() && *f > 0.0)
}

fn label_of(e: &Map<String, Value>, k: &str) -> Value {
    e.get("label").cloned().unwrap_or_else(|| json!(k))
}

/// The library's own checks (the UI server's `spec_api.check_library`): a built-in
/// connector or seam deleted (only entries a shop added - `user` - may be), a corner
/// design out of range, an accessory without a name or a per, a next connector / seam
/// not in the library, a spec whose pressure, seam, rows, joints or styles the engine
/// cannot read, a default spec that is not there.
pub fn check_library(new: &Value, cur: &Value) -> Result<(), String> {
    let empty = Map::new();
    let obj = |v: Option<&Value>| v.and_then(Value::as_object).cloned().unwrap_or_default();
    for (grp, word) in [("ends", "connector"), ("seams", "seam")] {
        let have = cur.get(grp).and_then(Value::as_object).unwrap_or(&empty);
        let now = obj(new.get(grp));
        for (k, e) in have {
            let Some(e) = e.as_object().filter(|_| !k.starts_with('_')) else { continue };
            if !now.contains_key(k) && !truthy(e.get("user")) {
                return Err(format!("the {word} {} is built into the engine and cannot be deleted - hide it instead", py_repr(&label_of(e, k))));
            }
        }
    }
    let ends = obj(new.get("ends"));
    let seams = obj(new.get("seams"));
    let in_lib = |lib: &Map<String, Value>, v: &Value| v.as_str().is_some_and(|s| lib.contains_key(s));
    for (k, e) in &ends {
        let Some(e) = e.as_object().filter(|_| !k.starts_with('_')) else { continue };
        let name = py_text(&label_of(e, k));
        match e.get("corner_designer") {
            None | Some(Value::Null) => {}
            Some(Value::Object(des)) => {
                for (kind, d) in des {
                    if !KINDS.contains(&kind.as_str()) {
                        return Err(format!("{name}: corner {} is not one of female, male, plain", py_repr(&json!(kind))));
                    }
                    if let Some(p) = check_design(d, &format!("{name} {kind} corner")).into_iter().next() {
                        return Err(p);
                    }
                }
            }
            Some(_) => return Err(format!("{name}: the corner design must be a set of corners")),
        }
        for (i, a) in walk(e.get("accessories")).iter().enumerate() {
            let named = a.as_object().is_some_and(|a| {
                let n = a.get("name").filter(|v| truthy(Some(v))).map(py_text).unwrap_or_default();
                !n.trim().is_empty()
            });
            if !named {
                return Err(format!("{name}: accessory {} needs a name", i + 1));
            }
            let per = a.get("per").filter(|v| truthy(Some(v))).map(py_text).unwrap_or_else(|| "count".into());
            if per != "count" && per != "perimeter" {
                return Err(format!("{name}: accessory {} is per count or per perimeter", py_repr(a.get("name").unwrap_or(&Value::Null))));
            }
        }
        let nx = e.get("next");
        if !unset(nx) && !in_lib(&ends, nx.unwrap()) {
            return Err(format!("{name}: the next connector {} is not in the library", py_repr(nx.unwrap())));
        }
    }
    for (k, s) in &seams {
        let Some(s) = s.as_object().filter(|_| !k.starts_with('_')) else { continue };
        let nx = s.get("next");
        if !unset(nx) && !in_lib(&seams, nx.unwrap()) {
            return Err(format!("{}: the next seam {} is not in the library", py_text(&label_of(s, k)), py_repr(nx.unwrap())));
        }
    }
    let sp = match new.get("specs") {
        None | Some(Value::Null) => return Ok(()),
        Some(Value::Object(o)) => o,
        Some(_) => return Err("the specs must be a set of named specs".into()),
    };
    for (k, s) in sp {
        let Some(s) = s.as_object().filter(|_| !k.starts_with('_')) else { continue };
        let name = py_text(&label_of(s, k));
        if parse_pressure(s.get("pressure")).is_none() {
            return Err(format!("spec {name}: the pressure class is not a number of in. w.g."));
        }
        let seam = s.get("seam");
        if !unset(seam) && !in_lib(&seams, seam.unwrap()) {
            return Err(format!("spec {name}: seam {} is not in the library", py_repr(seam.unwrap())));
        }
        for tbl in ["rect", "round", "oval"] {
            for (i, r) in walk(s.get(tbl)).iter().enumerate() {
                let Some(r) = r.as_object().filter(|r| pos_num(r.get("max")).is_some()) else {
                    return Err(format!("spec {name}: {tbl} row {} needs a size (up to)", i + 1));
                };
                let j = r.get("joint");
                if !unset(j) && !in_lib(&ends, j.unwrap()) {
                    return Err(format!(
                        "spec {name}: {tbl} row up to {} - joint {} is not in the library",
                        py_text(r.get("max").unwrap_or(&Value::Null)),
                        py_repr(j.unwrap())
                    ));
                }
            }
        }
        for (i, r) in walk(s.get("styles")).iter().enumerate() {
            let Some(r) = r.as_object().filter(|r| pos_num(r.get("max_perimeter")).is_some()) else {
                return Err(format!("spec {name}: style row {} needs a perimeter (up to)", i + 1));
            };
            for w in ["unlined", "lined"] {
                let v = r.get(w);
                if !unset(v) && !v.and_then(Value::as_str).is_some_and(|t| STYLES.contains(&t)) {
                    return Err(format!("spec {name}: style {} is not one of {}", py_repr(v.unwrap()), STYLES.join(", ")));
                }
            }
        }
    }
    let d = sp.get("_default");
    if !unset(d) && !d.and_then(Value::as_str).is_some_and(|t| sp.contains_key(t)) {
        return Err(format!("the default spec {} is not in the specs", py_repr(d.unwrap())));
    }
    Ok(())
}

/// The whole save check: the new file as it will be written, or the refusal. `cur` is
/// the standards file in use (an empty set when it cannot be read).
pub fn check_standards(payload: &Value, cur: &Value) -> Result<Value, SaveError> {
    let Some(data) = payload.as_object() else {
        return Err(SaveError::job(format!(
            "the standards were not saved - they must be a set of named sections, not {}",
            crate::page::json_kind(payload)
        )));
    };
    let data = Value::Object(data.clone());
    check_values(&data, cur)?;
    let missing: Vec<&str> = SECTIONS.iter().copied().filter(|k| !data.get(*k).is_some_and(Value::is_object)).collect();
    if !missing.is_empty() {
        return Err(SaveError::job(format!("the standards were not saved - the section(s) {} are missing or not a set of values", missing.join(", "))));
    }
    check_library(&data, cur).map_err(|e| SaveError::job(format!("the standards were not saved - {e}")))?;
    test_cut(&data)?;
    Ok(data)
}

/// The new numbers must still cut and nest a plain straight joint.
fn test_cut(data: &Value) -> Result<(), SaveError> {
    let unusable = |e: String| SaveError::job(format!("the standards were not saved - a value is not usable ({e})"));
    let std = Standards::from_json(&data.to_string()).map_err(unusable)?;
    std.thickness("24", None).map_err(unusable)?;
    let keys = |grp: &str| -> Vec<String> { data[grp].as_object().map(|o| o.keys().filter(|k| !k.starts_with('_')).cloned().collect()).unwrap_or_default() };
    let (ends, seams) = (keys("ends"), keys("seams"));
    let end = if ends.iter().any(|k| k == "s_and_drive") { "s_and_drive".to_string() } else { ends.first().cloned().unwrap_or_else(|| "raw".into()) };
    let seam = if seams.iter().any(|k| k == "pittsburgh") { "pittsburgh".to_string() } else { seams.first().cloned().unwrap_or_else(|| "pittsburgh".into()) };
    let job = json!({"job": "CHECK", "items": [{"type": "straight_rect", "name": "CHECK", "width": 20, "depth": 12, "length": 24, "qty": 1,
        "gauge": "24", "seam": seam, "end_a": end, "end_b": end, "construction": "two_L"}]});
    let job = almostcam_engine::Job::from_json(&job.to_string()).map_err(|e| SaveError::job(e.message))?;
    crate::job_geometry::job_geometry(&job, &std, false)
        .map(|_| ())
        .map_err(|e| SaveError::job(format!("the standards were not saved - a test joint cannot be cut with them: {}", e.message)))
}

/// The file as the program writes it: `json.dump(data, indent=2)`, no newline after.
pub fn standards_text(data: &Value) -> String {
    almostcam_engine::pyjson::dumps_indent(data, 2)
}

/// Write the active standards atomically (a temporary file beside it, then a rename, so a
/// crash mid-write never leaves half a file) and keep the file it replaces as
/// `<name>.bak`.
pub fn write_standards(data: &Value, path: &Path) -> std::io::Result<()> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tmp = crate::stores::temp_name(folder, "standards");
    let res = (|| {
        crate::stores::write_synced(&tmp, standards_text(data).as_bytes())?;
        if path.is_file() {
            let mut bak = path.as_os_str().to_owned();
            bak.push(".bak");
            std::fs::copy(path, bak)?;
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// `POST /api/standards` on the standards file at `path`: check the new file against the
/// one there, write it, answer {ok: true}; or the refusal (nothing written).
pub fn save_standards(payload: &Value, path: &Path) -> Result<Value, SaveError> {
    let cur: Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    let data = check_standards(payload, &cur)?;
    write_standards(&data, path).map_err(|e| SaveError::job(format!("the standards were not saved - {e}")))?;
    Ok(json!({"ok": true}))
}

/// `POST /api/standards` as the server answers it: (HTTP status, body).
pub fn save_answer(payload: &Value, path: &Path) -> (u16, Value) {
    match save_standards(payload, path) {
        Ok(v) => (200, v),
        Err(e) => (400, e.body()),
    }
}
