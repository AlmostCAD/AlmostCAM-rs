//! The batch's shared 3D kernel: every curved fitting of the batch is a RULED surface, a
//! family of straight lines (rulings) swept along a girth parameter u.
//!
//! * `Frame` places a 2D section in space.
//! * `loft_sections` rules two placed sections together, paired by girth fraction.
//! * `clip` cuts every ruling where it crosses another surface (a crotch plane, a miter
//!   plane), keeping one side.
//! * `develop` lays a run of rulings flat by triangulation with true lengths; on a
//!   surface that is not developable `Strip::max_error` reports how far the second
//!   diagonal of each quad misses.
//!
//! Lengths are inches. Every expression keeps the Python kernel's order of operations, so
//! the developed points agree to the last bits.

use crate::nest::py_round;
use crate::patterns::ruled::P3;
use crate::patterns::sections::{P2, Section};
use std::f64::consts::PI;

pub type Res<T> = Result<T, String>;

pub fn add(a: P3, b: P3) -> P3 {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

pub fn sub(a: P3, b: P3) -> P3 {
    (a.0 - b.0, a.1 - b.1, a.2 - b.2)
}

pub fn mul(a: P3, k: f64) -> P3 {
    (a.0 * k, a.1 * k, a.2 * k)
}

pub fn dot(a: P3, b: P3) -> f64 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

pub fn cross(a: P3, b: P3) -> P3 {
    (a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0)
}

pub fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub fn unit(a: P3) -> Res<P3> {
    let n = norm(a);
    if n < 1e-15 {
        return Err("zero-length direction".into());
    }
    Ok((a.0 / n, a.1 / n, a.2 / n))
}

pub fn lerp(a: P3, b: P3, t: f64) -> P3 {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

pub fn dist(a: P3, b: P3) -> f64 {
    norm(sub(a, b))
}

/// Python's float `%` (the result takes the divisor's sign).
pub fn py_mod(x: f64, m: f64) -> f64 {
    let r = x % m;
    if r != 0.0 && ((m < 0.0) != (r < 0.0)) { r + m } else if r == 0.0 { 0.0f64.copysign(m) } else { r }
}

/// `v` turned `ang` radians about `axis` (the axis-angle turn).
pub fn rot_axis(v: P3, axis: P3, ang: f64) -> Res<P3> {
    let k = unit(axis)?;
    let (c, s) = (ang.cos(), ang.sin());
    Ok(add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - c))))
}

/// `math.radians`.
pub fn radians(d: f64) -> f64 {
    d * (PI / 180.0)
}

/// `math.degrees`.
pub fn degrees(r: f64) -> f64 {
    r * (180.0 / PI)
}

/// An orthonormal frame: origin `o`, unit axes `ex`, `ey` in the section plane and
/// `ez = ex x ey` (the duct axis of a section laid in it).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: P3,
    pub ex: P3,
    pub ey: P3,
    pub ez: P3,
}

impl Frame {
    pub fn new(o: P3, ex: P3, ey: P3) -> Res<Self> {
        let ex = unit(ex)?;
        let ey = unit(sub(ey, mul(ex, dot(ey, ex))))?;
        Ok(Self { o, ex, ey, ez: cross(ex, ey) })
    }

    /// The frame whose ez is `axis`, ex as close to `ref_x` as can be.
    pub fn from_axis(o: P3, axis: P3, ref_x: P3) -> Res<Self> {
        let z = unit(axis)?;
        let mut x = sub(ref_x, mul(z, dot(ref_x, z)));
        if norm(x) < 1e-9 {
            let alt = if z.1.abs() < 0.9 { (0.0, 1.0, 0.0) } else { (1.0, 0.0, 0.0) };
            x = sub(alt, mul(z, dot(alt, z)));
        }
        let x = unit(x)?;
        Self::new(o, x, cross(z, x))
    }

    pub fn to3(&self, u: f64, v: f64, w: f64) -> P3 {
        (
            self.o.0 + u * self.ex.0 + v * self.ey.0 + w * self.ez.0,
            self.o.1 + u * self.ex.1 + v * self.ey.1 + w * self.ez.1,
            self.o.2 + u * self.ex.2 + v * self.ey.2 + w * self.ez.2,
        )
    }

    pub fn local(&self, p: P3) -> P3 {
        let d = sub(p, self.o);
        (dot(d, self.ex), dot(d, self.ey), dot(d, self.ez))
    }

    /// The same frame slid `w` along its own ez.
    pub fn moved(&self, w: f64) -> Res<Self> {
        Self::new(add(self.o, mul(self.ez, w)), self.ex, self.ey)
    }

    /// The frame turned about its own ex, then ey, then twisted about ez (degrees).
    pub fn tilted(&self, about_ex_deg: f64, about_ey_deg: f64, twist_deg: f64) -> Res<Self> {
        let (mut ex, mut ey) = (self.ex, self.ey);
        if about_ex_deg != 0.0 {
            ey = rot_axis(ey, ex, radians(about_ex_deg))?;
        }
        if about_ey_deg != 0.0 {
            ex = rot_axis(ex, ey, radians(about_ey_deg))?;
        }
        if twist_deg != 0.0 {
            let a = radians(twist_deg);
            let ez = cross(ex, ey);
            let nx = rot_axis(ex, ez, a)?;
            ey = rot_axis(ey, ez, a)?;
            ex = nx;
        }
        Self::new(self.o, ex, ey)
    }
}

fn sorted_unique(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup();
    v
}

/// Girth coordinates walking a section: every piece boundary kept, lines split to
/// `max_step`, arcs to `max_turn_deg` of turn and `max_step` of length.
pub fn section_params(s: &Section, max_step: f64, max_turn_deg: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for p in &s.pieces {
        let ln = p.s1 - p.s0;
        if ln <= 1e-12 {
            out.push(p.s0);
            continue;
        }
        let n = if p.line {
            ((ln / max_step).ceil() as i64).max(1)
        } else {
            let turn = degrees(p.psi1 - p.psi0);
            ((turn / max_turn_deg).ceil() as i64).max((ln / max_step).ceil() as i64).max(1)
        };
        for i in 0..n {
            out.push(p.s0 + ln * i as f64 / n as f64);
        }
    }
    sorted_unique(out.into_iter().filter(|x| *x < s.perimeter - 1e-12).map(|x| py_round(x, 12)).collect())
}

/// Girth coordinates where the section's pieces meet.
pub fn breakpoints(s: &Section) -> Vec<f64> {
    sorted_unique(s.pieces.iter().map(|p| py_round(p.s0, 12)).collect())
}

/// A plane: F = signed distance from the plane through `o` with unit normal `n`.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub o: P3,
    pub n: P3,
}

impl Plane {
    pub fn new(o: P3, n: P3) -> Res<Self> {
        Ok(Self { o, n: unit(n)? })
    }
    /// The signed distance of `p` (F in the Python kernel).
    pub fn f(&self, p: P3) -> f64 {
        dot(sub(p, self.o), self.n)
    }
}

/// A loft between two closed space curves: matched rulings and their girth parameters.
pub struct Loft {
    pub us: Vec<f64>,
    pub rul: Vec<(P3, P3)>,
}

fn merge_fracs(lists: &[Vec<f64>]) -> Vec<f64> {
    let fr = sorted_unique(lists.iter().flatten().map(|f| py_mod(py_round(*f, 10), 1.0)).collect());
    let mut out: Vec<f64> = Vec::new();
    for f in fr {
        if out.last().is_none_or(|l| f - l > 1e-7) {
            out.push(f);
        }
    }
    out
}

/// The loft between section `sa` in `fa` and `sb` in `fb`, paired by girth FRACTION from
/// each seam, every corner / tangent point of both kept as a ruling end.
pub fn loft_sections(sa: &Section, fa: &Frame, sb: &Section, fb: &Frame, max_step: f64, phase_b: f64) -> Loft {
    let (pa, pb) = (sa.perimeter, sb.perimeter);
    let la: Vec<f64> = section_params(sa, max_step, 0.75).iter().map(|s| s / pa).collect();
    let lb: Vec<f64> = section_params(sb, max_step, 0.75).iter().map(|s| py_mod(s / pb - phase_b, 1.0)).collect();
    let ba: Vec<f64> = breakpoints(sa).iter().map(|s| s / pa).collect();
    let bb: Vec<f64> = breakpoints(sb).iter().map(|s| py_mod(s / pb - phase_b, 1.0)).collect();
    let fr = merge_fracs(&[la, lb, ba, bb]);
    let mut us = Vec::new();
    let mut rul = Vec::new();
    for f in fr {
        let (ua, va) = sa.point(f * pa);
        let (ub, vb) = sb.point(py_mod(f + phase_b, 1.0) * pb);
        rul.push((fa.to3(ua, va, 0.0), fb.to3(ub, vb, 0.0)));
        us.push(f);
    }
    Loft { us, rul }
}

/// The smallest t in [0, 1] where F changes sign on p + t (q - p).
pub fn first_root(f: &dyn Fn(P3) -> f64, p: P3, q: P3, n: usize, tol: f64) -> Option<f64> {
    let f0 = f(p);
    if f0.abs() < tol {
        return Some(0.0);
    }
    let (mut prev_t, mut prev_f) = (0.0, f0);
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let ft = f(lerp(p, q, t));
        if ft.abs() < tol {
            return Some(t);
        }
        if (ft < 0.0) != (prev_f < 0.0) {
            let (mut lo, mut hi, mut flo) = (prev_t, t, prev_f);
            for _ in 0..80 {
                let mid = (lo + hi) / 2.0;
                let fm = f(lerp(p, q, mid));
                if (fm < 0.0) == (flo < 0.0) {
                    lo = mid;
                    flo = fm;
                } else {
                    hi = mid;
                }
                if hi - lo < 1e-13 {
                    break;
                }
            }
            return Some((lo + hi) / 2.0);
        }
        prev_t = t;
        prev_f = ft;
    }
    None
}

/// A ruling kept after a cut: its kept ends and where they sit on the full ruling.
pub type Kept = (P3, P3, f64, f64);

/// Cut every ruling where it crosses F = 0, keeping the part where F is positive
/// (`keep_pos`) or negative.
pub fn clip(rul: &[(P3, P3)], f: &dyn Fn(P3) -> f64, keep_pos: bool, n: usize) -> Vec<Option<Kept>> {
    let mut out = Vec::with_capacity(rul.len());
    for &(p, q) in rul {
        let (fp, fq) = (f(p), f(q));
        let in_p = (fp >= 0.0) == keep_pos || fp.abs() < 1e-12;
        let in_q = (fq >= 0.0) == keep_pos || fq.abs() < 1e-12;
        match first_root(f, p, q, n, 1e-10) {
            Some(t) if t > 1e-12 && t < 1.0 - 1e-12 => {
                let x = lerp(p, q, t);
                out.push(Some(if in_p { (p, x, 0.0, t) } else { (x, q, t, 1.0) }));
            }
            _ => out.push(if in_p && in_q {
                Some((p, q, 0.0, 1.0))
            } else if !in_p && !in_q {
                None
            } else if in_p {
                Some((p, q, 0.0, 1.0))
            } else {
                None
            }),
        }
    }
    out
}

/// The point `da` from `a` and `db` from `b`, on the side of line ab away from `away` (or
/// left of a->b when there is none).
pub fn third(a: P2, b: P2, da: f64, db: f64, away: Option<P2>, default_left: bool) -> P2 {
    use crate::geometry::py_hypot;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = py_hypot(dx, dy);
    if l < 1e-14 {
        if let Some(aw) = away {
            let (ux, uy) = (a.0 - aw.0, a.1 - aw.1);
            let ul = py_hypot(ux, uy);
            let ul = if ul == 0.0 { 1.0 } else { ul };
            return (a.0 + da * ux / ul, a.1 + da * uy / ul);
        }
        return (a.0 + da, a.1);
    }
    let x = (da * da - db * db + l * l) / (2.0 * l);
    let h2 = da * da - x * x;
    let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
    let (ux, uy) = (dx / l, dy / l);
    let (px, py) = (a.0 + x * ux, a.1 + x * uy);
    let c1 = (px - h * uy, py + h * ux);
    let c2 = (px + h * uy, py - h * ux);
    match away {
        None => {
            if default_left {
                c1
            } else {
                c2
            }
        }
        Some(aw) => {
            let side = dx * (aw.1 - a.1) - dy * (aw.0 - a.0);
            if side > 0.0 { c2 } else { c1 }
        }
    }
}

/// A ruled body laid flat: the flat ends of every ruling, its girth parameter, where the
/// kept piece sits on the full ruling, and the 3D rulings that were laid flat.
#[derive(Clone, Debug)]
pub struct Strip {
    pub us: Vec<f64>,
    pub a2: Vec<P2>,
    pub b2: Vec<P2>,
    pub t0: Vec<f64>,
    pub t1: Vec<f64>,
    pub max_error: f64,
    pub src: Vec<(P3, P3)>,
}

/// A warning when a triangulated strip is not a true development.
pub fn nondevelopable_note(max_error: f64, what: &str, tol: f64) -> Option<String> {
    (max_error > tol).then(|| {
        format!(
            "{what}: the surface is not developable - laid out by triangulation, the second diagonals miss by up to {max_error:.3}\" (normal for this construction; the metal takes up the difference when it is formed)"
        )
    })
}

/// Python's `%.<p>e`: the exponent signed and at least two digits.
pub fn py_e(v: f64, p: usize) -> String {
    let s = format!("{v:.p$e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}

/// A frustum along the frame's ez from w = 0 (radius `r0`, centre at the origin) to
/// w = `l` (radius `r1`, centre shifted `ecc` in the frame): a right cone when `ecc` is
/// zero, an oblique one otherwise. u = the angle from `seam` (radians, CCW), t = w / l.
#[derive(Clone, Copy, Debug)]
pub struct Cone {
    pub r0: f64,
    pub r1: f64,
    pub l: f64,
    pub frame: Frame,
    pub ex: f64,
    pub ey: f64,
    pub seam: f64,
    pub n: usize,
}

impl Cone {
    pub fn new(r0: f64, r1: f64, l: f64, frame: Frame, ecc: (f64, f64), seam: f64, max_turn_deg: f64) -> Res<Self> {
        if r0 <= 0.0 || r1 <= 0.0 || l <= 0.0 {
            return Err("cone needs positive radii and length".into());
        }
        let n = ((360.0 / max_turn_deg).ceil() as usize).max(24);
        Ok(Self { r0, r1, l, frame, ex: ecc.0, ey: ecc.1, seam, n })
    }

    /// The centre (u, v) and radius of the section at axial station `w`.
    pub fn centre_r(&self, w: f64) -> (f64, f64, f64) {
        let f = w / self.l;
        (self.ex * f, self.ey * f, self.r0 + (self.r1 - self.r0) * f)
    }

    pub fn point(&self, theta: f64, t: f64) -> P3 {
        let w = t * self.l;
        let (cu, cv, r) = self.centre_r(w);
        let a = self.seam + theta;
        self.frame.to3(cu + r * a.cos(), cv + r * a.sin(), w)
    }

    /// Signed distance-like value: negative inside.
    pub fn f(&self, p: P3) -> f64 {
        let (u, v, w) = self.frame.local(p);
        let (cu, cv, r) = self.centre_r(w);
        crate::geometry::py_hypot(u - cu, v - cv) - r
    }

    /// Where a point of the surface sits: (angle from the seam, fraction along).
    pub fn uv(&self, p: P3) -> (f64, f64) {
        let (u, v, w) = self.frame.local(p);
        let (cu, cv, _) = self.centre_r(w);
        (py_mod((v - cv).atan2(u - cu) - self.seam, 2.0 * PI), w / self.l)
    }

    pub fn rulings(&self) -> (Vec<f64>, Vec<(P3, P3)>) {
        let us: Vec<f64> = (0..self.n).map(|i| 2.0 * PI * i as f64 / self.n as f64).collect();
        let rul = us.iter().map(|th| (self.point(*th, 0.0), self.point(*th, 1.0))).collect();
        (us, rul)
    }

    /// The whole cone laid flat, cut at its seam (the seam ruling repeated at the end).
    pub fn develop(&self) -> Res<Strip> {
        let (mut us, mut rul) = self.rulings();
        us.push(us[0] + 2.0 * PI);
        rul.push(rul[0]);
        develop(&us, &rul, None, None, false)
    }
}

/// Lay a run of rulings flat by triangulation with true 3D lengths: ruling 0 stands on
/// +y from the origin, each quad split along its shorter diagonal; `flip` mirrors it.
pub fn develop(us: &[f64], rul: &[(P3, P3)], t0: Option<Vec<f64>>, t1: Option<Vec<f64>>, flip: bool) -> Res<Strip> {
    use crate::geometry::py_hypot;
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
            a2[i + 1] = if da < 1e-12 { a2[i] } else { third(a2[i], b2[i + 1], da, dj, Some(b2[i]), true) };
            let chk = py_hypot(b2[i].0 - a2[i + 1].0, b2[i].1 - a2[i + 1].1);
            err = err.max((chk - d2).abs());
        } else {
            a2[i + 1] = if da < 1e-12 { a2[i] } else { third(a2[i], b2[i], da, d2, Some(away), true) };
            b2[i + 1] = if db < 1e-12 { b2[i] } else { third(a2[i + 1], b2[i], dj, db, Some(a2[i]), true) };
            let chk = py_hypot(a2[i].0 - b2[i + 1].0, a2[i].1 - b2[i + 1].1);
            err = err.max((chk - d1).abs());
        }
        away = ((a2[i].0 + b2[i].0) / 2.0, (a2[i].1 + b2[i].1) / 2.0);
    }
    if flip {
        a2.iter_mut().for_each(|p| p.0 = -p.0);
        b2.iter_mut().for_each(|p| p.0 = -p.0);
    }
    Ok(Strip { us: us.to_vec(), a2, b2, t0, t1, max_error: err, src: rul.to_vec() })
}

impl Strip {
    fn seg(&self, u: f64) -> (usize, f64) {
        let us = &self.us;
        if u <= us[0] {
            return (0, 0.0);
        }
        if u >= us[us.len() - 1] {
            return (us.len() - 2, 1.0);
        }
        let i = us.partition_point(|x| *x <= u).saturating_sub(1).min(us.len() - 2);
        let span = us[i + 1] - us[i];
        (i, if span <= 0.0 { 0.0 } else { (u - us[i]) / span })
    }

    /// The flat position of the surface point at girth parameter `u` and fraction `t`
    /// along the FULL (unclipped) ruling.
    pub fn map(&self, u: f64, t: f64) -> P2 {
        let (i, f) = self.seg(u);
        let on = |j: usize| {
            let span = self.t1[j] - self.t0[j];
            let g = if span <= 1e-15 { 0.0 } else { (t - self.t0[j]) / span };
            let (a, b) = (self.a2[j], self.b2[j]);
            (a.0 + (b.0 - a.0) * g, a.1 + (b.1 - a.1) * g)
        };
        let (p, q) = (on(i), on(i + 1));
        (p.0 + (q.0 - p.0) * f, p.1 + (q.1 - p.1) * f)
    }
}

/// Python's `sum()` of floats (3.12 and later): Neumaier's compensated sum.
pub fn py_sum(xs: impl IntoIterator<Item = f64>) -> f64 {
    let (mut f, mut c) = (0.0f64, 0.0f64);
    for x in xs {
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}
