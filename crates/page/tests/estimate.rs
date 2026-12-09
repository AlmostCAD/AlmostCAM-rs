//! The Estimate tab: the figures and words held to what the classic page's own `itemEstimate`,
//! `estimateJob` and `fmtUsd` say on made-up jobs (`tools/golden/page_estimate.py` made
//! `data/estimate_words.json`), and the tab driven as a person drives it.

use almostcam_engine::Standards;
use almostcam_page::estimate::{self, LibAccessories};
use almostcam_page::item::{Item, seed_item};
use almostcam_page::jobtable::{self, BlankInfo};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::{Value, json};
use std::path::PathBuf;

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/estimate_words.json")).unwrap()
}

fn standards_of(case: &Value) -> Standards {
    let mut s = Standards::neutral();
    let mut mats = serde_json::Map::new();
    for (m, gz) in case["weights"].as_object().unwrap() {
        let g: serde_json::Map<String, Value> = gz
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, w)| (k.clone(), json!({"lb_sqft": w})))
            .collect();
        mats.insert(m.clone(), json!({"gauges": g}));
    }
    let o = s.data.as_object_mut().unwrap();
    o.insert("materials".into(), Value::Object(mats));
    o.insert("estimating".into(), case["estimatingBlock"].clone());
    s
}

fn items_of(case: &Value) -> (Vec<Item>, Vec<BlankInfo>) {
    let mut items = Vec::new();
    let mut infos = Vec::new();
    for v in case["items"].as_array().unwrap() {
        let mut it = seed_item(v["id"].as_str().unwrap());
        for k in ["fit", "qty", "mat", "gauge"] {
            it.set(k, v[k].as_str().unwrap());
        }
        let sf1: f64 = v["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["X"].as_f64().unwrap_or(0.0) != 0.0 && b["H"].as_f64().unwrap_or(0.0) != 0.0)
            .map(|b| {
                let area = b["area"].as_f64().filter(|a| *a > 0.0);
                area.unwrap_or(b["X"].as_f64().unwrap() * b["H"].as_f64().unwrap()) / 144.0
            })
            .sum();
        infos.push(BlankInfo {
            sf1,
            auto_gauge: v["auto"].as_str().unwrap_or("").to_string(),
            ok: sf1 > 0.0,
            ..BlankInfo::default()
        });
        items.push(it);
    }
    (items, infos)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn the_figures_and_words_are_the_classic_pages_on_made_up_jobs() {
    for (n, g) in gold().iter().enumerate() {
        let (case, want) = (&g["case"], &g["classic"]);
        let std = standards_of(case);
        let (items, infos) = items_of(case);
        let lib = case["lib"].is_object().then(|| LibAccessories::from_value(&case["lib"]));
        let v = estimate::view(&items, &infos, &std, lib.as_ref());
        let t = &want["tiles"];
        let got = [&v.metal, &v.acc, &v.labor, &v.total, &v.line, &v.min];
        let exp = ["estMetal", "estAcc", "estLabor", "estTotal", "estLine", "estMin"];
        for (g, k) in got.iter().zip(exp) {
            assert_eq!(g.as_str(), t[k].as_str().unwrap(), "case {n} {k}");
        }
        assert_eq!(v.banner, want["ratesVerify"].as_bool().unwrap(), "case {n} banner");
        assert_eq!(v.lib_acc, want["libAcc"].as_str().unwrap(), "case {n} library line");
        for (r, w) in v.rows.iter().zip(want["rows"].as_array().unwrap()) {
            let got = [&r.id, &r.fit, &r.qty, &r.mat, &r.sf, &r.lb, &r.cost];
            let exp = ["id", "fit", "qty", "mat", "sf", "lb", "cost"];
            for (g, k) in got.iter().zip(exp) {
                assert_eq!(g.as_str(), w[k].as_str().unwrap(), "case {n} {} {k}", r.id);
            }
        }
        assert_eq!(v.rows.len(), want["rows"].as_array().unwrap().len(), "case {n}");
        assert_eq!(
            [&v.tot_qty, &v.tot_sf, &v.tot_lb, &v.tot_cost].map(String::as_str),
            ["totQty", "totSf", "totLb", "totCost"].map(|k| want[k].as_str().unwrap()),
            "case {n} totals"
        );
        // the unrounded numbers, item by item and for the job
        let j = estimate::estimate_job(&items, &infos, &std, lib.as_ref());
        let w = &want["job"];
        for (a, k) in [
            (j.sf, "sf"),
            (j.lb, "lb"),
            (j.mins, "mins"),
            (j.metal, "metal"),
            (j.acc, "acc"),
            (j.labor, "labor"),
            (j.total, "total"),
        ] {
            assert!(near(a, w[k].as_f64().unwrap()), "case {n} {k}: {a} / {}", w[k]);
        }
        assert_eq!((j.lb_ok, j.d_ok), (w["lbOk"].as_bool().unwrap(), w["dOk"].as_bool().unwrap()), "case {n}");
        for ((it, bk), e) in items.iter().zip(&infos).zip(want["est"].as_array().unwrap()) {
            match (jobtable::item_estimate(it, bk, &std), e.as_object()) {
                (None, None) => {}
                (Some(a), Some(w)) => {
                    assert!(near(a.metal, w["metal"].as_f64().unwrap()), "case {n} {}", it.id);
                    assert!(near(a.total, w["total"].as_f64().unwrap()), "case {n} {}", it.id);
                    assert!(near(a.mins, w["mins"].as_f64().unwrap()), "case {n} {}", it.id);
                }
                (a, w) => panic!("case {n} {}: {a:?} / {w:?}", it.id),
            }
        }
    }
}

#[test]
fn more_of_an_item_costs_more_and_the_library_adds_to_the_job() {
    let g = &gold()[1];
    let case = &g["case"];
    let std = standards_of(case);
    let (mut items, infos) = items_of(case);
    let one = estimate::estimate_job(&items, &infos, &std, None);
    items[0].set("qty", "10");
    let more = estimate::estimate_job(&items, &infos, &std, None);
    assert!(more.total > one.total && more.sf > one.sf && more.lb > one.lb);
    let lib = LibAccessories::from_value(&case["lib"]);
    let with = estimate::estimate_job(&items, &infos, &std, Some(&lib));
    assert!(with.acc > more.acc && with.labor > more.labor && with.mins > more.mins);
}

// ---- the tab -------------------------------------------------------------------------------

fn page(tag: &str, std: Standards) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-est-{tag}-{}", std::process::id()));
    Page::new(PageSetup {
        standards: std,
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

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new().predicate(move |n| n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())),
    )
    .next()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(3);
}

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn shows_containing(h: &Harness<'static, Page>, part: &str) -> bool {
    h.query_all(By::new().predicate({
        let p = part.to_string();
        move |n| {
            n.label().is_some_and(|l| l.contains(&p)) || n.value().is_some_and(|v| v.contains(&p))
        }
    }))
    .next()
    .is_some()
}

fn shipped_rates() -> Standards {
    let mut s = Standards::neutral();
    s.data.as_object_mut().unwrap().insert(
        "estimating".into(),
        json!({"verify": true, "material_per_lb": {"galvanized": 1.4, "stainless": 3.5, "black_iron": 1.2, "aluminum": 2.5, "_verify": true},
               "labor_rate_per_hour": 78.0, "labor_min_per_piece": 2.0, "labor_min_per_sf": 0.05, "accessory_per_conn_end": 0.0}),
    );
    s
}

#[test]
fn an_empty_job_says_nothing_to_estimate_and_goes_to_the_takeoff() {
    let mut p = page("empty", shipped_rates());
    p.t.items.clear();
    p.t.sel = None;
    let mut h = harness(p);
    click(&mut h, "ESTIMATE");
    assert_eq!(h.state().tab, Tab::Estimate);
    assert!(shows(&h, "NOTHING TO ESTIMATE"));
    assert!(!shows(&h, "JOB TOTALS"));
    click(&mut h, "LOAD SAMPLE JOB");
    assert!(!h.state().t.items.is_empty());
    assert!(!shows(&h, "NOTHING TO ESTIMATE"));
    assert!(shows(&h, "TOTALS"));
}

#[test]
fn the_sample_job_is_priced_with_the_placeholder_banner_and_edit_shop_rates() {
    let mut p = page("sample", shipped_rates());
    p.t.load_sample_job();
    let mut h = harness(p);
    click(&mut h, "ESTIMATE");
    assert!(shows(&h, "PLACEHOLDER RATES."));
    assert!(shows(&h, "METAL") && shows(&h, "ACCESSORIES") && shows(&h, "LABOR") && shows(&h, "TOTAL"));
    assert!(shows(&h, "TOTALS"));
    assert!(shows_containing(&h, " shop min"));
    for id in ["A-01", "A-02", "A-03"] {
        assert!(shows(&h, id), "{id}");
    }
    let v = h.state_mut().estimate_view();
    assert!(v.rows.iter().all(|r| r.cost.starts_with('$')), "every item is priced");
    assert!(v.total.starts_with('$') && v.tot_cost.starts_with('$'));
    click(&mut h, "EDIT SHOP RATES");
    assert_eq!(h.state().tab, Tab::Standards);
}

#[test]
fn a_shops_own_rates_show_no_banner() {
    let mut s = shipped_rates();
    s.merge(&json!({"estimating": {"verify": false, "material_per_lb": {"_verify": false}}}));
    let mut p = page("own", s);
    p.t.load_sample_job();
    let mut h = harness(p);
    click(&mut h, "ESTIMATE");
    assert!(!shows(&h, "PLACEHOLDER RATES."));
    assert!(shows_containing(&h, "JOB TOTALS"));
}
