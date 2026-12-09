//! An imported job on the page: an engine job read back onto the takeoff and checked by the
//! engine, the questions of the report answered, and a takeoff table pasted in.

use almostcam_engine::Standards;
use almostcam_labels::job_import;
use almostcam_page::ui::importwin::{AskRow, ImportReport, Status};
use almostcam_page::{Page, PageSetup};
use serde_json::{Value, json};
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "almostcam-page-import-{tag}-{}",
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

/// A made-up engine job: what the page posts for its sample job, with the takeoff left out.
fn engine_job_text(p: &Page) -> String {
    let payload = Value::Object(p.t.job_payload());
    json!({"job": "7001", "proj": "Made-up Depot", "items": payload["items"]}).to_string()
}

#[test]
fn an_engine_job_comes_back_as_takeoff_items_that_cut_what_they_cut() {
    let mut src = page("src");
    src.t.load_sample_job();
    let text = engine_job_text(&src);
    let n = src.t.items.len();
    let mut p = page("engine-job");
    let res = job_import::import_doc(&json!({ "text": text }), &Standards::neutral())
        .expect("an engine job reads");
    p.apply_import(&res, "depot.json");
    assert_eq!(p.t.items.len(), n, "every item is on the takeoff");
    assert_eq!(p.t.job_number, "7001");
    assert_eq!(p.t.proj, "Made-up Depot");
    let rep = p.jf.report.as_ref().expect("the report is open");
    assert_eq!(
        rep.status,
        Status::Checking,
        "the engine's check is still to come"
    );
    p.check_all();
    let rep = p.jf.report.as_ref().unwrap();
    assert_eq!(rep.status, Status::Checked);
    assert_eq!(rep.mapped, n);
    assert!(rep.unmapped.is_empty(), "no item is left off the takeoff");
    assert_eq!(
        rep.exact + rep.same_cut + rep.changed.len(),
        n,
        "every item was checked"
    );
    assert!(
        rep.changed.is_empty(),
        "the takeoff cuts what the engine job cut: {:?}",
        rep.changed.iter().map(|c| &c.why).collect::<Vec<_>>()
    );
    // the items hold the sizes the engine job had
    for (a, b) in src.t.items.iter().zip(&p.t.items) {
        assert_eq!(
            (a.get("w"), a.get("d"), a.get("len")),
            (b.get("w"), b.get("d"), b.get("len"))
        );
    }
    assert!(
        rep.text().contains("item(s) read"),
        "the report can be copied as text"
    );
}

#[test]
fn an_item_no_tile_builds_is_listed_and_the_rest_come_in() {
    let mut src = page("src2");
    src.t.load_sample_job();
    let mut job: Value = serde_json::from_str(&engine_job_text(&src)).unwrap();
    job["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "warp_core", "name": "W-1", "width": 12, "depth": 12, "length": 12}));
    let mut p = page("unmapped");
    let res = job_import::import_doc(&json!({ "text": job.to_string() }), &Standards::neutral())
        .expect("reads");
    p.apply_import(&res, "depot.json");
    p.check_all();
    let rep = p.jf.report.as_ref().unwrap();
    assert_eq!(
        rep.unmapped.len(),
        1,
        "the item with no tile is listed, never dropped silently"
    );
    assert_eq!(rep.unmapped[0].name, "W-1");
    assert_eq!(p.t.items.len(), rep.mapped);
}

#[test]
fn nothing_that_can_be_put_on_the_takeoff_leaves_the_job_as_it_was() {
    let mut p = page("nothing");
    p.t.load_sample_job();
    let before = p.t.items.len();
    let res = job_import::import_doc(&json!({"text": json!({"job": "1", "items": [{"type": "warp_core", "name": "W-1"}]}).to_string()}), &Standards::neutral()).expect("reads");
    p.apply_import(&res, "odd.json");
    assert_eq!(p.t.items.len(), before, "the job on the page is untouched");
    let rep = p.jf.report.as_ref().unwrap();
    assert!(rep.kept);
    assert_eq!(rep.status, Status::None);
}

#[test]
fn a_question_is_answered_for_all_at_once_or_left_as_it_is() {
    let mut p = page("ask");
    p.t.load_sample_job();
    let ids: Vec<String> = p.t.items.iter().map(|i| i.id.clone()).collect();
    let mut rep = ImportReport {
        fname: "t.json".into(),
        source: "engine-job".into(),
        total: 2,
        ..ImportReport::default()
    };
    for (k, id) in ids.iter().take(2).enumerate() {
        let name = format!("Q-{k}");
        rep.asks.push(AskRow {
            id: id.clone(),
            name: name.clone(),
            index: k,
            typ: "straight_rect".into(),
            message: format!("{name}: too long for the table."),
            ask: json!({"field": "construction", "value": "four_panel", "label": "4 panels (tab + pocket)", "reason": "too wide"}),
        });
        rep.id_of.insert(name, id.clone());
    }
    p.jf.report = Some(rep);
    let items = p.t.items.clone();
    let (answers, sections) = p.jf.report.as_ref().unwrap().sections(&items);
    assert!(answers.is_empty());
    let q = &sections[0];
    assert_eq!(q.title, "QUESTIONS", "the questions come first");
    let (yes, no, names) = q.bulk.clone().expect("one button answers them all");
    assert!(yes.contains("ON ALL 2") && no.contains("LEAVE ALL 2"));
    p.answer_ask(&names[..1], true);
    assert_eq!(
        p.t.items[0].get("construction"),
        "4 panels (tab + pocket)",
        "YES sets the construction asked about"
    );
    p.answer_ask(&names[1..], false);
    assert_ne!(
        p.t.items[1].get("construction"),
        "4 panels (tab + pocket)",
        "NO leaves the item as it is"
    );
    let rep = p.jf.report.as_ref().unwrap();
    assert_eq!(rep.answers.len(), 2);
    let items = p.t.items.clone();
    let (_, sections) = rep.sections(&items);
    assert!(sections[0].bulk.is_none(), "nothing is left to answer");
    p.answer_ask(&names, true);
    assert_eq!(
        p.jf.report.as_ref().unwrap().answers.get("Q-1"),
        Some(&false),
        "an answered question is not asked again"
    );
}

const TABLE: &str = "Fitting\tWidth\tDepth\tLength\tQty\tTag\nStraight duct\t20\t12\t48\t2\tSA-1\nRadius elbow\t24\t12\t\t1\tSA-2\nMystery part\t10\t10\t10\t1\tSA-3\n";

#[test]
fn a_pasted_takeoff_table_is_read_and_its_good_rows_come_in() {
    let mut p = page("table");
    p.table_open();
    p.jf.table.as_mut().unwrap().text = TABLE.into();
    p.table_analyze();
    let w = p.jf.table.as_ref().unwrap();
    assert!(w.err.is_empty(), "{}", w.err);
    let res = w.res.as_ref().expect("the table is read");
    let n = |k: &str| res["counts"][k].as_u64().unwrap_or(0);
    assert!(n("ERROR") >= 1, "the row that names no fitting is an error");
    assert_eq!(
        n("OK") + n("ASK") + n("ERROR"),
        3,
        "every row is counted once"
    );
    assert!(n("OK") + n("ASK") >= 1);
    let importable = w.importable().len();
    assert!(w.report_text().contains("ERROR"));
    let before = p.t.items.len();
    p.table_import();
    assert!(p.jf.table.is_none(), "the window closes on a good import");
    assert!(p.t.items.len() == importable || p.t.items.len() == before + importable);
    let ids: Vec<&str> = p.t.items.iter().map(|i| i.id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "every tag is its own");
    p.check_all();
    let rep = p.jf.report.as_ref().expect("the report opens");
    assert_eq!(rep.source, "table");
    assert!(!rep.engine_errors.is_empty(), "the row left out is listed");
    assert!(rep.engine_errors[0].name.starts_with("row "));
    assert_eq!(rep.status, Status::Checked);
}

#[test]
fn a_table_with_nothing_in_it_is_not_imported() {
    let mut p = page("table-empty");
    p.table_open();
    p.jf.table.as_mut().unwrap().text = "Fitting\tWidth\nMystery part\t10\n".into();
    p.table_analyze();
    let before = p.t.items.len();
    p.table_import();
    assert_eq!(p.t.items.len(), before);
}
