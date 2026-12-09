//! The page's keyboard and its words for a screen reader: the skip links (their words and
//! places are the classic's `skipLinks`), the two live regions every message goes through
//! (the classic's `announce`), and Esc closing the top window or retiring the toast.

use almostcam_engine::Standards;
use almostcam_page::announce::Announcer;
use almostcam_page::skip::{self, Skip};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::{Live, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use std::path::PathBuf;

fn page(tag: &str) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-keys-{tag}-{}", std::process::id()));
    Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: PathBuf::from(&d).join("out"),
        templates: None,
        jobs_dir: d,
    })
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn names(v: Vec<(Skip, &'static str)>) -> Vec<&'static str> {
    v.into_iter().map(|(_, w)| w).collect()
}

#[test]
fn the_skip_links_are_the_classics_for_each_tab() {
    assert_eq!(
        names(skip::links(Tab::Takeoff, false)),
        ["SKIP TO THE PROPERTIES", "SKIP TO THE PREVIEW", "SKIP TO THE JOB ITEMS"]
    );
    assert_eq!(names(skip::links(Tab::Nest, false)), ["SKIP TO THE SHEET", "SKIP TO THE CUT ORDER"]);
    // an empty job, and every other page, have the one
    for (tab, empty) in [(Tab::Takeoff, true), (Tab::Nest, true), (Tab::Cut, false), (Tab::Estimate, false), (Tab::Standards, false), (Tab::Files, false)] {
        assert_eq!(names(skip::links(tab, empty)), ["SKIP TO THE PAGE"]);
    }
}

#[test]
fn a_skip_link_takes_the_keyboard_to_the_first_property_field() {
    let mut p = page("skip");
    p.t.load_sample_job();
    let mut h = harness(p);
    let link = h.get_by_label("SKIP TO THE PROPERTIES");
    link.focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let f = h.root().children_recursive().find(|n| n.is_focused()).expect("a field has the keyboard");
    assert!(matches!(f.accesskit_node().role(), Role::TextInput | Role::ComboBox), "role {:?}", f.accesskit_node().role());
}

#[test]
fn the_announcer_speaks_a_repeat_and_each_message_once() {
    let mut a = Announcer::default();
    a.announce("Saved", false);
    let first = a.msg.clone();
    a.announce("Saved", false);
    assert_ne!(a.msg, first, "the same words again still change the region");
    assert_eq!(a.msg.trim_end_matches('\u{200b}'), "Saved");
    a.announce("Saved", false);
    assert_eq!(a.msg, first, "the mark flips back");
    a.announce("Not saved", true);
    assert_eq!(a.err, "Not saved");
    // a watched place speaks a new message once
    let mut w = Announcer::default();
    w.watch("toast", Some(("Added A-02".into(), false)));
    let said = w.msg.clone();
    w.watch("toast", Some(("Added A-02".into(), false)));
    assert_eq!(w.msg, said);
    // a message that is gone leaves the region empty, and the same words said again are heard
    w.watch("toast", None);
    assert!(w.msg.is_empty());
    w.watch("toast", Some(("Added A-02".into(), false)));
    assert_eq!(w.msg, said);
}

#[test]
fn a_toast_and_a_refusal_reach_the_two_live_regions() {
    let mut p = page("live");
    p.t.say("Added A-02 \u{2014} choose its fitting", false);
    let mut h = harness(p);
    let polite = h.get_by_role(Role::Status);
    assert_eq!(polite.accesskit_node().live(), Live::Polite);
    assert!(polite.accesskit_node().label().is_some_and(|l| l.contains("Added A-02")));
    h.state_mut().t.say("Not cut \u{2014} a face will not fit", true);
    h.run_steps(3);
    let assertive = h.get_by_role(Role::Alert);
    assert_eq!(assertive.accesskit_node().live(), Live::Assertive);
    assert!(assertive.accesskit_node().label().is_some_and(|l| l.contains("Not cut")));
}

#[test]
fn esc_closes_the_top_window_and_then_retires_the_toast() {
    let mut p = page("esc");
    p.picker = true;
    p.run.open = true;
    p.t.say("Deleted A-03", false);
    let mut h = harness(p);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!(h.state().picker && h.state().run.open), "one window closed");
    assert!(h.state().t.toast.is_some(), "the toast waits while a window is open");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().picker && !h.state().run.open);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().t.toast.is_none(), "with no window open Esc retires the toast");
}

#[test]
fn help_diagnostics_writes_the_package_and_says_where_it_is() {
    let mut p = page("diag");
    p.t.load_sample_job();
    let out = p.setup.out_root.clone();
    let mut h = harness(p);
    h.get_by_label("HELP").click();
    h.run_steps(3);
    h.get_by_label("DIAGNOSTICS...").click();
    h.run_steps(4);
    let win = h.state().diag.clone();
    assert!(win.open, "the window is open");
    assert!(win.err.is_empty(), "{}", win.err);
    let (path, _, _) = win.made.clone().expect("a package was made");
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(file.starts_with("almostcam-diagnostics-") && file.ends_with(".zip"));
    assert!(path.starts_with(&out) && path.is_file());
    assert!(h.query_all_by_label("A diagnostics file was written:").next().is_some());
    // the package holds the classic's parts and never a licence
    let zip = std::fs::read(&path).unwrap();
    let text = String::from_utf8_lossy(&zip).to_string();
    for part in ["versions.json", "platform.json", "options.json", "README.txt"] {
        assert!(text.contains(part), "{part} is in the package");
    }
    assert!(!text.to_lowercase().contains("license.json"));
    h.get_by_label("CLOSE").click();
    h.run_steps(3);
    assert!(!h.state().diag.open);
}
