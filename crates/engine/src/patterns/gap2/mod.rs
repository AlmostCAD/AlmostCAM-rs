//! The second batch of fitting families: each type's builder, the name the job notes
//! give it, the mark an unnamed item's pieces take, the dims measured between connector
//! planes (design insets) and the ends it cuts raw when the item names none.
//!
//! Every construction is book geometry (parallel line, radial line, triangulation, the
//! gore law) on the engine's own measured primitives; every new number is a
//! verify-flagged standards key (`gap2.<family>.*`) and every result warns FIRST
//! ARTICLE.

pub mod branches;
pub mod breeches;
pub mod cheek_core;
pub mod cone_branches;
pub mod gores2;
pub mod loft;
pub mod rect_boxes;
pub mod rect_cheek;
pub mod rect_hoods;
pub mod rect_misc;
pub mod rect_transitions;
pub mod round_specials;
pub mod s2r_angled;

use crate::blank::PatternResult;
use crate::job::{Item, JobError, item_str};
use crate::pipeline::{ItemOutput, expand_qty, gauge_table_key};
use crate::standards::Standards;
use serde_json::Value;

type Build = fn(&Item, &Standards) -> Result<PatternResult, String>;

/// One family type of the batch.
pub struct G2Type {
    pub typ: &'static str,
    pub label: &'static str,
    pub mark: &'static str,
    /// Dims measured between connector planes: (path, end).
    pub inset: &'static [(&'static str, char)],
    /// The ends cut raw when the item names none.
    pub raw_default: &'static [char],
    pub build: Build,
}

/// The ported types, in the order the families register them.
pub const TYPES: &[G2Type] = &[
    G2Type { typ: "round_multi_tap", label: "Multi tap", mark: "RMT", inset: &[], raw_default: &['a', 'b'], build: branches::build_round_multi_tap },
    G2Type { typ: "rect_multi_tap", label: "Rect multi tap", mark: "RMTR", inset: LEN_AB, raw_default: &[], build: branches::build_rect_multi_tap },
    G2Type { typ: "tangential_saddle", label: "Tangential saddle", mark: "TSD", inset: &[], raw_default: &['a', 'b'], build: branches::build_tangential_saddle },
    G2Type { typ: "oval_cross", label: "Flat oval cross", mark: "FOX", inset: &[], raw_default: &['a', 'b'], build: branches::build_oval_cross },
    G2Type { typ: "oval_shoe", label: "Flat oval shoe tap", mark: "FOS", inset: &[], raw_default: &['a', 'b'], build: branches::build_oval_shoe },
    G2Type { typ: "oval_branch_on_round", label: "Oval branch on round", mark: "OBR", inset: &[], raw_default: &['a', 'b'], build: branches::build_oval_branch_on_round },
    G2Type { typ: "oval_tap_rect", label: "Branch on rect duct", mark: "OTR", inset: LEN_AB, raw_default: &[], build: branches::build_oval_tap_rect },
    G2Type { typ: "round_cap_hole", label: "End cap with a hole", mark: "CAPH", inset: &[], raw_default: &['a', 'b'], build: branches::build_round_cap_hole },
    G2Type { typ: "saddle_access_panel", label: "Saddle access panel", mark: "SAP", inset: &[], raw_default: &['a', 'b'], build: branches::build_saddle_access_panel },
    G2Type { typ: "branch_plate", label: "Branch plate", mark: "BPL", inset: &[], raw_default: &['a', 'b'], build: branches::build_branch_plate },
    G2Type { typ: "helix_outlet", label: "Helix outlet", mark: "HXO", inset: &[], raw_default: &['a', 'b'], build: branches::build_helix_outlet },
    G2Type { typ: "round_y_branch", label: "Round Y branch (breeches)", mark: "RYB", inset: &[], raw_default: &['a', 'b'], build: breeches::build_round_y_branch },
    G2Type { typ: "round_three_way", label: "Round three-way", mark: "R3W", inset: &[], raw_default: &['a', 'b'], build: breeches::build_round_three_way },
    G2Type { typ: "oval_y_branch", label: "Oval Y branch (breeches)", mark: "OYB", inset: &[], raw_default: &['a', 'b'], build: breeches::build_oval_y_branch },
    G2Type { typ: "oval_to_round_breeches", label: "Oval to round breeches", mark: "OTRB", inset: &[], raw_default: &['a', 'b'], build: breeches::build_oval_to_round_breeches },
    G2Type { typ: "reducer_tap", label: "Reducer + tap(s)", mark: "RTP", inset: &[], raw_default: &['a', 'b'], build: cone_branches::build_reducer_tap },
    G2Type { typ: "conical_tee", label: "Conical tee / cross / saddle + plate", mark: "CTE", inset: &[], raw_default: &['a', 'b'], build: cone_branches::build_conical_tee },
    G2Type { typ: "reducing_gore_elbow", label: "Reducing gored elbow", mark: "RGE", inset: &[], raw_default: &[], build: gores2::build_reducing_gore_elbow },
    G2Type { typ: "gored_offset", label: "Gored offset", mark: "GOFF", inset: &[], raw_default: &[], build: gores2::build_gored_offset },
    G2Type { typ: "offset_reducing_bend", label: "Offset reducing bend", mark: "ORB", inset: &[], raw_default: &[], build: gores2::build_offset_reducing_bend },
    G2Type { typ: "oval_offset", label: "Oval offset", mark: "FOOFF", inset: &[], raw_default: &[], build: gores2::build_oval_offset },
    G2Type { typ: "reducing_oval_elbow", label: "Reducing oval elbow", mark: "ROE", inset: &[], raw_default: &[], build: gores2::build_reducing_oval_elbow },
    G2Type { typ: "round_to_oval_offset", label: "Round to oval offset", mark: "RTOO", inset: &[], raw_default: &[], build: gores2::build_round_to_oval_offset },
    G2Type { typ: "oval_reducer_offset", label: "Oval reducer offset", mark: "ORO", inset: &[], raw_default: &[], build: gores2::build_oval_reducer_offset },
    G2Type { typ: "plenum_box", label: "Plenum box", mark: "PLENUM", inset: &[], raw_default: &[], build: rect_boxes::build_plenum_box },
    G2Type { typ: "grille_box", label: "Grille box", mark: "GRILLE", inset: &[], raw_default: &[], build: rect_boxes::build_grille_box },
    G2Type { typ: "filter_box", label: "Filter box", mark: "FILTER", inset: &[], raw_default: &[], build: rect_boxes::build_filter_box },
    G2Type { typ: "slotted_plenum", label: "Slotted plenum", mark: "SLOTPL", inset: &[], raw_default: &[], build: rect_boxes::build_slotted_plenum },
    G2Type { typ: "skip_box", label: "Skip box", mark: "SKIP", inset: &[], raw_default: &[], build: rect_boxes::build_skip_box },
    G2Type { typ: "rect_y_branch", label: "Rectangular Y branch", mark: "YB", inset: &[], raw_default: &[], build: rect_cheek::build_rect_y_branch },
    G2Type { typ: "rect_three_way", label: "Three-way branch", mark: "3W", inset: &[], raw_default: &[], build: rect_cheek::build_rect_three_way },
    G2Type { typ: "rect_pants", label: "Junction twin bend", mark: "TWB", inset: &[], raw_default: &[], build: rect_cheek::build_rect_pants },
    G2Type { typ: "reducing_elbow", label: "Reducing elbow", mark: "RDE", inset: SQ_INSET, raw_default: &[], build: rect_cheek::build_reducing_elbow },
    G2Type { typ: "radius_tee", label: "Radius throat tee", mark: "RTEE", inset: LEN_AB, raw_default: &[], build: rect_cheek::build_radius_tee },
    G2Type { typ: "sq_elbow_angled_back", label: "Square-throat elbow, angled back", mark: "SEAB", inset: SQ_INSET, raw_default: &[], build: rect_cheek::build_sq_elbow_angled_back },
    G2Type { typ: "radius_elbow_angled_front", label: "Radius elbow, angled front", mark: "REAF", inset: &[], raw_default: &[], build: rect_cheek::build_radius_elbow_angled_front },
    G2Type { typ: "radius_elbow_adj_back", label: "Radius elbow, adjustable back", mark: "REAB", inset: &[], raw_default: &[], build: rect_cheek::build_radius_elbow_adj_back },
    G2Type { typ: "octagonal_elbow", label: "Octagonal elbow", mark: "OCT", inset: &[], raw_default: &[], build: rect_cheek::build_octagonal_elbow },
    G2Type { typ: "offset_tee_rect", label: "Offset-branch tee", mark: "OTEE", inset: LEN_AB, raw_default: &[], build: rect_cheek::build_offset_tee_rect },
    G2Type { typ: "radius_transition", label: "Radius transition", mark: "RTR", inset: LEN_AB, raw_default: &[], build: rect_cheek::build_radius_transition },
    G2Type { typ: "pyramid_hood", label: "Pyramid hood", mark: "PYRHD", inset: LEN_B, raw_default: &[], build: rect_hoods::build_pyramid_hood },
    G2Type { typ: "canopy_hood", label: "Canopy hood", mark: "CANHD", inset: LEN_B, raw_default: &[], build: rect_hoods::build_canopy_hood },
    G2Type { typ: "weather_skirt", label: "Weather skirt", mark: "WSKRT", inset: &[], raw_default: &['b'], build: rect_hoods::build_weather_skirt },
    G2Type { typ: "cowl_rect", label: "Rectangular cowl", mark: "COWL", inset: &[], raw_default: &[], build: rect_hoods::build_cowl_rect },
    G2Type { typ: "twin_roof_hood", label: "Twin roof hood", mark: "TWNRF", inset: LEN_A, raw_default: &['b'], build: rect_hoods::build_twin_roof_hood },
    G2Type { typ: "straight_access_door", label: "Straight with access door", mark: "ACCDR", inset: LEN_AB, raw_default: &[], build: rect_misc::build_straight_access_door },
    G2Type { typ: "cap_with_hole", label: "End cap with hole", mark: "CAPHL", inset: &[], raw_default: &[], build: rect_misc::build_cap_with_hole },
    G2Type { typ: "tap_plate", label: "Tap plate", mark: "TAPPL", inset: &[], raw_default: &[], build: rect_misc::build_tap_plate },
    G2Type { typ: "damper_sleeve_rect", label: "Damper sleeve", mark: "DMPSL", inset: LEN_AB, raw_default: &[], build: rect_misc::build_damper_sleeve_rect },
    G2Type { typ: "damper_box_rect", label: "Damper box", mark: "DMPBX", inset: LEN_AB, raw_default: &[], build: rect_misc::build_damper_box_rect },
    G2Type { typ: "straight_splitter", label: "Straight with splitter", mark: "SPLIT", inset: LEN_AB, raw_default: &[], build: rect_misc::build_straight_splitter },
    G2Type { typ: "trunking_rising_branch", label: "Trunking with rising branch", mark: "TRKBR", inset: LEN_AB, raw_default: &[], build: rect_misc::build_trunking_rising_branch },
    G2Type { typ: "tray_holes", label: "Perforated tray", mark: "TRAY", inset: &[], raw_default: &[], build: rect_misc::build_tray_holes },
    G2Type { typ: "transition_angled", label: "Angled transition", mark: "ANGTR", inset: LEN_AB, raw_default: &[], build: rect_transitions::build_transition_angled },
    G2Type { typ: "transition_twisted", label: "Twisted transition", mark: "TWSTR", inset: LEN_AB, raw_default: &[], build: rect_transitions::build_transition_twisted },
    G2Type { typ: "taper_unequal_ext", label: "Taper with unequal straights", mark: "TAPEXT", inset: &[], raw_default: &[], build: rect_transitions::build_taper_unequal_ext },
    G2Type { typ: "offset_two_way", label: "Two-way offset", mark: "OFF2W", inset: LEN_AB, raw_default: &[], build: rect_transitions::build_offset_two_way },
    G2Type { typ: "elliptical_reducer", label: "Elliptical reducer", mark: "ELR", inset: LEN_AB, raw_default: &['a', 'b'], build: round_specials::build_elliptical_reducer },
    G2Type { typ: "split_cone_holes", label: "Split cone with holes", mark: "SCH", inset: LEN_AB, raw_default: &['a', 'b'], build: round_specials::build_split_cone_holes },
    G2Type { typ: "oval_damper", label: "Oval damper", mark: "OVD", inset: LEN_AB, raw_default: &['a', 'b'], build: round_specials::build_oval_damper },
    G2Type { typ: "s2r_angled", label: "Angled square to round", mark: "S2RA", inset: LEN_A, raw_default: &['a', 'b'], build: s2r_angled::build_s2r_angled },
    G2Type { typ: "s2r_side_outlet", label: "Right angled square to round", mark: "S2RS", inset: LEN_A, raw_default: &['a', 'b'], build: s2r_angled::build_s2r_side_outlet },
    G2Type { typ: "s2r_shoed", label: "Shoed square to round", mark: "S2RH", inset: LEN_A, raw_default: &['a', 'b'], build: s2r_angled::build_s2r_shoed },
    G2Type { typ: "s2r_twisted_offset", label: "Twisted offset square to round", mark: "S2RT", inset: LEN_A, raw_default: &['a', 'b'], build: s2r_angled::build_s2r_twisted_offset },
    G2Type { typ: "double_offset", label: "Double offset", mark: "DBLOFF", inset: &[("fit_params.run1", 'a'), ("fit_params.run2", 'b')], raw_default: &[], build: rect_transitions::build_double_offset },
];

/// The length measured to the connector plane at end A only.
const LEN_A: &[(&str, char)] = &[("length", 'a')];

/// The length measured to the connector plane at end B only.
const LEN_B: &[(&str, char)] = &[("length", 'b')];

/// The length measured between both connector planes.
const LEN_AB: &[(&str, char)] = &[("length", 'a'), ("length", 'b')];

/// The square elbow's throat legs, each measured to its connector plane.
const SQ_INSET: &[(&str, char)] = &[("fit_params.throat_vertical", 'a'), ("fit_params.throat_horizontal", 'b')];

/// The end a family cuts at side `e` when the item names none, where the family reads
/// it from the standards (the hoods); None for every other type.
pub fn default_end(typ: &str, e: char, std: &Standards) -> Option<String> {
    match typ {
        "pyramid_hood" | "canopy_hood" => Some(rect_hoods::default_end(typ, e, std)),
        "damper_box_rect" => Some(rect_misc::damper_box_end(std)),
        _ => None,
    }
}

/// The family type `typ`, if it is one of the batch.
pub fn lookup(typ: &str) -> Option<&'static G2Type> {
    TYPES.iter().find(|t| t.typ == typ)
}

/// A family of the batch as a job item: the builder's pieces, checked, hole markers
/// kept as notes, quantity expanded.
pub fn gap_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let typ = item_str(item, "type", "");
    let spec = lookup(typ).ok_or_else(|| JobError::new(format!("fitting type '{typ}' is not one of the batch")))?;
    let mut norm = item.clone();
    norm.insert("gauge_table".into(), gauge_table_key(item, std).map_or(Value::Null, Value::String));
    let name = item.get("name").map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
    let mut res = (spec.build)(&norm, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    crate::patterns::round_branch::strip_hole_markers(&mut res, typ);
    if res.kind.is_empty() {
        res.kind = spec.label.to_string();
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(spec.mark).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}

/// The second-batch types that draw their own 3D solid (`mesh_for`), in the Python's
/// sorted order.
pub fn mesh_types() -> Vec<&'static str> {
    let mut v = vec![
        "branch_plate", "helix_outlet", "oval_branch_on_round", "oval_cross", "oval_shoe", "oval_tap_rect", "rect_multi_tap", "round_cap_hole", "round_multi_tap", "saddle_access_panel", "tangential_saddle",
        "round_y_branch", "round_three_way", "oval_y_branch", "oval_to_round_breeches",
        "reducer_tap", "conical_tee",
        "reducing_gore_elbow", "gored_offset", "offset_reducing_bend", "oval_offset", "reducing_oval_elbow", "round_to_oval_offset", "oval_reducer_offset",
        "transition_angled", "transition_twisted", "taper_unequal_ext", "offset_two_way", "double_offset",
        "plenum_box", "grille_box", "filter_box", "slotted_plenum", "skip_box",
        "pyramid_hood", "canopy_hood", "weather_skirt", "cowl_rect", "twin_roof_hood",
        "straight_access_door", "cap_with_hole", "tap_plate", "damper_sleeve_rect", "damper_box_rect", "straight_splitter", "trunking_rising_branch", "tray_holes",
        "rect_y_branch", "rect_three_way", "rect_pants", "reducing_elbow", "radius_tee", "offset_tee_rect", "sq_elbow_angled_back", "octagonal_elbow", "radius_elbow_adj_back", "radius_elbow_angled_front", "radius_transition",
        "elliptical_reducer", "split_cone_holes", "oval_damper",
        "s2r_angled", "s2r_side_outlet", "s2r_shoed", "s2r_twisted_offset",
    ];
    v.sort_unstable();
    v
}

/// A second-batch type's 3D mesh, `None` for a type this batch does not draw; `Some(Err)`
/// is a builder's failure ("Type: words").
pub fn mesh_try(item: &Item, std: &Standards, typ: &str) -> Option<Result<crate::mesh3d::Mesh3D, String>> {
    if !mesh_types().contains(&typ) {
        return None;
    }
    // the page posts the gauge table's display form; the builders read the key
    let mut it = item.clone();
    it.insert("gauge_table".into(), gauge_table_key(item, std).map_or(Value::Null, Value::from));
    let named = |e: String, kind: &str| if e.contains(": ") && e.split(": ").next().is_some_and(|w| w.ends_with("Error")) { e } else { format!("{kind}: {e}") };
    if let Some(r) = branches::mesh(&it, std, typ) {
        return Some(r.map_err(|e| named(e, "BranchesError")));
    }
    if let Some(r) = breeches::mesh(&it, std, typ) {
        return Some(r);
    }
    if let Some(r) = cone_branches::mesh(&it, std, typ) {
        return Some(r);
    }
    if let Some(r) = gores2::mesh(&it, std, typ) {
        return Some(r.map_err(|e| named(e, "Gore2Error")));
    }
    // the shared number reader of the rect modules refuses with its own class
    let rect = |e: String, kind: &str| {
        let shared = ["is required - type it in inches", "is not a size - type it in inches", "must be more than 0", "must not be negative", "the fitting can be cut at"];
        if shared.iter().any(|t| e.ends_with(t)) || e.contains("is not a number - type it in inches (20, 20.5 or 20-1/2)") { named(e, "RectGap2Error") } else { named(e, kind) }
    };
    if let Some(r) = rect_transitions::mesh(&it, std, typ) {
        return Some(r.map_err(|e| rect(e, "TransitionError")));
    }
    if let Some(r) = rect_boxes::mesh(&it, std, typ) {
        return Some(r.map_err(|e| rect(e, "BoxError")));
    }
    if let Some(r) = rect_hoods::mesh(&it, std, typ) {
        return Some(r.map_err(|e| rect(e, "HoodError")));
    }
    if let Some(r) = rect_misc::mesh(&it, std, typ) {
        return Some(r.map_err(|e| rect(e, "MiscError")));
    }
    if let Some(r) = rect_cheek::mesh(&it, std, typ) {
        return Some(r.map_err(|e| named(e, "CheekError")));
    }
    if let Some(r) = round_specials::mesh(&it, std, typ) {
        return Some(r.map_err(|e| named(e, "RoundSpecialError")));
    }
    if let Some(r) = s2r_angled::mesh(&it, std, typ) {
        return Some(r.map_err(|e| named(e, "S2RError")));
    }
    None
}

/// `mesh_try` for a caller that takes a failure as a sized box.
pub fn mesh_for(item: &Item, std: &Standards, typ: &str) -> Option<crate::mesh3d::Mesh3D> {
    mesh_try(item, std, typ).map(|r| {
        r.unwrap_or_else(|e| {
            let w = crate::mesh3d::fnum(item, &["width", "diameter", "dia"], 12.0);
            let d = crate::mesh3d::fnum(item, &["depth", "diameter", "dia"], w);
            crate::mesh3d::proxy_box(typ, w, d, crate::mesh3d::fnum(item, &["length"], 12.0), &format!("builder raised {e}"))
        })
    })
}
