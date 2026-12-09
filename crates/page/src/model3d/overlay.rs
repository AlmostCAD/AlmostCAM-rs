//! Where the classic puts its own field boxes on the 3D preview: the SIDE A / SIDE B pickers, the
//! SEAM picker, a size box on each dimension line and the flange and lip boxes. Each box tries its
//! anchor, then rings around it, until it is clear of every box already placed, always inside the
//! model box (the classic `place`, `ends`, `ovSeam` and `dimOvs`). The page draws what this lays out.

use super::fit::{FieldBox, Obb, fixed_box};
use super::{Pt, Scene};

/// What a box on the model edits.
#[derive(Debug, Clone, PartialEq)]
pub enum Ctl {
    /// The connector of side A or B.
    Conn(char),
    /// The seam (the item's lock).
    Seam,
    /// A number or word typed into the field.
    Text,
    /// One of a few words.
    Pick(&'static [&'static str]),
}

/// One box on the model: its chip word, what it edits and where (the centre and size in pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct Ov {
    pub chip: String,
    pub field: String,
    pub ctl: Ctl,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A size row the item's fitting exposes (the classic `dimRows`): its field, short chip word and
/// the value shown.
#[derive(Debug, Clone, PartialEq)]
pub struct DimRow {
    pub key: String,
    pub short: String,
    pub val: String,
}

/// The classic's `place`: the model box in pixels and the boxes already put on it.
pub struct Placer {
    pub bw: f64,
    pub bh: f64,
    pub boxes: Vec<FieldBox>,
    pub forced: usize,
}

const OGAP: f64 = 6.0;

impl Placer {
    pub fn new(k: f64) -> Placer {
        Placer { bw: 680.0 * k, bh: 500.0 * k, boxes: Vec::new(), forced: 0 }
    }

    /// A box wanted at the model point (x, y); its centre in pixels once it is clear of the rest.
    pub fn place(&mut self, k: f64, x: f64, y: f64, wv: f64, hv: f64) -> (f64, f64) {
        let (ax, ay) = ((x + 340.0) * k, (y + 250.0) * k);
        let cl = |v: f64, half: f64, lim: f64| (lim - half - 2.0).min(v).max(half + 2.0);
        let clear = |bs: &[FieldBox], cx: f64, cy: f64| !bs.iter().any(|b| (b.x - cx).abs() < (b.w + wv) / 2.0 + OGAP && (b.y - cy).abs() < (b.h + hv) / 2.0 + OGAP);
        let sy = hv + OGAP;
        let sx = 24.0_f64.max(wv / 2.0 + OGAP);
        let mut at = None;
        let mut r = 0;
        while r <= 12 && at.is_none() {
            let rf = r as f64;
            let ring: Vec<(f64, f64)> = if r == 0 {
                vec![(0.0, 0.0)]
            } else {
                vec![(0.0, -rf * sy), (0.0, rf * sy), (-rf * sx, 0.0), (rf * sx, 0.0), (-rf * sx, -rf * sy), (rf * sx, -rf * sy), (-rf * sx, rf * sy), (rf * sx, rf * sy)]
            };
            for (dx, dy) in ring {
                let (cx, cy) = (cl(ax + dx, wv / 2.0, self.bw), cl(ay + dy, hv / 2.0, self.bh));
                if clear(&self.boxes, cx, cy) {
                    at = Some((cx, cy));
                    break;
                }
            }
            r += 1;
        }
        let at = at.unwrap_or_else(|| {
            self.forced += 1;
            (cl(ax, wv / 2.0, self.bw), cl(ay, hv / 2.0, self.bh))
        });
        self.boxes.push(FieldBox { x: at.0, y: at.1, w: wv, h: hv });
        at
    }
}

/// A box's width in pixels for its chip word and its control's width.
pub fn ov_w(label: &str, ctl: f64) -> f64 {
    (14.0 + 7.5 * label.chars().count() as f64 + ctl).round()
}

/// The classic's `FSHORT`: the chip word a field has on the preview.
fn fshort(key: &str) -> Option<&'static str> {
    Some(match key {
        "w" => "W",
        "d" => "D",
        "len" => "LEN",
        "w2" => "W2",
        "d2" => "D2",
        "offx" => "OFF X",
        "offy" => "OFF Y",
        "throat" => "THROAT R",
        "angle" => "ANGLE",
        "dia" => "ø",
        "dia2" => "ø 2",
        "gores" => "GORES",
        "heelR" => "HEEL R",
        "legS" => "LEG S",
        "armA" => "ARM A",
        "armB" => "ARM B",
        "bc" => "LEG A",
        "cd" => "LEG B",
        "de" => "DE",
        "breaks" => "BREAKS @",
        "band" => "BAND",
        "wall" => "WALL",
        "base" => "BASE",
        "top" => "TOP",
        "ret" => "RET",
        "hem" => "HEM",
        "endFl" => "END FL",
        "legOut" => "SKIRT",
        "legIn" => "COLLAR",
        "rise" => "RISE",
        "bl" => "BR LEN",
        "bd" => "BR HT",
        "vaneCount" => "VANES",
        "ang" => "ANGLE",
        "str" => "STR",
        "g_trunk_straight" => "TRUNK STRAIGHT",
        "g_width_left" => "L LEG WIDTH",
        "g_width_right" => "R LEG WIDTH",
        "g_leg_length" => "LEG LENGTH",
        "g_angle_left" => "L LEG ANGLE",
        "g_angle_right" => "R LEG ANGLE",
        "g_throat_radius" => "THROAT RADIUS",
        "g_width_centre" => "C LEG WIDTH",
        "g_leg_length_centre" => "C LEG LENGTH",
        "g_leg_angle" => "LEG BEND ANGLE",
        "g_width_b" => "WIDTH B",
        "g_throat_vertical" => "THROAT LEG A",
        "g_throat_horizontal" => "THROAT LEG B",
        "g_angle_deg" => "TURN ANGLE",
        "g_branch_width" => "BRANCH WIDTH",
        "g_branch_length" => "BRANCH LENGTH",
        "g_chamfer" => "HEEL CHAMFER",
        "g_end_angle_deg" => "END FACE ANGLE",
        "g_heel_radius" => "HEEL RADIUS",
        "g_throat_leg" => "THROAT LEG",
        "g_facets" => "FACETS",
        "g_branch_offset" => "BRANCH OFFSET",
        "g_offset_length" => "OFFSET LENGTH",
        "g_offset_x" => "OFFSET ACROSS",
        "g_tilt_deg" => "TILT",
        "g_tilt_other_deg" => "TILT OTHER AX",
        "g_twist_deg" => "TWIST",
        "g_ext_a" => "STRAIGHT AT A",
        "g_ext_b" => "STRAIGHT AT B",
        "g_offset1" => "FIRST OFFSET",
        "g_run1" => "FIRST RUN",
        "g_straight" => "STR BETWEEN",
        "g_offset2" => "SECOND OFFSET",
        "g_run2" => "SECOND RUN",
        "g_collar_dia" => "COLLAR DIA",
        "g_slope_deg" => "FACE SLOPE",
        "g_slot_w" => "SLOT WIDTH",
        "g_slot_h" => "SLOT HEIGHT",
        "g_slot_y" => "SLOT HT BTM",
        "g_slot_l" => "SLOT LENGTH",
        "g_hem" => "HEM",
        "g_h_skirt" => "SKIRT HEIGHT",
        "g_apron_run" => "APRON RUN",
        "g_apron_slope_deg" => "APRON SLOPE",
        "g_clearance" => "CLEARANCE",
        "g_pitch_deg" => "ROOF PITCH",
        "g_open_w" => "OPENING WIDTH",
        "g_open_h" => "OPENING HEIGHT",
        "g_overhang" => "OVERHANG",
        "g_door_w" => "DOOR WIDTH",
        "g_door_h" => "DOOR HEIGHT",
        "g_hole_dia" => "HOLE DIA",
        "g_hole_w" => "HOLE WIDTH",
        "g_hole_h" => "HOLE HEIGHT",
        "g_blades" => "BLADES",
        "g_shaft_dia" => "SHAFT DIA",
        "g_split_pos" => "SPLIT POSITION",
        "g_branch_w" => "BRANCH WIDTH",
        "g_branch_d" => "BRANCH DEPTH",
        "g_branch_len" => "BRANCH LENGTH",
        "g_branch_x" => "BRANCH POS",
        "g_rows" => "ROWS",
        "g_cols" => "COLUMNS",
        "g_pitch_x" => "PITCH ACROSS",
        "g_pitch_y" => "PITCH DOWN",
        "g_main_dia" => "MAIN DIA",
        "g_tap_count" => "TAPS",
        "g_tap_dia" => "TAP DIA",
        "g_tap_angle" => "TAP ANGLE",
        "g_tap_w" => "TAP WIDTH",
        "g_tap_d" => "TAP DEPTH",
        "g_branch_depth" => "BRANCH DEPTH",
        "g_branch_major" => "BRANCH MAJOR",
        "g_branch_minor" => "BRANCH MINOR",
        "g_opening_w" => "OPENING WIDTH",
        "g_opening_d" => "OPENING DEPTH",
        "g_dia_left" => "L LEG DIA",
        "g_dia_right" => "R LEG DIA",
        "g_dia_center" => "C LEG DIA",
        "g_angle_center" => "C LEG ANGLE",
        "g_ecc" => "ECCENTRICITY",
        "g_branch_dia" => "TAP DIA",
        "g_branch_station" => "TAP STATION",
        "g_branch_count" => "TAPS",
        "g_branch_around" => "TAPS AROUND",
        "g_branch_angle" => "TAP ANGLE",
        "g_dia_big" => "BRANCH BIG END",
        "g_dia_a" => "DIA AT A",
        "g_dia_b" => "DIA AT B",
        "g_pieces" => "GORES",
        "g_offset" => "OFFSET",
        "g_width2" => "WIDTH B",
        "g_depth2" => "DEPTH B",
        "g_offset_y" => "OFFSET DOWN",
        "g_rake_deg" => "RAKE",
        "g_pitch" => "PITCH",
        _ => return None,
    })
}

/// The chip word for a field: a tile that relabels a generic key (W1, D1, W2, D2, L, STR) keeps its
/// own word, else the table's, else the label's first word.
pub fn short_label(key: &str, label: &str) -> String {
    let lab1 = label.split(' ').next().unwrap_or("").to_uppercase();
    if matches!(lab1.as_str(), "W1" | "W2" | "D1" | "D2" | "L" | "STR") {
        return lab1;
    }
    fshort(key).map(String::from).unwrap_or(lab1)
}

/// What the layout needs of the item.
pub struct OvIn {
    pub rows: Vec<DimRow>,
    /// The tile has connectors (a screen frame has none).
    pub has_conn: bool,
    /// ... and a side B (the square to round's round end is raw).
    pub has_conn_b: bool,
    pub flange_a: bool,
    pub flange_b: bool,
    pub flange_a_val: String,
    pub flange_b_val: String,
    /// A wrap with breaks: its lips ride the preview too.
    pub wrap_breaks: bool,
    pub lip_a_down: bool,
    pub lip_b_down: bool,
}

/// The boxes to lay on the model, and the boxes the edge words keep clear of.
pub struct Laid {
    pub ovs: Vec<Ov>,
    pub placer: Placer,
    pub fixed_texts: Vec<Obb>,
}

fn at(p: Pt, dy: f64) -> (f64, f64) {
    (p.x, p.y + dy)
}

pub fn layout(sc: &Scene, k: f64, o: &OvIn) -> Laid {
    let mut pl = Placer::new(k);
    let mut fixed_texts = Vec::new();
    // the A / B badges and the model's own notes: the boxes keep clear of them
    for t in &sc.tags {
        pl.boxes.push(FieldBox { x: (t.x + 340.0) * k, y: (t.y + 250.0) * k, w: 22.0, h: 22.0 });
        fixed_texts.push(fixed_box((t.x + 340.0) * k, (t.y + 250.0) * k, 11.0, 11.0));
    }
    for l in &sc.labels {
        let n = l.txt.chars().count() as f64;
        pl.boxes.push(FieldBox { x: (l.x + 340.0) * k, y: (l.y + 250.0) * k, w: n * 7.6 + 8.0, h: 16.0 });
        fixed_texts.push(fixed_box((l.x + 340.0) * k, (l.y + 250.0) * k - 4.0, n * 3.8 + 4.0, 8.0));
    }
    let mut ovs = Vec::new();
    let put = |pl: &mut Placer, ovs: &mut Vec<Ov>, chip: &str, field: &str, ctl: Ctl, ctl_w: f64, (x, y): (f64, f64), wlab: &str| {
        let w = ov_w(wlab, ctl_w);
        let (cx, cy) = pl.place(k, x, y, w, 28.0);
        ovs.push(Ov { chip: chip.to_string(), field: field.to_string(), ctl, x: cx, y: cy, w, h: 28.0 });
    };
    let a = &sc.anchors;
    if o.has_conn {
        put(&mut pl, &mut ovs, "SIDE A", "connIn", Ctl::Conn('A'), 118.0, at(a.a_in, -30.0), "SIDE A");
        if o.has_conn_b {
            put(&mut pl, &mut ovs, "SIDE B", "connOut", Ctl::Conn('B'), 118.0, at(a.a_out, -30.0), "SIDE B");
        }
        put(&mut pl, &mut ovs, "SEAM", "lock", Ctl::Seam, 130.0, (a.sm.x + 46.0, a.sm.y - 24.0), "SEAM");
    }
    let mut placed: Vec<&str> = Vec::new();
    for dm in sc.dims.iter().filter(|d| !d.key.is_empty()) {
        if let Some(r) = o.rows.iter().find(|r| r.key == dm.key) {
            placed.push(&r.key);
            put(&mut pl, &mut ovs, &r.short, &r.key, Ctl::Text, 62.0, (dm.lx, dm.ly), &r.short);
        }
    }
    for (i, r) in o.rows.iter().enumerate() {
        if placed.contains(&r.key.as_str()) {
            continue;
        }
        put(&mut pl, &mut ovs, &r.short, &r.key, Ctl::Text, 62.0, (-296.0, -150.0 + i as f64 * 46.0), &r.short);
    }
    if o.has_conn && o.flange_a {
        put(&mut pl, &mut ovs, "FLANGE A", "flangeA", Ctl::Text, 62.0, at(a.a_in, 26.0), "FLANGE A");
    }
    if o.has_conn_b && o.flange_b {
        put(&mut pl, &mut ovs, "FLANGE B", "flangeB", Ctl::Text, 62.0, at(a.a_out, 26.0), "FLANGE B");
    }
    if o.wrap_breaks {
        const UD: &[&str] = &["Up", "Down"];
        let (ca, cb) = (if o.lip_a_down { "LIP A DOWN" } else { "LIP A UP" }, if o.lip_b_down { "LIP B DOWN" } else { "LIP B UP" });
        put(&mut pl, &mut ovs, "LIP A DEPTH", "lipLeadDepth", Ctl::Text, 62.0, at(a.a_in, 68.0), "LIP A DEPTH");
        put(&mut pl, &mut ovs, ca, "lipLeadDir", Ctl::Pick(UD), 62.0, at(a.a_in, 114.0), "LIP A DOWN");
        put(&mut pl, &mut ovs, "LIP B DEPTH", "lipTrailDepth", Ctl::Text, 62.0, at(a.a_out, 68.0), "LIP B DEPTH");
        put(&mut pl, &mut ovs, cb, "lipTrailDir", Ctl::Pick(UD), 62.0, at(a.a_out, 114.0), "LIP B DOWN");
    }
    Laid { ovs, placer: pl, fixed_texts }
}
