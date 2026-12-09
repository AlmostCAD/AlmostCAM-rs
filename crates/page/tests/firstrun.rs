//! The FIRST RUN setup card and the first-cut checklist window: the lines the window draws held
//! to the classic's own `docLines` (`tools/golden/page_firstrun.py`), and the card driven as a
//! person drives it.

use almostcam_engine::Standards;
use almostcam_page::firstrun::{FirstRun, Kind, doc_lines};
use almostcam_page::shell::Profile;
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::Value;
use std::path::PathBuf;

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-first-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_checklist_window_draws_the_lines_the_classic_draws() {
    let gold: Vec<Value> = serde_json::from_str(include_str!("data/doclines_words.json")).unwrap();
    for g in gold {
        let got: Vec<(String, String)> = doc_lines(g["text"].as_str().unwrap())
            .into_iter()
            .map(|(k, t)| (match k { Kind::H1 => "h1", Kind::H2 => "h2", Kind::Li => "li", Kind::P => "p" }.to_string(), t))
            .collect();
        let want: Vec<(String, String)> = g["classic"].as_array().unwrap().iter().map(|l| (l["k"].as_str().unwrap().to_string(), l["t"].as_str().unwrap().to_string())).collect();
        assert_eq!(got, want, "{}", g["text"]);
    }
}

fn first(tag: &str, neutral: bool) -> (FirstRun, Standards, PathBuf) {
    let d = temp(tag);
    let s = Standards::neutral();
    let mut f = FirstRun { dir: Some(d.join("app")), prefs: Some(d.join("jobs")), ..FirstRun::default() };
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::create_dir_all(d.join("jobs")).unwrap();
    f.start(&s.data, neutral);
    (f, s, d)
}

#[test]
fn the_setup_guide_opens_while_the_first_run_is_pending_and_ticks_are_kept() {
    let (mut f, s, d) = first("ticks", true);
    assert!(f.open && f.pending() && f.available());
    let items = f.items();
    assert!(!items.is_empty(), "the neutral standards still carry VERIFY flags");
    assert!(f.progress().starts_with(&format!("0 / {}", items.len())));
    f.toggle(&items[0].key);
    assert!(f.progress().starts_with("1 / "));
    // the tick is the page's own choice: a new run of the page reads it back
    let mut g = FirstRun { dir: f.dir.clone(), prefs: f.prefs.clone(), ..FirstRun::default() };
    g.start(&s.data, true);
    assert!(g.items()[0].on);
    // DONE - HIDE SETUP: the engine records it and the guide stays shut on the next run
    assert_eq!(f.done_label(), "DONE \u{2014} HIDE SETUP");
    f.finish(&s.data, true);
    assert!(!f.open && !f.pending());
    assert_eq!(f.done_label(), "CLOSE");
    let mut h = FirstRun { dir: f.dir.clone(), prefs: f.prefs.clone(), ..FirstRun::default() };
    assert!(!h.start(&s.data, true));
    let _ = d;
}

#[test]
fn a_shop_with_its_own_standards_is_not_asked_to_set_up() {
    let (f, _, _) = first("own", false);
    assert!(!f.open && !f.pending());
    assert!(f.intro().starts_with("This shop has its own standards profile."));
}

fn page(tag: &str) -> Page {
    let d = temp(tag);
    let s = Standards::neutral();
    let mut p = Page::new(PageSetup { standards: s, out_root: d.join("out"), templates: None, jobs_dir: d.join("jobs") });
    p.profile = Some(Profile { name: "Neutral".into(), neutral: true });
    p.set_first_run(d.join("app"));
    p
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 7000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != Role::Label && n.label().as_deref() == Some(l.as_str()))).next().unwrap_or_else(|| panic!("no control {label}")).click();
    h.run_steps(3);
}

fn shows_containing(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| n.label().is_some_and(|l| l.contains(p.as_str())) || n.value().is_some_and(|v| v.contains(p.as_str())))).next().is_some()
}

#[test]
fn a_pending_first_run_opens_on_the_standards_tab_and_the_checklist_can_be_read() {
    let mut h = harness(page("ui"));
    assert_eq!(h.state().tab, Tab::Standards);
    assert!(shows_containing(&h, "FIRST ARTICLES TICKED"));
    assert!(shows_containing(&h, "STEP 1"));
    click(&mut h, "Print the first-cut checklist");
    assert!(shows_containing(&h, "AlmostCAM first-cut checklist"));
    // PRINT makes a PDF of it (and hands it to the PDF viewer when the page may)
    h.state_mut().open_files = false;
    // the window's lines wrap to the width it settles at over a few frames; a click before that lands where the button was
    h.run_steps(20);
    click(&mut h, "PRINT");
    let pdf = h.state().setup.out_root.join("first_cut_checklist.pdf");
    let note = h.state().first.note.clone();
    assert!(std::fs::read(&pdf).unwrap_or_else(|e| panic!("{e}: {} (the note says: {note})", pdf.display())).starts_with(b"%PDF-"));
    assert!(shows_containing(&h, "print it from there"));
    click(&mut h, "Close the first-cut checklist");
    assert!(!shows_containing(&h, "AlmostCAM first-cut checklist"));
    // DONE hides the guide; SETUP GUIDE brings it back
    click(&mut h, "DONE \u{2014} HIDE SETUP");
    assert!(!shows_containing(&h, "FIRST ARTICLES TICKED"));
    click(&mut h, "Setup guide");
    assert!(shows_containing(&h, "FIRST ARTICLES TICKED"));
}
