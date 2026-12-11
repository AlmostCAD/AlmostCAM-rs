//! Window chrome: a window is moved by its title bar, sized by its edges and corners, maximised
//! and restored (the button or a double click on the title bar), and minimised to the tray where a
//! chip brings it back. A window that closes leaves the tray. Driven with the pointer.

use almostcam_engine::Standards;
use almostcam_page::ui::DxfWin;
use almostcam_page::ui::chrome::{is_minimised, rect_of};
use almostcam_page::{Page, PageSetup};
use egui::{Event, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};

const TITLE: &str = "LOAD DXF";

fn harness() -> Harness<'static, Page> {
    let d = std::env::temp_dir().join(format!("almostcam-page-chrome-{}", std::process::id()));
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: None, jobs_dir: d.join("jobs") });
    p.dxf_win = Some(DxfWin::default());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(0.05).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(5);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != egui::accesskit::Role::Label && n.label().as_deref() == Some(l.as_str())))
        .next()
        .unwrap_or_else(|| panic!("no control {label}"))
        .click();
    h.run_steps(3);
}

fn has(h: &Harness<'static, Page>, label: &str) -> bool {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.label().as_deref() == Some(l.as_str()))).next().is_some()
}

fn press(h: &mut Harness<'static, Page>, at: Pos2, down: bool) {
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
}

#[test]
fn a_window_goes_to_the_tray_and_comes_back_from_its_chip() {
    let mut h = harness();
    let before = rect_of(&h.ctx, TITLE).expect("the window is drawn");
    click(&mut h, "Minimize load dxf to the tray");
    assert!(is_minimised(&h.ctx, TITLE));
    assert!(!has(&h, "Minimize load dxf to the tray"), "the window's own controls are gone");
    assert!(has(&h, "Restore Load dxf"), "a chip in the tray names it");
    click(&mut h, "Restore Load dxf");
    assert!(!is_minimised(&h.ctx, TITLE));
    assert!(has(&h, "Minimize load dxf to the tray"));
    assert_eq!(rect_of(&h.ctx, TITLE).map(|r| r.min), Some(before.min), "it comes back where it was");
}

#[test]
fn a_window_that_closes_leaves_the_tray() {
    let mut h = harness();
    click(&mut h, "Minimize load dxf to the tray");
    h.state_mut().dxf_win = None;
    h.run_steps(3);
    assert!(!has(&h, "Restore Load dxf"), "the chip goes with the window");
    h.state_mut().dxf_win = Some(DxfWin::default());
    h.run_steps(3);
    assert!(!is_minimised(&h.ctx, TITLE), "a window opened again is not in the tray");
    assert!(has(&h, "Minimize load dxf to the tray"));
}

#[test]
fn maximise_fills_the_frame_and_restore_puts_it_back() {
    let mut h = harness();
    let before = rect_of(&h.ctx, TITLE).unwrap();
    click(&mut h, "Maximize load dxf");
    h.run_steps(3);
    let big = rect_of(&h.ctx, TITLE).unwrap();
    assert!(big.width() > before.width() * 2.0 && big.height() > before.height() * 2.0, "{big:?} against {before:?}");
    assert!(big.width() > 1300.0 && big.height() > 800.0, "it fills the frame");
    click(&mut h, "Restore the size of load dxf");
    h.run_steps(3);
    let back = rect_of(&h.ctx, TITLE).unwrap();
    assert!((back.width() - before.width()).abs() < 2.0 && (back.height() - before.height()).abs() < 2.0, "{back:?} against {before:?}");
    assert!((back.min.x - before.min.x).abs() < 2.0 && (back.min.y - before.min.y).abs() < 2.0);
}

#[test]
fn a_double_click_on_the_title_bar_maximises() {
    let mut h = harness();
    let before = rect_of(&h.ctx, TITLE).unwrap();
    let bar = Pos2::new(before.min.x + 30.0, before.min.y + 10.0);
    h.event(Event::PointerMoved(bar));
    h.run_steps(2);
    // two clicks a frame apart (0.05 s), well inside a double click's time
    for _ in 0..2 {
        press(&mut h, bar, true);
        press(&mut h, bar, false);
        h.step();
    }
    h.run_steps(4);
    let big = rect_of(&h.ctx, TITLE).unwrap();
    assert!(big.width() > before.width() * 2.0, "{big:?} against {before:?}; bar at {bar:?}; minimised {}", is_minimised(&h.ctx, TITLE));
}

#[test]
fn a_corner_drag_widens_the_window() {
    let mut h = harness();
    let before = rect_of(&h.ctx, TITLE).unwrap();
    let corner = before.max - egui::vec2(2.0, 2.0);
    h.event(Event::PointerMoved(corner));
    h.run_steps(2);
    press(&mut h, corner, true);
    for k in 1..=4 {
        h.event(Event::PointerMoved(corner + egui::vec2(20.0 * k as f32, 14.0 * k as f32)));
        h.run_steps(1);
    }
    press(&mut h, corner + egui::vec2(80.0, 56.0), false);
    h.run_steps(3);
    let after = rect_of(&h.ctx, TITLE).unwrap();
    // egui's window is as tall as what it shows: an edge changes its width (and the height follows the lines that wrap)
    assert!(after.width() > before.width() + 40.0, "{after:?} against {before:?}");
    assert!((after.min.x - before.min.x).abs() < 2.0, "the far corner moved, not the near one");
}

#[test]
fn a_drag_on_the_title_bar_moves_the_window() {
    let mut h = harness();
    let before = rect_of(&h.ctx, TITLE).unwrap();
    let bar = Pos2::new(before.min.x + 30.0, before.min.y + 10.0);
    h.event(Event::PointerMoved(bar));
    h.run_steps(2);
    press(&mut h, bar, true);
    for k in 1..=4 {
        h.event(Event::PointerMoved(bar + egui::vec2(25.0 * k as f32, 15.0 * k as f32)));
        h.run_steps(1);
    }
    press(&mut h, bar + egui::vec2(100.0, 60.0), false);
    h.run_steps(3);
    let after = rect_of(&h.ctx, TITLE).unwrap();
    assert!(after.min.x > before.min.x + 50.0 && after.min.y > before.min.y + 30.0, "{after:?} against {before:?}");
    assert!((after.width() - before.width()).abs() < 2.0, "moving does not size it");
}

fn click_pointer(h: &mut Harness<'static, Page>, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.run_steps(2);
    press(h, at, true);
    h.step();
    press(h, at, false);
    h.run_steps(3);
}

fn node_rect(h: &Harness<'static, Page>, label: &str) -> egui::Rect {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != egui::accesskit::Role::Label && n.label().as_deref() == Some(l.as_str())))
        .next()
        .unwrap_or_else(|| panic!("no control {label}"))
        .rect()
}

#[test]
fn the_buttons_sit_in_the_title_bar_and_answer_the_pointer_there() {
    let mut h = harness();
    let win = rect_of(&h.ctx, TITLE).unwrap();
    let (min, max) = (node_rect(&h, "Minimize load dxf to the tray"), node_rect(&h, "Maximize load dxf"));
    let first_row = node_rect(&h, "CANCEL");
    // in the bar: at the window's top, above the first row of what the window holds, and at its right
    for (name, r) in [("minimise", min), ("maximise", max)] {
        assert!(r.min.y - win.min.y < 32.0, "{name} at {r:?} is not in the title bar of {win:?}");
        assert!(r.center().y < first_row.center().y, "{name} is not above the window's own rows");
        assert!(r.center().x > win.center().x, "{name} is not at the bar's right");
    }
    assert!(min.max.x <= max.min.x, "minimise is left of maximise, as the classic's bar has them");
    // a pointer press and release where the maximise button sits maximises
    click_pointer(&mut h, max.center());
    let big = rect_of(&h.ctx, TITLE).unwrap();
    assert!(big.width() > win.width() * 2.0, "{big:?} against {win:?}");
    // and the restore button, which sits in the same place of the bar, brings it back
    let back = node_rect(&h, "Restore the size of load dxf");
    click_pointer(&mut h, back.center());
    assert!(rect_of(&h.ctx, TITLE).unwrap().width() < big.width() / 2.0);
    // a pointer click on the minimise button sends it to the tray
    let min = node_rect(&h, "Minimize load dxf to the tray");
    click_pointer(&mut h, min.center());
    assert!(is_minimised(&h.ctx, TITLE));
}

mod height {
    use almostcam_page::ui::chrome::{Win, rect_of};
    use egui_kittest::Harness;

    const SCREEN_H: f32 = 500.0;

    fn rows(n: usize) -> Harness<'static, usize> {
        let mut h = Harness::builder().with_size(egui::vec2(800.0, SCREEN_H)).build_ui_state(
            |ui, n: &mut usize| {
                Win::new("ROWS").collapsible(false).show(ui.ctx(), |ui| {
                    for i in 0..*n {
                        ui.label(format!("row number {i}"));
                    }
                });
            },
            n,
        );
        h.run_steps(8);
        h
    }

    #[test]
    fn a_window_is_as_tall_as_its_rows_and_never_runs_past_the_screen() {
        let mut h = rows(3);
        let few = rect_of(&h.ctx, "ROWS").unwrap();
        *h.state_mut() = 12;
        h.run_steps(8);
        let more = rect_of(&h.ctx, "ROWS").unwrap();
        assert!(more.height() > few.height() + 100.0, "{more:?} against {few:?}");
        *h.state_mut() = 400;
        h.run_steps(8);
        let many = rect_of(&h.ctx, "ROWS").unwrap();
        assert!(many.min.y >= -0.5 && many.max.y <= SCREEN_H + 0.5, "the window {many:?} runs past a screen {SCREEN_H} high");
        assert!(many.height() > more.height() && many.height() > SCREEN_H * 0.8, "it takes the screen it can: {many:?}");
        *h.state_mut() = 3;
        h.run_steps(8);
        let again = rect_of(&h.ctx, "ROWS").unwrap();
        assert!(again.height() < more.height(), "it follows its content down too: {again:?} against {more:?}");
    }
}
