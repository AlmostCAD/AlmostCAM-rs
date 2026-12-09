//! The 3D preview held to the classic's own `buildTrueMesh3D` on made-up meshes
//! (`tests/data/mesh3d_words.json`, made by `tools/golden/page_mesh3d.py`), and the view buttons
//! driven as a person drives them.

use almostcam_engine::Standards;
use almostcam_page::preview3d::{Mesh, VIEWS, View, label_y, project};
use almostcam_page::{Page, PageSetup};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/mesh3d_words.json")).unwrap()
}

#[test]
fn the_faces_are_what_the_classic_draws_from_every_view() {
    let d = data();
    let meshes: Vec<Mesh> = d["meshes"].as_array().unwrap().iter().map(|m| Mesh::from_doc(m).unwrap()).collect();
    let views = d["views"].as_array().unwrap();
    let classic = d["classic"].as_array().unwrap();
    assert_eq!(classic.len(), meshes.len() * views.len());
    for (n, c) in classic.iter().enumerate() {
        let (mesh, v) = (&meshes[n / views.len()], &views[n % views.len()]);
        let view = View {
            turn: v["turn"].as_f64().unwrap(),
            tilt: v["tilt"].as_f64().unwrap(),
            zoom: v["zoom"].as_f64().unwrap(),
        };
        let (faces, lowest) = project(mesh, &view);
        let want = c["faces"].as_array().unwrap();
        assert_eq!(faces.len(), want.len(), "case {n}: faces");
        for (i, (f, w)) in faces.iter().zip(want).enumerate() {
            assert_eq!(f.path(), w["d"].as_str().unwrap(), "case {n} face {i}: path");
            assert_eq!(f.colour(), w["fill"].as_str().unwrap(), "case {n} face {i}: fill");
            assert!((f.dd - w["dd"].as_f64().unwrap()).abs() < 1e-9, "case {n} face {i}: depth");
        }
        assert_eq!(format!("{:.1}", label_y(lowest)), c["labelY"].as_str().unwrap(), "case {n}: size words");
    }
}

#[test]
fn the_view_buttons_set_the_turn_and_tilt_the_classic_does() {
    let mut v = View::default();
    assert_eq!((v.turn, v.tilt, v.zoom), (35.0, 22.0, 1.0));
    assert_eq!(v.on(), [true, false, false, false, false, false, false]);
    for (i, b) in VIEWS.iter().enumerate() {
        v.set(i);
        assert_eq!((v.turn, v.tilt), (b.2, b.3), "{}", b.0);
        assert!(v.on()[i], "{}", b.0);
    }
    // turned right 15 degrees twice from the front
    v.set(1);
    v.rotate(15.0);
    v.rotate(15.0);
    assert_eq!(v.turn, 30.0);
    assert_eq!(v.on().iter().filter(|b| **b).count(), 0);
    // the zoom stays between 0.4 and 2.2
    for _ in 0..30 {
        v.zoom_in();
    }
    assert_eq!(v.zoom, 2.2);
    for _ in 0..60 {
        v.zoom_out();
    }
    assert_eq!(v.zoom, 0.4);
    // 90 and the top press two buttons, as in the classic
    v.turn = 90.0;
    v.tilt = 78.0;
    assert_eq!(v.on().iter().filter(|b| **b).count(), 2);
}

fn harness() -> Harness<'static, Page> {
    let d = std::env::temp_dir().join(format!("almostcam-prev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let page = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: d.join("out"),
        templates: None,
        jobs_dir: d.join("jobs"),
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| {
        !matches!(n.role(), Role::Label | Role::GenericContainer | Role::Unknown | Role::Window)
            && n.label().as_deref() == Some(l.as_str())
    }))
    .next()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(3);
}

#[test]
fn the_preview_has_the_classics_view_buttons_and_dims_toggle() {
    let mut h = harness();
    assert_eq!(h.state().view, View::default());
    click(&mut h, "TOP Top");
    assert_eq!((h.state().view.turn, h.state().view.tilt), (35.0, 78.0));
    click(&mut h, "FRT Front (Side A toward you)");
    assert_eq!((h.state().view.turn, h.state().view.tilt), (0.0, 4.0));
    click(&mut h, "Rotate right 15\u{b0}");
    assert_eq!(h.state().view.turn, 15.0);
    click(&mut h, "Rotate left 15\u{b0}");
    click(&mut h, "Rotate left 15\u{b0}");
    assert_eq!(h.state().view.turn, -15.0);
    click(&mut h, "Zoom in");
    assert!((h.state().view.zoom - 1.2).abs() < 1e-9);
    click(&mut h, "Zoom out");
    assert!((h.state().view.zoom - 1.0).abs() < 1e-9);
    assert!(h.state().dims_on);
    click(&mut h, "DIMS");
    assert!(!h.state().dims_on);
    // the straight duct has a mesh of its own from the engine
    assert!(h.state_mut().mesh_of_selected().is_some_and(|m| !m.faces.is_empty()));
}

#[test]
fn a_custom_part_is_drawn_as_the_classic_draws_it() {
    use almostcam_page::preview3d::project_dxf;
    let d: Value = serde_json::from_str(include_str!("data/dxf3d_words.json")).unwrap();
    let views = d["views"].as_array().unwrap();
    let classic = d["classic"].as_array().unwrap();
    for (n, c) in classic.iter().enumerate() {
        let item = &d["items"][n / views.len()];
        let v = &views[n % views.len()];
        let view = View { turn: v["turn"].as_f64().unwrap(), tilt: v["tilt"].as_f64().unwrap(), zoom: v["zoom"].as_f64().unwrap() };
        let faces = project_dxf(&item["dxf"], item["mirror"] == "Turned over", &view);
        let want = c["faces"].as_array().unwrap();
        assert_eq!(faces.len(), want.len(), "case {n}: faces");
        // two walls of a round hole stand the same distance away and the last digit of their
        // depth decides which is painted first (it differs between maths libraries, and the two
        // never overlap), so the faces are held as a set, and our order by depth
        let key = |p: String, f: String, e: String| format!("{p}|{f}|{e}");
        let mut got_set: Vec<String> = faces.iter().map(|f| key(f.path(), f.colour(), f.stroke_colour())).collect();
        let mut want_set: Vec<String> = want
            .iter()
            .map(|w| key(w["d"].as_str().unwrap().into(), w["fill"].as_str().unwrap().into(), w["stroke"].as_str().unwrap().into()))
            .collect();
        got_set.sort();
        want_set.sort();
        assert_eq!(got_set, want_set, "case {n}: faces");
        let walls: Vec<f64> = faces.iter().filter(|f| f.dd != 0.0).map(|f| f.dd).collect();
        assert!(walls.windows(2).all(|w| w[0] <= w[1]), "case {n}: far to near");
        // the top and bottom faces keep their places: bottom first, top last
        for (f, w) in [(faces.first(), want.first()), (faces.last(), want.last())] {
            if let (Some(f), Some(w)) = (f, w)
                && f.dd == 0.0
            {
                assert_eq!(f.path(), w["d"].as_str().unwrap(), "case {n}: an end face");
            }
        }
    }
}
