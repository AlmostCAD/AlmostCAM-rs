//! The spec rows of the property grid held to the classic's own `SL.specPick` and `SL.autoLines`
//! (`tests/data/specpick_words.json`, made by `tools/golden/page_specpick.py`), and driven as a person
//! drives them.

use almostcam_engine::Standards;
use almostcam_page::item::Item;
use almostcam_page::speclib::{auto_lines, spec_pick};
use almostcam_page::{Page, PageSetup};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::{Value, json};

fn data() -> Value {
    serde_json::from_str(include_str!("data/specpick_words.json")).unwrap()
}

#[test]
fn the_spec_pick_lists_are_the_classics() {
    let d = data();
    let std = &d["spec"]["data"];
    for (i, word) in d["spec"]["picks"].as_array().unwrap().iter().enumerate() {
        let want: Vec<(String, String)> = d["classic"]["picks"][i]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| (o["v"].as_str().unwrap().to_string(), o["t"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(spec_pick(std, word.as_str().unwrap()), want, "pick {i}");
    }
}

#[test]
fn the_auto_lines_are_the_classics() {
    let d = data();
    let std = &d["spec"]["data"];
    for (i, c) in d["spec"]["lines"].as_array().unwrap().iter().enumerate() {
        let mut it = Item::default();
        for (k, v) in c["item"].as_object().unwrap() {
            it.set(k, v.as_str().unwrap());
        }
        // the page asks the engine and gets the report (or null) or its refusal
        let auto = c.get("auto");
        let pending = c.get("pending").is_some();
        let got = if pending {
            auto_lines(&it, None, None, std)
        } else {
            auto_lines(&it, auto, c.get("err").and_then(Value::as_str), std)
        };
        let want: Vec<(String, bool)> = d["classic"]["lines"][i]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["t"].as_str().unwrap().to_string(), l["warn"].as_bool().unwrap()))
            .collect();
        assert_eq!(got, want, "case {i}");
    }
}

fn standards() -> Standards {
    let mut s = Standards::neutral();
    s.data["specs"] = json!({
        "spec_a": {"label": "Spec A", "pressure": 1},
        "spec_b": {"label": "Spec B", "pressure": -0.5},
    });
    s
}

fn harness(tag: &str) -> Harness<'static, Page> {
    let d = std::env::temp_dir().join(format!("almostcam-spec-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let page = Page::new(PageSetup {
        standards: standards(),
        out_root: d.join("out"),
        templates: None,
        jobs_dir: d.join("jobs"),
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1400.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.state_mut().t.add_seed_item();
    h.run_steps(3);
    h
}

fn pick(h: &mut Harness<'static, Page>, label: &str, option: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() == Role::ComboBox && n.label().as_deref() == Some(l.as_str())))
        .next()
        .unwrap_or_else(|| panic!("no drop-down {label}"))
        .click();
    h.run_steps(3);
    let o = option.to_string();
    h.query_all(By::new().predicate(move |n| {
        n.role() != Role::ComboBox && n.role() != Role::Label && n.label().as_deref() == Some(o.as_str())
    }))
    .last()
    .unwrap_or_else(|| panic!("no option {option}"))
    .click();
    h.run_steps(3);
}

fn auto_lines_shown(h: &Harness<'static, Page>) -> usize {
    h.query_all(By::new().predicate(|n| {
        n.label().or_else(|| n.value()).is_some_and(|l| {
                l.starts_with("Spec: ") || l.starts_with("Auto: ") || l.starts_with("Auto could not") || l.contains(" -> ")
        })
    }))
    .count()
}

#[test]
fn the_spec_and_job_spec_rows_set_the_item_and_the_job() {
    let mut h = harness("rows");
    assert_eq!(auto_lines_shown(&h), 0, "nothing is on Auto yet");
    // the item's spec: Auto first, then the saved specs by the size of their pressure
    pick(&mut h, "Spec", "Spec B");
    assert_eq!(h.state().t.selected().unwrap().get("spec"), "spec_b");
    assert!(auto_lines_shown(&h) >= 1, "a spec on the item brings the Auto lines");
    pick(&mut h, "Spec", "Auto \u{2014} by pressure class");
    assert_eq!(h.state().t.selected().unwrap().get("spec"), "");
    assert_eq!(auto_lines_shown(&h), 0);
    // the job's spec rides with the job
    assert_eq!(h.state().t.job_spec(), "");
    pick(&mut h, "Job spec", "Spec A");
    assert_eq!(h.state().t.job_spec(), "spec_a");
    pick(&mut h, "Job spec", "None \u{2014} the shop\u{2019}s default spec");
    assert_eq!(h.state().t.job_spec(), "");
    // a field left on Auto asks the engine too
    pick(&mut h, "Gauge", "Auto (spec)");
    assert!(auto_lines_shown(&h) >= 1);
}
