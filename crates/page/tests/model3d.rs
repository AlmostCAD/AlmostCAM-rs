//! The page's own 3D models held to the classic's `build3D` and the builders it picks, on made-up
//! items from every view (`tests/data/model3d_<group>.json`, made by `tools/golden/page_model3d.py`):
//! every path text, colour, dimension line, badge, note and edge word.

use almostcam_page::item::Item;
use almostcam_page::model3d::{EdgeLab, Pt, Scene};
use almostcam_page::preview3d::{Mesh, View};
use serde_json::Value;

fn cases(src: &str) -> Vec<Value> {
    let d: Value = serde_json::from_str(src).unwrap();
    d["cases"].as_array().unwrap().clone()
}

fn item_of(c: &Value) -> Item {
    let mut it = Item::default();
    for (k, v) in c["item"].as_object().unwrap() {
        it.set(k, v.as_str().unwrap());
    }
    it.id = it.get("id").to_string();
    it
}

fn view_of(c: &Value) -> View {
    View { turn: c["view"]["turn"].as_f64().unwrap(), tilt: c["view"]["tilt"].as_f64().unwrap(), zoom: c["view"]["zoom"].as_f64().unwrap() }
}

/// A tenth-rounded text without the sign of a negative zero (a value a hair either side of zero
/// reads `-0.0` in one engine and `0.0` in the other).
fn unsigned(s: &str) -> String {
    s.replace("-0.0", "0.0")
}

fn near(a: f64, b: &Value, what: &str) {
    let b = b.as_f64().unwrap_or_else(|| panic!("{what}: classic has {b}"));
    assert!((a - b).abs() < 1e-6, "{what}: {a} against the classic's {b}");
}

fn pt(p: Pt, w: &Value, what: &str) {
    near(p.x, &w["x"], &format!("{what} x"));
    near(p.y, &w["y"], &format!("{what} y"));
    near(p.dd, &w["dd"], &format!("{what} depth"));
}

fn edge(e: &EdgeLab, w: &Value, what: &str) {
    assert_eq!(e.txt, w["txt"].as_str().unwrap(), "{what}: word");
    assert_eq!(e.kind, w["kind"].as_str().unwrap(), "{what}: kind");
    for (k, v) in [("ax", e.ax), ("ay", e.ay), ("bx", e.bx), ("by", e.by), ("nx", e.nx), ("ny", e.ny), ("o", e.o), ("f", e.f), ("ang", e.ang), ("len", e.len)] {
        near(v, &w[k], &format!("{what} {k}"));
    }
}

/// A scene against the classic's `build3D` result.
fn same(tag: &str, s: &Scene, w: &Value) {
    let faces = w["faces"].as_array().unwrap();
    assert_eq!(s.faces.len(), faces.len(), "{tag}: faces");
    for (i, (f, c)) in s.faces.iter().zip(faces).enumerate() {
        assert_eq!(unsigned(&f.path.d()), unsigned(c["d"].as_str().unwrap()), "{tag} face {i}: path");
        assert_eq!(f.fill.as_deref().unwrap_or("none"), c["fill"].as_str().unwrap(), "{tag} face {i}: fill");
        assert_eq!(f.stroke, c.get("stroke").and_then(Value::as_str).unwrap_or("#33465c"), "{tag} face {i}: stroke");
    }
    let seams = w["seams"].as_array().unwrap();
    assert_eq!(s.seams.len(), seams.len(), "{tag}: seams");
    for (i, (f, c)) in s.seams.iter().zip(seams).enumerate() {
        assert_eq!(unsigned(&f.path.d()), unsigned(c["d"].as_str().unwrap()), "{tag} seam {i}");
        assert_eq!(f.mesh, c.get("mesh").and_then(Value::as_bool).unwrap_or(false), "{tag} seam {i}: mesh");
    }
    let dims = w["dims"].as_array().unwrap();
    assert_eq!(s.dims.len(), dims.len(), "{tag}: dims");
    for (i, (f, c)) in s.dims.iter().zip(dims).enumerate() {
        assert_eq!(unsigned(&f.path.d()), unsigned(c["d"].as_str().unwrap()), "{tag} dim {i}: path");
        assert_eq!(f.label, c["label"].as_str().unwrap(), "{tag} dim {i}: label");
        assert_eq!(f.key, c["key"].as_str().unwrap_or(""), "{tag} dim {i}: key");
        assert_eq!(unsigned(&format!("{:.1}", f.lx)), unsigned(c["lx"].as_str().unwrap()), "{tag} dim {i}: lx");
        assert_eq!(unsigned(&format!("{:.1}", f.ly)), unsigned(c["ly"].as_str().unwrap()), "{tag} dim {i}: ly");
    }
    pt(s.anchors.a_in, &w["anchors"]["aIn"], &format!("{tag} anchor in"));
    pt(s.anchors.a_out, &w["anchors"]["aOut"], &format!("{tag} anchor out"));
    pt(s.anchors.sm, &w["anchors"]["sm"], &format!("{tag} anchor seam"));
    let tags = w["tags"].as_array().unwrap();
    assert_eq!(s.tags.len(), tags.len(), "{tag}: badges");
    for (i, (f, c)) in s.tags.iter().zip(tags).enumerate() {
        assert_eq!(f.txt, c["txt"].as_str().unwrap(), "{tag} badge {i}");
        assert_eq!(f.fill, c["fill"].as_str().unwrap(), "{tag} badge {i}: fill");
        assert_eq!(unsigned(&format!("{:.1}", f.x)), unsigned(c["x"].as_str().unwrap()), "{tag} badge {i}: x");
        assert_eq!(unsigned(&format!("{:.1}", f.y)), unsigned(c["y"].as_str().unwrap()), "{tag} badge {i}: y");
    }
    let labels = w["labels"].as_array().unwrap();
    assert_eq!(s.labels.len(), labels.len(), "{tag}: notes");
    for (i, (f, c)) in s.labels.iter().zip(labels).enumerate() {
        assert_eq!(f.txt, c["txt"].as_str().unwrap(), "{tag} note {i}");
        assert_eq!(unsigned(&format!("{:.1}", f.x)), unsigned(c["x"].as_str().unwrap()), "{tag} note {i}: x");
        assert_eq!(unsigned(&format!("{:.1}", f.y)), unsigned(c["y"].as_str().unwrap()), "{tag} note {i}: y");
    }
    let els = w.get("edgeLabels").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(s.edge_labels.len(), els.len(), "{tag}: edge words");
    for (i, (f, c)) in s.edge_labels.iter().zip(&els).enumerate() {
        edge(f, c, &format!("{tag} edge word {i}"));
    }
}

use almostcam_page::model3d::{Pick, ctx::Eng, ctx::SeamEdge, pick, scene};

fn eng_of(c: &Value) -> Eng {
    let Some(e) = c.get("eng") else { return Eng::default() };
    let edges = e.get("seamEdges").and_then(Value::as_array).map(|a| {
        a.iter()
            .map(|x| {
                let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
                SeamEdge { face: s("face"), piece: s("piece"), text: s("text"), kind: s("kind") }
            })
            .collect()
    });
    let auto = |k: &str| e.get("auto").and_then(|a| a.get(k)).and_then(Value::as_str).map(String::from);
    Eng { seam_edges: edges, joints: e.get("joints").and_then(Value::as_array).map(Vec::len), face_split: e.get("faceSplit").cloned().filter(|v| !v.is_null()), auto: [auto("A"), auto("B")] }
}

/// The model each classic builder is, by its name.
fn pick_of(builder: &str) -> Pick {
    match builder {
        "buildFrame3D" => Pick::Frame,
        "buildPolyElbow3D" => Pick::SqElbow,
        "buildElbow3D" => Pick::Elbow,
        "buildS2R3D" => Pick::S2r,
        "buildOgee3D" => Pick::Ogee,
        "box" => Pick::Box,
        "buildBoot3D" => Pick::Boot,
        "buildTrueMesh3D" => Pick::EngineMesh,
        b => panic!("no model for {b}"),
    }
}

/// Every case of a group the classic drew with one of `builders` is drawn the same here, and each
/// of the builders is drawn in at least `least` cases.
fn held(src: &str, builders: &[&str], least: usize) {
    let cs = cases(src);
    for b in builders {
        assert!(cs.iter().filter(|c| c["builder"] == *b).count() >= least, "{b}: too few cases");
    }
    for (n, c) in cs.iter().enumerate() {
        let b = c["builder"].as_str().unwrap();
        assert!(builders.contains(&b), "case {n}: the classic drew it with {b}");
        let it = item_of(c);
        let mesh = match (c["eng"].get("mesh"), c["eng"]["meshKind"].as_str()) {
            (Some(m), _) if !m.is_null() => Mesh::from_doc(m),
            (_, Some(k)) => Some(Mesh { kind: k.to_string(), ..Mesh::default() }),
            _ => None,
        };
        assert_eq!(pick(&it, mesh.as_ref().map(|m| m.kind.as_str())), pick_of(b), "{b} case {n}: the model chosen");
        if b == "buildTrueMesh3D" {
            continue;
        }
        let s = scene(&it, &eng_of(c), &view_of(c), c["dims"].as_bool().unwrap(), mesh.as_ref()).expect("a model");
        same(&format!("{b} case {n} ({} {:?})", it.fit(), c["set"]), &s, &c["classic"]);
    }
}

#[test]
fn the_screen_frame_is_what_the_classic_draws() {
    held(include_str!("data/model3d_frame.json"), &["buildFrame3D"], 30);
}

#[test]
fn the_square_elbows_are_what_the_classic_draws() {
    held(include_str!("data/model3d_polyelbow.json"), &["buildPolyElbow3D", "buildElbow3D"], 30);
}

#[test]
fn the_radius_elbow_is_what_the_classic_draws() {
    held(include_str!("data/model3d_elbow.json"), &["buildElbow3D"], 30);
}

#[test]
fn the_square_to_round_is_what_the_classic_draws() {
    held(include_str!("data/model3d_s2r.json"), &["buildS2R3D"], 30);
}

#[test]
fn the_ogee_is_what_the_classic_draws() {
    held(include_str!("data/model3d_ogee.json"), &["buildOgee3D"], 30);
}

#[test]
fn the_plain_box_is_what_the_classic_draws() {
    held(include_str!("data/model3d_box.json"), &["box", "buildTrueMesh3D"], 2);
}

#[test]
fn the_boot_is_what_the_classic_draws() {
    held(include_str!("data/model3d_boot.json"), &["buildBoot3D"], 30);
}

#[test]
fn the_edge_words_are_placed_as_the_classic_places_them() {
    use almostcam_page::model3d::fit::{FieldBox, fit_edge_labels, fixed_box};
    let mut placed_any = false;
    let mut dropped_any = false;
    for (n, c) in cases(include_str!("data/model3d_fit.json")).iter().enumerate() {
        let f = |v: &Value, k: &str| v[k].as_f64().unwrap();
        let labels: Vec<EdgeLab> = c["labels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| EdgeLab {
                txt: l["txt"].as_str().unwrap().to_string(),
                kind: l["kind"].as_str().unwrap().to_string(),
                ax: f(l, "ax"),
                ay: f(l, "ay"),
                bx: f(l, "bx"),
                by: f(l, "by"),
                nx: f(l, "nx"),
                ny: f(l, "ny"),
                o: f(l, "o"),
                f: f(l, "f"),
                ang: f(l, "ang"),
                len: f(l, "len"),
            })
            .collect();
        let boxes: Vec<FieldBox> = c["boxes"].as_array().unwrap().iter().map(|b| FieldBox { x: f(b, "x"), y: f(b, "y"), w: f(b, "w"), h: f(b, "h") }).collect();
        let fixed: Vec<_> = c["fixed"].as_array().unwrap().iter().map(|b| fixed_box(f(b, "cx"), f(b, "cy"), f(b, "hw"), f(b, "hh"))).collect();
        let got = fit_edge_labels(&labels, &boxes, f(c, "k"), &fixed);
        let want = c["out"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "case {n}: how many words are kept");
        placed_any |= !want.is_empty();
        dropped_any |= want.len() < labels.len();
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.lab.txt, w["txt"].as_str().unwrap(), "case {n}: word");
            assert_eq!(g.fs, w["fs"].as_str().unwrap().trim_end_matches("px"), "case {n}: size");
            assert_eq!(g.sw, w["sw"].as_str().unwrap().trim_end_matches("px"), "case {n}: halo");
            assert_eq!(unsigned(&g.tf()), unsigned(w["tf"].as_str().unwrap()), "case {n}: place");
        }
    }
    assert!(placed_any && dropped_any, "the cases keep some words and drop some");
}

#[test]
fn the_field_boxes_go_where_the_classic_puts_them() {
    use almostcam_page::model3d::fit::FieldBox;
    use almostcam_page::model3d::overlay::Placer;
    let mut forced_any = false;
    for (n, c) in cases(include_str!("data/model3d_place.json")).iter().enumerate() {
        let k = c["k"].as_f64().unwrap();
        let mut p = Placer::new(k);
        for b in c["pre"].as_array().unwrap() {
            p.boxes.push(FieldBox { x: b["x"].as_f64().unwrap(), y: b["y"].as_f64().unwrap(), w: b["w"].as_f64().unwrap(), h: b["h"].as_f64().unwrap() });
        }
        for (i, q) in c["calls"].as_array().unwrap().iter().enumerate() {
            let f = |k: &str| q[k].as_f64().unwrap();
            let (x, y) = p.place(k, f("x"), f("y"), f("w"), f("h"));
            let px = |v: f64| format!("{:.1}px", v);
            assert_eq!((px(x), px(y)), (q["l"].as_str().unwrap().to_string(), q["t"].as_str().unwrap().to_string()), "case {n} box {i}");
        }
        assert_eq!(p.forced as u64, c["forced"].as_u64().unwrap(), "case {n}: boxes with no clear spot");
        forced_any |= p.forced > 0;
    }
    assert!(forced_any, "some cases crowd a box out");
}

/// What is painted for the golden models: the classic's colours, the words' sizes and the order.
#[test]
fn the_model_is_painted_as_the_classic_paints_it() {
    use almostcam_page::model3d::fit::fit_edge_labels;
    use almostcam_page::model3d::overlay::{OvIn, layout};
    use almostcam_page::scenedraw::{EDGE_WORD, INK, MESH_SEAM, Prim, SEAM, hex, prims};
    let paper = egui::Color32::WHITE;
    let (mut seams, mut words, mut dims, mut tags, mut holes) = (0, 0, 0, 0, 0);
    for src in [include_str!("data/model3d_box.json"), include_str!("data/model3d_elbow.json"), include_str!("data/model3d_frame.json"), include_str!("data/model3d_boot.json")] {
        for (n, c) in cases(src).iter().enumerate() {
            if c["builder"] == "buildTrueMesh3D" {
                continue;
            }
            let it = item_of(c);
            let mesh = match (c["eng"].get("mesh"), c["eng"]["meshKind"].as_str()) {
                (Some(m), _) if !m.is_null() => Mesh::from_doc(m),
                (_, Some(k)) => Some(Mesh { kind: k.to_string(), ..Mesh::default() }),
                _ => None,
            };
            let sc = scene(&it, &eng_of(c), &view_of(c), c["dims"].as_bool().unwrap(), mesh.as_ref()).expect("a model");
            let k = 0.9;
            let oin = OvIn { rows: vec![], has_conn: true, has_conn_b: true, flange_a: false, flange_b: false, flange_a_val: String::new(), flange_b_val: String::new(), wrap_breaks: false, lip_a_down: false, lip_b_down: false };
            let laid = layout(&sc, k, &oin);
            let kept = fit_edge_labels(&sc.edge_labels, &laid.placer.boxes, k, &laid.fixed_texts);
            let origin = egui::pos2(10.0, 20.0);
            let ps = prims(&sc, &kept, origin, k as f32, paper);
            // the model box: every drawn point lies in it, give or take what the classic lets a
            // model reach past its viewBox
            let inside = |p: &egui::Pos2| p.x > origin.x - 400.0 && p.x < origin.x + 680.0 * k as f32 + 400.0 && p.y > origin.y - 400.0 && p.y < origin.y + 500.0 * k as f32 + 400.0;
            for p in &ps {
                match p {
                    Prim::Fill { tris, .. } => {
                        assert!(tris.iter().flatten().all(inside), "case {n}: a face inside the box");
                        holes += 1;
                    }
                    Prim::Line { col, dash, .. } => {
                        if *col == hex(SEAM) {
                            assert!(dash.is_some(), "case {n}: a seam is dashed");
                            seams += 1;
                        }
                        if *col == hex(MESH_SEAM) {
                            assert!(dash.is_none(), "case {n}: a wire mesh is solid");
                        }
                    }
                    Prim::Text { size, col, bold, spacing, .. } => {
                        if *bold {
                            tags += 1;
                            assert_eq!(*col, paper, "case {n}: a badge's letter is paper");
                        } else {
                            assert!(*size >= 11.0 && *size <= 12.0, "case {n}: the words read 11 to 12 px on any screen");
                            assert!(*col == hex(INK) || *col == hex(EDGE_WORD), "case {n}: word colour");
                            // the classic's `letter-spacing`: an edge word's is wider than a size word's
                            let want = if *col == hex(EDGE_WORD) { 0.09 } else { 0.04 };
                            assert!((*spacing - want).abs() < 1e-6, "case {n}: letter spacing {spacing}");
                        }
                    }
                    Prim::Disc { .. } => {}
                }
            }
            // a word is painted for each dimension, note, kept edge word and badge
            let texts = ps.iter().filter(|p| matches!(p, Prim::Text { bold: false, .. })).count();
            assert_eq!(texts, sc.dims.len() + sc.labels.len() + kept.len(), "case {n}: the words");
            words += kept.len();
            dims += sc.dims.len();
        }
    }
    assert!(seams > 0 && words > 0 && dims > 0 && tags > 0, "the cases draw seams, words, dimensions and badges: {seams} {words} {dims} {tags} {holes}");
}

#[test]
fn a_ring_inside_a_ring_is_a_hole_and_a_ring_inside_the_hole_fills_again() {
    use almostcam_page::flat::fill_triangles;
    let sq = |x: f64, y: f64, s: f64| vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
    let area = |t: &[[[f64; 2]; 3]]| t.iter().map(|t| ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])).abs() / 2.0).sum::<f64>();
    // a frame: 20 by 20 with a 10 by 10 hole off to one side
    let a = area(&fill_triangles(&[sq(0.0, 0.0, 20.0), sq(2.0, 5.0, 10.0)]));
    assert!((a - 300.0).abs() < 1e-6, "{a}");
    // the hole drawn the other way round is the same hole
    let mut rev = sq(2.0, 5.0, 10.0);
    rev.reverse();
    let b = area(&fill_triangles(&[sq(0.0, 0.0, 20.0), rev]));
    assert!((b - 300.0).abs() < 1e-6, "{b}");
    // a patch inside the hole fills again; two holes cut out of one face
    let c = area(&fill_triangles(&[sq(0.0, 0.0, 40.0), sq(5.0, 5.0, 30.0), sq(10.0, 10.0, 10.0)]));
    assert!((c - (1600.0 - 900.0 + 100.0)).abs() < 1e-6, "{c}");
    let d = area(&fill_triangles(&[sq(0.0, 0.0, 40.0), sq(4.0, 4.0, 10.0), sq(24.0, 20.0, 10.0)]));
    assert!((d - 1400.0).abs() < 1e-6, "{d}");
}
