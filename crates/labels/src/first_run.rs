//! The first run: the checklist of every standards number flagged VERIFY (what a shop
//! cuts a first article of and measures before it trusts the number), for the guided
//! first run on the Shop Standards page and the printable first-cut checklist; and the
//! first-run marker (`first-run.json` in the program's folder) that records when the
//! shop said it is done. The guided run is offered only while the program cuts on the
//! neutral standards and no shop has said done.

use almostcam_engine::pipeline::py_str;
use almostcam_engine::standards::truthy;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The marker's file name in the program's folder.
pub const MARKER_FILENAME: &str = "first-run.json";

/// The blocks in the order a shop meets them on the table: connectors and seams first,
/// then the machine, then estimating.
const ORDER: [&str; 16] = [
    "company", "cam", "seams", "ends", "elbow", "sq2r", "curb", "curb_adapter", "taps", "damper", "flex_connector", "estimating", "materials", "gauge_tables", "dxf", "bend",
];

const SKIP_KEYS: [&str; 10] = ["label", "note", "verify", "measured", "hidden", "_src", "_verify", "_note", "depth_choices", "src"];

fn numeric_items(block: &Map<String, Value>) -> Vec<Value> {
    block.iter().filter(|(k, v)| !k.starts_with('_') && !SKIP_KEYS.contains(&k.as_str()) && v.is_number()).map(|(k, v)| json!({"key": k, "value": v})).collect()
}

fn label(block: &Map<String, Value>, key: &str) -> String {
    block.get("label").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| key.replace('_', " "))
}

fn note(v: Option<&Value>) -> Option<String> {
    v.filter(|v| truthy(Some(v))).map(py_str)
}

/// Every block flagged `verify: true` (and every flagged block one level down), in the
/// standards' order: {section, key, label, values [{key, value}], note}. `geometry` is
/// pinned and never listed.
pub fn verify_checklist(data: &Value) -> Vec<Value> {
    let Some(d) = data.as_object() else { return Vec::new() };
    let mut sections: Vec<&str> = ORDER.iter().copied().filter(|s| d.contains_key(*s)).collect();
    sections.extend(d.keys().map(String::as_str).filter(|s| !ORDER.contains(s) && !s.starts_with('_')));
    let mut out = Vec::new();
    for sec in sections {
        let Some(blk) = d.get(sec).and_then(Value::as_object) else { continue };
        if sec == "geometry" {
            continue;
        }
        if blk.get("verify") == Some(&Value::Bool(true)) {
            out.push(json!({"section": sec, "key": sec, "label": label(blk, sec), "values": numeric_items(blk), "note": note(blk.get("note")).unwrap_or_default()}));
        }
        for (k, v) in blk {
            let Some(v) = v.as_object().filter(|_| !k.starts_with('_')) else { continue };
            if truthy(v.get("hidden")) {
                continue;
            }
            if v.get("verify") == Some(&Value::Bool(true)) || v.get("_verify") == Some(&Value::Bool(true)) {
                let n = note(v.get("note")).or_else(|| note(v.get("_note"))).unwrap_or_default();
                out.push(json!({"section": sec, "key": format!("{sec}.{k}"), "label": label(v, k), "values": numeric_items(v), "note": n}));
            }
        }
    }
    out
}

/// The printable first-cut checklist (Markdown): one checkbox per flagged block with
/// the numbers to measure (the blocks' own notes are not printed).
pub fn checklist_markdown(data: &Value) -> String {
    let mut lines: Vec<String> = [
        "# AlmostCAM first-cut checklist",
        "",
        "Every number below is a VERIFY-flagged default that ships with AlmostCAM: an industry-typical placeholder, not your shop's. Cut ONE first article of each fitting family you use, measure it against the table, and replace the value in Shop Standards (UNLOCK EDITING -> SAVE & LOCK). Values marked MEASURED in the app are yours and need no re-check.",
        "",
        "Order of work: straight duct first (connector allowances and the seam), then the elbow family, then square-to-round, then the rest. Nothing in `geometry` is on this list - it is pinned.",
        "",
    ]
    .map(String::from)
    .to_vec();
    let mut cur: Option<String> = None;
    for it in verify_checklist(data) {
        let sec = it["section"].as_str().unwrap_or("").to_string();
        if cur.as_deref() != Some(sec.as_str()) {
            lines.push(format!("## {}", sec.replace('_', " ").to_uppercase()));
            lines.push(String::new());
            cur = Some(sec);
        }
        let vals: Vec<String> = it["values"].as_array().into_iter().flatten().map(|v| format!("`{}` = {}", v["key"].as_str().unwrap_or(""), crate::designer::py_g(v["value"].as_f64().unwrap_or(0.0)))).collect();
        let vals = if vals.is_empty() { "(no numeric value - confirm the construction)".to_string() } else { vals.join(", ") };
        lines.push(format!("- [ ] **{}** (`{}`): {vals}", it["label"].as_str().unwrap_or(""), it["key"].as_str().unwrap_or("")));
    }
    lines.push(String::new());
    lines.push("When every box is ticked, the app's NEUTRAL DEFAULTS banner goes away on its own: it reads the flags off the standards file.".into());
    lines.push(String::new());
    lines.join("\n")
}

/// The marker's path in the program's folder.
pub fn marker_path(dir: &Path) -> PathBuf {
    dir.join(MARKER_FILENAME)
}

/// The marker as saved, or an empty set when there is none (or it cannot be read).
pub fn read_marker(dir: &Path) -> Map<String, Value> {
    std::fs::read_to_string(marker_path(dir)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// Write the marker: done (and when, `now` = the UTC time to the second as
/// "2026-11-30T12:34:56+00:00") or not done, with `extra`'s fields (not `_` ones).
pub fn write_marker(dir: &Path, done: bool, extra: &Map<String, Value>, now: &str) -> std::io::Result<Map<String, Value>> {
    let mut d = Map::new();
    d.insert("done".into(), json!(done));
    d.insert("done_at".into(), json!(if done { now } else { "" }));
    for (k, v) in extra.iter().filter(|(k, _)| !k.starts_with('_')) {
        d.insert(k.clone(), v.clone());
    }
    std::fs::write(marker_path(dir), almostcam_engine::pyjson::dumps_indent(&Value::Object(d.clone()), 1))?;
    Ok(d)
}

/// What the page reads for the first run: pending (on the neutral standards and no
/// shop has said done), when it was done, whether the standards are the neutral ones,
/// and the checklist.
pub fn first_run_payload(data: &Value, dir: &Path, neutral: bool) -> Value {
    let m = read_marker(dir);
    json!({
        "pending": neutral && !truthy(m.get("done")),
        "done_at": m.get("done_at").cloned().unwrap_or(json!("")),
        "neutral": neutral,
        "checklist": verify_checklist(data),
    })
}

/// `POST /api/first_run` {done?, company?}: the marker written (done unless `done` is
/// false) and the first run as the page now reads it.
pub fn post_first_run(payload: &Value, data: &Value, dir: &Path, neutral: bool, now: &str) -> (u16, Value) {
    let body = match payload {
        Value::Null => Map::new(),
        Value::Object(o) => o.clone(),
        _ => return (500, json!({"error": "TypeError: the request is not a set of named values"})),
    };
    let done = body.get("done").map(|v| truthy(Some(v))).unwrap_or(true);
    let mut extra = Map::new();
    extra.insert("company".into(), json!(body.get("company").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default()));
    match write_marker(dir, done, &extra, now) {
        Ok(m) => (200, json!({"ok": true, "marker": m, "first_run": first_run_payload(data, dir, neutral)})),
        Err(e) => (500, json!({"error": format!("OSError: {e}")})),
    }
}
