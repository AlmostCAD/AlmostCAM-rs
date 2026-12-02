//! The rectangular transition family of the second batch, and the helpers every
//! rectangular gap2 family shares.
//!
//! A rectangular duct body is a stack of RINGS (a ring = the four corners of one
//! cross-section, counter-clockwise seen from the +z end). Face i is the strip of
//! quadrilaterals between corner i and corner i+1 of consecutive rings; the rung between
//! two quadrilaterals is a bend line. A face whose four corners lie in one plane develops
//! exactly; one that does not is cut triangulated (one diagonal is the fold line, the
//! other diagonal's miss is reported). Each panel's edges are the four-panel Pittsburgh
//! construction: the connector band with the end's corner chain at both ends, the tab on
//! one opposite pair of faces and the pocket on the other, strip ends leaning off the
//! reference slant.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Entity, Line, Path, Pt, py_hypot};
use crate::job::{Item, fmt_g, item_str};
use crate::outline_check::{Defect, first_defect};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft as lf;
use crate::patterns::ruled::P3;
use crate::patterns::transition_pitts::{band_chain, band_corner, pitts_path};
use crate::seam_map::role_kind;
use crate::standards::{Obj, Standards, num as snum, truthy};
use serde_json::{Value, json};

pub type Res<T> = Result<T, String>;

/// The warning every rectangular gap2 fitting carries first.
pub const FIRST_ARTICLE: &str = "FIRST ARTICLE / VERIFY: no production file cuts this fitting; its edges, corners and allowances come from the standards file and the constructions already proven on production files, the shape itself is book geometry - cut one and check it before production.";

/// `gap2.rect_transitions.*` defaults.
pub fn defaults() -> Obj {
    json!({"min_face": 0.75, "fold_diagonal": "short", "min_mitre": 0.2}).as_object().unwrap().clone()
}

/// The family's defaults overridden by `std.data["gap2"][family]`.
pub fn cfg(std: &Standards, family: &str, defaults: &Obj) -> Obj {
    let mut out = defaults.clone();
    if let Some(blk) = std.block("gap2").get(family).and_then(Value::as_object) {
        for (k, v) in blk {
            if !k.starts_with('_') && k != "verify" {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// A number of a family's settings (`float(cf[key])`).
pub fn cf_num(cf: &Obj, key: &str) -> f64 {
    snum(cf, key, 0.0)
}

/// A word of a family's settings (`str(cf[key])`).
pub fn cf_str(cf: &Obj, key: &str) -> String {
    cf.get(key).map(crate::pipeline::py_str).unwrap_or_default()
}

/// The checks `num` makes on a number read.
#[derive(Clone, Copy, Default)]
pub struct Chk {
    pub positive: bool,
    pub non_negative: bool,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

pub const POS: Chk = Chk { positive: true, non_negative: false, lo: None, hi: None };
pub const ANY: Chk = Chk { positive: false, non_negative: false, lo: None, hi: None };
pub const NONNEG: Chk = Chk { positive: false, non_negative: true, lo: None, hi: None };

/// Python's `float(v)` of a JSON value, None when it refuses.
pub fn py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim().replace('_', "");
            if t.is_empty() {
                return None;
            }
            t.parse::<f64>().ok()
        }
        _ => None,
    }
}

/// `src[key]` as a number; a missing key takes `default` (None = required); anything
/// unreadable or out of range is refused naming the field.
pub fn num(src: &Obj, key: &str, default: Option<f64>, label: Option<&str>, chk: Chk) -> Res<f64> {
    let what = label.unwrap_or(key);
    let v = src.get(key);
    let missing = match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    };
    if missing {
        return default.ok_or_else(|| format!("{what} is required - type it in inches"));
    }
    let v = v.unwrap();
    let f = py_float(v).ok_or_else(|| format!("{what} {} is not a number - type it in inches (20, 20.5 or 20-1/2)", py_repr(v)))?;
    if !f.is_finite() {
        return Err(format!("{what} is not a size - type it in inches"));
    }
    if chk.positive && f <= 0.0 {
        return Err(format!("{what} {} must be more than 0", fmt_g(f)));
    }
    if chk.non_negative && f < 0.0 {
        return Err(format!("{what} {} must not be negative", fmt_g(f)));
    }
    if let Some(lo) = chk.lo.filter(|&lo| f < lo) {
        return Err(format!("{what} {} is below the {} the fitting can be cut at", fmt_g(f), fmt_g(lo)));
    }
    if let Some(hi) = chk.hi.filter(|&hi| f > hi) {
        return Err(format!("{what} {} is above the {} the fitting can be cut at", fmt_g(f), fmt_g(hi)));
    }
    Ok(f)
}

/// The item's `fit_params` (empty when it is not an object).
pub fn fit_of(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Is a value "given" (not None and not the empty string)?
pub fn given(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null)) && v != Some(&Value::String(String::new()))
}

/// `item[key]`, else `fit_params[key]`, else None.
pub fn field<'a>(item: &'a Item, fp: &'a Obj, key: &str) -> Option<&'a Value> {
    let v = item.get(key);
    if given(v) {
        return v;
    }
    fp.get(key).filter(|v| given(Some(v)))
}

/// Python's `str(x or default)` of an item word.
pub fn word_or(v: Option<&Value>, default: &str) -> String {
    match v {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
        _ => default.to_string(),
    }
}

// ---------------------------------------------------------------------------------
// rings
// ---------------------------------------------------------------------------------

pub type Ring = [P3; 4];

/// The faces of a ring body, in corner order.
pub const RING: [&str; 4] = ["BTM", "RGT", "TOP", "LFT"];

/// Corners of a w x d section laid in `frame`, counter-clockwise seen from +z.
pub fn rect_ring(frame: &lf::Frame, w: f64, d: f64) -> Ring {
    [frame.to3(-w / 2.0, -d / 2.0, 0.0), frame.to3(w / 2.0, -d / 2.0, 0.0), frame.to3(w / 2.0, d / 2.0, 0.0), frame.to3(-w / 2.0, d / 2.0, 0.0)]
}

/// The (left, right) corner pair of face i at every ring.
pub fn face_rungs(rings: &[Ring], i: usize) -> Vec<(P3, P3)> {
    rings.iter().map(|r| (r[i], r[(i + 1) % 4])).collect()
}

/// How far corner d sits off the plane of a, b, c.
pub fn planarity_error(a: P3, b: P3, c: P3, d: P3) -> f64 {
    let mut n = lf::cross(lf::sub(b, a), lf::sub(c, a));
    let mut nn = lf::norm(n);
    if nn < 1e-12 {
        n = lf::cross(lf::sub(b, a), lf::sub(d, a));
        nn = lf::norm(n);
        if nn < 1e-12 {
            return 0.0;
        }
        return lf::dot(lf::sub(c, a), n).abs() / nn;
    }
    lf::dot(lf::sub(d, a), n).abs() / nn
}

type P2 = (f64, f64);

/// The point at distance da from a and db from b, left (+1) or right (-1) of a -> b.
fn third(a: P2, b: P2, da: f64, db: f64, side: f64) -> Res<P2> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = py_hypot(dx, dy);
    if l < 1e-12 {
        return Err("a face has a zero-length edge".into());
    }
    let x = (da * da - db * db + l * l) / (2.0 * l);
    let h2 = da * da - x * x;
    if h2 < -1e-7 {
        return Err("a face does not close (its edges cannot meet) - the end is turned too far".into());
    }
    let h = h2.max(0.0).sqrt();
    let (ux, uy) = (dx / l, dy / l);
    Ok((a.0 + x * ux - side * h * uy, a.1 + x * uy + side * h * ux))
}

fn cross2(o: P2, a: P2, b: P2) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

/// One face laid flat.
#[derive(Clone, Debug, Default)]
pub struct Unfolded {
    pub l: Vec<P2>,
    pub r: Vec<P2>,
    pub folds: Vec<(P2, P2)>,
    pub planar_err: f64,
    pub fold_error: f64,
    pub warped: bool,
}

/// Lay a strip of quadrilaterals flat: rung 0 on the x axis, left corner at the origin,
/// the strip growing toward +y; a warped quad folds on `diag`.
pub fn unfold_face(rungs: &[(P3, P3)], diag: &str, tol: f64) -> Res<Unfolded> {
    let mut out = Unfolded::default();
    let (l0, r0) = rungs[0];
    let w0 = lf::dist(l0, r0);
    if w0 < 1e-9 {
        return Err("a face has a zero-length end edge".into());
    }
    out.l.push((0.0, 0.0));
    out.r.push((w0, 0.0));
    for k in 0..rungs.len() - 1 {
        let (la, ra) = rungs[k];
        let (lb, rb) = rungs[k + 1];
        let err = planarity_error(la, ra, rb, lb);
        out.planar_err = out.planar_err.max(err);
        let (d_lr, d_rl) = (lf::dist(la, rb), lf::dist(ra, lb));
        let warped = err > tol;
        let use_lr = match diag {
            "LR" => true,
            "RL" => false,
            "long" => d_lr >= d_rl,
            _ => d_lr <= d_rl,
        };
        let (a2, b2) = (*out.l.last().unwrap(), *out.r.last().unwrap());
        let (rn, ln, fold, other3, other2);
        if use_lr {
            rn = third(a2, b2, d_lr, lf::dist(ra, rb), 1.0)?;
            ln = third(a2, rn, lf::dist(la, lb), lf::dist(rb, lb), 1.0)?;
            fold = (a2, rn);
            other3 = d_rl;
            other2 = py_hypot(ln.0 - b2.0, ln.1 - b2.1);
        } else {
            ln = third(a2, b2, lf::dist(la, lb), d_rl, 1.0)?;
            rn = third(b2, ln, lf::dist(ra, rb), lf::dist(lb, rb), -1.0)?;
            fold = (b2, ln);
            other3 = d_lr;
            other2 = py_hypot(rn.0 - a2.0, rn.1 - a2.1);
        }
        let quad = [a2, b2, rn, ln];
        let min_sign = (0..4).map(|i| cross2(quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4])).fold(f64::INFINITY, f64::min);
        if min_sign <= 1e-9 {
            return Err("a face folds over itself when it is laid flat - the end is turned too far".into());
        }
        if warped {
            out.warped = true;
            out.folds.push(fold);
            out.fold_error = out.fold_error.max((other2 - other3).abs());
        }
        out.l.push(ln);
        out.r.push(rn);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------
// the panel outline
// ---------------------------------------------------------------------------------

fn unit2(dx: f64, dy: f64) -> Res<P2> {
    let l = py_hypot(dx, dy);
    if l < 1e-12 {
        return Err("a face edge has no length".into());
    }
    Ok((dx / l, dy / l))
}

/// Outward normal of a side walked A -> B: right side (+1) / left side (-1).
fn out_normal(u: P2, side: f64) -> P2 {
    if side > 0.0 { (u.1, -u.0) } else { (-u.1, u.0) }
}

/// End of a seam strip at a net corner, leaning `ang_deg` off the outward normal of the
/// reference slant toward the far end.
fn taper_end(net: Pt, rf: Pt, side: f64, ang_deg: f64, strip: f64, at_a: bool) -> Res<Pt> {
    let ur = unit2(rf.x - net.x, rf.y - net.y)?;
    let u_ab = if at_a { ur } else { (-ur.0, -ur.1) };
    let nr = out_normal(u_ab, side);
    let a = ang_deg.to_radians();
    let lh = strip / a.cos();
    let d = (nr.0 * a.cos() + ur.0 * a.sin(), nr.1 * a.cos() + ur.1 * a.sin());
    Ok(Pt::new(net.x + lh * d.0, net.y + lh * d.1))
}

/// The outer edge of one side's seam strip, A -> B.
fn strip_run(s: &[Pt], strip: f64, side: f64, ang_a: f64, ang_b: f64, push_a: Pt, push_b: Pt, min_mitre: f64) -> Res<Vec<Pt>> {
    let n = s.len();
    let ref_a = if n == 2 { push_a } else { s[1] };
    let ref_b = if n == 2 { push_b } else { s[n - 2] };
    let mut pts = vec![taper_end(s[0], ref_a, side, ang_a, strip, true)?];
    for i in 1..n - 1 {
        let u1 = unit2(s[i].x - s[i - 1].x, s[i].y - s[i - 1].y)?;
        let u2 = unit2(s[i + 1].x - s[i].x, s[i + 1].y - s[i].y)?;
        let (n1, n2) = (out_normal(u1, side), out_normal(u2, side));
        let den = 1.0 + n1.0 * n2.0 + n1.1 * n2.1;
        if den < min_mitre {
            return Err("a side edge bends too sharply for its seam strip to be mitred - the breaks are too close to a right turn; use a shorter offset over a longer run".into());
        }
        pts.push(Pt::new(s[i].x + strip * (n1.0 + n2.0) / den, s[i].y + strip * (n1.1 + n2.1) / den));
    }
    pts.push(taper_end(s[n - 1], ref_b, side, ang_b, strip, false)?);
    Ok(pts)
}

/// The ends a panel's edges are cut with.
pub struct PanelEnds<'a> {
    pub a_a: f64,
    pub a_b: f64,
    pub chain_a: Option<&'a Obj>,
    pub chain_b: Option<&'a Obj>,
    pub taper_a: f64,
    pub taper_b: f64,
    pub plain: f64,
    pub inset_a: f64,
    pub inset_b: f64,
    pub end_a: &'a Obj,
    pub end_b: &'a Obj,
}

/// The cut outline of one face.
pub fn panel_outline(face: &Unfolded, strip_l: f64, strip_r: f64, e: &PanelEnds, min_mitre: f64, kind: &str) -> Res<Path> {
    let ln: Vec<Pt> = face.l.iter().map(|p| Pt::new(p.0, p.1)).collect();
    let rn: Vec<Pt> = face.r.iter().map(|p| Pt::new(p.0, p.1)).collect();
    let k = ln.len() - 1;
    let ea = unit2(rn[0].x - ln[0].x, rn[0].y - ln[0].y)?;
    let eb = unit2(rn[k].x - ln[k].x, rn[k].y - ln[k].y)?;
    let na = (ea.1, -ea.0);
    let nb = (-eb.1, eb.0);
    let ca1 = band_corner(ln[0], na, ea, e.a_a, e.chain_a, e.plain, Some(e.end_a), kind);
    let ca2 = band_corner(rn[0], na, (-ea.0, -ea.1), e.a_a, e.chain_a, e.plain, Some(e.end_a), kind);
    let cb1 = band_corner(ln[k], nb, eb, e.a_b, e.chain_b, e.plain, Some(e.end_b), kind);
    let cb2 = band_corner(rn[k], nb, (-eb.0, -eb.1), e.a_b, e.chain_b, e.plain, Some(e.end_b), kind);
    let pushed = |p: Pt, n: P2, d: f64| Pt::new(p.x + d * n.0, p.y + d * n.1);
    let mut pts: Vec<Pt> = vec![ca1[0], ca2[0]];
    pts.extend(&ca2[1..]);
    pts.extend(strip_run(&rn, strip_r, 1.0, e.taper_a, e.taper_b, pushed(rn[k], nb, e.inset_b), pushed(rn[0], na, e.inset_a), min_mitre)?);
    pts.extend(cb2.iter().rev());
    pts.extend(&cb1);
    let left = strip_run(&ln, strip_l, -1.0, e.taper_a, e.taper_b, pushed(ln[k], nb, e.inset_b), pushed(ln[0], na, e.inset_a), min_mitre)?;
    pts.extend(left.iter().rev());
    let rev: Vec<Pt> = ca1.iter().rev().copied().collect();
    pts.extend(&rev[..rev.len() - 1]);
    Ok(pitts_path(&pts))
}

// ---------------------------------------------------------------------------------
// the fitting: a list of rings -> four panels
// ---------------------------------------------------------------------------------

/// The two ends: (key a, key b, allowance a, allowance b).
pub fn end_pieces(item: &Item, std: &Standards, defaults: (&str, &str)) -> Res<(String, String, f64, f64)> {
    let ka = word_or(item.get("end_a"), defaults.0);
    let kb = word_or(item.get("end_b"), defaults.1);
    let ea = std.end(&ka)?;
    let eb = std.end(&kb)?;
    let da = crate::patterns::radius_elbow::flange_depth(item, "end_a_flange")?;
    let db = crate::patterns::radius_elbow::flange_depth(item, "end_b_flange")?;
    let aa = crate::patterns::radius_elbow::end_allow(ea, &ka, da);
    let ab = crate::patterns::radius_elbow::end_allow(eb, &kb, db);
    Ok((ka, kb, aa, ab))
}

/// Is rung k a real bend of the face (the two quadrilaterals not in one plane)?
fn real_break(rungs: &[(P3, P3)], k: usize, tol: f64) -> bool {
    let ((la, ra), (lb, rb), (lc, _rc)) = (rungs[k - 1], rungs[k], rungs[k + 1]);
    let n1 = lf::cross(lf::sub(ra, la), lf::sub(lb, la));
    let n2 = lf::cross(lf::sub(rb, lb), lf::sub(lc, lb));
    let (a, b) = (lf::norm(n1), lf::norm(n2));
    if a < 1e-12 || b < 1e-12 {
        return true;
    }
    1.0 - lf::dot(n1, n2) / (a * b) > tol
}

pub const MIN_VERTEX_GAP: f64 = 0.02;

/// A closed outline with every vertex at least `tol` from the next: of two closer
/// vertices the one nearer the line through its neighbours is dropped.
pub fn drop_close_vertices(outline: Path, tol: f64) -> Path {
    if outline.entities.iter().any(|e| !matches!(e, Entity::Line(_))) {
        return outline;
    }
    let mut pts: Vec<Pt> = outline.entities.iter().map(|e| if let Entity::Line(l) = e { l.a } else { unreachable!() }).collect();
    let n0 = pts.len();
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        for i in 0..pts.len() {
            let j = (i + 1) % pts.len();
            if py_hypot(pts[i].x - pts[j].x, pts[i].y - pts[j].y) >= tol {
                continue;
            }
            let miss = |k: usize| -> f64 {
                let m = pts.len();
                let (a, b, c) = (pts[(k + m - 1) % m], pts[k], pts[(k + 1) % m]);
                let (ux, uy) = (c.x - a.x, c.y - a.y);
                let n = py_hypot(ux, uy);
                if n < 1e-12 {
                    return 0.0;
                }
                ((b.x - a.x) * uy - (b.y - a.y) * ux).abs() / n
            };
            let drop = if miss(i) <= miss(j) { i } else { j };
            pts.remove(drop);
            changed = true;
            break;
        }
    }
    if pts.len() == n0 {
        return outline;
    }
    pitts_path(&pts)
}

/// What `ring_panels` is asked for.
pub struct RingAsk<'a> {
    pub kind: &'a str,
    pub note: String,
    pub family: &'a str,
    pub defaults: Obj,
    pub ends_default: (&'a str, &'a str),
    pub names: [&'a str; 4],
    pub extra_warnings: Vec<String>,
    pub pattern: &'a str,
}

impl<'a> RingAsk<'a> {
    pub fn new(kind: &'a str, note: String) -> Self {
        Self { kind, note, family: "rect_transitions", defaults: defaults(), ends_default: ("s_and_drive", "s_and_drive"), names: RING, extra_warnings: Vec::new(), pattern: "transition_rect" }
    }
}

/// Four Pittsburgh panels for a body made of `rings`.
pub fn ring_panels(item: &Item, std: &Standards, rings: &[Ring], ask: &RingAsk) -> Res<PatternResult> {
    let cf = cfg(std, ask.family, &ask.defaults);
    let seam_key = word_or(item.get("seam"), "pittsburgh");
    let seam = std.seam(&seam_key)?;
    if !seam.get("forms_corner").map(|v| truthy(Some(v))).unwrap_or(true) {
        return Err(format!("seam {} cannot form the corners of a four-panel fitting - pick Pittsburgh", py_repr(&Value::String(seam_key.clone()))));
    }
    let need = |k: &str| seam.get(k).and_then(py_float).ok_or_else(|| format!("'{k}'"));
    let (pocket, tab) = (need("allow_a")?, need("allow_b")?);
    let (ka, kb, a_a, a_b) = end_pieces(item, std, ask.ends_default)?;
    let (ea, eb) = (std.end(&ka)?, std.end(&kb)?);
    let fp = fit_of(item);
    let pocket_on = word_or(fp.get("pocket_on").filter(|v| truthy(Some(v))).or(item.get("pocket_on")), "depth").to_lowercase();
    if pocket_on != "width" && pocket_on != "depth" {
        return Err("pocket_on must be 'width' or 'depth' - the pair of panels that takes the Pittsburgh pocket".into());
    }
    let names = ask.names;
    let female = if pocket_on == "width" { [names[0], names[2]] } else { [names[1], names[3]] };
    let chain_a = if a_a > 0.0 { band_chain(ea, a_a) } else { None };
    let chain_b = if a_b > 0.0 { band_chain(eb, a_b) } else { None };
    let plain = std.cam_num("taper_deg", 10.0);
    let taper_a = chain_a.as_ref().map_or(plain, |c| snum(c, "taper_deg", plain));
    let taper_b = chain_b.as_ref().map_or(plain, |c| snum(c, "taper_deg", plain));
    let inset = |e: &Obj| e.get("design_inset").and_then(py_float).filter(|v| *v != 0.0).unwrap_or(0.0);
    let ends = PanelEnds { a_a, a_b, chain_a: chain_a.as_ref(), chain_b: chain_b.as_ref(), taper_a, taper_b, plain, inset_a: inset(ea), inset_b: inset(eb), end_a: ea, end_b: eb };
    let min_face = cf_num(&cf, "min_face");
    let diag = cf_str(&cf, "fold_diagonal");
    let min_mitre = cf_num(&cf, "min_mitre");
    let mut blanks = Vec::new();
    let mut planar = Vec::new();
    let mut worst_fold: f64 = 0.0;
    for (i, nm) in names.iter().enumerate() {
        let rungs = face_rungs(rings, i);
        for k in 0..rungs.len() - 1 {
            let gap = lf::dist(rungs[k].0, rungs[k + 1].0).min(lf::dist(rungs[k].1, rungs[k + 1].1));
            if gap < min_face {
                return Err(format!(
                    "the {nm} face is only {} high between two breaks - below the {} a face can be cut at; lengthen the fitting or turn the end less",
                    shop_inches(gap),
                    shop_inches(min_face)
                ));
            }
        }
        let uf = unfold_face(&rungs, &diag, 1e-6)?;
        planar.push((*nm, uf.planar_err));
        worst_fold = worst_fold.max(uf.fold_error);
        let is_female = female.contains(nm);
        let gender = if is_female { "female" } else { "male" };
        let strip = if is_female { pocket } else { tab };
        let kindk = role_kind(seam, if is_female { 'a' } else { 'b' }, &seam_key);
        let outline = drop_close_vertices(panel_outline(&uf, strip, strip, &ends, min_mitre, gender)?, MIN_VERTEX_GAP);
        let bb = outline.bbox();
        let (dx, dy) = (-bb[0], -bb[1]);
        let outline = outline.moved(dx, dy);
        let l2: Vec<P2> = uf.l.iter().map(|p| (p.0 + dx, p.1 + dy)).collect();
        let r2: Vec<P2> = uf.r.iter().map(|p| (p.0 + dx, p.1 + dy)).collect();
        let mut bends: Vec<Line> = (1..l2.len() - 1).filter(|&k| real_break(&rungs, k, 1e-8)).map(|k| Line::new(Pt::new(l2[k].0, l2[k].1), Pt::new(r2[k].0, r2[k].1))).collect();
        bends.extend(uf.folds.iter().map(|f| Line::new(Pt::new(f.0.0 + dx, f.0.1 + dy), Pt::new(f.1.0 + dx, f.1.1 + dy))));
        let ys = l2.iter().chain(&r2).map(|p| p.1);
        let height = ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min);
        let mut b = Blank::new(*nm, outline);
        b.bend_lines = bends;
        b.set("panel", *nm);
        b.set_f64("girth", lf::dist(rungs[0].0, rungs[0].1));
        b.set_f64("height", crate::nest::py_round(height + a_a + a_b, 4));
        b.set("seam_gender", gender);
        b.set("seam_kinds", json!([kindk]));
        b.set_f64("fold_error", crate::nest::py_round(uf.fold_error, 6));
        b.set("net_rungs", json!(l2.iter().zip(&r2).map(|(l, r)| json!([[l.0, l.1], [r.0, r.1]])).collect::<Vec<_>>()));
        b.set("warped", uf.warped);
        // the seam map: each panel's two side edges (the unfolded net rungs' ends)
        let both: Vec<P2> = l2.iter().chain(&r2).copied().collect();
        let nn = (2 * l2.len()) as f64;
        let cen = (crate::patterns::gap2::loft::py_sum(both.iter().map(|p| p.0)) / nn, crate::patterns::gap2::loft::py_sum(both.iter().map(|p| p.1)) / nn);
        let o = crate::seam_map::EdgeOpts { inside: Some(cen), face: crate::seam_map::ring_face(nm), ..Default::default() };
        crate::seam_map::set_edges(&mut b, vec![
            crate::seam_map::seam_edge(nm, "left", kindk, &seam_key, strip, None, &l2, &o)?,
            crate::seam_map::seam_edge(nm, "right", kindk, &seam_key, strip, None, &r2, &o)?,
        ]);
        b.set("seam_gender", gender);
        blanks.push(b);
    }
    let joints = crate::seam_map::ring_joints(&mut blanks, &seam_key)?;
    let label = seam.get("label").map(crate::pipeline::py_str).unwrap_or_default();
    let mut notes = vec![format!(
        "{} - 4 panels: {label} tab on the {} pair, pocket on the {pocket_on} pair; band corner chain both ends",
        ask.note,
        if pocket_on == "width" { "depth" } else { "width" }
    )];
    let mut warns = vec![FIRST_ARTICLE.to_string()];
    warns.extend(ask.extra_warnings.iter().cloned());
    let warped: Vec<&str> = planar.iter().filter(|(_, e)| *e > 1e-6).map(|(n, _)| *n).collect();
    if !warped.is_empty() {
        let worst_planar = planar.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        notes.push(format!(
            "Faces {} are not flat (corners miss a plane by up to {worst_planar:.4}\"): each is cut as two triangles folded on its diagonal, drawn as a bend line; the other diagonal misses by {worst_fold:.4}\"",
            warped.join(", ")
        ));
        warns.push(format!("VERIFY: a warped face is the shop's triangulated approximation - the fold diagonal is a bend line, the other diagonal is {worst_fold:.4}\" off its true length"));
    }
    for b in &blanks {
        if let Some(d) = first_defect(&b.outline) {
            let (x, y) = match d {
                Defect::Crosses(x, y) | Defect::Touches(x, y) => (x, y),
            };
            return Err(format!("the {} panel's cut crosses itself at ({x:.2}, {y:.2}) - the end is turned or offset too far for this length; lengthen the fitting or turn the end less", b.name));
        }
    }
    let mut res = PatternResult::new(ask.pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = ask.kind.to_string();
    res.joints = joints;
    res.construction = Some("ring_panels".into());
    Ok(res)
}

/// Python's `str(item.get(key) or default)` for a word read straight off the item.
pub fn item_word(item: &Item, key: &str, default: &str) -> String {
    let s = item_str(item, key, "");
    if s.is_empty() { word_or(item.get(key), default) } else { s.to_string() }
}

// ---------------------------------------------------------------------------------
// the five transitions
// ---------------------------------------------------------------------------------

fn frame_at(o: P3) -> Res<lf::Frame> {
    lf::Frame::new(o, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))
}

fn sizes(item: &Item) -> Res<(f64, f64, f64, f64)> {
    let w1 = num(item, "width", None, Some("width"), POS)?;
    let d1 = num(item, "depth", None, Some("depth"), POS)?;
    let w2 = num(item, "width2", Some(w1), Some("width at side B"), POS)?;
    let d2 = num(item, "depth2", Some(d1), Some("depth at side B"), POS)?;
    Ok((w1, d1, w2, d2))
}

fn offsets(item: &Item) -> Res<(f64, f64)> {
    Ok((num(item, "offset_x", Some(0.0), Some("offset X"), ANY)?, num(item, "offset_y", Some(0.0), Some("offset Y"), ANY)?))
}

/// The largest |angle| <= |target| that cuts clean, to 0.25 deg.
fn max_clean(ok: &dyn Fn(f64) -> bool, target: f64) -> Option<f64> {
    let sign = if target < 0.0 { -1.0 } else { 1.0 };
    let (mut lo, mut hi) = (0.0, target.abs());
    if !ok(0.0) {
        return None;
    }
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if ok(sign * mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some((lo * 4.0).floor() / 4.0)
}

/// End B turned about the width or depth axis.
pub fn build_transition_angled(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (w1, d1, w2, d2) = sizes(item)?;
    let length = num(item, "length", None, Some("length"), POS)?;
    let (ox, oy) = offsets(item)?;
    let fp = fit_of(item);
    let tilt = num(&fp, "tilt_deg", Some(0.0), Some("tilt"), ANY)?;
    let tilt2 = num(&fp, "tilt_other_deg", Some(0.0), Some("tilt about the other axis"), ANY)?;
    let axis = word_or(fp.get("tilt_axis"), "width").to_lowercase();
    if axis != "width" && axis != "depth" {
        return Err("tilt_axis must be 'width' or 'depth' - the axis end B is turned about".into());
    }
    let min_face = cf_num(&cfg(std, "rect_transitions", &defaults()), "min_face");
    let build = |t: f64| -> Res<PatternResult> {
        let a = frame_at((0.0, 0.0, 0.0))?;
        let b0 = frame_at((ox, oy, length))?;
        let b = if axis == "width" { b0.tilted(t, tilt2, 0.0)? } else { b0.tilted(tilt2, t, 0.0)? };
        let rings = [rect_ring(&a, w1, d1), rect_ring(&b, w2, d2)];
        let low = rings[1].iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
        let below = rings[0].iter().map(|c| lf::dot(lf::sub(*c, b.o), b.ez)).fold(f64::NEG_INFINITY, f64::max);
        if low < min_face || below > -min_face {
            return Err("end B runs into end A".into());
        }
        let note = format!(
            "Angled transition: {}x{} -> {}x{} over {}\" net, end B turned {} deg about the {axis} axis{}{}",
            fmt_g(w1),
            fmt_g(d1),
            fmt_g(w2),
            fmt_g(d2),
            fmt_g(length),
            fmt_g(t),
            if tilt2 != 0.0 { format!(" and {} deg about the other", fmt_g(tilt2)) } else { String::new() },
            if ox != 0.0 || oy != 0.0 { format!(", offset ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() }
        );
        ring_panels(item, std, &rings, &RingAsk::new("Angled transition", note))
    };
    build(tilt).map_err(|e| {
        let way = match max_clean(&|t| build(t).is_ok(), tilt) {
            Some(lim) => format!(" The most end B can be turned at this size is about {} deg; or lengthen the fitting.", fmt_g(lim)),
            None => " Lengthen the fitting or turn the end less.".into(),
        };
        format!("tilt_deg {}: {e}.{way}", fmt_g(tilt))
    })
}

/// End B turned about the duct axis.
pub fn build_transition_twisted(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (w1, d1, w2, d2) = sizes(item)?;
    let length = num(item, "length", None, Some("length"), POS)?;
    let (ox, oy) = offsets(item)?;
    let twist = num(&fit_of(item), "twist_deg", Some(0.0), Some("twist"), ANY)?;
    let rings_for = |t: f64| -> Res<[Ring; 2]> { Ok([rect_ring(&frame_at((0.0, 0.0, 0.0))?, w1, d1), rect_ring(&frame_at((ox, oy, length))?.tilted(0.0, 0.0, t)?, w2, d2)]) };
    let note = format!(
        "Twisted transition: {}x{} -> {}x{} over {}\" net, end B turned {} deg about the duct axis",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        fmt_g(length),
        fmt_g(twist)
    );
    rings_for(twist).and_then(|r| ring_panels(item, std, &r, &RingAsk::new("Twisted transition", note))).map_err(|e| {
        let clean = |t: f64| rings_for(t).and_then(|r| ring_panels(item, std, &r, &RingAsk::new("Twisted transition", String::new()))).is_ok();
        let way = match max_clean(&clean, twist) {
            Some(lim) => format!(" The most this size can be twisted is about {} deg; or lengthen the fitting.", fmt_g(lim)),
            None => " Lengthen the fitting or twist it less.".into(),
        };
        format!("twist_deg {}: {e}.{way}", fmt_g(twist))
    })
}

fn end_design_inset(std: &Standards, key: &str) -> Res<f64> {
    Ok(std.end(key)?.get("design_inset").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0))
}

/// A transition with a straight collar of its own length on each end.
pub fn build_taper_unequal_ext(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (w1, d1, w2, d2) = sizes(item)?;
    let fp = fit_of(item);
    let length = num(item, "length", None, Some("taper length"), POS)?;
    let ext_a = num(&fp, "ext_a", Some(0.0), Some("straight at side A"), NONNEG)?;
    let ext_b = num(&fp, "ext_b", Some(0.0), Some("straight at side B"), NONNEG)?;
    let (ka, kb, _, _) = end_pieces(item, std, ("s_and_drive", "s_and_drive"))?;
    let (ia, ib) = (end_design_inset(std, &ka)?, end_design_inset(std, &kb)?);
    let mut l = length;
    let (mut net_a, mut net_b) = (0.0, 0.0);
    if ext_a > 0.0 {
        net_a = ext_a - ia;
    } else {
        l -= ia;
    }
    if ext_b > 0.0 {
        net_b = ext_b - ib;
    } else {
        l -= ib;
    }
    if (ext_a > 0.0 && net_a <= 0.0) || (ext_b > 0.0 && net_b <= 0.0) {
        return Err(format!(
            "a straight collar is too short for its connector - the design inset takes {} (side A) / {} (side B) off it; make it longer or set it to 0",
            shop_inches(ia),
            shop_inches(ib)
        ));
    }
    if l <= 0.0 {
        return Err(format!("taper length is too short for its connectors - the design inset takes {} / {} off it; give the taper more length", shop_inches(ia), shop_inches(ib)));
    }
    let (ox, oy) = offsets(item)?;
    let a = frame_at((0.0, 0.0, 0.0))?;
    let b = frame_at((ox, oy, l))?;
    let mut rings = Vec::new();
    if net_a > 0.0 {
        rings.push(rect_ring(&a.moved(-net_a)?, w1, d1));
    }
    rings.push(rect_ring(&a, w1, d1));
    rings.push(rect_ring(&b, w2, d2));
    if net_b > 0.0 {
        rings.push(rect_ring(&b.moved(net_b)?, w2, d2));
    }
    let note = format!(
        "Tapered transition: {}x{} -> {}x{}, taper {}\" net with {}\" straight at A and {}\" at B",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        fmt_g(l),
        fmt_g(net_a),
        fmt_g(net_b)
    );
    ring_panels(item, std, &rings, &RingAsk::new("Tapered transition", note))
}

/// An offset that moves in width and depth.
pub fn build_offset_two_way(item: &Item, std: &Standards) -> Res<PatternResult> {
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let length = num(item, "length", None, Some("length"), POS)?;
    let (ox, oy) = offsets(item)?;
    if ox.abs() < 1e-9 && oy.abs() < 1e-9 {
        return Err("offset X and offset Y are both 0 - that is a straight; give the offset along width and depth, or cut a straight duct".into());
    }
    let rings = [rect_ring(&frame_at((0.0, 0.0, 0.0))?, w, d), rect_ring(&frame_at((ox, oy, length))?, w, d)];
    let note = format!("Two-way offset: {}x{}, offset ({}, {}) over {}\" net", fmt_g(w), fmt_g(d), fmt_g(ox), fmt_g(oy), fmt_g(length));
    let mut res = ring_panels(item, std, &rings, &RingAsk::new("Offset", note))?;
    res.notes.push("Both end sections are the same size and only moved, so all four faces are parallelograms - flat, developed exactly, no bend line inside a panel".into());
    Ok(res)
}

fn shift(ax: &str, v: f64) -> (f64, f64) {
    if ax == "x" { (v, 0.0) } else { (0.0, v) }
}

/// Offset, straight, offset - mitred (ring panels folded at each break) or radius (two
/// ogee offsets with a straight between). `run1` / `run2` arrive net.
pub fn build_double_offset(item: &Item, std: &Standards) -> Res<PatternResult> {
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let fp = fit_of(item);
    let o1 = num(&fp, "offset1", None, Some("first offset"), ANY)?;
    let o2 = num(&fp, "offset2", None, Some("second offset"), ANY)?;
    let r1 = num(&fp, "run1", None, Some("first run"), POS)?;
    let r2 = num(&fp, "run2", None, Some("second run"), POS)?;
    let st = num(&fp, "straight", Some(0.0), Some("straight between"), NONNEG)?;
    let ax1 = word_or(fp.get("offset_axis"), "x").to_lowercase();
    let ax2 = word_or(fp.get("offset2_axis"), &ax1).to_lowercase();
    for a in [&ax1, &ax2] {
        if a != "x" && a != "y" {
            return Err("offset_axis must be 'x' (across the width) or 'y' (across the depth)".into());
        }
    }
    if o1.abs() < 1e-9 || o2.abs() < 1e-9 {
        return Err("both offsets need a size - a double offset with an offset of 0 is a single offset; use the offset tile".into());
    }
    let construction = word_or(fp.get("construction"), "mitred").to_lowercase();
    if construction != "mitred" && construction != "radius" {
        return Err("construction must be 'mitred' (flat faces folded at each break) or 'radius' (two ogee offsets with a straight between)".into());
    }
    if construction == "radius" {
        return double_offset_radius(item, std, w, d, (o1, o2), (r1, r2), st, &ax1, &ax2, &fp);
    }
    let (s1, s2) = (shift(&ax1, o1), shift(&ax2, o2));
    let mut z = vec![0.0, r1];
    let mut cx = vec![(0.0, 0.0), s1];
    if st > 0.0 {
        z.push(r1 + st);
        cx.push(s1);
    }
    z.push(z[z.len() - 1] + r2);
    cx.push((s1.0 + s2.0, s1.1 + s2.1));
    let mut rings = Vec::new();
    for (zz, c) in z.iter().zip(&cx) {
        rings.push(rect_ring(&frame_at((c.0, c.1, *zz))?, w, d));
    }
    let note = format!(
        "Double offset (mitred): {}x{}, {}\" {ax1} over {}\", {}\" straight, {}\" {ax2} over {}\" (net)",
        fmt_g(w),
        fmt_g(d),
        fmt_g(o1),
        fmt_g(r1),
        fmt_g(st),
        fmt_g(o2),
        fmt_g(r2)
    );
    let mut res = ring_panels(item, std, &rings, &RingAsk::new("Double offset", note))?;
    res.notes.push("A bend line crosses every panel at each break; the Pittsburgh strip is mitred across it".into());
    res.warnings.push("VERIFY: the seam strip is cut continuous across the bend (mitred) - no relief notch at the break; the first article decides if the shop wants one".into());
    Ok(res)
}

fn double_offset_radius(item: &Item, std: &Standards, w: f64, d: f64, offs: (f64, f64), runs: (f64, f64), st: f64, ax1: &str, ax2: &str, fp: &Obj) -> Res<PatternResult> {
    if ax1 != ax2 {
        return Err("the radius construction jogs both offsets in one plane; set offset2_axis equal to offset_axis, or use the mitred construction".into());
    }
    let joint = word_or(fp.get("joint_end"), "s_and_drive");
    let ij = end_design_inset(std, &joint)?;
    let mut base = Obj::new();
    for k in ["seam", "end_a_flange", "end_b_flange", "gauge", "gauge_table", "material"] {
        if let Some(v) = item.get(k) {
            base.insert(k.into(), v.clone());
        }
    }
    let jog = if ax1 == "x" { "offset_x" } else { "offset_y" };
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut warns = vec![FIRST_ARTICLE.to_string()];
    let ea_key = word_or(item.get("end_a"), "s_and_drive");
    let eb_key = word_or(item.get("end_b"), "s_and_drive");
    for (tag, run, off, ends) in [("OG1", runs.0 - ij, offs.0, (ea_key.as_str(), joint.as_str())), ("OG2", runs.1 - ij, offs.1, (joint.as_str(), eb_key.as_str()))] {
        let first = tag == "OG1";
        if run <= 0.0 {
            return Err(format!(
                "the {} run is too short for the connector between the two offsets - it must be more than {} plus its outer connector",
                if first { "first" } else { "second" },
                shop_inches(ij)
            ));
        }
        let mut it = base.clone();
        it.insert("type".into(), json!("ogee_offset"));
        it.insert("width".into(), json!(w));
        it.insert("depth".into(), json!(d));
        it.insert("length".into(), json!(run));
        it.insert(jog.into(), json!(off));
        it.insert("end_a".into(), json!(ends.0));
        it.insert("end_b".into(), json!(ends.1));
        let mut r = crate::patterns::ogee_offset::ogee_offset(&it, std).map_err(|e| {
            let n = if first { "1" } else { "2" };
            format!(
                "the {} offset (offset{n} {} over run{n} {} net): {e}; lengthen run{n}, reduce offset{n}, or use the mitred construction",
                if first { "first" } else { "second" },
                shop_inches(off.abs()),
                shop_inches(run)
            )
        })?;
        crate::seam_map::stamp(&mut r.blanks, &it, std);
        for mut b in r.blanks {
            b.name = format!("{tag}-{}", b.name);
            out.push(b);
        }
        notes.extend(r.notes.iter().take(1).map(|n| format!("{tag}: {n}")));
        for x in r.warnings {
            if !warns.contains(&x) {
                warns.push(x);
            }
        }
    }
    let seam = word_or(base.get("seam"), "pittsburgh");
    if st > 0.0 {
        let net_st = st - 2.0 * ij;
        if net_st <= 0.0 {
            return Err(format!(
                "the straight between the offsets is {} - it must be more than {} for the two connectors; lengthen it or set it to 0",
                shop_inches(st),
                shop_inches(2.0 * ij)
            ));
        }
        out.push(super::rect_boxes::wrap_blank(std, &[w, d, w, d], net_st, &joint, &joint, &seam, "STRAIGHT", (None, None))?);
        notes.push(format!("STRAIGHT: {}\" net between the two offsets", fmt_g(net_st)));
    }
    let label = std.end(&joint)?.get("label").map(crate::pipeline::py_str).unwrap_or_else(|| joint.clone());
    warns.push(format!("VERIFY: the straight between the two ogee offsets is a one-piece wrap joined to each by a {label} connector - no production file cuts a double offset"));
    let mut res = PatternResult::new("double_offset");
    res.blanks = out;
    res.notes = notes;
    res.warnings = warns;
    res.kind = "Double offset".into();
    res.construction = Some("radius".into());
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

/// A true mesh of a ring body: one quad per face per ring pair.
pub fn mesh_from_rings(typ: &str, rings: &[Ring], names: &[&str], meta: Vec<(&str, Value)>) -> crate::mesh3d::Mesh3D {
    let mut bld = crate::mesh3d::B::default();
    for (i, nm) in names.iter().enumerate() {
        for k in 0..rings.len().saturating_sub(1) {
            let (a, b) = (rings[k][i], rings[k][(i + 1) % 4]);
            let (c, d) = (rings[k + 1][(i + 1) % 4], rings[k + 1][i]);
            bld.add_quad(a, b, c, d, nm);
        }
    }
    bld.mesh(typ, crate::mesh3d::KIND_TRUE, meta)
}

/// Both ends' design insets.
fn insets(item: &Item, std: &Standards) -> Res<(f64, f64)> {
    let (ka, kb, _, _) = end_pieces(item, std, ("s_and_drive", "s_and_drive"))?;
    Ok((end_design_inset(std, &ka)?, end_design_inset(std, &kb)?))
}

/// The run between the connector planes (the item's length less both insets).
fn net_length_design(item: &Item, std: &Standards) -> Res<f64> {
    let (ia, ib) = insets(item, std)?;
    Ok((num(item, "length", None, Some("length"), POS)? - ia - ib).max(0.5))
}

/// Lateral position at axial station t of one ogee: two tangent arcs of radius
/// (run^2 + off^2) / (4 |off|), each turning through half the jog.
fn s_curve(t: f64, run: f64, off: f64) -> f64 {
    let r = (run * run + off * off) / (4.0 * off.abs());
    let sgn = if off > 0.0 { 1.0 } else { -1.0 };
    if t <= run / 2.0 {
        return sgn * (r - (r * r - t * t).max(0.0).sqrt());
    }
    let u = run - t;
    off - sgn * (r - (r * r - u * u).max(0.0).sqrt())
}

/// A ring-body transition's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    let none = || Vec::new();
    Some(match typ {
        "transition_angled" => (|| {
            let (w1, d1, w2, d2) = sizes(item)?;
            let fp = fit_of(item);
            let length = net_length_design(item, std)?;
            let (ox, oy) = (num(item, "offset_x", Some(0.0), None, ANY)?, num(item, "offset_y", Some(0.0), None, ANY)?);
            let tilt = num(&fp, "tilt_deg", Some(0.0), None, ANY)?;
            let axis = word_or(fp.get("tilt_axis"), "width").to_lowercase();
            let tilt2 = num(&fp, "tilt_other_deg", Some(0.0), None, ANY)?;
            let b0 = frame_at((ox, oy, length))?;
            let b = if axis == "width" { b0.tilted(tilt, tilt2, 0.0)? } else { b0.tilted(tilt2, tilt, 0.0)? };
            Ok(mesh_from_rings(typ, &[rect_ring(&frame_at((0.0, 0.0, 0.0))?, w1, d1), rect_ring(&b, w2, d2)], &RING, none()))
        })(),
        "transition_twisted" => (|| {
            let (w1, d1, w2, d2) = sizes(item)?;
            let (ox, oy) = (num(item, "offset_x", Some(0.0), None, ANY)?, num(item, "offset_y", Some(0.0), None, ANY)?);
            let b = frame_at((ox, oy, net_length_design(item, std)?))?.tilted(0.0, 0.0, num(&fit_of(item), "twist_deg", Some(0.0), None, ANY)?)?;
            Ok(mesh_from_rings(typ, &[rect_ring(&frame_at((0.0, 0.0, 0.0))?, w1, d1), rect_ring(&b, w2, d2)], &RING, none()))
        })(),
        "taper_unequal_ext" => (|| {
            let (w1, d1, w2, d2) = sizes(item)?;
            let fp = fit_of(item);
            let length = num(item, "length", None, Some("taper length"), POS)?;
            let ext_a = num(&fp, "ext_a", Some(0.0), Some("straight at side A"), NONNEG)?;
            let ext_b = num(&fp, "ext_b", Some(0.0), Some("straight at side B"), NONNEG)?;
            let (ia, ib) = insets(item, std)?;
            let mut l = length;
            let (mut net_a, mut net_b) = (0.0, 0.0);
            if ext_a > 0.0 {
                net_a = ext_a - ia;
            } else {
                l -= ia;
            }
            if ext_b > 0.0 {
                net_b = ext_b - ib;
            } else {
                l -= ib;
            }
            if (ext_a > 0.0 && net_a <= 0.0) || (ext_b > 0.0 && net_b <= 0.0) {
                return Err(format!(
                    "a straight collar is too short for its connector - the design inset takes {} (side A) / {} (side B) off it; make it longer or set it to 0",
                    shop_inches(ia),
                    shop_inches(ib)
                ));
            }
            if l <= 0.0 {
                return Err(format!("taper length is too short for its connectors - the design inset takes {} / {} off it; give the taper more length", shop_inches(ia), shop_inches(ib)));
            }
            let (ox, oy) = offsets(item)?;
            let (a, b) = (frame_at((0.0, 0.0, 0.0))?, frame_at((ox, oy, l))?);
            let mut rings = Vec::new();
            if net_a > 0.0 {
                rings.push(rect_ring(&a.moved(-net_a)?, w1, d1));
            }
            rings.push(rect_ring(&a, w1, d1));
            rings.push(rect_ring(&b, w2, d2));
            if net_b > 0.0 {
                rings.push(rect_ring(&b.moved(net_b)?, w2, d2));
            }
            Ok(mesh_from_rings(typ, &rings, &RING, none()))
        })(),
        "offset_two_way" => (|| {
            let w = num(item, "width", None, Some("width"), POS)?;
            let d = num(item, "depth", None, Some("depth"), POS)?;
            let (ox, oy) = (num(item, "offset_x", Some(0.0), None, ANY)?, num(item, "offset_y", Some(0.0), None, ANY)?);
            let b = frame_at((ox, oy, net_length_design(item, std)?))?;
            Ok(mesh_from_rings(typ, &[rect_ring(&frame_at((0.0, 0.0, 0.0))?, w, d), rect_ring(&b, w, d)], &RING, none()))
        })(),
        "double_offset" => (|| {
            let w = num(item, "width", None, Some("width"), POS)?;
            let d = num(item, "depth", None, Some("depth"), POS)?;
            let fp = fit_of(item);
            let o1 = num(&fp, "offset1", None, Some("first offset"), ANY)?;
            let o2 = num(&fp, "offset2", None, Some("second offset"), ANY)?;
            let r1 = num(&fp, "run1", None, Some("first run"), POS)?;
            let r2 = num(&fp, "run2", None, Some("second run"), POS)?;
            let st = num(&fp, "straight", Some(0.0), Some("straight between"), NONNEG)?;
            let ax1 = word_or(fp.get("offset_axis"), "x").to_lowercase();
            let ax2 = word_or(fp.get("offset2_axis"), &ax1).to_lowercase();
            for a in [&ax1, &ax2] {
                if a != "x" && a != "y" {
                    return Err("offset_axis must be 'x' (across the width) or 'y' (across the depth)".into());
                }
            }
            if o1.abs() < 1e-9 || o2.abs() < 1e-9 {
                return Err("both offsets need a size - a double offset with an offset of 0 is a single offset; use the offset tile".into());
            }
            let construction = word_or(fp.get("construction"), "mitred").to_lowercase();
            if construction != "mitred" && construction != "radius" {
                return Err("construction must be 'mitred' (flat faces folded at each break) or 'radius' (two ogee offsets with a straight between)".into());
            }
            let (ia, ib) = insets(item, std)?;
            let (r1, r2) = ((r1 - ia).max(0.5), (r2 - ib).max(0.5));
            let mut rings = Vec::new();
            if construction == "mitred" {
                let (s1, s2) = (shift(&ax1, o1), shift(&ax2, o2));
                let mut z = vec![0.0, r1];
                let mut cx = vec![(0.0, 0.0), s1];
                if st > 0.0 {
                    z.push(r1 + st);
                    cx.push(s1);
                }
                z.push(z[z.len() - 1] + r2);
                cx.push((s1.0 + s2.0, s1.1 + s2.1));
                for (zz, c) in z.iter().zip(&cx) {
                    rings.push(rect_ring(&frame_at((c.0, c.1, *zz))?, w, d));
                }
                return Ok(mesh_from_rings(typ, &rings, &RING, none()));
            }
            let ij = end_design_inset(std, &word_or(fp.get("joint_end"), "s_and_drive"))?;
            let (r1, r2) = ((r1 - ij).max(0.5), (r2 - ij).max(0.5));
            let stn = if st > 0.0 { (st - 2.0 * ij).max(0.0) } else { 0.0 };
            let steps = 24;
            let (s1, s2) = (shift(&ax1, 1.0), shift(&ax2, 1.0));
            for k in 0..=steps {
                let t = r1 * k as f64 / steps as f64;
                let c = s_curve(t, r1, o1);
                rings.push(rect_ring(&frame_at((s1.0 * c, s1.1 * c, t))?, w, d));
            }
            let base = (s1.0 * o1, s1.1 * o1);
            let mut z0 = r1;
            if stn > 0.0 {
                rings.push(rect_ring(&frame_at((base.0, base.1, z0 + stn))?, w, d));
                z0 += stn;
            }
            for k in 1..=steps {
                let t = r2 * k as f64 / steps as f64;
                let c = s_curve(t, r2, o2);
                rings.push(rect_ring(&frame_at((base.0 + s2.0 * c, base.1 + s2.1 * c, z0 + t))?, w, d));
            }
            Ok(mesh_from_rings(typ, &rings, &RING, none()))
        })(),
        _ => return None,
    })
}
