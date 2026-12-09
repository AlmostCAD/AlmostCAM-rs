//! The JOB table at the bottom of the Takeoff: the scope rules held to the classic page's own
//! (`tools/golden/page_jobtable.py` ran its `paper.js` on made-up items), and the table driven
//! as a person drives it.

use almostcam_engine::Standards;
use almostcam_page::item::{Item, seed_item};
use almostcam_page::jobtable::{self, JobTable};
use almostcam_page::{Page, PageSetup};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::{Value, json};
use std::path::PathBuf;

fn item_of(v: &Value) -> Item {
    let mut it = seed_item(v["id"].as_str().unwrap());
    for (k, x) in v.as_object().unwrap() {
        if k != "id" {
            it.set(k, x.as_str().unwrap());
        }
    }
    it
}

fn table_of(pp: &Value) -> JobTable {
    let mut t = JobTable::default();
    let s = |k: &str| pp[k].as_str().map(str::to_string);
    if let Some(v) = s("fKey") {
        t.f_key = v;
    }
    t.f_val = s("fVal").unwrap_or_default();
    t.sort = s("sort").unwrap_or_default();
    t.co_view = pp["coView"].as_bool().unwrap_or(false);
    if let Some(v) = s("bulkKey") {
        t.bulk_key = v;
    }
    t.bulk_val = s("bulkVal").unwrap_or_default();
    for (k, on) in pp["checked"].as_object().into_iter().flatten() {
        if on.as_bool() == Some(true) {
            t.checked.insert(k.clone());
        }
    }
    t
}

fn gold() -> Value {
    serde_json::from_str(include_str!("data/jobtable_words.json")).unwrap()
}

#[test]
fn tags_filters_and_sorts_are_the_classic_pages() {
    let g = gold();
    let items: Vec<Item> = g["items"].as_array().unwrap().iter().map(item_of).collect();
    for (it, want) in items.iter().zip(g["tags"].as_object().unwrap().values()) {
        let got: Vec<String> = ["drawing", "floor", "system", "change_order"]
            .iter()
            .map(|k| jobtable::tag_of(it, k))
            .collect();
        assert_eq!(json!(got), *want, "{}", it.id);
    }
    for case in g["visible"].as_array().unwrap() {
        let t = table_of(&case["pp"]);
        let ids: Vec<String> = t.visible(&items).iter().map(|i| i.id.clone()).collect();
        assert_eq!(json!(ids), case["ids"], "{}", case["pp"]);
    }
}

#[test]
fn set_says_and_does_what_the_classic_page_does() {
    let g = gold();
    for case in g["bulk"].as_array().unwrap() {
        let mut t = crate::takeoff_of(&g);
        if let Some(s) = case["b"]["sel"].as_str() {
            t.sel = Some(s.into());
        } else {
            t.sel = None;
        }
        let jt = table_of(
            &json!({"checked": case["b"]["checked"], "bulkKey": case["b"]["bulkKey"], "bulkVal": case["b"]["bulkVal"]}),
        );
        let (msg, err) = jt.bulk_set(&mut t);
        let want = &case["msg"][0];
        assert_eq!(
            (if err { "error" } else { "ok" }, msg.as_str()),
            (want[0].as_str().unwrap(), want[1].as_str().unwrap()),
            "{}",
            case["b"]
        );
        let key = case["b"]["bulkKey"].as_str().unwrap();
        for (id, v) in case["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_str().unwrap(), &r[1]))
        {
            let it = t.items.iter().find(|i| i.id == id).unwrap();
            // a cleared tag is gone (the classic `delete`), a tag never set reads empty
            assert_eq!(
                it.has(key).then(|| it.get(key).to_string()),
                v.as_str().filter(|s| !s.is_empty()).map(str::to_string),
                "{id} {}",
                case["b"]
            );
        }
    }
}

fn takeoff_of(g: &Value) -> almostcam_page::Takeoff {
    let mut t = almostcam_page::Takeoff::new();
    t.items = g["items"].as_array().unwrap().iter().map(item_of).collect();
    t
}

#[test]
fn the_show_values_and_the_buttons_say_what_the_classic_page_says() {
    let g = gold();
    let items: Vec<Item> = g["items"].as_array().unwrap().iter().map(item_of).collect();
    for case in g["vals"].as_array().unwrap() {
        let pp = &case["pp"];
        let t = table_of(pp);
        let key = pp["fKey"].as_str().unwrap();
        let mut vals: Vec<[String; 2]> =
            vec![[String::new(), "Any".into()], ["-".into(), "(none)".into()]];
        vals.extend(
            JobTable::values(&items, key)
                .into_iter()
                .map(|v| [v.clone(), v]),
        );
        assert_eq!(json!(vals), case["fVals"], "{pp}");
        assert_eq!(t.shown_words(&items), case["shown"].as_str().unwrap());
        assert_eq!(t.bulk_button(&items), case["bulkBtn"].as_str().unwrap());
        assert_eq!(
            JobTable::co_label(&items),
            case["coLabel"].as_str().unwrap()
        );
    }
}

fn out_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-jt-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn harness(tag: &str, std: Standards) -> Harness<'static, Page> {
    let page = Page::new(PageSetup {
        standards: std,
        out_root: out_dir(tag),
        templates: None,
        jobs_dir: out_dir(&format!("{tag}-jobs")),
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(4);
    h
}

fn is_control(r: Role) -> bool {
    !matches!(
        r,
        Role::Label | Role::GenericContainer | Role::Unknown | Role::Window
    )
}

fn click_last(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new()
            .predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str())),
    )
    .last()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(4);
}

fn shows(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| {
        n.label().is_some_and(|l| l.contains(p.as_str()))
            || n.value().is_some_and(|v| v.contains(p.as_str()))
    }))
    .next()
    .is_some()
}

#[test]
fn the_table_shows_each_item_and_a_totals_line_from_the_engines_own_blanks() {
    let mut h = harness("rows", Standards::neutral());
    h.state_mut().t.load_sample_job();
    h.run_steps(4);
    let st = Standards::neutral();
    let infos: Vec<_> = h
        .state()
        .t
        .items
        .iter()
        .map(|it| jobtable::blank_info(it, &st))
        .collect();
    assert!(
        infos.iter().all(|b| b.ok && b.sf1 > 0.0),
        "the engine cut the sample job's items"
    );
    // the line: items, square feet, pounds (the standards carry weights)
    let line = jobtable::job_totals(&h.state().t.items, &infos, &st);
    assert!(
        line.starts_with("3 items \u{b7} ")
            && line.contains(" sf")
            && line.contains(" lb")
            && !line.contains("est"),
        "{line}"
    );
    assert!(shows(&h, &format!("JOB   {line}")));
    // a row per item: the sizes, quantity, material and connectors the item list reads
    let r = jobtable::row_of(&h.state().t.items[0], &infos[0], &st);
    assert_eq!(
        (
            r.id.as_str(),
            r.fit.as_str(),
            r.qty.as_str(),
            r.mat.as_str(),
            r.conn.as_str()
        ),
        ("A-01", "Straight duct", "1", "24 Galv", "Slip & Drive")
    );
    assert_eq!(
        (r.dwg.as_str(), r.co.as_str(), r.cost.as_str()),
        ("\u{2014}", "\u{2014}", "\u{2014}"),
        "no tag and no rates: dashes"
    );
    // twice the quantity is twice the metal
    let mut two = h.state().t.items[0].clone();
    two.set("qty", "2");
    let r2 = jobtable::row_of(&two, &infos[0], &st);
    assert!(
        (r2.sf.parse::<f64>().unwrap() - r.sf.parse::<f64>().unwrap() * 2.0).abs() <= 0.11,
        "{} {}",
        r.sf,
        r2.sf
    );
    for id in ["A-01", "A-02", "A-03"] {
        assert!(shows(&h, id));
    }
}

#[test]
fn dollars_come_only_from_the_standards_rates_by_the_classic_formula() {
    let mut std = Standards::neutral();
    std.merge(&json!({"estimating": {"material_per_lb": {"galvanized": 0.5}, "accessory_per_conn_end": 1.25, "labor_min_per_piece": 3, "labor_min_per_sf": 0.5, "labor_rate_per_hour": 60}}));
    let mut it = seed_item("A-01");
    it.set("qty", "2");
    let bk = jobtable::blank_info(&it, &std);
    let e = jobtable::item_estimate(&it, &bk, &std).expect("rates and a cut item: an estimate");
    let lb_sf = std.block("materials")["galvanized"]["gauges"]["24"]["lb_sqft"]
        .as_f64()
        .unwrap();
    let (sf, lb) = (bk.sf1 * 2.0, bk.sf1 * 2.0 * lb_sf);
    let mins = 3.0 * 2.0 + 0.5 * sf;
    assert!(
        (e.metal - lb * 0.5).abs() < 1e-9
            && (e.acc - 5.0).abs() < 1e-9
            && (e.labor - mins / 60.0 * 60.0).abs() < 1e-9,
        "{e:?}"
    );
    assert!((e.total - (e.metal + e.acc + e.labor)).abs() < 1e-9);
    let row = jobtable::row_of(&it, &bk, &std);
    assert_eq!(row.cost, ((e.total + 0.5).floor() as i64).to_string());
    let line = jobtable::job_totals(std::slice::from_ref(&it), &[bk], &std);
    assert!(
        line.ends_with(&format!("\u{b7} ${} est", row.cost)),
        "{line}"
    );
    // without the rates there is no dollar anywhere
    let none = Standards::neutral();
    let bk2 = jobtable::blank_info(&it, &none);
    assert!(jobtable::item_estimate(&it, &bk2, &none).is_none());
}

#[test]
fn set_on_ticked_rows_and_del_work_from_the_table() {
    let mut h = harness("acts", Standards::neutral());
    h.state_mut().t.load_sample_job();
    h.run_steps(4);
    // tick two rows, set a drawing on them
    for id in ["A-01", "A-03"] {
        click_last(&mut h, &format!("Tick {id} for SET ON TICKED"));
    }
    assert_eq!(h.state().jt.checked.len(), 2);
    assert!(shows(&h, "SET ON 2 TICKED"));
    h.state_mut().jt.bulk_key = "drawing".into();
    h.state_mut().jt.bulk_val = "M-5".into();
    h.run_steps(3);
    click_last(&mut h, "SET ON 2 TICKED");
    let t = &h.state().t;
    assert_eq!(
        [
            t.items[0].get("drawing"),
            t.items[1].get("drawing"),
            t.items[2].get("drawing")
        ],
        ["M-5", "", "M-5"]
    );
    assert!(shows(&h, "Drawing set to M-5 on 2 items."));
    // SHOW narrows the rows; SHOW ALL puts them back
    h.state_mut().jt.f_key = "drawing".into();
    h.state_mut().jt.f_val = "-".into();
    h.run_steps(3);
    assert!(shows(&h, "1 of 3 shown"));
    click_last(&mut h, "SHOW ALL");
    assert!(!shows(&h, "of 3 shown"));
    // DEL removes the row's item (with UNDO)
    click_last(&mut h, "Remove A-02");
    assert_eq!(h.state().t.items.len(), 2);
    assert!(h.state().t.toast.as_ref().is_some_and(|t| t.undo.is_some()));
}
