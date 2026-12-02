//! The label records: one per placed piece, in cut order (sheet by sheet) - what the
//! field crew needs to hang it: job, piece number, item, size, gauge, connectors,
//! which sides take the drives, seam, pressure, location, the program that cut it, and
//! a QR of the whole record.

use almostcam_engine::geometry::polyline_points;
use almostcam_engine::job::Job;
use almostcam_engine::nest::py_round;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::seam_map;
use almostcam_engine::standards::Standards;
use almostcam_engine::{Blank, JobRun};
use serde_json::{Map, Value};

/// One label: field name -> value (text, or a number for `blank_n` / `blank_m`, the
/// piece outline for `shape`).
pub type Record = Map<String, Value>;

/// Python's `round(x)` on a float: the nearest whole number, ties to even.
pub fn round_even(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 { (r - x.signum()) as i64 } else { r as i64 }
}

/// 16ths, shop style: 59.5 -> "59-1/2".
pub fn frac(v: f64) -> String {
    let n = round_even(v * 16.0);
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

/// Shop inch-sixteenths notation: 80.5 -> "80-08".
pub fn sixt(v: f64) -> String {
    let n = round_even(v * 16.0);
    format!("{}-{:02}", n.div_euclid(16), n.rem_euclid(16))
}

/// A connector's short word on the label.
pub fn conn_short(key: &str) -> String {
    match key {
        "s_and_drive" | "drive" | "s_slip" => "S & D".into(),
        "tdf" => "T.D.F.".into(),
        "tdc" => "T.D.C.".into(),
        "pocket_2" => "2\" POCKET".into(),
        "edge_3_4" => "3/4\" EDGE".into(),
        "raw" => "RAW".into(),
        k => k.to_uppercase(),
    }
}

/// A seam's word in caps when the piece publishes no seam map.
pub fn seam_caps(key: &str) -> String {
    match key {
        "pittsburgh" => "PITTS".into(),
        "lg_pittsburgh" => "BIG PITTS".into(),
        "button_punch" => "SNAP LOCK".into(),
        "butt_weld" => "BUTT WELD".into(),
        "grooved" => "GROOVED".into(),
        "open" => "OPEN".into(),
        k => k.to_uppercase(),
    }
}

/// The standards' label of `group.key` (the key itself when it has none).
pub fn label_of(std: &Standards, group: &str, key: &str) -> String {
    match std.block(group).get(key).and_then(Value::as_object) {
        Some(o) => o.get("label").map(py_str).unwrap_or_else(|| key.to_string()),
        None => key.to_string(),
    }
}

/// The big seam line: the piece's own gender off its seam map, else the plain word.
fn seam_text(std: &Standards, key: &str, kinds: &[String]) -> String {
    if kinds.is_empty() {
        return seam_caps(key);
    }
    let label = if key.is_empty() { String::new() } else { label_of(std, "seams", key) };
    seam_map::piece_text(key, kinds, if label != key { &label } else { "" })
}

pub use almostcam_engine::scopes::scope_of;

/// A colour as (r, g, b) 0..1 from "#rrggbb" / "rrggbb" / "#rgb"; `None` for none.
pub fn parse_color(c: &Value) -> Result<Option<(f64, f64, f64)>, String> {
    if matches!(c, Value::Null | Value::Bool(false)) || c.as_str() == Some("") {
        return Ok(None);
    }
    let raw = py_str(c);
    let mut s = raw.trim().trim_start_matches('#').to_string();
    if s.chars().count() == 3 {
        s = s.chars().flat_map(|ch| [ch, ch]).collect();
    }
    if s.len() != 6 || !s.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(format!("job colour '{raw}' is not a colour (#rrggbb)"));
    }
    let h = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap() as f64 / 255.0;
    Ok(Some((h(0), h(2), h(4))))
}

/// The job's colour as "#rrggbb" ("" = none); a value that is not a colour is refused.
pub fn job_color(job: &Job) -> Result<String, String> {
    let Some(c) = job.doc.get("color") else { return Ok(String::new()) };
    if matches!(c, Value::Null | Value::Bool(false)) || c.as_str() == Some("") || c.as_i64() == Some(0) {
        return Ok(String::new());
    }
    Ok(match parse_color(c)? {
        Some((r, g, b)) => format!("#{:02x}{:02x}{:02x}", round_even(r * 255.0), round_even(g * 255.0), round_even(b * 255.0)),
        None => String::new(),
    })
}

/// The piece's outline (and holes) as small polygons in a unit box, y up - what a
/// blank picture on a designed label draws.
pub fn shape_of(b: &Blank) -> Value {
    let mut loops = vec![polyline_points(&b.outline.entities, 64)];
    for h in &b.holes {
        loops.push(polyline_points(&h.entities, 64));
    }
    let [x0, y0, x1, y1] = b.outline.bbox();
    let sc = if (x1 - x0).max(y1 - y0) != 0.0 { (x1 - x0).max(y1 - y0) } else { 1.0 };
    let num = |v: f64| Value::from(py_round(v, 4));
    Value::Array(
        loops
            .iter()
            .map(|lp| {
                let step = (lp.len() / 160).max(1);
                Value::Array(lp.iter().step_by(step).map(|p| Value::Array(vec![num((p.x - x0) / sc), num((p.y - y0) / sc)])).collect())
            })
            .collect(),
    )
}

/// "W FACE PC 1 OF 2 - STANDING SEAM ON ONE EDGE, STANDS OUTSIDE" for a piece of a face
/// split by a standing seam; "SEG k OF n - ... SEAM" for a segment, "FILLER PART" for a
/// filler; else "".
pub fn face_line(meta: &Map<String, Value>) -> String {
    if let Some(seg) = meta.get("segment").and_then(Value::as_object)
        && seg.get("n").is_some_and(|n| almostcam_engine::standards::truthy(Some(n)))
    {
        let label = seg.get("label").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str).unwrap_or_else(|| "SEGMENT".into());
        return format!("SEG {} OF {} - {} SEAM", seg.get("k").map(py_str).unwrap_or_else(|| "None".into()), py_str(&seg["n"]), label.to_uppercase());
    }
    if almostcam_engine::standards::truthy(meta.get("filler")) {
        return "FILLER PART".into();
    }
    let Some(n) = meta.get("face_pcs").filter(|v| almostcam_engine::standards::truthy(Some(v))) else { return String::new() };
    // the piece's standing edges (a middle piece has two)
    let k = ["standing_left", "standing_right"].iter().filter(|e| meta.get(**e).and_then(Value::as_bool) == Some(true)).count();
    let face = meta.get("face").and_then(Value::as_str).unwrap_or("");
    let letter = if face == "width" { "W" } else { "D" };
    let where_ = if k == 1 { "ONE EDGE" } else { "BOTH EDGES" };
    let stands = meta.get("standing_stands").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("outside").to_uppercase();
    format!("{letter} FACE PC {} OF {} - STANDING SEAM ON {where_}, STANDS {stands}", meta.get("face_pc").map(py_str).unwrap_or_else(|| "None".into()), py_str(n))
}

/// FLAT, or the broke-up / broke-down lip callout ("BU 3-1/4\"" / "BD 3-1/4\"", joined
/// " / " when both ends carry one).
pub fn breakdown_line(lip: Option<&Value>) -> String {
    let Some(lip) = lip.and_then(Value::as_object).filter(|l| !l.is_empty()) else { return "FLAT".into() };
    let mut parts = Vec::new();
    for end in ["lead", "trail"] {
        let Some(spec) = lip.get(end).and_then(Value::as_object).filter(|s| !s.is_empty()) else { continue };
        let depth = spec.get("depth").and_then(almostcam_engine::standards::as_f64).unwrap_or(0.0);
        let up = spec.get("direction").map(py_str).unwrap_or_else(|| "up".into()) == "up";
        parts.push(format!("{} {}\"", if up { "BU" } else { "BD" }, frac(depth)));
    }
    if parts.is_empty() { "FLAT".into() } else { parts.join(" / ") }
}

/// A string as Python's `json.dumps` writes it (ASCII only, `\uXXXX` escapes).
pub fn py_json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn s(v: impl Into<String>) -> Value {
    Value::String(v.into())
}

/// One record per placed piece, in cut order (sheet by sheet). `programs` are the
/// sheets' program file names (sheet order); `date` is the day printed (mm/dd/yyyy).
pub fn label_records(job: &Job, run: &JobRun, programs: &[String], std: &Standards, date: &str) -> Result<Vec<Record>, String> {
    let company = std.block("company").get("name").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str).unwrap_or_default();
    let total: usize = run.sheets.iter().map(|s| s.placements.len()).sum();
    let jc = job_color(job)?;
    let job_no = job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let proj = job.doc.get("proj").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str).unwrap_or_default();
    let name_of = |b: &Blank| b.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default();
    let mut per_item: Map<String, Value> = Map::new();
    for sh in &run.sheets {
        for pl in &sh.placements {
            let k = name_of(&pl.blank);
            let n = per_item.get(&k).and_then(Value::as_i64).unwrap_or(0) + 1;
            per_item.insert(k, n.into());
        }
    }
    let mut item_seq: Map<String, Value> = Map::new();
    let mut recs = Vec::new();
    let mut seq = 0usize;
    for (si, sh) in run.sheets.iter().enumerate() {
        let prog = programs.get(si).cloned().unwrap_or_default();
        for pl in &sh.placements {
            let b = &pl.blank;
            let empty = Map::new();
            let it = b.meta.get("item").and_then(Value::as_object).unwrap_or(&empty);
            let get = |k: &str| it.get(k).filter(|v| !v.is_null());
            let word = |k: &str| get(k).map(py_str).unwrap_or_default();
            let truthy_word = |k: &str| get(k).filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str);
            seq += 1;
            let key = name_of(b);
            let n_here = item_seq.get(&key).and_then(Value::as_i64).unwrap_or(0) + 1;
            item_seq.insert(key.clone(), n_here.into());
            let m_here = per_item.get(&key).and_then(Value::as_i64).unwrap_or(0);
            let dim = |k: &str| get(k).and_then(almostcam_engine::standards::as_f64).unwrap_or(0.0);
            let (w, d, l) = (dim("width"), dim("depth"), dim("length"));
            let drive_on = b.meta.get("drive_on").map(py_str).unwrap_or_default();
            let drive_dim = if drive_on == "depth" { d } else { w };
            let (ea, eb) = (word("end_a"), word("end_b"));
            let sd = [&ea, &eb].iter().any(|e| matches!(e.as_str(), "s_and_drive" | "drive" | "s_slip"));
            let [x0, y0, x1, y1] = b.outline.bbox();
            let mut gtab = truthy_word("gauge_table").unwrap_or_else(|| "galvanized".into()).to_uppercase();
            if gtab == "STEEL_UNCOATED" {
                gtab = "STEEL".into();
            }
            let loc = truthy_word("location").unwrap_or_default();
            let sc = scope_of(it);
            let kinds = seam_map::kinds_of(b);
            let seam = word("seam");
            let piece = format!("{}-{}", truthy_word("piece").unwrap_or_else(|| key.clone()), b.meta.get("copy").map(py_str).unwrap_or_else(|| "1".into()));
            let gauge = word("gauge");
            let lpiece = match b.name.rsplit_once("L-PIECE") {
                Some((_, rest)) => rest.trim().to_string(),
                None => String::new(),
            };
            let mut drives = if sd { format!("DRIVES ON {}\" SIDES", frac(drive_dim)) } else { String::new() };
            let role = b.meta.get("conn_role").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str).unwrap_or_default();
            if sd {
                let slip_dim = if drive_on == "depth" { w } else { d };
                drives += &format!(" / SLIPS ON {}\"", frac(slip_dim));
                if role == "drive" || role == "slip" {
                    drives += &format!(" - THIS PC: {}", role.to_uppercase());
                }
            }
            let seam_big = seam_text(std, &seam, &kinds);
            let seam_gender = b.meta.get("seam_gender").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(py_str).unwrap_or_default();
            let breakdown = breakdown_line(b.meta.get("lip"));
            let dims = format!("{} x {} x {}", frac(w), frac(d), frac(l));
            let (conn_a, conn_b) = (conn_short(&ea), conn_short(&eb));
            let face = face_line(&b.meta);
            let mut r = Record::new();
            r.insert("num".into(), s(seq.to_string()));
            r.insert("dl".into(), s(job_no.clone()));
            r.insert("qty".into(), s(truthy_word("qty").unwrap_or_default()));
            r.insert("fitting".into(), get("fitting").filter(|v| almostcam_engine::standards::truthy(Some(v))).cloned().unwrap_or_else(|| s("Uncut Duct")));
            r.insert("date".into(), s(date));
            r.insert("proj".into(), s(proj.clone()));
            r.insert("jobname".into(), s(job_no.clone()));
            r.insert("piece".into(), s(piece.clone()));
            r.insert("gauge_line".into(), s(format!("{gauge}.0: {gtab}")));
            r.insert("liner".into(), s(truthy_word("liner").unwrap_or_else(|| "No Liner".into())));
            r.insert("seam_big".into(), s(seam_big.clone()));
            r.insert("floor".into(), sc["floor"].clone());
            r.insert("sys".into(), sc["system"].clone());
            r.insert("conn_a".into(), s(conn_a.clone()));
            r.insert("conn_b".into(), s(conn_b.clone()));
            r.insert("A16".into(), s(sixt(w)));
            r.insert("B16".into(), s(sixt(d)));
            r.insert("L16".into(), s(sixt(l)));
            r.insert("blank_line".into(), s(format!("{} x {}   Blank: {n_here} of {m_here}", sixt(y1 - y0), sixt(x1 - x0))));
            r.insert("lpiece".into(), s(lpiece));
            r.insert("drives".into(), s(drives));
            r.insert("pressure".into(), it.get("pressure").cloned().unwrap_or_else(|| s("")));
            r.insert("special".into(), s(truthy_word("special").unwrap_or_default().to_uppercase()));
            r.insert("prog".into(), s(prog.clone()));
            r.insert("company".into(), s(company.clone()));
            r.insert("seq5".into(), s(format!("{seq:05}")));
            r.insert("seq".into(), s(format!("PC {seq} OF {total}")));
            r.insert("job".into(), s(job_no.clone()));
            r.insert("item".into(), s(key.clone()));
            r.insert("dims".into(), s(dims.clone()));
            r.insert("gauge".into(), s(format!("{gauge} ga")));
            r.insert("lock".into(), s(label_of(std, "seams", &seam)));
            r.insert("conn_in".into(), s(label_of(std, "ends", &ea)));
            r.insert("conn_out".into(), s(label_of(std, "ends", &eb)));
            r.insert("location".into(), s(loc.clone()));
            r.insert("seam_gender".into(), s(seam_gender.clone()));
            r.insert("breakdown".into(), s(breakdown.clone()));
            r.insert("conn_role".into(), s(role));
            for k in ["drawing", "change_order", "user1", "user2"] {
                r.insert(k.into(), sc[k].clone());
            }
            r.insert("blank_n".into(), n_here.into());
            r.insert("blank_m".into(), m_here.into());
            r.insert("shape".into(), shape_of(b));
            if !jc.is_empty() {
                r.insert("job_color".into(), s(jc.clone()));
            }
            r.insert("face_line".into(), s(face.clone()));
            // the QR: the record's essentials, keys in the Python's order
            let mut q: Vec<(&str, String)> = vec![
                ("job", job_no.clone()),
                ("pc", piece),
                ("item", key),
                ("dims", dims),
                ("ga", gauge),
                ("ci", conn_a),
                ("co", conn_b),
                ("drv", if sd { frac(drive_dim) } else { String::new() }),
                ("loc", loc),
                ("prog", prog.clone()),
                ("seq", format!("{seq:05}")),
            ];
            if !seam_gender.is_empty() {
                q.push(("sg", seam_gender));
            }
            if !kinds.is_empty() {
                q.push(("sm", seam_big));
            }
            if breakdown != "FLAT" {
                q.push(("bd", breakdown));
            }
            if !face.is_empty() {
                q.push(("fs", face));
            }
            for (k, tag) in [("drawing", "dwg"), ("change_order", "chg")] {
                let v = sc[k].as_str().unwrap_or("");
                if !v.is_empty() {
                    q.push((tag, v.to_string()));
                }
            }
            let body: Vec<String> = q.iter().map(|(k, v)| format!("{}:{}", py_json_str(k), py_json_str(v))).collect();
            r.insert("qr".into(), s(format!("{{{}}}", body.join(","))));
            recs.push(r);
        }
    }
    Ok(recs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_fractions() {
        assert_eq!(frac(59.5), "59-1/2");
        assert_eq!(frac(0.25), "1/4");
        assert_eq!(frac(12.0), "12");
        assert_eq!(sixt(80.5), "80-08");
        assert_eq!(sixt(0.0), "0-00");
        assert_eq!(py_json_str("a\"b\u{e9}"), "\"a\\\"b\\u00e9\"");
    }
}
