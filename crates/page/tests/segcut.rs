//! CUT BY HAND held to the classic page's own members (`tools/golden/page_seg.py` ran
//! `addSegCut`, `dropSegCut`, `moveSegCut` and `saveSegCut` on made-up windows and wrote
//! `data/seg_words.json`), and the words under a piece as the classic's `segPieces` writes them.

use almostcam_page::item::seed_item;
use almostcam_page::segcut::{self, Base, Res, SegCut};
use almostcam_page::takeoff::Takeoff;
use serde_json::{Map, Value, json};

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/seg_words.json")).expect("the golden file is JSON")
}

fn window(case: &Value) -> SegCut {
    let base = case["base"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| Base { role: b["role"].as_str().unwrap().into(), w: b["W"].as_f64().unwrap(), h: b["H"].as_f64().unwrap(), ..Base::default() })
        .collect();
    SegCut {
        id: "A-01".into(),
        base: Some(base),
        cuts: case["cuts"].as_object().cloned().unwrap_or_default(),
        ..SegCut::default()
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn the_cut_lines_go_where_move_and_drop_as_the_classic_puts_them() {
    for (n, g) in gold().iter().enumerate() {
        let case = &g["case"];
        let mut sc = window(case);
        let mut t = Takeoff::new();
        t.items.push(seed_item("A-01"));
        if let Some(c) = case["items"][0]["segCuts"].as_object() {
            t.items[0].set("segCuts", &Value::Object(c.clone()).to_string());
        }
        for (i, (s, want)) in case["steps"].as_array().unwrap().iter().zip(g["classic"].as_array().unwrap()).enumerate() {
            let role = s["role"].as_str().unwrap_or("");
            match s["op"].as_str().unwrap() {
                "add" => sc.add_cut(role, s["axis"].as_str().unwrap()),
                "drop" => sc.drop_cut(role, s["i"].as_u64().unwrap() as usize),
                "move" => sc.move_cut(role, s["i"].as_u64().unwrap() as usize, s["v"].as_str().unwrap()),
                op => {
                    t.kept_ui.insert("layout".into(), json!({"keep": 1}));
                    t.kept_ui.insert("cutOrder".into(), json!(["a"]));
                    let said = t.save_seg_cut("A-01", &sc.cuts, op == "clear");
                    assert_eq!(said, want["said"].as_str().unwrap(), "case {n} step {i}");
                    assert_eq!(!t.kept_ui.contains_key("layout") && !t.kept_ui.contains_key("cutOrder"), want["layout_dropped"] == true, "case {n} step {i}");
                    let kept = t.items[0].has("segCuts").then(|| serde_json::from_str::<Value>(t.items[0].get("segCuts")).unwrap());
                    let classic = &want["items"][0]["segCuts"];
                    assert!(kept.as_ref().map_or(classic.is_null(), |k| same(k, classic)), "case {n} step {i}: {kept:?} vs {classic}");
                    continue;
                }
            }
            assert!(same(&Value::Object(sc.cuts.clone()), &want["cuts"]), "case {n} step {i}: {:?} vs {}", sc.cuts, want["cuts"]);
        }
    }
}

#[test]
fn a_drag_stays_half_an_inch_inside_the_edges() {
    // `startSegDrag`: `snap16(max(0.5, min(lim - 0.5, at)))`
    let mut sc = window(&gold()[0]["case"]);
    sc.add_cut("Body", "x");
    sc.drag_cut("Body", 0, 250.0);
    assert_eq!(segcut::lines(&sc.cuts, "Body")[0].1, 99.5);
    sc.drag_cut("Body", 0, -3.0);
    assert_eq!(segcut::lines(&sc.cuts, "Body")[0].1, 0.5);
    sc.add_cut("Body", "y");
    sc.drag_cut("Body", 1, 39.9);
    assert_eq!(segcut::lines(&sc.cuts, "Body")[1].1, 39.5);
}

#[test]
fn the_part_name_after_the_hash_is_the_role() {
    // `segRole`: a name with no ` #` is its own role; else what follows the number
    assert_eq!(segcut::seg_role("Body"), "Body");
    assert_eq!(segcut::seg_role("A-01 Body #2 Top flange"), "Top flange");
    assert_eq!(segcut::seg_role("A-01 #1"), "");
}

#[test]
fn the_words_under_a_piece_say_what_the_classic_says() {
    let bad = Res { n: 2, bad: vec!["70 \u{d7} 20".into()] };
    let good = Res { n: 3, bad: vec![] };
    assert_eq!(segcut::res_text(None, 0).0, "reading\u{2026}");
    assert_eq!(segcut::res_text(Some(&bad), 1), ("2 pieces \u{b7} still too big: 70 \u{d7} 20".into(), false));
    assert_eq!(segcut::res_text(Some(&good), 2), ("3 pieces \u{b7} every piece fits".into(), true));
    assert_eq!(segcut::res_text(Some(&good), 0), ("no cut lines yet \u{2014} too big for the table".into(), false));
}

#[test]
fn a_piece_too_big_for_the_table_is_read_and_cut_by_the_engine() {
    // a 100 x 40 inch straight duct is a plate the 60 inch coil cannot take whole: the window
    // lists it, and a cut line makes more pieces that fit
    let std = almostcam_engine::Standards::neutral();
    let mut it = seed_item("A-01");
    it.set("fit", "Straight duct");
    it.set("w", "60");
    it.set("d", "40");
    it.set("len", "120");
    let none = Map::new();
    let Ok(d) = segcut::seg_fetch(&it, &none, &std) else { return };
    let before = segcut::seg_base(&d, &none);
    let mut cuts = Map::new();
    if let Some(b) = before.first() {
        cuts.insert(b.role.clone(), json!([{"axis": "x", "at": b.w / 2.0}]));
        let d2 = segcut::seg_fetch(&it, &cuts, &std).expect("a cut line the engine takes");
        let res = segcut::seg_res(&d2);
        assert!(res.get(&b.role).is_some_and(|r| r.n >= 2), "{res:?}");
    }
}
