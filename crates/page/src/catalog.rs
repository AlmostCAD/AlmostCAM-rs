//! The fitting tiles the takeoff offers, the connector, seam and choice lists of the item
//! editor, and what a cleared field shows and posts - the classic page's own tables
//! (its fitting library, `FDV`, `FDEF`, `CONN_OPTIONS`, `LOCK_OPTIONS` ...), for the
//! tiles this page builds so far (docs/page-parity.md lists the rest).

/// What a field left on Auto resolves from (the spec engine).
pub const SPEC_AUTO: &str = "Auto (spec)";

/// One fitting tile of the library.
#[derive(Debug, Clone, Copy)]
pub struct Tile {
    pub name: &'static str,
    /// The library's group (the tiles are listed by group in this order).
    pub cat: &'static str,
    /// The page's family of the tile (`straight`, `trans4`, `elbow` ...).
    pub family: &'static str,
    /// The engine's item type.
    pub api: &'static str,
    /// The dimension rows: (item key, the tile's own label or none for the general one).
    pub fields: &'static [(&'static str, Option<&'static str>)],
    /// What picking the tile sets on the item.
    pub preset: &'static [(&'static str, &'static str)],
    /// A same-size offset (no Side B size).
    pub same_size: bool,
    /// `flatBack` / `flatSide`: the offset that keeps a side flat is worked out on a pick.
    pub preset_fn: Option<&'static str>,
    /// Side B has a connector picker (false: the round end of a square to round).
    pub conn_b: bool,
    /// The ROUND POSITION rows (an eccentric square to round).
    pub round_pos: bool,
    /// The Seam on row (a square to round).
    pub seam_on: bool,
    /// The preview's chip naming the pieces, when the tile has one.
    pub chip: Option<&'static str>,
    /// A gap2 tile: its `g_` fields and choice rows post into `fit_params` (`item::gap2_fit`).
    pub g2: bool,
    /// The tile's choice rows (the classic `sels`).
    pub sels: &'static [Sel],
    /// Rows a choice hides: (field, choice key, the value it shows on) - the classic `gate`.
    pub gate: &'static [(&'static str, &'static str, &'static str)],
    /// Collars posted from `g_collar_dia` / `g_collar_face`: "single" or "pair".
    pub collars: Option<&'static str>,
    /// The tile has connector rows (false: its flanges are the connection).
    pub conns: bool,
}

/// A tile's choice row: the item key, its label, the options (value, words).
#[derive(Debug, Clone, Copy)]
pub struct Sel {
    pub key: &'static str,
    pub label: &'static str,
    pub options: &'static [(&'static str, &'static str)],
}

pub(crate) const fn tile(name: &'static str, cat: &'static str, family: &'static str, api: &'static str, fields: &'static [(&'static str, Option<&'static str>)], preset: &'static [(&'static str, &'static str)]) -> Tile {
    Tile { name, cat, family, api, fields, preset, same_size: false, preset_fn: None, conn_b: true, round_pos: false, seam_on: false, chip: None, g2: false, sels: &[], gate: &[], collars: None, conns: true }
}

const WDL: &[(&str, Option<&str>)] = &[("w", None), ("d", None), ("len", None)];
const WD: &[(&str, Option<&str>)] = &[("w", None), ("d", None)];
const ELBOW: &[(&str, Option<&str>)] = &[("w", None), ("d", None), ("throat", Some("Throat radius")), ("angle", Some("Turn angle"))];
const S2R: &[(&str, Option<&str>)] = &[("w", Some("Base width")), ("d", Some("Base depth")), ("len", Some("Height")), ("dia", Some("Round dia"))];
const GORE: &[(&str, Option<&str>)] = &[("dia", Some("Duct dia")), ("angle", Some("Sweep")), ("gores", Some("Gores")), ("throat", Some("Throat radius"))];
const S2R_PRESET: &[(&str, &str)] = &[("lock", "1/2\" Lap (sq2r)"), ("len", "12"), ("connOut", "Raw")];
const ELBOW_CHIP: Option<&str> = Some("2 CHEEKS \u{b7} HEEL + THROAT WRAPS");
const S2R_CHIP: Option<&str> = Some("2 U HALVES \u{b7} 1/2\" LAP \u{b7} ROUND COLLAR");

/// The tiles this page builds, in the classic library's order.
pub static TILES: &[Tile] = &[
    tile("Straight duct", "STRAIGHT & STOCK", "straight", "straight_rect", WDL, &[]),
    tile("Sleeve / joint", "STRAIGHT & STOCK", "straight", "straight_rect", WDL, &[("len", "4"), ("connIn", "Raw"), ("connOut", "Raw")]),
    tile("Blank", "STRAIGHT & STOCK", "blank", "blank", &[("w", Some("Width")), ("len", Some("Length"))], &[]),
    tile("Plenum section", "STRAIGHT & STOCK", "straight", "straight_rect", WDL, &[("w", "58"), ("d", "24"), ("len", "48"), ("construction", "Two L pieces")]),
    tile("Transition", "TRANSITIONS & OFFSETS", "trans4", "transition_rect", &[("w", None), ("d", None), ("len", None), ("w2", None), ("d2", None), ("offx", None), ("offy", None)], &[]),
    Tile { preset_fn: Some("flatBack"), ..tile("Ecc transition \u{2014} flat back", "TRANSITIONS & OFFSETS", "trans4", "transition_rect", &[("w", None), ("d", None), ("len", None), ("w2", None), ("d2", None), ("offx", None)], &[]) },
    Tile { preset_fn: Some("flatSide"), ..tile("Ecc transition \u{2014} flat side", "TRANSITIONS & OFFSETS", "trans4", "transition_rect", &[("w", None), ("d", None), ("len", None), ("w2", None), ("d2", None), ("offy", None)], &[]) },
    tile("Transition + offset", "TRANSITIONS & OFFSETS", "trans4", "transition_rect", &[("w", None), ("d", None), ("len", None), ("w2", None), ("d2", None), ("offx", None), ("offy", None)], &[]),
    Tile { same_size: true, ..tile("Offset", "TRANSITIONS & OFFSETS", "trans4", "transition_rect", &[("w", None), ("d", None), ("len", None), ("offx", None), ("offy", None)], &[]) },
    Tile { chip: ELBOW_CHIP, ..tile("Radius elbow", "RECT ELBOWS", "elbow", "radius_elbow", ELBOW, &[("angle", "90")]) },
    Tile { chip: ELBOW_CHIP, ..tile("Radius elbow 45\u{b0}", "RECT ELBOWS", "elbow", "radius_elbow", ELBOW, &[("angle", "45")]) },
    Tile { chip: ELBOW_CHIP, ..tile("Radius elbow 60\u{b0}", "RECT ELBOWS", "elbow", "radius_elbow", ELBOW, &[("angle", "60")]) },
    Tile { conn_b: false, seam_on: true, chip: S2R_CHIP, ..tile("Sq-to-round", "SQ-TO-ROUND", "s2r", "square_to_round", S2R, S2R_PRESET) },
    Tile {
        conn_b: false,
        round_pos: true,
        seam_on: true,
        chip: S2R_CHIP,
        ..tile("Ecc sq-to-round", "SQ-TO-ROUND", "s2r", "ecc_square_to_round", S2R, &[("lock", "1/2\" Lap (sq2r)"), ("len", "12"), ("connOut", "Raw"), ("rxm", "central"), ("rxe", "0"), ("rym", "past_back"), ("rye", "2")])
    },
    Tile {
        conn_b: false,
        round_pos: true,
        seam_on: true,
        chip: S2R_CHIP,
        ..tile("Flat-back sq-to-round", "SQ-TO-ROUND", "s2r", "ecc_square_to_round", S2R, &[("lock", "1/2\" Lap (sq2r)"), ("len", "12"), ("connOut", "Raw"), ("rxm", "central"), ("rxe", "0"), ("rym", "flat_back"), ("rye", "0")])
    },
    tile("Tap", "TAPS & COLLARS", "tap", "tap_rect", &[("w", None), ("d", None), ("len", Some("Tap length"))], &[]),
    tile("Round tap collar", "TAPS & COLLARS", "rwrap", "round_collar", &[("dia", Some("Collar dia")), ("len", Some("Collar height"))], &[("dia", "8"), ("len", "4")]),
    tile("Round duct", "ROUND", "rwrap", "straight_round", &[("dia", Some("Dia")), ("len", Some("Length"))], &[("dia", "12"), ("len", "48"), ("lock", "Butt weld"), ("connIn", "Raw"), ("connOut", "Raw")]),
    tile("Gored elbow 90\u{b0}", "ROUND", "gore", "gore_elbow", GORE, &[("dia", "12"), ("angle", "90"), ("gores", "5"), ("throat", "6"), ("lock", "Grooved")]),
    tile("Gored elbow 45\u{b0}", "ROUND", "gore", "gore_elbow", GORE, &[("dia", "12"), ("angle", "45"), ("gores", "3"), ("throat", "6"), ("lock", "Grooved")]),
    tile("Round reducer", "ROUND", "cone", "cone_reducer", &[("dia", Some("Large dia")), ("dia2", Some("Small dia")), ("len", Some("Length"))], &[("dia", "14"), ("dia2", "10"), ("len", "8"), ("lock", "Grooved"), ("connIn", "Raw"), ("connOut", "Raw")]),
    tile("Round coupling", "ROUND", "rwrap", "round_coupling", &[("dia", Some("Dia")), ("len", Some("Length"))], &[("dia", "12"), ("len", "6"), ("lock", "Lap weld")]),
    tile("Round end cap", "ROUND", "disc", "round_cap", &[("dia", Some("Dia"))], &[("dia", "12")]),
    tile("Round damper", "ROUND", "disc", "round_damper", &[("dia", Some("Blade dia"))], &[("dia", "12")]),
    tile("Flex connector", "STRAIGHT & STOCK", "straight", "flex_section", WD, &[("lock", "Lap weld")]),
    tile("End cap", "CAPS & PANELS", "endcap", "end_cap", WD, &[]),
    tile("Blank-off plate", "CAPS & PANELS", "panel", "blank_off", WD, &[]),
];

pub use crate::catalog_g2::{G2_TILES, g2_def, g2_fdv, g2_kind};

/// Every tile this page builds, in the classic library's order (the gap2 tiles are its
/// last ones).
pub fn all_tiles() -> impl Iterator<Item = &'static Tile> {
    TILES.iter().chain(G2_TILES.iter())
}

/// The tile of a fitting name (an item with no fitting is a straight duct).
pub fn tile_of(name: &str) -> Option<&'static Tile> {
    let name = if name.is_empty() { "Straight duct" } else { name };
    all_tiles().find(|t| t.name == name)
}

impl Tile {
    /// Every key the tile's grid holds: its fields, then its choice rows (the classic `g2Keys`).
    pub fn keys(&self) -> impl Iterator<Item = &'static str> {
        self.fields.iter().map(|f| f.0).chain(self.sels.iter().map(|s| s.key))
    }

    /// The tile's own preset for a key.
    pub fn preset_of(&self, key: &str) -> Option<&'static str> {
        self.preset.iter().find(|p| p.0 == key).map(|p| p.1)
    }
}

/// The library's groups in their order, each with its tiles.
pub fn groups() -> Vec<(&'static str, Vec<&'static Tile>)> {
    let mut out: Vec<(&'static str, Vec<&'static Tile>)> = Vec::new();
    for t in all_tiles() {
        match out.iter_mut().find(|g| g.0 == t.cat) {
            Some(g) => g.1.push(t),
            None => out.push((t.cat, vec![t])),
        }
    }
    out
}

/// A field's general label and unit (the classic `FDEF`).
pub fn field_def(key: &str) -> (&'static str, &'static str) {
    match key {
        "w" => ("Width", "in"),
        "d" => ("Depth", "in"),
        "len" => ("Length", "in"),
        "w2" => ("Side B width", "in"),
        "d2" => ("Side B depth", "in"),
        "offx" => ("Offset X", "in"),
        "offy" => ("Offset Y", "in"),
        "throat" => ("Throat radius", "in"),
        "angle" => ("Turn angle", "\u{b0}"),
        "dia" => ("Diameter", "in"),
        "dia2" => ("Second dia", "in"),
        "gores" => ("Gores", ""),
        _ => g2_def(key).unwrap_or(("", "")),
    }
}

/// What a cleared fitting field shows and posts (the classic `FDV`).
pub fn fdv(key: &str) -> &'static str {
    match key {
        "throat" => "4",
        "angle" => "90",
        "dia" => "12",
        "dia2" => "8",
        "gores" => "5",
        "offx" | "offy" => "0",
        _ => g2_fdv(key).unwrap_or(""),
    }
}

/// The connectors in dropdown order (the classic `CONN_OPTIONS`, less the one that names a
/// product: the port's standards carry no such end).
pub const CONN_OPTIONS: &[&str] = &[
    "Slip & Drive",
    "TDC",
    "TDF",
    "2\" Pocket",
    "Pocket Lock",
    "Bar Slip",
    "Hammer Lock",
    "Clinch Lock",
    "1/2\" Hem",
    "3/4\" Edge",
    "Flange out",
    "Flange in",
    "Raw",
];

/// The seams in dropdown order; the half-inch lap only on the square to round family.
pub const LOCK_OPTIONS: &[&str] = &["Pittsburgh", "Large Pittsburgh", "Button punch snaplock", "Butt weld", "Grooved", "Lap weld", "1/2\" Lap (sq2r)"];

/// The square to round family (the half-inch lap is offered on these).
pub const SQ2R_APIS: &[&str] = &["square_to_round", "ecc_square_to_round", "flatback_square_to_round", "s2r_angled", "s2r_side_outlet", "s2r_shoed", "s2r_twisted_offset"];

/// The types a raw flange means nothing on (round, the square to round, no connector ends).
pub const NO_FLANGE_APIS: &[&str] = &[
    "straight_round", "round_collar", "round_coupling", "round_cap", "gore_elbow", "round_damper", "round_tee", "round_cross", "round_lateral", "round_offset", "cone_reducer",
    "ecc_cone_reducer", "rain_cap", "saddle_tap", "bellmouth", "oval_straight", "oval_elbow", "oval_cap", "oval_tee", "oval_tap", "oval_to_round", "oval_reducer", "rect_to_oval",
    "square_to_round", "ecc_square_to_round", "flatback_square_to_round", "box_on_round", "rect_tap", "shoe_tap", "dovetail_tap", "tap_rect", "branch_plate", "shoe_saddle",
    "s2r_angled", "s2r_side_outlet", "s2r_shoed", "s2r_twisted_offset", "round_cap_hole", "tray_holes", "pants_rect", "y_branch", "side_takeoff", "exhaust_hood",
];

/// Types whose length 0 is a real value (the engine sizes it).
pub const LEN_AUTO_APIS: &[&str] = &[
    "round_tee", "round_lateral", "round_cross", "oval_tee", "oval_tap", "oval_cap", "shoe_tap", "round_multi_tap", "rect_multi_tap", "tangential_saddle", "helix_outlet",
    "oval_cross", "oval_shoe", "oval_branch_on_round", "oval_tap_rect", "saddle_access_panel", "round_y_branch", "round_three_way", "oval_y_branch", "oval_to_round_breeches",
    "conical_tee",
];

/// Elbows: no length field, the engine never reads one.
pub const NO_LENGTH_APIS: &[&str] = &["radius_elbow", "gore_elbow", "oval_elbow", "elbow_sq_throat_heel", "drop_cheek_elbow"];

/// The gauges offered, value and words.
pub const GAUGES: &[(&str, &str)] = &[("Auto", "Auto (spec)"), ("26", "26 ga"), ("24", "24 ga"), ("22", "22 ga"), ("20", "20 ga"), ("18", "18 ga"), ("16", "16 ga")];
pub const MATERIALS: &[&str] = &["Galvanized", "Stainless", "Black Iron", "Aluminum"];
pub const PRESSURES: &[&str] = &[
    "1/2\" wg", "1\" wg", "2\" wg", "3\" wg", "4\" wg", "6\" wg", "10\" wg", "-1/2\" wg", "-1\" wg", "-2\" wg", "-3\" wg", "-4\" wg", "-6\" wg", "-10\" wg",
];
pub const LINERS: &[&str] = &["No Liner", "1/2\" Liner", "1\" Liner", "1-1/2\" Liner", "2\" Liner"];
pub const CONSTRUCTIONS: &[&str] = &["Two L pieces", "One-piece wrap", "4 panels (tab + pocket)", "Pinwheel (4 broke panels)", SPEC_AUTO];
pub const WRAP_CONSTRUCTIONS: &[&str] = &["4 panels (tab + pocket)", "Wrap w/ breaks", "Panels + cheeks", "4 panels (book)"];
pub const CUT_ON: &[(&str, &str)] = &[("table", "Table (nest + cut)"), ("coil_line", "Coil line (shear to length)")];
pub const SEAM_ON: &[(&str, &str)] = &[("depth", "Depth sides (shop default)"), ("width", "Width sides"), ("shortest", "Shortest side"), ("longest", "Longest side")];
pub const ALONG_WIDTH: &[(&str, &str)] = &[("central", "Central"), ("flat_left", "Flat left"), ("flat_right", "Flat right"), ("past_left", "Past left by"), ("past_right", "Past right by")];
pub const ALONG_DEPTH: &[(&str, &str)] = &[("central", "Central"), ("flat_back", "Flat back"), ("flat_front", "Flat front"), ("past_back", "Past back by"), ("past_front", "Past front by")];
pub const UP_DOWN: &[&str] = &["Up", "Down"];

/// The scope tags of the property grid: key, label, placeholder.
pub const SCOPES: &[(&str, &str, &str)] = &[
    ("drawing", "Drawing", "e.g. M-201"),
    ("floor", "Floor", "e.g. 2"),
    ("system", "System", "e.g. SA-1"),
    ("change_order", "Change order", "e.g. CO-3"),
    ("user1", "User 1", ""),
    ("user2", "User 2", ""),
];

/// A connector's standards key.
pub fn map_conn(v: &str) -> &'static str {
    match v {
        SPEC_AUTO => "auto",
        "Slip & Drive" => "s_and_drive",
        "TDC" => "tdc",
        "TDF" | "TDC/TDF" => "tdf",
        "2\" Pocket" => "pocket_2",
        "Pocket Lock" => "pocket_lock",
        "Bar Slip" => "bar_slip",
        "Hammer Lock" => "hammer_lock",
        "Clinch Lock" => "clinch_lock",
        "1/2\" Hem" => "hem_half",
        "3/4\" Edge" => "edge_3_4",
        "Flange out" => "flange_out",
        "Flange in" => "flange_in",
        _ => "raw",
    }
}

/// A seam's standards key.
pub fn map_lock(v: &str) -> &'static str {
    match v {
        SPEC_AUTO => "auto",
        "Large Pittsburgh" => "lg_pittsburgh",
        "Button punch snaplock" => "button_punch",
        "Butt weld" => "butt_weld",
        "Grooved" => "grooved",
        "Lap weld" => "lap_weld",
        // the classic page writes the inch mark as a double prime
        "1/2\" Lap (sq2r)" | "1/2\u{2033} Lap (sq2r)" => "sq2r_half_lap",
        _ => "pittsburgh",
    }
}

/// A material's standards key.
pub fn map_mat(v: &str) -> &'static str {
    match v {
        "Stainless" => "stainless",
        "Black Iron" => "black_iron",
        "Aluminum" => "aluminum",
        _ => "galvanized",
    }
}

pub fn is_raw_flange(v: &str) -> bool {
    v == "Flange out" || v == "Flange in"
}

pub fn is_flange(v: &str) -> bool {
    v == "TDC" || v == "TDF" || v == "TDC/TDF"
}

/// Whether a raw flange is offered on a tile.
pub fn flange_allowed(t: Option<&Tile>) -> bool {
    !t.is_some_and(|t| NO_FLANGE_APIS.contains(&t.api))
}

/// The connector choices for a tile: Auto first, then every connector it can take.
pub fn conn_options(t: Option<&Tile>) -> Vec<&'static str> {
    let mut v = vec![SPEC_AUTO];
    v.extend(CONN_OPTIONS.iter().copied().filter(|c| flange_allowed(t) || !is_raw_flange(c)));
    v
}

/// The seam choices for a tile: Auto first, the half-inch lap only on the square to round.
pub fn lock_options(t: Option<&Tile>) -> Vec<&'static str> {
    let mut v = vec![SPEC_AUTO];
    v.extend(LOCK_OPTIONS.iter().copied().filter(|o| *o != "1/2\" Lap (sq2r)" || t.is_some_and(|t| SQ2R_APIS.contains(&t.api))));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_lists_its_groups_in_order_and_knows_every_tile_by_name() {
        let g = groups();
        assert_eq!(g[0].0, "STRAIGHT & STOCK");
        assert!(g[0].1.iter().any(|t| t.name == "Flex connector"));
        assert_eq!(tile_of("").unwrap().name, "Straight duct");
        for t in TILES {
            assert!(almostcam_engine::pipeline::SUPPORTED_TYPES.contains(&t.api) || t.api == "tap_rect" || t.api == "blank_off", "{}", t.api);
            for (k, own) in t.fields {
                assert!(own.is_some() || !field_def(k).0.is_empty(), "{}: {k}", t.name);
            }
        }
    }

    #[test]
    fn choices_follow_the_tile() {
        let round = tile_of("Round duct");
        assert!(!conn_options(round).contains(&"Flange out"));
        assert!(conn_options(tile_of("Straight duct")).contains(&"Flange out"));
        assert!(lock_options(tile_of("Sq-to-round")).contains(&"1/2\" Lap (sq2r)"));
        assert!(!lock_options(tile_of("Straight duct")).contains(&"1/2\" Lap (sq2r)"));
    }
}
