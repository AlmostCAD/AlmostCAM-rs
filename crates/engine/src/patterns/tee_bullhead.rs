//! The bullhead (full-height branch) rectangular tee and cross: one tee body, the
//! branch cut in the full side, the branch cheeks becoming the trunk top and bottom.
//!
//! Cheek plane: x along the trunk, y across it, the branch opening at the bottom.
//! CHEEK x2 is a T (trunk `trunk_w` x `length` on top, branch `branch_w` x
//! `branch_length` below; a mirror pair unless symmetric) with the male tab on every
//! edge that meets a wall and the connector extension on the three openings. THROAT x2
//! are the L walls at the two inside corners (one break each, pocket both edges, the
//! break V-notched); HEEL x1 is the straight wall opposite the branch. A cross has a
//! plus-shaped cheek and four throats, no heel. Corners, openings and walls are cut by
//! the square throat & heel elbow's own routines.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Path, Pt};
use crate::job::fmt_g;
use crate::patterns::radius_elbow::end_allow;
use crate::notch_designer::band_points;
use crate::patterns::square_elbow::{Chain, V2, WrapKw, band_end_chain, corner_meet, drop_collinear, hold, mirror, park_taper, per_strip_end, pocket_end, vadd, wrap_taper, wrapper_blank};
use crate::standards::{Obj, Standards, as_f64, num, text, truthy};
use serde_json::Value;

pub(crate) struct C<'a> {
    pub seam: &'a Obj,
    pub seam_key: String,
    pub pocket: f64,
    pub tab: f64,
    pub seamed: bool,
    pub taper_t: f64,
    pub taper_c: f64,
    pub run_c: f64,
    pub lap: f64,
    pub relief: f64,
}

#[derive(Clone)]
pub(crate) struct EndP<'a> {
    pub key: String,
    pub e: &'a Obj,
    pub a: f64,
    pub hold: f64,
    pub park_t: f64,
    pub run: f64,
    pub flush: bool,
    pub ext: f64,
    pub clip: bool,
    pub chain: Option<Chain>,
}

pub(crate) fn ctx<'a>(std: &'a Standards, seam_key: &str) -> Result<C<'a>, String> {
    let seam = std.seam(seam_key)?;
    let pocket = num(seam, "allow_a", 0.0);
    let tab = num(seam, "allow_b", 0.0);
    let cam_taper = std.cam_num("taper_deg", 10.0);
    let elb = std.block("elbow");
    let ret = num(elb, "tab_return_deg", 0.0);
    let taper_t = (if ret != 0.0 { ret } else { cam_taper }).to_radians().tan();
    let st = seam.get("taper_deg").map(|v| as_f64(v).unwrap_or(0.0)).unwrap_or(cam_taper);
    let taper_c = (if st != 0.0 { st } else { cam_taper }).to_radians().tan();
    Ok(C {
        seam,
        seam_key: seam_key.to_string(),
        pocket,
        tab,
        seamed: pocket > 0.0 || tab > 0.0,
        taper_t,
        taper_c,
        run_c: tab * taper_c,
        lap: num(elb, "wrapper_lap", 0.0),
        relief: num(elb, "wrapper_end_relief_deg", 0.0),
    })
}

fn flange_depth(v: Option<&Value>) -> Result<Option<f64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => {
            let f = crate::patterns::gap2::rect_transitions::py_float(v).ok_or_else(|| format!("flange depth {} is not a number", crate::patterns::face_split::py_repr(v)))?;
            if f <= 0.0 {
                return Err(format!("flange depth must be positive, got {}", crate::patterns::face_split::py_repr(&serde_json::json!(f))));
            }
            Ok(Some(f))
        }
    }
}

pub(crate) fn endp<'a>(std: &'a Standards, key: &str, depth: Option<&Value>, c: &C) -> Result<EndP<'a>, String> {
    let e = std.end(key)?;
    let a = end_allow(e, key, flange_depth(depth)?);
    let h = hold(e, a);
    let pt = park_taper(e, c.taper_t, c.taper_c);
    Ok(EndP {
        key: key.to_string(),
        e,
        a,
        hold: h,
        park_t: pt,
        run: c.tab * pt,
        flush: h < -1e-9,
        ext: if per_strip_end(e) { a } else { 0.0 },
        clip: truthy(e.get("corner_clip_45")) && a > 0.0,
        chain: band_end_chain(std, e, a),
    })
}

struct Opening<'a> {
    p: V2,
    q: V2,
    e: V2,
    o: V2,
    end: &'a EndP<'a>,
    width: f64,
    label: &'static str,
}

struct Run<'a> {
    start: V2,
    start_end: &'a EndP<'a>,
    end: V2,
    end_end: &'a EndP<'a>,
    corners: Vec<V2>,
    legs: Vec<(V2, V2)>,
}

fn cheek(openings: &[Opening], runs: &[Run], c: &C) -> Result<Vec<Pt>, String> {
    let mut pts: Vec<Pt> = Vec::new();
    let mut add = |p: V2| {
        let q = Pt::new(p.0, p.1);
        if pts.last().is_none_or(|l| q.dist(*l) > 1e-9) {
            pts.push(q);
        }
    };
    let (tab, run_c) = (c.tab, c.run_c);
    for (op, rn) in openings.iter().zip(runs) {
        let ep = op.end;
        let a = ep.a;
        if !ep.flush {
            add(op.p);
        }
        let kind = if c.seamed && c.tab > 0.0 { "male" } else { "plain" };
        let drawn = |from: V2, along: V2| if a > 0.0 { band_points(Some(ep.e), kind, Pt::new(from.0, from.1), along, op.o, a) } else { None };
        let (dp, dq) = (drawn(op.p, op.e), drawn(op.q, (-op.e.0, -op.e.1)));
        if dp.is_some() || dq.is_some() {
            // a shop-drawn corner from the net corner to the cut edge
            match dp {
                Some(d) => d.iter().for_each(|r| add((r.x, r.y))),
                None => add(vadd(op.p, &[(a, op.o)])),
            }
            match dq {
                Some(d) => d.iter().rev().for_each(|r| add((r.x, r.y))),
                None => add(vadd(op.q, &[(a, op.o)])),
            }
        } else if a > 0.0 {
            if ep.clip {
                if op.width <= 2.0 * a + 1e-9 {
                    return Err(format!("{} opening {}\" too narrow for a {}\" flange corner clip on both sides", op.label, fmt_g(op.width), fmt_g(a)));
                }
                add(vadd(op.p, &[(a, op.e), (a, op.o)]));
                add(vadd(op.q, &[(-a, op.e), (a, op.o)]));
            } else if let Some((xw, yw, xd, yd)) = ep.chain {
                add(vadd(op.p, &[(xw, op.e), (yw, op.o)]));
                add(vadd(op.p, &[(xw + xd, op.e), (yw + yd, op.o)]));
                add(vadd(op.q, &[(-xw - xd, op.e), (yw + yd, op.o)]));
                add(vadd(op.q, &[(-xw, op.e), (yw, op.o)]));
            } else {
                add(vadd(op.p, &[(a, op.o)]));
                add(vadd(op.q, &[(a, op.o)]));
            }
        }
        if !ep.flush {
            add(op.q);
        }
        let (x, ex, y, ey) = (rn.start, rn.start_end, rn.end, rn.end_end);
        if c.seamed && tab > 0.0 {
            let (u0, n0) = rn.legs[0];
            if !ex.flush {
                add(vadd(x, &[(ex.hold, u0)]));
            }
            add(vadd(x, &[(tab, n0), (ex.hold + ex.run, u0)]));
            for (k, &corner) in rn.corners.iter().enumerate() {
                let ((ua, na), (ub, nb)) = (rn.legs[k], rn.legs[k + 1]);
                for q in corner_meet(corner, (-ua.0, -ua.1), na, ub, nb, tab, run_c, true) {
                    add(q);
                }
            }
            let (ul, nl) = rn.legs[rn.legs.len() - 1];
            add(vadd(y, &[(-(ey.hold + ey.run), ul), (tab, nl)]));
            add(vadd(y, &[(-ey.hold, ul)]));
        } else {
            for &corner in &rn.corners {
                add(corner);
            }
        }
    }
    Ok(drop_collinear(&pts))
}

fn check_leg(length: f64, ep: &EndP, c: &C, what: &str, inside: bool) -> Result<(), String> {
    if !c.seamed {
        if length <= 0.0 {
            return Err(format!("{what} must be longer than 0"));
        }
        return Ok(());
    }
    let need = ep.hold + ep.run + if inside { c.tab + c.run_c } else { 0.0 };
    if length + ep.ext <= need + 1e-9 {
        return Err(format!(
            "{what} {}\" is too short for the {}\" seam tab and its corner termination (needs more than {:.3}\")",
            fmt_g(length),
            fmt_g(c.tab),
            need - ep.ext
        ));
    }
    Ok(())
}

fn get_f(item: &Obj, key: &str) -> Option<f64> {
    item.get(key).and_then(as_f64)
}

fn get_or(item: &Obj, key: &str, default: f64) -> f64 {
    match get_f(item, key) {
        Some(v) if v != 0.0 => v,
        _ => default,
    }
}

fn get_s<'a>(item: &'a Obj, key: &str) -> Option<&'a str> {
    item.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// The bullhead tee (or cross) from its cheek-frame item.
pub fn bullhead(item: &Obj, std: &Standards, cross: bool) -> Result<PatternResult, String> {
    let need = "bullhead needs trunk_w, depth, length, branch_w and branch_length";
    let w = get_f(item, "trunk_w").ok_or(need)?;
    let d = get_f(item, "depth").ok_or(need)?;
    let l = get_f(item, "length").ok_or(need)?;
    let wb = get_f(item, "branch_w").ok_or(need)?;
    let lb = get_f(item, "branch_length").ok_or(need)?;
    if w.min(d).min(l).min(wb).min(lb) <= 0.0 {
        return Err("bullhead dimensions must be positive".into());
    }
    let off = get_f(item, "branch_offset").unwrap_or(0.0);
    let c = ctx(std, get_s(item, "seam").unwrap_or("pittsburgh"))?;
    let ea = endp(std, get_s(item, "end_a").unwrap_or("s_and_drive"), item.get("end_a_flange"), &c)?;
    let eb = endp(std, get_s(item, "end_b").unwrap_or("s_and_drive"), item.get("end_b_flange"), &c)?;
    let ebr = endp(std, get_s(item, "branch_end").unwrap_or("s_and_drive"), item.get("branch_flange"), &c)?;
    let (xb0, xb1) = (l / 2.0 + off - wb / 2.0, l / 2.0 + off + wb / 2.0);
    if xb0 <= 0.0 || xb1 >= l {
        return Err(format!(
            "the {}\" branch at offset {}\" does not leave a throat leg on both sides of the {}\" trunk (that is an elbow)",
            fmt_g(wb),
            fmt_g(off),
            fmt_g(l)
        ));
    }
    let (mut wb2, mut lb2, mut xc0, mut xc1) = (0.0, 0.0, 0.0, 0.0);
    let ebr2 = if cross {
        wb2 = get_or(item, "branch2_w", wb);
        lb2 = get_or(item, "branch2_length", lb);
        let off2 = match item.get("branch2_offset") {
            None | Some(Value::Null) => off,
            Some(Value::String(s)) if s.is_empty() => off,
            Some(v) => as_f64(v).ok_or("branch2_offset is not a number")?,
        };
        let key2 = get_s(item, "branch2_end").or(get_s(item, "branch_end")).unwrap_or("s_and_drive");
        let e2 = endp(std, key2, item.get("branch2_flange"), &c)?;
        xc0 = l / 2.0 + off2 - wb2 / 2.0;
        xc1 = l / 2.0 + off2 + wb2 / 2.0;
        if xc0 <= 0.0 || xc1 >= l {
            return Err("the second branch does not leave a throat leg on both sides of the trunk".into());
        }
        Some(e2)
    } else {
        None
    };
    check_leg(lb, &ebr, &c, "branch length", true)?;
    check_leg(l - xb1, &eb, &c, "right throat leg (branch to end B)", true)?;
    check_leg(xb0, &ea, &c, "left throat leg (end A to branch)", true)?;
    if let Some(e2) = &ebr2 {
        check_leg(lb2, e2, &c, "branch 2 length", true)?;
        check_leg(l - xc1, &eb, &c, "right throat leg (branch 2 to end B)", true)?;
        check_leg(xc0, &ea, &c, "left throat leg (end A to branch 2)", true)?;
    } else if c.seamed && l <= ea.hold + eb.hold + ea.run + eb.run + 1e-9 {
        return Err("trunk too short for the heel's seam-tab terminations".into());
    }
    let (x, yn, nx, ny): (V2, V2, V2, V2) = ((1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0));
    let y_t = lb;
    let y_h = lb + w;
    let (p1, p2, p3, p4, p5, p6, p7, p8) = ((xb0, 0.0), (xb1, 0.0), (xb1, y_t), (l, y_t), (l, y_h), (0.0, y_h), (0.0, y_t), (xb0, y_t));
    let br1 = Opening { p: p1, q: p2, e: x, o: ny, end: &ebr, width: wb, label: "branch" };
    let end_b = Opening { p: p4, q: p5, e: yn, o: x, end: &eb, width: w, label: "end B" };
    let end_a = Opening { p: p6, q: p7, e: ny, o: nx, end: &ea, width: w, label: "end A" };
    let thr_r = Run { start: p2, start_end: &ebr, end: p4, end_end: &eb, corners: vec![p3], legs: vec![(yn, x), (x, ny)] };
    let thr_l = Run { start: p7, start_end: &ea, end: p1, end_end: &ebr, corners: vec![p8], legs: vec![(x, ny), (ny, nx)] };
    // each cheek run (its name, start, corners, end, legs) and the wall it locks into
    let walk = |name: &'static str, r: &Run, wall: &'static str| (name, r.start, r.corners.clone(), r.end, r.legs.clone(), wall);
    let mut run_walls = vec![walk("thr_r", &thr_r, "THRT-R"), walk("thr_l", &thr_l, "THRT-L")];
    let pts = if let Some(e2) = &ebr2 {
        let (q1, q2, q3, q4) = ((xc1, y_h + lb2), (xc0, y_h + lb2), (xc1, y_h), (xc0, y_h));
        let br2 = Opening { p: q1, q: q2, e: nx, o: yn, end: e2, width: wb2, label: "branch 2" };
        let thr_rt = Run { start: p5, start_end: &eb, end: q1, end_end: e2, corners: vec![q3], legs: vec![(nx, yn), (yn, x)] };
        let thr_lt = Run { start: q2, start_end: e2, end: p6, end_end: &ea, corners: vec![q4], legs: vec![(ny, nx), (nx, yn)] };
        run_walls.push(walk("thr_r2", &thr_rt, "THRT-R2"));
        run_walls.push(walk("thr_l2", &thr_lt, "THRT-L2"));
        cheek(&[br1, end_b, br2, end_a], &[thr_r, thr_rt, thr_lt, thr_l], &c)?
    } else {
        let heel = Run { start: p5, start_end: &eb, end: p6, end_end: &ea, corners: vec![], legs: vec![(nx, yn)] };
        run_walls.push(walk("heel", &heel, "HEEL"));
        cheek(&[br1, end_b, end_a], &[thr_r, heel, thr_l], &c)?
    };
    let raw_cheek = Path::polygon(&pts);
    let rb = raw_cheek.bbox();
    let (x0, y0) = (rb[0], rb[1]);
    let cheek_path = raw_cheek.normalized();
    let cb = cheek_path.bbox();
    let mut symmetric = (xb0 - (l - xb1)).abs() < 1e-9 && ea.key == eb.key && ea.a == eb.a;
    if cross {
        symmetric = symmetric && (xc0 - (l - xc1)).abs() < 1e-9;
    }
    let cheek_blank = |name: &str, path: Path| {
        let mut b = Blank::new(name, path);
        b.set("construction", if cross { "bullhead_cross" } else { "bullhead" });
        b.set("piece", name);
        b.set_f64("trunk_w", w);
        b.set_f64("depth", d);
        b.set_f64("length", l);
        b.set_f64("branch_w", wb);
        b.set_f64("branch_length", lb);
        b.set_f64("branch_offset", off);
        b.set("seamed", c.seamed);
        b
    };
    let mut blanks = if symmetric {
        vec![cheek_blank("CHK1", cheek_path.clone()), cheek_blank("CHK2", cheek_path)]
    } else {
        let mir = mirror(&cheek_path);
        let mut lft = cheek_blank("CHK-L", cheek_path);
        lft.set("hand", "left");
        let mut rgt = cheek_blank("CHK-R", mir);
        rgt.set("hand", "right");
        vec![lft, rgt]
    };
    let chamfer = num(c.seam, "notch_chamfer_45", 0.0);
    let splay = num(c.seam, "notch_splay_deg", 2.0);
    let wrap = |name: &str, length: f64, divisions: &[f64], e1: &EndP, e2: &EndP| -> Result<Blank, String> {
        let kw = WrapKw {
            seamed: c.seamed,
            pocket: c.pocket,
            lap: c.lap,
            relief: c.relief,
            ea: pocket_end(e1.e),
            eb: pocket_end(e2.e),
            a_a: e1.a,
            a_b: e2.a,
            clip_a: e1.clip,
            clip_b: e2.clip,
            taper_t: Some(wrap_taper(e1.e, e1.park_t)),
            taper_tb: Some(wrap_taper(e2.e, e2.park_t)),
            chain_a: e1.chain,
            chain_b: e2.chain,
            chamfer_45: chamfer,
            splay_deg: if splay != 0.0 { splay } else { 2.0 },
        };
        let mut b = wrapper_blank(name, length, d, &kw, divisions)?;
        b.set("piece", name);
        b.set("seamed", c.seamed);
        b.set_f64("pocket", if c.seamed { c.pocket } else { 0.0 });
        Ok(b)
    };
    blanks.push(wrap("THRT-R", lb + (l - xb1), &[lb], &ebr, &eb)?);
    blanks.push(wrap("THRT-L", xb0 + lb, &[xb0], &ea, &ebr)?);
    if let Some(e2) = &ebr2 {
        blanks.push(wrap("THRT-R2", (l - xc1) + lb2, &[l - xc1], &eb, e2)?);
        blanks.push(wrap("THRT-L2", lb2 + xc0, &[lb2], e2, &ea)?);
    } else {
        blanks.push(wrap("HEEL", l, &[], &eb, &ea)?);
    }
    // the seam map: every cheek run that meets a wall carries the male tab, every wall
    // the female pocket on both long edges; the first cheek locks into each wall's left
    // edge, the second into its right (the square elbow's law, walked round a T)
    let joints = {
        use crate::seam_map::{EdgeOpts, mirrored_x, pair, role_kind, seam_edge, set_edges, shifted};
        let mv = |p: V2| (p.0 - x0, p.1 - y0);
        let c_kind = if c.seamed { role_kind(c.seam, 'b', &c.seam_key) } else { "plain" };
        let (c0, c1) = (blanks[0].name.clone(), blanks[1].name.clone());
        let mut base = Vec::new();
        for (name, start, corners, end, legs, _) in &run_walls {
            let mut net = vec![mv(*start)];
            net.extend(corners.iter().map(|q| mv(*q)));
            net.push(mv(*end));
            let hint = (crate::patterns::gap2::loft::py_sum(legs.iter().map(|l| l.1.0)), crate::patterns::gap2::loft::py_sum(legs.iter().map(|l| l.1.1)));
            let b = corners.first().copied().unwrap_or(*end);
            let first_leg = crate::geometry::py_hypot(b.0 - start.0, b.1 - start.1);
            let o = EdgeOpts { out: Some(hint), avoid: if corners.is_empty() { None } else { Some(vec![first_leg]) }, ..Default::default() };
            base.push(seam_edge(&c0, name, c_kind, &c.seam_key, if c.seamed { c.tab } else { 0.0 }, None, &net, &o)?);
        }
        let other: Vec<Value> = if symmetric {
            base.iter().map(|e| {
                let mut e = e.clone();
                e["piece"] = Value::String(c1.clone());
                e
            }).collect()
        } else {
            shifted(&mirrored_x(&base, Some(&c1)), cb[2], 0.0 - cb[1])
        };
        set_edges(&mut blanks[0], base);
        set_edges(&mut blanks[1], other);
        for wb in blanks.iter_mut().skip(2) {
            let (ln, brk, e1): (f64, Vec<f64>, &EndP) = match wb.name.as_str() {
                "THRT-R" => (lb + (l - xb1), vec![lb], &ebr),
                "THRT-L" => (xb0 + lb, vec![xb0], &ea),
                "HEEL" => (l, vec![], &eb),
                "THRT-R2" => ((l - xc1) + lb2, vec![l - xc1], &eb),
                _ => (lb2 + xc0, vec![lb2], ebr2.as_ref().unwrap_or(&ea)),
            };
            crate::patterns::square_elbow::wrap_edges(wb, ln, d, (c.seamed, c.pocket, c.lap, e1.a), c.seam, &c.seam_key, if brk.is_empty() { None } else { Some(brk) })?;
        }
        let pairs: Vec<_> = run_walls.iter().flat_map(|(name, _, _, _, _, w)| [pair((&c0, name), (w, "left")), pair((&c1, name), (w, "right"))]).collect();
        let mut j = crate::seam_map::link(&mut blanks, &pairs, &c.seam_key)?;
        if !c.seamed {
            for x in &mut j {
                x["family"] = Value::String("weld".into());
            }
        }
        j
    };
    let label = text(c.seam, "label", &c.seam_key).to_string();
    let kind = if cross { "Bullhead cross" } else { "Bullhead tee" };
    let mut res = PatternResult::new(if cross { "bullhead_cross" } else { "bullhead_tee" });
    res.blanks = blanks;
    res.joints = joints;
    res.kind = kind.to_string();
    res.notes.push(format!(
        "{kind} (full-height branch, tee-body construction): trunk {} x {} x {}\", branch {} x {}, {}\" long{}{}.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(l),
        fmt_g(wb),
        fmt_g(d),
        fmt_g(lb),
        if off != 0.0 { format!(", offset {}\"", fmt_g(off)) } else { String::new() },
        if cross { format!("; branch 2 {} x {}, {}\" long", fmt_g(wb2), fmt_g(d), fmt_g(lb2)) } else { String::new() }
    ));
    res.notes.push(if symmetric { "two identical cheeks".into() } else { "mirrored cheeks: one left, one right".to_string() });
    res.notes.push(if c.seamed {
        format!("seamed ({label}): male tab on every cheek edge that meets a wall, female pocket on the throats and heel; walls V-notched at each break")
    } else {
        format!("weld/lap construction ({label})")
    });
    res.notes.push(format!(
        "ends: A {}, B {}, branch {}{}",
        ea.key,
        eb.key,
        ebr.key,
        ebr2.as_ref().map(|e| format!(", branch 2 {}", e.key)).unwrap_or_default()
    ));
    res.warnings.push(format!("{kind}: sizes follow the handbook construction exactly; the corner, opening and break profiles are carried over from the measured square-elbow family - no bullhead has been cut yet, FIRST ARTICLE on the first one."));
    res.construction = Some((if cross { "bullhead_cross" } else { "bullhead" }).into());
    Ok(res)
}
