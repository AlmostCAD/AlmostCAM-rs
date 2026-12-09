//! The label designer: label stock ("series") and templates the shop lays out itself -
//! fields placed in inches from the label's top-left - printed as PDF pages or in the
//! label printer's language. No template = the default label (`label_pdf`, `zpl`).
//!
//! A template may carry the shop's logo (a PNG, stored as base64); it prints as an image
//! on the PDF and as a 1-bit raster in the label printer's language.

use crate::code39;
use crate::pdf::{Obj, text_width};
use crate::records::{Record, parse_color, round_even};
use crate::zpl::zpl_field;
use serde_json::{Map, Value, json};

const PT: f64 = 72.0;

/// The tag a stored template carries.
pub const FORMAT: &str = "label-template";
/// The file name ending of a template in the shop's templates folder.
pub const TEMPLATE_EXT: &str = ".label.json";

/// What a field can show: key -> (the shop's word, a sample value).
pub const FIELD_KEYS: &[(&str, &str, &str)] = &[
    ("num", "Piece no.", "17"),
    ("piece", "PC #", "A-01-1"),
    ("seq", "PC k of n", "PC 17 OF 40"),
    ("seq5", "Sequence", "00017"),
    ("dl", "Job no.", "1001"),
    ("proj", "Project", "MAIN ST CLINIC"),
    ("fitting", "Fitting", "Radius elbow"),
    ("item", "Item", "E-01"),
    ("qty", "Qty", "2"),
    ("dims", "Size", "20 x 12 x 59"),
    ("conn_size", "A x B / LG", "20-00 x 12-00  LG 59-00"),
    ("gauge_line", "Gauge", "24.0: GALVANIZED"),
    ("gauge", "Gauge (short)", "24 ga"),
    ("seam_big", "Seam", "PITTS"),
    ("conn_a", "Connector A", "S & D"),
    ("conn_b", "Connector B", "T.D.C."),
    ("drives", "Drives / slips", "DRIVES ON 12\" SIDES / SLIPS ON 20\""),
    ("liner", "Liner", "No Liner"),
    ("special", "Special", "HOLD FOR FIELD"),
    ("breakdown", "Breakdown", "FLAT"),
    ("face_line", "Face / segment", ""),
    ("pressure", "Pressure", "2\" wg"),
    ("blank_size", "Blank size", "60-00 x 33-09"),
    ("blank_n_of_m", "Blank n of m", "Blank 1 of 4"),
    ("prog", "Program", "1001-003.cnc"),
    ("date", "Date", "10/21/2026"),
    ("company", "Company", "YOUR SHOP"),
    ("drawing", "Drawing", "M-201"),
    ("floor", "Floor", "2"),
    ("sys", "System", "SA-1"),
    ("change_order", "Change order", "CO-3"),
    ("user1", "User 1", ""),
    ("user2", "User 2", ""),
    ("location", "Location", "2 / SA-1"),
    ("barcode_id", "Barcode id", "1001-00017"),
];

pub const KINDS: &[&str] = &["field", "text", "qr", "code39", "picture", "logo", "box", "line"];

fn field_word(key: &str) -> Option<&'static str> {
    FIELD_KEYS.iter().find(|f| f.0 == key).map(|f| f.1)
}

fn rec_str(rec: &Record, k: &str) -> String {
    match rec.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => almostcam_engine::pipeline::py_str(v),
    }
}

/// The piece id a Code 39 carries: `<job>-<5-digit sequence>`.
pub fn barcode_id(rec: &Record) -> String {
    if let Some(v) = rec.get("barcode_id").filter(|v| almostcam_engine::standards::truthy(Some(v))) {
        return almostcam_engine::pipeline::py_str(v);
    }
    let job: String = rec_str(rec, "dl").to_uppercase().chars().map(|c| if c.is_ascii_digit() || c.is_ascii_uppercase() || ".$/+% -".contains(c) { c } else { '-' }).collect();
    let job = if job.is_empty() { "0".to_string() } else { job };
    let seq = rec.get("seq5").map(almostcam_engine::pipeline::py_str).unwrap_or_else(|| "00000".into());
    format!("{job}-{seq}")
}

/// The text a field shows for one label record.
pub fn value_of(rec: &Record, key: &str) -> String {
    match key {
        "conn_size" => format!("{} x {}  LG {}", rec_str(rec, "A16"), rec_str(rec, "B16"), rec_str(rec, "L16")).trim().to_string(),
        "blank_size" => rec_str(rec, "blank_line").split("   Blank:").next().unwrap_or("").trim().to_string(),
        "blank_n_of_m" => {
            let t = |k: &str| rec.get(k).filter(|v| almostcam_engine::standards::truthy(Some(v)));
            if let (Some(n), Some(m)) = (t("blank_n"), t("blank_m")) {
                return format!("Blank {} of {}", almostcam_engine::pipeline::py_str(n), almostcam_engine::pipeline::py_str(m));
            }
            let bl = rec_str(rec, "blank_line");
            match bl.split_once("Blank:") {
                Some((_, rest)) => format!("Blank {}", rest.trim()),
                None => String::new(),
            }
        }
        "barcode_id" => barcode_id(rec),
        k => rec_str(rec, k),
    }
}

// --- templates --------------------------------------------------------------------

/// The label stock, in inches.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub width: f64,
    pub height: f64,
    pub rows: i64,
    pub columns: i64,
    pub left: f64,
    pub top: f64,
    pub col_gap: f64,
    pub row_gap: f64,
    pub page_width: f64,
    pub page_height: f64,
    pub roll: bool,
    pub border: bool,
    pub landscape: bool,
    /// `off` | `band` | `background`.
    pub job_color: String,
    pub band_height: f64,
    pub dpi: i64,
}

impl Default for Series {
    fn default() -> Self {
        Self {
            width: 4.0,
            height: 10.0 / 3.0,
            rows: 3,
            columns: 2,
            left: 0.25,
            top: 0.5,
            col_gap: 0.0,
            row_gap: 0.0,
            page_width: 8.5,
            page_height: 11.0,
            roll: false,
            border: true,
            landscape: false,
            job_color: "band".into(),
            band_height: 0.18,
            dpi: 203,
        }
    }
}

/// One thing on the label.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Field {
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub key: Option<String>,
    pub text: Option<String>,
    pub size: f64,
    pub bold: bool,
    pub align: String,
    pub show_label: bool,
    pub label: Option<String>,
    pub border: Option<bool>,
    pub human: Option<bool>,
}

/// A checked template.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub series: Series,
    pub fields: Vec<Field>,
    /// The logo's PNG file, when the template has one.
    pub logo_png: Option<Vec<u8>>,
}

impl Template {
    /// The template as it is stored.
    pub fn to_value(&self) -> Value {
        let s = &self.series;
        let fields: Vec<Value> = self
            .fields
            .iter()
            .map(|f| {
                let mut g = Map::new();
                g.insert("kind".into(), json!(f.kind));
                for (k, v) in [("x", f.x), ("y", f.y), ("w", f.w), ("h", f.h)] {
                    g.insert(k.into(), json!(v));
                }
                if let Some(k) = &f.key {
                    g.insert("key".into(), json!(k));
                }
                if let Some(t) = &f.text {
                    g.insert("text".into(), json!(t));
                }
                if matches!(f.kind.as_str(), "field" | "text") {
                    g.insert("size".into(), json!(f.size));
                    g.insert("bold".into(), json!(f.bold));
                    g.insert("align".into(), json!(f.align));
                    g.insert("show_label".into(), json!(f.show_label));
                    if let Some(l) = &f.label {
                        g.insert("label".into(), json!(l));
                    }
                }
                if let Some(b) = f.border {
                    g.insert("border".into(), json!(b));
                }
                if let Some(h) = f.human {
                    g.insert("human".into(), json!(h));
                }
                Value::Object(g)
            })
            .collect();
        let mut v = json!({"format": FORMAT, "id": self.id, "name": self.name, "series": {
            "width": s.width, "height": s.height, "rows": s.rows, "columns": s.columns, "left": s.left, "top": s.top,
            "col_gap": s.col_gap, "row_gap": s.row_gap, "page_width": s.page_width, "page_height": s.page_height,
            "roll": s.roll, "border": s.border, "landscape": s.landscape, "job_color": s.job_color,
            "band_height": s.band_height, "dpi": s.dpi}, "fields": fields});
        if let Some(png) = &self.logo_png {
            v["logo_png"] = json!(crate::png::b64encode(png));
        }
        v
    }
}

/// Python's `%g` (six significant digits, trailing zeros dropped).
pub fn py_g(x: f64) -> String {
    py_g_prec(x, 6)
}

/// Python's `%.<p>g`.
pub fn py_g_prec(x: f64, p: usize) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    if !x.is_finite() {
        return if x.is_nan() { "nan".into() } else if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let e = format!("{:.*e}", p - 1, x);
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if exp < -4 || exp >= p as i32 {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        strip(&format!("{:.*}", (p as i32 - 1 - exp).max(0) as usize, x))
    }
}

/// A value as Python's `repr()` writes it.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::String(s) => {
            let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            let mut out = String::from(q);
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == q => {
                        out.push('\\');
                        out.push(c);
                    }
                    c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push(q);
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_repr(&json!(k)), py_repr(v))).collect::<Vec<_>>().join(", ")),
        v => almostcam_engine::pipeline::py_str(v),
    }
}

fn num(v: Option<&Value>, default: f64, what: &str, lo: f64, hi: f64) -> Result<f64, String> {
    let v = v.cloned().unwrap_or(json!(default));
    let x = match &v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => {
            let t = s.trim().to_lowercase().replace('_', "");
            match t.as_str() {
                "inf" | "+inf" | "infinity" | "+infinity" => Some(f64::INFINITY),
                "-inf" | "-infinity" => Some(f64::NEG_INFINITY),
                "nan" | "+nan" | "-nan" => Some(f64::NAN),
                _ => t.parse::<f64>().ok().filter(|_| !t.is_empty() && !t.starts_with("0x")),
            }
        }
        _ => None,
    };
    let Some(x) = x else { return Err(format!("{what} must be a number, not {}", py_repr(&v))) };
    if !x.is_finite() || x < lo || x > hi {
        return Err(format!("{what} {} is out of range ({} to {})", py_g(x), py_g(lo), py_g(hi)));
    }
    Ok(x)
}

fn boolean(v: Option<&Value>, default: bool) -> bool {
    match v {
        None => default,
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        Some(v) => almostcam_engine::standards::truthy(Some(v)),
    }
}

fn py_text(v: Option<&Value>) -> String {
    match v.filter(|v| almostcam_engine::standards::truthy(Some(v))) {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v @ (Value::Array(_) | Value::Object(_))) => py_repr(v),
        Some(v) => almostcam_engine::pipeline::py_str(v),
    }
}

/// A file-safe id: lower case letters and digits joined by "-", at most 60.
pub fn clean_id(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.trim().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    out.chars().take(60).collect()
}

/// The template checked and cleaned, or a sentence naming the first problem.
pub fn validate(tpl: &Value) -> Result<Template, String> {
    let Some(t) = tpl.as_object() else { return Err("a label template is a set of named values".into()) };
    let name = py_text(t.get("name")).split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("the label template needs a name".into());
    }
    let idsrc = t.get("id").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(|v| py_text(Some(v))).unwrap_or_else(|| name.clone());
    let id = clean_id(&idsrc);
    if id.is_empty() {
        return Err("the template name needs a letter or a digit".into());
    }
    let empty = Map::new();
    let si = t.get("series").and_then(Value::as_object).unwrap_or(&empty);
    let mut s = Series::default();
    s.width = num(si.get("width"), s.width, "label width", 0.5, 12.0)?;
    s.height = num(si.get("height"), s.height, "label height", 0.5, 12.0)?;
    s.rows = num(si.get("rows"), s.rows as f64, "rows", 1.0, 30.0)? as i64;
    s.columns = num(si.get("columns"), s.columns as f64, "columns", 1.0, 30.0)? as i64;
    s.left = num(si.get("left"), s.left, "left", 0.0, 10.0)?;
    s.top = num(si.get("top"), s.top, "top", 0.0, 10.0)?;
    s.col_gap = num(si.get("col_gap"), s.col_gap, "col gap", 0.0, 10.0)?;
    s.row_gap = num(si.get("row_gap"), s.row_gap, "row gap", 0.0, 10.0)?;
    s.page_width = num(si.get("page_width"), s.page_width, "page width", 1.0, 40.0)?;
    s.page_height = num(si.get("page_height"), s.page_height, "page height", 1.0, 40.0)?;
    s.band_height = num(si.get("band_height"), s.band_height, "job colour band", 0.0, 2.0)?;
    s.dpi = num(si.get("dpi"), s.dpi as f64, "printer dpi", 150.0, 600.0)? as i64;
    s.roll = boolean(si.get("roll"), s.roll);
    s.border = boolean(si.get("border"), s.border);
    s.landscape = boolean(si.get("landscape"), s.landscape);
    let jc = match si.get("job_color") {
        None => s.job_color.clone(),
        Some(v) if !almostcam_engine::standards::truthy(Some(v)) => "off".into(),
        Some(Value::Bool(true)) => "true".into(),
        Some(v) => almostcam_engine::pipeline::py_str(v).to_lowercase(),
    };
    if !matches!(jc.as_str(), "off" | "band" | "background") {
        return Err("job colour is off, band or background".into());
    }
    s.job_color = jc;
    if s.roll {
        s.rows = 1;
        s.columns = 1;
    } else {
        let (pw, ph) = if s.landscape { (s.page_height, s.page_width) } else { (s.page_width, s.page_height) };
        let (lw, lh) = if s.landscape { (s.height, s.width) } else { (s.width, s.height) };
        let need_w = s.left + s.columns as f64 * lw + (s.columns - 1) as f64 * s.col_gap;
        let need_h = s.top + s.rows as f64 * lh + (s.rows - 1) as f64 * s.row_gap;
        if need_w > pw + 1e-6 || need_h > ph + 1e-6 {
            return Err(format!(
                "{} x {} labels of {} x {} in with those offsets need {} x {} in - the sheet is {} x {}",
                s.columns,
                s.rows,
                py_g(lw),
                py_g(lh),
                py_g_prec(need_w, 3),
                py_g_prec(need_h, 3),
                py_g(pw),
                py_g(ph)
            ));
        }
    }
    let list: Vec<Value> = match t.get("fields") {
        Some(Value::Array(a)) => a.clone(),
        Some(v) if almostcam_engine::standards::truthy(Some(v)) => vec![Value::Null],
        _ => Vec::new(),
    };
    let mut fields = Vec::new();
    for (i, f) in list.iter().enumerate() {
        let n = i + 1;
        let Some(f) = f.as_object() else { return Err(format!("field {n} is not a set of values")) };
        let kind = f.get("kind").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(|v| py_text(Some(v))).unwrap_or_else(|| "field".into());
        if !KINDS.contains(&kind.as_str()) {
            return Err(format!("field {n}: {} is not a kind ({})", py_repr(&json!(kind)), KINDS.join(", ")));
        }
        let line = kind == "line";
        let mut g = Field { kind: kind.clone(), ..Default::default() };
        g.x = num(f.get("x"), 0.0, &format!("field {n} x"), -0.01, s.width)?;
        g.y = num(f.get("y"), 0.0, &format!("field {n} y"), -0.01, s.height)?;
        g.w = num(f.get("w"), 1.0, &format!("field {n} width"), if line { -s.width } else { 0.01 }, s.width)?;
        g.h = num(f.get("h"), 0.2, &format!("field {n} height"), if line { -s.height } else { 0.01 }, s.height)?;
        if kind == "field" {
            let key = py_text(f.get("key"));
            if field_word(&key).is_none() {
                return Err(format!("field {n}: {} is not a label field", py_repr(&json!(key))));
            }
            g.key = Some(key);
        }
        if kind == "text" {
            g.text = Some(py_text(f.get("text")).chars().take(120).collect());
        }
        if matches!(kind.as_str(), "field" | "text") {
            g.size = num(f.get("size"), 9.0, &format!("field {n} text size"), 4.0, 160.0)?;
            g.bold = boolean(f.get("bold"), false);
            let al: String = py_text(f.get("align")).chars().take(1).collect::<String>().to_lowercase();
            g.align = if matches!(al.as_str(), "l" | "c" | "r") { al } else { "l".into() };
            g.show_label = boolean(f.get("show_label"), false);
            if g.show_label {
                let l = f.get("label").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(|v| py_text(Some(v))).unwrap_or_else(|| field_word(g.key.as_deref().unwrap_or("")).unwrap_or("").to_string());
                g.label = Some(l.chars().take(40).collect());
            }
        }
        if kind != "line" {
            g.border = Some(boolean(f.get("border"), kind == "box"));
        }
        if kind == "code39" {
            g.human = Some(boolean(f.get("human"), false));
        }
        fields.push(g);
    }
    let mut logo_png = None;
    if let Some(v) = t.get("logo_png").filter(|v| almostcam_engine::standards::truthy(Some(v))) {
        let raw = logo_bytes(&almostcam_engine::pipeline::py_str(v))?;
        crate::png::png_decode(&raw).map_err(|e| format!("the logo cannot be read - {e}"))?;
        if raw.len() > 600_000 {
            return Err("the logo is over 600 KB - use a smaller PNG".into());
        }
        logo_png = Some(raw);
    }
    Ok(Template { id, name: name.chars().take(80).collect(), series: s, fields, logo_png })
}

/// The logo's PNG bytes out of its base64 text (a `data:` URL's head dropped).
fn logo_bytes(s: &str) -> Result<Vec<u8>, String> {
    let s = if s.starts_with("data:") { s.split_once(',').map_or(s, |(_, b)| b) } else { s };
    crate::png::b64decode(s).ok_or_else(|| "the logo is not base64 PNG data".into())
}

fn f(kind: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut o = json!({"kind": kind, "x": x, "y": y, "w": w, "h": h});
    if let (Some(m), Some(e)) = (o.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            m.insert(k.clone(), v.clone());
        }
    }
    o
}

/// The templates that come with the program (as stored).
pub fn builtin() -> Vec<Value> {
    let d = Series::default();
    let base = json!({"width": d.width, "height": d.height, "rows": d.rows, "columns": d.columns, "left": d.left, "top": d.top,
        "col_gap": d.col_gap, "row_gap": d.row_gap, "page_width": d.page_width, "page_height": d.page_height, "roll": d.roll,
        "border": d.border, "landscape": d.landscape, "job_color": d.job_color, "band_height": d.band_height, "dpi": d.dpi});
    let with = |over: Value| {
        let mut b = base.clone();
        for (k, v) in over.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    let fld = |x, y, w, h, key: &str, size: f64, more: Value| {
        let mut e = json!({"key": key, "size": size});
        for (k, v) in more.as_object().unwrap() {
            e[k] = v.clone();
        }
        f("field", x, y, w, h, e)
    };
    let b = json!({"bold": true});
    let n = json!({});
    let lab = |l: &str| json!({"show_label": true, "label": l});
    vec![
        json!({"id": "builtin-shop-barcode", "name": "Shop label + Code 39 (5164 sheet)", "builtin": true, "series": base, "fields": [
            fld(0.12, 0.24, 0.9, 0.42, "num", 26.0, b.clone()),
            fld(1.05, 0.26, 1.2, 0.2, "dl", 10.0, json!({"bold": true, "show_label": true, "label": "DL #"})),
            fld(2.25, 0.24, 1.65, 0.22, "fitting", 9.0, json!({"bold": true, "border": true})),
            fld(0.12, 0.72, 1.9, 0.18, "proj", 9.5, lab("Proj")),
            fld(0.12, 0.92, 1.9, 0.18, "piece", 9.5, lab("PC #")),
            fld(0.12, 1.14, 1.9, 0.22, "gauge_line", 12.0, b.clone()),
            fld(0.12, 1.4, 1.9, 0.26, "seam_big", 15.0, b.clone()),
            fld(0.12, 1.7, 3.0, 0.14, "drives", 7.0, n.clone()),
            fld(2.2, 0.56, 1.7, 0.15, "drawing", 8.5, lab("Drawing")),
            fld(2.2, 0.72, 1.7, 0.15, "floor", 8.5, lab("Floor")),
            fld(2.2, 0.88, 1.7, 0.15, "sys", 8.5, lab("Sys")),
            fld(2.2, 1.04, 1.7, 0.15, "change_order", 8.5, lab("CO")),
            f("picture", 2.55, 1.22, 1.0, 0.62, n.clone()),
            fld(0.12, 1.9, 2.4, 0.18, "conn_size", 8.5, b.clone()),
            fld(0.12, 2.1, 2.4, 0.18, "blank_size", 9.5, lab("Blank")),
            fld(0.12, 2.3, 1.8, 0.18, "blank_n_of_m", 9.5, b.clone()),
            fld(0.12, 2.5, 2.4, 0.18, "special", 10.0, b.clone()),
            f("code39", 0.08, 2.72, 2.6, 0.42, n.clone()),
            fld(0.12, 3.15, 2.5, 0.12, "seq", 6.5, n.clone()),
            f("qr", 3.18, 2.55, 0.7, 0.7, n.clone())]}),
        json!({"id": "builtin-roll-4x6", "name": "Roll 4 x 6 - big number + barcode", "builtin": true,
            "series": with(json!({"width": 4.0, "height": 6.0, "rows": 1, "columns": 1, "roll": true})), "fields": [
            fld(0.2, 0.3, 2.2, 1.0, "num", 64.0, b.clone()),
            f("qr", 2.75, 0.3, 1.05, 1.05, n.clone()),
            fld(0.2, 1.45, 3.6, 0.3, "fitting", 18.0, b.clone()),
            fld(0.2, 1.8, 3.6, 0.26, "dims", 14.0, n.clone()),
            fld(0.2, 2.1, 3.6, 0.26, "gauge_line", 14.0, b.clone()),
            fld(0.2, 2.4, 3.6, 0.3, "seam_big", 18.0, b.clone()),
            fld(0.2, 2.75, 3.6, 0.2, "drives", 9.0, n.clone()),
            f("picture", 0.2, 3.0, 1.6, 1.1, n.clone()),
            fld(2.0, 3.0, 1.8, 0.2, "drawing", 10.0, lab("Dwg")),
            fld(2.0, 3.22, 1.8, 0.2, "floor", 10.0, lab("Floor")),
            fld(2.0, 3.44, 1.8, 0.2, "sys", 10.0, lab("Sys")),
            fld(2.0, 3.66, 1.8, 0.2, "change_order", 10.0, lab("CO")),
            fld(2.0, 3.9, 1.8, 0.2, "blank_n_of_m", 10.0, b.clone()),
            fld(0.2, 4.2, 3.6, 0.26, "special", 14.0, b.clone()),
            f("code39", 0.15, 4.55, 3.7, 0.8, n.clone()),
            fld(0.2, 5.4, 3.6, 0.18, "barcode_id", 9.0, json!({"align": "c"})),
            fld(0.2, 5.65, 3.6, 0.16, "seq", 8.0, n.clone()),
            fld(0.2, 5.65, 3.6, 0.16, "prog", 8.0, json!({"align": "r"}))]}),
        json!({"id": "builtin-5163-compact", "name": "5163 sheet 4 x 2 - compact", "builtin": true,
            "series": with(json!({"width": 4.0, "height": 2.0, "rows": 5, "columns": 2, "left": 0.15625, "top": 0.5, "col_gap": 0.1875, "row_gap": 0.0, "band_height": 0.14})), "fields": [
            fld(0.1, 0.2, 0.8, 0.36, "num", 22.0, b.clone()),
            fld(0.95, 0.2, 2.3, 0.18, "fitting", 9.0, b.clone()),
            fld(0.95, 0.4, 2.3, 0.16, "dims", 8.5, n.clone()),
            fld(0.1, 0.62, 2.0, 0.16, "gauge_line", 9.0, b.clone()),
            fld(2.1, 0.62, 1.2, 0.16, "seam_big", 9.0, b.clone()),
            fld(0.1, 0.8, 3.2, 0.14, "blank_n_of_m", 8.0, n.clone()),
            fld(0.1, 0.96, 3.2, 0.14, "drawing", 8.0, lab("Dwg")),
            fld(1.7, 0.96, 1.6, 0.14, "change_order", 8.0, lab("CO")),
            f("code39", 0.05, 1.18, 3.0, 0.5, n.clone()),
            fld(0.1, 1.72, 2.9, 0.14, "barcode_id", 7.0, json!({"align": "c"})),
            f("qr", 3.3, 1.15, 0.6, 0.6, n)]}),
    ]
}

// --- PDF ---------------------------------------------------------------------------

/// Shrink the text to the box (down to 60 %), then cut it with "...".
fn fit(s: &str, width: f64, size: f64, bold: bool) -> (String, f64) {
    if s.is_empty() {
        return (String::new(), size);
    }
    let mut sz = size;
    while sz > size * 0.6 && text_width(s, sz, bold) > width {
        sz -= 0.25;
    }
    if text_width(s, sz, bold) <= width {
        return (s.to_string(), sz);
    }
    let mut t: Vec<char> = s.chars().collect();
    while !t.is_empty() && text_width(&(t.iter().collect::<String>() + "..."), sz, bold) > width {
        t.pop();
    }
    (if t.is_empty() { String::new() } else { t.iter().collect::<String>() + "..." }, sz)
}

/// A text for a PDF string: the characters a Western page can hold ("?" for the rest),
/// `\`, `(` and `)` escaped.
fn esc(t: &str) -> String {
    let t: String = t.chars().map(|c| if (c as u32) < 0x80 || (0xa0..0x100).contains(&(c as u32)) { c } else { '?' }).collect();
    crate::pdf::esc(&t)
}

type Rgb = (f64, f64, f64);

fn rgb(c: Rgb, stroke: bool) -> String {
    format!("{:.3} {:.3} {:.3} {}", c.0, c.1, c.2, if stroke { "RG" } else { "rg" })
}

/// One label drawn in its own frame: points, y down from the label's top-left.
struct Label<'a> {
    ops: &'a mut Vec<String>,
    h: f64,
}

impl Label<'_> {
    fn y(&self, y: f64) -> f64 {
        self.h - y
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<Rgb>, lw: f64) {
        let mut ops = Vec::new();
        if let Some(c) = fill {
            ops.push(rgb(c, false));
        }
        if let Some(c) = stroke {
            ops.push(rgb(c, true));
            ops.push(format!("{lw:.2} w"));
        }
        ops.push(format!("{x:.2} {:.2} {w:.2} {h:.2} re", self.y(y) - h));
        ops.push(match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            _ => "S",
        }
        .into());
        self.ops.push(ops.join(" "));
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, lw: f64, c: Rgb) {
        let s = format!("{} {lw:.2} w {x1:.2} {:.2} m {x2:.2} {:.2} l S", rgb(c, true), self.y(y1), self.y(y2));
        self.ops.push(s);
    }
    fn poly(&mut self, pts: &[(f64, f64)], lw: f64, c: Rgb) {
        if pts.len() < 2 {
            return;
        }
        let mut s = vec![format!("{} {lw:.2} w 1 j", rgb(c, true)), format!("{:.2} {:.2} m", pts[0].0, self.y(pts[0].1))];
        s.extend(pts[1..].iter().map(|(x, y)| format!("{x:.2} {:.2} l", self.y(*y))));
        s.push("h S".into());
        self.ops.push(s.join(" "));
    }
    fn text(&mut self, x: f64, base: f64, s: &str, size: f64, bold: bool, c: Rgb) {
        let t = format!("BT {} /{} {size:.2} Tf {x:.2} {:.2} Td ({}) Tj ET", rgb(c, false), if bold { "F2" } else { "F1" }, self.y(base), esc(s));
        self.ops.push(t);
    }
    fn bars(&mut self, x: f64, y: f64, h: f64, bars: &[(f64, f64)]) {
        let _ = x;
        if bars.is_empty() {
            return;
        }
        let body: Vec<String> = bars.iter().map(|(bx, bw)| format!("{bx:.3} {:.3} {bw:.3} {h:.3} re", self.y(y) - h)).collect();
        self.ops.push(format!("0 0 0 rg {} f", body.join(" ")));
    }
    fn image(&mut self, no: usize, x: f64, y: f64, w: f64, h: f64) {
        let s = format!("q {w:.3} 0 0 {h:.3} {x:.3} {:.3} cm /Im{no} Do Q", self.y(y) - h);
        self.ops.push(s);
    }
    fn qr(&mut self, data: &str, x: f64, y: f64, size: f64) -> Result<(), String> {
        let m = crate::qr::matrix(data)?;
        let c = size / m.len() as f64;
        let mut ops = vec!["0 0 0 rg".to_string()];
        for (r, row) in m.iter().enumerate() {
            for (k, v) in row.iter().enumerate() {
                if *v {
                    ops.push(format!("{:.3} {:.3} {c:.3} {c:.3} re", x + k as f64 * c, self.y(y + (r as f64 + 1.0) * c)));
                }
            }
        }
        ops.push("f".into());
        self.ops.push(ops.join(" "));
        Ok(())
    }
}

/// The piece outline (the record's `shape`, unit box y up) fitted to a box, y down.
fn shape_pts(rec: &Record, x: f64, y: f64, w: f64, h: f64, pad: f64) -> Vec<Vec<(f64, f64)>> {
    let pt = |p: &Value| (p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0));
    let shp = rec.get("shape").and_then(Value::as_array).cloned().unwrap_or_default();
    let loops: Vec<Vec<(f64, f64)>> = if shp.is_empty() {
        Vec::new()
    } else if shp[0].get(0).is_some_and(Value::is_array) {
        shp.iter().map(|lp| lp.as_array().map(|a| a.iter().map(pt).collect()).unwrap_or_default()).collect()
    } else {
        vec![shp.iter().map(pt).collect()]
    };
    if loops.is_empty() {
        return Vec::new();
    }
    let all: Vec<&(f64, f64)> = loops.iter().flatten().collect();
    let (x0, x1) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.0), a.1.max(p.0)));
    let (y0, y1) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.1), a.1.max(p.1)));
    let bw = if x1 - x0 != 0.0 { x1 - x0 } else { 1e-9 };
    let bh = if y1 - y0 != 0.0 { y1 - y0 } else { 1e-9 };
    let s = ((w - 2.0 * pad) / bw).min((h - 2.0 * pad) / bh);
    let ox = x + (w - bw * s) / 2.0 - x0 * s;
    let oy = y + (h - bh * s) / 2.0 + y1 * s;
    loops.iter().map(|lp| lp.iter().map(|(px, py)| (ox + px * s, oy - py * s)).collect()).collect()
}

fn field_text(fl: &Field, rec: &Record) -> String {
    let s = if fl.kind == "field" { value_of(rec, fl.key.as_deref().unwrap_or("")) } else { fl.text.clone().unwrap_or_default() };
    match fl.label.as_deref().filter(|l| fl.show_label && !l.is_empty()) {
        Some(l) if !s.is_empty() => format!("{l}: {s}"),
        Some(l) => format!("{l}:"),
        None => s,
    }
}

/// The logo on a PDF: its image number and size in pixels.
type Logo = Option<(usize, usize, usize)>;

fn draw_field(lb: &mut Label, fl: &Field, rec: &Record, logo: Logo) -> Result<(), String> {
    let (x, y, w, h) = (fl.x * PT, fl.y * PT, fl.w * PT, fl.h * PT);
    let ink = (0.0, 0.0, 0.0);
    match fl.kind.as_str() {
        "field" | "text" => {
            let (s, size) = fit(&field_text(fl, rec), (w - 4.0).max(1.0), fl.size, fl.bold);
            let tw = text_width(&s, size, fl.bold);
            let tx = match fl.align.as_str() {
                "l" => x + 2.0,
                "r" => x + w - 2.0 - tw,
                _ => x + (w - tw) / 2.0,
            };
            if !s.is_empty() {
                lb.text(tx, y + h / 2.0 + size * 0.35, &s, size, fl.bold, ink);
            }
        }
        "qr" => {
            let side = w.min(h);
            let data = rec.get("qr").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(almostcam_engine::pipeline::py_str).unwrap_or_else(|| barcode_id(rec));
            lb.qr(&data, x + (w - side) / 2.0, y + (h - side) / 2.0, side)?;
        }
        "code39" => {
            let data = barcode_id(rec);
            let human = fl.human == Some(true);
            match code39::bars(&data, x, w, code39::RATIO, 10.0) {
                Ok(bars) => {
                    lb.bars(x, y, h - if human { 9.0 } else { 0.0 }, &bars);
                    if human {
                        let tw = text_width(&data, 7.0, false);
                        lb.text(x + (w - tw) / 2.0, y + h - 1.5, &data, 7.0, false, ink);
                    }
                }
                Err(e) => {
                    let t: String = format!("NO BARCODE: {e}").chars().take(60).collect();
                    lb.text(x + 2.0, y + h / 2.0, &t, 5.0, false, ink);
                }
            }
        }
        "picture" => {
            for lp in shape_pts(rec, x, y, w, h, 2.0) {
                lb.poly(&lp, 0.7, ink);
            }
        }
        "logo" => {
            if let Some((no, lw, lh)) = logo {
                let (lw, lh) = (lw as f64, lh as f64);
                let s = (w / lw).min(h / lh);
                lb.image(no, x + (w - lw * s) / 2.0, y + (h - lh * s) / 2.0, lw * s, lh * s);
            }
        }
        "line" => lb.line(x, y, x + w, y + h, 0.9, ink),
        _ => {}
    }
    if fl.border == Some(true) && fl.kind != "line" {
        lb.rect(x, y, w, h, None, Some(ink), 0.7);
    }
    Ok(())
}

/// Each label's spot on a sheet: (page width, page height, [(x, y from the page top)])
/// in points; one spot per page on a roll.
fn slots(s: &Series) -> (f64, f64, Vec<(f64, f64)>) {
    let (lw, lh) = if s.landscape { (s.height, s.width) } else { (s.width, s.height) };
    if s.roll {
        return (lw * PT, lh * PT, vec![(0.0, 0.0)]);
    }
    let (pw, ph) = if s.landscape { (s.page_height, s.page_width) } else { (s.page_width, s.page_height) };
    let mut pos = Vec::new();
    for r in 0..s.rows {
        for c in 0..s.columns {
            pos.push(((s.left + c as f64 * (lw + s.col_gap)) * PT, (s.top + r as f64 * (lh + s.row_gap)) * PT));
        }
    }
    (pw * PT, ph * PT, pos)
}

/// The labels laid out by the template, as the document's objects (contents
/// uncompressed). `job_color` "#rrggbb" when the job has one.
pub fn pdf_objects(recs: &[Record], tpl: &Template, job_color: Option<&str>) -> Result<Vec<Obj>, String> {
    let s = &tpl.series;
    let col = match job_color {
        Some(c) if !c.is_empty() => parse_color(&Value::String(c.into()))?,
        _ => None,
    };
    let img = match &tpl.logo_png {
        Some(png) => Some(crate::png::png_decode(png)?),
        None => None,
    };
    let logo: Logo = img.as_ref().map(|(lw, lh, _)| (1, *lw, *lh));
    let (pw, ph, spots) = slots(s);
    let (w, h) = (s.width * PT, s.height * PT);
    let mut pages: Vec<Vec<String>> = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        let k = i % spots.len();
        if k == 0 {
            pages.push(Vec::new());
        }
        let ops = pages.last_mut().unwrap();
        let (sx, sy) = spots[k];
        if s.landscape {
            ops.push(format!("q 0 -1 1 0 {sx:.3} {:.3} cm", ph - sy));
        } else {
            ops.push(format!("q 1 0 0 1 {sx:.3} {:.3} cm", ph - sy - h));
        }
        let mut lb = Label { ops, h };
        if let Some(c) = col {
            if s.job_color == "background" {
                let t = (c.0 + (1.0 - c.0) * 0.78, c.1 + (1.0 - c.1) * 0.78, c.2 + (1.0 - c.2) * 0.78);
                lb.rect(0.0, 0.0, w, h, Some(t), None, 0.6);
            }
            if s.job_color == "band" && s.band_height > 0.0 {
                lb.rect(0.0, 0.0, w, s.band_height * PT, Some(c), None, 0.6);
            }
        }
        for fl in &tpl.fields {
            draw_field(&mut lb, fl, r, logo)?;
        }
        if s.border {
            lb.rect(1.0, 1.0, w - 2.0, h - 2.0, None, Some((0.6, 0.6, 0.6)), 0.8);
        }
        lb.ops.push("Q".into());
    }
    if recs.is_empty() {
        pages.push(Vec::new());
    }
    let mut objs = vec![
        Obj { dict: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(), stream: None },
        Obj { dict: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(), stream: None },
    ];
    let mut xo = String::new();
    if let Some((iw, ih, rgb)) = &img {
        objs.push(Obj {
            dict: format!("/Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8"),
            stream: Some(rgb.iter().map(|&b| b as char).collect()),
        });
        xo = format!(" /XObject << /Im1 {} 0 R >>", objs.len());
    }
    let mut cids = Vec::new();
    for pg in &pages {
        objs.push(Obj { dict: String::new(), stream: Some(pg.join("\n")) });
        cids.push(objs.len());
    }
    let pages_id = objs.len() + pages.len() + 1;
    let mut kids = Vec::new();
    for cid in cids {
        objs.push(Obj { dict: format!("<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /Font << /F1 1 0 R /F2 2 0 R >>{xo} >> /Contents {cid} 0 R >>"), stream: None });
        kids.push(format!("{} 0 R", objs.len()));
    }
    objs.push(Obj { dict: format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len()), stream: None });
    objs.push(Obj { dict: format!("<< /Type /Catalog /Pages {pages_id} 0 R >>"), stream: None });
    Ok(objs)
}

/// The labels laid out by the template, as PDF bytes.
pub fn write_pdf(recs: &[Record], tpl: &Template, job_color: Option<&str>) -> Result<Vec<u8>, String> {
    Ok(crate::pdf::assemble(&pdf_objects(recs, tpl, job_color)?))
}

// --- the label printer's language -----------------------------------------------

/// A line segment in printer dots.
type Seg = ((f64, f64), (f64, f64));

/// A 1-bit image (rows padded to bytes) of line segments, two dots thick.
fn raster_lines(segs: &[Seg], wd: i64, hd: i64) -> Vec<u8> {
    let row = ((wd + 7) / 8).max(0) as usize;
    let mut bits = vec![0u8; row * hd.max(0) as usize];
    let mut dot = |x: i64, y: i64| {
        for dx in 0..2 {
            for dy in 0..2 {
                let (xx, yy) = (x + dx, y + dy);
                if (0..wd).contains(&xx) && (0..hd).contains(&yy) {
                    bits[yy as usize * row + xx as usize / 8] |= 0x80 >> (xx % 8);
                }
            }
        }
    };
    for &((x0, y0), (x1, y1)) in segs {
        let n = ((x1 - x0).abs().max((y1 - y0).abs())) as i64 + 1;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            dot(round_even(x0 + (x1 - x0) * t), round_even(y0 + (y1 - y0) * t));
        }
    }
    bits
}

/// The logo scaled into a `wd` x `hd` dot box as a 1-bit raster (dark where its
/// luminance is under half): (bits, bytes per row, width, height in dots).
fn logo_bits(png: &[u8], wd: i64, hd: i64) -> Result<(Vec<u8>, i64, i64, i64), String> {
    let (lw, lh, rgb) = crate::png::png_decode(png)?;
    let s = (wd as f64 / lw as f64).min(hd as f64 / lh as f64);
    let tw = ((lw as f64 * s) as i64).max(1);
    let th = ((lh as f64 * s) as i64).max(1);
    let row = (tw + 7).div_euclid(8);
    let mut bits = vec![0u8; (row * th).max(0) as usize];
    for yy in 0..th {
        let sy = ((yy as f64 / s) as usize).min(lh - 1);
        for xx in 0..tw {
            let sx = ((xx as f64 / s) as usize).min(lw - 1);
            let o = (sy * lw + sx) * 3;
            let lum = 0.299 * rgb[o] as f64 + 0.587 * rgb[o + 1] as f64 + 0.114 * rgb[o + 2] as f64;
            if lum < 128.0 {
                bits[(yy * row + xx / 8) as usize] |= 0x80 >> (xx % 8);
            }
        }
    }
    Ok((bits, row, tw, th))
}

/// One label in the label printer's language.
pub fn zpl_label(rec: &Record, tpl: &Template) -> String {
    let s = &tpl.series;
    let d = s.dpi as f64;
    let (w, h) = (round_even(s.width * d), round_even(s.height * d));
    let mut z: Vec<String> = vec!["^XA".into(), "^CI28".into()];
    if s.landscape {
        z.extend([format!("^PW{h}"), format!("^LL{w}"), "^FWR".into()]);
    } else {
        z.extend([format!("^PW{w}"), format!("^LL{h}")]);
    }
    let at = |x: f64, y: f64, fh: f64| {
        if !s.landscape { (round_even(x * d), round_even(y * d)) } else { (round_even((s.height - y - fh) * d), round_even(x * d)) }
    };
    if s.border {
        z.push(format!("^FO4,4^GB{},{},2^FS", if s.landscape { h } else { w } - 8, if s.landscape { w } else { h } - 8));
    }
    let rot = if s.landscape { "R" } else { "N" };
    for fl in &tpl.fields {
        let (x, y) = at(fl.x, fl.y, fl.h);
        let (wd, hd) = (round_even(fl.w * d), round_even(fl.h * d));
        match fl.kind.as_str() {
            "field" | "text" => {
                let t = field_text(fl, rec);
                if t.is_empty() {
                    continue;
                }
                let hgt = 10.max(round_even(fl.size / 72.0 * d));
                let just = match fl.align.as_str() {
                    "c" => "C",
                    "r" => "R",
                    _ => "L",
                };
                let yy = if !s.landscape { round_even((fl.y + fl.h / 2.0) * d - hgt as f64 / 2.0) } else { y };
                z.push(format!("^FO{x},{yy}^A0{rot},{hgt},{hgt}^FB{wd},1,0,{just}{}^FS", zpl_field(&t)));
            }
            "qr" => {
                let mag = ((wd.min(hd) as f64 / 33.0) as i64).clamp(1, 10);
                let data = rec.get("qr").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(almostcam_engine::pipeline::py_str).unwrap_or_else(|| barcode_id(rec));
                z.push(format!("^FO{x},{y}^BQ{rot},2,{mag}{}^FS", zpl_field(&format!("LA,{data}"))));
            }
            "code39" => {
                let data = barcode_id(rec);
                let Ok(units) = code39::clean(&data).and_then(|_| code39::total_units(&data, code39::RATIO)) else { continue };
                let mw = ((wd as f64 / (units + 20.0)) as i64).clamp(1, 10);
                z.push(format!("^BY{mw},3,{hd}^FO{x},{y}^B3{rot},N,{hd},{},N^FD{data}^FS", if fl.human == Some(true) { "Y" } else { "N" }));
            }
            "picture" => {
                let loops = shape_pts(rec, 0.0, 0.0, fl.w * 72.0, fl.h * 72.0, 2.0);
                if loops.is_empty() {
                    continue;
                }
                let sc = d / 72.0;
                let mut segs = Vec::new();
                for lp in &loops {
                    for i in 0..lp.len() {
                        let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                        segs.push(((a.0 * sc, a.1 * sc), (b.0 * sc, b.1 * sc)));
                    }
                }
                let (ww, hh) = if s.landscape {
                    segs = segs.iter().map(|(p, q)| ((hd as f64 - p.1, p.0), (hd as f64 - q.1, q.0))).collect();
                    (hd, wd)
                } else {
                    (wd, hd)
                };
                let bits = raster_lines(&segs, ww, hh);
                let hex: String = bits.iter().map(|b| format!("{b:02X}")).collect();
                z.push(format!("^FO{x},{y}^GFA,{},{},{},{hex}^FS", bits.len(), bits.len(), (ww + 7) / 8));
            }
            "logo" if tpl.logo_png.is_some() => {
                // a turned logo needs its own raster - skipped (border and all) on a
                // landscape label
                if s.landscape {
                    continue;
                }
                if let Some(png) = &tpl.logo_png
                    && let Ok((bits, row, tw, th)) = logo_bits(png, wd, hd)
                {
                    let hex: String = bits.iter().map(|b| format!("{b:02X}")).collect();
                    z.push(format!("^FO{},{}^GFA,{},{},{row},{hex}^FS", x + (wd - tw).div_euclid(2), y + (hd - th).div_euclid(2), bits.len(), bits.len()));
                }
            }
            "box" => {
                let (bw, bh) = if s.landscape { (hd, wd) } else { (wd, hd) };
                z.push(format!("^FO{x},{y}^GB{bw},{bh},2^FS"));
            }
            "line" => {
                let (x1, y1) = at(fl.x + fl.w, fl.y + fl.h, 0.0);
                if x1 == x || y1 == y {
                    z.push(format!("^FO{},{}^GB{},{},3^FS", x.min(x1), y.min(y1), 3.max((x1 - x).abs()), 3.max((y1 - y).abs())));
                } else {
                    z.push(format!("^FO{},{}^GD{},{},3,B,{}^FS", x.min(x1), y.min(y1), (x1 - x).abs(), (y1 - y).abs(), if (x1 > x) == (y1 < y) { "R" } else { "L" }));
                }
            }
            _ => {}
        }
        if fl.border == Some(true) && fl.kind != "box" && fl.kind != "line" {
            let (bw, bh) = if s.landscape { (hd, wd) } else { (wd, hd) };
            z.push(format!("^FO{x},{y}^GB{bw},{bh},2^FS"));
        }
    }
    z.push("^XZ".into());
    z.join("\n")
}

/// The labels in the label printer's language, one block per piece.
pub fn write_zpl(recs: &[Record], tpl: &Template) -> String {
    let body: Vec<String> = recs.iter().map(|r| zpl_label(r, tpl)).collect();
    body.join("\n") + if recs.is_empty() { "" } else { "\n" }
}

/// A label record with every field's sample value (the designer's preview).
pub fn sample_record() -> Record {
    let mut r = Record::new();
    for (k, _, v) in FIELD_KEYS {
        if *k != "barcode_id" {
            r.insert((*k).into(), json!(v));
        }
    }
    for (k, v) in [("A16", json!("20-00")), ("B16", json!("12-00")), ("L16", json!("59-00")), ("blank_line", json!("60-00 x 33-09   Blank: 1 of 4")), ("blank_n", json!(1)), ("blank_m", json!(4)), ("qr", json!("{\"job\": \"1001\", \"pc\": \"A-01-1\"}")), ("shape", json!([[0, 0], [1, 0], [1, 0.55], [0.6, 0.55], [0.6, 1], [0, 1]]))] {
        r.insert(k.into(), v);
    }
    r
}

/// The label stock the designer offers as a starting point (sizes only; the page uses a
/// key only to pick one).
pub fn series_presets() -> Value {
    json!({
        "sheet5164": {"name": "5164 sheet - 4 x 3-1/3, 6 per sheet", "width": 4.0, "height": 10.0 / 3.0, "rows": 3, "columns": 2, "left": 0.25, "top": 0.5, "col_gap": 0.0, "row_gap": 0.0},
        "sheet5163": {"name": "5163 sheet - 4 x 2, 10 per sheet", "width": 4.0, "height": 2.0, "rows": 5, "columns": 2, "left": 0.15625, "top": 0.5, "col_gap": 0.1875, "row_gap": 0.0},
        "sheet5168": {"name": "5168 sheet - 3-1/2 x 5, 4 per sheet", "width": 3.5, "height": 5.0, "rows": 2, "columns": 2, "left": 0.5, "top": 0.5, "col_gap": 0.5, "row_gap": 0.0},
        "roll4x6": {"name": "Roll 4 x 6 (thermal)", "width": 4.0, "height": 6.0, "rows": 1, "columns": 1, "roll": true},
        "roll4x3": {"name": "Roll 4 x 3 (thermal)", "width": 4.0, "height": 3.0, "rows": 1, "columns": 1, "roll": true},
        "roll4x2": {"name": "Roll 4 x 2 (thermal)", "width": 4.0, "height": 2.0, "rows": 1, "columns": 1, "roll": true},
    })
}

/// A new template's label series.
pub fn series_default() -> Value {
    json!({
        "width": 4.0, "height": 10.0 / 3.0, "rows": 3, "columns": 2,
        "left": 0.25, "top": 0.5, "col_gap": 0.0, "row_gap": 0.0,
        "page_width": 8.5, "page_height": 11.0, "roll": false, "border": true,
        "landscape": false, "job_color": "band", "band_height": 0.18,
        "dpi": 203,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_number_words() {
        assert_eq!(py_g(4.0), "4");
        assert_eq!(py_g(0.5), "0.5");
        assert_eq!(py_g(-0.01), "-0.01");
        assert_eq!(py_g_prec(9.333333, 3), "9.33");
        assert_eq!(py_g(1e-5), "1e-05");
        assert_eq!(clean_id("  Roll 4 x 6!! "), "roll-4-x-6");
        assert_eq!(py_repr(&json!("a'b")), "\"a'b\"");
    }

    #[test]
    fn a_logo_over_600_kb_is_refused() {
        let big = crate::png::png_encode_rgb(400, 600, &vec![200u8; 400 * 600 * 3]);
        let t = json!({"name": "Big logo", "logo_png": crate::png::b64encode(&big)});
        assert_eq!(validate(&t).unwrap_err(), "the logo is over 600 KB - use a smaller PNG");
        let small = crate::png::png_encode_rgb(4, 2, &[9u8; 24]);
        let t = json!({"name": "Small logo", "logo_png": crate::png::b64encode(&small)});
        assert_eq!(validate(&t).unwrap().logo_png, Some(small));
    }
}
