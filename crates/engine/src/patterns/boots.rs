//! Boots: the two-piece constructions of a transition (`offset_boot_rect`).
//!
//! * `two_piece_u` - three faces chained into one U blank (two brake bends, V-notched
//!   connector strips at each bend, the tab on both free edges) + the flat BACK with
//!   the pocket on both edges. The back is held flat (offset_y = (d2 - d1) / 2).
//! * `two_piece_u_scoop` - a tapered boot: the U with raw free edges + a scoop whose
//!   wings lap the U's walls (lap tab at the trunk, relief chain at the register end,
//!   upstand u = `boot.scoop_register` - taper x tan(`cam.taper_deg`)).
//! * `two_piece_u_str` - the straight-collar boot: a U strip (leg | back | leg, the tab
//!   on both free edges, plumb then slant) + a plate that runs plumb for the straight
//!   collar and then scoops, braked once.
//!
//! The descriptor picks: straight collar when `straight` > 0 on a boot that tapers in
//! depth only, the scoop on any other taper, the plain U otherwise - each only when the
//! back is flat and the U blank fits usable stock; else four panels.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt, cut_entities};
use crate::job::{Item, fmt_g, item_num, item_str, num_value};
use crate::notch_designer::{band_lines, band_points, corner_kind};
use crate::patterns::transition_pitts::{Vec2, band_chain, band_corner, pitts_path, unit};
use crate::patterns::transition_rect::{Face, panel_outline_at, t10, transition_rect};
use crate::standards::{Obj, Standards, as_f64, num, sub, text, truthy};
use serde_json::Value;

const PERIMETER: [&str; 4] = ["BTM", "RGT", "TOP", "LFT"];

pub(crate) fn u_face_order(open_face: &str) -> Result<[&'static str; 3], String> {
    let i = PERIMETER.iter().position(|f| *f == open_face).ok_or_else(|| format!("u_open_face must be one of {PERIMETER:?}, got '{open_face}'"))?;
    Ok([PERIMETER[(i + 1) % 4], PERIMETER[(i + 2) % 4], PERIMETER[(i + 3) % 4]])
}

#[derive(Clone, Copy)]
pub(crate) struct Placed {
    pub p1: Pt,
    pub p2: Pt,
    pub q1: Pt,
    pub q2: Pt,
}

/// Lay the faces side by side, each sharing its left slant edge with the previous
/// face's right one.
pub(crate) fn place_chain(faces: &[&Face]) -> Result<Vec<Placed>, String> {
    let mut placed: Vec<Placed> = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        let (p1, p2, q1, q2) = (Pt::new(0.0, 0.0), Pt::new(f.wb, 0.0), Pt::new(f.skew, f.hs), Pt::new(f.skew + f.wt, f.hs));
        if k == 0 {
            placed.push(Placed { p1, p2, q1, q2 });
            continue;
        }
        let prev = placed[k - 1];
        let (tx, ty) = (prev.q2.x - prev.p2.x, prev.q2.y - prev.p2.y);
        let (sx, sy) = (q1.x - p1.x, q1.y - p1.y);
        let (lt, ls) = (tx.hypot(ty), sx.hypot(sy));
        if ls <= 1e-12 || lt <= 1e-12 {
            return Err(format!("degenerate corner edge at face {}", f.name));
        }
        if (lt - ls).abs() > 1e-6 * lt.max(ls).max(1.0) {
            return Err(format!("corner edge mismatch at face {}: {lt:.6} vs {ls:.6} - faces do not share an edge", f.name));
        }
        let cs = ((sx * tx + sy * ty) / (ls * lt)).clamp(-1.0, 1.0);
        let sn = (sx * ty - sy * tx) / (ls * lt);
        let xf = |p: Pt| {
            let (dx, dy) = (p.x - p1.x, p.y - p1.y);
            Pt::new(prev.p2.x + (dx * cs - dy * sn), prev.p2.y + (dx * sn + dy * cs))
        };
        placed.push(Placed { p1: xf(p1), p2: xf(p2), q1: xf(q1), q2: xf(q2) });
    }
    Ok(placed)
}

fn unit_pp(a: Pt, b: Pt) -> Result<Vec2, String> {
    let l = (b.x - a.x).hypot(b.y - a.y);
    if l <= 1e-12 {
        return Err("zero-length edge".into());
    }
    Ok(((b.x - a.x) / l, (b.y - a.y) / l))
}

/// (wall, diagonal, hinge) leg vectors of a relief chain.
fn relief_chain_vecs(c: &Obj) -> [Vec2; 3] {
    let leg = |l: &str, a: &str, ad: f64| {
        let (len, ang) = (num(c, l, 0.0), num(c, a, ad).to_radians());
        (len * ang.cos(), len * ang.sin())
    };
    [leg("wall_len", "wall_lean_deg", 0.0), leg("diag_len", "diag_deg", 30.0), leg("hinge_len", "hinge_deg", 0.0)]
}

fn chain_corner_pts(corner: Pt, allow: f64, u: Vec2, nrm: Vec2, chain: &Obj, quadrant: i32) -> Vec<Pt> {
    let [w, d, h] = relief_chain_vecs(chain);
    let flush = Pt::new(corner.x + allow * nrm.0, corner.y + allow * nrm.1);
    let mut pts = vec![flush];
    let mut p = flush;
    for (lx, ly) in [d, w, h] {
        if lx == 0.0 && ly == 0.0 {
            continue;
        }
        let (gx, gy) = if quadrant > 0 { (ly, -lx) } else { (-ly, -lx) };
        p = Pt::new(p.x + gx * (-u.0) + gy * nrm.0, p.y + gx * (-u.1) + gy * nrm.1);
        pts.push(p);
    }
    pts
}

fn chain_reach_past_fold(chain: Option<&Obj>, allow: f64) -> f64 {
    let Some(c) = chain else { return 0.0 };
    if allow <= 0.0 {
        return 0.0;
    }
    let [w, d, h] = relief_chain_vecs(c);
    let (mut run, mut deepest) = (0.0, 0.0f64);
    for (lx, _) in [d, w, h] {
        run += lx;
        deepest = deepest.max(run);
    }
    (deepest - allow).max(0.0)
}

fn lap_corner_pts(corner: Pt, allow: f64, u: Vec2, nrm: Vec2, spec: &Obj, inward: f64) -> Vec<Pt> {
    let leg = num(spec, "leg", 0.3178);
    let landing = num(spec, "landing", 0.1815);
    let lean = num(spec, "taper_deg", 5.0).to_radians().tan();
    let rise = (leg * leg - landing * landing).max(0.0).sqrt();
    let fold = Pt::new(corner.x + inward * landing * u.0, corner.y + inward * landing * u.1);
    let strip = Pt::new(fold.x + inward * allow * lean * u.0 + allow * nrm.0, fold.y + inward * allow * lean * u.1 + allow * nrm.1);
    let slant = Pt::new(corner.x - rise * nrm.0, corner.y - rise * nrm.1);
    vec![strip, fold, slant]
}

fn fold_notch_mouths(v: Pt, allow: f64, splay_deg: f64, seg_in: (Vec2, Vec2), seg_out: (Vec2, Vec2)) -> (Pt, Pt) {
    let ((ux, uy), (nx, ny)) = seg_in;
    let ((u2x, u2y), (n2x, n2y)) = seg_out;
    let half = allow * splay_deg.to_radians().tan();
    if u2x * nx + u2y * ny <= 1e-12 {
        return (Pt::new(v.x + allow * nx - half * ux, v.y + allow * ny - half * uy), Pt::new(v.x + allow * n2x + half * u2x, v.y + allow * n2y + half * u2y));
    }
    let (mut bx, mut by) = (nx + n2x, ny + n2y);
    let bl = bx.hypot(by);
    (bx, by) = (bx / bl, by / bl);
    let (mut px, mut py) = (-by, bx);
    if px * (ux + u2x) + py * (uy + u2y) < 0.0 {
        (px, py) = (-px, -py);
    }
    let (cs, sn) = (splay_deg.to_radians().cos(), splay_deg.to_radians().sin());
    let (d1x, d1y) = (bx * cs - px * sn, by * cs - py * sn);
    let (d2x, d2y) = (bx * cs + px * sn, by * cs + py * sn);
    let t1 = allow / (d1x * nx + d1y * ny);
    let t2 = allow / (d2x * n2x + d2y * n2y);
    (Pt::new(v.x + t1 * d1x, v.y + t1 * d1y), Pt::new(v.x + t2 * d2x, v.y + t2 * d2y))
}

fn fe<'a>(clip: bool, chain: Option<&'a Obj>, quadrant: i32, lap: Option<&'a Obj>, drawn: Option<(&'a Obj, &'static str)>) -> FreeEnd<'a> {
    FreeEnd { clip, chain, quadrant, lap, drawn }
}

/// One end treatment of a connector run's free end.
#[derive(Clone, Copy)]
struct FreeEnd<'a> {
    clip: bool,
    chain: Option<&'a Obj>,
    quadrant: i32,
    lap: Option<&'a Obj>,
    /// A shop-drawn corner: the connector and its corner kind.
    drawn: Option<(&'a Obj, &'static str)>,
}

/// Walk one connector edge of a chained blank (fold vertices in walk order), the
/// connector strip outside it, V-notched at every interior fold.
fn connector_run(verts: &[Pt], allow: f64, cutback: f64, splay_deg: f64, lead: FreeEnd, trail: FreeEnd) -> Result<Vec<Pt>, String> {
    if allow <= 0.0 {
        return Ok(verts.to_vec());
    }
    let n = verts.len();
    let mut segs = Vec::new();
    for i in 0..n - 1 {
        let (ux, uy) = unit_pp(verts[i], verts[i + 1])?;
        segs.push(((ux, uy), (uy, -ux)));
    }
    let mut pts = Vec::new();
    let ((u0x, u0y), (n0x, n0y)) = segs[0];
    // drawn corners, fold corner -> cut edge; none = the coded corner
    let lead_drawn = lead.drawn.and_then(|(e, k)| band_points(Some(e), k, verts[0], (u0x, u0y), (n0x, n0y), allow));
    if let Some(d) = lead_drawn {
        pts.push(verts[0]);
        pts.extend(d);
    } else if let Some(lap) = lead.lap {
        pts.extend(lap_corner_pts(verts[0], allow, (u0x, u0y), (n0x, n0y), lap, 1.0).into_iter().rev());
    } else if let Some(ch) = lead.chain {
        pts.extend(chain_corner_pts(verts[0], allow, (u0x, u0y), (n0x, n0y), ch, lead.quadrant).into_iter().rev());
    } else {
        let run = if lead.clip { allow } else { allow * t10() };
        let s = Pt::new(verts[0].x + cutback * u0x, verts[0].y + cutback * u0y);
        pts.push(s);
        pts.push(Pt::new(s.x + run * u0x + allow * n0x, s.y + run * u0y + allow * n0y));
    }
    for i in 0..n - 1 {
        let ((ux, uy), (nx, ny)) = segs[i];
        let v_end = verts[i + 1];
        if i < n - 2 {
            let (m_in, m_out) = fold_notch_mouths(v_end, allow, splay_deg, segs[i], segs[i + 1]);
            pts.extend([m_in, v_end, m_out]);
        } else if let Some(d) = trail.drawn.and_then(|(e, k)| band_points(Some(e), k, v_end, (-ux, -uy), (nx, ny), allow)) {
            pts.extend(d.into_iter().rev());
            pts.push(v_end);
        } else if let Some(lap) = trail.lap {
            pts.extend(lap_corner_pts(v_end, allow, (ux, uy), (nx, ny), lap, -1.0));
        } else if let Some(ch) = trail.chain {
            pts.extend(chain_corner_pts(v_end, allow, (ux, uy), (nx, ny), ch, trail.quadrant));
        } else {
            let run = if trail.clip { allow } else { allow * t10() };
            let e = Pt::new(v_end.x - cutback * ux, v_end.y - cutback * uy);
            pts.push(Pt::new(e.x - run * ux + allow * nx, e.y - run * uy + allow * ny));
            pts.push(e);
        }
    }
    Ok(pts)
}

fn slant_strip(a: Pt, b: Pt, width: f64, lo_sb: f64, hi_sb: f64) -> Result<Vec<Pt>, String> {
    if width <= 0.0 {
        return Ok(vec![]);
    }
    let l = (b.x - a.x).hypot(b.y - a.y);
    if lo_sb + hi_sb > l - 0.25 {
        return Err(format!("slant edge {l:.2}\" too short for the end allowances/setbacks ({lo_sb:.2} + {hi_sb:.2})"));
    }
    let (ux, uy) = unit_pp(a, b)?;
    let (nx, ny) = (uy, -ux);
    let d = width * t10();
    let at = |t: f64| Pt::new(a.x + ux * t, a.y + uy * t);
    let (lo, hi) = (lo_sb, l - hi_sb);
    Ok(vec![at(lo), Pt::new(at(lo + d).x + width * nx, at(lo + d).y + width * ny), Pt::new(at(hi - d).x + width * nx, at(hi - d).y + width * ny), at(hi)])
}

/// The chained U blank: outline + brake-bend lines.
pub(crate) fn chain_outline<'a>(placed: &[Placed], wl: f64, wr: f64, a_a: f64, a_b: f64, ea: &'a Obj, eb: &'a Obj, chain_a: Option<&'a Obj>, chain_b: Option<&'a Obj>) -> Result<ChainOut, String> {
    let cb_a = if a_a > 0.0 { num(ea, "end_cutback", 0.0) } else { 0.0 };
    let cb_b = if a_b > 0.0 { num(eb, "end_cutback", 0.0) } else { 0.0 };
    // drawn corners replace an end's coded free-edge corners (chain / lap / clip /
    // taper); end A's leading corner is the left free edge, end B's the right
    let ka = (corner_kind(wl, wr), corner_kind(wr, wl));
    let kb = (corner_kind(wr, wl), corner_kind(wl, wr));
    let drawn_a = a_a > 0.0 && [ka.0, ka.1].iter().any(|k| band_lines(Some(ea), k, a_a).is_some());
    let drawn_b = a_b > 0.0 && [kb.0, kb.1].iter().any(|k| band_lines(Some(eb), k, a_b).is_some());
    let chain_a = chain_a.filter(|_| !drawn_a);
    let chain_b = chain_b.filter(|_| !drawn_b);
    let big_ea = a_a.max(num(ea, "seam_setback", 0.0)) + chain_reach_past_fold(chain_a, a_a);
    let big_eb = a_b.max(num(eb, "seam_setback", 0.0)) + chain_reach_past_fold(chain_b, a_b);
    let (splay_a, splay_b) = (num(ea, "notch_splay_deg", 0.0), num(eb, "notch_splay_deg", 0.0));
    let mut bottom = vec![placed[0].p1];
    bottom.extend(placed.iter().map(|p| p.p2));
    let mut top = vec![placed[0].q1];
    top.extend(placed.iter().map(|p| p.q2));
    let mut pts: Vec<Pt> = Vec::new();
    let mut add = |p: Pt| {
        if pts.last().is_none_or(|l| p.dist(*l) > 1e-9) {
            pts.push(p);
        }
    };
    let (clip_a, clip_b) = (truthy(ea.get("corner_clip_45")), truthy(eb.get("corner_clip_45")));
    let lap_a = if a_a > 0.0 && !drawn_a { sub(ea, "lap_free_corner") } else { None };
    let lap_b = if a_b > 0.0 && !drawn_b { sub(eb, "lap_free_corner") } else { None };
    let dr = |on: bool, e: &'a Obj, k: &'static str| if on { Some((e, k)) } else { None };
    for p in connector_run(&bottom, a_a, cb_a, splay_a, fe(clip_a && wl <= 0.0, chain_a, -1, lap_a, dr(drawn_a, ea, ka.0)), fe(clip_a && wr <= 0.0, chain_a, 1, lap_a, dr(drawn_a, ea, ka.1)))? {
        add(p);
    }
    if chain_a.is_none() && lap_a.is_none() {
        add(bottom[bottom.len() - 1]);
    }
    let last = placed[placed.len() - 1];
    for p in slant_strip(last.p2, last.q2, wr, big_ea, big_eb)? {
        add(p);
    }
    if chain_b.is_none() {
        add(last.q2);
    }
    let rtop: Vec<Pt> = top.iter().rev().copied().collect();
    for p in connector_run(&rtop, a_b, cb_b, splay_b, fe(clip_b && wr <= 0.0, chain_b, 1, lap_b, dr(drawn_b, eb, kb.0)), fe(clip_b && wl <= 0.0, chain_b, -1, lap_b, dr(drawn_b, eb, kb.1)))? {
        add(p);
    }
    if chain_b.is_none() && lap_b.is_none() {
        add(top[0]);
    }
    for p in slant_strip(placed[0].q1, placed[0].p1, wl, big_eb, big_ea)? {
        add(p);
    }
    if chain_a.is_none() && lap_a.is_none() {
        add(placed[0].p1);
    }
    if pts.len() > 1 && pts[pts.len() - 1].dist(pts[0]) <= 1e-9 {
        pts.pop();
    }
    let n = pts.len();
    let path = Path::new(cut_entities((0..n).map(|i| Line::new(pts[i], pts[(i + 1) % n]).into()).collect()), true);
    let [x0, y0, _, _] = path.bbox();
    let path = path.moved(-x0, -y0);
    let mut bends = Vec::new();
    for pl in &placed[..placed.len() - 1] {
        let (a, b) = (pl.p2, pl.q2);
        let (ux, uy) = unit_pp(a, b)?;
        let l = (b.x - a.x).hypot(b.y - a.y);
        bends.push(Line::new(Pt::new(a.x + ux * a_a - x0, a.y + uy * a_a - y0), Pt::new(a.x + ux * (l - a_b) - x0, a.y + uy * (l - a_b) - y0)));
    }
    Ok((path, bends, (0.0 - x0, 0.0 - y0)))
}

/// A chained piece's outline, its bend lines and where the chain frame's origin lands in
/// the blank's frame (the seam map shifts by it).
pub(crate) type ChainOut = (Path, Vec<Line>, (f64, f64));

pub(crate) fn scoop_u(std: &Standards, dd: f64) -> Result<f64, String> {
    let boot = std.block("boot");
    if let Some(u) = boot.get("scoop_upstand").and_then(as_f64) {
        return Ok(u);
    }
    let register = num(boot, "scoop_register", 2.25);
    let u = register - dd * std.cam_num("taper_deg", 10.0).to_radians().tan();
    if u <= 0.0 {
        return Err(format!("boot scoop: taper {}\" leaves no register upstand (u <= 0) - VERIFY the construction", fmt_g(dd)));
    }
    Ok(u)
}

/// The scoop's outline (x along the girth, y across the width) and its girth.
fn scoop_outline(w: f64, d1: f64, d2: f64, length: f64, std: &Standards) -> Result<(Vec<Pt>, f64), String> {
    let boot = std.block("boot");
    let wing = num(boot, "scoop_wing", 1.25);
    let u = scoop_u(std, (d1 - d2).abs())?;
    let lap = num(std.end("lap_weld")?, "allow", 1.0);
    let lap_lean = num(boot, "scoop_lap_taper_deg", 5.0).to_radians().tan();
    let t10c = std.cam_num("taper_deg", 10.0).to_radians().tan();
    let t15 = num(boot, "scoop_register_splay_deg", 15.0).to_radians().tan();
    let chain = sub(std.block("elbow"), "cheek_end_relief").cloned().unwrap_or_default();
    let [(wx, wy), (dx, dy), _] = relief_chain_vecs(&chain);
    let dd = (d1 - d2).abs();
    let rise = length - u;
    if rise <= 0.0 {
        return Err(format!("boot scoop: length {} does not clear the {}\" register upstand", fmt_g(length), fmt_g(u)));
    }
    let g = lap + dd.hypot(rise) + u;
    let ws = w + 2.0 * wing;
    let chain_y = dy + wy;
    let half = |mirror: bool| -> Vec<Pt> {
        let pts = [
            Pt::new(g, wing + chain_y),
            Pt::new(g - dx, wing + wy),
            Pt::new(g - dx - wx, wing),
            Pt::new(g - dx - wx - wing * t15, 0.0),
            Pt::new(lap + wing * t10c, 0.0),
            Pt::new(lap, wing),
            Pt::new(0.0, wing + lap * lap_lean),
        ];
        if mirror { pts.iter().map(|p| Pt::new(p.x, ws - p.y)).collect() } else { pts.to_vec() }
    };
    let mut pts = half(false);
    pts.extend(half(true).into_iter().rev());
    Ok((pts, g))
}

/// The boot U + BACK (or U + SCOOP).
pub(crate) fn two_piece_u(item: &Item, std: &Standards, fs: &[Face], seam: &Obj, pocket: f64, tab: f64, ends: (&Obj, &Obj), a_a: f64, a_b: f64, dims: [f64; 7], chains: (Option<&Obj>, Option<&Obj>), want_scoop: bool) -> Result<PatternResult, String> {
    let [w1, d1, w2, d2, ox, oy, length] = dims;
    let (ea, eb) = ends;
    let open_face = item.get("u_open_face").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("TOP");
    let order = u_face_order(open_face)?;
    let by = |n: &str| fs.iter().find(|f| f.name == n).ok_or_else(|| format!("no face {n}"));
    let u_faces: Vec<&Face> = order.iter().map(|n| by(n)).collect::<Result<_, _>>()?;
    let back = by(open_face)?;
    let u_gender = item.get("u_gender").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("u_male");
    if u_gender != "u_female" && u_gender != "u_male" {
        return Err(format!("u_gender must be 'u_female' or 'u_male', got '{u_gender}'"));
    }
    let tapered = (d1 - d2).abs() > 1e-6 || (w1 - w2).abs() > 1e-6;
    let scoop_closer = want_scoop && tapered;
    let u_free_edge = item.get("u_free_edge").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(if scoop_closer { "raw" } else { "seamed" });
    if u_free_edge != "seamed" && u_free_edge != "raw" {
        return Err(format!("u_free_edge must be 'seamed' or 'raw', got '{u_free_edge}'"));
    }
    if scoop_closer && u_free_edge == "seamed" {
        return Err("boot U + SCOOP: the scoop's wings lap the U's free edges, so the U's free edges are cut raw (u_free_edge 'raw'); a seamed U needs the flat BACK".into());
    }
    if !scoop_closer && u_free_edge == "raw" {
        return Err("boot U + flat BACK: the BACK carries the pocket on both edges, so the U's free edges need the tab (u_free_edge 'seamed')".into());
    }
    let u_strip = if u_free_edge == "raw" {
        0.0
    } else if u_gender == "u_female" {
        pocket
    } else {
        tab
    };
    let back_strip = if u_gender == "u_female" { tab } else { pocket };
    let (u_label, back_label) = if u_gender == "u_female" { ("female", "male") } else { ("male", "female") };
    let placed = place_chain(&u_faces)?;
    let (u_outline, u_bends, u_origin) = chain_outline(&placed, u_strip, u_strip, a_a, a_b, ea, eb, chains.0, chains.1)?;
    let girth: f64 = u_faces.iter().map(|f| f.wb).sum();
    let mut res = PatternResult::new("boot_u");
    let mut u = Blank::new("U-PIECE", u_outline);
    let nb = u_bends.len();
    u.bend_lines = u_bends;
    u.set("panels", order.to_vec());
    u.set("piece_shape", "U");
    u.set("bends", nb);
    u.set_f64("girth_end_a", (girth * 1e4).round() / 1e4);
    u.set("seam_gender", if u_strip > 0.0 { u_label } else { "" });
    u.set_f64("seam_allow_each_edge", (u_strip * 1e4).round() / 1e4);
    res.blanks.push(u);
    let mut back_origin_of = None;
    let second = if want_scoop && tapered {
        let (s_pts, s_girth) = scoop_outline(w1, d1.max(d2), d1.min(d2), length, std)?;
        let boot = std.block("boot");
        let u_up = scoop_u(std, (d1 - d2).abs())?;
        let wing = num(boot, "scoop_wing", 1.25);
        let lap = num(std.end("lap_weld")?, "allow", 1.0);
        let ws = w1 + 2.0 * wing;
        let mut b = Blank::new("SCOOP", crate::patterns::panels_cheeks::closed_lines(&s_pts));
        b.bend_lines = vec![
            Line::new(Pt::new(lap, wing), Pt::new(lap, ws - wing)),
            Line::new(Pt::new(s_girth - u_up, wing), Pt::new(s_girth - u_up, ws - wing)),
            Line::new(Pt::new(lap, wing), Pt::new(s_girth - 1.125, wing)),
            Line::new(Pt::new(lap, ws - wing), Pt::new(s_girth - 1.125, ws - wing)),
        ];
        b.set("piece_shape", "scoop");
        b.set("bends", 4);
        b.set_f64("girth", (s_girth * 1e4).round() / 1e4);
        b.set_f64("width", (ws * 1e4).round() / 1e4);
        b.set_f64("wing", wing);
        b.set_f64("upstand", u_up);
        b
    } else {
        let (outline, back_origin) = panel_outline_at(back, back_strip, back_strip, a_a, a_b, ea, eb, chains.0, chains.1)?;
        back_origin_of = Some(back_origin);
        let mut b = Blank::new("BACK", outline);
        b.set("panel", back.name);
        b.set("piece_shape", "flat");
        b.set("bends", 0);
        b.set_f64("slant_height", (back.hs * 1e4).round() / 1e4);
        b.set_f64("girth", back.wb);
        b.set_f64("height", back.hs + a_a + a_b);
        b.set("seam_gender", back_label);
        b.set_f64("seam_allow_each_edge", (back_strip * 1e4).round() / 1e4);
        b
    };
    let second_name = second.name.clone();
    res.blanks.push(second);
    if let Some(back_origin) = back_origin_of {
        // the seam map: the U's two free edges lock to the BACK's two slants (a scoop's
        // wings lap raw U edges - no lock to publish there)
        use crate::seam_map::{EdgeOpts, pair, role_kind, ring_face, seam_edge, set_edges, slant_seam_edges};
        let seam_key = crate::job::item_str(item, "seam", "pittsburgh").to_string();
        let (dx, dy) = u_origin;
        let (p0, pn) = (placed[0], placed[placed.len() - 1]);
        let u_kind = if u_strip > 0.0 { role_kind(seam, if u_label == "female" { 'a' } else { 'b' }, &seam_key) } else { "plain" };
        let u_edges = vec![
            seam_edge("U-PIECE", "left", u_kind, &seam_key, u_strip, None, &[(p0.p1.x + dx, p0.p1.y + dy), (p0.q1.x + dx, p0.q1.y + dy)], &EdgeOpts { out: Some((-(p0.q1.y - p0.p1.y), p0.q1.x - p0.p1.x)), face: ring_face(u_faces[0].name), ..Default::default() })?,
            seam_edge("U-PIECE", "right", u_kind, &seam_key, u_strip, None, &[(pn.p2.x + dx, pn.p2.y + dy), (pn.q2.x + dx, pn.q2.y + dy)], &EdgeOpts { out: Some((pn.q2.y - pn.p2.y, -(pn.q2.x - pn.p2.x))), face: ring_face(u_faces[u_faces.len() - 1].name), ..Default::default() })?,
        ];
        let b_kind = role_kind(seam, if back_label == "female" { 'a' } else { 'b' }, &seam_key);
        let back_edges = slant_seam_edges((back.name, back.wb, back.wt, back.skew, back.hs), b_kind, &seam_key, back_strip, back_origin, Some("BACK"), None)?;
        set_edges(&mut res.blanks[0], u_edges);
        res.blanks[1].set("seam_edges", Value::Array(back_edges));
        res.joints = crate::seam_map::link(&mut res.blanks, &[pair(("U-PIECE", "right"), ("BACK", "left")), pair(("BACK", "right"), ("U-PIECE", "left"))], &seam_key)?;
    }
    let kind = if (w1 - w2).abs() < 1e-9 && (d1 - d2).abs() < 1e-9 && (ox.abs() > 1e-9 || oy.abs() > 1e-9) { "Offset" } else { "Transition" };
    res.kind = kind.to_string();
    res.notes.push(format!(
        "{kind} (BOOT, 2 piece: U + {second_name}): {}x{} -> {}x{}{} over {}\" - U piece carries {} with {nb} brake bends; flat back is {open_face}; 2 seams ({}: U={u_label}, BACK={back_label})",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        if ox != 0.0 || oy != 0.0 { format!(", offset ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() },
        fmt_g(length),
        order.join("+"),
        text(seam, "label", "")
    ));
    res.warnings.push("2-piece boot construction. A boot is commonly 2 pieces, one U-shaped, NOT the book's 4. The 'depends on size' half of the rule is the STOCK rule - if the three-sided blank exceeds usable stock, fall back to four pieces - and it is enforced in jobrun against cam.coil_width / cam.max_nest_x, not guessed here.".into());
    res.warnings.push("handedness is a SPEC, not an inference: U-piece MALE on both open edges, closer FEMALE on both. It runs opposite to the 4-piece larger-pair-female rule on purpose - different construction, different stated rule. u_gender='u_female' flips it if your shop builds it the other way.".into());
    res.warnings.push("no bend deduction is applied at the two brake corners (bend_model 'none'), matching straight_rect and the real cut parts - see the standards' bend._note".into());
    res.warnings.push("transition corner/taper details are inferred from the straight-duct rules - VERIFY the first cut article".into());
    if u_free_edge == "raw" {
        res.warnings.push("u_free_edge='raw': the U piece's free edges carry NO seam strip - they mate the SCOOP's folded wings as a plain lap. Spot-weld/screw the laps; no lock is cut.".into());
    }
    if tapered && [ea, eb].iter().any(|e| truthy(e.get("lap_free_corner"))) {
        res.warnings.push("The LAP-end free-edge corner cuts the MEASURED construction (0.3178 relief leg + lap allowance at 5.0 deg, ends.lap_weld.lap_free_corner). The landing can drift from one construction family to another, same as the S&D hinge - VERIFY on a new family.".into());
    }
    for (e, a) in [(ea, a_a), (eb, a_b)] {
        res.warnings.extend(crate::patterns::transition_rect::flange_seam_verify_warning(e, a, pocket, tab));
    }
    res.construction = Some("two_piece_u".into());
    Ok(res)
}

fn isect(p: Pt, u: Vec2, q: Pt, v: Vec2) -> Result<Pt, String> {
    let den = u.0 * v.1 - u.1 * v.0;
    if den.abs() < 1e-12 {
        return Err("boot: parallel construction lines".into());
    }
    let s = ((q.x - p.x) * v.1 - (q.y - p.y) * v.0) / den;
    Ok(Pt::new(p.x + s * u.0, p.y + s * u.1))
}

fn seg_x(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let r = (b.x - a.x, b.y - a.y);
    let s = (d.x - c.x, d.y - c.y);
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let qp = (c.x - a.x, c.y - a.y);
    let t = (qp.0 * s.1 - qp.1 * s.0) / den;
    let uu = (qp.0 * r.1 - qp.1 * r.0) / den;
    ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&uu)).then(|| Pt::new(a.x + t * r.0, a.y + t * r.1))
}

/// The straight-collar boot: U strip + plate.
pub(crate) fn boot_straight_collar(item: &Item, std: &Standards, seam: &Obj, pocket: f64, tab: f64, ea: &Obj, eb: &Obj, a_a: f64, a_b: f64) -> Result<PatternResult, String> {
    let d = item_num(item, "width").ok_or("no width was given")?;
    let w1 = item_num(item, "depth").ok_or("no depth was given")?;
    let d2 = item_num(item, "width2").filter(|v| *v != 0.0).unwrap_or(d);
    let w2 = item_num(item, "depth2").filter(|v| *v != 0.0).unwrap_or(w1);
    let hn = item_num(item, "length").ok_or("no length was given")?;
    let p = item_num(item, "straight").unwrap_or(0.0);
    if (d2 - d).abs() > 1e-9 {
        return Err(format!("straight-collar boot: the back is flat, D1 must equal D2 (got {} / {})", fmt_g(d), fmt_g(d2)));
    }
    if w2 >= w1 - 1e-9 {
        return Err(format!("straight-collar boot needs W2 < W1 - got W1 {}, W2 {}", fmt_g(w1), fmt_g(w2)));
    }
    if p <= 0.0 {
        return Err("straight-collar boot needs straight > 0".into());
    }
    if p >= hn - 0.5 {
        return Err(format!("straight {} (net) leaves no taper in the {} net length", fmt_g(p), fmt_g(hn)));
    }
    if a_a <= 0.0 || a_b <= 0.0 {
        return Err("straight-collar boot needs a connector on both ends (flange at the base, slip and drive at the collar)".into());
    }
    let mut warn_extra = Vec::new();
    let inset_b = num(eb, "design_inset", 0.0);
    let t = w1 - w2;
    let hs = hn - p;
    let s_len = t.hypot(hs);
    let (fl, cb) = (a_a, a_b);
    let ret = num(std.block("elbow"), "tab_return_deg", 15.0).to_radians();
    let seam_taper = num(seam, "taper_deg", 10.0).to_radians();
    let splay = num(seam, "notch_splay_deg", 5.0).to_radians();
    let chamfer = num(seam, "notch_chamfer_45", 0.0);
    let fl_lean = ea.get("strip_end_taper_deg").and_then(as_f64).unwrap_or_else(|| num(ea, "notch_splay_deg", 2.0)).to_radians();
    let nd = num(eb, "notch_depth", 0.0);
    let nick_depth = if nd != 0.0 { nd } else { cb };
    let nick_splay = num(eb, "notch_splay_deg", 15.0).to_radians();
    let chain_b = band_chain(eb, cb);
    let chain_taper = chain_b.as_ref().map(|c| num(c, "taper_deg", 15.0)).unwrap_or(15.0);
    let (y_fold, y_net, y_top) = (fl, fl + hn, fl + hn + cb);
    let (s1, s2, xm) = (w1, w1 + d, w1 + d / 2.0);
    // leg 1's left edge: collar band corner, tab return, break V, slant tab, flange
    let a = Pt::new(0.0, y_fold);
    let j = Pt::new(t, y_fold + hs);
    let c = Pt::new(t, y_net);
    let u_pl = (0.0, -1.0);
    let u_sl = unit(a.x - j.x, a.y - j.y);
    let n_pl = (-1.0, 0.0);
    let mut n_sl = (u_sl.1, -u_sl.0);
    if n_sl.0 > 0.0 {
        n_sl = (-n_sl.0, -n_sl.1);
    }
    let mut left = band_corner(c, (0.0, 1.0), (1.0, 0.0), cb, chain_b.as_ref(), chain_taper, Some(eb), "male");
    let r = Pt::new(c.x - tab, c.y - tab * ret.tan());
    left.push(r);
    let bis = unit(n_pl.0 + n_sl.0, n_pl.1 + n_sl.1);
    let (cs, sn) = (splay.cos(), splay.sin());
    let legs = [(bis.0 * cs - bis.1 * sn, bis.0 * sn + bis.1 * cs), (bis.0 * cs + bis.1 * sn, -bis.0 * sn + bis.1 * cs)];
    let tab_pl = Pt::new(j.x - tab, j.y);
    let tab_sl = Pt::new(j.x + tab * n_sl.0, j.y + tab * n_sl.1);
    let k = isect(tab_pl, u_pl, tab_sl, u_sl)?;
    let (mut on_pl, mut on_sl) = (Vec::new(), Vec::new());
    for lg in legs {
        let p_pl = isect(j, lg, tab_pl, u_pl)?;
        let p_sl = isect(j, lg, tab_sl, u_sl)?;
        if p_pl.y >= k.y - 1e-9 {
            on_pl.push(p_pl);
        } else {
            on_sl.push(p_sl);
        }
    }
    on_pl.sort_by(|p, q| q.y.total_cmp(&p.y));
    on_sl.sort_by(|p, q| q.y.total_cmp(&p.y));
    if let Some(first) = on_pl.first()
        && first.y > r.y - 1e-9
    {
        return Err(format!(
            "straight-collar boot: {}\" net of straight collar is too short for the seam tab's return + break V on the strip (needs about {:.2}\" net, {:.2}\" design); use a longer STR, or STR 0 for the scoop family",
            fmt_g(p),
            p + (first.y - r.y),
            p + (first.y - r.y) + inset_b
        ));
    }
    left.extend(on_pl);
    left.push(j);
    left.extend(on_sl);
    let (c1, s1n) = (seam_taper.cos(), seam_taper.sin());
    let cand1 = (n_sl.0 * c1 - n_sl.1 * s1n, n_sl.0 * s1n + n_sl.1 * c1);
    let cand2 = (n_sl.0 * c1 + n_sl.1 * s1n, -n_sl.0 * s1n + n_sl.1 * c1);
    let lean_dir = if cand1.1 > cand2.1 { cand1 } else { cand2 };
    left.push(isect(a, lean_dir, tab_sl, u_sl)?);
    left.push(a);
    left.push(Pt::new(a.x + fl * fl_lean.tan(), 0.0));
    let right: Vec<Pt> = left.iter().map(|q| Pt::new(2.0 * xm - q.x, q.y)).collect();
    let mut pts = left.clone();
    for sx in [s1, s2] {
        pts.extend([Pt::new(sx, 0.0), Pt::new(sx, fl), Pt::new(sx, 0.0)]);
    }
    pts.extend(right.iter().rev());
    let hw = nick_depth * nick_splay.tan();
    for sx in [s2, s1] {
        pts.extend([Pt::new(sx + hw, y_top), Pt::new(sx, y_top - nick_depth), Pt::new(sx - hw, y_top)]);
    }
    let strip = pitts_path(&pts);
    let [x0, y0, _, _] = strip.bbox();
    let strip = strip.moved(-x0, -y0);
    let strip_bends: Vec<Line> = [s1, s2].iter().map(|&sx| Line::new(Pt::new(sx - x0, fl - y0), Pt::new(sx - x0, y_net - y0))).collect();
    // the plate
    let wp = d + 2.0 * pocket;
    let x_net_b = cb;
    let x_fold = cb + p;
    let x_net_a = cb + p + s_len;
    let x_end = x_net_a + fl;
    let mut pp = band_corner(Pt::new(x_net_b, pocket), (-1.0, 0.0), (0.0, 1.0), cb, chain_b.as_ref(), chain_taper, Some(eb), "female");
    let taper_foot = Pt::new(x_net_b + pocket * chain_taper.to_radians().tan(), 0.0);
    let ch = chamfer;
    let half = ch + (pocket - ch) * splay.tan();
    let v_pts = [Pt::new(x_fold - half, 0.0), Pt::new(x_fold - half + ch, ch), Pt::new(x_fold, pocket), Pt::new(x_fold + half - ch, ch), Pt::new(x_fold + half, 0.0)];
    if v_pts[0].x >= taper_foot.x - 1e-9 {
        pp.push(taper_foot);
        pp.extend(v_pts);
    } else {
        let tap0 = Pt::new(x_net_b, pocket);
        let mut found = false;
        for (i0, i1) in [(0usize, 1usize), (1, 2)] {
            if let Some(hit) = seg_x(tap0, taper_foot, v_pts[i0], v_pts[i1]) {
                pp.push(hit);
                pp.extend(if i0 == 1 { &v_pts[2..] } else { &v_pts[1..] });
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!(
                "straight-collar boot: {}\" net of plumb leaves no room for the break V beside the collar band (needs about {:.2}\" net); use a longer STR, or STR 0 for the scoop family",
                fmt_g(p),
                half + pocket * chain_taper.to_radians().tan()
            ));
        }
        warn_extra.push(format!("straight-collar boot: the plumb ({}\" net) is shorter than the collar band relief + break V - the two reliefs are merged into one cut on the plate - VERIFY the first article", fmt_g(p)));
    }
    pp.push(Pt::new(x_net_a - pocket * seam_taper.tan(), 0.0));
    pp.push(Pt::new(x_net_a, pocket));
    pp.push(Pt::new(x_end, pocket + fl * fl_lean.tan()));
    let high: Vec<Pt> = pp.iter().rev().map(|q| Pt::new(q.x, wp - q.y)).collect();
    pp.extend(high);
    let plate = pitts_path(&pp);
    let drive_len = fl + hn + cb;
    let mut ub = Blank::new("U-PIECE", strip);
    ub.bend_lines = strip_bends;
    ub.set("piece_shape", "U");
    ub.set("panels", vec!["LFT", "BTM", "RGT"]);
    ub.set("bends", 2);
    ub.set_f64("girth_end_a", ((2.0 * w1 + d) * 1e4).round() / 1e4);
    ub.set("seam_gender", "male");
    ub.set_f64("seam_allow_each_edge", (tab * 1e4).round() / 1e4);
    ub.set_f64("height", (drive_len * 1e4).round() / 1e4);
    ub.set_f64("straight", (p * 1e4).round() / 1e4);
    ub.set_f64("scoop", (s_len * 1e4).round() / 1e4);
    let mut pb = Blank::new("PLATE", plate);
    pb.bend_lines = vec![Line::new(Pt::new(x_fold, pocket), Pt::new(x_fold, pocket + d))];
    pb.set("piece_shape", "plate");
    pb.set("panel", "TOP");
    pb.set("bends", 1);
    pb.set_f64("width", (wp * 1e4).round() / 1e4);
    pb.set_f64("length", (x_end * 1e4).round() / 1e4);
    pb.set("seam_gender", "female");
    pb.set_f64("seam_allow_each_edge", (pocket * 1e4).round() / 1e4);
    // the seam map: each leg's free edge (net collar corner C -> plumb foot J -> net
    // base corner A; leg 2 its mirror) locks into one of the plate's two long pocket
    // edges (net lines y = pocket / pocket + D from the collar net line to the fold)
    {
        use crate::seam_map::{EdgeOpts, role_kind, seam_edge, set_edges};
        let seam_key = crate::job::item_str(item, "seam", "lg_pittsburgh").to_string();
        let (t_kind, p_kind) = (role_kind(seam, 'b', &seam_key), role_kind(seam, 'a', &seam_key));
        let leg1_raw = [(t, y_net), (t, y_fold + hs), (0.0, y_fold)];
        let leg1: Vec<(f64, f64)> = leg1_raw.iter().map(|&(x, y)| (x - x0, y - y0)).collect();
        let leg2: Vec<(f64, f64)> = leg1_raw.iter().map(|&(x, y)| (2.0 * xm - x - x0, y - y0)).collect();
        let u_mid = (xm - x0, (y_fold + y_net) / 2.0 - y0);
        let ins = EdgeOpts { inside: Some(u_mid), ..Default::default() };
        set_edges(&mut ub, vec![seam_edge("U-PIECE", "left", t_kind, &seam_key, tab, None, &leg1, &ins)?, seam_edge("U-PIECE", "right", t_kind, &seam_key, tab, None, &leg2, &ins)?]);
        let o = |out| EdgeOpts { out: Some(out), ..Default::default() };
        set_edges(&mut pb, vec![
            seam_edge("PLATE", "left", p_kind, &seam_key, pocket, None, &[(x_net_b, pocket), (x_net_a, pocket)], &o((0.0, -1.0)))?,
            seam_edge("PLATE", "right", p_kind, &seam_key, pocket, None, &[(x_net_b, pocket + d), (x_net_a, pocket + d)], &o((0.0, 1.0)))?,
        ]);
    }
    let mut res = PatternResult::new("boot_u");
    res.blanks = vec![ub, pb];
    res.joints = crate::seam_map::link(&mut res.blanks, &[crate::seam_map::pair(("U-PIECE", "left"), ("PLATE", "left")), crate::seam_map::pair(("U-PIECE", "right"), ("PLATE", "right"))], crate::job::item_str(item, "seam", "lg_pittsburgh"))?;
    res.notes.push(format!(
        "Boot (strip + plate, straight collar): {}x{} -> {}x{} over {}\" net, straight {} net, scoop {s_len:.3} (taper {}) - the U is leg | back | leg with the tab on both free edges ({} male), the plate {} x {x_end:.3} (pocket both long edges, fold at {x_fold:.3})",
        fmt_g(w1),
        fmt_g(d),
        fmt_g(w2),
        fmt_g(d),
        fmt_g(hn),
        fmt_g(p),
        fmt_g(t),
        text(seam, "label", ""),
        fmt_g(wp)
    ));
    res.warnings = warn_extra;
    res.warnings.push("straight-collar boot: checked against real cut parts (strip + plate); the 5-deg flange-strip end lean (ends.flange_out.strip_end_taper_deg) is measured on that pair only - FIRST ARTICLE on any other job, check the flange corners".into());
    res.construction = Some("two_piece_u_str".into());
    Ok(res)
}

/// Does the boot's three-sided U blank fit the shop's usable stock? (fits, detail): the
/// U blank's size and the usable stock (3 places) and whether a piece may turn - the
/// notes quote them when the boot falls back to four pieces.
pub(crate) fn boot_blank_fits_stock(item: &Item, std: &Standards) -> Result<(bool, Value), String> {
    let cam = std.cam();
    let coil = num(cam, "coil_width", 0.0);
    let edge = cam.get("coil_edge_margin").and_then(as_f64).unwrap_or_else(|| num(cam, "sheet_margin", 0.0));
    let run = num(cam, "max_nest_x", 0.0);
    let end_margin = num(cam, "sheet_margin", 0.0);
    let (across, along) = (coil - 2.0 * edge, run - 2.0 * end_margin);
    let mut probe = item.clone();
    let w1 = item_num(item, "width").ok_or("width")?;
    let d1 = item_num(item, "depth").ok_or("depth")?;
    let w2 = item_num(item, "width2").filter(|v| *v != 0.0).unwrap_or(w1);
    let d2 = item_num(item, "depth2").filter(|v| *v != 0.0).unwrap_or(d1);
    let tapered = (d1 - d2).abs() > 1e-6 || (w1 - w2).abs() > 1e-6;
    if item_str(item, "u_free_edge", "") == "raw" && tapered {
        probe.insert("piece_construction".into(), Value::String("two_piece_u_scoop".into()));
    } else {
        probe.insert("piece_construction".into(), Value::String("two_piece_u".into()));
        probe.insert("u_free_edge".into(), Value::String("seamed".into()));
    }
    let res = transition_rect(&probe, std)?;
    let u = res.blanks.iter().find(|b| b.name == "U-PIECE").ok_or("no U piece")?;
    let (w, h) = u.size();
    let ok = |a: f64, b: f64| a <= along + 1e-9 && b <= across + 1e-9;
    let rot = num(cam, "allow_rotation", 0.0) as i64 != 0;
    let r3 = |x: f64| crate::nest::py_round(x, 3);
    Ok((ok(w, h) || (rot && ok(h, w)), serde_json::json!({"u_blank": [r3(w), r3(h)], "usable": [r3(along), r3(across)], "rotation_allowed": rot})))
}

/// A boot item as the transition reads it: the boot fitting, the back flat, the
/// straight collar as a top-level input.
pub(crate) fn boot_item(item: &Item) -> Item {
    let mut b = item.clone();
    if b.get("fitting_id").and_then(Value::as_str).is_none_or(str::is_empty) {
        b.insert("fitting_id".into(), Value::String("offset_boot_rect".into()));
    }
    b.entry("back_flat").or_insert(Value::from(1));
    if b.get("u_open_face").and_then(Value::as_str).is_none_or(str::is_empty) {
        b.insert("u_open_face".into(), Value::String("TOP".into()));
    }
    let d1 = item_num(item, "depth").unwrap_or(0.0);
    let d2 = item_num(item, "depth2").filter(|v| *v != 0.0).unwrap_or(d1);
    b.insert("offset_y".into(), num_value((d2 - d1) / 2.0));
    let st = item.get("fit_params").and_then(Value::as_object).and_then(|f| f.get("straight")).and_then(as_f64).unwrap_or(0.0);
    b.insert("straight".into(), num_value(st));
    b
}
