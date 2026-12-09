//! Job files: saved, opened, deleted and restored through the labels crate's stores, the unsaved
//! mark, the question before changes are lost, and a file in the shape the classic page writes.

use almostcam_engine::Standards;
use almostcam_labels::stores::{self, Clock};
use almostcam_page::{AskWhat, Page, PageSetup, Then};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::json;
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-files-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn page(tag: &str) -> Page {
    Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir(&format!("{tag}-out")),
        templates: None,
        jobs_dir: dir(tag),
    })
}

#[test]
fn a_saved_job_opens_again_and_the_page_knows_when_it_changed() {
    let mut p = page("roundtrip");
    assert!(!p.job_dirty(), "a new page is not changed");
    p.t.load_sample_job();
    assert!(p.job_dirty());
    p.do_save("Depot", false);
    assert!(!p.job_dirty(), "saving clears the mark");
    assert_eq!(p.jf.name, "Depot");
    assert_eq!(p.jf.recent.first().map(|j| j.name.as_str()), Some("Depot"));
    let n = p.t.items.len();
    p.t.set_field("w", "44");
    assert!(p.job_dirty(), "an edit sets it again");
    p.open_job("Depot", false);
    assert!(!p.job_dirty());
    assert_eq!(p.t.items.len(), n);
}

#[test]
fn losing_changes_is_asked_about_first() {
    let mut p = page("guard");
    p.t.load_sample_job();
    let before = p.t.items.len();
    p.guard(Then::New);
    assert!(matches!(
        p.jf.ask.as_ref().map(|a| &a.what),
        Some(AskWhat::Unsaved)
    ));
    assert_eq!(
        p.t.items.len(),
        before,
        "nothing is thrown away while the question is open"
    );
    p.answer("cancel");
    assert_eq!(p.t.items.len(), before);
    p.guard(Then::New);
    p.answer("discard");
    assert_ne!(p.t.items.len(), before);
    assert!(!p.job_dirty());
    // a job with no changes goes on with no question
    p.guard(Then::New);
    assert!(p.jf.ask.is_none());
}

#[test]
fn a_deleted_job_is_moved_not_erased() {
    let mut p = page("delete");
    p.t.load_sample_job();
    p.do_save("One", false);
    p.do_save("Two", false);
    assert_eq!(p.jf.list.len(), 2);
    p.delete_ask("One");
    p.answer("delete");
    assert!(p.jf.list.iter().all(|j| j.name != "One"));
    assert_eq!(p.jf.list.len(), 1);
    assert!(p.setup.jobs_dir.join("_deleted").is_dir());
}

#[test]
fn a_name_already_saved_is_not_replaced_unasked() {
    let mut p = page("replace");
    p.t.load_sample_job();
    p.do_save("Same", false);
    p.t.set_field("w", "50");
    p.do_save("Same", false);
    let w = p.jf.save.clone().expect("the replace question is open");
    assert!(w.ask);
    assert!(p.job_dirty(), "the change is not saved yet");
    p.do_save("Same", true);
    assert!(!p.job_dirty());
}

#[test]
fn the_autosaved_session_is_offered_back() {
    let d = dir("restore");
    let mut first = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir("restore-out"),
        templates: None,
        jobs_dir: d.clone(),
    });
    first.t.load_sample_job();
    let doc = almostcam_page::jobfile::build_doc(&first.t, "");
    stores::autosave(&d, Some(&doc), &Clock::system(), "test").unwrap();
    let mut p = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir("restore-out2"),
        templates: None,
        jobs_dir: d,
    });
    let r = p.jf.restore.clone().expect("the bar is shown");
    assert_eq!(r.n, first.t.items.len());
    p.restore_session();
    assert_eq!(p.t.items.len(), first.t.items.len());
    assert!(p.job_dirty(), "a restored session is not saved");
    // a page with nothing in it is not offered a session
    let q = page("restore-none");
    assert!(q.jf.restore.is_none());
}

#[test]
fn a_file_the_classic_page_wrote_opens() {
    let d = dir("classic");
    let doc = json!({"name": "Old", "job": 3003, "proj": "Made-up Depot",
        "ui": {"nextId": 3, "selId": "A-01", "items": [{"id": "A-01", "w": "20", "d": "12", "qty": 2, "buyout": true, "fit_params": {"throat": 4}}]},
        "engine": {"job": "3003", "items": []}});
    stores::save_job(&d, &json!("Old"), &doc, false, &Clock::system(), "classic").unwrap();
    let mut p = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir("classic-out"),
        templates: None,
        jobs_dir: d,
    });
    p.open_job("Old", false);
    assert_eq!((p.t.job_number.as_str(), p.t.items.len()), ("3003", 1));
    assert_eq!(p.t.items[0].get("buyout"), "1");
    assert!(!p.job_dirty());
}

#[test]
fn the_file_menu_is_a_named_control_and_the_job_is_named() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page("menu"));
    h.run_steps(3);
    assert!(h.query_all_by_label_contains("FILE").next().is_some());
    assert!(
        h.query_all_by_label_contains("NOT SAVED YET")
            .next()
            .is_some(),
        "a job with no file says so"
    );
    let _ = (By::new().role(Role::Button), h.state().job_dirty());
}
