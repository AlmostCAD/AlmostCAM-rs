//! What the classic page did through its server calls, which this page does in process: the
//! one-item blank on the job's machine and stock, the saved specifications kept in the standards
//! file, the page's choices and the saved remnants in the files the classic keeps (the files
//! themselves are held to the classic's own by `almostcam-labels`' `stores` golden).

use almostcam_engine::Standards;
use almostcam_labels::stores::{self, Clock};
use almostcam_page::jobtable::{self, BlankCache};
use almostcam_page::{Page, PageSetup, Takeoff};
use serde_json::{Value, json};
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-api-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A flat blank 50 wide and 70 long: it runs across the 60 inch coil, and it does not fit a
/// 4 by 8 foot sheet whichever way it is turned.
fn big_blank() -> almostcam_page::item::Item {
    let mut t = Takeoff::new();
    t.set_fit("Blank");
    t.set_field("w", "50");
    t.set_field("len", "70");
    t.selected().cloned().expect("the blank is selected")
}

#[test]
fn a_one_item_blank_is_cut_against_the_stock_of_the_jobs_machine() {
    let std = Standards::neutral();
    let it = big_blank();
    let coil = jobtable::info_of(jobtable::blank_run_on(&it, &std, "", "", "").ok().as_ref());
    assert!(coil.ok && coil.no_fit.is_empty(), "the coil takes it: {coil:?}");
    let sheet = jobtable::info_of(jobtable::blank_run_on(&it, &std, "", "plasma-b", "sheet_48x96").ok().as_ref());
    assert!(sheet.ok && !sheet.no_fit.is_empty(), "the sheet cannot hold it: {sheet:?}");
    // a stock only counts with its machine, as the classic posts them
    let a = jobtable::eng_item(&it, "", "", "sheet_48x96");
    assert!(a.get("machine").is_none() && a.get("stock").is_none());
    let a = jobtable::eng_item(&it, "", "plasma-b", "sheet_48x96");
    assert_eq!((a["machine"].as_str(), a["stock"].as_str()), (Some("plasma-b"), Some("sheet_48x96")));
    // a machine the engine does not know is refused in the engine's words
    let err = jobtable::blank_run_on(&it, &std, "", "no-such-table", "").unwrap_err();
    assert!(err.starts_with("machine 'no-such-table' is not set up"), "{err}");
}

#[test]
fn the_blank_cache_asks_again_when_the_job_changes_machine() {
    let std = Standards::neutral();
    let it = big_blank();
    let mut cache = BlankCache::default();
    assert!(cache.of(&it, &std).no_fit.is_empty());
    cache.machine = "plasma-b".into();
    cache.stock = "sheet_48x96".into();
    assert!(!cache.of(&it, &std).no_fit.is_empty(), "the same item on the sheet table does not fit");
    cache.machine.clear();
    cache.stock.clear();
    assert!(cache.of(&it, &std).no_fit.is_empty(), "and back on the coil it does");
}

#[test]
fn a_cut_line_window_cuts_against_the_jobs_machine_too() {
    let std = Standards::neutral();
    let it = big_blank();
    let none = serde_json::Map::new();
    let err = almostcam_page::segcut::seg_fetch_on(&it, &none, &std, "", "no-such-table", "").unwrap_err();
    assert!(err.contains("not set up"), "{err}");
}

fn page_with_file(tag: &str) -> (Page, PathBuf, PathBuf) {
    let d = dir(tag);
    let path = d.join("shop_standards.json");
    let s = Standards::neutral();
    almostcam_labels::standards_save::write_standards(&s.data, &path).unwrap();
    let mut p = Page::new(PageSetup { standards: s, out_root: d.join("out"), templates: None, jobs_dir: d.clone() });
    p.set_standards_path(path.clone());
    (p, d, path)
}

#[test]
fn a_saved_specification_is_kept_in_the_standards_file_and_comes_back() {
    let (mut p, d, path) = page_with_file("preset");
    let own = p.t.presets.len();
    p.t.set_field("gauge", "20");
    p.t.save_preset("20ga custom");
    p.persist_presets();
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let kept = on_disk["ui"]["presets"].as_array().cloned().unwrap_or_default();
    assert_eq!(kept.len(), own + 1, "the page's own and the new one");
    let mine = kept.iter().find(|k| k["name"] == "20ga custom").expect("kept under its name");
    assert_eq!(mine["v"]["gauge"], "20");
    // a page started on that file offers it again
    let s2 = Standards::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let p2 = Page::new(PageSetup { standards: s2, out_root: d.join("out"), templates: None, jobs_dir: d.clone() });
    assert!(p2.t.presets.iter().any(|x| x.name == "20ga custom" && x.v.get("gauge").map(String::as_str) == Some("20")));
    // the standards still cut
    assert!(almostcam_labels::standards_save::save_answer(&on_disk, &path).0 == 200);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_page_on_standards_with_no_saved_specifications_keeps_its_own_two() {
    let mut t = Takeoff::new();
    let own = t.presets.clone();
    t.presets_from_standards(&Standards::neutral().data);
    assert_eq!(t.presets, own);
    t.presets_from_standards(&json!({"ui": {"presets": [{"name": "A", "v": {"gauge": 18}}]}}));
    assert_eq!(t.presets.len(), 1);
    assert_eq!(t.preset_name, "A");
    assert_eq!(t.presets[0].v["gauge"], "18");
}

#[test]
fn the_choices_and_the_remnants_live_in_the_files_the_classic_keeps() {
    let d = dir("files");
    // the library's stars and tile size go to the page's choices file
    let mut lib = almostcam_page::library::Lib::load(&d);
    assert!(lib.toggle_fav("Radius elbow"));
    lib.set_density(almostcam_page::library::Density::L);
    assert!(stores::prefs_path(&d).is_file(), "the classic's choices file is written");
    let on_disk = stores::prefs(&d);
    assert_eq!(on_disk["favs"], json!(["Radius elbow"]));
    assert_eq!(on_disk["fit_density"], "L");
    // a page started later reads them back
    let again = almostcam_page::library::Lib::load(&d);
    assert!(again.is_fav("Radius elbow"));
    assert_eq!(again.density, almostcam_page::library::Density::L);
    // a remnant saved is listed, and marked used by the job that cut on it
    let rec = json!({"w": 24.0, "len": 36.0, "gauge": "24", "material": "galvanized", "job": "1001", "date": "1/2/2027"});
    let mut clock = Clock::system();
    let saved = stores::save_remnant(&d, &rec, &mut clock).expect("saved");
    let id = saved["remnant"]["id"].as_str().unwrap().to_string();
    assert_eq!(stores::remnant_listing(&d)["remnants"].as_array().map(Vec::len), Some(1));
    stores::mark_remnant_used(&d, &id, "2002", &clock).unwrap();
    let listed = stores::remnant_listing(&d);
    assert_eq!(listed["remnants"][0]["used"]["job"], "2002");
    assert_eq!(listed["open"], 0);
    let _ = std::fs::remove_dir_all(&d);
}

/// The page's header counts and its item flags are the ones the servers' preview answers
/// (`/api/preview`: the same run, read by `job_geometry`) for the same job.
#[test]
fn the_job_run_says_what_the_previews_answer_says() {
    let std = Standards::neutral();
    let mut t = Takeoff::new();
    t.load_sample_job();
    t.add_item();
    t.set_fit("Radius elbow");
    t.set_field("throat", "-3");
    almostcam_page::engine::refresh(&mut t, &std);
    let job = almostcam_engine::Job::from_value(&Value::Object(t.job_payload())).expect("a job");
    let geo = almostcam_labels::job_geometry::job_geometry_with_errors(&job, &std, true).map_err(|e| e.0.message).expect("the other items are cut");
    assert_eq!(t.sheets, geo["sheets"].as_array().map(Vec::len));
    assert_eq!(t.weight_lb.unwrap_or(0.0), geo["weight_lb"].as_f64().unwrap_or(-1.0));
    let named: Vec<&str> = geo["item_errors"].as_array().into_iter().flatten().filter_map(|e| e["name"].as_str()).collect();
    let flagged: Vec<&str> = t.item_errs.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(flagged, named);
    assert!(!flagged.is_empty(), "the negative throat is refused");
    // the accessories are the engine's own roll-up of the items that were cut
    let cut: Vec<almostcam_engine::job::Item> = job
        .items
        .iter()
        .filter(|i| !i.get("name").and_then(Value::as_str).is_some_and(|n| flagged.contains(&n)))
        .map(|i| almostcam_engine::specs::resolve_item(i, &std, Some(&job.doc)).map_or_else(|_| i.clone(), |r| r.0))
        .collect();
    assert_eq!(t.accessories, Some(almostcam_engine::accessories::rollup(&cut, &std)));
}

/// The Job Files list is the job folder's files, newest first and then by name, with no folders
/// and no dot files (the classic's `/api/job_files`).
#[test]
fn the_job_files_list_is_newest_first_without_folders_and_dot_files() {
    use std::time::{Duration, SystemTime};
    let d = dir("jobfiles");
    let at = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + s);
    for (name, s) in [("b.cnc", 10), ("a.cnc", 10), ("old.dxf", 1), ("new.json", 99), (".hidden", 50)] {
        let f = std::fs::File::create(d.join(name)).unwrap();
        f.set_modified(at(s)).unwrap();
    }
    std::fs::create_dir(d.join("sub")).unwrap();
    let names: Vec<String> = almostcam_page::files::list(&d).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["new.json", "a.cnc", "b.cnc", "old.dxf"]);
    let _ = std::fs::remove_dir_all(&d);
}
