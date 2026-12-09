//! The Nest tab's job options and sketch rules, held to the classic page's own code
//! (`setJobOpt`, `setFillerMax`, `dropFillerPart`, `addFillerItem`, `startCadDrag`): what each
//! one keeps, drops and posts.

use almostcam_engine::Standards;
use almostcam_page::nestdraw::{self, Cad, CadKind};
use almostcam_page::nestopts;
use almostcam_page::takeoff::Takeoff;
use serde_json::json;

fn with_hand_layout() -> Takeoff {
    let mut t = Takeoff::new();
    t.kept_ui.insert("layout".into(), json!({"a": {"sheet": 0}}));
    t.kept_ui.insert("cutOrder".into(), json!(["a"]));
    t
}

fn hand_gone(t: &Takeoff) -> bool {
    !t.kept_ui.contains_key("layout") && !t.kept_ui.contains_key("cutOrder")
}

#[test]
fn a_job_option_drops_the_hand_nest_and_keeps_the_others() {
    let mut t = with_hand_layout();
    t.set_job_opt("seg", json!("half"));
    assert!(hand_gone(&t));
    t.set_job_opt("fillOn", json!(true));
    let o = nestopts::job_opts(&t);
    assert_eq!(o["seg"], "half");
    assert_eq!(o["fillOn"], true);
}

#[test]
fn a_filler_part_max_is_a_whole_number_never_below_zero() {
    let std = Standards::neutral();
    let mut t = Takeoff::new();
    t.add_filler_part(&std, json!({"name": "Plate 4 x 6", "w": 4, "l": 6, "max": 0}).as_object().unwrap().clone());
    for (typed, max) in [("3.7", 3), ("-2", 0), ("abc", 0), ("12", 12)] {
        t.set_filler_max(&std, 0, typed);
        assert_eq!(nestopts::fill_parts(&t, &std)[0]["max"], max, "{typed}");
    }
    t.drop_filler_part(&std, 0);
    assert!(nestopts::fill_parts(&t, &std).is_empty());
}

#[test]
fn a_filler_blank_is_a_job_item_the_size_of_the_gap_and_the_hand_nest_goes() {
    let mut t = with_hand_layout();
    let n = t.items.len();
    t.add_filler_item(5.03, 7.5, "");
    assert_eq!(t.items.len(), n + 1);
    let it = t.items.last().unwrap();
    assert_eq!(it.get("fit"), "Blank");
    assert_eq!(it.get("special"), "FILLER BLANK");
    assert_eq!(it.get("qty"), "1");
    // the size goes to the sixteenth
    assert!((it.inches("w") - 5.0).abs() < 1e-9, "{}", it.get("w"));
    assert!((it.inches("len") - 7.5).abs() < 1e-9);
    assert!(hand_gone(&t));
}

#[test]
fn a_sketch_line_leans_flat_or_upright_only_when_nearly_so() {
    // under the quarter-inch / 5.5% band a line is made flat or upright; Shift takes the nearer axis
    let (p, lean) = nestdraw::lean_line((0.0, 0.0), (10.0, 0.2), false);
    assert_eq!((p, lean), ((10.0, 0.0), Some('H')));
    let (p, lean) = nestdraw::lean_line((0.0, 0.0), (0.2, 10.0), false);
    assert_eq!((p, lean), ((0.0, 10.0), Some('V')));
    let (p, lean) = nestdraw::lean_line((0.0, 0.0), (10.0, 4.0), false);
    assert_eq!((p, lean), ((10.0, 4.0), None));
    let (p, lean) = nestdraw::lean_line((0.0, 0.0), (10.0, 4.0), true);
    assert_eq!((p, lean), ((10.0, 0.0), Some('H')));
}

#[test]
fn the_sketch_is_kept_in_the_job_and_comes_back_as_drawn() {
    let mut t = Takeoff::new();
    let cad = vec![Cad { sheet: 0, kind: CadKind::Line { x1: 1.0, y1: 2.0, x2: 6.0, y2: 2.0 } }];
    nestdraw::store_cad(&mut t.kept_ui, &cad);
    let back = nestdraw::cad_of(&t.kept_ui);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].to_json(), cad[0].to_json());
    nestdraw::store_cad(&mut t.kept_ui, &[]);
    assert!(nestdraw::cad_of(&t.kept_ui).is_empty());
}

fn pt(x: f64, y: f64, edge: Option<[f64; 4]>) -> nestdraw::MPoint {
    nestdraw::MPoint { x, y, hit: nestdraw::Hit::Free, edge }
}

#[test]
fn the_measure_line_reads_as_the_classic_reads_with_its_marks_kept_as_characters() {
    // a flat measure has no angle; a slanted one has the angle mark and 0 to 180 degrees
    let flat = nestdraw::measure_text(&pt(0.0, 0.0, None), &pt(12.0, 0.0, None));
    assert!(flat.contains("\u{394}X") && flat.contains("\u{394}Y") && !flat.contains('\u{2220}'), "{flat}");
    let slant = nestdraw::measure_text(&pt(0.0, 0.0, None), &pt(10.0, 10.0, None));
    assert!(slant.contains("\u{2220}45.0\u{b0}"), "{slant}");
    // two edges side by side say PARALLEL with the gap between them; at a right angle PERPENDICULAR
    let par = nestdraw::measure_text(&pt(0.0, 0.0, Some([0.0, 0.0, 10.0, 0.0])), &pt(3.0, 5.0, Some([0.0, 5.0, 10.0, 5.0])));
    assert!(par.contains("\u{2225} PARALLEL \u{b7} gap 5"), "{par}");
    let perp = nestdraw::measure_text(&pt(0.0, 0.0, Some([0.0, 0.0, 10.0, 0.0])), &pt(3.0, 5.0, Some([3.0, 0.0, 3.0, 9.0])));
    assert!(perp.contains("\u{22a5} PERPENDICULAR"), "{perp}");
    let skew = nestdraw::measure_text(&pt(0.0, 0.0, Some([0.0, 0.0, 10.0, 0.0])), &pt(3.0, 5.0, Some([0.0, 0.0, 10.0, 10.0])));
    assert!(skew.contains("edges \u{2220}45.0\u{b0}"), "{skew}");
}
