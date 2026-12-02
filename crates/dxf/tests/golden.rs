//! The DXF writer against the Python writer: the same blanks must write the same file,
//! byte for byte (true arcs, the same layers, the same numbers).

use almostcam_engine::{Standards, blanks_for_item};
use serde_json::Value;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check(name: &str) -> usize {
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value =
        serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root().join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let mut n = 0;
    for (it, g) in job["items"].as_array().unwrap().iter().zip(gold["items"].as_array().unwrap()) {
        let Some(want) = g.get("dxf").and_then(Value::as_str) else { continue };
        let out = blanks_for_item(it.as_object().unwrap(), &std).unwrap();
        let got = almostcam_dxf::write_pattern(&out.blanks);
        if got != want {
            let at = got.bytes().zip(want.bytes()).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
            let lo = at.saturating_sub(120);
            panic!("{name}/{}: DXF differs at byte {at}:\n--- rust\n{}\n--- python\n{}", g["name"], &got[lo..(at + 80).min(got.len())], &want[lo..(at + 80).min(want.len())]);
        }
        n += 1;
    }
    n
}

#[test]
fn straight_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("straights") >= 10);
}

#[test]
fn elbow_patterns_with_true_arcs_write_the_same_dxf_as_the_python_writer() {
    assert!(check("elbows") >= 9);
}

#[test]
fn offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("offsets") >= 15);
}

#[test]
fn square_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("sq_elbows") >= 12);
}

#[test]
fn four_panel_pittsburgh_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("pitts") >= 5);
}

#[test]
fn tap_and_tee_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("tees") >= 13);
}

#[test]
fn boot_patterns_write_the_same_dxf_as_the_python_writer() {
    assert!(check("boots") >= 10);
}

#[test]
fn split_straight_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("joint_split"), 10);
}

#[test]
fn transition_wraps_with_breaks_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("wrap_breaks"), 7);
}

#[test]
fn straights_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_corners"), 8);
}

#[test]
fn unbent_panels_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("panels"), 7);
}

#[test]
fn custom_parts_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("dxf_parts"), 7);
}

#[test]
fn end_caps_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("end_caps"), 5);
}

#[test]
fn radius_elbows_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_elbows"), 10);
}

#[test]
fn square_elbows_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_sq_elbows"), 10);
}

#[test]
fn bullheads_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_bullheads"), 6);
}

#[test]
fn four_panel_transitions_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_pitts"), 6);
}


#[test]
fn four_piece_transitions_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_transitions"), 7);
}

#[test]
fn boots_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_boots"), 12);
}

#[test]
fn transition_wraps_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_wrap_breaks"), 8);
}

#[test]
fn ogee_offsets_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_ogees"), 5);
}

#[test]
fn pinwheel_straights_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_pinwheels"), 4);
}

#[test]
fn offset_pinwheels_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_offset_pinwheels"), 3);
}

#[test]
fn square_to_rounds_with_shop_drawn_corners_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("drawn_sq2r"), 6);
}

#[test]
fn multi_tap_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_round_multi_tap"), 7);
}

#[test]
fn rect_multi_tap_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_rect_multi_tap"), 5);
}

#[test]
fn tangential_saddle_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_tangential_saddle"), 5);
}

#[test]
fn oval_cross_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_cross"), 3);
}

#[test]
fn oval_shoe_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_shoe"), 3);
}

#[test]
fn oval_branch_on_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_branch_on_round"), 3);
}

#[test]
fn oval_tap_on_rect_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_tap_rect"), 4);
}

#[test]
fn end_cap_with_a_hole_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_round_cap_hole"), 5);
}

#[test]
fn saddle_access_panel_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_saddle_access_panel"), 3);
}

#[test]
fn branch_plate_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_branch_plate"), 4);
}

#[test]
fn helix_outlet_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_helix_outlet"), 4);
}

#[test]
fn round_y_branch_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_round_y_branch"), 5);
}

#[test]
fn round_three_way_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_round_three_way"), 3);
}

#[test]
fn oval_y_branch_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_y_branch"), 4);
}

#[test]
fn oval_to_round_breeches_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_to_round_breeches"), 3);
}

#[test]
fn reducer_tap_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_reducer_tap"), 7);
}

#[test]
fn conical_tee_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_conical_tee"), 3);
}

#[test]
fn reducing_gore_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_reducing_gore_elbow"), 5);
}

#[test]
fn gored_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_gored_offset"), 5);
}

#[test]
fn offset_reducing_bend_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_offset_reducing_bend"), 4);
}

#[test]
fn oval_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_offset"), 4);
}

#[test]
fn reducing_oval_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_reducing_oval_elbow"), 4);
}

#[test]
fn round_to_oval_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_round_to_oval_offset"), 4);
}

#[test]
fn oval_reducer_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_reducer_offset"), 3);
}

#[test]
fn plenum_box_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_plenum_box"), 7);
}

#[test]
fn grille_box_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_grille_box"), 6);
}

#[test]
fn filter_box_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_filter_box"), 3);
}

#[test]
fn slotted_plenum_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_slotted_plenum"), 3);
}

#[test]
fn skip_box_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_skip_box"), 5);
}

#[test]
fn rect_y_branch_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_rect_y_branch"), 7);
}

#[test]
fn rect_three_way_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_rect_three_way"), 6);
}

#[test]
fn rect_pants_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_rect_pants"), 5);
}

#[test]
fn radius_tee_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_radius_tee"), 5);
}

#[test]
fn square_elbow_angled_back_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_sq_elbow_angled_back"), 4);
}

#[test]
fn radius_elbow_angled_front_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_radius_elbow_angled_front"), 4);
}

#[test]
fn radius_elbow_adj_back_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_radius_elbow_adj_back"), 4);
}

#[test]
fn octagonal_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_octagonal_elbow"), 5);
}

#[test]
fn offset_branch_tee_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_offset_tee_rect"), 4);
}

#[test]
fn radius_transition_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_radius_transition"), 5);
}

#[test]
fn reducing_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_reducing_elbow"), 5);
}

#[test]
fn pyramid_hood_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_pyramid_hood"), 4);
}

#[test]
fn canopy_hood_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_canopy_hood"), 3);
}

#[test]
fn weather_skirt_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_weather_skirt"), 3);
}

#[test]
fn rectangular_cowl_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_cowl_rect"), 4);
}

#[test]
fn twin_roof_hood_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_twin_roof_hood"), 3);
}

#[test]
fn straight_access_door_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_straight_access_door"), 4);
}

#[test]
fn cap_with_hole_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_cap_with_hole"), 4);
}

#[test]
fn tap_plate_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_tap_plate"), 3);
}

#[test]
fn damper_sleeve_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_damper_sleeve_rect"), 4);
}

#[test]
fn damper_box_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_damper_box_rect"), 3);
}

#[test]
fn straight_splitter_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_straight_splitter"), 3);
}

#[test]
fn rising_branch_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_trunking_rising_branch"), 3);
}

#[test]
fn perforated_tray_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_tray_holes"), 4);
}

#[test]
fn angled_transition_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_transition_angled"), 4);
}

#[test]
fn twisted_transition_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_transition_twisted"), 4);
}

#[test]
fn taper_with_unequal_straights_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_taper_unequal_ext"), 3);
}

#[test]
fn two_way_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_offset_two_way"), 3);
}

#[test]
fn double_offset_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_double_offset"), 4);
}

#[test]
fn elliptical_reducer_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_elliptical_reducer"), 5);
}

#[test]
fn split_cone_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_split_cone_holes"), 6);
}

#[test]
fn oval_damper_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_oval_damper"), 4);
}

#[test]
fn angled_square_to_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_s2r_angled"), 6);
}

#[test]
fn right_angled_square_to_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_s2r_side_outlet"), 4);
}

#[test]
fn shoed_square_to_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_s2r_shoed"), 4);
    assert_eq!(check("g2_s2r_shoed_keys"), 1);
}

#[test]
fn twisted_offset_square_to_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_s2r_twisted_offset"), 4);
}

#[test]
fn drop_cheek_elbow_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("g2_drop_cheek_elbow"), 6);
}

#[test]
fn round_damper_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("round_dampers"), 3);
}

#[test]
fn screen_frame_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("screen_frames"), 3);
}

#[test]
fn flex_section_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("flex_sections"), 4);
}

#[test]
fn box_on_round_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("box_on_rounds"), 3);
}

#[test]
fn curb_adapter_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("curb_adapters"), 3);
}

#[test]
fn curb_patterns_write_the_same_dxf_as_the_python_writer() {
    assert_eq!(check("curbs"), 7);
}
