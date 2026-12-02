//! The shop ticket and the cut list - the pages a shop prints - read off one job run.
//!
//! SHOP TICKET: job, project, date; the item table (fitting, size, gauge, material, qty,
//! pieces, connectors, seam, liner, special); totals; sheets, coil and weight per gauge;
//! Slip & Drive cleat feet and TDC / TDF corners; connector ends; accessories (counts,
//! the spec's reinforcing, the stick cut list); the warnings and what was not cut.
//! CUT LIST: every sheet in cut order with its program, stock, feed, coil used,
//! utilisation and pieces. Nothing is estimated here: everything is the run's own.
//! Sizes a person reads are inches to 1/16 (`fin`), as the shop writes them.

use almostcam_engine::accessories::{self, rect_openings};
use almostcam_engine::job::{Item, default_item_name, validate_item};
use almostcam_engine::nest::py_round;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::run::JobRun;
use almostcam_engine::standards::{Standards, truthy};
use almostcam_engine::{Blank, specs};
use serde_json::{Map, Value, json};

/// The shop's words for each engine type.
const TYPE_NAMES: &[(&str, &str)] = &[
    ("straight_rect", "Straight duct"), ("transition_rect", "Transition"), ("radius_elbow", "Radius elbow"),
    ("square_to_round", "Sq-to-round"), ("ecc_square_to_round", "Ecc sq-to-round"), ("elbow_sq_throat_heel", "Sq throat & heel elbow"),
    ("blank", "Blank"), ("panel", "Flat panel"), ("dxf_part", "Custom part (DXF)"), ("screen_frame", "Screen frame"),
    ("ogee_offset", "Ogee offset"), ("straight_round", "Round duct"), ("round_collar", "Round collar"),
    ("round_coupling", "Round coupling"), ("round_cap", "Round end cap"), ("gore_elbow", "Gored elbow"),
    ("box_on_round", "Box on round"), ("rect_tap", "Rect tap collar"), ("shoe_tap", "Shoe tap"), ("tee_rect", "Square tee"),
    ("cross_rect", "Rect cross"), ("end_cap", "End cap"), ("round_damper", "Round damper"), ("flex_section", "Flex connector"),
    ("drop_cheek_elbow", "Drop cheek elbow"), ("boot_rect", "Boot / U-body"), ("offset_pinwheel", "Offset pinwheel"),
    ("curb_adapter", "Curb adapter"), ("curb", "Curb"), ("round_tee", "Round tee"), ("round_lateral", "Round lateral"),
    ("round_cross", "Round cross"), ("cone_reducer", "Round reducer"), ("ecc_cone_reducer", "Ecc round reducer"),
    ("oval_straight", "Flat oval duct"), ("oval_elbow", "Flat oval elbow"), ("oval_cap", "Flat oval cap"),
    ("oval_tee", "Flat oval tee"), ("oval_tap", "Tap on flat oval"), ("oval_to_round", "Oval to round"),
    ("oval_reducer", "Oval reducer"), ("rect_to_oval", "Rect to oval"),
];

// --- small formatting helpers -------------------------------------------------------------

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(specs::py_float).filter(|x| x.is_finite())
}

/// Shop inches to 1/16: 59.5 -> "59-1/2", 20 -> "20", 0.25 -> "1/4".
pub fn fin(f: f64) -> String {
    if !f.is_finite() {
        return "?".into();
    }
    let n = (f.abs() * 16.0).round_ties_even() as i64;
    let (w, mut r) = (n / 16, n % 16);
    let sign = if f < 0.0 && n != 0 { "-" } else { "" };
    if r == 0 {
        return format!("{sign}{w}");
    }
    let mut d = 16;
    while r % 2 == 0 {
        r /= 2;
        d /= 2;
    }
    if w != 0 { format!("{sign}{w}-{r}/{d}") } else { format!("{sign}{r}/{d}") }
}

/// `fin` of a value Python's `float()` reads, else the value as text.
pub fn fin_value(v: &Value) -> String {
    match specs::py_float(v) {
        Some(f) => fin(f),
        None => py_str(v),
    }
}

/// Python's `str.title()`.
pub fn py_title(s: &str) -> String {
    let mut out = String::new();
    let mut prev = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            if prev { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
            prev = true;
        } else {
            out.push(c);
            prev = false;
        }
    }
    out
}

fn label_of(std: &Standards, group: &str, key: &Value) -> String {
    if key.is_null() || key.as_str() == Some("") {
        return String::new();
    }
    match key.as_str().and_then(|k| std.block(group).get(k)).and_then(Value::as_object).and_then(|e| e.get("label")).filter(|v| truthy(Some(v))) {
        Some(l) => py_str(l),
        None => py_str(key),
    }
}

/// A material in the ticket's short words (GALV, SS ...).
pub fn mat_short(m: &str) -> String {
    let k = m.trim().to_lowercase().replace(' ', "_");
    match k.as_str() {
        "galvanized" => "GALV".into(),
        "stainless" => "SS".into(),
        "black_iron" => "BLK IRON".into(),
        "aluminum" => "ALUM".into(),
        "steel_uncoated" => "STEEL".into(),
        _ => m.to_uppercase(),
    }
}

/// A seam in the ticket's short words.
pub fn seam_short(std: &Standards, key: &Value) -> String {
    if key.is_null() || key.as_str() == Some("") {
        return String::new();
    }
    let s = match key.as_str().unwrap_or("") {
        "pittsburgh" => "PITTS",
        "lg_pittsburgh" => "BIG PITTS",
        "butt_weld" => "BUTT WELD",
        "grooved" => "GROOVED",
        "lap_weld" => "LAP WELD",
        "sq2r_half_lap" => "1/2 LAP",
        "button_punch" => "BUTTON PUNCH",
        "open" => "OPEN",
        _ => return label_of(std, "seams", key).to_uppercase(),
    };
    s.into()
}

/// A connector in the ticket's short words (a column holds a name, not the standards'
/// sentence).
pub fn conn_text(std: &Standards, key: &Value) -> String {
    if key.is_null() || key.as_str() == Some("") {
        return String::new();
    }
    let s = match key.as_str().unwrap_or("") {
        "s_and_drive" | "drive" | "s_slip" => "S&D",
        "tdf" => "TDF",
        "tdc" => "TDC",
        "pocket_2" => "2\" Pocket",
        "edge_3_4" => "3/4\" Edge",
        "raw" => "Raw",
        "flange_out" => "Flange out",
        "flange_in" => "Flange in",
        "hem_half" => "1/2\" Hem",
        "crimp" => "Crimp",
        "pocket_lock" => "Pocket lock",
        "hammer_lock" => "Hammer lock",
        "clinch_lock" => "Clinch lock",
        "bar_slip" => "Bar slip",
        "flange_angle" => "Angle flange",
        "flange_relief" => "Flange",
        "lap_weld" => "Lap weld",
        _ => return label_of(std, "ends", key),
    };
    s.into()
}

/// The size as the shop says it: 20x12 x 59, 24x12 > 16x10 x 30-3/8, Ø14 x 52,
/// 20x12 R4 90°.
pub fn size_text(it: &Item) -> String {
    let fp = it.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let typ = it.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into());
    let (w, d, l) = (num(it.get("width")), num(it.get("depth")), num(it.get("length")));
    let (w2, d2) = (num(it.get("width2")), num(it.get("depth2")));
    let dia = num(it.get("diameter")).or(num(it.get("dia"))).or(num(fp.get("dia")));
    let dia2 = num(fp.get("dia2")).filter(|x| *x != 0.0);
    let nz = |x: Option<f64>| x.filter(|v| *v != 0.0);
    let ang = nz(num(fp.get("angle_deg"))).or(nz(num(fp.get("angle"))));
    let mut parts: Vec<String> = Vec::new();
    let round_types = ["straight_round", "round_collar", "round_coupling", "round_cap", "round_damper", "cone_reducer", "ecc_cone_reducer", "round_tee", "round_lateral", "round_cross", "gore_elbow", "shoe_tap", "box_on_round"];
    if let Some(dia) = nz(dia).filter(|_| round_types.contains(&typ.as_str())) {
        let mut s = format!("\u{d8}{}", fin(dia));
        if let Some(d2) = dia2 {
            if matches!(typ.as_str(), "cone_reducer" | "ecc_cone_reducer") {
                s += &format!(" > \u{d8}{}", fin(d2));
            } else if matches!(typ.as_str(), "round_tee" | "round_lateral" | "round_cross") {
                s += &format!(" / \u{d8}{}", fin(d2));
            }
        }
        parts.push(s);
        if typ == "gore_elbow"
            && let Some(a) = ang
        {
            parts.push(format!("{}\u{b0}", fin(a)));
        }
        if let (Some(w), Some(d), "box_on_round") = (nz(w), nz(d), typ.as_str()) {
            parts.push(format!("{}x{}", fin(w), fin(d)));
        }
        if let Some(l) = nz(l) {
            parts.push(format!("x {}", fin(l)));
        }
        return parts.join(" ");
    }
    if let (Some(w), Some(d)) = (w, d) {
        let mut s = format!("{}x{}", fin(w), fin(d));
        let (w2n, d2n) = (nz(w2), nz(d2));
        if w2n.is_some_and(|x| (x - w).abs() > 1e-9) || d2n.is_some_and(|x| (x - d).abs() > 1e-9) {
            s += &format!(" > {}x{}", fin(w2n.unwrap_or(w)), fin(d2n.unwrap_or(d)));
        }
        if typ == "elbow_sq_throat_heel"
            && let Some(uw) = nz(num(fp.get("upper_width"))).filter(|uw| (uw - w).abs() > 1e-9)
        {
            s += &format!(" > {}x{}", fin(uw), fin(d));
        }
        parts.push(s);
    } else if let Some(w) = w {
        parts.push(fin(w));
    }
    if matches!(typ.as_str(), "radius_elbow" | "elbow_sq_throat_heel" | "oval_elbow" | "drop_cheek_elbow") {
        if typ == "radius_elbow"
            && let Some(th) = nz(num(fp.get("throat")))
        {
            parts.push(format!("R{}", fin(th)));
        }
        if let Some(a) = ang {
            parts.push(format!("{}\u{b0}", fin(a)));
        }
    } else if let Some(l) = nz(l) {
        parts.push(format!("x {}", fin(l)));
    }
    if let Some(dia) = nz(dia).filter(|_| matches!(typ.as_str(), "oval_cap" | "oval_tee" | "oval_tap" | "oval_to_round")) {
        parts.push(format!("\u{d8}{}", fin(dia)));
    }
    if parts.is_empty() { "-".into() } else { parts.join(" ") }
}

// --- the model -------------------------------------------------------------------------------

fn item_of(b: &Blank) -> Map<String, Value> {
    b.meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default()
}

fn blank_weight(b: &Blank, std: &Standards) -> f64 {
    let it = item_of(b);
    let mat = b.meta.get("material").map(py_str).unwrap_or_else(|| "galvanized".into());
    let g = std.block("materials").get(&mat).and_then(|m| m.get("gauges")).and_then(|g| g.get(it.get("gauge").map(py_str).unwrap_or_default()));
    match g.and_then(|g| g.get("lb_sqft")).filter(|v| truthy(Some(v))).and_then(specs::py_float) {
        Some(lb) => b.area() / 144.0 * lb,
        None => 0.0,
    }
}

pub(crate) fn stock_of(b: &Blank) -> (String, String) {
    if let Some(st) = b.meta.get("stock").and_then(Value::as_array).filter(|a| a.len() >= 2) {
        return (py_str(&st[0]), py_str(&st[1]));
    }
    let it = item_of(b);
    let mat = b.meta.get("material").filter(|v| truthy(Some(v))).or_else(|| it.get("material").filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_else(|| "galvanized".into());
    (mat, it.get("gauge").map(py_str).unwrap_or_default())
}

/// What the run gives the report besides itself: each sheet's program name and feed (in
/// sheet order), the day and time printed, and the program's version.
pub struct ReportInputs<'a> {
    pub programs: &'a [String],
    pub feeds: &'a [f64],
    pub date: &'a str,
    pub time: &'a str,
    pub version: &'a str,
}

/// Everything the pages print, read off one run of the job.
pub fn build_model(job: &Map<String, Value>, std: &Standards, run: &JobRun, inp: &ReportInputs) -> Value {
    let mut job = job.clone();
    job.remove("only");
    let job = &job;
    let material = if run.material.is_empty() { "galvanized".to_string() } else { run.material.clone() };
    let jobno = job.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let coil = run.coil_width;
    let company = std.block("company").get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let mut by_item: Vec<(String, Vec<&Blank>)> = Vec::new();
    for b in &run.blanks {
        let nm = item_of(b).get("name").map(py_str).unwrap_or_default();
        match by_item.iter_mut().find(|x| x.0 == nm) {
            Some(x) => x.1.push(b),
            None => by_item.push((nm, vec![b])),
        }
    }
    let mut items: Vec<Value> = Vec::new();
    let mut cleats: Vec<((String, String), Map<String, Value>)> = Vec::new();
    let mut ends_count: Vec<(String, i64)> = Vec::new();
    let mut corners = (0i64, 0i64);
    let mut resolved: Vec<Item> = Vec::new();
    let mut reinf_rows: Vec<Value> = Vec::new();
    let count_end = |ends: &mut Vec<(String, i64)>, k: &str, q: i64| match ends.iter_mut().find(|e| e.0 == k) {
        Some(e) => e.1 += q,
        None => ends.push((k.to_string(), q)),
    };
    let empty = Vec::new();
    for (idx, raw0) in job.get("items").and_then(Value::as_array).unwrap_or(&empty).iter().enumerate() {
        let mut raw = raw0.clone();
        if let Some(o) = raw0.as_object()
            && let Ok((r, _)) = specs::resolve_item(o, std, Some(job))
        {
            raw = Value::Object(r);
        }
        let it: Item = match raw.as_object() {
            Some(o) => validate_item(o, std).unwrap_or_else(|_| o.clone()),
            None => Map::new(),
        };
        let name = it.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| default_item_name(idx));
        let bl: &[&Blank] = by_item.iter().find(|x| x.0 == name).map(|x| x.1.as_slice()).unwrap_or(&[]);
        let meta0 = bl.first().map(|b| item_of(b)).unwrap_or_default();
        let typ = it.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into());
        let (mat, ga) = match bl.first() {
            Some(b) => stock_of(b),
            None => (
                it.get("material").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "galvanized".into()),
                it.get("gauge").filter(|v| truthy(Some(v))).or_else(|| job.get("gauge").filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_default(),
            ),
        };
        let qty = match num(it.get("qty")).filter(|q| *q != 0.0) {
            Some(_) => it.get("qty").and_then(specs::py_float).map(|q| q.trunc() as i64).unwrap_or(1),
            None => 1,
        };
        let pick = |a: &str, b: Option<&str>| it.get(a).filter(|v| truthy(Some(v))).or_else(|| b.and_then(|b| it.get(b)).filter(|v| truthy(Some(v)))).or_else(|| meta0.get(a).filter(|v| truthy(Some(v)))).cloned().unwrap_or(Value::Null);
        let liner_raw = it.get("liner").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
        let liner = if matches!(liner_raw.trim().to_lowercase().as_str(), "" | "no liner" | "none" | "no") { String::new() } else { liner_raw };
        let words = |k: &str| it.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
        let fitting = TYPE_NAMES.iter().find(|t| t.0 == typ).map(|t| t.1.to_string()).unwrap_or_else(|| py_title(&typ.replace('_', " ")));
        let mut row = json!({"index": idx, "name": name, "type": typ, "fitting": fitting, "size": size_text(&it), "gauge": ga,
            "material": py_title(&mat.replace('_', " ")), "material_short": mat_short(&mat), "qty": qty, "pieces": bl.len(),
            "conn_a": conn_text(std, &pick("end_a", Some("end"))), "conn_b": conn_text(std, &pick("end_b", Some("end"))),
            "seam": seam_short(std, &pick("seam", None)), "liner": liner, "special": words("special"), "location": words("location"),
            "system": words("system"),
            // Python's sum of no pieces is the whole number 0
            "weight_lb": if bl.is_empty() { json!(0) } else { json!(py_round(bl.iter().map(|b| blank_weight(b, std)).sum(), 1)) },
            "status": if bl.is_empty() { "cut" } else { "" }});
        row["status"] = json!(if bl.is_empty() { "not cut" } else { "cut" });
        if let Some(e) = run.item_errors.iter().find(|e| e.name == name) {
            row["reason"] = json!(e.message);
        }
        items.push(row);
        if bl.is_empty() {
            continue;
        }
        let mut it = it;
        if let Some(a) = raw.get(specs::REPORT_KEY).filter(|a| a.is_object())
            && !it.contains_key(specs::REPORT_KEY)
        {
            it.insert(specs::REPORT_KEY.into(), a.clone());
        }
        resolved.push(it.clone());
        if let Some(rw) = bl[0].meta.get("reinforcing").and_then(Value::as_array).filter(|a| !a.is_empty()) {
            let holes: i64 = bl.iter().map(|b| b.meta.get("rod_holes").and_then(specs::py_float).unwrap_or(0.0) as i64).sum();
            reinf_rows.push(json!({"name": name, "qty": qty, "lines": rw, "rod_holes": holes}));
        }
        let drive_on = bl[0].meta.get("drive_on").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
        let opens = rect_openings(&it);
        for (end, w, d) in &opens {
            count_end(&mut ends_count, end, qty);
            match end.as_str() {
                "tdc" => corners.0 += 4 * qty,
                "tdf" => corners.1 += 4 * qty,
                _ => {}
            }
            if matches!(end.as_str(), "s_and_drive" | "drive" | "s_slip") {
                let (drv, slp) = if drive_on == "depth" { (*d, *w) } else { (*w, *d) };
                let k = (ga.clone(), mat.clone());
                let i = match cleats.iter().position(|c| c.0 == k) {
                    Some(i) => i,
                    None => {
                        let m = json!({"gauge": ga, "material": py_title(&mat.replace('_', " ")), "short": mat_short(&mat), "ends": 0, "drive_in": 0.0, "slip_in": 0.0});
                        cleats.push((k, m.as_object().unwrap().clone()));
                        cleats.len() - 1
                    }
                };
                let c = &mut cleats[i].1;
                c["ends"] = json!(c["ends"].as_i64().unwrap_or(0) + qty);
                c["drive_in"] = json!(c["drive_in"].as_f64().unwrap_or(0.0) + 2.0 * drv * qty as f64);
                c["slip_in"] = json!(c["slip_in"].as_f64().unwrap_or(0.0) + 2.0 * slp * qty as f64);
            }
        }
        if opens.is_empty() {
            for k in ["end_a", "end_b"] {
                if let Some(v) = it.get(k).filter(|v| truthy(Some(v))) {
                    count_end(&mut ends_count, &py_str(v), qty);
                }
            }
        }
    }
    let mut sheets: Vec<Value> = Vec::new();
    let mut by_stock: Vec<((String, String), Map<String, Value>)> = Vec::new();
    let gauge = run.gauge.clone().unwrap_or_else(|| "None".into());
    for (i, sh) in run.sheets.iter().enumerate() {
        let k = sh.stock.clone().unwrap_or_else(|| (material.clone(), gauge.clone()));
        let mut pieces = Vec::new();
        for pl in &sh.placements {
            let [x0, y0, x1, y1] = pl.blank.outline.bbox();
            let nm = &pl.blank.name;
            let split = nm.split_once(" #");
            let mut short = split.map(|s| s.1.to_string()).unwrap_or_else(|| nm.clone());
            let item_nm = item_of(&pl.blank).get("name").map(py_str).unwrap_or_default();
            if !item_nm.is_empty() {
                let (numw, sp, mut role) = if split.is_some() {
                    match short.split_once(' ') {
                        Some((a, b)) => (a.to_string(), " ", b.to_string()),
                        None => (short.clone(), "", String::new()),
                    }
                } else {
                    (String::new(), "", short.clone())
                };
                if let Some(r) = role.strip_prefix(&format!("{item_nm} ")) {
                    role = r.to_string();
                }
                short = if split.is_some() { format!("{numw}{sp}{role}") } else { role };
            }
            let piece = if split.is_some() { format!("#{short}") } else { short };
            pieces.push(json!({"name": nm, "piece": piece, "item": item_nm, "across": py_round(y1 - y0, 4), "along": py_round(x1 - x0, 4)}));
        }
        let used = sh.used_length();
        let util = if used > 0.0 { sh.part_area() / (used * coil) * 100.0 } else { 0.0 };
        let mat_t = py_title(&k.0.replace('_', " "));
        sheets.push(json!({"n": i + 1, "program": inp.programs.get(i).cloned().unwrap_or_default(), "material": mat_t, "gauge": k.1,
            "feed": inp.feeds.get(i).copied().unwrap_or(0.0), "coil_in": py_round(used, 3), "util": py_round(util, 1), "pieces": pieces}));
        let j = match by_stock.iter().position(|g| g.0 == k) {
            Some(j) => j,
            None => {
                let m = json!({"material": mat_t, "short": mat_short(&k.0), "gauge": k.1, "sheets": 0, "coil_in": 0.0, "pieces": 0, "weight_lb": 0.0});
                by_stock.push((k.clone(), m.as_object().unwrap().clone()));
                by_stock.len() - 1
            }
        };
        let g = &mut by_stock[j].1;
        g["sheets"] = json!(g["sheets"].as_i64().unwrap_or(0) + 1);
        g["coil_in"] = json!(g["coil_in"].as_f64().unwrap_or(0.0) + used);
        g["pieces"] = json!(g["pieces"].as_i64().unwrap_or(0) + sh.placements.len() as i64);
        let wsum: f64 = sh.placements.iter().map(|p| blank_weight(&p.blank, std)).sum();
        g["weight_lb"] = json!(g["weight_lb"].as_f64().unwrap_or(0.0) + wsum);
    }
    let mut warnings: Vec<(String, usize)> = Vec::new();
    for n in &run.notes {
        if let Some(t) = n.strip_prefix("WARNING: ") {
            match warnings.iter_mut().find(|w| w.0 == t) {
                Some(w) => w.1 += 1,
                None => warnings.push((t.to_string(), 1)),
            }
        }
    }
    let warnings: Vec<String> = warnings.into_iter().map(|(w, n)| if n > 1 { format!("{w} (x{n})") } else { w }).collect();
    let other: Vec<&String> = run.notes.iter().filter(|n| !n.starts_with("WARNING: ") && !n.starts_with("NOT CUT") && !n.starts_with("metal weight:") && (n.starts_with("one gauge") || n.starts_with("RECUT"))).collect();
    let n_cut = items.iter().filter(|i| i["status"] == "cut").count();
    let totals = json!({"items": items.len(), "items_cut": n_cut,
        "pieces": sheets.iter().map(|s| s["pieces"].as_array().map_or(0, Vec::len)).sum::<usize>(), "sheets": sheets.len(),
        "coil_in": py_round(sheets.iter().map(|s| s["coil_in"].as_f64().unwrap_or(0.0)).sum(), 3),
        "weight_lb": py_round(items.iter().map(|i| i["weight_lb"].as_f64().unwrap_or(0.0)).sum(), 1)});
    cleats.sort_by(|a, b| (a.1["material"].as_str(), a.1["gauge"].as_str()).cmp(&(b.1["material"].as_str(), b.1["gauge"].as_str())));
    let mut ends = ends_count;
    ends.sort_by_key(|e| -e.1);
    json!({"job": jobno, "proj": job.get("proj").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default(),
        "date": inp.date, "time": inp.time, "company": company, "version": inp.version, "coil_width": coil,
        "items": items, "sheets": sheets, "totals": totals,
        "by_gauge": by_stock.into_iter().map(|g| Value::Object(g.1)).collect::<Vec<_>>(),
        "cleats": cleats.into_iter().map(|c| Value::Object(c.1)).collect::<Vec<_>>(),
        "ends": ends.iter().map(|(k, n)| json!({"key": k, "label": conn_text(std, &json!(k)), "count": n})).collect::<Vec<_>>(),
        "corners": {"tdc": corners.0, "tdf": corners.1},
        "accessories": accessories::rollup(&resolved, std),
        "reinforcing": reinf_rows, "warnings": warnings, "notes": other,
        "not_cut": run.item_errors.iter().map(|e| json!({"name": e.name, "kind": e.kind, "message": e.message})).collect::<Vec<_>>(),
        "accessory_cuts": accessories::cut_lists(job, run, std)})
}

// --- CSV ------------------------------------------------------------------------------------

/// A CSV cell as Python's writer gives it: text as it is, numbers as `str()`, nothing for
/// null; quoted when it holds a comma, a quote or a line end.
fn cell(v: &Value) -> String {
    let s = if v.is_null() { String::new() } else { py_str(v) };
    if s.contains([',', '"', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// Rows as CSV text, each line ended "\r\n" (a lone empty cell is written `""`).
pub fn csv_text(rows: &[Vec<Value>]) -> String {
    let mut out = String::new();
    for r in rows {
        if r.len() == 1 && r[0].as_str() == Some("") {
            out.push_str("\"\"");
        } else {
            out.push_str(&r.iter().map(cell).collect::<Vec<_>>().join(","));
        }
        out.push_str("\r\n");
    }
    out
}

/// One stick in words: "36 + 36 + 24-1/2   drop 3-1/4 (remnant)".
pub fn accessory_stick_text(st: &Value) -> String {
    let parts: Vec<String> = st["cuts"].as_array().into_iter().flatten().map(|c| fin(c["length"].as_f64().unwrap_or(0.0))).collect();
    let kind = st["drop_kind"].as_str().unwrap_or("");
    let tail = if kind == "none" { String::new() } else { format!("   drop {} ({kind})", fin(st["drop"].as_f64().unwrap_or(0.0))) };
    parts.join(" + ") + &tail
}

/// Sticks cut to the same pattern, once: (count, stick).
pub fn stick_groups(sticks: &[Value]) -> Vec<(usize, Value)> {
    let mut out: Vec<(usize, Value)> = Vec::new();
    for st in sticks {
        let key = |s: &Value| (s["stock"].as_f64().unwrap_or(0.0).to_bits(), s["cuts"].as_array().map(|c| c.iter().map(|x| x["length"].as_f64().unwrap_or(0.0).to_bits()).collect::<Vec<_>>()).unwrap_or_default());
        match out.iter_mut().find(|o| key(&o.1) == key(st)) {
            Some(o) => o.0 += 1,
            None => out.push((1, st.clone())),
        }
    }
    out
}

fn row(v: &[Value]) -> Vec<Value> {
    v.to_vec()
}

fn accessory_csv_rows(m: &Value) -> Vec<Vec<Value>> {
    let mut rows = Vec::new();
    let Some(cuts) = m["accessory_cuts"].as_array().filter(|a| !a.is_empty()) else { return rows };
    rows.push(vec![]);
    rows.push(row(&[json!("ACCESSORY CUT LIST")]));
    rows.push(["kind", "stick", "stock (in)", "cuts (in)", "pieces", "drop (in)", "drop is"].iter().map(|s| json!(s)).collect());
    for a in cuts {
        let label = a["label"].clone();
        if let Some(e) = a.get("error").filter(|v| truthy(Some(v))) {
            rows.push(row(&[label, json!(""), json!(""), json!(format!("NOT PLANNED - {}", py_str(e)))]));
            continue;
        }
        let p = &a["plan"];
        for (k, st) in p["sticks"].as_array().into_iter().flatten().enumerate() {
            let cuts: Vec<&Value> = st["cuts"].as_array().into_iter().flatten().collect();
            rows.push(row(&[
                label.clone(),
                json!(k + 1),
                st["stock"].clone(),
                json!(cuts.iter().map(|c| fin(c["length"].as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(" + ")),
                json!(cuts.iter().map(|c| py_str(&c["label"])).collect::<Vec<_>>().join(" | ")),
                json!(py_round(st["drop"].as_f64().unwrap_or(0.0), 4)),
                st["drop_kind"].clone(),
            ]));
        }
        let by: Vec<String> = p["by_stock"].as_object().into_iter().flatten().map(|(s, n)| format!("{} x {s}", py_str(n))).collect();
        let g = |k: &str| almostcam_engine::job::fmt_g(p[k].as_f64().unwrap_or(0.0));
        rows.push(row(&[
            json!(format!("{} TOTAL", py_str(&label))),
            p["sticks_n"].clone(),
            json!(by.join("; ")),
            json!(format!("{} in cut", g("cut_total"))),
            json!(""),
            json!(""),
            json!(format!("{}% waste ({})", g("waste_pct"), py_str(&p["method"]))),
        ]));
    }
    rows
}

/// The shop ticket as CSV (UTF-8, the byte-order mark is the writer's).
pub fn shop_ticket_csv(m: &Value) -> String {
    let s = |k: &str| json!(k);
    let mut rows: Vec<Vec<Value>> = vec![
        vec![s("Shop ticket"), json!(format!("job {}", py_str(&m["job"]))), m["proj"].clone(), m["date"].clone()],
        vec![],
        ["item", "fitting", "size", "gauge", "material", "qty", "pieces", "connector_a", "connector_b", "seam", "liner", "special", "location", "system", "weight_lb", "status"].iter().map(|k| s(k)).collect(),
    ];
    for i in m["items"].as_array().into_iter().flatten() {
        let mut r: Vec<Value> = ["name", "fitting", "size", "gauge", "material", "qty", "pieces", "conn_a", "conn_b", "seam", "liner", "special", "location", "system", "weight_lb"].iter().map(|k| i[*k].clone()).collect();
        r.push(if i["status"] != "cut" { json!(format!("NOT CUT - {}", i.get("reason").map(py_str).unwrap_or_default())) } else { s("cut") });
        rows.push(r);
    }
    let t = &m["totals"];
    rows.extend([
        vec![],
        vec![s("TOTALS")],
        vec![s("items"), t["items"].clone()],
        vec![s("items cut"), t["items_cut"].clone()],
        vec![s("pieces"), t["pieces"].clone()],
        vec![s("sheets"), t["sheets"].clone()],
        vec![s("coil used (in)"), t["coil_in"].clone()],
        vec![s("coil used (ft)"), json!(py_round(t["coil_in"].as_f64().unwrap_or(0.0) / 12.0, 1))],
        vec![s("weight (lb)"), t["weight_lb"].clone()],
    ]);
    rows.extend([vec![], vec![s("SHEETS BY GAUGE")], ["gauge", "material", "sheets", "coil used (in)", "pieces", "weight (lb)"].iter().map(|k| s(k)).collect()]);
    for g in m["by_gauge"].as_array().into_iter().flatten() {
        rows.push(vec![g["gauge"].clone(), g["material"].clone(), g["sheets"].clone(), json!(py_round(g["coil_in"].as_f64().unwrap_or(0.0), 1)), g["pieces"].clone(), json!(py_round(g["weight_lb"].as_f64().unwrap_or(0.0), 1))]);
    }
    rows.extend([vec![], vec![s("SLIP & DRIVE CLEATS")], ["gauge", "material", "S&D ends", "drive cleat (ft)", "slip cleat (ft)"].iter().map(|k| s(k)).collect()]);
    for c in m["cleats"].as_array().into_iter().flatten() {
        rows.push(vec![c["gauge"].clone(), c["material"].clone(), c["ends"].clone(), json!(py_round(c["drive_in"].as_f64().unwrap_or(0.0) / 12.0, 1)), json!(py_round(c["slip_in"].as_f64().unwrap_or(0.0) / 12.0, 1))]);
    }
    rows.extend([vec![], vec![s("TDC / TDF CORNERS")], vec![s("TDC corners"), m["corners"]["tdc"].clone()], vec![s("TDF corners"), m["corners"]["tdf"].clone()]]);
    rows.extend([vec![], vec![s("CONNECTOR ENDS")], vec![s("connector"), s("ends")]]);
    for e in m["ends"].as_array().into_iter().flatten() {
        rows.push(vec![e["label"].clone(), e["count"].clone()]);
    }
    if let Some(acc) = m["accessories"]["lines"].as_array().filter(|a| !a.is_empty()) {
        rows.extend([vec![], vec![s("ACCESSORIES (FROM THE CONNECTOR LIBRARY)")], ["accessory", "qty", "unit", "cost", "connectors"].iter().map(|k| s(k)).collect()]);
        for a in acc {
            let from: Vec<String> = a["from"].as_array().into_iter().flatten().map(py_str).collect();
            rows.push(vec![a["name"].clone(), a["qty"].clone(), a["unit"].clone(), a["cost"].clone(), json!(from.join(" / "))]);
        }
    }
    if let Some(rf) = m["reinforcing"].as_array().filter(|a| !a.is_empty()) {
        rows.extend([vec![], vec![s("REINFORCING (FROM THE SPEC)")], ["item", "qty", "reinforcing", "rod holes"].iter().map(|k| s(k)).collect()]);
        for r in rf {
            for (k, ln) in r["lines"].as_array().into_iter().flatten().enumerate() {
                let first = |v: &Value| if k == 0 { v.clone() } else { s("") };
                rows.push(vec![first(&r["name"]), first(&r["qty"]), ln.clone(), first(&r["rod_holes"])]);
            }
        }
    }
    rows.extend(accessory_csv_rows(m));
    let notes = m["notes"].as_array().cloned().unwrap_or_default();
    let warns = m["warnings"].as_array().cloned().unwrap_or_default();
    if !notes.is_empty() || !warns.is_empty() {
        rows.extend([vec![], vec![s("NOTES AND WARNINGS")]]);
        rows.extend(notes.into_iter().chain(warns).map(|n| vec![n]));
    }
    if let Some(nc) = m["not_cut"].as_array().filter(|a| !a.is_empty()) {
        rows.extend([vec![], vec![s("NOT CUT")], vec![s("item"), s("kind"), s("why")]]);
        rows.extend(nc.iter().map(|e| vec![e["name"].clone(), e["kind"].clone(), e["message"].clone()]));
    }
    csv_text(&rows)
}

/// The cut list as CSV: one row per piece, sheet by sheet in cut order.
pub fn cut_list_csv(m: &Value) -> String {
    let mut rows: Vec<Vec<Value>> = vec![["sheet", "program", "material", "gauge", "feed", "coil_used_in", "utilisation_pct", "piece", "item", "blank_across_in", "blank_along_in", "blank"].iter().map(|k| json!(k)).collect()];
    for s in m["sheets"].as_array().into_iter().flatten() {
        for p in s["pieces"].as_array().into_iter().flatten() {
            let blank = format!("{} x {}", fin(p["across"].as_f64().unwrap_or(0.0)), fin(p["along"].as_f64().unwrap_or(0.0)));
            rows.push(vec![s["n"].clone(), s["program"].clone(), s["material"].clone(), s["gauge"].clone(), s["feed"].clone(), s["coil_in"].clone(), s["util"].clone(), p["piece"].clone(), p["item"].clone(), p["across"].clone(), p["along"].clone(), json!(blank)]);
        }
    }
    csv_text(&rows)
}

/// The bytes of a CSV file as the shop opens it: the UTF-8 byte-order mark, then the text.
pub fn csv_file(text: &str) -> Vec<u8> {
    let mut b = vec![0xef, 0xbb, 0xbf];
    b.extend(text.as_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_words() {
        assert_eq!(fin(59.5), "59-1/2");
        assert_eq!(fin(20.0), "20");
        assert_eq!(fin(0.25), "1/4");
        assert_eq!(fin(-0.03125), "0");
        assert_eq!(fin(-3.0625), "-3-1/16");
        assert_eq!(py_title("steel uncoated 2nd"), "Steel Uncoated 2Nd");
        assert_eq!(csv_text(&[vec![json!("a,b"), json!(1), json!(2.0), Value::Null], vec![], vec![json!("")]]), "\"a,b\",1,2.0,\r\n\r\n\"\"\r\n");
    }
}
