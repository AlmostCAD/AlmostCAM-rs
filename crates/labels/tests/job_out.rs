//! The folder a job run writes against the Python engine's (goldens `job_out_*`): the
//! file names in the order written, every text file byte for byte (as the shop's PC
//! holds it) and every PDF as its objects with the streams inflated.

use almostcam_engine::{Job, Standards};
use almostcam_labels::job_out::{OutInputs, job_files, reprint_files};
use almostcam_labels::pdf::Obj;
use serde_json::Value;

/// A PDF's objects in order: each one's dictionary, or its stream inflated (with its
/// dictionary) - as the dump reads the Python's.
fn pdf_objects(data: &[u8]) -> Vec<Obj> {
    let mut out = Vec::new();
    let text: String = data.iter().map(|&b| b as char).collect();
    let mut at = 0;
    while let Some(i) = text[at..].find(" 0 obj\n") {
        let start = at + i + " 0 obj\n".len();
        let end = start + text[start..].find("\nendobj\n").expect("endobj");
        let body = &text[start..end];
        match body.split_once("\nstream\n") {
            Some((head, raw)) => {
                let raw = &raw[..raw.rfind("\nendstream").expect("endstream")];
                let bytes: Vec<u8> = raw.chars().map(|c| c as u8).collect();
                let inflated = almostcam_labels::png::zlib_decompress(&bytes).expect("a zlib stream");
                out.push(Obj { dict: head.to_string(), stream: Some(inflated.iter().map(|&b| b as char).collect()) });
            }
            None => out.push(Obj { dict: body.to_string(), stream: None }),
        }
        at = end + "\nendobj\n".len();
    }
    out
}

/// A PDF's objects against the Python engine's: each dictionary text, and each page's
/// drawing operators (its stream inflated), line by line.
pub fn check_pdf(objs: &[Obj], want: &Value, what: &str) {
    let want = want.as_array().unwrap();
    assert_eq!(objs.len(), want.len(), "{what}: object count");
    for (i, (o, w)) in objs.iter().zip(want).enumerate() {
        match (&o.stream, w.get("stream").and_then(Value::as_str)) {
            (Some(s), Some(ws)) => {
                if let Some(wd) = w.get("dict").and_then(Value::as_str) {
                    assert_eq!(almostcam_labels::pdf::stream_head(&o.dict, "*"), wd, "{what}: object {} dictionary", i + 1);
                }
                let (a, b): (Vec<&str>, Vec<&str>) = (s.split('\n').collect(), ws.split('\n').collect());
                for (k, (x, y)) in a.iter().zip(&b).enumerate() {
                    assert_eq!(x, y, "{what}: object {} line {}", i + 1, k + 1);
                }
                assert_eq!(a.len(), b.len(), "{what}: object {} line count", i + 1);
            }
            (None, None) => assert_eq!(o.dict, w["dict"].as_str().unwrap(), "{what}: object {}", i + 1),
            _ => panic!("{what}: object {} is a stream in one PDF only", i + 1),
        }
    }
}

/// Inches off a length the shop reads: `8' 4-1/2"`, `4-1/2"`, `1/2"`, `12"`.
fn read_feet_inches(t: &str) -> f64 {
    let t = t.trim().trim_end_matches('"');
    let (ft, rest) = match t.split_once("' ") {
        Some((f, r)) => (f.parse::<f64>().unwrap(), r),
        None => (0.0, t),
    };
    let (whole, frac) = match rest.split_once('-') {
        Some((w, f)) => (w.parse::<f64>().unwrap(), f),
        None if rest.contains('/') => (0.0, rest),
        None => (rest.parse::<f64>().unwrap(), ""),
    };
    let frac = frac.split_once('/').map(|(a, b)| a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()).unwrap_or(0.0);
    ft * 12.0 + whole + frac
}

/// A report's sheet line against the Python engine's: the same words, the coil in feet
/// and inches here and in inches (two decimals) there, the same length to a 32nd.
fn same_sheet_line(a: &str, b: &str, what: &str) {
    let split = |s: &str| {
        let (head, rest) = s.split_once(" piece(s), ").unwrap();
        let (len, tail) = rest.split_once(" of coil, ").unwrap();
        (head.to_string(), len.to_string(), tail.to_string())
    };
    let ((ha, la, ta), (hb, lb, tb)) = (split(a), split(b));
    assert_eq!((ha, ta), (hb, tb), "{what}");
    let (x, y) = (read_feet_inches(&la), lb.trim_end_matches('"').parse::<f64>().unwrap());
    assert!((x - y).abs() <= 1.0 / 32.0 + 0.005, "{what}: {la} is not {lb}");
}

fn check(name: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let gold = &gold["write_job"];
    let mut std = Standards::neutral();
    if let Some(over) = raw.get("standards") {
        std.merge(over);
    }
    let mut eng = raw.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "write_job", "port_standards"] {
        eng.shift_remove(k);
    }
    let job = Job::from_value(&Value::Object(eng)).unwrap();
    let wj = &raw["write_job"];
    let existing: Vec<String> = wj.get("existing").and_then(Value::as_array).into_iter().flatten().map(|v| v.as_str().unwrap().to_string()).collect();
    let inp = OutInputs {
        skip_failed: wj.get("skip_failed").and_then(Value::as_bool).unwrap_or(false),
        date: wj["date"].as_str().unwrap(),
        generated: wj["generated"].as_str().unwrap(),
        existing: &existing,
        templates: None,
    };
    let made = if wj.get("reprint").and_then(Value::as_bool) == Some(true) { reprint_files(&job, &std, &inp) } else { job_files(&job, &std, &inp) };
    let files = match (made, gold.get("message").and_then(Value::as_str)) {
        (Err(e), Some(w)) => return assert_eq!(e, w, "{name}: the refusal"),
        (Ok(f), None) => f,
        (got, _) => panic!("{name}: {:?} vs {gold}", got.map(|f| f.into_iter().map(|f| f.name).collect::<Vec<_>>())),
    };
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    let want: Vec<&str> = gold["written"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(names, want, "{name}: the files written");
    for (f, w) in files.iter().zip(gold["files"].as_array().unwrap()) {
        let what = format!("{name}: {}", f.name);
        assert_eq!(f.name, w["name"].as_str().unwrap(), "{what}: name");
        if let Some(objs) = w.get("pdf") {
            assert!(f.bytes.starts_with(b"%PDF-1.4\n") && f.bytes.ends_with(b"%%EOF\n"), "{what}: a whole PDF file");
            check_pdf(&pdf_objects(&f.bytes), objs, &what);
            continue;
        }
        let text = String::from_utf8(f.bytes.clone()).unwrap();
        let want = w["text"].as_str().unwrap();
        let (a_lines, b_lines): (Vec<&str>, Vec<&str>) = (text.split("\r\n").collect(), want.split("\r\n").collect());
        for (n, (a, b)) in a_lines.iter().zip(&b_lines).enumerate() {
            if f.name.ends_with("-report.txt") && b.starts_with("sheet ") && b.contains("\" of coil, ") {
                same_sheet_line(a, b, &format!("{what}: line {}", n + 1));
                continue;
            }
            assert_eq!(a, b, "{what}: line {}", n + 1);
        }
        assert_eq!(a_lines.len(), b_lines.len(), "{what}: line count");
    }
}

#[test]
fn a_job_with_items_left_out_is_written_as_the_python_engine_writes_it() {
    check("job_out_basic");
}

#[test]
fn a_recut_is_written_past_the_recuts_in_the_folder_with_the_jobs_own_labels() {
    check("job_out_recut");
}

#[test]
fn a_job_with_its_own_label_template_is_written_as_the_python_engine_writes_it() {
    check("job_out_template");
}

#[test]
fn a_job_on_a_built_in_label_template_is_written_as_the_python_engine_writes_it() {
    check("job_out_builtin");
}

#[test]
fn a_job_with_a_failing_item_is_refused_unless_told_to_skip_it() {
    check("job_out_refused");
}

#[test]
fn a_job_naming_a_label_template_nobody_has_is_refused() {
    check("job_out_no_template");
}

#[test]
fn a_job_on_a_machine_with_a_coil_line_is_written_as_the_python_engine_writes_it() {
    check("job_out_machine");
}

#[test]
fn a_job_routed_to_the_coil_line_is_written_as_the_python_engine_writes_it() {
    check("job_out_coil");
}

#[test]
fn a_job_posted_as_dxf_is_written_as_the_python_engine_writes_it() {
    check("job_out_dxf");
}

#[test]
fn reprinted_labels_are_the_jobs_own_numbered_past_the_reprints_in_the_folder() {
    check("job_out_reprint");
    check("job_out_reprint_tpl");
}

#[test]
fn a_reprint_names_what_it_cannot_print() {
    check("job_out_reprint_none");
    check("job_out_reprint_failed");
    check("job_out_reprint_piece");
}
