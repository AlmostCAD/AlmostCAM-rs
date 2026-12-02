//! Rectangular transition (W1 x D1 -> W2 x D2, offset, length): four flat trapezoid
//! panels with a seam at every corner - the book construction. The larger opposite pair
//! (by trapezoid area) carries the pocket on both slant edges, the other pair the tab,
//! so every corner is a pocket over a tab. Connector edges: the end's relief chain
//! (`elbow.cheek_end_relief`, when the end cuts one), the flange-meets-seam corner
//! (ends with a 45 degree notch chamfer), or a plain 10 degree taper.
//!
//! The fitting descriptor picks the construction: a single-axis offset longer than
//! 6-1/2" net is two broke panels and two flat cheeks (`panels_cheeks`), anything else
//! four panels; a construction asked for by name (`piece_construction`) is checked
//! against where it applies; `four_panel_pitts` is cut by `transition_pitts`, the U +
//! back / scoop / plate boots by `boots` (fitting `offset_boot_rect`); the wraps with
//! breaks (`wrap_breaks`, two combined-panel wraps, optional lips) by `wrap_breaks`.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt, cut_entities};
use crate::job::{Item, JobError, fmt_g, item_num, item_str};
use crate::notch_designer::{band_lines, band_points, corner_kind};
use crate::outline_check::first_defect;
use crate::patterns::panels_cheeks::panels_cheeks;
use crate::patterns::transition_pitts::four_panel_pitts;
use crate::pipeline::{ItemOutput, a_an, clean_edge, expand_qty, fmt_typed, length_inset};
use crate::standards::{Obj, Standards, as_f64, num, sub, text, truthy};
use serde_json::{Map, Value, json};

/// The panel corner taper of this construction (a fixed 10 degrees, as the Python
/// module has it).
pub(crate) fn t10() -> f64 {
    10f64.to_radians().tan()
}

const FLANGE_KEYS: [&str; 2] = ["flange_out", "flange_in"];

/// A wrap's two seam net lines and their outward hints.
type SeamNet = ([(f64, f64); 2], [(f64, f64); 2], (f64, f64), (f64, f64));

#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub name: &'static str,
    pub wb: f64,
    pub wt: f64,
    pub skew: f64,
    pub hs: f64,
}

pub(crate) fn faces(w1: f64, d1: f64, w2: f64, d2: f64, ox: f64, oy: f64, length: f64) -> Vec<Face> {
    [
        ("BTM", w1, w2, ox - (w2 - w1) / 2.0, oy - (d2 - d1) / 2.0),
        ("RGT", d1, d2, oy - (d2 - d1) / 2.0, -(ox + (w2 - w1) / 2.0)),
        ("TOP", w1, w2, -(ox + (w2 - w1) / 2.0), -(oy + (d2 - d1) / 2.0)),
        ("LFT", d1, d2, -(oy + (d2 - d1) / 2.0), ox - (w2 - w1) / 2.0),
    ]
    .into_iter()
    .map(|(name, wb, wt, du, dv)| Face { name, wb, wt, skew: du, hs: dv.hypot(length) })
    .collect()
}

/// Is the BTM/TOP pair the female (pocket) pair? The larger pair by trapezoid area; a tie
/// goes to BTM/TOP.
fn width_pair_female(f: &[Face]) -> bool {
    let a = |i: usize| (f[i].wb + f[i].wt) / 2.0 * f[i].hs;
    let (wd, dp) = (a(0) + a(2), a(1) + a(3));
    let scale = wd.max(dp).max(1.0);
    (wd - dp).abs() <= 1e-9 * scale || wd > dp
}

pub(crate) fn corner_relief_chain<'a>(std: &'a Standards, end: &Obj) -> Option<&'a Obj> {
    if !truthy(end.get("corner_relief")) {
        return None;
    }
    sub(std.block("elbow"), "cheek_end_relief")
}

fn flange_seam_corner_offsets(end: &Obj, s: f64, allow: f64) -> Option<Vec<(f64, f64)>> {
    let chamfer = num(end, "notch_chamfer_45", 0.0);
    if chamfer <= 0.0 || s <= 0.0 || allow <= 0.0 {
        return None;
    }
    let a = allow;
    let e = a.max(num(end, "seam_setback", 0.0));
    let ch = chamfer.min(a);
    let lean = (a - ch) * num(end, "notch_splay_deg", 0.0).to_radians().tan();
    let mut pts = Vec::new();
    if e > a + 1e-9 {
        pts.push((s, 0.0));
    }
    pts.push((s + lean, ch - a));
    pts.push((s + ch + lean, -a));
    Some(pts)
}

/// Wall and diagonal legs of the relief chain (+x along the connector edge, +y away
/// from it).
fn chain_vecs(c: &Obj) -> ((f64, f64), (f64, f64)) {
    let (wl, wa) = (num(c, "wall_len", 0.0), num(c, "wall_lean_deg", 0.0).to_radians());
    let (dl, da) = (num(c, "diag_len", 0.0), num(c, "diag_deg", 30.0).to_radians());
    ((wl * wa.cos(), wl * wa.sin()), (dl * da.cos(), dl * da.sin()))
}

/// The fully inset relief chain at a panel corner whose slant edge has no seam strip:
/// [E on the slant edge, wall top T, B, F on the flush line].
fn panel_inset_chain(c: &Obj, a_y: f64, y_fold: f64, up: f64, x_edge: &dyn Fn(f64) -> f64, e_pt: Pt, e_dir: (f64, f64), side: f64) -> Option<Vec<Pt>> {
    let ins = c.get("panel_edge_inset").and_then(as_f64)?;
    let hl = num(c, "hinge_len", 0.0);
    if hl <= 0.0 {
        return None;
    }
    let (wl, wa) = (num(c, "wall_len", 0.0), num(c, "wall_lean_deg", 0.0).to_radians());
    let (dl, da) = (num(c, "diag_len", 0.0), num(c, "diag_deg", 30.0).to_radians());
    let wall_h = dl * da.cos() + wl * wa.cos();
    let y_t = y_fold - up * a_y + up * wall_h;
    let t = Pt::new(x_edge(y_t) + side * ins, y_t);
    let b = Pt::new(t.x + side * wl * wa.sin(), t.y - up * wl * wa.cos());
    let f = Pt::new(b.x + side * dl * da.sin(), b.y - up * dl * da.cos());
    let (px, py) = (e_pt.x - t.x, e_pt.y - t.y);
    let (ex, ey) = e_dir;
    let bb = px * ex + py * ey;
    let disc = bb * bb - (px * px + py * py - hl * hl);
    if disc < 0.0 {
        return None;
    }
    let r = disc.sqrt();
    let cands = [-bb - r, -bb + r].map(|tt| Pt::new(e_pt.x + tt * ex, e_pt.y + tt * ey));
    let e = if up * cands[1].y > up * cands[0].y { cands[1] } else { cands[0] };
    Some(vec![e, t, b, f])
}

fn skip_corner(chain: Option<&Obj>, a: f64, cb: f64, s: f64) -> bool {
    a > 0.0 && cb <= 0.0 && s <= 0.0 && chain.is_some_and(|c| c.get("panel_edge_inset").is_some_and(|v| !v.is_null()) && num(c, "hinge_len", 0.0) > 0.0)
}

/// A transition panel's outline, with where the face frame's origin (P1) lands in the
/// blank's frame (the seam map shifts by it).
pub(crate) fn panel_outline_at(f: &Face, wl: f64, wr: f64, a_a: f64, a_b: f64, ea: &Obj, eb: &Obj, chain_a: Option<&Obj>, chain_b: Option<&Obj>) -> Result<(Path, (f64, f64)), String> {
    let (p1, p2) = (Pt::new(0.0, 0.0), Pt::new(f.wb, 0.0));
    let (q1, q2) = (Pt::new(f.skew, f.hs), Pt::new(f.skew + f.wt, f.hs));
    let hs = f.hs;
    let cb_a = if a_a > 0.0 { num(ea, "end_cutback", 0.0) } else { 0.0 };
    let cb_b = if a_b > 0.0 { num(eb, "end_cutback", 0.0) } else { 0.0 };
    let big_ea = a_a.max(num(ea, "seam_setback", 0.0));
    let big_eb = a_b.max(num(eb, "seam_setback", 0.0));
    if big_ea + big_eb > hs - 0.25 {
        return Err(format!("panel {}: slant height {hs:.2}\" too short for the end allowances/setbacks ({big_ea:.2} + {big_eb:.2})", f.name));
    }
    let x_l = |y: f64| p1.x + (q1.x - p1.x) * (y / hs);
    let x_r = |y: f64| p2.x + (q2.x - p2.x) * (y / hs);
    let unit = |a: Pt, b: Pt| {
        let l = a.dist(b);
        ((b.x - a.x) / l, (b.y - a.y) / l)
    };
    let (e_lx, e_ly) = unit(p1, q1);
    let (e_rx, e_ry) = unit(p2, q2);
    let (n_lx, n_ly) = (-e_ly, e_lx);
    let (n_rx, n_ry) = (e_ry, -e_rx);
    let t10 = t10();
    let mut pts: Vec<Pt> = Vec::new();
    let mut add = |p: Pt| {
        if pts.last().is_none_or(|q| p.dist(*q) > 1e-9) {
            pts.push(p);
        }
    };
    let fl_bl = if a_a > 0.0 { flange_seam_corner_offsets(ea, wl, a_a) } else { None };
    let fl_br = if a_a > 0.0 { flange_seam_corner_offsets(ea, wr, a_a) } else { None };
    let fl_tr = if a_b > 0.0 { flange_seam_corner_offsets(eb, wr, a_b) } else { None };
    let fl_tl = if a_b > 0.0 { flange_seam_corner_offsets(eb, wl, a_b) } else { None };
    // drawn corners: an end whose connector draws the corner kind of either of its
    // corners cuts its corners from the drawing (net corner out to the cut edge) in place
    // of the coded chain / flange offsets / taper; a corner with no drawing of its kind
    // on such an end takes the plain taper
    let drawn_corner = |end: &Obj, anchor: Pt, u_in: (f64, f64), n_out: (f64, f64), s: f64, other: f64, allow: f64| -> Vec<Pt> {
        band_points(Some(end), corner_kind(s, other), anchor, u_in, n_out, allow)
            .unwrap_or_else(|| vec![Pt::new(anchor.x + allow * t10 * u_in.0 + allow * n_out.0, anchor.y + allow * t10 * u_in.1 + allow * n_out.1)])
    };
    let draws_end = |end: &Obj, allow: f64| allow > 0.0 && [(wl, wr), (wr, wl)].iter().any(|&(s, o)| band_lines(Some(end), corner_kind(s, o), allow).is_some());
    let (drawn_a, drawn_b) = (draws_end(ea, a_a), draws_end(eb, a_b));
    let bottom_flange = !drawn_a && a_a > 0.0 && (fl_bl.is_some() || fl_br.is_some());
    let top_flange = !drawn_b && a_b > 0.0 && (fl_tr.is_some() || fl_tl.is_some());

    // bottom connector strip
    if drawn_a {
        drawn_corner(ea, p1, (1.0, 0.0), (0.0, -1.0), wl, wr, a_a).into_iter().for_each(&mut add);
        drawn_corner(ea, p2, (-1.0, 0.0), (0.0, -1.0), wr, wl, a_a).into_iter().rev().for_each(&mut add);
        add(p2);
    } else if a_a > 0.0 {
        let (xi_l, xi_r) = (x_l(0.0) + cb_a, x_r(0.0) - cb_a);
        if bottom_flange {
            match &fl_bl {
                Some(o) => o.iter().for_each(|&(dx, dy)| add(Pt::new(dx, dy))),
                None => {
                    add(Pt::new(xi_l, 0.0));
                    add(Pt::new(xi_l + a_a * t10, -a_a));
                }
            }
            match &fl_br {
                Some(o) => o.iter().rev().for_each(|&(dx, dy)| add(Pt::new(f.wb - dx, dy))),
                None => {
                    add(Pt::new(xi_r - a_a * t10, -a_a));
                    add(Pt::new(xi_r, 0.0));
                }
            }
        } else if let (Some(c), true) = (chain_a, cb_a <= 0.0) {
            let ((wx, wy), (dx, dy)) = chain_vecs(c);
            let ic_l = if wl <= 0.0 { panel_inset_chain(c, a_a, 0.0, 1.0, &x_l, p1, (e_lx, e_ly), 1.0) } else { None };
            let ic_r = if wr <= 0.0 { panel_inset_chain(c, a_a, 0.0, 1.0, &x_r, p2, (e_rx, e_ry), -1.0) } else { None };
            match ic_l {
                Some(v) => v.into_iter().for_each(&mut add),
                None => {
                    add(Pt::new(xi_l - wx - dx, -a_a + wy + dy));
                    add(Pt::new(xi_l - wx, -a_a + wy));
                    add(Pt::new(xi_l, -a_a));
                }
            }
            match ic_r {
                Some(v) => v.into_iter().rev().for_each(&mut add),
                None => {
                    add(Pt::new(xi_r, -a_a));
                    add(Pt::new(xi_r + wx, -a_a + wy));
                    add(Pt::new(xi_r + wx + dx, -a_a + wy + dy));
                }
            }
        } else {
            let clip = truthy(ea.get("corner_clip_45"));
            let run_l = if clip && wl <= 0.0 { a_a } else { a_a * t10 };
            let run_r = if clip && wr <= 0.0 { a_a } else { a_a * t10 };
            add(Pt::new(xi_l, 0.0));
            add(Pt::new(xi_l + run_l, -a_a));
            add(Pt::new(xi_r - run_r, -a_a));
            add(Pt::new(xi_r, 0.0));
            add(p2);
        }
    } else {
        add(p1);
        add(p2);
    }
    // right slant edge with its seam strip
    if wr > 0.0 {
        let d_lo = wr * t10 * e_ry;
        let (y0, y1) = (big_ea, hs - big_eb);
        add(Pt::new(x_r(y0), y0));
        add(Pt::new(x_r(y0 + d_lo) + wr * n_rx, y0 + d_lo + wr * n_ry));
        add(Pt::new(x_r(y1 - d_lo) + wr * n_rx, y1 - d_lo + wr * n_ry));
        add(Pt::new(x_r(y1), y1));
    }
    if !top_flange && (drawn_b || !skip_corner(chain_b, a_b, cb_b, wr)) {
        add(q2);
    }
    // top connector strip
    if drawn_b {
        drawn_corner(eb, q2, (-1.0, 0.0), (0.0, 1.0), wr, wl, a_b).into_iter().for_each(&mut add);
        drawn_corner(eb, q1, (1.0, 0.0), (0.0, 1.0), wl, wr, a_b).into_iter().rev().for_each(&mut add);
        add(q1);
    } else if a_b > 0.0 {
        let (xi_r, xi_l) = (x_r(hs) - cb_b, x_l(hs) + cb_b);
        if top_flange {
            match &fl_tr {
                Some(o) => o.iter().for_each(|&(dx, dy)| add(Pt::new(f.skew + f.wt - dx, hs - dy))),
                None => {
                    add(Pt::new(xi_r, hs));
                    add(Pt::new(xi_r - a_b * t10, hs + a_b));
                }
            }
            match &fl_tl {
                Some(o) => o.iter().rev().for_each(|&(dx, dy)| add(Pt::new(f.skew + dx, hs - dy))),
                None => {
                    add(Pt::new(xi_l + a_b * t10, hs + a_b));
                    add(Pt::new(xi_l, hs));
                }
            }
        } else if let (Some(c), true) = (chain_b, cb_b <= 0.0) {
            let ((wx, wy), (dx, dy)) = chain_vecs(c);
            let ic_r = if wr <= 0.0 { panel_inset_chain(c, a_b, hs, -1.0, &x_r, q2, (e_rx, e_ry), -1.0) } else { None };
            let ic_l = if wl <= 0.0 { panel_inset_chain(c, a_b, hs, -1.0, &x_l, q1, (e_lx, e_ly), 1.0) } else { None };
            match ic_r {
                Some(v) => v.into_iter().for_each(&mut add),
                None => {
                    add(Pt::new(xi_r + wx + dx, hs + a_b - wy - dy));
                    add(Pt::new(xi_r + wx, hs + a_b - wy));
                    add(Pt::new(xi_r, hs + a_b));
                }
            }
            match ic_l {
                Some(v) => v.into_iter().rev().for_each(&mut add),
                None => {
                    add(Pt::new(xi_l, hs + a_b));
                    add(Pt::new(xi_l - wx, hs + a_b - wy));
                    add(Pt::new(xi_l - wx - dx, hs + a_b - wy - dy));
                }
            }
        } else {
            let clip = truthy(eb.get("corner_clip_45"));
            let run_r = if clip && wr <= 0.0 { a_b } else { a_b * t10 };
            let run_l = if clip && wl <= 0.0 { a_b } else { a_b * t10 };
            add(Pt::new(xi_r, hs));
            add(Pt::new(xi_r - run_r, hs + a_b));
            add(Pt::new(xi_l + run_l, hs + a_b));
            add(Pt::new(xi_l, hs));
            add(q1);
        }
    } else {
        add(q1);
    }
    // left slant edge with its seam strip
    if wl > 0.0 {
        let d_lo = wl * t10 * e_ly;
        let (y1, y0) = (hs - big_eb, big_ea);
        add(Pt::new(x_l(y1), y1));
        add(Pt::new(x_l(y1 - d_lo) + wl * n_lx, y1 - d_lo + wl * n_ly));
        add(Pt::new(x_l(y0 + d_lo) + wl * n_lx, y0 + d_lo + wl * n_ly));
        add(Pt::new(x_l(y0), y0));
    }
    if !bottom_flange && (drawn_a || !skip_corner(chain_a, a_a, cb_a, wl)) {
        add(p1);
    }
    let n = pts.len();
    let ents = (0..n).map(|i| Line::new(pts[i], pts[(i + 1) % n]).into()).collect();
    let path = Path::new(cut_entities(ents), true);
    let b = path.bbox();
    Ok((path.normalized(), (0.0 - b[0], 0.0 - b[1])))
}

fn end_allow(item: &Item, e: &Obj, key: &str, depth_key: &str) -> Result<f64, String> {
    match item.get(depth_key) {
        None | Some(Value::Null) => Ok(num(e, "allow", 0.0)),
        Some(Value::String(s)) if s.is_empty() => Ok(num(e, "allow", 0.0)),
        Some(v) => {
            let d = as_f64(v).ok_or_else(|| format!("flange depth {v} is not a number"))?;
            if d <= 0.0 {
                return Err(format!("flange depth must be positive, got {}", fmt_g(d)));
            }
            Ok(if FLANGE_KEYS.contains(&key) { d } else { num(e, "allow", 0.0) })
        }
    }
}

/// The four panels of a resizing transition.
pub fn transition_rect(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let need = |k: &str| item_num(item, k).ok_or_else(|| format!("no {k} was given - this fitting needs its {k} (in inches)"));
    let (w1, d1, length) = (need("width")?, need("depth")?, need("length")?);
    let w2 = item_num(item, "width2").filter(|v| *v != 0.0).unwrap_or(w1);
    let d2 = item_num(item, "depth2").filter(|v| *v != 0.0).unwrap_or(d1);
    let ox = item_num(item, "offset_x").unwrap_or(0.0);
    let oy = item_num(item, "offset_y").unwrap_or(0.0);
    if w1.min(d1).min(w2).min(d2) <= 0.0 || length <= 0.0 {
        return Err("transition needs positive sizes and length".into());
    }
    let seam_key = item_str(item, "seam", "pittsburgh");
    let seam = std.seam(seam_key)?;
    if !seam.get("forms_corner").map(|v| truthy(Some(v))).unwrap_or(true) {
        return Err(format!("seam '{seam_key}' cannot form the transition corners"));
    }
    let (pocket, tab) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let (ka, kb) = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    let a_a = end_allow(item, ea, ka, "end_a_flange")?;
    let a_b = end_allow(item, eb, kb, "end_b_flange")?;
    let (chain_a, chain_b) = (corner_relief_chain(std, ea), corner_relief_chain(std, eb));
    let pure_offset = (w1 - w2).abs() < 1e-9 && (d1 - d2).abs() < 1e-9 && ((ox.abs() > 1e-9) != (oy.abs() > 1e-9));
    let requested = item.get("piece_construction").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let land = std.cam().get("broke_panels").and_then(Value::as_object).map(|b| num(b, "landing", 3.25)).unwrap_or(3.25);
    let construction = if !requested.is_empty() {
        requested
    } else if pure_offset && length > 2.0 * land + 1e-9 {
        "panels_cheeks"
    } else {
        "four_piece"
    };
    match construction {
        "four_piece" => {}
        "panels_cheeks" => {
            if !pure_offset {
                return Err("piece_construction 'panels_cheeks' is the single-axis OFFSET construction (w1==w2, d1==d2, one of offset_x/offset_y) - this item resizes; use 'four_piece'".into());
            }
            return panels_cheeks(item, std, w1, d1, ox, oy, length, a_a, a_b, (ka, kb));
        }
        "four_panel_pitts" => {
            let fs = faces(w1, d1, w2, d2, ox, oy, length);
            return four_panel_pitts(item, std, &fs, seam, pocket, tab, ea, eb, a_a, a_b, [w1, d1, w2, d2, ox, oy, length]);
        }
        "two_piece_u_str" => {
            return crate::patterns::boots::boot_straight_collar(item, std, seam, pocket, tab, ea, eb, a_a, a_b);
        }
        "two_piece_u" | "two_piece_u_scoop" => {
            let oy = (d2 - d1) / 2.0;
            let fs = faces(w1, d1, w2, d2, ox, oy, length);
            return crate::patterns::boots::two_piece_u(item, std, &fs, seam, pocket, tab, (ea, eb), a_a, a_b, [w1, d1, w2, d2, ox, oy, length], (chain_a, chain_b), construction == "two_piece_u_scoop");
        }
        "wrap_breaks" => {
            let fs = faces(w1, d1, w2, d2, ox, oy, length);
            return wrap_breaks(item, std, &fs, seam, pocket, tab, (ea, eb), (ka, kb), a_a, a_b, [w1, d1, w2, d2, ox, oy, length]);
        }
        c => {
            return Err(format!(
                "transition_rect: unknown piece_construction '{c}'; have 'four_piece', 'four_panel_pitts', 'two_piece_u', 'two_piece_u_scoop', 'two_piece_u_str', 'wrap_breaks', 'panels_cheeks'"
            ));
        }
    }
    let fs = faces(w1, d1, w2, d2, ox, oy, length);
    let wd_female = width_pair_female(&fs);
    let mut res = PatternResult::new("transition_rect");
    let mut genders = Vec::new();
    for f in &fs {
        let female = matches!(f.name, "BTM" | "TOP") == wd_female;
        let strip = if female { pocket } else { tab };
        let (outline, origin) = panel_outline_at(f, strip, strip, a_a, a_b, ea, eb, chain_a, chain_b)?;
        let mut b = Blank::new(f.name, outline);
        b.set("panel", f.name);
        b.set_f64("slant_height", (f.hs * 1e4).round() / 1e4);
        b.set_f64("girth", f.wb);
        b.set_f64("height", f.hs + a_a + a_b);
        b.set("seam_gender", if female { "female" } else { "male" });
        b.set_f64("seam_allow_each_edge", (strip * 1e4).round() / 1e4);
        let kind = crate::seam_map::role_kind(seam, if female { 'a' } else { 'b' }, seam_key);
        b.set("seam_edges", Value::Array(crate::seam_map::slant_seam_edges((f.name, f.wb, f.wt, f.skew, f.hs), kind, seam_key, strip, origin, None, None)?));
        genders.push(format!("{}={}", f.name, if female { "female" } else { "male" }));
        res.blanks.push(b);
    }
    res.joints = crate::seam_map::ring_joints(&mut res.blanks, seam_key)?;
    let kind = if (w1 - w2).abs() < 1e-9 && (d1 - d2).abs() < 1e-9 && (ox.abs() > 1e-9 || oy.abs() > 1e-9) { "Offset" } else { "Transition" };
    res.kind = kind.to_string();
    res.notes.push(format!(
        "{kind}: {}x{} -> {}x{}{} over {}\" - 4 panels, corner seams ({}: {}; opposite panels match, larger pair female)",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        if ox != 0.0 || oy != 0.0 { format!(", offset ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() },
        fmt_g(length),
        text(seam, "label", ""),
        genders.join("/")
    ));
    res.warnings.push("transition corner/taper details are inferred from the straight-duct rules - VERIFY the first cut article".into());
    res.warnings.push("seam handedness is per PANEL: the larger opposite pair carries the pocket on BOTH edges, the smaller pair the tab. This MOVES the slant cut line versus a left-pocket/right-tab scheme, and the pocket/tab values are still VERIFY placeholders - check one real transition against a real cut part before cutting production metal".into());
    res.warnings.push("VERIFY: 'larger pair' is measured here as panel trapezoid area (mean edge x slant height) - an inference; confirm it matches your shop practice".into());
    for (e, a) in [(ea, a_a), (eb, a_b)] {
        res.warnings.extend(flange_seam_verify_warning(e, a, pocket, tab));
    }
    res.construction = Some("four_piece".into());
    Ok(res)
}

/// The fitting descriptor's construction pick for a transition: a construction the
/// item asks for by name is checked against where it applies; with none, a single-axis
/// An offset built as panels + cheeks that is too steep for its length: the largest
/// offset that cuts at this length and the shortest length that cuts this offset
/// (`None` when the offset is not the reason).
fn offset_refusal(item: &Item, std: &Standards) -> Option<String> {
    let ox = item_num(item, "offset_x").unwrap_or(0.0);
    let oy = item_num(item, "offset_y").unwrap_or(0.0);
    let l = item_num(item, "length").unwrap_or(0.0);
    let (key, off) = if ox.abs() >= oy.abs() { ("offset_x", ox) } else { ("offset_y", oy) };
    if off.abs() <= 1.0 || l <= 0.0 {
        return None;
    }
    let cuts = |it: &Item| transition_rect(it, std).is_ok_and(|r| r.blanks.iter().all(|b| first_defect(&b.outline).is_none()));
    let clean_off = |o: f64| {
        let mut it = item.clone();
        it.insert(key.into(), crate::job::num_value(o));
        cuts(&it)
    };
    let clean_len = |n: f64| {
        let mut it = item.clone();
        it.insert("length".into(), crate::job::num_value(n));
        cuts(&it)
    };
    let sgn = if off > 0.0 { 1.0 } else { -1.0 };
    let lim = clean_edge(&clean_off, sgn, off);
    let need = clean_edge(&clean_len, l + 4.0 * off.abs(), l);
    let ins = length_inset(item, std);
    let mut ways = Vec::new();
    if let Some(lim) = lim.filter(|v| v.abs() < off.abs()) {
        ways.push(format!("the largest offset these panels cut at {} long is {}", fmt_typed(l + ins), shop_inches(lim.abs())));
    }
    if let Some(need) = need.filter(|v| *v > l) {
        ways.push(format!("this offset needs at least {} of length", shop_inches(need + ins)));
    }
    if ways.is_empty() {
        return None;
    }
    let name = item_str(item, "name", "TRANS");
    let said = fmt_typed(off.abs());
    Some(format!(
        "{name}: {} {said} offset over {} is too steep for an offset built as panels and cheeks - the cheek's slant runs into its own end cut-backs and the cut crosses itself; {}",
        a_an(&said),
        fmt_typed(l + ins),
        ways.join(" or ")
    ))
}

/// The transition as a job item. Its fitting descriptor (`fitting_id`, the transition's
/// own by default; `fittings`) decides how many pieces it is cut in: the inputs are read
/// and its constraints checked, a boot learns whether its three-sided blank fits the
/// stock, the construction is picked (or the one asked for checked), and the engine's
/// pieces must be the count and shapes the descriptor says. The descriptor's warnings
/// join the item's.
pub fn transition_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    use crate::fittings;
    let name = item.get("name").map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
    let fid = item.get("fitting_id").filter(|v| truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "transition_rect".into());
    let refuse = |e: String| JobError::new(format!("{name}: {e}"));
    let desc = fittings::load(&fid).ok();
    // the boot's size gate: the descriptor states the rule, only the engine can say
    // whether the U blank fits
    let mut stock: Option<(bool, Value)> = None;
    if let Some(d) = &desc
        && d["inputs"].as_array().into_iter().flatten().any(|i| i["key"] == "boot_blank_fits_stock")
    {
        stock = Some(crate::patterns::boots::boot_blank_fits_stock(item, std).unwrap_or((false, json!({"probe": "failed"}))));
    }
    let mut item = item.clone();
    let mut con: Option<Map<String, Value>> = None;
    if let Some(d) = &desc {
        let mut values = fittings::input_values(d, &item).map_err(refuse)?;
        let bad = fittings::check_constraints(d, &values).map_err(refuse)?;
        if !bad.is_empty() {
            return Err(refuse(bad.join("; ")));
        }
        if let Some((fits, _)) = &stock {
            values.insert("boot_blank_fits_stock".into(), json!(if *fits { 1 } else { 0 }));
        }
        let asked = item.get("piece_construction").filter(|v| truthy(Some(v))).map(crate::pipeline::py_str);
        let c = fittings::pick_construction(d, &values, asked.as_deref()).map_err(refuse)?;
        item.insert("piece_construction".into(), c["id"].clone());
        con = Some(c);
    }
    let item = &item;
    let mut res = transition_rect(item, std).map_err(refuse)?;
    if let (Some(d), Some(c)) = (&desc, &con) {
        let (did, cid) = (d["id"].as_str().unwrap_or(""), c["id"].as_str().unwrap_or(""));
        let want: Vec<Value> = c["piece_shapes"].as_array().cloned().unwrap_or_default();
        if Some(res.blanks.len() as f64) != c["pieces"].as_f64() {
            return Err(refuse(format!("descriptor {did}/{cid} says {} pieces but the engine built {}", crate::pipeline::py_str(&c["pieces"]), res.blanks.len())));
        }
        let got: Vec<Value> = res.blanks.iter().map(|b| b.meta.get("piece_shape").cloned().unwrap_or(json!("flat"))).collect();
        if got != want {
            let repr = |xs: &[Value]| crate::patterns::face_split::py_repr(&Value::Array(xs.to_vec()));
            return Err(refuse(format!("descriptor {did}/{cid} says piece shapes {} but the engine built {}", repr(&want), repr(&got))));
        }
        res.notes.push(format!("construction: {did}/{cid} - {}", c.get("label").map(crate::pipeline::py_str).unwrap_or_default()));
        // a fall back to four pieces is never silent - the shop's default was two
        if let Some((false, detail)) = &stock
            && cid != "two_piece_u"
        {
            let tuple = |v: &Value| match v.as_array() {
                Some(a) => format!("({})", a.iter().map(|x| crate::pyjson::float_repr(x.as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(", ")),
                None => "None".into(),
            };
            res.notes.push(format!(
                "four pieces because the U blank {} does not fit usable stock {} (rotation {}) - stock rule",
                tuple(&detail["u_blank"]),
                tuple(&detail["usable"]),
                if truthy(detail.get("rotation_allowed")) { "on" } else { "off" }
            ));
        }
        let values = fittings::input_values(d, item).map_err(refuse)?;
        res.warnings.extend(fittings::warnings_for(d, &values).map_err(refuse)?);
    }
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if item.get("piece_construction").and_then(Value::as_str) == Some("panels_cheeks")
        && res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
        && let Some(msg) = offset_refusal(item, std)
    {
        return Err(JobError::new(msg));
    }
    let mark = item.get("name").and_then(Value::as_str).unwrap_or("TRANS").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}

// ---------------------------------------------------------------------------
// Wrap with breaks: two combined-panel wraps (BTM+RGT, TOP+LFT), each folded on the
// brake through a notched break; pocket leading, tab trailing on both. A lip
// (`wrap_lip_lead` / `wrap_lip_trail` {depth, direction}) is a flat extension on a free
// end of either wrap.
// ---------------------------------------------------------------------------

/// The fold-relief notch numbers where a lip meets its tapered panel.
struct WrapFold {
    cutback: f64,
    depth: f64,
    mouth: f64,
    splay_deg: f64,
}

fn wrap_fold_spec(std: &Standards) -> WrapFold {
    let fold = std.cam().get("wrap_fold_notch").and_then(Value::as_object);
    let get = |k: &str, d: f64| fold.map_or(d, |f| num(f, k, d));
    WrapFold {
        cutback: get("cutback", 2.0),
        depth: get("depth", 0.3125),
        mouth: get("mouth", 1.25),
        splay_deg: std.cam_num("taper_deg", crate::notch::TAPER_DEG_DEFAULT),
    }
}

type V2 = (f64, f64);

/// Cutback + fold-relief notch walking from a plain corner along a flat lip edge (`u`,
/// outward normal `n`), leaving on the next (sloped) edge (`u_next`, `n_next`).
fn fold_notch_run(corner: Pt, u: V2, n: V2, u_next: V2, n_next: V2, fold: &WrapFold) -> Result<[Pt; 5], String> {
    let (c, depth, mouth) = (fold.cutback, fold.depth, fold.mouth);
    let half = depth * fold.splay_deg.to_radians().tan();
    let flat = mouth - 2.0 * half;
    if flat < 0.0 {
        return Err(format!("wrap fold notch: mouth {} too narrow for depth {} at this splay", fmt_g(mouth), fmt_g(depth)));
    }
    let p0 = Pt::new(corner.x + c * u.0, corner.y + c * u.1);
    let p1 = Pt::new(p0.x + half * u.0 + depth * n.0, p0.y + half * u.1 + depth * n.1);
    let p2 = Pt::new(p1.x + flat * u.0, p1.y + flat * u.1);
    let p3 = Pt::new(p2.x + half * u.0 - depth * n.0, p2.y + half * u.1 - depth * n.1);
    let p4 = Pt::new(p3.x + half * u_next.0 + depth * n_next.0, p3.y + half * u_next.1 + depth * n_next.1);
    Ok([p0, p1, p2, p3, p4])
}

/// One tapered wrap panel with flat lips on its free ends (x = girth, y = across).
fn tapered_wrap_lip_outline(w_a: f64, w_b: f64, drop: f64, girth: f64, lip_a: f64, lip_b: f64, fold: &WrapFold) -> Result<(Path, Vec<Line>), String> {
    use crate::geometry::py_hypot;
    if girth <= 0.0 || w_a <= 0.0 || w_b <= 0.0 {
        return Err("wrap taper needs a positive girth and widths".into());
    }
    if lip_a < 0.0 || lip_b < 0.0 {
        return Err("lip depth must be >= 0".into());
    }
    let main_run = girth - lip_a - lip_b;
    if main_run <= 0.25 {
        return Err(format!("wrap lips ({}+{}\") leave no room in a girth of {}\"", fmt_g(lip_a), fmt_g(lip_b), fmt_g(girth)));
    }
    let m_bot = drop / main_run;
    let lb = py_hypot(1.0, m_bot);
    let u_main_bot = (1.0 / lb, m_bot / lb);
    let n_main_bot = (u_main_bot.1, -u_main_bot.0);
    let (u_flat, n_flat) = ((1.0, 0.0), (0.0, -1.0));
    let mut pts = vec![Pt::new(0.0, 0.0)];
    if lip_a > 0.0 {
        pts.extend(fold_notch_run(Pt::new(0.0, 0.0), u_flat, n_flat, u_main_bot, n_main_bot, fold)?);
    }
    if lip_b > 0.0 {
        let u_main_r = (-u_main_bot.0, -u_main_bot.1);
        pts.extend(fold_notch_run(Pt::new(girth, drop), (-1.0, 0.0), n_flat, u_main_r, n_main_bot, fold)?.into_iter().rev());
    }
    pts.push(Pt::new(girth, drop));
    pts.push(Pt::new(girth, drop + w_b));
    let (t_a, t_b) = (w_a, drop + w_b);
    let m_top = (t_b - t_a) / main_run;
    let lt = py_hypot(1.0, m_top);
    let u_main_top = (1.0 / lt, m_top / lt);
    let n_main_top = (-u_main_top.1, u_main_top.0);
    let n_flat_top = (0.0, 1.0);
    if lip_b > 0.0 {
        let u_main_top_r = (-u_main_top.0, -u_main_top.1);
        pts.extend(fold_notch_run(Pt::new(girth, t_b), (-1.0, 0.0), n_flat_top, u_main_top_r, n_main_top, fold)?);
    }
    if lip_a > 0.0 {
        pts.extend(fold_notch_run(Pt::new(0.0, t_a), u_flat, n_flat_top, u_main_top, n_main_top, fold)?.into_iter().rev());
    }
    pts.push(Pt::new(0.0, t_a));
    let mut clean: Vec<Pt> = Vec::new();
    for p in pts {
        if clean.last().is_none_or(|q| py_hypot(p.x - q.x, p.y - q.y) > 1e-9) {
            clean.push(p);
        }
    }
    let n = clean.len();
    let path = Path::new((0..n).map(|i| Line::new(clean[i], clean[(i + 1) % n]).into()).collect(), true);
    let mut bends = Vec::new();
    if lip_a > 0.0 {
        bends.push(Line::new(Pt::new(lip_a, 0.0), Pt::new(lip_a, w_a)));
    }
    if lip_b > 0.0 {
        bends.push(Line::new(Pt::new(girth - lip_b, drop), Pt::new(girth - lip_b, drop + w_b)));
    }
    Ok((path, bends))
}

/// The end treatment the wrap's notch pass reads (the transition's own subset of the
/// connector's fields).
fn wrap_edge(std: &Standards, key: &str, allow: f64) -> Result<crate::notch::EdgeTreatment, String> {
    let mut e = crate::notch::EdgeTreatment::from_standards(std, key, None)?;
    e.allow = allow;
    e.corner_clip_45 = truthy(std.end(key)?.get("corner_clip_45"));
    e.corner_square = false;
    e.seam_setback_pocket = 0.0;
    e.seam_setback_tab = 0.0;
    e.notch_depth = 0.0;
    e.free_end_relief = None;
    e.strip_end_taper_deg = 0.0;
    e.free_end_taper_deg = 0.0;
    Ok(e)
}

/// A lip request: (depth, direction).
fn lip_of(item: &Item, key: &str) -> Result<Option<(f64, String)>, String> {
    match item.get(key) {
        Some(Value::Object(o)) if !o.is_empty() => {
            let d = o.get("depth").and_then(as_f64).ok_or_else(|| "no depth was given - this fitting needs its depth (in inches)".to_string())?;
            let dir = o.get("direction").map_or("up".to_string(), crate::pipeline::py_str);
            Ok(Some((d, dir)))
        }
        Some(Value::Null) | None => Ok(None),
        Some(v) if !truthy(Some(v)) => Ok(None),
        Some(_) => Err(format!("{key} must be {{depth, direction}}")),
    }
}

fn wrap_breaks(item: &Item, std: &Standards, fs: &[Face], seam: &Obj, pocket: f64, tab: f64, ends: (&Obj, &Obj), keys: (&str, &str), a_a: f64, a_b: f64, dims: [f64; 7]) -> Result<PatternResult, String> {
    use crate::geometry::py_hypot;
    use crate::patterns::boots::{chain_outline, place_chain};
    let [w1, d1, w2, d2, ox, oy, length] = dims;
    let (ea, eb) = ends;
    let by_name = |n: &str| fs.iter().find(|f| f.name == n).expect("four faces");
    let lead = lip_of(item, "wrap_lip_lead")?;
    let trail = lip_of(item, "wrap_lip_trail")?;
    let mut res = PatternResult::new("transition_rect");
    let mut seamed_wraps = 0;
    for (wrap_name, names) in [("WRAP-BTM-RGT", ["BTM", "RGT"]), ("WRAP-TOP-LFT", ["TOP", "LFT"])] {
        let chain: Vec<&Face> = names.iter().map(|n| by_name(n)).collect();
        let flat = chain.iter().all(|f| f.skew.abs() < 1e-9 && (f.wb - f.wt).abs() < 1e-9 && (f.hs - length).abs() < 1e-6);
        let (outline, bends, girth, path_taken);
        // (left net line, right net line, their outward hints)
        let mut seam_net: Option<SeamNet> = None;
        if flat {
            let mut panels: Vec<f64> = chain.iter().map(|f| f.wb).collect();
            if let Some((d, _)) = &lead {
                panels.insert(0, *d);
            }
            if let Some((d, _)) = &trail {
                panels.push(*d);
            }
            let g = pocket + panels.iter().sum::<f64>() + tab;
            let mut xs = Vec::new();
            let mut x = pocket;
            for p in &panels[..panels.len() - 1] {
                x += p;
                xs.push(x);
            }
            let spec = crate::notch::WrapSpec {
                girth: g,
                height: length + a_a + a_b,
                bend_xs: xs,
                end_a: wrap_edge(std, keys.0, a_a)?,
                end_b: wrap_edge(std, keys.1, a_b)?,
                seam_left: pocket,
                seam_right: tab,
                taper_deg: std.cam_num("taper_deg", crate::notch::TAPER_DEG_DEFAULT),
                nick_depth: crate::notch::NICK_DEPTH_DEFAULT,
                miter_left: 0.0,
                miter_right: 0.0,
                loose_panel: false,
                standing_left: false,
                standing_right: false,
                name: wrap_name.into(),
                meta: Default::default(),
            };
            let b = crate::notch::notched_outline(&spec);
            (outline, bends, girth, path_taken) = (b.outline, b.bend_lines, g, "rect_wrap");
            // the notched_outline frame: x round the girth (pocket strip first), y up
            seam_net = Some(([(pocket, a_a), (pocket, a_a + length)], [(g - tab, a_a), (g - tab, a_a + length)], (-1.0, 0.0), (1.0, 0.0)));
        } else if (lead.is_some() || trail.is_some()) && a_a <= 0.0 && a_b <= 0.0 {
            let placed = place_chain(&chain)?;
            let (p1, p2) = (placed[0].p1, placed[placed.len() - 1].p2);
            let q1 = placed[0].q1;
            let w_a = py_hypot(p2.x - p1.x, p2.y - p1.y);
            let q2 = placed[placed.len() - 1].q2;
            let w_b = py_hypot(q2.x - q1.x, q2.y - q1.y);
            let (ux, uy) = ((p2.x - p1.x) / w_a, (p2.y - p1.y) / w_a);
            let (mut upx, mut upy) = (-uy, ux);
            for pl in &placed[..placed.len() - 1] {
                let mid = pl.p2;
                if ((mid.x - p1.x) * upx + (mid.y - p1.y) * upy).abs() > 1e-6 {
                    return Err(format!(
                        "{wrap_name}: chained faces do not lie in one plane along the connector edge - the tapered lip fast path only covers a straight (unbent) wrap; use the general chain path instead"
                    ));
                }
            }
            let (dx, dy) = (q1.x - p1.x, q1.y - p1.y);
            let drop = dx * ux + dy * uy;
            let mut g = dx * upx + dy * upy;
            if g < 0.0 {
                (upx, upy, g) = (-upx, -upy, -g);
            }
            let _ = (upx, upy);
            if g <= 0.25 {
                return Err(format!("{wrap_name}: degenerate wrap girth"));
            }
            let fold = wrap_fold_spec(std);
            let (o, bl) = tapered_wrap_lip_outline(w_a, w_b, drop, g, lead.as_ref().map_or(0.0, |l| l.0), trail.as_ref().map_or(0.0, |l| l.0), &fold)?;
            (outline, bends, girth, path_taken) = (o, bl, g, "tapered_lip_wrap");
        } else {
            let mut all: Vec<Face> = chain.iter().map(|f| (*f).clone()).collect();
            let lip_face = |name: &'static str, depth: f64, edge_len: f64| -> Result<Face, String> {
                if depth <= 0.0 {
                    return Err(format!("lip depth must be positive, got {}", fmt_g(depth)));
                }
                Ok(Face { name, wb: depth, wt: depth, skew: 0.0, hs: edge_len })
            };
            if let Some((d, _)) = &lead {
                let f0 = chain[0];
                all.insert(0, lip_face("LIP-LEAD", *d, py_hypot(f0.skew, f0.hs))?);
            }
            if let Some((d, _)) = &trail {
                let fl = chain[chain.len() - 1];
                all.push(lip_face("LIP-TRAIL", *d, py_hypot(fl.skew + fl.wt - fl.wb, fl.hs))?);
            }
            let refs: Vec<&Face> = all.iter().collect();
            let placed = place_chain(&refs)?;
            let (o, bl, (dx, dy)) = chain_outline(&placed, pocket, tab, a_a, a_b, ea, eb, None, None)?;
            (outline, bends, girth, path_taken) = (o, bl, all.iter().map(|f| f.wb).sum::<f64>(), "chain");
            let (p0, pn) = (placed[0], placed[placed.len() - 1]);
            seam_net = Some((
                [(p0.p1.x + dx, p0.p1.y + dy), (p0.q1.x + dx, p0.q1.y + dy)],
                [(pn.p2.x + dx, pn.p2.y + dy), (pn.q2.x + dx, pn.q2.y + dy)],
                (-(p0.q1.y - p0.p1.y), p0.q1.x - p0.p1.x),
                (pn.q2.y - pn.p2.y, -(pn.q2.x - pn.p2.x)),
            ));
        }
        let mut b = Blank::new(wrap_name, outline);
        b.set("panels", serde_json::json!(names));
        b.set("bends", bends.len());
        b.bend_lines = bends;
        b.set_f64("girth", crate::nest::py_round(girth, 4));
        b.set("seam_gender", "pocket_lead_tab_trail");
        b.set_f64("seam_allow_lead", crate::nest::py_round(pocket, 4));
        b.set_f64("seam_allow_trail", crate::nest::py_round(tab, 4));
        b.set("construction_path", path_taken);
        let mut lip = serde_json::Map::new();
        for (k, l) in [("lead", &lead), ("trail", &trail)] {
            if let Some((d, dir)) = l {
                lip.insert(k.into(), serde_json::json!({"depth": crate::nest::py_round(*d, 4), "direction": dir}));
            }
        }
        if !lip.is_empty() {
            b.set("lip", Value::Object(lip));
        }
        if let Some((l, r, ol, or)) = seam_net {
            // the tapered lip-panel-lip path cuts no seam strip (its lips are the joint):
            // only the two seamed paths publish edges
            use crate::seam_map::{EdgeOpts, ring_face, role_kind, seam_edge};
            let key = item_str(item, "seam", "pittsburgh");
            b.set("seam_edges", Value::Array(vec![
                seam_edge(wrap_name, "left", role_kind(seam, 'a', key), key, pocket, None, &l, &EdgeOpts { out: Some(ol), face: ring_face(names[0]), ..Default::default() })?,
                seam_edge(wrap_name, "right", role_kind(seam, 'b', key), key, tab, None, &r, &EdgeOpts { out: Some(or), face: ring_face(names[names.len() - 1]), ..Default::default() })?,
            ]));
            seamed_wraps += 1;
        }
        res.blanks.push(b);
    }
    if seamed_wraps == 2 {
        let key = item_str(item, "seam", "pittsburgh");
        res.joints = crate::seam_map::link(&mut res.blanks, &[crate::seam_map::pair(("WRAP-BTM-RGT", "right"), ("WRAP-TOP-LFT", "left")), crate::seam_map::pair(("WRAP-TOP-LFT", "right"), ("WRAP-BTM-RGT", "left"))], key)?;
    }
    let kind = if (w1 - w2).abs() < 1e-9 && (d1 - d2).abs() < 1e-9 && (ox.abs() > 1e-9 || oy.abs() > 1e-9) { "Offset" } else { "Transition" };
    res.kind = kind.to_string();
    res.notes.push(format!(
        "{kind}: {}x{} -> {}x{}{} over {}\" - wrap w/ breaks: 2 combined-panel wraps (BTM+RGT, TOP+LFT), notched at the break ({}: pocket leading / tab trailing both wraps)",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        if ox != 0.0 || oy != 0.0 { format!(", offset ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() },
        fmt_g(length),
        text(seam, "label", "")
    ));
    if lead.is_some() || trail.is_some() {
        let mut parts = Vec::new();
        for (word, l) in [("lead", &lead), ("trail", &trail)] {
            if let Some((d, dir)) = l {
                parts.push(format!("{word} {}\" {dir}", fmt_g(*d)));
            }
        }
        res.notes.push(format!("WRAP-BTM-RGT lip: {}", parts.join("; ")));
    }
    res.warnings.push("wrap w/ breaks: checked against a real cut part (both contours) to <0.001\". Corner/taper details away from the checked case are still inferred from the straight-duct rules - VERIFY the first cut article on any size this differs substantially from.".into());
    res.warnings.push("handedness (pocket leading / tab trailing, both wraps) is derived from the one checked part, not from a stated rule - confirm before it drives a job whose corners must mate a specific direction.".into());
    res.construction = Some("wrap_breaks".into());
    Ok(res)
}

/// A raw-flange end whose slant edges carry a seam-lock strip: the 45-degree flange
/// corner does not fire there, the generic corner is cut - said in a warning.
pub(crate) fn flange_seam_verify_warning(e: &Obj, allow: f64, pocket: f64, tab: f64) -> Option<String> {
    if allow <= 0.0 || !truthy(e.get("corner_clip_45")) || (pocket <= 0.0 && tab <= 0.0) {
        return None;
    }
    Some(format!(
        "VERIFY: {} end meets a {} seam strip on this transition's slant edges - the corner_clip_45 45-degree clip (flange-corner rule) does NOT fire here (no reference for a flange corner AT a seam strip); this falls through to the generic a*tan(taper_deg) corner every other plain-allowance end uses when unmeasured. No matching cut part has been found for this corner. First-article this corner before cutting production metal.",
        text(e, "label", ""),
        if pocket > 0.0 { "pocket" } else { "tab" }
    ))
}
