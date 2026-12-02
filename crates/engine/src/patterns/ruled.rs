//! The exact development of a transition between two parallel duct sections - round,
//! flat oval or rectangle at either end, concentric or offset - and the polyline helpers
//! the round and flat-oval patterns share.
//!
//! The surface: between two convex sections in parallel planes the sheet follows the
//! convex-hull ruling - a point of end A is joined to the point of end B whose outward
//! normal points the same way. Where both ends are round the rulings meet at one apex (an
//! oblique cone); where one end has a sharp corner they fan from it; where an end has a
//! straight side the patch is a flat triangle or trapezoid. Every patch is developable.
//!
//! The development: consecutive rulings are always coplanar, so each strip between them
//! is a planar quad, unfolded one quad at a time from true 3D distances - exact at every
//! sample; only the chord between samples is held under the tolerance. True lengths, no
//! stretch-out.

use crate::geometry::{Line, Path, Pt, py_hypot, py_sq};
use crate::patterns::sections::{P2, Section, TWO_PI};

pub type P3 = (f64, f64, f64);
/// One ruling: its point on end A (z = 0) and on end B (z = length).
pub type Ruling = (P3, P3);

/// The support of a section at one normal: a straight side's two ends, or one point.
enum Support {
    Side(P2, P2),
    Point(P2),
}

fn support_at(s: &Section, psi: f64) -> Result<Support, String> {
    for p in &s.pieces {
        if p.line && (p.psi0 - psi).abs() < 1e-10 {
            return Ok(Support::Side(p.a, p.b));
        }
    }
    for p in &s.pieces {
        if !p.line && p.psi0 - 1e-10 <= psi && psi <= p.psi1 + 1e-10 {
            return Ok(Support::Point((p.a.0 + p.r * psi.cos(), p.a.1 + p.r * psi.sin())));
        }
    }
    Err(format!("no support at psi {psi:.9} on the section"))
}

fn max_r(s: &Section, a: f64, b: f64) -> f64 {
    s.pieces.iter().filter(|p| !p.line && p.psi1 > a + 1e-12 && p.psi0 < b - 1e-12).map(|p| p.r).fold(0.0, f64::max)
}

fn same(p: P3, q: P3) -> bool {
    (p.0 - q.0).abs() < 1e-10 && (p.1 - q.1).abs() < 1e-10 && (p.2 - q.2).abs() < 1e-10
}

fn d3(p: P3, q: P3) -> f64 {
    (py_sq(p.0 - q.0) + py_sq(p.1 - q.1) + py_sq(p.2 - q.2)).sqrt()
}

fn round12(x: f64) -> f64 {
    crate::nest::py_round(x, 12)
}

/// The rulings of the transition from section A (plane z = 0) to section B (plane z =
/// length, its centre at (ox, oy)), walked counter-clockwise from the common seam, and
/// each ruling's normal angle.
pub fn rulings(a_sec: &Section, b_sec: &Section, length: f64, ox: f64, oy: f64, tol: f64, extra_breaks: &[f64]) -> Result<(Vec<Ruling>, Vec<f64>), String> {
    rulings_step(a_sec, b_sec, length, ox, oy, tol, extra_breaks, 0.05)
}

/// `rulings` with the longest turn between two rulings `max_step_deg`.
pub fn rulings_step(a_sec: &Section, b_sec: &Section, length: f64, ox: f64, oy: f64, tol: f64, extra_breaks: &[f64], max_step_deg: f64) -> Result<(Vec<Ruling>, Vec<f64>), String> {
    if length.is_nan() || length <= 0.0 {
        return Err("transition length must be positive".into());
    }
    let s0 = a_sec.seam_psi();
    if ((b_sec.seam_psi() - s0 + std::f64::consts::PI).rem_euclid(TWO_PI) - std::f64::consts::PI).abs() > 1e-9 {
        return Err("both ends must be built with the same seam normal".into());
    }
    let shift_b = s0 - b_sec.seam_psi();
    let mut bps: Vec<f64> = Vec::new();
    for (s, sh) in [(a_sec, 0.0), (b_sec, shift_b)] {
        for p in &s.pieces {
            bps.push(round12(p.psi0 + sh));
            bps.push(round12(p.psi1 + sh));
        }
    }
    for eb in extra_breaks {
        bps.push(round12(s0 + (eb - s0).rem_euclid(TWO_PI)));
    }
    bps.sort_by(f64::total_cmp);
    bps.dedup();
    bps.retain(|b| s0 - 1e-12 <= *b && *b <= s0 + TWO_PI + 1e-12);
    if bps.first().is_none_or(|b| *b > s0 + 1e-12) {
        bps.insert(0, s0);
    }
    if bps.last().is_some_and(|b| *b < s0 + TWO_PI - 1e-12) {
        bps.push(s0 + TWO_PI);
    }
    let mut rul: Vec<Ruling> = Vec::new();
    let mut psis: Vec<f64> = Vec::new();
    let emit = |psi: f64, rul: &mut Vec<Ruling>, psis: &mut Vec<f64>| -> Result<(), String> {
        let la = match support_at(a_sec, psi)? {
            Support::Side(p, q) => vec![p, q],
            Support::Point(p) => vec![p],
        };
        let lb = match support_at(b_sec, psi - shift_b)? {
            Support::Side(p, q) => vec![p, q],
            Support::Point(p) => vec![p],
        };
        let a3: Vec<P3> = la.iter().map(|q| (q.0, q.1, 0.0)).collect();
        let b3: Vec<P3> = lb.iter().map(|q| (q.0 + ox, q.1 + oy, length)).collect();
        let pairs: Vec<Ruling> = match (a3.len(), b3.len()) {
            (1, 1) => vec![(a3[0], b3[0])],
            (2, 2) => vec![(a3[0], b3[0]), (a3[1], b3[1])],
            (2, _) => vec![(a3[0], b3[0]), (a3[1], b3[0])],
            _ => vec![(a3[0], b3[0]), (a3[0], b3[1])],
        };
        for pr in pairs {
            if rul.last().is_some_and(|l| same(l.0, pr.0) && same(l.1, pr.1)) {
                continue;
            }
            rul.push(pr);
            psis.push(psi);
        }
        Ok(())
    };
    for i in 0..bps.len() - 1 {
        let (a, b) = (bps[i], bps[i + 1]);
        emit(a, &mut rul, &mut psis)?;
        if b - a <= 1e-12 {
            continue;
        }
        let rmax = max_r(a_sec, a, b).max(max_r(b_sec, a - shift_b, b - shift_b));
        let mut step = max_step_deg.to_radians();
        if rmax > 0.0 {
            step = step.min(2.0 * (1.0 - tol / rmax).max(-1.0).acos());
        }
        let n = (((b - a) / step - 1e-9).ceil() as i64).max(1);
        for j in 1..n {
            emit(a + (b - a) * j as f64 / n as f64, &mut rul, &mut psis)?;
        }
    }
    emit(bps[bps.len() - 1], &mut rul, &mut psis)?;
    Ok((rul, psis))
}

/// (first, last) index of every run of 3 or more identical consecutive points - an end
/// sitting on a sharp corner while its rulings fan; each run is one kink of that edge.
pub fn fixed_runs(pts: &[P3]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let (mut i, n) = (0, pts.len());
    while i < n {
        let mut j = i;
        while j + 1 < n && same(pts[j + 1], pts[i]) {
            j += 1;
        }
        if j - i >= 2 {
            runs.push((i, j));
        }
        i = j + 1;
    }
    runs
}

/// The point at `da` from a and `db` from b, on the side the strip grows (to the right
/// of a -> b).
fn place(a: P2, b: P2, da: f64, db: f64) -> Result<P2, String> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = py_hypot(dx, dy);
    if l < 1e-14 {
        return Err("degenerate ruling (zero length) in the strip".into());
    }
    let x = (da * da - db * db + l * l) / (2.0 * l);
    let h2 = da * da - x * x;
    let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
    let (ux, uy) = (dx / l, dy / l);
    let (nx, ny) = (uy, -ux);
    Ok((a.0 + ux * x + nx * h, a.1 + uy * x + ny * h))
}

/// Develop a strip of coplanar-consecutive rulings: the A edge and the B edge as flat
/// polylines (same index = same ruling). The first ruling lies on +y from the origin;
/// the strip grows toward +x.
pub fn unfold(rul: &[Ruling]) -> Result<(Vec<P2>, Vec<P2>), String> {
    if rul.len() < 2 {
        return Err("a strip needs at least two rulings".into());
    }
    let (a0, b0) = rul[0];
    let mut fa: Vec<P2> = vec![(0.0, 0.0)];
    let mut fb: Vec<P2> = vec![(0.0, d3(a0, b0))];
    for j in 0..rul.len() - 1 {
        let ((pa, pb), (pa2, pb2)) = (rul[j], rul[j + 1]);
        let (a, b) = (fa[fa.len() - 1], fb[fb.len() - 1]);
        let a2 = if d3(pa, pa2) < 1e-12 { a } else { place(a, b, d3(pa, pa2), d3(pb, pa2))? };
        let b2 = if d3(pb, pb2) < 1e-12 { b } else { place(a2, b, d3(pa2, pb2), d3(pb, pb2))? };
        fa.push(a2);
        fb.push(b2);
    }
    Ok((fa, fb))
}

fn dist(a: P2, b: P2) -> f64 {
    py_hypot(b.0 - a.0, b.1 - a.1)
}

/// Consecutive points closer than `eps` dropped.
pub fn dedupe(pts: &[P2], eps: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for &p in pts {
        if out.last().is_none_or(|l| dist(*l, p) > eps) {
            out.push(p);
        }
    }
    out
}

fn turn_deg(a: P2, b: P2, c: P2) -> f64 {
    let (d1, d2) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
    let (l1, l2) = (py_hypot(d1.0, d1.1), py_hypot(d2.0, d2.1));
    if l1 < 1e-12 || l2 < 1e-12 {
        return 0.0;
    }
    ((d1.0 * d2.0 + d1.1 * d2.1) / (l1 * l2)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Vertices closer than 0.02" to the previous kept one dropped round a closed polygon
/// (a posted program carries 3 decimals; a developed curve never needs closer points),
/// never a true corner (a turn over 25 degrees).
fn space_out(q: &[P2]) -> Vec<P2> {
    const MIN_SP: f64 = 0.02;
    let n = q.len();
    if n < 4 {
        return q.to_vec();
    }
    let corner: Vec<bool> = (0..n).map(|i| turn_deg(q[(i + n - 1) % n], q[i], q[(i + 1) % n]) > 25.0).collect();
    let mut out: Vec<P2> = Vec::new();
    let mut flags: Vec<bool> = Vec::new();
    for (&p, &c) in q.iter().zip(&corner) {
        if let Some(last) = out.last()
            && dist(*last, p) < MIN_SP
        {
            if c && !flags[flags.len() - 1] {
                let k = out.len() - 1;
                out[k] = p;
                flags[k] = true;
            }
            continue;
        }
        out.push(p);
        flags.push(c);
    }
    while out.len() > 3 && dist(out[0], out[out.len() - 1]) < MIN_SP {
        if flags[flags.len() - 1] && !flags[0] {
            out[0] = out[out.len() - 1];
            flags[0] = true;
        }
        out.pop();
        flags.pop();
    }
    out
}

/// A closed outline of straight segments through `pts` (repeats dropped, a closing
/// point equal to the first dropped, vertices spaced out).
pub fn closed_path(pts: &[P2]) -> Result<Path, String> {
    let mut q = dedupe(pts, 1e-7);
    if q.len() > 1 && dist(q[0], q[q.len() - 1]) <= 1e-7 {
        q.pop();
    }
    let q = space_out(&q);
    if q.len() < 3 {
        return Err("outline collapsed to fewer than 3 points".into());
    }
    let n = q.len();
    Ok(Path::new((0..n).map(|i| Line::new(Pt::new(q[i].0, q[i].1), Pt::new(q[(i + 1) % n].0, q[(i + 1) % n].1)).into()).collect(), true))
}

pub fn polyline_length(pts: &[P2]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Where line p1 + t d1 meets line p2 + u d2 (`None` when parallel).
pub fn meet(p1: P2, d1: P2, p2: P2, d2: P2) -> Option<P2> {
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    if den.abs() < 1e-14 {
        return None;
    }
    let t = ((p2.0 - p1.0) * d2.1 - (p2.1 - p1.1) * d2.0) / den;
    Some((p1.0 + t * d1.0, p1.1 + t * d1.1))
}

/// An open polyline offset by `dist` to its right (side +1) or left (-1). Smooth
/// vertices take a mitred offset; at a kink (a fold of the metal, such as a rectangle
/// corner) the band is V-notched down to the kink point, its flanks splayed
/// `notch_splay_deg` off square - the straight duct's girth-bend notch.
pub fn offset_polyline(pts: &[P2], dist_: f64, side: f64, kinks: &[P2], notch_splay_deg: f64) -> Vec<P2> {
    if dist_ <= 0.0 {
        return pts.to_vec();
    }
    let q = dedupe(pts, 1e-7);
    let n = q.len();
    let mut kset = std::collections::BTreeSet::new();
    for pk in kinks {
        if let Some(i) = q.iter().position(|p| dist(*p, *pk) < 1e-6) {
            kset.insert(i);
        }
    }
    let nrm = |i: usize, j: usize| {
        let (dx, dy) = (q[j].0 - q[i].0, q[j].1 - q[i].1);
        let l = py_hypot(dx, dy);
        ((side * dy / l, -side * dx / l), (dx / l, dy / l))
    };
    let mut out: Vec<P2> = Vec::new();
    for i in 0..n {
        if i == 0 {
            let (nv, _) = nrm(0, 1);
            out.push((q[0].0 + nv.0 * dist_, q[0].1 + nv.1 * dist_));
            continue;
        }
        if i == n - 1 {
            let (nv, _) = nrm(n - 2, n - 1);
            out.push((q[i].0 + nv.0 * dist_, q[i].1 + nv.1 * dist_));
            continue;
        }
        let (n1, t1) = nrm(i - 1, i);
        let (n2, t2) = nrm(i, i + 1);
        if kset.contains(&i) {
            let sp = notch_splay_deg.to_radians().tan();
            let mut f_in = (q[i].0 + n1.0 * dist_ - t1.0 * dist_ * sp, q[i].1 + n1.1 * dist_ - t1.1 * dist_ * sp);
            let mut f_out = (q[i].0 + n2.0 * dist_ + t2.0 * dist_ * sp, q[i].1 + n2.1 * dist_ + t2.1 * dist_ * sp);
            let (ux, uy) = (t1.0 + t2.0, t1.1 + t2.1);
            if (f_out.0 - f_in.0) * ux + (f_out.1 - f_in.1) * uy <= 1e-9 {
                // the fold turns into the band: end both band edges where they meet
                // and cut the relief as a slit in to the fold and back out
                let e1 = (q[i].0 + n1.0 * dist_, q[i].1 + n1.1 * dist_);
                let e2 = (q[i].0 + n2.0 * dist_, q[i].1 + n2.1 * dist_);
                let m = meet(e1, t1, e2, t2).unwrap_or(((e1.0 + e2.0) / 2.0, (e1.1 + e2.1) / 2.0));
                f_in = m;
                f_out = m;
            }
            out.extend([f_in, q[i], f_out]);
            continue;
        }
        let (mx, my) = (n1.0 + n2.0, n1.1 + n2.1);
        let ml = py_hypot(mx, my);
        if ml < 1e-9 {
            out.push((q[i].0 + n1.0 * dist_, q[i].1 + n1.1 * dist_));
            continue;
        }
        let (mx, my) = (mx / ml, my / ml);
        let c = mx * n1.0 + my * n1.1;
        out.push((q[i].0 + mx * dist_ / c, q[i].1 + my * dist_ / c));
    }
    out
}

/// The two outer corners of a constant-width seam flap on the straight edge a -> b (to
/// its right for side +1, left for -1).
pub fn seam_flap(a: P2, b: P2, width: f64, side: f64) -> (P2, P2) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = py_hypot(dx, dy);
    let (nx, ny) = (side * dy / l, -side * dx / l);
    ((a.0 + nx * width, a.1 + ny * width), (b.0 + nx * width, b.1 + ny * width))
}

/// The first (or last) point of an offset end curve moved onto the seam ruling's line
/// along the curve's own end segment.
fn extend_to_seam(curve: &mut [P2], seam_a: P2, seam_b: P2, at_start: bool) {
    if curve.len() < 2 {
        return;
    }
    let n = curve.len();
    let (i, j) = if at_start { (0, 1) } else { (n - 1, n - 2) };
    let (p, q) = (curve[i], curve[j]);
    if let Some(hit) = meet(p, (q.0 - p.0, q.1 - p.1), seam_a, (seam_b.0 - seam_a.0, seam_b.1 - seam_a.1)) {
        curve[i] = hit;
    }
}

/// The connector and seam allowances round a developed strip.
#[derive(Clone, Copy, Debug, Default)]
pub struct StripEdges {
    pub allow_a: f64,
    pub allow_b: f64,
    pub seam_lo: f64,
    pub seam_hi: f64,
    pub splay_a: f64,
    pub splay_b: f64,
}

/// The closed outline (points) of a developed strip: the end-A edge with its connector
/// allowance, the far seam ruling and its flap, the end-B edge reversed with its
/// allowance, the first seam ruling and its flap. The seam edges stay on the true seam
/// rulings; each flap is a constant-width band square to its ruling.
pub fn strip_outline(fa: &[P2], fb: &[P2], e: &StripEdges, kinks_a: &[P2], kinks_b: &[P2]) -> Vec<P2> {
    let mut a = if e.allow_a > 0.0 { offset_polyline(fa, e.allow_a, 1.0, kinks_a, e.splay_a) } else { fa.to_vec() };
    let mut bv = if e.allow_b > 0.0 { offset_polyline(fb, e.allow_b, -1.0, kinks_b, e.splay_b) } else { fb.to_vec() };
    let (fa0, fb0, fa1, fb1) = (fa[0], fb[0], fa[fa.len() - 1], fb[fb.len() - 1]);
    if e.allow_a > 0.0 {
        extend_to_seam(&mut a, fa0, fb0, true);
        extend_to_seam(&mut a, fa1, fb1, false);
    }
    if e.allow_b > 0.0 {
        extend_to_seam(&mut bv, fa0, fb0, true);
        extend_to_seam(&mut bv, fa1, fb1, false);
    }
    let mut pts: Vec<P2> = Vec::new();
    let lo = (e.seam_lo > 0.0).then(|| seam_flap(a[0], bv[0], e.seam_lo, -1.0));
    if let Some((f0, _)) = lo {
        pts.push(f0);
    }
    pts.extend(a.iter().copied());
    if e.seam_hi > 0.0 {
        let (g0, g1) = seam_flap(a[a.len() - 1], bv[bv.len() - 1], e.seam_hi, 1.0);
        pts.extend([g0, g1]);
    }
    pts.extend(bv.iter().rev().copied());
    if let Some((_, f1)) = lo {
        pts.push(f1);
    }
    pts
}

/// The index of the ruling at normal `psi`, inserting one when psi lands on a straight
/// side (the ruling `frac` of the way across that flat patch).
pub fn split_at(rul: &mut Vec<Ruling>, psis: &mut Vec<f64>, psi: f64, frac: f64) -> Result<usize, String> {
    let hits: Vec<usize> = psis.iter().enumerate().filter(|(_, q)| (*q - psi).abs() < 1e-9).map(|(i, _)| i).collect();
    if hits.is_empty() {
        return Err(format!("no ruling at psi {psi:.6} (add it as a break)"));
    }
    if hits.len() == 1 {
        return Ok(hits[0]);
    }
    let (i0, i1) = (hits[0], hits[hits.len() - 1]);
    let ((a0, b0), (a1, b1)) = (rul[i0], rul[i1]);
    let lerp = |p: P3, q: P3| (p.0 + (q.0 - p.0) * frac, p.1 + (q.1 - p.1) * frac, p.2 + (q.2 - p.2) * frac);
    rul.insert(i1, (lerp(a0, a1), lerp(b0, b1)));
    psis.insert(i1, psi);
    Ok(i1)
}

/// Douglas-Peucker on an open polyline: the indices kept so no dropped point is farther
/// than `tol` from its kept chord (the ends and every `keep` index survive).
pub fn simplify(pts: &[P2], tol: f64, keep: &[usize]) -> Vec<usize> {
    let n = pts.len();
    if n <= 2 {
        return (0..n).collect();
    }
    let mut keep_set: std::collections::BTreeSet<usize> = [0, n - 1].into_iter().collect();
    keep_set.extend(keep.iter().copied().filter(|k| *k < n));
    let anchors: Vec<usize> = keep_set.iter().copied().collect();
    let mut out = keep_set.clone();
    let mut stack: Vec<(usize, usize)> = anchors.windows(2).map(|w| (w[0], w[1])).collect();
    while let Some((a, b)) = stack.pop() {
        if b - a < 2 {
            continue;
        }
        let ((ax, ay), (bx, by)) = (pts[a], pts[b]);
        let (dx, dy) = (bx - ax, by - ay);
        let l = py_hypot(dx, dy);
        let (mut worst, mut wi) = (-1.0, None);
        for (i, &(px, py)) in pts.iter().enumerate().take(b).skip(a + 1) {
            let d = if l < 1e-15 { py_hypot(px - ax, py - ay) } else { ((px - ax) * dy - (py - ay) * dx).abs() / l };
            if d > worst {
                worst = d;
                wi = Some(i);
            }
        }
        if worst > tol
            && let Some(w) = wi
        {
            out.insert(w);
            stack.push((a, w));
            stack.push((w, b));
        }
    }
    out.into_iter().collect()
}

/// A developed strip: both edges decimated to the cutting tolerance (same index = a kept
/// ruling), the fold points of each edge and the full developed edge lengths.
#[derive(Clone, Debug)]
pub struct Dev {
    pub fa: Vec<P2>,
    pub fb: Vec<P2>,
    pub fine_count: usize,
    pub kinks_a: Vec<P2>,
    pub kinks_b: Vec<P2>,
    pub len_a: f64,
    pub len_b: f64,
    /// Both edges at every ruling, before the decimation.
    pub fine_fa: Vec<P2>,
    pub fine_fb: Vec<P2>,
}

pub fn develop(rul: &[Ruling], tol: f64) -> Result<Dev, String> {
    let (fa_f, fb_f) = unfold(rul)?;
    let pa: Vec<P3> = rul.iter().map(|r| r.0).collect();
    let pb: Vec<P3> = rul.iter().map(|r| r.1).collect();
    let (runs_a, runs_b) = (fixed_runs(&pa), fixed_runs(&pb));
    let keep: Vec<usize> = runs_a.iter().chain(&runs_b).flat_map(|&(i0, i1)| [i0, i1]).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let ia = simplify(&fa_f, tol / 2.0, &keep);
    let ib = simplify(&fb_f, tol / 2.0, &keep);
    let idx: std::collections::BTreeSet<usize> = ia.into_iter().chain(ib).collect();
    Ok(Dev {
        fa: idx.iter().map(|&i| fa_f[i]).collect(),
        fb: idx.iter().map(|&i| fb_f[i]).collect(),
        fine_count: rul.len(),
        kinks_a: runs_a.iter().map(|&(i0, _)| fa_f[i0]).collect(),
        kinks_b: runs_b.iter().map(|&(i0, _)| fb_f[i0]).collect(),
        len_a: polyline_length(&fa_f),
        len_b: polyline_length(&fb_f),
        fine_fa: fa_f,
        fine_fb: fb_f,
    })
}

/// The transition developed whole, or (`halves`) as two pieces split at the seam and
/// at the opposite normal (mid-flat when a flat sits there).
pub fn develop_transition(a: &Section, b: &Section, length: f64, ox: f64, oy: f64, tol: f64, halves: bool) -> Result<Vec<Dev>, String> {
    let split_psi = a.seam_psi() + std::f64::consts::PI;
    let breaks = [split_psi];
    let (mut rul, mut psis) = rulings(a, b, length, ox, oy, tol, if halves { &breaks } else { &[] })?;
    if !halves {
        return Ok(vec![develop(&rul, tol)?]);
    }
    let k = split_at(&mut rul, &mut psis, split_psi, 0.5)?;
    Ok(vec![develop(&rul[..=k], tol)?, develop(&rul[k..], tol)?])
}

/// A round-to-round transition developed as `n` strips split at n equal normal steps
/// from the seam.
pub fn develop_pieces(a: &Section, b: &Section, length: f64, ox: f64, oy: f64, n: usize, tol: f64) -> Result<Vec<Dev>, String> {
    let s0 = a.seam_psi();
    let cuts: Vec<f64> = (1..n).map(|k| s0 + TWO_PI * k as f64 / n as f64).collect();
    let (mut rul, mut psis) = rulings(a, b, length, ox, oy, tol, &cuts)?;
    for &c in &cuts {
        split_at(&mut rul, &mut psis, c, 0.5)?;
    }
    let mut idx = vec![0];
    for &c in &cuts {
        idx.push(psis.iter().position(|q| (q - c).abs() < 1e-9).ok_or_else(|| format!("no ruling at psi {c:.6}"))?);
    }
    idx.push(rul.len() - 1);
    (0..n).map(|k| develop(&rul[idx[k]..=idx[k + 1]], tol)).collect()
}

