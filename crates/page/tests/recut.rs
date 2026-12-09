//! Job Files: the LABELS panel and RECUT / REPRINT A LABEL, held to the classic page's own words and
//! limits (`jobfiles.js` `copiesOf`, `recutVals`, `JF.recut`, `JF.reprint`; `paper.js` `tplOpts`). The files a
//! recut and a reprint write are the engine's (`labels::job_out`); what is held here is that the page asks for
//! them the way the classic does (`only` with the copies) and leaves the programs already written alone.

use almostcam_engine::Standards;
use almostcam_page::files::copies_of;
use almostcam_page::{Page, PageSetup, Tab};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use std::path::PathBuf;

fn page(tag: &str) -> (Page, PathBuf) {
    let d = std::env::temp_dir().join(format!("almostcam-page-recut-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let out = d.join("out");
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: out.clone(), templates: Some(d.join("tpl")), jobs_dir: d.join("jobs") });
    p.t.load_sample_job();
    p.t.job_number = "7010".into();
    p.tab = Tab::Files;
    p.open_files = false;
    (p, out.join("7010"))
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 3000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click_with(h: &mut Harness<'static, Page>, starts: &str) {
    let s = starts.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != egui::accesskit::Role::Label && n.label().is_some_and(|l| l.starts_with(s.as_str()))))
        .next()
        .unwrap_or_else(|| panic!("no control starting {starts}"))
        .click();
    h.run_steps(3);
}

fn names(dir: &PathBuf) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).map(|r| r.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

#[test]
fn copies_are_read_as_the_classics_parse_int_reads_them() {
    // each pair is what the classic's `copiesOf` gave (run under node)
    for (t, n) in [
        ("", 1), ("3", 3), (" 7", 7), ("0", 1), ("-2", 1), ("abc", 1), ("12abc", 12), ("150", 99), ("2.9", 2),
        ("+4", 4), ("1e3", 1), ("  42  ", 42), ("99", 99), ("100", 99), ("\u{663}", 1), ("-0", 1),
    ] {
        assert_eq!(copies_of(t), n, "{t:?}");
    }
}

#[test]
fn the_list_names_every_item_with_its_size_quantity_and_pieces() {
    let (p, dir) = page("list");
    let mut h = harness(p);
    h.run_steps(3);
    let list = h.state_mut().rc_list();
    assert!(list.note.is_empty(), "{}", list.note);
    assert_eq!(list.rows.len(), h.state().t.items.len(), "an item row each, no piece rows while closed");
    for r in &list.rows {
        assert!(r.piece.is_none());
        assert!(r.sub.contains(" \u{b7} qty "), "{}", r.sub);
        assert!(r.sub.ends_with("not in the nest") || r.sub.contains("piece"), "{}", r.sub);
    }
    // the filter narrows, and says so when nothing matches
    h.state_mut().rc.filter = "zzz-no-such".into();
    h.run_steps(2);
    let l = h.state_mut().rc_list();
    assert!(l.rows.is_empty());
    assert_eq!(l.note, "No item or piece matches \"zzz-no-such\".");
    // a filter that leaves one item with few pieces opens its pieces by itself
    let first = h.state().t.items[0].id.clone();
    h.state_mut().rc.filter = first;
    h.run_steps(2);
    let l = h.state_mut().rc_list();
    assert!(l.rows.iter().any(|r| r.piece.is_some()), "{l:?}");
    assert!(l.rows.iter().filter(|r| r.piece.is_some()).all(|r| r.sub.starts_with("on sheet ")));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}

#[test]
fn a_recut_and_a_reprint_leave_the_programs_already_written_alone() {
    let (mut p, dir) = page("rc");
    p.generate(true);
    let before = names(&dir);
    assert!(before.iter().any(|n| n.to_lowercase().ends_with(".cnc")), "GENERATE wrote programs: {before:?}");
    let cnc = before.iter().find(|n| n.to_lowercase().ends_with(".cnc")).cloned().unwrap();
    let bytes = std::fs::read(dir.join(&cnc)).unwrap();
    let mut h = harness(p);
    click_with(&mut h, "Recut every piece of");
    let after = names(&dir);
    let new: Vec<&String> = after.iter().filter(|n| !before.contains(n)).collect();
    assert!(new.iter().any(|n| n.contains("-RC1-")), "a recut is named for the job and RC1: {new:?}");
    assert_eq!(std::fs::read(dir.join(&cnc)).unwrap(), bytes, "the program already written is not touched");
    let first = h.state().t.items[0].id.clone();
    assert!(h.state().t.toast.as_ref().is_some_and(|t| t.msg.starts_with("RECUT written - ")), "{:?}", h.state().t.toast);
    // a second recut numbers itself past the first and leaves it alone
    click_with(&mut h, &format!("Recut every piece of {first}"));
    let again = names(&dir);
    assert!(again.iter().any(|n| n.contains("-RC2-")), "{again:?}");
    assert!(after.iter().all(|n| again.contains(n)), "the first recut is still there");
    click_with(&mut h, "Reprint the labels of every piece of");
    let last = names(&dir);
    assert!(last.iter().any(|n| n.contains("-labels-RP1")), "a reprint writes the labels only: {last:?}");
    assert!(!last.iter().any(|n| n.contains("-RP1") && n.to_lowercase().ends_with(".cnc")));
    assert!(h.state().t.toast.as_ref().is_some_and(|t| t.msg.starts_with("LABEL REPRINT written - ")));
    assert!(!last.iter().any(|n| n.contains("-RP1") && n.ends_with(".cnc")), "a reprint writes no program: {last:?}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}

#[test]
fn the_label_select_offers_the_default_then_the_templates_and_the_choice_is_the_jobs() {
    let (mut p, dir) = page("tpl");
    let opts = p.template_options();
    assert_eq!(opts[0], (String::new(), "Default shop label (6-up)".to_string()));
    assert!(opts.len() > 1);
    assert!(opts[1..].iter().any(|o| o.1.ends_with(" (built-in)")), "{opts:?}");
    let id = opts[1].0.clone();
    p.t.set_label_template(&id);
    assert_eq!(p.t.job_payload()["label_template"].as_str(), Some(id.as_str()));
    p.t.set_label_template("");
    assert!(p.t.job_payload().get("label_template").is_none_or(|v| v.is_null() || v == ""));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}

#[test]
fn a_recut_of_a_job_with_an_item_the_engine_refuses_writes_nothing() {
    // `/api/generate` without `skip_failed`: the items that fail are named and nothing is written
    let (mut p, dir) = page("fail");
    p.t.add_item();
    p.t.set_fit("Radius elbow");
    p.t.set_field("throat", "-3");
    p.refresh();
    let bad = p.t.sel.clone().expect("the new item is selected");
    p.recut_now(&bad, None, &bad, false);
    let toast = p.t.toast.clone().expect("a toast");
    assert!(toast.error && toast.msg.starts_with("Recut not written - ") && toast.msg.contains("cannot be cut"), "{}", toast.msg);
    assert!(names(&dir).iter().all(|n| !n.contains("-RC")), "{:?}", names(&dir));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}

#[test]
fn preview_needs_a_template_and_then_writes_the_job_s_labels_as_a_pdf() {
    let (p, dir) = page("pv");
    let mut h = harness(p);
    click_with(&mut h, "PREVIEW");
    assert!(h.state().t.toast.as_ref().is_some_and(|t| t.error && t.msg.contains("pick a template")));
    h.state_mut().t.set_label_template("builtin-shop-barcode");
    h.run_steps(2);
    click_with(&mut h, "PREVIEW");
    let pdf = names(&dir).into_iter().find(|n| n.ends_with("-label-preview.pdf")).expect("the preview PDF is written in the job's folder");
    assert!(std::fs::read(dir.join(pdf)).unwrap().starts_with(b"%PDF-"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
}
