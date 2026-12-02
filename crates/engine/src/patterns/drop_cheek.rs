//! The transitional ("drop-cheek") elbow: a rectangular elbow that changes its width
//! while it turns.
//!
//! The rule: the heel radius X equals the throat radius plus the width of the small
//! side. The throat is an arc of radius Rt about the origin; the heel is a straight run
//! (the width difference, from the small end's far corner) and then an arc of radius X
//! about a centre moved that difference back along the large end. The two cheeks are
//! mirror images (one left, one right). Seamed, both curved cheek edges take the male
//! tab (the whole compound heel edge offset uniformly) and both wrappers the female
//! pocket; weld/lap, the cheek edges are net with square end extensions. The heel
//! wrapper breaks where the straight run meets the arc.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Entity, Line, Path, Pt, cut_entities, py_hypot};
use crate::job::{Item, fmt_g};
use crate::patterns::radius_elbow::seam_edge_ents;
use crate::patterns::square_elbow::{WrapKw, ctx, flange_clips, flange_warnings, mirror, wrapper_blank};
use crate::seam_map::{piece_gender, role_kind};
use crate::standards::truthy;
use serde_json::{Value, json};

fn u(deg: f64) -> Pt {
    let r = deg.to_radians();
    Pt::new(r.cos(), r.sin())
}

fn scal(p: Pt, s: f64) -> Pt {
    Pt::new(p.x * s, p.y * s)
}

/// The net geometry: which end is small, the heel centre and its corners.
struct Geo {
    a_is_large: bool,
    u_small: Pt,
    u_large: Pt,
    ang_small: f64,
    ang_large: f64,
    small_end: char,
    delta: f64,
    x: f64,
    c: Pt,
    s_pt: Pt,
    l_pt: Pt,
    q: Pt,
    e_a: Pt,
    e_b: Pt,
}

fn geometry(rt: f64, w_a: f64, w_b: f64, theta: f64) -> Geo {
    let (u_a, u_b) = (u(0.0), u(theta));
    let a_is_large = w_a >= w_b;
    let (large_w, small_w, u_large, u_small, ang_large, ang_small, small_end) =
        if a_is_large { (w_a, w_b, u_a, u_b, 0.0, theta, 'b') } else { (w_b, w_a, u_b, u_a, theta, 0.0, 'a') };
    let delta = large_w - small_w;
    let x = rt + small_w;
    let c = scal(u_large, delta);
    Geo {
        a_is_large,
        u_small,
        u_large,
        ang_small,
        ang_large,
        small_end,
        delta,
        x,
        c,
        s_pt: scal(u_small, x),
        l_pt: Pt::new(c.x + u_large.x * x, c.y + u_large.y * x),
        q: Pt::new(c.x + u_small.x * x, c.y + u_small.y * x),
        e_a: scal(u_a, rt),
        e_b: scal(u_b, rt),
    }
}

/// The square connector-plane extension of one end (the far corners clipped 45
/// degrees on a raw flange).
fn end_edge(outer: Pt, inner: Pt, ang_deg: f64, allow: f64, is_a: bool, clip: bool) -> Result<Vec<Pt>, String> {
    let uu = u(ang_deg);
    let n = if is_a { Pt::new(uu.y, -uu.x) } else { Pt::new(-uu.y, uu.x) };
    let push = |p: Pt, q: f64| Pt::new(p.x + n.x * q, p.y + n.y * q);
    let seq = if allow <= 0.0 {
        vec![outer, inner]
    } else if clip {
        let span = py_hypot(outer.x - inner.x, outer.y - inner.y);
        if span <= 2.0 * allow + 1e-9 {
            return Err(format!(
                "drop-cheek end-edge span {}\" too narrow for a {}\" flange corner clip on both sides (needs > {}\")",
                fmt_g(span),
                fmt_g(allow),
                fmt_g(2.0 * allow)
            ));
        }
        let (dx, dy) = ((inner.x - outer.x) / span, (inner.y - outer.y) / span);
        vec![
            outer,
            Pt::new(outer.x + allow * dx + allow * n.x, outer.y + allow * dy + allow * n.y),
            Pt::new(inner.x - allow * dx + allow * n.x, inner.y - allow * dy + allow * n.y),
            inner,
        ]
    } else {
        vec![outer, push(outer, allow), push(inner, allow), inner]
    };
    Ok(if is_a { seq } else { seq.into_iter().rev().collect() })
}

/// The compound heel edge (straight run + arc) from the far corner by end B to the far
/// corner by end A; seamed, offset uniformly by the tab with a relief taper at each
/// outer end.
fn heel_edge_ents(g: &Geo, tab: f64, taper_t: f64) -> Result<Vec<Entity>, String> {
    let ents: Vec<Entity> = if tab <= 0.0 {
        vec![Line::new(g.s_pt, g.q).into(), Arc::new(g.c, g.x, g.ang_small, g.ang_large).into()]
    } else {
        let x_cut = g.x + tab;
        let run = tab * taper_t;
        if g.delta - run < -1e-9 {
            return Err(format!("heel straight run {}\" too short for the {}\" seam tab (needs > {run:.3}\")", fmt_g(g.delta), fmt_g(tab)));
        }
        let p1 = Pt::new(g.s_pt.x + g.u_large.x * run + g.u_small.x * tab, g.s_pt.y + g.u_large.y * run + g.u_small.y * tab);
        let q_cut = Pt::new(g.c.x + g.u_small.x * x_cut, g.c.y + g.u_small.y * x_cut);
        let run_deg = (run / x_cut).to_degrees();
        if run_deg >= (g.ang_large - g.ang_small).abs() - 1e-9 {
            return Err(format!("turn angle too small for the heel arc's seam-tab taper (needs > {run_deg:.2} deg)"));
        }
        let direction = if g.ang_large > g.ang_small { 1.0 } else { -1.0 };
        let p2_ang = g.ang_large - direction * run_deg;
        let p2 = Pt::new(g.c.x + x_cut * p2_ang.to_radians().cos(), g.c.y + x_cut * p2_ang.to_radians().sin());
        vec![Line::new(g.s_pt, p1).into(), Line::new(p1, q_cut).into(), Arc::new(g.c, x_cut, g.ang_small, p2_ang).into(), Line::new(p2, g.l_pt).into()]
    };
    if g.a_is_large {
        return Ok(ents);
    }
    Ok(ents
        .iter()
        .rev()
        .map(|e| match e {
            Entity::Line(l) => Line::new(l.b, l.a).into(),
            Entity::Arc(a) => Arc::new(a.center, a.radius, a.end_deg, a.start_deg).into(),
        })
        .collect())
}

/// One cheek outline: end A extension, throat arc A -> B, end B extension, heel B -> A.
fn cheek_outline(g: &Geo, rt: f64, theta: f64, tab: f64, taper_t: f64, a_a: f64, a_b: f64, clip_a: bool, clip_b: bool) -> Result<Path, String> {
    let far_a = if g.a_is_large { g.l_pt } else { g.s_pt };
    let far_b = if g.a_is_large { g.s_pt } else { g.l_pt };
    if rt > 0.0 && tab > 0.0 && rt - tab <= 1e-6 {
        return Err(format!("throat radius {} too small for the {}\" seam tab", fmt_g(rt), fmt_g(tab)));
    }
    let mut ents: Vec<Entity> = Vec::new();
    let ea = end_edge(far_a, g.e_a, 0.0, a_a, true, clip_a)?;
    let eb = end_edge(far_b, g.e_b, theta, a_b, false, clip_b)?;
    for w in ea.windows(2) {
        ents.push(Line::new(w[0], w[1]).into());
    }
    if rt > 0.0 {
        if tab > 0.0 {
            ents.extend(seam_edge_ents(rt, rt - tab, theta, 0.0, 0.0, taper_t, false, 0.0, 0.0, None, None)?);
        } else {
            ents.push(Arc::new(Pt::new(0.0, 0.0), rt, 0.0, theta).into());
        }
    }
    for w in eb.windows(2) {
        ents.push(Line::new(w[0], w[1]).into());
    }
    ents.extend(heel_edge_ents(g, tab, taper_t)?);
    Ok(Path::new(cut_entities(ents), true).normalized())
}

fn f(item: &Item, key: &str) -> Result<f64, String> {
    item.get(key).and_then(super::gap2::rect_transitions::py_float).ok_or_else(|| format!("'{key}'"))
}

/// The transitional elbow: `width_a`, `width_b` (either may be the small side),
/// `depth`, fit_params `throat` and `angle`.
pub fn drop_cheek(item: &Item, std: &crate::standards::Standards) -> Result<PatternResult, String> {
    let (w_a, w_b, d) = (f(item, "width_a")?, f(item, "width_b")?, f(item, "depth")?);
    let fit = crate::job::fit_params(item);
    let rt = match fit.get("throat") {
        v if !truthy(v) => 0.0,
        Some(v) => super::gap2::rect_transitions::py_float(v).ok_or("throat is not a number")?,
        None => 0.0,
    };
    let theta = match fit.get("angle") {
        None | Some(Value::Null) => 90.0,
        Some(Value::String(s)) if s.is_empty() => 90.0,
        Some(v) => super::gap2::rect_transitions::py_float(v).ok_or("angle is not a number")?,
    };
    if w_a <= 0.0 || w_b <= 0.0 || d <= 0.0 {
        return Err("drop-cheek elbow needs positive width_a, width_b and depth".into());
    }
    if rt < 0.0 {
        return Err("throat radius cannot be negative".into());
    }
    if !(0.0 < theta && theta < 180.0) {
        return Err(format!("turn angle {} out of range (0..180)", fmt_g(theta)));
    }
    let g = geometry(rt, w_a, w_b, theta);
    let c = ctx(item, std)?;
    let th = std.arc_radians(theta);
    let throat_len = rt * th;
    let heel_len = g.delta + g.x * th;
    let tab_eff = if c.seamed { c.tab } else { 0.0 };
    let (clip_a, clip_b) = flange_clips(&c);
    let (clip_a, clip_b) = (clip_a && !c.seamed, clip_b && !c.seamed);
    let cheek = cheek_outline(&g, rt, theta, tab_eff, c.taper_t, c.a_a, c.a_b, clip_a, clip_b)?;
    let hk = if c.seamed { role_kind(c.seam, 'b', &c.seam_key) } else { "plain" };
    let mut blanks = vec![Blank::new("CHK-L", cheek.clone()), Blank::new("CHK-R", mirror(&cheek))];
    for (b, hand) in blanks.iter_mut().zip(["left", "right"]) {
        b.set_f64("throat_r", rt);
        b.set_f64("heel_r", g.x);
        b.set_f64("delta", g.delta);
        b.set_f64("sweep_deg", theta);
        b.set("seamed", c.seamed);
        b.set("hand", hand);
        b.set("seam_kinds", json!([hk]));
        b.set("seam_gender", piece_gender(&[hk.to_string()]));
    }
    let heel_break = if g.small_end == 'a' { g.delta } else { g.x * th };
    let kw = WrapKw {
        seamed: c.seamed,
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
    let wk: Vec<String> = if c.seamed {
        vec![role_kind(c.seam, 'a', &c.seam_key).to_string()]
    } else if c.lap > 0.0 {
        vec!["lap".into(), "plain".into()]
    } else {
        vec!["plain".into()]
    };
    let mut heel = wrapper_blank("HEEL", heel_len, d, &kw, &[heel_break])?;
    heel.set_f64("dev_len", heel_len);
    heel.set_f64("straight", g.delta);
    heel.set_f64("radius", g.x);
    heel.set("seamed", c.seamed);
    heel.set_f64("pocket", if c.seamed { c.pocket } else { 0.0 });
    blanks.push(heel);
    if rt > 0.0 {
        let mut thrt = wrapper_blank("THRT", throat_len, d, &kw, &[])?;
        thrt.set_f64("dev_len", throat_len);
        thrt.set("seamed", c.seamed);
        thrt.set_f64("pocket", if c.seamed { c.pocket } else { 0.0 });
        blanks.push(thrt);
    }
    for b in blanks.iter_mut().skip(2) {
        b.set("seam_kinds", json!(wk));
        b.set("seam_gender", piece_gender(&wk));
    }
    // the seam map: the cheek's throat arc (rt, origin) and compound heel (small-end far
    // corner -> straight run delta -> arc X about C -> large-end far corner) against the
    // THRT / HEEL pieces; the cheek outline was moved, so the frame shift is read off its
    // first arc (throat arcs about the origin, heel arcs about C)
    let mut joints = Vec::new();
    let shift = cheek.entities.iter().find_map(|e| match e {
        crate::geometry::Entity::Arc(a) => Some(if a.radius < (rt + g.x) / 2.0 { (a.center.x, a.center.y) } else { (a.center.x - g.c.x, a.center.y - g.c.y) }),
        _ => None,
    });
    if let Some((sx, sy)) = shift {
        use crate::seam_map::{EdgeOpts, arc_pts, mirrored_x, pair, seam_edge, set_edges, shifted};
        let mut heel_net = vec![(g.s_pt.x + sx, g.s_pt.y + sy), (g.q.x + sx, g.q.y + sy)];
        heel_net.extend(arc_pts(g.c.x, g.c.y, g.x, g.ang_small, g.ang_large, 0.25).into_iter().map(|(px, py)| (px + sx, py + sy)));
        let um = ((theta / 2.0).to_radians().cos(), (theta / 2.0).to_radians().sin());
        let inside = ((rt * um.0 + g.c.x + g.x * um.0) / 2.0 + sx, (rt * um.1 + g.c.y + g.x * um.1) / 2.0 + sy);
        let mut base = vec![seam_edge("CHK-L", "heel", hk, &c.seam_key, tab_eff, None, &heel_net, &EdgeOpts { inside: Some(inside), avoid: Some(vec![g.delta]), ..Default::default() })?];
        if rt > 0.0 {
            let thr: Vec<(f64, f64)> = arc_pts(0.0, 0.0, rt, 0.0, theta, 0.25).into_iter().map(|(px, py)| (px + sx, py + sy)).collect();
            base.push(seam_edge("CHK-L", "throat", hk, &c.seam_key, tab_eff, None, &thr, &EdgeOpts { inside: Some(inside), ..Default::default() })?);
        }
        let cb = cheek.bbox();
        let right = shifted(&mirrored_x(&base, Some("CHK-R")), cb[2], 0.0 - cb[1]);
        set_edges(&mut blanks[0], base);
        set_edges(&mut blanks[1], right);
        let hi = blanks.iter().position(|b| b.name == "HEEL").unwrap_or(2);
        crate::patterns::square_elbow::wrap_seam_edges(&mut blanks[hi], heel_len, d, &c, Some(vec![heel_break]))?;
        let mut pairs = vec![pair(("CHK-L", "heel"), ("HEEL", "left")), pair(("CHK-R", "heel"), ("HEEL", "right"))];
        if let Some(ti) = blanks.iter().position(|b| b.name == "THRT") {
            crate::patterns::square_elbow::wrap_seam_edges(&mut blanks[ti], throat_len, d, &c, None)?;
            pairs.push(pair(("CHK-L", "throat"), ("THRT", "left")));
            pairs.push(pair(("CHK-R", "throat"), ("THRT", "right")));
        }
        joints = crate::patterns::square_elbow::cheek_wrap_joints(&mut blanks, &pairs, &c)?;
    }
    let label = c.seam.get("label").map(crate::pipeline::py_str).unwrap_or_else(|| c.seam_key.clone());
    let (small_lbl, large_lbl) = if g.small_end == 'a' { ("A", "B") } else { ("B", "A") };
    let mut res = PatternResult::new("drop_cheek");
    res.joints = joints;
    res.notes = vec![
        format!(
            "Drop-cheek (transitional) elbow: end A {}, end B {} (small side end {small_lbl}, large side end {large_lbl}), throat R {}, turn {} deg, heel radius X = {} (= throat R + small-side width, handbook p.72)",
            fmt_g(w_a),
            fmt_g(w_b),
            fmt_g(rt),
            fmt_g(theta),
            fmt_g(g.x)
        ),
        format!(
            "heel stretchout {heel_len:.4} = straight {:.4} (large-small width delta) + radius portion {:.4} (X x turn angle); throat stretchout {throat_len:.4} = Rt x turn angle",
            g.delta,
            g.x * th
        ),
        "two MIRRORED cheeks (CHK-L / CHK-R), not identical copies — handbook Fig. 39 note ('flip the cheek pattern so that you have one left and one right pattern')".into(),
        if c.seamed {
            format!(
                "seamed construction ({label}): male {}\" tab on both cheek edges (throat arc + the compound heel edge, offset uniformly), female pocket on both wrapper pieces (shop rule, the duct construction standard 05 sec 4.2 — same convention as radius_elbow / square_elbow, applied here by inference)",
                fmt_g(c.tab)
            )
        } else {
            format!("weld/lap construction ({label}): net cheek edges, square end extensions")
        },
    ];
    res.warnings = vec!["drop-cheek / transitional elbow: NO reference cut part exists — construction is the handbook's own p.72/Fig.38-39 development plus this engine's generic male-tab/relief-taper idiom (cam.taper_deg, hold=0), not a measured shop rule for THIS fitting's cheek. FIRST ARTICLE required before cutting production metal.".into()];
    flange_warnings(&c, &mut res.warnings);
    res.blanks = blanks;
    res.kind = "Drop-cheek (transitional) elbow".into();
    Ok(res)
}

/// The transitional elbow as a job item: its pieces, checked, quantity expanded (an
/// unnamed item's pieces are marked DROP).
pub fn drop_cheek_blanks(item: &Item, std: &crate::standards::Standards) -> Result<crate::pipeline::ItemOutput, crate::job::JobError> {
    let name = item.get("name").map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
    // a size the builder reads and the item does not carry, named the front door's way
    for (k, label) in [("width_a", "width at side A"), ("width_b", "width at side B"), ("depth", "depth")] {
        if !item.contains_key(k) {
            let who = item.get("name").filter(|v| truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
            return Err(crate::job::JobError::new(format!("{who}: no {label} was given - this fitting needs its {label} (in inches)")));
        }
    }
    let res = drop_cheek(item, std).map_err(|e| crate::job::JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(crate::job::JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("DROP").to_string();
    let blanks = crate::pipeline::expand_qty(item, &res, &mark);
    Ok(crate::pipeline::ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}
