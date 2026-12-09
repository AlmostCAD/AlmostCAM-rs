//! CHOOSE FILE...: a window with a file line asks the app for the system's dialog and takes the
//! chosen file; a page that cannot show one keeps the typed line and shows no button.

use almostcam_engine::Standards;
use almostcam_page::pick::{PickFor, Picked};
use almostcam_page::ui::DxfWin;
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use std::path::PathBuf;

fn page(native: bool) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-pick-{}", std::process::id()));
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: None, jobs_dir: d.join("jobs") });
    p.native_pick = native;
    p.dxf_win = Some(DxfWin::default());
    p
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn choose<'a>(h: &'a Harness<'static, Page>) -> Option<egui_kittest::Node<'a>> {
    h.query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.starts_with("Choose a DXF drawing")))).next()
}

#[test]
fn choose_file_asks_for_the_dialog_and_takes_the_file() {
    let mut h = harness(page(true));
    choose(&h).expect("a CHOOSE FILE button").click();
    h.run_steps(3);
    let asked = h.state_mut().take_picks();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].what, PickFor::Dxf);
    assert!(asked[0].filters.iter().any(|(_, e)| e.iter().any(|x| x == "dxf")), "the dialog offers .dxf files");
    // the answer goes into the window that asked
    h.state_mut().picked(PickFor::Dxf, Picked::File(PathBuf::from("/shop/plate.dxf")));
    assert_eq!(h.state().dxf_win.as_ref().map(|w| w.path.clone()), Some("/shop/plate.dxf".to_string()));
    // a closed dialog changes nothing
    h.state_mut().picked(PickFor::Dxf, Picked::Cancelled);
    assert_eq!(h.state().dxf_win.as_ref().map(|w| w.path.clone()), Some("/shop/plate.dxf".to_string()));
    // a dialog that could not be shown says so in the window
    h.state_mut().picked(PickFor::Dxf, Picked::Unavailable("no portal".into()));
    assert_eq!(h.state().dxf_win.as_ref().map(|w| w.err.clone()), Some("no portal".to_string()));
}

#[test]
fn without_a_dialog_the_typed_path_is_all_there_is() {
    let mut h = harness(page(false));
    assert!(choose(&h).is_none());
    assert!(h.state_mut().take_picks().is_empty());
}
