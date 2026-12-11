//! The shell's windows and panes: Esc closes every window, Tab stays inside a modal one, the
//! tray gives a window back when its opener is used again, the side panes fold, resize, reset and
//! are remembered, and the picker is the classic's wide one.

use almostcam_engine::Standards;
use almostcam_page::ui::chrome::{is_minimised, rect_of};
use almostcam_page::ui::importwin::{ImportReport, TableWin};
use almostcam_page::ui::panes::{self, STRIP};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT as _, Queryable as _};
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("almostcam-page-shell6-{tag}-{}", std::process::id()))
}

fn page(tag: &str) -> Page {
    let d = dir(tag);
    Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: None, jobs_dir: d })
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1000.0)).with_step_dt(0.05).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())))
        .next()
        .unwrap_or_else(|| panic!("no control {label}"))
        .click();
    h.run_steps(3);
}

fn has(h: &Harness<'static, Page>, label: &str) -> bool {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.label().as_deref() == Some(l.as_str()))).next().is_some()
}

#[test]
fn esc_closes_the_windows_the_classic_closes_that_this_page_left_out() {
    let mut p = page("esc");
    p.tab = Tab::Nest;
    p.nest.label_card = Some((vec![("Piece".into(), "A-01".into())], Pos2::new(300.0, 300.0)));
    p.jf.table = Some(TableWin::new("in"));
    p.jf.report = Some(ImportReport::default());
    let mut h = harness(p);
    for _ in 0..3 {
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    let s = h.state();
    assert!(s.nest.label_card.is_none(), "the piece label card");
    assert!(s.jf.table.is_none(), "the takeoff table window");
    assert!(s.jf.report.is_none(), "the import report");
}

fn focused_inside(h: &Harness<'static, Page>, title: &str) -> Option<bool> {
    let win = rect_of(&h.ctx, title)?;
    let f = h.root().children_recursive().find(|n| n.is_focused())?;
    Some(win.contains(f.rect().center()))
}

#[test]
fn tab_stays_inside_a_modal_window_and_comes_round() {
    let mut p = page("tab");
    p.run.open = true;
    let mut h = harness(p);
    let mut seen = 0;
    for k in 0..25 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        match focused_inside(&h, "ADD A STRAIGHT RUN") {
            Some(true) => seen += 1,
            Some(false) => panic!("Tab number {k} left the window"),
            None => {}
        }
    }
    assert!(seen >= 20, "the keyboard stayed on the window's own controls ({seen} of 25)");
}

fn tab_of(h: &Harness<'static, Page>) -> Tab {
    h.state().tab
}

#[test]
fn a_click_behind_a_modal_window_does_not_reach_the_tab_bar() {
    let mut p = page("backdrop");
    p.run.open = true;
    let mut h = harness(p);
    assert_eq!(tab_of(&h), Tab::Takeoff);
    // a pointer click on a tab of the bar behind the modal window is taken by its backdrop
    let nest = format!("NEST ({})", h.state().t.sheets.unwrap_or(0));
    click(&mut h, &nest);
    assert_eq!(tab_of(&h), Tab::Takeoff, "the tab bar answered a click behind a modal window");
    assert!(h.state().run.open, "the window is still there");
    // the same click goes through when the window is gone
    h.state_mut().run.open = false;
    h.run_steps(4);
    let nest = format!("NEST ({})", h.state().t.sheets.unwrap_or(0));
    click(&mut h, &nest);
    assert_eq!(tab_of(&h), Tab::Nest);
}

#[test]
fn a_window_in_the_tray_does_not_block_what_is_behind_it_and_a_non_modal_one_never_does() {
    let mut p = page("backdrop2");
    p.run.open = true;
    let mut h = harness(p);
    click(&mut h, "Minimize add a straight run to the tray");
    let nest = format!("NEST ({})", h.state().t.sheets.unwrap_or(0));
    click(&mut h, &nest);
    assert_eq!(tab_of(&h), Tab::Nest, "a window in the tray is not modal");
    // the piece label card is not modal in the classic
    h.state_mut().run.open = false;
    h.state_mut().tab = Tab::Nest;
    h.state_mut().nest.label_card = Some((vec![("Piece".into(), "A-01".into())], Pos2::new(300.0, 300.0)));
    h.run_steps(4);
    assert!(has(&h, "PIECE LABEL"), "the card is drawn");
    click(&mut h, "TAKEOFF");
    assert_eq!(tab_of(&h), Tab::Takeoff, "the piece label card is not modal");
}

#[test]
fn an_opener_used_again_brings_a_window_back_from_the_tray() {
    let mut p = page("tray");
    p.run.open = true;
    let mut h = harness(p);
    click(&mut h, "Minimize add a straight run to the tray");
    assert!(is_minimised(&h.ctx, "ADD A STRAIGHT RUN"));
    h.state_mut().run.open = true;
    h.state_mut().open_again("ADD A STRAIGHT RUN");
    h.run_steps(3);
    assert!(!is_minimised(&h.ctx, "ADD A STRAIGHT RUN"));
}

fn drag(h: &mut Harness<'static, Page>, from: Pos2, to: Pos2) {
    h.event(Event::PointerMoved(from));
    h.run_steps(2);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    for k in 1..=6 {
        h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 6.0)));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(3);
}

fn load(h: &mut Harness<'static, Page>) {
    h.state_mut().t.load_sample_job();
    h.run_steps(3);
}

#[test]
fn a_splitter_resizes_a_pane_and_a_double_click_puts_it_back() {
    let mut h = harness(page("split"));
    load(&mut h);
    let before = panes::cols(&[panes::TO_LEFT], &[h.state().lay.st("toLeft")], 1500.0, 520.0).width[0];
    assert_eq!(before, panes::TO_LEFT.def);
    // the splitter is a slider named for its pane
    let s = h.get_by_label("Resize the fitting library and job items");
    let r = s.rect();
    drag(&mut h, r.center(), r.center() + egui::vec2(90.0, 0.0));
    let w = h.state().lay.st("toLeft").size.expect("a width is kept");
    assert!(w > panes::TO_LEFT.def + 40.0, "{w}");
    // a double click puts it back
    let r = h.get_by_label("Resize the fitting library and job items").rect();
    let c = r.center();
    h.event(Event::PointerMoved(c));
    h.run_steps(2);
    for _ in 0..2 {
        h.event(Event::PointerButton { pos: c, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.event(Event::PointerButton { pos: c, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run_steps(3);
    assert_eq!(h.state().lay.st("toLeft").size, None, "back to the default");
}

#[test]
fn the_splitters_keys_move_it_and_enter_folds_the_pane() {
    let mut h = harness(page("splitkeys"));
    load(&mut h);
    h.get_by_label("Resize the specification panel").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(3);
    let w = h.state().lay.st("toProps").size.expect("moved");
    assert!(w > panes::TO_PROPS.def, "the right pane grows to the left: {w}");
    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::ArrowLeft);
    h.run_steps(3);
    assert!(h.state().lay.st("toProps").size.unwrap() >= w + 49.0, "Shift moves it 50");
    h.key_press(egui::Key::Home);
    h.run_steps(3);
    assert_eq!(h.state().lay.st("toProps").size, Some(panes::TO_PROPS.lo));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().lay.folded("toProps"));
}

#[test]
fn hide_folds_a_pane_to_a_strip_and_its_button_brings_it_back() {
    let mut h = harness(page("hide"));
    load(&mut h);
    click(&mut h, "Minimize the specification panel");
    assert!(h.state().lay.folded("toProps"));
    assert!(has(&h, "Restore Specification"), "the strip's button");
    assert!(!has(&h, "Minimize the specification panel"));
    let strip = h.get_by_label("Restore Specification").rect();
    assert!(strip.width() <= STRIP + 2.0, "{strip:?}");
    assert!(h.state().live.msg.contains("folded"), "a reader is told: {:?}", h.state().live.msg);
    click(&mut h, "Restore Specification");
    assert!(!h.state().lay.folded("toProps"));
    assert!(has(&h, "Minimize the specification panel"));
}

#[test]
fn the_layout_is_remembered_and_reset_layout_forgets_it() {
    let file = dir("kept").join("layout.json");
    let _ = std::fs::remove_file(&file);
    let mut p = page("kept");
    p.set_layout_file(file.clone());
    let mut h = harness(p);
    load(&mut h);
    click(&mut h, "Minimize the fitting library and job items");
    let kept: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).expect("written")).unwrap();
    assert_eq!(kept["win"]["toLeft"]["min"], true);
    // a new page reads it back
    let mut p2 = page("kept");
    p2.set_layout_file(file.clone());
    assert!(p2.lay.folded("toLeft"));
    click(&mut h, "RESET LAYOUT");
    assert!(!h.state().lay.folded("toLeft"));
    assert!(!file.exists(), "the file goes with the layout");
}

#[test]
fn the_nest_and_cut_panes_fold_too() {
    let mut h = harness(page("tabs"));
    load(&mut h);
    h.state_mut().tab = Tab::Cut;
    h.run_steps(4);
    click(&mut h, "Minimize the program list");
    assert!(h.state().lay.folded("cList"));
    h.state_mut().tab = Tab::Nest;
    h.run_steps(4);
    click(&mut h, "Minimize the nest inspector");
    assert!(h.state().lay.folded("nInsp"));
}

#[test]
fn the_picker_is_the_wide_one_with_descriptions_and_the_search_has_the_keyboard() {
    let mut p = page("picker");
    p.picker = true;
    let h = harness(p);
    assert!(has(&h, "ALL FAMILIES") || has(&h, "All families"), "the family column");
    let f = h.root().children_recursive().find(|n| n.is_focused()).expect("something has the keyboard");
    assert_eq!(f.accesskit_node().label().as_deref(), Some("Find a fitting in the picker"));
    let big = rect_of(&h.ctx, "CHOOSE A FITTING").unwrap();
    assert!(big.width() > 1000.0, "the picker fills the frame: {big:?}");
    assert!(almostcam_page::ui::pickwin::card_columns(big.width()) >= 4);
}

#[test]
fn skip_to_the_page_hands_the_keyboard_to_the_first_control() {
    let mut h = harness(page("skippage"));
    h.state_mut().take_skip(almostcam_page::skip::Skip::Page);
    h.run_steps(6);
    let f = h.root().children_recursive().find(|n| n.is_focused()).expect("a control has the keyboard");
    assert_ne!(f.accesskit_node().label().as_deref(), Some("Page"), "not the anchor");
}

#[test]
fn ask_has_the_keyboard_in_its_line_and_enter_answers_with_the_primary_button() {
    use almostcam_page::ui::{Ask, AskWhat};
    let mut p = page("ask");
    p.jf.ask = Some(Ask {
        title: "SHEET NOTE".into(),
        body: vec!["Pin a note to the sheet.".into()],
        buttons: vec![("cancel", "CANCEL", false), ("yes", "ADD NOTE", true)],
        what: AskWhat::Note(0, 1.0, 2.0),
        input: Some(("Note".into(), String::new())),
    });
    let mut h = harness(p);
    let f = h.root().children_recursive().find(|n| n.is_focused()).expect("the line has the keyboard");
    assert_eq!(f.accesskit_node().role(), Role::TextInput);
    h.get_by_role_and_label(Role::TextInput, "Note").type_text("hello");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().jf.ask.is_none(), "Enter answered");
}
