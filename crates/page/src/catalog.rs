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
    /// An EST tile: display only, never cut (the classic `est`).
    pub est: bool,
    /// The boot: its own sizes are forced on a pick and its straight collar is `str`.
    pub boot: bool,
    /// The curb's corner build (`end_flange`), when it is not the mitred one.
    pub corner: Option<&'static str>,
    /// The shoe tap's Shoe style row.
    pub shoe_style: bool,
    /// The custom part: a drawing loaded from a DXF file.
    pub dxf: bool,
}

/// A tile's choice row: the item key, its label, the options (value, words).
#[derive(Debug, Clone, Copy)]
pub struct Sel {
    pub key: &'static str,
    pub label: &'static str,
    pub options: &'static [(&'static str, &'static str)],
}

pub(crate) const fn tile(
    name: &'static str,
    cat: &'static str,
    family: &'static str,
    api: &'static str,
    fields: &'static [(&'static str, Option<&'static str>)],
    preset: &'static [(&'static str, &'static str)],
) -> Tile {
    Tile {
        name,
        cat,
        family,
        api,
        fields,
        preset,
        same_size: false,
        preset_fn: None,
        conn_b: true,
        round_pos: false,
        seam_on: false,
        chip: None,
        g2: false,
        sels: &[],
        gate: &[],
        collars: None,
        conns: true,
        est: false,
        boot: false,
        corner: None,
        shoe_style: false,
        dxf: false,
    }
}

const WDL: &[(&str, Option<&str>)] = &[("w", None), ("d", None), ("len", None)];
const WD: &[(&str, Option<&str>)] = &[("w", None), ("d", None)];
const ELBOW: &[(&str, Option<&str>)] = &[
    ("w", None),
    ("d", None),
    ("throat", Some("Throat radius")),
    ("angle", Some("Turn angle")),
];
const S2R: &[(&str, Option<&str>)] = &[
    ("w", Some("Base width")),
    ("d", Some("Base depth")),
    ("len", Some("Height")),
    ("dia", Some("Round dia")),
];
const GORE: &[(&str, Option<&str>)] = &[
    ("dia", Some("Duct dia")),
    ("angle", Some("Sweep")),
    ("gores", Some("Gores")),
    ("throat", Some("Throat radius")),
];
const S2R_PRESET: &[(&str, &str)] = &[
    ("lock", "1/2\" Lap (sq2r)"),
    ("len", "12"),
    ("connOut", "Raw"),
];
const ELBOW_CHIP: Option<&str> = Some("2 CHEEKS \u{b7} HEEL + THROAT WRAPS");
const S2R_CHIP: Option<&str> = Some("2 U HALVES \u{b7} 1/2\" LAP \u{b7} ROUND COLLAR");

/// The tiles this page builds, in the classic library's order.
pub static TILES: &[Tile] = &[
    tile(
        "Straight duct",
        "STRAIGHT & STOCK",
        "straight",
        "straight_rect",
        WDL,
        &[],
    ),
    tile(
        "Sleeve / joint",
        "STRAIGHT & STOCK",
        "straight",
        "straight_rect",
        WDL,
        &[("len", "4"), ("connIn", "Raw"), ("connOut", "Raw")],
    ),
    tile(
        "Blank",
        "STRAIGHT & STOCK",
        "blank",
        "blank",
        &[("w", Some("Width")), ("len", Some("Length"))],
        &[],
    ),
    tile(
        "Plenum section",
        "STRAIGHT & STOCK",
        "straight",
        "straight_rect",
        WDL,
        &[
            ("w", "58"),
            ("d", "24"),
            ("len", "48"),
            ("construction", "Two L pieces"),
        ],
    ),
    tile(
        "Transition",
        "TRANSITIONS & OFFSETS",
        "trans4",
        "transition_rect",
        &[
            ("w", None),
            ("d", None),
            ("len", None),
            ("w2", None),
            ("d2", None),
            ("offx", None),
            ("offy", None),
        ],
        &[],
    ),
    Tile {
        preset_fn: Some("flatBack"),
        ..tile(
            "Ecc transition \u{2014} flat back",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "transition_rect",
            &[
                ("w", None),
                ("d", None),
                ("len", None),
                ("w2", None),
                ("d2", None),
                ("offx", None),
            ],
            &[],
        )
    },
    Tile {
        preset_fn: Some("flatSide"),
        ..tile(
            "Ecc transition \u{2014} flat side",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "transition_rect",
            &[
                ("w", None),
                ("d", None),
                ("len", None),
                ("w2", None),
                ("d2", None),
                ("offy", None),
            ],
            &[],
        )
    },
    tile(
        "Transition + offset",
        "TRANSITIONS & OFFSETS",
        "trans4",
        "transition_rect",
        &[
            ("w", None),
            ("d", None),
            ("len", None),
            ("w2", None),
            ("d2", None),
            ("offx", None),
            ("offy", None),
        ],
        &[],
    ),
    Tile {
        same_size: true,
        ..tile(
            "Offset",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "transition_rect",
            &[
                ("w", None),
                ("d", None),
                ("len", None),
                ("offx", None),
                ("offy", None),
            ],
            &[],
        )
    },
    Tile {
        boot: true,
        ..tile(
            "Boot / U-body",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "boot_rect",
            &[
                ("d", Some("W1 (base wide)")),
                ("w", Some("D1 (base back)")),
                ("d2", Some("W2 (collar wide)")),
                ("w2", Some("D2 (collar back)")),
                ("len", Some("L (height)")),
                ("str", Some("STR (straight)")),
            ],
            &[
                ("lock", "Large Pittsburgh"),
                ("connIn", "Flange out"),
                ("connOut", "Slip & Drive"),
                ("flangeA", "1"),
            ],
        )
    },
    Tile {
        same_size: true,
        ..tile(
            "Offset \u{b7} pinwheel TDC",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "offset_pinwheel",
            &[
                ("w", None),
                ("d", None),
                ("len", None),
                ("offx", Some("Offset X (along W)")),
                ("offy", Some("Offset Y (along D)")),
            ],
            &[
                ("offx", "0"),
                ("offy", "8"),
                ("connIn", "TDC"),
                ("connOut", "TDC"),
            ],
        )
    },
    Tile {
        same_size: true,
        ..tile(
            "Ogee offset",
            "TRANSITIONS & OFFSETS",
            "trans4",
            "ogee_offset",
            &[("w", None), ("d", None), ("len", None), ("offy", None)],
            &[("offy", "8")],
        )
    },
    Tile {
        chip: ELBOW_CHIP,
        ..tile(
            "Radius elbow",
            "RECT ELBOWS",
            "elbow",
            "radius_elbow",
            ELBOW,
            &[("angle", "90")],
        )
    },
    Tile {
        chip: ELBOW_CHIP,
        ..tile(
            "Radius elbow 45\u{b0}",
            "RECT ELBOWS",
            "elbow",
            "radius_elbow",
            ELBOW,
            &[("angle", "45")],
        )
    },
    Tile {
        chip: ELBOW_CHIP,
        ..tile(
            "Radius elbow 60\u{b0}",
            "RECT ELBOWS",
            "elbow",
            "radius_elbow",
            ELBOW,
            &[("angle", "60")],
        )
    },
    Tile {
        chip: Some("2 CHEEKS \u{b7} HEEL WRAP \u{b7} SQUARE THROAT"),
        ..tile(
            "Square throat elbow",
            "RECT ELBOWS",
            "elbow",
            "radius_elbow",
            &[
                ("w", None),
                ("d", None),
                ("heelR", Some("Heel radius")),
                ("armA", Some("Arm A (face to face)")),
                ("armB", Some("Arm B (face to face)")),
            ],
            &[("throat", "0"), ("angle", "90")],
        )
    },
    Tile {
        chip: Some("2 L-CHEEKS \u{b7} HEEL + THROAT WRAPS"),
        ..tile(
            "Sq throat & heel elbow",
            "RECT ELBOWS",
            "elbow",
            "elbow_sq_throat_heel",
            &[
                ("w", Some("W1 (opening A)")),
                ("d", None),
                ("w2", Some("W2 (opening B)")),
                ("bc", Some("Throat leg A")),
                ("cd", Some("Throat leg B")),
                ("ang", Some("Angle")),
            ],
            &[
                ("throat", "0"),
                ("angle", "90"),
                ("bc", "6"),
                ("cd", "6"),
                ("ang", "90"),
            ],
        )
    },
    Tile {
        chip: Some("2 CHEEKS \u{b7} HEEL WRAP \u{b7} VANES"),
        ..tile(
            "Hard 90\u{b0} vaned",
            "RECT ELBOWS",
            "elbow",
            "radius_elbow",
            &[("w", None), ("d", None), ("vaneCount", Some("Vane count"))],
            &[("throat", "0"), ("angle", "90"), ("vaneCount", "3")],
        )
    },
    Tile {
        chip: Some("2 MIRROR CHEEKS \u{b7} HEEL + THROAT WRAPS"),
        ..tile(
            "Drop cheek elbow",
            "RECT ELBOWS",
            "elbow",
            "drop_cheek_elbow",
            &[
                ("w", Some("Width at A")),
                ("d", None),
                ("w2", Some("Width at B")),
                ("throat", Some("Throat radius")),
                ("angle", Some("Turn angle")),
            ],
            &[("w2", "14"), ("angle", "90")],
        )
    },
    Tile {
        conn_b: false,
        seam_on: true,
        chip: S2R_CHIP,
        ..tile(
            "Sq-to-round",
            "SQ-TO-ROUND",
            "s2r",
            "square_to_round",
            S2R,
            S2R_PRESET,
        )
    },
    Tile {
        conn_b: false,
        round_pos: true,
        seam_on: true,
        chip: S2R_CHIP,
        ..tile(
            "Ecc sq-to-round",
            "SQ-TO-ROUND",
            "s2r",
            "ecc_square_to_round",
            S2R,
            &[
                ("lock", "1/2\" Lap (sq2r)"),
                ("len", "12"),
                ("connOut", "Raw"),
                ("rxm", "central"),
                ("rxe", "0"),
                ("rym", "past_back"),
                ("rye", "2"),
            ],
        )
    },
    Tile {
        conn_b: false,
        round_pos: true,
        seam_on: true,
        chip: S2R_CHIP,
        ..tile(
            "Flat-back sq-to-round",
            "SQ-TO-ROUND",
            "s2r",
            "ecc_square_to_round",
            S2R,
            &[
                ("lock", "1/2\" Lap (sq2r)"),
                ("len", "12"),
                ("connOut", "Raw"),
                ("rxm", "central"),
                ("rxe", "0"),
                ("rym", "flat_back"),
                ("rye", "0"),
            ],
        )
    },
    tile(
        "Tap",
        "TAPS & COLLARS",
        "tap",
        "tap_rect",
        &[("w", None), ("d", None), ("len", Some("Tap length"))],
        &[],
    ),
    tile(
        "Rect tap collar",
        "TAPS & COLLARS",
        "tap",
        "rect_tap",
        &[
            ("w", Some("Tap width")),
            ("d", Some("Tap depth")),
            ("len", Some("Insertion depth")),
        ],
        &[("w", "10"), ("d", "6"), ("len", "2")],
    ),
    tile(
        "Box on round",
        "TAPS & COLLARS",
        "plate",
        "box_on_round",
        &[
            ("w", Some("Wall width")),
            ("d", Some("Wall depth")),
            ("dia", Some("Tap dia")),
        ],
        &[("dia", "8")],
    ),
    Tile {
        shoe_style: true,
        ..tile(
            "Shoe tap 45\u{b0}",
            "TAPS & COLLARS",
            "tap",
            "shoe_tap",
            &[
                ("dia", Some("Branch dia")),
                ("dia2", Some("Main dia (0 = flat wall)")),
                ("angle", Some("Shoe angle (tilted)")),
                ("len", Some("Straight extra")),
            ],
            &[
                ("dia", "8"),
                ("dia2", "14"),
                ("angle", "45"),
                ("len", "4"),
                ("lock", "Grooved"),
                ("connIn", "Raw"),
                ("connOut", "Raw"),
            ],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Dovetail tap",
            "TAPS & COLLARS",
            "tap",
            "dovetail_tap",
            &[("w", None), ("d", None), ("len", Some("Tap length"))],
            &[],
        )
    },
    tile(
        "Round tap collar",
        "TAPS & COLLARS",
        "rwrap",
        "round_collar",
        &[("dia", Some("Collar dia")), ("len", Some("Collar height"))],
        &[("dia", "8"), ("len", "4")],
    ),
    tile(
        "Saddle tap",
        "TAPS & COLLARS",
        "fish",
        "saddle_tap",
        &[
            ("dia", Some("Branch dia")),
            ("dia2", Some("Main dia")),
            ("len", Some("Stub length")),
        ],
        &[("dia", "8"), ("dia2", "14"), ("len", "6")],
    ),
    Tile {
        est: true,
        ..tile(
            "Bellmouth",
            "TAPS & COLLARS",
            "cone",
            "bellmouth",
            &[
                ("dia", Some("Throat dia")),
                ("dia2", Some("Bell dia")),
                ("len", Some("Height")),
            ],
            &[("dia", "8"), ("dia2", "12"), ("len", "3")],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Pants / breeches",
            "BRANCHES",
            "pants",
            "pants_rect",
            &[
                ("w", Some("Inlet width")),
                ("d", None),
                ("w2", Some("Leg width")),
                ("len", Some("Height")),
            ],
            &[("w2", "10")],
        )
    },
    tile(
        "Square tee",
        "BRANCHES",
        "pants",
        "tee_rect",
        &[
            ("w", Some("Run width")),
            ("d", None),
            ("w2", Some("Branch width")),
            ("bd", Some("Branch height")),
            ("len", Some("Trunk length")),
            ("bl", Some("Branch length")),
        ],
        &[("w2", "10"), ("bl", "12")],
    ),
    Tile {
        est: true,
        ..tile(
            "Y-branch 45\u{b0}",
            "BRANCHES",
            "pants",
            "y_branch",
            &[
                ("w", Some("Inlet width")),
                ("d", None),
                ("w2", Some("Leg width")),
                ("len", Some("Height")),
            ],
            &[],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Side takeoff",
            "BRANCHES",
            "pants",
            "side_takeoff",
            &[
                ("w", Some("Run width")),
                ("d", None),
                ("w2", Some("Takeoff width")),
                ("len", Some("Height")),
            ],
            &[],
        )
    },
    tile(
        "Round duct",
        "ROUND",
        "rwrap",
        "straight_round",
        &[("dia", Some("Dia")), ("len", Some("Length"))],
        &[
            ("dia", "12"),
            ("len", "48"),
            ("lock", "Butt weld"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Gored elbow 90\u{b0}",
        "ROUND",
        "gore",
        "gore_elbow",
        GORE,
        &[
            ("dia", "12"),
            ("angle", "90"),
            ("gores", "5"),
            ("throat", "6"),
            ("lock", "Grooved"),
        ],
    ),
    tile(
        "Gored elbow 45\u{b0}",
        "ROUND",
        "gore",
        "gore_elbow",
        GORE,
        &[
            ("dia", "12"),
            ("angle", "45"),
            ("gores", "3"),
            ("throat", "6"),
            ("lock", "Grooved"),
        ],
    ),
    tile(
        "Round reducer",
        "ROUND",
        "cone",
        "cone_reducer",
        &[
            ("dia", Some("Large dia")),
            ("dia2", Some("Small dia")),
            ("len", Some("Length")),
        ],
        &[
            ("dia", "14"),
            ("dia2", "10"),
            ("len", "8"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Round coupling",
        "ROUND",
        "rwrap",
        "round_coupling",
        &[("dia", Some("Dia")), ("len", Some("Length"))],
        &[("dia", "12"), ("len", "6"), ("lock", "Lap weld")],
    ),
    tile(
        "Round end cap",
        "ROUND",
        "disc",
        "round_cap",
        &[("dia", Some("Dia"))],
        &[("dia", "12")],
    ),
    tile(
        "Round damper",
        "ROUND",
        "disc",
        "round_damper",
        &[("dia", Some("Blade dia"))],
        &[("dia", "12")],
    ),
    tile(
        "Flex connector",
        "STRAIGHT & STOCK",
        "straight",
        "flex_section",
        WD,
        &[("lock", "Lap weld")],
    ),
    Tile {
        est: true,
        ..tile(
            "Round offset",
            "ROUND",
            "gore",
            "round_offset",
            &[
                ("dia", Some("Dia")),
                ("angle", Some("Offset angle")),
                ("gores", Some("Gores")),
            ],
            &[("dia", "12"), ("angle", "30"), ("gores", "4")],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Rain cap",
            "ROUND",
            "cone",
            "rain_cap",
            &[
                ("dia", Some("Stack dia")),
                ("dia2", Some("Cap overhang dia")),
                ("len", Some("Height")),
            ],
            &[("dia", "4"), ("dia2", "18"), ("len", "5")],
        )
    },
    tile("End cap", "CAPS & PANELS", "endcap", "end_cap", WD, &[]),
    tile(
        "Flat panel",
        "CAPS & PANELS",
        "flatpanel",
        "panel",
        &[
            ("w", Some("Panel width")),
            ("len", Some("Panel length")),
            ("breaks", Some("Breaks @ (in, comma)")),
        ],
        &[],
    ),
    tile(
        "Blank-off plate",
        "CAPS & PANELS",
        "panel",
        "blank_off",
        WD,
        &[],
    ),
    Tile {
        conns: false,
        ..tile(
            "Screen frame",
            "CAPS & PANELS",
            "frame",
            "screen_frame",
            &[
                ("w", Some("Opening width")),
                ("d", Some("Opening height")),
                ("band", Some("Band width (flat)")),
            ],
            &[("band", "2")],
        )
    },
    Tile {
        conns: false,
        ..tile(
            "Curb",
            "CURBS & ADAPTERS",
            "curb",
            "curb",
            &[
                ("w", Some("W (fold line)")),
                ("d", Some("D (fold line)")),
                ("wall", Some("Wall height")),
                ("base", Some("Base flange OUT")),
                ("top", Some("Top flange IN")),
                ("ret", Some("Return UP")),
            ],
            &[
                ("w", "46"),
                ("d", "46"),
                ("wall", "12"),
                ("base", "3"),
                ("top", "2"),
                ("ret", "1"),
                ("lock", "Butt weld"),
                ("connIn", "Raw"),
                ("connOut", "Raw"),
                ("mat", "Black Iron"),
                ("gauge", "14"),
            ],
        )
    },
    Tile {
        conns: false,
        ..tile(
            "Curb \u{2014} no return",
            "CURBS & ADAPTERS",
            "curb",
            "curb",
            &[
                ("w", Some("W (fold line)")),
                ("d", Some("D (fold line)")),
                ("wall", Some("Wall height")),
                ("base", Some("Base flange OUT")),
                ("top", Some("Top flange IN")),
            ],
            &[
                ("w", "46"),
                ("d", "46"),
                ("wall", "12"),
                ("base", "3"),
                ("top", "2"),
                ("ret", "0"),
                ("lock", "Butt weld"),
                ("connIn", "Raw"),
                ("connOut", "Raw"),
                ("mat", "Black Iron"),
                ("gauge", "14"),
            ],
        )
    },
    Tile {
        corner: Some("end_flange"),
        conns: false,
        ..tile(
            "Curb \u{2014} end flange corner",
            "CURBS & ADAPTERS",
            "curb",
            "curb",
            &[
                ("w", Some("W (outside)")),
                ("d", Some("D (outside)")),
                ("wall", Some("Wall height")),
                ("hem", Some("Hem (bottom)")),
                ("top", Some("Top flange IN")),
                ("endFl", Some("End flange")),
            ],
            &[
                ("w", "38"),
                ("d", "25"),
                ("wall", "9"),
                ("hem", "0.5"),
                ("top", "1"),
                ("endFl", "1.125"),
                ("base", "0"),
                ("ret", "0"),
                ("lock", "Butt weld"),
                ("connIn", "Raw"),
                ("connOut", "Raw"),
                ("mat", "Galvanized"),
                ("gauge", "22"),
            ],
        )
    },
    Tile {
        conns: false,
        ..tile(
            "Curb adapter",
            "CURBS & ADAPTERS",
            "curbadp",
            "curb_adapter",
            &[
                ("w", Some("W1 (outer, skirt)")),
                ("d", Some("D1 (outer)")),
                ("w2", Some("W2 (inner, collar)")),
                ("d2", Some("D2 (inner)")),
                ("legOut", Some("Skirt leg DOWN")),
                ("legIn", Some("Collar leg UP")),
                ("rise", Some("Shelf rise to collar")),
            ],
            &[
                ("w", "46.5"),
                ("d", "46.5"),
                ("w2", "23.5"),
                ("d2", "23.5"),
                ("legOut", "2"),
                ("legIn", "2"),
                ("rise", "0"),
                ("lock", "Butt weld"),
                ("connIn", "Raw"),
                ("connOut", "Raw"),
                ("mat", "Black Iron"),
                ("gauge", "14"),
            ],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Access panel",
            "CAPS & PANELS",
            "endcap",
            "access_panel",
            &[("w", None), ("d", None)],
            &[],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Access door",
            "CAPS & PANELS",
            "panel",
            "access_door",
            &[("w", None), ("d", None)],
            &[],
        )
    },
    tile(
        "Round tee",
        "ROUND",
        "rtee",
        "round_tee",
        &[
            ("dia", Some("Branch dia")),
            ("dia2", Some("Main dia")),
            ("len", Some("Main length (0 = auto)")),
            ("bl", Some("Branch length (0 = auto)")),
        ],
        &[
            ("dia", "8"),
            ("dia2", "14"),
            ("len", "0"),
            ("bl", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Round cross",
        "ROUND",
        "rtee",
        "round_cross",
        &[
            ("dia", Some("Branch dia")),
            ("dia2", Some("Main dia")),
            ("len", Some("Main length (0 = auto)")),
            ("bl", Some("Branch length (0 = auto)")),
        ],
        &[
            ("dia", "8"),
            ("dia2", "14"),
            ("len", "0"),
            ("bl", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Round lateral 45\u{b0}",
        "ROUND",
        "fish",
        "round_lateral",
        &[
            ("dia", Some("Branch dia")),
            ("dia2", Some("Main dia")),
            ("len", Some("Main length (0 = auto)")),
            ("angle", Some("Branch angle")),
            ("bl", Some("Branch length (0 = auto)")),
        ],
        &[
            ("dia", "8"),
            ("dia2", "14"),
            ("len", "0"),
            ("angle", "45"),
            ("bl", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Ecc round reducer",
        "ROUND",
        "cone",
        "ecc_cone_reducer",
        &[
            ("dia", Some("Large dia")),
            ("dia2", Some("Small dia")),
            ("len", Some("Length")),
        ],
        &[
            ("dia", "14"),
            ("dia2", "10"),
            ("len", "8"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Flat oval duct",
        "FLAT OVAL",
        "oval",
        "oval_straight",
        &[
            ("w", Some("Width")),
            ("d", Some("Depth")),
            ("len", Some("Length")),
        ],
        &[
            ("w", "24"),
            ("d", "12"),
            ("len", "48"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Flat oval elbow",
        "FLAT OVAL",
        "oval",
        "oval_elbow",
        &[
            ("w", Some("Width (turn)")),
            ("d", Some("Depth")),
            ("angle", Some("Turn angle")),
            ("gores", Some("Gores")),
            ("throat", Some("Throat radius (0 = 1.5 W CL)")),
        ],
        &[
            ("w", "24"),
            ("d", "12"),
            ("angle", "90"),
            ("gores", "5"),
            ("throat", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Flat oval cap",
        "FLAT OVAL",
        "oval",
        "oval_cap",
        &[
            ("w", Some("Width")),
            ("d", Some("Depth")),
            ("len", Some("Collar (0 = plate only)")),
        ],
        &[
            ("w", "24"),
            ("d", "12"),
            ("len", "2"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Flat oval tee",
        "FLAT OVAL",
        "oval",
        "oval_tee",
        &[
            ("w", Some("Main width")),
            ("d", Some("Main depth")),
            ("dia", Some("Branch dia")),
            ("len", Some("Main length (0 = auto)")),
            ("bl", Some("Branch length (0 = auto)")),
        ],
        &[
            ("w", "30"),
            ("d", "12"),
            ("dia", "10"),
            ("len", "0"),
            ("bl", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Tap on flat oval",
        "FLAT OVAL",
        "oval",
        "oval_tap",
        &[
            ("w", Some("Main width")),
            ("d", Some("Main depth")),
            ("dia", Some("Branch dia")),
            ("bl", Some("Branch length (0 = auto)")),
        ],
        &[
            ("w", "30"),
            ("d", "12"),
            ("dia", "10"),
            ("bl", "0"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Oval to round",
        "FLAT OVAL",
        "oval",
        "oval_to_round",
        &[
            ("w", Some("Oval width")),
            ("d", Some("Oval depth")),
            ("dia", Some("Round dia")),
            ("len", Some("Length")),
        ],
        &[
            ("w", "24"),
            ("d", "12"),
            ("dia", "14"),
            ("len", "12"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    tile(
        "Oval reducer",
        "FLAT OVAL",
        "oval",
        "oval_reducer",
        &[
            ("w", Some("Width A")),
            ("d", Some("Depth A")),
            ("w2", Some("Width B")),
            ("d2", Some("Depth B")),
            ("len", Some("Length")),
        ],
        &[
            ("w", "30"),
            ("d", "12"),
            ("w2", "24"),
            ("d2", "10"),
            ("len", "10"),
            ("lock", "Grooved"),
            ("connIn", "Raw"),
            ("connOut", "Raw"),
        ],
    ),
    Tile {
        conn_b: false,
        ..tile(
            "Rect to oval",
            "FLAT OVAL",
            "oval",
            "rect_to_oval",
            &[
                ("w", Some("Rect width")),
                ("d", Some("Rect depth")),
                ("w2", Some("Oval width")),
                ("d2", Some("Oval depth")),
                ("len", Some("Length")),
            ],
            &[
                ("w", "24"),
                ("d", "12"),
                ("w2", "28"),
                ("d2", "10"),
                ("len", "12"),
                ("lock", "Grooved"),
                ("connIn", "Slip & Drive"),
                ("connOut", "Raw"),
            ],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Branch plate tap",
            "TAPS & COLLARS",
            "plate",
            "branch_plate",
            &[
                ("w", Some("Plate width")),
                ("d", Some("Plate depth")),
                ("dia", Some("Collar dia")),
            ],
            &[("dia", "8")],
        )
    },
    Tile {
        est: true,
        ..tile(
            "Shoe saddle",
            "TAPS & COLLARS",
            "fish",
            "shoe_saddle",
            &[
                ("dia", Some("Tap dia")),
                ("dia2", Some("Main dia")),
                ("len", Some("Shoe length")),
            ],
            &[("dia", "10"), ("dia2", "16"), ("len", "8")],
        )
    },
    tile(
        "Rect cross",
        "BRANCHES",
        "pants",
        "cross_rect",
        &[
            ("w", Some("Run width")),
            ("d", None),
            ("w2", Some("Branch width")),
            ("bd", Some("Branch height")),
            ("len", Some("Trunk length")),
            ("bl", Some("Branch length")),
        ],
        &[("w2", "10"), ("bl", "12")],
    ),
    Tile {
        est: true,
        ..tile(
            "Exhaust hood",
            "CAPS & PANELS",
            "trans4",
            "exhaust_hood",
            &[
                ("w", None),
                ("d", None),
                ("len", Some("Height")),
                ("w2", Some("Hood width")),
                ("d2", Some("Hood depth")),
            ],
            &[("w2", "36"), ("d2", "24"), ("len", "14")],
        )
    },
];

pub use crate::catalog_g2::{G2_TILES, g2_def, g2_fdv, g2_kind};

/// The classic library's last tile, after the gap2 ones: the part drawn in a DXF file.
pub static CUSTOM_TILES: &[Tile] = &[Tile {
    conns: false,
    dxf: true,
    preset_fn: Some("dxfSample"),
    ..tile(
        "Custom part (DXF)",
        "CUSTOM",
        "dxfpart",
        "dxf_part",
        &[],
        &[
            ("w", "24.5"),
            ("d", "12"),
            ("dxfUnits", "auto"),
            ("mirror", "As drawn"),
            ("partName", "SAMPLE"),
        ],
    )
}];

/// The sample plate a custom part shows until a file is loaded (the classic's preset
/// `dxf`): 24-1/2 x 12 with two holes. Kept as JSON text, like the job file's own.
pub const DXF_SAMPLE: &str = r#"{"outline":[["L",0,0,24.5,0],["L",24.5,0,24.5,12],["L",24.5,12,0,12],["L",0,12,0,0]],"holes":[[["C",6,6,1.5]],[["C",18.5,6,1.5]]],"size":[24.5,12],"area":279.862833,"uf":1,"autoF":1,"file":""}"#;

/// Every tile this page builds, in the classic library's order (the gap2 tiles, then the
/// custom part).
pub fn all_tiles() -> impl Iterator<Item = &'static Tile> {
    TILES
        .iter()
        .chain(G2_TILES.iter())
        .chain(CUSTOM_TILES.iter())
}

/// The tile of a fitting name (an item with no fitting is a straight duct).
pub fn tile_of(name: &str) -> Option<&'static Tile> {
    let name = if name.is_empty() {
        "Straight duct"
    } else {
        name
    };
    all_tiles().find(|t| t.name == name)
}

impl Tile {
    /// The elbows and the ogee offset say their sides as cheeks and throat and heel.
    pub fn elbowish(&self) -> bool {
        self.family == "elbow" || self.api == "ogee_offset"
    }

    /// Every key the tile's grid holds: its fields, then its choice rows (the classic `g2Keys`).
    pub fn keys(&self) -> impl Iterator<Item = &'static str> {
        self.fields
            .iter()
            .map(|f| f.0)
            .chain(self.sels.iter().map(|s| s.key))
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
        "heelR" => ("Heel radius", "in"),
        "legS" => ("Throat leg S", "in"),
        "armA" => ("Arm A (face to face)", "in"),
        "armB" => ("Arm B (face to face)", "in"),
        "bc" => ("Throat vertical BC", "in"),
        "cd" => ("Throat horizontal CD", "in"),
        "de" => ("Upper opening DE", "in"),
        "breaks" => ("Break marks @", "in"),
        "band" => ("Band width", "in"),
        "wall" => ("Wall height", "in"),
        "base" => ("Base flange out", "in"),
        "top" => ("Top flange in", "in"),
        "ret" => ("Return up", "in"),
        "hem" => ("Hem (bottom)", "in"),
        "endFl" => ("End flange", "in"),
        "legOut" => ("Skirt leg down", "in"),
        "legIn" => ("Collar leg up", "in"),
        "rise" => ("Shelf rise to collar", "in"),
        "bl" => ("Branch length", "in"),
        "bd" => ("Branch height", "in"),
        "vaneCount" => ("Vane count", ""),
        "ang" => ("Angle", "\u{b0}"),
        "str" => ("Straight collar", "in"),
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
        "legS" | "rise" => "0",
        "bl" => "12",
        "vaneCount" => "3",
        "ang" => "90",
        "str" => "6",
        "wall" => "12",
        "base" => "3",
        "top" => "2",
        "ret" => "1",
        "hem" => "0.5",
        "endFl" => "1.125",
        "legOut" | "legIn" => "2",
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
pub const LOCK_OPTIONS: &[&str] = &[
    "Pittsburgh",
    "Large Pittsburgh",
    "Button punch snaplock",
    "Butt weld",
    "Grooved",
    "Lap weld",
    "1/2\" Lap (sq2r)",
];

/// The square to round family (the half-inch lap is offered on these).
pub const SQ2R_APIS: &[&str] = &[
    "square_to_round",
    "ecc_square_to_round",
    "flatback_square_to_round",
    "s2r_angled",
    "s2r_side_outlet",
    "s2r_shoed",
    "s2r_twisted_offset",
];

/// The types a raw flange means nothing on (round, the square to round, no connector ends).
pub const NO_FLANGE_APIS: &[&str] = &[
    "straight_round",
    "round_collar",
    "round_coupling",
    "round_cap",
    "gore_elbow",
    "round_damper",
    "round_tee",
    "round_cross",
    "round_lateral",
    "round_offset",
    "cone_reducer",
    "ecc_cone_reducer",
    "rain_cap",
    "saddle_tap",
    "bellmouth",
    "oval_straight",
    "oval_elbow",
    "oval_cap",
    "oval_tee",
    "oval_tap",
    "oval_to_round",
    "oval_reducer",
    "rect_to_oval",
    "square_to_round",
    "ecc_square_to_round",
    "flatback_square_to_round",
    "box_on_round",
    "rect_tap",
    "shoe_tap",
    "dovetail_tap",
    "tap_rect",
    "branch_plate",
    "shoe_saddle",
    "s2r_angled",
    "s2r_side_outlet",
    "s2r_shoed",
    "s2r_twisted_offset",
    "round_cap_hole",
    "tray_holes",
    "pants_rect",
    "y_branch",
    "side_takeoff",
    "exhaust_hood",
];

/// Round branches whose Branch length reads "0 = auto".
pub const BRANCH_AUTO_APIS: &[&str] = &[
    "round_tee",
    "round_lateral",
    "round_cross",
    "oval_tee",
    "oval_tap",
];

/// Types whose length 0 is a real value (the engine sizes it).
pub const LEN_AUTO_APIS: &[&str] = &[
    "round_tee",
    "round_lateral",
    "round_cross",
    "oval_tee",
    "oval_tap",
    "oval_cap",
    "shoe_tap",
    "round_multi_tap",
    "rect_multi_tap",
    "tangential_saddle",
    "helix_outlet",
    "oval_cross",
    "oval_shoe",
    "oval_branch_on_round",
    "oval_tap_rect",
    "saddle_access_panel",
    "round_y_branch",
    "round_three_way",
    "oval_y_branch",
    "oval_to_round_breeches",
    "conical_tee",
];

/// Elbows: no length field, the engine never reads one.
pub const NO_LENGTH_APIS: &[&str] = &[
    "radius_elbow",
    "gore_elbow",
    "oval_elbow",
    "elbow_sq_throat_heel",
    "drop_cheek_elbow",
];

/// The gauges offered, value and words.
pub const GAUGES: &[(&str, &str)] = &[
    ("Auto", "Auto (spec)"),
    ("26", "26 ga"),
    ("24", "24 ga"),
    ("22", "22 ga"),
    ("20", "20 ga"),
    ("18", "18 ga"),
    ("16", "16 ga"),
];
pub const MATERIALS: &[&str] = &["Galvanized", "Stainless", "Black Iron", "Aluminum"];
pub const PRESSURES: &[&str] = &[
    "1/2\" wg",
    "1\" wg",
    "2\" wg",
    "3\" wg",
    "4\" wg",
    "6\" wg",
    "10\" wg",
    "-1/2\" wg",
    "-1\" wg",
    "-2\" wg",
    "-3\" wg",
    "-4\" wg",
    "-6\" wg",
    "-10\" wg",
];
pub const LINERS: &[&str] = &[
    "No Liner",
    "1/2\" Liner",
    "1\" Liner",
    "1-1/2\" Liner",
    "2\" Liner",
];
pub const CONSTRUCTIONS: &[&str] = &[
    "Two L pieces",
    "One-piece wrap",
    "4 panels (tab + pocket)",
    "Pinwheel (4 broke panels)",
    SPEC_AUTO,
];
pub const WRAP_CONSTRUCTIONS: &[&str] = &[
    "4 panels (tab + pocket)",
    "Wrap w/ breaks",
    "Panels + cheeks",
    "4 panels (book)",
];
pub const CUT_ON: &[(&str, &str)] = &[
    ("table", "Table (nest + cut)"),
    ("coil_line", "Coil line (shear to length)"),
];
pub const SEAM_ON: &[(&str, &str)] = &[
    ("depth", "Depth sides (shop default)"),
    ("width", "Width sides"),
    ("shortest", "Shortest side"),
    ("longest", "Longest side"),
];
pub const ALONG_WIDTH: &[(&str, &str)] = &[
    ("central", "Central"),
    ("flat_left", "Flat left"),
    ("flat_right", "Flat right"),
    ("past_left", "Past left by"),
    ("past_right", "Past right by"),
];
pub const ALONG_DEPTH: &[(&str, &str)] = &[
    ("central", "Central"),
    ("flat_back", "Flat back"),
    ("flat_front", "Flat front"),
    ("past_back", "Past back by"),
    ("past_front", "Past front by"),
];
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
    v.extend(
        CONN_OPTIONS
            .iter()
            .copied()
            .filter(|c| flange_allowed(t) || !is_raw_flange(c)),
    );
    v
}

/// The seam choices for a tile: Auto first, the half-inch lap only on the square to round.
pub fn lock_options(t: Option<&Tile>) -> Vec<&'static str> {
    let mut v = vec![SPEC_AUTO];
    v.extend(
        LOCK_OPTIONS
            .iter()
            .copied()
            .filter(|o| *o != "1/2\" Lap (sq2r)" || t.is_some_and(|t| SQ2R_APIS.contains(&t.api))),
    );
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
            assert!(
                almostcam_engine::pipeline::SUPPORTED_TYPES.contains(&t.api)
                    || t.api == "tap_rect"
                    || t.api == "blank_off"
                    || t.api == "saddle_tap"
                    || t.est,
                "{}",
                t.api
            );
            for (k, own) in t.fields {
                assert!(
                    own.is_some() || !field_def(k).0.is_empty(),
                    "{}: {k}",
                    t.name
                );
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
