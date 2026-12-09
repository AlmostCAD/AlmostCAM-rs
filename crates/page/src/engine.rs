//! The engine behind the page, called in-process (no server): the job run that flags the
//! items it cannot cut and counts the pieces and sheets, and GENERATE JOB writing the job's
//! files into its folder.

use crate::takeoff::{ItemErr, Takeoff};
use almostcam_engine::run::{ItemError, run_job_with_errors};
use almostcam_engine::{Job, Standards};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

fn errs(v: &[ItemError]) -> Vec<ItemErr> {
    v.iter()
        .map(|e| ItemErr {
            name: e.name.clone(),
            message: e.message.clone(),
            kind: e.kind.clone(),
            ask: e.ask.clone(),
        })
        .collect()
}

fn job_of(p: &Map<String, Value>) -> Result<Job, String> {
    Job::from_value(&Value::Object(p.clone())).map_err(|e| e.message)
}

/// The job run again on the engine: which items it refuses (or asks about) and how many
/// pieces and sheets the rest make (the classic page's preview call).
pub fn refresh(t: &mut Takeoff, std: &Standards) {
    let p = t.job_payload();
    t.server_err.clear();
    t.item_errs.clear();
    t.pieces = None;
    t.sheets = None;
    t.accessories = None;
    t.coil_used = None;
    t.weight_lb = None;
    if p["items"].as_array().is_none_or(Vec::is_empty) {
        return;
    }
    let job = match job_of(&p) {
        Ok(j) => j,
        Err(e) => {
            t.server_err = e;
            return;
        }
    };
    match run_job_with_errors(&job, std, true) {
        Ok(run) => {
            t.item_errs = errs(&run.item_errors);
            t.pieces = Some(run.blanks.len());
            t.sheets = Some(run.sheets.len());
            t.accessories = Some(job_accessories(&job, &t.item_errs, std));
            t.coil_used = Some(
                run.sheets
                    .iter()
                    .map(|s| (s.separation_x * 1e4).round() / 1e4)
                    .sum(),
            );
            t.weight_lb = metal_weight(&run.notes);
        }
        Err((e, failed)) => {
            t.item_errs = errs(&failed);
            t.server_err = e.message;
        }
    }
}

/// The accessories of every item that was cut (the classic preview's `accessories`: the
/// spec engine settles each item first, the items the engine refused are left out).
pub fn job_accessories(job: &Job, failed: &[ItemErr], std: &Standards) -> Value {
    let items: Vec<almostcam_engine::job::Item> = job
        .items
        .iter()
        .filter(|i| {
            let n = i.get("name").and_then(Value::as_str);
            !n.is_some_and(|n| failed.iter().any(|f| f.name == n))
        })
        .map(|i| {
            almostcam_engine::specs::resolve_item(i, std, Some(&job.doc))
                .map_or_else(|_| i.clone(), |r| r.0)
        })
        .collect();
    almostcam_engine::accessories::rollup(&items, std)
}

/// The job's metal weight in pounds: the run's own note (`metal weight: 123.4 lb ...`), to a
/// tenth, as the geometry reports it.
pub fn metal_weight(notes: &[String]) -> Option<f64> {
    let w = notes
        .iter()
        .find_map(|n| n.strip_prefix("metal weight:"))?
        .split("lb")
        .next()?
        .trim()
        .parse::<f64>()
        .ok()?;
    Some((w * 10.0).round() / 10.0)
}

/// What GENERATE JOB did.
#[derive(Debug, Clone, PartialEq)]
pub enum Generated {
    /// The files written, in the order written, and their folder.
    Written { dir: PathBuf, files: Vec<String> },
    /// Some items cannot be cut: the question to ask before generating the rest.
    AskRest(Vec<String>),
    /// Nothing was written, and why.
    Refused(String),
}

/// The job number as a folder name: letters and digits (dashes and underscores between).
pub fn job_folder_name(job: &str) -> Result<String, String> {
    let t = job.trim();
    let name = if t.is_empty() {
        "0000".to_string()
    } else {
        t.to_string()
    };
    let core: String = name.chars().filter(|c| *c != '-' && *c != '_').collect();
    if core.is_empty() || !core.chars().all(char::is_alphanumeric) {
        return Err("job number must be alphanumeric".into());
    }
    Ok(name)
}

/// The lines of GENERATE's question (the classic `genConfirmText`), empty when there is
/// nothing to ask.
pub fn confirm_lines(not_cuttable: usize, failing: usize) -> Vec<String> {
    let mut why = Vec::new();
    if not_cuttable > 0 {
        why.push(format!("{not_cuttable} item(s) in this job are EST / display-only fittings that cannot be cut yet \u{2014} they will NOT be in the cut programs or labels."));
    }
    if failing > 0 {
        why.push(format!(
            "{failing} item(s) in this job cannot be cut (flagged red in the job table) \u{2014} they will NOT be in the cut programs; the labels and job files list them as NOT CUT."
        ));
    }
    why
}

/// GENERATE JOB: the job's programs, DXF, labels and job file written into
/// `<out root>/<job number>/`. With `asked` false and items that will not be cut, it asks
/// first (the answer GENERATE THE REST calls it again with `asked` true).
pub fn generate(
    t: &mut Takeoff,
    std: &Standards,
    out_root: &Path,
    templates: Option<&Path>,
    asked: bool,
) -> Generated {
    generate_with(t, std, out_root, templates, asked, None, false)
}

/// RECUT: only the pieces named (`[{"item", "piece", "copies"}]`) are nested, cut and labelled, in
/// files named `<job>-RC<n>-...`; the programs written before are never touched. With
/// `labels_only` it is REPRINT LABEL instead: the labels of those pieces and nothing else, as
/// `<job>-labels-RP<n>`. The classic posts `/api/generate` with `only`, and `/api/labels`.
pub fn recut(
    t: &mut Takeoff,
    std: &Standards,
    out_root: &Path,
    templates: Option<&Path>,
    only: Value,
    labels_only: bool,
) -> Generated {
    generate_with(t, std, out_root, templates, true, Some(only), labels_only)
}

fn generate_with(
    t: &mut Takeoff,
    std: &Standards,
    out_root: &Path,
    templates: Option<&Path>,
    asked: bool,
    only: Option<Value>,
    labels_only: bool,
) -> Generated {
    let mut p = t.job_payload();
    if let Some(o) = &only {
        p.insert("only".into(), o.clone());
    }
    if p["items"].as_array().is_none_or(Vec::is_empty) {
        return Generated::Refused("Add at least one item first.".into());
    }
    refresh(t, std);
    if !asked {
        let lines = confirm_lines(t.not_cuttable(), t.item_errs.len());
        if !lines.is_empty() {
            return Generated::AskRest(lines);
        }
    }
    let name = match job_folder_name(p["job"].as_str().unwrap_or("")) {
        Ok(n) => n,
        Err(e) => return Generated::Refused(e),
    };
    let job = match job_of(&p) {
        Ok(j) => j,
        Err(e) => return Generated::Refused(e),
    };
    let run = if labels_only {
        None
    } else {
        match run_job_with_errors(&job, std, true) {
            Ok(r) => Some(r),
            Err((e, failed)) => {
                t.item_errs = errs(&failed);
                return Generated::Refused(e.message);
            }
        }
    };
    // a recut asks the engine for the pieces named and nothing else: the server's rule for a
    // job whose items fail is to write nothing unless it was told to skip them (`/api/generate`
    // without `skip_failed`)
    if let (Some(r), true) = (&run, only.is_some())
        && !r.item_errors.is_empty()
    {
        return Generated::Refused(format!(
            "{} - nothing was written; fix them, or generate with skip_failed to cut the rest.",
            almostcam_engine::run::items_failed_message(&r.item_errors, job.items.len())
        ));
    }
    let dir = out_root.join(&name);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Generated::Refused(format!("the job's folder could not be made: {e}"));
    }
    let existing: Vec<String> = std::fs::read_dir(&dir)
        .map(|r| {
            r.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let (today, now) = (
        almostcam_labels::local_time::today(),
        almostcam_labels::job_out::utc_now_iso(),
    );
    let inp = almostcam_labels::job_out::OutInputs {
        skip_failed: true,
        date: &today,
        // /api/labels leaves the time out of a label reprint
        generated: if labels_only { "" } else { &now },
        existing: &existing,
        templates,
    };
    let made = match &run {
        Some(run) => almostcam_labels::job_out::job_files_of_run(&job, std, run, &inp),
        None => almostcam_labels::job_out::reprint_files(&job, std, &inp),
    };
    let files = match made {
        Ok(f) => f,
        Err(e) => return Generated::Refused(e),
    };
    let mut names = Vec::new();
    for f in &files {
        // a temporary file renamed into place: a stop mid-write leaves no half file
        let tmp = dir.join(format!(".{}.part", f.name));
        if let Err(e) =
            std::fs::write(&tmp, &f.bytes).and_then(|()| std::fs::rename(&tmp, dir.join(&f.name)))
        {
            return Generated::Refused(format!("{} could not be written: {e}", f.name));
        }
        names.push(f.name.clone());
    }
    Generated::Written { dir, files: names }
}

/// A report written into the job's folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The file's name.
    pub file: String,
    /// Its path.
    pub path: PathBuf,
    /// Pages in a PDF.
    pub pages: Option<usize>,
    /// What it was: the report's kind and its format.
    pub kind: String,
    pub format: String,
}

/// A report of the takeoff (the classic page's `/api/report`): the engine's own nest read
/// into a shop ticket, cut list or one of the pack's lists, as PDF or CSV, written beside
/// the programs. It never cuts anything and never touches the programs already written.
pub fn report(
    t: &Takeoff,
    std: &Standards,
    out_root: &Path,
    kind: &str,
    fmt: &str,
) -> Result<Written, String> {
    let p = t.job_payload();
    if p["items"].as_array().is_none_or(Vec::is_empty) {
        return Err("Add at least one item first.".into());
    }
    let name = job_folder_name(p["job"].as_str().unwrap_or(""))?;
    almostcam_labels::report_pdf::check_kind(kind, fmt)?;
    let mut jdoc = p.clone();
    jdoc.shift_remove("only");
    let job = job_of(&jdoc)?;
    let run = almostcam_engine::run::run_job(&job, std, true).map_err(|e| e.message)?;
    let (progs, _) = almostcam_post::programs::job_programs(&job, std, &run)?;
    let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
    let mstd = run.std_or(std);
    let feeds: Vec<f64> = run
        .sheets
        .iter()
        .map(|sh| {
            let (m, g) = sh.stock.clone().unwrap_or_default();
            almostcam_post::programs::post_for(&job, mstd, &g, &m)
                .map(|p| p.feed())
                .unwrap_or(0.0)
        })
        .collect();
    let (date, time) = (
        almostcam_labels::local_time::today(),
        almostcam_labels::local_time::clock(),
    );
    let inp = almostcam_labels::reports::ReportInputs {
        programs: &names,
        feeds: &feeds,
        date: &date,
        time: &time,
        version: env!("CARGO_PKG_VERSION"),
    };
    let rf = almostcam_labels::report_pack::report(&p, std, &run, &inp, kind, fmt)?;
    let dir = out_root.join(&name);
    almostcam_labels::report_pdf::save(&dir, &rf)?;
    Ok(Written {
        path: dir.join(&rf.file),
        file: rf.file,
        pages: rf.pages,
        kind: rf.kind,
        format: rf.format,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_picked_on_the_seed_item_is_cut_by_the_engine() {
        let std = Standards::neutral();
        for tile in crate::catalog::all_tiles() {
            let mut t = Takeoff::new();
            t.set_fit(tile.name);
            refresh(&mut t, &std);
            let posted = t.job_payload()["items"].as_array().map_or(0, Vec::len);
            if posted == 0 {
                assert!(
                    ["tap_rect", "blank_off", "saddle_tap"].contains(&tile.api) || tile.est,
                    "{} is not posted",
                    tile.name
                );
                continue;
            }
            assert!(
                t.item_errs.is_empty() && t.server_err.is_empty(),
                "{}: {:?} {}",
                tile.name,
                t.item_errs,
                t.server_err
            );
            assert!(t.pieces.unwrap_or(0) > 0, "{}", tile.name);
        }
    }

    #[test]
    fn job_numbers_are_folder_names() {
        assert_eq!(job_folder_name(" 1001 ").unwrap(), "1001");
        assert_eq!(job_folder_name("").unwrap(), "0000");
        assert_eq!(job_folder_name("A-7_b").unwrap(), "A-7_b");
        assert_eq!(
            job_folder_name("12/4").unwrap_err(),
            "job number must be alphanumeric"
        );
    }

    #[test]
    fn the_seed_job_runs_and_generates_its_files() {
        let std = Standards::neutral();
        let mut t = Takeoff::new();
        refresh(&mut t, &std);
        assert!(t.item_errs.is_empty(), "{:?}", t.item_errs);
        assert!(t.pieces.unwrap() >= 2 && t.sheets.unwrap() >= 1);
        let dir = std::env::temp_dir().join(format!("almostcam-page-gen-{}", std::process::id()));
        let g = generate(&mut t, &std, &dir, None, false);
        let Generated::Written { files, dir: jd } = g else {
            panic!("{g:?}")
        };
        assert!(files.iter().any(|f| f.ends_with("-job.json")), "{files:?}");
        assert!(jd.ends_with("1001"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_item_the_engine_refuses_is_flagged_and_generate_asks_first() {
        let std = Standards::neutral();
        let mut t = Takeoff::new();
        t.add_item();
        t.set_fit("Radius elbow");
        t.set_field("throat", "-3");
        refresh(&mut t, &std);
        let e = t
            .item_err("A-02")
            .expect("the engine refuses a negative throat");
        assert!(!e.line().starts_with("A-02:"), "{}", e.line());
        let g = generate(
            &mut t,
            &std,
            &std::env::temp_dir().join("almostcam-never"),
            None,
            false,
        );
        let Generated::AskRest(lines) = g else {
            panic!("{g:?}")
        };
        assert!(
            lines[0].starts_with("1 item(s) in this job cannot be cut"),
            "{lines:?}"
        );
        let mut empty = Takeoff::new();
        empty.items.clear();
        assert_eq!(
            generate(&mut empty, &std, Path::new("."), None, false),
            Generated::Refused("Add at least one item first.".into())
        );
    }
}
