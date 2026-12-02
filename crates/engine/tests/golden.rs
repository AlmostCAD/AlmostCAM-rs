//! Golden tests: the Rust engine against the Python engine on made-up jobs.
//!
//! `tools/golden/jobs/<name>.json` is the job (with optional standards overrides);
//! `tests/golden/<name>.json` is what the Python engine cut from it
//! (`tools/golden/dump_python.py`; on Windows `tests/golden/windows/<name>.json` when it
//! is there, see `almostcam-golden`). Every blank must match: names, entity kinds, every
//! point to 1e-7", bend lines, and the meta the Python carries (girth, height, drive
//! side, copy, coil edge ...). A refused item must be refused here too, with the same kind
//! and the same sentence.

use almostcam_engine::geometry::Entity;
use almostcam_engine::job::ErrorKind;
use almostcam_engine::{Standards, blanks_for_item};
use serde_json::Value;

const TOL: f64 = 1e-7;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL * a.abs().max(b.abs()).max(1.0)
}

fn xy(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

/// Angles that differ by whole turns are the same arc end.
fn same_angle(a: f64, b: f64) -> bool {
    close(a, b)
}

fn check_path(bl: &str, what: &str, ents: &[Entity], wo: &[Value]) {
    assert_eq!(ents.len(), wo.len(), "{bl}: {what} entity count");
    for (k, (e, we)) in ents.iter().zip(wo).enumerate() {
        match (e, we["t"].as_str().unwrap()) {
            (Entity::Line(l), "L") => {
                let ((ax, ay), (bx, by)) = (xy(&we["a"]), xy(&we["b"]));
                assert!(
                    close(l.a.x, ax) && close(l.a.y, ay) && close(l.b.x, bx) && close(l.b.y, by),
                    "{bl}: line {k} {l:?} vs {we}"
                );
            }
            (Entity::Arc(a), "A") => {
                let (cx, cy) = xy(&we["c"]);
                let ok = close(a.center.x, cx)
                    && close(a.center.y, cy)
                    && close(a.radius, we["r"].as_f64().unwrap())
                    && same_angle(a.start_deg, we["s"].as_f64().unwrap())
                    && same_angle(a.end_deg, we["e"].as_f64().unwrap());
                assert!(ok, "{bl}: arc {k} {a:?} vs {we}");
            }
            (e, t) => panic!("{bl}: entity {k} is {e:?}, Python has {t}"),
        }
    }
}

/// JSON equal, numbers to the point tolerance (an int and a float of one value agree).
fn same_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_json(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_json(v, w))),
        _ => a == b,
    }
}

pub fn check_job(name: &str) -> usize {
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value =
        serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let items = job["items"].as_array().unwrap();
    let golds = gold["items"].as_array().unwrap();
    assert_eq!(items.len(), golds.len());
    let mut checked = 0;
    for (it, g) in items.iter().zip(golds) {
        let label = format!("{name}/{}", it.get("name").and_then(Value::as_str).unwrap_or("(unnamed)"));
        let got = blanks_for_item(it.as_object().unwrap(), &std);
        if let Some(kind) = g.get("error").and_then(Value::as_str) {
            let e = got.err().unwrap_or_else(|| panic!("{label}: the Python engine refused it ({kind}); Rust cut it"));
            let got_kind = match e.kind {
                ErrorKind::Question { .. } => "ConstructionQuestion",
                ErrorKind::Stock => "StockError",
                _ => "JobError",
            };
            assert_eq!(got_kind, kind, "{label}: refusal kind: {}", e.message);
            if let Some(want) = g.get("message").and_then(Value::as_str) {
                assert_eq!(e.message, want, "{label}: the refusal word for word");
            }
            if let Some(want) = g.get("ask") {
                let ErrorKind::Question { ask } = &e.kind else { unreachable!() };
                assert!(same_json(ask, want), "{label}: the question's ask\n{ask}\nvs\n{want}");
            }
            checked += 1;
            continue;
        }
        let out = got.unwrap_or_else(|e| panic!("{label}: Rust refused it: {}", e.message));
        if let Some(want) = g.get("warnings").and_then(Value::as_array) {
            let want: Vec<&str> = want.iter().map(|w| w.as_str().unwrap()).collect();
            assert_eq!(out.warnings, want, "{label}: the item's own warnings");
        }
        if let Some(want) = g.get("notes").and_then(Value::as_array) {
            let want: Vec<&str> = want.iter().map(|w| w.as_str().unwrap()).collect();
            assert_eq!(out.notes, want, "{label}: the item's own notes");
        }
        if let Some(want) = g.get("rod_notes").and_then(Value::as_array) {
            let nm = format!("{}: ", it.get("name").and_then(Value::as_str).unwrap_or("item"));
            let mine: Vec<&String> = out.warnings.iter().filter(|w| w.starts_with(&nm) && w.contains("rod")).collect();
            let want: Vec<&str> = want.iter().map(|w| w.as_str().unwrap()).collect();
            assert_eq!(mine, want, "{label}: the tie-rod holes' notes");
        }
        let gb = g["blanks"].as_array().unwrap();
        assert_eq!(out.blanks.len(), gb.len(), "{label}: blank count");
        for (b, w) in out.blanks.iter().zip(gb) {
            let bl = format!("{label} {}", b.name);
            assert_eq!(b.name, w["name"].as_str().unwrap(), "{label}: blank name");
            assert_eq!(b.outline.closed, w["closed"].as_bool().unwrap(), "{bl}: closed");
            let wo = w["outline"].as_array().unwrap();
            check_path(&bl, "outline", &b.outline.entities, wo);
            let wh = w.get("holes").and_then(Value::as_array).cloned().unwrap_or_default();
            assert_eq!(b.holes.len(), wh.len(), "{bl}: hole count");
            for (k, (h, hw)) in b.holes.iter().zip(&wh).enumerate() {
                check_path(&bl, &format!("hole {k}"), &h.entities, hw.as_array().unwrap());
            }
            let wc = w.get("edge_cuts").and_then(Value::as_array).cloned().unwrap_or_default();
            assert_eq!(b.edge_cuts.len(), wc.len(), "{bl}: mill-edge cut count");
            for (k, (h, hw)) in b.edge_cuts.iter().zip(&wc).enumerate() {
                check_path(&bl, &format!("edge cut {k}"), &h.entities, hw.as_array().unwrap());
            }
            let wb = w["bend_lines"].as_array().unwrap();
            assert_eq!(b.bend_lines.len(), wb.len(), "{bl}: bend line count");
            for (l, v) in b.bend_lines.iter().zip(wb) {
                let v: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                assert!(close(l.a.x, v[0]) && close(l.a.y, v[1]) && close(l.b.x, v[2]) && close(l.b.y, v[3]), "{bl}: bend line {l:?} vs {v:?}");
            }
            let wk: Vec<String> = w.get("seam_kinds").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_str().unwrap().to_string()).collect()).unwrap_or_default();
            assert_eq!(almostcam_engine::seam_map::kinds_of(b), wk, "{bl}: seam kinds");
            for (k, v) in w["meta"].as_object().unwrap() {
                let mine = b.meta.get(k).unwrap_or_else(|| panic!("{bl}: meta '{k}' missing (Python has {v})"));
                let same = match (mine.as_f64(), v.as_f64()) {
                    (Some(a), Some(c)) => (a - c).abs() <= 1e-6,
                    _ => mine == v,
                };
                assert!(same, "{bl}: meta '{k}' {mine} vs {v}");
            }
            if let Some(wi) = w.get("item").and_then(Value::as_object) {
                let mi = b.meta.get("item").and_then(Value::as_object).unwrap_or_else(|| panic!("{bl}: meta 'item' missing"));
                for (k, v) in wi {
                    match (mi.get(k).and_then(Value::as_f64), v.as_f64()) {
                        (Some(a), Some(b)) => assert!((a - b).abs() <= 1e-9, "{bl}: meta item '{k}' {a} vs {b}"),
                        _ => assert_eq!(mi.get(k), Some(v), "{bl}: meta item '{k}'"),
                    }
                }
                for k in almostcam_engine::pipeline::ITEM_BUILDER_FIELDS {
                    let mine = mi.get(*k).filter(|v| !(v.is_null() || v.as_str() == Some("")));
                    assert_eq!(mine.is_some(), wi.contains_key(*k), "{bl}: meta item builder field '{k}'");
                }
                for k in almostcam_engine::pipeline::ITEM_LABEL_FIELDS {
                    let mine = mi.get(*k).filter(|v| !(v.is_null() || v.as_str() == Some("")));
                    assert_eq!(mine, wi.get(*k), "{bl}: meta item label field '{k}'");
                }
                assert_eq!(mi.get("spec"), wi.get("spec"), "{bl}: meta item spec");
            }
            assert_eq!(b.meta.get("reinforcing"), w.get("reinforcing"), "{bl}: reinforcing");
            if let Some(we) = w.get("seam_edges") {
                check_seam_edges(&bl, b.meta.get("seam_edges").unwrap_or(&Value::Null), we);
            }
        }
        if let Some(wj) = g.get("joints") {
            assert_eq!(Value::Array(out.joints.clone()), *wj, "{label}: the joints");
        }
        checked += 1;
    }
    checked
}

/// A piece's seam edges against the Python engine's: the words exactly, the numbers
/// (net line, middle, normal, strip, length) to 1e-7.
fn check_seam_edges(bl: &str, mine: &Value, want: &Value) {
    let (m, w) = (mine.as_array().unwrap_or_else(|| panic!("{bl}: no seam edges (Python has {})", want.as_array().map_or(0, Vec::len))), want.as_array().unwrap());
    assert_eq!(m.len(), w.len(), "{bl}: seam edge count\n{mine}\nvs\n{want}");
    for (k, (a, b)) in m.iter().zip(w).enumerate() {
        let what = format!("{bl}: seam edge {k} ({})", b["edge"]);
        let (ka, kb): (Vec<&String>, Vec<&String>) = (a.as_object().unwrap().keys().collect(), b.as_object().unwrap().keys().collect());
        assert_eq!(ka, kb, "{what}: its fields");
        for (f, v) in b.as_object().unwrap() {
            assert!(same_num_json(&a[f], v), "{what}: '{f}' {} vs {v}", a[f]);
        }
    }
}

/// Two JSON values the same, numbers to 1e-7.
fn same_num_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_num_json(p, q)),
        _ => a == b,
    }
}

#[test]
fn the_specs_tie_rod_holes_match_the_python_engine() {
    assert_eq!(check_job("rod_holes"), 14);
}

#[test]
fn straights_match_the_python_engine() {
    assert_eq!(check_job("straights"), 17);
}

#[test]
fn straights_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("straights_shop"), 6);
}

#[test]
fn radius_elbows_match_the_python_engine() {
    assert_eq!(check_job("elbows"), 12);
}

#[test]
fn radius_elbows_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("elbows_shop"), 4);
}

#[test]
fn transitions_match_the_python_engine() {
    assert_eq!(check_job("transitions"), 9);
}

#[test]
fn offsets_match_the_python_engine() {
    assert_eq!(check_job("offsets"), 21);
}

#[test]
fn offsets_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("offsets_shop"), 4);
}

#[test]
fn square_elbows_match_the_python_engine() {
    assert_eq!(check_job("sq_elbows"), 19);
}

#[test]
fn square_elbows_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("sq_elbows_shop"), 6);
}

#[test]
fn four_panel_pittsburgh_transitions_match_the_python_engine() {
    assert_eq!(check_job("pitts"), 7);
}

#[test]
fn four_panel_pittsburgh_transitions_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("pitts_shop"), 2);
}

#[test]
fn taps_tees_and_crosses_match_the_python_engine() {
    assert_eq!(check_job("tees"), 19);
}

#[test]
fn taps_tees_and_crosses_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("tees_shop"), 5);
}

#[test]
fn boots_match_the_python_engine() {
    assert_eq!(check_job("boots"), 11);
}

#[test]
fn boots_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("boots_shop"), 3);
}

#[test]
fn every_piece_carries_the_item_meta_the_stock_grouping_reads() {
    assert_eq!(check_job("item_meta"), 11);
}

#[test]
fn round_straights_and_their_girth_splits_match_the_python_engine() {
    assert_eq!(check_job("rounds"), 12);
}

#[test]
fn round_gored_elbows_match_the_python_engine() {
    assert_eq!(check_job("gores"), 10);
}

#[test]
fn square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("sq2r"), 12);
}

#[test]
fn square_to_rounds_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("sq2r_shop"), 4);
}

#[test]
fn a_square_to_round_that_leans_too_far_is_refused_with_its_limits() {
    let std = Standards::neutral();
    let it = |v: Value| v.as_object().unwrap().clone();
    let e = blanks_for_item(&it(serde_json::json!({"type": "square_to_round", "name": "X", "width": 10, "depth": 10, "length": 3, "end_a": "s_and_drive", "fit_params": {"dia": 24, "offset_x": 6}})), &std).unwrap_err();
    assert_eq!(e.message, "X: at 3\" tall a 24\" round with its centre 6\" off the square's cannot be developed on the 10\" x 10\" square in two U halves - at this height the halves lean so far that the band at the square end would cut through itself; make it at least 3-1/16\" tall or bring the round's centre within 5-3/4\" of the square's centre");
    let e = blanks_for_item(&it(serde_json::json!({"type": "square_to_round", "name": "X", "width": 8, "depth": 8, "length": 2, "end_a": "s_and_drive", "fit_params": {"dia": 20}})), &std).unwrap_err();
    assert_eq!(e.message, "X: at 2\" tall a 20\" round cannot be developed on the 8\" x 8\" square in two U halves - at this height the halves lean so far that the band at the square end would cut through itself; make it at least 2-7/16\" tall or use a round of at most 18-1/4\"");
}

#[test]
fn flat_oval_straights_elbows_and_caps_match_the_python_engine() {
    assert_eq!(check_job("ovals"), 19);
}

#[test]
fn a_flat_oval_elbow_with_thin_end_gores_is_refused_with_its_limits() {
    let std = Standards::neutral();
    let it = |v: Value| v.as_object().unwrap().clone();
    let e = blanks_for_item(&it(serde_json::json!({"type": "oval_elbow", "name": "X", "width": 30, "depth": 10, "fit_params": {"angle": 10, "pieces": 12, "throat": 1}})), &std).unwrap_err();
    assert_eq!(e.message, "X: a 10 deg flat-oval elbow in 12 pieces on a 1\" throat radius has end gores too thin at the throat for the seam's corner - the cut crosses itself; use at most 9 pieces or a throat radius of at least 3-1/8\"");
}

#[test]
fn flat_blanks_and_their_cut_outs_match_the_python_engine() {
    assert_eq!(check_job("cutouts"), 9);
}

#[test]
fn a_cut_out_off_the_piece_or_across_another_is_refused_by_name() {
    let std = Standards::neutral();
    let it = |v: Value| v.as_object().unwrap().clone();
    let e = blanks_for_item(&it(serde_json::json!({"type": "blank", "name": "K3", "width": 10, "length": 10, "cutouts": [{"shape": "circle", "x": 1, "y": 5, "dia": 4}]})), &std).unwrap_err();
    assert_eq!(e.message, "K3: cutout 1 (circle, 4.000 x 4.000 at 1.000, 5.000) is not inside the piece - it must sit wholly inside the 10.000 x 10.000 net area, not touching an edge");
    let e = blanks_for_item(&it(serde_json::json!({"type": "blank", "name": "K4", "width": 10, "length": 10, "cutouts": [{"shape": "circle", "x": 4, "y": 5, "dia": 4}, {"shape": "rect", "x": 6, "y": 5, "w": 3, "h": 3}]})), &std).unwrap_err();
    assert!(e.message.starts_with("K4: cutout 1 (dia 4.000 at 4.000, 5.000) crosses cutout 2 (3.000 x 3.000 at 6.000, 5.000) near "), "{}", e.message);
    let e = blanks_for_item(&it(serde_json::json!({"type": "straight_rect", "name": "K7", "width": 12, "depth": 8, "length": 24, "cutouts": [{"shape": "circle", "x": 4, "y": 4, "dia": 2}]})), &std).unwrap_err();
    assert_eq!(e.message, "K7: cutouts are cut on flat pieces only (blank, panel, end cap, custom part) - a straight rect is folded, so a hole in it is not built yet");
}

#[test]
fn round_collars_couplings_and_caps_match_the_python_engine() {
    assert_eq!(check_job("round_hw"), 18);
}

#[test]
fn reducers_and_flat_oval_transitions_match_the_python_engine() {
    assert_eq!(check_job("reducers"), 20);
}

#[test]
fn round_and_flat_oval_tees_laterals_crosses_and_taps_match_the_python_engine() {
    assert_eq!(check_job("branches"), 23);
}

#[test]
fn shoe_taps_on_a_round_main_a_wall_or_tilted_match_the_python_engine() {
    assert_eq!(check_job("shoes"), 12);
}

#[test]
fn triangulated_square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("sq2r_tri"), 8);
}

#[test]
fn elbows_with_turning_vanes_match_the_python_engine() {
    assert_eq!(check_job("vanes"), 6);
}

#[test]
fn every_piece_carries_the_item_label_fields_and_its_girth_mark() {
    assert_eq!(check_job("item_labels"), 10);
}

#[test]
fn era_cheeks_with_legged_relief_chains_match_the_python_engine() {
    assert_eq!(check_job("era_legs"), 4);
}

#[test]
fn era_cheeks_with_early_tab_returns_match_the_python_engine() {
    assert_eq!(check_job("era_early"), 4);
}

#[test]
fn standing_seam_face_splits_match_the_python_engine() {
    assert_eq!(check_job("face_split"), 20);
}

#[test]
fn a_face_split_is_asked_noted_or_refused_in_the_python_engine_words() {
    let std = Standards::neutral();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/face_split.json")).unwrap()).unwrap();
    let item = |n: &str| job["items"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap().as_object().unwrap().clone();
    let err = |n: &str| blanks_for_item(&item(n), &std).unwrap_err().message;
    let table = "the table cuts parts up to 117-7/8\" long and 59-3/4\" across the coil";
    let asks = " - the program asks before it changes how a piece is built.";
    assert_eq!(err("F1"), format!("F1: the W face of this 4-panel straight does not fit the table - the W face is 150-1/2\" x 49\" - {table}. Join two sheets with a 1\" standing seam? Pick where it goes (centered, full sheet + filler, or at a distance you type){asks}"));
    assert_eq!(err("F8"), format!("F8: the W and D faces of this 4-panel straight do not fit the table - the W face is 130-1/2\" x 31\"; the D face is 127\" x 31\" - {table}. Join two sheets with a 1\" standing seam? Pick where it goes (centered, full sheet + filler, or at a distance you type){asks}"));
    assert_eq!(err("F9"), format!("F9: a Two-L this size does not fit the table - each L piece is 171-1/4\" x 49\" - {table}. It cuts as 4 PANELS (one face pair with the Pittsburgh pocket on both long edges, the other pair with the tab): pick 4 panels for this item, or shorten the joint{asks} A 4-panel face wider than the table is then joined with a standing seam, and you are asked that too."));
    assert_eq!(err("F10"), "F10: a standing-seam face split joins the faces of a 4-PANEL straight - this item is cut as two-L; pick 4 panels or clear the split");
    assert_eq!(err("F13"), "F13: the W face seam at 150in is not on the face - the face is 150in between its corners");
    assert_eq!(err("F14"), "F14: the width face split mode 'half' is not one - choose equal (centered), max (full sheet + filler) or at (you place each seam)");
    assert_eq!(err("F15"), "F15: the W face piece 2 of 2 is 141.25in across with its seam strips - the table takes 117.875in; add a seam or move one");
    assert_eq!(err("F16"), format!("F16: 4 panels - W-PANEL 1 is 150-1/2\" x 71\"; {table}. The joint is too long for the coil: max joint with these connectors is 58-3/4\" - shorten the joint or split the run into joints. A face this wide takes a standing seam, but the joint is too long for the table either way - shorten the joint or split the run into joints."));
    assert_eq!(err("F17"), "F17: face_split names a 'top' face - a four-panel straight has a width face and a depth face");
    assert_eq!(err("F18"), "F18: the W face has two seams at 60in");
    assert_eq!(err("F20"), "F20: the width face piece count 1 must be a whole number from 2 to 24");
    let f3 = blanks_for_item(&item("F3"), &std).unwrap();
    assert_eq!(f3.notes[1], "The width face is 2 sheets joined by 1 STANDING SEAM (1\" each side, 1\" tall, standing inside the duct) at 116.625\" from the left corner - the same cut on both seam edges (VERIFY).");
    assert_eq!(f3.warnings.last().unwrap(), "FIRST ARTICLE: standing seam on a split face - each sheet's seam edge is cut 1\" (the same on both edges) and the two legs stand 1\" tall inside the duct. No production file cuts one: VERIFY the allowance and the height before production.");
    let f11 = blanks_for_item(&item("F11"), &std).unwrap();
    assert_eq!(f11.notes[1..], ["The width face is 2 sheets joined by 1 STANDING SEAM (1\" each side, 1\" tall, standing outside the duct) at 20\" from the left corner - the same cut on both seam edges (VERIFY).", "The W face would fit in one sheet - it is split because you asked for it."]);
    let f12 = blanks_for_item(&item("F12"), &std).unwrap();
    assert_eq!(f12.notes[1..], ["The W face fits the table in one sheet - no standing seam was needed."]);
}

#[test]
fn straights_split_into_face_panels_match_the_python_engine() {
    assert_eq!(check_job("joint_split"), 10);
}

#[test]
fn a_split_straight_says_why_in_the_python_engine_words() {
    let std = Standards::neutral();
    let it = serde_json::json!({"type": "straight_rect", "name": "J2", "width": 70, "depth": 64, "length": 30, "split": true});
    let out = blanks_for_item(it.as_object().unwrap(), &std).unwrap();
    assert_eq!(out.notes[0], "width 70\" + pittsburgh 1.25\" exceeds 59.75\" usable coil; split into 2 equal 35\" children; depth 64\" + pittsburgh 1.25\" exceeds 59.75\" usable coil; split into 2 equal 32\" children; converts to 4-panel straight duct — flat face panels, no L remainders");
    assert!(out.warnings.iter().any(|w| w == almostcam_engine::split::VERIFY_MID_FACE));
}

#[test]
fn transition_wraps_with_breaks_and_lips_match_the_python_engine() {
    assert_eq!(check_job("wrap_breaks"), 10);
}

#[test]
fn a_wrap_with_breaks_says_what_it_cut_in_the_python_engine_words() {
    let std = Standards::neutral();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/wrap_breaks.json")).unwrap()).unwrap();
    let item = |n: &str| job["items"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap().as_object().unwrap().clone();
    let b2 = blanks_for_item(&item("B2"), &std).unwrap();
    assert_eq!(b2.notes[..3], [
        "Transition: 16x10 -> 16x10 over 24\" - wrap w/ breaks: 2 combined-panel wraps (BTM+RGT, TOP+LFT), notched at the break (Pittsburgh lock: pocket leading / tab trailing both wraps)",
        "WRAP-BTM-RGT lip: lead 3.25\" up; trail 3.25\" down",
        "construction: transition_rect/wrap_breaks - Wrap w/ breaks — 2 combined-panel wraps, notched at the break",
    ]);
    let e = blanks_for_item(&item("B6"), &std).unwrap_err();
    assert_eq!(e.message, "B6: WRAP-BTM-RGT: chained faces do not lie in one plane along the connector edge - the tapered lip fast path only covers a straight (unbent) wrap; use the general chain path instead");
}

#[test]
fn straights_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_corners"), 8);
}

#[test]
fn unbent_panels_and_their_cut_outs_match_the_python_engine() {
    assert_eq!(check_job("panels"), 13);
}

#[test]
fn a_panel_is_refused_in_the_python_engine_words() {
    let std = Standards::neutral();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/panels.json")).unwrap()).unwrap();
    let err = |n: &str| {
        let it = job["items"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap().as_object().unwrap().clone();
        blanks_for_item(&it, &std).unwrap_err().message
    };
    assert_eq!(err("P6"), "P6: the break mark at 1/2\" is too close to the left side edge - its notch falls inside the corner cut of the Slip & Drive band there; with these ends a break must be at least 15/16\" from a side edge");
    assert_eq!(err("P8"), "P8: break mark at 30\" is outside the panel (0..24)");
    assert_eq!(err("P9"), "P9: seam_left must be 'pocket', 'tab' or 'none' (got 'lap')");
    assert_eq!(err("P10"), "P10: a mitred panel cannot also carry break marks");
    assert_eq!(err("P12"), "P12: the break mark at 29.2\" is too close to the right side edge (0.8\" from it) - its notch falls inside the corner cut of the Slip & Drive band there; with these ends a break must be at least 15/16\" from a side edge");
    assert_eq!(err("P13"), "P13: cutout 1 (circle, 4.000 x 4.000 at 1.000, 5.000) is not inside the piece - it must sit wholly inside the 20.000 x 15.000 net area, not touching an edge");
}

#[test]
fn custom_parts_and_their_cut_outs_match_the_python_engine() {
    assert_eq!(check_job("dxf_parts"), 9);
}

#[test]
fn a_custom_part_without_a_shape_is_refused_in_the_python_engine_words() {
    let std = Standards::neutral();
    let it = |v: Value| v.as_object().unwrap().clone();
    let e = blanks_for_item(&it(serde_json::json!({"type": "dxf_part", "name": "X7", "outline": []})), &std).unwrap_err();
    assert_eq!(e.message, "X7: the custom part has no outline - load a DXF file that holds one closed shape");
    let e = blanks_for_item(&it(serde_json::json!({"type": "dxf_part", "name": "X8", "outline": [["Q", 0, 0]]})), &std).unwrap_err();
    assert_eq!(e.message, "X8: the outline carries a piece that is not a line, an arc or a circle: ['Q', 0, 0]");
}

#[test]
fn end_caps_and_their_cut_outs_match_the_python_engine() {
    assert_eq!(check_job("end_caps"), 8);
}

#[test]
fn an_end_cap_is_refused_in_the_python_engine_words() {
    let std = Standards::neutral();
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/end_caps.json")).unwrap()).unwrap();
    let err = |n: &str| {
        let it = job["items"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap().as_object().unwrap().clone();
        blanks_for_item(&it, &std).unwrap_err().message
    };
    assert_eq!(err("C6"), "C6: end_cap: end treatment 'raw' has zero allowance — an end cap needs a folded edge");
    assert_eq!(err("C7"), "C7: cutout 1 (rect, 4.000 x 2.000 at 1.000, 6.000) is not inside the piece - it must sit wholly inside the 20.000 x 12.000 net area, not touching an edge");
    assert_eq!(err("C8"), "C8: flange depth must be positive, got -1.0");
}

#[test]
fn radius_elbows_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_elbows"), 10);
}

#[test]
fn era_legged_cheeks_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_era_legs"), 3);
}

#[test]
fn era_early_return_cheeks_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_era_early"), 3);
}

#[test]
fn square_elbows_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_sq_elbows"), 10);
}

#[test]
fn square_elbows_with_shop_drawn_corners_on_shop_style_standards_match_the_python_engine() {
    assert_eq!(check_job("drawn_sq_elbows_shop"), 6);
}

#[test]
fn bullhead_tees_and_crosses_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_bullheads"), 6);
}

#[test]
fn four_panel_transitions_and_offset_panels_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_pitts"), 6);
}


#[test]
fn four_piece_transitions_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_transitions"), 7);
}

#[test]
fn boots_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_boots"), 13);
}

#[test]
fn transition_wraps_with_breaks_and_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_wrap_breaks"), 10);
}

#[test]
fn ogee_offsets_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_ogees"), 5);
}

#[test]
fn pinwheel_straights_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_pinwheels"), 4);
}

#[test]
fn offset_pinwheels_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_offset_pinwheels"), 3);
}

#[test]
fn square_to_rounds_with_shop_drawn_corners_match_the_python_engine() {
    assert_eq!(check_job("drawn_sq2r"), 6);
}

#[test]
fn the_spec_engine_matches_the_python_engine() {
    assert_eq!(check_job("specs"), 14);
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/specs.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/specs.json"))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    std.merge(&job["standards"]);
    let mut eng = job.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "spec_items"] {
        eng.remove(k);
    }
    let items: Vec<&Value> = job["items"].as_array().unwrap().iter().chain(job["spec_items"].as_array().unwrap()).collect();
    let want = gold["resolved"].as_array().unwrap();
    assert_eq!(items.len(), want.len());
    for (it, w) in items.iter().zip(want) {
        let name = it["name"].as_str().unwrap();
        match (almostcam_engine::specs::resolve_item(it.as_object().unwrap(), &std, Some(&eng)), w.get("error")) {
            (Err(e), Some(we)) => assert_eq!(e, we.as_str().unwrap(), "{name}: refusal"),
            (Ok((r, _)), None) => assert!(same_json(&Value::Object(r.clone()), &w["item"]), "{name}: resolved\n{}\nvs\n{}", Value::Object(r), w["item"]),
            (got, _) => panic!("{name}: {got:?} vs {w}"),
        }
    }
}

#[test]
fn the_stick_optimizer_matches_the_python_engine() {
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/stock_1d.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/stock_1d.json"))).unwrap()).unwrap();
    let cases = job["stock_1d"].as_array().unwrap();
    let want = gold["stock_1d"].as_array().unwrap();
    assert_eq!(cases.len(), want.len());
    for (i, (c, w)) in cases.iter().zip(want).enumerate() {
        let cuts: Vec<(f64, String)> = c["cuts"].as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_str().unwrap().to_string())).collect();
        let limit = c.get("node_limit").and_then(Value::as_u64).unwrap_or(20000) as usize;
        match (almostcam_engine::stock_1d::optimize(&cuts, c["cfg"].as_object().unwrap(), limit), w.get("error")) {
            (Err(e), Some(we)) => assert_eq!(e, we.as_str().unwrap(), "case {}: refusal", i + 1),
            (Ok(p), None) => assert!(same_json(&p, &w["plan"]), "case {}\n{p}\nvs\n{}", i + 1, w["plan"]),
            (got, _) => panic!("case {}: {got:?} vs {w}", i + 1),
        }
    }
}

/// Every refused item of every made-up job (the run jobs' too): the same kind and the
/// same sentence, word for word.
#[test]
fn every_refusal_matches_the_python_engine_word_for_word() {
    let mut n = 0;
    let mut jobs: Vec<_> = std::fs::read_dir(root().join("tools/golden/jobs")).unwrap().map(|e| e.unwrap().path()).collect();
    jobs.sort();
    for path in jobs {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let gold = ["crates/engine/tests/golden", "crates/post/tests", "crates/labels/tests"].iter().map(|d| root().join(format!("{d}/{name}.json"))).find(|p| p.exists()).unwrap();
        let job: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(gold)).unwrap()).unwrap();
        let mut std = Standards::neutral();
        if let Some(over) = job.get("standards") {
            std.merge(over);
        }
        let golds = gold.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        for (it, g) in job["items"].as_array().unwrap().iter().zip(&golds) {
            let Some(want) = g.get("message").and_then(Value::as_str) else { continue };
            let label = format!("{name}/{}", g["name"].as_str().unwrap_or(""));
            let e = blanks_for_item(it.as_object().unwrap(), &std).err().unwrap_or_else(|| panic!("{label}: the Python engine refused it; Rust cut it"));
            assert_eq!(e.message, want, "{label}: the refusal word for word");
            n += 1;
        }
    }
    assert!(n >= 488, "refused items checked: {n}");
}

#[test]
fn round_multi_taps_match_the_python_engine() {
    assert_eq!(check_job("g2_round_multi_tap"), 15);
}

#[test]
fn rect_multi_taps_match_the_python_engine() {
    assert_eq!(check_job("g2_rect_multi_tap"), 10);
}

#[test]
fn tangential_saddles_match_the_python_engine() {
    assert_eq!(check_job("g2_tangential_saddle"), 9);
}

#[test]
fn oval_crosses_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_cross"), 7);
}

#[test]
fn oval_shoes_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_shoe"), 5);
}

#[test]
fn oval_branches_on_round_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_branch_on_round"), 6);
}

#[test]
fn oval_taps_on_rect_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_tap_rect"), 6);
}

#[test]
fn end_caps_with_a_hole_match_the_python_engine() {
    assert_eq!(check_job("g2_round_cap_hole"), 8);
}

#[test]
fn saddle_access_panels_match_the_python_engine() {
    assert_eq!(check_job("g2_saddle_access_panel"), 6);
}

#[test]
fn branch_plates_match_the_python_engine() {
    assert_eq!(check_job("g2_branch_plate"), 5);
}

#[test]
fn helix_outlets_match_the_python_engine() {
    assert_eq!(check_job("g2_helix_outlet"), 5);
}

#[test]
fn round_y_branches_match_the_python_engine() {
    assert_eq!(check_job("g2_round_y_branch"), 14);
}

#[test]
fn round_three_ways_match_the_python_engine() {
    assert_eq!(check_job("g2_round_three_way"), 10);
}

#[test]
fn oval_y_branches_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_y_branch"), 11);
}

#[test]
fn oval_to_round_breeches_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_to_round_breeches"), 7);
}

#[test]
fn reducer_taps_match_the_python_engine() {
    assert_eq!(check_job("g2_reducer_tap"), 16);
}

#[test]
fn conical_tees_match_the_python_engine() {
    assert_eq!(check_job("g2_conical_tee"), 11);
}

#[test]
fn reducing_gore_elbows_match_the_python_engine() {
    assert_eq!(check_job("g2_reducing_gore_elbow"), 12);
}

#[test]
fn gored_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_gored_offset"), 13);
}

#[test]
fn offset_reducing_bends_match_the_python_engine() {
    assert_eq!(check_job("g2_offset_reducing_bend"), 8);
}

#[test]
fn oval_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_offset"), 8);
}

#[test]
fn reducing_oval_elbows_match_the_python_engine() {
    assert_eq!(check_job("g2_reducing_oval_elbow"), 9);
}

#[test]
fn round_to_oval_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_round_to_oval_offset"), 8);
}

#[test]
fn oval_reducer_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_reducer_offset"), 5);
}

#[test]
fn plenum_boxes_match_the_python_engine() {
    assert_eq!(check_job("g2_plenum_box"), 19);
}

#[test]
fn grille_boxes_match_the_python_engine() {
    assert_eq!(check_job("g2_grille_box"), 13);
}

#[test]
fn filter_boxes_match_the_python_engine() {
    assert_eq!(check_job("g2_filter_box"), 10);
}

#[test]
fn slotted_plenums_match_the_python_engine() {
    assert_eq!(check_job("g2_slotted_plenum"), 8);
}

#[test]
fn skip_boxes_match_the_python_engine() {
    assert_eq!(check_job("g2_skip_box"), 8);
}

#[test]
fn rect_y_branches_match_the_python_engine() {
    assert_eq!(check_job("g2_rect_y_branch"), 18);
}

#[test]
fn rect_three_ways_match_the_python_engine() {
    assert_eq!(check_job("g2_rect_three_way"), 9);
}

#[test]
fn rect_pants_match_the_python_engine() {
    assert_eq!(check_job("g2_rect_pants"), 10);
}

#[test]
fn radius_tees_match_the_python_engine() {
    assert_eq!(check_job("g2_radius_tee"), 9);
}

#[test]
fn square_elbows_with_an_angled_back_match_the_python_engine() {
    assert_eq!(check_job("g2_sq_elbow_angled_back"), 9);
}

#[test]
fn radius_elbows_with_an_angled_front_match_the_python_engine() {
    assert_eq!(check_job("g2_radius_elbow_angled_front"), 8);
}

#[test]
fn radius_elbows_with_an_adjustable_back_match_the_python_engine() {
    assert_eq!(check_job("g2_radius_elbow_adj_back"), 9);
}

#[test]
fn octagonal_elbows_match_the_python_engine() {
    assert_eq!(check_job("g2_octagonal_elbow"), 8);
}

#[test]
fn offset_branch_tees_match_the_python_engine() {
    assert_eq!(check_job("g2_offset_tee_rect"), 8);
}

#[test]
fn radius_transitions_match_the_python_engine() {
    assert_eq!(check_job("g2_radius_transition"), 9);
}

#[test]
fn reducing_elbows_match_the_python_engine() {
    assert_eq!(check_job("g2_reducing_elbow"), 12);
}

#[test]
fn pyramid_hoods_match_the_python_engine() {
    assert_eq!(check_job("g2_pyramid_hood"), 7);
}

#[test]
fn canopy_hoods_match_the_python_engine() {
    assert_eq!(check_job("g2_canopy_hood"), 6);
}

#[test]
fn weather_skirts_match_the_python_engine() {
    assert_eq!(check_job("g2_weather_skirt"), 6);
}

#[test]
fn rectangular_cowls_match_the_python_engine() {
    assert_eq!(check_job("g2_cowl_rect"), 7);
}

#[test]
fn twin_roof_hoods_match_the_python_engine() {
    assert_eq!(check_job("g2_twin_roof_hood"), 6);
}

#[test]
fn straight_access_doors_match_the_python_engine() {
    assert_eq!(check_job("g2_straight_access_door"), 8);
}

#[test]
fn caps_with_a_hole_match_the_python_engine() {
    assert_eq!(check_job("g2_cap_with_hole"), 7);
}

#[test]
fn tap_plates_match_the_python_engine() {
    assert_eq!(check_job("g2_tap_plate"), 6);
}

#[test]
fn damper_sleeves_match_the_python_engine() {
    assert_eq!(check_job("g2_damper_sleeve_rect"), 10);
}

#[test]
fn damper_boxes_match_the_python_engine() {
    assert_eq!(check_job("g2_damper_box_rect"), 5);
}

#[test]
fn straight_splitters_match_the_python_engine() {
    assert_eq!(check_job("g2_straight_splitter"), 7);
}

#[test]
fn rising_branches_match_the_python_engine() {
    assert_eq!(check_job("g2_trunking_rising_branch"), 6);
}

#[test]
fn perforated_trays_match_the_python_engine() {
    assert_eq!(check_job("g2_tray_holes"), 7);
}

#[test]
fn angled_transitions_match_the_python_engine() {
    assert_eq!(check_job("g2_transition_angled"), 6);
}

#[test]
fn twisted_transitions_match_the_python_engine() {
    assert_eq!(check_job("g2_transition_twisted"), 5);
}

#[test]
fn tapers_with_unequal_straights_match_the_python_engine() {
    assert_eq!(check_job("g2_taper_unequal_ext"), 5);
}

#[test]
fn two_way_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_offset_two_way"), 4);
}

#[test]
fn double_offsets_match_the_python_engine() {
    assert_eq!(check_job("g2_double_offset"), 9);
}

#[test]
fn elliptical_reducers_match_the_python_engine() {
    assert_eq!(check_job("g2_elliptical_reducer"), 13);
}

#[test]
fn split_cones_with_holes_match_the_python_engine() {
    assert_eq!(check_job("g2_split_cone_holes"), 20);
}

#[test]
fn oval_dampers_match_the_python_engine() {
    assert_eq!(check_job("g2_oval_damper"), 12);
}

#[test]
fn angled_square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("g2_s2r_angled"), 15);
}

#[test]
fn right_angled_square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("g2_s2r_side_outlet"), 9);
}

#[test]
fn shoed_square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("g2_s2r_shoed"), 8);
    assert_eq!(check_job("g2_s2r_shoed_keys"), 1);
}

#[test]
fn twisted_offset_square_to_rounds_match_the_python_engine() {
    assert_eq!(check_job("g2_s2r_twisted_offset"), 8);
}

#[test]
fn drop_cheek_elbows_match_the_python_engine() {
    assert_eq!(check_job("g2_drop_cheek_elbow"), 14);
}

#[test]
fn round_dampers_match_the_python_engine() {
    assert_eq!(check_job("round_dampers"), 8);
    assert_eq!(check_job("round_dampers_bare"), 1);
}

#[test]
fn screen_frames_match_the_python_engine() {
    assert_eq!(check_job("screen_frames"), 7);
}

#[test]
fn flex_sections_match_the_python_engine() {
    assert_eq!(check_job("flex_sections"), 9);
}

#[test]
fn boxes_on_round_match_the_python_engine() {
    assert_eq!(check_job("box_on_rounds"), 8);
}

#[test]
fn curb_adapters_match_the_python_engine() {
    assert_eq!(check_job("curb_adapters"), 8);
    assert_eq!(check_job("curb_adapters_shop"), 2);
}

#[test]
fn curbs_match_the_python_engine() {
    assert_eq!(check_job("curbs"), 17);
}

#[test]
fn straights_and_panels_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_straight"), 11);
}

#[test]
fn rect_tees_crosses_and_multi_taps_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_tees"), 7);
}

#[test]
fn radius_elbows_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_elbows"), 12);
}

#[test]
fn square_throat_elbows_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_sq_elbows"), 20);
}

#[test]
fn transitions_boots_and_offsets_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_transitions"), 58);
}

#[test]
fn bullheads_and_drop_cheek_elbows_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_bullheads"), 13);
}

#[test]
fn square_to_rounds_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_sq2r"), 30);
}

#[test]
fn the_second_batch_rect_families_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_gap2_rect"), 45);
}

#[test]
fn the_second_batch_cheek_families_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_gap2_cheek"), 30);
}

#[test]
fn the_second_batch_hoods_and_tapers_publish_their_seam_edges_as_the_python_engine_does() {
    assert_eq!(check_job("seams_gap2_hoods"), 9);
}

/// Two JSON values the same, keys in the same order, numbers to 1e-7.
fn same_ordered(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}: the keys");
            for (k, v) in x {
                same_ordered(v, &y[k], &format!("{at}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: the length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same_ordered(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Number(x), Value::Number(y)) => assert!(close(x.as_f64().unwrap(), y.as_f64().unwrap()), "{at}: {x} vs {y}"),
        _ => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn every_items_construction_face_split_and_spec_report_match_the_python_engine() {
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/result_meta.json"))).unwrap()).unwrap();
    let want = gold["result_meta"].as_array().unwrap();
    let mut got = Vec::new();
    let mut jobs: Vec<_> = std::fs::read_dir(root().join("tools/golden/jobs")).unwrap().map(|e| e.unwrap().path()).collect();
    jobs.sort();
    for path in jobs {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        if name == "result_meta" {
            continue;
        }
        let job: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut std = Standards::neutral();
        if let Some(over) = job.get("standards") {
            std.merge(over);
        }
        for k in job.get("standards_replace").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            std.data[k] = job["standards"].get(k).cloned().unwrap_or(serde_json::json!({}));
        }
        for it in job["items"].as_array().unwrap() {
            let Ok(out) = blanks_for_item(it.as_object().unwrap(), &std) else { continue };
            got.push(serde_json::json!({"job": name, "name": it.get("name").cloned().unwrap_or(serde_json::json!("")),
                "construction": out.construction, "face_split": out.face_split, "auto": out.auto}));
        }
    }
    assert_eq!(got.len(), want.len(), "items cut");
    for (g, w) in got.iter().zip(want) {
        same_ordered(g, w, &format!("{}/{}", w["job"].as_str().unwrap(), w["name"].as_str().unwrap()));
    }
}

/// The fitting descriptors against the Python engine's: the ids, the expression
/// evaluator (values and refusals word for word), made-up descriptors validated, inputs
/// read off made-up items, the broken constraints, the warnings and the construction.
#[test]
fn the_fitting_descriptors_match_the_python_engine() {
    use almostcam_engine::fittings::{self, V};
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tools/golden/jobs/descriptors.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join("crates/engine/tests/golden/descriptors.json"))).unwrap()).unwrap();
    let (cases, want) = (&job["descriptors"], &gold["descriptors"]);
    assert_eq!(serde_json::json!(fittings::available()), want["available"]);
    let refusal = |kind: &str, m: &str| if kind == "KeyError" { format!("\"{m}\"") } else { m.to_string() };
    let mut n = 0;
    for (c, w) in cases["exprs"].as_array().unwrap().iter().zip(want["exprs"].as_array().unwrap()) {
        let at = c[0].as_str().unwrap();
        match (fittings::eval_expr(at, c[1].as_object().unwrap()), w.get("value")) {
            (Ok(v), Some(wv)) => assert!(same_ordered_ok(&v.to_json(), wv) && matches!(v, V::Bool(_)) == wv.is_boolean(), "{at}: {v:?} vs {wv}"),
            (Err(e), None) => assert_eq!(e, w["message"].as_str().unwrap(), "{at}"),
            (got, _) => panic!("{at}: {got:?} vs {w}"),
        }
        n += 1;
    }
    for (c, w) in cases["validate"].as_array().unwrap().iter().zip(want["validate"].as_array().unwrap()) {
        let d = c.as_object().unwrap();
        match fittings::validate(d, d.get("_as").and_then(Value::as_str)) {
            Ok(()) => assert!(w.get("ok").is_some(), "{w}"),
            Err(e) => assert_eq!(e, w["message"].as_str().unwrap()),
        }
        n += 1;
    }
    for (c, w) in cases["items"].as_array().unwrap().iter().zip(want["items"].as_array().unwrap()) {
        let at = c.to_string();
        let got = fittings::load(c[0].as_str().unwrap()).and_then(|d| {
            let vals = fittings::input_values(&d, c[1].as_object().unwrap())?;
            assert!(same_ordered_ok(&Value::Object(vals.clone()), &w["values"]), "{at}: the values {vals:?} vs {}", w["values"]);
            assert_eq!(serde_json::json!(fittings::check_constraints(&d, &vals)?), w["bad"], "{at}: the broken constraints");
            assert_eq!(serde_json::json!(fittings::warnings_for(&d, &vals)?), w["warnings"], "{at}: the warnings");
            fittings::pick_construction(&d, &vals, c[2].as_str()).map(|con| con["id"].as_str().unwrap().to_string())
        });
        match (got, w.get("pick")) {
            (Ok(id), Some(wp)) => assert_eq!(id, wp.as_str().unwrap(), "{at}"),
            (Err(e), None) => assert_eq!(refusal(w["error"].as_str().unwrap(), &e), w["message"].as_str().unwrap(), "{at}"),
            (got, _) => panic!("{at}: {got:?} vs {w}"),
        }
        n += 1;
    }
    assert_eq!(n, 65);
}

/// Two JSON values the same, keys in order, numbers by value.
fn same_ordered_ok(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x.keys().eq(y.keys()) && x.iter().all(|(k, v)| same_ordered_ok(v, &y[k])),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_ordered_ok(p, q)),
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        _ => a == b,
    }
}

#[test]
fn transitions_and_boots_follow_their_descriptors_as_the_python_engine_does() {
    // the construction notes, the four-piece fall back's note, the descriptors' warnings
    // and refusals
    assert_eq!(check_job("descriptor_items"), 10);
}
