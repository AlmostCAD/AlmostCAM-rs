//! The angled square-to-rounds of the second batch: the round end tilted (about the
//! width or the depth axis) and / or offset, on a plane at 90 degrees to the square
//! (side outlet), raked like a shoe tap, or with the square twisted against the round.
//!
//! The construction is the shop's square-to-round U half (`square_to_round`): the two
//! net square corners of the half each fan to their quarter of the round, N equal true
//! chords per half, the seam splitting the depth sides at their midpoints. Every number
//! the flat needs is a distance between a square point and a round point, so the same
//! half is built with the round in a tilted (offset, twisted) frame:
//!
//! ```text
//!     square (z = 0):  corners A, B and seam feet S, S' (twist = turned about the
//!                      square's own centre, the square moved by minus the offset)
//!     round:           Q_j = C + R (cos phi_j e1 + sin phi_j e2), phi_j = pi + j pi / N
//! ```
//!
//! and the flat is the chain of triangles (S, A, Q_0) - fan A - (A, B, Q_h) - fan B -
//! (B, S', Q_N) laid side by side from their three side lengths: a path of triangles, so
//! the unfolding is exact for the faceted body (its miss from the smooth body is the
//! facet sagitta R (1 - cos(pi / 2N))). With no tilt, offset or twist it is the shop's
//! half. The second half is the fitting turned 180 degrees about its axis (offset and
//! tilt negated). The collar on the round is the shop's straight collar strip.
//!
//! Every result warns FIRST ARTICLE; refusals name the field, the limit and the way out.

use super::rect_transitions::{cf_num, cfg, py_float};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt, py_hypot, py_sq};
use crate::job::{Item, fmt_g};
use crate::notch_designer::{band_points, corner_kind};
use crate::outline_check::{Defect, first_defect};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_e;
use crate::patterns::square_to_round::{add, collar_blank, lap_foot, shop_chord_count};
use crate::seam_map::{piece_gender, role_kind};
use crate::standards::{Obj, Standards, as_f64, num, text, truthy};
use serde_json::{Value, json};
use std::f64::consts::PI;

type Res<T> = Result<T, String>;
type P2 = (f64, f64);
type P3 = (f64, f64, f64);

fn defaults() -> Obj {
    json!({"rim_clear": 0.25, "tilt_max_deg": 80.0, "twist_max_deg": 45.0, "shoe_rake_deg": 36.8699}).as_object().unwrap().clone()
}

fn cf(std: &Standards) -> Obj {
    cfg(std, "s2r", &defaults())
}

fn missing(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v == Some(&Value::String(String::new()))
}

fn first<'a>(vals: &[Option<&'a Value>]) -> Option<&'a Value> {
    vals.iter().copied().find(|v| !missing(*v)).flatten()
}

/// Limits on a number: more than, at least, at most.
#[derive(Default, Clone, Copy)]
struct Lim {
    gt: Option<f64>,
    ge: Option<f64>,
    le: Option<f64>,
}

/// A number field: a missing one takes `default` (none = needed), anything unreadable
/// or out of its limits is refused naming the field and the way out.
fn num_f(v: Option<&Value>, field: &str, default: Option<f64>, lim: Lim, fix: &str) -> Res<f64> {
    if missing(v) {
        return match default {
            Some(d) => Ok(d),
            None => Err(format!("{field} is needed - {}", if fix.is_empty() { "type it in the takeoff" } else { fix })),
        };
    }
    let v = v.unwrap();
    let x = py_float(v).filter(|x| x.is_finite()).ok_or_else(|| format!("{field} {} is not a number", py_repr(v)))?;
    let tail = if fix.is_empty() { String::new() } else { format!(" - {fix}") };
    if let Some(g) = lim.gt.filter(|g| x <= *g) {
        return Err(format!("{field} {} must be more than {}{tail}", fmt_g(x), fmt_g(g)));
    }
    if let Some(g) = lim.ge.filter(|g| x < *g) {
        return Err(format!("{field} {} must be {} or more{tail}", fmt_g(x), fmt_g(g)));
    }
    if let Some(g) = lim.le.filter(|g| x > *g) {
        return Err(format!("{field} {} must be {} or less{tail}", fmt_g(x), fmt_g(g)));
    }
    Ok(x)
}

/// Python's `str(first(v) or default).strip().lower()`.
fn word(v: Option<&Value>, default: &str) -> String {
    match first(&[v]) {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v).trim().to_lowercase(),
        _ => default.to_string(),
    }
}

fn fit(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

// ---------------------------------------------------------------------------------
// 3D points
// ---------------------------------------------------------------------------------

fn d3(a: P3, b: P3) -> f64 {
    (py_sq(a.0 - b.0) + py_sq(a.1 - b.1) + py_sq(a.2 - b.2)).sqrt()
}

/// (e1, e2, normal) of the round's plane after tilting it `tilt_deg` about the width
/// axis (x) or the depth axis (y).
fn rim_axes(tilt_deg: f64, about: &str) -> (P3, P3, P3) {
    let t = tilt_deg.to_radians();
    let (c, s) = (t.cos(), t.sin());
    if about == "width" { ((1.0, 0.0, 0.0), (0.0, c, s), (0.0, -s, c)) } else { ((c, 0.0, -s), (0.0, 1.0, 0.0), (s, 0.0, c)) }
}

fn rim_points(n: usize, r: f64, h: f64, tilt_deg: f64, about: &str) -> Vec<P3> {
    let (e1, e2, _) = rim_axes(tilt_deg, about);
    (0..=n)
        .map(|j| {
            let ph = PI + j as f64 * PI / n as f64;
            let (cp, sp) = (ph.cos(), ph.sin());
            (r * (cp * e1.0 + sp * e2.0), r * (cp * e1.1 + sp * e2.1), h + r * (cp * e1.2 + sp * e2.2))
        })
        .collect()
}

/// A, B, S, S' of the half (z = 0), the square moved by minus the offset and turned
/// `twist_deg` about its own centre.
fn square_points(width: f64, depth: f64, off: P2, twist_deg: f64) -> [P3; 4] {
    let (hw, hd) = (width / 2.0, depth / 2.0);
    let (ox, oy) = off;
    let t = twist_deg.to_radians();
    let (c, s) = (t.cos(), t.sin());
    let pt = |x: f64, y: f64| (-ox + x * c - y * s, -oy + x * s + y * c, 0.0);
    [pt(-hw, -hd), pt(hw, -hd), pt(-hw, 0.0), pt(hw, 0.0)]
}

fn dist(a: P2, b: P2) -> f64 {
    py_hypot(b.0 - a.0, b.1 - a.1)
}

fn unit(a: P2, b: P2) -> P2 {
    let d = dist(a, b);
    ((b.0 - a.0) / d, (b.1 - a.1) / d)
}

/// The point `r1` from `p1` and `r2` from `p2`, on the right of p1 -> p2 (the shop
/// half's own construction, its distances measured the Python way to the last bit).
fn circ2(p1: P2, r1: f64, p2: P2, r2: f64, want_left: bool) -> Res<P2> {
    let d = dist(p1, p2);
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let mut h2 = r1 * r1 - a * a;
    if h2 < 0.0 {
        if h2 < -1e-7 {
            return Err("square-to-round: the fan triangulation does not close (a ruling is shorter than its chord)".into());
        }
        h2 = 0.0;
    }
    let h = h2.sqrt();
    let (ux, uy) = ((p2.0 - p1.0) / d, (p2.1 - p1.1) / d);
    let (mx, my) = (p1.0 + a * ux, p1.1 + a * uy);
    Ok(if want_left { (mx - h * uy, my + h * ux) } else { (mx + h * uy, my - h * ux) })
}

// ---------------------------------------------------------------------------------
// the U half in 3D
// ---------------------------------------------------------------------------------

struct Half<'a> {
    lap: f64,
    band: f64,
    chain: Option<&'a Obj>,
    design_inset: f64,
    lap_taper_deg: f64,
    apex_over: f64,
    nick: f64,
    split_chord_extra: f64,
    min_chord: f64,
    end: Option<&'a Obj>,
}

struct Frame {
    a: P2,
    b: P2,
    /// The two seam feet: the near one (the lap's) and the far one.
    s: P2,
    sp: P2,
    top: Vec<P2>,
    chord: f64,
    fold_error: f64,
}

/// The flat outline of one U half (cut order from the lap's top corner along the round)
/// and its frame; every ruling is the 3D distance between its square point and its
/// round point.
fn u_half3d(sq: &[P3; 4], q: &[P3], k: &Half) -> Res<(Vec<P2>, Frame)> {
    let [a3, b3, s3, sp3] = *sq;
    let n = q.len() - 1;
    let hd = d3(s3, a3);
    let w = d3(a3, b3);
    let hd2 = d3(sp3, b3);
    let r0 = (k.lap, 0.0);
    let s = (k.lap, -d3(s3, q[0]));
    let la: Vec<f64> = q.iter().map(|&p| d3(a3, p)).collect();
    let lb: Vec<f64> = q.iter().map(|&p| d3(b3, p)).collect();
    let c = d3(q[0], q[1]);
    let h = n / 2;
    let a = circ2(s, hd, r0, la[0], false)?;
    let mut top = vec![r0];
    for &l in &la[1..=h] {
        let last = top[top.len() - 1];
        top.push(circ2(a, l, last, c, false)?);
    }
    let b = circ2(a, w, top[h], lb[h], false)?;
    for (j, &l) in lb.iter().enumerate().skip(h + 1) {
        let cc = if j == h + 1 { c + k.split_chord_extra } else { c };
        let last = top[top.len() - 1];
        top.push(circ2(b, l, last, cc, false)?);
    }
    let sp = circ2(b, hd2, top[n], d3(sp3, q[n]), false)?;
    let body = ((a.0 + b.0 + top[h].0) / 3.0, (a.1 + b.1 + top[h].1) / 3.0);

    // fold-back: every ruling the flat carries equals its 3D distance
    let mut errs: Vec<f64> = (0..=h).map(|j| (dist(a, top[j]) - la[j]).abs()).collect();
    errs.extend((h..=n).filter(|&j| j != h + 1 || k.split_chord_extra == 0.0).map(|j| (dist(b, top[j]) - lb[j]).abs()));
    errs.extend([
        (dist(s, a) - hd).abs(),
        (dist(a, b) - w).abs(),
        (dist(b, sp) - hd2).abs(),
        (dist(s, top[0]) - d3(s3, q[0])).abs(),
        (dist(sp, top[n]) - d3(sp3, q[n])).abs(),
    ]);
    let mut err = errs[0];
    for &e in &errs[1..] {
        if e > err {
            err = e;
        }
    }

    let out_normal = |u: P2, at: P2| {
        let mut nn = (-u.1, u.0);
        if (body.0 - at.0) * nn.0 + (body.1 - at.1) * nn.1 > 0.0 {
            nn = (-nn.0, -nn.1);
        }
        nn
    };
    let (u_a, u_b, u_c) = (unit(s, a), unit(a, b), unit(b, sp));
    let (o_a, o_b, o_c) = (out_normal(u_a, s), out_normal(u_b, a), out_normal(u_c, b));
    let seam_up = unit(s, r0);

    let mut pts: Vec<P2> = if k.lap > 0.0 { vec![(0.0, 0.0), r0] } else { vec![r0] };
    for j in 1..n - 1 {
        if j == h && k.nick > 0.0 {
            let (up, un) = (unit(top[j - 1], top[j]), unit(top[j], top[j + 1]));
            let (ml, mr) = (add(top[j], up, -k.nick), add(top[j], un, k.nick));
            let t = unit(ml, mr);
            let mut nin = (-t.1, t.0);
            if (body.0 - top[j].0) * nin.0 + (body.1 - top[j].1) * nin.1 < 0.0 {
                nin = (-nin.0, -nin.1);
            }
            pts.extend([ml, add(top[j], nin, k.nick), mr]);
        } else {
            pts.push(top[j]);
        }
    }
    if c >= k.min_chord || k.min_chord <= 0.0 {
        pts.push(top[n - 1]);
    }
    pts.push(top[n]);
    let frame = Frame { a, b, s, sp, top: top.clone(), chord: c, fold_error: err };

    if k.band <= 0.0 {
        pts.extend([sp, b, a, s]);
        if k.lap > 0.0 {
            pts.push(lap_foot(s, u_a, seam_up, k.lap, k.lap_taper_deg));
        }
        return Ok((pts, frame));
    }
    let chain = k.chain.cloned().unwrap_or_default();
    let cb = num(&chain, "cutback", 0.0);
    let diag_h = num(&chain, "diag_h", 0.0);
    let wall_h_total = chain.get("wall_h").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(k.band);
    let dd = num(&chain, "diag_deg", 30.0).to_radians();
    let run = diag_h * dd.tan();
    let wall_h = wall_h_total - diag_h;
    let lean = 0f64.max(cb - run);
    let p_flank = |net: P2, along: P2, out: P2| {
        let junction = add(add(net, along, lean), out, wall_h);
        vec![add(add(junction, along, run), out, diag_h), junction, net]
    };
    let j_flank = |net: P2, along: P2, out: P2, apex: P2, ww: P2| -> Res<Vec<P2>> {
        let wo = ww.0 * out.0 + ww.1 * out.1;
        if wo.abs() < 1e-9 {
            return Err("the band corner at a brake cannot be cut - the flat piece turns too sharply there; reduce the tilt, the twist or the offset".into());
        }
        let da = -((apex.0 - net.0) * out.0 + (apex.1 - net.1) * out.1);
        let spike = add(apex, ww, (k.design_inset + da) / wo);
        let junction = add(apex, ww, (wall_h + da) / wo);
        Ok(vec![add(add(junction, along, run), out, diag_h), junction, spike, apex])
    };
    let bis_in = |o1: P2, o2: P2| -> Res<P2> {
        let v = (-(o1.0 + o2.0), -(o1.1 + o2.1));
        let lv = py_hypot(v.0, v.1);
        if lv < 1e-9 {
            return Err("a square corner of this half folds flat on itself - reduce the tilt, the twist or the offset".into());
        }
        Ok((v.0 / lv, v.1 / lv))
    };
    let turn_a = u_a.0 * u_b.1 - u_a.1 * u_b.0;
    let turn_b = u_b.0 * u_c.1 - u_b.1 * u_c.0;
    let in_c = (-u_c.0, -u_c.1);
    // shop-drawn seam-end corners, as on the shop's half
    let drawn = |kind: &str, at: P2, u: P2, o: P2| band_points(k.end, kind, Pt::new(at.0, at.1), u, o, k.band).map(|v| v.into_iter().map(|q| (q.x, q.y)).collect::<Vec<P2>>());
    match drawn("plain", sp, in_c, o_c) {
        Some(d) => {
            pts.push(sp);
            pts.extend(d);
        }
        None => pts.extend([sp, add(add(sp, in_c, lean), o_c, wall_h), add(add(sp, in_c, lean), o_c, wall_h_total)]),
    }
    let apex_b = add(b, bis_in(o_b, o_c)?, k.apex_over);
    let (w_c, w_b) = if turn_b > 0.0 { (o_c, o_b) } else { (o_b, o_c) };
    pts.extend(j_flank(b, u_c, o_c, apex_b, w_c)?);
    pts.extend(j_flank(b, (-u_b.0, -u_b.1), o_b, apex_b, w_b)?.into_iter().rev().skip(1));
    let apex_a = add(a, bis_in(o_a, o_b)?, k.apex_over);
    let (w_ba, w_ab) = if turn_a > 0.0 { (o_b, o_a) } else { (o_a, o_b) };
    pts.extend(j_flank(a, u_b, o_b, apex_a, w_ba)?);
    if turn_a > 0.0 {
        pts.push(a);
        pts.extend(p_flank(a, (-u_a.0, -u_a.1), o_a).into_iter().rev().skip(1));
    } else {
        pts.extend(j_flank(a, (-u_a.0, -u_a.1), o_a, apex_a, w_ab)?.into_iter().rev().skip(1));
    }
    match drawn(corner_kind(k.lap, 0.0), s, u_a, o_a) {
        Some(d) => {
            pts.extend(d.into_iter().rev());
            pts.push(s);
        }
        None => pts.extend([add(add(s, u_a, lean), o_a, wall_h_total), add(add(s, u_a, lean), o_a, wall_h), s]),
    }
    if k.lap > 0.0 {
        pts.push(lap_foot(s, u_a, seam_up, k.lap, k.lap_taper_deg));
    }
    Ok((pts, frame))
}

// ---------------------------------------------------------------------------------
// item -> parameters
// ---------------------------------------------------------------------------------

/// Everything one angled square-to-round is built from.
struct Setup {
    width: f64,
    depth: f64,
    dia: f64,
    height: f64,
    tilt: f64,
    about: &'static str,
    off: P2,
    twist: f64,
    kind: &'static str,
    label: &'static str,
    extra_notes: Vec<String>,
}

fn common(item: &Item, kind: &'static str, label: &'static str) -> Res<Setup> {
    let fp = fit(item);
    let pos = Lim { gt: Some(0.0), ..Default::default() };
    let width = num_f(item.get("width"), "width", None, pos, "type the square's width")?;
    let depth = num_f(item.get("depth"), "depth", None, pos, "type the square's depth")?;
    let dia = num_f(first(&[fp.get("dia"), item.get("dia"), item.get("diameter")]), "dia (round diameter)", None, pos, "type the round's diameter")?;
    let height = num_f(item.get("length"), "length (height to the round's centre)", None, pos, "type how high the round's centre stands above the square")?;
    let ox = num_f(first(&[fp.get("offset_x"), item.get("offset_x")]), "offset_x", Some(0.0), Lim::default(), "")?;
    let oy = num_f(first(&[fp.get("offset_y"), item.get("offset_y")]), "offset_y", Some(0.0), Lim::default(), "")?;
    Ok(Setup { width, depth, dia, height, tilt: 0.0, about: "width", off: (ox, oy), twist: 0.0, kind, label, extra_notes: Vec::new() })
}

fn about(fp: &Obj) -> Res<&'static str> {
    let a = word(fp.get("tilt_about"), "width");
    match a.as_str() {
        "w" | "x" | "width" => Ok("width"),
        "d" | "y" | "depth" => Ok("depth"),
        _ => Err(format!(
            "tilt_about {} is not an axis - choose width (the round leans toward the depth sides) or depth (toward the width sides)",
            py_repr(&Value::String(a))
        )),
    }
}

fn setup_angled(item: &Item, std: &Standards) -> Res<Setup> {
    let mut s = common(item, "s2r_angled", "Angled square to round")?;
    let c = cf(std);
    let fp = fit(item);
    let mx = cf_num(&c, "tilt_max_deg");
    s.tilt = num_f(
        fp.get("tilt_deg"),
        "tilt_deg",
        Some(0.0),
        Lim { ge: Some(-mx), le: Some(mx), ..Default::default() },
        &format!("the round can lean up to {} degrees from the square's normal; for a right-angled outlet use the Right angled square to round", fmt_g(mx)),
    )?;
    s.about = about(&fp)?;
    Ok(s)
}

fn setup_side_outlet(item: &Item, _std: &Standards) -> Res<Setup> {
    let mut s = common(item, "s2r_side_outlet", "Right angled square to round")?;
    let fp = fit(item);
    let side = word(fp.get("side"), "right");
    if !["right", "left", "front", "back"].contains(&side.as_str()) {
        return Err(format!("side {} is not a side - choose right, left, front or back", py_repr(&Value::String(side))));
    }
    let near = if side == "front" || side == "back" { s.depth / 2.0 } else { s.width / 2.0 };
    let reach = num_f(fp.get("reach"), "reach", Some(near), Lim { gt: Some(0.0), ..Default::default() }, "type the distance from the square's centre to the round's plane")?;
    if reach < near - 1e-9 {
        return Err(format!(
            "reach {} puts the round's plane inside the square's footprint (its {side} side is {} from the centre) - make the reach {} or more",
            shop_inches(reach),
            shop_inches(near),
            shop_inches(near)
        ));
    }
    if side == "right" || side == "left" {
        s.about = "depth";
        s.tilt = if side == "right" { 90.0 } else { -90.0 };
        let sign = if side == "right" { 1.0 } else { -1.0 };
        s.off = (sign * reach + s.off.0, s.off.1);
    } else {
        s.about = "width";
        s.tilt = if side == "back" { -90.0 } else { 90.0 };
        // tilt +90 about x puts the normal at -y (front); -90 at +y (back)
        let sign = if side == "back" { 1.0 } else { -1.0 };
        s.off = (s.off.0, sign * reach + s.off.1);
    }
    s.extra_notes.push(format!(
        "Round on a plane at 90 degrees to the square, {} out from the square's centre on the {side} (round centre {} up).",
        shop_inches(reach),
        shop_inches(s.height)
    ));
    Ok(s)
}

fn setup_shoed(item: &Item, std: &Standards) -> Res<Setup> {
    let mut s = common(item, "s2r_shoed", "Shoed square to round")?;
    let c = cf(std);
    let fp = fit(item);
    let rb = std.block("round_branch");
    let rb_num = |k: &str| -> Option<f64> {
        match rb.get(k) {
            Some(v) if truthy(Some(v)) => py_float(v),
            _ => Some(0.0),
        }
    };
    let (lead_rb, rise_rb) = match (rb_num("shoe_lead"), rb_num("shoe_height")) {
        (Some(a), Some(b)) => (a, b),
        _ => (0.0, 0.0),
    };
    let dflt = if lead_rb > 0.0 && rise_rb > 0.0 { lead_rb.atan2(rise_rb).to_degrees() } else { cf_num(&c, "shoe_rake_deg") };
    let rake = num_f(
        fp.get("rake_deg"),
        "rake_deg",
        Some(dflt),
        Lim { gt: Some(0.0), le: Some(cf_num(&c, "tilt_max_deg")), ..Default::default() },
        "the shoe's rake is the lean of the round from the square's normal",
    )?;
    s.tilt = rake;
    s.about = "depth";
    let lead = num_f(
        fp.get("lead"),
        "lead",
        Some(s.height * rake.to_radians().tan()),
        Lim { ge: Some(0.0), ..Default::default() },
        "type how far the round's centre travels from the toe edge",
    )?;
    let ox = -s.width / 2.0 + lead;
    s.off = (ox + s.off.0, s.off.1);
    s.extra_notes.push(format!(
        "Shoe: the round is raked {rake:.2} degrees toward +x (the width side) about the depth axis, its centre {} in from the toe edge (an axis started at the toe leaning at the rake); the rake defaults to atan(shoe_lead / shoe_height) of the standards' round_branch block.",
        shop_inches(lead)
    ));
    Ok(s)
}

fn setup_twisted(item: &Item, std: &Standards) -> Res<Setup> {
    let mut s = common(item, "s2r_twisted_offset", "Twisted offset square to round")?;
    let c = cf(std);
    let fp = fit(item);
    let mx = cf_num(&c, "twist_max_deg");
    s.twist = num_f(
        fp.get("twist_deg"),
        "twist_deg",
        Some(0.0),
        Lim { ge: Some(-mx), le: Some(mx), ..Default::default() },
        &format!("the square can turn up to {} degrees against the round", fmt_g(mx)),
    )?;
    s.extra_notes.push(format!(
        "Twisted: the square end is turned {} degrees about its own axis against the round's flats; the round is offset {} / {} in (width / depth).",
        fmt_g(s.twist),
        fmt_g(s.off.0),
        fmt_g(s.off.1)
    ));
    Ok(s)
}

// ---------------------------------------------------------------------------------
// build
// ---------------------------------------------------------------------------------

fn clearance_check(s: &Setup, c: &Obj) -> Res<()> {
    let r = s.dia / 2.0;
    let (e1, e2, _) = rim_axes(s.tilt, s.about);
    // the lowest rim point: z = H - R sqrt(e1z^2 + e2z^2)
    let zmin = s.height - r * py_hypot(e1.2, e2.2);
    let need = cf_num(c, "rim_clear");
    if zmin < need - 1e-9 {
        let h_ok = r * py_hypot(e1.2, e2.2) + need;
        return Err(format!(
            "the round's lowest point would stand {} above the square (it must clear it by {}) at a tilt of {} degrees - make the height {} or more, reduce the tilt, or use a smaller round",
            shop_inches(zmin.max(0.0)),
            shop_inches(need),
            fmt_g(s.tilt),
            shop_inches(h_ok)
        ));
    }
    Ok(())
}

fn path_of(pts: &[P2]) -> Path {
    let n = pts.len();
    let mut ents = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if py_hypot(b.0 - a.0, b.1 - a.1) > 1e-9 {
            ents.push(Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1)).into());
        }
    }
    Path::new(ents, true)
}

fn inside(poly: &[P2], p: P2) -> bool {
    let (x, y) = p;
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let ((x1, y1), (x2, y2)) = (poly[i], poly[(i + 1) % n]);
        if (y1 > y) != (y2 > y) {
            let xi = x1 + (y - y1) * (x2 - x1) / (y2 - y1);
            if x < xi {
                c = !c;
            }
        }
    }
    c
}

fn f_or(o: &Obj, k: &str) -> f64 {
    match o.get(k) {
        Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
        _ => 0.0,
    }
}

fn build(item: &Item, std: &Standards, s: Setup) -> Res<PatternResult> {
    let c = cf(std);
    let fp = fit(item);
    clearance_check(&s, &c)?;
    let seam_key = match item.get("seam") {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
        _ => "sq2r_half_lap".to_string(),
    };
    let seam = std.seam(&seam_key)?;
    if f_or(seam, "allow_b") != 0.0 {
        return Err(format!(
            "seam {} is cut on both edges - the angled square-to-round is built from the one-sided lap U half; pick the 1/2in Lap (sq-to-round) seam",
            py_repr(&Value::String(seam_key.clone()))
        ));
    }
    let end_a = match item.get("end_a") {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
        _ => "raw".to_string(),
    };
    let ea = std.end(&end_a)?;
    let band = f_or(ea, "allow");
    if band > 0.0 && !truthy(ea.get("corner_relief")) {
        let label = match ea.get("label") {
            Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
            _ => end_a.clone(),
        };
        return Err(format!(
            "a square-to-round's square end is built with Slip & Drive or a raw edge - the {label} connector is not built on it; pick Slip & Drive or Raw for the square end"
        ));
    }
    let n = shop_chord_count(std, s.width, s.depth, s.dia);
    let mark = match item.get("name").and_then(Value::as_str).filter(|v| !v.is_empty()) {
        Some(m) => m.to_string(),
        None => match s.kind {
            "s2r_angled" => "S2RA",
            "s2r_side_outlet" => "S2RS",
            "s2r_shoed" => "S2RH",
            _ => "S2RT",
        }
        .to_string(),
    };
    let sq = std.block("sq2r");
    let chain = if band > 0.0 { ea.get("corner_relief").and_then(Value::as_object) } else { None };
    let nick = f_or(std.block("cam"), "witness_nick_depth");
    let taper = match chain.and_then(|ch| ch.get("taper_deg")).or(seam.get("taper_deg")) {
        Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
        _ => 0.0,
    };
    let lap = f_or(seam, "allow_a");
    let k = Half {
        lap,
        band,
        chain,
        design_inset: f_or(ea, "design_inset"),
        lap_taper_deg: taper,
        apex_over: f_or(sq, "brake_apex_overshoot"),
        nick,
        split_chord_extra: f_or(sq, "split_chord_extra"),
        min_chord: f_or(sq, "min_chord"),
        end: Some(ea),
    };

    let mut halves: Vec<(Path, Vec<Line>, Frame)> = Vec::new();
    let mut nets: Vec<(Vec<P2>, Vec<P2>, P2)> = Vec::new();
    for hno in [1, 2] {
        let sgn = if hno == 1 { 1.0 } else { -1.0 };
        let off = (sgn * s.off.0, sgn * s.off.1);
        let sq3 = square_points(s.width, s.depth, off, s.twist);
        let q = rim_points(n, s.dia / 2.0, s.height, sgn * s.tilt, s.about);
        let (pts, frame) = u_half3d(&sq3, &q, &k)?;
        let x0 = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let y0 = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let pts: Vec<P2> = pts.iter().map(|p| (p.0 - x0, p.1 - y0)).collect();
        let a = (frame.a.0 - x0, frame.a.1 - y0);
        let b = (frame.b.0 - x0, frame.b.1 - y0);
        let folds: Vec<Line> = frame
            .top
            .iter()
            .enumerate()
            .map(|(j, q)| {
                let f = if j <= n / 2 { a } else { b };
                Line::new(Pt::new(f.0, f.1), Pt::new(q.0 - x0, q.1 - y0))
            })
            .collect();
        let outline = path_of(&pts);
        if let Some(d) = first_defect(&outline) {
            let (x, y) = match d {
                Defect::Crosses(x, y) | Defect::Touches(x, y) => (x, y),
            };
            return Err(format!(
                "half {hno} of this {} would cut across itself (near x {x:.2}, y {y:.2} on the flat) - reduce the tilt, the offset or the twist, make the fitting taller, or use a smaller round",
                s.label.to_lowercase()
            ));
        }
        // a fold line that leaves the metal means a fan triangle has turned over
        for ln in &folds {
            let (mx, my) = ((ln.a.x + ln.b.x) / 2.0, (ln.a.y + ln.b.y) / 2.0);
            if !inside(&pts, (mx + x0 - x0, my)) {
                return Err(format!(
                    "half {hno} of this {} folds back over itself (a fold line near x {mx:.2}, y {my:.2} on the flat runs off the metal) - make the fitting taller, reduce the tilt, the offset or the twist, or use a smaller round",
                    s.label.to_lowercase()
                ));
            }
        }
        // the two seam rulings, net, and a point in the body, in the half's frame
        let (top, h) = (&frame.top, frame.top.len() / 2);
        let mv = |q: P2| (q.0 - x0, q.1 - y0);
        let body = ((frame.a.0 + frame.b.0 + top[h].0) / 3.0 - x0, (frame.a.1 + frame.b.1 + top[h].1) / 3.0 - y0);
        nets.push((vec![mv(frame.s), mv(top[0])], vec![mv(frame.sp), mv(top[top.len() - 1])], body));
        halves.push((outline, folds, frame));
    }

    let kinds = [role_kind(seam, 'a', &seam_key).to_string(), role_kind(seam, 'b', &seam_key).to_string()];
    let mut seam_kinds: Vec<String> = kinds.to_vec();
    seam_kinds.sort();
    seam_kinds.dedup();
    let gender = piece_gender(&kinds);
    let chord = halves[0].2.chord;
    let facet = (s.dia / 2.0) * (1.0 - (PI / (2.0 * n as f64)).cos());
    let fold_err = halves.iter().map(|h| h.2.fold_error).fold(f64::NEG_INFINITY, |m, v| if v > m { v } else { m });
    let mut res = PatternResult::new(s.kind);
    for (i, (outline, folds, _)) in halves.into_iter().enumerate() {
        let pc = format!("PC {}", i + 1);
        let mut b = Blank::new(format!("{mark} {pc} OF 2"), outline);
        b.bend_lines = folds;
        b.set("piece_construction", "shop_u_3d");
        b.set("chords_per_half", n);
        b.set_f64("chord", chord);
        b.set_f64("net_height", s.height);
        b.set_f64("lap", lap);
        b.set_f64("band", band);
        b.set_f64("tilt_deg", s.tilt);
        b.set("tilt_about", s.about);
        b.set_f64("twist_deg", s.twist);
        b.set("seam_kinds", seam_kinds.clone());
        b.set("seam_gender", gender);
        // the seam map: each half laps its near seam and leaves the far seam bare
        let (near, far, body) = &nets[i];
        let o = crate::seam_map::EdgeOpts { inside: Some(*body), ..Default::default() };
        crate::seam_map::set_edges(&mut b, vec![
            crate::seam_map::seam_edge(&pc, "near", &kinds[0], &seam_key, lap, None, near, &o)?,
            crate::seam_map::seam_edge(&pc, "far", &kinds[1], &seam_key, f_or(seam, "allow_b"), None, far, &o)?,
        ]);
        res.blanks.push(b);
    }
    res.joints = crate::seam_map::link(&mut res.blanks, &[crate::seam_map::pair(("PC 1", "near"), ("PC 2", "far")), crate::seam_map::pair(("PC 2", "near"), ("PC 1", "far"))], &seam_key)?;
    let collar_on = match fp.get("collar") {
        None => true,
        Some(v) => truthy(Some(v)),
    };
    let mut collar_note = String::new();
    if collar_on {
        let opt = |k: &str| match fp.get(k) {
            Some(v) if truthy(Some(v)) => py_float(v),
            _ => None,
        };
        if let Some(cb) = collar_blank(std, s.dia, &mark, opt("collar_height"), opt("collar_lap")) {
            let m = |k: &str| cb.meta.get(k).and_then(as_f64).unwrap_or(0.0);
            collar_note = format!(
                "Round-end collar strip: {}\" x {:.3}\" (pi x dia) with a {}\" lap tab - a straight cylinder on the tilted rim, cut with the U pair.",
                fmt_g(m("collar_height")),
                m("length"),
                fmt_g(m("collar_lap"))
            );
            res.blanks.push(cb);
        }
    }
    res.notes.push(format!(
        "{}: {} x {} square to {}\" round, centre {}\" above the fold line; tilt {} deg about the {} axis, offset {} / {}, twist {} deg.",
        s.label,
        fmt_g(s.width),
        fmt_g(s.depth),
        fmt_g(s.dia),
        fmt_g(s.height),
        fmt_g(s.tilt),
        s.about,
        fmt_g(s.off.0),
        fmt_g(s.off.1),
        fmt_g(s.twist)
    ));
    res.notes.push(format!(
        "Shop U half generalised to a tilted round: exact fan triangulation, {n} equal true chords per half ({chord:.4}\"), every ruling the 3D distance between its square corner and its round point; the flat is the chain of triangles and unfolds exactly (fold-back {}\"); the faceted body is {facet:.4}\" inside the true round at the chord mid points.",
        py_e(fold_err, 1)
    ));
    res.notes.push(format!("{}\" lap on one seam edge ({}), the other bare - the two halves mate lap to bare.", fmt_g(lap), text(seam, "label", &seam_key)));
    res.notes.extend(s.extra_notes.iter().cloned());
    if band > 0.0 {
        res.notes.push(format!(
            "Square end: {}\" {} band with the measured corner chains at the seams and the two brakes.",
            fmt_g(band),
            text(ea, "label", &end_a)
        ));
    }
    if !collar_note.is_empty() {
        res.notes.push(collar_note);
    }
    res.notes.push("Fold lines are the fan rulings, not brake bends - scribe or omit; they are on the BEND layer.".into());
    res.warnings = std.unverified(&[&seam_key, &end_a, "raw"]).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    res.warnings.push(format!(
        "FIRST ARTICLE: no reference cut part exists for a {}. The U half is the shop's measured fan triangulation with the round in a tilted / offset / twisted frame - exact as a faceted body, but the lap, the band corners on a skewed half, the collar fit-up and the seam placement are unproven. Cut one in scrap first.",
        s.label.to_lowercase()
    ));
    if s.kind == "s2r_side_outlet" {
        res.warnings.push(format!(
            "VERIFY: right-angled outlet - the fan-triangulated body is exact as a faceted surface (fold-back {}\"); it differs from the smooth fan loft only by the {facet:.4}\" facet sagitta of the round. Which seam the shop splits it on is open.",
            py_e(fold_err, 1)
        ));
    }
    res.kind = s.label.to_string();
    Ok(res)
}

/// The round end tilted about the width or the depth axis, and / or offset.
pub fn build_s2r_angled(item: &Item, std: &Standards) -> Res<PatternResult> {
    build(item, std, setup_angled(item, std)?)
}

/// The round on a plane at 90 degrees to the square.
pub fn build_s2r_side_outlet(item: &Item, std: &Standards) -> Res<PatternResult> {
    build(item, std, setup_side_outlet(item, std)?)
}

/// The round raked like a shoe tap, its centre over the toe edge's axis.
pub fn build_s2r_shoed(item: &Item, std: &Standards) -> Res<PatternResult> {
    build(item, std, setup_shoed(item, std)?)
}

/// The round offset and the square twisted against it.
pub fn build_s2r_twisted_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    build(item, std, setup_twisted(item, std)?)
}

// ---------------------------------------------------------------------------------
// the true mesh (the same triangles in 3D)
// ---------------------------------------------------------------------------------

fn tris(sq: &[P3; 4], q: &[P3], n: usize) -> Vec<[P3; 3]> {
    let [a, b, s, sp] = *sq;
    let h = n / 2;
    let mut out = vec![[s, a, q[0]]];
    out.extend((0..h).map(|j| [a, q[j], q[j + 1]]));
    out.push([a, b, q[h]]);
    out.extend((h..n).map(|j| [b, q[j], q[j + 1]]));
    out.push([b, sp, q[n]]);
    out
}

fn mesh_of(item: &Item, std: &Standards, s: Setup, typ: &str) -> Res<crate::mesh3d::Mesh3D> {
    let c = cf(std);
    clearance_check(&s, &c)?;
    let n = shop_chord_count(std, s.width, s.depth, s.dia);
    let mut bld = crate::mesh3d::B::default();
    for hno in [1, 2] {
        let sgn = if hno == 1 { 1.0 } else { -1.0 };
        let sq = square_points(s.width, s.depth, (sgn * s.off.0, sgn * s.off.1), s.twist);
        let q = rim_points(n, s.dia / 2.0, s.height, sgn * s.tilt, s.about);
        for t in tris(&sq, &q, n) {
            let p: Vec<P3> = t.iter().map(|p| (sgn * p.0, sgn * p.1, p.2)).collect();
            bld.add_tri(p[0], p[1], p[2], &format!("U HALF {hno}"));
        }
    }
    // the round collar: a short cylinder on the rim along its normal
    let ch = std.block("sq2r").get("collar_height").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0);
    let collar = match item.get("fit_params").filter(|v| truthy(Some(v))).and_then(|v| v.as_object()) {
        Some(fp) => fp.get("collar").is_none_or(|v| truthy(Some(v))),
        None => true,
    };
    if ch > 0.0 && collar {
        let (e1, e2, nrm) = rim_axes(s.tilt, s.about);
        let r = s.dia / 2.0;
        let ring: Vec<P3> = (0..2 * n)
            .map(|j| {
                let ph = j as f64 * PI / n as f64;
                let (cp, sp) = (ph.cos(), ph.sin());
                (r * (cp * e1.0 + sp * e2.0), r * (cp * e1.1 + sp * e2.1), s.height + r * (cp * e1.2 + sp * e2.2))
            })
            .collect();
        let top: Vec<P3> = ring.iter().map(|p| (p.0 + nrm.0 * ch, p.1 + nrm.1 * ch, p.2 + nrm.2 * ch)).collect();
        for j in 0..2 * n {
            let k = (j + 1) % (2 * n);
            bld.add_quad(ring[j], ring[k], top[k], top[j], "COLLAR");
        }
    }
    let f = crate::mesh3d::f;
    Ok(bld.mesh(
        typ,
        crate::mesh3d::KIND_TRUE,
        vec![
            ("tilt_deg", f(s.tilt)),
            ("tilt_about", json!(s.about)),
            ("twist_deg", f(s.twist)),
            ("offset", json!([f(s.off.0), f(s.off.1)])),
            ("warnings", json!(["FIRST ARTICLE: not checked against a cut part."])),
        ],
    ))
}

/// An angled square-to-round's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    let s = match typ {
        "s2r_angled" => setup_angled(item, std),
        "s2r_side_outlet" => setup_side_outlet(item, std),
        "s2r_shoed" => setup_shoed(item, std),
        "s2r_twisted_offset" => setup_twisted(item, std),
        _ => return None,
    };
    Some(s.and_then(|s| mesh_of(item, std, s, typ)))
}
