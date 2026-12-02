//! Turn a developed blank into the cut-ready outline: connector-edge V-notches at every
//! girth bend line, relief tapers where allowance strips meet a crossing edge, flange
//! cutbacks, corner relief chains, and witness nicks on raw edges.
//!
//! Frame per blank: x = girth direction (0..G), y = duct length direction (0..H).
//! End A is the y = 0 edge, end B the y = H edge. Every number comes from the
//! standards: the end's own entry (`ends.<key>`) and `cam.taper_deg` /
//! `cam.witness_nick_depth`.

use crate::blank::Blank;
use crate::geometry::{Line, Path, Pt};
use crate::standards::{Obj, Standards, num, sub, text, truthy};
use serde_json::Value;

pub const TAPER_DEG_DEFAULT: f64 = 10.0;
pub const NICK_DEPTH_DEFAULT: f64 = 0.064;
pub const NICK_HALF_WIDTH: f64 = 0.010;

/// The drive-style corner relief: the fold cut back past the seam strip so the cleat
/// slides on past the longitudinal seam.
#[derive(Clone, Debug, PartialEq)]
pub struct Relief {
    pub cutback: f64,
    pub diag_h: f64,
    pub diag_deg: f64,
    pub wall_h: f64,
    pub taper_deg: f64,
}

/// A three-leg corner where an allowance edge meets a plain blank end: half-notch,
/// plateau, diagonal.
#[derive(Clone, Debug, PartialEq)]
pub struct Relief3 {
    pub half_splay_deg: f64,
    pub plateau_len: f64,
    pub plateau_lean_deg: f64,
    pub diag_len: f64,
    pub diag_deg: f64,
}

/// The relief a band takes where it ends at a raw side edge of a loose flat panel.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeEndRelief {
    pub lead: f64,
    pub lead_deg: f64,
    pub diag_deg: f64,
    pub jog: f64,
}

/// The connector treatment of one duct end (one long edge of the blank).
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeTreatment {
    pub key: String,
    pub allow: f64,
    pub notch_splay_deg: f64,
    pub notch_chamfer_45: f64,
    pub end_cutback: f64,
    pub nick: bool,
    pub label: String,
    pub seam_setback: f64,
    pub seam_setback_pocket: f64,
    pub seam_setback_tab: f64,
    pub relief: Option<Relief>,
    pub relief3: Option<Relief3>,
    pub corner_clip_45: bool,
    pub corner_square: bool,
    pub notch_depth: f64,
    pub free_end_relief: Option<FreeEndRelief>,
    pub strip_end_taper_deg: f64,
    pub free_end_taper_deg: f64,
    /// A shop-drawn corner per corner kind (`ends.<key>.corner_designer`).
    pub designer: Option<Obj>,
}

pub const FLANGE_KEYS: [&str; 2] = ["flange_out", "flange_in"];

pub fn relief_of(o: &Obj) -> Relief {
    Relief {
        cutback: num(o, "cutback", 0.3),
        diag_h: num(o, "diag_h", 0.5),
        diag_deg: num(o, "diag_deg", 30.0),
        wall_h: num(o, "wall_h", 1.125),
        taper_deg: num(o, "taper_deg", 15.0),
    }
}

pub fn relief3_of(o: &Obj) -> Relief3 {
    Relief3 {
        half_splay_deg: num(o, "half_splay_deg", 15.0),
        plateau_len: num(o, "plateau_len", 0.0),
        plateau_lean_deg: num(o, "plateau_lean_deg", 0.0),
        diag_len: num(o, "diag_len", 0.0),
        diag_deg: num(o, "diag_deg", 30.0),
    }
}

impl EdgeTreatment {
    pub fn from_standards(std: &Standards, key: &str, depth_override: Option<f64>) -> Result<Self, String> {
        let e = std.end(key)?;
        let mut allow = num(e, "allow", 0.0);
        if let Some(d) = depth_override
            && FLANGE_KEYS.contains(&key)
        {
            allow = d;
        }
        let clip = truthy(e.get("corner_clip_45"));
        let square = clip && e.get("corner_clip_45_max_depth").and_then(crate::standards::as_f64).is_some_and(|m| allow > m + 1e-9);
        Ok(Self {
            key: key.to_string(),
            allow,
            notch_splay_deg: num(e, "notch_splay_deg", 2.0),
            notch_chamfer_45: num(e, "notch_chamfer_45", 0.0),
            end_cutback: num(e, "end_cutback", 0.0),
            nick: e.get("nick").map(|v| truthy(Some(v))).unwrap_or(true),
            label: text(e, "label", key).to_string(),
            seam_setback: num(e, "seam_setback", 0.0),
            seam_setback_pocket: num(e, "seam_setback_pocket", 0.0),
            seam_setback_tab: num(e, "seam_setback_tab", 0.0),
            relief: sub(e, "corner_relief").map(relief_of),
            relief3: sub(e, "corner_relief3").map(relief3_of),
            corner_clip_45: clip && !square,
            corner_square: square,
            notch_depth: num(e, "notch_depth", 0.0),
            free_end_relief: sub(e, "free_end_relief").map(|o| FreeEndRelief {
                lead: num(o, "lead", 0.5),
                lead_deg: num(o, "lead_deg", 20.0),
                diag_deg: num(o, "diag_deg", 30.0),
                jog: num(o, "jog", 0.0),
            }),
            strip_end_taper_deg: num(e, "strip_end_taper_deg", 0.0),
            free_end_taper_deg: num(e, "free_end_taper_deg", 0.0),
            designer: e.get("corner_designer").and_then(Value::as_object).filter(|d| !d.is_empty()).cloned(),
        })
    }

    /// A bare edge class (no connector numbers past the allowance and its notch).
    pub fn bare(key: &str, allow: f64) -> Self {
        Self {
            key: key.into(),
            allow,
            notch_splay_deg: 2.0,
            notch_chamfer_45: 0.0,
            end_cutback: 0.0,
            nick: true,
            label: key.into(),
            seam_setback: 0.0,
            seam_setback_pocket: 0.0,
            seam_setback_tab: 0.0,
            relief: None,
            relief3: None,
            corner_clip_45: false,
            corner_square: false,
            notch_depth: 0.0,
            free_end_relief: None,
            strip_end_taper_deg: 0.0,
            free_end_taper_deg: 0.0,
            designer: None,
        }
    }
}

/// Everything needed to cut one wrap blank.
#[derive(Clone, Debug)]
pub struct WrapSpec {
    pub girth: f64,
    /// Length + both connector allowances.
    pub height: f64,
    pub bend_xs: Vec<f64>,
    pub end_a: EdgeTreatment,
    pub end_b: EdgeTreatment,
    pub seam_left: f64,
    pub seam_right: f64,
    pub taper_deg: f64,
    pub nick_depth: f64,
    pub miter_left: f64,
    pub miter_right: f64,
    pub loose_panel: bool,
    pub standing_left: bool,
    pub standing_right: bool,
    pub name: String,
    pub meta: serde_json::Map<String, Value>,
}

impl WrapSpec {
    pub fn tan(&self) -> f64 {
        self.taper_deg.to_radians().tan()
    }
}

/// Read a developed blank's segment map (`meta.segments`) into a wrap spec.
pub fn spec_from_blank(
    blank: &Blank,
    std: &Standards,
    end_a: &str,
    end_b: &str,
    end_a_depth: Option<f64>,
    end_b_depth: Option<f64>,
) -> Result<WrapSpec, String> {
    let segs = blank.meta.get("segments").and_then(Value::as_array).filter(|s| !s.is_empty());
    let Some(segs) = segs else {
        return Err(format!("{}: blank carries no segment map", blank.name));
    };
    let girth = blank.meta_f64("girth").unwrap_or(0.0);
    let (mut seam_left, mut seam_right) = (0.0, 0.0);
    let mut bend_xs = Vec::new();
    for s in segs {
        let kind = s.get(0).and_then(Value::as_str).unwrap_or("");
        let sx = s.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        let ex = s.get(2).and_then(Value::as_f64).unwrap_or(0.0);
        match kind {
            "seam" if sx < 1e-9 => seam_left = ex - sx,
            "seam" => seam_right = ex - sx,
            "bend" => bend_xs.push((sx + ex) / 2.0),
            _ => {}
        }
    }
    Ok(WrapSpec {
        girth,
        height: blank.meta_f64("height").unwrap_or(0.0),
        bend_xs,
        end_a: EdgeTreatment::from_standards(std, end_a, end_a_depth)?,
        end_b: EdgeTreatment::from_standards(std, end_b, end_b_depth)?,
        seam_left,
        seam_right,
        taper_deg: std.cam_num("taper_deg", TAPER_DEG_DEFAULT),
        nick_depth: std.cam_num("witness_nick_depth", NICK_DEPTH_DEFAULT),
        miter_left: 0.0,
        miter_right: 0.0,
        loose_panel: false,
        standing_left: truthy(blank.meta.get("standing_left")),
        standing_right: truthy(blank.meta.get("standing_right")),
        name: blank.name.clone(),
        meta: blank.meta.clone(),
    })
}

/// The V-notch at bend line `xc`, mouth on the edge at `edge_y`, apex the allowance (or
/// the end's own notch depth) into the piece; `into` is +1 (apex above) or -1.
pub fn notch_points(xc: f64, edge_y: f64, into: f64, e: &EdgeTreatment, tip_half: f64) -> Vec<Pt> {
    let a = if e.notch_depth > 0.0 { e.notch_depth } else { e.allow };
    let ch = e.notch_chamfer_45.min(a);
    let splay = e.notch_splay_deg.to_radians().tan();
    let lean = (a - ch) * splay;
    let half_mouth = ch + lean + tip_half;
    let mut pts = vec![Pt::new(xc - half_mouth, edge_y)];
    if ch > 0.0 {
        pts.push(Pt::new(xc - lean - tip_half, edge_y + into * ch));
    }
    pts.push(Pt::new(xc - tip_half, edge_y + into * a));
    if tip_half > 0.0 {
        pts.push(Pt::new(xc + tip_half, edge_y + into * a));
    }
    if ch > 0.0 {
        pts.push(Pt::new(xc + lean + tip_half, edge_y + into * ch));
    }
    pts.push(Pt::new(xc + half_mouth, edge_y));
    pts
}

pub fn nick_points(xc: f64, edge_y: f64, into: f64, depth: f64) -> Vec<Pt> {
    vec![Pt::new(xc - NICK_HALF_WIDTH, edge_y), Pt::new(xc, edge_y + into * depth), Pt::new(xc + NICK_HALF_WIDTH, edge_y)]
}

/// The seam setback governing a corner whose strip is `s` wide (the other strip on the
/// same edge is `other` wide): per-strip keys apply when set and when width tells the
/// strips apart (the pocket is the wider strip); else the one-per-end setback.
pub fn strip_setback(e: &EdgeTreatment, s: f64, other: f64) -> f64 {
    if (e.seam_setback_pocket != 0.0 || e.seam_setback_tab != 0.0) && s > 0.0 {
        let v = if other > 0.0 && (s - other).abs() > 1e-9 {
            if s > other { e.seam_setback_pocket } else { e.seam_setback_tab }
        } else if s >= 1.0 {
            e.seam_setback_pocket
        } else {
            e.seam_setback_tab
        };
        if v != 0.0 {
            return v;
        }
    }
    e.seam_setback
}

/// One corner's profile in the canonical bottom-left frame: origin at the blank corner,
/// +x into the blank along the connector edge, +y up the side; from the side terminal to
/// the edge start. `s` is the seam strip on that side (0 = none), `tn` tan(taper).
pub fn corner_chain(e: &EdgeTreatment, s: f64, tn: f64, sb: Option<f64>, free_end: bool, kind: Option<&str>) -> Vec<Pt> {
    if let Some(d) = kind.and_then(|k| crate::notch_designer::pick_design(e.designer.as_ref(), k)) {
        return crate::notch_designer::chain_from_design(d, s);
    }
    let a = e.allow;
    let sb = sb.unwrap_or(e.seam_setback);
    if a > 0.0 && e.end_cutback > 0.0 && s <= 0.0 {
        // plain blank end: the flange strip cut back, tapered side
        let c = e.end_cutback;
        return vec![Pt::new(0.0, a), Pt::new(c, a), Pt::new(c + a * tn, 0.0)];
    }
    if a > 0.0 && e.notch_chamfer_45 > 0.0 && s > 0.0 {
        // flange edge meeting a seam strip: a half flange-notch drops at the strip
        // boundary; the strip holds off the edge by max(allowance, setback)
        let big_e = a.max(sb);
        let ch = e.notch_chamfer_45.min(a);
        let lean = (a - ch) * e.notch_splay_deg.to_radians().tan();
        let half = ch + lean;
        let mut out = if s >= a - 1e-9 {
            vec![Pt::new(0.0, big_e + half), Pt::new(ch, big_e + lean), Pt::new(s, big_e)]
        } else {
            vec![Pt::new(0.0, big_e + s * tn), Pt::new(s, big_e)]
        };
        if big_e > a + 1e-9 {
            out.push(Pt::new(s, a));
        }
        out.push(Pt::new(s + lean, ch));
        out.push(Pt::new(s + half, 0.0));
        return out;
    }
    if a > 0.0 && s <= 0.0
        && let Some(r3) = &e.relief3
    {
        let hs = r3.half_splay_deg.to_radians().tan();
        let (pa, da) = (r3.plateau_lean_deg.to_radians(), r3.diag_deg.to_radians());
        let (pdx, pdy) = (r3.plateau_len * pa.cos(), r3.plateau_len * pa.sin());
        let (ddx, ddy) = (r3.diag_len * da.cos(), r3.diag_len * da.sin());
        return vec![Pt::new(0.0, a + pdy + ddy), Pt::new(ddx, a + pdy), Pt::new(ddx + pdx, a), Pt::new(ddx + pdx + a * hs, 0.0)];
    }
    if a > 0.0 && s <= 0.0 && free_end
        && let Some(fr) = &e.free_end_relief
    {
        let lt = fr.lead_deg.to_radians().tan();
        let dt = fr.diag_deg.to_radians().tan();
        let (lead, j) = (fr.lead, fr.jog);
        return vec![
            Pt::new(0.0, a + j + lead * lt),
            Pt::new(lead, a + j),
            Pt::new(lead + j, a + j),
            Pt::new(lead + j, a),
            Pt::new(lead + j + a * dt, 0.0),
        ];
    }
    if a > 0.0
        && let Some(r) = &e.relief
    {
        let dd = r.diag_deg.to_radians().tan();
        let tt = r.taper_deg.to_radians().tan();
        return vec![
            Pt::new(0.0, r.wall_h + s * tt),
            Pt::new(s, r.wall_h),
            Pt::new(s + r.cutback - r.diag_h * dd, r.diag_h),
            Pt::new(s + r.cutback, 0.0),
        ];
    }
    if a > 0.0 && s > 0.0 {
        let big_e = a.max(sb);
        let lean = if e.strip_end_taper_deg != 0.0 { a * e.strip_end_taper_deg.to_radians().tan() } else { 0.0 };
        return vec![Pt::new(0.0, big_e + s * tn), Pt::new(s, big_e), Pt::new(s + lean, 0.0)];
    }
    if a > 0.0 && s <= 0.0 && e.free_end_taper_deg != 0.0 {
        return vec![Pt::new(0.0, a), Pt::new(a * e.free_end_taper_deg.to_radians().tan(), 0.0)];
    }
    if a > 0.0 && e.corner_square {
        return vec![Pt::new(0.0, a), Pt::new(0.0, 0.0)];
    }
    if a > 0.0 && e.corner_clip_45 {
        return vec![Pt::new(0.0, a), Pt::new(a, 0.0)];
    }
    if a > 0.0 {
        return vec![Pt::new(0.0, a), Pt::new(a * tn, 0.0)];
    }
    if s > 0.0 {
        return vec![Pt::new(0.0, s * tn), Pt::new(s, 0.0)];
    }
    vec![Pt::new(0.0, 0.0)]
}

/// The closed cut outline (counter-clockwise) of a wrap blank: four corner chains joined
/// by the two connector edges (V-notches / witness nicks at every girth bend) and the
/// two side edges.
pub fn notched_outline(spec: &WrapSpec) -> Blank {
    let (g, h) = (spec.girth, spec.height);
    let (ea, eb) = (&spec.end_a, &spec.end_b);
    let tn = spec.tan();
    let (sl, sr) = (spec.seam_left, spec.seam_right);
    let (mut sbl_a, mut sbr_a) = (strip_setback(ea, sl, sr), strip_setback(ea, sr, sl));
    let (mut sbl_b, mut sbr_b) = (strip_setback(eb, sl, sr), strip_setback(eb, sr, sl));
    if spec.standing_left {
        sbl_a = ea.seam_setback;
        sbl_b = eb.seam_setback;
    }
    if spec.standing_right {
        sbr_a = ea.seam_setback;
        sbr_b = eb.seam_setback;
    }
    let fe = spec.loose_panel;
    let (kl, kr) = (crate::notch_designer::corner_kind(sl, sr), crate::notch_designer::corner_kind(sr, sl));
    let bl = corner_chain(ea, sl, tn, Some(sbl_a), fe, Some(kl));
    let br: Vec<Pt> = corner_chain(ea, sr, tn, Some(sbr_a), fe, Some(kr)).into_iter().map(|p| Pt::new(g - p.x, p.y)).collect();
    let (ml, mr) = (spec.miter_left, spec.miter_right);
    let tr: Vec<Pt> = corner_chain(eb, sr, tn, Some(sbr_b), fe, Some(kr)).into_iter().map(|p| Pt::new(g - mr - p.x, h - p.y)).collect();
    let tl: Vec<Pt> = corner_chain(eb, sl, tn, Some(sbl_b), fe, Some(kl)).into_iter().map(|p| Pt::new(ml + p.x, h - p.y)).collect();

    let mut pts: Vec<Pt> = Vec::new();
    pts.extend(&bl);
    for &xc in &spec.bend_xs {
        if ea.allow > 0.0 {
            pts.extend(notch_points(xc, 0.0, 1.0, ea, 0.0));
        } else if ea.nick {
            pts.extend(nick_points(xc, 0.0, 1.0, spec.nick_depth));
        }
    }
    pts.extend(br.iter().rev());
    pts.extend(&tr);
    for &xc in spec.bend_xs.iter().rev() {
        if eb.allow > 0.0 {
            pts.extend(notch_points(xc, h, -1.0, eb, 0.0).into_iter().rev());
        } else if eb.nick {
            pts.extend(nick_points(xc, h, -1.0, spec.nick_depth).into_iter().rev());
        }
    }
    pts.extend(tl.iter().rev());

    let mut clean: Vec<Pt> = Vec::new();
    for p in pts {
        if clean.last().is_none_or(|q| p.dist(*q) > 1e-9) {
            clean.push(p);
        }
    }
    if clean[0].dist(clean[clean.len() - 1]) > 1e-9 {
        clean.push(clean[0]);
    }
    let ents = clean.windows(2).map(|w| Line::new(w[0], w[1]).into()).collect();
    let mut meta = spec.meta.clone();
    meta.insert("girth".into(), crate::job::num_value(g));
    meta.insert("height".into(), crate::job::num_value(h));
    meta.insert("end_a".into(), Value::String(ea.key.clone()));
    meta.insert("end_b".into(), Value::String(eb.key.clone()));
    Blank {
        name: spec.name.clone(),
        outline: Path::new(ents, true),
        bend_lines: spec.bend_xs.iter().map(|&x| Line::new(Pt::new(x, ea.allow), Pt::new(x, h - eb.allow))).collect(),
        holes: Vec::new(),
        edge_cuts: Vec::new(),
        meta,
    }
}

fn open_path(pts: &[Pt]) -> Path {
    Path::new(pts.windows(2).map(|w| Line::new(w[0], w[1]).into()).collect(), false)
}

/// The coil-edge girth-end corner relief (`cam.notch.coil_edge_pittsburgh_corner`) for a
/// seam strip `s` wide: mouth on the mill edge, diagonal, wall, taper to the side.
fn coil_edge_pitt_corner_pts(s: f64, cfg: &Obj) -> Vec<Pt> {
    if s <= 1e-9 {
        return vec![];
    }
    let (wl, wa) = (num(cfg, "wall_len", 0.0), num(cfg, "wall_deg", 0.0).to_radians());
    let (dl, da) = (num(cfg, "diag_len", 0.0), num(cfg, "diag_deg", 0.0).to_radians());
    let td = num(cfg, "taper_deg", 0.0).to_radians();
    let (wall_dx, wall_dy) = (wl * wa.sin(), wl * wa.cos());
    let (diag_dx, diag_dy) = (dl * da.sin(), dl * da.cos());
    let wall_h = wall_dy + diag_dy;
    vec![Pt::new(s + wall_dx + diag_dx, 0.0), Pt::new(s + wall_dx, diag_dy), Pt::new(s, wall_h), Pt::new(0.0, wall_h + s * td.tan())]
}

fn coil_edge_corners(spec: &WrapSpec, std: &Standards) -> Vec<Path> {
    let Some(cfg) = std.cam().get("notch").and_then(Value::as_object).and_then(|n| sub(n, "coil_edge_pittsburgh_corner")).filter(|c| !c.is_empty()) else {
        return vec![];
    };
    let (g, h) = (spec.girth, spec.height);
    let (sl, sr) = (spec.seam_left, spec.seam_right);
    let corner = |e: &EdgeTreatment, s: f64, other: f64| -> Vec<Pt> {
        if s <= 1e-9 {
            return vec![];
        }
        // a shop-drawn corner is cut at the mill edge as the notcher cuts it on a wrap
        if let Some(d) = crate::notch_designer::pick_design(e.designer.as_ref(), crate::notch_designer::corner_kind(s, other)) {
            let mut pts = crate::notch_designer::chain_from_design(d, s);
            pts.reverse();
            return pts;
        }
        let sb = strip_setback(e, s, other);
        if e.allow <= 0.0 || sb <= e.allow + 1e-9 || e.relief.is_some() {
            return coil_edge_pitt_corner_pts(s, cfg);
        }
        let mut pts = corner_chain(e, s, spec.tan(), Some(sb), false, None);
        pts.reverse();
        pts
    };
    let mut out = Vec::new();
    let mut put = |pts: Vec<Pt>, mx: &dyn Fn(f64) -> f64, my: &dyn Fn(f64) -> f64, reverse: bool| {
        if pts.is_empty() {
            return;
        }
        let mut m: Vec<Pt> = pts.iter().map(|p| Pt::new(mx(p.x), my(p.y))).collect();
        if reverse {
            m.reverse();
        }
        out.push(open_path(&m));
    };
    put(corner(&spec.end_a, sl, sr), &|x| x, &|y| y, false);
    put(corner(&spec.end_a, sr, sl), &|x| g - x, &|y| y, true);
    put(corner(&spec.end_b, sl, sr), &|x| x, &|y| h - y, true);
    put(corner(&spec.end_b, sr, sl), &|x| g - x, &|y| h - y, false);
    out
}

/// A blank whose cut height lands on the coil width is cut against the mill edges: it
/// is flagged `coil_edge` and carries its edge notches (at every bend) and girth-end
/// corner reliefs as `edge_cuts`; its outline is not cut.
pub fn mark_coil_edge(mut blank: Blank, spec: &WrapSpec, std: &Standards) -> Blank {
    let coil = std.cam_num("coil_width", 60.0);
    let tol = std.cam_num("coil_edge_tol", 0.05);
    if (spec.height - coil).abs() > tol {
        return blank;
    }
    let edge = |e: &EdgeTreatment, edge_y: f64, into: f64| -> Vec<Path> {
        spec.bend_xs
            .iter()
            .filter_map(|&xc| {
                if e.allow > 0.0 {
                    Some(open_path(&notch_points(xc, edge_y, into, e, 0.0)))
                } else if e.nick {
                    Some(open_path(&nick_points(xc, edge_y, into, spec.nick_depth)))
                } else {
                    None
                }
            })
            .collect()
    };
    let mut cuts = edge(&spec.end_a, 0.0, 1.0);
    cuts.extend(edge(&spec.end_b, spec.height, -1.0));
    cuts.extend(coil_edge_corners(spec, std));
    blank.set("coil_edge", true);
    blank.edge_cuts = cuts;
    blank
}

/// The order the mill-edge cuts are posted in: the top edge left to right, then the
/// bottom edge right to left (a bottom cut walked back, unless it is a corner relief).
pub fn coil_edge_walk_paths(blank: &Blank) -> Vec<Path> {
    let pts_of = |p: &Path| -> Vec<Pt> {
        let Some(first) = p.entities.first() else { return vec![] };
        let mut v = vec![first.endpoints().0];
        v.extend(p.entities.iter().map(|e| e.endpoints().1));
        v
    };
    let mean = |p: &Path| {
        let pts = pts_of(p);
        let n = pts.len().max(1) as f64;
        (pts.iter().map(|q| q.x).sum::<f64>() / n, pts.iter().map(|q| q.y).sum::<f64>() / n)
    };
    let [_, y0, _, y1] = blank.outline.bbox();
    let y_mid = 0.5 * (y0 + y1);
    let (mut top, mut bot) = (Vec::new(), Vec::new());
    for p in &blank.edge_cuts {
        if mean(p).1 < y_mid {
            let pts = pts_of(p);
            if pts.len() != 4 {
                let rev: Vec<Pt> = pts.into_iter().rev().collect();
                bot.push(open_path(&rev));
            } else {
                bot.push(p.clone());
            }
        } else {
            top.push(p.clone());
        }
    }
    top.sort_by(|a, b| mean(a).0.total_cmp(&mean(b).0));
    bot.sort_by(|a, b| mean(b).0.total_cmp(&mean(a).0));
    top.extend(bot);
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(std: &Standards, a: &str, b: &str) -> WrapSpec {
        WrapSpec {
            girth: 40.0,
            height: 30.0,
            bend_xs: vec![20.0],
            end_a: EdgeTreatment::from_standards(std, a, None).unwrap(),
            end_b: EdgeTreatment::from_standards(std, b, None).unwrap(),
            seam_left: 1.0,
            seam_right: 0.25,
            taper_deg: 10.0,
            nick_depth: NICK_DEPTH_DEFAULT,
            miter_left: 0.0,
            miter_right: 0.0,
            loose_panel: false,
            standing_left: false,
            standing_right: false,
            name: "W".into(),
            meta: Default::default(),
        }
    }

    #[test]
    fn a_connector_edge_is_notched_at_the_bend_and_the_outline_closes() {
        let std = Standards::neutral();
        let b = notched_outline(&spec(&std, "s_and_drive", "tdc"));
        assert_eq!(b.outline.continuity_error(), 0.0);
        assert!(b.outline.signed_area() > 0.0, "walked counter-clockwise");
        let (w, h) = b.size();
        assert!((w - 40.0).abs() < 1e-9 && (h - 30.0).abs() < 1e-9, "the notches stay inside the blank");
        // the notch apex sits on the bend line, the allowance up from the edge
        let allow = num(std.end("s_and_drive").unwrap(), "allow", 0.0);
        let apex = b.outline.entities.iter().any(|e| {
            let (p, _) = e.endpoints();
            (p.x - 20.0).abs() < 1e-12 && (p.y - allow).abs() < 1e-12
        });
        assert!(apex);
    }

    #[test]
    fn a_raw_edge_gets_a_witness_nick_at_the_bend() {
        let std = Standards::neutral();
        let b = notched_outline(&spec(&std, "raw", "raw"));
        let nick = b.outline.entities.iter().any(|e| {
            let (p, _) = e.endpoints();
            (p.x - 20.0).abs() < 1e-12 && (p.y - NICK_DEPTH_DEFAULT).abs() < 1e-12
        });
        assert!(nick, "the nick's point is on the bend line, the nick depth in");
    }
}
