//! The LABEL DESIGNER's working template and what a person does to it (the classic page's
//! `paper.js`: `openDesigner`, `pick`, `newFromPreset`, `setSeries`, `setField`, `addField`,
//! `delField`, `save`, `remove`, `preview`, `dragStart`, `fieldKey`). The template is the JSON
//! the engine stores; the page edits it as a value and the engine checks it on SAVE.

use crate::jobtable::tidy;
use crate::takeoff::Takeoff;
use almostcam_labels::{designer, job_out, stores};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The designer draws a label at 96 pixels an inch (times its zoom).
pub const PX: f32 = 96.0;

/// The words of each kind of thing a label can hold.
pub const KIND_WORD: [(&str, &str); 8] = [
    ("field", "Field (a value)"),
    ("text", "Fixed text"),
    ("qr", "QR code"),
    ("code39", "Code 39 barcode"),
    ("picture", "Blank picture"),
    ("logo", "Logo"),
    ("box", "Box"),
    ("line", "Line"),
];

pub fn kind_word(k: &str) -> &str {
    KIND_WORD.iter().find(|w| w.0 == k).map_or(k, |w| w.1)
}

/// The window's state (`pp.ld`).
#[derive(Debug, Clone, Default)]
pub struct Ld {
    pub open: bool,
    pub tpl: Option<Value>,
    pub sel: Option<usize>,
    pub err: String,
    pub dirty: bool,
    pub zoom: f64,
    pub builtin: bool,
    pub name: String,
    pub add_kind: String,
    pub add_key: String,
    /// The templates on offer (`{id, name, builtin, ...}`).
    pub list: Vec<Value>,
    /// What a drag on a field started from: (field, mode, x, y, w, h).
    pub drag: Option<(usize, bool, [f64; 4])>,
    /// The words last said (a toast of the classic).
    pub said: String,
}

pub fn snap(v: f64) -> f64 {
    (v * 16.0).round() / 16.0
}

fn r4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

fn num(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d)
}

impl Ld {
    pub fn series_f(&self, k: &str, d: f64) -> f64 {
        self.tpl.as_ref().map_or(d, |t| num(&t["series"], k, d))
    }

    pub fn fields(&self) -> Vec<Value> {
        self.tpl.as_ref().and_then(|t| t["fields"].as_array().cloned()).unwrap_or_default()
    }

    fn edit(&mut self, f: impl FnOnce(&mut Value)) {
        if let Some(t) = self.tpl.as_mut() {
            f(t);
            self.dirty = true;
        }
    }

    /// `setSeries`.
    pub fn set_series(&mut self, k: &str, v: Value) {
        self.edit(|t| {
            if !t["series"].is_object() {
                t["series"] = json!({});
            }
            t["series"][k] = v;
        });
    }

    /// `setField`.
    pub fn set_field(&mut self, i: usize, k: &str, v: Value) {
        self.edit(|t| {
            if let Some(f) = t["fields"].get_mut(i) {
                f[k] = v;
            }
        });
    }

    /// `addField`: a new thing at the corner, picked as the field to change.
    pub fn add_field(&mut self, kind: &str, key: &str) {
        let (w, h) = match kind {
            "qr" => (0.7, 0.7),
            "code39" => (1.6, 0.5),
            _ => (1.6, 0.22),
        };
        let mut f = json!({"kind": kind, "x": 0.2, "y": 0.2, "w": w, "h": h});
        if kind == "field" {
            f["key"] = json!(if key.is_empty() { "piece" } else { key });
            f["size"] = json!(10);
            f["align"] = json!("l");
        }
        if kind == "text" {
            f["text"] = json!("TEXT");
            f["size"] = json!(10);
            f["align"] = json!("l");
        }
        self.edit(|t| {
            if let Some(a) = t["fields"].as_array_mut() {
                a.push(f);
            }
        });
        self.sel = Some(self.fields().len().saturating_sub(1));
    }

    /// `delField`: the picked field goes.
    pub fn del_field(&mut self) {
        let Some(i) = self.sel else { return };
        self.edit(|t| {
            if let Some(a) = t["fields"].as_array_mut()
                && i < a.len()
            {
                a.remove(i);
            }
        });
        self.sel = None;
    }

    /// `newFromPreset`: a new template on a label stock with the classic's three fields.
    pub fn new_from_preset(&mut self, preset: &str) {
        let mut base = designer::series_default().as_object().cloned().unwrap_or_default();
        if let Some(p) = designer::series_presets().get(preset).and_then(Value::as_object) {
            for (k, v) in p {
                base.insert(k.clone(), v.clone());
            }
        }
        base.remove("name");
        let (w, h) = (num(&Value::Object(base.clone()), "width", 4.0), num(&Value::Object(base.clone()), "height", 2.0));
        self.tpl = Some(json!({"name": "New label", "series": base, "fields": [
            {"kind": "field", "key": "num", "x": 0.12, "y": 0.15, "w": 1.0, "h": 0.45, "size": 26, "bold": true, "align": "l"},
            {"kind": "field", "key": "fitting", "x": 1.2, "y": 0.2, "w": 2.0, "h": 0.25, "size": 11, "bold": true, "align": "l"},
            {"kind": "code39", "x": 0.1, "y": (h - 0.75).max(0.7), "w": (w - 0.3).min(3.0), "h": 0.55}]}));
        self.sel = Some(0);
        self.dirty = true;
        self.builtin = false;
        self.name = "New label".into();
    }

    /// `dragStart` / its `move`: the field follows the pointer by (dx, dy) inches from where it
    /// began, to the sixteenth, inside the label; `size` drags the corner.
    pub fn drag_field(&mut self, i: usize, size: bool, from: [f64; 4], dx: f64, dy: f64) {
        let (w, h) = (self.series_f("width", 4.0), self.series_f("height", 3.0));
        let line = self.fields().get(i).is_some_and(|f| f["kind"] == "line");
        let (fx, fy) = (from[0], from[1]);
        self.edit(|t| {
            let Some(g) = t["fields"].get_mut(i) else { return };
            if size {
                let (x, y) = (num(g, "x", 0.0), num(g, "y", 0.0));
                g["w"] = json!(0.0625f64.max((w - x).min(snap(from[2] + dx))));
                g["h"] = json!(if line { snap(from[3] + dy) } else { 0.0625f64.max((h - y).min(snap(from[3] + dy))) });
            } else {
                g["x"] = json!(0f64.max((w - 0.0625).min(snap(fx + dx))));
                g["y"] = json!(0f64.max((h - 0.0625).min(snap(fy + dy))));
            }
        });
    }

    /// `fieldKey`: arrows move the picked field a sixteenth (Shift: a quarter), Alt sizes it.
    pub fn nudge(&mut self, i: usize, dx: i32, dy: i32, shift: bool, alt: bool) {
        let d = if shift { 0.25 } else { 0.0625 };
        let (dx, dy) = (f64::from(dx) * d, f64::from(dy) * d);
        self.edit(|t| {
            let Some(g) = t["fields"].get_mut(i) else { return };
            if alt {
                g["w"] = json!(0.0625f64.max(r4(num(g, "w", 0.0) + dx)));
                g["h"] = json!(0.0625f64.max(r4(num(g, "h", 0.0) + dy)));
            } else {
                g["x"] = json!(0f64.max(r4(num(g, "x", 0.0) + dx)));
                g["y"] = json!(0f64.max(r4(num(g, "y", 0.0) + dy)));
            }
        });
        self.sel = Some(i);
    }

    /// The size line over the label (`sizeText`).
    pub fn size_text(&self) -> String {
        let Some(t) = &self.tpl else { return String::new() };
        let s = &t["series"];
        let per = if s["roll"].as_bool().unwrap_or(false) {
            " roll".to_string()
        } else {
            format!(" \u{b7} {} x {} per sheet", num(s, "columns", 1.0), num(s, "rows", 1.0))
        };
        format!("{} x {} in{per}", r4(num(s, "width", 0.0)), r4(num(s, "height", 0.0)))
    }
}

/// The field catalogue the engine offers: (key, label, sample).
pub fn catalog() -> Vec<(&'static str, &'static str, &'static str)> {
    designer::FIELD_KEYS.to_vec()
}

/// A field as drawn on the label: its words (`fieldView`).
pub fn field_text(f: &Value, has_logo: bool) -> String {
    let kind = f["kind"].as_str().unwrap_or("");
    let cat = |k: &str| catalog().into_iter().find(|c| c.0 == k);
    match kind {
        "field" => {
            let key = f["key"].as_str().unwrap_or("");
            let (label, sample) = cat(key).map_or((key, key), |c| (c.1, c.2));
            if f["show_label"].as_bool().unwrap_or(false) {
                let name = f["label"].as_str().filter(|s| !s.is_empty()).unwrap_or(label);
                format!("{name}: {sample}")
            } else {
                sample.to_string()
            }
        }
        "text" => f["text"].as_str().unwrap_or("").to_string(),
        "qr" => "QR".into(),
        "picture" => "BLANK".into(),
        "logo" if !has_logo => "LOGO".into(),
        _ => String::new(),
    }
}

/// The folder the templates are kept in.
pub fn dir_of(templates: &Option<PathBuf>) -> PathBuf {
    templates.clone().unwrap_or_else(|| PathBuf::from("label_templates"))
}

impl Ld {
    /// `loadTemplates`.
    pub fn load_list(&mut self, dir: &Path) {
        self.list = stores::list_templates(dir).as_array().cloned().unwrap_or_default();
    }

    /// `openDesigner`: the job's template (else the shop-barcode one) opens.
    pub fn open_for(&mut self, t: &Takeoff, dir: &Path) {
        let want = t
            .kept_ui
            .get("paper")
            .and_then(|p| p["labelTpl"].as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("builtin-shop-barcode")
            .to_string();
        *self = Ld { open: true, zoom: 1.0, add_kind: "field".into(), add_key: "piece".into(), ..Ld::default() };
        self.load_list(dir);
        self.pick(&want, dir);
    }

    /// `pick`: a template read from the folder.
    pub fn pick(&mut self, id: &str, dir: &Path) {
        match job_out::load_template(id, Some(dir)) {
            Ok(t) => {
                let v = t.to_value();
                self.builtin = designer::builtin().iter().any(|b| b["id"] == id);
                self.name = v["name"].as_str().unwrap_or("").to_string();
                self.tpl = Some(v);
                self.sel = None;
                self.err.clear();
                self.dirty = false;
            }
            Err(e) => self.err = if e.is_empty() { "That template could not be read.".into() } else { e },
        }
    }

    /// SAVE and SAVE AS NEW: the words the page says, `Err` the engine's refusal.
    pub fn save(&mut self, as_new: bool, dir: &Path) -> Result<String, String> {
        let Some(cur) = self.tpl.clone() else { return Err("Not saved.".into()) };
        let mut t = cur.clone();
        let name = tidy(&self.name);
        t["name"] = json!(if name.is_empty() { cur["name"].as_str().unwrap_or("").to_string() } else { name });
        if as_new || self.builtin || t["name"] != cur["name"] {
            t.as_object_mut().map(|o| o.remove("id"));
        }
        if let Some(o) = t.as_object_mut() {
            o.remove("builtin");
            o.remove("format");
        }
        match stores::save_template(&t, dir, true) {
            Ok(r) => {
                self.err.clear();
                self.dirty = false;
                self.builtin = false;
                let id = r["id"].as_str().unwrap_or("").to_string();
                let said = format!(
                    "Label template saved - {} ({}).",
                    r["name"].as_str().unwrap_or(""),
                    r["path"].as_str().unwrap_or("")
                );
                self.load_list(dir);
                self.pick(&id, dir);
                Ok(said)
            }
            Err(e) => {
                self.err = if e.message.is_empty() { "Not saved.".into() } else { e.message };
                Err(self.err.clone())
            }
        }
    }

    /// DELETE: a template of the shop's own goes to `_deleted`. True when the job used it.
    pub fn remove(&mut self, t: &mut Takeoff, dir: &Path) -> Option<String> {
        let id = self.tpl.as_ref().and_then(|t| t["id"].as_str()).filter(|_| !self.builtin)?.to_string();
        if let Err(e) = stores::delete_template(&id, dir) {
            self.err = if e.message.is_empty() { "Not deleted.".into() } else { e.message };
            return None;
        }
        if t.kept_ui.get("paper").and_then(|p| p["labelTpl"].as_str()) == Some(id.as_str()) {
            t.set_label_template("");
        }
        self.load_list(dir);
        self.pick("builtin-shop-barcode", dir);
        Some("Template moved to label_templates/_deleted.".into())
    }

    /// PREVIEW: the template printed as a PDF over the job's own labels (up to 12), else a
    /// sample label.
    pub fn preview(&self, t: &Takeoff, std: &almostcam_engine::Standards) -> Result<Vec<u8>, String> {
        let Some(cur) = &self.tpl else { return Err("Pick a label template first.".into()) };
        let mut tv = cur.clone();
        let name = tidy(&self.name);
        if !name.is_empty() {
            tv["name"] = json!(name);
        }
        let tpl = designer::validate(&tv)?;
        let mut recs = Vec::new();
        let mut color = None;
        if !t.items.is_empty() {
            let payload = Value::Object(t.job_payload());
            if let Ok(job) = almostcam_engine::job::Job::from_value(&payload)
                && let Ok((_k, r, _e)) = job_out::full_label_records(&job, std, &almostcam_labels::local_time::today())
            {
                recs = r.into_iter().take(12).collect();
                let c = t.job_color();
                color = (!c.is_empty()).then_some(c);
            }
        }
        if recs.is_empty() {
            recs = vec![designer::sample_record()];
            let c = t.job_color();
            color = (!c.is_empty()).then_some(c);
        }
        designer::write_pdf(&recs, &tpl, color.as_deref())
    }
}

/// PREVIEW from the LABELS panel: the job's labels (up to 12, else the sample one) on a saved or
/// built-in template, as a PDF (`/api/label_preview` with a template id).
pub fn preview_template(t: &Takeoff, std: &almostcam_engine::Standards, id: &str, dir: &Path) -> Result<Vec<u8>, String> {
    let tpl = job_out::load_template(id, Some(dir))?;
    let mut recs = Vec::new();
    let mut color = None;
    if !t.items.is_empty() {
        let payload = Value::Object(t.job_payload());
        if let Ok(job) = almostcam_engine::job::Job::from_value(&payload)
            && let Ok((_k, r, _e)) = job_out::full_label_records(&job, std, &almostcam_labels::local_time::today())
        {
            recs = r.into_iter().take(12).collect();
            let c = t.job_color();
            color = (!c.is_empty()).then_some(c);
        }
    }
    if recs.is_empty() {
        recs = vec![designer::sample_record()];
        let c = t.job_color();
        color = (!c.is_empty()).then_some(c);
    }
    designer::write_pdf(&recs, &tpl, color.as_deref())
}

impl Takeoff {
    /// USE FOR THIS JOB: the job prints its labels with this template ("" for the shop's).
    pub fn set_label_template(&mut self, id: &str) {
        let mut paper = match self.kept_ui.get("paper") {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        paper.insert("labelTpl".into(), json!(id));
        self.kept_ui.insert("paper".into(), Value::Object(paper));
    }
}
