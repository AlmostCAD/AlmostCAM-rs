//! Every floating window: it settles at a size (a window that grows with every frame pushes its
//! buttons out of its own frame, where a pointer cannot reach them), and the pointer's click on
//! its close button closes it.

use almostcam_engine::Standards;
use almostcam_page::ui::chrome::rect_of;
use almostcam_page::ui::{DxfWin, ImportWin, SaveWin};
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};

struct Case {
    title: &'static str,
    open: fn(&mut Page),
    close: &'static str,
    closed: fn(&Page) -> bool,
}

fn cases() -> Vec<Case> {
    vec![
        Case { title: "LOAD DXF", open: |p| p.dxf_win = Some(DxfWin::default()), close: "CANCEL", closed: |p| p.dxf_win.is_none() },
        Case { title: "IMPORT JOB FILE", open: |p| p.jf.imp = Some(ImportWin::default()), close: "CANCEL", closed: |p| p.jf.imp.is_none() },
        Case { title: "SAVE JOB", open: |p| p.jf.save = Some(SaveWin::default()), close: "CANCEL", closed: |p| p.jf.save.is_none() },
        Case { title: "ADD A STRAIGHT RUN", open: |p| p.run.open = true, close: "CANCEL", closed: |p| !p.run.open },
        Case { title: "LABEL DESIGNER", open: |p| p.open_label_designer(), close: "CLOSE", closed: |p| !p.designer.open },
        Case { title: "FIRST-CUT CHECKLIST", open: |p| { let d = p.setup.standards.data.clone(); p.first.open_checklist(&d) }, close: "Close the first-cut checklist", closed: |p| p.first.check.is_none() },
        Case { title: "DIAGNOSTICS", open: |p| p.open_diagnostics(), close: "CLOSE", closed: |p| !p.diag.open },
    ]
}

fn page(tag: &str) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-windows-{tag}-{}", std::process::id()));
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: Some(d.join("tpl")), jobs_dir: d.join("jobs") });
    p.open_files = false;
    p
}

fn harness(p: Page) -> Harness<'static, Page> {
    Harness::builder().with_size(egui::vec2(1500.0, 1000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p)
}

#[test]
fn no_window_grows_while_it_sits_there() {
    for c in cases() {
        let mut p = page("grow");
        (c.open)(&mut p);
        let mut h = harness(p);
        h.run_steps(8);
        let a = rect_of(&h.ctx, c.title).unwrap_or_else(|| panic!("{} is not drawn", c.title));
        h.run_steps(8);
        let b = rect_of(&h.ctx, c.title).unwrap();
        assert!((a.height() - b.height()).abs() < 1.0 && (a.width() - b.width()).abs() < 1.0, "{} went from {a:?} to {b:?} while nothing happened", c.title);
    }
}

#[test]
fn the_pointer_closes_each_window_from_its_close_button() {
    for c in cases() {
        let mut p = page("close");
        (c.open)(&mut p);
        let mut h = harness(p);
        h.run_steps(6);
        let want = c.close;
        let node = h
            .query_all(By::new().predicate(move |n| n.role() != egui::accesskit::Role::Label && n.label().as_deref() == Some(want)))
            .last()
            .unwrap_or_else(|| panic!("{} has no {want} control", c.title));
        let (win, at) = (rect_of(&h.ctx, c.title).unwrap(), node.rect());
        assert!(win.contains_rect(at), "{}: {want} at {at:?} is outside the window {win:?}", c.title);
        node.click();
        h.run_steps(4);
        assert!((c.closed)(h.state()), "{}: a click on {want} did not close it", c.title);
    }
}
