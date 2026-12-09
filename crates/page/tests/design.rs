//! The LABEL DESIGNER held to the classic page's own `paper.js` (`tools/golden/page_design.py`
//! ran its `newFromPreset`, `addField`, `delField`, `setSeries`, `setField`, `dragStart` and
//! `fieldKey` on made-up templates and wrote `data/design_words.json`), then its templates kept
//! as files and the window driven.

use almostcam_engine::Standards;
use almostcam_page::labeldesign::Ld;
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT as _, Queryable as _};
use serde_json::{Value, json};

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/design_words.json")).expect("the golden file is JSON")
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(f64::NAN) - y.as_f64().unwrap_or(f64::NAN)).abs() < 1e-9,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

fn start(case: &Value) -> Ld {
    Ld {
        open: true,
        zoom: 1.0,
        tpl: case["tpl"].is_object().then(|| case["tpl"].clone()),
        sel: case["sel"].as_i64().filter(|i| *i >= 0).map(|i| i as usize),
        ..Ld::default()
    }
}

#[test]
fn every_edit_leaves_the_template_as_the_classic_leaves_it() {
    for (n, g) in gold().iter().enumerate() {
        let case = &g["case"];
        let mut d = start(case);
        let mut from = [0.0; 4];
        for (i, (s, want)) in case["steps"].as_array().unwrap().iter().zip(g["classic"].as_array().unwrap()).enumerate() {
            let fi = s["i"].as_u64().unwrap_or(0) as usize;
            match s["op"].as_str().unwrap() {
                "preset" => d.new_from_preset(s["preset"].as_str().unwrap()),
                "add" => d.add_field(s["kind"].as_str().unwrap(), s["key"].as_str().unwrap_or("")),
                "del" => d.del_field(),
                "series" => d.set_series(s["k"].as_str().unwrap(), s["v"].clone()),
                "field" => d.set_field(fi, s["k"].as_str().unwrap(), s["v"].clone()),
                "key" => {
                    let (dx, dy) = match s["key"].as_str().unwrap() {
                        "ArrowLeft" => (-1, 0),
                        "ArrowRight" => (1, 0),
                        "ArrowUp" => (0, -1),
                        "ArrowDown" => (0, 1),
                        _ => (0, 0),
                    };
                    if s["key"] == "Delete" {
                        d.sel = Some(fi);
                        d.del_field();
                    } else {
                        d.nudge(fi, dx, dy, s["shift"] == true, s["alt"] == true);
                    }
                }
                "drag" => {
                    d.sel = Some(fi);
                    let f = &d.fields()[fi];
                    from = ["x", "y", "w", "h"].map(|k| f[k].as_f64().unwrap_or(0.0));
                    d.drag_field(fi, s["mode"] == "size", from, s["dx"].as_f64().unwrap(), s["dy"].as_f64().unwrap());
                }
                op => panic!("{op}"),
            }
            let _ = from;
            assert!(same(d.tpl.as_ref().unwrap_or(&Value::Null), &want["tpl"]), "case {n} step {i}: {} vs {}", d.tpl.clone().unwrap_or_default(), want["tpl"]);
            if s["op"] != "series" && s["op"] != "field" {
                assert_eq!(d.sel.map_or(-1, |i| i as i64), want["sel"].as_i64().unwrap(), "case {n} step {i} sel");
            }
            assert_eq!(d.dirty, want["dirty"] == true, "case {n} step {i} dirty");
        }
    }
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-design-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_template_is_a_file_a_built_in_one_is_saved_under_a_new_name_and_delete_moves_it_aside() {
    let t_dir = dir("files");
    let mut task = almostcam_page::takeoff::Takeoff::new();
    let mut d = Ld::default();
    d.open_for(&task, &t_dir);
    assert!(d.builtin && d.tpl.is_some(), "{}", d.err);
    assert!(d.list.iter().any(|x| x["builtin"] == true));
    d.name = "Shop tag".into();
    d.add_field("text", "");
    assert!(d.dirty);
    let said = d.save(false, &t_dir).expect("saved");
    assert!(said.starts_with("Label template saved - Shop tag"), "{said}");
    assert!(!d.builtin && !d.dirty);
    let id = d.tpl.as_ref().unwrap()["id"].as_str().unwrap().to_string();
    assert!(d.list.iter().any(|x| x["id"] == id.as_str() && x["builtin"] == false));
    // USE FOR THIS JOB and then DELETE: the job goes back to the shop's template
    task.set_label_template(&id);
    let said = d.remove(&mut task, &t_dir).expect("moved aside");
    assert!(said.contains("_deleted"));
    assert!(!d.list.iter().any(|x| x["id"] == id.as_str()));
    assert_eq!(task.kept_ui["paper"]["labelTpl"], json!(""));
    // the preview is a PDF
    let pdf = d.preview(&task, &Standards::neutral()).expect("a preview");
    assert!(pdf.starts_with(b"%PDF-"));
    let _ = std::fs::remove_dir_all(&t_dir);
}

#[test]
fn the_window_opens_on_the_job_template_and_adds_a_field() {
    let d = dir("win");
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: Some(d.join("tpl")), jobs_dir: d.join("jobs") });
    p.open_label_designer();
    assert!(p.designer.open && p.designer.tpl.is_some());
    let n = p.designer.fields().len();
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 3000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    for w in ["LABEL DESIGNER", "SAVE", "SAVE AS NEW", "PREVIEW", "USE FOR THIS JOB", "CLOSE", "ADD", "REMOVE FIELD"] {
        assert!(h.query_all(By::new().predicate({ let w = w.to_string(); move |n| n.label().as_deref() == Some(w.as_str()) })).next().is_some(), "no {w}");
    }
    h.query_all(By::new().predicate(|n| n.role() != egui::accesskit::Role::Label && n.label().as_deref() == Some("ADD"))).next().unwrap().click();
    h.run_steps(3);
    assert_eq!(h.state().designer.fields().len(), n + 1);
    // CLOSE, by the pointer
    h.query_all(By::new().predicate(|n| n.role() != egui::accesskit::Role::Label && n.label().as_deref() == Some("CLOSE"))).last().expect("a CLOSE button").click();
    h.run_steps(3);
    assert!(!h.state().designer.open);
    let _ = std::fs::remove_dir_all(&d);
}

fn field_nums(p: &Page, i: usize) -> [f64; 4] {
    let f = &p.designer.fields()[i];
    ["x", "y", "w", "h"].map(|k| f[k].as_f64().unwrap_or(0.0))
}

fn drag(h: &mut Harness<'static, Page>, from: egui::Pos2, by: egui::Vec2) {
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(from + by * (k as f32 / 5.0)));
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton { pos: from + by, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
    h.run_steps(3);
}

/// The classic's `dragStart`: a field follows the pointer to the sixteenth of an inch, inside the
/// label, and its corner sizes it (never below a sixteenth, never past the label's edge).
#[test]
fn a_field_is_dragged_and_sized_on_the_label_the_way_the_classic_does() {
    let d = dir("drag");
    let mut p = Page::new(PageSetup { standards: Standards::neutral(), out_root: d.join("out"), templates: Some(d.join("tpl")), jobs_dir: d.join("jobs") });
    p.open_label_designer();
    let (lw, lh) = (p.designer.series_f("width", 4.0), p.designer.series_f("height", 3.0));
    let z = f64::from(almostcam_page::labeldesign::PX) * p.designer.zoom;
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 3000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    let sixteenth = |v: f64| ((v * 16.0).round() / 16.0 - v).abs() < 1e-9;
    // the first field that is a plain box of text, found by what the window says about it
    let nodes: Vec<(String, egui::Rect)> = h
        .query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.contains("arrow keys move it"))))
        .map(|n| (n.accesskit_node().label().map(|l| l.to_string()).unwrap_or_default(), n.rect()))
        .collect();
    assert!(!nodes.is_empty(), "the label's fields are on the window");
    // a field nothing drawn after it covers where the pointer goes: its middle and its corner
    let i = (0..nodes.len())
        .find(|&i| {
            let (c, k, t) = (nodes[i].1.center(), nodes[i].1.right_bottom(), nodes[i].1.min + egui::vec2(3.0, 3.0));
            (i + 1..nodes.len()).all(|j| !nodes[j].1.expand(6.0).contains(c) && !nodes[j].1.expand(6.0).contains(k) && !nodes[j].1.expand(6.0).contains(t))
        })
        .unwrap_or_else(|| panic!("every field is covered by another: {nodes:?}"));
    let rect = nodes[i].1;
    let before = field_nums(h.state(), i);
    // a drag moves the field by what the pointer moved, to the sixteenth
    let by = egui::vec2(36.0, 24.0);
    drag(&mut h, rect.center(), by);
    let after = field_nums(h.state(), i);
    let want = (before[0] + f64::from(by.x) / z, before[1] + f64::from(by.y) / z);
    assert!(sixteenth(after[0]) && sixteenth(after[1]), "{after:?}");
    assert!((after[0] - want.0).abs() <= 0.04 && (after[1] - want.1).abs() <= 0.04, "moved to {after:?}, the pointer asked for {want:?}");
    assert_eq!((after[2], after[3]), (before[2], before[3]), "moving does not size it");
    assert_eq!(h.state().designer.sel, Some(i), "a drag selects the field");
    // the corner handle sizes it: wider and taller by what the pointer moved, to the sixteenth, inside the label
    let rect = h.query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.contains("arrow keys move it")))).nth(i).unwrap().rect();
    let handle = h
        .query_all(By::new().predicate(|n| n.label().as_deref() == Some("Drag to size")))
        .map(|n| n.rect())
        .min_by(|a, b| (a.center() - rect.right_bottom()).length().total_cmp(&(b.center() - rect.right_bottom()).length()))
        .expect("a size handle");
    let before = field_nums(h.state(), i);
    let grow = egui::vec2(24.0, 16.0);
    drag(&mut h, handle.center(), grow);
    let sized = field_nums(h.state(), i);
    assert_ne!(sized, before, "the corner handle took no drag: handle {handle:?}, field {rect:?}");
    assert!(sixteenth(sized[2]) && sixteenth(sized[3]), "{sized:?}");
    let want = ((lw - before[0]).min(before[2] + f64::from(grow.x) / z), (lh - before[1]).min(before[3] + f64::from(grow.y) / z));
    assert!((sized[2] - want.0).abs() <= 0.04 && (sized[3] - want.1).abs() <= 0.04, "sized to {sized:?}, the pointer asked for {want:?}");
    assert_eq!((sized[0], sized[1]), (before[0], before[1]), "sizing does not move it");
    // dragging far past the label's corner stops inside it
    let r2 = h.query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.contains("arrow keys move it")))).nth(i).unwrap().rect();
    drag(&mut h, r2.min + egui::vec2(3.0, 3.0), egui::vec2(1000.0, 700.0));
    let far = field_nums(h.state(), i);
    assert!(far[0] <= lw - 0.0625 + 1e-9 && far[1] <= lh - 0.0625 + 1e-9, "{far:?} is inside the {lw} x {lh} label");
    assert!(far[0] > after[0] && far[1] > after[1]);
    let _ = std::fs::remove_dir_all(&d);
}
