//! Branch fittings on round and flat-oval mains - tee (90), lateral (any angle), cross,
//! offset tee, round or flat-oval branch - and the intersection engine they share.
//!
//! The geometry is the parallel-line development, closed form per element: the main's
//! axis runs along z, its section in the (u, v) plane, the branch leaving through +u.
//! The branch axis b = (sin a, 0, cos a) through (0, e, z0) (a = the angle between the
//! axes, e = the sideways offset). A branch element at girth g meets the main where
//! v = Y = e + q(g); the main's +u boundary there is X(Y), so the element's length from
//! the reference plane is t = (X - p cos a) / sin a and it lands on the main at
//! z = z0 - p sin a + t cos a.
//!
//! Pieces: the MAIN (rolled, seam opposite the branch, the branch hole(s) cut in its
//! flat) and the BRANCH (rolled, the saddle cut on one end plus the attach flange that
//! is swedged out onto the main, the open connector end on the other). The flange, the
//! branch's straight past its saddle and the main's margin past the hole are standards
//! keys (`round_branch.*`). Past the table the main and each branch are cut as N-piece
//! wraps, the main's seams turned clear of the holes. Every result is first article.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::Path;
use crate::job::{Item, JobError, fit_params, fmt_g, item_str};
use crate::patterns::flat_oval::oval_positions_clear;
use crate::patterns::girth::{best_theta, cut_periodic, equal_positions, girth_mark, piece_meta, piece_widths, requested_pieces, split_warning};
use crate::patterns::reducers::fnum;
use crate::patterns::ruled::{P3, Ruling, StripEdges, closed_path, fixed_runs, polyline_length, simplify, strip_outline, unfold};
use crate::patterns::sections::{Kind, OVAL_SEAM_DEFAULT, P2, Section};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Standards, as_f64, num, text};
use serde_json::{Map, Value};
use std::f64::consts::PI;

/// The `round_branch.*` numbers (attach_allow, branch_straight, main_margin, shoe_lead,
/// shoe_height, collar_lap), each falling back to the neutral file's own.
pub struct RbStd {
    pub attach_allow: f64,
    pub branch_straight: f64,
    pub main_margin: f64,
    pub shoe_lead: f64,
    pub shoe_height: f64,
    pub collar_lap: f64,
}

pub fn rb_std(std: &Standards) -> RbStd {
    let b = std.block("round_branch");
    let g = |k: &str, d: f64| b.get(k).filter(|v| v.is_number()).and_then(as_f64).unwrap_or(d);
    RbStd {
        attach_allow: g("attach_allow", 0.625),
        branch_straight: g("branch_straight", 2.0),
        main_margin: g("main_margin", 2.0),
        shoe_lead: g("shoe_lead", 3.0),
        shoe_height: g("shoe_height", 4.0),
        collar_lap: g("collar_lap", 1.0),
    }
}

/// One sample of a branch meeting its main: branch girth g, element length t, the
/// main's girth s and station z, and the 3D point (X, Y, z).
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub g: f64,
    pub t: f64,
    pub s: f64,
    pub z: f64,
    pub x: f64,
    pub y: f64,
}

/// One branch meeting one main (laid with the branch on +u).
pub struct Junction {
    pub main: Section,
    pub branch: Section,
    pub(crate) sa: f64,
    pub(crate) ca: f64,
    pub(crate) e: f64,
    pub(crate) z0: f64,
}

impl Junction {
    pub fn new(main: Section, branch: Section, angle_deg: f64, offset: f64, z0: f64) -> Result<Self, String> {
        let a = angle_deg;
        if !(5.0..=90.0 + 1e-9).contains(&a) {
            return Err(format!("branch angle {} deg must be 5..90 (90 = tee, 45 = lateral)", fmt_g(a)));
        }
        let alpha = a.min(90.0).to_radians();
        let (mut sa, mut ca) = (alpha.sin(), alpha.cos());
        if (a - 90.0).abs() < 1e-9 {
            (sa, ca) = (1.0, 0.0);
        }
        let (vlo, vhi) = main.v_span();
        let (plo, phi) = branch.v_span();
        if offset + plo < vlo - 1e-9 || offset + phi > vhi + 1e-9 {
            let reach = if (offset + phi).abs() > (offset + plo).abs() { offset + phi } else { offset + plo };
            return Err(format!(
                "the {} branch at {}\" offset runs off the {} main (its side reaches {reach:.3}\" from the main's centre, the main only spans {vlo:.3}..{vhi:.3}\")",
                branch.describe(),
                fmt_g(offset),
                main.describe()
            ));
        }
        Ok(Self { main, branch, sa, ca, e: offset, z0 })
    }

    pub fn at(&self, g: f64) -> Result<Sample, String> {
        let (p, q) = self.branch.point(g);
        let y = self.e + q;
        let (x, s) = self.main.hit_max_u(y).ok_or("branch element misses the main")?;
        let t = (x - p * self.ca) / self.sa;
        let z = self.z0 - p * self.sa + t * self.ca;
        Ok(Sample { g, t, s, z, x, y })
    }

    /// Adaptive samples over the branch girth, refined until both the branch cut (g, t)
    /// and the hole (s, z) are within `tol` of their chords; section piece ends are
    /// always samples.
    pub fn sample(&self) -> Result<Vec<Sample>, String> {
        let (tol, n0, max_depth) = (0.002, 96, 12);
        let p = self.branch.perimeter;
        let mut gs: Vec<f64> = (0..n0).map(|i| p * i as f64 / n0 as f64).collect();
        gs.extend(self.branch.pieces.iter().map(|q| q.s0));
        gs.extend(self.branch.pieces.iter().map(|q| q.s1).filter(|s| *s < p));
        gs.sort_by(f64::total_cmp);
        gs.dedup();
        gs.retain(|g| (0.0..p).contains(g));
        gs.push(p);
        let pts: Vec<Sample> = gs.iter().map(|&g| self.at(g)).collect::<Result<_, _>>()?;
        let dev = |a: &Sample, b: &Sample, m: &Sample| {
            let mut worst: f64 = 0.0;
            for ((x0, y0), (x1, y1), (xm, ym)) in [((a.g, a.t), (b.g, b.t), (m.g, m.t)), ((a.s, a.z), (b.s, b.z), (m.s, m.z))] {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let l = crate::geometry::py_hypot(dx, dy);
                let d = if l < 1e-12 { crate::geometry::py_hypot(xm - x0, ym - y0) } else { ((xm - x0) * dy - (ym - y0) * dx).abs() / l };
                worst = worst.max(d);
            }
            worst
        };
        let mut out = vec![pts[0]];
        let mut stack: Vec<(Sample, Sample, usize)> = (0..pts.len() - 1).rev().map(|i| (pts[i], pts[i + 1], 0)).collect();
        while let Some((a, b, depth)) = stack.pop() {
            let m = self.at((a.g + b.g) / 2.0)?;
            if depth < max_depth && dev(&a, &b, &m) > tol {
                stack.push((m, b, depth + 1));
                stack.push((a, m, depth + 1));
            } else {
                out.push(b);
            }
        }
        Ok(out)
    }
}

/// The edges a rolled strip takes: end allowance, seam flaps.
#[derive(Clone, Copy)]
pub struct StripAllow {
    pub seam_a: f64,
    pub seam_b: f64,
}

fn strip_points(bottom_y: f64, w: f64, top: &[P2], e: StripAllow) -> Vec<P2> {
    let mut pts: Vec<P2> = Vec::new();
    if e.seam_a > 0.0 {
        pts.push((-e.seam_a, bottom_y));
    }
    pts.extend([(0.0, bottom_y), (w, bottom_y)]);
    if e.seam_b > 0.0 {
        pts.extend([(w + e.seam_b, bottom_y), (w + e.seam_b, top[top.len() - 1].1)]);
    }
    pts.extend(top.iter().rev().copied());
    if e.seam_a > 0.0 {
        pts.push((-e.seam_a, top[0].1));
    }
    pts
}

/// The saddle line of a branch as a periodic (girth, y) list.
fn branch_top(samples: &[Sample], length_from_axis: f64, attach: f64) -> Vec<P2> {
    samples.iter().map(|s| (s.g, length_from_axis - s.t + attach)).collect()
}

/// The rolled branch: x = girth from its seam, y = distance from the open end toward
/// the main; the saddle cut at y = L - t(g), raised by the attach flange.
pub fn branch_blank(samples: &[Sample], branch: &Section, length_from_axis: f64, attach: f64, end_allow: f64, e: StripAllow, name: &str, meta: Map<String, Value>) -> Result<Blank, String> {
    let p = branch.perimeter;
    let top = branch_top(samples, length_from_axis, attach);
    let tmin = samples.iter().map(|s| length_from_axis - s.t).fold(f64::INFINITY, f64::min);
    if tmin <= 1e-6 {
        return Err(format!("branch length {length_from_axis:.3}\" from the main's axis does not clear the saddle (needs > {:.3}\")", length_from_axis - tmin));
    }
    let mut b = Blank::new(name, closed_path(&strip_points(-end_allow, p, &top, e))?);
    b.meta = meta;
    b.set_f64("girth", p);
    let gt: Vec<P2> = samples.iter().map(|s| (s.g, s.t)).collect();
    b.set_f64("cut_len", polyline_length(&gt));
    b.set_f64("min_straight", tmin);
    b.set_f64("attach_allow", attach);
    b.set_f64("end_allow", end_allow);
    Ok(b)
}

/// The hole a branch cuts in its main, counter-clockwise.
pub fn hole_path(pts: &[P2]) -> Result<Path, String> {
    let path = closed_path(pts)?;
    if path.signed_area() < 0.0 {
        let rev: Vec<P2> = pts.iter().rev().copied().collect();
        return closed_path(&rev);
    }
    Ok(path)
}

fn rect_strip(x0: f64, x1: f64, y0: f64, y1: f64) -> Result<Path, String> {
    closed_path(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// The main: its girth (with seam flaps) by its length (with end allowances), the
/// branch holes cut in it.
pub(crate) fn main_blank(main: &Section, length: f64, holes: Vec<Path>, ends: (f64, f64), e: StripAllow, meta: Map<String, Value>) -> Result<Blank, String> {
    let p = main.perimeter;
    let mut b = Blank::new("MAIN", rect_strip(-e.seam_a, p + e.seam_b, -ends.0, length + ends.1)?);
    b.meta = meta;
    b.holes = holes;
    b.set_f64("girth", p);
    b.set_f64("length", length);
    Ok(b)
}

/// The main cut in `n` pieces round its girth with every hole kept whole on one piece:
/// a round main's seams evenly spaced and turned as far from the holes as they go, a
/// flat oval's on its flats - each at least the attach flange plus the seam clear of
/// every hole.
pub(crate) fn split_main(body: &Blank, main: &Section, n: usize, attach: f64, ends: (f64, f64), e: StripAllow) -> Result<Vec<Blank>, String> {
    let p = main.perimeter;
    let l = body.meta_f64("length").unwrap_or(0.0);
    let keep: Vec<(f64, f64)> = body.holes.iter().map(|h| {
        let bb = h.bbox();
        (bb[0].rem_euclid(p), bb[2].rem_euclid(p))
    }).collect();
    let clear = attach + e.seam_a.max(e.seam_b);
    let seams = if main.kind == Kind::FlatOval {
        oval_positions_clear(main, n, e.seam_a.max(e.seam_b), &keep, clear).map_err(|m| format!("MAIN: {m}"))?
    } else {
        let (th, got) = best_theta(p, n, &keep, 0.0, 2880);
        if got < clear - 1e-9 {
            return Err(format!(
                "MAIN: {n} equal pieces cannot keep every seam {}\" (attach flange + seam) clear of the branch hole - the best layout clears it by {:.3}\"",
                fmt_g(clear),
                got.max(0.0)
            ));
        }
        equal_positions(p, n, th)
    };
    let mut out = Vec::new();
    for (k, w) in piece_widths(p, &seams).into_iter().enumerate() {
        let t0 = seams[k];
        let mut mine = Vec::new();
        for (h, &(lo, hi)) in body.holes.iter().zip(&keep) {
            let a = (lo - t0).rem_euclid(p);
            if a + (hi - lo).rem_euclid(p) <= w + 1e-9 {
                mine.push(h.moved(-(lo - a), 0.0));
            }
        }
        let mut b = Blank::new(format!("{} {}", body.name, girth_mark(k + 1, n)), rect_strip(-e.seam_a, w + e.seam_b, -ends.0, l + ends.1)?);
        b.meta = body.meta.clone();
        b.holes = mine;
        piece_meta(&mut b, k + 1, n, t0, t0 + w, p, &seams, e.seam_a, e.seam_b);
        out.push(b);
    }
    if out.iter().map(|b| b.holes.len()).sum::<usize>() != body.holes.len() {
        return Err("MAIN: a seam would cut through a branch hole".into());
    }
    Ok(out)
}

/// A rolled strip with a flat bottom edge and a periodic top curve (a branch's open end
/// and saddle line) cut in `n` equal pieces, seams evenly spaced from its own seam.
pub fn split_strip_blank(blank: &Blank, n: usize, bottom_y: f64, top: &[P2], p: f64, e: StripAllow) -> Result<Vec<Blank>, String> {
    let seams = equal_positions(p, n, 0.0);
    let mut out = Vec::new();
    for (k, w) in piece_widths(p, &seams).into_iter().enumerate() {
        let t0 = seams[k];
        let tp = cut_periodic(top, t0, t0 + w, p)?;
        let mut b = Blank::new(format!("{} {}", blank.name, girth_mark(k + 1, n)), closed_path(&strip_points(bottom_y, w, &tp, e))?);
        b.meta = blank.meta.clone();
        piece_meta(&mut b, k + 1, n, t0, t0 + w, p, &seams, e.seam_a, e.seam_b);
        out.push(b);
    }
    Ok(out)
}

/// Where a branch's seam sits: throat (default), heel or side.
pub(crate) fn branch_seam_psi(word: &str) -> Option<f64> {
    match word {
        "throat" | "crotch" => Some(PI),
        "heel" => Some(0.0),
        "side" => Some(PI / 2.0),
        _ => None,
    }
}

fn obj(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

fn n(v: f64) -> Value {
    crate::job::num_value(v)
}

/// A number field with a default (`_f(v, d) or d` in the Python engine: 0 takes the
/// default too).
fn num_or(v: Option<&Value>, d: f64) -> Result<f64, String> {
    Ok(fnum(v)?.filter(|x| *x != 0.0).unwrap_or(d))
}

fn word(v: Option<&Value>, d: &str) -> String {
    match v {
        None | Some(Value::Null) => d.to_string(),
        Some(Value::String(s)) if s.is_empty() => d.to_string(),
        Some(Value::String(s)) => s.to_lowercase(),
        Some(o) => crate::pipeline::py_str(o).to_lowercase(),
    }
}

fn end_allow(std: &Standards, key: &str) -> Result<f64, String> {
    Ok(num(std.end(key)?, "allow", 0.0))
}

fn item_word<'a>(item: &'a Item, k: &str, d: &'a str) -> &'a str {
    item.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(d)
}

/// The kinds of branch fitting on a round main.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
    Tee,
    Lateral,
    Cross,
}

/// A round tee, lateral or cross: branch `fit_params.dia` on main `fit_params.dia2`.
pub fn round_branch_fitting(item: &Item, std: &Standards, kind: BranchKind) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let gpieces = fit.get("girth_pieces");
    let mut split_notes: Vec<String> = Vec::new();
    let (Some(d_b), Some(d_m)) = (fnum(fit.get("dia"))?.filter(|v| *v > 0.0), fnum(fit.get("dia2"))?.filter(|v| *v > 0.0)) else {
        return Err("round tee needs fit_params.dia (branch) and fit_params.dia2 (main), both positive".into());
    };
    let rb = rb_std(std);
    let mut kind = kind;
    let default_angle = if kind == BranchKind::Lateral { 45.0 } else { 90.0 };
    let angle = num_or(fit.get("angle"), default_angle)?;
    if kind == BranchKind::Tee && angle < 90.0 - 1e-9 {
        kind = BranchKind::Lateral;
    }
    let offset = num_or(fit.get("branch_offset"), 0.0)?;
    let attach = fnum(fit.get("attach"))?.unwrap_or(rb.attach_allow);
    let seam_key = item_word(item, "seam", "grooved");
    let seam = std.seam(seam_key)?;
    let e = StripAllow { seam_a: num(seam, "allow_a", 0.0), seam_b: num(seam, "allow_b", 0.0) };
    let (ea_key, eb_key) = (item_word(item, "end_a", "raw"), item_word(item, "end_b", "raw"));
    let be_key = match fit.get("branch_end") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "raw".into(),
    };
    let (ea, eb, be) = (end_allow(std, ea_key)?, end_allow(std, eb_key)?, end_allow(std, &be_key)?);
    let bseam = word(fit.get("branch_seam"), "throat");
    let Some(bpsi) = branch_seam_psi(&bseam) else {
        return Err(format!("branch_seam '{bseam}': use throat, heel or side"));
    };
    if d_b > d_m + 1e-9 {
        return Err(format!("branch {}\" is larger than the {}\" main - use a reducer on the main or a bullhead", fmt_g(d_b), fmt_g(d_m)));
    }
    let mut branches = vec![(d_b, 0.0)];
    if kind == BranchKind::Cross {
        let d3 = num_or(fit.get("dia3"), d_b)?;
        if d_b.max(d3) >= d_m - 1e-9 {
            return Err("a cross needs both branches smaller than the main (equal branches would cut the main in two)".into());
        }
        branches.push((d3, PI));
    }
    let main_seam_psi = if kind != BranchKind::Cross { PI } else { PI / 2.0 };
    let main = Section::round(d_m, main_seam_psi, std)?;
    let p = main.perimeter;
    let mut juncs = Vec::new();
    for &(db, rot) in &branches {
        let mrot = Section::round(d_m, PI, std)?;
        let j = Junction::new(mrot, Section::round(db, bpsi, std)?, angle, if rot == 0.0 { offset } else { -offset }, 0.0)?;
        let smp = j.sample()?;
        juncs.push((db, rot, j, smp));
    }
    let zlo = juncs.iter().flat_map(|j| j.3.iter().map(|s| s.z)).fold(f64::INFINITY, f64::min);
    let zhi = juncs.iter().flat_map(|j| j.3.iter().map(|s| s.z)).fold(f64::NEG_INFINITY, f64::max);
    let margin = rb.main_margin;
    let mut l = num_or(item.get("length"), 0.0)?;
    if l <= 0.0 {
        l = (zhi - zlo) + 2.0 * margin;
    }
    let pos = num_or(fit.get("position"), 0.0)?;
    let shift = (if pos <= 0.0 { l / 2.0 } else { pos }) - (zlo + zhi) / 2.0;
    if zlo + shift <= 1e-6 || zhi + shift >= l - 1e-6 {
        let run = zhi - zlo;
        let big = branches.iter().map(|b| b.0).fold(f64::NEG_INFINITY, f64::max);
        let what = format!("the {} branch hole runs {} along the main", shop_inches(big), shop_inches(run));
        if run >= l - 2e-6 {
            return Err(format!(
                "{what} - the {} main is too short for it (the hole would run onto the main's end); make the main longer than {}, or leave its length 0 for the automatic {}",
                shop_inches(l),
                shop_inches(run),
                shop_inches(run + 2.0 * margin)
            ));
        }
        return Err(format!(
            "{what} - at {} along the {} main it would run onto the main's end; place the branch more than {} from each end of the main (between {} and {})",
            shop_inches(pos),
            shop_inches(l),
            shop_inches(run / 2.0),
            shop_inches(run / 2.0),
            shop_inches(l - run / 2.0)
        ));
    }
    let mut blanks: Vec<Blank> = Vec::new();
    let mut holes: Vec<Path> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let multi = juncs.len() > 1;
    for (i, (db, rot, j, smp)) in juncs.iter().enumerate() {
        let mut hp: Vec<P2> = Vec::new();
        for s in smp {
            let (u, v) = if *rot != 0.0 { (-s.x, -s.y) } else { (s.x, s.y) };
            hp.push((main.s_of_point(u, v, 1e-7)?, s.z + shift));
        }
        let lo = hp.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let hi = hp.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        if hi - lo > p / 2.0 + 1e-6 && kind == BranchKind::Cross {
            return Err("cross hole straddles the main seam".into());
        }
        holes.push(hole_path(&hp)?);
        let tmax = smp.iter().map(|s| s.t).fold(f64::NEG_INFINITY, f64::max);
        let tmin = smp.iter().map(|s| s.t).fold(f64::INFINITY, f64::min);
        let mut bl = num_or(fit.get("branch_length"), 0.0)?;
        if bl <= 0.0 {
            bl = tmax + rb.branch_straight;
        }
        let tag = if multi { format!("BRANCH {}", i + 1) } else { "BRANCH".to_string() };
        let saddle: Vec<Value> = smp.iter().map(|s| n(crate::nest::py_round(s.t, 6))).collect();
        let meta = obj(&[
            ("piece", tag.clone().into()),
            ("dia", n(*db)),
            ("angle_deg", n(angle)),
            ("branch_length", n(bl)),
            ("branch_seam", bseam.clone().into()),
            ("saddle_t", Value::Array(saddle)),
            ("girth_class", tag.clone().into()),
            ("girth_axis", "x".into()),
        ]);
        let bb = branch_blank(smp, &j.branch, bl, attach, be, e, &tag, meta)?;
        let nb = requested_pieces(gpieces, &tag)?;
        if nb > 1 {
            blanks.extend(split_strip_blank(&bb, nb, -be, &branch_top(smp, bl, attach), j.branch.perimeter, e)?);
            split_notes.push(format!("{tag}: {nb} equal pieces round its girth, seams evenly spaced from the {bseam} seam"));
        } else {
            blanks.push(bb);
        }
        notes.push(format!(
            "{tag}: {}\" at {} deg, {bl:.3}\" from the main axis to its open end (saddle {tmin:.3}..\"{tmax:.3}\" from the axis), attach flange {}\" swedged out onto the main",
            fmt_g(*db),
            fmt_g(angle),
            fmt_g(attach)
        ));
    }
    let body_meta = obj(&[("piece", "MAIN".into()), ("dia", n(d_m)), ("girth_class", "MAIN".into()), ("girth_axis", "x".into())]);
    let body = main_blank(&main, l, holes, (ea, eb), e, body_meta)?;
    let nm = requested_pieces(gpieces, "MAIN")?;
    if nm > 1 {
        let mains = split_main(&body, &main, nm, attach, (ea, eb), e)?;
        let froms: Vec<String> = mains.iter().map(|m| format!("{:.3}\"", m.meta_f64("girth_from").unwrap_or(0.0))).collect();
        split_notes.insert(0, format!("MAIN: {nm} equal pieces round its girth, seams at {} of the girth - turned clear of the branch hole(s)", froms.join(", ")));
        blanks.splice(0..0, mains);
    } else {
        blanks.insert(0, body);
    }
    let mut label = match kind {
        BranchKind::Tee => "Round tee",
        BranchKind::Lateral => "Round lateral",
        BranchKind::Cross => "Round cross",
    }
    .to_string();
    if offset.abs() > 1e-9 {
        label += &format!(" (offset {}\")", fmt_g(offset));
    }
    let seam_label = text(seam, "label", seam_key).to_string();
    let mut res = PatternResult::new(match kind {
        BranchKind::Tee => "round_tee",
        BranchKind::Lateral => "round_lateral",
        BranchKind::Cross => "round_cross",
    });
    res.notes.push(format!(
        "{label}: {}\" branch on a {}\" x {l:.3}\" main at {} deg; main seam {}, branch seam at the {bseam}.",
        fmt_g(d_b),
        fmt_g(d_m),
        fmt_g(angle),
        if kind != BranchKind::Cross { "opposite the branch" } else { "on the side between the holes" }
    ));
    res.notes.extend(notes);
    res.notes.push(format!("Seams {seam_label} ({}/{}); main ends {ea_key}/{eb_key}, branch end {be_key}.", fmt_g(e.seam_a), fmt_g(e.seam_b)));
    res.notes.extend(split_notes.iter().map(|s| format!("N-PIECE WRAP - {s}")));
    res.warnings.push("VERIFY: no reference cut part exists for a round tee, lateral or cross. The saddle and hole are exact (parallel-line development, checked against published ordinates); the 5/8\" swedged-out attach flange is the reference catalog's (owner Q3) and the 2\" straights owner-confirmed (Q4) - FIRST ARTICLE before production.".into());
    if !split_notes.is_empty() {
        let most = max_pieces(&blanks);
        res.warnings.push(split_warning(most, &seam_label));
    }
    res.blanks = blanks;
    res.meta.insert("kind".into(), label.clone().into());
    res.meta.insert("main_length".into(), n(l));
    res.meta.insert("angle_deg".into(), n(angle));
    res.meta.insert("junctions".into(), Value::Array(juncs.iter().map(|(db, rot, _, _)| serde_json::json!({"dia": n(*db), "rot": n(*rot)})).collect()));
    res.kind = label;
    Ok(res)
}

/// The most pieces any blank is cut in round its girth.
fn max_pieces(blanks: &[Blank]) -> usize {
    blanks.iter().map(|b| b.meta.get("girth_pieces").and_then(Value::as_u64).unwrap_or(1) as usize).max().unwrap_or(1)
}

/// A branch on a flat-oval main (`width` / `depth` the main, `fit_params.dia` a round
/// branch or `branch_width` / `branch_depth` an oval one); `body` false cuts the tap
/// only (the branch and a hole marker for the main).
pub fn oval_tee(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let (Some(mw), Some(md)) = (fnum(item.get("width")).ok().flatten(), fnum(item.get("depth")).ok().flatten()) else {
        return Err("oval tee needs the main's width and depth".into());
    };
    let (major, minor) = (mw.max(md), mw.min(md));
    if major <= 0.0 || minor <= 0.0 || (major - minor).abs() < 1e-9 {
        return Err("oval tee main must be a flat oval (width != depth)".into());
    }
    let face = word(fit.get("branch_face"), "flat");
    if face != "flat" && face != "round" {
        return Err("branch_face must be flat or round".into());
    }
    let main_back = if face == "flat" { Section::flat_oval(minor, major, Some(PI), std)? } else { Section::flat_oval(major, minor, Some(PI), std)? };
    let d = num_or(fit.get("dia"), 0.0)?;
    let bw = num_or(fit.get("branch_width"), 0.0)?;
    let bd = num_or(fit.get("branch_depth"), 0.0)?;
    let bseam = word(fit.get("branch_seam"), "throat");
    let Some(bpsi) = branch_seam_psi(&bseam) else {
        return Err("branch_seam: throat, heel or side".into());
    };
    let (br, bdesc) = if d > 0.0 {
        (Section::round(d, bpsi, std)?, format!("{}\" round", fmt_g(d)))
    } else if bw > 0.0 && bd > 0.0 {
        let s = if (bw - bd).abs() > 1e-9 { Section::flat_oval(bw, bd, Some(bpsi), std)? } else { Section::round(bw, bpsi, std)? };
        (s, format!("{}x{} oval", fmt_g(bw), fmt_g(bd)))
    } else {
        return Err("oval tee needs fit_params.dia (round branch) or branch_width + branch_depth (oval branch)".into());
    };
    let angle = num_or(fit.get("angle"), 90.0)?;
    let offset = num_or(fit.get("branch_offset"), 0.0)?;
    let rb = rb_std(std);
    let attach = fnum(fit.get("attach"))?.unwrap_or(rb.attach_allow);
    let seam_key = item_word(item, "seam", OVAL_SEAM_DEFAULT);
    let seam = std.seam(seam_key)?;
    let e = StripAllow { seam_a: num(seam, "allow_a", 0.0), seam_b: num(seam, "allow_b", 0.0) };
    let (ea_key, eb_key) = (item_word(item, "end_a", "raw"), item_word(item, "end_b", "raw"));
    let be_key = match fit.get("branch_end") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "raw".into(),
    };
    let (ea, eb, be) = (end_allow(std, ea_key)?, end_allow(std, eb_key)?, end_allow(std, &be_key)?);
    let br_oval = br.kind == Kind::FlatOval;
    let br_p = br.perimeter;
    let j = Junction::new(main_back.clone(), br, angle, offset, 0.0)?;
    let smp = j.sample()?;
    let zlo = smp.iter().map(|s| s.z).fold(f64::INFINITY, f64::min);
    let zhi = smp.iter().map(|s| s.z).fold(f64::NEG_INFINITY, f64::max);
    let mut l = num_or(item.get("length"), 0.0)?;
    if l <= 0.0 {
        l = (zhi - zlo) + 2.0 * rb.main_margin;
    }
    let pos = num_or(fit.get("position"), 0.0)?;
    let shift = (if pos <= 0.0 { l / 2.0 } else { pos }) - (zlo + zhi) / 2.0;
    if zlo + shift < -1e-9 || zhi + shift > l + 1e-9 {
        return Err("the branch hole does not fit the main length".into());
    }
    let tmax = smp.iter().map(|s| s.t).fold(f64::NEG_INFINITY, f64::max);
    let mut bl = num_or(fit.get("branch_length"), 0.0)?;
    if bl <= 0.0 {
        bl = tmax + rb.branch_straight;
    }
    let meta = obj(&[
        ("piece", "BRANCH".into()),
        ("angle_deg", n(angle)),
        ("branch_length", n(bl)),
        ("face", face.clone().into()),
        ("girth_class", "BRANCH".into()),
        ("girth_axis", "x".into()),
        ("girth_even", br_oval.into()),
    ]);
    let branch = branch_blank(&smp, &j.branch, bl, attach, be, e, "BRANCH", meta)?;
    let hp: Vec<P2> = smp.iter().map(|s| (s.s, s.z + shift)).collect();
    let hole = hole_path(&hp)?;
    let body = !matches!(fit.get("body").map(crate::pipeline::py_str).map(|s| s.to_lowercase()).as_deref(), Some("false" | "0" | "no"));
    let gpieces = fit.get("girth_pieces");
    let mut split_notes: Vec<String> = Vec::new();
    let nb = requested_pieces(gpieces, "BRANCH")?;
    let mut blanks = if nb > 1 {
        if br_oval {
            return Err(format!(
                "BRANCH: a {bdesc} branch this size would be cut in {nb} pieces - a multi-piece flat-oval branch (seams on its flats round the saddle) is not built; use a round branch or a smaller one"
            ));
        }
        split_notes.push(format!("BRANCH: {nb} equal pieces round its girth"));
        split_strip_blank(&branch, nb, -be, &branch_top(&smp, bl, attach), br_p, e)?
    } else {
        vec![branch]
    };
    if body {
        let meta = obj(&[
            ("piece", "MAIN".into()),
            ("major", n(major)),
            ("minor", n(minor)),
            ("girth_class", "MAIN".into()),
            ("girth_even", true.into()),
            ("girth_axis", "x".into()),
        ]);
        let mb = main_blank(&main_back, l, vec![hole], (ea, eb), e, meta)?;
        let nm = requested_pieces(gpieces, "MAIN")?;
        if nm > 1 {
            let mains = split_main(&mb, &main_back, nm, attach, (ea, eb), e)?;
            split_notes.insert(0, format!("MAIN: {nm} pieces, seams on the flats clear of the branch hole"));
            blanks.splice(0..0, mains);
        } else {
            blanks.insert(0, mb);
        }
    } else {
        let mut m = Blank::new("TRUNK HOLE (OVAL)", hole);
        m.set("piece", "TRUNK_HOLE");
        m.set("role", "hole_for_parent");
        blanks.push(m);
    }
    let kind = if body { "Oval tee" } else { "Tap on oval" };
    let seam_label = text(seam, "label", seam_key).to_string();
    let mut res = PatternResult::new("oval_tee");
    res.notes.push(format!(
        "{kind}: {bdesc} branch at {} deg on the {face} side of a {}x{} flat oval{}; branch {bl:.3}\" from the main axis to its open end.",
        fmt_g(angle),
        fmt_g(major),
        fmt_g(minor),
        if body { format!(" x {l:.3}\" main") } else { String::new() }
    ));
    res.notes.push(format!(
        "Attach flange {}\" swedged out onto the main, like the round tees; seams {seam_label}; main seam mid-flat on the back, branch seam at the {bseam}.",
        fmt_g(attach)
    ));
    res.notes.extend(split_notes.iter().map(|s| format!("N-PIECE WRAP - {s}")));
    res.warnings.push("VERIFY: no reference cut part exists for any flat-oval tee or tap - geometry exact; the grooved seams (owner Q8) and the 5/8\" swedged-out attach flange (owner Q3 / Q7) - FIRST ARTICLE.".into());
    if !split_notes.is_empty() {
        let most = max_pieces(&blanks);
        res.warnings.push(split_warning(most, &seam_label));
    }
    res.blanks = blanks;
    res.meta.insert("kind".into(), kind.into());
    res.meta.insert("main_length".into(), n(l));
    res.kind = kind.to_string();
    Ok(res)
}

/// The branch fittings on a round or flat-oval main: type, what it is called, its mark
/// when unnamed.
pub const BRANCH_TYPES: &[(&str, &str, &str)] = &[
    ("round_tee", "Round tee", "RT"),
    ("round_lateral", "Round lateral", "RL"),
    ("round_cross", "Round cross", "RX"),
    ("oval_tee", "Flat oval tee", "FOT"),
    ("oval_tap", "Tap on flat oval", "FOTAP"),
];

/// A hole marker (a cut-out that belongs on another item's wall) is not cut stock: it
/// is taken off the pieces and kept as a note for the shop to transfer by hand.
pub fn strip_hole_markers(res: &mut PatternResult, prefix: &str) {
    let (markers, cut): (Vec<Blank>, Vec<Blank>) = std::mem::take(&mut res.blanks).into_iter().partition(|b| b.meta.get("role").and_then(Value::as_str) == Some("hole_for_parent"));
    res.blanks = cut;
    for m in markers {
        let (w, h) = m.size();
        res.notes.push(format!(
            "{prefix}: {} is {w:.3}\" x {h:.3}\" \u{2014} MARKER ONLY, not cut stock; hand-transfer this cutout to whatever cuts the parent wall (no UI mapping exists yet from the tap's own local frame to the parent item's outline frame)",
            m.name
        ));
    }
}

/// A round or flat-oval branch fitting as a job item (one build; the girth dispatch
/// picks the pieces).
pub fn branch_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let typ = item_str(item, "type", "");
    let (_, label, mark0) = BRANCH_TYPES.iter().find(|(t, _, _)| *t == typ).copied().unwrap_or(BRANCH_TYPES[0]);
    let res = match typ {
        "round_tee" => round_branch_fitting(item, std, BranchKind::Tee),
        "round_lateral" => round_branch_fitting(item, std, BranchKind::Lateral),
        "round_cross" => round_branch_fitting(item, std, BranchKind::Cross),
        "oval_tap" => {
            let mut it = item.clone();
            let mut fp = fit_params(item);
            fp.insert("body".into(), false.into());
            it.insert("fit_params".into(), Value::Object(fp));
            oval_tee(&it, std)
        }
        _ => oval_tee(item, std),
    };
    let mut res = res.map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    strip_hole_markers(&mut res, typ);
    if res.kind.is_empty() {
        res.kind = label.to_string();
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(mark0).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}

/// The boot shoe's rulings (top point, cut point), walked from the downstream side
/// (phi = 0, the shortest element - the seam) round the branch. The main's axis is z,
/// the branch on +x, flow +z; `r_main` `None` is a flat wall at x = 0. The downstream
/// half is a vertical half cylinder, the upstream half one leaning `ang_deg`, the two
/// sides flat gusset triangles fanned from one top point.
fn boot_rulings(d: f64, h: f64, ang_deg: f64, r_main: Option<f64>) -> Vec<Ruling> {
    boot_rulings_step(d, h, ang_deg, r_main, 0.05)
}

/// `boot_rulings` walked `step_deg` at a time (the 3D picture walks coarser).
pub(crate) fn boot_rulings_step(d: f64, h: f64, ang_deg: f64, r_main: Option<f64>, step_deg: f64) -> Vec<Ruling> {
    let r = d / 2.0;
    let x0 = r_main.unwrap_or(0.0);
    let xt = x0 + h;
    let ta = ang_deg.to_radians().tan();
    let foot_x = |y: f64| r_main.map(|rm| (rm * rm - y * y).max(0.0).sqrt()).unwrap_or(0.0);
    let top = |phi: f64| (xt, r * phi.sin(), r * phi.cos());
    let vertical = |phi: f64| {
        let t = top(phi);
        (t, (foot_x(t.1), t.1, t.2))
    };
    let leaning = |phi: f64| {
        let t = top(phi);
        let l = xt - foot_x(t.1);
        (t, (xt - l, t.1, t.2 - l * ta))
    };
    let n = ((180.0f64 / step_deg).ceil() as usize).max(8);
    let half = n / 2;
    let mut rul: Vec<Ruling> = Vec::new();
    for i in 0..=half {
        rul.push(vertical(PI / 2.0 * i as f64 / half as f64));
    }
    let (tp, vp) = vertical(PI / 2.0);
    let (_, lp) = leaning(PI / 2.0);
    let m = (((vp.2 - lp.2).abs() / 0.05).ceil() as usize).max(2);
    for i in 1..=m {
        let f = i as f64 / m as f64;
        rul.push((tp, (vp.0, vp.1, vp.2 + (lp.2 - vp.2) * f)));
    }
    for i in 1..=n {
        rul.push(leaning(PI / 2.0 + PI * i as f64 / n as f64));
    }
    let (tm, vm) = vertical(-PI / 2.0);
    let (_, lm) = leaning(-PI / 2.0);
    for i in 1..=m {
        let f = i as f64 / m as f64;
        rul.push((tm, (vm.0, vm.1, lm.2 + (vm.2 - lm.2) * f)));
    }
    for i in 1..=half {
        rul.push(vertical(-PI / 2.0 + PI / 2.0 * i as f64 / half as f64));
    }
    rul
}

/// The shoe tap on a round main (`fit_params.trunk_dia` > 0) or, style boot, on a flat
/// wall. Boot (the default on a round main): the collar stands square to the main; the
/// shoe below it keeps the branch's width across the main but runs `shoe_lead` farther
/// upstream over a rise of `shoe_height`, developed exactly as one blank, plus the
/// collar and the hole marker. Tilted: the whole round branch leans `angle_deg` off the
/// main's normal, saddle-cut to the main.
pub fn shoe_tap_round(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let d = fnum(fit.get("dia"))?;
    let ang = fnum(fit.get("angle_deg"))?.unwrap_or(45.0);
    let s_extra = num_or(fit.get("straight_extra"), 0.0)?;
    let trunk = num_or(fit.get("trunk_dia"), 0.0)?;
    let style = word(fit.get("style"), if trunk > 0.0 { "boot" } else { "tilted" });
    let Some(d) = d.filter(|v| *v > 0.0) else {
        return Err("shoe tap needs fit_params.dia".into());
    };
    if !(0.0..80.0).contains(&ang) {
        return Err("shoe angle must be 0..80 deg".into());
    }
    if trunk != 0.0 && d > trunk + 1e-9 {
        return Err(format!("a {}\" shoe tap does not fit a {}\" main", fmt_g(d), fmt_g(trunk)));
    }
    let rb = rb_std(std);
    let attach = fnum(fit.get("attach"))?.unwrap_or(rb.attach_allow);
    let seam_key = item_word(item, "seam", "grooved");
    let seam = std.seam(seam_key)?;
    let e = StripAllow { seam_a: num(seam, "allow_a", 0.0), seam_b: num(seam, "allow_b", 0.0) };
    let mut end_key = item.get("end").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| item_word(item, "end_a", "raw"));
    if std.end(end_key).is_err() {
        end_key = "raw";
    }
    let end_allow = end_allow(std, end_key)?;
    let r_main = (trunk > 0.0).then_some(trunk / 2.0);
    let mut blanks: Vec<Blank> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let hole = match style.as_str() {
        "tilted" => {
            if r_main.is_none() {
                return Err("tilted shoe on a flat wall: use the flat-wall shoe tap (no trunk_dia)".into());
            }
            if s_extra <= 0.0 {
                return Err("a tilted shoe needs a straight extra above 0 - the branch has to run past the highest point of its saddle".into());
            }
            let main = Section::round(trunk, PI, std)?;
            let br = Section::round(d, PI, std)?;
            let br_p = br.perimeter;
            let j = Junction::new(main, br, 90.0 - ang, 0.0, 0.0)?;
            let smp = j.sample()?;
            let tmax = smp.iter().map(|s| s.t).fold(f64::NEG_INFINITY, f64::max);
            let bl = tmax + s_extra;
            let meta = obj(&[
                ("piece", "SHOE_BRANCH".into()),
                ("dia", n(d)),
                ("angle_deg", n(ang)),
                ("style", "tilted".into()),
                ("girth_class", "BRANCH".into()),
                ("girth_axis", "x".into()),
            ]);
            let sbb = branch_blank(&smp, &j.branch, bl, attach, end_allow, e, "SHOE BRANCH", meta)?;
            let nb = requested_pieces(fit.get("girth_pieces"), "BRANCH")?;
            if nb > 1 {
                blanks.extend(split_strip_blank(&sbb, nb, -end_allow, &branch_top(&smp, bl, attach), br_p, e)?);
                notes.push(format!("N-PIECE WRAP - SHOE BRANCH: {nb} equal pieces round its girth, seams evenly spaced from its seam."));
            } else {
                blanks.push(sbb);
            }
            let hp: Vec<P2> = smp.iter().map(|s| (s.s, s.z)).collect();
            notes.push(format!(
                "Tilted shoe: {}\" branch leaning {} deg off the {}\" main's normal, {}\" straight past the saddle's highest point.",
                fmt_g(d),
                fmt_g(ang),
                fmt_g(trunk),
                fmt_g(s_extra)
            ));
            hole_path(&hp)?
        }
        "boot" => {
            let lead = fnum(fit.get("shoe_lead"))?.unwrap_or(rb.shoe_lead);
            if lead <= 0.0 {
                return Err("shoe lead-in must be positive".into());
            }
            let h = fnum(fit.get("shoe_height"))?.unwrap_or(rb.shoe_height);
            if h <= 0.0 {
                return Err("shoe height must be positive".into());
            }
            let clap = fnum(fit.get("collar_lap"))?.unwrap_or(rb.collar_lap);
            let slope = lead.atan2(h).to_degrees();
            if r_main.is_some_and(|rm| d / 2.0 >= rm - 1e-9) {
                return Err("the shoe is as wide as the main - use a tee".into());
            }
            let rul = boot_rulings(d, h, slope, r_main);
            let strip: Vec<Ruling> = rul.iter().map(|&(t, c)| (c, t)).collect();
            let (fa, fb) = unfold(&strip)?;
            let tops: Vec<P3> = strip.iter().map(|q| q.1).collect();
            let runs = fixed_runs(&tops);
            let forced: Vec<usize> = runs.iter().flat_map(|&(a, b)| [a, b]).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            let keep: std::collections::BTreeSet<usize> = simplify(&fa, 0.001, &forced).into_iter().chain(simplify(&fb, 0.001, &forced)).collect();
            let a: Vec<P2> = keep.iter().map(|&i| fa[i]).collect();
            let bv: Vec<P2> = keep.iter().map(|&i| fb[i]).collect();
            let kinks_b: Vec<P2> = runs.iter().map(|&(i0, _)| fb[i0]).collect();
            let edges = StripEdges { allow_a: attach, allow_b: clap, seam_lo: e.seam_a, seam_hi: e.seam_b, splay_a: 0.0, splay_b: 0.0 };
            let pts = strip_outline(&a, &bv, &edges, &[], &kinks_b);
            let mut shoe = Blank::new("SHOE", closed_path(&pts)?);
            shoe.meta = obj(&[
                ("piece", "SHOE".into()),
                ("style", "boot".into()),
                ("dia", n(d)),
                ("angle_deg", n(slope)),
                ("lead", n(lead)),
                ("rise", n(h)),
                ("base_flange", n(attach)),
                ("collar_lap", n(clap)),
                ("cut_len", n(polyline_length(&fa))),
                ("top_len", n(polyline_length(&fb))),
            ]);
            blanks.push(shoe);
            if s_extra > 0.0 {
                let p = Section::round(d, PI, std)?.perimeter;
                let y1 = s_extra + clap + end_allow;
                let mut cb = Blank::new("COLLAR", rect_strip(-e.seam_a, p + e.seam_b, 0.0, y1)?);
                cb.meta = obj(&[("piece", "COLLAR".into()), ("dia", n(d)), ("girth", n(p)), ("straight", n(s_extra)), ("girth_class", "COLLAR".into()), ("girth_axis", "x".into())]);
                let nc = requested_pieces(fit.get("girth_pieces"), "COLLAR")?;
                if nc > 1 {
                    blanks.extend(split_strip_blank(&cb, nc, 0.0, &[(0.0, y1), (p, y1)], p, e)?);
                    notes.push(format!("N-PIECE WRAP - COLLAR: {nc} equal pieces round its girth, seams evenly spaced."));
                } else {
                    blanks.push(cb);
                }
            }
            let hp: Vec<P2> = match r_main {
                Some(_) => {
                    let main = Section::round(trunk, PI, std)?;
                    rul.iter().map(|&(_, c)| main.s_of_point(c.0, c.1, 1e-6).map(|s| (s, c.2))).collect::<Result<_, _>>()?
                }
                None => rul.iter().map(|&(_, c)| (c.1, c.2)).collect(),
            };
            let idx = simplify(&hp, 0.001, &[]);
            let hp: Vec<P2> = idx.iter().map(|&i| hp[i]).collect();
            notes.push(format!(
                "Boot shoe: {}\" collar square to the main; the base runs {}\" farther upstream over a {}\" rise ({slope:.2} deg off square), so the footprint is {}\" long at the crown; collar straight {}\", collar lap {}\"; the shoe is carried down to the {}",
                fmt_g(d),
                fmt_g(lead),
                fmt_g(h),
                fmt_g(d + lead),
                fmt_g(s_extra),
                fmt_g(clap),
                if r_main.is_some() { format!("{}\" main.", fmt_g(trunk)) } else { "wall.".into() }
            ));
            closed_path(&hp)?
        }
        _ => return Err("style must be boot or tilted".into()),
    };
    let hole = if hole.signed_area() < 0.0 { Path::new(hole.entities.iter().rev().map(|en| en.reversed()).collect(), true) } else { hole };
    let mut hb = Blank::new("TRUNK HOLE (SHOE)", hole);
    hb.set("piece", "TRUNK_HOLE");
    hb.set("role", "hole_for_parent");
    hb.set("style", style.clone());
    blanks.push(hb);
    let mut res = PatternResult::new("shoe_tap");
    res.notes = notes;
    res.notes.push(format!(
        "Base flange {}\" past the saddle line, swedged out onto the {}; seam {}.",
        fmt_g(attach),
        if r_main.is_some() { "main" } else { "wall" },
        text(seam, "label", seam_key)
    ));
    res.warnings.push("VERIFY: no reference cut part exists for a shoe tap. Geometry exact (ruled / parallel-line development); the boot is the reference catalog's 90-deg shoe tap (owner Q1: 3\" lead-in over a 4\" rise, base swedged out 5/8\"), the shoe-to-collar joint a lap on each piece (owner Q9: 1\") - FIRST ARTICLE.".into());
    res.blanks = blanks;
    res.kind = if r_main.is_some() { "Shoe tap on round" } else { "Shoe tap (boot)" }.into();
    Ok(res)
}
