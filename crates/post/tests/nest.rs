//! The nest against the Python nester: the same pieces must land on the same sheets at
//! the same places and turns, with the same separation cuts, and post the same programs.

use almostcam_engine::nest::nest;
use almostcam_engine::{Standards, blanks_for_item};
use almostcam_post::{Sheet, TablePost};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()).max(1.0)
}

fn check(name: &str) -> usize {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let pieces: Vec<_> = job["items"].as_array().unwrap().iter().filter_map(|it| blanks_for_item(it.as_object().unwrap(), &std).ok()).flat_map(|o| o.blanks).collect();
    let sheets = nest(&pieces, &std, true).unwrap();
    let want = gold["nest"].as_array().unwrap();
    assert_eq!(sheets.len(), want.len(), "{name}: sheet count");
    let post = TablePost::new(&std, None, Some(job["gauge"].as_str().unwrap_or("24")), None).unwrap();
    for (k, (s, w)) in sheets.iter().zip(want).enumerate() {
        let wp = w["placements"].as_array().unwrap();
        let got: Vec<String> = s.placements.iter().map(|p| p.blank.name.clone()).collect();
        let names: Vec<&str> = wp.iter().map(|p| p[0].as_str().unwrap()).collect();
        assert_eq!(got, names, "{name} sheet {k}: pieces");
        for (p, q) in s.placements.iter().zip(wp) {
            let rot = p.blank.meta.get("rot_deg").and_then(Value::as_f64).unwrap_or(0.0);
            assert!(close(p.x, q[1].as_f64().unwrap()) && close(p.y, q[2].as_f64().unwrap()), "{name} sheet {k} {}: at ({}, {}) vs {q}", p.blank.name, p.x, p.y);
            assert!(close(rot, q[3].as_f64().unwrap()), "{name} sheet {k} {}: turn {rot} vs {q}", p.blank.name);
        }
        assert!(close(s.separation_x, w["separation_x"].as_f64().unwrap()), "{name} sheet {k}: separation {} vs {}", s.separation_x, w["separation_x"]);
        let seps: Vec<f64> = w["coil_edge_seps"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(s.coil_edge_seps.len(), seps.len(), "{name} sheet {k}: coil-edge slits");
        assert!(s.coil_edge_seps.iter().zip(&seps).all(|(a, b)| close(*a, *b)), "{name} sheet {k}: slits {:?} vs {seps:?}", s.coil_edge_seps);
        if let Some(prog) = w.get("program").and_then(Value::as_str) {
            let sheet = Sheet { pieces: s.placements.iter().map(|p| p.blank.clone()).collect(), separation_x: s.separation_x, coil_edge_seps: s.coil_edge_seps.clone(), coil_height: None, index: k, ..Default::default() };
            let got = post.sheet_program(&sheet).unwrap();
            for (n, (g, wl)) in got.lines().zip(prog.lines()).enumerate() {
                assert_eq!(g, wl, "{name} sheet {k}, line {}", n + 1);
            }
            assert_eq!(got.lines().count(), prog.lines().count(), "{name} sheet {k}: line count");
        }
    }
    sheets.len()
}

#[test]
fn a_small_job_nests_true_shape_like_the_python_nester() {
    assert_eq!(check("nest_small"), 2);
}

#[test]
fn a_mixed_job_of_more_than_twelve_pieces_nests_like_the_python_nester() {
    assert_eq!(check("nest_mixed"), 3);
}

#[test]
fn coil_edge_pieces_take_the_columns_like_the_python_nester() {
    assert_eq!(check("nest_columns"), 3);
}

#[test]
fn the_column_packer_alone_nests_like_the_python_nester() {
    assert_eq!(check("nest_plain"), 3);
}
