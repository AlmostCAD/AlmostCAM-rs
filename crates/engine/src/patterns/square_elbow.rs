//! The square-cornered elbows: the square throat & heel elbow (two cheeks, a heel and a
//! throat piece, each wrap braked once) and the square throat with its own heel radius.
//!
//! Square throat & heel: the cheek is the book polygon A B C D E F - lower opening A-B
//! (width), throat legs B-C (`throat_vertical`) and C-D (`throat_horizontal`), upper
//! opening D-E (`upper_width`, default the width), heel corner F where the two heel
//! walls meet. Turned less than 90 degrees (`angle_deg`, 15 to 90) leg B leaves C along
//! the turned direction. Seamed, the cheek carries the male tab along both runs; the
//! inside corner C is cut as a V into the net corner (included angle = the corner-arm
//! taper), the outside corner F with the arms stopping one corner run short. Unequal
//! legs or openings cut a left and a right (mirrored) cheek. The heel and throat wraps
//! are the radius elbow's seamed wrapper (or the relief-chain wrapper where the end's
//! band matches `elbow.cheek_end_relief`), V-notched on both pocket edges at the break.
//!
//! Square throat / radius heel: heel arc about the origin (radius `heel_radius`),
//! straight `throat_leg` past each end, throat legs meeting at the square corner. 90
//! degrees only.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Entity, Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str, num_value};
use crate::notch::{EdgeTreatment, notch_points};
use crate::notch_designer::{band_points, draws, wrapper_end};
use crate::outline_check::first_defect;
use crate::patterns::radius_elbow::{end_allow, flange_depth, wrapper_outline_lap, wrapper_outline_seamed};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Obj, Standards, as_f64, num, opt_num, sub, text, truthy};
use serde_json::Value;

pub(crate) type V2 = (f64, f64);

/// The shared standards reading of both elbows.
pub(crate) struct Ctx<'a> {
    pub ea: &'a Obj,
    pub eb: &'a Obj,
    pub a_a: f64,
    pub a_b: f64,
    pub seam: &'a Obj,
    pub seam_key: String,
    pub pocket: f64,
    pub tab: f64,
    pub seamed: bool,
    pub taper_t: f64,
    pub lap: f64,
    pub relief: f64,
    pub hold_a: f64,
    pub hold_b: f64,
    pub taper_c: f64,
}

pub(crate) fn ctx<'a>(item: &Item, std: &'a Standards) -> Result<Ctx<'a>, String> {
    let (ka, kb) = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    let a_a = end_allow(ea, ka, flange_depth(item, "end_a_flange")?);
    let a_b = end_allow(eb, kb, flange_depth(item, "end_b_flange")?);
    let seam_key = item_str(item, "seam", "pittsburgh").to_string();
    let seam = std.seam(&seam_key)?;
    let pocket = num(seam, "allow_a", 0.0);
    let tab = num(seam, "allow_b", 0.0);
    let cam_taper = std.cam_num("taper_deg", 10.0);
    let elbow = std.block("elbow");
    let ret = num(elbow, "tab_return_deg", 0.0);
    let end_taper = if ret != 0.0 { ret } else { cam_taper };
    let seam_taper = seam.get("taper_deg").map(|v| as_f64(v).unwrap_or(0.0)).unwrap_or(cam_taper);
    let taper_c = (if seam_taper != 0.0 { seam_taper } else { cam_taper }).to_radians().tan();
    Ok(Ctx {
        ea,
        eb,
        a_a,
        a_b,
        seam,
        seam_key,
        pocket,
        tab,
        seamed: pocket > 0.0 || tab > 0.0,
        taper_t: end_taper.to_radians().tan(),
        lap: num(elbow, "wrapper_lap", 0.0),
        relief: num(elbow, "wrapper_end_relief_deg", 0.0),
        hold_a: hold(ea, a_a),
        hold_b: hold(eb, a_b),
        taper_c,
    })
}

fn sb_tab(e: &Obj) -> f64 {
    opt_num(e, "seam_setback_tab").unwrap_or_else(|| num(e, "seam_setback", 0.0))
}

fn sb_pocket(e: &Obj) -> f64 {
    opt_num(e, "seam_setback_pocket").unwrap_or_else(|| num(e, "seam_setback", 0.0))
}

/// How far past the net corner the cheek's tab strip starts (an end that runs its
/// strips to the cut edge: minus the allowance).
pub(crate) fn hold(e: &Obj, a: f64) -> f64 {
    if truthy(e.get("strips_to_edge")) {
        return -a;
    }
    (sb_tab(e) - a).max(0.0)
}

pub(crate) fn wrap_taper(e: &Obj, default: f64) -> f64 {
    match opt_num(e, "strip_end_taper_deg") {
        Some(t) if truthy(e.get("strips_to_edge")) => t.to_radians().tan(),
        _ => default,
    }
}

pub(crate) fn per_strip_end(e: &Obj) -> bool {
    opt_num(e, "seam_setback_pocket").is_some() || opt_num(e, "seam_setback_tab").is_some()
}

pub(crate) fn park_taper(e: &Obj, taper_t: f64, taper_c: f64) -> f64 {
    if per_strip_end(e) || truthy(e.get("corner_clip_45")) { taper_c } else { taper_t }
}

/// The end as the wrapper's pocket strips see it.
pub(crate) fn pocket_end(e: &Obj) -> Obj {
    let mut o = e.clone();
    if per_strip_end(e) {
        o.insert("seam_setback".into(), num_value(sb_pocket(e)));
    }
    o
}

/// Drop vertices lying strictly between their two neighbours on one straight line.
pub(crate) fn drop_collinear(pts: &[Pt]) -> Vec<Pt> {
    let eps = 1e-6;
    let n = pts.len();
    if n < 4 {
        return pts.to_vec();
    }
    let mut out = Vec::new();
    for i in 0..n {
        let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let cross = (p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x);
        let seg = (b.x - a.x).hypot(b.y - a.y);
        let dot = (p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y);
        if seg > eps && cross.abs() / seg < eps && (p.x - a.x).hypot(p.y - a.y) > eps && (b.x - p.x).hypot(b.y - p.y) > eps && 0.0 < dot && dot < seg * seg {
            continue;
        }
        out.push(p);
    }
    out
}

/// The band-end relief chain (wall then diagonal) of an end whose band matches
/// `elbow.cheek_end_relief`: (dx wall, dy wall, dx diag, dy diag).
pub(crate) type Chain = (f64, f64, f64, f64);

pub(crate) fn band_end_chain(std: &Standards, end: &Obj, a: f64) -> Option<Chain> {
    if !truthy(end.get("corner_relief")) {
        return None;
    }
    let ch = sub(std.block("elbow"), "cheek_end_relief").cloned().unwrap_or_default();
    let (wl, dl) = (num(&ch, "wall_len", 0.0), num(&ch, "diag_len", 0.0));
    if wl <= 0.0 || dl <= 0.0 {
        return None;
    }
    let wa = num(&ch, "wall_lean_deg", 2.0).to_radians();
    let da = num(&ch, "diag_deg", 30.0).to_radians();
    let (dyw, dyd) = (wl * wa.cos(), dl * da.cos());
    if ((dyw + dyd) - a).abs() > 0.01 {
        return None;
    }
    Some((wl * wa.sin(), dyw, dl * da.sin(), dyd))
}

pub(crate) fn flange_clips(c: &Ctx) -> (bool, bool) {
    (truthy(c.ea.get("corner_clip_45")) && c.a_a > 0.0, truthy(c.eb.get("corner_clip_45")) && c.a_b > 0.0)
}

/// The seamed corner walk: [arm-1 end, net corner, arm-2 start]. `u*` run along each
/// edge away from the corner, `n*` toward that edge's tab side.
pub(crate) fn corner_meet(corner: V2, u1: V2, n1: V2, u2: V2, n2: V2, tab: f64, run_c: f64, inside: bool) -> [V2; 3] {
    let s = if inside {
        let dot = (u1.0 * u2.0 + u1.1 * u2.1).clamp(-1.0, 1.0);
        let notch = dot.acos();
        let taper = if tab > 0.0 { run_c.atan2(tab) } else { 0.0 };
        let half = notch / 2.0 - taper / 2.0;
        if half > 1e-6 { tab / half.tan() } else { run_c + tab }
    } else {
        run_c
    };
    let p1 = (corner.0 + u1.0 * s + n1.0 * tab, corner.1 + u1.1 * s + n1.1 * tab);
    let p2 = (corner.0 + u2.0 * s + n2.0 * tab, corner.1 + u2.1 * s + n2.1 * tab);
    [p1, corner, p2]
}

/// The drive-corner relief chain hanging from a touchdown: [mid, edge corner].
fn relief_chain(td: V2, u_in: V2, n_out: V2, rel: &Obj) -> [V2; 2] {
    let cb = num(rel, "cutback", 0.3);
    let dh = num(rel, "diag_h", 0.5);
    let dd = num(rel, "diag_deg", 30.0).to_radians().tan();
    let wh = num(rel, "wall_h", 1.125);
    let mid = cb - dh * dd;
    [(td.0 + mid * u_in.0 + (wh - dh) * n_out.0, td.1 + mid * u_in.1 + (wh - dh) * n_out.1), (td.0 + cb * u_in.0 + wh * n_out.0, td.1 + cb * u_in.1 + wh * n_out.1)]
}

/// How a heel / throat wrap is cut.
pub(crate) struct WrapKw {
    pub seamed: bool,
    pub pocket: f64,
    pub lap: f64,
    pub relief: f64,
    pub ea: Obj,
    pub eb: Obj,
    pub a_a: f64,
    pub a_b: f64,
    pub clip_a: bool,
    pub clip_b: bool,
    pub taper_t: Option<f64>,
    pub taper_tb: Option<f64>,
    pub chain_a: Option<Chain>,
    pub chain_b: Option<Chain>,
    pub chamfer_45: f64,
    pub splay_deg: f64,
}

fn seamed_chain_wrapper(length: f64, depth: f64, k: &WrapKw) -> Result<Path, String> {
    let pocket = k.pocket;
    let taper_t = k.taper_t.unwrap_or_else(|| 10f64.to_radians().tan());
    let taper_tb = k.taper_tb.unwrap_or(taper_t);
    let big_ea = crate::patterns::radius_elbow::strip_holdoff(&k.ea, k.a_a);
    let big_eb = crate::patterns::radius_elbow::strip_holdoff(&k.eb, k.a_b);
    let (run, run_b) = (pocket * taper_t, pocket * taper_tb);
    let total = length + k.a_a + k.a_b;
    let (x0n, x1n) = (pocket, pocket + depth);
    if big_ea + big_eb + run + run_b >= total - 1e-9 {
        return Err(format!("wrapper length {} too short for the pocket-strip hold-offs ({} + {})", fmt_g(total), fmt_g(big_ea), fmt_g(big_eb)));
    }
    let ka = if k.clip_a && (big_ea - k.a_a).abs() < 1e-9 { k.a_a } else { 0.0 };
    let kb = if k.clip_b && (big_eb - k.a_b).abs() < 1e-9 { k.a_b } else { 0.0 };
    let p = Pt::new;
    let mut pts = Vec::new();
    let ch_a = k.chain_a.filter(|_| (big_ea - k.a_a).abs() < 1e-9);
    let ch_b = k.chain_b.filter(|_| (big_eb - k.a_b).abs() < 1e-9);
    // a shop-drawn female corner: the wrapper corner is cut exactly as the notcher cuts
    // a straight wrap's
    let wa = wrapper_end(Some(&k.ea), pocket, x0n, x1n, 0.0, true);
    let wb = wrapper_end(Some(&k.eb), pocket, x0n, x1n, total, false);
    if wa.is_some() || wb.is_some() {
        // this end's coded corner, left side, side -> edge
        let legacy = |ch: Option<Chain>, e: f64, rn: f64, kk: f64, y0: f64, sg: f64| -> Vec<Pt> {
            match ch {
                Some((xw, yw, xd, yd)) => vec![p(x0n - pocket, y0 + sg * (e + rn)), p(x0n, y0 + sg * (yd + yw)), p(x0n + xw, y0 + sg * yd), p(x0n + xw + xd, y0)],
                None => vec![p(x0n - pocket, y0 + sg * (e + rn)), p(x0n, y0 + sg * e), p(x0n + kk, y0)],
            }
        };
        let mirror_x = |v: &[Pt]| v.iter().map(|q| p(x0n + x1n - q.x, q.y)).collect::<Vec<Pt>>();
        let (la, ra) = wa.unwrap_or_else(|| {
            let l = legacy(ch_a, big_ea, run, ka, 0.0, 1.0);
            let r = mirror_x(&l);
            (l, r)
        });
        let (lb, rb) = wb.unwrap_or_else(|| {
            let l = legacy(ch_b, big_eb, run_b, kb, total, -1.0);
            let r = mirror_x(&l);
            (l, r)
        });
        let mut pts: Vec<Pt> = ra.into_iter().rev().collect();
        pts.extend(rb);
        pts.extend(lb.into_iter().rev());
        pts.extend(la);
        return Ok(Path::polygon(&pts).normalized());
    }
    match ch_a {
        Some((xw, yw, xd, yd)) => pts.extend([p(x1n - xw - xd, 0.0), p(x1n - xw, yd), p(x1n, yd + yw)]),
        None => pts.extend([p(x1n - ka, 0.0), p(x1n, big_ea)]),
    }
    pts.extend([p(x1n + pocket, big_ea + run), p(x1n + pocket, total - big_eb - run_b)]);
    match ch_b {
        Some((xw, yw, xd, yd)) => pts.extend([
            p(x1n, total - yd - yw),
            p(x1n - xw, total - yd),
            p(x1n - xw - xd, total),
            p(x0n + xw + xd, total),
            p(x0n + xw, total - yd),
            p(x0n, total - yd - yw),
        ]),
        None => pts.extend([p(x1n, total - big_eb), p(x1n - kb, total), p(x0n + kb, total), p(x0n, total - big_eb)]),
    }
    pts.extend([p(x0n - pocket, total - big_eb - run_b), p(x0n - pocket, big_ea + run)]);
    match ch_a {
        Some((xw, yw, xd, yd)) => pts.extend([p(x0n, yd + yw), p(x0n + xw, yd), p(x0n + xw + xd, 0.0)]),
        None => pts.extend([p(x0n, big_ea), p(x0n + ka, 0.0)]),
    }
    Ok(Path::polygon(&pts).normalized())
}

/// The pocket-class break V spliced into both long (pocket) edges at each break.
fn notch_wrapper_pockets(path: &Path, pocket: f64, break_ys: &[f64], chamfer_45: f64, splay_deg: f64) -> Path {
    let [x0, _, x1, _] = path.bbox();
    let mut e = EdgeTreatment::bare("pocket", pocket);
    e.nick = false;
    e.notch_chamfer_45 = chamfer_45;
    e.notch_splay_deg = splay_deg;
    let mut out: Vec<Entity> = Vec::new();
    for ent in &path.entities {
        let Entity::Line(l) = ent else {
            out.push(*ent);
            continue;
        };
        let (a, b) = (l.a, l.b);
        let vertical = (a.x - b.x).abs() < 1e-9;
        let on_left = vertical && (a.x - x0).abs() < 1e-9;
        let on_right = vertical && (a.x - x1).abs() < 1e-9;
        if !(on_left || on_right) {
            out.push(*ent);
            continue;
        }
        let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
        let mut hits: Vec<f64> = break_ys.iter().copied().filter(|&yb| lo + 1e-9 < yb && yb < hi - 1e-9).collect();
        if hits.is_empty() {
            out.push(*ent);
            continue;
        }
        let into = if on_left { 1.0 } else { -1.0 };
        hits.sort_by(|p, q| p.total_cmp(q));
        if a.y > b.y {
            hits.reverse();
        }
        let mut pts = vec![a];
        for yb in hits {
            let mut grp: Vec<Pt> = notch_points(yb, a.x, into, &e, 0.0).into_iter().map(|q| Pt::new(q.y, q.x)).collect();
            if a.y > b.y {
                grp.reverse();
            }
            pts.extend(grp);
        }
        pts.push(b);
        for w in pts.windows(2) {
            if w[0].dist(w[1]) > 1e-9 {
                out.push(Line::new(w[0], w[1]).into());
            }
        }
    }
    Path::new(out, true)
}

/// One heel / throat piece with bend lines at `divisions` along its length.
pub(crate) fn wrapper_blank(name: &str, length: f64, depth: f64, k: &WrapKw, divisions: &[f64]) -> Result<Blank, String> {
    if k.seamed {
        let mut outline = if k.chain_a.is_some() || k.chain_b.is_some() || draws(&k.ea, "female") || draws(&k.eb, "female") {
            seamed_chain_wrapper(length, depth, k)?
        } else {
            let tt = k.taper_t.unwrap_or_else(|| 10f64.to_radians().tan());
            wrapper_outline_seamed(length, depth, k.pocket, &k.ea, &k.eb, k.a_a, k.a_b, tt, k.taper_tb, None, None, k.clip_a, k.clip_b)?
        };
        if !divisions.is_empty() && k.pocket > 0.0 {
            let ys: Vec<f64> = divisions.iter().map(|dv| k.a_a + dv).collect();
            outline = notch_wrapper_pockets(&outline, k.pocket, &ys, k.chamfer_45, k.splay_deg);
        }
        let [x0, _, x1, _] = outline.bbox();
        let mut b = Blank::new(name, outline);
        b.bend_lines = divisions.iter().map(|dv| Line::new(Pt::new(x0, k.a_a + dv), Pt::new(x1, k.a_a + dv))).collect();
        Ok(b)
    } else {
        let outline = wrapper_outline_lap(length, depth, k.lap, k.a_a, k.a_b, k.relief, k.clip_a, k.clip_b, Some(&k.ea), Some(&k.eb))?;
        let [_, y0, _, y1] = outline.bbox();
        let body0 = if k.a_a > 0.0 { k.a_a } else { 0.0 };
        let mut b = Blank::new(name, outline);
        b.bend_lines = divisions.iter().map(|dv| Line::new(Pt::new(body0 + dv, y0), Pt::new(body0 + dv, y1))).collect();
        Ok(b)
    }
}

pub(crate) fn mirror(p: &Path) -> Path {
    let ents = p
        .entities
        .iter()
        .map(|e| match e {
            Entity::Line(l) => Entity::Line(Line::new(Pt::new(-l.a.x, l.a.y), Pt::new(-l.b.x, l.b.y))),
            Entity::Arc(a) => Entity::Arc(Arc::new(Pt::new(-a.center.x, a.center.y), a.radius, 180.0 - a.start_deg, 180.0 - a.end_deg)),
        })
        .collect();
    Path::new(ents, true).normalized()
}

pub(crate) fn vadd(p: V2, terms: &[(f64, V2)]) -> V2 {
    let (mut x, mut y) = p;
    for &(k, v) in terms {
        x += k * v.0;
        y += k * v.1;
    }
    (x, y)
}

fn dist(p: V2, q: V2) -> f64 {
    (q.0 - p.0).hypot(q.1 - p.1)
}

fn fp_num(fit: &Obj, key: &str) -> f64 {
    fit.get(key).and_then(as_f64).unwrap_or(0.0)
}

/// The widths of opening B a turned elbow cuts clean with these throat legs.
fn heel_range(item: &Item, std: &Standards) -> Option<(f64, f64)> {
    let fit = fit_params(item);
    let ab = item_num(item, "width").unwrap_or(0.0);
    let bc = fp_num(&fit, "throat_vertical");
    let cd = fp_num(&fit, "throat_horizontal");
    let ang = fp_num(&fit, "angle_deg");
    let th = (if ang != 0.0 { ang } else { 90.0 }).to_radians();
    let lo0 = (ab * th.cos() - bc * th.sin()).max(0.0);
    let hi0 = (ab + cd * th.sin()) / th.cos();
    let clean = |w2: f64| {
        let mut it = item.clone();
        let mut fp = fit.clone();
        fp.insert("upper_width".into(), num_value(w2));
        it.insert("fit_params".into(), Value::Object(fp));
        square_throat_heel(&it, std, true).is_ok_and(|r| r.blanks.iter().all(|b| first_defect(&b.outline).is_none()))
    };
    let scan = |start: f64, dir: f64| {
        let (mut run, mut first) = (0, None);
        for k in 0..=(16 * 16) {
            let v = start + dir * k as f64 / 16.0;
            if v <= lo0 + 1e-9 || v >= hi0 - 1e-9 {
                break;
            }
            if clean(v) {
                run += 1;
                first.get_or_insert(v);
                if run >= 8 {
                    return first;
                }
            } else {
                (run, first) = (0, None);
            }
        }
        None
    };
    let lo = scan((lo0 * 16.0 + 1e-9).floor() / 16.0 + 1.0 / 16.0, 1.0)?;
    let hi = scan((hi0 * 16.0 - 1e-9).ceil() / 16.0 - 1.0 / 16.0, -1.0)?;
    (lo <= hi).then_some((lo, hi))
}

fn turn_refusal(item: &Item, std: &Standards, ab: f64, de: f64, angle: f64, probe: bool, why: &str) -> String {
    if probe {
        return "probe: out of the clean range".into();
    }
    let rng = match heel_range(item, std) {
        Some((lo, hi)) => format!("between {} and {}", shop_inches(lo), shop_inches(hi)),
        None => "nothing - no width of opening B cuts clean".into(),
    };
    format!(
        "at {} deg a {} opening A cannot turn into a {} opening B - {why}; with these throat legs opening B must be {rng} at this angle - turn the elbow further, lengthen the throat legs or bring the two widths closer",
        fmt_g(angle),
        shop_inches(ab),
        shop_inches(de)
    )
}

/// The square throat & heel elbow's pieces (final outlines, no notch pass).
/// The seam edges of a heel / throat / wall piece cut by `wrapper_blank`: seamed = the
/// female pocket on both long edges (net lines x = pocket and x = pocket + depth from
/// the end-A net line, the developed length); weld / lap = the lap on the left (bottom)
/// long edge, plain on the right.
pub(crate) fn wrap_seam_edges(b: &mut Blank, length: f64, depth: f64, c: &Ctx, avoid: Option<Vec<f64>>) -> Result<(), String> {
    wrap_edges(b, length, depth, (c.seamed, c.pocket, c.lap, c.a_a), c.seam, &c.seam_key, avoid)
}

/// `wrap_seam_edges` with the piece's (seamed, pocket, lap, end-A strip) given.
pub(crate) fn wrap_edges(b: &mut Blank, length: f64, depth: f64, w: (bool, f64, f64, f64), seam: &Obj, key: &str, avoid: Option<Vec<f64>>) -> Result<(), String> {
    use crate::seam_map::{EdgeOpts, role_kind, seam_edge, set_edges};
    let (seamed, pocket, lap, a_a) = w;
    let name = b.name.clone();
    let o = |out| EdgeOpts { out: Some(out), avoid: avoid.clone(), ..Default::default() };
    let es = if seamed {
        let k = role_kind(seam, 'a', key);
        let (pk, a) = (pocket, a_a);
        vec![
            seam_edge(&name, "left", k, key, pk, None, &[(pk, a), (pk, a + length)], &o((-1.0, 0.0)))?,
            seam_edge(&name, "right", k, key, pk, None, &[(pk + depth, a), (pk + depth, a + length)], &o((1.0, 0.0)))?,
        ]
    } else {
        let dx = if a_a > 0.0 { a_a } else { 0.0 };
        let dy = if lap > 0.0 { lap } else { 0.0 };
        vec![
            seam_edge(&name, "left", if lap > 0.0 { "lap" } else { "plain" }, key, dy, None, &[(dx, dy), (dx + length, dy)], &o((0.0, -1.0)))?,
            seam_edge(&name, "right", "plain", key, 0.0, None, &[(dx, dy + depth), (dx + length, dy + depth)], &o((0.0, 1.0)))?,
        ]
    };
    set_edges(b, es);
    Ok(())
}

/// A cheek's seam edge: the male tab on a seamed elbow, plain on a weld / lap one.
pub(crate) fn cheek_edge(name: &str, edge: &str, c: &Ctx, net: &[(f64, f64)], hint: (f64, f64), avoid: Option<Vec<f64>>) -> Result<Value, String> {
    let kind = if c.seamed { crate::seam_map::role_kind(c.seam, 'b', &c.seam_key) } else { "plain" };
    crate::seam_map::seam_edge(name, edge, kind, &c.seam_key, if c.seamed { c.tab } else { 0.0 }, None, net, &crate::seam_map::EdgeOpts { out: Some(hint), avoid, ..Default::default() })
}

/// Link cheeks to wraps; a weld / lap elbow's joints say "family": "weld".
pub(crate) fn cheek_wrap_joints(blanks: &mut [Blank], pairs: &[crate::seam_map::EdgePair], c: &Ctx) -> Result<Vec<Value>, String> {
    let mut joints = crate::seam_map::link(blanks, pairs, &c.seam_key)?;
    if !c.seamed {
        for j in &mut joints {
            j["family"] = Value::String("weld".into());
        }
    }
    Ok(joints)
}

pub fn square_throat_heel(item: &Item, std: &Standards, probe: bool) -> Result<PatternResult, String> {
    let ab = item_num(item, "width").ok_or("no width was given - this fitting needs its width (in inches)")?;
    let d = item_num(item, "depth").ok_or("no depth was given - this fitting needs its depth (in inches)")?;
    let fit = fit_params(item);
    let bc = fp_num(&fit, "throat_vertical");
    let cd = fp_num(&fit, "throat_horizontal");
    let de = match fp_num(&fit, "upper_width") {
        v if v != 0.0 => v,
        _ => ab,
    };
    let angle = match fp_num(&fit, "angle_deg") {
        v if v != 0.0 => v,
        _ => 90.0,
    };
    if ab.min(de).min(d) <= 0.0 || bc < 0.0 || cd < 0.0 {
        return Err("square throat & heel elbow needs positive lower width (AB), upper width (DE) and depth, and throat legs (BC, CD) of zero or more".into());
    }
    if !(15.0..=90.0 + 1e-9).contains(&angle) {
        return Err("square throat & heel elbow angle must be between 15 and 90 degrees - use the radius elbow for a turn over 90 degrees".into());
    }
    let square = (angle - 90.0).abs() < 1e-9;
    let (u_b, n_b) = if square {
        ((1.0, 0.0), (0.0, -1.0))
    } else {
        let th = angle.to_radians();
        ((th.sin(), th.cos()), (th.cos(), -th.sin()))
    };
    let (u_a, n_a): (V2, V2) = ((0.0, 1.0), (1.0, 0.0));
    let c = ctx(item, std)?;
    let (tab, seamed) = (c.tab, c.seamed);
    let (hold_a, hold_b) = (c.hold_a, c.hold_b);
    let taper_ta = park_taper(c.ea, c.taper_t, c.taper_c);
    let taper_tb = park_taper(c.eb, c.taper_t, c.taper_c);
    let (run_a, run_b) = (tab * taper_ta, tab * taper_tb);
    let run = run_a.max(run_b);
    let run_c = tab * c.taper_c;
    let ext_a = if per_strip_end(c.ea) { c.a_a } else { 0.0 };
    let ext_b = if per_strip_end(c.eb) { c.a_b } else { 0.0 };
    if seamed {
        if bc + ext_a - tab - run_c <= hold_a + run + 1e-9 {
            return Err(format!("throat vertical BC {}\" too short for the {}\" seam tab + corner-notch termination", fmt_g(bc), fmt_g(tab)));
        }
        if cd + ext_b - tab - run_c <= hold_b + run + 1e-9 {
            return Err(format!("throat horizontal CD {}\" too short for the {}\" seam tab + corner-notch termination", fmt_g(cd), fmt_g(tab)));
        }
        if bc + de - tab - run_c <= hold_a + run + 1e-9 || ab + cd - tab - run_c <= hold_b + run + 1e-9 {
            return Err("heel run too short for the seam-tab corner-notch terminations".into());
        }
        if ab <= hold_a + run + 1e-9 || de <= hold_b + run + 1e-9 {
            return Err("opening too small for the seam-tab terminations".into());
        }
    }
    let a = (0.0, 0.0);
    let b = (ab, 0.0);
    let cc = vadd(b, &[(bc, u_a)]);
    let dd = vadd(cc, &[(cd, u_b)]);
    let e = vadd(dd, &[(de, (-n_b.0, -n_b.1))]);
    let f = if square { (0.0, bc + de) } else { vadd(e, &[(-e.0 / u_b.0, u_b)]) };
    let leg_a = f.1;
    let leg_b = (e.0 - f.0) * u_b.0 + (e.1 - f.1) * u_b.1;
    let heel_side_b = (-n_b.0, -n_b.1);
    let (af, fe, bcm, cdm) = (dist(a, f), dist(f, e), dist(b, cc), dist(cc, dd));
    let (clip_a, clip_b) = flange_clips(&c);
    let chain_a = band_end_chain(std, c.ea, c.a_a);
    let chain_b = band_end_chain(std, c.eb, c.a_b);
    let seam_chamfer = num(c.seam, "notch_chamfer_45", 0.0);
    let seam_splay = num(c.seam, "notch_splay_deg", 2.0);
    let kw = WrapKw {
        seamed,
        pocket: c.pocket,
        lap: c.lap,
        relief: c.relief,
        ea: pocket_end(c.ea),
        eb: pocket_end(c.eb),
        a_a: c.a_a,
        a_b: c.a_b,
        clip_a,
        clip_b,
        taper_t: Some(wrap_taper(c.ea, taper_ta)),
        taper_tb: Some(wrap_taper(c.eb, taper_tb)),
        chain_a,
        chain_b,
        chamfer_45: seam_chamfer,
        splay_deg: if seam_splay != 0.0 { seam_splay } else { 2.0 },
    };
    let wrap_is_clean = |piece: &str, l1: f64, l2: f64| wrapper_blank(piece, l1 + l2, d, &kw, &[l1]).is_ok_and(|w| first_defect(&w.outline).is_none());
    if leg_a <= 1e-9 || leg_b <= 1e-9 {
        let wh = if leg_a <= 1e-9 { "behind opening A" } else { "past opening B" };
        let why = format!("the two heel walls would meet {wh} (the heel leg on that side works out to {})", shop_inches(leg_a.min(leg_b)));
        return Err(turn_refusal(item, std, ab, de, angle, probe, &why));
    }
    // the cheek walk
    let mut pts: Vec<Pt> = Vec::new();
    let mut add = |p: V2| {
        let q = Pt::new(p.0, p.1);
        if pts.last().is_none_or(|l| q.dist(*l) > 1e-9) {
            pts.push(q);
        }
    };
    let kind = if seamed && tab > 0.0 { "male" } else { "plain" };
    let opening = |add: &mut dyn FnMut(V2), p: V2, q: V2, e: V2, o: V2, al: f64, clip: bool, chain: Option<Chain>, width: f64, label: &str, e_end: &Obj| -> Result<(), String> {
        if al <= 0.0 {
            return Ok(());
        }
        let dp = band_points(Some(e_end), kind, Pt::new(p.0, p.1), e, o, al);
        let dq = band_points(Some(e_end), kind, Pt::new(q.0, q.1), (-e.0, -e.1), o, al);
        if dp.is_some() || dq.is_some() {
            // a shop-drawn corner: its lines from the net corner to the cut edge
            match dp {
                Some(d) => d.iter().for_each(|r| add((r.x, r.y))),
                None => add(vadd(p, &[(al, o)])),
            }
            match dq {
                Some(d) => d.iter().rev().for_each(|r| add((r.x, r.y))),
                None => add(vadd(q, &[(al, o)])),
            }
            return Ok(());
        }
        if clip {
            if width <= 2.0 * al + 1e-9 {
                return Err(format!(
                    "{label} opening {}\" too narrow for a {}\" flange corner clip on both sides (needs > {}\")",
                    fmt_g(width),
                    fmt_g(al),
                    fmt_g(2.0 * al)
                ));
            }
            add(vadd(p, &[(al, e), (al, o)]));
            add(vadd(q, &[(-al, e), (al, o)]));
        } else if let Some((xw, yw, xd, yd)) = chain {
            add(vadd(p, &[(xw, e), (yw, o)]));
            add(vadd(p, &[(xw + xd, e), (yw + yd, o)]));
            add(vadd(q, &[(-xw - xd, e), (yw + yd, o)]));
            add(vadd(q, &[(-xw, e), (yw, o)]));
        } else {
            add(vadd(p, &[(al, o)]));
            add(vadd(q, &[(al, o)]));
        }
        Ok(())
    };
    let flush_a = hold_a < -1e-9;
    let flush_b = hold_b < -1e-9;
    if !flush_a {
        add(a);
    }
    opening(&mut add, a, b, n_a, (-u_a.0, -u_a.1), c.a_a, clip_a, chain_a, ab, "lower", c.ea)?;
    if !flush_a {
        add(b);
    }
    if seamed && tab > 0.0 {
        if !flush_a {
            add(vadd(b, &[(hold_a, u_a)]));
        }
        add(vadd(b, &[(tab, n_a), (hold_a + run_a, u_a)]));
        for q in corner_meet(cc, (-u_a.0, -u_a.1), n_a, u_b, n_b, tab, run_c, true) {
            add(q);
        }
        add(vadd(dd, &[(-(hold_b + run_b), u_b), (tab, n_b)]));
        add(vadd(dd, &[(-hold_b, u_b)]));
    } else {
        add(cc);
    }
    if !flush_b {
        add(dd);
    }
    opening(&mut add, dd, e, heel_side_b, u_b, c.a_b, clip_b, chain_b, de, "upper", c.eb)?;
    if !flush_b {
        add(e);
    }
    if seamed && tab > 0.0 {
        add(vadd(e, &[(-hold_b, u_b)]));
        add(vadd(e, &[(-(hold_b + run_b), u_b), (tab, heel_side_b)]));
        for q in corner_meet(f, u_b, heel_side_b, (-u_a.0, -u_a.1), (-n_a.0, -n_a.1), tab, run_c, false) {
            add(q);
        }
        add(vadd(a, &[(-tab, n_a), (hold_a + run_a, u_a)]));
        if !flush_a {
            add(vadd(a, &[(hold_a, u_a)]));
        }
    } else {
        add(f);
    }
    let raw = Path::polygon(&drop_collinear(&pts));
    let rb = raw.bbox();
    let (x0, y0) = (rb[0], rb[1]);
    let cheek = raw.normalized();
    let cb = cheek.bbox();
    let mir_shift = (cb[2], 0.0 - cb[1]);
    let symmetric = (bc - cd).abs() < 1e-9 && (ab - de).abs() < 1e-9;
    let cheek_blank = |name: &str, path: Path| {
        let mut bl = Blank::new(name, path);
        bl.set("piece", name);
        bl.set_f64("AB", ab);
        bl.set_f64("BC", bcm);
        bl.set_f64("CD", cdm);
        bl.set_f64("DE", de);
        bl.set_f64("AF", af);
        bl.set_f64("FE", fe);
        bl.set("seamed", seamed);
        bl
    };
    let cheeks = if symmetric {
        vec![cheek_blank("CHK1", cheek.clone()), cheek_blank("CHK2", cheek)]
    } else {
        let mir = mirror(&cheek);
        let mut l = cheek_blank("CHK-L", cheek);
        l.set("hand", "left");
        let mut r = cheek_blank("CHK-R", mir);
        r.set("hand", "right");
        vec![l, r]
    };
    let (heel_len, thrt_len) = (af + fe, bcm + cdm);
    let mut thrt = wrapper_blank("THRT", thrt_len, d, &kw, &[bcm])?;
    thrt.set("piece", "THRT");
    thrt.set_f64("dev_len", thrt_len);
    thrt.set("seamed", seamed);
    thrt.set_f64("pocket", if seamed { c.pocket } else { 0.0 });
    let mut heel = wrapper_blank("HEEL", heel_len, d, &kw, &[af])?;
    heel.set("piece", "HEEL");
    heel.set_f64("dev_len", heel_len);
    heel.set("seamed", seamed);
    heel.set_f64("pocket", if seamed { c.pocket } else { 0.0 });
    for (piece, wb, lg1, lg2) in [("HEEL", &heel, af, fe), ("THRT", &thrt, bcm, cdm)] {
        if first_defect(&wb.outline).is_none() {
            continue;
        }
        if probe {
            return Err("probe: the wrap does not cut clean".into());
        }
        let mut found = None;
        for k in 1..=(12 * 16) {
            let ext = k as f64 / 16.0;
            if wrap_is_clean(piece, lg1, lg2 + ext) {
                found = Some(("B", ext));
                break;
            }
            if wrap_is_clean(piece, lg1 + ext, lg2) {
                found = Some(("A", ext));
                break;
            }
        }
        let word = if piece == "HEEL" { "heel" } else { "throat" };
        let Some((side, ext)) = found else {
            return Err(format!(
                "the {word} wrap's cut crosses itself at these sizes - its break notch runs into the pocket strip ending at an opening; lengthen the throat legs or turn the elbow further"
            ));
        };
        let leg = if side == "B" { lg2 } else { lg1 };
        return Err(format!(
            "the {word} wrap's leg at opening {side} is only {} - too short for its break notch and the pocket strip ending at opening {side}; lengthen throat leg {side} by at least {}{}",
            shop_inches(leg),
            shop_inches((ext * 16.0).ceil() / 16.0),
            if piece == "HEEL" && !square { " or turn the elbow further" } else { "" }
        ));
    }
    if !square && cheeks.iter().any(|ch| first_defect(&ch.outline).is_some()) {
        return Err(turn_refusal(item, std, ab, de, angle, probe, "the cheek's heel corner would run into an opening (a heel leg comes out too short)"));
    }
    // the seam map: the cheek's heel run E -> F -> A and throat run B -> C -> D (net)
    // against the HEEL / THRT pieces; the mirrored right cheek carries it reflected
    let mut cheeks = cheeks;
    let mv = |q: V2| (q.0 - x0, q.1 - y0);
    let (heel_net, thr_net) = ([mv(e), mv(f), mv(a)], [mv(b), mv(cc), mv(dd)]);
    let h_hint = (-n_a.0 + heel_side_b.0, -n_a.1 + heel_side_b.1);
    let t_hint = (n_a.0 + n_b.0, n_a.1 + n_b.1);
    let (c0, c1) = (cheeks[0].name.clone(), cheeks[1].name.clone());
    let base = vec![cheek_edge(&c0, "heel", &c, &heel_net, h_hint, Some(vec![fe]))?, cheek_edge(&c0, "throat", &c, &thr_net, t_hint, Some(vec![bcm]))?];
    let other: Vec<Value> = if symmetric {
        base.iter().map(|e| {
            let mut e = e.clone();
            e["piece"] = Value::String(c1.clone());
            e
        }).collect()
    } else {
        crate::seam_map::shifted(&crate::seam_map::mirrored_x(&base, Some(&c1)), mir_shift.0, mir_shift.1)
    };
    crate::seam_map::set_edges(&mut cheeks[0], base);
    crate::seam_map::set_edges(&mut cheeks[1], other);
    wrap_seam_edges(&mut thrt, thrt_len, d, &c, Some(vec![bcm]))?;
    wrap_seam_edges(&mut heel, heel_len, d, &c, Some(vec![af]))?;
    let mut res = PatternResult::new("elbow_sq_throat_heel");
    res.blanks.extend(cheeks);
    res.blanks.push(thrt);
    res.blanks.push(heel);
    let pr = |a: &str, b: &str, w: &str, s: &str| crate::seam_map::pair((a, b), (w, s));
    res.joints = cheek_wrap_joints(&mut res.blanks, &[pr(&c0, "heel", "HEEL", "left"), pr(&c1, "heel", "HEEL", "right"), pr(&c0, "throat", "THRT", "left"), pr(&c1, "throat", "THRT", "right")], &c)?;
    let label = text(c.seam, "label", &c.seam_key).to_string();
    res.notes.push(format!(
        "Square throat & heel elbow (Fig 36): lower {}, throat {} x {}, upper {}, depth {}, turn {} deg",
        fmt_g(ab),
        fmt_g(bc),
        fmt_g(cd),
        fmt_g(de),
        fmt_g(d),
        fmt_g(angle)
    ));
    res.notes.push(format!(
        "heel piece {} (AF {} + FE {}), bend at F; throat piece {} (BC {} + CD {}), bend at C",
        fmt_g(heel_len),
        fmt_g(af),
        fmt_g(fe),
        fmt_g(thrt_len),
        fmt_g(bcm),
        fmt_g(cdm)
    ));
    res.notes.push(if symmetric { "two identical cheeks".into() } else { "mirrored cheeks: one left, one right (p.67 note — unequal throat legs/openings)".to_string() });
    res.notes.push(if seamed {
        format!("seamed ({label}): male tab on the cheek A-F-E and B-C-D runs, female pocket on the heel/throat pieces (the duct construction standard 05 sec 4.2 / shop rule)")
    } else {
        format!("weld/lap construction ({label})")
    });
    res.notes.push("corners cut so the tab cuts run in and meet AT the net corner — inside corner C clears the overlap square fully; outside corner F unchanged (tapers already met at the corner)".into());
    res.notes.push("heel/throat pieces V-notched at each break mark on both pocket edges (apex on the break line, depth = pocket, near-parallel pocket-class splay)".into());
    res.warnings.push("square throat & heel elbow: cheek + wrap SIZES are checked against real cut parts; the corner rule / break-notch PROFILES are still carried over from the measured radius-elbow family — FIRST ARTICLE on the first cut of a new size, verify the corners".into());
    if !square {
        res.warnings.push(format!(
            "{} deg square throat & heel elbow: the 90 deg construction turned to {} deg (heel leg = throat leg + W tan(angle/2), inside-corner V arm = tab / tan(notch/2 - taper/2)); the 45 deg turn is checked against real cut 45s (all four pieces within 0.0024){}",
            fmt_g(angle),
            fmt_g(angle),
            if (angle - 45.0).abs() < 1e-6 { "" } else { " - other angles are the same construction with no reference cut part yet: FIRST ARTICLE before production" }
        ));
    }
    flange_warnings(&c, &mut res.warnings);
    Ok(res)
}

pub(crate) fn flange_warnings(c: &Ctx, out: &mut Vec<String>) {
    let (clip_a, clip_b) = flange_clips(c);
    for (tag, e, clip, allow) in [("end_a", c.ea, clip_a, c.a_a), ("end_b", c.eb, clip_b, c.a_b)] {
        if !clip {
            continue;
        }
        let lab = text(e, "label", "");
        out.push(if c.seamed {
            format!("{tag} '{lab}' flange ({}\"): far corner of the cheek end-edge extension cuts the MEASURED 45-deg corner_clip_45 diagonal; the near corner, at the seam-tab taper touchdown, has no reference cut part and keeps the existing square-extension construction. Wrapper ends meet the female pocket seam strip on both long edges (an open flange-meets-seam-strip case) — square wrapper end, no clip. VERIFY first article.", fmt_g(allow))
        } else {
            format!("{tag} '{lab}' flange ({}\"), weld/lap construction: cheek far corner and wrapper flush (non-lap) corner both cut the MEASURED 45-deg corner_clip_45 diagonal; the wrapper's lap-edge corner keeps its own existing measured lean unchanged. No square-throat/heel elbow with a raw flange has been checked against a cut part — VERIFY first article.", fmt_g(allow))
        });
    }
}

/// The square throat with its own heel radius (90 degrees only).
pub fn sq_throat_radius_heel(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let w = item_num(item, "width").ok_or("no width was given - this fitting needs its width (in inches)")?;
    let d = item_num(item, "depth").ok_or("no depth was given - this fitting needs its depth (in inches)")?;
    let fit = fit_params(item);
    let rh = match fp_num(&fit, "heel_radius") {
        v if v != 0.0 => v,
        _ => w,
    };
    let s = fp_num(&fit, "throat_leg");
    let theta = fit.get("angle").filter(|v| !v.is_null() && v.as_str() != Some("")).and_then(as_f64).unwrap_or(90.0);
    if w <= 0.0 || d <= 0.0 {
        return Err("square-throat elbow needs positive width and depth".into());
    }
    if (theta - 90.0).abs() > 1e-9 {
        return Err(format!(
            "square-throat/radius-heel construction is 90 deg only (p.162: S is defined for the 90 deg bend) — got {} deg - use the Sq throat & heel elbow for 15 to 90 degrees or the radius elbow for other turns",
            fmt_g(theta)
        ));
    }
    if rh <= 0.0 {
        return Err(format!("heel radius {} is not a size - type the heel radius as a positive number of inches", fmt_g(rh)));
    }
    if s < 0.0 {
        return Err(format!("throat leg S is negative ({}): the ARM (face-to-face) must be at least the heel radius Rh — arm = Rh + S", fmt_g(s)));
    }
    let leg = s + rh - w;
    if leg < -1e-9 {
        return Err(format!(
            "throat leg S {} too short for heel radius {} vs width {}: needs S >= width - heel_radius ({})",
            fmt_g(s),
            fmt_g(rh),
            fmt_g(w),
            fmt_g(w - rh)
        ));
    }
    let leg = leg.max(0.0);
    let c = ctx(item, std)?;
    let (tab, seamed, hold_a, hold_b) = (c.tab, c.seamed, c.hold_a, c.hold_b);
    let run = tab * c.taper_t;
    let run_c = tab * c.taper_c;
    let over_a = seamed && hold_a <= 1e-12 && c.a_a > 0.0;
    let over_b = seamed && hold_b <= 1e-12 && c.a_b > 0.0;
    if seamed {
        for (tag, hold, over) in [("A", hold_a, over_a), ("B", hold_b, over_b)] {
            if !over && s - hold - run < -1e-9 {
                return Err(format!("end {tag}: heel straight S {}\" too short for the seam-tab termination (needs > {:.3}\")", fmt_g(s), hold + run));
            }
        }
        if leg > 1e-9 {
            let req_a = tab + run_c + if over_a { 0.0 } else { hold_a + run };
            let req_b = tab + run_c + if over_b { 0.0 } else { hold_b + run };
            if leg - req_a < -1e-9 || leg - req_b < -1e-9 {
                return Err(format!(
                    "throat leg {}\" too short for the seam-tab corner-notch terminations (each leg needs {:.3}\" past the connector hold on its shorter side)",
                    fmt_g(leg),
                    req_a.max(req_b)
                ));
            }
        }
    }
    let p = Pt::new;
    let add = |pts: &mut Vec<Pt>, q: Pt| {
        if pts.last().is_none_or(|l| q.dist(*l) > 1e-9) {
            pts.push(q);
        }
    };
    let mut ents: Vec<Entity> = Vec::new();
    let emit = |ents: &mut Vec<Entity>, pts: &[Pt]| {
        for w in pts.windows(2) {
            if w[0].dist(w[1]) > 1e-9 {
                ents.push(Line::new(w[0], w[1]).into());
            }
        }
    };
    let c_net = rh - w;
    let c_cut = c_net - tab;
    let (t_a, h_a, h_b, t_b) = (p(c_net, -s), p(rh, -s), p(-s, rh), p(-s, c_net));
    let (td_a, td_b) = (-s - run, -s - run);
    let end_edge = |thr: Pt, heel: Pt, over: bool, e: &Obj, allow: f64, end: char, clip: bool| -> Result<Vec<Pt>, String> {
        let (n_out, td_t, td_h) = if end == 'A' { ((0.0, -1.0), (c_net, td_a), (rh, td_a)) } else { ((-1.0, 0.0), (td_b, c_net), (td_b, rh)) };
        let (u_t, u_h) = if end == 'A' { ((1.0, 0.0), (-1.0, 0.0)) } else { ((0.0, 1.0), (0.0, -1.0)) };
        if !over && allow > 0.0 && draws(e, "plain") {
            // a shop-drawn plain corner on the square extension
            let (a_t, a_h) = if end == 'A' { (p(c_net, -s), p(rh, -s)) } else { (p(-s, c_net), p(-s, rh)) };
            let mut seq = vec![thr];
            seq.extend(band_points(Some(e), "plain", a_t, u_t, n_out, allow).unwrap_or_default());
            seq.extend(band_points(Some(e), "plain", a_h, u_h, n_out, allow).unwrap_or_default().into_iter().rev());
            seq.push(heel);
            return Ok(seq);
        }
        if !over {
            let mut seq = vec![thr];
            if allow > 0.0 {
                let span = rh - c_net;
                if clip {
                    if span <= 2.0 * allow + 1e-9 {
                        return Err(format!(
                            "square-throat/radius-heel leg {}\" too narrow for a {}\" flange corner clip on both sides (needs > {}\")",
                            fmt_g(span),
                            fmt_g(allow),
                            fmt_g(2.0 * allow)
                        ));
                    }
                    if end == 'A' {
                        seq.extend([p(c_net + allow, -s - allow), p(rh - allow, -s - allow)]);
                    } else {
                        seq.extend([p(-s - allow, c_net + allow), p(-s - allow, rh - allow)]);
                    }
                } else if end == 'A' {
                    seq.extend([p(c_net, -s - allow), p(rh, -s - allow)]);
                } else {
                    seq.extend([p(-s - allow, c_net), p(-s - allow, rh)]);
                }
            }
            seq.push(heel);
            return Ok(seq);
        }
        let pt = |v: V2| p(v.0, v.1);
        let rel = sub(e, "corner_relief");
        let depth_e = rel.map_or(allow, |r| num(r, "wall_h", 1.125));
        let d_t = band_points(Some(e), "male", pt(td_t), u_t, n_out, depth_e);
        let d_h = band_points(Some(e), "male", pt(td_h), u_h, n_out, depth_e);
        if d_t.is_some() || d_h.is_some() {
            // a shop-drawn corner from each touchdown to the cut edge
            let mut seq = vec![pt(td_t)];
            match d_t {
                Some(d) => seq.extend(d),
                None => seq.push(p(td_t.0 + depth_e * n_out.0, td_t.1 + depth_e * n_out.1)),
            }
            match d_h {
                Some(d) => seq.extend(d.into_iter().rev()),
                None => seq.push(p(td_h.0 + depth_e * n_out.0, td_h.1 + depth_e * n_out.1)),
            }
            seq.push(pt(td_h));
            return Ok(seq);
        }
        Ok(match rel {
            Some(rel) => {
                let [mid_t, cor_t] = relief_chain(td_t, u_t, n_out, rel);
                let [mid_h, cor_h] = relief_chain(td_h, u_h, n_out, rel);
                vec![pt(td_t), pt(mid_t), pt(cor_t), pt(cor_h), pt(mid_h), pt(td_h)]
            }
            None => vec![pt(td_t), p(td_t.0 + allow * n_out.0, td_t.1 + allow * n_out.1), p(td_h.0 + allow * n_out.0, td_h.1 + allow * n_out.1), pt(td_h)],
        })
    };
    let (clip_a, clip_b) = flange_clips(&c);
    let (clip_a, clip_b) = (clip_a && !seamed, clip_b && !seamed);
    emit(&mut ents, &end_edge(t_a, h_a, over_a, c.ea, c.a_a, 'A', clip_a)?);
    if seamed && tab > 0.0 {
        let r_cut = rh + tab;
        let mut seq = Vec::new();
        if over_a {
            add(&mut seq, p(rh, td_a));
            add(&mut seq, p(r_cut, -s));
        } else {
            add(&mut seq, p(rh, -s));
            add(&mut seq, p(rh, -s + hold_a));
            add(&mut seq, p(r_cut, -s + hold_a + run));
        }
        add(&mut seq, p(r_cut, 0.0));
        emit(&mut ents, &seq);
        ents.push(Arc::new(p(0.0, 0.0), r_cut, 0.0, 90.0).into());
        let mut seq = vec![p(0.0, r_cut)];
        if over_b {
            add(&mut seq, p(-s, r_cut));
            add(&mut seq, p(td_b, rh));
        } else {
            add(&mut seq, p(-s + hold_b + run, r_cut));
            add(&mut seq, p(-s + hold_b, rh));
            add(&mut seq, p(-s, rh));
        }
        emit(&mut ents, &seq);
    } else {
        let mut seq = vec![h_a];
        add(&mut seq, p(rh, 0.0));
        emit(&mut ents, &seq);
        ents.push(Arc::new(p(0.0, 0.0), rh, 0.0, 90.0).into());
        let mut seq = vec![p(0.0, rh)];
        add(&mut seq, h_b);
        emit(&mut ents, &seq);
    }
    let mut eb_edge = end_edge(t_b, h_b, over_b, c.eb, c.a_b, 'B', clip_b)?;
    eb_edge.reverse();
    emit(&mut ents, &eb_edge);
    if seamed && tab > 0.0 && leg > 1e-9 {
        let mut seq = Vec::new();
        if over_b {
            add(&mut seq, p(td_b, c_net));
            add(&mut seq, p(-s, c_cut));
        } else {
            add(&mut seq, p(-s, c_net));
            add(&mut seq, p(-s + hold_b, c_net));
            add(&mut seq, p(-s + hold_b + run, c_cut));
        }
        for q in corner_meet((c_net, c_net), (-1.0, 0.0), (0.0, -1.0), (0.0, -1.0), (-1.0, 0.0), tab, run_c, true) {
            add(&mut seq, p(q.0, q.1));
        }
        if over_a {
            add(&mut seq, p(c_cut, -s));
            add(&mut seq, p(c_net, td_a));
        } else {
            add(&mut seq, p(c_cut, -s + hold_a + run));
            add(&mut seq, p(c_net, -s + hold_a));
            add(&mut seq, t_a);
        }
        emit(&mut ents, &seq);
    } else {
        let mut seq = vec![t_b];
        if leg > 1e-9 {
            add(&mut seq, p(c_net, c_net));
        }
        add(&mut seq, t_a);
        emit(&mut ents, &seq);
    }
    let raw = Path::new(ents, true);
    let rb = raw.bbox();
    let (x0, y0) = (rb[0], rb[1]);
    let cheek = raw.normalized();
    let arc_len = rh * std.arc_radians(90.0);
    let heel_len = arc_len + 2.0 * s;
    let thrt_len = 2.0 * leg;
    let mut res = PatternResult::new("radius_elbow");
    for name in ["CHK1", "CHK2"] {
        let mut b = Blank::new(name, cheek.clone());
        b.set("piece", name);
        b.set_f64("heel_r", rh);
        b.set_f64("throat_leg", s);
        b.set_f64("leg", leg);
        b.set_f64("sweep_deg", 90.0);
        b.set("seamed", seamed);
        res.blanks.push(b);
    }
    let kw = WrapKw {
        seamed,
        pocket: c.pocket,
        lap: c.lap,
        relief: c.relief,
        ea: c.ea.clone(),
        eb: c.eb.clone(),
        a_a: c.a_a,
        a_b: c.a_b,
        clip_a,
        clip_b,
        taper_t: None,
        taper_tb: None,
        chain_a: None,
        chain_b: None,
        chamfer_45: 0.0,
        splay_deg: 2.0,
    };
    if thrt_len > 1e-9 {
        let mut b = wrapper_blank("THRT", thrt_len, d, &kw, &[leg])?;
        b.set("piece", "THRT");
        b.set_f64("dev_len", thrt_len);
        b.set_f64("leg", leg);
        b.set("seamed", seamed);
        b.set_f64("pocket", if seamed { c.pocket } else { 0.0 });
        res.blanks.push(b);
    }
    let divs: Vec<f64> = if s > 1e-9 { vec![s, s + arc_len] } else { vec![] };
    let mut b = wrapper_blank("HEEL", heel_len, d, &kw, &divs)?;
    b.set("piece", "HEEL");
    b.set_f64("dev_len", heel_len);
    b.set_f64("arc_len", arc_len);
    b.set_f64("straight", s);
    b.set_f64("radius", rh);
    b.set("seamed", seamed);
    b.set_f64("pocket", if seamed { c.pocket } else { 0.0 });
    res.blanks.push(b);
    // the seam map: the cheek's heel run (plane A -> arc -> plane B) and throat legs
    // against the HEEL / THRT pieces
    let mut hp = vec![(rh - x0, -s - y0), (rh - x0, 0.0 - y0)];
    hp.extend(crate::seam_map::arc_pts(0.0, 0.0, rh, 0.0, 90.0, 0.25).into_iter().map(|(x, y)| (x - x0, y - y0)));
    hp.extend([(0.0 - x0, rh - y0), (-s - x0, rh - y0)]);
    let tp = [(-s - x0, c_net - y0), (c_net - x0, c_net - y0), (c_net - x0, -s - y0)];
    for bl in res.blanks.iter_mut().filter(|b| b.name == "CHK1" || b.name == "CHK2") {
        let nm = bl.name.clone();
        let mut es = vec![cheek_edge(&nm, "heel", &c, &hp, (1.0, 1.0), None)?];
        if leg > 1e-9 {
            es.push(cheek_edge(&nm, "throat", &c, &tp, (-1.0, -1.0), Some(vec![leg]))?);
        }
        crate::seam_map::set_edges(bl, es);
    }
    let mut pairs = Vec::new();
    if let Some(t) = res.blanks.iter_mut().find(|b| b.name == "THRT") {
        wrap_seam_edges(t, thrt_len, d, &c, Some(vec![leg]))?;
        pairs.push(crate::seam_map::pair(("CHK1", "throat"), ("THRT", "left")));
        pairs.push(crate::seam_map::pair(("CHK2", "throat"), ("THRT", "right")));
    }
    if let Some(h) = res.blanks.iter_mut().find(|b| b.name == "HEEL") {
        wrap_seam_edges(h, heel_len, d, &c, if s > 1e-9 { Some(vec![s, s + arc_len]) } else { None })?;
    }
    pairs.push(crate::seam_map::pair(("CHK1", "heel"), ("HEEL", "left")));
    pairs.push(crate::seam_map::pair(("CHK2", "heel"), ("HEEL", "right")));
    res.joints = cheek_wrap_joints(&mut res.blanks, &pairs, &c)?;
    let label = text(c.seam, "label", &c.seam_key).to_string();
    res.notes.push(format!("Square throat / radius heel elbow: {} x {}, heel R {}, throat legs {} (S {}), 90 deg", fmt_g(w), fmt_g(d), fmt_g(rh), fmt_g(leg), fmt_g(s)));
    res.notes.push(format!("heel stretchout {heel_len:.4} = pi/2 x Rh + 2S; throat stretchout {thrt_len:.4}"));
    res.notes.push(if seamed {
        format!("seamed ({label}): male tab on the cheek heel and throat runs, female pocket on the heel and throat pieces")
    } else {
        format!("weld/lap construction ({label})")
    });
    res.warnings.push("square-throat/radius-heel elbow: cheek construction checked against real cut parts (corners, terminations, drive-relief ends); wrapper break-notch detailing and untested seam/connector combos still need a FIRST ARTICLE — verify before cutting production metal".into());
    flange_warnings(&c, &mut res.warnings);
    Ok(res)
}

/// The square throat & heel elbow as a job item.
pub fn sq_throat_heel_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let mut res = square_throat_heel(item, std, false).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    crate::patterns::vanes::add_vanes(&mut res, item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).unwrap_or("SQELB").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}
