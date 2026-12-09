//! FACE LARGER THAN STOCK: the engine's question about a face that will not fit the table, put
//! the way the classic page puts it (its own `splitDraw` and `chooseSplit` ran on made-up
//! questions: `tools/golden/page_stock.py` made `data/stock_split.json`), and driven through the
//! page: the notice, the window, each answer, and the engine accepting the answer.

use almostcam_engine::Standards;
use almostcam_page::item::seed_item;
use almostcam_page::stockask::{self, Act, Kind};
use almostcam_page::takeoff::ItemErr;
use almostcam_page::{Page, PageSetup};
use serde_json::Value;
use std::path::PathBuf;

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/stock_split.json")).unwrap()
}

/// Numbers compared as numbers (`55` and `55.0` are the same seam).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn four_panel_item() -> almostcam_page::item::Item {
    let mut it = seed_item("A-01");
    it.set("construction", "4 panels (tab + pocket)");
    it
}

#[test]
fn the_drawing_and_the_answers_are_the_classic_pages() {
    for (n, g) in gold().iter().enumerate() {
        let (case, want) = (&g["case"], &g["classic"]);
        let mut it = four_panel_item();
        if !case["fsplit"].is_null() {
            it.set("fsplit", &case["fsplit"].to_string());
        }
        let err = ItemErr {
            name: "A-01".into(),
            message: "A-01: a face does not fit".into(),
            kind: "question".into(),
            ask: Some(case["ask"].clone()),
        };
        let q = stockask::question(&it, Some(&err), &Default::default(), Some(60.0), "coil", None)
            .expect("the engine's question is put");
        assert_eq!(q.kind, Kind::FaceSplit);
        let bars = want["draw"].as_array().unwrap();
        assert_eq!(q.draw.len(), bars.len(), "case {n}");
        for (b, w) in q.draw.iter().zip(bars) {
            assert_eq!(b.label, w["label"].as_str().unwrap(), "case {n}");
            assert_eq!(b.txt, w["txt"].as_str().unwrap(), "case {n}");
            // the seams, as the share of the face the classic writes into its band colours
            let bg = w["bg"].as_str().unwrap();
            let marks: Vec<f64> = bg
                .split("var(--color-neutral-700) ")
                .skip(1)
                .map(|s| {
                    let end = s.split(' ').nth(1).unwrap().split(',').next().unwrap();
                    end.trim_end_matches('%').parse::<f64>().unwrap() / 100.0
                })
                .collect();
            assert_eq!(marks.len(), b.seams.len(), "case {n}");
            for (m, s) in marks.iter().zip(&b.seams) {
                assert!((m - s).abs() < 0.0006, "case {n}: {m} / {s}");
            }
        }
        for (act, key) in [(Act::Centered, "equal"), (Act::FullSheet, "max"), (Act::At, "at")] {
            let got = stockask::choose_split(it.get("fsplit"), &case["ask"], act).expect("an answer");
            let got: Value = serde_json::from_str(&got).unwrap();
            assert!(same(&got, &want["chosen"][key]), "case {n} {key}: {got} / {}", want["chosen"][key]);
        }
    }
}

#[test]
fn a_piece_that_just_does_not_fit_and_a_fitting_too_big_use_their_own_words() {
    let mut it = seed_item("A-01");
    it.set("w", "130");
    let bk = almostcam_page::jobtable::BlankInfo {
        no_fit: vec![("A-01 #1 PANEL-TOP".into(), 130.0, 62.0)],
        ..Default::default()
    };
    let q = stockask::question(&it, None, &bk, Some(60.0), "coil", None).expect("too big");
    assert_eq!(q.kind, Kind::Panels);
    assert!(q.body1.starts_with("A piece of this duct is larger than the table can cut: PANEL-TOP "));
    assert_eq!(q.window_btns, [Act::Keep, Act::FourPanels]);
    // KEEP AS IS dismisses the notice of a size, and only that size
    let q2 = stockask::question(&it, None, &bk, Some(60.0), "coil", Some(&q.key)).expect("still too big");
    assert!(!q2.show_notice() && q2.sig.is_none());
    it.set("w", "131");
    assert!(stockask::question(&it, None, &bk, Some(60.0), "coil", Some(&q.key)).unwrap().show_notice());
    // a fitting that is not a straight says it will not nest, and OK is the answer
    let mut tee = seed_item("A-02");
    tee.set("fit", "Square tee");
    let q3 = stockask::question(&tee, None, &bk, Some(60.0), "coil", None).expect("too big");
    assert_eq!(q3.kind, Kind::TooBig);
    assert_eq!(q3.title, "TOO BIG FOR THE COIL");
    assert_eq!(q3.window_btns, [Act::Ok]);
    assert!(q3.notice.text.contains("will not nest"));
    // nothing too big, nothing asked
    assert!(stockask::question(&it, None, &Default::default(), Some(60.0), "coil", None).is_none());
}

fn page(tag: &str) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-stock-{tag}-{}", std::process::id()));
    Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: PathBuf::from(&d).join("out"),
        templates: None,
        jobs_dir: d,
    })
}

#[test]
fn the_engine_asks_about_a_long_face_and_takes_the_answer() {
    let mut p = page("ask");
    p.t.load_sample_job();
    p.t.sel = Some("A-01".into());
    for (k, v) in [("w", "150"), ("d", "20"), ("len", "48"), ("construction", "4 panels (tab + pocket)")] {
        p.t.set_field(k, v);
    }
    p.refresh();
    let q = p.stock_question().expect("the engine asks about the 150 inch face");
    assert_eq!(q.kind, Kind::FaceSplit, "{:?}", q.body1);
    assert_eq!(q.title, "JOIN A-01 WITH A STANDING SEAM?");
    assert!(q.ask_open && !q.draw.is_empty());
    assert_eq!(q.window_btns, [Act::Keep, Act::At, Act::FullSheet, Act::Centered]);
    assert!(p.t.item_err("A-01").is_some_and(|e| e.ask.is_some()), "not cut until answered");
    // nothing changes until a button is pressed: KEEP AS IS only stops the window asking
    p.stock_act(&q, Act::Keep);
    assert!(p.t.selected().unwrap().get("fsplit").is_empty());
    let q = p.stock_question().expect("still not cut");
    assert!(!q.ask_open && q.show_notice());
    assert_eq!(q.notice.btns, [Act::Centered, Act::FullSheet, Act::At]);
    // CENTERED writes the seam rule and the engine cuts the item
    p.stock_act(&q, Act::Centered);
    p.refresh();
    assert!(p.t.selected().unwrap().get("fsplit").contains("equal"));
    assert!(p.t.item_err("A-01").is_none(), "the engine takes the answer");
    assert!(p.stock_question().is_none());
}
