//! almostcam <job.json> [--standards <file>] [--out <folder>] [--skip-failed] [--dxf <folder>]
//!
//! Reads a job (the items file), cuts every item, nests the pieces one gauge and one
//! material per sheet, and says what it made: each item's pieces, each sheet's stock and
//! length of coil (feet and inches), and the notes. With `--out` it writes the job's
//! folder as the shop's program writes it (`labels::job_out`): the as-cut snapshot
//! `<job>-job.json`, every sheet's program (`<job>-001.cnc` ...) and its DXF, the piece
//! labels (`<job>-labels.pdf` and the label printer's `<job>-labels.zpl`, on the job's
//! label template when it names one - `--templates` is the folder of the shop's own), the
//! coil line's files and `<job>-report.txt`. A job with `only` is a recut, written as
//! `<job>-RC<n>-...` past the recuts already in the folder. An item that cannot be cut
//! stops the run unless `--skip-failed`, which cuts the rest and lists what was left out in
//! the report, in `<job>-SKIPPED.txt`, in the snapshot and on a NOT CUT label. `--date`
//! is the day the labels print (mm/dd/yyyy, today's local date when not given) and `--now`
//! the snapshot's time (yyyy-mm-ddThh:mm:ss, now when not given). `--reprint` with `--out` writes
//! only the labels of the pieces the job's `only` names (`<job>-labels-RP<n>.pdf` and
//! `.zpl`, the job's own labels, past the reprints in the folder). `--dxf` also writes one DXF per
//! item (its flat patterns side by side).
//!
//! `almostcam serve [--port N] [--root <folder>] [--no-browser] ...` runs the classic
//! page's server on 127.0.0.1 (`almostcam_server`): the page's files from the program
//! folder and every endpoint the page calls. `almostcam --port N --no-browser` (the
//! classic server's own command line) does the same.
//!
//! `almostcam store <jobs | remnants | prefs | labels> <call> --root <folder>` keeps the
//! program's stores (saved jobs, remnants, the page's choices, label templates) in the
//! folder given.
//!
//! `almostcam api <endpoint>` prints the page's own data as the program's UI server
//! answers it (JSON): `options`, `standards`, `fittings` (the catalogue), `spec-resolve <request.json>` (what the spec engine settles
//! for an item), `notch-preview <request.json>` (what the corner designer draws for a
//! connector), `split <item.json>` (the panels an oversize straight would be cut in),
//! `import-table <request.json>` (a takeoff table read into checked items),
//! `dxf-parse <request.json | file.dxf>` (a DXF file read into custom parts),
//! `mesh <item.json>` (one item's 3D mesh),
//! `first-cut-checklist` (the printable checklist of the VERIFY numbers), `first-run
//! [<request.json>] --root <folder>` (the guided first run; a request {done, company}
//! writes the marker in the folder), `diagnostics --root <folder> [--logs <folder>]`
//! (the diagnostics zip written in the folder), `blank <item.json>` (one item's pieces; `-`
//! reads the item from standard input), `save-standards <new.json> --standards <file>`
//! (the shop's SAVE & LOCK: checked, then written over the file, the old one kept as
//! `<file>.bak`).

use almostcam_engine::run::{items_failed_message, run_job};
use almostcam_engine::{Job, Standards, blanks_for_item};
use almostcam_engine::run::parse_only;
use almostcam_labels::job_out::{OutInputs, feet_inches, job_files_of_run, recut_base, reprint_files, utc_now_iso};
use almostcam_post::programs::{job_programs_named, job_stem};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "almostcam <job.json> [--standards <shop standards.json>] [--out <folder>] [--skip-failed] [--templates <folder>] [--date <mm/dd/yyyy>] [--now <yyyy-mm-ddThh:mm:ss>] [--reprint] [--dxf <folder>]";

fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

struct Args {
    job: String,
    standards: Option<String>,
    out: Option<String>,
    dxf: Option<String>,
    templates: Option<String>,
    date: Option<String>,
    now: Option<String>,
    skip_failed: bool,
    reprint: bool,
}

fn args() -> Result<Option<Args>, String> {
    let mut a = Args { job: String::new(), standards: None, out: None, dxf: None, templates: None, date: None, now: None, skip_failed: false, reprint: false };
    let mut it = std::env::args().skip(1);
    while let Some(s) = it.next() {
        match s.as_str() {
            "--standards" => a.standards = Some(it.next().ok_or("--standards needs a file")?),
            "--out" => a.out = Some(it.next().ok_or("--out needs a folder")?),
            "--dxf" => a.dxf = Some(it.next().ok_or("--dxf needs a folder")?),
            "--templates" => a.templates = Some(it.next().ok_or("--templates needs a folder")?),
            "--date" => a.date = Some(it.next().ok_or("--date needs a day (mm/dd/yyyy)")?),
            "--now" => a.now = Some(it.next().ok_or("--now needs a time (yyyy-mm-ddThh:mm:ss)")?),
            "--skip-failed" => a.skip_failed = true,
            "--reprint" => a.reprint = true,
            "-h" | "--help" => return Ok(None),
            o if o.starts_with("--") => return Err(format!("{o} is not an option - {USAGE}")),
            _ => a.job = s,
        }
    }
    if a.job.is_empty() {
        return Err(format!("give a job file: {USAGE}"));
    }
    Ok(Some(a))
}

fn run() -> Result<bool, String> {
    let Some(a) = args()? else {
        println!("{USAGE}");
        return Ok(true);
    };
    let std = match &a.standards {
        Some(p) => std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| Standards::from_json(&t)).map_err(|e| format!("{p}: {e}"))?,
        None => Standards::neutral(),
    };
    let job = std::fs::read_to_string(&a.job).map_err(|e| e.to_string()).and_then(|t| Job::from_json(&t).map_err(|e| e.message)).map_err(|e| format!("{}: {e}", a.job))?;
    let run = run_job(&job, &std, true).map_err(|e| e.message)?;
    for e in &run.item_errors {
        println!("{}: NOT CUT - {}", e.name, e.message);
    }
    if !run.item_errors.is_empty() && !a.skip_failed && !a.reprint {
        return Err(format!(
            "{} - nothing was written; fix them, or run with --skip-failed to cut the rest",
            items_failed_message(&run.item_errors, job.items.len())
        ));
    }
    // the files already in the job's folder (a recut is numbered past them)
    let existing: Vec<String> = match &a.out {
        Some(dir) => std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().and_then(|e| e.file_name().into_string().ok())).collect()).unwrap_or_default(),
        None => Vec::new(),
    };
    let stem = job_stem(&job);
    let base = match parse_only(job.doc.get("only")).map_err(|e| e.message)? {
        Some(_) => recut_base(&existing, &stem, "RC"),
        None => stem,
    };
    let (progs, post_notes, _) = job_programs_named(&job, &std, &run, Some(&base))?;
    for (i, (sh, (file, _))) in run.sheets.iter().zip(&progs).enumerate() {
        let stock = sh.stock.as_ref().map(|(m, g)| format!("{g} ga {}", m.replace('_', " "))).unwrap_or_default();
        let from = sh.remnant.as_ref().map(|r| format!(", from remnant {}", r.id)).unwrap_or_default();
        println!("sheet {}: {file} - {} piece(s), {} of coil, {stock}{from}", i + 1, sh.placements.len(), feet_inches(sh.separation_x));
        for p in &sh.placements {
            let (w, h) = p.blank.size();
            println!("  {}  {} x {}", p.blank.name, feet_inches(w), feet_inches(h));
        }
    }
    let mut said = std::collections::HashSet::new();
    for n in run.notes.iter().chain(&post_notes).filter(|n| n.starts_with("WARNING") || n.starts_with("CLEANUP") || n.starts_with("NOT CUT")) {
        if said.insert(n.as_str()) {
            println!("{n}");
        }
    }
    if let Some(dir) = &a.out {
        let dir = Path::new(dir);
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let (today, now) = (almostcam_labels::local_time::today(), utc_now_iso());
        let inp = OutInputs {
            skip_failed: true,
            date: a.date.as_deref().unwrap_or(&today),
            generated: a.now.as_deref().unwrap_or(&now),
            existing: &existing,
            templates: a.templates.as_deref().map(Path::new),
        };
        let files = if a.reprint { reprint_files(&job, &std, &inp)? } else { job_files_of_run(&job, &std, &run, &inp)? };
        for f in files {
            let path = dir.join(&f.name);
            std::fs::write(&path, &f.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("wrote {}", path.display());
        }
        if !a.reprint {
            // the nest picture a person checks the nest by (it is not cut from)
            let name = job.doc.get("job").map_or_else(|| "0000".to_string(), almostcam_engine::pipeline::py_str);
            let pic = almostcam_engine::nest_picture::picture(&run.sheets, run.coil_width, Some(&format!("job {name}")));
            let path = dir.join(format!("{}-nest.svg", job_stem(&job)));
            std::fs::write(&path, pic.to_svg()).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("wrote {}", path.display());
        }
    }
    if let Some(dir) = &a.dxf {
        std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
        for (i, item) in job.items.iter().enumerate() {
            let mut item = item.clone();
            if item.get("name").and_then(|v| v.as_str()).is_none_or(|s| s.trim().is_empty()) {
                item.insert("name".into(), almostcam_engine::job::default_item_name(i).into());
            }
            let name = item["name"].as_str().unwrap_or("").to_string();
            if let Ok(out) = blanks_for_item(&item, &std) {
                let path = Path::new(dir).join(format!("{}.dxf", safe(&name)));
                std::fs::write(&path, almostcam_dxf::write_pattern(&out.blanks)).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }
    Ok(run.item_errors.is_empty())
}

/// `almostcam api <endpoint> [--standards <file>]`: the page's own data, the JSON the
/// program's UI server answers (`labels::page`).
fn api(rest: &[String]) -> Result<(), String> {
    const API_USAGE: &str = "almostcam api <options | standards | fittings | blank <item.json | -> | save-standards <new standards.json | -> | spec-resolve <request.json | -> | notch-preview <request.json | -> | split <item.json | -> | import-table <request.json | -> | dxf-parse <request.json | file.dxf | -> | mesh <item.json | -> | first-cut-checklist | first-run [<request.json | ->] --root <program folder> | diagnostics --root <out folder> [--logs <log folder>]> [--standards <shop standards.json>]";
    let mut endpoint = None;
    let mut standards = None;
    let mut root = None;
    let mut logs = None;
    let mut args = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--standards" => standards = Some(it.next().ok_or("--standards needs a file")?.clone()),
            "--root" => root = Some(it.next().ok_or("--root needs a folder")?.clone()),
            "--logs" => logs = Some(it.next().ok_or("--logs needs a folder")?.clone()),
            "-h" | "--help" => {
                println!("{API_USAGE}");
                return Ok(());
            }
            o if o.starts_with("--") => return Err(format!("{o} is not an option - {API_USAGE}")),
            o if endpoint.is_none() => endpoint = Some(o.to_string()),
            o => args.push(o.to_string()),
        }
    }
    // a request body: a JSON file, or "-" for standard input
    let body = |what: &str| -> Result<serde_json::Value, String> {
        let src = args.first().ok_or_else(|| format!("give the {what} as a JSON file (or - to read it from standard input) - {API_USAGE}"))?;
        let text = if src == "-" {
            let mut t = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut t).map_err(|e| e.to_string())?;
            t
        } else {
            std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?
        };
        serde_json::from_str(&text).map_err(|e| format!("{src}: {e}"))
    };
    if endpoint.as_deref() == Some("save-standards") {
        // SAVE & LOCK: the new file checked against the one in use, then written over it
        // (the old one kept as <name>.bak); a refusal writes nothing
        let path = standards.as_ref().ok_or_else(|| format!("name the standards file to save over with --standards - {API_USAGE}"))?;
        let (status, answer) = almostcam_labels::standards_save::save_answer(&body("new standards")?, Path::new(path));
        println!("{}", almostcam_engine::pyjson::dumps(&answer));
        return if status == 200 { Ok(()) } else { Err(format!("refused ({status})")) };
    }
    let text = match &standards {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?,
        None => almostcam_engine::standards::NEUTRAL.to_string(),
    };
    let std = Standards::from_json(&text)?;
    match endpoint.as_deref() {
        Some("options") => {
            println!("{}", almostcam_engine::pyjson::dumps(&almostcam_labels::page::options(&std, &almostcam_labels::page::PageEnv::default())));
        }
        // what the spec engine settles for one item (and why)
        Some("spec-resolve") => {
            let (status, answer) = almostcam_labels::page::spec_resolve(&body("request {item, job?}")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        // the diagnostics zip: logs, versions, platform, standards, options (no licence)
        Some("diagnostics") => {
            use almostcam_labels::diagnostics;
            let dir = root.as_ref().ok_or_else(|| format!("name the folder to write the package in with --root - {API_USAGE}"))?;
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            let utc = almostcam_labels::job_out::iso_of_unix(secs);
            let stamp: String = utc.chars().filter(|c| c.is_ascii_digit() || *c == 'T').collect::<String>().replace('T', "-");
            let profile = match &standards {
                Some(p) => (Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), false),
                None => ("neutral".to_string(), true),
            };
            let versions = diagnostics::versions_info(env!("CARGO_PKG_VERSION"), &utc, Some((&profile.0, profile.1)));
            let options = almostcam_labels::page::options(&std, &almostcam_labels::page::PageEnv::default());
            let sp = standards.as_deref().map(Path::new).unwrap_or(Path::new(""));
            let path = diagnostics::build(Path::new(dir), &options, sp, logs.as_deref().map(Path::new), &stamp, &versions)?;
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            println!("{}", almostcam_engine::pyjson::dumps(&serde_json::json!({"file": name, "size": size, "out_dir": dir})));
        }
        // the printable first-cut checklist of the standards in use
        Some("first-cut-checklist") => print!("{}", almostcam_labels::first_run::checklist_markdown(&std.data)),
        // the guided first run (offered while the program cuts on the neutral standards);
        // a request {done, company} writes the marker in the program's folder
        Some("first-run") => {
            use almostcam_labels::first_run;
            let dir = root.as_ref().ok_or_else(|| format!("name the program's folder with --root - {API_USAGE}"))?;
            let dir = Path::new(dir);
            let neutral = standards.is_none();
            if args.is_empty() {
                println!("{}", almostcam_engine::pyjson::dumps(&first_run::first_run_payload(&std.data, dir, neutral)));
            } else {
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
                let now = almostcam_labels::job_out::iso_of_unix(secs).replace('Z', "+00:00");
                let (status, answer) = first_run::post_first_run(&body("request {done?, company?}")?, &std.data, dir, neutral, &now);
                println!("{}", almostcam_engine::pyjson::dumps(&answer));
                if status != 200 {
                    return Err(format!("refused ({status})"));
                }
            }
        }
        // one item's 3D mesh (triangles in inches, each with its normal and piece)
        Some("mesh") => {
            let (status, answer) = almostcam_labels::page::mesh(&body("item")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        // a DXF file read into custom parts: a request {text | b64, units?, layers?}, or
        // the .dxf file itself (its units read from the file)
        Some("dxf-parse") => {
            let req = match args.first() {
                Some(f) if f.to_ascii_lowercase().ends_with(".dxf") => {
                    let data = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
                    serde_json::json!({"b64": almostcam_labels::png::b64encode(&data)})
                }
                _ => body("request {text | b64, units?, layers?} (or the .dxf file)")?,
            };
            let (status, answer) = almostcam_labels::page::dxf_parse(&req, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        // a takeoff table (text, JSON rows or an .xlsx as base64) read into checked items
        Some("import-table") => {
            let (status, answer) = almostcam_labels::page::import_table(&body("request {text | xlsx_b64 | json, ...}")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        // the split the takeoff would put in an oversize straight's place
        Some("split") => {
            let (status, answer) = almostcam_labels::page::split(&body("item")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        // what the corner designer draws for one connector
        Some("notch-preview") => {
            let (status, answer) = almostcam_labels::page::notch_preview(&body("request {key, entry?, seam?}")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        Some("fittings") => {
            println!("{}", almostcam_engine::pyjson::dumps(&almostcam_labels::page::fittings(&almostcam_labels::page::PageEnv::default())));
        }
        // the standards file the program cuts with, as it is on disk
        Some("standards") => print!("{text}"),
        // one item's pieces as the pattern panes draw them; a refusal is printed too
        // (the page's 400 answer) and the command fails
        Some("blank") => {
            let (status, answer) = almostcam_labels::page::blank_answer(&body("item")?, &std);
            println!("{}", almostcam_engine::pyjson::dumps(&answer));
            if status != 200 {
                return Err(format!("refused ({status})"));
            }
        }
        Some(o) => return Err(format!("'{o}' is not an endpoint here - {API_USAGE}")),
        None => return Err(format!("name the endpoint - {API_USAGE}")),
    }
    Ok(())
}

/// `almostcam store <jobs | remnants | prefs> <call> [arguments] --root <folder>`: the
/// program's stores in the folder given (`labels::stores`); the answer printed as JSON, a
/// refusal printed as the page's body and the command fails.
fn store(rest: &[String]) -> Result<(), String> {
    const STORE_USAGE: &str = "almostcam store jobs <list | save <name> <doc.json> [--overwrite] | open <name> [--backup] | delete <name> | autosave <doc.json | none> | read-autosave> --root <folder>\n\
        almostcam store remnants <list | save <remnant.json> | delete <id> | import <rows.json> | use <id> <job>> --root <folder>\n\
        almostcam store prefs <list | set <key> <value.json> | import <prefs.json>> --root <folder>\n\
        almostcam store labels <list | save <template.json> [--overwrite] | delete <id>> --root <folder>";
    use almostcam_labels::stores;
    use serde_json::Value;
    let (mut root, mut overwrite, mut backup, mut args) = (None, false, false, Vec::new());
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--root" => root = Some(it.next().ok_or("--root needs a folder")?.clone()),
            "--overwrite" => overwrite = true,
            "--backup" => backup = true,
            "-h" | "--help" => {
                println!("{STORE_USAGE}");
                return Ok(());
            }
            o if o.starts_with("--") => return Err(format!("{o} is not an option - {STORE_USAGE}")),
            o => args.push(o.to_string()),
        }
    }
    let root = root.ok_or_else(|| format!("name the store's folder with --root - {STORE_USAGE}"))?;
    let root = Path::new(&root);
    let arg = |i: usize| args.get(i).cloned().ok_or_else(|| format!("that call needs more - {STORE_USAGE}"));
    let file = |i: usize| -> Result<Value, String> {
        let p = arg(i)?;
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?;
        serde_json::from_str(&t).map_err(|e| format!("{p}: {e}"))
    };
    let mut clock = stores::Clock::system();
    let version = env!("CARGO_PKG_VERSION");
    let words: Vec<&str> = args.iter().take(2).map(String::as_str).collect();
    let answer = match words.as_slice() {
        ["jobs", "list"] => Ok(stores::list_jobs(root)),
        ["jobs", "save"] => stores::save_job(root, &Value::String(arg(2)?), &file(3)?, overwrite, &clock, version),
        ["jobs", "open"] => stores::open_job(root, &Value::String(arg(2)?), backup),
        ["jobs", "delete"] => stores::delete_job(root, &Value::String(arg(2)?), &clock),
        ["jobs", "autosave"] => {
            let doc = if arg(2)? == "none" { None } else { Some(file(2)?) };
            stores::autosave(root, doc.as_ref(), &clock, version)
        }
        ["jobs", "read-autosave"] => Ok(stores::read_autosave(root)),
        ["remnants", "list"] => Ok(stores::remnant_listing(root)),
        ["remnants", "save"] => stores::save_remnant(root, &file(2)?, &mut clock),
        ["remnants", "delete"] => stores::delete_remnant(root, &Value::String(arg(2)?)),
        ["remnants", "import"] => stores::import_remnants(root, &file(2)?, &mut clock),
        ["remnants", "use"] => stores::mark_remnant_used(root, &arg(2)?, &arg(3)?, &clock).map(|v| v.unwrap_or(Value::Null)),
        ["labels", "list"] => Ok(stores::list_templates(root)),
        ["labels", "save"] => stores::save_template(&file(2)?, root, overwrite),
        ["labels", "delete"] => stores::delete_template(&arg(2)?, root),
        ["prefs", "list"] => Ok(stores::prefs_listing(root)),
        ["prefs", "set"] => stores::save_pref(root, &arg(2)?, &file(3)?),
        ["prefs", "import"] => stores::import_prefs(root, &file(2)?),
        _ => return Err(format!("not a store call - {STORE_USAGE}")),
    };
    match answer {
        Ok(v) => {
            println!("{}", almostcam_engine::pyjson::dumps(&v));
            Ok(())
        }
        Err(e) => {
            println!("{}", almostcam_engine::pyjson::dumps(&e.body()));
            Err(format!("refused ({})", e.status))
        }
    }
}

/// `almostcam serve [--port N] [--root <program folder>] [--data <folder>] [--out <folder>]
/// [--profile <name>] [--no-browser]`: the classic page and every endpoint it calls, on
/// 127.0.0.1 (`almostcam_server`).
fn serve(rest: &[String]) -> Result<(), String> {
    const SERVE_USAGE: &str = "almostcam serve [--port <port, 8474>] [--root <program folder: ui/ and ductlib/>] [--data <data folder>] [--out <out folder>] [--profile <shop profile name>] [--no-browser]";
    let mut opts = almostcam_server::ServeOptions { port: 8474, root: PathBuf::new(), data: None, out: None, profile: None, open_browser: true };
    let mut root = None;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut val = |what: &str| it.next().cloned().ok_or(format!("{a} needs {what} - {SERVE_USAGE}"));
        match a.as_str() {
            "--port" => opts.port = val("a port")?.parse().map_err(|_| format!("--port needs a port number (1 to 65535) - {SERVE_USAGE}"))?,
            "--root" => root = Some(PathBuf::from(val("a folder")?)),
            "--data" => opts.data = Some(PathBuf::from(val("a folder")?)),
            "--out" => opts.out = Some(PathBuf::from(val("a folder")?)),
            "--profile" => opts.profile = Some(val("a name")?),
            "--no-browser" => opts.open_browser = false,
            "-h" | "--help" => {
                println!("{SERVE_USAGE}");
                return Ok(());
            }
            o => return Err(format!("{o} is not an option - {SERVE_USAGE}")),
        }
    }
    // the program folder: the one named, else this folder when it holds the page, else
    // the folder this program is in
    opts.root = root.unwrap_or_else(|| {
        let here = std::env::current_dir().unwrap_or_default();
        let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
        match beside {
            Some(b) if !here.join("ui").join("index.html").is_file() && b.join("ui").join("index.html").is_file() => b,
            _ => here,
        }
    });
    almostcam_server::serve(&opts)
}

fn main() -> ExitCode {
    let all: Vec<String> = std::env::args().skip(1).collect();
    // `serve`, or the classic server's own command line (`--port N --no-browser`), which
    // the hub already starts its carried program with
    let classic = matches!(all.first().map(String::as_str), Some("--port" | "--no-browser"));
    if all.first().map(String::as_str) == Some("serve") || classic {
        let rest = if classic { &all[..] } else { &all[1..] };
        return match serve(rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        };
    }
    if all.first().map(String::as_str) == Some("store") {
        return match store(&all[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        };
    }
    if all.first().map(String::as_str) == Some("api") {
        return match api(&all[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        };
    }
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
