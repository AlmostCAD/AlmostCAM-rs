//! Gored / segmented bodies, round and flat oval: the reducing gored elbow, the offset
//! reducing bend and the reducing oval elbow.
//!
//! A segmented bend is a CENTRELINE POLYLINE E0 - V1 - ... - En (n gores) with a section
//! at every node. Gore g runs along P(g) -> P(g+1); the cut between gores g-1 and g is
//! the mitre plane through V(g) whose normal is T(g-1) + T(g); the two end planes are
//! square to their axes. For the arc bend the joints sit on radial planes and the joint
//! angle is u = angle / (2 x pieces - 2).
//!
//! A reducing gore is a FRUSTUM along its own axis from the diameter at its first node to
//! the diameter at its last, cut by its two mitre planes (exact plane clip) and laid flat
//! in true 3D lengths; the second-order gap between two neighbouring frustums' joint
//! curves is measured and warned past `gap2.gores.joint_gap_warn`. A reducing flat-oval
//! gore is a ruled loft between the ovals laid in its two mitre planes, triangulated.
//!
//! The offset reducing bend keeps the throat (or the heel) flush on its arc: the end
//! gores stay square to the inlet and outlet while the two end segments absorb the axis
//! drift (`flush_nodes`). Every result warns FIRST ARTICLE.

use super::breeches::truthy;
use super::loft::{Cone, Frame, Strip, add, cross, degrees, develop, dist, dot, lerp, loft_sections, mul, nondevelopable_note, py_sum, radians, sub, unit};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::py_hypot;
use crate::job::{Item, fmt_g};
use crate::outline_check::{Defect, first_defect};
use crate::patterns::face_split::py_repr;
use crate::patterns::ruled::{P3, StripEdges, closed_path, simplify, strip_outline};
use crate::patterns::sections::{P2, Section};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards};
use serde_json::Value;
use std::f64::consts::PI;

type Res<T> = Result<T, String>;
const DEV_TOL: f64 = 0.002;
const ZAXIS: P3 = (0.0, 0.0, 1.0);
const THREE_QUARTER: f64 = 3.0 * PI / 2.0;

fn joint_gap_warn(std: &Standards) -> f64 {
    std.block("gap2").get("gores").and_then(|b| b.get("joint_gap_warn")).and_then(Value::as_f64).unwrap_or(0.03)
}

// ---------------------------------------------------------------------------------
// item parsing
// ---------------------------------------------------------------------------------

fn blank_v(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

/// The first value given (not blank).
fn first<'a>(vals: &[Option<&'a Value>]) -> Option<&'a Value> {
    vals.iter().copied().find(|v| !blank_v(*v)).flatten()
}

/// Limits on a number: more than, at least, less than, at most.
#[derive(Default, Clone, Copy)]
struct Lim {
    gt: Option<f64>,
    ge: Option<f64>,
    lt: Option<f64>,
    le: Option<f64>,
}

fn gt(x: f64) -> Lim {
    Lim { gt: Some(x), ..Default::default() }
}

fn ge(x: f64) -> Lim {
    Lim { ge: Some(x), ..Default::default() }
}

fn number(v: Option<&Value>, field: &str, default: Option<f64>, lim: Lim, fix: &str) -> Res<f64> {
    if blank_v(v) {
        return match default {
            Some(d) => Ok(d),
            None => Err(format!("{field} is needed - {}", if fix.is_empty() { "type it in the takeoff" } else { fix })),
        };
    }
    let v = v.unwrap();
    let bad = || format!("{field} {} is not a number", py_repr(v));
    let x = match v {
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().ok_or_else(bad)?,
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| bad())?,
        _ => return Err(bad()),
    };
    if !x.is_finite() {
        return Err(bad());
    }
    let tail = if fix.is_empty() { String::new() } else { format!(" - {fix}") };
    if let Some(g) = lim.gt
        && x <= g
    {
        return Err(format!("{field} {} must be more than {}{tail}", fmt_g(x), fmt_g(g)));
    }
    if let Some(g) = lim.ge
        && x < g
    {
        return Err(format!("{field} {} must be {} or more{tail}", fmt_g(x), fmt_g(g)));
    }
    if let Some(l) = lim.lt
        && x >= l
    {
        return Err(format!("{field} {} must be less than {}{tail}", fmt_g(x), fmt_g(l)));
    }
    if let Some(l) = lim.le
        && x > l
    {
        return Err(format!("{field} {} must be {} or less{tail}", fmt_g(x), fmt_g(l)));
    }
    Ok(x)
}

fn whole(v: Option<&Value>, field: &str, lim: Lim, fix: &str) -> Res<i64> {
    let x = number(v, field, None, lim, fix)?;
    if (x - x.round_ties_even()).abs() > 1e-9 {
        return Err(format!("{field} {} must be a whole number{}", fmt_g(x), if fix.is_empty() { String::new() } else { format!(" - {fix}") }));
    }
    Ok(x.round_ties_even() as i64)
}

fn fit_of(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The flat-oval elbow's pieces when the item names none.
pub fn default_pieces(angle: f64) -> i64 {
    if angle >= 75.0 {
        5
    } else if angle >= 52.5 {
        4
    } else {
        3
    }
}

// ---------------------------------------------------------------------------------
// the centreline of a segmented bend
// ---------------------------------------------------------------------------------

fn polar(r: f64, phi: f64) -> P3 {
    (r * phi.cos(), r * phi.sin(), 0.0)
}

fn phis_of(n: usize, theta: f64, u: f64) -> Vec<f64> {
    let mut phis = vec![0.0];
    phis.extend((1..n).map(|j| (2 * j - 1) as f64 * u));
    phis.push(theta);
    phis
}

fn single_mitre(p0: P3, pn: P3, theta: f64) -> Res<P3> {
    let (d1, d2) = ((0.0, 1.0), (-theta.sin(), theta.cos()));
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    if den.abs() < 1e-12 {
        return Err("a turn of 0 or 180 degrees has no mitre".into());
    }
    let t = ((pn.0 - p0.0) * d2.1 - (pn.1 - p0.1) * d2.0) / den;
    Ok((p0.0 + t * d1.0, p0.1 + t * d1.1, 0.0))
}

/// Nodes of an n-gore bend of turn `theta` turning CCW about +z from the inlet at
/// (rc, 0) heading +y: end nodes at the tangent points, joints at rc / cos(u) on their
/// radial lines; two gores meet where the end axes cross.
pub fn bend_nodes(n: usize, theta: f64, rc: f64) -> Res<(Vec<P3>, Vec<f64>)> {
    let u = theta / (2 * n - 2) as f64;
    let phis = phis_of(n, theta, u);
    let mut p: Vec<P3> = phis.iter().enumerate().map(|(j, phi)| if j == 0 || j == n { polar(rc, *phi) } else { polar(rc / u.cos(), *phi) }).collect();
    if n == 2 {
        p[1] = single_mitre(p[0], p[2], theta)?;
    }
    Ok((p, phis))
}

/// Nodes of an n-gore bend whose end axes stay square to the inlet and outlet while the
/// axis radius drifts from r0 to r1: gore-law directions, the middle segments at the
/// concentric lengths on the mean radius, the two end segments absorbing the drift.
pub fn flush_nodes(n: usize, theta: f64, r0: f64, r1: f64) -> Res<(Vec<P3>, Vec<f64>)> {
    let s = flush_solve(n, theta, r0, r1)?;
    Ok((s.p, s.phis))
}

/// `flush_nodes`' solve with its intermediate values, under the Python's own local names
/// in `trace` (for a two-gore bend only u, phis, P0, Pn, den and P are set).
pub struct FlushSolve {
    pub u: f64,
    pub phis: Vec<f64>,
    pub p0: P3,
    pub pn: P3,
    pub rm: f64,
    pub tu: f64,
    pub t: Vec<(f64, f64)>,
    pub ell: Vec<f64>,
    pub rx: f64,
    pub ry: f64,
    pub den: f64,
    pub p: Vec<P3>,
}

pub fn flush_solve(n: usize, theta: f64, r0: f64, r1: f64) -> Res<FlushSolve> {
    let u = theta / (2 * n - 2) as f64;
    let phis = phis_of(n, theta, u);
    let (p0, pn) = (polar(r0, 0.0), polar(r1, theta));
    let mut s = FlushSolve { u, phis, p0, pn, rm: f64::NAN, tu: f64::NAN, t: Vec::new(), ell: Vec::new(), rx: f64::NAN, ry: f64::NAN, den: f64::NAN, p: Vec::new() };
    if n == 2 {
        s.den = 0.0 * theta.cos() - 1.0 * -theta.sin();
        s.p = vec![p0, single_mitre(p0, pn, theta)?, pn];
        return Ok(s);
    }
    let rm = 0.5 * (r0 + r1);
    let tu = u.tan();
    let t: Vec<(f64, f64)> = (0..n).map(|g| (-(2.0 * u * g as f64).sin(), (2.0 * u * g as f64).cos())).collect();
    let mut ell: Vec<f64> = (0..n).map(|g| rm * tu * if g == 0 || g == n - 1 { 1.0 } else { 2.0 }).collect();
    // Python's `sum` of floats: 3.12's compensated sum (`py_sum`); an older Python adds
    // one after the other, so the PC's 3.10 lands a last bit away here (plan section 26)
    let rx = pn.0 - p0.0 - py_sum((1..n - 1).map(|g| ell[g] * t[g].0));
    let ry = pn.1 - p0.1 - py_sum((1..n - 1).map(|g| ell[g] * t[g].1));
    let (a, b) = (t[0], t[n - 1]);
    let den = a.0 * b.1 - a.1 * b.0;
    if den.abs() < 1e-12 {
        return Err("a turn of 0 or 180 degrees has no mitre".into());
    }
    ell[0] = (rx * b.1 - ry * b.0) / den;
    ell[n - 1] = (a.0 * ry - a.1 * rx) / den;
    if ell[0].min(ell[n - 1]) < 0.15 * rm * tu {
        return Err("the axis drifts too far across this bend for square ends - the end gore would collapse; use a larger radius, more pieces or a smaller difference between the two diameters".into());
    }
    let mut p = vec![p0];
    for g in 0..n {
        let l = p[p.len() - 1];
        p.push((l.0 + ell[g] * t[g].0, l.1 + ell[g] * t[g].1, 0.0));
    }
    s.rm = rm;
    s.tu = tu;
    s.t = t;
    s.ell = ell;
    s.rx = rx;
    s.ry = ry;
    s.den = den;
    s.p = p;
    Ok(s)
}

/// A section's size at a node: a round's diameter or an oval's width x depth.
#[derive(Clone, Copy, Debug)]
pub enum Dim {
    Dia(f64),
    Oval(f64, f64),
}

/// A centreline polyline with the mitre-plane normals, the half deflection at each
/// joint and the section size at each node.
pub struct Chain {
    pub p: Vec<P3>,
    pub n: usize,
    pub dims: Vec<Dim>,
    pub t: Vec<P3>,
    pub nrm: Vec<P3>,
    pub half: Vec<f64>,
}

impl Chain {
    pub fn new(p: Vec<P3>, dims: Vec<Dim>) -> Res<Self> {
        if p.len() < 3 {
            return Err("a segmented bend needs at least two gores".into());
        }
        let n = p.len() - 1;
        let t = (0..n)
            .map(|g| unit(sub(p[g + 1], p[g])))
            .collect::<Res<Vec<P3>>>()
            .map_err(|_| "two nodes of the bend centreline coincide - the size or the radius is too small for this many pieces".to_string())?;
        let mut nrm = vec![t[0]];
        for j in 1..n {
            nrm.push(unit(add(t[j - 1], t[j]))?);
        }
        nrm.push(t[n - 1]);
        let mut half = vec![0.0];
        half.extend((1..n).map(|j| 0.5 * dot(t[j - 1], t[j]).clamp(-1.0, 1.0).acos()));
        half.push(0.0);
        let hmax = half.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if hmax > radians(75.0) {
            return Err(format!("a joint turns {:.0} degrees - more than 150 degrees at one mitre cannot be cut; use more pieces", 2.0 * degrees(hmax)));
        }
        Ok(Self { p, n, dims, t, nrm, half })
    }

    fn seg_len(&self, g: usize) -> f64 {
        dist(self.p[g], self.p[g + 1])
    }

    /// The frame of the section laid in a node's plane: ex = N x z, ey = N x ex, ez = N.
    fn sec_frame(&self, node: usize) -> Res<Frame> {
        let ex = unit(cross(self.nrm[node], ZAXIS))?;
        let ey = cross(self.nrm[node], ex);
        Frame::new(self.p[node], ex, ey)
    }
}

/// The exact clip of straight rulings to the slab between two planes (keep
/// n1.(p-o1) >= 0 and n2.(p-o2) <= 0).
fn clip_planes(rul: &[(P3, P3)], o1: P3, n1: P3, o2: P3, n2: P3) -> Vec<Option<(P3, P3, f64, f64)>> {
    rul.iter()
        .map(|&(p, q)| {
            let (a0, a1) = (dot(sub(p, o1), n1), dot(sub(q, o1), n1));
            let (b0, b1) = (dot(sub(p, o2), n2), dot(sub(q, o2), n2));
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            if a0 < 0.0 && a1 < 0.0 {
                return None;
            }
            if a0 < 0.0 {
                lo = lo.max(a0 / (a0 - a1));
            } else if a1 < 0.0 {
                hi = hi.min(a0 / (a0 - a1));
            }
            if b0 > 0.0 && b1 > 0.0 {
                return None;
            }
            if b0 > 0.0 {
                lo = lo.max(b0 / (b0 - b1));
            } else if b1 > 0.0 {
                hi = hi.min(b0 / (b0 - b1));
            }
            if hi - lo < 1e-12 {
                return None;
            }
            Some((lerp(p, q, lo), lerp(p, q, hi), lo, hi))
        })
        .collect()
}

fn margin(chain: &Chain, g: usize, radius: f64) -> f64 {
    let a = chain.half[g].max(chain.half[g + 1]);
    1.25 * radius * a.tan() + 0.1
}

/// Gore g developed: a round frustum (`Dim::Dia` at both nodes) cut by its mitre planes,
/// or a loft between two ovals laid in the mitre planes.
fn gore_strip(chain: &Chain, g: usize, seam_psi: f64, std: &Standards) -> Res<Strip> {
    gore_strip_with(chain, g, false, 0.75, 0.25, seam_psi, std)
}

/// `gore_strip` at a turn and a step of its own (the 3D picture walks coarser);
/// `prism` cuts the node's one section as a straight cylinder by the mitre planes.
fn gore_strip_with(chain: &Chain, g: usize, prism: bool, turn_deg: f64, max_step: f64, seam_psi: f64, std: &Standards) -> Res<Strip> {
    let (p, nrm) = (&chain.p, &chain.nrm);
    let (us, clipped) = match (chain.dims[g], chain.dims[g + 1]) {
        (Dim::Oval(w, d), _) if prism => {
            let sec = Section::flat_oval(w, d, Some(seam_psi), std)?;
            let lax = chain.seg_len(g);
            let m = margin(chain, g, w.max(d) / 2.0);
            let ex = unit(cross(chain.t[g], ZAXIS))?;
            let fr = Frame::new(p[g], ex, cross(chain.t[g], ex))?;
            let mut us = super::loft::section_params(&sec, max_step, 0.75);
            let mut rul: Vec<(P3, P3)> = us
                .iter()
                .map(|s| {
                    let (a, b) = sec.point(*s);
                    (fr.to3(a, b, -m), fr.to3(a, b, lax + m))
                })
                .collect();
            us.push(us[0] + sec.perimeter);
            rul.push(rul[0]);
            let clipped = clip_planes(&rul, p[g], nrm[g], p[g + 1], nrm[g + 1]);
            if clipped.iter().any(Option::is_none) {
                return Err(format!("gore {}: a ruling misses a mitre plane - the bend is too tight for this size; use a larger radius or more pieces", g + 1));
            }
            (us, clipped.into_iter().map(Option::unwrap).collect::<Vec<_>>())
        }
        (Dim::Dia(da), Dim::Dia(db)) => {
            let c = cone_gore(chain, g, da, db, turn_deg)?;
            (c.us, c.clipped)
        }
        (Dim::Oval(wa, da), Dim::Oval(wb, db)) => {
            let sa = Section::flat_oval(wa, da, Some(seam_psi), std)?;
            let sb = Section::flat_oval(wb, db, Some(seam_psi), std)?;
            let lf = loft_sections(&sa, &chain.sec_frame(g)?, &sb, &chain.sec_frame(g + 1)?, max_step, 0.0);
            let (mut us, mut rul) = (lf.us, lf.rul);
            us.push(us[0] + 1.0);
            rul.push(rul[0]);
            (us, rul.iter().map(|&(a, b)| (a, b, 0.0, 1.0)).collect())
        }
        _ => return Err("a gore needs the same kind of section at both ends".into()),
    };
    develop(&us, &clipped.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>(), Some(clipped.iter().map(|c| c.2).collect()), Some(clipped.iter().map(|c| c.3).collect()), false)
}

/// A round frustum gore before it is laid flat: its radii, the frame its cone stands in,
/// the closed rulings and their clip to the two mitre planes (the Python's `gore_strip`
/// in mode "cone", its locals by the same names in `trace`).
pub struct ConeGore {
    pub ra: f64,
    pub rb: f64,
    pub lax: f64,
    pub k: f64,
    pub m: f64,
    pub r0: f64,
    pub r1: f64,
    pub fr: Frame,
    pub us: Vec<f64>,
    pub rul: Vec<(P3, P3)>,
    pub clipped: Vec<(P3, P3, f64, f64)>,
}

fn cone_gore(chain: &Chain, g: usize, da: f64, db: f64, turn_deg: f64) -> Res<ConeGore> {
    let (p, nrm) = (&chain.p, &chain.nrm);
    let (ra, rb) = (da / 2.0, db / 2.0);
    let lax = chain.seg_len(g);
    let k = (rb - ra) / lax;
    let m = margin(chain, g, ra.max(rb));
    let (r0, r1) = (ra - k * m, rb + k * m);
    if r0.min(r1) <= 0.05 * ra.min(rb) {
        return Err(format!(
            "gore {}: the diameter changes too fast along a gore this short ({} to {} in {}) - use fewer pieces' worth of change, a larger bend radius or fewer pieces",
            g + 1,
            shop_inches(2.0 * ra),
            shop_inches(2.0 * rb),
            shop_inches(lax)
        ));
    }
    let fr = Frame::from_axis(p[g], chain.t[g], ZAXIS)?.moved(-m)?;
    let cone = Cone::new(r0, r1, lax + 2.0 * m, fr, (0.0, 0.0), 0.0, turn_deg)?;
    let (mut us, mut rul) = cone.rulings();
    us.push(us[0] + 2.0 * PI);
    rul.push(rul[0]);
    let clipped = clip_planes(&rul, p[g], nrm[g], p[g + 1], nrm[g + 1]);
    if clipped.iter().any(Option::is_none) {
        return Err(format!("gore {}: a ruling misses a mitre plane - the bend is too tight for this size; use a larger radius or more pieces", g + 1));
    }
    Ok(ConeGore { ra, rb, lax, k, m, r0, r1, fr, us, rul, clipped: clipped.into_iter().map(Option::unwrap).collect() })
}

/// The reducing gored elbow's or the offset reducing bend's intermediate values, step by
/// step, under the Python's own names: the bend's solve (`flush_nodes`, the offset bend
/// only), the chain, every gore's cone and its clipped rulings and flat strip
/// (`gore_strip`), and every gore's sampled chords (`_decimate`). `tools/golden/
/// dump_python.py --trace` writes the same steps from the Python, and `tools/golden/
/// trace_diff.py` finds the first value where the two part.
#[doc(hidden)]
pub fn trace_reducing(item: &Item, flush: bool) -> Res<Value> {
    use serde_json::json;
    let p3 = |p: P3| json!([p.0, p.1, p.2]);
    let p2s = |v: &[P2]| Value::Array(v.iter().map(|p| json!([p.0, p.1])).collect());
    let mut steps = Vec::new();
    let pr = reducing_params(item, flush)?;
    let (n, theta) = (pr.pieces, radians(pr.angle));
    if let Some((side, r)) = &pr.flush {
        let sgn = if side == "throat" { 1.0 } else { -1.0 };
        let s = flush_solve(n, theta, r + sgn * pr.d_a / 2.0, r + sgn * pr.d_b / 2.0)?;
        let mut o = json!({"what": "flush_nodes", "g": null, "u": s.u, "phis": s.phis, "P0": p3(s.p0), "Pn": p3(s.pn), "den": s.den,
            "P": s.p.iter().map(|p| p3(*p)).collect::<Vec<_>>()});
        if n > 2 {
            o["Rm"] = json!(s.rm);
            o["tu"] = json!(s.tu);
            o["T"] = json!(s.t.iter().map(|t| json!([t.0, t.1])).collect::<Vec<_>>());
            o["ell"] = json!(s.ell);
            o["rx"] = json!(s.rx);
            o["ry"] = json!(s.ry);
        }
        steps.push(o);
    }
    let chain = reducing_chain(&pr)?;
    let dia = |d: &Dim| match d {
        Dim::Dia(x) => json!(x),
        Dim::Oval(w, h) => json!([w, h]),
    };
    steps.push(json!({"what": "chain", "g": null,
        "P": chain.p.iter().map(|p| p3(*p)).collect::<Vec<_>>(),
        "T": chain.t.iter().map(|p| p3(*p)).collect::<Vec<_>>(),
        "N": chain.nrm.iter().map(|p| p3(*p)).collect::<Vec<_>>(),
        "half": chain.half, "dims": chain.dims.iter().map(dia).collect::<Vec<_>>()}));
    let mut strips = Vec::new();
    for g in 0..chain.n {
        let Dim::Dia(da) = chain.dims[g] else { return Err("not a round gore".into()) };
        let Dim::Dia(db) = chain.dims[g + 1] else { return Err("not a round gore".into()) };
        let c = cone_gore(&chain, g, da, db, 0.75)?;
        let st = gore_strip(&chain, g, 0.0, &Standards::neutral())?;
        steps.push(json!({"what": "gore_strip", "g": g, "ra": c.ra, "rb": c.rb, "Lax": c.lax, "k": c.k, "m": c.m, "R0": c.r0, "R1": c.r1,
            "fr": {"o": p3(c.fr.o), "ex": p3(c.fr.ex), "ey": p3(c.fr.ey), "ez": p3(c.fr.ez)},
            "us": c.us, "rul": c.rul.iter().map(|(a, b)| json!([p3(*a), p3(*b)])).collect::<Vec<_>>(),
            "clipped": c.clipped.iter().map(|(a, b, t0, t1)| json!([p3(*a), p3(*b), t0, t1])).collect::<Vec<_>>(),
            "a2": p2s(&st.a2), "b2": p2s(&st.b2), "max_error": st.max_error}));
        strips.push(st);
    }
    for (g, st) in strips.iter().enumerate() {
        let (fa, fb) = decimate(&st.a2, &st.b2);
        steps.push(json!({"what": "_decimate", "g": g, "fa": p2s(&fa), "fb": p2s(&fb)}));
    }
    Ok(json!(steps))
}

// ---------------------------------------------------------------------------------
// a developed strip -> a blank
// ---------------------------------------------------------------------------------

fn decimate(a2: &[P2], b2: &[P2]) -> (Vec<P2>, Vec<P2>) {
    let n = a2.len();
    let mut idx: Vec<usize> = simplify(a2, DEV_TOL / 2.0, &[0, n - 1]);
    idx.extend(simplify(b2, DEV_TOL / 2.0, &[0, n - 1]));
    idx.sort_unstable();
    idx.dedup();
    (idx.iter().map(|i| a2[*i]).collect(), idx.iter().map(|i| b2[*i]).collect())
}

fn area2(pts: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..pts.len() {
        let ((x0, y0), (x1, y1)) = (pts[i], pts[(i + 1) % pts.len()]);
        s += x0 * y1 - x1 * y0;
    }
    s / 2.0
}

fn pdist(a: P2, b: P2) -> f64 {
    py_hypot(b.0 - a.0, b.1 - a.1)
}

/// A V witness nick a short way in from each end of a connector edge, cut `inward`.
fn nick_poly(poly: &[P2], depth: f64, at_start: bool, at_end: bool, inward: f64) -> Vec<P2> {
    if depth <= 0.0 || poly.len() < 2 {
        return poly.to_vec();
    }
    let mut out = poly.to_vec();
    let total = py_sum((0..out.len() - 1).map(|i| pdist(out[i], out[i + 1])));
    if total < 8.0 * depth {
        return out;
    }
    let at = |s: f64, out: &[P2]| -> (usize, P2) {
        let mut run = 0.0;
        for i in 0..out.len() - 1 {
            let seg = pdist(out[i], out[i + 1]);
            if run + seg >= s - 1e-12 {
                let f = if seg == 0.0 { 0.0 } else { (s - run) / seg };
                return (i, (out[i].0 + (out[i + 1].0 - out[i].0) * f, out[i].1 + (out[i + 1].1 - out[i].1) * f));
            }
            run += seg;
        }
        (out.len() - 2, out[out.len() - 1])
    };
    let mut stations = Vec::new();
    if at_start {
        stations.push(2.0 * depth);
    }
    if at_end {
        stations.push(total - 2.0 * depth);
    }
    let mut ins: Vec<(usize, [P2; 3])> = Vec::new();
    for s in stations {
        let (_, c) = at(s, &out);
        let (_, c0) = at(s - depth / 2.0, &out);
        let (k, c1) = at(s + depth / 2.0, &out);
        let (dx, dy) = (c1.0 - c0.0, c1.1 - c0.1);
        let ln = py_hypot(dx, dy);
        let ln = if ln == 0.0 { 1.0 } else { ln };
        let (nx, ny) = (inward * dy / ln, -inward * dx / ln);
        ins.push((k, [c0, (c.0 + nx * depth, c.1 + ny * depth), c1]));
    }
    ins.sort_by_key(|t| std::cmp::Reverse(t.0));
    for (k, pts) in ins {
        out.splice(k + 1..k + 1, pts);
    }
    out
}

/// The developed strip as a cut piece: the lo edge with its allowance, the seam rulings
/// with their flaps, the hi edge with its allowance; CW, its box at the origin.
fn strip_to_blank(st: &Strip, name: &str, seam_lo: f64, seam_hi: f64, allow_lo: f64, allow_hi: f64, nick_lo: bool, nick_hi: bool, nick_depth: f64) -> Res<Blank> {
    let (mut fa, fb) = decimate(&st.a2, &st.b2);
    if nick_lo && allow_lo <= 0.0 && nick_depth > 0.0 {
        fa = nick_poly(&fa, nick_depth, true, true, 1.0);
    }
    let e = StripEdges { allow_a: allow_lo, allow_b: allow_hi, seam_lo, seam_hi, splay_a: 0.0, splay_b: 0.0 };
    let mut pts = strip_outline(&fa, &fb, &e, &[], &[]);
    if nick_hi && allow_hi <= 0.0 && nick_depth > 0.0 {
        let fb2 = nick_poly(&fb, nick_depth, true, true, -1.0);
        pts = strip_outline(&fa, &fb2, &e, &[], &[]);
    }
    if area2(&pts) > 0.0 {
        pts.reverse();
    }
    let x0 = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let pts: Vec<P2> = pts.iter().map(|p| (p.0 - x0, p.1 - y0)).collect();
    Ok(Blank::new(name, closed_path(&pts)?))
}

fn check_clean(blanks: &[Blank], what: &str, fix: &str) -> Res<()> {
    for b in blanks {
        if let Some(d) = first_defect(&b.outline) {
            let (x, y) = match d {
                Defect::Crosses(x, y) | Defect::Touches(x, y) => (x, y),
            };
            return Err(format!("{what}: the {} cut would cross itself (near x {x:.2}, y {y:.2} on the flat) - {fix}", b.name));
        }
    }
    Ok(())
}

/// The seam, both ends and the witness nick depth.
struct Ends<'a> {
    seam_key: String,
    seam: &'a Obj,
    sa: f64,
    sb: f64,
    ea_key: String,
    ea: &'a Obj,
    eb_key: String,
    eb: &'a Obj,
    nick: f64,
}

fn word(item: &Item, k: &str, d: &str) -> String {
    if truthy(item.get(k)) { py_str(&item[k]) } else { d.to_string() }
}

fn ends_and_seam<'a>(item: &Item, std: &'a Standards) -> Res<Ends<'a>> {
    let seam_key = word(item, "seam", "grooved");
    let seam = std.seam(&seam_key)?;
    let f = |o: &Obj, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (ea_key, eb_key) = (word(item, "end_a", "raw"), word(item, "end_b", "raw"));
    let (ea, eb) = (std.end(&ea_key)?, std.end(&eb_key)?);
    Ok(Ends { sa: f(seam, "allow_a"), sb: f(seam, "allow_b"), seam_key, seam, ea_key, ea, eb_key, eb, nick: std.cam_num("witness_nick_depth", 0.0) })
}

impl Ends<'_> {
    fn label(&self) -> String {
        self.seam.get("label").and_then(Value::as_str).map_or(self.seam_key.clone(), str::to_string)
    }
    fn allows(&self) -> (f64, f64) {
        let f = |o: &Obj| o.get("allow").and_then(Value::as_f64).unwrap_or(0.0);
        (f(self.ea), f(self.eb))
    }
}

fn poly_dist(pt: P3, poly: &[P3]) -> f64 {
    let mut best = 1e30;
    for w in poly.windows(2) {
        let ab = sub(w[1], w[0]);
        let ln2 = dot(ab, ab);
        let t = if ln2 <= 1e-30 { 0.0 } else { 0.0f64.max(1.0f64.min(dot(sub(pt, w[0]), ab) / ln2)) };
        let d = dist(pt, add(w[0], mul(ab, t)));
        if d < best {
            best = d;
        }
    }
    best
}

/// The largest distance from the previous gore's hi edge to the next gore's lo edge.
fn joint_gap(prev: &Strip, nxt: &Strip) -> f64 {
    let a: Vec<P3> = prev.src.iter().map(|r| r.1).collect();
    let b: Vec<P3> = nxt.src.iter().map(|r| r.0).collect();
    let step = (a.len() / 96).max(1);
    (0..a.len()).step_by(step).map(|i| poly_dist(a[i], &b)).fold(f64::NEG_INFINITY, f64::max)
}

// ---------------------------------------------------------------------------------
// the reducing gored elbow and the offset reducing bend (round frustum gores)
// ---------------------------------------------------------------------------------

fn angle_pieces(fit: &Obj) -> Res<(f64, usize)> {
    let angle = number(fit.get("angle"), "angle", Some(90.0), Lim { gt: Some(0.0), le: Some(180.0), ..Default::default() }, "a gored bend turns more than 0 and at most 180 degrees")?;
    let given = first(&[fit.get("pieces")]).cloned();
    let pieces = given.unwrap_or_else(|| Value::from(default_pieces(angle)));
    let pieces = whole(Some(&pieces), "pieces", Lim { ge: Some(2.0), le: Some(24.0), ..Default::default() }, "2 pieces is a single mitre, 3 or more are gored; more than 24 is not a gored elbow")?;
    Ok((angle, pieces as usize))
}

struct Reducing {
    d_a: f64,
    d_b: f64,
    angle: f64,
    pieces: usize,
    dmax: f64,
    lap: f64,
    /// flush side and its radius (the offset reducing bend), or the centreline radius
    flush: Option<(String, f64)>,
    rc: f64,
}

/// Python's `float()` of a typed value (a refusal in Python's own words when it is not
/// one).
fn py_float(v: &Value) -> Res<f64> {
    match v {
        Value::Number(n) => n.as_f64().ok_or_else(|| "not a number".into()),
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| format!("could not convert string to float: {}", py_repr(v))),
        _ => Err(format!("float() argument must be a string or a real number, not '{}'", if v.is_array() { "list" } else { "dict" })),
    }
}

fn centreline_radius(fit: &Obj, dmax: f64) -> Res<f64> {
    let rc = match first(&[fit.get("radius")]) {
        Some(v) => v.clone(),
        None => {
            let th = first(&[fit.get("throat")]);
            let r = match th {
                Some(t) if py_float(t)? > 0.0 => py_float(t)? + dmax / 2.0,
                _ => 1.5 * dmax,
            };
            crate::job::num_value(r)
        }
    };
    number(Some(&rc), "radius (centreline)", None, gt(0.0), "type the centreline radius")
}

fn reducing_params(item: &Item, flush: bool) -> Res<Reducing> {
    let fit = fit_of(item);
    let d_a = number(first(&[fit.get("dia_a"), fit.get("dia"), item.get("dia"), item.get("diameter")]), "dia_a (end A diameter)", None, gt(0.0), "type the diameter of end A")?;
    let d_b = number(first(&[fit.get("dia_b"), fit.get("dia2"), item.get("dia2")]), "dia_b (end B diameter)", None, gt(0.0), "type the diameter of end B")?;
    if (d_a - d_b).abs() < 1e-9 {
        return Err(format!("dia_a and dia_b are both {} - that is a gored elbow, not a reducing one; use the Gored elbow fitting", shop_inches(d_a)));
    }
    let (angle, pieces) = angle_pieces(&fit)?;
    let dmax = d_a.max(d_b);
    let lap = number(fit.get("lap"), "lap", Some(0.0), ge(0.0), "a joint lap cannot be negative")?;
    let mut out = Reducing { d_a, d_b, angle, pieces, dmax, lap, flush: None, rc: 0.0 };
    if flush {
        let side = first(&[fit.get("flush")]).map_or("throat".to_string(), py_str).trim().to_lowercase();
        if side != "throat" && side != "heel" {
            return Err(format!("flush {} is not a side - choose throat or heel", py_repr(&Value::String(side))));
        }
        let default_r = if side == "throat" { dmax } else { 2.0 * dmax };
        let r = number(first(&[fit.get("radius")]), "radius", Some(default_r), gt(0.0), &format!("type the {side} radius"))?;
        if side == "heel" && r - dmax <= 1e-9 {
            return Err(format!(
                "heel radius {} is less than the larger diameter {} - the throat would pass the bend axis; use a heel radius over {}",
                shop_inches(r),
                shop_inches(dmax),
                shop_inches(dmax)
            ));
        }
        out.flush = Some((side, r));
    } else {
        let rc = centreline_radius(&fit, dmax)?;
        if rc - dmax / 2.0 <= 1e-9 {
            return Err(format!(
                "centreline radius {} leaves no throat on the {} end (its radius is {}) - use a centreline radius over {}",
                shop_inches(rc),
                shop_inches(dmax),
                shop_inches(dmax / 2.0),
                shop_inches(dmax / 2.0)
            ));
        }
        out.rc = rc;
    }
    Ok(out)
}

fn reducing_chain(pr: &Reducing) -> Res<Chain> {
    let (n, theta) = (pr.pieces, radians(pr.angle));
    let (p, phis) = match &pr.flush {
        None => bend_nodes(n, theta, pr.rc)?,
        Some((side, r)) => {
            let sgn = if side == "throat" { 1.0 } else { -1.0 };
            flush_nodes(n, theta, r + sgn * pr.d_a / 2.0, r + sgn * pr.d_b / 2.0)?
        }
    };
    let dims = phis.iter().map(|phi| Dim::Dia(pr.d_a + (pr.d_b - pr.d_a) * phi / theta)).collect();
    Chain::new(p, dims)
}

fn gore_name(g: usize, n: usize) -> String {
    if g == 0 || g == n - 1 { format!("END GORE {}", g + 1) } else { format!("MID GORE {}", g + 1) }
}

/// Every gore laid flat and cut, the gores' strips.
fn gore_blanks(chain: &Chain, e: &Ends, lap: f64, seam_psi: f64, std: &Standards) -> Res<(Vec<Blank>, Vec<Strip>)> {
    let (aa, ab) = e.allows();
    let n = chain.n;
    let strips = (0..n).map(|g| gore_strip(chain, g, seam_psi, std)).collect::<Res<Vec<Strip>>>()?;
    let mut blanks = Vec::new();
    for (g, st) in strips.iter().enumerate() {
        let mut b = strip_to_blank(
            st,
            &gore_name(g, n),
            e.sa,
            e.sb,
            if g == 0 { aa } else { 0.0 },
            if g == n - 1 { ab } else { lap },
            g == 0 && truthy(e.ea.get("nick")),
            g == n - 1 && truthy(e.eb.get("nick")),
            e.nick,
        )?;
        b.set("piece", if g == 0 || g == n - 1 { "END_GORE" } else { "MID_GORE" });
        b.set("gore_index", g);
        blanks.push(b);
    }
    Ok((blanks, strips))
}

fn reducing(item: &Item, std: &Standards, flush: bool, label: &str, pattern: &str) -> Res<PatternResult> {
    let pr = reducing_params(item, flush)?;
    let chain = reducing_chain(&pr)?;
    let e = ends_and_seam(item, std)?;
    let (blanks, strips) = gore_blanks(&chain, &e, pr.lap, 0.0, std)?;
    let n = chain.n;
    let gaps: Vec<f64> = (0..n - 1).map(|j| joint_gap(&strips[j], &strips[j + 1])).collect();
    check_clean(&blanks, label, "use fewer pieces, a larger radius or a smaller size change")?;
    let u_deg = pr.angle / (2 * n - 2) as f64;
    let gmax = gaps.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut notes = vec![
        format!(
            "{label}: {}\" to {}\" dia, turn {} deg, {n} gores (joint angle u = {u_deg:.4} deg = angle / (2 x pieces - 2)).",
            fmt_g(pr.d_a),
            fmt_g(pr.d_b),
            fmt_g(pr.angle)
        ),
        "Each gore is a frustum (right cone about its own axis) cut by its two mitre planes and laid flat in true 3D lengths; diameters step from end A to end B in proportion to the turn.".into(),
        format!("Joint gap between neighbouring frustums: {gmax:.4}\" (0 would be one shared ellipse)."),
        format!("Seam {}; ends {} / {}; stagger the seams by turning alternate gores.", e.label(), e.ea_key, e.eb_key),
    ];
    match &pr.flush {
        None => notes.push(format!(
            "Centreline radius {}\" (throat {}\" at the larger end); gore law: an element a distance r from the bend axis is r tan u long on an end gore and 2 r tan u on a middle gore, r taken at the gore's own radius.",
            fmt_g(pr.rc),
            fmt_g(pr.rc - pr.dmax / 2.0)
        )),
        Some((side, r)) => {
            let shift = (pr.d_a - pr.d_b) / 2.0;
            notes.push(format!(
                "{} FLUSH: the {side} is {}\" from the bend axis at BOTH connector planes, so the outlet axis sits {}\" {} where the concentric reducing bend would put it (the 'offset').",
                side.to_uppercase(),
                fmt_g(*r),
                fmt_g(shift.abs()),
                if (shift > 0.0) == (side == "throat") { "inside" } else { "outside" }
            ));
            notes.push("Construction (flush_nodes): the segment directions are the gore-law ones (the inlet direction turned by 2u at every joint); the middle segments are the concentric ones on the mean radius, and the two END segments absorb the axis drift, so both end gores stay square to the inlet and outlet directions.".into());
        }
    }
    let mut warns = vec!["FIRST ARTICLE: no reference cut part exists for a reducing gored elbow. The development is exact for each frustum; the diameter schedule, joint lap and seam placement are shop choices - verify.".to_string()];
    let jw = joint_gap_warn(std);
    if gmax > jw {
        warns.push(format!(
            "VERIFY: neighbouring gores meet {gmax:.3}\" apart at a joint (over {}\") - the two frustums' mitre ellipses do not coincide at this reduction; fit-up needs a first article, or use more pieces / a smaller change per gore.",
            fmt_g(jw)
        ));
    }
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = label.into();
    Ok(res)
}

/// A round gored elbow whose diameter changes gore by gore (frustum gores).
pub fn build_reducing_gore_elbow(item: &Item, std: &Standards) -> Res<PatternResult> {
    reducing(item, std, false, "Reducing gored elbow", "reducing_gore_elbow")
}

/// A reducing gored elbow that keeps its throat (or heel) flush, so its axis offsets.
pub fn build_offset_reducing_bend(item: &Item, std: &Standards) -> Res<PatternResult> {
    reducing(item, std, true, "Offset reducing bend", "offset_reducing_bend")
}

// ---------------------------------------------------------------------------------
// the reducing oval elbow (lofted gores)
// ---------------------------------------------------------------------------------

/// A flat-oval elbow that changes size: each gore a ruled loft between the ovals laid in
/// its two mitre planes, triangulated.
/// The reducing oval elbow's chain and sizes.
struct OvalRed {
    chain: Chain,
    hard: bool,
    angle: f64,
    lap: f64,
    w_a: f64,
    d_a: f64,
    w_b: f64,
    d_b: f64,
    rc: f64,
}

fn oval_reducing_chain(item: &Item) -> Res<OvalRed> {
    let fit = fit_of(item);
    let w_a = number(item.get("width"), "width (end A, in the turn plane)", None, gt(0.0), "")?;
    let d_a = number(item.get("depth"), "depth (end A, between the cheeks)", None, gt(0.0), "")?;
    let w_b = number(first(&[item.get("width2"), fit.get("width2")]), "width2 (end B, in the turn plane)", None, gt(0.0), "")?;
    let d_b = number(first(&[item.get("depth2"), fit.get("depth2")]), "depth2 (end B, between the cheeks)", None, gt(0.0), "")?;
    let (hard_a, hard_b) = (w_a > d_a, w_b > d_b);
    for (nm, w, d) in [("end A", w_a, d_a), ("end B", w_b, d_b)] {
        if (w - d).abs() < 1e-9 {
            return Err(format!("{nm} is {} x {} - a round, not a flat oval; use a round-to-oval fitting", shop_inches(w), shop_inches(d)));
        }
    }
    if hard_a != hard_b {
        return Err(format!(
            "end A is {} x {} and end B {} x {} - one is hard way and the other easy way; an oval elbow cannot turn its flats from the cheeks to the throat and heel, give both ends the same way",
            shop_inches(w_a),
            shop_inches(d_a),
            shop_inches(w_b),
            shop_inches(d_b)
        ));
    }
    if (w_a - w_b).abs() < 1e-9 && (d_a - d_b).abs() < 1e-9 {
        return Err("both ends are the same size - that is an oval elbow, not a reducing one; use the Oval elbow fitting".into());
    }
    let (angle, pieces) = angle_pieces(&fit)?;
    let wmax = w_a.max(w_b);
    let rc = centreline_radius(&fit, wmax)?;
    if rc - wmax / 2.0 <= 1e-9 {
        return Err(format!(
            "centreline radius {} leaves no throat on the {} end - use a centreline radius over {}",
            shop_inches(rc),
            shop_inches(wmax),
            shop_inches(wmax / 2.0)
        ));
    }
    let lap = number(fit.get("lap"), "lap", Some(0.0), ge(0.0), "a joint lap cannot be negative")?;
    let hard = hard_a;
    let theta = radians(angle);
    let (p, phis) = bend_nodes(pieces, theta, rc)?;
    let dims = phis
        .iter()
        .map(|phi| {
            let t = phi / theta;
            Dim::Oval(w_a + (w_b - w_a) * t, d_a + (d_b - d_a) * t)
        })
        .collect();
    let chain = Chain::new(p, dims)?;
    Ok(OvalRed { chain, hard, angle, lap, w_a, d_a, w_b, d_b, rc })
}

pub fn build_reducing_oval_elbow(item: &Item, std: &Standards) -> Res<PatternResult> {
    let OvalRed { chain, hard, angle, lap, w_a, d_a, w_b, d_b, rc } = oval_reducing_chain(item)?;
    let mut it = item.clone();
    it.insert("seam".into(), Value::from(word(item, "seam", "grooved")));
    let e = ends_and_seam(&it, std)?;
    let n = chain.n;
    let psi = if hard { THREE_QUARTER } else { PI };
    let (blanks, strips) = gore_blanks(&chain, &e, lap, psi, std)?;
    check_clean(&blanks, "Reducing oval elbow", "use fewer pieces, a larger radius or a smaller size change")?;
    let u_deg = angle / (2 * n - 2) as f64;
    let way = if hard { "hard way" } else { "easy way" };
    let mut notes = vec![
        format!(
            "Reducing flat-oval elbow ({way}): {}x{} to {}x{}, turn {} deg, {n} gores (u = {u_deg:.4} deg), centreline radius {}\".",
            fmt_g(w_a),
            fmt_g(d_a),
            fmt_g(w_b),
            fmt_g(d_b),
            fmt_g(angle),
            fmt_g(rc)
        ),
        "Each gore is a ruled loft between the oval at its first node and the oval at its last, each laid in its mitre plane (square at the two connector planes, so the connector sizes are exactly as typed); the sizes between are interpolated in proportion to the turn.".into(),
        format!("Seam {} on the {} flat; ends {} / {}.", e.label(), if hard { "cheek" } else { "throat" }, e.ea_key, e.eb_key),
    ];
    // the strip that misses most (the first of them on a tie)
    let mut worst = &strips[0];
    for s in &strips[1..] {
        if s.max_error > worst.max_error {
            worst = s;
        }
    }
    let mut warns = vec!["FIRST ARTICLE: no reference cut part exists for a reducing flat-oval elbow. The 3D body is exact; the gores are laid flat by triangulation (see the note on how far they are from developable) - verify the fit-up.".to_string()];
    if let Some(nd) = nondevelopable_note(worst.max_error, "Reducing oval gore", 0.005) {
        notes.push(nd.clone());
        warns.push(format!("VERIFY: {}", nd.split(" (normal").next().unwrap_or(&nd)));
    }
    let mut res = PatternResult::new("reducing_oval_elbow");
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = "Reducing oval elbow".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// offsets: two gored elbows back to back
// ---------------------------------------------------------------------------------

/// Python's `%.<p>g`.
fn py_g(v: f64, p: usize) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let sci = format!("{v:.*e}", p - 1);
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if exp < -4 || exp >= p as i32 {
        let m = if mant.contains('.') { mant.trim_end_matches('0').trim_end_matches('.') } else { mant };
        return format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let s = format!("{v:.*}", (p as i32 - 1 - exp).max(0) as usize);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// The S-bend solved: centreline radius, turn (radians and degrees), offset and run.
struct OffsetGeo {
    rc: f64,
    theta: f64,
    angle: f64,
    offset: f64,
    run: f64,
}

/// Two elbows of one turn and centreline radius with `straight` between them: give the
/// offset or the radius, and the angle or the run.
fn offset_geometry(offset: Option<&Value>, radius: Option<&Value>, angle: Option<&Value>, run: Option<&Value>, s: f64, cl_radius_min: f64) -> Res<OffsetGeo> {
    let have = |v: Option<&Value>| !blank_v(v);
    if have(radius) && have(offset) {
        return Err("give the offset OR the radius, not both - the radius follows from the offset and the angle (or the offset from the radius)".into());
    }
    if have(angle) && have(run) {
        return Err("give the angle OR the run, not both".into());
    }
    if have(run) && !have(offset) {
        return Err("a run needs the offset too - the angle follows from the two".into());
    }
    if !have(radius) && !have(offset) {
        return Err("offset is needed (or the centreline radius) - type how far the axis steps over".into());
    }
    let quarter = radians(90.0);
    let (th, ang, mut off);
    if have(run) {
        let runv = number(run, "run", None, gt(0.0), "type how far the offset runs along the duct")?;
        let o = number(offset, "offset", None, gt(0.0), "type the offset")?;
        if runv <= o - s + 1e-9 && s < o {
            return Err(format!(
                "a run of {} cannot step {} over with a {} straight - make the run longer than {}",
                shop_inches(runv),
                shop_inches(o),
                shop_inches(s),
                shop_inches(o - s)
            ));
        }
        let f = |t: f64| (o - s * t.sin()) / (t / 2.0).tan() + s * t.cos();
        let (mut lo, mut hi) = (1e-6, quarter);
        if f(hi) > runv {
            return Err(format!("a run of {} is too short for an offset of {} (it would need a turn of more than 90 degrees) - lengthen the run", shop_inches(runv), shop_inches(o)));
        }
        for _ in 0..200 {
            let mid = (lo + hi) / 2.0;
            if f(mid) > runv {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        th = (lo + hi) / 2.0;
        ang = degrees(th);
        off = o;
    } else {
        ang = number(angle, "angle", Some(45.0), Lim { gt: Some(0.0), le: Some(90.0), ..Default::default() }, "an offset elbow turns more than 0 and at most 90 degrees")?;
        th = radians(ang);
        off = 0.0;
    }
    let rc;
    if have(radius) {
        rc = number(radius, "radius (centreline)", None, gt(0.0), "type the centreline radius")?;
        off = 2.0 * rc * (1.0 - th.cos()) + s * th.sin();
    } else if have(run) {
        rc = (off - s * th.sin()) / (2.0 * (1.0 - th.cos()));
    } else {
        off = number(offset, "offset", None, gt(0.0), "type the offset")?;
        rc = (off - s * th.sin()) / (2.0 * (1.0 - th.cos()));
    }
    if rc <= 0.0 {
        return Err(format!(
            "offset {} at {} degrees is all taken by the {} straight - shorten the straight or raise the offset",
            shop_inches(off),
            fmt_g(ang),
            shop_inches(s)
        ));
    }
    if rc <= cl_radius_min + 1e-9 {
        return Err(format!(
            "offset {} at {} degrees with a {} straight needs a centreline radius of {}, which is less than the duct's own radius {} (no throat) - raise the offset, use a smaller angle, or shorten the straight",
            shop_inches(off),
            fmt_g(ang),
            shop_inches(s),
            shop_inches(rc),
            shop_inches(cl_radius_min)
        ));
    }
    Ok(OffsetGeo { rc, theta: th, angle: ang, offset: off, run: 2.0 * rc * th.sin() + s * th.cos() })
}

fn straight_blank(s: &Section, length: f64, sa: f64, sb: f64) -> Res<Blank> {
    let p = s.perimeter;
    let pts = if sa != 0.0 || sb != 0.0 { [(-sa, 0.0), (p + sb, 0.0), (p + sb, length), (-sa, length)] } else { [(0.0, 0.0), (p, 0.0), (p, length), (0.0, length)] };
    let pts: Vec<P2> = pts.iter().rev().map(|(x, y)| (x + sa, *y)).collect();
    let mut b = Blank::new("STRAIGHT", closed_path(&pts)?);
    b.set("piece", "STRAIGHT");
    b.set_f64("girth", p);
    b.set_f64("length", length);
    b.set("girth_class", "BODY");
    b.set("girth_axis", "x");
    Ok(b)
}

/// Two gored elbows of section `s` back to back (opposite hand), with an optional
/// straight between them.
fn offset_build(item: &Item, std: &Standards, s: &Section, radial: f64, pattern: &str, label: &str, what: &str, way: &str) -> Res<PatternResult> {
    use crate::patterns::flat_oval::{GoreSpec, gore_set};
    let fit = fit_of(item);
    let straight = number(fit.get("straight"), "straight", Some(0.0), ge(0.0), "a straight cannot be negative")?;
    let geo = offset_geometry(fit.get("offset"), fit.get("radius"), fit.get("angle"), fit.get("run"), straight, radial)?;
    let given = first(&[fit.get("pieces")]).cloned();
    let pieces = given.unwrap_or_else(|| Value::from(default_pieces(geo.angle)));
    let pieces = whole(Some(&pieces), "pieces", Lim { ge: Some(2.0), le: Some(24.0), ..Default::default() }, "2 pieces per elbow is a single mitre (a mitred offset)")? as usize;
    let lap = number(fit.get("lap"), "lap", Some(0.0), ge(0.0), "a joint lap cannot be negative")?;
    let n_split = number(fit.get("girth_pieces"), "girth_pieces", Some(1.0), ge(1.0), "")?.trunc() as usize;
    let n_split = n_split.max(1);
    let e = ends_and_seam(item, std)?;
    let (aa, ab) = e.allows();
    let sblank = if straight > 1e-12 { Some(straight_blank(s, straight, e.sa, e.sb)?) } else { None };
    let spec = |end_a: f64, end_b: f64, nick_a: bool, nick_b: bool, name: &str| GoreSpec {
        rc: geo.rc,
        angle_deg: geo.angle,
        pieces,
        seam_a: e.sa,
        seam_b: e.sb,
        end_a,
        end_b,
        straight_a: 0.0,
        straight_b: 0.0,
        lap,
        nick_a,
        nick_b,
        nick_depth: e.nick,
        name: name.into(),
        tol: 0.002,
        girth_pieces: n_split,
    };
    let (mut b1, div) = gore_set(s, (1.0, 0.0), &spec(aa, 0.0, truthy(e.ea.get("nick")) && aa <= 0.0, false, "E1"))?;
    let (mut b2, _) = gore_set(s, (1.0, 0.0), &spec(0.0, ab, false, truthy(e.eb.get("nick")) && ab <= 0.0, "E2"))?;
    for b in b1.iter_mut() {
        b.name = b.name.replace("E1", "ELBOW 1");
        b.set("elbow", 1);
    }
    for b in b2.iter_mut() {
        b.name = b.name.replace("E2", "ELBOW 2");
        b.set("elbow", 2);
    }
    let mut blanks = b1;
    blanks.extend(sblank);
    blanks.extend(b2);
    check_clean(&blanks, label, "use fewer pieces, a larger offset or a smaller duct")?;
    let u_deg = geo.angle / (2 * pieces - 2) as f64;
    let mut notes = vec![
        format!(
            "{label}: {what}, two {pieces}-piece elbows of {} deg back to back, centreline radius {:.4}\", offset {:.4}\", run {:.4}\"{}{}",
            py_g(geo.angle, 4),
            geo.rc,
            geo.offset,
            geo.run,
            if straight != 0.0 { format!(", {}\" straight between", fmt_g(straight)) } else { String::new() },
            if pieces == 2 { " - a MITRED offset (single miter per elbow)." } else { "." }
        ),
        format!("Each elbow: divisions {div}, unit angle {u_deg:.4} deg; elbow 2 is elbow 1 turned over (opposite hand, same gores) - alternate the seams as for any gored elbow."),
        "offset = 2 Rc (1 - cos a) + straight sin a; run = 2 Rc sin a + straight cos a.".into(),
    ];
    if !way.is_empty() {
        notes.push(way.into());
    }
    let mut warns = vec!["FIRST ARTICLE: no reference cut part exists for a gored offset. Gore geometry is exact (the gore law); joint lap and seam placement are shop choices - verify.".to_string()];
    if n_split > 1 {
        warns.push(format!("{n_split}-piece gores: seams as for the single elbow."));
    }
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = label.into();
    Ok(res)
}

/// Two round gored elbows back to back (+ a straight): the gored offset.
pub fn build_gored_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    let fit = fit_of(item);
    let dia = number(first(&[fit.get("dia"), item.get("dia"), item.get("diameter")]), "dia", None, gt(0.0), "type the duct diameter")?;
    let s = Section::round(dia, THREE_QUARTER, std)?;
    offset_build(item, std, &s, dia / 2.0, "gored_offset", "Gored offset", &format!("{}\" round", fmt_g(dia)), "")
}

/// Two flat-oval gored elbows back to back, hard way or easy way.
pub fn build_oval_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    let fit = fit_of(item);
    let w0 = number(item.get("width"), "width", None, gt(0.0), "")?;
    let d0 = number(item.get("depth"), "depth", None, gt(0.0), "")?;
    if (w0 - d0).abs() < 1e-9 {
        return Err(format!("width and depth are both {} - that is a round; use the Gored offset fitting", shop_inches(w0)));
    }
    let (major, minor) = (w0.max(d0), w0.min(d0));
    let pick = |k: &str, d: &str| if truthy(first(&[fit.get(k)])) { py_str(&fit[k]) } else { d.to_string() };
    let way = pick("way", if w0 > d0 { "hard" } else { "easy" }).trim().to_lowercase();
    if way != "hard" && way != "easy" {
        return Err(format!("way {} is not a way - choose hard or easy", py_repr(&Value::String(way))));
    }
    let hard = way == "hard";
    let (w_in, d_ch) = if hard { (major, minor) } else { (minor, major) };
    let seam_at = pick("seam_at", if hard { "cheek" } else { "throat" }).to_lowercase();
    let psi = match seam_at.as_str() {
        "cheek" => THREE_QUARTER,
        "throat" => PI,
        "heel" => 0.0,
        _ => return Err("seam_at must be cheek, throat or heel".into()),
    };
    let s = Section::flat_oval(w_in, d_ch, Some(psi), std)?;
    let desc = if hard { "HARD way (major axis in the turn plane: round throat and heel, flat cheeks)" } else { "EASY way (minor axis in the turn plane: flat throat and heel)" };
    offset_build(
        item,
        std,
        &s,
        w_in / 2.0,
        "oval_offset",
        "Oval offset",
        &format!("flat oval {}x{} ({way} way)", fmt_g(w_in), fmt_g(d_ch)),
        &format!("Flat oval {} in the turn plane x {} between the cheeks - {desc}.", fmt_g(w_in), fmt_g(d_ch)),
    )
}

// ---------------------------------------------------------------------------------
// thin wrappers: the offset round-to-oval and the offset oval reducer
// ---------------------------------------------------------------------------------

type Builder = fn(&Item, &Standards) -> Res<PatternResult>;

/// The item with its offsets read and the sizes the fit gives filled in.
fn wrap_item(item: &Item) -> Res<(Item, f64, f64)> {
    let fit = fit_of(item);
    let ox = number(first(&[item.get("offset_x"), fit.get("offset_x")]), "offset_x", Some(0.0), Lim::default(), "type the offset along the width")?;
    let oy = number(first(&[item.get("offset_y"), fit.get("offset_y")]), "offset_y", Some(0.0), Lim::default(), "type the offset along the depth")?;
    let mut out = item.clone();
    for k in ["width2", "depth2", "length"] {
        if blank_v(out.get(k)) && !blank_v(fit.get(k)) {
            out.insert(k.into(), fit[k].clone());
        }
    }
    out.insert("offset_x".into(), crate::job::num_value(ox));
    out.insert("offset_y".into(), crate::job::num_value(oy));
    Ok((out, ox, oy))
}

fn folds(res: &PatternResult) -> bool {
    res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
}

/// A transition too short for its change in size folds back over an end: refused by
/// name with the shortest length (1/16") that cuts clean.
fn refuse_if_folded(res: &PatternResult, f: Builder, it: &Item, std: &Standards, label: &str) -> Res<()> {
    if !folds(res) {
        return Ok(());
    }
    let lh = it.get("length").filter(|v| truthy(Some(v))).map_or(Ok(0.0), py_float)?;
    let fit = fit_of(it);
    let sizes: Vec<f64> = [it.get("width"), it.get("depth"), it.get("width2"), it.get("depth2"), fit.get("dia")].iter().filter_map(|v| v.filter(|v| v.is_number()).and_then(Value::as_f64)).collect();
    let hi = lh + 24.0f64.max(4.0 * if sizes.is_empty() { 24.0 } else { sizes.iter().copied().fold(f64::NEG_INFINITY, f64::max) });
    let ok = |v: f64| {
        let mut t = it.clone();
        t.insert("length".into(), crate::job::num_value(v));
        f(&t, std).is_ok_and(|r| !folds(&r))
    };
    let mut need = None;
    if ok(hi) {
        let (mut bad, mut good) = (lh, hi);
        while good - bad > 1.0 / 16.0 {
            let mid = (bad + good) / 2.0;
            if ok(mid) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        let mut n = (good * 16.0 - 1e-9).ceil() / 16.0;
        need = Some(n);
        while !(0..5).all(|k| ok(n + k as f64 / 16.0)) {
            n += 1.0 / 16.0;
            need = Some(n);
            if n > hi {
                need = None;
                break;
            }
        }
    }
    let mut msg = format!("{label}: at {} long the change in size between the two ends is too abrupt - the flat piece folds back over itself at an end", shop_inches(lh));
    match need {
        Some(n) => msg += &format!("; the shortest it develops clean is {} - make the length at least that", shop_inches(n)),
        None => msg += "; make it longer or make the two ends closer in size",
    }
    Err(msg)
}

/// The oval-to-round transition with its round end offset (`offset_x` / `offset_y`).
pub fn build_round_to_oval_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    use crate::patterns::reducers::oval_to_round;
    let (it, ox, oy) = wrap_item(item)?;
    let mut res = oval_to_round(&it, std)?;
    refuse_if_folded(&res, oval_to_round, &it, std, "Round to oval offset")?;
    res.pattern = "round_to_oval_offset".into();
    res.notes.insert(
        0,
        format!(
            "Offset oval-to-round: round centre {}\" along the width, {}\" along the depth off the oval's centre (reducers.oval_to_round, concentric when both are 0).",
            fmt_g(ox),
            fmt_g(oy)
        ),
    );
    res.kind = "Round to oval offset".into();
    Ok(res)
}

/// The oval reducer with end B's centre offset (`offset_x` / `offset_y`).
pub fn build_oval_reducer_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    use crate::patterns::reducers::oval_reducer;
    let (it, ox, oy) = wrap_item(item)?;
    let mut res = oval_reducer(&it, std)?;
    refuse_if_folded(&res, oval_reducer, &it, std, "Oval reducer offset")?;
    res.pattern = "oval_reducer_offset".into();
    res.notes.insert(0, format!("Offset oval reducer: end B centre {}\" along the width, {}\" along the depth off end A's centre (reducers.oval_reducer).", fmt_g(ox), fmt_g(oy)));
    res.kind = "Oval reducer offset".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

/// The S-bend's centreline: elbow 1 turns +theta about +z, the straight, elbow 2 the
/// point reflection of elbow 1 through the straight's middle.
fn offset_nodes(n: usize, theta: f64, rc: f64, straight: f64) -> Res<Vec<P3>> {
    let (p1, _) = bend_nodes(n, theta, rc)?;
    let rot = |p: P3, a: f64| {
        let (c, s) = (a.cos(), a.sin());
        (p.0 * c - p.1 * s, p.0 * s + p.1 * c, 0.0)
    };
    let p1: Vec<P3> = p1.iter().map(|p| rot(*p, -radians(90.0))).collect();
    let o = p1[0];
    let p1: Vec<P3> = p1.iter().map(|p| (p.0 - o.0, p.1 - o.1, 0.0)).collect();
    let j1 = p1[p1.len() - 1];
    let j2 = (j1.0 + theta.cos() * straight, j1.1 + theta.sin() * straight, 0.0);
    let (cx, cy) = ((j1.0 + j2.0) / 2.0, (j1.1 + j2.1) / 2.0);
    let refl: Vec<P3> = p1.iter().rev().map(|p| (2.0 * cx - p.0, 2.0 * cy - p.1, 0.0)).collect();
    let mut nodes = p1;
    nodes.extend(if straight > 1e-12 { &refl[..] } else { &refl[1..] });
    Ok(nodes)
}

fn mesh_chain(chain: &Chain, prism: bool, names: &[String], seam_psi: f64, std: &Standards) -> Res<crate::mesh3d::B> {
    let mut bld = crate::mesh3d::B::default();
    for (g, name) in names.iter().enumerate().take(chain.n) {
        let st = gore_strip_with(chain, g, prism, 7.5, 2.0, seam_psi, std)?;
        let rul = &st.src;
        for i in 0..rul.len() - 1 {
            let ((a0, b0), (a1, b1)) = (rul[i], rul[i + 1]);
            let mut pts = [a0, a1, b1, b0];
            let cen = (py_sum(pts.iter().map(|p| p.0)) / 4.0, py_sum(pts.iter().map(|p| p.1)) / 4.0, py_sum(pts.iter().map(|p| p.2)) / 4.0);
            let nn = add(cross(sub(a1, a0), sub(b0, a0)), cross(sub(b1, a1), sub(b0, a1)));
            let s = dot(sub(cen, chain.p[g]), chain.t[g]);
            let out = sub(cen, add(chain.p[g], mul(chain.t[g], s)));
            if dot(nn, out) < 0.0 {
                pts = [a0, b0, b1, a1];
            }
            if dot(nn, nn).sqrt() < 1e-14 {
                continue;
            }
            bld.add_quad(pts[0], pts[1], pts[2], pts[3], name);
        }
    }
    Ok(bld)
}

fn offset_names(pieces: usize, straight: f64) -> Vec<String> {
    let e = |k: usize| (0..pieces).map(move |g| format!("ELBOW {k} {} {}", if g == 0 || g == pieces - 1 { "END" } else { "MID" }, g + 1));
    let mut v: Vec<String> = e(1).collect();
    if straight > 1e-12 {
        v.push("STRAIGHT".into());
    }
    v.extend(e(2));
    v
}

/// A second-batch gore type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    use crate::mesh3d::{KIND_TRUE, f};
    use serde_json::json;
    let first_article = || json!(["FIRST ARTICLE: not checked against a cut part."]);
    let names = |n: usize| (0..n).map(|g| gore_name(g, n)).collect::<Vec<_>>();
    Some(match typ {
        "reducing_gore_elbow" | "offset_reducing_bend" => (|| {
            let flush = typ == "offset_reducing_bend";
            let pr = reducing_params(item, flush)?;
            let chain = reducing_chain(&pr)?;
            let bld = mesh_chain(&chain, false, &names(chain.n), 0.0, std)?;
            let mut meta = vec![("angle_deg", f(pr.angle)), ("pieces", json!(chain.n))];
            if let Some((side, _)) = &pr.flush {
                meta.push(("flush", json!(side)));
            }
            meta.extend([("dia_a", f(pr.d_a)), ("dia_b", f(pr.d_b)), ("warnings", first_article())]);
            Ok(bld.mesh(typ, KIND_TRUE, meta))
        })(),
        "reducing_oval_elbow" => (|| {
            let r = oval_reducing_chain(item)?;
            let bld = mesh_chain(&r.chain, false, &names(r.chain.n), if r.hard { THREE_QUARTER } else { PI }, std)?;
            Ok(bld.mesh(typ, KIND_TRUE, vec![("angle_deg", f(r.angle)), ("pieces", json!(r.chain.n)), ("warnings", first_article())]))
        })(),
        "gored_offset" | "oval_offset" => (|| {
            let fit = fit_of(item);
            let (dim, cl, psi) = if typ == "gored_offset" {
                let dia = number(first(&[fit.get("dia"), item.get("dia"), item.get("diameter")]), "dia", None, gt(0.0), "type the duct diameter")?;
                (Dim::Dia(dia), dia / 2.0, 0.0)
            } else {
                let w0 = number(item.get("width"), "width", None, gt(0.0), "")?;
                let d0 = number(item.get("depth"), "depth", None, gt(0.0), "")?;
                let (major, minor) = (w0.max(d0), w0.min(d0));
                let way = match first(&[fit.get("way")]).filter(|v| truthy(Some(v))) {
                    Some(v) => py_str(v),
                    None => (if w0 > d0 { "hard" } else { "easy" }).to_string(),
                }
                .trim()
                .to_lowercase();
                let (w_in, d_ch) = if way == "hard" { (major, minor) } else { (minor, major) };
                (Dim::Oval(w_in, d_ch), w_in / 2.0, if way == "hard" { THREE_QUARTER } else { PI })
            };
            let straight = number(fit.get("straight"), "straight", Some(0.0), ge(0.0), "")?;
            let angle = if blank_v(fit.get("angle")) { None } else { fit.get("angle") };
            let geo = offset_geometry(fit.get("offset"), fit.get("radius"), angle, fit.get("run"), straight, cl)?;
            let pieces = match first(&[fit.get("pieces")]) {
                None => default_pieces(geo.angle),
                Some(v) => whole(Some(v), "pieces", ge(2.0), "")?,
            } as usize;
            let nodes = offset_nodes(pieces, geo.theta, geo.rc, straight)?;
            let chain = Chain::new(nodes.clone(), vec![dim; nodes.len()])?;
            let bld = mesh_chain(&chain, typ == "oval_offset", &offset_names(pieces, straight), psi, std)?;
            Ok(bld.mesh(typ, KIND_TRUE, vec![("offset", f(geo.offset)), ("run", f(geo.run)), ("angle_deg", f(geo.angle)), ("warnings", first_article())]))
        })(),
        "round_to_oval_offset" | "oval_reducer_offset" => (|| {
            let (it, _, _) = wrap_item(item)?;
            let mut m = crate::mesh3d::mesh_ruled(&it, if typ == "round_to_oval_offset" { "oval_to_round" } else { "oval_reducer" })?;
            m.typ = typ.into();
            Ok(m)
        })(),
        _ => return None,
    })
}
