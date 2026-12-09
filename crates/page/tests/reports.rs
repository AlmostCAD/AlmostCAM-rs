//! Job Files: the reports written from the takeoff, the file words and times the table
//! prints, the order of the folder, and a copy to the Downloads folder.

use almostcam_engine::Standards;
use almostcam_page::files;
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "almostcam-page-reports-{tag}-{}",
        std::process::id()
    ));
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

/// The words the classic page's own `fileType` gave these names (run under node).
const CLASSIC_TYPES: &[(&str, &str)] = &[
    ("7001-RC1-A1.cnc", "Recut program"),
    ("7001-RC2-sheet-2.dxf", "Recut DXF"),
    ("7001-RC1-labels.pdf", "Recut labels - print sheet"),
    ("7001-RC3-labels.zpl", "Recut labels - thermal (ZPL)"),
    ("7001-RC1-notes.txt", "Recut file"),
    ("7001-labels-RP2.pdf", "Label reprint - print sheet"),
    ("7001-labels-RP12.zpl", "Label reprint - thermal (ZPL)"),
    ("7001-coil.csv", "Coil line list - CSV"),
    ("7001-coil.txt", "Coil line job"),
    (
        "7001-coil-labels.pdf",
        "Coil line sheet labels - print sheet",
    ),
    (
        "7001-coil-labels.zpl",
        "Coil line sheet labels - thermal (ZPL)",
    ),
    ("7001-1.cnc", "Vulcan G-code"),
    ("7001-A.nc", "Machine program"),
    ("7001-A.TAP", "Machine program"),
    ("7001-A.gcode", "Machine program"),
    ("7001-A.dxf", "DXF - nest"),
    ("7001-labels.pdf", "Piece labels - print sheet"),
    ("7001-labels.zpl", "Piece labels - thermal (ZPL)"),
    ("7001-shop-ticket.pdf", "Shop ticket - PDF"),
    ("7001-shop-ticket.csv", "Shop ticket - CSV"),
    ("7001-cut-list.pdf", "Cut list - PDF"),
    ("7001-cut-list.csv", "Cut list - CSV"),
    ("7001-SKIPPED.txt", "Items not cut"),
    ("7001-job.json", "Job snapshot"),
    ("7001.zip", "Archive"),
    ("7001-report.txt", "Job report"),
    ("7001-fitting-count.pdf", "Fitting count - PDF"),
    ("7001-metal-by-gauge.csv", "Metal by gauge - CSV"),
    ("7001-sheet-cut-list.pdf", "Cut list - PDF"),
    ("7001-pack.csv", "Pack - CSV"),
    ("notes.txt", "File"),
    ("7001-Vanes.pdf", "Vanes - PDF"),
    ("7001.PDF", "File"),
];

#[test]
fn file_words_are_the_classic_pages() {
    for (name, words) in CLASSIC_TYPES {
        assert_eq!(files::file_type(name), *words, "{name}");
    }
}

#[test]
fn sizes_and_times_read_as_the_classic_page_prints_them() {
    assert_eq!(files::bytes(812), "812 B");
    assert_eq!(files::bytes(1), "1 B");
    assert_eq!(files::bytes(100), "100 B");
    assert_eq!(files::bytes(1025), "1 KB");
    assert_eq!(files::bytes(3 * 1024 * 1024 / 2), "1.5 MB");
    almostcam_labels::local_time::pin_offset(Some(0));
    // 2026-10-09 13:29 UTC
    assert_eq!(files::when(1_791_552_540), "10/09/2026 1:29 PM");
    assert_eq!(files::time_of(1_791_552_540), "1:29 PM");
    almostcam_labels::local_time::pin_offset(None);
}

#[test]
fn every_report_is_written_beside_the_programs_and_named_in_the_toast() {
    let mut p = page("write");
    p.t.load_sample_job();
    p.t.job_number = "7003".into();
    let folder = p.setup.out_root.join("7003");
    for kind in ["shop_ticket", "cut_list", "fitting_count", "pack"] {
        for fmt in ["pdf", "csv"] {
            p.report_write(kind, fmt);
            let toast = p.t.toast.clone().expect("a toast");
            assert!(!toast.error, "{kind} {fmt}: {}", toast.msg);
            assert!(toast.msg.contains("written - 7003-"), "{}", toast.msg);
            let last = &p.fl.last[&format!("{kind}.{fmt}")];
            let bytes = std::fs::read(folder.join(&last.file)).expect("the file is there");
            if fmt == "pdf" {
                assert!(bytes.starts_with(b"%PDF"), "{kind}");
                assert!(last.pages.is_some_and(|n| n >= 1));
            } else {
                assert!(!bytes.is_empty() && last.pages.is_none());
            }
        }
    }
    // the table reads them with the classic's words
    let rows = files::list(&folder);
    assert!(
        rows.iter()
            .any(|r| files::file_type(&r.name) == "Shop ticket - PDF")
    );
    assert!(
        rows.iter()
            .any(|r| files::file_type(&r.name) == "Cut list - CSV")
    );
    let _ = std::fs::remove_dir_all(&p.setup.out_root);
}

#[test]
fn a_report_of_an_empty_job_says_to_add_an_item() {
    let mut p = page("empty");
    p.t.items.clear();
    p.report_write("shop_ticket", "pdf");
    let toast = p.t.toast.clone().expect("a toast");
    assert!(toast.error);
    assert_eq!(toast.msg, "Add at least one item first.");
    assert!(p.fl.last.is_empty());
}

#[test]
fn the_folder_is_listed_newest_first_and_a_copy_never_replaces_a_file() {
    let d = dir("list");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("b.txt"), "b").unwrap();
    std::fs::write(d.join("a.txt"), "a").unwrap();
    std::fs::write(d.join(".hidden"), "x").unwrap();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(d.join("b.txt"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    let names: Vec<String> = files::list(&d).into_iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        ["a.txt", "b.txt"],
        "newest first, no dot files, no folders"
    );
    let to = dir("downloads");
    std::fs::create_dir_all(&to).unwrap();
    let one = files::download(&d.join("a.txt"), &to).unwrap();
    let two = files::download(&d.join("a.txt"), &to).unwrap();
    assert_ne!(one, two);
    assert_eq!(std::fs::read(&two).unwrap(), b"a");
    assert!(files::download(&d.join("none.txt"), &to).is_err());
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&to);
}

#[test]
fn the_files_tab_shows_the_reports_and_a_click_writes_one() {
    let mut p = page("tab");
    p.t.load_sample_job();
    p.t.job_number = "7004".into();
    p.tab = Tab::Files;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1400.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(3);
    assert!(
        h.query_all_by_label("NO FILES FOR THIS JOB YET")
            .next()
            .is_some()
    );
    assert!(
        h.query_all_by_label_contains("DXF LAYERS").next().is_some(),
        "the layers line is there"
    );
    for label in [
        "SHOP TICKET (PDF)",
        "CUT LIST (CSV)",
        "PACK (PDF)",
        "FITTING COUNT (CSV)",
    ] {
        assert!(
            h.query_all(By::new().role(Role::Button).label(label))
                .next()
                .is_some(),
            "{label}"
        );
    }
    h.query_all(By::new().role(Role::Button).label("SHOP TICKET (PDF)"))
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(
        h.query_all_by_label_contains("Last written: 7004-shop-ticket.pdf")
            .next()
            .is_some()
    );
    // the folder now has a file, so the table is drawn with its row actions
    h.query_all(By::new().role(Role::Button).label("REFRESH"))
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(h.query_all_by_label("FILES (1)").next().is_some());
    assert!(
        h.query_all(
            By::new()
                .role(Role::Button)
                .label("DOWNLOAD 7004-shop-ticket.pdf")
        )
        .next()
        .is_some()
    );
    let _ = std::fs::remove_dir_all(&h.state().setup.out_root);
}
