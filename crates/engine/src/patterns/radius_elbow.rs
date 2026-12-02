//! Rectangular radius elbow: two cheeks + throat and heel wrappers.
//!
//! Two constructions, picked by the seam:
//!
//! * SEAMED (a seam with allowances): the cheeks carry the male tab (`allow_b`) on both
//!   arcs - heel cut at heel radius + tab, throat at throat radius - tab - returning to
//!   the net radius through a taper near each connector plane; the wrappers carry the
//!   female pocket (`allow_a`) on both long edges. The tab's net touchdown sits
//!   `elbow.seam_tab_net_overhang` outside each plane (clamped to the taper run), and an
//!   end that cuts a drive-corner relief chain (`ends.<key>.corner_relief`) takes
//!   `elbow.cheek_end_relief` on the cheek corners, returns its tab at the chain's taper,
//!   and cuts the chain on the wrapper corners. `fit_params.wrapper_breaks` brakes the
//!   wrappers instead of rolling them (V-notched at every break, like straight duct).
//! * WELD / LAP (no seam allowance): net annular-sector cheeks with square end
//!   extensions; wrappers with `elbow.wrapper_lap` along one long edge and end tabs
//!   leaning `elbow.wrapper_end_relief_deg`.
//!
//! Arc stretch-outs use the standards' arc constant. Pieces: CHK1, CHK2 (identical),
//! THRT (none on a square throat), HEEL. Cheeks are walked clockwise (heel arc as a
//! swapped-angle arc) and moved so their box starts at the origin.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Entity, Line, Path, Pt, cut_entities};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str};
use crate::notch::{EdgeTreatment, WrapSpec, notched_outline, relief3_of};
use crate::notch_designer::{band_lines, band_points, corner_kind, wrapper_end};
use crate::outline_check::first_defect;
use crate::pipeline::{ItemOutput, a_an, clean_edge, expand_qty, fmt_typed};
use crate::standards::{Obj, Standards, as_f64, num, sub, text, truthy};
use serde_json::Value;

const FLANGE_KEYS: [&str; 2] = ["flange_out", "flange_in"];

pub(crate) fn flange_depth(item: &Item, key: &str) -> Result<Option<f64>, String> {
    match item.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => {
            let f = as_f64(v).ok_or_else(|| format!("flange depth {v} is not a number"))?;
            if f <= 0.0 {
                return Err(format!("flange depth must be positive, got {}", fmt_g(f)));
            }
            Ok(Some(f))
        }
    }
}

pub(crate) fn end_allow(e: &Obj, key: &str, depth: Option<f64>) -> f64 {
    match depth {
        Some(d) if FLANGE_KEYS.contains(&key) => d,
        _ => num(e, "allow", 0.0),
    }
}

/// The two far corners of a plain connector flap running radially from `rt` to `rh`,
/// held `near` off the touchdown line and sticking out `allow` (clip = the 45 degree
/// corner clip at both far corners).
fn flap_mids(rh: f64, rt: f64, near: f64, allow: f64, clip: bool) -> Result<[(f64, f64); 2], String> {
    if !clip {
        return Ok([(rh, near + allow), (rt, near + allow)]);
    }
    if rh - rt <= 2.0 * allow + 1e-9 {
        return Err(format!(
            "cheek radial span {}\" too narrow for a {}\" flange corner clip on both sides (needs > {}\")",
            fmt_g(rh - rt),
            fmt_g(allow),
            fmt_g(2.0 * allow)
        ));
    }
    Ok([(rh - allow, near + allow), (rt + allow, near + allow)])
}

/// (along the radial, beyond the plane) frame of end A (the +x axis, extension below) or
/// end B (the theta radial, extension beyond).
fn frame(end: char, theta_deg: f64) -> (Pt, Pt) {
    if end == 'A' {
        (Pt::new(1.0, 0.0), Pt::new(0.0, -1.0))
    } else {
        let th = theta_deg.to_radians();
        (Pt::new(th.cos(), th.sin()), Pt::new(-th.sin(), th.cos()))
    }
}

fn at(u: Pt, n: Pt, r: f64, q: f64) -> Pt {
    Pt::new(r * u.x + q * n.x, r * u.y + q * n.y)
}

/// A shop-drawn corner (`ends.<key>.corner_designer`) in a cheek's end-local frame:
/// from (r0, q0), where the coded corner starts, with +x along the end edge toward `dr`
/// (+1 / -1 in r) and +y beyond the connector plane. `None` = cut the coded corner.
fn drawn_rq(end: Option<&Obj>, kind: &str, r0: f64, q0: f64, dr: f64, depth: f64) -> Option<Vec<(f64, f64)>> {
    let loc = band_lines(end, kind, depth)?;
    Some(loc.into_iter().map(|(x, y)| (r0 + dr * x, q0 + y)).collect())
}

/// (heel corner, throat corner) drawn from the plane outward: the start point, the drawn
/// corner (or the square one at `q_far`), the other drawn corner reversed, the end point.
fn drawn_edge(u: Pt, n: Pt, start: (f64, f64), dh: Option<Vec<(f64, f64)>>, dt: Option<Vec<(f64, f64)>>, far_h: (f64, f64), far_t: (f64, f64), end: (f64, f64)) -> Vec<Pt> {
    let mut seq = vec![at(u, n, start.0, start.1)];
    match dh {
        Some(d) => seq.extend(d.iter().map(|&(r, q)| at(u, n, r, q))),
        None => seq.push(at(u, n, far_h.0, far_h.1)),
    }
    match dt {
        Some(d) => seq.extend(d.iter().rev().map(|&(r, q)| at(u, n, r, q))),
        None => seq.push(at(u, n, far_t.0, far_t.1)),
    }
    seq.push(at(u, n, end.0, end.1));
    seq
}

fn end_edge_pts(rt: f64, rh: f64, theta: f64, allow: f64, end: char, clip: bool, end_dict: Option<&Obj>) -> Result<Vec<Pt>, String> {
    let (u, n) = frame(end, theta);
    let dh = if allow > 0.0 { drawn_rq(end_dict, "plain", rh, 0.0, -1.0, allow) } else { None };
    let dt = if allow > 0.0 { drawn_rq(end_dict, "plain", rt, 0.0, 1.0, allow) } else { None };
    let seq = if dh.is_some() || dt.is_some() {
        drawn_edge(u, n, (rh, 0.0), dh, dt, (rh, allow), (rt, allow), (rt, 0.0))
    } else if allow <= 0.0 {
        vec![at(u, n, rh, 0.0), at(u, n, rt, 0.0)]
    } else {
        let [(r1, q1), (r2, q2)] = flap_mids(rh, rt, 0.0, allow, clip)?;
        vec![at(u, n, rh, 0.0), at(u, n, r1, q1), at(u, n, r2, q2), at(u, n, rt, 0.0)]
    };
    Ok(if end == 'A' { seq } else { seq.into_iter().rev().collect() })
}

/// tan of the taper an end with a relief chain returns its seam tab at.
fn chain_taper_t(chain: Option<&Obj>, end: &Obj) -> Option<f64> {
    for src in [sub(end, "corner_relief"), chain] {
        if let Some(s) = src
            && let Some(t) = s.get("taper_deg").and_then(as_f64)
        {
            return Some(t.to_radians().tan());
        }
    }
    None
}

/// One curved cheek edge carrying the male tab, built A->B; `reverse` walks it B->A
/// (the heel side of the clockwise loop) with swapped-angle arcs.
pub(crate) fn seam_edge_ents(
    r_net: f64,
    r_cut: f64,
    theta: f64,
    hold_a: f64,
    hold_b: f64,
    taper_t: f64,
    reverse: bool,
    ov_a: f64,
    ov_b: f64,
    taper_a: Option<f64>,
    taper_b: Option<f64>,
) -> Result<Vec<Entity>, String> {
    let tab = (r_cut - r_net).abs();
    let run_a = tab * taper_a.unwrap_or(taper_t);
    let run_b = tab * taper_b.unwrap_or(taper_t);
    let ov_a = if hold_a > 1e-12 { 0.0 } else { ov_a.min(run_a) };
    let ov_b = if hold_b > 1e-12 { 0.0 } else { ov_b.min(run_b) };
    let ins_a = hold_a + run_a - ov_a;
    let ins_b = hold_b + run_b - ov_b;
    let da = (ins_a / r_cut).to_degrees();
    let db = (ins_b / r_cut).to_degrees();
    let ha = (hold_a / r_net).to_degrees();
    let hb = (hold_b / r_net).to_degrees();
    if da + db >= theta - 1e-9 {
        return Err(format!("turn angle {} deg too small for the seam-tab terminations (needs > {:.2} deg)", fmt_g(theta), da + db));
    }
    let p = |r: f64, deg: f64| {
        let a = deg.to_radians();
        Pt::new(r * a.cos(), r * a.sin())
    };
    let net_touch = |end: char, ov: f64| {
        if end == 'A' {
            Pt::new(r_net, -ov)
        } else {
            let (u, n) = frame('B', theta);
            at(u, n, r_net, ov)
        }
    };
    let c = Pt::new(0.0, 0.0);
    let mut ents: Vec<Entity> = Vec::new();
    if ha > 1e-12 {
        ents.push(Arc::new(c, r_net, 0.0, ha).into());
        ents.push(Line::new(p(r_net, ha), p(r_cut, da)).into());
    } else {
        ents.push(Line::new(net_touch('A', ov_a), p(r_cut, da)).into());
    }
    ents.push(Arc::new(c, r_cut, da, theta - db).into());
    if hb > 1e-12 {
        ents.push(Line::new(p(r_cut, theta - db), p(r_net, theta - hb)).into());
        ents.push(Arc::new(c, r_net, theta - hb, theta).into());
    } else {
        ents.push(Line::new(p(r_cut, theta - db), net_touch('B', ov_b)).into());
    }
    if !reverse {
        return Ok(ents);
    }
    Ok(ents.iter().rev().map(Entity::reversed).collect())
}

fn lines(seq: &[Pt], ents: &mut Vec<Entity>) {
    for w in seq.windows(2) {
        ents.push(Line::new(w[0], w[1]).into());
    }
}

fn cheek_outline_lap(rt: f64, rh: f64, theta: f64, a_a: f64, a_b: f64, clip_a: bool, clip_b: bool, end_a: Option<&Obj>, end_b: Option<&Obj>) -> Result<Path, String> {
    let mut ents = Vec::new();
    lines(&end_edge_pts(rt, rh, theta, a_a, 'A', clip_a, end_a)?, &mut ents);
    if rt > 0.0 {
        ents.push(Arc::new(Pt::new(0.0, 0.0), rt, 0.0, theta).into());
    }
    lines(&end_edge_pts(rt, rh, theta, a_b, 'B', clip_b, end_b)?, &mut ents);
    ents.push(Arc::new(Pt::new(0.0, 0.0), rh, theta, 0.0).into());
    Ok(Path::new(cut_entities(ents), true).normalized())
}

/// The seamed cheek's end edge, heel net touchdown to throat net touchdown: a square
/// extension of `allow`, or the relief chain (wall + diagonal at each corner).
fn end_edge_seamed(rt: f64, rh: f64, theta: f64, allow: f64, end: char, ov: f64, chain: Option<&Obj>, clip: bool, end_dict: Option<&Obj>) -> Result<Vec<Pt>, String> {
    let (u, n) = frame(end, theta);
    let t_ov = if rt > 1e-9 { ov } else { 0.0 };
    // a shop-drawn male corner (the cheek carries the tab) from each touchdown to the cut edge
    let depth = match chain {
        Some(ch) => num(ch, "wall_len", 0.0) * num(ch, "wall_lean_deg", 0.0).to_radians().cos() + num(ch, "diag_len", 0.0) * num(ch, "diag_deg", 30.0).to_radians().cos(),
        None => allow,
    };
    let dh = if depth > 0.0 { drawn_rq(end_dict, "male", rh, ov, -1.0, depth) } else { None };
    let dt = if depth > 0.0 { drawn_rq(end_dict, "male", rt, t_ov, 1.0, depth + ov - t_ov) } else { None };
    let seq = if dh.is_some() || dt.is_some() {
        drawn_edge(u, n, (rh, ov), dh, dt, (rh, ov + depth), (rt, ov + depth), (rt, t_ov))
    } else if let Some(ch) = chain {
        let wl = num(ch, "wall_len", 0.0);
        let wa = num(ch, "wall_lean_deg", 0.0).to_radians();
        let dl = num(ch, "diag_len", 0.0);
        let da = num(ch, "diag_deg", 30.0).to_radians();
        let (wdx, wdy) = (wl * wa.sin(), wl * wa.cos());
        let (ddx, ddy) = (dl * da.sin(), dl * da.cos());
        vec![
            at(u, n, rh, ov),
            at(u, n, rh - wdx, ov + wdy),
            at(u, n, rh - wdx - ddx, ov + wdy + ddy),
            at(u, n, rt + wdx + ddx, ov + wdy + ddy),
            at(u, n, rt + wdx, ov + wdy),
            at(u, n, rt, t_ov),
        ]
    } else if allow > 0.0 {
        let [(r1, q1), (r2, q2)] = flap_mids(rh, rt, ov, allow, clip)?;
        vec![at(u, n, rh, ov), at(u, n, r1, q1), at(u, n, r2, q2), at(u, n, rt, t_ov)]
    } else {
        vec![at(u, n, rh, ov), at(u, n, rt, t_ov)]
    };
    Ok(if end == 'A' { seq } else { seq.into_iter().rev().collect() })
}

fn cheek_outline_seamed(
    rt: f64,
    rh: f64,
    theta: f64,
    tab: f64,
    a_a: f64,
    a_b: f64,
    ea: &Obj,
    eb: &Obj,
    taper_t: f64,
    ov: f64,
    chain: Option<&Obj>,
    clip_a: bool,
    clip_b: bool,
    taper_a: Option<f64>,
    taper_b: Option<f64>,
) -> Result<Path, String> {
    let hold_a = (num(ea, "seam_setback", 0.0) - a_a).max(0.0);
    let hold_b = (num(eb, "seam_setback", 0.0) - a_b).max(0.0);
    if rt > 0.0 && rt - tab <= 1e-6 {
        return Err(format!("throat radius {} too small for the {}\" seam tab", fmt_g(rt), fmt_g(tab)));
    }
    let ov_a = if hold_a > 1e-12 { 0.0 } else { ov };
    let ov_b = if hold_b > 1e-12 { 0.0 } else { ov };
    let chain_a = chain.filter(|_| truthy(ea.get("corner_relief")));
    let chain_b = chain.filter(|_| truthy(eb.get("corner_relief")));
    let mut ents = Vec::new();
    let pa = end_edge_seamed(rt, rh, theta, a_a, 'A', ov_a, chain_a, clip_a && chain_a.is_none(), Some(ea))?;
    let pb = end_edge_seamed(rt, rh, theta, a_b, 'B', ov_b, chain_b, clip_b && chain_b.is_none(), Some(eb))?;
    lines(&pa, &mut ents);
    if rt > 0.0 {
        ents.extend(seam_edge_ents(rt, rt - tab, theta, hold_a, hold_b, taper_t, false, ov_a, ov_b, taper_a, taper_b)?);
    }
    lines(&pb, &mut ents);
    ents.extend(seam_edge_ents(rh, rh + tab, theta, hold_a, hold_b, taper_t, true, ov_a, ov_b, taper_a, taper_b)?);
    Ok(Path::new(cut_entities(ents), true).normalized())
}

pub(crate) fn wrapper_outline_lap(
    length: f64,
    depth: f64,
    lap: f64,
    a_a: f64,
    a_b: f64,
    relief_deg: f64,
    clip_a: bool,
    clip_b: bool,
    end_a: Option<&Obj>,
    end_b: Option<&Obj>,
) -> Result<Path, String> {
    let t = relief_deg.to_radians().tan();
    let kl = corner_kind(lap, 0.0);
    let bp = |end: Option<&Obj>, kind: &str, x: f64, y: f64, uy: f64, nx: f64, a: f64| if a > 0.0 { band_points(end, kind, Pt::new(x, y), (0.0, uy), (nx, 0.0), a) } else { None };
    let da_l = bp(end_a, kl, 0.0, 0.0, 1.0, -1.0, a_a);
    let da_t = bp(end_a, "plain", 0.0, depth, -1.0, -1.0, a_a);
    let db_l = bp(end_b, kl, length, 0.0, 1.0, 1.0, a_b);
    let db_t = bp(end_b, "plain", length, depth, -1.0, 1.0, a_b);
    if da_l.is_some() || da_t.is_some() || db_l.is_some() || db_t.is_some() {
        // a shop-drawn corner (ends.<key>.corner_designer) on the end tabs
        let mut pts = vec![Pt::new(0.0, 0.0)];
        if a_a > 0.0 {
            match da_l {
                Some(d) => pts.extend(d),
                None => pts.push(Pt::new(-a_a, a_a * t)),
            }
            match da_t {
                Some(d) => pts.extend(d.into_iter().rev()),
                None => pts.push(Pt::new(-a_a, depth)),
            }
        }
        pts.extend([Pt::new(0.0, depth), Pt::new(length, depth)]);
        if a_b > 0.0 {
            match db_t {
                Some(d) => pts.extend(d),
                None => pts.push(Pt::new(length + a_b, depth)),
            }
            match db_l {
                Some(d) => pts.extend(d.into_iter().rev()),
                None => pts.push(Pt::new(length + a_b, a_b * t)),
            }
        }
        pts.push(Pt::new(length, 0.0));
        if lap > 0.0 {
            pts.extend([Pt::new(length, -lap), Pt::new(0.0, -lap)]);
        }
        return Ok(Path::polygon(&pts).normalized());
    }
    let mut pts = vec![Pt::new(0.0, 0.0)];
    if a_a > 0.0 {
        let top_a = if clip_a { depth - a_a } else { depth };
        if clip_a && top_a <= a_a * t + 1e-9 {
            return Err(format!("wrapper depth {}\" too short for a {}\" flange corner clip at end A", fmt_g(depth), fmt_g(a_a)));
        }
        pts.extend([Pt::new(-a_a, a_a * t), Pt::new(-a_a, top_a)]);
    }
    pts.extend([Pt::new(0.0, depth), Pt::new(length, depth)]);
    if a_b > 0.0 {
        let top_b = if clip_b { depth - a_b } else { depth };
        if clip_b && top_b <= a_b * t + 1e-9 {
            return Err(format!("wrapper depth {}\" too short for a {}\" flange corner clip at end B", fmt_g(depth), fmt_g(a_b)));
        }
        pts.extend([Pt::new(length + a_b, top_b), Pt::new(length + a_b, a_b * t)]);
    }
    pts.push(Pt::new(length, 0.0));
    if lap > 0.0 {
        pts.extend([Pt::new(length, -lap), Pt::new(0.0, -lap)]);
    }
    Ok(Path::polygon(&pts).normalized())
}

pub(crate) fn strip_holdoff(e: &Obj, a: f64) -> f64 {
    let ss = num(e, "seam_setback", 0.0);
    if truthy(e.get("strips_to_edge")) { ss } else { a.max(ss) }
}

/// The seamed wrapper: `depth` wide with the pocket on both long edges, pocket strips
/// held off each blank end with a taper across the strip, connector ends square across
/// the net width - or, at an end with a relief chain, the chain at both corners.
pub(crate) fn wrapper_outline_seamed(
    length: f64,
    depth: f64,
    pocket: f64,
    ea: &Obj,
    eb: &Obj,
    a_a: f64,
    a_b: f64,
    taper_t: f64,
    taper_tb: Option<f64>,
    chain_a: Option<&Obj>,
    chain_b: Option<&Obj>,
    clip_a: bool,
    clip_b: bool,
) -> Result<Path, String> {
    let big_ea = strip_holdoff(ea, a_a);
    let big_eb = strip_holdoff(eb, a_b);
    let run = pocket * taper_t;
    let run_b = pocket * taper_tb.unwrap_or(taper_t);
    let total = length + a_a + a_b;
    let (x0n, x1n) = (pocket, pocket + depth);
    if big_ea + big_eb + run + run_b >= total - 1e-9 {
        return Err(format!("wrapper length {} too short for the pocket-strip hold-offs ({} + {})", fmt_g(total), fmt_g(big_ea), fmt_g(big_eb)));
    }
    let x_mid = (x0n + x1n) / 2.0;
    let mut reach = 0.0;
    let mut chain_end = |ch: &Obj, y_end: f64, up: bool| -> (Vec<Pt>, Vec<Pt>) {
        let mut cb = num(ch, "cutback", 0.0);
        let mut wh = num(ch, "wall_h", 0.0);
        let mut dh = num(ch, "diag_h", 0.0);
        let da = num(ch, "diag_deg", 30.0).to_radians();
        if dh == 0.0 && truthy(ch.get("diag_len")) {
            dh = num(ch, "diag_len", 0.0) * da.cos();
        }
        if cb == 0.0 {
            let wl = num(ch, "wall_len", 0.0);
            let wa = num(ch, "wall_lean_deg", 2.0).to_radians();
            cb = dh * da.tan() + wl * wa.sin();
            if wh == 0.0 {
                wh = dh + wl * wa.cos();
            }
        }
        let tt = num(ch, "taper_deg", 15.0).to_radians().tan();
        let sgn = if up { 1.0 } else { -1.0 };
        let y_band = y_end + sgn * wh;
        let y_edge = y_band + sgn * pocket * tt;
        reach += (y_edge - y_end).abs();
        let x_wall = x0n + (cb - dh * da.tan()).max(0.0);
        let left = vec![Pt::new(x0n - pocket, y_edge), Pt::new(x0n, y_band), Pt::new(x_wall, y_band - sgn * (wh - dh)), Pt::new(x0n + cb, y_end)];
        let right = left.iter().map(|p| Pt::new(2.0 * x_mid - p.x, p.y)).collect();
        (left, right)
    };
    let ca = chain_a.map(|c| chain_end(c, 0.0, true));
    let cb_ = chain_b.map(|c| chain_end(c, total, false));
    if ca.is_some() && cb_.is_some() && reach >= total - 1e-9 {
        return Err(format!(
            "wrapper {length:.3}\" net is too short for its {}\" pocket strips: the strip end tapers need more than {:.3}\" of net length - use a larger radius or turn angle",
            fmt_g(pocket),
            reach - a_a - a_b
        ));
    }
    let wa = wrapper_end(Some(ea), pocket, x0n, x1n, 0.0, true);
    let wb = wrapper_end(Some(eb), pocket, x0n, x1n, total, false);
    let pts = if wa.is_some() || wb.is_some() {
        // a shop-drawn female corner: cut as the notcher cuts a straight wrap's corner;
        // the other end keeps its own
        let ka = if clip_a && (big_ea - a_a).abs() < 1e-9 { a_a } else { 0.0 };
        let kb = if clip_b && (big_eb - a_b).abs() < 1e-9 { a_b } else { 0.0 };
        let held = |e: f64, rn: f64, k: f64, y0: f64, sg: f64| -> (Vec<Pt>, Vec<Pt>) {
            let left = vec![Pt::new(x0n - pocket, y0 + sg * (e + rn)), Pt::new(x0n, y0 + sg * e), Pt::new(x0n + k, y0)];
            let right = left.iter().map(|p| Pt::new(2.0 * x_mid - p.x, p.y)).collect();
            (left, right)
        };
        let both = ca.is_some() && cb_.is_some();
        let (la, ra) = wa.unwrap_or_else(|| if both { ca.clone().unwrap() } else { held(big_ea, run, ka, 0.0, 1.0) });
        let (lb, rb) = wb.unwrap_or_else(|| if both { cb_.clone().unwrap() } else { held(big_eb, run_b, kb, total, -1.0) });
        let mut pts: Vec<Pt> = la.into_iter().rev().collect();
        pts.extend(lb);
        pts.extend(rb.into_iter().rev());
        pts.extend(ra);
        pts
    } else if let (Some(ca), Some(cb_)) = (&ca, &cb_) {
        let mut pts: Vec<Pt> = ca.0.iter().rev().copied().collect();
        pts.extend(&cb_.0);
        pts.extend(cb_.1.iter().rev());
        pts.extend(&ca.1);
        pts
    } else {
        let ka = if clip_a && (big_ea - a_a).abs() < 1e-9 { a_a } else { 0.0 };
        let kb = if clip_b && (big_eb - a_b).abs() < 1e-9 { a_b } else { 0.0 };
        vec![
            Pt::new(x1n - ka, 0.0),
            Pt::new(x1n, big_ea),
            Pt::new(x1n + pocket, big_ea + run),
            Pt::new(x1n + pocket, total - big_eb - run_b),
            Pt::new(x1n, total - big_eb),
            Pt::new(x1n - kb, total),
            Pt::new(x0n + kb, total),
            Pt::new(x0n, total - big_eb),
            Pt::new(x0n - pocket, total - big_eb - run_b),
            Pt::new(x0n - pocket, big_ea + run),
            Pt::new(x0n, big_ea),
            Pt::new(x0n + ka, 0.0),
        ]
    };
    Ok(Path::polygon(&pts).normalized())
}

/// One end of an early-return cheek: the extension past the connector radial, the
/// net strip (or the clip leg) held before the end edge, and whether the corner clips.
#[derive(Clone, Copy, Debug)]
struct EarlyEnd<'a> {
    ext: f64,
    hold: f64,
    clip: bool,
    end: Option<&'a Obj>,
}

/// The early-return seamed cheek (an era construction, `elbow.cheek_early_return`):
/// the tab arcs run the full sweep to the connector radials; each termination then runs
/// a straight tangent past the arc, the taper lead back to net, and the net strip (or a
/// 45-degree clip) to the end edge.
fn cheek_outline_early_return(rt: f64, rh: f64, theta: f64, tab: f64, ea: EarlyEnd, eb: EarlyEnd, taper_t: f64) -> Result<Path, String> {
    if rt > 0.0 && rt - tab <= 1e-6 {
        return Err(format!("throat radius {} too small for the {}\" seam tab", fmt_g(rt), fmt_g(tab)));
    }
    let lead_t = tab * taper_t;
    for (nm, e) in [("A", ea), ("B", eb)] {
        if e.ext - e.hold - lead_t <= 1e-6 {
            return Err(format!("early-return end {nm}: extension {} too short for hold {} + lead {}", fmt_g(e.ext), fmt_g(e.hold), fmt_g(lead_t)));
        }
    }
    let pts = |end: char, spec: EarlyEnd, r_net: f64, r_cut: f64, heel: bool| -> Vec<Pt> {
        let (u, n) = frame(end, theta);
        let g = spec.ext - spec.hold - lead_t;
        let c_r = if heel { r_net - spec.hold } else { r_net + spec.hold };
        let mut seq = vec![at(u, n, r_cut, 0.0), at(u, n, r_cut, g), at(u, n, r_net, g + lead_t)];
        match drawn_rq(spec.end, "male", r_net, g + lead_t, if heel { -1.0 } else { 1.0 }, spec.ext - g - lead_t) {
            // a shop-drawn corner from the strip's end to the cut edge
            Some(d) => seq.extend(d.iter().map(|&(r, q)| at(u, n, r, q))),
            None => seq.push(at(u, n, if spec.clip { c_r } else { r_net }, spec.ext)),
        }
        seq
    };
    let mut ents: Vec<Entity> = Vec::new();
    let ha = pts('A', ea, rh, rh + tab, true);
    let ta = pts('A', ea, rt, rt - tab, false);
    let tb = pts('B', eb, rt, rt - tab, false);
    let hb = pts('B', eb, rh, rh + tab, true);
    let last = |v: &[Pt]| v[v.len() - 1];
    lines(&[last(&ha), last(&ta)], &mut ents);
    let rev: Vec<Pt> = ta.iter().rev().copied().collect();
    lines(&rev, &mut ents);
    let c = Pt::new(0.0, 0.0);
    ents.push(Arc::new(c, rt - tab, 0.0, theta).into());
    lines(&tb, &mut ents);
    lines(&[last(&tb), last(&hb)], &mut ents);
    let rev: Vec<Pt> = hb.iter().rev().copied().collect();
    lines(&rev, &mut ents);
    ents.push(Arc::new(c, rh + tab, theta, 0.0).into());
    lines(&ha, &mut ents);
    Ok(Path::new(cut_entities(ents), true).normalized())
}

/// The legged relief-chain seamed cheek (an era construction, `elbow.cheek_leg_relief`):
/// the tab arcs run to the sweep radials, each connector plane `arm` beyond its radial,
/// and every end corner cuts the same three-leg chain (diag, wall, hinge) down onto the
/// cut tangent line - a straight tangent leg when the arm is longer than the chain's
/// drop, else the arc starts a hair before the radial.
fn cheek_outline_leg_relief(
    rt: f64,
    rh: f64,
    theta: f64,
    tab: f64,
    arm_a: f64,
    arm_b: f64,
    chain: Option<&Obj>,
    hinge_lean_deg: f64,
    end_a: Option<&Obj>,
    end_b: Option<&Obj>,
) -> Result<Path, String> {
    if rt <= 0.0 || rt - tab <= 1e-6 {
        return Err(format!("leg-relief cheek needs a real throat > the {}\" tab", fmt_g(tab)));
    }
    let g = |k: &str, d: f64| chain.and_then(|c| c.get(k)).and_then(as_f64).unwrap_or(d);
    let dl = g("diag_len", 0.6501);
    let da = g("diag_deg", 30.0).to_radians();
    let wl = g("wall_len", 0.5623);
    let wa = g("wall_lean_deg", 2.0).to_radians();
    let hl = g("hinge_len", 0.3238);
    let ha = hinge_lean_deg.to_radians();
    let big_d = dl * da.cos() + wl * wa.cos() + hl * ha.sin();
    let big_i = dl * da.sin() + wl * wa.sin() + hl * ha.cos();
    for (nm, arm) in [("A", arm_a), ("B", arm_b)] {
        if arm <= 0.5 * big_d {
            return Err(format!("leg-relief end {nm}: arm {} too short for the relief chain (drop {})", fmt_g(arm), fmt_g(big_d)));
        }
    }
    let chain_pts = |end: char, arm: f64, r_cut: f64, heel: bool| -> (Vec<Pt>, f64) {
        let (u, n) = frame(end, theta);
        let s = if heel { 1.0 } else { -1.0 };
        let r0 = r_cut - s * big_i;
        let mut pts = match drawn_rq(if end == 'A' { end_a } else { end_b }, "male", r_cut, arm - big_d, -s, big_d) {
            // a shop-drawn corner: corner -> ... -> where the coded chain ends
            Some(d) => {
                let mut p: Vec<Pt> = d.iter().rev().map(|&(r, q)| at(u, n, r, q)).collect();
                p.push(at(u, n, r_cut, arm - big_d));
                p
            }
            None => vec![
                at(u, n, r0, arm),
                at(u, n, r0 + s * dl * da.sin(), arm - dl * da.cos()),
                at(u, n, r0 + s * (dl * da.sin() + wl * wa.sin()), arm - dl * da.cos() - wl * wa.cos()),
                at(u, n, r_cut, arm - big_d),
            ],
        };
        if arm - big_d > 1e-9 {
            pts.push(at(u, n, r_cut, 0.0));
            return (pts, 0.0);
        }
        let off = ((big_d - arm) / r_cut).to_degrees();
        let a = (if end == 'A' { off } else { theta - off }).to_radians();
        let k = pts.len() - 1;
        pts[k] = Pt::new(r_cut * a.cos(), r_cut * a.sin());
        (pts, off)
    };
    let (ta, ta_off) = chain_pts('A', arm_a, rt - tab, false);
    let (tb, tb_off) = chain_pts('B', arm_b, rt - tab, false);
    let (ha_, ha_off) = chain_pts('A', arm_a, rh + tab, true);
    let (hb, hb_off) = chain_pts('B', arm_b, rh + tab, true);
    let mut ents: Vec<Entity> = Vec::new();
    lines(&[ha_[0], ta[0]], &mut ents);
    lines(&ta, &mut ents);
    let c = Pt::new(0.0, 0.0);
    ents.push(Arc::new(c, rt - tab, ta_off, theta - tb_off).into());
    let rev: Vec<Pt> = tb.iter().rev().copied().collect();
    lines(&rev, &mut ents);
    lines(&[tb[0], hb[0]], &mut ents);
    lines(&hb, &mut ents);
    ents.push(Arc::new(c, rh + tab, theta - hb_off, ha_off).into());
    let rev: Vec<Pt> = ha_.iter().rev().copied().collect();
    lines(&rev, &mut ents);
    Ok(Path::new(cut_entities(ents), true).normalized())
}

/// The radius elbow's pieces (final outlines, no notch pass).
/// The cheek / wrapper law, published as the seam map: both cheeks carry the seam's
/// allow_b (the male tab) on the heel and throat arcs, both wrappers the allow_a (the
/// female pocket) on both long edges - CHK1 locks into each wrapper's left edge, CHK2
/// into its right. A cheek arc's net line runs the sweep plus the tab's net overhang past
/// each connector plane. Weld / lap elbows: net cheek arcs (plain) against the wrapper's
/// lap on its left edge and plain on its right.
pub(crate) fn elbow_seam_map(blanks: &mut [Blank], rt: f64, rh: f64, theta: f64, ov: (f64, f64), seam: &Obj, key: &str, seamed: bool, strips: (f64, f64, f64), a_a: f64, arc_rad: f64) -> Result<Vec<Value>, String> {
    use crate::seam_map::{EdgeOpts, arc_pts, link, pair, role_kind, seam_edge, set_edges};
    let (tab, pocket, lap) = strips;
    let (ov_a, ov_b) = ov;
    let idx = |blanks: &[Blank], n: &str| blanks.iter().position(|b| b.name == n);
    let (Some(c1), Some(c2)) = (idx(blanks, "CHK1"), idx(blanks, "CHK2")) else { return Ok(Vec::new()) };
    let Some(c) = blanks[c1].outline.entities.iter().find_map(|e| match e {
        crate::geometry::Entity::Arc(a) => Some(a.center),
        _ => None,
    }) else {
        return Ok(Vec::new());
    };
    let th = theta.to_radians();
    let (u_b, n_b) = ((th.cos(), th.sin()), (-th.sin(), th.cos()));
    let rmid = (rt + rh) / 2.0;
    let inside = (c.x + rmid * (th / 2.0).cos(), c.y + rmid * (th / 2.0).sin());
    let c_kind = if seamed { role_kind(seam, 'b', key) } else { "plain" };
    let c_allow = if seamed { tab } else { 0.0 };
    let arc_net = |r: f64| {
        let mut pts = vec![(c.x + r, c.y - ov_a)];
        pts.extend(arc_pts(c.x, c.y, r, 0.0, theta, 0.25));
        pts.push((c.x + r * u_b.0 + ov_b * n_b.0, c.y + r * u_b.1 + ov_b * n_b.1));
        (pts, r * th + ov_a + ov_b)
    };
    for (i, name) in [(c1, "CHK1"), (c2, "CHK2")] {
        let mut es = Vec::new();
        let (hp, hl) = arc_net(rh);
        es.push(seam_edge(name, "heel", c_kind, key, c_allow, None, &hp, &EdgeOpts { inside: Some(inside), net_len: Some(hl), ..Default::default() })?);
        if rt > 1e-9 {
            let (tp, tl) = arc_net(rt);
            es.push(seam_edge(name, "throat", c_kind, key, c_allow, None, &tp, &EdgeOpts { inside: Some(inside), net_len: Some(tl), ..Default::default() })?);
        }
        set_edges(&mut blanks[i], es);
    }
    let mut pairs = Vec::new();
    for (wname, r, cedge) in [("HEEL", rh, "heel"), ("THRT", rt, "throat")] {
        let Some(wi) = idx(blanks, wname) else { continue };
        if r <= 1e-9 {
            continue;
        }
        let b = &blanks[wi];
        let l = r * arc_rad + ov_a + ov_b;
        let nbreaks = if seamed { b.meta.get("breaks").and_then(Value::as_i64).unwrap_or(0) } else { 0 };
        let d = b.meta_f64("depth_net").unwrap_or(0.0);
        let pk = role_kind(seam, 'a', key);
        let (left, right, outs, kinds, allows) = if seamed && nbreaks > 0 {
            let (y0, y1, x0, x1) = (pocket, pocket + d, a_a, a_a + l);
            (vec![(x0, y0), (x1, y0)], vec![(x0, y1), (x1, y1)], ((0.0, -1.0), (0.0, 1.0)), (pk, pk), (pocket, pocket))
        } else if seamed {
            (vec![(pocket, a_a), (pocket, a_a + l)], vec![(pocket + d, a_a), (pocket + d, a_a + l)], ((-1.0, 0.0), (1.0, 0.0)), (pk, pk), (pocket, pocket))
        } else {
            let dx = if a_a > 0.0 { a_a } else { 0.0 };
            let dy = if lap > 0.0 { lap } else { 0.0 };
            (vec![(dx, dy), (dx + l, dy)], vec![(dx, dy + d), (dx + l, dy + d)], ((0.0, -1.0), (0.0, 1.0)), (if lap > 0.0 { "lap" } else { "plain" }, "plain"), (if lap > 0.0 { lap } else { 0.0 }, 0.0))
        };
        let avoid: Vec<f64> = (1..=nbreaks).map(|k| l * k as f64 / (nbreaks + 1) as f64).collect();
        let o = |out| EdgeOpts { out: Some(out), net_len: Some(l), avoid: Some(avoid.clone()), ..Default::default() };
        let es = vec![seam_edge(wname, "left", kinds.0, key, allows.0, None, &left, &o(outs.0))?, seam_edge(wname, "right", kinds.1, key, allows.1, None, &right, &o(outs.1))?];
        set_edges(&mut blanks[wi], es);
        pairs.push(pair(("CHK1", cedge), (wname, "left")));
        pairs.push(pair(("CHK2", cedge), (wname, "right")));
    }
    let mut joints = link(blanks, &pairs, key)?;
    if !seamed {
        for j in &mut joints {
            j["family"] = Value::String("weld".into());
        }
    }
    Ok(joints)
}

pub fn radius_elbow(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let w = item_num(item, "width").ok_or("no width was given - this fitting needs its width (in inches)")?;
    let d = item_num(item, "depth").ok_or("no depth was given - this fitting needs its depth (in inches)")?;
    let fit = fit_params(item);
    let rt = num(&fit, "throat", 0.0);
    let hr = num(&fit, "heel_radius", 0.0);
    let leg_s = num(&fit, "throat_leg", 0.0);
    if hr != 0.0 || leg_s != 0.0 {
        if rt > 1e-9 {
            return Err("heel_radius / throat_leg apply to the SQUARE-throat elbow only (throat radius must be 0)".into());
        }
        if leg_s != 0.0 || (hr != 0.0 && (hr - w).abs() > 1e-9) {
            return crate::patterns::square_elbow::sq_throat_radius_heel(item, std);
        }
    }
    let theta = fit.get("angle").filter(|v| !v.is_null() && v.as_str() != Some("")).and_then(as_f64).unwrap_or(90.0);
    if w <= 0.0 || d <= 0.0 {
        return Err("radius elbow needs positive width and depth".into());
    }
    if rt < 0.0 {
        return Err("throat radius cannot be negative".into());
    }
    if !(0.0 < theta && theta < 180.0) {
        return Err(format!("turn angle {} out of range (0..180)", fmt_g(theta)));
    }
    let rh = rt + w;
    let (ka, kb) = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    let a_a = end_allow(ea, ka, flange_depth(item, "end_a_flange")?);
    let a_b = end_allow(eb, kb, flange_depth(item, "end_b_flange")?);
    let clip_a = truthy(ea.get("corner_clip_45")) && a_a > 0.0;
    let clip_b = truthy(eb.get("corner_clip_45")) && a_b > 0.0;
    let seam_key = item_str(item, "seam", "pittsburgh");
    let seam = std.seam(seam_key)?;
    let pocket = num(seam, "allow_a", 0.0);
    let tab = num(seam, "allow_b", 0.0);
    let seamed = pocket > 0.0 || tab > 0.0;
    let taper_t = std.cam_num("taper_deg", 10.0).to_radians().tan();
    let elbow = std.block("elbow");
    let lap = num(elbow, "wrapper_lap", 0.0);
    let relief = num(elbow, "wrapper_end_relief_deg", 0.0);
    let mut ov = if seamed { num(elbow, "seam_tab_net_overhang", 0.0) } else { 0.0 };
    ov = if tab > 0.0 { ov.min(tab * taper_t) } else { 0.0 };
    let chain = if seamed { sub(elbow, "cheek_end_relief") } else { None };
    let hold_a = (num(ea, "seam_setback", 0.0) - a_a).max(0.0);
    let hold_b = (num(eb, "seam_setback", 0.0) - a_b).max(0.0);
    let ov_a = if hold_a > 1e-12 { 0.0 } else { ov };
    let ov_b = if hold_b > 1e-12 { 0.0 } else { ov };
    let th = std.arc_radians(theta);
    let era = |k: &str| if seamed { elbow.get(k).and_then(Value::as_object).filter(|o| !o.is_empty()) } else { None };
    let (lr, er) = (era("cheek_leg_relief").filter(|_| rt > 0.0), era("cheek_early_return").filter(|_| rt > 0.0));
    let cheek = if let Some(lr) = lr {
        let f = |k: &str, d: f64| lr.get(k).and_then(as_f64).unwrap_or(d);
        cheek_outline_leg_relief(rt, rh, theta, tab, f("arm_a", a_a), f("arm_b", a_b), chain, f("hinge_lean_deg", 15.0), Some(ea), Some(eb))?
    } else if let Some(er) = er {
        let lead = tab * taper_t;
        let spec = |ek: &Obj, a: f64, clip: bool, side: &str| {
            let get = |k: &str| er.get(&format!("{k}_{side}")).and_then(as_f64);
            let (mut ext, mut hold);
            if clip {
                ext = get("ext").unwrap_or_else(|| er.get("flange_ext").and_then(as_f64).unwrap_or(a + 2.0 * tab + lead));
                hold = get("hold").unwrap_or(a);
            } else {
                let sst = ek.get("seam_setback_tab").and_then(as_f64);
                let ssp = ek.get("seam_setback_pocket").and_then(as_f64).or(sst);
                ext = get("ext").unwrap_or_else(|| ssp.unwrap_or_else(|| num(ek, "seam_setback", a)) + ov);
                hold = get("hold").unwrap_or_else(|| sst.unwrap_or_else(|| (num(ek, "seam_setback", 0.0) - a).max(0.0)));
            }
            ext = ext.max(lead + 2.0 * tab);
            hold = hold.min(ext - lead - tab).max(0.0);
            EarlyEnd { ext, hold, clip, end: None }
        };
        cheek_outline_early_return(rt, rh, theta, tab, EarlyEnd { end: Some(ea), ..spec(ea, a_a, clip_a, "a") }, EarlyEnd { end: Some(eb), ..spec(eb, a_b, clip_b, "b") }, taper_t)?
    } else if seamed {
        let ret = fit.get("cheek_tab_return").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("chain").to_lowercase();
        let (mut cta, mut ctb) = (None, None);
        if matches!(ret.as_str(), "chain" | "1" | "true" | "yes") {
            cta = chain.filter(|_| truthy(ea.get("corner_relief"))).and_then(|c| chain_taper_t(Some(c), ea));
            ctb = chain.filter(|_| truthy(eb.get("corner_relief"))).and_then(|c| chain_taper_t(Some(c), eb));
        }
        cheek_outline_seamed(rt, rh, theta, tab, a_a, a_b, ea, eb, taper_t, ov, chain, clip_a, clip_b, cta, ctb)?
    } else {
        cheek_outline_lap(rt, rh, theta, a_a, a_b, clip_a, clip_b, Some(ea), Some(eb))?
    };
    let breaks = num(&fit, "wrapper_breaks", 0.0) as i64;
    if breaks != 0 && !seamed {
        return Err("wrapper_breaks applies to seamed elbows only".into());
    }
    let wrapper = |radius: f64| -> Result<Blank, String> {
        let length = radius * th;
        if seamed && breaks > 0 {
            let lp = length + ov_a + ov_b;
            let seg = lp / (breaks + 1) as f64;
            let mut et = EdgeTreatment::bare(&format!("{seam_key}_pocket"), pocket);
            et.notch_splay_deg = num(seam, "notch_splay_deg", 5.0);
            et.notch_chamfer_45 = num(seam, "notch_chamfer_45", 0.0);
            et.label = format!("{} pocket", text(seam, "label", seam_key));
            et.relief3 = sub(seam, "corner_relief3").map(relief3_of);
            let spec = WrapSpec {
                girth: a_a + lp + a_b,
                height: d + 2.0 * pocket,
                bend_xs: (1..=breaks).map(|k| a_a + k as f64 * seg).collect(),
                end_a: et.clone(),
                end_b: et,
                seam_left: 0.0,
                seam_right: 0.0,
                taper_deg: std.cam_num("taper_deg", 10.0),
                nick_depth: std.cam_num("witness_nick_depth", 0.064),
                miter_left: 0.0,
                miter_right: 0.0,
                loose_panel: false,
                standing_left: false,
                standing_right: false,
                name: String::new(),
                meta: Default::default(),
            };
            return Ok(notched_outline(&spec));
        }
        let path = if seamed {
            let ends = fit.get("wrapper_ends").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("chain").to_lowercase();
            let (wca, wcb) = if matches!(ends.as_str(), "chain" | "1" | "true" | "yes") {
                (sub(ea, "corner_relief"), sub(eb, "corner_relief"))
            } else {
                (None, None)
            };
            wrapper_outline_seamed(length + ov_a + ov_b, d, pocket, ea, eb, a_a, a_b, taper_t, None, wca, wcb, false, false)?
        } else {
            wrapper_outline_lap(length, d, lap, a_a, a_b, relief, clip_a, clip_b, Some(ea), Some(eb))?
        };
        Ok(Blank::new("", path))
    };
    let mut res = PatternResult::new("radius_elbow");
    for name in ["CHK1", "CHK2"] {
        let mut b = Blank::new(name, cheek.clone());
        b.set_f64("throat_r", rt);
        b.set_f64("heel_r", rh);
        b.set_f64("sweep_deg", theta);
        b.set("seamed", seamed);
        res.blanks.push(b);
    }
    let mut wrapper_blank = |name: &str, radius: f64| -> Result<(), String> {
        let mut b = wrapper(radius)?;
        b.name = name.into();
        b.set_f64("arc_len", radius * th);
        b.set_f64("radius", radius);
        b.set("seamed", seamed);
        b.set_f64("pocket", if seamed { pocket } else { 0.0 });
        b.set("breaks", breaks);
        b.set_f64("depth_net", d);
        res.blanks.push(b);
        Ok(())
    };
    if rt > 0.0 {
        wrapper_blank("THRT", rt)?;
    }
    wrapper_blank("HEEL", rh)?;
    res.joints = elbow_seam_map(&mut res.blanks, rt, rh, theta, (ov_a, ov_b), seam, seam_key, seamed, (tab, pocket, lap), a_a, th)?;
    res.notes.push(format!(
        "Radius elbow: {} x {}, throat R {}, turn {} deg{}",
        fmt_g(w),
        fmt_g(d),
        fmt_g(rt),
        fmt_g(theta),
        if rt == 0.0 { " - square throat (no THRT wrapper)" } else { "" }
    ));
    if lr.is_some() {
        res.notes.push("Legged relief-chain cheek terminations (elbow.cheek_leg_relief): tabbed full-sweep arcs, tangent legs to the connector planes, 3-leg drive relief chain at every corner (measured on real cut cheeks)".into());
        res.warnings.push("cheek_leg_relief is an alternate construction variant - wrapper pairing under it is not checked against a cut part; VERIFY the first article".into());
    }
    if er.is_some() {
        res.notes.push("Early-return cheek terminations (elbow.cheek_early_return): full-sweep tab arcs, tangent run + 10-deg lead + net strip/clip to the end edge (measured on real cut cheeks)".into());
        res.warnings.push("cheek_early_return is an alternate construction variant - wrapper pairing under it is not checked against a cut part; VERIFY the first article".into());
    }
    let label = text(seam, "label", seam_key);
    if breaks > 0 {
        res.warnings.push("broken-wrapper connector-end detailing beyond the measured edge class is inferred - first article before production".into());
    }
    if seamed {
        res.notes.push(format!(
            "seamed construction ({label}): male {}\" tab on both cheek arcs, female {}\" pocket on both wrapper edges (shop rule; the duct construction standard's flat-pattern ref sec 4.2)",
            fmt_g(tab),
            fmt_g(pocket)
        ));
        res.warnings.push(format!(
            "{label} elbow construction - male-on-cheek / pocket-on-wrapper applied to curved edges is INFERRED (shop rule + the duct construction standard; no seamed radius elbow has been checked against a cut part) - first-article before production"
        ));
    } else {
        res.notes.push(format!("weld/lap construction ({label}): net cheek arcs, {}\" lap on one wrapper edge", fmt_g(lap)));
    }
    for (tag, e) in [("end_a", ea), ("end_b", eb)] {
        if num(e, "end_cutback", 0.0) != 0.0 || num(e, "notch_chamfer_45", 0.0) != 0.0 {
            res.warnings.push(format!(
                "{tag} '{}': flange-style cutback/chamfer detailing was not observed on any measured radius elbow cheek - square end strips emitted; VERIFY first article",
                text(e, "label", "")
            ));
        }
    }
    // a raw flange: what is and is not checked about its corners
    for (tag, e, clip, allow) in [("end_a", ea, clip_a, a_a), ("end_b", eb, clip_b, a_b)] {
        if !clip {
            continue;
        }
        let lab = text(e, "label", "");
        if seamed {
            res.warnings.push(format!(
                "{tag} '{lab}' flange ({}\"): the cheek connector-plane extension's FAR corner cuts the MEASURED 45-deg corner_clip_45 diagonal (leg == the flange depth, confirmed 0.5\"/1.0\" flat-panel corners at 0.000-0.001\" residual). The NEAR corner — where this extension meets the seam-tab TAPER — has no reference cut part on any curved fitting and keeps the existing square-extension touchdown unchanged (generic fallback). VERIFY first article before cutting a seamed flanged radius elbow.",
                fmt_g(allow)
            ));
            res.warnings.push(format!(
                "{tag} wrapper end: the female pocket seam strip runs the wrapper's full length on both long edges, so the wrapper's end-allowance corner always meets a seam-lock strip — an open flange-meets-seam-strip case (not corner_clip_45), same as transition_rect's identical open case. Square end extension used, no clip. VERIFY first article."
            ));
        } else {
            res.warnings.push(format!(
                "{tag} '{lab}' flange ({}\"), weld/lap construction: the cheek extension's FAR corner and the wrapper's flush (non-lap) corner both cut the MEASURED 45-deg corner_clip_45 diagonal; the wrapper's LAP-edge corner keeps its own existing measured lean unchanged. No radius elbow with a raw flange has been checked against a cut part — VERIFY first article before cutting production metal.",
                fmt_g(allow)
            ));
        }
    }
    Ok(res)
}

/// A square throat elbow whose heel radius is too big for its width: the largest heel
/// radius that cuts (`None` when the heel radius is not the reason).
fn heel_radius_refusal(item: &Item, std: &Standards) -> Option<String> {
    let fit = fit_params(item);
    let w = item_num(item, "width")?;
    let hr = num(&fit, "heel_radius", 0.0);
    let th = num(&fit, "throat", 0.0);
    if th > 0.0 || hr <= w {
        return None;
    }
    let clean = |r: f64| {
        let mut it = item.clone();
        let mut fp = fit.clone();
        fp.insert("heel_radius".into(), crate::job::num_value(r));
        it.insert("fit_params".into(), Value::Object(fp));
        radius_elbow(&it, std).is_ok_and(|res| res.blanks.iter().all(|b| first_defect(&b.outline).is_none()))
    };
    let lim = clean_edge(&clean, w, hr)?;
    if lim >= hr {
        return None;
    }
    let name = item_str(item, "name", "ELB");
    let (hs, ws) = (fmt_typed(hr), fmt_typed(w));
    Some(format!(
        "{name}: {} {hs} heel radius is too big for {} {ws} wide square throat elbow - the heel comes inside the square throat corner and the cheek cuts across itself; the largest heel radius that cuts at this width is {}",
        a_an(&hs),
        a_an(&ws),
        shop_inches(lim)
    ))
}

/// The radius elbow as a job item: pieces, self-check, quantity.
pub fn radius_elbow_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let mut res = radius_elbow(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
        && let Some(msg) = heel_radius_refusal(item, std)
    {
        return Err(JobError::new(msg));
    }
    crate::patterns::vanes::add_vanes(&mut res, item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).unwrap_or("ELB").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}
