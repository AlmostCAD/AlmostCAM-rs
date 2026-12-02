//! The kerf offset against the Python engine: every piece's outline offset to its scrap
//! side wound both ways, and each hole, by two half-widths (one small, one that drops the
//! features narrower than the kerf).

use almostcam_engine::geometry::{Entity, oriented_entities};
use almostcam_engine::{Standards, blanks_for_item};
use almostcam_post::kerf::offset_closed;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()).max(1.0)
}

/// Entities against the dump's (L = line a->b, A = arc centre / radius / start / end).
pub fn same_ents(got: &[Entity], want: &Value) -> Result<(), String> {
    let want = want.as_array().unwrap();
    if got.len() != want.len() {
        return Err(format!("{} entities vs {}", got.len(), want.len()));
    }
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        let n = |v: &Value, i: usize| v[i].as_f64().unwrap();
        let ok = match (g, w["t"].as_str().unwrap()) {
            (Entity::Line(l), "L") => close(l.a.x, n(&w["a"], 0)) && close(l.a.y, n(&w["a"], 1)) && close(l.b.x, n(&w["b"], 0)) && close(l.b.y, n(&w["b"], 1)),
            (Entity::Arc(a), "A") => {
                close(a.center.x, n(&w["c"], 0)) && close(a.center.y, n(&w["c"], 1)) && close(a.radius, w["r"].as_f64().unwrap()) && close(a.start_deg, w["s"].as_f64().unwrap()) && close(a.end_deg, w["e"].as_f64().unwrap())
            }
            _ => false,
        };
        if !ok {
            return Err(format!("entity {k}: {g:?} vs {w}"));
        }
    }
    Ok(())
}

#[test]
fn the_kerf_offset_matches_the_python_engine_on_every_piece() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join("tools/golden/jobs/kerf.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join("crates/engine/tests/golden/kerf.json"))).unwrap()).unwrap();
    let std = Standards::neutral();
    let ds: Vec<f64> = job["kerf"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let mut loops = 0;
    for (item, want) in job["items"].as_array().unwrap().iter().zip(gold["items"].as_array().unwrap()) {
        let out = blanks_for_item(item.as_object().unwrap(), &std).unwrap_or_else(|e| panic!("{}: {}", want["name"], e.message));
        let wb = want["blanks"].as_array().unwrap();
        assert_eq!(out.blanks.len(), wb.len(), "{}: pieces", want["name"]);
        for (b, w) in out.blanks.iter().zip(wb) {
            for (k, (&d, wk)) in ds.iter().zip(w["kerf"].as_array().unwrap()).enumerate() {
                let tag = format!("{} kerf {k}", b.name);
                same_ents(&offset_closed(&oriented_entities(&b.outline, "cw"), d, true), &wk["cw"]).unwrap_or_else(|e| panic!("{tag} clockwise: {e}"));
                same_ents(&offset_closed(&oriented_entities(&b.outline, "ccw"), d, false), &wk["ccw"]).unwrap_or_else(|e| panic!("{tag} counter-clockwise: {e}"));
                let wh = wk["holes"].as_array().unwrap();
                assert_eq!(b.holes.len(), wh.len(), "{tag}: holes");
                for (h, hw) in b.holes.iter().zip(wh) {
                    same_ents(&offset_closed(&oriented_entities(h, "ccw"), d, true), hw).unwrap_or_else(|e| panic!("{tag} hole: {e}"));
                }
                loops += 2 + wh.len();
            }
        }
    }
    assert_eq!(loops, 70);
}
