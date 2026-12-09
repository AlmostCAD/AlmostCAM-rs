//! The job file as the page holds it: the takeoff written into a job document (the classic
//! `buildDoc`: `ui` = the takeoff, `engine` = what the engine is posted) and a document read
//! back onto the takeoff (`applyUi`). The file itself is read and written by the labels
//! crate's stores, the same code behind the classic page's `/api/jobs*` routes.
//!
//! A file made by the classic page opens here and one made here opens there: the items are
//! the same sets of fields. Where this page holds a field as text and the classic as
//! something else, it is converted at the file: `buyout` is `true` in the file, and the
//! few fields that are objects there (`fit_params`, `dxf`, `fsplit`) are kept as their JSON
//! text here and written back as the objects they were.

use crate::item::{Item, js_number_text, seed_item};
use crate::takeoff::Takeoff;
use serde_json::{Map, Value, json};

/// Fields the classic page keeps as objects.
const OBJECT_KEYS: &[&str] = &["fit_params", "dxf", "fsplit", "dxfSample", "segCuts"];

/// An item as the file holds it.
pub fn item_json(it: &Item) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(it.id));
    for (k, v) in &it.f {
        if k == "buyout" {
            if !v.is_empty() {
                o.insert(k.clone(), json!(true));
            }
        } else if OBJECT_KEYS.contains(&k.as_str())
            && let Ok(parsed) = serde_json::from_str::<Value>(v)
            && (parsed.is_object() || parsed.is_array() || parsed.is_boolean())
        {
            o.insert(k.clone(), parsed);
        } else {
            o.insert(k.clone(), json!(v));
        }
    }
    Value::Object(o)
}

/// An item read from the file (`None` when it is not a set of fields with an id).
pub fn item_of(v: &Value) -> Option<Item> {
    let o = v.as_object()?;
    let id = o
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let mut it = seed_item(id);
    it.f.clear();
    for (k, x) in o {
        if k == "id" {
            continue;
        }
        let s = match x {
            Value::Null => continue,
            Value::String(s) => s.clone(),
            Value::Number(n) => n
                .as_f64()
                .map(js_number_text)
                .unwrap_or_else(|| n.to_string()),
            Value::Bool(b) => {
                if k == "buyout" {
                    if *b { "1".into() } else { continue }
                } else {
                    b.to_string()
                }
            }
            other => other.to_string(),
        };
        // a saved job from before the 4-panel naming: the same fix the classic makes
        let s = if k == "transCon" && s == "4 panels (4318)" {
            "4 panels (tab + pocket)".to_string()
        } else {
            s
        };
        it.f.insert(k.clone(), s);
    }
    Some(it)
}

/// The job file's document for the takeoff as it stands.
pub fn build_doc(t: &Takeoff, name: &str) -> Value {
    let mut ui = t.kept_ui.clone();
    ui.insert(
        "items".into(),
        Value::Array(t.items.iter().map(item_json).collect()),
    );
    ui.insert("nextId".into(), json!(t.next_id));
    ui.insert(
        "selId".into(),
        t.sel.as_ref().map_or(Value::Null, |s| json!(s)),
    );
    ui.insert("presetName".into(), json!(t.preset_name));
    json!({"name": name, "job": t.job_number, "proj": t.proj, "ui": ui, "engine": t.job_payload()})
}

/// What a document's takeoff holds, as the file reads it: the number of items put on the
/// takeoff, or `None` when the document has no takeoff (an engine job only).
pub fn apply_doc(t: &mut Takeoff, doc: &Value) -> Option<usize> {
    let ui = doc.get("ui").and_then(Value::as_object)?;
    let list = ui.get("items").and_then(Value::as_array)?;
    let items: Vec<Item> = list.iter().filter_map(item_of).collect();
    let n = items.len();
    let text = |v: Option<&Value>| match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(x)) => x.as_f64().map(js_number_text).unwrap_or_default(),
        _ => String::new(),
    };
    t.next_id = ui
        .get("nextId")
        .and_then(Value::as_u64)
        .filter(|n| *n != 0)
        .map_or(n as u32 + 2, |n| n as u32);
    t.sel = ui
        .get("selId")
        .and_then(Value::as_str)
        .filter(|s| items.iter().any(|i| i.id == *s))
        .map(str::to_string)
        .or_else(|| items.first().map(|i| i.id.clone()));
    t.items = items;
    let job = text(doc.get("job"));
    t.job_number = if job.is_empty() { "1001".into() } else { job };
    t.proj = text(doc.get("proj"));
    if let Some(p) = ui
        .get("presetName")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    {
        t.preset_name = p.to_string();
    }
    let eng = doc.get("engine");
    t.machine = text(eng.and_then(|e| e.get("machine")));
    t.stock = text(eng.and_then(|e| e.get("stock")));
    t.kept_ui = ui
        .iter()
        .filter(|(k, _)| !["items", "nextId", "selId", "presetName"].contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    t.nest_base.clear();
    t.toast = None;
    t.item_errs.clear();
    t.server_err.clear();
    Some(n)
}

/// The takeoff set back to a new job (the classic NEW JOB).
pub fn new_job(t: &mut Takeoff) {
    let presets = std::mem::take(&mut t.presets);
    let keep = (t.carry_size, t.carry_spec, t.carry_loc);
    *t = Takeoff::new();
    t.presets = presets;
    (t.carry_size, t.carry_spec, t.carry_loc) = keep;
}

/// What the page compares to know the job changed since it was saved (the classic
/// `contentKey`).
pub fn content_key(t: &Takeoff) -> String {
    serde_json::to_string(&json!([
        t.items.iter().map(item_json).collect::<Vec<_>>(),
        t.kept_ui,
        t.job_number,
        t.proj,
        t.preset_name,
        t.machine,
        t.stock
    ]))
    .unwrap_or_default()
}

/// The key of a job nothing has been done to (a new job): the restore bar and the autosave
/// leave it alone.
pub fn pristine_key() -> String {
    content_key(&Takeoff::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_goes_into_the_file_and_comes_back_the_same() {
        let mut t = Takeoff::new();
        t.load_sample_job();
        t.set_field("drawing", "M-4");
        t.sel = Some("A-02".into());
        t.items[1].set("buyout", "1");
        t.proj = "Made-up Depot".into();
        let doc = build_doc(&t, "Depot");
        assert_eq!(
            doc["ui"]["items"][1]["buyout"],
            json!(true),
            "the classic holds a bought-out item as true"
        );
        assert_eq!(doc["engine"]["job"], json!("1001"));
        let mut back = Takeoff::new();
        assert_eq!(apply_doc(&mut back, &doc), Some(3));
        assert_eq!(content_key(&back), content_key(&t));
        assert_eq!(
            (back.sel.as_deref(), back.next_id, back.proj.as_str()),
            (Some("A-02"), t.next_id, "Made-up Depot")
        );
    }

    #[test]
    fn what_the_classic_page_writes_is_read() {
        let doc = json!({"job": 2002, "proj": null, "ui": {"nextId": 3, "selId": "A-09", "layout": {"sep": {}}, "paper": {"color": "#d9822b", "labelTpl": ""},
            "items": [{"id": "A-01", "w": "20", "d": "12", "qty": 2, "buyout": true, "fit_params": {"throat": 4}, "transCon": "4 panels (4318)", "system": null}]},
            "engine": {"job": "2002", "machine": "m1", "stock": "s1", "items": []}});
        let mut t = Takeoff::new();
        assert_eq!(apply_doc(&mut t, &doc), Some(1));
        let it = &t.items[0];
        assert_eq!(
            (
                it.get("qty"),
                it.get("buyout"),
                it.get("transCon"),
                it.has("system")
            ),
            ("2", "1", "4 panels (tab + pocket)", false)
        );
        assert_eq!(t.job_number, "2002");
        assert_eq!(
            t.sel.as_deref(),
            Some("A-01"),
            "a selection that is not in the job falls to the first item"
        );
        assert_eq!((t.machine.as_str(), t.stock.as_str()), ("m1", "s1"));
        // the parts of the file this page does not use ride along and are written back
        let out = build_doc(&t, "x");
        assert_eq!(out["ui"]["layout"], json!({"sep": {}}));
        assert_eq!(out["ui"]["items"][0]["fit_params"], json!({"throat": 4}));
        assert_eq!(
            out["engine"]["layout"],
            json!({"sep": {}}),
            "the engine is posted the layout"
        );
        assert_eq!(
            (
                out["engine"]["machine"].as_str(),
                out["engine"]["stock"].as_str(),
                out["engine"]["color"].as_str()
            ),
            (Some("m1"), Some("s1"), Some("#d9822b"))
        );
    }

    #[test]
    fn an_engine_job_alone_has_no_takeoff() {
        let mut t = Takeoff::new();
        assert_eq!(
            apply_doc(
                &mut t,
                &json!({"engine": {"items": [{"type": "straight_rect"}]}})
            ),
            None
        );
        assert_eq!(content_key(&t), pristine_key(), "nothing was changed");
    }

    #[test]
    fn a_new_job_is_the_pristine_one_and_a_change_is_not() {
        let mut t = Takeoff::new();
        assert_eq!(content_key(&t), pristine_key());
        t.set_field("w", "30");
        assert_ne!(content_key(&t), pristine_key());
        new_job(&mut t);
        assert_eq!(content_key(&t), pristine_key());
    }
}
