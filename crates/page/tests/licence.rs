//! The license's words: the header badge, the Shop Standards license card, the GENERATE
//! button's label and the cut gate, held to the classic page's own code on made-up licence
//! states (`tests/data/licence_words.json`, made by `tools/golden/page_licence.py`, which runs
//! the classic's `licBadge` / `licRows` / `canCut` / `genLabel` block under `node`).

use almostcam_engine::Standards;
use almostcam_page::licence;
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::{Value, json};
use std::path::PathBuf;

fn page(tag: &str) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-licence-{tag}-{}", std::process::id()));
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

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn contains(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| n.label().is_some_and(|l| l.contains(p.as_str())) || n.value().is_some_and(|v| v.contains(p.as_str()))))
        .next()
        .is_some()
}

#[test]
fn every_licence_state_is_worded_as_the_classic_words_it() {
    let doc: Vec<Value> = serde_json::from_str(include_str!("data/licence_words.json")).unwrap();
    assert!(doc.len() >= 8);
    for case in &doc {
        let l = if case["license"].is_null() { None } else { Some(&case["license"]) };
        let want = &case["classic"];
        let got = licence::view(l);
        let name = format!("{}", case["license"]);
        assert_eq!(got.badge, want["badge"].as_str().unwrap(), "badge of {name}");
        assert_eq!(got.title, want["title"].as_str().unwrap(), "title of {name}");
        assert_eq!(got.help, want["help"].as_str().unwrap(), "help of {name}");
        assert_eq!(got.card, want["card"].as_str().unwrap(), "card of {name}");
        assert_eq!(got.can_cut, want["canCut"].as_bool().unwrap(), "canCut of {name}");
        assert_eq!(got.gen_label, want["genLabel"].as_str().unwrap(), "button of {name}");
        assert_eq!(got.gen_title, want["genTitle"].as_str().unwrap(), "button title of {name}");
        let rows: Vec<(String, String)> = want["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["k"].as_str().unwrap().to_string(), r["v"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(got.rows, rows, "rows of {name}");
    }
}

#[test]
fn this_builds_engine_answer_shows_no_badge_and_always_cuts() {
    let off = almostcam_labels::page::unrestricted_license();
    let v = licence::view(Some(&off));
    assert_eq!(v.badge, "");
    assert!(v.can_cut);
    assert_eq!(v.gen_label, "GENERATE JOB");
    assert_eq!(v.card, "LICENSE \u{2014} OFF IN THIS BUILD");
}

#[test]
fn a_licence_that_does_not_cut_changes_the_button_and_writes_nothing() {
    let mut p = page("gate");
    p.t.add_item();
    p.license = json!({"status": "expired", "enforced": true, "reason": "ended", "help_short": "renew it", "help": "Renew it."});
    let mut h = harness(p);
    assert!(shows(&h, "LICENSE EXPIRED"));
    assert!(!shows(&h, "GENERATE JOB"));
    h.query_all(By::new().predicate(|n| n.role() != Role::Label && n.label().as_deref() == Some("LICENSE REQUIRED TO CUT")))
        .next()
        .expect("the button reads LICENSE REQUIRED TO CUT")
        .click();
    h.run_steps(3);
    let p = h.state();
    assert_eq!(p.tab, Tab::Files);
    assert!(p.last_gen.err.starts_with("No cut programs without a license: ended. Renew it."));
    assert!(p.last_gen.files.is_empty());
}

#[test]
fn the_shop_standards_tab_ends_with_the_license_card_and_the_privacy_line() {
    let mut p = page("card");
    p.go_tab(Tab::Standards);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 7000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    assert!(contains(&h, "OFF IN THIS BUILD"));
    assert!(contains(&h, "nothing is sent anywhere"));
}
