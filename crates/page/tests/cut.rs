//! The Cut Programs tab: its words held to the classic page's (the Python engine's own job
//! geometry run through the classic page's formulas, `tools/golden/page_cut_words.py`), and
//! its COPY, SAVE .CNC and PRINT driven as a person drives them.

use almostcam_engine::{Job, Standards};
use almostcam_page::cut::{self, CutView};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job_file(name: &str) -> (Job, Standards) {
    let raw: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join(format!("tools/golden/jobs/{name}.json"))).unwrap(),
    )
    .unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = raw.get("standards") {
        std.merge(over);
    }
    let mut eng = raw.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "geometry", "dxf", "nest"] {
        eng.remove(k);
    }
    (Job::from_value(&Value::Object(eng)).unwrap(), std)
}

#[test]
fn the_list_and_head_words_are_the_classic_pages() {
    let want: Value = serde_json::from_str(include_str!("data/cut_words.json")).unwrap();
    for (name, rows) in want.as_object().unwrap() {
        let (job, std) = job_file(name);
        let geo = almostcam_labels::job_geometry::job_geometry(&job, &std, true).unwrap();
        let v: CutView = cut::view_of(&geo, &std);
        let rows = rows.as_array().unwrap();
        assert_eq!(v.programs.len(), rows.len(), "{name}");
        for (p, r) in v.programs.iter().zip(rows) {
            assert_eq!(
                [
                    p.name.as_str(),
                    p.meta.as_str(),
                    p.stock.as_str(),
                    p.sum.as_str()
                ],
                [
                    r[0].as_str().unwrap(),
                    r[1].as_str().unwrap(),
                    r[2].as_str().unwrap(),
                    r[3].as_str().unwrap()
                ],
                "{name}"
            );
        }
    }
}

#[test]
fn a_job_cut_wholly_on_the_coil_line_has_no_table_program_and_says_why() {
    let geo = serde_json::json!({"coil_width": 60.0, "sheets": [], "programs": [], "coil_line": {"sheets": 2, "batches": [{"gauge": "24", "material": "galvanized", "cuts": [{"text": "20x12 x 48", "qty": 3}]}]}});
    let mut v = cut::view_of(&geo, &Standards::neutral());
    assert!(v.all_line && v.programs.is_empty());
    v.note = cut::note_for(&v, &cut::coil_line_text(&geo), "");
    assert_eq!(
        v.note,
        "Everything in this job goes to the coil line \u{2014} no table programs. Coil line: 2 sheets to shear \u{2014} 20x12 x 48 \u{d7} 3 (24 ga galvanized)."
    );
    assert!(v.why_off(0).starts_with("No table program"));
    assert_eq!(
        v.text(0),
        "No table program \u{2014} everything goes to the coil line."
    );
}

fn out_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-cut-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn harness(tag: &str) -> Harness<'static, Page> {
    let mut page = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: out_dir(tag),
        templates: None,
        jobs_dir: out_dir(&format!("{tag}-jobs")),
    });
    page.open_files = false;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new().predicate(move |n| {
            n.role() == Role::Button && n.label().as_deref() == Some(l.as_str())
        }),
    )
    .next()
    .unwrap_or_else(|| panic!("no button {label}"))
    .click();
    h.run_steps(3);
}

fn shows_containing(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| {
        n.label().is_some_and(|l| l.contains(p.as_str()))
            || n.value().is_some_and(|v| v.contains(p.as_str()))
    }))
    .next()
    .is_some()
}

fn open_cut(h: &mut Harness<'static, Page>) {
    h.state_mut().tab = Tab::Cut;
    h.run_steps(3);
}

#[test]
fn an_empty_job_offers_the_way_to_a_program() {
    let mut h = harness("empty");
    h.state_mut().t.items.clear();
    h.state_mut().t.sel = None;
    open_cut(&mut h);
    assert!(shows_containing(&h, "CUT PROGRAMS (0)"));
    assert!(shows_containing(&h, "NO CUT PROGRAMS"));
    assert!(shows_containing(&h, "No programs yet"));
    click(&mut h, "GO TO TAKEOFF");
    assert_eq!(h.state().tab, Tab::Takeoff);
    open_cut(&mut h);
    click(&mut h, "LOAD SAMPLE JOB");
    assert_eq!(h.state().t.items.len(), 3);
    h.run_steps(3);
    assert!(
        shows_containing(&h, "CUT PROGRAMS (") && !shows_containing(&h, "CUT PROGRAMS (0)"),
        "the sample job's sheet is a program"
    );
}

#[test]
fn copy_save_and_print_hand_over_the_engines_own_program() {
    let mut h = harness("acts");
    open_cut(&mut h);
    assert!(shows_containing(&h, "CUT PROGRAMS (") && !shows_containing(&h, "CUT PROGRAMS (0)"));
    assert!(shows_containing(&h, "G-CODE \u{2014} 1001-001.cnc"));
    assert!(shows_containing(&h, "1 parts") || shows_containing(&h, "parts \u{b7}"));
    // the engine's own text: what GENERATE JOB writes
    let dir = out_dir("acts").join("1001");
    click(&mut h, "COPY");
    let copied = h
        .state()
        .copied
        .clone()
        .expect("COPY put the program on the clipboard");
    assert!(
        copied.contains("G0") || copied.contains("G1") || copied.contains('M'),
        "a G-code text: {}",
        &copied[..copied.len().min(80)]
    );
    assert!(shows_containing(
        &h,
        "1001-001.cnc copied \u{2014} paste it where you need it."
    ));
    click(&mut h, "SAVE .CNC");
    let saved = std::fs::read_to_string(dir.join("1001-001.cnc")).unwrap();
    assert_eq!(saved, copied);
    h.state_mut().generate(false);
    let generated = std::fs::read_to_string(dir.join("1001-001.cnc")).unwrap();
    assert_eq!(
        generated.replace("\r\n", "\n"),
        copied,
        "SAVE .CNC and GENERATE JOB write the same program (GENERATE JOB's file has Windows line ends)"
    );
    open_cut(&mut h);
    click(&mut h, "PRINT");
    // the program on paper: a PDF in the job's folder (handed to the viewer when the page may)
    let pdf = std::fs::read(dir.join("1001-001.cnc-print.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && pdf.ends_with(b"%%EOF\n"));
    assert!(shows_containing(&h, "print that file"));
    let _ = std::fs::remove_dir_all(&h.state().setup.out_root);
}

#[test]
fn a_program_changes_with_the_job_and_a_note_stays_with_its_program() {
    let mut h = harness("chg");
    open_cut(&mut h);
    click(&mut h, "COPY");
    let first = h.state().copied.clone().unwrap();
    h.state_mut().t.set_field("len", "36");
    h.run_steps(3);
    assert!(
        !shows_containing(&h, "copied \u{2014} paste it"),
        "the note belongs to the program it was about"
    );
    click(&mut h, "COPY");
    assert_ne!(
        h.state().copied.clone().unwrap(),
        first,
        "the program is made again from the job as it stands"
    );
}
