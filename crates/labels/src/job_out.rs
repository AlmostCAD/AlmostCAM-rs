//! The job written to its folder the way the shop's program writes it (`jobrun.write_job`):
//! the as-cut snapshot `<job>-job.json`, `<job>-SKIPPED.txt` when items were left out,
//! every sheet's program and its DXF, the piece labels (PDF + the label printer's file,
//! a NOT CUT label per item left out), the coil line's files and `<job>-report.txt`.
//!
//! A job with `only` is a recut: only those pieces are nested, posted and labelled, in
//! files named `<job>-RC<n>-...` past any recut already in the folder, and each label is
//! the job's own label for that piece.
//!
//! The files come out as the shop's PC holds them: a file the program writes as
//! text has `\r\n` line ends, the PDFs and the coil line's CSV are bytes as made. The
//! report gives each sheet's coil in feet and inches (the Python engine's in inches).

use crate::designer::{self, Template};
use crate::records::{Record, label_records, py_json_str};
use almostcam_engine::blank::shop_inches;
use almostcam_engine::job::Job;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::pyjson;
use almostcam_engine::run::{ItemError, OnlyEntry, items_failed_message, only_match, only_unmatched_message, parse_only, run_job};
use almostcam_engine::standards::{Standards, truthy};
use almostcam_engine::JobRun;
use almostcam_post::programs::{job_programs, job_programs_named, job_sheet_dxfs, safe_file_stem};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What a written job depends on beyond the job and its standards.
#[derive(Clone, Debug, Default)]
pub struct OutInputs<'a> {
    /// Cut the items that build and list the rest (else a failing item refuses the job).
    pub skip_failed: bool,
    /// The day printed on the labels (mm/dd/yyyy).
    pub date: &'a str,
    /// When the snapshot was written (yyyy-mm-ddThh:mm:ss, UTC).
    pub generated: &'a str,
    /// The names of the files already in the job's folder (a recut numbers itself past
    /// the recuts there).
    pub existing: &'a [String],
    /// The folder of the shop's own label templates.
    pub templates: Option<&'a Path>,
}

/// One file of the written job: its name and its bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct OutFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A text as the program writes it in text mode on the shop's PC (`\n` -> `\r\n`).
pub fn windows_text(text: &str) -> Vec<u8> {
    text.replace('\n', "\r\n").into_bytes()
}

/// `<name>-<tag><n>`: the next free recut tag among the files of the job's folder, so a
/// recut never overwrites the programs before it (`tag` "RC"; a reprint's "labels-RP").
pub fn recut_base(existing: &[String], name: &str, tag: &str) -> String {
    let head = format!("{name}-{tag}");
    let mut n: u64 = 0;
    for f in existing {
        let Some(rest) = f.strip_prefix(&head) else { continue };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || !matches!(rest[digits.len()..].chars().next(), Some('-' | '.')) {
            continue;
        }
        if let Ok(k) = digits.parse::<u64>() {
            n = n.max(k);
        }
    }
    format!("{name}-{tag}{}", n + 1)
}

/// One item left out, as the written job lists it.
pub fn item_error_value(e: &ItemError) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(e.id));
    m.insert("name".into(), json!(e.name));
    m.insert("index".into(), json!(e.index));
    m.insert("type".into(), json!(e.typ));
    m.insert("message".into(), json!(e.message));
    m.insert("kind".into(), json!(e.kind));
    if let Some(a) = e.ask.as_ref().filter(|a| truthy(Some(a))) {
        m.insert("ask".into(), a.clone());
    }
    Value::Object(m)
}

/// The as-cut snapshot `<name>-job.json`: the job, the exact standards it was cut with
/// (a machine's laid over), when, the items left out and a recut's request - JSON
/// indented two spaces, as the program writes it (`\n` line ends; written as text).
pub fn snapshot_json(job: &Job, std: &Standards, generated: &str, skipped: &[ItemError], recut: Option<&[OnlyEntry]>) -> String {
    let mut m = Map::new();
    m.insert("job".into(), Value::Object(job.doc.clone()));
    m.insert("standards".into(), std.data.clone());
    m.insert("generated".into(), json!(generated));
    m.insert("skipped".into(), Value::Array(skipped.iter().map(item_error_value).collect()));
    if let Some(r) = recut {
        m.insert("recut".into(), Value::Array(r.iter().map(|e| json!({"item": e.item, "piece": e.piece, "copies": e.copies})).collect()));
    }
    pyjson::dumps_indent(&Value::Object(m), 2)
}

/// A snapshot read back: (the job, the standards it was cut with) - run them again to cut
/// the same metal whatever the shop's standards say today.
pub fn load_job_snapshot(text: &str) -> Result<(Job, Standards), String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the job snapshot is not valid JSON ({e})"))?;
    let job = v.get("job").ok_or("the job snapshot has no job")?;
    let std = v.get("standards").filter(|s| s.is_object()).ok_or("the job snapshot has no standards")?;
    Ok((Job::from_value(job).map_err(|e| e.message)?, Standards { data: std.clone() }))
}

/// The label of an item that was not cut (the same fields the label writer draws): the
/// bundle on the floor says what is missing and why.
pub fn skipped_label(job: &Job, e: &ItemError, seq: usize, total: usize, date: &str) -> Record {
    let head = format!("{}: ", e.name);
    let reason = e.message.strip_prefix(&head).unwrap_or(&e.message).to_string();
    let n = reason.chars().count();
    let short = if n <= 60 { reason.clone() } else { reason.chars().take(57).collect::<String>() + "..." };
    let dl = job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let proj = job.doc.get("proj").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let why: String = reason.chars().take(120).collect();
    let qr = format!(
        "{{\"job\":{},\"item\":{},\"skipped\":true,\"kind\":{},\"why\":{}}}",
        py_json_str(&dl),
        py_json_str(&e.name),
        py_json_str(&e.kind),
        py_json_str(&why)
    );
    let mut r = Record::new();
    for (k, v) in [
        ("num", "-".to_string()),
        ("lpiece", String::new()),
        ("dl", dl.clone()),
        ("qty", "0".into()),
        ("fitting", "NOT CUT - SKIPPED".into()),
        ("date", date.into()),
        ("proj", proj),
        ("jobname", dl),
        ("piece", e.name.clone()),
        ("gauge_line", String::new()),
        ("liner", "-".into()),
        ("seam_big", "SKIPPED".into()),
        ("breakdown", "FLAT".into()),
        ("drives", String::new()),
        ("floor", String::new()),
        ("sys", String::new()),
        ("conn_a", String::new()),
        ("conn_b", String::new()),
        ("A16", String::new()),
        ("B16", String::new()),
        ("L16", String::new()),
        ("pressure", String::new()),
        ("blank_line", "NOT IN THE NEST - NO CUT PROGRAM".into()),
        ("special", short.to_uppercase()),
        ("seq5", format!("S{seq:04}")),
        ("prog", String::new()),
        ("seq", format!("SKIPPED {seq} OF {total}")),
        ("company", String::new()),
        ("qr", qr),
    ] {
        r.insert(k.into(), Value::String(v));
    }
    r
}

/// The shop's own template `id` from its folder, or a built-in one.
pub fn load_template(id: &str, root: Option<&Path>) -> Result<Template, String> {
    for t in designer::builtin() {
        if t.get("id").and_then(Value::as_str) == Some(id) {
            return designer::validate(&t);
        }
    }
    let quoted = designer::py_repr(&json!(id));
    let clean = designer::clean_id(id);
    if clean.is_empty() {
        return Err("no template id".into());
    }
    let path = root.map(|r| r.join(format!("{clean}{}", designer::TEMPLATE_EXT)));
    let Some(path) = path.filter(|p| p.is_file()) else { return Err(format!("there is no label template {quoted}")) };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("label template {quoted} cannot be read - {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("label template {quoted} is not valid JSON - {e}"))?;
    designer::validate(&doc)
}

/// The label template the job prints with (`label_template`: a template id - built-in or
/// a file in the shop's templates folder - or a whole template); none = the default label.
pub fn label_template(job: &Job, templates: Option<&Path>) -> Result<Option<Template>, String> {
    let Some(t) = job.doc.get("label_template").filter(|t| truthy(Some(t))) else { return Ok(None) };
    let got = if t.is_object() { designer::validate(t) } else { load_template(&py_str(t), templates) };
    got.map(Some).map_err(|e| format!("label template: {e}"))
}

/// (item name, blank name) of every placed piece, in label order.
fn label_keys(run: &JobRun) -> Vec<(String, String)> {
    run.sheets
        .iter()
        .flat_map(|s| &s.placements)
        .map(|p| (p.blank.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default(), p.blank.name.clone()))
        .collect()
}

/// (item, piece) keys, the label records, the items left out.
pub type FullLabels = (Vec<(String, String)>, Vec<Record>, Vec<ItemError>);

/// The label records of the whole job (its `only` dropped), in label order, with the
/// (item, piece) key of each and the items the run left out - what a reprint copies and
/// a recut takes its labels' identity from.
pub fn full_label_records(job: &Job, std: &Standards, date: &str) -> Result<FullLabels, String> {
    let mut doc = job.doc.clone();
    doc.shift_remove("only");
    let full = Job::from_value(&Value::Object(doc)).map_err(|e| e.message)?;
    let frun = run_job(&full, std, true).map_err(|e| e.message)?;
    let (fprogs, _) = job_programs(&full, std, &frun)?;
    let names: Vec<String> = fprogs.into_iter().map(|p| p.0).collect();
    let recs = label_records(&full, &frun, &names, frun.std_or(std), date)?;
    Ok((label_keys(&frun), recs, frun.item_errors))
}

/// A recut's labels are the labels of the pieces they replace: the job's own number,
/// "PC k OF n" and "Blank k of m" (read off the whole job's labels), with the recut
/// program's name and the size the piece is cut at.
fn recut_identity(job: &Job, std: &Standards, run: &JobRun, recs: Vec<Record>, date: &str) -> Result<Vec<Record>, String> {
    let (keys, frecs, _) = full_label_records(job, std, date)?;
    let mut by_key: Vec<((String, String), Record)> = Vec::new();
    for (k, r) in keys.into_iter().zip(frecs) {
        if !by_key.iter().any(|(x, _)| *x == k) {
            by_key.push((k, r));
        }
    }
    let mut out = Vec::new();
    for (k, mut r) in label_keys(run).into_iter().zip(recs) {
        let Some((_, o)) = by_key.iter().find(|(x, _)| *x == k) else {
            out.push(r);
            continue;
        };
        for f in ["num", "seq", "seq5"] {
            r.insert(f.into(), o.get(f).cloned().unwrap_or(Value::Null));
        }
        let text = |r: &Record, f: &str| r.get(f).map(py_str).unwrap_or_default();
        let (ob, rb) = (text(o, "blank_line"), text(&r, "blank_line"));
        const B: &str = "   Blank:";
        if ob.contains(B) && rb.contains(B) {
            let head = rb.split(B).next().unwrap_or("").to_string();
            let tail = ob.split_once(B).map(|x| x.1).unwrap_or("");
            r.insert("blank_line".into(), Value::String(format!("{head}{B}{tail}")));
        }
        if let Ok(Value::Object(mut q)) = serde_json::from_str::<Value>(&text(&r, "qr")) {
            q.insert("seq".into(), o.get("seq5").cloned().unwrap_or(Value::Null));
            r.insert("qr".into(), Value::String(pyjson::dumps_compact(&Value::Object(q))));
        }
        out.push(r);
    }
    Ok(out)
}

/// Every file of the written job, in the order the program writes them. A job with
/// failing items is refused (every one listed) unless `skip_failed`.
pub fn job_files(job: &Job, std: &Standards, inp: &OutInputs) -> Result<Vec<OutFile>, String> {
    let run = run_job(job, std, true).map_err(|e| e.message)?;
    job_files_of_run(job, std, &run, inp)
}

/// `job_files` from a run already made (`run_job(job, std, true)`).
pub fn job_files_of_run(job: &Job, std: &Standards, run: &JobRun, inp: &OutInputs) -> Result<Vec<OutFile>, String> {
    let skipped = &run.item_errors;
    if !skipped.is_empty() && !inp.skip_failed {
        return Err(format!(
            "{} - nothing was written; fix them, or generate with skip_failed to cut the rest.",
            items_failed_message(skipped, job.items.len())
        ));
    }
    let mstd = run.std_or(std);
    let only = parse_only(job.doc.get("only")).map_err(|e| e.message)?;
    let job_no = job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let stem = safe_file_stem(&job_no);
    let name = if only.is_none() { stem.clone() } else { recut_base(inp.existing, &stem, "RC") };
    let (progs, post_notes, _) = job_programs_named(job, std, run, Some(&name))?;
    let mut out = vec![OutFile { name: format!("{name}-job.json"), bytes: windows_text(&snapshot_json(job, mstd, inp.generated, skipped, only.as_deref())) }];
    if !skipped.is_empty() {
        let mut t = format!("AlmostCAM job {name} - {} item(s) NOT CUT (not in any program, no labels for their pieces)\n", skipped.len());
        for e in skipped {
            t += &format!("  {} [{}] {}\n", e.name, e.kind, e.message);
        }
        out.push(OutFile { name: format!("{name}-SKIPPED.txt"), bytes: windows_text(&t) });
    }
    for (file, text) in &progs {
        out.push(OutFile { name: file.clone(), bytes: windows_text(text) });
    }
    for (file, text) in job_sheet_dxfs(job, std, run, &progs)?.unwrap_or_default() {
        out.push(OutFile { name: file, bytes: windows_text(&text) });
    }
    let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
    let mut recs = label_records(job, run, &names, mstd, inp.date)?;
    if only.is_some() {
        recs = recut_identity(job, std, run, recs, inp.date)?;
    }
    for (i, e) in skipped.iter().enumerate() {
        recs.push(skipped_label(job, e, i + 1, skipped.len(), inp.date));
    }
    if !recs.is_empty() {
        let (pdf, zpl) = match label_template(job, inp.templates)? {
            None => (crate::label_pdf::write_pdf(&recs)?, crate::zpl::write_zpl(&recs)),
            Some(t) => {
                let jc = recs.iter().find_map(|r| r.get("job_color").filter(|v| truthy(Some(v))).map(py_str));
                (designer::write_pdf(&recs, &t, jc.as_deref())?, designer::write_zpl(&recs, &t))
            }
        };
        out.push(OutFile { name: format!("{name}-labels.pdf"), bytes: pdf });
        out.push(OutFile { name: format!("{name}-labels.zpl"), bytes: windows_text(&zpl) });
    }
    for (file, bytes) in crate::coil_line::files(job, run, &names, std, &name)? {
        let bytes = if file.ends_with(".txt") || file.ends_with(".zpl") { windows_text(&String::from_utf8_lossy(&bytes)) } else { bytes };
        out.push(OutFile { name: file, bytes });
    }
    let mut report = vec![format!("AlmostCAM job {job_no}{}", if only.is_some() { format!(" - RECUT {name}") } else { String::new() }), sheet_lines(run)];
    let mpay = crate::job_geometry::machine_payload(mstd)?;
    if mpay.is_object() {
        report.push(format!("machine: {} - stock {}", py_str(&mpay["label"]), py_str(&mpay["stock"])));
    }
    report.extend(run.notes.iter().cloned());
    report.extend(post_notes);
    if !skipped.is_empty() {
        report.push(String::new());
        report.push(format!("SKIPPED - {} item(s) NOT CUT:", skipped.len()));
        report.extend(skipped.iter().map(|e| format!("  {} [{}] {}", e.name, e.kind, e.message)));
    }
    out.push(OutFile { name: format!("{name}-report.txt"), bytes: windows_text(&(report.join("\n") + "\n")) });
    Ok(out)
}

/// Reprint labels: the job's own labels of the pieces named in `only` (each as many times
/// as its `copies`) and nothing else - no programs - as `<job>-labels-RP<n>.pdf` and
/// `.zpl`, past the reprints already in the folder.
pub fn reprint_files(job: &Job, std: &Standards, inp: &OutInputs) -> Result<Vec<OutFile>, String> {
    let Some(only) = parse_only(job.doc.get("only")).map_err(|e| e.message)? else {
        return Err(r#"a reprint needs "only" - the pieces whose labels to print"#.into());
    };
    let (keys, recs, errs) = full_label_records(job, std, inp.date)?;
    let mut picked: Vec<Record> = Vec::new();
    let mut hit: Vec<usize> = Vec::new();
    for (k, r) in keys.iter().zip(&recs) {
        let Some(e) = only_match(&only, &k.0, Some(&k.1)) else { continue };
        if !hit.contains(&e) {
            hit.push(e);
        }
        picked.extend(std::iter::repeat_n(r.clone(), only[e].copies));
    }
    if hit.len() < only.len() {
        for (j, e) in only.iter().enumerate() {
            if hit.contains(&j) {
                continue;
            }
            if let Some(f) = errs.iter().rev().find(|f| f.name == e.item) {
                return Err(format!(r#"reprint: "{}" was not cut, so it has no label - {}"#, e.item, f.message));
            }
        }
        let names: Vec<String> = job.items.iter().map(|i| i.get("name").map(py_str).unwrap_or_default()).collect();
        let mut pieces: Vec<(String, Vec<String>)> = Vec::new();
        for (item, piece) in &keys {
            match pieces.iter_mut().find(|p| p.0 == *item) {
                Some(p) => p.1.push(piece.clone()),
                None => pieces.push((item.clone(), vec![piece.clone()])),
            }
        }
        return Err(only_unmatched_message(&only, &hit, &names, &pieces).replace("recut:", "reprint:"));
    }
    let stem = safe_file_stem(&job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into()));
    let base = recut_base(inp.existing, &stem, "labels-RP");
    let (pdf, zpl) = match label_template(job, inp.templates)? {
        None => (crate::label_pdf::write_pdf(&picked)?, crate::zpl::write_zpl(&picked)),
        Some(t) => {
            let jc = picked.iter().find_map(|r| r.get("job_color").filter(|v| truthy(Some(v))).map(py_str));
            (designer::write_pdf(&picked, &t, jc.as_deref())?, designer::write_zpl(&picked, &t))
        }
    };
    Ok(vec![OutFile { name: format!("{base}.pdf"), bytes: pdf }, OutFile { name: format!("{base}.zpl"), bytes: windows_text(&zpl) }])
}

/// A length as the shop reads it: feet and inches to the sixteenth (`8' 4-1/2"`).
pub fn feet_inches(v: f64) -> String {
    let ft = (v / 12.0).floor();
    if ft >= 1.0 { format!("{}' {}", ft as i64, shop_inches(v - ft * 12.0)) } else { shop_inches(v) }
}

/// The report's sheet lines: each sheet's pieces, its length of coil in feet and inches
/// and how much of it the pieces use (the Python engine's lines give the coil in inches).
pub fn sheet_lines(run: &JobRun) -> String {
    run.sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let base = s.used_length() * run.coil_width;
            let util = if base > 0.0 { s.part_area() / base * 100.0 } else { 0.0 };
            format!("sheet {}: {} piece(s), {} of coil, {util:.0}% utilisation", i + 1, s.placements.len(), feet_inches(s.used_length()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The time now as Python's `datetime.now(timezone.utc).isoformat()` writes it.
pub fn utc_now_iso() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, micros) = (d.as_secs() as i64, d.subsec_micros());
    let (y, m, day) = civil_from_days(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    let frac = if micros == 0 { String::new() } else { format!(".{micros:06}") };
    format!("{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}{frac}+00:00", s / 3600, s % 3600 / 60, s % 60)
}

/// A time (seconds since 1970, UTC) as the stores stamp it: "2026-11-30T12:34:56Z".
pub fn iso_of_unix(secs: i64) -> String {
    let (y, m, day) = civil_from_days(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// (year, month, day) of a day counted from 1970-01-01.
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Write the job into `dir` (made when missing): every file of [`job_files`], with the
/// files already there read for a recut's number. `date` is the labels' day (today, local,
/// when `None`). Returns the paths written.
pub fn write_job(job: &Job, std: &Standards, dir: &Path, skip_failed: bool, date: Option<&str>, templates: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let existing: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().and_then(|e| e.file_name().into_string().ok()))
        .collect();
    let (today, now) = (crate::local_time::today(), utc_now_iso());
    let inp = OutInputs { skip_failed, date: date.unwrap_or(&today), generated: &now, existing: &existing, templates };
    let mut written = Vec::new();
    for f in job_files(job, std, &inp)? {
        let path = dir.join(&f.name);
        std::fs::write(&path, &f.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recut_numbers_itself_past_the_recuts_in_the_folder() {
        let have: Vec<String> = ["J-1-001.cnc", "J-1-RC1-001.cnc", "J-1-RC3.pdf", "J-1-RC12x.cnc", "J-10-RC7-001.cnc", "J-1-RC-001.cnc"].map(String::from).to_vec();
        assert_eq!(recut_base(&have, "J-1", "RC"), "J-1-RC4");
        assert_eq!(recut_base(&[], "J-1", "RC"), "J-1-RC1");
        assert_eq!(recut_base(&have, "J-1", "labels-RP"), "J-1-labels-RP1");
    }

    #[test]
    fn days_count_from_1970() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_787), (2026, 11, 30));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
