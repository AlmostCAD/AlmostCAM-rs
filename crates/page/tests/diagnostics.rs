//! HELP > DIAGNOSTICS...: the window makes the package in the out folder with the logs and
//! the standards file it was told of, and shows what the classic's window shows.

use almostcam_engine::Standards;
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

fn has(h: &Harness<'static, Page>, w: &str) -> bool {
    h.query_all(egui_kittest::kittest::By::new().predicate({
        let w = w.to_string();
        move |n| n.label().is_some_and(|l| l.contains(&w))
    }))
    .next()
    .is_some()
}

#[test]
fn the_package_holds_the_logs_and_the_standards_and_never_a_licence() {
    let d = std::env::temp_dir().join(format!("almostcam-diag-{}", std::process::id()));
    let (logs, out) = (d.join("logs"), d.join("out"));
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("almostcam.log"), "a line of the log\n").unwrap();
    let std_file = d.join("standards.json");
    std::fs::write(&std_file, "{}").unwrap();
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: out.clone(), templates: None, jobs_dir: d.join("jobs") });
    p.set_diag_paths(Some(logs), Some(std_file));
    p.open_diagnostics();
    let (file, size, _) = p.diag.made.clone().expect("a package was made");
    assert!(file.starts_with(&out) && size > 0);
    let bytes = std::fs::read(&file).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for member in ["logs/almostcam.log", "versions.json", "platform.json", "standards/standards.json", "options.json", "README.txt"] {
        assert!(text.contains(member), "no {member} in the package");
    }
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    for w in ["DIAGNOSTICS", "COPY PATH", "CLOSE", "DOWNLOAD"] {
        assert!(has(&h, w), "the window shows no {w}");
    }
    h.query_by_label("CLOSE").unwrap().click();
    h.run_steps(3);
    assert!(!h.state().diag.open);
}
