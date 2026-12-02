//! Bringing a job in (`POST /api/jobs/import`) and checking the takeoff's version of an
//! item against the engine's (`POST /api/jobs/compare`): a saved job, a bare engine job,
//! or the drawing-set reader's job file (its duct runs cut into full joints), every item
//! read by the front door and its pieces built - nothing is cut, nested or saved here.

use crate::stores::{self, StoreError};
use almostcam_engine::job::{Item, JobError};
use almostcam_engine::pipeline::{blanks_for_item, max_joint_length, py_str};
use almostcam_engine::run::item_error;
use almostcam_engine::standards::Standards;
use serde_json::{Map, Value, json};

/// The note every import of the drawing-set reader's job file carries.
pub const TAKEOFF_VERIFY_NOTE: &str = "VERIFY: the takeoff engine's job file is read as straight duct only - a rectangular run (WxD) becomes straight_rect, a round run becomes straight_round; the run length is the polyline length (feet x 12) cut into full joints of the longest joint the table cuts for those connectors, plus one remainder joint. Gauge, connectors and seam are not in that file: rectangular duct is given Slip & Drive ends, a Pittsburgh seam and two-L pieces (the takeoff's own defaults), round duct the engine's own raw ends - check each before it is cut.";

/// At most this many pairs in one compare call.
pub const MAX_COMPARE_PAIRS: usize = 200;
const SAME_TOL: f64 = 5e-4;

fn err(m: impl Into<String>) -> StoreError {
    StoreError { message: m.into(), kind: "job", status: 400, backup: None }
}

fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => py_str(v),
    }
}

/// A number as `_num` reads it: an int or a finite float, never true / false or text.
fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|f| f.is_finite())
}

/// JSON text read the way the program reads a job file: a byte-order mark allowed, and a
/// bare NaN / Infinity / -Infinity kept as the text "NaN" ... so the front door names
/// the item and the field (serde has no such numbers).
pub fn loads(text: &str) -> Result<Value, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str(text) {
        Ok(v) => Ok(v),
        Err(e) => {
            let quoted = quote_constants(text);
            if quoted != text { serde_json::from_str(&quoted).map_err(|_| e.to_string()) } else { Err(e.to_string()) }
        }
    }
}

/// NaN, Infinity and -Infinity outside strings written as strings.
fn quote_constants(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 16);
    let mut in_str = false;
    let mut esc = false;
    let mut rest = t;
    while let Some(c) = rest.chars().next() {
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            rest = &rest[c.len_utf8()..];
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            rest = &rest[1..];
            continue;
        }
        let word = ["-Infinity", "Infinity", "NaN"].into_iter().find(|w| rest.starts_with(w));
        if let Some(w) = word {
            out.push('"');
            out.push_str(w);
            out.push('"');
            rest = &rest[w.len()..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The Python's name for a value's type (`type(v).__name__`).
fn py_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `POST /api/jobs/import`: a document, a bare engine job, the drawing-set reader's job
/// file, or {text: <a file's contents>}. Every item is read by the front door and its
/// pieces built; one that cannot be is listed in `item_errors` (a question carries its
/// `ask` and is counted in `items_asked`) and stays in the document.
pub fn import_doc(payload: &Value, std: &Standards) -> Result<Value, StoreError> {
    let mut doc = payload.clone();
    if let Some(p) = payload.as_object()
        && let Some(Value::String(t)) = p.get("text")
        && !["items", "engine", "ui", "format", "duct_runs"].iter().any(|k| p.contains_key(*k))
    {
        doc = loads(t).map_err(|e| err(format!("that file is not valid JSON - {e}")))?;
    }
    let kind = stores::detect_kind(&doc);
    let mut report = Map::new();
    let out = migrate_with(&doc, std, &mut report)?;
    let items: Vec<Value> = out.get("engine").and_then(Value::as_object).and_then(|e| e.get("items")).and_then(Value::as_array).cloned().unwrap_or_default();
    let (mut ok, mut asked) = (0, 0);
    let mut errs: Vec<Value> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let empty = Map::new();
        let item = it.as_object().unwrap_or(&empty);
        let res: Result<(), JobError> = if it.is_object() {
            almostcam_engine::job::validate_item(item, std).and_then(|_| blanks_for_item(item, std).map(|_| ()))
        } else {
            Err(JobError::new(format!("a job item must be a set of named fields, not {}", py_type(it))))
        };
        match res {
            Ok(()) => ok += 1,
            Err(e) => {
                if matches!(e.kind, almostcam_engine::job::ErrorKind::Question { .. }) {
                    asked += 1;
                }
                errs.push(crate::job_out::item_error_value(&item_error(i, item, &e)));
            }
        }
    }
    let source = match kind {
        "saved" => stores::job_words().format.clone(),
        "engine" => "engine-job".into(),
        "takeoff" => "takeoff-engine".into(),
        k => k.into(),
    };
    let mut res = Map::new();
    res.insert("doc".into(), Value::Object(out));
    res.insert("source".into(), json!(source));
    res.insert("items_ok".into(), json!(ok));
    res.insert("items_total".into(), json!(items.len()));
    res.insert("items_asked".into(), json!(asked));
    res.insert("item_errors".into(), Value::Array(errs));
    for k in ["review", "rejected", "not_cut", "not_cut_text", "notes", "note"] {
        if let Some(v) = report.get(k) {
            res.insert(k.into(), v.clone());
        }
    }
    Ok(Value::Object(res))
}

/// `stores::migrate`, the drawing-set reader's job file converted on the standards given
/// (what the conversion found goes into `report`).
pub fn migrate_with(doc: &Value, std: &Standards, report: &mut Map<String, Value>) -> Result<Map<String, Value>, StoreError> {
    if stores::detect_kind(doc) == "takeoff" {
        let (out, rep) = convert_takeoff(doc.as_object().unwrap(), std)?;
        report.extend(rep);
        return Ok(out);
    }
    stores::migrate(doc)
}

// ---------------------------------------------------------------------------------------
// compare
// ---------------------------------------------------------------------------------------

type Cut = Vec<(String, f64, f64, Vec<(f64, f64)>)>;

/// An item's pieces (name, W, H, outline points to 4 places in its box), or the refusal.
fn cut_of(item: &Map<String, Value>, std: &Standards) -> Result<Cut, String> {
    let mut probe = item.clone();
    probe.insert("name".into(), json!("X"));
    probe.insert("qty".into(), json!(1));
    let out = blanks_for_item(&probe, std).map_err(|e| e.message)?;
    let r4 = |x: f64| almostcam_engine::nest::py_round(x, 4);
    Ok(out
        .blanks
        .iter()
        .map(|b| {
            let [x0, y0, x1, y1] = b.outline.bbox();
            let pts = almostcam_engine::geometry::polyline_points(&b.outline.entities, 64).iter().map(|q| (r4(q.x - x0), r4(q.y - y0))).collect();
            (b.name.clone(), x1 - x0, y1 - y0, pts)
        })
        .collect())
}

/// Inches to the sixteenth as the shop writes them: "20-1/2".
fn fin16(v: f64) -> String {
    let n = (v * 16.0).round_ties_even() as i64;
    let (w, mut r) = (n.div_euclid(16), n.rem_euclid(16));
    if r == 0 {
        return w.to_string();
    }
    let mut d = 16;
    while r % 2 == 0 {
        r /= 2;
        d /= 2;
    }
    format!("{}{r}/{d}", if w != 0 { format!("{w}-") } else { String::new() })
}

/// {same: true} or {same: false, why}: the engine item `a` against the item `b` the
/// takeoff would post for it - the same pieces, sizes and outlines within 0.0005".
pub fn compare_cut(a: &Map<String, Value>, b: &Map<String, Value>, std: &Standards) -> Map<String, Value> {
    let mut o = Map::new();
    let no = |why: String| {
        let mut o = Map::new();
        o.insert("same".into(), json!(false));
        o.insert("why".into(), json!(why));
        o
    };
    let (ra, rb) = match (cut_of(a, std), cut_of(b, std)) {
        (Err(_), Err(_)) => {
            o.insert("same".into(), json!(true));
            o.insert("both_refused".into(), json!(true));
            return o;
        }
        (Err(e), Ok(_)) => return no(format!("the original is refused by the engine ({e}) but the takeoff's version cuts")),
        (Ok(_), Err(e)) => return no(format!("the takeoff's version is refused by the engine ({e}) but the original cuts")),
        (Ok(a), Ok(b)) => (a, b),
    };
    if ra.len() != rb.len() {
        return no(format!("the original cuts {} piece(s), the takeoff's version {}", ra.len(), rb.len()));
    }
    let tail = |n: &str| n.split_once(' ').map_or(n, |x| x.1).to_string();
    for ((na, wa, ha, pa), (nb, wb, hb, pb)) in ra.iter().zip(&rb) {
        let piece = tail(na);
        if tail(na) != tail(nb) {
            return no(format!("the pieces differ ({na} against {nb})"));
        }
        if (wa - wb).abs() > SAME_TOL || (ha - hb).abs() > SAME_TOL {
            return no(format!("{piece} is {} x {} in the original and {} x {} in the takeoff's version", fin16(*wa), fin16(*ha), fin16(*wb), fin16(*hb)));
        }
        if pa.len() != pb.len() || pa.iter().zip(pb).any(|(p, q)| (p.0 - q.0).abs() > SAME_TOL || (p.1 - q.1).abs() > SAME_TOL) {
            return no(format!("{piece} has the same size but a different outline"));
        }
    }
    o.insert("same".into(), json!(true));
    o
}

/// `POST /api/jobs/compare` {pairs: [{name, a, b}]}: {results: [{same, why?, name}]}.
pub fn compare_items(pairs: Option<&Value>, std: &Standards) -> Result<Value, StoreError> {
    let Some(pairs) = pairs.and_then(Value::as_array) else {
        return Err(err("compare needs a list of {\"name\", \"a\", \"b\"} pairs"));
    };
    if pairs.len() > MAX_COMPARE_PAIRS {
        return Err(err(format!("compare takes at most {MAX_COMPARE_PAIRS} pairs at a time - send the rest in another call")));
    }
    let mut out = Vec::new();
    for (k, p) in pairs.iter().enumerate() {
        let (Some(a), Some(b)) = (p.get("a").and_then(Value::as_object), p.get("b").and_then(Value::as_object)) else {
            return Err(err(format!("pair {} must be {{\"name\", \"a\": item, \"b\": item}}", k + 1)));
        };
        if !p.is_object() {
            return Err(err(format!("pair {} must be {{\"name\", \"a\": item, \"b\": item}}", k + 1)));
        }
        let mut r = compare_cut(a, b, std);
        r.insert("name".into(), json!(text(p.get("name"))));
        out.push(Value::Object(r));
    }
    Ok(json!({"results": out}))
}

// ---------------------------------------------------------------------------------------
// the drawing-set reader's job file
// ---------------------------------------------------------------------------------------

const ROUND_WORDS: [&str; 4] = ["round", "circular", "rnd", "dia"];
const DIA_MARKS: [char; 6] = ['\u{d8}', '\u{2300}', '\u{f8}', '\u{3a6}', '\u{3d5}', '\u{2205}'];

/// A number as `(\d+(?:\.\d+)?)` reads it at the start of `t`: (its text, the rest).
fn lead_num(t: &str) -> Option<(&str, &str)> {
    let int = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if int == 0 {
        return None;
    }
    let mut end = int;
    let rest = &t[int..];
    if let Some(r) = rest.strip_prefix('.') {
        let frac = r.len() - r.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if frac > 0 {
            end += 1 + frac;
        }
    }
    Some((&t[..end], &t[end..]))
}

/// A number with an optional inch mark, the whole of `t`.
fn whole_num(t: &str) -> Option<f64> {
    let (n, rest) = lead_num(t)?;
    if rest.is_empty() || rest == "\"" { n.parse().ok() } else { None }
}

/// ("rect", W, D) | ("round", dia) | an error sentence, from a duct run's size and shape.
pub fn parse_run_size(size: Option<&Value>, shape: Option<&Value>) -> Result<(String, f64, Option<f64>), String> {
    let s = text(size).trim().to_string();
    let shape_text = text(shape);
    let sh = shape_text.trim().to_lowercase();
    let t: String = s.replace(['\u{2033}', '\u{201d}'], "\"").replace(['\u{d7}', 'X'], "x").replace(' ', "");
    // W x D
    if let Some((a, rest)) = lead_num(&t) {
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        if let Some(rest) = rest.strip_prefix('x')
            && let Some(b) = whole_num(rest)
        {
            if ROUND_WORDS.contains(&sh.as_str()) {
                return Err(format!("size '{s}' is WxD but the run says shape '{shape_text}'"));
            }
            if !["", "rect", "rectangular", "square"].contains(&sh.as_str()) {
                return Err(format!("shape '{shape_text}' is not read (only rect and round runs are)"));
            }
            return Ok(("rect".into(), a.parse().unwrap_or(0.0), Some(b)));
        }
    }
    // a diameter: 12Ø / Ø12 (an inch mark allowed after the number)
    let dia = {
        let first = t.chars().next();
        if first.is_some_and(|c| DIA_MARKS.contains(&c)) {
            whole_num(&t[first.unwrap().len_utf8()..])
        } else if let Some((n, rest)) = lead_num(&t) {
            let rest = rest.strip_prefix('"').unwrap_or(rest);
            let mut cs = rest.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) if DIA_MARKS.contains(&c) => n.parse().ok(),
                _ => None,
            }
        } else {
            None
        }
    };
    if let Some(d) = dia {
        if ["rect", "rectangular", "square"].contains(&sh.as_str()) {
            return Err(format!("size '{s}' is a diameter but the run says shape '{shape_text}'"));
        }
        if !sh.is_empty() && !ROUND_WORDS.contains(&sh.as_str()) {
            return Err(format!("shape '{shape_text}' is not read (only rect and round runs are)"));
        }
        return Ok(("round".into(), d, None));
    }
    if let Some(d) = whole_num(&t)
        && ROUND_WORDS.contains(&sh.as_str())
    {
        return Ok(("round".into(), d, None));
    }
    if s.is_empty() {
        return Err("no size is given".into());
    }
    Err(format!("size '{s}' is not a rectangular WxD size or a round diameter"))
}

/// A run's length in inches (`length_in` / `length_ft` win, else the polyline: `_ft` in
/// feet, `_in` in inches), or why there is none.
pub fn polyline_inches(run: &Map<String, Value>) -> Result<f64, String> {
    for (key, mult) in [("length_in", 1.0), ("length_ft", 12.0)] {
        if run.contains_key(key) {
            let v = num(run.get(key));
            return match v {
                Some(v) if v > 0.0 => Ok(v * mult),
                _ => Err(format!("{key} {} is not a length", crate::standards_save::py_repr(&run[key]))),
            };
        }
    }
    for (key, mult) in [("polyline_ft", 12.0), ("polyline_in", 1.0)] {
        let Some(pts) = run.get(key).filter(|v| !v.is_null()) else { continue };
        let Some(pts) = pts.as_array().filter(|p| p.len() >= 2) else {
            return Err(format!("{key} has fewer than 2 points - no run length"));
        };
        let mut total = 0.0;
        let mut prev: Option<(f64, f64)> = None;
        for p in pts {
            let q = p.as_array().filter(|a| a.len() >= 2).and_then(|a| Some((num(a.first())?, num(a.get(1))?)));
            let Some(q) = q else { return Err(format!("{key} has a point that is not [x, y]")) };
            if let Some(pr) = prev {
                total += almostcam_engine::geometry::py_hypot(q.0 - pr.0, q.1 - pr.1);
            }
            prev = Some(q);
        }
        if total <= 0.0 {
            return Err(format!("{key} has no length (all its points are the same)"));
        }
        return Ok(total * mult);
    }
    Err("no polyline_ft (or length) is given - no run length".into())
}

/// A job number made of the reader's job name: letters, digits, - and _ (64 at most).
fn safe_job_number(name: &str) -> String {
    let mut n = String::new();
    let mut bad = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            if bad {
                n.push('-');
                bad = false;
            }
            n.push(c);
        } else {
            bad = true;
        }
    }
    if bad {
        n.push('-');
    }
    let mut squeezed = String::new();
    for c in n.chars() {
        if c == '-' && squeezed.ends_with('-') {
            continue;
        }
        squeezed.push(c);
    }
    let trimmed = squeezed.trim_matches(|c| c == '-' || c == '_');
    let base = if trimmed.is_empty() { "TAKEOFF" } else { trimmed };
    let cut: String = base.chars().take(64).collect();
    let cut = cut.trim_matches(|c| c == '-' || c == '_');
    if cut.is_empty() { "TAKEOFF".into() } else { cut.into() }
}

/// A converted drawing-set reader's job: the saved job and what the conversion found.
pub type Converted = (Map<String, Value>, Map<String, Value>);

/// The drawing-set reader's job file -> (a saved job with its engine job, what was found:
/// review, rejected, not_cut, not_cut_text, notes, note). Each duct run becomes straight
/// duct cut into full joints plus one remainder joint.
pub fn convert_takeoff(doc: &Map<String, Value>, std: &Standards) -> Result<Converted, StoreError> {
    let empty = Map::new();
    let jobmeta = doc.get("job").and_then(Value::as_object).unwrap_or(&empty);
    let runs: Vec<Value> = match doc.get("duct_runs") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(v) => return Err(err(format!("the takeoff file's duct_runs must be a list, not {}", stores::kind_word(v)))),
    };
    let jobname = text(jobmeta.get("name")).trim().to_string();
    let jobnum = safe_job_number(&jobname);
    let mut items: Vec<Value> = Vec::new();
    let (mut review, mut rejected, mut notes): (Vec<Value>, Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new(), Vec::new());
    let mut used: Vec<(String, usize)> = Vec::new();
    let mut joints: Vec<(String, f64)> = Vec::new();
    let mut imported = 0;
    let mut unique = |base: &str| -> String {
        let n = match used.iter_mut().find(|u| u.0 == base) {
            Some(u) => {
                u.1 += 1;
                u.1
            }
            None => {
                used.push((base.into(), 1));
                1
            }
        };
        if n == 1 { base.into() } else { format!("{base} ({n})") }
    };
    for (i, run) in runs.iter().enumerate() {
        let Some(run) = run.as_object() else {
            rejected.push(json!({"id": format!("run {}", i + 1), "reason": format!("duct run {} is not a set of values (it is {}) - not imported", i + 1, stores::kind_word(run))}));
            continue;
        };
        let rid = Some(text(run.get("id")).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("run-{}", i + 1));
        let conf = text(run.get("confidence")).trim().to_lowercase();
        let sheet = text(run.get("source_sheet")).trim().to_string();
        let lane = text(run.get("lane")).trim().to_string();
        let lane_part = if lane.is_empty() { String::new() } else { format!(", lane {lane}") };
        let place = if !sheet.is_empty() {
            format!(" (sheet {sheet}{lane_part})")
        } else if !lane.is_empty() {
            format!(" (lane {lane})")
        } else {
            String::new()
        };
        if conf == "rejected" {
            rejected.push(json!({"id": rid, "reason": format!("the takeoff engine marked this run rejected{place} - not imported")}));
            continue;
        }
        let (kind, a, b) = match parse_run_size(run.get("size"), run.get("shape")) {
            Ok(x) => x,
            Err(m) => {
                rejected.push(json!({"id": rid, "reason": format!("{m}{place} - not imported")}));
                continue;
            }
        };
        let total = match polyline_inches(run) {
            Ok(t) => t,
            Err(m) => {
                rejected.push(json!({"id": rid, "reason": format!("{m}{place} - not imported")}));
                continue;
            }
        };
        let service = text(run.get("service")).trim().to_string();
        let mut base = Map::new();
        let (ea, eb) = if kind == "rect" { ("s_and_drive", "s_and_drive") } else { ("raw", "raw") };
        if kind == "rect" {
            for (k, v) in [
                ("type", json!("straight_rect")),
                ("width", json!(a)),
                ("depth", json!(b.unwrap_or(0.0))),
                ("seam", json!("pittsburgh")),
                ("construction", json!("two_L")),
                ("bend_model", json!("none")),
                ("drive_on", json!("auto")),
            ] {
                base.insert(k.into(), v);
            }
        } else {
            base.insert("type".into(), json!("straight_round"));
            base.insert("dia".into(), json!(a));
        }
        base.insert("end_a".into(), json!(ea));
        base.insert("end_b".into(), json!(eb));
        let pk = format!("{ea}/{eb}");
        let joint = match joints.iter().find(|j| j.0 == pk) {
            Some(j) => j.1,
            None => {
                let mut probe = Item::new();
                probe.insert("end_a".into(), json!(ea));
                probe.insert("end_b".into(), json!(eb));
                let j = max_joint_length(&probe, std);
                joints.push((pk, j));
                j
            }
        };
        let n_full = ((total + 1e-6) / joint).floor() as i64;
        let mut rem = ((total - n_full as f64 * joint) * 16.0).round_ties_even() / 16.0;
        if rem < 0.0 {
            rem = 0.0;
        }
        let mut parts: Vec<(String, f64, i64)> = Vec::new();
        if n_full != 0 {
            parts.push((rid.clone(), joint, n_full));
        }
        if rem >= 1.0 / 16.0 - 1e-9 || n_full == 0 {
            parts.push((if n_full != 0 { format!("{rid} (rem)") } else { rid.clone() }, if rem > 0.0 { rem } else { total }, 1));
        }
        imported += 1;
        for (nm, length, qty) in parts {
            let mut it = Map::new();
            it.insert("name".into(), json!(unique(&nm)));
            it.extend(base.clone());
            it.insert("length".into(), json!(length));
            it.insert("qty".into(), json!(qty));
            if !service.is_empty() {
                it.insert("system".into(), json!(service));
            }
            if !sheet.is_empty() {
                it.insert("location".into(), json!(sheet));
                it.insert("drawing".into(), json!(sheet));
            }
            for k in ["floor", "change_order", "user1", "user2"] {
                let v = text(run.get(k)).trim().to_string();
                if !v.is_empty() {
                    it.insert(k.into(), json!(v));
                }
            }
            let dwg = text(run.get("drawing")).trim().to_string();
            if !dwg.is_empty() {
                it.insert("drawing".into(), json!(dwg));
            }
            items.push(Value::Object(it));
        }
        if n_full != 0 && 0.0 < rem && rem < 6.0 {
            notes.push(json!(format!("{rid}: the remainder joint is only {}in - check the run length{place}", crate::designer::py_g(rem))));
        }
        if conf == "review" || conf.is_empty() {
            let why = if conf.is_empty() { "no confidence given" } else { "confidence review" };
            review.push(json!({"id": rid, "reason": format!("{why}{place} - check the size and the length before cutting")}));
        }
    }
    let mut counts = Map::new();
    for k in ["equipment", "rooms", "terminals"] {
        if let Some(Value::Array(a)) = doc.get(k) {
            counts.insert(k.into(), json!(a.len()));
        }
    }
    let said: Vec<String> = counts.iter().filter(|(_, n)| n.as_u64() != Some(0)).map(|(k, n)| format!("{n} {k}")).collect();
    let not_cut_text = if said.is_empty() { String::new() } else { format!("not cut: {}", said.join(", ")) };
    if runs.is_empty() {
        notes.push(json!("the takeoff file has no duct_runs - there is nothing to cut"));
    }
    let or_v = |k: &str, d: Value| jobmeta.get(k).filter(|v| almostcam_engine::standards::truthy(Some(v))).cloned().unwrap_or(d);
    let eng = json!({"job": jobnum, "proj": jobname, "items": items});
    let src = json!({
        "kind": "takeoff-engine", "name": jobname,
        "source_files": or_v("source_files", json!([])),
        "created": or_v("created", json!("")),
        "engine_version": or_v("engine_version", json!("")),
        "runs": runs.len(), "runs_imported": imported,
    });
    let mut out = Map::new();
    for (k, v) in [
        ("format", json!(stores::job_words().format)),
        ("schema_version", json!(stores::SCHEMA_VERSION)),
        ("app_version", json!("")),
        ("saved_utc", json!("")),
        ("name", json!("")),
        ("job", json!(jobnum)),
        ("proj", json!(jobname)),
        ("engine", eng),
        ("source", src),
    ] {
        out.insert(k.into(), v);
    }
    let mut rep = Map::new();
    rep.insert("review".into(), Value::Array(review));
    rep.insert("rejected".into(), Value::Array(rejected));
    rep.insert("not_cut".into(), Value::Object(counts));
    rep.insert("not_cut_text".into(), json!(not_cut_text));
    rep.insert("notes".into(), Value::Array(notes));
    rep.insert("note".into(), json!(TAKEOFF_VERIFY_NOTE));
    Ok((out, rep))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_sizes_read_as_the_reader_writes_them() {
        let s = |v: &str, sh: Option<&str>| parse_run_size(Some(&json!(v)), sh.map(|x| json!(x)).as_ref());
        assert_eq!(s("20x12", None).unwrap(), ("rect".into(), 20.0, Some(12.0)));
        assert_eq!(s("20\"x12\"", Some("rect")).unwrap(), ("rect".into(), 20.0, Some(12.0)));
        assert_eq!(s("12\u{d8}", None).unwrap(), ("round".into(), 12.0, None));
        assert_eq!(s("\u{2300}10.5", Some("round")).unwrap(), ("round".into(), 10.5, None));
        assert_eq!(s("14", Some("Round")).unwrap(), ("round".into(), 14.0, None));
        assert_eq!(s("20x12", Some("round")).unwrap_err(), "size '20x12' is WxD but the run says shape 'round'");
        assert_eq!(s("", None).unwrap_err(), "no size is given");
        assert_eq!(s("big", None).unwrap_err(), "size 'big' is not a rectangular WxD size or a round diameter");
    }

    #[test]
    fn job_numbers_are_made_file_safe() {
        assert_eq!(safe_job_number("Main St. / Clinic"), "Main-St-Clinic");
        assert_eq!(safe_job_number("  "), "TAKEOFF");
        assert_eq!(safe_job_number("_a__b-"), "a__b");
    }

    #[test]
    fn constants_are_read_as_text() {
        assert_eq!(loads("{\"w\": NaN, \"s\": \"NaN\", \"l\": [-Infinity]}").unwrap(), json!({"w": "NaN", "s": "NaN", "l": ["-Infinity"]}));
        assert_eq!(fin16(20.5), "20-1/2");
        assert_eq!(fin16(0.0625), "1/16");
        assert_eq!(fin16(12.0), "12");
    }
}
