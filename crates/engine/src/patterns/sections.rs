//! Duct cross-sections - round, flat oval and rectangle - as exact convex profiles for
//! the ruled developer, the flat-oval patterns and the round branches.
//!
//! A section is a convex closed curve in its own (u, v) plane made of straight sides and
//! circular arcs (a rectangle's corners are arcs of radius 0), walked counter-clockwise
//! from its seam, where the developed girth coordinate s is 0. A straight side counts its
//! true length; an arc counts radius x sweep through the standards' arc constant, so a
//! round section's girth is the same D x circle constant the round straight cuts. psi is
//! the outward normal angle: it never decreases going round a convex curve (a straight
//! side sits at one psi, an arc sweeps a range).
//!
//! A flat oval's major axis is its long overall size, the minor axis its short one (the
//! diameter of the two round ends).

use crate::geometry::{py_hypot, py_sq};
use crate::job::fmt_g;
use crate::standards::Standards;
use std::f64::consts::PI;

pub const TWO_PI: f64 = 2.0 * PI;
/// The seam a flat oval takes when the item names none.
pub const OVAL_SEAM_DEFAULT: &str = "grooved";

pub type P2 = (f64, f64);

/// One side of a section: a line a -> b (one normal), or an arc about `a` of radius `r`
/// (0 = a sharp corner) whose normal sweeps psi0 -> psi1; s0 / s1 are its developed
/// girth ends.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub line: bool,
    pub a: P2,
    pub b: P2,
    pub r: f64,
    pub psi0: f64,
    pub psi1: f64,
    pub s0: f64,
    pub s1: f64,
}

impl Piece {
    pub(crate) fn new(line: bool, a: P2, b: P2, r: f64, psi0: f64, psi1: f64) -> Self {
        Self { line, a, b, r, psi0, psi1, s0: 0.0, s1: 0.0 }
    }
    pub fn true_length(&self) -> f64 {
        if self.line { py_hypot(self.b.0 - self.a.0, self.b.1 - self.a.1) } else { self.r * (self.psi1 - self.psi0) }
    }
    pub fn start(&self) -> P2 {
        if self.line { self.a } else { (self.a.0 + self.r * self.psi0.cos(), self.a.1 + self.r * self.psi0.sin()) }
    }
    pub fn end(&self) -> P2 {
        if self.line { self.b } else { (self.a.0 + self.r * self.psi1.cos(), self.a.1 + self.r * self.psi1.sin()) }
    }
}

/// What a section is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Round,
    FlatOval,
    Rect,
    /// The four-centre oval (four tangent arcs) the elliptical reducer cuts.
    Ellipse,
}

/// Where a section touches a line of a given normal: one point, or a whole side.
#[derive(Clone, Copy, Debug)]
pub enum Support {
    Point(P2),
    Side(P2, P2),
}

/// A convex section walked counter-clockwise from its seam.
#[derive(Clone, Debug)]
pub struct Section {
    pub kind: Kind,
    pub dims: (f64, f64),
    pub pieces: Vec<Piece>,
    pub perimeter: f64,
    pub true_perimeter: f64,
    /// Developed arc length over true arc length (1 with the exact arc constant).
    pub k: f64,
}

/// `a` wrapped into [lo, lo + 2 pi).
pub fn wrap(a: f64, lo: f64) -> f64 {
    lo + (a - lo).rem_euclid(TWO_PI)
}

/// Python's `round()` of a float to a whole number (ties to even).
fn round_even(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 { 2.0 * (x / 2.0).round() } else { r }
}

pub(crate) fn renormalize(seq: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut cur: Option<f64> = None;
    for p in seq {
        if p.line && p.true_length() <= 1e-12 {
            continue;
        }
        if !p.line && p.psi1 - p.psi0 <= 1e-14 {
            continue;
        }
        let q = match cur {
            None => p,
            Some(c) => {
                let d = TWO_PI * round_even((c - p.psi0) / TWO_PI);
                Piece { psi0: p.psi0 + d, psi1: p.psi1 + d, ..p }
            }
        };
        cur = Some(q.psi1);
        out.push(q);
    }
    out
}

pub(crate) fn rotate_to_seam(canon: &[Piece], seam_psi: f64, seam_frac: f64) -> Result<Vec<Piece>, String> {
    let n = canon.len();
    for (i, p) in canon.iter().enumerate() {
        if p.line && wrap(seam_psi - p.psi0, -PI).abs() < 1e-10 {
            let f = seam_frac.clamp(0.0, 1.0);
            let m = (p.a.0 + (p.b.0 - p.a.0) * f, p.a.1 + (p.b.1 - p.a.1) * f);
            let head = Piece::new(true, m, p.b, 0.0, p.psi0, p.psi0);
            let tail = Piece::new(true, p.a, m, 0.0, p.psi0, p.psi0);
            let mut seq = vec![head];
            seq.extend((1..n).map(|j| canon[(i + j) % n]));
            seq.push(tail);
            return Ok(renormalize(seq));
        }
    }
    for (i, p) in canon.iter().enumerate() {
        if p.line {
            continue;
        }
        for sp in [seam_psi, seam_psi - TWO_PI, seam_psi + TWO_PI, wrap(seam_psi, p.psi0)] {
            if p.psi0 - 1e-12 <= sp && sp <= p.psi1 + 1e-12 {
                let sp = sp.max(p.psi0).min(p.psi1);
                let head = Piece::new(false, p.a, p.b, p.r, sp, p.psi1);
                let tail = Piece::new(false, p.a, p.b, p.r, p.psi0, sp);
                let mut seq = vec![head];
                seq.extend((1..n).map(|j| canon[(i + j) % n]));
                seq.push(tail);
                return Ok(renormalize(seq));
            }
        }
    }
    Err(format!("seam normal {seam_psi} not found on the section"))
}

/// The arc-constant stretch: developed arc length over true arc length.
pub fn k_from(std: &Standards) -> f64 {
    std.arc_constant() / (PI / 2.0)
}

impl Section {
    /// A section of these pieces (their girth ends worked out again).
    pub(crate) fn new(pieces: Vec<Piece>, k: f64, kind: Kind, dims: (f64, f64)) -> Self {
        let mut out = Vec::new();
        let mut s = 0.0;
        for p in pieces {
            let ln = if p.line { p.true_length() } else { p.r * (p.psi1 - p.psi0) * k };
            out.push(Piece { s0: s, s1: s + ln, ..p });
            s += ln;
        }
        let true_perimeter = out.iter().map(Piece::true_length).sum();
        Self { kind, dims, pieces: out, perimeter: s, true_perimeter, k }
    }

    /// A round section of diameter `d`, its seam where the normal is `seam_psi`.
    pub fn round(d: f64, seam_psi: f64, std: &Standards) -> Result<Self, String> {
        if d.is_nan() || d <= 0.0 {
            return Err("round section needs a positive diameter".into());
        }
        let p = Piece::new(false, (0.0, 0.0), (0.0, 0.0), d / 2.0, seam_psi, seam_psi + TWO_PI);
        Ok(Self::new(vec![p], k_from(std), Kind::Round, (d, d)))
    }

    /// A flat oval `w` (along u) x `d` (along v), its seam where the normal is
    /// `seam_psi` (default: the middle of a flat), `seam_frac` along a flat; w == d is a
    /// round.
    pub fn flat_oval(w: f64, d: f64, seam_psi: Option<f64>, std: &Standards) -> Result<Self, String> {
        Self::flat_oval_frac(w, d, seam_psi, 0.5, std)
    }

    /// `flat_oval` with the seam `seam_frac` of the way along its flat (CCW).
    pub fn flat_oval_frac(w: f64, d: f64, seam_psi: Option<f64>, seam_frac: f64, std: &Standards) -> Result<Self, String> {
        if !(w > 0.0 && d > 0.0) {
            return Err("flat oval needs positive width and depth".into());
        }
        if (w - d).abs() < 1e-12 {
            return Self::round(w, seam_psi.unwrap_or(PI), std);
        }
        let (canon, default_seam) = if w > d {
            let (c, r) = ((w - d) / 2.0, d / 2.0);
            (
                vec![
                    Piece::new(false, (c, 0.0), (0.0, 0.0), r, -PI / 2.0, PI / 2.0),
                    Piece::new(true, (c, r), (-c, r), 0.0, PI / 2.0, PI / 2.0),
                    Piece::new(false, (-c, 0.0), (0.0, 0.0), r, PI / 2.0, 3.0 * PI / 2.0),
                    Piece::new(true, (-c, -r), (c, -r), 0.0, 3.0 * PI / 2.0, 3.0 * PI / 2.0),
                ],
                3.0 * PI / 2.0,
            )
        } else {
            let (c, r) = ((d - w) / 2.0, w / 2.0);
            (
                vec![
                    Piece::new(true, (r, -c), (r, c), 0.0, 0.0, 0.0),
                    Piece::new(false, (0.0, c), (0.0, 0.0), r, 0.0, PI),
                    Piece::new(true, (-r, c), (-r, -c), 0.0, PI, PI),
                    Piece::new(false, (0.0, -c), (0.0, 0.0), r, PI, TWO_PI),
                ],
                PI,
            )
        };
        Ok(Self::new(rotate_to_seam(&canon, seam_psi.unwrap_or(default_seam), seam_frac)?, k_from(std), Kind::FlatOval, (w, d)))
    }

    /// A rectangle `w` (u) x `d` (v) with sharp corners (radius-0 arcs, no developed
    /// length), its seam on the side whose normal is `seam_psi`.
    pub fn rect(w: f64, d: f64, seam_psi: f64, std: &Standards) -> Result<Self, String> {
        if !(w > 0.0 && d > 0.0) {
            return Err("rectangle needs positive width and depth".into());
        }
        let (x, y) = (w / 2.0, d / 2.0);
        let o = (0.0, 0.0);
        let canon = vec![
            Piece::new(true, (x, -y), (x, y), 0.0, 0.0, 0.0),
            Piece::new(false, (x, y), o, 0.0, 0.0, PI / 2.0),
            Piece::new(true, (x, y), (-x, y), 0.0, PI / 2.0, PI / 2.0),
            Piece::new(false, (-x, y), o, 0.0, PI / 2.0, PI),
            Piece::new(true, (-x, y), (-x, -y), 0.0, PI, PI),
            Piece::new(false, (-x, -y), o, 0.0, PI, 3.0 * PI / 2.0),
            Piece::new(true, (-x, -y), (x, -y), 0.0, 3.0 * PI / 2.0, 3.0 * PI / 2.0),
            Piece::new(false, (x, -y), o, 0.0, 3.0 * PI / 2.0, TWO_PI),
        ];
        Ok(Self::new(rotate_to_seam(&canon, seam_psi, 0.5)?, k_from(std), Kind::Rect, (w, d)))
    }

    /// The outward normal angle at developed girth `s`.
    pub fn normal(&self, s: f64) -> f64 {
        let s = if self.perimeter > 0.0 { s.rem_euclid(self.perimeter) } else { 0.0 };
        let p = self.piece_at(s);
        if p.line || p.r <= 0.0 {
            return p.psi0;
        }
        p.psi0 + (s - p.s0) / (p.r * self.k)
    }

    /// The section's support at outward normal angle `psi`: a point for an arc or a
    /// corner, both ends of a straight side whose normal is `psi` (CCW order).
    pub fn support(&self, psi: f64) -> Result<Support, String> {
        for p in &self.pieces {
            if p.line && wrap(psi - p.psi0, -PI).abs() < 1e-10 {
                return Ok(Support::Side(p.a, p.b));
            }
        }
        for p in &self.pieces {
            if !p.line {
                let q = wrap(psi, p.psi0);
                if q <= p.psi1 + 1e-12 {
                    return Ok(Support::Point((p.a.0 + p.r * q.cos(), p.a.1 + p.r * q.sin())));
                }
            }
        }
        Err(format!("no support at psi {psi}"))
    }

    /// The normal at the seam.
    pub fn seam_psi(&self) -> f64 {
        self.pieces[0].psi0
    }

    fn piece_at(&self, s: f64) -> &Piece {
        let s = if self.perimeter > 0.0 { s.rem_euclid(self.perimeter) } else { 0.0 };
        self.pieces.iter().find(|p| p.s0 - 1e-12 <= s && s <= p.s1 + 1e-12 && (p.s1 > p.s0 || p.line)).unwrap_or(&self.pieces[self.pieces.len() - 1])
    }

    /// The true (u, v) of the boundary point at developed girth `s`.
    pub fn point(&self, s: f64) -> P2 {
        let s = if self.perimeter > 0.0 { s.rem_euclid(self.perimeter) } else { 0.0 };
        let p = self.piece_at(s);
        if p.line {
            let ln = p.s1 - p.s0;
            let f = if ln <= 0.0 { 0.0 } else { (s - p.s0) / ln };
            return (p.a.0 + (p.b.0 - p.a.0) * f, p.a.1 + (p.b.1 - p.a.1) * f);
        }
        let psi = if p.r > 0.0 { p.psi0 + (s - p.s0) / (p.r * self.k) } else { p.psi0 };
        (p.a.0 + p.r * psi.cos(), p.a.1 + p.r * psi.sin())
    }

    /// The developed girth of a boundary point (u, v).
    pub fn s_of_point(&self, u: f64, v: f64, tol: f64) -> Result<f64, String> {
        let mut best: Option<(f64, f64)> = None;
        for p in &self.pieces {
            let (d, s) = if p.line {
                let ((ax, ay), (bx, by)) = (p.a, p.b);
                let l2 = py_sq(bx - ax) + py_sq(by - ay);
                if l2 <= 0.0 {
                    continue;
                }
                let f = (((u - ax) * (bx - ax) + (v - ay) * (by - ay)) / l2).clamp(0.0, 1.0);
                let (px, py) = (ax + f * (bx - ax), ay + f * (by - ay));
                (py_hypot(u - px, v - py), p.s0 + f * (p.s1 - p.s0))
            } else if p.r <= 0.0 {
                (py_hypot(u - p.a.0, v - p.a.1), p.s0)
            } else {
                let psi = wrap((v - p.a.1).atan2(u - p.a.0), p.psi0);
                if psi > p.psi1 + 1e-12 {
                    let (st, en) = (p.start(), p.end());
                    let (d0, d1) = (py_hypot(u - st.0, v - st.1), py_hypot(u - en.0, v - en.1));
                    if d0 < d1 { (d0, p.s0) } else { (d1, p.s1) }
                } else {
                    ((py_hypot(u - p.a.0, v - p.a.1) - p.r).abs(), p.s0 + (psi - p.psi0) * p.r * self.k)
                }
            };
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((s, d));
            }
        }
        match best {
            Some((s, d)) if d <= tol => Ok(s),
            Some((_, d)) => Err(format!("point ({u:.6}, {v:.6}) is not on the section (off by {d})")),
            None => Err(format!("point ({u:.6}, {v:.6}) is not on the section")),
        }
    }

    /// The lowest and highest v of the section.
    pub fn v_span(&self) -> (f64, f64) {
        let mut vs = Vec::new();
        for p in &self.pieces {
            if p.line {
                vs.extend([p.a.1, p.b.1]);
            } else {
                vs.extend([p.start().1, p.end().1]);
                for q in [PI / 2.0, 3.0 * PI / 2.0] {
                    let qq = wrap(q, p.psi0);
                    if qq <= p.psi1 {
                        vs.push(p.a.1 + p.r * qq.sin());
                    }
                }
            }
        }
        (vs.iter().copied().fold(f64::INFINITY, f64::min), vs.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    /// The boundary point at height `v` with the largest u (the side a branch on +u
    /// meets first): (u, s), or `None` when v is off the section.
    pub fn hit_max_u(&self, v: f64) -> Option<(f64, f64)> {
        let mut best: Option<(f64, f64)> = None;
        for p in &self.pieces {
            let mut cand: Vec<(f64, f64)> = Vec::new();
            if p.line {
                let ((ax, ay), (bx, by)) = (p.a, p.b);
                if (by - ay).abs() < 1e-15 {
                    if (v - ay).abs() < 1e-12 {
                        cand.extend([(ax, p.s0), (bx, p.s1)]);
                    }
                } else {
                    let f = (v - ay) / (by - ay);
                    if (-1e-12..=1.0 + 1e-12).contains(&f) {
                        let f = f.clamp(0.0, 1.0);
                        cand.push((ax + f * (bx - ax), p.s0 + f * (p.s1 - p.s0)));
                    }
                }
            } else if p.r > 0.0 {
                let dv = v - p.a.1;
                if dv.abs() > p.r + 1e-12 {
                    continue;
                }
                let du = (p.r * p.r - dv * dv).max(0.0).sqrt();
                for sgn in [1.0, -1.0] {
                    let u = p.a.0 + sgn * du;
                    let psi = wrap(dv.atan2(sgn * du), p.psi0);
                    if psi <= p.psi1 + 1e-10 {
                        let psi = psi.min(p.psi1);
                        cand.push((u, p.s0 + (psi - p.psi0) * p.r * self.k));
                    }
                }
            } else if (v - p.a.1).abs() < 1e-12 {
                cand.push((p.a.0, p.s0));
            }
            for c in cand {
                if best.is_none_or(|b| c.0 > b.0 + 1e-12) {
                    best = Some(c);
                }
            }
        }
        best
    }

    /// The section in a sentence: 12" round, 24"x12" flat oval, 20"x10" rect.
    pub fn describe(&self) -> String {
        let (w, h) = self.dims;
        match self.kind {
            Kind::Round => format!("{}\" round", fmt_g(w)),
            Kind::FlatOval => format!("{}\"x{}\" flat oval", fmt_g(w), fmt_g(h)),
            Kind::Rect => format!("{}\"x{}\" rect", fmt_g(w), fmt_g(h)),
            Kind::Ellipse => format!("{}\"x{}\" ellipse", fmt_g(w), fmt_g(h)),
        }
    }
}

/// Where the rolling starts and stops: the girth of every flat-to-round tangent line.
pub fn tangent_s(s: &Section) -> Vec<f64> {
    let n = s.pieces.len();
    let mut out: Vec<f64> = (0..n)
        .filter_map(|i| {
            let (p, q) = (&s.pieces[i], &s.pieces[(i + 1) % n]);
            (p.line != q.line && 1e-9 < p.s1 && p.s1 < s.perimeter - 1e-9).then_some(p.s1)
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out
}
