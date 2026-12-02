//! Branches on cylindrical mains: one round or flat-oval main carrying many branches
//! (round, flat oval, rect, boot shoe) or rectangular openings.
//!
//! Each branch gets its own junction: the main's section is turned so the branch lies on
//! +u (`rot_section` - the girth coordinate s is unchanged by a turn) and the junction's
//! samples give the saddle (g, t) and the hole (s, z) in one pass. ONE main blank carries
//! every hole, its seam turned to the widest clear gap between holes (on a flat-oval
//! main, on a flat), at least the attach flange plus the seam clear of every hole. A hole
//! that runs off the main's ends, onto its seam or into another hole is refused by name.
//!
//! New numbers live in `DEFAULTS`, read through `gap2.<family>.*` (`g2`); every other
//! number is a key the engine already has (`round_branch.*`, seams, ends).

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt, py_hypot};
use crate::job::{Item, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::girth::{requested_pieces, split_warning};
use crate::patterns::round_branch::{Junction, RbStd, Sample, StripAllow, branch_blank, hole_path, main_blank, rb_std, shoe_tap_round, split_main};
use crate::patterns::ruled::closed_path;
use crate::patterns::sections::{Kind, OVAL_SEAM_DEFAULT, P2, Piece, Section, Support, TWO_PI, renormalize};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards, num};
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

type Res<T> = Result<T, String>;

/// The batch's own numbers for a family, each falling back to the module's default.
pub fn g2(std: &Standards, family: &str) -> Vec<(&'static str, f64)> {
    let defaults: &[(&'static str, f64)] = match family {
        "multi_tap" => &[("web_extra", 0.0)],
        "access_panel" => &[("lap", 1.0)],
        "plate" => &[("edge_margin", 0.5)],
        _ => &[],
    };
    let blk = std.block("gap2").get(family).and_then(Value::as_object);
    defaults
        .iter()
        .map(|&(k, d)| {
            let v = blk.and_then(|b| b.get(k)).filter(|v| v.is_number()).and_then(Value::as_f64);
            (k, v.unwrap_or(d))
        })
        .collect()
}

fn g2_num(std: &Standards, family: &str, key: &str) -> f64 {
    g2(std, family).into_iter().find(|(k, _)| *k == key).map(|(_, v)| v).unwrap_or(0.0)
}

pub const FIRST_ARTICLE: &str = "FIRST ARTICLE / VERIFY: no reference cut part exists for this fitting. The saddle and the hole are exact (parallel-line development, checked against published ordinates and folded back into 3D); the 5/8\" swedged-out attach flange (round_branch.attach_allow), the 2\" straights and the grooved seams are the shop's existing round-tee numbers reused, not measured on this fitting - cut ONE and fit it before production.";

// ---------------------------------------------------------------------------------
// small parsers (every refusal names the field, the limit, the way out)
// ---------------------------------------------------------------------------------

fn blank_value(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

/// A number field: blank takes `default` (or is refused), anything else must read as a
/// finite number within the limits.
pub fn fnum(v: Option<&Value>, what: &str, default: Option<f64>, positive: bool, lo: Option<f64>, hi: Option<f64>) -> Res<f64> {
    if blank_value(v) {
        return default.ok_or_else(|| format!("{what} is required - type it in inches"));
    }
    let v = v.unwrap();
    let not_num = || format!("{what} {} is not a number - type it in inches", py_repr(v));
    let x = match v {
        Value::Bool(_) => return Err(not_num()),
        Value::Number(n) => n.as_f64().ok_or_else(not_num)?,
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| not_num())?,
        _ => return Err(not_num()),
    };
    if !x.is_finite() {
        return Err(format!("{what} is not a finite number"));
    }
    if positive && x <= 0.0 {
        return Err(format!("{what} {} must be more than 0", shop_inches(x)));
    }
    if let Some(lo) = lo
        && x < lo - 1e-12
    {
        return Err(format!("{what} {} is below the {} limit", fmt_g(x), fmt_g(lo)));
    }
    if let Some(hi) = hi
        && x > hi + 1e-12
    {
        return Err(format!("{what} {} is above the {} limit", fmt_g(x), fmt_g(hi)));
    }
    Ok(x)
}

fn shape_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "round" => "round",
        "oval" | "flat oval" | "flat_oval" => "oval",
        "rect" | "rectangular" | "square" | "box" => "rect",
        "shoe" => "shoe",
        _ => return None,
    })
}

const FACES: [&str; 4] = ["width1", "width2", "depth1", "depth2"];

/// One branch (or opening), as the item states it. Lengths inches, angles degrees.
#[derive(Clone, Debug)]
pub struct Tap {
    pub n: usize,
    pub shape: String,
    pub dia: f64,
    /// oval / rect / opening: along the main's axis (p)
    pub w: f64,
    /// oval / rect / opening: across the main (q)
    pub d: f64,
    pub angle: f64,
    /// station of the branch axis from end A
    pub z: Option<f64>,
    /// degrees round the main, 0 = top, CCW
    pub around: f64,
    pub offset: f64,
    /// main axis -> open end along the branch (0 = auto)
    pub length: f64,
    /// shoe: the collar straight above the shoe
    pub straight: f64,
    pub lead: Option<f64>,
    pub height: Option<f64>,
    pub group: Option<i64>,
    pub face: String,
    /// an opening's lap of its plate
    pub lap: f64,
}

impl Tap {
    fn new(n: usize, shape: &str) -> Self {
        Self { n, shape: shape.into(), dia: 0.0, w: 0.0, d: 0.0, angle: 90.0, z: None, around: 0.0, offset: 0.0, length: 0.0, straight: 0.0, lead: None, height: None, group: None, face: "width1".into(), lap: 1.0 }
    }

    pub fn label(&self) -> String {
        if self.shape == "opening" { format!("opening {}", self.n) } else { format!("tap {}", self.n) }
    }

    pub fn describe(&self) -> String {
        match self.shape.as_str() {
            "round" | "shoe" => format!("{}\" {}", fmt_g(self.dia), self.shape),
            _ => format!("{}\"x{}\" {}", fmt_g(self.w), fmt_g(self.d), self.shape),
        }
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn truthy(v: Option<&Value>) -> bool {
    crate::standards::truthy(v)
}

/// A tap from one entry of the item's `taps` list over `base`, refused by name.
pub fn parse_tap(raw: &Value, n: usize, base: Option<&Map<String, Value>>) -> Res<Tap> {
    let Value::Object(raw) = raw else {
        return Err(format!("tap {n}: each tap is a set of named fields (shape, dia, w, d, angle, z, around, offset, length), not {}", type_name(raw)));
    };
    let mut r = base.cloned().unwrap_or_default();
    for (k, v) in raw {
        r.insert(k.clone(), v.clone());
    }
    let lab = format!("tap {n}");
    let word = if truthy(r.get("shape")) { py_str(&r["shape"]) } else { "round".into() };
    let Some(shape) = shape_of(word.trim().to_lowercase().as_str()) else {
        return Err(format!("{lab}: shape {} is not one of round, oval, rect, shoe", py_repr(r.get("shape").unwrap_or(&Value::Null))));
    };
    let mut t = Tap::new(n, shape);
    if matches!(shape, "round" | "shoe") {
        t.dia = fnum(r.get("dia"), &format!("{lab} diameter (dia)"), None, true, None, None)?;
    } else {
        let w = if r.contains_key("w") { r.get("w") } else { r.get("width") };
        let d = if r.contains_key("d") { r.get("d") } else { r.get("depth") };
        t.w = fnum(w, &format!("{lab} size along the main (w)"), None, true, None, None)?;
        t.d = fnum(d, &format!("{lab} size across the main (d)"), None, true, None, None)?;
        if shape == "oval" && (t.w - t.d).abs() < 1e-9 {
            (t.shape, t.dia, t.w, t.d) = ("round".into(), t.w, 0.0, 0.0);
        }
    }
    t.angle = fnum(r.get("angle"), &format!("{lab} angle"), Some(90.0), false, Some(5.0), Some(90.0))?;
    if !blank_value(r.get("z")) {
        t.z = Some(fnum(r.get("z"), &format!("{lab} station (z) from end A"), None, false, None, None)?);
    }
    t.around = fnum(r.get("around"), &format!("{lab} position around the main"), Some(0.0), false, None, None)?.rem_euclid(360.0);
    t.offset = fnum(r.get("offset"), &format!("{lab} sideways offset"), Some(0.0), false, None, None)?;
    t.length = fnum(r.get("length"), &format!("{lab} length"), Some(0.0), false, Some(0.0), None)?;
    t.straight = fnum(r.get("straight"), &format!("{lab} straight"), Some(0.0), false, Some(0.0), None)?;
    if !blank_value(r.get("lead")) {
        t.lead = Some(fnum(r.get("lead"), &format!("{lab} shoe lead"), None, true, None, None)?);
    }
    if !blank_value(r.get("height")) {
        t.height = Some(fnum(r.get("height"), &format!("{lab} shoe height"), None, true, None, None)?);
    }
    if !blank_value(r.get("group")) {
        t.group = Some(fnum(r.get("group"), &format!("{lab} group"), None, false, None, None)?.trunc() as i64);
    }
    let face = if truthy(r.get("face")) { py_str(&r["face"]).to_lowercase() } else { "width1".into() };
    if !FACES.contains(&face.as_str()) {
        return Err(format!("{lab}: face {} is not one of {}", py_repr(&Value::String(face.clone())), FACES.join(", ")));
    }
    t.face = face;
    Ok(t)
}

/// The tap list: `fit_params.taps`, or a uniform run of `tap_count` taps packed from end
/// A (`first` = the first one's station, `pitch` = centre to centre; `sides` 2 pairs them
/// on opposite sides sharing a station).
pub fn taps_from_fit(fit: &Obj, default_shape: &str, max_taps: usize) -> Res<Vec<Tap>> {
    if let Some(raw) = fit.get("taps").filter(|v| !v.is_null()) {
        let list = match raw {
            Value::Array(a) if !a.is_empty() => a,
            _ => return Err("fit_params.taps must be a list of taps (each a set of named fields), 1 or more".into()),
        };
        if list.len() > max_taps {
            return Err(format!("{} taps is more than the {max_taps} this fitting cuts - split the main in two", list.len()));
        }
        return list.iter().enumerate().map(|(i, t)| parse_tap(t, i + 1, None)).collect();
    }
    let cnt = fit.get("tap_count");
    if blank_value(cnt) {
        return Err("give the branches: fit_params.taps (a list) or fit_params.tap_count with tap_dia".into());
    }
    let nf = fnum(cnt, "tap count", None, true, None, None)?;
    if nf != nf.trunc() || nf > max_taps as f64 {
        return Err(format!("tap count {} must be a whole number from 1 to {max_taps}", fmt_g(nf)));
    }
    let n = nf as usize;
    let shape = fit.get("tap_shape").filter(|v| truthy(Some(v))).cloned().unwrap_or_else(|| Value::String(default_shape.into()));
    let face = fit.get("tap_face").filter(|v| truthy(Some(v))).or_else(|| fit.get("face")).cloned().unwrap_or(Value::Null);
    let mut base = Map::new();
    for (k, v) in [
        ("shape", Some(shape)),
        ("dia", fit.get("tap_dia").cloned()),
        ("w", fit.get("tap_w").cloned()),
        ("d", fit.get("tap_d").cloned()),
        ("angle", fit.get("tap_angle").cloned()),
        ("length", fit.get("tap_length").cloned()),
        ("offset", fit.get("tap_offset").cloned()),
        ("straight", fit.get("tap_straight").cloned()),
        ("lead", fit.get("tap_lead").cloned()),
        ("height", fit.get("tap_height").cloned()),
        ("face", Some(face)),
    ] {
        if let Some(v) = v
            && !blank_value(Some(&v))
        {
            base.insert(k.into(), v);
        }
    }
    let sides = fnum(fit.get("sides"), "sides", Some(1.0), false, Some(1.0), Some(2.0))?.trunc() as usize;
    let around0 = fnum(fit.get("around"), "around", Some(0.0), false, None, None)?;
    let pf = if blank_value(fit.get("pitch")) { None } else { Some(fnum(fit.get("pitch"), "pitch", None, true, None, None)?) };
    let f0 = if blank_value(fit.get("first")) { None } else { Some(fnum(fit.get("first"), "first tap station", None, false, None, None)?) };
    let mut taps = Vec::new();
    for k in 0..n {
        let mut b = base.clone();
        let grp = k / sides;
        b.insert("around".into(), json!(around0 + if sides == 2 && k % 2 == 1 { 180.0 } else { 0.0 }));
        if let Some(pf) = pf {
            b.insert("z".into(), json!(f0.unwrap_or(0.0) + pf * grp as f64));
        } else if let Some(f0) = f0.filter(|_| grp == 0) {
            b.insert("z".into(), json!(f0));
        }
        let mut t = parse_tap(&Value::Object(b), k + 1, None)?;
        t.group = Some(grp as i64);
        taps.push(t);
    }
    Ok(taps)
}

// ---------------------------------------------------------------------------------
// sections: turned, re-seamed
// ---------------------------------------------------------------------------------

/// `s` turned `theta` radians CCW about its centre (every boundary point keeps its s).
pub fn rot_section(s: &Section, theta: f64) -> Section {
    let (c, sn) = (theta.cos(), theta.sin());
    let r = |p: P2| (c * p.0 - sn * p.1, sn * p.0 + c * p.1);
    let pcs = s.pieces.iter().map(|p| Piece::new(p.line, r(p.a), r(p.b), p.r, p.psi0 + theta, p.psi1 + theta)).collect();
    Section::new(pcs, s.k, s.kind, s.dims)
}

/// `s` with its seam moved to developed coordinate `s0` (the new s = the old s - s0).
pub fn reseam(s: &Section, s0: f64) -> Res<Section> {
    let p = s.perimeter;
    let s0 = s0.rem_euclid(p);
    if s0 < 1e-12 || p - s0 < 1e-12 {
        return Ok(s.clone());
    }
    let pcs = &s.pieces;
    let i = pcs.iter().position(|q| q.s0 - 1e-12 <= s0 && s0 <= q.s1 + 1e-12).ok_or_else(|| format!("seam position {s0} is off the section"))?;
    let q = pcs[i];
    let seq: Vec<Piece> = if (s0 - q.s0).abs() < 1e-12 {
        pcs[i..].iter().chain(&pcs[..i]).copied().collect()
    } else if (s0 - q.s1).abs() < 1e-12 {
        pcs[i + 1..].iter().chain(&pcs[..i + 1]).copied().collect()
    } else {
        let f = (s0 - q.s0) / (q.s1 - q.s0);
        let (head, tail) = if q.line {
            let m = (q.a.0 + (q.b.0 - q.a.0) * f, q.a.1 + (q.b.1 - q.a.1) * f);
            (Piece::new(true, m, q.b, 0.0, q.psi0, q.psi1), Piece::new(true, q.a, m, 0.0, q.psi0, q.psi1))
        } else {
            let sp = q.psi0 + (s0 - q.s0) / (q.r * s.k);
            (Piece::new(false, q.a, q.b, q.r, sp, q.psi1), Piece::new(false, q.a, q.b, q.r, q.psi0, sp))
        };
        let mut v = vec![head];
        v.extend(pcs[i + 1..].iter().chain(&pcs[..i]).copied());
        v.push(tail);
        v
    };
    Ok(Section::new(renormalize(seq), s.k, s.kind, s.dims))
}

/// The main of a multi-branch fitting: round, or flat oval lying with its flats top and
/// bottom (around 0 and 180). `reference` has its seam at the bottom; every hole is
/// found in its s first and the seam is moved afterwards.
#[derive(Clone)]
pub struct Main {
    pub kind: Kind,
    pub dims: (f64, f64),
    pub d: f64,
    pub major: f64,
    pub minor: f64,
    pub reference: Section,
    pub p: f64,
}

impl Main {
    pub fn new(kind: Kind, dims: (f64, f64), std: &Standards) -> Res<Self> {
        if kind == Kind::Round {
            let d = dims.0;
            let reference = Section::round(d, PI, std)?;
            let p = reference.perimeter;
            return Ok(Self { kind, dims: (d, d), d, major: d, minor: d, reference, p });
        }
        let (major, minor) = (dims.0.max(dims.1), dims.0.min(dims.1));
        let reference = Section::flat_oval(minor, major, None, std)?;
        let p = reference.perimeter;
        Ok(Self { kind, dims: (major, minor), d: 0.0, major, minor, reference, p })
    }

    pub fn local(&self, seam_psi: f64, std: &Standards) -> Res<Section> {
        if self.kind == Kind::Round { Section::round(self.d, seam_psi, std) } else { Section::flat_oval(self.minor, self.major, Some(seam_psi), std) }
    }

    pub fn describe(&self) -> String {
        self.reference.describe()
    }

    pub fn radius(&self) -> f64 {
        self.d / 2.0
    }

    /// The reference's s of the boundary point whose outward normal points `deg`
    /// degrees round from the top (+u, CCW); a flat answers with its middle.
    pub fn s_at(&self, deg: f64) -> Res<f64> {
        let a = deg.rem_euclid(360.0);
        if self.kind != Kind::Round {
            if a.abs() < 1e-9 {
                return Ok(self.p / 2.0);
            }
            if (a - 180.0).abs() < 1e-9 {
                return Ok(0.0);
            }
        }
        let pt = match self.reference.support(a.to_radians())? {
            Support::Point(p) => p,
            Support::Side(a, b) => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        };
        self.reference.s_of_point(pt.0, pt.1, 1e-6)
    }

    pub fn on_flat(&self, s: f64, margin: f64) -> bool {
        self.flats().iter().any(|&(a, b)| [-self.p, 0.0, self.p].iter().any(|sh| a + margin - 1e-9 <= s + sh && s + sh <= b - margin + 1e-9))
    }

    /// The unwrapped (lo, hi) developed intervals of the flats.
    pub fn flats(&self) -> Vec<(f64, f64)> {
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for q in self.reference.pieces.iter().filter(|q| q.line) {
            match merged.last_mut() {
                Some(m) if (m.1 - q.s0).abs() < 1e-9 => m.1 = q.s1,
                _ => merged.push((q.s0, q.s1)),
            }
        }
        if merged.len() > 1 && (merged[merged.len() - 1].1 - self.p).abs() < 1e-9 && merged[0].0.abs() < 1e-9 {
            let last = merged.pop().unwrap();
            merged[0].0 = last.0 - self.p;
        }
        merged
    }
}

fn pick<'a>(srcs: &[(&'a Obj, &str)]) -> Option<&'a Value> {
    srcs.iter().find_map(|(src, k)| src.get(*k).filter(|v| !blank_value(Some(v))))
}

/// The main the item states: `main_shape` round (`main_dia`) or flat oval (`main_w` x
/// `main_d`).
pub fn parse_main(fit: &Obj, item: &Item, std: &Standards) -> Res<Main> {
    let shape = if truthy(fit.get("main_shape")) { py_str(&fit["main_shape"]).trim().to_lowercase() } else { "round".into() };
    if shape == "round" {
        let d = fnum(pick(&[(fit, "main_dia"), (fit, "dia2")]), "main diameter (main_dia)", None, true, None, None)?;
        return Main::new(Kind::Round, (d, d), std);
    }
    if matches!(shape.as_str(), "oval" | "flat oval" | "flat_oval") {
        let w = fnum(pick(&[(fit, "main_w"), (item, "width")]), "flat oval main width (main_w)", None, true, None, None)?;
        let d = fnum(pick(&[(fit, "main_d"), (item, "depth")]), "flat oval main depth (main_d)", None, true, None, None)?;
        if (w - d).abs() < 1e-9 {
            return Err(format!("a flat oval main needs two different sizes (got {} x {}) - use main_shape round", fmt_g(w), fmt_g(d)));
        }
        return Main::new(Kind::FlatOval, (w, d), std);
    }
    Err(format!("main_shape {} is not round or oval", py_repr(&Value::String(shape))))
}

fn tap_section(t: &Tap, std: &Standards, seam_psi: Option<f64>) -> Res<Section> {
    match t.shape.as_str() {
        "round" | "shoe" => Section::round(t.dia, seam_psi.unwrap_or(PI), std),
        "oval" => Section::flat_oval(t.w, t.d, seam_psi, std),
        _ => Section::rect(t.w, t.d, seam_psi.unwrap_or(3.0 * PI / 2.0), std),
    }
}

// ---------------------------------------------------------------------------------
// planning one branch
// ---------------------------------------------------------------------------------

/// What kind of piece a planned tap is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanKind {
    Junction,
    Shoe,
    Opening,
}

/// One tap placed on the main.
pub struct TapPlan {
    pub tap: Tap,
    pub kind: PlanKind,
    pub attach: f64,
    /// (s in the reference's coordinate, z relative to the station)
    pub hole_ref: Vec<P2>,
    pub zlo: f64,
    pub zhi: f64,
    pub junction: Option<Junction>,
    pub br: Option<Section>,
    pub smp: Vec<Sample>,
    /// main axis -> open end, along the branch
    pub bl: f64,
    pub tmax: f64,
    pub shoe: Option<PatternResult>,
    /// the station, set by the allocator
    pub z: f64,
    /// the final (s, z)
    pub hole: Vec<P2>,
    pub s_lo: f64,
    pub s_hi: f64,
}

impl TapPlan {
    fn new(tap: Tap, kind: PlanKind, attach: f64, hole_ref: Vec<P2>, zlo: f64, zhi: f64) -> Self {
        Self { tap, kind, attach, hole_ref, zlo, zhi, junction: None, br: None, smp: Vec::new(), bl: 0.0, tmax: 0.0, shoe: None, z: 0.0, hole: Vec::new(), s_lo: 0.0, s_hi: 0.0 }
    }
}

/// A hole's s values slid by whole girths so its middle sits in [0, P).
fn wrap_mid(pts: Vec<P2>, p: f64) -> Vec<P2> {
    let lo = pts.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
    let k = ((lo + hi) / 2.0 / p).floor();
    pts.into_iter().map(|(s, z)| (s - k * p, z)).collect()
}

fn minmax(v: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    (v.clone().fold(f64::INFINITY, f64::min), v.fold(f64::NEG_INFINITY, f64::max))
}

fn plan_junction(main: &Main, tap: Tap, std: &Standards, rb: &RbStd, attach: f64) -> Res<TapPlan> {
    let th = tap.around.to_radians();
    let loc = main.local((PI + th).rem_euclid(TWO_PI), std)?;
    let rotated = rot_section(&loc, -th);
    let br = tap_section(&tap, std, None)?;
    let lab = format!("{} ({})", tap.label(), tap.describe());
    let (j, smp) = Junction::new(rotated, br.clone(), tap.angle, tap.offset, 0.0).and_then(|j| j.sample().map(|s| (j, s))).map_err(|e| format!("{lab}: {e}"))?;
    let (u0, v0) = loc.point(0.0);
    let c = main.reference.s_of_point(u0, v0, 1e-6)?;
    let (slo, shi) = minmax(smp.iter().map(|q| q.s));
    if shi - slo > main.p / 2.0 - 1e-6 {
        return Err(format!(
            "{lab}: its hole runs {} round the {} main ({} girth) - more than half way; use a smaller branch or a bigger main",
            shop_inches(shi - slo),
            main.describe(),
            shop_inches(main.p)
        ));
    }
    let hole = wrap_mid(smp.iter().map(|q| (q.s + c, q.z)).collect(), main.p);
    let tmax = smp.iter().map(|q| q.t).fold(f64::NEG_INFINITY, f64::max);
    let bl = if tap.length > 0.0 { tap.length } else { tmax + rb.branch_straight };
    if bl <= tmax + 1e-9 {
        return Err(format!(
            "{}: the branch length {} (main axis to the open end) does not clear its saddle, which reaches {} - make it longer, or leave it 0 for the automatic {}",
            tap.label(),
            shop_inches(bl),
            shop_inches(tmax),
            shop_inches(tmax + rb.branch_straight)
        ));
    }
    let (zlo, zhi) = minmax(hole.iter().map(|q| q.1));
    let mut tp = TapPlan::new(tap, PlanKind::Junction, attach, hole, zlo, zhi);
    tp.junction = Some(j);
    tp.br = Some(br);
    tp.smp = smp;
    tp.bl = bl;
    tp.tmax = tmax;
    Ok(tp)
}

fn plan_shoe(main: &Main, tap: Tap, std: &Standards, rb: &RbStd, attach: f64, seam_key: &str, end_key: &str) -> Res<TapPlan> {
    let lab = format!("{} (shoe {}\")", tap.label(), fmt_g(tap.dia));
    let d = if main.kind != Kind::Round {
        if tap.around.abs() > 1e-9 && (tap.around - 180.0).abs() > 1e-9 {
            return Err(format!("{lab}: a shoe sits on a FLAT of a flat-oval main - around must be 0 (top flat) or 180 (bottom flat), not {}", fmt_g(tap.around)));
        }
        let flat_span = main.major - main.minor;
        if tap.dia / 2.0 + attach > flat_span / 2.0 - 1e-9 {
            return Err(format!(
                "{lab}: the shoe is {} wide but the flat is only {} (the shoe and its {} attach flange must stay on the flat) - use a smaller shoe or a wider oval",
                shop_inches(tap.dia),
                shop_inches(flat_span),
                shop_inches(attach)
            ));
        }
        0.0
    } else {
        main.d
    };
    let straight = if tap.straight > 0.0 { tap.straight } else { rb.branch_straight };
    let mut fp = Map::new();
    fp.insert("dia".into(), json!(tap.dia));
    fp.insert("style".into(), json!("boot"));
    fp.insert("trunk_dia".into(), json!(d));
    fp.insert("straight_extra".into(), json!(straight));
    fp.insert("attach".into(), json!(attach));
    if let Some(l) = tap.lead {
        fp.insert("shoe_lead".into(), json!(l));
    }
    if let Some(h) = tap.height {
        fp.insert("shoe_height".into(), json!(h));
    }
    let mut it = Map::new();
    it.insert("seam".into(), json!(seam_key));
    it.insert("end".into(), json!(end_key));
    it.insert("fit_params".into(), Value::Object(fp));
    let res = shoe_tap_round(&it, std).map_err(|e| format!("{lab}: {e}"))?;
    let marker = res.blanks.iter().find(|b| b.meta.get("role").and_then(Value::as_str) == Some("hole_for_parent")).ok_or("the shoe has no hole")?;
    let pts: Vec<P2> = marker.outline.entities.iter().map(|e| e.endpoints().0).map(|p| (p.x, p.y)).collect();
    let shift = if main.kind == Kind::Round { main.s_at(tap.around)? - main.s_at(0.0)? } else { main.s_at(tap.around)? };
    let hole = wrap_mid(pts.into_iter().map(|(x, y)| (x + shift, y)).collect(), main.p);
    let (zlo, zhi) = minmax(hole.iter().map(|q| q.1));
    let mut tp = TapPlan::new(tap, PlanKind::Shoe, attach, hole, zlo, zhi);
    tp.shoe = Some(res);
    tp.bl = straight;
    Ok(tp)
}

/// Half an opening's developed width: R x asin(d / 2R) through the arc constant.
pub fn opening_arc(main: &Main, op: &Tap, std: &Standards) -> f64 {
    let r = main.radius();
    r * std.arc_radians((op.d / 2.0 / r).asin().to_degrees())
}

fn plan_opening(main: &Main, op: Tap, std: &Standards) -> Res<TapPlan> {
    if main.kind != Kind::Round {
        return Err(format!("{}: the saddle access panel goes on a round main (a flat-oval flat takes a flat plate)", op.label()));
    }
    let r = main.radius();
    if op.d / 2.0 >= r * 0.98 {
        return Err(format!("{}: the opening is {} across a {} main - it must be narrower than the main; make it smaller or use two openings", op.label(), shop_inches(op.d), shop_inches(main.d)));
    }
    let ha = opening_arc(main, &op, std);
    if 2.0 * (ha + op.lap) > main.p / 2.0 {
        return Err(format!(
            "{}: the opening plus its {} lap wraps {} of the {} girth - more than half way round; make the opening narrower or the lap smaller",
            op.label(),
            shop_inches(op.lap),
            shop_inches(2.0 * (ha + op.lap)),
            shop_inches(main.p)
        ));
    }
    let sc = main.s_at(op.around)?;
    let reference = vec![(sc - ha, -op.w / 2.0), (sc + ha, -op.w / 2.0), (sc + ha, op.w / 2.0), (sc - ha, op.w / 2.0)];
    let (lap, w) = (op.lap, op.w);
    Ok(TapPlan::new(op, PlanKind::Opening, lap, wrap_mid(reference, main.p), -w / 2.0, w / 2.0))
}

// ---------------------------------------------------------------------------------
// seam choice, overlap, stations
// ---------------------------------------------------------------------------------

/// Signed distance from `s0` to [lo, hi] on a circle of circumference `p` (negative =
/// inside).
fn circ_clear(s0: f64, lo: f64, hi: f64, p: f64) -> f64 {
    let mut best: Option<f64> = None;
    for sh in [-p, 0.0, p] {
        let (a, b) = (lo + sh, hi + sh);
        let d = if a <= s0 && s0 <= b { -(s0 - a).min(b - s0) } else { (s0 - a).abs().min((s0 - b).abs()) };
        best = Some(best.map_or(d, |x| x.min(d)));
    }
    best.unwrap()
}

/// The pieces of [lo, hi] that stay `clear` away from every hole interval.
fn free_gaps(lo: f64, hi: f64, intervals: &[(f64, f64)], clear: f64, p: f64) -> Vec<(f64, f64)> {
    let mut free = vec![(lo, hi)];
    for &(a, b) in intervals {
        for sh in [-p, 0.0, p] {
            let (x0, x1) = (a - clear + sh, b + clear + sh);
            let mut nf = Vec::new();
            for &(fa, fb) in &free {
                if x1 <= fa || x0 >= fb {
                    nf.push((fa, fb));
                    continue;
                }
                if x0 > fa {
                    nf.push((fa, x0));
                }
                if x1 < fb {
                    nf.push((x1, fb));
                }
            }
            free = nf;
        }
    }
    free.into_iter().filter(|f| f.1 - f.0 > 1e-9).collect()
}

/// Python's stable sort, widest first.
fn widest_first(mut free: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    free.sort_by(|a, b| (-(a.1 - a.0)).total_cmp(&(-(b.1 - b.0))));
    free
}

/// The seam's position in the reference's s and its clearance: a round main takes the
/// bottom when it clears every hole, else the middle of the widest free gap; a flat oval
/// a point on a flat; `forced` is a position the item asked for.
pub fn choose_seam(main: &Main, intervals: &[(f64, f64)], clear: f64, tangent_clear: f64, forced: Option<f64>) -> Res<(f64, f64)> {
    let p = main.p;
    let clearance = |s0: f64| if intervals.is_empty() { p / 2.0 } else { intervals.iter().map(|&(lo, hi)| circ_clear(s0, lo, hi, p)).fold(f64::INFINITY, f64::min) };
    if let Some(f) = forced {
        let c = clearance(f);
        if c < clear - 1e-9 {
            return Err(format!(
                "the seam you placed (main_seam_around) is only {} from a branch hole - it needs {} (the attach flange + the seam width); move it or leave it automatic",
                shop_inches(c.max(0.0)),
                shop_inches(clear)
            ));
        }
        return Ok((f.rem_euclid(p), c));
    }
    let mut cands: Vec<f64> = Vec::new();
    if main.kind == Kind::Round {
        cands.push(0.0);
        let free = widest_first(free_gaps(0.0, p, intervals, clear, p));
        cands.extend(free.iter().take(3).map(|&(fa, fb)| ((fa + fb) / 2.0).rem_euclid(p)));
    } else {
        for (a, b) in main.flats() {
            let free = free_gaps(a + tangent_clear, b - tangent_clear, intervals, clear, p);
            let mid = (a + b) / 2.0;
            for &(fa, fb) in &free {
                if fa - 1e-9 <= mid && mid <= fb + 1e-9 {
                    cands.push(mid.rem_euclid(p));
                }
            }
            let free = widest_first(free);
            cands.extend(free.iter().take(1).map(|&(fa, fb)| ((fa + fb) / 2.0).rem_euclid(p)));
        }
    }
    let mut bc: Option<f64> = None;
    for s0 in cands {
        let c = clearance(s0);
        if c >= clear - 1e-9 {
            return Ok((s0, c));
        }
        if bc.is_none_or(|b| c > b) {
            bc = Some(c);
        }
    }
    Err(format!(
        "no seam position clears every branch hole on the {} main - the best leaves {}, it needs {} (the attach flange + the seam width){}; use fewer or smaller branches, a bigger main, or move a branch round the main",
        main.describe(),
        shop_inches(bc.unwrap_or(0.0).max(0.0)),
        shop_inches(clear),
        if main.kind != Kind::Round { " and a flat-oval seam stays on a flat" } else { "" }
    ))
}

fn pt_seg(a: P2, b: P2, c: P2) -> f64 {
    let (dx, dy) = (c.0 - b.0, c.1 - b.1);
    let l2 = dx * dx + dy * dy;
    let f = if l2 <= 0.0 { 0.0 } else { (((a.0 - b.0) * dx + (a.1 - b.1) * dy) / l2).clamp(0.0, 1.0) };
    py_hypot(a.0 - (b.0 + f * dx), a.1 - (b.1 + f * dy))
}

fn seg_d(p: P2, q: P2, r: P2, s: P2) -> f64 {
    pt_seg(p, r, s).min(pt_seg(q, r, s)).min(pt_seg(r, p, q)).min(pt_seg(s, p, q))
}

fn inside(pt: P2, poly: &[P2]) -> bool {
    let (x, y) = pt;
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (x1, y1) = poly[i];
        let (x2, y2) = poly[(i + 1) % n];
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            c = !c;
        }
    }
    c
}

/// The smallest distance between two closed hole outlines on the developed main (s
/// periodic); 0 when they touch or one lies in the other.
pub fn poly_gap(a: &[P2], b: &[P2], p: f64) -> f64 {
    let mut best = f64::INFINITY;
    for sh in [-p, 0.0, p] {
        let bs: Vec<P2> = b.iter().map(|&(s, z)| (s + sh, z)).collect();
        if inside(a[0], &bs) || inside(bs[0], a) {
            return 0.0;
        }
        let (n, m) = (a.len(), bs.len());
        for i in 0..n {
            let (pp, q) = (a[i], a[(i + 1) % n]);
            for k in 0..m {
                let d = seg_d(pp, q, bs[k], bs[(k + 1) % m]);
                if d < best {
                    best = d;
                }
            }
        }
    }
    best
}

fn bbox_gap(a: &[P2], b: &[P2], p: f64) -> f64 {
    let (ax0, ax1) = minmax(a.iter().map(|q| q.0));
    let (bx0, bx1) = minmax(b.iter().map(|q| q.0));
    let (az0, az1) = minmax(a.iter().map(|q| q.1));
    let (bz0, bz1) = minmax(b.iter().map(|q| q.1));
    let mut best = f64::INFINITY;
    for sh in [-p, 0.0, p] {
        let dx = (ax0 - (bx1 + sh)).max((bx0 + sh) - ax1).max(0.0);
        let dz = (az0 - bz1).max(bz0 - az1).max(0.0);
        best = best.min(py_hypot(dx, dz));
    }
    best
}

/// Every tap placed on the main, with the main's own numbers.
pub struct MultiPlan {
    pub main: Main,
    pub taps: Vec<TapPlan>,
    pub l: f64,
    pub ea_key: String,
    pub eb_key: String,
    pub ea: f64,
    pub eb: f64,
    pub be_key: String,
    pub be: f64,
    pub seam_key: String,
    pub sa: f64,
    pub sb: f64,
    pub bsa: f64,
    pub bsb: f64,
    pub s0: f64,
    pub fin: Section,
    pub seam_around_deg: f64,
    pub web_extra: f64,
    pub opening_d: f64,
}

fn word_or<'a>(m: &'a Obj, k: &str, d: &'a str) -> String {
    m.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| d.to_string())
}

fn end_allow(std: &Standards, key: &str) -> Res<f64> {
    Ok(num(std.end(key)?, "allow", 0.0))
}

/// Place every tap on `main`: junctions, stations, length, the seam, the overlap checks.
pub fn plan_multi(item: &Item, std: &Standards, main: Main, taps: Vec<Tap>, fit: &Obj) -> Res<MultiPlan> {
    let rb = rb_std(std);
    let web_extra = g2_num(std, "multi_tap", "web_extra");
    let seam_key = word_or(item, "seam", OVAL_SEAM_DEFAULT);
    let seam = std.seam(&seam_key)?;
    let (sa, sb) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let bseam_key = word_or(fit, "branch_seam_type", &seam_key);
    let bseam = std.seam(&bseam_key).map_err(|_| format!("branch_seam_type {} is not a seam in the shop standards", py_repr(&Value::String(bseam_key.clone()))))?;
    let (bsa, bsb) = (num(bseam, "allow_a", 0.0), num(bseam, "allow_b", 0.0));
    let (ea_key, eb_key) = (word_or(item, "end_a", "raw"), word_or(item, "end_b", "raw"));
    let be_key = word_or(fit, "branch_end", "raw");
    let (ea, eb, be) = (end_allow(std, &ea_key)?, end_allow(std, &eb_key)?, end_allow(std, &be_key)?);
    let attach_all = fnum(fit.get("attach"), "attach flange", Some(rb.attach_allow), false, Some(0.0), None)?;
    let mut plans: Vec<TapPlan> = Vec::new();
    let opening_d = main.d;
    for t in taps {
        plans.push(match t.shape.as_str() {
            "shoe" => plan_shoe(&main, t, std, &rb, attach_all, &seam_key, &be_key)?,
            "opening" => plan_opening(&main, t, std)?,
            _ => plan_junction(&main, t, std, &rb, attach_all)?,
        });
    }

    // stations: explicit (from end A's DESIGN line), else packed from end A
    let ia = std.end(&ea_key).map(|e| num(e, "design_inset", 0.0)).unwrap_or(0.0);
    let gap = rb.main_margin;
    let mut cursor = gap;
    let mut seen_group: Vec<(i64, f64)> = Vec::new();
    for i in 0..plans.len() {
        let (tz, tg) = (plans[i].tap.z, plans[i].tap.group);
        if let Some(z) = tz {
            plans[i].z = z - ia;
            cursor = cursor.max(plans[i].z + plans[i].zhi + gap);
        } else if let Some(&(_, z)) = tg.and_then(|g| seen_group.iter().find(|(k, _)| *k == g)) {
            plans[i].z = z;
            cursor = cursor.max(plans[i].z + plans[i].zhi + gap);
        } else {
            let (lo, hi) = match tg {
                Some(g) => {
                    let mem: Vec<&TapPlan> = plans.iter().filter(|q| q.tap.group == Some(g) && q.tap.z.is_none()).collect();
                    (minmax(mem.iter().map(|q| q.zlo)).0, minmax(mem.iter().map(|q| q.zhi)).1)
                }
                None => (plans[i].zlo, plans[i].zhi),
            };
            plans[i].z = cursor - lo;
            cursor = plans[i].z + hi + gap;
            if let Some(g) = tg {
                seen_group.push((g, plans[i].z));
            }
        }
    }
    let mut l = fnum(item.get("length"), "main length", Some(0.0), false, Some(0.0), None)?;
    let auto_l = l <= 0.0;
    if auto_l {
        l = plans.iter().map(|tp| tp.z + tp.zhi).fold(f64::NEG_INFINITY, f64::max) + rb.main_margin;
    }
    for tp in &mut plans {
        tp.hole = tp.hole_ref.iter().map(|&(s, z)| (s, z + tp.z)).collect();
        let need = tp.attach + web_extra;
        let (lo, hi) = (tp.zlo + tp.z, tp.zhi + tp.z);
        if lo < need - 1e-9 {
            return Err(format!(
                "{} ({}): its hole starts {} from end A - it needs {} (the swedged-out attach flange) of solid main; move it to station {} or more",
                tp.tap.label(),
                tp.tap.describe(),
                shop_inches(lo.max(0.0)),
                shop_inches(need),
                shop_inches(need - tp.zlo)
            ));
        }
        if hi > l - need + 1e-9 {
            return Err(format!(
                "{} ({}): its hole ends {} from end A - off the {} main (it needs {} of solid main past the hole); make the main at least {} long{}",
                tp.tap.label(),
                tp.tap.describe(),
                shop_inches(hi),
                shop_inches(l),
                shop_inches(need),
                shop_inches(hi + need),
                if auto_l { ", or move the branch" } else { "" }
            ));
        }
    }
    // holes must not touch
    for i in 0..plans.len() {
        for k in i + 1..plans.len() {
            let (a, b) = (&plans[i], &plans[k]);
            let web = a.attach + b.attach + web_extra;
            if bbox_gap(&a.hole, &b.hole, main.p) >= web {
                continue;
            }
            let g = poly_gap(&a.hole, &b.hole, main.p);
            if g < web - 1e-9 {
                return Err(format!(
                    "{} ({}) and {} ({}) overlap: their holes are {} apart and the web between two holes must carry both swedged-out attach flanges ({}); move them apart along the main (z), turn one round the main (around), or use smaller branches",
                    a.tap.label(),
                    a.tap.describe(),
                    b.tap.label(),
                    b.tap.describe(),
                    shop_inches(g),
                    shop_inches(web)
                ));
            }
        }
    }
    // the seam
    let intervals: Vec<(f64, f64)> = plans.iter().map(|tp| minmax(tp.hole.iter().map(|q| q.0))).collect();
    let clear = plans.iter().map(|a| a.attach).fold(f64::NEG_INFINITY, f64::max) + sa.max(sb);
    let mut forced = None;
    if !blank_value(fit.get("main_seam_around")) {
        let ang = fnum(fit.get("main_seam_around"), "main_seam_around (degrees)", None, false, None, None)?;
        let f = main.s_at(ang)?;
        if main.kind != Kind::Round && !main.on_flat(f, 0.0) {
            return Err("on a flat-oval main the seam stays on a flat - main_seam_around is 0 (top flat) or 180 (bottom flat)".into());
        }
        forced = Some(f);
    }
    let (s0, _) = choose_seam(&main, &intervals, clear, sa.max(sb), forced)?;
    let p = main.p;
    for tp in &mut plans {
        let lo = minmax(tp.hole.iter().map(|q| q.0)).0;
        let k = ((lo - s0) / p).floor();
        tp.hole = tp.hole.iter().map(|&(s, z)| (s - s0 - k * p, z)).collect();
        (tp.s_lo, tp.s_hi) = minmax(tp.hole.iter().map(|q| q.0));
        if tp.s_hi > p + 1e-9 {
            return Err(format!("{}: its hole runs across the main's seam - move the seam (main_seam_around)", tp.tap.label()));
        }
    }
    let fin = reseam(&main.reference, s0)?;
    let seam_around_deg = main.reference.normal(s0).to_degrees().rem_euclid(360.0);
    Ok(MultiPlan { main, taps: plans, l, ea_key, eb_key, ea, eb, be_key, be, seam_key, sa, sb, bsa, bsb, s0, fin, seam_around_deg, web_extra, opening_d })
}

// ---------------------------------------------------------------------------------
// the pieces
// ---------------------------------------------------------------------------------

/// Fold lines at a rect branch's corners, from the open end to the saddle line.
fn rect_bends(blank: &mut Blank, br: &Section, smp: &[Sample], bl: f64, attach: f64, be: f64) {
    // a dict keyed by the rounded girth: first place kept, last value
    let mut top: Vec<(f64, f64)> = Vec::new();
    for q in smp {
        let g = crate::nest::py_round(q.g, 9);
        let y = bl - q.t + attach;
        match top.iter_mut().find(|(k, _)| *k == g) {
            Some(e) => e.1 = y,
            None => top.push((g, y)),
        }
    }
    for p in &br.pieces {
        if !p.line && p.r == 0.0 {
            let x = p.s0;
            if let Some(&(_, y)) = top.iter().find(|(g, _)| (g - x).abs() < 1e-6) {
                blank.bend_lines.push(Line::new(Pt::new(x, -be), Pt::new(x, y)));
            }
        }
    }
}

fn tag(n_taps: usize, tap: &Tap, name: &str) -> String {
    if n_taps == 1 { name.to_string() } else { format!("{name} {}", tap.n) }
}

fn n(v: f64) -> Value {
    crate::job::num_value(v)
}

/// The saddle plate over an opening: the opening grown by the lap on every side - a
/// cylinder develops flat, so a plain rectangle rolled to the main's radius.
fn access_plate(plan: &MultiPlan, tp: &TapPlan, std: &Standards) -> Res<Blank> {
    let op = &tp.tap;
    let ha = opening_arc(&plan.main, op, std);
    let w = 2.0 * (ha + op.lap);
    let h = op.w + 2.0 * op.lap;
    let mut b = Blank::new(tag(plan.taps.len(), op, "PLATE"), closed_path(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])?);
    for (k, v) in [
        ("piece", json!("PLATE")),
        ("role", json!("access_plate")),
        ("tap", json!(op.n)),
        ("roll_dia", n(plan.main.d)),
        ("lap", n(op.lap)),
        ("arc_width", n(w)),
        ("length", n(h)),
        ("opening_w", n(op.w)),
        ("opening_d", n(op.d)),
        ("around", n(op.around)),
        ("station", n(tp.z)),
        ("girth_class", json!("BRANCH")),
        ("girth_axis", json!("x")),
    ] {
        b.set(k, v);
    }
    Ok(b)
}

/// The pieces of a plan (the MAIN with every hole, then each tap's) and their notes.
pub fn multi_blanks(plan: &MultiPlan, std: &Standards) -> Res<(Vec<Blank>, Vec<String>)> {
    let mut notes = Vec::new();
    let mut branch_blanks = Vec::new();
    let mut holes: Vec<Path> = Vec::new();
    let nt = plan.taps.len();
    for tp in &plan.taps {
        let t = &tp.tap;
        holes.push(hole_path(&tp.hole)?);
        match tp.kind {
            PlanKind::Junction => {
                let tg = tag(nt, t, "BRANCH");
                let mut meta = Map::new();
                for (k, v) in [
                    ("piece", json!("BRANCH")),
                    ("tap", json!(t.n)),
                    ("shape", json!(t.shape)),
                    ("angle_deg", n(t.angle)),
                    ("branch_length", n(tp.bl)),
                    ("around", n(t.around)),
                    ("station", n(tp.z)),
                    ("offset", n(t.offset)),
                    ("attach_allow", n(tp.attach)),
                    ("girth_class", json!("BRANCH")),
                    ("girth_axis", json!("x")),
                ] {
                    meta.insert(k.into(), v);
                }
                if t.shape == "round" {
                    meta.insert("dia".into(), n(t.dia));
                } else {
                    meta.insert("w".into(), n(t.w));
                    meta.insert("d".into(), n(t.d));
                }
                let br = tp.br.as_ref().unwrap();
                let mut bb = branch_blank(&tp.smp, br, tp.bl, tp.attach, plan.be, StripAllow { seam_a: plan.bsa, seam_b: plan.bsb }, &tg, meta)?;
                if t.shape == "rect" {
                    rect_bends(&mut bb, br, &tp.smp, tp.bl, tp.attach, plan.be);
                }
                branch_blanks.push(bb);
                let tmin = tp.smp.iter().map(|q| q.t).fold(f64::INFINITY, f64::min);
                notes.push(format!(
                    "{tg}: {} at {} deg, station {}, {} deg round the main{}, {} from the main axis to its open end (saddle {} to {}), attach flange {}\" swedged out onto the main",
                    t.describe(),
                    fmt_g(t.angle),
                    shop_inches(tp.z),
                    fmt_g(t.around),
                    if t.offset.abs() > 1e-9 { format!(", offset {}", shop_inches(t.offset)) } else { String::new() },
                    shop_inches(tp.bl),
                    shop_inches(tmin),
                    shop_inches(tp.tmax),
                    fmt_g(tp.attach)
                ));
            }
            PlanKind::Opening => {
                branch_blanks.push(access_plate(plan, tp, std)?);
                notes.push(format!(
                    "PLATE {}: saddle plate over a {}\"x{}\" opening at station {}, {} deg round the main, lapped {} on every side, rolled to the main's {} diameter",
                    t.n,
                    fmt_g(t.w),
                    fmt_g(t.d),
                    shop_inches(tp.z),
                    fmt_g(t.around),
                    shop_inches(t.lap),
                    shop_inches(plan.main.d)
                ));
            }
            PlanKind::Shoe => {
                for b in &tp.shoe.as_ref().unwrap().blanks {
                    if b.meta.get("role").and_then(Value::as_str) == Some("hole_for_parent") {
                        continue;
                    }
                    let mut nb = b.clone();
                    if nt > 1 {
                        nb.name = format!("{} {}", b.name, t.n);
                    }
                    nb.set("tap", t.n);
                    nb.set_f64("around", t.around);
                    nb.set_f64("station", tp.z);
                    nb.set("shape", "shoe");
                    branch_blanks.push(nb);
                }
                notes.push(format!("SHOE {}: {}\" boot shoe at station {}, {} deg round the main, collar straight {}", t.n, fmt_g(t.dia), shop_inches(tp.z), fmt_g(t.around), shop_inches(tp.bl)));
            }
        }
    }
    let mut meta = Map::new();
    for (k, v) in [
        ("piece", json!("MAIN")),
        ("girth_class", json!("MAIN")),
        ("girth_axis", json!("x")),
        ("taps", json!(nt)),
        ("seam_around_deg", n(plan.seam_around_deg)),
        ("major", n(plan.main.dims.0)),
        ("minor", n(plan.main.dims.1)),
    ] {
        meta.insert(k.into(), v);
    }
    let body = main_blank(&plan.fin, plan.l, holes, (plan.ea, plan.eb), StripAllow { seam_a: plan.sa, seam_b: plan.sb }, meta)?;
    let mut out = vec![body];
    out.extend(branch_blanks);
    Ok((out, notes))
}

/// The MAIN cut round its girth when `fit_params.girth_pieces` asks for it (every hole
/// kept whole on one piece).
fn maybe_split_main(plan: &MultiPlan, blanks: Vec<Blank>, fit: &Obj, split_notes: &mut Vec<String>) -> Res<Vec<Blank>> {
    let nm = requested_pieces(fit.get("girth_pieces"), "MAIN")?;
    if nm <= 1 {
        return Ok(blanks);
    }
    let attach = plan.taps.iter().map(|tp| tp.attach).fold(f64::NEG_INFINITY, f64::max);
    let mut mains = split_main(&blanks[0], &plan.fin, nm, attach, (plan.ea, plan.eb), StripAllow { seam_a: plan.sa, seam_b: plan.sb })?;
    split_notes.push(format!("MAIN: {nm} equal pieces round its girth, seams turned clear of every branch hole"));
    mains.extend(blanks.into_iter().skip(1));
    Ok(mains)
}

/// The result of a plan: the pieces, the notes, FIRST ARTICLE.
pub fn finish_multi(plan: &MultiPlan, std: &Standards, pattern: &str, label: &str, fit: &Obj, extra_notes: &[String], extra_warnings: &[String]) -> Res<PatternResult> {
    let (blanks, notes) = multi_blanks(plan, std)?;
    let mut split_notes = Vec::new();
    let blanks = maybe_split_main(plan, blanks, fit, &mut split_notes)?;
    let seam = std.seam(&plan.seam_key)?;
    let seam_label = seam.get("label").map(py_str).unwrap_or_else(|| plan.seam_key.clone());
    let mut warns = vec![FIRST_ARTICLE.to_string()];
    if !split_notes.is_empty() {
        let most = blanks.iter().map(|b| b.meta.get("girth_pieces").and_then(Value::as_u64).unwrap_or(1)).max().unwrap_or(1);
        warns.push(split_warning(most as usize, &seam_label));
    }
    warns.extend(extra_warnings.iter().cloned());
    let opn = plan.taps.iter().all(|tp| tp.kind == PlanKind::Opening);
    let word = if opn { "opening" } else { "branch" };
    let nt = plan.taps.len();
    let plural = if nt == 1 { "" } else if opn { "s" } else { "es" };
    let wher = if (plan.seam_around_deg - 180.0).abs() < 1e-6 { "bottom".to_string() } else { format!("{:.1} deg round from the top", plan.seam_around_deg) };
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = vec![format!(
        "{label}: {nt} {word}{plural} on a {} x {} main; one MAIN blank carries every hole, main seam at the {wher}.",
        plan.main.describe(),
        shop_inches(plan.l)
    )];
    res.notes.extend(extra_notes.iter().cloned());
    res.notes.extend(notes);
    res.notes.push(format!("Seams {seam_label} ({}/{}); main ends {}/{}, branch end {}.", fmt_g(plan.sa), fmt_g(plan.sb), plan.ea_key, plan.eb_key, plan.be_key));
    res.notes.extend(split_notes.iter().map(|s| format!("N-PIECE WRAP - {s}")));
    res.warnings = warns;
    res.kind = label.to_string();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// taps on a rect duct
// ---------------------------------------------------------------------------------

/// The four flats of a one-piece rect wrap in strip order, the closing seam on a width
/// face / on a depth face.
const RECT_FACE_ORDER: [&str; 4] = ["width1", "depth1", "width2", "depth2"];
const RECT_FACE_ORDER_DEPTH_SEAM: [&str; 4] = ["depth2", "width1", "depth1", "width2"];

/// What a tap on a rect face is cut as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RectKind {
    Rect90,
    Junction,
    Shoe,
}

/// One tap placed on a rect face.
pub struct RectTapPlan {
    pub tap: Tap,
    pub kind: RectKind,
    /// blank coordinates (x across the wrap, y along)
    pub hole: Vec<P2>,
    pub z: f64,
    pub br: Option<Section>,
    pub smp: Vec<Sample>,
    pub attach: f64,
    pub shoe: Option<PatternResult>,
}

/// The rect duct (one-piece wrap) and its taps.
pub struct RectPlan {
    pub p: crate::params::DuctParams,
    pub body: Blank,
    pub taps: Vec<RectTapPlan>,
    pub seam_key: String,
    pub warnings: Vec<String>,
}

/// The rect duct laid with `face` on +u (the junction frame).
fn rect_face_section(face: &str, w: f64, d: f64, std: &Standards) -> Res<Section> {
    if face.starts_with("width") { Section::rect(d, w, 3.0 * PI / 2.0, std) } else { Section::rect(w, d, 3.0 * PI / 2.0, std) }
}

/// The 4 (x0, x1) flat sides of a one-piece wrap strip, in strip order.
fn flat_segments(body: &Blank) -> Res<Vec<(f64, f64)>> {
    let flats: Vec<(f64, f64)> = body
        .meta
        .get("segments")
        .and_then(Value::as_array)
        .map(|segs| segs.iter().filter(|s| s[0] == "flat").map(|s| (s[1].as_f64().unwrap_or(0.0), s[2].as_f64().unwrap_or(0.0))).collect())
        .unwrap_or_default();
    if flats.len() != 4 {
        return Err(format!("expected 4 flat sides on a one_piece trunk wrap, got {} \u{2014} tee_rect only supports construction='one_piece'", flats.len()));
    }
    Ok(flats)
}

fn shoe_fp(t: &Tap, rb: &RbStd, attach: f64, trunk: f64) -> Map<String, Value> {
    let mut fp = Map::new();
    fp.insert("dia".into(), json!(t.dia));
    fp.insert("style".into(), json!("boot"));
    fp.insert("trunk_dia".into(), json!(trunk));
    fp.insert("straight_extra".into(), json!(if t.straight > 0.0 { t.straight } else { rb.branch_straight }));
    fp.insert("attach".into(), json!(attach));
    if let Some(l) = t.lead {
        fp.insert("shoe_lead".into(), json!(l));
    }
    if let Some(h) = t.height {
        fp.insert("shoe_height".into(), json!(h));
    }
    fp
}

/// One tap ready to place: its kind, branch section, samples, face-relative hole and
/// shoe.
type Prep = (Tap, RectKind, Option<Section>, Vec<Sample>, Vec<P2>, Option<PatternResult>);

/// Place the taps on a rect duct's faces: stations, the duct length, the wrap with its
/// seam off the tapped faces, each hole on its face, the clearances.
pub fn plan_rect(item: &Item, std: &Standards, taps: Vec<Tap>, fit: &Obj) -> Res<RectPlan> {
    let rb = rb_std(std);
    let need = || "the rect duct needs its width and depth (item width / depth, inches)".to_string();
    let num_of = |k: &str| -> Res<f64> {
        match item.get(k) {
            Some(Value::Number(n)) => n.as_f64().ok_or_else(need),
            Some(Value::String(s)) => s.trim().parse::<f64>().map_err(|_| need()),
            _ => Err(need()),
        }
    };
    let (w, d) = (num_of("width")?, num_of("depth")?);
    if w <= 0.0 || d <= 0.0 {
        return Err(format!("width {} and depth {} must be more than 0", fmt_g(w), fmt_g(d)));
    }
    let seam_key = word_or(item, "seam", "pittsburgh");
    let (end_a, end_b) = (word_or(item, "end_a", "s_and_drive"), word_or(item, "end_b", "s_and_drive"));
    let ia = num(std.end(&end_a)?, "design_inset", 0.0);
    let attach = fnum(fit.get("attach"), "attach flange", Some(rb.attach_allow), false, Some(0.0), None)?;
    let mut l = fnum(item.get("length"), "duct length", Some(0.0), false, Some(0.0), None)?;
    let branch_end = word_or(fit, "branch_end", "raw");
    // per tap: the face-relative hole at station 0 (x across, y along)
    let mut prep: Vec<Prep> = Vec::new();
    for t in taps {
        if !FACES.contains(&t.face.as_str()) {
            return Err(format!("{}: face {} is not one of {}", t.label(), py_repr(&Value::String(t.face.clone())), FACES.join(", ")));
        }
        match t.shape.as_str() {
            "rect" => {
                if (t.angle - 90.0).abs() > 1e-9 {
                    return Err(format!("{}: a rect tap is square to its face (angle 90) - use a round or oval branch for an angled one", t.label()));
                }
                let (across, along) = (t.d, t.w);
                let geo = vec![(t.offset - across / 2.0, -along / 2.0), (t.offset + across / 2.0, -along / 2.0), (t.offset + across / 2.0, along / 2.0), (t.offset - across / 2.0, along / 2.0)];
                prep.push((t, RectKind::Rect90, None, Vec::new(), geo, None));
            }
            "shoe" => {
                let mut it = Map::new();
                it.insert("seam".into(), json!(seam_key));
                it.insert("end".into(), json!(branch_end));
                it.insert("fit_params".into(), Value::Object(shoe_fp(&t, &rb, attach, 0.0)));
                let res = shoe_tap_round(&it, std).map_err(|e| format!("{} (shoe {}\"): {e}", t.label(), fmt_g(t.dia)))?;
                let marker = res.blanks.iter().find(|b| b.meta.get("role").and_then(Value::as_str) == Some("hole_for_parent")).ok_or("the shoe has no hole")?;
                let geo: Vec<P2> = marker.outline.entities.iter().map(|e| e.endpoints().0).map(|p| (p.x + t.offset, p.y)).collect();
                prep.push((t, RectKind::Shoe, None, Vec::new(), geo, Some(res)));
            }
            _ => {
                let sec = rect_face_section(&t.face, w, d, std)?;
                let br = tap_section(&t, std, None)?;
                let smp = Junction::new(sec, br.clone(), t.angle, t.offset, 0.0)
                    .and_then(|j| j.sample())
                    .map_err(|e| format!("{} ({}) on the {} face: {e}", t.label(), t.describe(), t.face))?;
                let geo = smp.iter().map(|q| (q.y, q.z)).collect();
                prep.push((t, RectKind::Junction, Some(br), smp, geo, None));
            }
        }
    }
    let gap = rb.main_margin;
    let mut cursor = gap;
    let mut zs: Vec<f64> = Vec::new();
    let mut seen: Vec<(i64, f64)> = Vec::new();
    for (t, _, _, _, geo, _) in &prep {
        let (lo, hi) = minmax(geo.iter().map(|q| q.1));
        let z = if let Some(z) = t.z {
            cursor = cursor.max(z - ia + hi + gap);
            z - ia
        } else if let Some(&(_, z)) = t.group.and_then(|g| seen.iter().find(|(k, _)| *k == g)) {
            cursor = cursor.max(z + hi + gap);
            z
        } else {
            let z = cursor - lo;
            cursor = z + hi + gap;
            if let Some(g) = t.group {
                seen.push((g, z));
            }
            z
        };
        zs.push(z);
    }
    if l <= 0.0 {
        l = zs.iter().zip(&prep).map(|(z, (_, _, _, _, geo, _))| z + minmax(geo.iter().map(|q| q.1)).1).fold(f64::NEG_INFINITY, f64::max) + gap;
    }
    // every tapped flat clear of the closing seam where one axis holds them all
    let all_width = prep.iter().all(|(t, ..)| t.face.starts_with("width"));
    let seam_side = if all_width && !prep.is_empty() { "depth" } else { "width" };
    let depths = (crate::patterns::tees::flange_depth(item.get("end_a_flange"))?, crate::patterns::tees::flange_depth(item.get("end_b_flange"))?);
    let p = crate::patterns::tees::params(item, std, w, d, l, (&end_a, &end_b), depths, seam_side);
    let result = crate::patterns::straight_rect::straight_rect(&p, std)?;
    let body = result.blanks[0].clone();
    let flats = flat_segments(&body)?;
    let order = if seam_side == "width" { RECT_FACE_ORDER } else { RECT_FACE_ORDER_DEPTH_SEAM };
    let a_start = p.end_allowances(std)?.0;
    let mut plans: Vec<RectTapPlan> = Vec::new();
    for (z, (t, kind, br, smp, geo, shoe)) in zs.into_iter().zip(prep) {
        let (x0, x1) = flats[order.iter().position(|f| *f == t.face).unwrap()];
        let span = x1 - x0;
        let cx = (x0 + x1) / 2.0;
        let hole: Vec<P2> = geo.iter().map(|&(x, y)| (cx + x, a_start + z + y)).collect();
        let (xlo, xhi) = minmax(hole.iter().map(|q| q.0));
        let (ylo, yhi) = minmax(hole.iter().map(|q| q.1));
        if xlo < x0 + attach - 1e-9 || xhi > x1 - attach + 1e-9 {
            return Err(format!(
                "{} ({}) on the {} face: it runs {} too far toward a fold - the {} face has to keep {} of solid metal (the swedged-out attach flange) on each side of the hole; use a smaller branch or move it toward the middle of the face",
                t.label(),
                t.describe(),
                t.face,
                shop_inches((x0 + attach - xlo).max(xhi - (x1 - attach))),
                shop_inches(span),
                shop_inches(attach)
            ));
        }
        if ylo < a_start + attach - 1e-9 || yhi > a_start + l - attach + 1e-9 {
            return Err(format!(
                "{} ({}): its hole runs from {} to {} along a {} duct - it needs {} of solid duct past each end; lengthen the duct or move the branch",
                t.label(),
                t.describe(),
                shop_inches(ylo - a_start),
                shop_inches(yhi - a_start),
                shop_inches(l),
                shop_inches(attach)
            ));
        }
        plans.push(RectTapPlan { tap: t, kind, hole, z, br, smp, attach, shoe });
    }
    for i in 0..plans.len() {
        for k in i + 1..plans.len() {
            let (a, b) = (&plans[i], &plans[k]);
            if a.tap.face != b.tap.face {
                continue;
            }
            let web = a.attach + b.attach;
            let g = poly_gap(&a.hole, &b.hole, 1.0e9);
            if g < web - 1e-9 {
                return Err(format!(
                    "{} ({}) and {} ({}) overlap on the {} face: their holes are {} apart and the web between two holes must carry both swedged-out attach flanges ({}); move them apart (z / offset), put one on another face, or use smaller branches",
                    a.tap.label(),
                    a.tap.describe(),
                    b.tap.label(),
                    b.tap.describe(),
                    a.tap.face,
                    shop_inches(g),
                    shop_inches(web)
                ));
            }
        }
    }
    let warnings = p.warnings(std);
    Ok(RectPlan { p, body, taps: plans, seam_key, warnings })
}

/// The pieces of a rect plan: the BODY (through the straight duct's own notch pass,
/// every hole in it), then each tap's.
pub fn rect_blanks(plan: &RectPlan, item: &Item, std: &Standards, fit: &Obj) -> Res<(Vec<Blank>, Vec<String>, Vec<Value>)> {
    let rb = rb_std(std);
    let bseam_key = word_or(fit, "branch_seam_type", &plan.seam_key);
    let bseam = std.seam(&bseam_key)?;
    let (bsa, bsb) = (num(bseam, "allow_a", 0.0), num(bseam, "allow_b", 0.0));
    let be_key = word_or(fit, "branch_end", "raw");
    let be_rect_key = word_or(fit, "branch_end", "s_and_drive");
    let many = plan.taps.len() > 1;
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut holes = Vec::new();
    // the rect taps' branches with their holes, for the seam map
    let mut rect_branches: Vec<(usize, crate::geometry::Path, String)> = Vec::new();
    for rp in &plan.taps {
        let t = &rp.tap;
        let tag = |nm: &str| if many { format!("{nm} {}", t.n) } else { nm.to_string() };
        holes.push(hole_path(&rp.hole)?);
        match rp.kind {
            RectKind::Rect90 => {
                let ln = if t.length > 0.0 { t.length } else { rb.branch_straight };
                let depth = crate::patterns::tees::flange_depth(fit.get("branch_flange"))?;
                let mut bb = crate::patterns::tees::branch_blank(item, std, t.d, t.w, ln, &be_rect_key, depth, &tag("BRANCH"))?;
                bb.set("tap", t.n);
                bb.set("face", t.face.clone());
                bb.set_f64("station", rp.z);
                bb.set("shape", "rect");
                bb.set("piece", "BRANCH");
                out.push(bb);
                rect_branches.push((out.len(), holes.last().cloned().unwrap_or_default(), format!("hole {}", t.n)));
                notes.push(format!(
                    "{}: {}\"x{}\" rect tap on the {} face at station {}, {} long, male attach tab on the duct side (the rect tee's construction).",
                    tag("BRANCH"),
                    fmt_g(t.d),
                    fmt_g(t.w),
                    t.face,
                    shop_inches(rp.z),
                    shop_inches(ln)
                ));
            }
            RectKind::Junction => {
                let tmax = rp.smp.iter().map(|q| q.t).fold(f64::NEG_INFINITY, f64::max);
                let ln = if t.length > 0.0 { t.length } else { rb.branch_straight };
                let bl = tmax + ln;
                let mut meta = Map::new();
                for (k, v) in [
                    ("piece", json!("BRANCH")),
                    ("tap", json!(t.n)),
                    ("shape", json!(t.shape)),
                    ("angle_deg", n(t.angle)),
                    ("branch_length", n(bl)),
                    ("face", json!(t.face)),
                    ("station", n(rp.z)),
                    ("offset", n(t.offset)),
                    ("attach_allow", n(rp.attach)),
                    ("girth_class", json!("BRANCH")),
                    ("girth_axis", json!("x")),
                ] {
                    meta.insert(k.into(), v);
                }
                if t.shape == "round" {
                    meta.insert("dia".into(), n(t.dia));
                } else {
                    meta.insert("w".into(), n(t.w));
                    meta.insert("d".into(), n(t.d));
                }
                let bb = branch_blank(&rp.smp, rp.br.as_ref().unwrap(), bl, rp.attach, end_allow(std, &be_key)?, StripAllow { seam_a: bsa, seam_b: bsb }, &tag("BRANCH"), meta)?;
                out.push(bb);
                notes.push(format!(
                    "{}: {} at {} deg on the {} face, station {}, {} straight past the saddle, attach flange {}\" swedged out onto the face",
                    tag("BRANCH"),
                    t.describe(),
                    fmt_g(t.angle),
                    t.face,
                    shop_inches(rp.z),
                    shop_inches(ln),
                    fmt_g(rp.attach)
                ));
            }
            RectKind::Shoe => {
                for b in &rp.shoe.as_ref().unwrap().blanks {
                    if b.meta.get("role").and_then(Value::as_str) == Some("hole_for_parent") {
                        continue;
                    }
                    let mut nb = b.clone();
                    if many {
                        nb.name = format!("{} {}", b.name, t.n);
                    }
                    nb.set("tap", t.n);
                    nb.set("face", t.face.clone());
                    nb.set_f64("station", rp.z);
                    nb.set("shape", "shoe");
                    out.push(nb);
                }
                notes.push(format!("SHOE {}: {}\" boot shoe on the {} face at station {}", t.n, fmt_g(t.dia), t.face, shop_inches(rp.z)));
            }
        }
    }
    let p = &plan.p;
    let spec = crate::notch::spec_from_blank(&plan.body, std, &p.end_a, &p.end_b, p.end_a_depth, p.end_b_depth)?;
    let mut nb = crate::notch::notched_outline(&spec);
    nb.name = "BODY".into();
    nb.holes = holes;
    nb.set("piece", "BODY");
    nb.set("taps", plan.taps.len());
    nb.set("girth_class", "BODY");
    let mut all = vec![nb];
    all.extend(out);
    let joints = crate::patterns::tees::tap_seam_map(&mut all, 0, &rect_branches, std, &plan.seam_key)?;
    Ok((all, notes, joints))
}

/// The result of a rect plan.
pub fn finish_rect(plan: &RectPlan, item: &Item, std: &Standards, pattern: &str, label: &str, fit: &Obj, extra_notes: &[String], extra_warnings: &[String]) -> Res<PatternResult> {
    let (blanks, notes, joints) = rect_blanks(plan, item, std, fit)?;
    let p = &plan.p;
    let nt = plan.taps.len();
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = vec![format!(
        "{label}: {nt} tap{} on a {}\"x{}\" x {} duct (one-piece wrap); the BODY carries every hole, cut through the straight duct's own notch pass.",
        if nt != 1 { "s" } else { "" },
        fmt_g(p.width),
        fmt_g(p.depth),
        shop_inches(p.length)
    )];
    res.notes.extend(extra_notes.iter().cloned());
    res.notes.extend(notes);
    res.warnings = vec![FIRST_ARTICLE.to_string()];
    res.warnings.extend(plan.warnings.iter().cloned());
    res.warnings.extend(extra_warnings.iter().cloned());
    res.kind = label.to_string();
    res.joints = joints;
    Ok(res)
}

// =================================================================================
// the fittings
// =================================================================================

fn fit_of(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// A plan with what its builder finishes it with: the fit params, the label, the extra
/// notes and warnings.
pub type Planned<P> = (P, Obj, String, Vec<String>, Vec<String>);

/// The plan (and the words) `build_round_multi_tap` finishes.
pub fn plan_round_multi_tap(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let main = parse_main(&fit, item, std)?;
    let taps = taps_from_fit(&fit, "round", 200)?;
    let plan = plan_multi(item, std, main, taps, &fit)?;
    let extra = ["Each branch is developed by the parallel-line method against the main (the same junction as a round tee); the MAIN is one blank with every hole cut in it.".to_string()];
    Ok((plan, fit, "Multi tap".to_string(), extra.to_vec(), Vec::new()))
}

/// One round or flat-oval main and N branches (round, oval, rect, shoe), each at a
/// station, round the main, offset sideways, at an angle.
pub fn build_round_multi_tap(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_round_multi_tap(item, std)?;
    finish_multi(&plan, std, "round_multi_tap", &label, &fit, &extra, &warn)
}

/// The plan (and the words) `build_rect_multi_tap` finishes.
pub fn plan_rect_multi_tap(item: &Item, std: &Standards) -> Res<Planned<RectPlan>> {
    let fit = fit_of(item);
    let taps = taps_from_fit(&fit, "rect", 200)?;
    let plan = plan_rect(item, std, taps, &fit)?;
    Ok((plan, fit, "Rect multi tap".to_string(), Vec::new(), Vec::new()))
}

/// A one-piece rect wrap carrying N rect taps, round or oval branches and shoes on
/// chosen faces, each with its hole in its face.
pub fn build_rect_multi_tap(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_rect_multi_tap(item, std)?;
    finish_rect(&plan, item, std, "rect_multi_tap", &label, &fit, &extra, &warn)
}

/// Python's truth of a yes / no field (`double`, ...): blank takes `default`.
fn yes(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::String(s)) if s.is_empty() => default,
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "y" | "on" | "double"),
        Some(v) => truthy(Some(v)),
    }
}

/// `fit[k] or d`: a blank, zero or false value takes `d`.
fn or_value(fit: &Obj, k: &str, d: Value) -> Value {
    fit.get(k).filter(|v| truthy(Some(v))).cloned().unwrap_or(d)
}

/// The station an item names (`position` / `station`, from end A); 0 is none.
fn station(fit: &Obj, item: &Obj) -> Res<Option<f64>> {
    let v = pick(&[(fit, "position"), (item, "position"), (fit, "station"), (item, "station")]);
    if blank_value(v) {
        return Ok(None);
    }
    let z = fnum(v, "position (station from end A)", None, false, Some(0.0), None)?;
    Ok(if z > 0.0 { Some(z) } else { None })
}

/// The branch (or the pair, `double`) whose side is tangent to a round main.
fn tangent_taps(main: &Main, fit: &Obj, default_angle: f64) -> Res<Vec<Tap>> {
    if main.kind != Kind::Round {
        return Err("a tangential branch goes on a ROUND main (main_shape round)".into());
    }
    let word = if truthy(fit.get("branch_shape")) { py_str(&fit["branch_shape"]) } else { "round".into() };
    let shape = shape_of(word.trim().to_lowercase().as_str()).filter(|s| matches!(*s, "round" | "rect")).ok_or("branch_shape must be round or rect (a box)")?;
    let angle = fnum(fit.get("angle"), "branch angle", Some(default_angle), false, Some(5.0), Some(90.0))?;
    let mut raw = Map::new();
    raw.insert("shape".into(), json!(shape));
    raw.insert("angle".into(), json!(angle));
    raw.insert("length".into(), or_value(fit, "branch_length", json!(0.0)));
    raw.insert("around".into(), json!(fnum(fit.get("around"), "around", Some(0.0), false, None, None)?));
    let half = if shape == "round" {
        raw.insert("dia".into(), fit.get("dia").cloned().unwrap_or(Value::Null));
        fnum(fit.get("dia"), "branch diameter (dia)", None, true, None, None)? / 2.0
    } else {
        raw.insert("w".into(), fit.get("branch_width").cloned().unwrap_or(Value::Null));
        raw.insert("d".into(), fit.get("branch_depth").cloned().unwrap_or(Value::Null));
        let h = fnum(fit.get("branch_depth"), "box depth across the main (branch_depth)", None, true, None, None)? / 2.0;
        fnum(fit.get("branch_width"), "box width along the main (branch_width)", None, true, None, None)?;
        h
    };
    let r = main.radius();
    if half > r + 1e-9 {
        return Err(format!(
            "the branch is {} across and the main is only {} - a tangential branch has to be no wider than the main; use a smaller branch or a bigger main",
            shop_inches(2.0 * half),
            shop_inches(main.d)
        ));
    }
    let tw = if blank_value(fit.get("tangent")) { "yes".to_string() } else { py_str(&fit["tangent"]) };
    let tangent = !matches!(tw.trim().to_lowercase().as_str(), "no" | "0" | "false" | "off" | "offset");
    let e = if tangent { r - half } else { fnum(fit.get("offset"), "branch offset (offset)", Some(0.0), false, None, None)? };
    let side = if truthy(fit.get("side")) { py_str(&fit["side"]).trim().to_lowercase() } else { "left".into() };
    if side != "left" && side != "right" {
        return Err("side is left or right (which side of the main the branch is tangent to)".into());
    }
    let sgn = if side == "left" { 1.0 } else { -1.0 };
    let z = station(fit, &Map::new())?;
    let one = |n: usize, off: f64| -> Res<Tap> {
        let mut t = raw.clone();
        t.insert("offset".into(), json!(off));
        if let Some(z) = z {
            t.insert("z".into(), json!(z));
        }
        let mut tap = parse_tap(&Value::Object(t), n, None)?;
        tap.group = Some(0);
        Ok(tap)
    };
    let mut taps = vec![one(1, sgn * e)?];
    if yes(fit.get("double"), false) {
        taps.push(one(2, -sgn * e)?);
    }
    Ok(taps)
}

fn plan_tangential(item: &Item, std: &Standards, default_angle: f64, what: &str) -> Res<(MultiPlan, Vec<String>)> {
    let fit = fit_of(item);
    let mut f2 = fit.clone();
    f2.insert("main_shape".into(), json!("round"));
    let main = parse_main(&f2, item, std)?;
    let taps = tangent_taps(&main, &fit, default_angle)?;
    let e = taps[0].offset;
    let r = main.radius();
    let plan = plan_multi(item, std, main, taps, &fit)?;
    let extra = vec![
        format!(
            "{what}: the branch side is TANGENT to the main - the branch axis sits {} off the main's axis (R {} - the branch's across half), so its outer element runs out along the main's tangent line where the saddle height is 0.",
            shop_inches(e.abs()),
            shop_inches(r)
        ),
        "The saddle curve is the parallel-line development of the branch against the main (element length t = sqrt(R^2 - Y^2) at 90 deg, Y = offset + q), the hole is the same curve on the main.".to_string(),
    ];
    Ok((plan, extra))
}

/// The plan (and the words) `build_tangential_saddle` finishes.
pub fn plan_tangential_saddle(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let what = if yes(fit.get("double"), false) { "Double offsetting saddle" } else { "Tangential saddle" };
    let (plan, extra) = plan_tangential(item, std, 90.0, what)?;
    Ok((plan, fit, what.to_string(), extra.to_vec(), Vec::new()))
}

/// A round or box branch whose side is tangent to a round main, square or lateral,
/// single or a double offsetting pair.
pub fn build_tangential_saddle(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_tangential_saddle(item, std)?;
    finish_multi(&plan, std, "tangential_saddle", &label, &fit, &extra, &warn)
}

/// A flat-oval main from `main_w` x `main_d` (else the item's width x depth).
fn oval_main(item: &Item, std: &Standards) -> Res<Main> {
    let fit = fit_of(item);
    let mut f = Map::new();
    f.insert("main_shape".into(), json!("oval"));
    f.insert("main_w".into(), fit.get("main_w").cloned().unwrap_or(Value::Null));
    f.insert("main_d".into(), fit.get("main_d").cloned().unwrap_or(Value::Null));
    parse_main(&f, item, std)
}

/// One branch's fields from fit_params (`sfx` "" or "_b", each falling back to the
/// unsuffixed field).
fn branch_raw(fit: &Obj, sfx: &str, base_angle: f64) -> Res<Map<String, Value>> {
    let k = |key: &str| format!("{key}{sfx}");
    let word = fit.get(&k("branch_shape")).filter(|v| truthy(Some(v))).or_else(|| fit.get("branch_shape").filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_else(|| "round".into());
    let shape = shape_of(word.trim().to_lowercase().as_str()).filter(|s| matches!(*s, "round" | "oval")).ok_or("branch_shape must be round or oval")?;
    let mut raw = Map::new();
    raw.insert("shape".into(), json!(shape));
    raw.insert("angle".into(), json!(base_angle));
    raw.insert("length".into(), fit.get(&k("branch_length")).filter(|v| truthy(Some(v))).or_else(|| fit.get("branch_length").filter(|v| truthy(Some(v)))).cloned().unwrap_or(json!(0.0)));
    let own_or = |key: &str| {
        let v = fit.get(&k(key));
        if blank_value(v) { fit.get(key).cloned().unwrap_or(Value::Null) } else { v.cloned().unwrap() }
    };
    if shape == "round" {
        raw.insert("dia".into(), own_or("dia"));
    } else {
        raw.insert("w".into(), own_or("branch_width"));
        raw.insert("d".into(), own_or("branch_depth"));
    }
    Ok(raw)
}

/// The plan (and the words) `build_oval_cross` finishes.
pub fn plan_oval_cross(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let main = oval_main(item, std)?;
    let angle = fnum(fit.get("angle"), "branch angle", Some(90.0), false, Some(5.0), Some(90.0))?;
    let z = station(&fit, item)?;
    let offs = fnum(fit.get("branch_offset"), "branch offset", Some(0.0), false, None, None)?;
    let mut taps = Vec::new();
    for (i, (sfx, around)) in [("", 0.0), ("_b", 180.0)].into_iter().enumerate() {
        let mut raw = branch_raw(&fit, sfx, angle)?;
        raw.insert("around".into(), json!(around));
        raw.insert("offset".into(), json!(offs));
        if let Some(z) = z {
            raw.insert("z".into(), json!(z));
        }
        let mut t = parse_tap(&Value::Object(raw), i + 1, None)?;
        t.group = Some(0);
        taps.push(t);
    }
    let (da, db) = (taps[0].describe(), taps[1].describe());
    let md = main.describe();
    let plan = plan_multi(item, std, main, taps, &fit)?;
    let extra = [format!(
        "Oval cross: {da} on the top flat and {db} on the bottom flat of the {md} main, one station ({}); the main seam stays on a flat clear of both holes.",
        if da == db { "equal" } else { "REDUCING" }
    )];
    Ok((plan, fit, "Flat oval cross".to_string(), extra.to_vec(), Vec::new()))
}

/// A flat-oval main with a branch on each flat at one station, equal or reducing.
pub fn build_oval_cross(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_oval_cross(item, std)?;
    finish_multi(&plan, std, "oval_cross", &label, &fit, &extra, &warn)
}

/// The plan (and the words) `build_oval_shoe` finishes.
pub fn plan_oval_shoe(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let main = oval_main(item, std)?;
    let dia = fnum(fit.get("dia"), "shoe diameter (dia)", None, true, None, None)?;
    let z = station(&fit, item)?;
    let n = if yes(fit.get("double"), false) { 2 } else { 1 };
    let mut taps = Vec::new();
    for i in 0..n {
        let mut raw = Map::new();
        let straight = fit.get("straight_extra").filter(|v| truthy(Some(v))).or_else(|| fit.get("straight").filter(|v| truthy(Some(v)))).cloned().unwrap_or(json!(0.0));
        for (k, v) in [("shape", json!("shoe")), ("dia", json!(dia)), ("around", json!(180.0 * i as f64)), ("straight", straight), ("lead", fit.get("shoe_lead").cloned().unwrap_or(Value::Null)), ("height", fit.get("shoe_height").cloned().unwrap_or(Value::Null))] {
            if !blank_value(Some(&v)) {
                raw.insert(k.into(), v);
            }
        }
        if let Some(z) = z {
            raw.insert("z".into(), json!(z));
        }
        let mut t = parse_tap(&Value::Object(raw), i + 1, None)?;
        t.group = Some(0);
        taps.push(t);
    }
    let md = main.describe();
    let plan = plan_multi(item, std, main, taps, &fit)?;
    let s = if n > 1 { "s" } else { "" };
    let extra = [format!(
        "Oval boot shoe{s}: {}\" boot shoe{s} (the 90 deg shoe tap, round_branch.shoe_lead / shoe_height) on the flat {} of the {md} main; the hole is cut in the flat wall.",
        fmt_g(dia),
        if n > 1 { "sides" } else { "side" }
    )];
    Ok((plan, fit, "Flat oval shoe tap".to_string(), extra.to_vec(), Vec::new()))
}

/// One boot shoe (or two, `double`) on the flat sides of a flat-oval main.
pub fn build_oval_shoe(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_oval_shoe(item, std)?;
    finish_multi(&plan, std, "oval_shoe", &label, &fit, &extra, &warn)
}

/// `fit.get(a, fit.get(b))`: the first key when present at all, else the second.
fn get_or<'a>(fit: &'a Obj, a: &str, b: &str) -> Option<&'a Value> {
    if fit.contains_key(a) { fit.get(a) } else { fit.get(b) }
}

/// An oval's (major, minor) from `branch_major` / `branch_minor` (or width / depth).
fn oval_sizes(fit: &Obj, round_hint: &str) -> Res<(f64, f64)> {
    let mut major = fnum(get_or(fit, "branch_major", "branch_width"), "oval branch major (branch_major)", None, true, None, None)?;
    let mut minor = fnum(get_or(fit, "branch_minor", "branch_depth"), "oval branch minor (branch_minor)", None, true, None, None)?;
    if major < minor {
        (major, minor) = (minor, major);
    }
    if (major - minor).abs() < 1e-9 {
        return Err(round_hint.to_string());
    }
    Ok((major, minor))
}

/// The plan (and the words) `build_oval_branch_on_round` finishes.
pub fn plan_oval_branch_on_round(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let mut f2 = fit.clone();
    f2.insert("main_shape".into(), json!("round"));
    let main = parse_main(&f2, item, std)?;
    let (major, minor) = oval_sizes(&fit, "an oval branch needs two different sizes (branch_major more than branch_minor) - use a round tee for a round branch")?;
    let way = if truthy(fit.get("way")) { py_str(&fit["way"]).trim().to_lowercase() } else { "hard".into() };
    if way != "hard" && way != "easy" {
        return Err("way is hard (major across the main) or easy (major along the main)".into());
    }
    let hard = way == "hard";
    let (w_p, d_q) = if hard { (minor, major) } else { (major, minor) };
    let angle = fnum(fit.get("angle"), "branch angle", Some(90.0), false, Some(5.0), Some(90.0))?;
    let mut raw = Map::new();
    for (k, v) in [
        ("shape", json!("oval")),
        ("w", json!(w_p)),
        ("d", json!(d_q)),
        ("angle", json!(angle)),
        ("around", or_value(&fit, "around", json!(0.0))),
        ("offset", or_value(&fit, "branch_offset", json!(0.0))),
        ("length", or_value(&fit, "branch_length", json!(0.0))),
    ] {
        raw.insert(k.into(), v);
    }
    if let Some(z) = station(&fit, item)? {
        raw.insert("z".into(), json!(z));
    }
    let taps = vec![parse_tap(&Value::Object(raw), 1, None)?];
    let plan = plan_multi(item, std, main, taps, &fit)?;
    let extra = [format!(
        "Oval branch on a round main, {} way: the {}\" major axis runs {} the main, the {}\" minor axis {} it. Cut by the parallel-line development of the oval (two straights + two half-rounds) against the round main.",
        way.to_uppercase(),
        fmt_g(major),
        if hard { "ACROSS" } else { "ALONG" },
        fmt_g(minor),
        if hard { "along" } else { "across" }
    )];
    Ok((plan, fit, "Oval branch on round".to_string(), extra.to_vec(), Vec::new()))
}

/// An oval branch saddled onto a round main, the hard way (major across the main) or
/// the easy way (major along it).
pub fn build_oval_branch_on_round(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_oval_branch_on_round(item, std)?;
    finish_multi(&plan, std, "oval_branch_on_round", &label, &fit, &extra, &warn)
}

/// The plan (and the words) `build_oval_tap_rect` finishes.
pub fn plan_oval_tap_rect(item: &Item, std: &Standards) -> Res<Planned<RectPlan>> {
    let fit = fit_of(item);
    let word = if truthy(fit.get("branch_shape")) { py_str(&fit["branch_shape"]) } else { "oval".into() };
    let shape = shape_of(word.trim().to_lowercase().as_str()).filter(|s| matches!(*s, "round" | "oval")).ok_or("branch_shape must be oval or round")?;
    let angle = fnum(fit.get("angle"), "branch angle", Some(90.0), false, Some(5.0), Some(90.0))?;
    let mut raw = Map::new();
    raw.insert("shape".into(), json!(shape));
    raw.insert("angle".into(), json!(angle));
    raw.insert("face".into(), or_value(&fit, "face", json!("width1")));
    raw.insert("offset".into(), or_value(&fit, "branch_offset", json!(0.0)));
    raw.insert("length".into(), or_value(&fit, "branch_length", json!(0.0)));
    let way = if shape == "round" {
        raw.insert("dia".into(), fit.get("dia").cloned().unwrap_or(Value::Null));
        None
    } else {
        let (major, minor) = oval_sizes(&fit, "an oval branch needs two different sizes - use shape round for a round collar")?;
        let way = if truthy(fit.get("way")) { py_str(&fit["way"]).trim().to_lowercase() } else { "easy".into() };
        if way != "hard" && way != "easy" {
            return Err("way is easy (major along the duct) or hard (major across the face)".into());
        }
        let (w, d) = if way == "easy" { (major, minor) } else { (minor, major) };
        raw.insert("w".into(), json!(w));
        raw.insert("d".into(), json!(d));
        Some(way)
    };
    if let Some(z) = station(&fit, item)? {
        raw.insert("z".into(), json!(z));
    }
    let taps = vec![parse_tap(&Value::Object(raw), 1, None)?];
    let plan = plan_rect(item, std, taps, &fit)?;
    let head = match &way {
        Some(w) => format!("Oval branch on a rect face, {} way: ", w.to_uppercase()),
        None => "Round collar on a rect face: ".into(),
    };
    let extra = [format!(
        "{head}the branch cylinder meets the flat face plane at {} deg - element length t = (X - p cos a) / sin a with X the face's distance from the duct axis, so the saddle is a plain oblique cut and the hole in the face is the same curve stretched along the duct by 1/sin a.",
        fmt_g(angle)
    )];
    Ok((plan, fit, "Branch on rect duct".to_string(), extra.to_vec(), Vec::new()))
}

/// An oval or round branch on a rect duct's face at an angle: the saddle is a cut
/// against the face plane, the hole the same curve stretched along the duct.
pub fn build_oval_tap_rect(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_oval_tap_rect(item, std)?;
    finish_rect(&plan, item, std, "oval_tap_rect", &label, &fit, &extra, &warn)
}

fn circle(cx: f64, cy: f64, r: f64) -> Path {
    Path::new(vec![crate::geometry::Arc::new(Pt::new(cx, cy), r, 0.0, 360.0).into()], true)
}

/// The distance from (cx, cy) to a plate's edge (negative = outside); round: dims (D,
/// D), oval / rect: (w, d), all centred on 0.
fn plate_room(shape: &str, dims: (f64, f64), cx: f64, cy: f64) -> f64 {
    let (w, d) = dims;
    match shape {
        "round" => w / 2.0 - py_hypot(cx, cy),
        "rect" => (w / 2.0 - cx.abs()).min(d / 2.0 - cy.abs()),
        _ if w >= d => {
            let (c, r) = ((w - d) / 2.0, d / 2.0);
            r - py_hypot(cx - cx.clamp(-c, c), cy)
        }
        _ => {
            let (c, r) = ((d - w) / 2.0, w / 2.0);
            r - py_hypot(cx, cy - cy.clamp(-c, c))
        }
    }
}

/// The first present, non-blank value among the keys, each read from fit_params then
/// the item.
fn pick_keys<'a>(fit: &'a Obj, item: &'a Obj, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| [fit, item].into_iter().find_map(|src| src.get(*k).filter(|v| !blank_value(Some(v)))))
}

/// A flat plate (round, flat oval or rect) with a round hole and, when asked, the
/// hole's collar strip.
fn plate_with_hole(item: &Item, std: &Standards, pattern: &str, label: &str, shapes: &[&str], default_collar: bool, plate_name: &str) -> Res<PatternResult> {
    let fit = fit_of(item);
    let key = if pattern == "round_cap_hole" { "cap_shape" } else { "plate_shape" };
    let word = if truthy(fit.get(key)) { py_str(&fit[key]) } else { shapes[0].to_string() };
    let word = word.trim().to_lowercase().replace(' ', "");
    let shape = match word.as_str() {
        "flatoval" => "oval".to_string(),
        "circle" => "round".to_string(),
        "rectangular" | "square" => "rect".to_string(),
        _ => word,
    };
    if !shapes.contains(&shape.as_str()) {
        return Err(format!("{key} {} is not one of {}", py_repr(&Value::String(shape.clone())), shapes.join(", ")));
    }
    let (dims, outline, size_txt) = if shape == "round" {
        let dv = if fit.contains_key("dia") { fit.get("dia") } else { item.get("diameter") };
        let d = fnum(dv, "plate diameter (dia)", None, true, None, None)?;
        ((d, d), circle(0.0, 0.0, d / 2.0), format!("{}\" round", fmt_g(d)))
    } else {
        let w = fnum(pick_keys(&fit, item, &["plate_w", "width"]), "plate width (width)", None, true, None, None)?;
        let d = fnum(pick_keys(&fit, item, &["plate_d", "depth"]), "plate depth (depth)", None, true, None, None)?;
        if shape == "oval" {
            if (w - d).abs() < 1e-9 {
                return Err(format!("a flat oval plate needs two different sizes (got {} x {}) - use round", fmt_g(w), fmt_g(d)));
            }
            ((w, d), crate::patterns::flat_oval::oval_plate_path(w, d, 0.0), format!("{}\"x{}\" flat oval", fmt_g(w), fmt_g(d)))
        } else {
            ((w, d), Path::rect(-w / 2.0, -d / 2.0, w, d), format!("{}\"x{}\" rect", fmt_g(w), fmt_g(d)))
        }
    };
    let hd = fnum(pick_keys(&fit, item, &["hole_dia"]), "hole diameter (hole_dia)", None, true, None, None)?;
    let hx = fnum(fit.get("hole_x"), "hole position along the width (hole_x)", Some(0.0), false, None, None)?;
    let hy = fnum(fit.get("hole_y"), "hole position along the depth (hole_y)", Some(0.0), false, None, None)?;
    let margin = fnum(fit.get("edge_margin"), "edge margin", Some(g2_num(std, "plate", "edge_margin")), false, Some(0.0), None)?;
    let room = plate_room(&shape, dims, hx, hy);
    if room < hd / 2.0 + margin - 1e-9 {
        return Err(format!(
            "the {} hole at ({}, {}) comes within {} of the edge of the {size_txt} plate - it needs {} of solid plate all round; use a smaller hole, a bigger plate, or move it toward the middle",
            shop_inches(hd),
            fmt_g(hx),
            fmt_g(hy),
            shop_inches((room - hd / 2.0).max(0.0)),
            shop_inches(margin)
        ));
    }
    let mut plate = Blank::new(plate_name, outline);
    plate.holes = vec![circle(hx, hy, hd / 2.0)];
    for (k, v) in [("piece", json!("PLATE")), ("shape", json!(shape)), ("hole_dia", n(hd)), ("hole_x", n(hx)), ("hole_y", n(hy)), ("w", n(dims.0)), ("d", n(dims.1))] {
        plate.set(k, v);
    }
    let mut blanks = vec![plate];
    let mut notes = vec![format!(
        "{label}: {size_txt} plate, {}\" round hole at ({}, {}) from the centre, {} or more of solid plate round it.",
        fmt_g(hd),
        fmt_g(hx),
        fmt_g(hy),
        shop_inches(margin)
    )];
    if yes(fit.get("collar"), default_collar) {
        let opt = |k: &str, what: &str| -> Res<Option<f64>> { if blank_value(fit.get(k)) { Ok(None) } else { fnum(fit.get(k), what, None, true, None, None).map(Some) } };
        let (hgt, lap) = (opt("collar_height", "collar height")?, opt("collar_lap", "collar lap")?);
        let cr = crate::patterns::round_hardware::round_collar(hd, std, "HOLE", hgt, lap, 1)?;
        let mut cb = cr.blanks[0].clone();
        cb.name = "COLLAR".into();
        cb.set("piece", "COLLAR");
        cb.set("girth_class", "COLLAR");
        let ch = cb.meta_f64("collar_height").unwrap_or(0.0);
        let cl = cb.meta_f64("collar_lap").unwrap_or(0.0);
        blanks.push(cb);
        notes.push(format!(
            "COLLAR: {}\" collar strip, {}\" wide, lap {}\" (the shop's round collar, sq2r.collar_*), swedged into the hole.",
            fmt_g(hd),
            fmt_g(ch),
            fmt_g(cl)
        ));
    }
    let mut res = PatternResult::new(pattern);
    let ch = blanks.iter().find(|b| b.name == "COLLAR").and_then(|b| b.meta.get("collar_height").cloned()).unwrap_or(Value::Null);
    res.meta.insert("collar_height".into(), ch);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = vec![FIRST_ARTICLE.to_string()];
    res.kind = label.to_string();
    Ok(res)
}

/// A round or flat-oval end cap plate with a round hole (and its collar when asked).
pub fn build_round_cap_hole(item: &Item, std: &Standards) -> Res<PatternResult> {
    plate_with_hole(item, std, "round_cap_hole", "End cap with a hole", &["round", "oval"], false, "CAP PLATE")
}

/// The plan (and the words) `build_saddle_access_panel` finishes.
pub fn plan_saddle_access_panel(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let mut f2 = fit.clone();
    f2.insert("main_shape".into(), json!("round"));
    let main = parse_main(&f2, item, std)?;
    let w = fnum(fit.get("opening_w"), "opening along the main (opening_w)", None, true, None, None)?;
    let d = fnum(fit.get("opening_d"), "opening across the main (opening_d)", None, true, None, None)?;
    let lap = fnum(fit.get("lap"), "plate lap (lap)", Some(g2_num(std, "access_panel", "lap")), true, None, None)?;
    let sides = fnum(fit.get("sides"), "sides", Some(1.0), false, Some(1.0), Some(2.0))?.trunc() as usize;
    let count = fnum(fit.get("count"), "openings along the main (count)", Some(1.0), false, Some(1.0), Some(20.0))?.trunc() as usize;
    let pf = if blank_value(fit.get("pitch")) { None } else { Some(fnum(fit.get("pitch"), "pitch", None, true, None, None)?) };
    let mut z0 = station(&fit, item)?;
    let around = fnum(fit.get("around"), "around", Some(0.0), false, None, None)?;
    if pf.is_some() && z0.is_none() {
        // a pitch needs a first station: one main margin and one attach flange from end
        // A to the hole's edge, on the design line the other stations use
        let rb0 = rb_std(std);
        let ia0 = num(std.end(&word_or(item, "end_a", "raw"))?, "design_inset", 0.0);
        z0 = Some(rb0.main_margin + rb0.attach_allow + w / 2.0 + ia0);
    }
    let mut ops = Vec::new();
    let mut k = 0;
    for c in 0..count {
        for sd in 0..sides {
            k += 1;
            let mut op = Tap::new(k, "opening");
            (op.w, op.d, op.lap, op.group) = (w, d, lap, Some(c as i64));
            op.around = (around + 180.0 * sd as f64).rem_euclid(360.0);
            if z0.is_some() || pf.is_some() {
                op.z = Some(z0.unwrap_or(0.0) + pf.unwrap_or(0.0) * c as f64);
            }
            ops.push(op);
        }
    }
    let md = main.describe();
    let plan = plan_multi(item, std, main, ops, &fit)?;
    let total = count * sides;
    let extra = [format!(
        "Saddle access panel: {total} opening{} {}\" along x {}\" across (chord) in the {md} main, each covered by a saddle plate lapped {} on every side and rolled to the main's radius (a cylinder develops flat: the plate is a rectangle, arc width = the opening's developed width + 2 laps).",
        if total > 1 { "s" } else { "" },
        fmt_g(w),
        fmt_g(d),
        shop_inches(lap)
    )];
    Ok((plan, fit, "Saddle access panel".to_string(), extra.to_vec(), Vec::new()))
}

/// Rectangular openings in a round main, each covered by a saddle plate lapped over it
/// and rolled to the main's radius; one or two sides, one or more along the main.
pub fn build_saddle_access_panel(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_saddle_access_panel(item, std)?;
    finish_multi(&plan, std, "saddle_access_panel", &label, &fit, &extra, &warn)
}

/// A flat round or rect plate with a collar hole and its collar strip.
pub fn build_branch_plate(item: &Item, std: &Standards) -> Res<PatternResult> {
    plate_with_hole(item, std, "branch_plate", "Branch plate", &["round", "rect"], true, "PLATE")
}

/// The plan (and the words) `build_helix_outlet` finishes.
pub fn plan_helix_outlet(item: &Item, std: &Standards) -> Res<Planned<MultiPlan>> {
    let fit = fit_of(item);
    let (plan, mut extra) = plan_tangential(item, std, 45.0, "Helix outlet")?;
    extra.push("HELIX OUTLET construction: the outlet leaves the main on its tangent side (as a tangential saddle) and LEANS DOWNSTREAM by (90 - angle) deg: the branch axis lies in the plane parallel to the main's axis and tangent to its wall, so the swirl the main carries is picked up along the wall rather than cut across it. The cut is the lateral parallel-line development: t = (X - p cos a) / sin a.".into());
    let warn = ["VERIFY: 'helix outlet' is built as a tangential lateral (axis in the plane parallel to the main's axis and tangent to its wall). If your helix outlet also turns out of that plane (a true helical centreline), say so - this fitting is drawn from a catalog NAME only.".to_string()];
    Ok((plan, fit, "Helix outlet".to_string(), extra.to_vec(), warn.to_vec()))
}

/// A tangential lateral on a round main: the outlet leaves on the main's tangent side
/// and leans downstream (45 deg unless the item says), its axis in the plane parallel to
/// the main's axis and tangent to its wall.
pub fn build_helix_outlet(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (plan, fit, label, extra, warn) = plan_helix_outlet(item, std)?;
    finish_multi(&plan, std, "helix_outlet", &label, &fit, &extra, &warn)
}

// ===========================================================================
// MESHES (true: the same junctions the blanks are cut from)
// ===========================================================================

use crate::mesh3d::{B, KIND_TRUE, Mesh3D, V3, branch_on, f, ring_quads, section_ring, turn_to_viewer};

fn thk(item: &Item, std: &Standards) -> f64 {
    let g = match item.get("gauge") {
        None => "24".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => py_repr(v),
    };
    std.thickness(&g, None).unwrap_or(0.0276)
}

/// A boot shoe and its collar on a round main (or a flat oval's flat).
fn mesh_shoe_on(bld: &mut B, tp: &TapPlan, plan: &MultiPlan, std: &Standards, piece: &str) {
    let t = &tp.tap;
    let rb = rb_std(std);
    let lead = t.lead.unwrap_or(rb.shoe_lead);
    let h = t.height.unwrap_or(rb.shoe_height);
    let slope = lead.atan2(h).to_degrees();
    let r = (plan.main.kind == Kind::Round).then(|| plan.main.radius());
    let x0 = if r.is_some() { 0.0 } else { plan.main.minor / 2.0 };
    let th = t.around.to_radians();
    let (c, s) = (th.cos(), th.sin());
    let tr = |p: V3| {
        let (x, y, z) = (p.0 + x0, p.1, p.2);
        (x * c - y * s, x * s + y * c, z + tp.z)
    };
    let rul = crate::patterns::round_branch::boot_rulings_step(t.dia, h, slope, r, 7.5);
    for i in 0..rul.len() - 1 {
        let ((t0, c0), (t1, c1)) = (rul[i], rul[i + 1]);
        bld.add_quad(tr(c0), tr(c1), tr(t1), tr(t0), piece);
    }
    let x_top = r.unwrap_or(0.0) + h;
    let sl = tp.bl;
    let collar = format!("COLLAR {}", piece.split_whitespace().last().unwrap_or(""));
    let n = 48;
    for i in 0..n {
        let (a0, a1) = (TWO_PI * i as f64 / n as f64, TWO_PI * (i + 1) as f64 / n as f64);
        let p0 = (x_top, t.dia / 2.0 * a0.sin(), t.dia / 2.0 * a0.cos());
        let p1 = (x_top, t.dia / 2.0 * a1.sin(), t.dia / 2.0 * a1.cos());
        let q0 = (x_top + sl, p0.1, p0.2);
        let q1 = (x_top + sl, p1.1, p1.2);
        bld.add_quad(tr(p0), tr(p1), tr(q1), tr(q0), &collar);
    }
}

/// The main with every branch, shoe and access plate of a multi-tap plan.
pub fn mesh_multi_plan(plan: &MultiPlan, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let mut bld = B::default();
    let (s, l) = (&plan.fin, plan.l);
    ring_quads(&mut bld, &section_ring(s, 0.0, 96, 0.0, 0.0), &section_ring(s, l, 96, 0.0, 0.0), "MAIN");
    let many = plan.taps.len() > 1;
    for tp in &plan.taps {
        let t = &tp.tap;
        let nm = if many { format!("BRANCH {}", t.n) } else { "BRANCH".to_string() };
        match tp.kind {
            PlanKind::Junction => {
                let j = tp.junction.as_ref().ok_or("BranchesError: a junction tap has no junction")?;
                branch_on(&mut bld, j, tp.bl, &nm, if t.shape == "rect" { 96 } else { 64 }, t.around.to_radians(), tp.z)?;
            }
            PlanKind::Shoe => mesh_shoe_on(&mut bld, tp, plan, std, &if many { format!("SHOE {}", t.n) } else { "SHOE".into() }),
            PlanKind::Opening => {
                let r = plan.main.radius();
                let k = crate::patterns::sections::k_from(std);
                let ha = opening_arc(&plan.main, t, std);
                let half = (ha + t.lap) / (r * k);
                let mid = t.around.to_radians();
                let (z0, z1) = (tp.z - t.w / 2.0 - t.lap, tp.z + t.w / 2.0 + t.lap);
                let rp = r + thk(&Map::new(), std);
                let piece = if many { format!("PLATE {}", t.n) } else { "PLATE".to_string() };
                let n = 24;
                for i in 0..n {
                    let a0 = mid - half + 2.0 * half * i as f64 / n as f64;
                    let a1 = mid - half + 2.0 * half * (i + 1) as f64 / n as f64;
                    bld.add_quad((rp * a0.cos(), rp * a0.sin(), z0), (rp * a1.cos(), rp * a1.sin(), z0), (rp * a1.cos(), rp * a1.sin(), z1), (rp * a0.cos(), rp * a0.sin(), z1), &piece);
                }
            }
        }
    }
    turn_to_viewer(&mut bld);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("main_length", f(l)), ("taps", json!(plan.taps.len()))]))
}

/// The rect duct with its taps (a junction branch is drawn from the plan alone, its
/// length still 0 there, as the Python draws it).
pub fn mesh_rect_plan(plan: &RectPlan, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let mut bld = B::default();
    let (w, d, l) = (plan.p.width, plan.p.depth, plan.p.length);
    let main = Section::rect(w, d, 3.0 * PI / 2.0, std)?;
    ring_quads(&mut bld, &section_ring(&main, 0.0, 96, 0.0, 0.0), &section_ring(&main, l, 96, 0.0, 0.0), "BODY");
    let many = plan.taps.len() > 1;
    let rb = rb_std(std);
    for rp in &plan.taps {
        let t = &rp.tap;
        let nm = if many { format!("BRANCH {}", t.n) } else { "BRANCH".to_string() };
        let turn = match t.face.as_str() {
            "depth1" => 0.0,
            "width1" => 90.0,
            "depth2" => 180.0,
            _ => 270.0,
        };
        let th: f64 = f64::to_radians(turn);
        let (c, s) = (th.cos(), th.sin());
        let dist = (if t.face.starts_with("width") { d } else { w }) / 2.0;
        match rp.kind {
            RectKind::Junction => {
                let br = rp.br.clone().ok_or("BranchesError: a junction tap has no branch")?;
                let j = Junction::new(rect_face_section(&t.face, w, d, std)?, br, t.angle, t.offset, 0.0)?;
                branch_on(&mut bld, &j, 0.0, &nm, 96, th, rp.z)?;
            }
            RectKind::Rect90 => {
                let ln = if t.length > 0.0 { t.length } else { rb.branch_straight };
                let (across, along) = (t.d, t.w);
                let pts = [
                    (dist, t.offset - across / 2.0, rp.z - along / 2.0),
                    (dist, t.offset + across / 2.0, rp.z - along / 2.0),
                    (dist, t.offset + across / 2.0, rp.z + along / 2.0),
                    (dist, t.offset - across / 2.0, rp.z + along / 2.0),
                ];
                let top: Vec<V3> = pts.iter().map(|&(x, y, z)| (x + ln, y, z)).collect();
                let tr = |p: V3| (p.0 * c - p.1 * s, p.0 * s + p.1 * c, p.2);
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    bld.add_quad(tr(pts[i]), tr(pts[j]), tr(top[j]), tr(top[i]), &nm);
                }
            }
            RectKind::Shoe => {
                let lead = t.lead.unwrap_or(rb.shoe_lead);
                let h = t.height.unwrap_or(rb.shoe_height);
                let slope = lead.atan2(h).to_degrees();
                let rul = crate::patterns::round_branch::boot_rulings_step(t.dia, h, slope, None, 7.5);
                let tr = |p: V3| {
                    let (x, y) = (p.0 + dist, p.1 + t.offset);
                    (x * c - y * s, x * s + y * c, p.2 + rp.z)
                };
                for i in 0..rul.len() - 1 {
                    let ((t0, c0), (t1, c1)) = (rul[i], rul[i + 1]);
                    bld.add_quad(tr(c0), tr(c1), tr(t1), tr(t0), "SHOE");
                }
            }
        }
    }
    turn_to_viewer(&mut bld);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("main_length", f(l)), ("taps", json!(plan.taps.len()))]))
}

/// A plate with its hole (quads fanned from the hole centre: both faces and both walls)
/// and, when cut, the collar tube standing on it.
pub fn mesh_plate(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let pr = if typ == "round_cap_hole" { build_round_cap_hole(item, std)? } else { build_branch_plate(item, std)? };
    let plate = &pr.blanks[0];
    let (hx, hy) = (plate.meta_f64("hole_x").unwrap_or(0.0), plate.meta_f64("hole_y").unwrap_or(0.0));
    let hr = plate.meta_f64("hole_dia").unwrap_or(0.0) / 2.0;
    let th = thk(item, std);
    let mut outer: Vec<P2> = Vec::new();
    for e in &plate.outline.entities {
        match e {
            crate::geometry::Entity::Arc(a) => {
                let n = 8usize.max((a.sweep_deg().abs() / 6.0) as usize);
                for i in 0..n {
                    let p = a.point_at(a.start_deg + a.sweep_deg() * i as f64 / n as f64);
                    outer.push((p.x, p.y));
                }
            }
            crate::geometry::Entity::Line(l) => outer.push((l.a.x, l.a.y)),
        }
    }
    let m = outer.len();
    let ray_hit = |ang: f64| {
        let (dx, dy) = (ang.cos(), ang.sin());
        let mut best: Option<f64> = None;
        for i in 0..m {
            let ((x0, y0), (x1, y1)) = (outer[i], outer[(i + 1) % m]);
            let (ex, ey) = (x1 - x0, y1 - y0);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-12 {
                continue;
            }
            let tt = ((x0 - hx) * ey - (y0 - hy) * ex) / den;
            let uu = ((x0 - hx) * dy - (y0 - hy) * dx) / den;
            if tt > 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&uu) && best.is_none_or(|b| tt > b) {
                best = Some(tt);
            }
        }
        let b = best.unwrap_or(f64::NAN);
        (hx + b * dx, hy + b * dy)
    };
    let mut angs: Vec<f64> = (0..72).map(|i| TWO_PI * i as f64 / 72.0).collect();
    for &(x, y) in &outer {
        angs.push((y - hy).atan2(x - hx).rem_euclid(TWO_PI));
    }
    angs.sort_by(f64::total_cmp);
    angs.dedup();
    angs.push(TWO_PI);
    let hp: Vec<P2> = angs.iter().map(|&a| (hx + hr * a.cos(), hy + hr * a.sin())).collect();
    let op: Vec<P2> = angs.iter().map(|&a| ray_hit(a)).collect();
    let mut bld = B::default();
    for i in 0..angs.len() - 1 {
        let (h0, h1, o0, o1) = (hp[i], hp[i + 1], op[i], op[i + 1]);
        bld.add_quad((h0.0, h0.1, th), (h1.0, h1.1, th), (o1.0, o1.1, th), (o0.0, o0.1, th), "PLATE");
        bld.add_quad((h0.0, h0.1, 0.0), (o0.0, o0.1, 0.0), (o1.0, o1.1, 0.0), (h1.0, h1.1, 0.0), "PLATE");
        bld.add_quad((o0.0, o0.1, 0.0), (o0.0, o0.1, th), (o1.0, o1.1, th), (o1.0, o1.1, 0.0), "PLATE");
        bld.add_quad((h0.0, h0.1, 0.0), (h1.0, h1.1, 0.0), (h1.0, h1.1, th), (h0.0, h0.1, th), "PLATE");
    }
    if let Some(ch) = pr.meta.get("collar_height").and_then(Value::as_f64).filter(|c| *c != 0.0) {
        for i in 0..48 {
            let (a0, a1) = (TWO_PI * i as f64 / 48.0, TWO_PI * (i + 1) as f64 / 48.0);
            let p0 = (hx + hr * a0.cos(), hy + hr * a0.sin());
            let p1 = (hx + hr * a1.cos(), hy + hr * a1.sin());
            bld.add_quad((p0.0, p0.1, th), (p1.0, p1.1, th), (p1.0, p1.1, th + ch), (p0.0, p0.1, th + ch), "COLLAR");
        }
    }
    Ok(bld.mesh(typ, KIND_TRUE, vec![("hole_dia", f(hr * 2.0))]))
}

/// A branch type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<Mesh3D>> {
    let multi = |r: Res<Planned<MultiPlan>>| r.and_then(|(p, ..)| mesh_multi_plan(&p, std, typ));
    Some(match typ {
        "round_multi_tap" => multi(plan_round_multi_tap(item, std)),
        "tangential_saddle" => multi(plan_tangential_saddle(item, std)),
        "oval_cross" => multi(plan_oval_cross(item, std)),
        "oval_shoe" => multi(plan_oval_shoe(item, std)),
        "oval_branch_on_round" => multi(plan_oval_branch_on_round(item, std)),
        "saddle_access_panel" => multi(plan_saddle_access_panel(item, std)),
        "helix_outlet" => multi(plan_helix_outlet(item, std)),
        "rect_multi_tap" => plan_rect_multi_tap(item, std).and_then(|(p, ..)| mesh_rect_plan(&p, std, typ)),
        "oval_tap_rect" => plan_oval_tap_rect(item, std).and_then(|(p, ..)| mesh_rect_plan(&p, std, typ)),
        "round_cap_hole" | "branch_plate" => mesh_plate(item, std, typ),
        _ => return None,
    })
}
