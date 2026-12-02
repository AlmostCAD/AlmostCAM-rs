//! The piece labels of a whole job run against the Python engine's (golden `labels`):
//! every record field, and the label printer's text byte for byte.

use almostcam_engine::{Job, Standards, run_job};
use almostcam_labels::records::label_records;
use almostcam_labels::label_pdf::label_objects;
use almostcam_labels::pdf::Obj;
use almostcam_labels::zpl::write_zpl;
use almostcam_post::programs::job_programs;
use serde_json::Value;

/// The job, its standards, the run's skip switch and the Python engine's dump.
pub fn load(name: &str) -> (Job, Standards, bool, Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/labels/tests/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let skip = job["run"].get("skip_failed").and_then(Value::as_bool).unwrap_or(false);
    let mut eng = job.as_object().unwrap().clone();
    for k in ["standards", "run", "dxf", "nest", "labels"] {
        eng.remove(k);
    }
    (Job::from_value(&Value::Object(eng)).unwrap(), std, skip, gold["run"].clone(), job)
}

#[test]
fn piece_labels_match_the_python_engine() {
    let (job, std, skip, gold, raw) = load("labels");
    let run = run_job(&job, &std, skip).unwrap();
    let (progs, _) = job_programs(&job, &std, &run).unwrap();
    let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
    let date = raw["labels"]["date"].as_str().unwrap();
    let recs = label_records(&job, &run, &names, &std, date).unwrap();
    let want = gold["labels"].as_array().unwrap();
    assert_eq!(recs.len(), want.len(), "label count");
    for (i, (r, w)) in recs.iter().zip(want).enumerate() {
        let w = w.as_object().unwrap();
        let mut keys: Vec<&String> = r.keys().chain(w.keys()).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            assert_eq!(r.get(k), w.get(k), "label {} ({}): field '{k}'", i + 1, w["piece"]);
        }
    }
    assert_eq!(write_zpl(&recs), gold["zpl"].as_str().unwrap(), "the label printer's text");
    check_pdf(&label_objects(&recs).unwrap(), &gold["pdf"], "label PDF");
    let bytes = almostcam_labels::label_pdf::write_pdf(&recs).unwrap();
    assert!(bytes.starts_with(b"%PDF-1.4\n") && bytes.ends_with(b"%%EOF\n"), "a whole PDF file");
}

#[test]
fn designed_labels_match_the_python_engine() {
    use almostcam_labels::designer::{builtin, pdf_objects, sample_record, validate, write_zpl};
    let (job, std, skip, gold, raw) = load("labels");
    let run = run_job(&job, &std, skip).unwrap();
    let (progs, _) = job_programs(&job, &std, &run).unwrap();
    let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
    let recs = label_records(&job, &run, &names, &std, raw["labels"]["date"].as_str().unwrap()).unwrap();
    let jc = recs.iter().find_map(|r| r.get("job_color").and_then(Value::as_str).map(str::to_string));
    let some = vec![recs[0].clone(), sample_record()];
    let tpls: Vec<Value> = builtin().into_iter().chain(raw["labels"]["templates"].as_array().unwrap().iter().cloned()).collect();
    let want = gold["designer"].as_array().unwrap();
    assert_eq!(tpls.len(), want.len(), "template count");
    for (i, (t, w)) in tpls.iter().zip(want).enumerate() {
        let what = format!("template {}", i + 1);
        match (validate(t), w.get("error").and_then(Value::as_str)) {
            (Err(e), Some(we)) => assert_eq!(e, we, "{what}: refusal"),
            (Ok(v), None) => {
                assert_eq!(v.to_value(), w["template"], "{what}: as stored");
                check_pdf(&pdf_objects(&some, &v, jc.as_deref()).unwrap(), &w["pdf"], &format!("{what} PDF"));
                assert_eq!(write_zpl(&some, &v), w["zpl"].as_str().unwrap(), "{what}: the label printer's text");
            }
            (got, _) => panic!("{what}: {got:?} vs {w:?}"),
        }
    }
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

/// A report golden's job run whole: the job, its standards, the run, each sheet's
/// program name and feed, the job file and the Python engine's dump.
fn report_run(name: &str) -> (Job, Standards, almostcam_engine::JobRun, Vec<String>, Vec<f64>, Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    std.merge(&raw["standards"]);
    let mut eng = raw.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "run", "report", "pack"] {
        eng.remove(k);
    }
    let job = Job::from_value(&Value::Object(eng)).unwrap();
    let run = run_job(&job, &std, true).unwrap();
    let (progs, _) = job_programs(&job, &std, &run).unwrap();
    let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
    let feeds: Vec<f64> = run
        .sheets
        .iter()
        .map(|sh| {
            let (m, g) = sh.stock.clone().unwrap();
            almostcam_post::programs::post_for(&job, &std, &g, &m).unwrap().feed()
        })
        .collect();
    (job, std, run, names, feeds, raw, gold)
}

#[test]
fn the_report_pack_matches_the_python_engine() {
    use almostcam_labels::report_pack::{PACK_KINDS, build, csv_text_of, list, pdf_doc, report, write};
    use almostcam_labels::reports::ReportInputs;
    let (job, std, run, names, feeds, raw, gold) = report_run("pack");
    let gold = &gold["run"];
    let r = &raw["report"];
    let inp = ReportInputs { programs: &names, feeds: &feeds, date: r["date"].as_str().unwrap(), time: r["time"].as_str().unwrap(), version: r["version"].as_str().unwrap() };
    let m = build(&job.doc, &std, &run, &inp);
    for k in PACK_KINDS {
        let (a, b) = (csv_text_of(&m, k).unwrap(), gold["pack_csv"][k].as_str().unwrap().to_string());
        for (n, (x, y)) in a.split("\r\n").zip(b.split("\r\n")).enumerate() {
            assert_eq!(x, y, "{k} CSV line {}", n + 1);
        }
        assert_eq!(a, b, "{k} CSV");
    }
    let (doc, footer) = pdf_doc(&m, &PACK_KINDS).unwrap();
    check_pdf(&doc.objects(Some(&footer)), &gold["pack_pdf"], "pack PDF");
    let (doc, footer) = pdf_doc(&m, &["vanes"]).unwrap();
    check_pdf(&doc.objects(Some(&footer)), &gold["pack_vanes_pdf"], "vanes PDF");
    let csv = write(&m, "pack", "csv").unwrap();
    let want: Vec<&str> = PACK_KINDS.iter().map(|k| gold["pack_csv"][k].as_str().unwrap()).collect();
    assert_eq!(csv.file, "P-207-pack.csv");
    assert_eq!(csv.bytes, [&b"\xef\xbb\xbf"[..], want.join("\r\n").as_bytes()].concat(), "the pack's CSV file");
    let pdf = write(&m, "fitting_weight", "pdf").unwrap();
    assert_eq!((pdf.file.as_str(), pdf.pages), ("P-207-fitting-weight.pdf", Some(1)));
    assert_eq!(write(&m, "shop_ticket", "pdf").unwrap_err(), "report kind must be one of shop_ticket, cut_list, sheet_cut_list, fitting_count, fitting_weight, metal_by_gauge, reinforcing, vanes, bought_out, change_order, pack, not 'shop_ticket'");
    assert_eq!(list(&m, "vanes").unwrap().rows.len(), 5, "five items with vanes");
    let t = report(&job.doc, &std, &run, &inp, "cut_list", "csv").unwrap();
    assert_eq!(t.file, "P-207-cut-list.csv");
}

#[test]
fn the_shop_ticket_and_cut_list_match_the_python_engine() {
    use almostcam_labels::reports::{ReportInputs, build_model, cut_list_csv, shop_ticket_csv};
    let (job, std, run, names, feeds, raw, gold) = report_run("report");
    let gold = &gold["run"];
    let r = &raw["report"];
    let inp = ReportInputs { programs: &names, feeds: &feeds, date: r["date"].as_str().unwrap(), time: r["time"].as_str().unwrap(), version: r["version"].as_str().unwrap() };
    let m = build_model(&job.doc, &std, &run, &inp);
    let want = &gold["report"];
    let mut keys: Vec<&String> = m.as_object().unwrap().keys().chain(want.as_object().unwrap().keys()).collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        assert!(same(&m[k.as_str()], &want[k.as_str()]), "model '{k}'\n{}\nvs\n{}", m[k.as_str()], want[k.as_str()]);
    }
    let lines = |a: &str, b: &str, what: &str| {
        for (n, (x, y)) in a.split("\r\n").zip(b.split("\r\n")).enumerate() {
            assert_eq!(x, y, "{what} line {}", n + 1);
        }
        assert_eq!(a, b, "{what}");
    };
    lines(&shop_ticket_csv(&m), gold["shop_ticket_csv"].as_str().unwrap(), "shop ticket CSV");
    lines(&cut_list_csv(&m), gold["cut_list_csv"].as_str().unwrap(), "cut list CSV");
    use almostcam_labels::report_pdf::{check_kind, cut_list_objects, shop_ticket_objects, write_report, write_report_to};
    check_pdf(&shop_ticket_objects(&m), &gold["shop_ticket_pdf"], "shop ticket PDF");
    check_pdf(&cut_list_objects(&m), &gold["cut_list_pdf"], "cut list PDF");
    let pdf = write_report(&m, "shop_ticket", "pdf").unwrap();
    assert_eq!((pdf.file.as_str(), pdf.pages), ("R-891-shop-ticket.pdf", Some(4)));
    assert!(pdf.bytes.starts_with(b"%PDF-1.4\n") && pdf.bytes.ends_with(b"%%EOF\n"), "a whole PDF file");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("reports");
    let csv = write_report_to(&m, "cut_list", "csv", &dir).unwrap();
    assert_eq!((csv.file.as_str(), csv.pages), ("R-891-cut-list.csv", None));
    assert_eq!(std::fs::read(dir.join(&csv.file)).unwrap(), [&b"\xef\xbb\xbf"[..], gold["cut_list_csv"].as_str().unwrap().as_bytes()].concat());
    assert_eq!(check_kind("labels", "pdf").unwrap_err(), "report kind must be one of shop_ticket, cut_list, sheet_cut_list, fitting_count, fitting_weight, metal_by_gauge, reinforcing, vanes, bought_out, change_order, pack, not 'labels'");
    assert_eq!(check_kind("pack", "xlsx").unwrap_err(), "report format must be pdf or csv, not 'xlsx'");
}

/// Numbers to 1e-7, everything else exactly.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-7,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// Numbers to 1e-7, everything else exactly.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            (x - y).abs() <= 1e-7 * x.abs().max(y.abs()).max(1.0)
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_value(v, w))),
        _ => a == b,
    }
}

#[test]
fn the_coil_lines_own_files_match_the_python_engine() {
    use almostcam_labels::coil_line::{batches, coil_line_rows, csv_text, files, job_text, label_objects, label_records, summary, write_label_zpl};
    for (name, n_rows) in [("run_coil_files", 8), ("run_coil_sheets", 4)] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
        let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
        let gold = &gold["run"];
        let mut std = Standards::neutral();
        std.merge(&raw["standards"]);
        let mut eng = raw.as_object().unwrap().clone();
        for k in ["standards", "run"] {
            eng.remove(k);
        }
        let skip = raw["run"].get("skip_failed").and_then(Value::as_bool).unwrap_or(false);
        let job = Job::from_value(&Value::Object(eng)).unwrap();
        let run = run_job(&job, &std, skip).unwrap();
        let (progs, _) = job_programs(&job, &std, &run).unwrap();
        let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
        let rows = coil_line_rows(&run, &names, &std).unwrap();
        assert_eq!(rows.len(), n_rows, "{name}: rows");
        let got_rows: Vec<Value> = rows
            .iter()
            .map(|r| {
                serde_json::json!({"kind": r.kind, "material": r.material, "gauge": r.gauge, "width": r.width, "length": r.length, "ref": r.reference,
                    "item": r.item, "piece": r.piece, "size": r.size, "scope": r.scope, "note": r.note, "seq": r.seq})
            })
            .collect();
        for (k, (g, w)) in got_rows.iter().zip(gold["coil_rows"].as_array().unwrap()).enumerate() {
            assert!(same_value(g, w), "{name}: row {k}\n{g}\nvs\n{w}");
        }
        let got_b: Vec<Value> = batches(&rows)
            .iter()
            .map(|b| {
                let cuts: Vec<Value> = b
                    .cuts
                    .iter()
                    .map(|c| serde_json::json!({"length": c.length, "qty": c.qty, "refs": c.refs, "scope": c.scope.iter().map(|(k, v)| (k.clone(), Value::from(v.clone()))).collect::<serde_json::Map<_, _>>()}))
                    .collect();
                serde_json::json!({"material": b.material, "gauge": b.gauge, "width": b.width, "cuts": cuts})
            })
            .collect();
        assert!(same_value(&Value::Array(got_b.clone()), &gold["coil_batches"]), "{name}: batches\n{got_b:?}\nvs\n{}", gold["coil_batches"]);
        assert_eq!(csv_text(&rows), gold["coil_csv"].as_str().unwrap(), "{name}: CSV");
        assert_eq!(job_text(&job, &rows), gold["coil_txt"].as_str().unwrap(), "{name}: the line's job file");
        let recs = label_records(&job, &rows, &std);
        assert_eq!(Value::from(recs.iter().map(|r| Value::Object(r.clone())).collect::<Vec<_>>()), gold["coil_labels"], "{name}: label records");
        assert_eq!(write_label_zpl(&recs), gold["coil_zpl"].as_str().unwrap(), "{name}: label printer text");
        check_pdf(&label_objects(&recs).unwrap(), &gold["coil_pdf"], name);
        assert!(same_value(&summary(&rows), &gold["coil_summary"]), "{name}: summary");
        let fs = files(&job, &run, &names, &std, "X").unwrap();
        assert_eq!(fs.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["X-coil.csv", "X-coil.txt", "X-coil-labels.pdf", "X-coil-labels.zpl"]);
        assert!(fs[0].1.starts_with(&[0xef, 0xbb, 0xbf]), "the CSV starts with the BOM");
    }
}
