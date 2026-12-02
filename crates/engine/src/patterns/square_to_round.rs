//! Square-to-round: the shop's two U halves (half side + full side + half side, the
//! developed round half on top, seams on the side midlines) and a round collar strip.
//!
//! Each half is an exact fan triangulation: the round half divided into N true chords
//! (N = clamp(round(sq2r.chords_per_inch x max(W, D, dia)), chords_min, chords_max),
//! made even), each chord's ends joined to the square corner it fans from by rulings of
//! their true length (net height and plan distance), laid out by intersecting circles.
//! The square end takes the end_a band (raw or slip & drive) with the measured corner
//! chains at the seams and spiked flanks at the two corner brakes; the round end is the
//! raw developed curve with a witness V at the fan split. One seam edge carries the
//! seam's lap (allow_a), the other is bare - the halves mate lap to bare. An eccentric
//! round (its centre off the square's) gives two different halves (PC 2 is the fitting
//! turned 180 degrees). `seam_on` width develops the fitting a quarter turn round.
//!
//! A seam with an allowance on both edges is built by triangulation instead: each half
//! faceted (four planar triangles and the corner cones, 12 segments a quadrant) and
//! unfolded exactly (`development`), the seam allowances offset on both seam edges, the
//! square end's connector band with a V-notch at each corner break line, and witness
//! nicks at the gore break on the raw round edge.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::development::{Tri, key as dkey, key_z, offset_edges, unfold};
use crate::geometry::{Line, Path, Pt, py_hypot, py_sq};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str};
use crate::outline_check::first_defect;
use crate::params::DuctParams;
use crate::pipeline::{ItemOutput, a_an, end_inset, expand_qty, fmt_typed, gauge_table_key};
use crate::standards::{Obj, Standards, as_f64, num, text, truthy};
use serde_json::Value;

type P2 = (f64, f64);

fn dist(a: P2, b: P2) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

fn unit(a: P2, b: P2) -> P2 {
    let d = dist(a, b);
    ((b.0 - a.0) / d, (b.1 - a.1) / d)
}

pub(crate) fn add(p: P2, u: P2, s: f64) -> P2 {
    (p.0 + u.0 * s, p.1 + u.1 * s)
}

/// The point `r1` from `p1` and `r2` from `p2`, on the left or right of p1 -> p2.
fn circ2(p1: P2, r1: f64, p2: P2, r2: f64, want_left: bool) -> Result<P2, String> {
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

pub(crate) fn lap_foot(s: P2, u_a: P2, seam_up: P2, lap: f64, taper_deg: f64) -> P2 {
    let mut n = (seam_up.1, -seam_up.0);
    if n.0 * u_a.0 + n.1 * u_a.1 > 0.0 {
        n = (-n.0, -n.1);
    }
    let foot = add(s, n, lap);
    add(foot, seam_up, lap * taper_deg.to_radians().tan())
}

/// The chords per half: clamp(round(per inch x max(W, D, dia)), min, max), made even.
pub fn shop_chord_count(std: &Standards, w: f64, d: f64, dia: f64) -> usize {
    let sq = std.block("sq2r");
    let k = sq.get("chords_per_inch").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(4.0);
    let lo = sq.get("chords_min").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(40.0) as i64;
    let hi = sq.get("chords_max").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(64.0) as i64;
    let x = k * w.max(d).max(dia);
    // Python's round(): half to even
    let r = if (x - x.trunc()).abs() == 0.5 { 2.0 * (x / 2.0).round() } else { x.round() } as i64;
    let n = lo.max(hi.min(r));
    (n + n % 2) as usize
}

struct Half<'a> {
    width: f64,
    depth: f64,
    diameter: f64,
    net_height: f64,
    n: usize,
    lap: f64,
    band: f64,
    chain: Option<&'a Obj>,
    design_inset: f64,
    lap_taper_deg: f64,
    apex_over: f64,
    nick: f64,
    split_chord_extra: f64,
    min_chord: f64,
    /// The square end's connector (its shop-drawn corners).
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
    flared: bool,
}

fn shop_u_half(k: &Half, offset: P2) -> Result<(Vec<P2>, Frame), String> {
    let (w, dp, r, hn, n) = (k.width, k.depth, k.diameter / 2.0, k.net_height, k.n);
    let (hw, hd) = (w / 2.0, dp / 2.0);
    let (ox, oy) = offset;
    let (a3, b3) = ((-hw - ox, -hd - oy), (hw - ox, -hd - oy));
    let (s3, sp3) = ((-hw - ox, -oy), (hw - ox, -oy));
    let pi = std::f64::consts::PI;
    let q: Vec<P2> = (0..=n).map(|j| (r * (pi + j as f64 * pi / n as f64).cos(), r * (pi + j as f64 * pi / n as f64).sin())).collect();
    let r0 = (k.lap, 0.0);
    let s = (k.lap, -hn.hypot(dist(s3, q[0])));
    let la: Vec<f64> = q.iter().map(|qq| hn.hypot(dist(a3, *qq))).collect();
    let lb: Vec<f64> = q.iter().map(|qq| hn.hypot(dist(b3, *qq))).collect();
    let c = dist(q[0], q[1]);
    let h = n / 2;
    let a = circ2(s, hd, r0, la[0], false)?;
    let mut top = vec![r0];
    for &l in &la[1..=h] {
        let last = top[top.len() - 1];
        top.push(circ2(a, l, last, c, false)?);
    }
    let b = circ2(a, w, top[h], lb[h], false)?;
    for (i, &l) in lb[h + 1..=n].iter().enumerate() {
        let cc = if i == 0 { c + k.split_chord_extra } else { c };
        let last = top[top.len() - 1];
        top.push(circ2(b, l, last, cc, false)?);
    }
    let sp = circ2(b, hd, top[n], hn.hypot(dist(sp3, q[n])), false)?;
    let body = ((a.0 + b.0 + top[h].0) / 3.0, (a.1 + b.1 + top[h].1) / 3.0);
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
    let frame = |flared| Frame { a, b, s, sp, top: top.clone(), chord: c, flared };
    if k.band <= 0.0 {
        pts.extend([sp, b, a, s]);
        if k.lap > 0.0 {
            pts.push(lap_foot(s, u_a, seam_up, k.lap, k.lap_taper_deg));
        }
        return Ok((pts, frame(false)));
    }
    let chain = k.chain.ok_or("square-to-round: the square end's band has no corner chain")?;
    let cb = num(chain, "cutback", 0.0);
    let diag_h = num(chain, "diag_h", 0.0);
    let wall_h_total = chain.get("wall_h").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(k.band);
    let dd = num(chain, "diag_deg", 30.0).to_radians();
    let run = diag_h * dd.tan();
    let wall_h = wall_h_total - diag_h;
    let lean = (cb - run).max(0.0);
    let p_flank = |net: P2, along: P2, out: P2| {
        let junction = add(add(net, along, lean), out, wall_h);
        vec![add(add(junction, along, run), out, diag_h), junction, net]
    };
    let j_flank = |net: P2, along: P2, out: P2, apex: P2, ww: P2| {
        let wo = ww.0 * out.0 + ww.1 * out.1;
        let da = -((apex.0 - net.0) * out.0 + (apex.1 - net.1) * out.1);
        let spike = add(apex, ww, (k.design_inset + da) / wo);
        let junction = add(apex, ww, (wall_h + da) / wo);
        vec![add(add(junction, along, run), out, diag_h), junction, spike, apex]
    };
    let bis_in = |o1: P2, o2: P2| {
        let v = (-(o1.0 + o2.0), -(o1.1 + o2.1));
        let l = v.0.hypot(v.1);
        (v.0 / l, v.1 / l)
    };
    let turn_a = u_a.0 * u_b.1 - u_a.1 * u_b.0;
    let turn_b = u_b.0 * u_c.1 - u_b.1 * u_c.0;
    let in_c = (-u_c.0, -u_c.1);
    // a shop-drawn corner: the far seam end plain, the near one by the lap
    let drawn = |kind: &str, at: P2, u: P2, o: P2| crate::notch_designer::band_points(k.end, kind, Pt::new(at.0, at.1), u, o, k.band).map(|v| v.into_iter().map(|q| (q.x, q.y)).collect::<Vec<P2>>());
    match drawn("plain", sp, in_c, o_c) {
        Some(d) => {
            pts.push(sp);
            pts.extend(d);
        }
        None => pts.extend([sp, add(add(sp, in_c, lean), o_c, wall_h), add(add(sp, in_c, lean), o_c, wall_h_total)]),
    }
    let apex_b = add(b, bis_in(o_b, o_c), k.apex_over);
    let (w_c, w_b) = if turn_b > 0.0 { (o_c, o_b) } else { (o_b, o_c) };
    pts.extend(j_flank(b, u_c, o_c, apex_b, w_c));
    pts.extend(j_flank(b, (-u_b.0, -u_b.1), o_b, apex_b, w_b).into_iter().rev().skip(1));
    let apex_a = add(a, bis_in(o_a, o_b), k.apex_over);
    let (w_ba, w_ab) = if turn_a > 0.0 { (o_b, o_a) } else { (o_a, o_b) };
    pts.extend(j_flank(a, u_b, o_b, apex_a, w_ba));
    if turn_a > 0.0 {
        pts.push(a);
        pts.extend(p_flank(a, (-u_a.0, -u_a.1), o_a).into_iter().rev().skip(1));
    } else {
        pts.extend(j_flank(a, (-u_a.0, -u_a.1), o_a, apex_a, w_ab).into_iter().rev().skip(1));
    }
    match drawn(crate::notch_designer::corner_kind(k.lap, 0.0), s, u_a, o_a) {
        Some(d) => {
            pts.extend(d.into_iter().rev());
            pts.push(s);
        }
        None => pts.extend([add(add(s, u_a, lean), o_a, wall_h_total), add(add(s, u_a, lean), o_a, wall_h), s]),
    }
    if k.lap > 0.0 {
        pts.push(lap_foot(s, u_a, seam_up, k.lap, k.lap_taper_deg));
    }
    Ok((pts, frame(turn_a <= 0.0)))
}

fn closed_path(pts: &[P2]) -> Path {
    let n = pts.len();
    let mut ents = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if dist(a, b) > 1e-9 {
            ents.push(Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1)).into());
        }
    }
    Path::new(ents, true)
}

pub(crate) fn collar_blank(std: &Standards, diameter: f64, mark: &str, height: Option<f64>, lap: Option<f64>) -> Option<Blank> {
    let sq = std.block("sq2r");
    let f = |k: &str| sq.get(k).and_then(as_f64).unwrap_or(0.0);
    let h = height.filter(|v| *v != 0.0).unwrap_or_else(|| f("collar_height"));
    if h <= 0.0 || diameter <= 0.0 {
        return None;
    }
    let lap = lap.filter(|v| *v != 0.0).unwrap_or_else(|| f("collar_lap"));
    let ma = f("collar_lap_margin_a");
    let markers = sq.get("collar_markers").map(|v| truthy(Some(v))).unwrap_or(true);
    let mb = if markers { f("collar_lap_margin_b") } else { 0.0 };
    let lean = f("collar_lap_lean_deg").to_radians().tan();
    let l = 2.0 * std.arc_constant() * diameter;
    let mut pts = vec![(ma, 0.0), (0.0, 0.0), (0.0, l), (ma, l)];
    if lap > 0.0 {
        pts.extend([(ma + lap * lean, l + lap), (h - mb, l + lap), (h - mb, l)]);
    }
    pts.extend([(h, l), (h, 0.0), (h - mb, 0.0)]);
    let mut b = Blank::new(format!("{} COLLAR", if mark.is_empty() { "S2R" } else { mark }), closed_path(&pts));
    b.set("piece", "COLLAR");
    b.set_f64("collar_height", h);
    b.set_f64("collar_lap", lap);
    b.set_f64("length", l);
    b.set_f64("dia", diameter);
    Some(b)
}

/// The fitting's options beyond its sizes.
#[derive(Clone, Debug, Default)]
pub struct Sq2rOpts {
    pub mark: String,
    pub collar: bool,
    pub collar_height: Option<f64>,
    pub collar_lap: Option<f64>,
    pub offset: P2,
    pub seam_on: String,
}

fn resolve_seam_on(seam_on: &str, w: f64, d: f64) -> Result<&'static str, String> {
    Ok(match seam_on.trim().to_lowercase().as_str() {
        "" | "depth" | "d" | "auto" | "default" => "depth",
        "width" | "w" => "width",
        "shortest" => {
            if w < d - 1e-9 {
                "width"
            } else {
                "depth"
            }
        }
        "longest" => {
            if w > d + 1e-9 {
                "width"
            } else {
                "depth"
            }
        }
        _ => return Err(format!("square_to_round: unknown seam_on '{seam_on}' (depth | width | shortest | longest)")),
    })
}

fn shop_result(p: &DuctParams, std: &Standards, diameter: f64, length: f64, o: &Sq2rOpts, seam: &Obj, offset: P2) -> Result<PatternResult, String> {
    let (ox, oy) = offset;
    let eccentric = ox.abs() > 1e-9 || oy.abs() > 1e-9;
    let sq = std.block("sq2r");
    let sqn = |k: &str| sq.get(k).and_then(as_f64).unwrap_or(0.0);
    let lap = seam.get("allow_a").and_then(as_f64).unwrap_or(0.0);
    let ea = std.end(&p.end_a)?;
    let band = ea.get("allow").and_then(as_f64).unwrap_or(0.0);
    let chain = if band > 0.0 { ea.get("corner_relief").and_then(Value::as_object).filter(|c| !c.is_empty()) } else { None };
    if band > 0.0 && chain.is_none() {
        let label = ea.get("label").filter(|v| truthy(Some(v))).and_then(Value::as_str).unwrap_or(&p.end_a);
        return Err(format!(
            "a square-to-round's square end is built with Slip & Drive or a raw edge - the {label} connector is not built on it; pick Slip & Drive or Raw for the square end"
        ));
    }
    let n = shop_chord_count(std, p.width, p.depth, diameter);
    let nick = std.cam_num("witness_nick_depth", 0.0);
    let taper = chain.and_then(|c| c.get("taper_deg")).or_else(|| seam.get("taper_deg")).and_then(as_f64).unwrap_or(0.0);
    let k = Half {
        width: p.width,
        depth: p.depth,
        diameter,
        net_height: length,
        n,
        lap,
        band,
        chain,
        design_inset: ea.get("design_inset").and_then(as_f64).unwrap_or(0.0),
        lap_taper_deg: taper,
        apex_over: sqn("brake_apex_overshoot"),
        nick,
        split_chord_extra: sqn("split_chord_extra"),
        min_chord: sqn("min_chord"),
        end: Some(ea),
    };
    // the two seam rulings, net (NEAR = the seam foot S up to the round's first point,
    // the lap strip outside it; FAR = the bare ruling from the other foot to the round's
    // last point) and a point in the body, in the half's own frame
    type SeamNet = (Vec<P2>, Vec<P2>, P2);
    let half = |off: P2| -> Result<(Path, Vec<Line>, Frame, SeamNet), String> {
        let (pts, frame) = shop_u_half(&k, off)?;
        let x0 = pts.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let y0 = pts.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let pts: Vec<P2> = pts.iter().map(|q| (q.0 - x0, q.1 - y0)).collect();
        let (a, b) = ((frame.a.0 - x0, frame.a.1 - y0), (frame.b.0 - x0, frame.b.1 - y0));
        let folds = frame
            .top
            .iter()
            .enumerate()
            .map(|(j, q)| {
                let f = if j <= n / 2 { a } else { b };
                Line::new(Pt::new(f.0, f.1), Pt::new(q.0 - x0, q.1 - y0))
            })
            .collect();
        let (top, h) = (&frame.top, frame.top.len() / 2);
        let mv = |q: P2| (q.0 - x0, q.1 - y0);
        let body = ((frame.a.0 + frame.b.0 + top[h].0) / 3.0 - x0, (frame.a.1 + frame.b.1 + top[h].1) / 3.0 - y0);
        let net = (vec![mv(frame.s), mv(top[0])], vec![mv(frame.sp), mv(top[top.len() - 1])], body);
        Ok((closed_path(&pts), folds, frame, net))
    };
    let (outline, folds, frame, net1) = half((ox, oy))?;
    let (outline2, folds2, net2) = if eccentric {
        let (o2, f2, _, n2) = half((-ox, -oy))?;
        (o2, f2, n2)
    } else {
        (outline.clone(), folds.clone(), net1.clone())
    };
    let mut res = PatternResult::new("square_to_round");
    res.notes.push(format!(
        "Shop U half: exact fan triangulation, {n} chords per half at {}\" dia ({:.4}\" chords), net height {}\" to the fold line, square {} x {} at the fold line.",
        fmt_g(diameter),
        frame.chord,
        fmt_g(length),
        fmt_g(p.width),
        fmt_g(p.depth)
    ));
    if lap > 0.0 {
        res.notes.push(format!("{}\" lap on one seam edge ({}), the other seam bare - the two halves mate lap to bare.", fmt_g(lap), text(seam, "label", &p.seam)));
    }
    if band > 0.0 {
        res.notes.push(format!(
            "Square end: {}\" {} band with the measured corner chains at the seams and the two corner brakes{}.",
            fmt_g(band),
            text(ea, "label", &p.end_a),
            if frame.flared { " (flared: all four flanks spiked)" } else { "" }
        ));
    }
    if nick > 0.0 {
        res.notes.push("1/16 witness V at the bottom round point (the fan split).".into());
    }
    if eccentric {
        res.notes.push(format!(
            "ECCENTRIC: round centre {} along W / {} along D off the square's centre - the two halves are different cuts (PC 2 = the fitting turned 180 deg), same fan, same {n} chords.",
            fmt_g(ox),
            fmt_g(oy)
        ));
    }
    let mark = if o.mark.is_empty() { "S2R" } else { &o.mark };
    let mut b1 = Blank::new(format!("{mark} PC 1 OF 2"), outline);
    b1.bend_lines = folds;
    let mut b2 = Blank::new(format!("{mark} PC 2 OF 2"), outline2);
    b2.bend_lines = folds2;
    for b in [&mut b1, &mut b2] {
        b.set("piece_construction", "shop_u");
        b.set("chords_per_half", n);
        b.set_f64("chord", frame.chord);
        b.set_f64("net_height", length);
        b.set_f64("lap", lap);
        b.set_f64("band", band);
    }
    // the seam map: each half laps (allow_a) its near seam and leaves the far seam
    // bare; the halves mate near-to-far at both seams
    {
        use crate::seam_map::{EdgeOpts, pair, role_kind, seam_edge, set_edges};
        let key = p.seam.as_str();
        let far_allow = crate::standards::num(seam, "allow_b", 0.0);
        for (b, pc, (near, far, body)) in [(&mut b1, "PC 1", &net1), (&mut b2, "PC 2", &net2)] {
            let o = EdgeOpts { inside: Some(*body), ..Default::default() };
            set_edges(b, vec![seam_edge(pc, "near", role_kind(seam, 'a', key), key, lap, None, near, &o)?, seam_edge(pc, "far", role_kind(seam, 'b', key), key, far_allow, None, far, &o)?]);
        }
        res.blanks = vec![b1, b2];
        res.joints = crate::seam_map::link(&mut res.blanks, &[pair(("PC 1", "near"), ("PC 2", "far")), pair(("PC 2", "near"), ("PC 1", "far"))], key)?;
    }
    if o.collar
        && let Some(cb) = collar_blank(std, diameter, &o.mark, o.collar_height, o.collar_lap)
    {
        res.notes.push(format!(
            "Round-end collar strip: {}\" x {:.3}\" (pi x dia) with a {}\" lap tab - cut with the U-pair.",
            fmt_g(cb.meta_f64("collar_height").unwrap_or(0.0)),
            cb.meta_f64("length").unwrap_or(0.0),
            fmt_g(cb.meta_f64("collar_lap").unwrap_or(0.0))
        ));
        res.blanks.push(cb);
    }
    res.notes.push("Fold lines are the fan rulings, not brake bends - scribe or omit; they are on the BEND layer.".into());
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    if eccentric {
        res.warnings.push("ECCENTRIC square-to-round: checked against real cut eccentrics (20 x 10 -> 11.875, round 1.0625 off along D, H 24, and 16 x 15, 1.5625 off, H 12) - all six halves regenerate <= 0.010. An offset along W, or a round wider than the square side, has no reference part yet - FIRST ARTICLE there.".into());
    }
    Ok(res)
}

/// One triangulated half's facets: the seam at the right side's midline, round the top,
/// to the left; each facet shares an edge with one before it and brings one new vertex.
pub(crate) fn facets(w: f64, h: f64, r: f64, length: f64, seg_per_quad: usize) -> Vec<Tri> {
    let c = |deg: f64| {
        let t = deg.to_radians();
        (r * t.cos(), r * t.sin(), length)
    };
    let a1 = (w / 2.0, h / 2.0, 0.0);
    let a2 = (-w / 2.0, h / 2.0, 0.0);
    let mr = (w / 2.0, 0.0, 0.0);
    let ml = (-w / 2.0, 0.0, 0.0);
    let step = 90.0 / seg_per_quad as f64;
    let mut tris = vec![(mr, a1, c(0.0))];
    for j in 0..seg_per_quad {
        tris.push((a1, c(j as f64 * step), c((j + 1) as f64 * step)));
    }
    tris.push((a1, c(90.0), a2));
    for j in 0..seg_per_quad {
        tris.push((a2, c(90.0 + j as f64 * step), c(90.0 + (j + 1) as f64 * step)));
    }
    tris.push((a2, c(180.0), ml));
    tris
}

/// The square-to-round developed by triangulation: two identical halves and the collar.
fn triangulated(p: &DuctParams, std: &Standards, diameter: f64, length: f64, o: &Sq2rOpts, seam: &Obj, seg_per_quad: usize) -> Result<PatternResult, String> {
    let r = diameter / 2.0;
    let a_allow = seam.get("allow_a").and_then(as_f64).unwrap_or(0.0);
    let b_allow = seam.get("allow_b").and_then(as_f64).unwrap_or(0.0);
    let tris = facets(p.width, p.depth, r, length, seg_per_quad);
    let dev = unfold(&tris)?;
    let problems = dev.checks();
    if !problems.is_empty() {
        return Err(format!("development failed verification: {}", problems.join("; ")));
    }
    let back = dev.back();
    let key_of = |q: P2| back.get(&[q.0.to_bits(), q.1.to_bits()]).copied();
    let mut boundary = dev.boundary.clone();
    let n_bd = boundary.len();
    let seam_keys = [dkey((p.width / 2.0, 0.0, 0.0)), dkey((-p.width / 2.0, 0.0, 0.0))];
    let mut seam_idx = Vec::new();
    let mut sq_edge_idx = Vec::new();
    for i in 0..n_bd {
        let (ka, kb) = (key_of(boundary[i]), key_of(boundary[(i + 1) % n_bd]));
        if let (Some(ka), Some(kb)) = (ka, kb) {
            let pair = [ka, kb];
            if pair.iter().any(|k| seam_keys.contains(k)) && pair.iter().any(|k| (key_z(k) - length).abs() < 1e-9) {
                seam_idx.push(i);
            }
            if key_z(&ka).abs() < 1e-9 && key_z(&kb).abs() < 1e-9 {
                sq_edge_idx.push(i);
            }
        }
    }
    let corner_keys = [dkey((p.width / 2.0, p.depth / 2.0, 0.0)), dkey((-p.width / 2.0, p.depth / 2.0, 0.0))];
    let corner_idx: Vec<usize> = (0..n_bd).filter(|&i| key_of(boundary[i]).is_some_and(|k| corner_keys.contains(&k))).collect();
    let corner_net: Vec<P2> = corner_idx.iter().map(|&i| boundary[i]).collect();
    let t90 = 90f64.to_radians();
    let mid_key = dkey((r * t90.cos(), r * t90.sin(), length));
    let mid_idx: Vec<usize> = (0..n_bd).filter(|&i| key_of(boundary[i]) == Some(mid_key)).collect();
    let cxc = boundary.iter().map(|q| q.0).sum::<f64>() / n_bd as f64;
    let cyc = boundary.iter().map(|q| q.1).sum::<f64>() / n_bd as f64;
    let mut notes: Vec<String> = Vec::new();
    if a_allow != 0.0 || b_allow != 0.0 {
        if seam_idx.len() >= 2 {
            boundary = offset_edges(&boundary, &[seam_idx[0]], a_allow)?;
            boundary = offset_edges(&boundary, &[seam_idx[seam_idx.len() - 1]], b_allow)?;
            notes.push(format!("Seam allowance folded into the cut boundary: {}\" one edge, {}\" the other.", fmt_g(a_allow), fmt_g(b_allow)));
        } else {
            notes.push("Seam edges not identified; allowance NOT applied.".into());
        }
    }
    let ea = std.end(&p.end_a)?;
    let allow_a = num(ea, "allow", 0.0);
    let mut splices: std::collections::BTreeMap<usize, Vec<P2>> = std::collections::BTreeMap::new();
    if allow_a > 0.0 && !sq_edge_idx.is_empty() {
        boundary = offset_edges(&boundary, &sq_edge_idx, allow_a)?;
        let ch = num(ea, "notch_chamfer_45", 0.0).min(allow_a);
        let splay = num(ea, "notch_splay_deg", 2.0).to_radians().tan();
        let lean = (allow_a - ch) * splay;
        let half = ch + lean;
        for (&ci, &apex) in corner_idx.iter().zip(&corner_net) {
            let m = boundary[ci];
            let dl = py_hypot(m.0 - apex.0, m.1 - apex.1);
            if dl < 1e-9 {
                continue;
            }
            let dv = ((m.0 - apex.0) / dl, (m.1 - apex.1) / dl);
            let tv = (-dv.1, dv.0);
            let mut seq = vec![(m.0 - half * tv.0, m.1 - half * tv.1)];
            if ch > 0.0 {
                seq.push((m.0 - lean * tv.0 - ch * dv.0, m.1 - lean * tv.1 - ch * dv.1));
            }
            seq.push(apex);
            if ch > 0.0 {
                seq.push((m.0 + lean * tv.0 - ch * dv.0, m.1 + lean * tv.1 - ch * dv.1));
            }
            seq.push((m.0 + half * tv.0, m.1 + half * tv.1));
            splices.insert(ci, seq);
        }
        notes.push(format!(
            "Square end: {}\" {} allowance with the connector V-notch at each square-corner break line.",
            fmt_g(allow_a),
            text(ea, "label", &p.end_a)
        ));
    }
    let nick_d = std.cam_num("witness_nick_depth", 0.064);
    for &ni in &mid_idx {
        let q = boundary[ni];
        let (prv, nxt) = (boundary[(ni + n_bd - 1) % n_bd], boundary[(ni + 1) % n_bd]);
        let tl = py_hypot(nxt.0 - prv.0, nxt.1 - prv.1);
        let tv = ((nxt.0 - prv.0) / tl, (nxt.1 - prv.1) / tl);
        let mut nv = (-tv.1, tv.0);
        if py_sq(q.0 + nv.0 - cxc) + py_sq(q.1 + nv.1 - cyc) > py_sq(q.0 - nv.0 - cxc) + py_sq(q.1 - nv.1 - cyc) {
            nv = (-nv.0, -nv.1);
        }
        splices.insert(ni, vec![(q.0 - nick_d * tv.0, q.1 - nick_d * tv.1), (q.0 + nick_d * nv.0, q.1 + nick_d * nv.1), (q.0 + nick_d * tv.0, q.1 + nick_d * tv.1)]);
    }
    for (ci, seq) in splices.into_iter().rev() {
        boundary.splice(ci..=ci, seq);
    }
    let nb = boundary.len();
    let outline = Path::new((0..nb).map(|i| Line::new(Pt::new(boundary[i].0, boundary[i].1), Pt::new(boundary[(i + 1) % nb].0, boundary[(i + 1) % nb].1)).into()).collect(), true);
    let folds: Vec<Line> = dev.folds.iter().map(|(a, b)| Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1))).collect();
    let chord_err = r * (1.0 - (45.0 / seg_per_quad as f64).to_radians().cos());
    let mark = if o.mark.is_empty() { "S2R" } else { &o.mark };
    let mut res = PatternResult::new("square_to_round");
    for k in 1..=2 {
        let mut b = Blank::new(format!("{mark} PC {k} OF 2"), outline.clone());
        b.bend_lines = folds.clone();
        b.set("facets_per_half", tris.len());
        b.set("seg_per_quad", seg_per_quad);
        b.set_f64("area_3d_half", dev.area_3d);
        b.set_f64("area_flat_half", dev.area_flat);
        b.set_f64("worst_edge_error", dev.worst_edge_error);
        b.set_f64("chord_error", chord_err);
        b.set("piece_note", "2 identical halves, seams on the side midlines");
        res.blanks.push(b);
    }
    if o.collar
        && let Some(cb) = collar_blank(std, diameter, &o.mark, o.collar_height, o.collar_lap)
    {
        notes.push(format!(
            "Round-end collar strip: {}\" x {:.3}\" (pi x dia) with a {}\" lap tab - cut with the U-pair.",
            fmt_g(cb.meta_f64("collar_height").unwrap_or(0.0)),
            cb.meta_f64("length").unwrap_or(0.0),
            fmt_g(cb.meta_f64("collar_lap").unwrap_or(0.0))
        ));
        res.blanks.push(cb);
    }
    notes.insert(0, format!("Faceted at {seg_per_quad} segments per quadrant; chord error to the true cone {chord_err:.4}\"."));
    notes.push(format!("Facet area check: 3D {:.6} = flat {:.6} sq in per half.", dev.area_3d, dev.area_flat));
    notes.push("Fold lines are facet edges, not brake bends - scribe or omit; they are on the BEND layer.".into());
    res.notes = notes;
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    if chord_err > 0.02 {
        res.warnings.push(format!("chord error {chord_err:.4}\" — raise seg_per_quad for a smoother roll"));
    }
    Ok(res)
}

/// The square-to-round's pieces.
pub fn square_to_round(p: &DuctParams, std: &Standards, diameter: f64, length: f64, o: &Sq2rOpts) -> Result<PatternResult, String> {
    if p.width <= 0.0 || p.depth <= 0.0 {
        return Err("square_to_round needs a positive width and depth".into());
    }
    if diameter <= 0.0 || length <= 0.0 {
        return Err("diameter and length must be positive".into());
    }
    let seam = std.seam(&p.seam)?;
    let b_allow = seam.get("allow_b").and_then(as_f64).unwrap_or(0.0);
    let side = resolve_seam_on(&o.seam_on, p.width, p.depth)?;
    if b_allow != 0.0 {
        if side == "width" {
            return Err("square_to_round: the seam-side choice applies to the shop U-half construction only".into());
        }
        if o.offset.0.abs() > 1e-9 || o.offset.1.abs() > 1e-9 {
            let one: Vec<String> = std
                .block("seams")
                .iter()
                .filter(|(k, v)| !k.starts_with('_') && k.as_str() != "open" && v.is_object() && v.get("allow_b").and_then(as_f64).unwrap_or(0.0) == 0.0)
                .map(|(k, v)| v.get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(k).to_string())
                .collect();
            return Err(format!(
                "an ECCENTRIC round (its centre off the square's) is built only as the shop's two U halves, which take a one-sided seam - pick {} for the seam, or centre the round",
                if one.is_empty() { "a one-sided seam".to_string() } else { one.join(" / ") }
            ));
        }
        return triangulated(p, std, diameter, length, o, seam, 12);
    }
    if side == "width" {
        let (ox, oy) = o.offset;
        let mut q = p.clone();
        std::mem::swap(&mut q.width, &mut q.depth);
        let mut res = shop_result(&q, std, diameter, length, o, seam, (oy, -ox))?;
        res.notes.push(format!(
            "SEAM ON THE WIDTH SIDES ({}): the fitting is developed a quarter turn round - the halves split the {} sides instead of the {} sides.",
            o.seam_on,
            fmt_g(p.width),
            fmt_g(p.depth)
        ));
        res.warnings.push("FIRST ARTICLE: a square-to-round seamed on the WIDTH sides has no reference part - every measured half splits the depth sides; the construction is the same, the mating collar and takeoff labels should be checked on the first cut".into());
        return Ok(res);
    }
    shop_result(p, std, diameter, length, o, seam, o.offset)
}

fn sq2r_params(item: &Item, std: &Standards) -> Result<DuctParams, String> {
    let need = |k: &str| item_num(item, k).ok_or_else(|| format!("no {k} was given - this fitting needs its {k} (in inches)"));
    Ok(DuctParams {
        width: need("width")?,
        depth: need("depth")?,
        length: 0.0,
        gauge: crate::pipeline::item_gauge(item),
        gauge_table: gauge_table_key(item, std),
        seam: item_str(item, "seam", "sq2r_half_lap").to_string(),
        end_a: item_str(item, "end_a", "raw").to_string(),
        end_b: "raw".into(),
        end_a_depth: None,
        end_b_depth: None,
        construction: String::new(),
        seam_side: String::new(),
        bend_model: "kfactor".into(),
        seam_hand: "auto".into(),
        pocket_on: "auto".into(),
        name: item_str(item, "name", "").to_string(),
        ..Default::default()
    })
}

fn bisect(mut ok_at: f64, mut bad_at: f64, pred: &dyn Fn(f64) -> bool) -> f64 {
    for _ in 0..24 {
        let mid = (ok_at + bad_at) / 2.0;
        if pred(mid) {
            ok_at = mid;
        } else {
            bad_at = mid;
        }
    }
    ok_at
}

fn confirmed(mut v: f64, step: f64, ok: &dyn Fn(f64) -> bool) -> Option<f64> {
    for _ in 0..16 * 16 {
        if (0..5).all(|k| ok(v + k as f64 * step)) {
            return Some(v);
        }
        v += step;
    }
    None
}

/// Why a half is not one part, with the least height that cuts these sizes clean and
/// the furthest the round may sit off centre (or, centred, the largest round).
fn sq2r_cut_refusal(item: &Item, std: &Standards, p: &DuctParams, dia: f64, length: f64, off: P2, seam_on: &str) -> String {
    let name = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("S2R");
    let ins = end_inset(std, item_str(item, "end_a", "raw"));
    let clean = |l: f64, d: f64, o: P2| {
        let opts = Sq2rOpts { mark: name.into(), collar: false, offset: o, seam_on: seam_on.into(), ..Default::default() };
        square_to_round(p, std, d, l, &opts).is_ok_and(|r| r.blanks.iter().all(|b| first_defect(&b.outline).is_none()))
    };
    let mut ways = Vec::new();
    let hi = length + 24.0f64.max(2.0 * dia);
    if clean(hi, dia, off) {
        let t = bisect(hi, length, &|l| clean(l, dia, off));
        let t = ((t + ins) * 16.0 - 1e-9).ceil() / 16.0 - ins;
        if let Some(tall) = confirmed(t, 1.0 / 16.0, &|l| clean(l, dia, off)) {
            ways.push(format!("make it at least {} tall", shop_inches(tall + ins)));
        }
    }
    let mag = off.0.hypot(off.1);
    if mag > 1e-9 {
        if clean(length, dia, (0.0, 0.0)) {
            let s_ok = bisect(0.0, 1.0, &|s| clean(length, dia, (off.0 * s, off.1 * s)));
            let o = (s_ok * mag * 16.0 + 1e-9).floor() / 16.0;
            let o = confirmed(o, -1.0 / 16.0, &|m| m <= 0.0 || clean(length, dia, (off.0 * m / mag, off.1 * m / mag)));
            if let Some(o) = o.filter(|o| *o > 0.0) {
                ways.push(format!("bring the round's centre within {} of the square's centre", shop_inches(o)));
            }
        }
    } else {
        let lo_d = p.width.min(p.depth) / 4.0;
        if clean(length, lo_d, off) {
            let d_ok = bisect(lo_d, dia, &|d| clean(length, d, off));
            if let Some(d) = confirmed((d_ok * 16.0 + 1e-9).floor() / 16.0, -1.0 / 16.0, &|d| d <= lo_d || clean(length, d, off)) {
                ways.push(format!("use a round of at most {}", shop_inches(d)));
            }
        }
    }
    let said = fmt_typed(dia);
    let where_ = if mag > 1e-9 { format!(" with its centre {} off the square's", fmt_typed(mag)) } else { String::new() };
    let mut msg = format!(
        "{name}: at {} tall {} {said} round{where_} cannot be developed on the {} x {} square in two U halves - at this height the halves lean so far that the band at the square end would cut through itself",
        fmt_typed(length + ins),
        a_an(&said),
        fmt_typed(p.width),
        fmt_typed(p.depth)
    );
    if !ways.is_empty() {
        msg += &format!("; {}", ways.join(" or "));
    }
    msg
}

/// A square-to-round (or eccentric square-to-round) as a job item.
pub fn square_to_round_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let err = |e: String| JobError::new(format!("{name}: {e}"));
    let fp = fit_params(item);
    let diameter = fp.get("dia").and_then(as_f64).unwrap_or(0.0);
    let length = item_num(item, "length").unwrap_or(0.0);
    let want_collar = fp.get("collar").map(|v| truthy(Some(v))).unwrap_or(true);
    let p = sq2r_params(item, std).map_err(err)?;
    let f = |k: &str| fp.get(k).or_else(|| item.get(k)).and_then(as_f64).unwrap_or(0.0);
    let off = (f("offset_x"), f("offset_y"));
    let seam_on = fp.get("seam_on").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("depth").to_string();
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("S2R").to_string();
    let opts = Sq2rOpts {
        mark: mark.clone(),
        collar: want_collar,
        collar_height: fp.get("collar_height").and_then(as_f64).filter(|v| *v != 0.0),
        collar_lap: fp.get("collar_lap").and_then(as_f64).filter(|v| *v != 0.0),
        offset: off,
        seam_on: seam_on.clone(),
    };
    let mut res = square_to_round(&p, std, diameter, length, &opts).map_err(err)?;
    p.t(std).map_err(err)?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if res.blanks.iter().any(|b| first_defect(&b.outline).is_some()) {
        return Err(JobError::new(sq2r_cut_refusal(item, std, &p, diameter, length, off, &seam_on)));
    }
    res.warnings.push("square_to_round is new geometry with no matching reference cut part - verify first article before cutting a production run".into());
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}
