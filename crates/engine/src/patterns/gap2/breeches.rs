//! Round and flat-oval breeches / Y branches and the round three-way: one trunk splitting
//! into two (or three) legs.
//!
//! Every leg is a RULED body between the trunk's end section and the leg's own end
//! section (`loft::loft_sections` between two rounds, the convex-hull pairing of
//! `ruled::rulings_step` when an end has flats), and the legs meet on the CROTCH: each
//! ruling is cut where it crosses the crotch - the bisecting plane for a mirror pair, the
//! neighbour's surface (as flat triangles, `TriSurface`) otherwise - the part on the
//! leg's own side kept and laid flat by triangulation (`develop_safe`, true lengths along
//! every ruling).
//!
//! The frame: the trunk axis is +z, the legs lie in the x-z plane (left toward -x), the
//! trunk end (END A) at z = 0, the legs leave the trunk axis at the Y vertex
//! (0, 0, trunk straight). Leg k leaves along (sin a_k, 0, cos a_k) and ends square to
//! that axis `length` along it.
//!
//! Constructions: "cones" (T1, two lofts from the full trunk circle clipped at the
//! crotch), "gusset" (T2, the legs clipped short of the crotch plane each side and a flat
//! GUSSET web between them; a mirror pair only), "straight" (T3, T1 with a short TRUNK
//! straight below the Y vertex). The three-way's centre leg is cut by both crotches.
//!
//! New numbers live in `gap2.breeches.*` (`gk`); every result warns FIRST ARTICLE.

use super::loft::{Frame, Kept, Plane, Strip, add, clip, dist, dot, lerp, loft_sections, mul, nondevelopable_note, py_e, radians, sub, third, unit};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Path, py_hypot};
use crate::job::{Item, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::round_branch::rb_std;
use crate::patterns::ruled::{P3, closed_path, polyline_length, rulings_step, simplify};
use crate::patterns::sections::{P2, Section};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::f64::consts::PI;

const HALF_TURN: f64 = PI;
const FULL_TURN: f64 = 2.0 * PI;
/// The outward normal pointing -v (the bottom).
const DOWN: f64 = 1.5 * PI;

/// A refusal; `reach` marks the crotch running out to the end of a leg (the legs are too
/// short for their size and angle), which a longer leg mends.
#[derive(Debug)]
pub struct BErr {
    pub msg: String,
    pub reach: bool,
}

impl From<String> for BErr {
    fn from(msg: String) -> Self {
        Self { msg, reach: false }
    }
}

type BRes<T> = Result<T, BErr>;

fn refuse<T>(msg: impl Into<String>) -> BRes<T> {
    Err(BErr { msg: msg.into(), reach: false })
}

/// The family's numbers (`gap2.breeches.*`).
#[derive(Clone, Copy, Debug)]
pub struct G {
    pub trunk_straight: f64,
    pub gusset: f64,
    pub min_rise: f64,
    pub min_gap: f64,
    pub auto_length_max: f64,
    pub min_split_deg: f64,
    pub max_angle: f64,
    pub crotch_gap_max: f64,
    pub oval_seam_frac: f64,
    pub dev_tol: f64,
    pub flat_step: f64,
    pub refine_tol: f64,
    pub crotch_step: f64,
}

pub fn gk(std: &Standards) -> G {
    let blk = std.block("gap2").get("breeches").and_then(Value::as_object);
    let n = |k: &str, d: f64| blk.and_then(|b| b.get(k)).filter(|v| v.is_number()).and_then(Value::as_f64).unwrap_or(d);
    G {
        trunk_straight: n("trunk_straight", 2.0),
        gusset: n("gusset", 1.0),
        min_rise: n("min_rise", 1.0),
        min_gap: n("min_gap", 0.5),
        auto_length_max: n("auto_length_max", 96.0),
        min_split_deg: n("min_split_deg", 5.0),
        max_angle: n("max_angle", 80.0),
        crotch_gap_max: n("crotch_gap_max", 0.25),
        oval_seam_frac: n("oval_seam_frac", 0.25),
        dev_tol: n("dev_tol", 0.002),
        flat_step: n("flat_step", 0.5),
        refine_tol: n("refine_tol", 0.004),
        crotch_step: n("crotch_step", 0.5),
    }
}

/// Python's truthiness of a field.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// A payload value as a number (blank takes `default`); a refusal naming the field when
/// it is not one.
pub fn num(v: Option<&Value>, name: &str, default: Option<f64>) -> Result<Option<f64>, String> {
    let v = match v {
        None | Some(Value::Null) => return Ok(default),
        Some(Value::String(s)) if s.is_empty() => return Ok(default),
        Some(v) => v,
    };
    let bad = || format!("{name} {} is not a number - type it in inches", py_repr(v));
    let x = match v {
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().ok_or_else(bad)?,
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| bad())?,
        _ => return Err(bad()),
    };
    if !x.is_finite() {
        return Err(format!("{name} is not a size - type it in inches"));
    }
    Ok(Some(x))
}

/// `{:+g}`.
fn plus_g(v: f64) -> String {
    let s = fmt_g(v);
    if s.starts_with('-') { s } else { format!("+{s}") }
}

// ---------------------------------------------------------------------------------
// development that survives fans
// ---------------------------------------------------------------------------------

/// Lay a run of rulings flat by triangulation with true 3D lengths, each quad split along
/// its shorter diagonal; where two neighbouring rulings share an end (a fan) the side to
/// open to is taken from the quad laid before.
pub fn develop_safe(us: &[f64], rul: &[(P3, P3)], t0: Option<Vec<f64>>, t1: Option<Vec<f64>>) -> Result<Strip, String> {
    let n = rul.len();
    if n < 2 {
        return Err("need at least two rulings to develop".into());
    }
    let t0 = t0.unwrap_or_else(|| vec![0.0; n]);
    let t1 = t1.unwrap_or_else(|| vec![1.0; n]);
    let mut a2: Vec<P2> = vec![(0.0, 0.0); n];
    let mut b2: Vec<P2> = vec![(0.0, 0.0); n];
    b2[0] = (0.0, dist(rul[0].0, rul[0].1));
    let mut err: f64 = 0.0;
    let mut away: P2 = (-1.0, b2[0].1 / 2.0);
    for i in 0..n - 1 {
        let ((ai, bi), (aj, bj)) = (rul[i], rul[i + 1]);
        let (da, db, dj) = (dist(ai, aj), dist(bi, bj), dist(aj, bj));
        let (d1, d2) = (dist(ai, bj), dist(bi, aj));
        if d1 <= d2 {
            b2[i + 1] = if db < 1e-12 { b2[i] } else { third(a2[i], b2[i], d1, db, Some(away), true) };
            let rf = if db < 1e-12 { away } else { b2[i] };
            a2[i + 1] = if da < 1e-12 { a2[i] } else { third(a2[i], b2[i + 1], da, dj, Some(rf), true) };
            let chk = py_hypot(b2[i].0 - a2[i + 1].0, b2[i].1 - a2[i + 1].1);
            err = err.max((chk - d2).abs());
        } else {
            a2[i + 1] = if da < 1e-12 { a2[i] } else { third(a2[i], b2[i], da, d2, Some(away), true) };
            let rf = if da < 1e-12 { away } else { a2[i] };
            b2[i + 1] = if db < 1e-12 { b2[i] } else { third(a2[i + 1], b2[i], dj, db, Some(rf), true) };
            let chk = py_hypot(a2[i].0 - b2[i + 1].0, a2[i].1 - b2[i + 1].1);
            err = err.max((chk - d1).abs());
        }
        away = ((a2[i].0 + b2[i].0) / 2.0, (a2[i].1 + b2[i].1) / 2.0);
    }
    Ok(Strip { us: us.to_vec(), a2, b2, t0, t1, max_error: err, src: rul.to_vec() })
}

/// `develop_safe` on every run of consecutive kept rulings, one strip each.
pub fn develop_clipped_safe(us: &[f64], clipped: &[Option<Kept>]) -> Result<Vec<Strip>, String> {
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (i, c) in clipped.iter().enumerate() {
        if c.is_none() {
            if cur.len() >= 2 {
                runs.push(std::mem::take(&mut cur));
            }
            cur.clear();
        } else {
            cur.push(i);
        }
    }
    if cur.len() >= 2 {
        runs.push(cur);
    }
    runs.iter()
        .map(|run| {
            let k = |i: &usize| clipped[*i].unwrap();
            develop_safe(
                &run.iter().map(|i| us[*i]).collect::<Vec<_>>(),
                &run.iter().map(|i| (k(i).0, k(i).1)).collect::<Vec<_>>(),
                Some(run.iter().map(|i| k(i).2).collect()),
                Some(run.iter().map(|i| k(i).3).collect()),
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------
// outline helpers (shared with the cone branches)
// ---------------------------------------------------------------------------------

/// A closed polygon offset OUTWARD, edge i (pts[i] -> pts[i+1]) by dists[i]: every vertex
/// the meeting of its two offset lines. An edge the offset turns inside out is dropped
/// and its neighbours meet instead; a convex corner whose mitre would run past `mitre` x
/// the offset is bevelled.
pub fn offset_polygon(pts: &[P2], dists: &[f64], mitre: f64) -> Result<Vec<P2>, String> {
    let n = pts.len();
    let mut area = 0.0;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        area += a.0 * b.1 - b.0 * a.1;
    }
    let sgn = if area >= 0.0 { 1.0 } else { -1.0 };
    // (offset start, dir, normal, d)
    let mut e: Vec<(P2, P2, P2, f64)> = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let ln = py_hypot(dx, dy);
        if ln < 1e-12 {
            return Err("a zero-length edge in an outline - make the legs longer or the angles wider".into());
        }
        let nr = (sgn * dy / ln, -sgn * dx / ln);
        let d = dists[i];
        e.push(((a.0 + nr.0 * d, a.1 + nr.1 * d), (dx / ln, dy / ln), nr, d));
    }
    let meet = |i: usize, j: usize, anchor: P2| -> (P2, bool) {
        let (a1, e1, n1, d1) = e[i];
        let (a2, e2, n2, d2) = e[j];
        let det = e1.0 * e2.1 - e1.1 * e2.0;
        if det.abs() < 1e-4 {
            return ((anchor.0 + 0.5 * (n1.0 * d1 + n2.0 * d2), anchor.1 + 0.5 * (n1.1 * d1 + n2.1 * d2)), false);
        }
        let s = ((a2.0 - a1.0) * e2.1 - (a2.1 - a1.1) * e2.0) / det;
        ((a1.0 + e1.0 * s, a1.1 + e1.1 * s), true)
    };
    let mut act: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    loop {
        let m = act.len();
        let vert: Vec<P2> = (0..m).map(|k| meet(act[(k + m - 1) % m], act[k], pts[act[k]]).0).collect();
        let mut bad = None;
        if m > 3 && guard < 4 * n {
            for k in 0..m {
                let d = e[act[k]].1;
                let (v0, v1) = (vert[k], vert[(k + 1) % m]);
                if (v1.0 - v0.0) * d.0 + (v1.1 - v0.1) * d.1 < -1e-12 {
                    bad = Some(k);
                    break;
                }
            }
        }
        match bad {
            None => break,
            Some(k) => {
                act.remove(k);
                guard += 1;
            }
        }
    }
    let m = act.len();
    let mut out = Vec::new();
    for k in 0..m {
        let (i0, i1) = (act[(k + m - 1) % m], act[k]);
        let p = pts[i1];
        let (q, ok) = meet(i0, i1, p);
        let (d1, d2) = (e[i0].3, e[i1].3);
        if d1 <= 0.0 && d2 <= 0.0 {
            out.push(p);
            continue;
        }
        let (n1, n2) = (e[i0].2, e[i1].2);
        let det = e[i0].1.0 * e[i1].1.1 - e[i0].1.1 * e[i1].1.0;
        let convex = sgn * det > 0.0;
        if ok && convex && py_hypot(q.0 - p.0, q.1 - p.1) > mitre * d1.max(d2).max(1e-9) {
            out.push((p.0 + n1.0 * d1, p.1 + n1.1 * d1));
            out.push((p.0 + n2.0 * d2, p.1 + n2.1 * d2));
        } else {
            out.push(q);
        }
    }
    Ok(out)
}

fn dedupe_with_dists(pts: &[P2], dists: &[f64], eps: f64) -> (Vec<P2>, Vec<f64>) {
    let mut op: Vec<P2> = Vec::new();
    let mut od: Vec<f64> = Vec::new();
    for (&p, &d) in pts.iter().zip(dists) {
        if let Some(l) = op.last()
            && py_hypot(p.0 - l.0, p.1 - l.1) < eps
        {
            *od.last_mut().unwrap() = d;
            continue;
        }
        op.push(p);
        od.push(d);
    }
    if op.len() > 1 && py_hypot(op[0].0 - op[op.len() - 1].0, op[0].1 - op[op.len() - 1].1) < eps {
        op.pop();
        od.pop();
    }
    (op, od)
}

/// A closed outline wound CW (the shop rule for an outer).
pub fn cw_path(pts: &[P2]) -> Result<Path, String> {
    let path = closed_path(pts)?;
    if path.signed_area() > 0.0 {
        let rev: Vec<P2> = pts.iter().rev().copied().collect();
        return closed_path(&rev);
    }
    Ok(path)
}

/// A developed strip as a cut blank: the A edge walked with a class per ruling (`cls_a`:
/// 0 = a connector edge, 1, 2 ... = a crotch edge), each class its own allowance
/// (`dist_a`), the B edge `dist_b`, the first and last rulings the seam flaps; with
/// `extend_a` every ruling's A end runs that much farther out along its own ruling first.
/// Returns the blank and the kept ruling indices.
pub fn blank_from_strip(strip: &Strip, name: &str, cls_a: &[usize], dist_a: &[(usize, f64)], dist_b: f64, seam_lo: f64, seam_hi: f64, tol: f64, extend_a: f64) -> Result<(Blank, Vec<usize>), String> {
    let n = strip.a2.len();
    let mut fa = strip.a2.clone();
    let fb = strip.b2.clone();
    if extend_a > 0.0 {
        fa = fa
            .iter()
            .zip(&fb)
            .map(|(a, b)| {
                let (dx, dy) = (a.0 - b.0, a.1 - b.1);
                let ln = py_hypot(dx, dy);
                if ln < 1e-12 { *a } else { (a.0 + dx / ln * extend_a, a.1 + dy / ln * extend_a) }
            })
            .collect();
    }
    let seg: Vec<usize> = (0..n - 1).map(|i| if cls_a[i] == cls_a[i + 1] { cls_a[i] } else { cls_a[i].max(cls_a[i + 1]) }).collect();
    let mut keep: BTreeSet<usize> = [0, n - 1].into_iter().collect();
    for i in 0..n - 1 {
        if cls_a[i] != cls_a[i + 1] {
            keep.insert(i);
            keep.insert(i + 1);
        }
    }
    let kl: Vec<usize> = keep.into_iter().collect();
    let mut idx: BTreeSet<usize> = simplify(&fa, tol / 2.0, &kl).into_iter().collect();
    idx.extend(simplify(&fb, tol / 2.0, &kl));
    let idx: Vec<usize> = idx.into_iter().collect();
    let m = idx.len();
    let mut pts: Vec<P2> = idx.iter().map(|i| fa[*i]).collect();
    pts.extend(idx.iter().rev().map(|i| fb[*i]));
    let class_d = |c: usize| dist_a.iter().find(|(k, _)| *k == c).map_or(0.0, |(_, d)| *d);
    let mut dists: Vec<f64> = (0..m - 1).map(|k| class_d(seg[idx[k]])).collect();
    dists.push(seam_hi);
    dists.extend(std::iter::repeat_n(dist_b, m - 1));
    dists.push(seam_lo);
    let (pts, dists) = dedupe_with_dists(&pts, &dists, 0.02);
    let out = if dists.iter().any(|d| *d > 0.0) { offset_polygon(&pts, &dists, 4.0)? } else { pts };
    let path = cw_path(&out)?;
    let mut b = Blank::new(name, path);
    b.set("rulings", n);
    b.set_f64("tri_error", strip.max_error);
    b.set_f64("len_a", polyline_length(&strip.a2));
    b.set_f64("len_b", polyline_length(&strip.b2));
    Ok((b, idx))
}

// ---------------------------------------------------------------------------------
// sections and lofts
// ---------------------------------------------------------------------------------

/// An end's shape: a round of this diameter or a flat oval width x depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Round(f64),
    Oval(f64, f64),
}

impl Shape {
    fn word(&self) -> &'static str {
        match self {
            Shape::Round(_) => "round",
            Shape::Oval(..) => "oval",
        }
    }
    /// Half the longest dimension (a conservative reach).
    fn extent(&self) -> f64 {
        match *self {
            Shape::Round(d) => d / 2.0,
            Shape::Oval(w, d) => w.max(d) / 2.0,
        }
    }
    fn section(&self, psi: f64, frac: f64, std: &Standards) -> Result<Section, String> {
        match *self {
            Shape::Round(d) => Section::round(d, psi, std),
            Shape::Oval(w, d) => Section::flat_oval_frac(w, d, Some(psi), frac, std),
        }
    }
}

type Rul = Vec<(P3, P3)>;

fn subdivide(us: &[f64], rul: &[(P3, P3)], step: f64) -> (Vec<f64>, Rul) {
    let mut ou = vec![us[0]];
    let mut orl = vec![rul[0]];
    for k in 1..rul.len() {
        let ((a0, b0), (a1, b1)) = (rul[k - 1], rul[k]);
        let m = (dist(a0, a1).max(dist(b0, b1)) / step - 1e-9).ceil() as i64;
        for j in 1..m {
            let f = j as f64 / m as f64;
            ou.push(us[k - 1] + (us[k] - us[k - 1]) * f);
            orl.push((lerp(a0, a1, f), lerp(b0, b1, f)));
        }
        ou.push(us[k]);
        orl.push(rul[k]);
    }
    (ou, orl)
}

/// The ruled body from `sa` in `fa` to `sb` in `fb`: girth parameters 0 .. 1 from the
/// seam and the rulings, closed (the last ruling is the first).
pub fn make_loft(sa: &Section, fa: &Frame, sb: &Section, fb: &Frame, flat_step: f64) -> Result<(Vec<f64>, Rul), String> {
    let round = |s: &Section| matches!(s.kind, crate::patterns::sections::Kind::Round);
    let closes = |rul: &Rul| dist(rul[0].0, rul[rul.len() - 1].0) > 1e-9 || dist(rul[0].1, rul[rul.len() - 1].1) > 1e-9;
    if round(sa) && round(sb) {
        let lo = loft_sections(sa, fa, sb, fb, 0.25, 0.0);
        let (mut us, mut rul) = (lo.us, lo.rul);
        if closes(&rul) {
            rul.push(rul[0]);
            us.push(1.0);
        }
        return Ok((us, rul));
    }
    let (rl, psis) = rulings_step(sa, sb, 1.0, 0.0, 0.0, 0.002, &[], 0.75)?;
    let s0 = sa.seam_psi();
    let mut rul: Rul = rl.iter().map(|(p, q)| (fa.to3(p.0, p.1, 0.0), fb.to3(q.0, q.1, 0.0))).collect();
    let mut us: Vec<f64> = psis.iter().map(|ps| (ps - s0) / FULL_TURN).collect();
    if closes(&rul) {
        rul.push(rul[0]);
        us.push(1.0);
    }
    Ok(subdivide(&us, &rul, flat_step))
}

type Tags = Vec<Option<usize>>;

/// Clip every ruling by each plane in turn, keeping the side where sign x distance is
/// positive: the kept rulings and, per ruling, the plane that cut its start.
fn clip_all(rul: &[(P3, P3)], planes: &[Plane], signs: &[f64]) -> (Vec<Option<Kept>>, Tags) {
    let mut cur: Vec<Option<Kept>> = rul.iter().map(|&(p, q)| Some((p, q, 0.0, 1.0))).collect();
    let mut tags: Tags = vec![None; rul.len()];
    for (k, (pl, sg)) in planes.iter().zip(signs).enumerate() {
        let idx: Vec<usize> = (0..cur.len()).filter(|i| cur[*i].is_some()).collect();
        let base: Rul = idx.iter().map(|i| (cur[*i].unwrap().0, cur[*i].unwrap().1)).collect();
        let f = |p: P3| sg * pl.f(p);
        let res = clip(&base, &f, true, 96);
        let mut nxt = cur.clone();
        for (&i, r) in idx.iter().zip(res) {
            match r {
                None => nxt[i] = None,
                Some((a, b, ta, tb)) => {
                    let c = cur[i].unwrap();
                    let span = c.3 - c.2;
                    if ta > 1e-12 {
                        tags[i] = Some(k);
                    }
                    nxt[i] = Some((a, b, c.2 + span * ta, c.2 + span * tb));
                }
            }
        }
        cur = nxt;
    }
    (cur, tags)
}

/// A loft's lateral surface as flat triangles, for the crossings of a straight ruling of
/// another body with it (a segment-triangle crossing test).
pub struct TriSurface {
    tri: Vec<(P3, P3, P3)>,
}

impl TriSurface {
    pub fn new(rul: &[(P3, P3)]) -> Self {
        let mut tri = Vec::new();
        for w in rul.windows(2) {
            let ((a0, b0), (a1, b1)) = (w[0], w[1]);
            if dist(a0, a1) + dist(b0, b1) < 1e-12 {
                continue;
            }
            for (a, b, c) in [(a0, b0, b1), (a0, b1, a1)] {
                tri.push((a, sub(b, a), sub(c, a)));
            }
        }
        Self { tri }
    }

    pub fn crossings(&self, p: P3, q: P3) -> Vec<f64> {
        let d = sub(q, p);
        let mut out = Vec::new();
        for &(a, e1, e2) in &self.tri {
            let h = (d.1 * e2.2 - d.2 * e2.1, d.2 * e2.0 - d.0 * e2.2, d.0 * e2.1 - d.1 * e2.0);
            let det = e1.0 * h.0 + e1.1 * h.1 + e1.2 * h.2;
            if -1e-14 < det && det < 1e-14 {
                continue;
            }
            let inv = 1.0 / det;
            let s = (p.0 - a.0, p.1 - a.1, p.2 - a.2);
            let u = (s.0 * h.0 + s.1 * h.1 + s.2 * h.2) * inv;
            if !(-1e-9..=1.0 + 1e-9).contains(&u) {
                continue;
            }
            let qq = (s.1 * e1.2 - s.2 * e1.1, s.2 * e1.0 - s.0 * e1.2, s.0 * e1.1 - s.1 * e1.0);
            let v = (d.0 * qq.0 + d.1 * qq.1 + d.2 * qq.2) * inv;
            if v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            let t = (e2.0 * qq.0 + e2.1 * qq.1 + e2.2 * qq.2) * inv;
            if 1e-6 < t && t < 1.0 - 1e-9 {
                out.push(t);
            }
        }
        out
    }
}

/// Cut the START of every ruling where it leaves the bodies in `tris` (pair index,
/// surface): the part inside a neighbour's body is not this leg's surface.
fn clip_surfaces(rul: &[(P3, P3)], cur: Vec<Option<Kept>>, tags: Tags, tris: &[(usize, &TriSurface)]) -> (Vec<Option<Kept>>, Tags) {
    let mut out = cur;
    let mut tg = tags;
    for (i, &(p, q)) in rul.iter().enumerate() {
        let Some(c) = out[i] else { continue };
        let (mut best, mut which) = (c.2, None);
        for (k, tri) in tris {
            for t in tri.crossings(p, q) {
                if t > best {
                    best = t;
                    which = Some(*k);
                }
            }
        }
        let Some(w) = which else { continue };
        if best >= c.3 - 1e-9 {
            out[i] = None;
            continue;
        }
        out[i] = Some((lerp(p, q, best), c.1, best, c.3));
        tg[i] = Some(w);
    }
    (out, tg)
}

// ---------------------------------------------------------------------------------
// the body of a breeches
// ---------------------------------------------------------------------------------

/// One leg as the job asks for it.
#[derive(Clone, Debug)]
pub struct LegSpec {
    pub key: &'static str,
    pub angle: f64,
    pub shape: Shape,
    pub length: f64,
    pub auto: bool,
}

/// A whole breeches as the job asks for it.
#[derive(Clone, Debug)]
pub struct Spec {
    pub trunk: Shape,
    pub zv: f64,
    pub legs: Vec<LegSpec>,
    pub gusset: f64,
    pub oval_seam: bool,
}

/// One leg after clipping.
pub struct LegBody {
    pub key: &'static str,
    pub angle: f64,
    pub length: f64,
    pub d: P3,
    pub shape: Shape,
    pub fb: Frame,
    pub us: Vec<f64>,
    pub rul: Rul,
    pub clipped: Vec<Option<Kept>>,
    pub tags: Tags,
    pub strip: Option<Strip>,
    /// (pair index, -1 left / +1 right)
    pub pairs: Vec<(usize, f64)>,
    /// the mirror pairs among them
    pub planes: Vec<(usize, f64)>,
    pub ring: Vec<P3>,
}

/// Everything geometric about one breeches, built once.
pub struct Body {
    pub legs: Vec<LegBody>,
    pub mirror: Vec<bool>,
    pub planes: Vec<Option<Plane>>,
    pub gap: Vec<f64>,
    pub plane_dev: Vec<Option<f64>>,
    pub ring_gap: Vec<f64>,
    pub zv: f64,
    pub trunk: Shape,
}

fn end_ring(shape: &Shape, fb: &Frame, std: &Standards, n: usize) -> Result<Vec<P3>, String> {
    let s = shape.section(0.0, 0.5, std)?;
    Ok((0..n)
        .map(|i| {
            let (u, v) = s.point(s.perimeter * i as f64 / n as f64);
            fb.to3(u, v, 0.0)
        })
        .collect())
}

fn seg_dist(p: P3, a: P3, b: P3) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 < 1e-18 { 0.0 } else { 0.0f64.max(1.0f64.min(dot(sub(p, a), ab) / l2)) };
    dist(p, add(a, mul(ab, t)))
}

/// The smallest distance between two closed rings of points.
fn ring_gap(ra: &[P3], rb: &[P3]) -> f64 {
    let mut best = f64::INFINITY;
    for (pp, qq) in [(ra, rb), (rb, ra)] {
        let m = qq.len();
        for &p in pp {
            for j in 0..m {
                let d = seg_dist(p, qq[j], qq[(j + 1) % m]);
                if d < best {
                    best = d;
                }
            }
        }
    }
    best
}

fn hausdorff(p: &[P3], q: &[P3]) -> f64 {
    let one = |pp: &[P3], qq: &[P3]| {
        let mut w: f64 = 0.0;
        let step = (pp.len() / 160).max(1);
        for &x in pp.iter().step_by(step) {
            let best = (0..qq.len() - 1).map(|i| seg_dist(x, qq[i], qq[i + 1])).fold(f64::INFINITY, |a, b| if b < a { b } else { a });
            w = w.max(best);
        }
        w
    };
    if p.len() < 2 || q.len() < 2 {
        return 0.0;
    }
    one(p, q).max(one(q, p))
}

fn leg_geometry(angle: f64, length: f64, zv: f64) -> Result<(P3, Frame), String> {
    let a = radians(angle);
    let d = (a.sin(), 0.0, a.cos());
    let centre = add((0.0, 0.0, zv), mul(d, length));
    let fb = Frame::new(centre, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?.tilted(0.0, angle, 0.0)?;
    Ok((d, fb))
}

fn is_mirror(li: &LegBody, lj: &LegBody) -> bool {
    li.key == "L" && lj.key == "R" && (li.angle + lj.angle).abs() < 1e-9 && li.shape == lj.shape && (li.length - lj.length).abs() < 1e-9
}

/// Build the legs of a breeches from its spec (automatic leg lengths resolved in place).
pub fn build_body(spec: &mut Spec, std: &Standards, develop_strips: bool, quick: bool) -> BRes<Body> {
    let g = gk(std);
    let (trunk, zv) = (spec.trunk, spec.zv);
    let gus = spec.gusset;
    let nleg = spec.legs.len();
    for w in spec.legs.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if b.angle - a.angle < g.min_split_deg - 1e-9 {
            return refuse(format!(
                "the {} and {} legs leave the trunk {:.1} deg apart - at least {} deg is needed; spread the leg angles (a straight run with a branch is a lateral, not a breeches)",
                a.key,
                b.key,
                b.angle - a.angle,
                fmt_g(g.min_split_deg)
            ));
        }
    }
    if spec.legs.iter().any(|l| l.auto) {
        resolve_auto_lengths(spec, std, &g)?;
    }
    let mut legs: Vec<LegBody> = Vec::new();
    for lg in &spec.legs {
        let (d, fb) = leg_geometry(lg.angle, lg.length, zv)?;
        let a = radians(lg.angle);
        let ext = lg.shape.extent();
        let rise = lg.length * a.cos() - ext * a.abs().sin();
        if rise < g.min_rise - 1e-9 {
            let need = (ext * a.abs().sin() + g.min_rise) / a.cos().max(1e-6);
            return refuse(format!(
                "the {} leg is {} long at {} deg - its end runs back through the trunk plane; make it at least {} long or the angle smaller",
                lg.key,
                shop_inches(lg.length),
                fmt_g(lg.angle.abs()),
                shop_inches(need)
            ));
        }
        let ring = end_ring(&lg.shape, &fb, std, 72)?;
        legs.push(LegBody {
            key: lg.key,
            angle: lg.angle,
            length: lg.length,
            d,
            shape: lg.shape,
            fb,
            us: Vec::new(),
            rul: Vec::new(),
            clipped: Vec::new(),
            tags: Vec::new(),
            strip: None,
            pairs: Vec::new(),
            planes: Vec::new(),
            ring,
        });
    }
    let mut ring_gaps = Vec::new();
    for k in 0..nleg - 1 {
        legs[k].pairs.push((k, -1.0));
        legs[k + 1].pairs.push((k, 1.0));
        let gp = ring_gap(&legs[k].ring, &legs[k + 1].ring);
        ring_gaps.push(gp);
        if gp < g.min_gap - 1e-9 {
            let need = solve_length(spec, std, &g, true)?;
            let (li, lj) = (&legs[k], &legs[k + 1]);
            return refuse(format!(
                "the {} and {} legs overlap: their ends are only {} apart at {} / {} long (the connectors need {}). {}spread the angles, or use smaller legs",
                li.key,
                lj.key,
                shop_inches(gp.max(0.0)),
                shop_inches(li.length),
                shop_inches(lj.length),
                shop_inches(g.min_gap),
                match need {
                    Some(x) if x != 0.0 => format!("Make the legs at least {} long, ", shop_inches(x)),
                    _ => String::new(),
                }
            ));
        }
    }
    // seams, sections, lofts
    let f_out = g.oval_seam_frac;
    for l in legs.iter_mut() {
        let (psi, frac) = if spec.oval_seam {
            (DOWN, match l.key { "L" => f_out, "C" => 0.5, _ => 1.0 - f_out })
        } else {
            (match l.key { "L" => HALF_TURN, "C" => DOWN, _ => 0.0 }, 0.5)
        };
        let sa = trunk.section(psi, frac, std)?;
        let sb = l.shape.section(psi, frac, std)?;
        let fa = Frame::new((0.0, 0.0, zv), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?;
        let (us, rul) = make_loft(&sa, &fa, &sb, &l.fb, g.flat_step)?;
        if quick {
            l.us = us.into_iter().step_by(4).collect();
            l.rul = rul.into_iter().step_by(4).collect();
        } else {
            l.us = us;
            l.rul = rul;
        }
    }
    // the crotches: a mirror pair meets ON the bisecting plane, unlike legs on the
    // intersection of their two bodies
    let mut mirror = Vec::new();
    let mut planes: Vec<Option<Plane>> = Vec::new();
    let mut tri_of: Vec<Option<TriSurface>> = (0..nleg).map(|_| None).collect();
    for k in 0..nleg - 1 {
        let mir = is_mirror(&legs[k], &legs[k + 1]);
        mirror.push(mir);
        if mir {
            let n = unit(sub(legs[k + 1].d, legs[k].d))?;
            planes.push(Some(Plane::new((0.0, 0.0, zv), n)?));
            legs[k].planes.push((k, -1.0));
            legs[k + 1].planes.push((k, 1.0));
        } else {
            planes.push(None);
            if gus > 0.0 {
                return refuse("the gusset (T2) construction needs a mirror pair of legs (equal size, equal angle, equal length); use cones for unlike legs");
            }
            for j in [k, k + 1] {
                if tri_of[j].is_none() {
                    tri_of[j] = Some(TriSurface::new(&legs[j].rul));
                }
            }
        }
    }
    for l in legs.iter_mut() {
        let mut pls = Vec::new();
        let mut signs = Vec::new();
        for &(k, sg) in &l.planes {
            let mut pl = planes[k].unwrap();
            if gus > 0.0 {
                pl = Plane::new(add(pl.o, mul(pl.n, sg * gus / 2.0)), pl.n)?;
            }
            pls.push(pl);
            signs.push(sg);
        }
        let mut tris: Vec<(usize, &TriSurface)> = Vec::new();
        for &(k, sg) in &l.pairs {
            if !mirror[k] {
                let other = if sg < 0.0 { k + 1 } else { k };
                tris.push((k, tri_of[other].as_ref().unwrap()));
            }
        }
        let lplanes = l.planes.clone();
        let cutter = |rul: &[(P3, P3)]| {
            let (cur, tg) = clip_all(rul, &pls, &signs);
            let tags: Tags = tg.iter().map(|t| t.map(|t| lplanes[t].0)).collect();
            if tris.is_empty() { (cur, tags) } else { clip_surfaces(rul, cur, tags, &tris) }
        };
        let (c, t) = cutter(&l.rul);
        l.clipped = c;
        l.tags = t;
        if !quick {
            refine_transitions(l, &cutter, g.refine_tol, g.crotch_step);
        }
        let gone = l.clipped.iter().filter(|c| c.is_none()).count();
        if gone > 0 {
            return refuse(format!(
                "the crotch cuts the {} leg away: {gone} of its {} elements lie wholly inside the neighbouring leg; make the legs smaller or the angles wider",
                l.key,
                l.clipped.len()
            ));
        }
        let left = l.clipped.iter().map(|c| c.map_or(f64::INFINITY, |c| dist(c.0, c.1))).fold(f64::INFINITY, |a, b| if b < a { b } else { a });
        if left < g.min_gap - 1e-9 {
            return Err(BErr {
                msg: format!(
                    "the crotch runs out to the end of the {} leg - only {} of its shortest element is left past it (the connector needs {}); make the legs longer, smaller or wider apart",
                    l.key,
                    shop_inches(left),
                    shop_inches(g.min_gap)
                ),
                reach: true,
            });
        }
        if quick {
            continue;
        }
        if develop_strips {
            let mut strips = develop_clipped_safe(&l.us, &l.clipped)?;
            if strips.len() != 1 {
                return refuse(format!("the {} leg develops in {} parts - the crotch leaves it in separate pieces; spread the legs", l.key, strips.len()));
            }
            l.strip = strips.pop();
        }
    }
    let mut body = Body { legs, mirror, planes, gap: Vec::new(), plane_dev: Vec::new(), ring_gap: ring_gaps, zv, trunk };
    if quick {
        return Ok(body);
    }
    // how well the two crotch edges agree
    for k in 0..nleg - 1 {
        let edge = |l: &LegBody| -> Vec<P3> { l.clipped.iter().zip(&l.tags).filter(|(c, t)| **t == Some(k) && c.unwrap().2 > 1e-9).map(|(c, _)| c.unwrap().0).collect() };
        let (mut ci, mut cj) = (edge(&body.legs[k]), edge(&body.legs[k + 1]));
        if body.mirror[k] {
            let pl = body.planes[k].unwrap();
            let sh = if gus > 0.0 { gus / 2.0 } else { 0.0 };
            let dev = ci.iter().chain(&cj).map(|p| (pl.f(*p).abs() - sh).abs()).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| if b > a { b } else { a })));
            body.plane_dev.push(Some(dev.unwrap_or(0.0)));
            if gus > 0.0 {
                ci = ci.iter().map(|p| add(*p, mul(pl.n, sh))).collect();
                cj = cj.iter().map(|p| sub(*p, mul(pl.n, sh))).collect();
            }
        } else {
            body.plane_dev.push(None);
        }
        let gp = hausdorff(&ci, &cj);
        body.gap.push(gp);
        if gp > g.crotch_gap_max {
            return refuse(format!(
                "the {} and {} legs do not meet cleanly: the two crotch edges miss each other by {} (the most the crotch seam can close is {}); make the legs closer in size and angle",
                body.legs[k].key,
                body.legs[k + 1].key,
                shop_inches(gp),
                shop_inches(g.crotch_gap_max)
            ));
        }
    }
    Ok(body)
}

type Cut<'a> = dyn Fn(&[(P3, P3)]) -> (Vec<Option<Kept>>, Tags) + 'a;

/// Where neighbouring elements are cut differently (the crotch starts or ends on the
/// rim, or hands over to another neighbour), insert elements between them until the
/// change is found to `tol`, and wherever the crotch edge would run straight for more
/// than `step`.
fn refine_transitions(l: &mut LegBody, cutter: &Cut, tol: f64, step: f64) {
    for _ in 0..60 {
        let mut add_at = Vec::new();
        for i in 0..l.clipped.len() - 1 {
            let (Some(c0), Some(c1)) = (l.clipped[i], l.clipped[i + 1]) else { continue };
            let sep = dist(l.rul[i].0, l.rul[i + 1].0) + dist(l.rul[i].1, l.rul[i + 1].1);
            if l.tags[i] == l.tags[i + 1] && (c0.2 > 1e-9) == (c1.2 > 1e-9) {
                if c0.2 > 1e-9 && dist(c0.0, c1.0) > step && sep > 4.0 * tol {
                    add_at.push(i);
                }
                continue;
            }
            if sep > tol {
                add_at.push(i);
            }
        }
        if add_at.is_empty() {
            return;
        }
        for &i in add_at.iter().rev() {
            let ((a0, b0), (a1, b1)) = (l.rul[i], l.rul[i + 1]);
            let new = (lerp(a0, a1, 0.5), lerp(b0, b1, 0.5));
            let (cl, tg) = cutter(&[new]);
            l.rul.insert(i + 1, new);
            l.us.insert(i + 1, 0.5 * (l.us[i] + l.us[i + 1]));
            l.clipped.insert(i + 1, cl[0]);
            l.tags.insert(i + 1, tg[0]);
        }
    }
}

/// The shortest leg length (1/16" up) at which the legs' ends stand `min_gap` apart:
/// the automatic legs set to one common length (typed legs stay), or with `scale_all`
/// every leg scaled together. `None` when no length up to the automatic limit clears.
fn solve_length(spec: &Spec, std: &Standards, g: &G, scale_all: bool) -> Result<Option<f64>, String> {
    let (legs, zv) = (&spec.legs, spec.zv);
    let ok = |x: f64| -> Result<bool, String> {
        let mut rings = Vec::new();
        for l in legs {
            let length = if scale_all {
                l.length * x
            } else if l.auto {
                x
            } else {
                l.length
            };
            let (_, fb) = leg_geometry(l.angle, length, zv)?;
            rings.push(end_ring(&l.shape, &fb, std, 48)?);
        }
        Ok(rings.windows(2).all(|w| ring_gap(&w[0], &w[1]) >= g.min_gap - 1e-9))
    };
    let longest = legs.iter().map(|l| l.length).fold(f64::NEG_INFINITY, f64::max);
    let (top, mut lo) = if scale_all { (1.0f64.max(g.auto_length_max / longest), 0.0) } else { (g.auto_length_max, 0.0) };
    if !ok(top)? {
        return Ok(None);
    }
    let mut hi = top;
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if ok(mid)? {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let val = hi * if scale_all { longest } else { 1.0 };
    Ok(Some((val * 16.0 - 1e-9).ceil() / 16.0))
}

/// Automatic legs: the shortest common length at which the leg ends stand clear of each
/// other, plus the branch straight, grown a quarter inch at a time until the crotch stops
/// short of every leg's end. Typed legs stay as typed.
fn resolve_auto_lengths(spec: &mut Spec, std: &Standards, g: &G) -> BRes<()> {
    let straight = rb_std(std).branch_straight;
    let Some(x) = solve_length(spec, std, g, false)? else {
        return refuse(format!(
            "the legs cannot clear each other within {} - they leave the trunk too nearly together for their size; spread the leg angles, make the legs smaller, or type the leg lengths (the automatic length stops at gap2.breeches.auto_length_max)",
            shop_inches(g.auto_length_max)
        ));
    };
    let base = spec.legs.iter().filter(|l| l.auto).map(|l| l.length).fold(f64::NEG_INFINITY, f64::max);
    let mut x = base.max(((x + straight) * 16.0 - 1e-9).ceil() / 16.0);
    loop {
        let mut trial = spec.clone();
        for l in trial.legs.iter_mut() {
            if l.auto {
                l.length = x;
            }
            l.auto = false;
        }
        match build_body(&mut trial, std, true, true) {
            Ok(_) => break,
            Err(e) if e.reach => {
                x += 0.25;
                if x > g.auto_length_max {
                    return refuse(format!(
                        "the crotch runs out to the end of a leg even at {} - the legs leave the trunk too nearly together for their size; spread the leg angles or make the legs smaller",
                        shop_inches(g.auto_length_max)
                    ));
                }
            }
            Err(e) => return Err(e),
        }
    }
    for l in spec.legs.iter_mut() {
        if l.auto {
            l.length = x;
            l.auto = false;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------
// pieces
// ---------------------------------------------------------------------------------

fn word(item: &Item, key: &str, default: &str) -> String {
    if truthy(item.get(key)) { py_str(&item[key]) } else { default.to_string() }
}

fn f_of(o: &Obj, k: &str) -> f64 {
    o.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn trunk_blank(trunk: &Shape, zv: f64, std: &Standards, sa: f64, sb: f64, ea: f64, join: f64) -> Result<Blank, String> {
    let s = match *trunk {
        Shape::Round(d) => Section::round(d, DOWN, std)?,
        Shape::Oval(w, d) => Section::flat_oval(w, d, None, std)?,
    };
    let p = s.perimeter;
    let outline = cw_path(&[(-sa, -ea), (p + sb, -ea), (p + sb, zv + join), (-sa, zv + join)])?;
    let mut b = Blank::new("TRUNK", outline);
    b.set("piece", "TRUNK");
    b.set("role", "trunk");
    b.set_f64("girth", p);
    b.set_f64("length", zv);
    b.set("girth_axis", "x");
    Ok(b)
}

/// The flat web of the T2 breeches: a ruled band between the left leg's crotch edge and
/// the right leg's, paired by arc-length fraction.
fn gusset_blank(body: &Body, sa: f64, sb: f64, trunk_edge: f64, tol: f64) -> BRes<(Blank, f64)> {
    let edge = |l: &LegBody| -> Vec<P3> { l.clipped.iter().zip(&l.tags).filter(|(c, t)| t.is_some() && c.unwrap().2 > 1e-9).map(|(c, _)| c.unwrap().0).collect() };
    let (mut cl, mut cr) = (edge(&body.legs[0]), edge(&body.legs[1]));
    if cl.len() < 2 || cr.len() < 2 {
        return refuse("the gusset has no crotch edge to span - the legs are too close to the trunk plane; make them longer or spread the angles");
    }
    if cl[0].1 > cl[cl.len() - 1].1 {
        cl.reverse();
    }
    if cr[0].1 > cr[cr.len() - 1].1 {
        cr.reverse();
    }
    let resample = |c: &[P3], kk: usize| -> Vec<P3> {
        let mut cum = vec![0.0];
        for w in c.windows(2) {
            cum.push(cum[cum.len() - 1] + dist(w[0], w[1]));
        }
        let tot = cum[cum.len() - 1];
        let mut out = Vec::new();
        let mut j = 0;
        for k in 0..=kk {
            let s = tot * k as f64 / kk as f64;
            while j < c.len() - 2 && cum[j + 1] < s {
                j += 1;
            }
            let seg = cum[j + 1] - cum[j];
            let f = if seg <= 0.0 { 0.0 } else { (s - cum[j]) / seg };
            out.push((c[j].0 + (c[j + 1].0 - c[j].0) * f, c[j].1 + (c[j + 1].1 - c[j].1) * f, c[j].2 + (c[j + 1].2 - c[j].2) * f));
        }
        out
    };
    let kk = cl.len().max(cr.len());
    let (a, bv) = (resample(&cl, kk), resample(&cr, kk));
    let rul: Rul = a.into_iter().zip(bv).collect();
    let us: Vec<f64> = (0..=kk).map(|k| k as f64 / kk as f64).collect();
    let st = develop_safe(&us, &rul, None, None)?;
    let cls = vec![1; rul.len()];
    let (mut blank, _) = blank_from_strip(&st, "GUSSET", &cls, &[(1, sb)], sa, trunk_edge, trunk_edge, tol, 0.0)?;
    blank.set("piece", "GUSSET");
    blank.set("role", "gusset");
    Ok((blank, st.max_error))
}

/// How much longer (1/4" steps, every leg together) typed legs must be for the crotch
/// to stop short of their ends; `None` when none helps.
fn longer_by(spec: &Spec, std: &Standards, g: &G) -> Result<Option<f64>, String> {
    let mut more = 0.25;
    while more <= g.auto_length_max {
        let mut trial = spec.clone();
        for l in trial.legs.iter_mut() {
            l.length += more;
            l.auto = false;
        }
        match build_body(&mut trial, std, true, true) {
            Ok(_) => return Ok(Some(more)),
            Err(e) if e.reach => more += 0.25,
            Err(_) => return Ok(None),
        }
    }
    Ok(None)
}

/// A spec as a pattern: the trunk straight, the legs, the gusset, the notes.
pub fn assemble(item: &Item, std: &Standards, mut spec: Spec, pattern: &str, label: &str, construction_note: &str) -> BRes<PatternResult> {
    let g = gk(std);
    let tol = g.dev_tol;
    let body = match build_body(&mut spec, std, true, false) {
        Ok(b) => b,
        Err(e) if e.reach => {
            let hint = match longer_by(&spec, std, &g)? {
                Some(m) if m != 0.0 => format!(" Make the legs about {} longer.", shop_inches(m)),
                _ => String::new(),
            };
            return Err(BErr { msg: e.msg + &hint, reach: true });
        }
        Err(e) => return Err(e),
    };
    let seam_key = word(item, "seam", "grooved");
    let seam = std.seam(&seam_key)?;
    let (sa, sb) = (f_of(seam, "allow_a"), f_of(seam, "allow_b"));
    let ea_key = word(item, "end_a", "raw");
    let ea = f_of(std.end(&ea_key)?, "allow");
    let eb_key = word(item, "end_b", "raw");
    let eb = f_of(std.end(&eb_key)?, "allow");
    let fit = item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let jkey = if truthy(fit.get("join_end")) { py_str(&fit["join_end"]) } else { "raw".into() };
    let join = match std.end(&jkey) {
        Ok(e) => f_of(e, "allow"),
        Err(_) => {
            return refuse(format!("join_end {} is not an end class in the shop standards - use raw or one of the listed ends", py_repr(&Value::String(jkey))));
        }
    };
    let zv = body.zv;
    let trunk_edge = if zv > 0.0 { join } else { ea };
    let gus = spec.gusset;
    let mut blanks = Vec::new();
    let mut notes = Vec::new();
    let mut warns = Vec::new();
    if zv > 0.0 {
        blanks.push(trunk_blank(&body.trunk, zv, std, sa, sb, ea, join)?);
    }
    let nleg = body.legs.len();
    let mut max_err: f64 = 0.0;
    for l in &body.legs {
        let strip = l.strip.as_ref().unwrap();
        let cls: Vec<usize> = l.clipped.iter().zip(&l.tags).map(|(c, t)| match t {
            Some(t) if c.unwrap().2 > 1e-9 => t + 1,
            _ => 0,
        }).collect();
        let mut dist_a = vec![(0, trunk_edge)];
        for &(k, sg) in &l.pairs {
            dist_a.push((k + 1, if sg < 0.0 { sa } else { sb }));
        }
        let name = format!("LEG-{}", l.key);
        let (mut blank, _) = blank_from_strip(strip, &name, &cls, &dist_a, eb, sa, sb, tol, 0.0)?;
        blank.set("piece", name.as_str());
        blank.set("role", "leg");
        blank.set("side", l.key);
        blank.set_f64("angle_deg", l.angle.abs());
        blank.set_f64("leg_length", l.length);
        blank.set_f64("end_dia", match l.shape { Shape::Round(d) => d, Shape::Oval(w, d) => w.max(d) });
        blanks.push(blank);
        max_err = max_err.max(strip.max_error);
        let rl: Vec<f64> = strip.src.iter().map(|r| dist(r.0, r.1)).collect();
        let rmin = rl.iter().copied().fold(f64::INFINITY, |a, b| if b < a { b } else { a });
        let rmax = rl.iter().copied().fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
        let end = match l.shape {
            Shape::Round(d) => format!("{}\" round", fmt_g(d)),
            Shape::Oval(w, d) => format!("{}\"x{}\" flat oval", fmt_g(w), fmt_g(d)),
        };
        let side = if l.angle < 0.0 {
            "left"
        } else if l.angle > 0.0 {
            "right"
        } else {
            "ahead"
        };
        notes.push(format!(
            "{name}: {} end {end} at {} deg {side}, {}\" along its axis from the Y vertex; elements {rmin:.3}\" - {rmax:.3}\".",
            l.shape.word(),
            fmt_g(l.angle.abs()),
            fmt_g(l.length)
        ));
    }
    if gus > 0.0 {
        let (gb, gerr) = gusset_blank(&body, sa, sb, trunk_edge, tol)?;
        blanks.push(gb);
        max_err = max_err.max(gerr);
    }
    for k in 0..nleg - 1 {
        let (a, b) = (body.legs[k].key, body.legs[k + 1].key);
        if body.mirror[k] {
            let pl = body.planes[k].unwrap();
            notes.push(format!(
                "Crotch {a}/{b}: the bisecting plane (normal ({:.4}, 0, {:.4}) through the Y vertex); the crotch edges lie {}\" off it and {:.4}\" apart.",
                pl.n.0,
                pl.n.2,
                py_e(body.plane_dev[k].unwrap_or(0.0), 1),
                body.gap[k]
            ));
        } else {
            notes.push(format!(
                "Crotch {a}/{b}: unlike legs - each leg is cut where it leaves the other's body (the intersection curve of the two surfaces, not a plane); the two crotch edges agree to {:.4}\"; leg ends {:.2}\" apart.",
                body.gap[k], body.ring_gap[k]
            ));
        }
    }
    if nleg == 2 {
        let (l0, l1) = (&body.legs[0], &body.legs[1]);
        if (l0.angle + l1.angle).abs() < 1e-9 && l0.shape == l1.shape && (l0.length - l1.length).abs() < 1e-9 {
            for b in blanks.iter_mut() {
                if b.name == "LEG-L" || b.name == "LEG-R" {
                    let other = if b.name == "LEG-L" { "LEG-R" } else { "LEG-L" };
                    b.set("mirror_of", other);
                }
            }
            notes.push("Equal legs: LEG-L and LEG-R are mirror-image cuts (one right-hand, one left-hand).".into());
        }
    }
    if let Some(nd) = nondevelopable_note(max_err, label, 0.005) {
        warns.push(format!("VERIFY: {nd}"));
    }
    notes.insert(0, format!("{label}: {construction_note}"));
    let seam_label = seam.get("label").and_then(Value::as_str).map_or(seam_key.clone(), str::to_string);
    notes.push(format!(
        "Seams {seam_label} ({}/{}) - the crotch seam joins the legs; trunk end {ea_key}, leg ends {eb_key}.",
        fmt_g(sa),
        fmt_g(sb)
    ));
    warns.insert(
        0,
        format!(
            "FIRST ARTICLE: no reference cut part exists for {}. The legs are exact ruled bodies laid flat by triangulation (true lengths along every element), the crotch is the bisecting plane, and the crotch seam, connector allowances and the seam positions are verify-flagged.",
            label.to_lowercase()
        ),
    );
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = label.to_string();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// item parsers
// ---------------------------------------------------------------------------------

fn need(v: Option<f64>, field: &str, what: &str) -> BRes<f64> {
    match v {
        Some(x) if x > 0.0 => Ok(x),
        _ => refuse(format!("{what} is needed - type {field} (inches, above 0)")),
    }
}

fn fit_of(item: &Item) -> Map<String, Value> {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Length along the leg axis: fit `length_<side>` or the item length (0 or blank =
/// automatic: the shortest that clears the trunk plus a straight).
fn leg_length(item: &Item, fit: &Obj, side: &str, shape: &Shape, angle: f64, g: &G, std: &Standards) -> BRes<(f64, bool)> {
    let key = format!("length_{side}");
    let v = match num(fit.get(&key), &key, None)? {
        Some(v) => v,
        None => num(item.get("length"), "length", Some(0.0))?.unwrap_or(0.0),
    };
    if v < 0.0 {
        return refuse("the leg length cannot be negative - type it in inches along the leg axis (0 = automatic)");
    }
    if v <= 0.0 {
        let a = radians(angle);
        let r = shape.extent();
        let straight = rb_std(std).branch_straight;
        let v = (r * a.abs().sin() + g.min_rise) / a.cos().max(0.2) + straight;
        return Ok(((v * 16.0 - 1e-9).ceil() / 16.0, true));
    }
    Ok((v, false))
}

fn mk_leg(key: &'static str, angle: f64, shape: Shape, item: &Item, fit: &Obj, side: &str, g: &G, std: &Standards) -> BRes<LegSpec> {
    let (length, auto) = leg_length(item, fit, side, &shape, angle, g, std)?;
    Ok(LegSpec { key, angle, shape, length, auto })
}

fn angle(fit: &Obj, key: &str, what: &str, default: Option<f64>, g: &G) -> BRes<f64> {
    let Some(a) = num(fit.get(key), key, default)? else {
        return refuse(format!("{what} is needed - type fit_params.{key} (degrees off the trunk axis)"));
    };
    if !(0.0 <= a && a <= g.max_angle + 1e-9) {
        return refuse(format!(
            "{what} {} deg is out of range - a leg leaves the trunk axis between 0 and {} deg; type an angle in that range",
            fmt_g(a),
            fmt_g(g.max_angle)
        ));
    }
    Ok(a)
}

#[derive(Clone, Copy, PartialEq)]
enum Cons {
    Cones,
    Gusset,
    Straight,
}

fn construction(fit: &Obj, g: &G) -> BRes<(Cons, f64, f64)> {
    let c = if truthy(fit.get("construction")) { py_str(&fit["construction"]) } else { "cones".into() };
    let c = c.trim().to_lowercase();
    let cons = match c.as_str() {
        "t1" | "cones" => Cons::Cones,
        "t2" | "gusset" | "half" => Cons::Gusset,
        "t3" | "straight" => Cons::Straight,
        _ => return refuse(format!("construction {}: use cones (T1), gusset (T2) or straight (T3)", py_repr(&Value::String(c)))),
    };
    let zv = num(fit.get("trunk"), "trunk", None)?.unwrap_or(if cons == Cons::Straight { g.trunk_straight } else { 0.0 });
    if zv < 0.0 {
        return refuse("trunk straight cannot be negative - type fit_params.trunk in inches, 0 or more");
    }
    let mut gus = 0.0;
    if cons == Cons::Gusset {
        gus = num(fit.get("gusset"), "gusset", Some(g.gusset))?.unwrap_or(g.gusset);
        if gus <= 0.0 {
            return refuse("gusset width must be above 0 - type fit_params.gusset in inches, or use the cones construction for no web");
        }
    }
    Ok((cons, zv, gus))
}

fn construction_words(c: Cons, gus: f64, zv: f64) -> String {
    match c {
        Cons::Cones => "T1 - two oblique cones / lofts from the full trunk circle, clipped at the crotch plane".into(),
        Cons::Gusset => format!("T2 - legs from the trunk's two halves, clipped {}\" short of the crotch plane each side, a flat GUSSET web between them", fmt_g(gus)),
        Cons::Straight => format!("T3 - T1 with a {}\" trunk straight below the Y vertex", fmt_g(zv)),
    }
}

/// What a parser hands `assemble`: the spec, pattern, label and construction note.
type Parsed = (Spec, &'static str, &'static str, String);

fn parse_round_y_branch(item: &Item, std: &Standards) -> BRes<Parsed> {
    let g = gk(std);
    let fit = fit_of(item);
    let d0v = if truthy(fit.get("dia")) { fit.get("dia") } else { item.get("diameter") };
    let d0 = need(num(d0v, "trunk diameter", None)?, "fit_params.dia", "the trunk diameter")?;
    let dl = need(num(fit.get("dia_left"), "dia_left", None)?, "fit_params.dia_left", "the left leg's diameter")?;
    let dr = num(fit.get("dia_right"), "dia_right", Some(dl))?;
    need(dr, "fit_params.dia_right", "the right leg's diameter")?;
    let dr = dr.unwrap();
    let al = angle(&fit, "angle_left", "the left leg's angle", None, &g)?;
    let ar = angle(&fit, "angle_right", "the right leg's angle", Some(al), &g)?;
    let (cons, zv, gus) = construction(&fit, &g)?;
    let legs = vec![
        mk_leg("L", -al, Shape::Round(dl), item, &fit, "left", &g, std)?,
        mk_leg("R", ar, Shape::Round(dr), item, &fit, "right", &g, std)?,
    ];
    let spec = Spec { trunk: Shape::Round(d0), zv, legs, gusset: gus, oval_seam: false };
    let note = format!(
        "{}; trunk {}\" to legs {}\" / {}\" at {} / {} deg.",
        construction_words(cons, gus, zv),
        fmt_g(d0),
        fmt_g(dl),
        fmt_g(dr),
        fmt_g(al),
        fmt_g(ar)
    );
    Ok((spec, "round_y_branch", "Round Y branch (breeches)", note))
}

fn parse_round_three_way(item: &Item, std: &Standards) -> BRes<Parsed> {
    let g = gk(std);
    let fit = fit_of(item);
    let d0 = need(num(fit.get("dia"), "trunk diameter", None)?, "fit_params.dia", "the trunk diameter")?;
    let dl = need(num(fit.get("dia_left"), "dia_left", None)?, "fit_params.dia_left", "the left leg's diameter")?;
    let dc = need(num(fit.get("dia_center"), "dia_center", Some(dl))?, "fit_params.dia_center", "the centre leg's diameter")?;
    let dr = need(num(fit.get("dia_right"), "dia_right", Some(dl))?, "fit_params.dia_right", "the right leg's diameter")?;
    let al = angle(&fit, "angle_left", "the left leg's angle", None, &g)?;
    let ar = angle(&fit, "angle_right", "the right leg's angle", Some(al), &g)?;
    let ac = num(fit.get("angle_center"), "angle_center", Some(0.0))?.unwrap_or(0.0);
    if !(-al < ac && ac < ar) {
        return refuse(format!(
            "the centre leg at {} deg must lie between the side legs (-{} and +{} deg); type angle_center between them",
            fmt_g(ac),
            fmt_g(al),
            fmt_g(ar)
        ));
    }
    let zv = num(fit.get("trunk"), "trunk", Some(0.0))?.unwrap_or(0.0);
    if zv < 0.0 {
        return refuse("trunk straight cannot be negative - type fit_params.trunk in inches, 0 or more");
    }
    let legs = vec![
        mk_leg("L", -al, Shape::Round(dl), item, &fit, "left", &g, std)?,
        mk_leg("C", ac, Shape::Round(dc), item, &fit, "center", &g, std)?,
        mk_leg("R", ar, Shape::Round(dr), item, &fit, "right", &g, std)?,
    ];
    let spec = Spec { trunk: Shape::Round(d0), zv, legs, gusset: 0.0, oval_seam: false };
    let note = format!(
        "trunk {}\" into three legs {}\" / {}\" / {}\" at -{} / {} / +{} deg; each leg clipped by the planes it shares with its neighbours (the centre leg by both)",
        fmt_g(d0),
        fmt_g(dl),
        fmt_g(dc),
        fmt_g(dr),
        fmt_g(al),
        plus_g(ac),
        fmt_g(ar)
    );
    Ok((spec, "round_three_way", "Round three-way", note))
}

fn oval_trunk(item: &Item) -> BRes<Shape> {
    let get = |k: &str| match item.get(k) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        _ => None,
    };
    let (Some(w), Some(d)) = (get("width"), get("depth")) else {
        return refuse("an oval trunk needs its width and depth - type the item width (the long side) and depth in inches, above 0");
    };
    if w <= 0.0 || d <= 0.0 {
        return refuse("the oval trunk's width and depth must be above 0 - type both in inches");
    }
    if w <= d + 1e-9 {
        return refuse(format!(
            "the oval trunk {} x {} is not wider than it is deep - the legs sit side by side across the WIDTH, so make width the major (long) dimension",
            shop_inches(w),
            shop_inches(d)
        ));
    }
    Ok(Shape::Oval(w, d))
}

fn oval_leg_shape(fit: &Obj, key: &str, trunk: (f64, f64), round_only: bool, what: &str) -> BRes<Shape> {
    let dia = num(fit.get(&format!("dia_{key}")), &format!("dia_{key}"), None)?;
    if round_only || dia.is_some_and(|d| d != 0.0) {
        return match dia {
            Some(d) if d > 0.0 => Ok(Shape::Round(d)),
            _ => refuse(format!("{what} is needed - type fit_params.dia_{key}")),
        };
    }
    let w = num(fit.get(&format!("width_{key}")), &format!("width_{key}"), Some(trunk.0 / 2.0))?.unwrap_or(trunk.0 / 2.0);
    let d = num(fit.get(&format!("depth_{key}")), &format!("depth_{key}"), Some(trunk.1))?.unwrap_or(trunk.1);
    if w <= 0.0 || d <= 0.0 {
        return refuse(format!("{what}: width and depth must be above 0"));
    }
    if (w - d).abs() < 1e-9 {
        return Ok(Shape::Round(w));
    }
    if w < d {
        return refuse(format!(
            "{what} {} x {} is deeper than wide - a leg's width lies in the plane of the Y; make width the major dimension",
            shop_inches(w),
            shop_inches(d)
        ));
    }
    Ok(Shape::Oval(w, d))
}

fn blank_field(fit: &Obj, k: &str) -> bool {
    matches!(fit.get(k), None | Some(Value::Null)) || fit.get(k).and_then(Value::as_str) == Some("")
}

fn parse_oval_breeches(item: &Item, std: &Standards, round_only: bool, pattern: &'static str, label: &'static str) -> BRes<Parsed> {
    let g = gk(std);
    let fit = fit_of(item);
    let trunk = oval_trunk(item)?;
    let Shape::Oval(tw, td) = trunk else { unreachable!() };
    let sl = oval_leg_shape(&fit, "left", (tw, td), round_only, "the left leg")?;
    let sr = if blank_field(&fit, "dia_right") && blank_field(&fit, "width_right") && blank_field(&fit, "depth_right") {
        sl
    } else {
        oval_leg_shape(&fit, "right", (tw, td), round_only, "the right leg")?
    };
    let al = angle(&fit, "angle_left", "the left leg's angle", None, &g)?;
    let ar = angle(&fit, "angle_right", "the right leg's angle", Some(al), &g)?;
    let (cons, zv, gus) = construction(&fit, &g)?;
    if cons == Cons::Gusset {
        return refuse("the gusset (T2) construction is built for round breeches only; use cones or straight for an oval");
    }
    let legs = vec![mk_leg("L", -al, sl, item, &fit, "left", &g, std)?, mk_leg("R", ar, sr, item, &fit, "right", &g, std)?];
    let spec = Spec { trunk, zv, legs, gusset: 0.0, oval_seam: true };
    let desc = |s: &Shape| match *s {
        Shape::Round(d) => format!("{}\" round", fmt_g(d)),
        Shape::Oval(w, d) => format!("{}\"x{}\" oval", fmt_g(w), fmt_g(d)),
    };
    let note = format!(
        "{}\"x{}\" oval trunk to {} / {} legs at {} / {} deg; {}",
        fmt_g(tw),
        fmt_g(td),
        desc(&sl),
        desc(&sr),
        fmt_g(al),
        fmt_g(ar),
        construction_words(cons, gus, zv)
    );
    Ok((spec, pattern, label, note))
}

fn run(item: &Item, std: &Standards, p: BRes<Parsed>) -> Result<PatternResult, String> {
    let (spec, pattern, label, note) = p.map_err(|e| e.msg)?;
    assemble(item, std, spec, pattern, label, &note).map_err(|e| e.msg)
}

/// Round breeches / Y: a round trunk into two round legs.
pub fn build_round_y_branch(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    run(item, std, parse_round_y_branch(item, std))
}

/// Round three-way: a trunk into a centre and two side legs.
pub fn build_round_three_way(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    run(item, std, parse_round_three_way(item, std))
}

/// A flat-oval trunk (item width x depth, width the major axis) into two flat-oval or
/// round legs.
pub fn build_oval_y_branch(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    run(item, std, parse_oval_breeches(item, std, false, "oval_y_branch", "Oval Y branch (breeches)"))
}

/// A flat-oval trunk into two ROUND legs.
pub fn build_oval_to_round_breeches(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    run(item, std, parse_oval_breeches(item, std, true, "oval_to_round_breeches", "Oval to round breeches"))
}

// ---------------------------------------------------------------------------------
// the 3D picture
// ---------------------------------------------------------------------------------

/// A breeches drawn from its body (the trunk straight, each leg's clipped rulings and
/// the gusset web between two legs).
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Result<crate::mesh3d::Mesh3D, String>> {
    let parsed = match typ {
        "round_y_branch" => parse_round_y_branch(item, std),
        "round_three_way" => parse_round_three_way(item, std),
        "oval_y_branch" => parse_oval_breeches(item, std, false, "oval_y_branch", "oval_y_branch"),
        "oval_to_round_breeches" => parse_oval_breeches(item, std, true, "oval_to_round_breeches", "oval_to_round_breeches"),
        _ => return None,
    };
    let named = |e: BErr| format!("{}: {}", if e.reach { "CrotchReachError" } else { "BreechesError" }, e.msg);
    Some((|| {
        use crate::mesh3d::{B, KIND_TRUE, f, ring_quads, section_ring};
        let (mut spec, ..) = parsed.map_err(named)?;
        let body = build_body(&mut spec, std, false, false).map_err(named)?;
        let mut bld = B::default();
        if body.zv > 0.0 {
            let s = match body.trunk {
                Shape::Round(d) => Section::round(d, DOWN, std),
                Shape::Oval(w, d) => Section::flat_oval(w, d, None, std),
            }
            .map_err(|e| format!("SectionError: {e}"))?;
            ring_quads(&mut bld, &section_ring(&s, 0.0, 48, 0.0, 0.0), &section_ring(&s, body.zv, 48, 0.0, 0.0), "TRUNK");
        }
        for l in &body.legs {
            let name = format!("LEG-{}", l.key);
            let pts: Vec<Kept> = l.clipped.iter().flatten().copied().collect();
            for w in pts.windows(2) {
                bld.add_quad(w[0].0, w[1].0, w[1].1, w[0].1, &name);
            }
        }
        if spec.gusset > 0.0 && body.legs.len() == 2 {
            let edge = |l: &LegBody| -> Vec<P3> {
                let mut v: Vec<P3> = l.clipped.iter().zip(&l.tags).filter(|(c, t)| t.is_some() && c.is_some_and(|c| c.2 > 1e-9)).map(|(c, _)| c.unwrap().0).collect();
                if v.first().is_some_and(|a| v.last().is_some_and(|b| a.1 > b.1)) {
                    v.reverse();
                }
                v
            };
            let (cl, cr) = (edge(&body.legs[0]), edge(&body.legs[1]));
            let k = cl.len().min(cr.len());
            for i in 0..k.saturating_sub(1) {
                let (i0, i1) = (i * (cl.len() - 1) / (k - 1), (i + 1) * (cl.len() - 1) / (k - 1));
                let (j0, j1) = (i * (cr.len() - 1) / (k - 1), (i + 1) * (cr.len() - 1) / (k - 1));
                bld.add_quad(cl[i1], cl[i0], cr[j0], cr[j1], "GUSSET");
            }
        }
        let gap = if body.gap.is_empty() { 0.0 } else { body.gap.iter().copied().fold(f64::NEG_INFINITY, f64::max) };
        Ok(bld.mesh(typ, KIND_TRUE, vec![("legs", serde_json::json!(body.legs.len())), ("trunk_straight", f(body.zv)), ("crotch_gap", f(gap))]))
    })())
}
