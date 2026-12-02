//! The command line on a whole made-up job: every sheet's program and DXF written as the
//! Python engine writes them (`\r\n` line ends on the shop PC), the report beside them,
//! and an item that cannot be cut stopping the run unless --skip-failed.

use almostcam_engine::Standards;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The job file and a standards file with the job's overrides laid on the neutral one.
fn setup(name: &str, dir: &Path) -> (PathBuf, PathBuf, Value) {
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let sp = dir.join("standards.json");
    std::fs::write(&sp, serde_json::to_string(&std.data).unwrap()).unwrap();
    (root().join(format!("tools/golden/jobs/{name}.json")), sp, gold["run"].clone())
}

fn almostcam(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(args).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
}

#[test]
fn a_whole_job_writes_every_sheet_program_and_dxf() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-run-stock");
    let (job, sp, gold) = setup("run_stock", &dir);
    let out = dir.join("out");
    let (ok, said) = almostcam(&[job.to_str().unwrap(), "--standards", sp.to_str().unwrap()]);
    assert!(!ok && said.contains("nothing was written"), "an item left out stops the run: {said}");
    assert!(!out.exists());
    let (ok, said) = almostcam(&[job.to_str().unwrap(), "--standards", sp.to_str().unwrap(), "--out", out.to_str().unwrap(), "--skip-failed"]);
    assert!(!ok, "a run with items left out exits 1: {said}");
    let progs = gold["programs"].as_array().unwrap();
    let dxfs = gold["dxfs"].as_array().unwrap();
    for (p, d) in progs.iter().zip(dxfs) {
        let file = p[0].as_str().unwrap();
        let got = std::fs::read_to_string(out.join(file)).unwrap();
        assert_eq!(got, p[1].as_str().unwrap().replace('\n', "\r\n"), "{file}");
        let dfile = file.replace(".cnc", ".dxf");
        let got = std::fs::read_to_string(out.join(&dfile)).unwrap();
        assert_eq!(got, d.as_str().unwrap().replace('\n', "\r\n"), "{dfile}");
        assert!(said.contains(file), "the sheet's program is named on the console");
    }
    let report = std::fs::read_to_string(out.join("T-970-report.txt")).unwrap();
    assert!(report.starts_with("AlmostCAM job T-970\r\n"));
    assert!(report.contains("\r\nsheet 1: 3 piece(s), 8' 4-1/2\" of coil, 81% utilisation\r\n"), "the report reads feet and inches: {report}");
    assert!(report.contains("SKIPPED - 2 item(s) NOT CUT:"));
    let skipped = std::fs::read_to_string(out.join("T-970-SKIPPED.txt")).unwrap();
    assert!(skipped.contains("  S5 [job] ") && skipped.contains("  S8 [stock] "));
    let n_files = std::fs::read_dir(&out).unwrap().count();
    assert_eq!(n_files, progs.len() * 2 + 6, "programs, sheet DXFs, report, skipped list, snapshot, the labels' two files and the nest picture");
    assert!(std::fs::read_to_string(out.join("T-970-nest.svg")).unwrap().contains(">job T-970</text>"));
}

#[test]
fn a_clean_job_exits_zero_with_feet_and_inches_on_the_console() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-run-single");
    let (job, sp, gold) = setup("run_single", &dir);
    let out = dir.join("out");
    let (ok, said) = almostcam(&[job.to_str().unwrap(), "--standards", sp.to_str().unwrap(), "--out", out.to_str().unwrap()]);
    assert!(ok, "{said}");
    assert!(said.contains("sheet 1: T-971-001.cnc - "), "{said}");
    assert!(said.contains("' "), "lengths read in feet and inches: {said}");
    // programs, sheet DXFs, report, snapshot, the labels' two files and the nest picture
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), gold["programs"].as_array().unwrap().len() * 2 + 5);
}

/// The folder the command line writes for a `job_out_*` golden: every file the job
/// writer makes (checked against the Python engine's folder in the labels crate's
/// `job_out` test), byte for byte, the nest picture, and nothing else beside the files there before.
fn writes_the_job_folder(name: &str) {
    use almostcam_labels::job_out::{OutInputs, job_files, reprint_files};
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(root().join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = raw.get("standards") {
        std.merge(over);
    }
    let mut eng = raw.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "write_job", "port_standards"] {
        eng.shift_remove(k);
    }
    let (jp, sp) = (dir.join("job.json"), dir.join("standards.json"));
    std::fs::write(&jp, serde_json::to_string(&eng).unwrap()).unwrap();
    std::fs::write(&sp, serde_json::to_string(&std.data).unwrap()).unwrap();
    let wj = &raw["write_job"];
    let existing: Vec<String> = wj.get("existing").and_then(Value::as_array).into_iter().flatten().map(|v| v.as_str().unwrap().to_string()).collect();
    for f in &existing {
        std::fs::write(dir.join("out").join(f), "x").unwrap();
    }
    let (date, now) = (wj["date"].as_str().unwrap(), wj["generated"].as_str().unwrap());
    let out = dir.join("out");
    let reprint = wj.get("reprint").and_then(Value::as_bool) == Some(true);
    let mut args = vec![jp.to_str().unwrap(), "--standards", sp.to_str().unwrap(), "--out", out.to_str().unwrap(), "--skip-failed", "--date", date, "--now", now];
    if reprint {
        args.push("--reprint");
    }
    let (_, said) = almostcam(&args);
    let job = almostcam_engine::Job::from_value(&Value::Object(eng)).unwrap();
    let inp = OutInputs { skip_failed: true, date, generated: now, existing: &existing, templates: None };
    let want = if reprint { reprint_files(&job, &std, &inp) } else { job_files(&job, &std, &inp) }.unwrap();
    let names: Vec<&str> = want.iter().map(|f| f.name.as_str()).collect();
    let gold_names: Vec<&str> = gold["write_job"]["written"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(names, gold_names, "{name}: the files the Python engine writes");
    let mut have: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    have.sort();
    let mut expect: Vec<String> = names.iter().map(|s| s.to_string()).chain(existing.iter().cloned()).collect();
    if !reprint {
        // beside the job writer's files, the nest picture (named for the job, a recut too)
        expect.push(format!("{}-nest.svg", almostcam_post::programs::job_stem(&job)));
    }
    expect.sort();
    assert_eq!(have, expect, "{name}: the folder");
    for f in &want {
        assert!(std::fs::read(out.join(&f.name)).unwrap() == f.bytes, "{name}: {} as the job writer makes it", f.name);
        assert!(said.contains(&format!("wrote {}", out.join(&f.name).display())), "{name}: {} named on the console", f.name);
    }
}

#[test]
fn the_command_line_writes_the_whole_job_folder() {
    writes_the_job_folder("job_out_basic");
}

#[test]
fn the_command_line_writes_a_recut_past_the_recuts_in_the_folder() {
    writes_the_job_folder("job_out_recut");
}

#[test]
fn the_command_line_writes_a_machine_job_with_its_coil_line_files() {
    writes_the_job_folder("job_out_machine");
}

#[test]
fn the_command_line_reprints_labels_past_the_reprints_in_the_folder() {
    writes_the_job_folder("job_out_reprint");
}

#[test]
fn the_command_line_answers_the_pages_options() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_options_shop.json")).unwrap()).unwrap();
    let mut std = Standards::neutral();
    std.merge(&raw["standards"]);
    let sp = dir.join("standards.json");
    std::fs::write(&sp, serde_json::to_string(&std.data).unwrap()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "options", "--standards", sp.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let got: Value = serde_json::from_slice(&out.stdout).unwrap();
    let want = almostcam_labels::page::options(&std, &almostcam_labels::page::PageEnv::default());
    assert_eq!(got, want, "the options as the library answers them");
    let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "standards", "--standards", sp.to_str().unwrap()]).output().unwrap();
    assert_eq!(out.stdout, std::fs::read(&sp).unwrap(), "the standards file as it is");
    let (ok, said) = almostcam(&["api", "nope"]);
    assert!(!ok && said.contains("'nope' is not an endpoint here"), "{said}");
}

#[test]
fn the_command_line_answers_the_pages_blank_as_the_python_server_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-blank");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_blank.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/page_blank.json"))).unwrap()).unwrap();
    // a cut item and a refused one, byte for byte as json.dumps wrote them
    for i in [0, 4] {
        let ip = dir.join(format!("item{i}.json"));
        std::fs::write(&ip, job["page"]["blank"][i].to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "blank", ip.to_str().unwrap()]).output().unwrap();
        let w = &gold["page"]["blank"][i];
        assert_eq!(out.status.success(), w["status"] == 200, "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), w["answer"].as_str().unwrap());
    }
    let (ok, said) = almostcam(&["api", "blank"]);
    assert!(!ok && said.contains("give the item as a JSON file"), "{said}");
}

/// A page golden's job written as a standards file the command line reads (the neutral
/// file under the job's own blocks, as the page tests build it).
fn page_standards(job: &Value, path: &Path) {
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    for k in job["standards_replace"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        std.data[k] = job["standards"].get(k).cloned().unwrap_or(serde_json::json!({}));
    }
    std::fs::write(path, serde_json::to_string(&std.data).unwrap()).unwrap();
}

#[test]
fn the_command_line_answers_the_spec_resolve_as_the_python_server_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-spec");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_spec_resolve.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/page_spec_resolve.json"))).unwrap()).unwrap();
    let sp = dir.join("standards.json");
    page_standards(&job, &sp);
    // a settled item and a refused one, byte for byte as json.dumps wrote them
    for i in [0, 11] {
        let ip = dir.join(format!("req{i}.json"));
        std::fs::write(&ip, job["page"]["spec_resolve"][i].to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "spec-resolve", ip.to_str().unwrap(), "--standards", sp.to_str().unwrap()]).output().unwrap();
        let w = &gold["page"]["spec_resolve"][i];
        assert_eq!(out.status.success(), w["status"] == 200, "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), w["answer"].as_str().unwrap());
    }
}

#[test]
fn the_command_line_answers_the_corner_designer_as_the_python_server_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-notch");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_notch_preview.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/page_notch_preview.json"))).unwrap()).unwrap();
    let sp = dir.join("standards.json");
    page_standards(&job, &sp);
    // a drawn corner and a refused key, byte for byte as json.dumps wrote them
    for i in [27, 39] {
        let ip = dir.join(format!("req{i}.json"));
        std::fs::write(&ip, job["page"]["notch_preview"][i].to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "notch-preview", ip.to_str().unwrap(), "--standards", sp.to_str().unwrap()]).output().unwrap();
        let w = &gold["page"]["notch_preview"][i];
        assert_eq!(out.status.success(), w["status"] == 200, "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), w["answer"].as_str().unwrap());
    }
}

#[test]
fn the_command_line_answers_the_split_as_the_python_server_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-split");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_split.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/page_split.json"))).unwrap()).unwrap();
    let sp = dir.join("standards.json");
    page_standards(&job, &sp);
    // a split straight and a refused item, byte for byte as json.dumps wrote them
    for i in [2, 12] {
        let ip = dir.join(format!("item{i}.json"));
        std::fs::write(&ip, job["page"]["split"][i].to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "split", ip.to_str().unwrap(), "--standards", sp.to_str().unwrap()]).output().unwrap();
        let w = &gold["page"]["split"][i];
        assert_eq!(out.status.success(), w["status"] == 200, "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), w["answer"].as_str().unwrap());
    }
}

#[test]
fn the_command_line_imports_a_table_as_the_python_server_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-import");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/page_import_table.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/page_import_table.json"))).unwrap()).unwrap();
    let sp = dir.join("standards.json");
    page_standards(&job, &sp);
    // a pasted table, a workbook and a refused source, byte for byte
    for i in [0, 19, 29] {
        let ip = dir.join(format!("req{i}.json"));
        std::fs::write(&ip, job["page"]["import_table"][i].to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["api", "import-table", ip.to_str().unwrap(), "--standards", sp.to_str().unwrap()]).output().unwrap();
        let w = &gold["page"]["import_table"][i];
        assert_eq!(out.status.success(), w["status"] == 200, "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), w["answer"].as_str().unwrap());
    }
}

#[test]
fn the_command_line_keeps_the_first_run_in_the_folder_given() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-first-run");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let r = dir.to_str().unwrap();
    let (ok, said) = almostcam(&["api", "first-run", "--root", r]);
    assert!(ok && said.starts_with("{\"pending\": true, \"done_at\": \"\", \"neutral\": true"), "{said}");
    let req = dir.join("req.json");
    std::fs::write(&req, r#"{"company": "Made-up Shop"}"#).unwrap();
    let (ok, said) = almostcam(&["api", "first-run", req.to_str().unwrap(), "--root", r]);
    assert!(ok && said.contains("\"company\": \"Made-up Shop\"") && said.contains("\"pending\": false"), "{said}");
    let marker: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("first-run.json")).unwrap()).unwrap();
    assert_eq!(marker["done"], true);
    let (ok, said) = almostcam(&["api", "first-cut-checklist"]);
    assert!(ok && said.starts_with("# AlmostCAM first-cut checklist"), "{said}");
    assert_eq!(said, almostcam_labels::first_run::checklist_markdown(&Standards::neutral().data));
}

#[test]
fn the_command_line_writes_the_diagnostics_package_in_the_folder_given() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-diagnostics");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (ok, said) = almostcam(&["api", "diagnostics", "--root", dir.to_str().unwrap()]);
    assert!(ok && said.contains("\"file\": \"almostcam-diagnostics-"), "{said}");
    let zip = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let parts = almostcam_labels::xlsx::zip_members(&std::fs::read(zip).unwrap()).unwrap();
    let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["versions.json", "platform.json", "options.json", "README.txt"]);
    let (ok, said) = almostcam(&["api", "diagnostics"]);
    assert!(!ok && said.contains("--root"), "{said}");
}

#[test]
fn the_command_line_saves_the_standards_as_the_page_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-api-save");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sp = dir.join("standards.json");
    std::fs::write(&sp, almostcam_engine::standards::NEUTRAL).unwrap();
    let mut new: Value = serde_json::from_str(almostcam_engine::standards::NEUTRAL).unwrap();
    new["cam"]["part_gap"] = serde_json::json!(0.3125);
    let np = dir.join("new.json");
    std::fs::write(&np, new.to_string()).unwrap();
    let (ok, said) = almostcam(&["api", "save-standards", np.to_str().unwrap(), "--standards", sp.to_str().unwrap()]);
    assert!(ok && said.trim() == "{\"ok\": true}", "{said}");
    assert_eq!(std::fs::read_to_string(&sp).unwrap(), almostcam_labels::standards_save::standards_text(&new));
    assert_eq!(std::fs::read_to_string(dir.join("standards.json.bak")).unwrap(), almostcam_engine::standards::NEUTRAL);
    // a refusal writes nothing
    new["cam"]["part_gap"] = serde_json::json!(-1);
    std::fs::write(&np, new.to_string()).unwrap();
    let before = std::fs::read_to_string(&sp).unwrap();
    let (ok, said) = almostcam(&["api", "save-standards", np.to_str().unwrap(), "--standards", sp.to_str().unwrap()]);
    assert!(!ok && said.contains("cam.part_gap: -1 is not a size"), "{said}");
    assert_eq!(std::fs::read_to_string(&sp).unwrap(), before);
}

#[test]
fn the_command_line_keeps_the_stores_in_the_folder_given() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-store");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.join("jobs");
    let r = root.to_str().unwrap();
    let doc = dir.join("doc.json");
    std::fs::write(&doc, r#"{"job": "1001", "items": [{"type": "straight_rect", "width": 20, "depth": 12, "length": 48}]}"#).unwrap();
    let (ok, said) = almostcam(&["store", "jobs", "save", "Annex", doc.to_str().unwrap(), "--root", r]);
    assert!(ok && said.contains("\"file\": \"Annex.job.json\""), "{said}");
    let (ok, said) = almostcam(&["store", "jobs", "save", "annex", doc.to_str().unwrap(), "--root", r]);
    assert!(!ok && said.contains("already saved") && said.contains("\"kind\": \"exists\""), "{said}");
    let (ok, said) = almostcam(&["store", "jobs", "list", "--root", r]);
    assert!(ok && said.contains("\"items\": 1"), "{said}");
    let rem = dir.join("rem.json");
    std::fs::write(&rem, r#"{"w": 24, "len": 36}"#).unwrap();
    let (ok, said) = almostcam(&["store", "remnants", "save", rem.to_str().unwrap(), "--root", r]);
    assert!(ok && said.contains("\"open\": 1"), "{said}");
    let val = dir.join("v.json");
    std::fs::write(&val, r#""m""#).unwrap();
    let (ok, said) = almostcam(&["store", "prefs", "set", "fit_density", val.to_str().unwrap(), "--root", r]);
    assert!(ok && said.contains("\"fit_density\": \"M\""), "{said}");
    let (ok, said) = almostcam(&["store", "jobs", "delete", "Annex", "--root", r]);
    assert!(ok && said.contains("_deleted"), "{said}");
    assert!(root.join("_remnants.json").is_file() && root.join("_ui_prefs.json").is_file() && !root.join("Annex.job.json").exists());
}

/// A GET on the server: (status, body).
fn http_get(port: u16, path: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    let status = t.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, t.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default())
}

/// Start the server as the hub starts it, read its ready line: (the process, its port).
fn start(args: &[&str], dir: &Path) -> (std::process::Child, u16) {
    use std::io::BufRead;
    let mut child = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(args).current_dir(dir).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    assert!(line.starts_with("AlmostCAM ") && line.contains(" running at http://127.0.0.1:"), "the ready line: {line}");
    let port = line.split("127.0.0.1:").nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap();
    (child, port)
}

#[test]
fn the_server_starts_as_the_hub_starts_it_and_stops_when_stopped() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-serve");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    std::fs::write(dir.join("ui").join("index.html"), "<!doctype html><title>made-up</title>").unwrap();
    // `serve`, the program folder the one it is started in
    let (mut child, port) = start(&["serve", "--port", "0", "--no-browser"], &dir);
    assert_eq!(http_get(port, "/api/options").0, 200, "the hub's handshake: /api/options answers");
    assert_eq!(http_get(port, "/"), (200, "<!doctype html><title>made-up</title>".to_string()), "the page");
    // a second server on the same port is refused, in words, and stops
    let out = Command::new(env!("CARGO_BIN_EXE_almostcam")).args(["serve", "--port", &port.to_string(), "--no-browser"]).current_dir(&dir).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains(&format!("could not take port {port}")), "a taken port");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err(), "stopped: the port is free");
    assert!(dir.join("logs").join("almostcam.log").is_file(), "the log beside the data");
    // the classic server's own command line (what the hub starts its carried program with)
    let (mut child, port) = start(&["--port", "0", "--no-browser"], &dir);
    assert_eq!(http_get(port, "/api/nothing").0, 404);
    child.kill().unwrap();
    child.wait().unwrap();
}

/// The started program reads the machine's zone (on Unix the `TZ` variable pins it): the
/// log's lines are in local time, as the classic program's.
#[cfg(unix)]
#[test]
fn the_server_writes_local_time_in_the_zone_it_runs_in() {
    use std::io::BufRead;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-serve-tz");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    std::fs::write(dir.join("ui").join("index.html"), "<!doctype html><title>made-up</title>").unwrap();
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    // POSIX: "XYZ+9" is nine hours WEST of UTC
    for (tz, east) in [("XYZ+9", -9 * 3600), ("XYZ-13", 13 * 3600)] {
        let _ = std::fs::remove_dir_all(dir.join("logs"));
        let mut child = Command::new(env!("CARGO_BIN_EXE_almostcam"))
            .args(["serve", "--port", "0", "--no-browser"])
            .current_dir(&dir)
            .env("TZ", tz)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        let port: u16 = line.split("127.0.0.1:").nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap();
        let t0 = now();
        assert_eq!(http_get(port, "/api/options").0, 200);
        let t1 = now();
        child.kill().unwrap();
        child.wait().unwrap();
        let log = std::fs::read_to_string(dir.join("logs").join("almostcam.log")).unwrap();
        let got = log.lines().find(|l| l.contains("GET /api/options")).unwrap();
        let minute = |t: i64| almostcam_labels::local_time::log_stamp_at(t, 0, east)[..16].to_string();
        assert!(got.starts_with(&minute(t0)) || got.starts_with(&minute(t1)), "TZ={tz}: {got}");
    }
}
