//! The round and flat-oval specials of the second batch: the elliptical reducer, the
//! split cone with holes and the oval damper.
//!
//! ELLIPTICAL REDUCER. A true ellipse is not made of circular arcs, so the elliptical end
//! is laid out as the drafting-board four-centre oval: two pairs of tangent arcs through
//! both axis vertices (semi-axes a > b, D = sqrt(a^2 + b^2)):
//!
//! ```text
//!     R_end  = (D - (a - b)) D / (2 a)                   at the ends of the major axis
//!     R_side = (2 a R_end - a^2 - b^2) / (2 (R_end - b))  at the ends of the minor axis
//! ```
//!
//! centres (a - R_end, 0) and (0, b - R_side). It is the shape that is built (its miss
//! from the true ellipse is noted), a section of four arcs the ruled developer pairs with
//! the round end exactly.
//!
//! SPLIT CONE WITH HOLES. A cone (concentric, or eccentric with `offset`) cut in two
//! halves with a row of holes at a pitch: down the middle element of each half (a
//! perforated cone) or in the seam flaps (a clamshell closed round an existing duct).
//!
//! OVAL DAMPER. The flat-oval sleeve of the item's length with the two shaft holes (the
//! shaft on the minor axis by default, the sleeve's seam moved a quarter of the way
//! along a flat so it clears the holes) and the blade: the oval less the blade
//! clearance, a flat plate.
//!
//! Every result warns FIRST ARTICLE; the numbers read from `gap2.round.*` are the
//! defaults below.

use super::rect_transitions::{cf_num, cfg, py_float};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Entity, Path, Pt, py_hypot, py_sq};
use crate::job::{Item, fmt_g};
use crate::outline_check::first_defect;
use crate::patterns::face_split::py_repr;
use crate::patterns::flat_oval::{nicked_edge, oval_plate_path};
use crate::patterns::round_damper::blade_clearance;
use crate::patterns::reducers::{Transition, blank_from, build_transition, orient_narrow};
use crate::patterns::ruled::{StripEdges, closed_path, develop_transition};
use crate::patterns::sections::{Kind, OVAL_SEAM_DEFAULT, P2, Piece, Section, k_from, rotate_to_seam, tangent_s};
use crate::standards::{Obj, Standards, num, text, truthy};
use serde_json::{Value, json};

type Res<T> = Result<T, String>;

fn defaults() -> Obj {
    json!({
        "hole_edge": 0.25,
        "hole_margin": 1.0,
        "max_holes": 400,
        "ellipse_dev_warn": 0.05,
        "shaft_hole_dia": 0.5,
        "shaft_seam_frac": 0.25
    })
    .as_object()
    .unwrap()
    .clone()
}

fn cf(std: &Standards) -> Obj {
    cfg(std, "round", &defaults())
}

fn quarter() -> f64 {
    90f64.to_radians()
}

fn half_turn() -> f64 {
    180f64.to_radians()
}

fn three_quarter() -> f64 {
    270f64.to_radians()
}

/// Limits on a number: more than, at least, less than, at most.
#[derive(Default, Clone, Copy)]
struct Lim {
    gt: Option<f64>,
    ge: Option<f64>,
    lt: Option<f64>,
    le: Option<f64>,
}

fn gt(v: f64) -> Lim {
    Lim { gt: Some(v), ..Default::default() }
}

fn ge(v: f64) -> Lim {
    Lim { ge: Some(v), ..Default::default() }
}

fn missing(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v == Some(&Value::String(String::new()))
}

/// The first value given (not None, not empty).
fn first<'a>(vals: &[Option<&'a Value>]) -> Option<&'a Value> {
    vals.iter().copied().find(|v| !missing(*v)).flatten()
}

/// A number field: a missing one takes `default` (none = needed), anything unreadable
/// or out of its limits is refused naming the field and the way out.
fn num_f(v: Option<&Value>, field: &str, default: Option<f64>, lim: Lim, fix: &str) -> Res<f64> {
    if missing(v) {
        return match default {
            Some(d) => Ok(d),
            None => Err(format!("{field} is needed - {}", if fix.is_empty() { "type it in the takeoff" } else { fix })),
        };
    }
    let v = v.unwrap();
    let x = py_float(v).ok_or_else(|| format!("{field} {} is not a number", py_repr(v)))?;
    if !x.is_finite() {
        return Err(format!("{field} must be a finite number"));
    }
    // x is finite here, so each limit reads the plain way round
    let way = if fix.is_empty() { String::new() } else { format!(" - {fix}") };
    if let Some(g) = lim.gt.filter(|g| x <= *g) {
        return Err(format!("{field} {} must be more than {}{way}", shop_inches(x), shop_inches(g)));
    }
    if let Some(g) = lim.ge.filter(|g| x < *g) {
        return Err(format!("{field} {} must be at least {}{way}", shop_inches(x), shop_inches(g)));
    }
    if let Some(g) = lim.lt.filter(|g| x >= *g) {
        return Err(format!("{field} {} must be less than {}{way}", shop_inches(x), shop_inches(g)));
    }
    if let Some(g) = lim.le.filter(|g| x > *g) {
        return Err(format!("{field} {} must be at most {}{way}", shop_inches(x), shop_inches(g)));
    }
    Ok(x)
}

fn fit(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Python's `str(v or default).lower()`.
fn word(v: Option<&Value>, default: &str) -> String {
    match v {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v).to_lowercase(),
        _ => default.to_string(),
    }
}

// ---------------------------------------------------------------------------------
// the four-centre oval
// ---------------------------------------------------------------------------------

/// The four-centre oval of semi-axes a > b > 0.
#[derive(Clone, Copy, Debug)]
pub struct FourCentre {
    pub a: f64,
    pub b: f64,
    /// The radius at the ends of the major axis.
    pub r_end: f64,
    /// The radius at the ends of the minor axis.
    pub r_side: f64,
    /// The centre offsets from the middle along the major / minor axis.
    pub c_end: f64,
    pub c_side: f64,
    /// The outward-normal angle of the tangent points, from the major axis.
    pub theta: f64,
    pub closure: f64,
}

pub fn four_centre(a: f64, b: f64) -> Res<FourCentre> {
    if !(a > b && b > 0.0) {
        return Err(format!("four-centre oval needs semi-axes a > b > 0 (got {} and {})", fmt_g(a), fmt_g(b)));
    }
    let d = py_hypot(a, b);
    let r_end = (d - (a - b)) * d / (2.0 * a);
    let r_side = (2.0 * a * r_end - a * a - b * b) / (2.0 * (r_end - b));
    let c_end = a - r_end;
    let c_side = r_side - b;
    let closure = (py_hypot(c_end, c_side) - (r_side - r_end)).abs();
    Ok(FourCentre { a, b, r_end, r_side, c_end, c_side, theta: c_side.atan2(c_end), closure })
}

/// The largest radial miss (inches) of the four-centre oval from the true ellipse of
/// the same semi-axes, sampled round one quadrant.
pub fn ellipse_deviation(fc: &FourCentre, n: usize) -> f64 {
    let (a, b, th) = (fc.a, fc.b, fc.theta);
    let mut worst = 0.0;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let (x, y) = if t <= 0.5 {
            let psi = th * (2.0 * t);
            (fc.c_end + fc.r_end * psi.cos(), fc.r_end * psi.sin())
        } else {
            let psi = th + (quarter() - th) * (2.0 * t - 1.0);
            (fc.r_side * psi.cos(), -fc.c_side + fc.r_side * psi.sin())
        };
        let phi = y.atan2(x);
        let r_e = a * b / py_hypot(b * phi.cos(), a * phi.sin());
        let miss = (py_hypot(x, y) - r_e).abs();
        if miss > worst {
            worst = miss;
        }
    }
    worst
}

/// The four-centre ellipse `width` (along u) x `depth` (along v), the larger the major
/// axis; its seam in the middle of the arc at the end of the minor axis on the -v side
/// (wide) or the -u side (tall).
pub fn ellipse_section(width: f64, depth: f64, seam_psi: Option<f64>, std: &Standards) -> Res<Section> {
    let (w, d) = (width, depth);
    if (w - d).abs() < 1e-9 {
        return Err(format!("width {} and depth {} are equal - that is a round: use the round reducer", shop_inches(w), shop_inches(d)));
    }
    let wide = w > d;
    let (a, b) = if wide { (w / 2.0, d / 2.0) } else { (d / 2.0, w / 2.0) };
    let fc = four_centre(a, b)?;
    let th = fc.theta;
    let (ce, cs, re, rs) = (fc.c_end, fc.c_side, fc.r_end, fc.r_side);
    let o = (0.0, 0.0);
    let mut canon = vec![
        Piece::new(false, (ce, 0.0), o, re, -th, th),
        Piece::new(false, (0.0, -cs), o, rs, th, half_turn() - th),
        Piece::new(false, (-ce, 0.0), o, re, half_turn() - th, half_turn() + th),
        Piece::new(false, (0.0, cs), o, rs, half_turn() + th, 2.0 * half_turn() - th),
    ];
    if !wide {
        canon = canon.into_iter().map(|p| Piece::new(false, (-p.a.1, p.a.0), p.b, p.r, p.psi0 + quarter(), p.psi1 + quarter())).collect();
    }
    let sp = seam_psi.unwrap_or(if wide { three_quarter() } else { half_turn() });
    Ok(Section::new(rotate_to_seam(&canon, sp, 0.5)?, k_from(std), Kind::Ellipse, (w, d)))
}

/// A comparison girth of the true ellipse for the notes only (the cut girth always
/// comes from the section and the standards' arc constant).
fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let h = py_sq((a - b) / (a + b));
    half_turn() * (a + b) * (1.0 + 3.0 * h / (10.0 + (4.0 - 3.0 * h).sqrt()))
}

// ---------------------------------------------------------------------------------
// shared: a clean-cut check with the way out
// ---------------------------------------------------------------------------------

type Core = fn(&Item, &Standards) -> Res<PatternResult>;

fn clean(res: &PatternResult) -> bool {
    !res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
}

/// Python's `isinstance(v, (int, float))` (a boolean is an int).
fn plain_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

fn length_of(item: &Item) -> f64 {
    match item.get("length") {
        Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// The shortest `length` (on a 1/16 grid) at which `core` cuts clean, or None when none
/// is found within a generous bound.
fn shortest_clean(core: Core, item: &Item, std: &Standards) -> Option<f64> {
    let l = length_of(item);
    let fp = fit(item);
    let sizes: Vec<f64> = [item.get("width"), item.get("depth"), fp.get("dia"), fp.get("dia2")].into_iter().filter_map(plain_number).collect();
    let biggest = sizes.iter().copied().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| if v > m { v } else { m })));
    let hi = l + 24f64.max(4.0 * biggest.unwrap_or(24.0));
    let ok = |v: f64| {
        let mut it = item.clone();
        it.insert("length".into(), crate::job::num_value(v));
        core(&it, std).is_ok_and(|r| clean(&r))
    };
    if !ok(hi) {
        return None;
    }
    let (mut bad, mut good) = (l, hi);
    while good - bad > 1.0 / 16.0 {
        let mid = (bad + good) / 2.0;
        if ok(mid) {
            good = mid;
        } else {
            bad = mid;
        }
    }
    let mut need = (good * 16.0 - 1e-9).ceil() / 16.0;
    while !(0..5).all(|k| ok(need + k as f64 / 16.0)) {
        need += 1.0 / 16.0;
        if need > hi {
            return None;
        }
    }
    Some(need)
}

/// What the two connector ends' design insets took off the typed length.
fn inset_total(item: &Item, std: &Standards) -> f64 {
    let mut tot = 0.0;
    for e in ["end_a", "end_b"] {
        let key = match item.get(e) {
            Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
            _ => "raw".to_string(),
        };
        if let Ok(end) = std.end(&key) {
            tot += match end.get("design_inset") {
                Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
                _ => 0.0,
            };
        }
    }
    tot
}

fn too_short(label: &str, item: &Item, core: Core, std: &Standards) -> String {
    let l = length_of(item);
    let ins = inset_total(item, std);
    let need = shortest_clean(core, item, std);
    let mut msg = format!(
        "{label}: at {} long the change in size between the two ends is too abrupt - the flat piece folds back over itself at an end",
        shop_inches(l + ins)
    );
    match need {
        Some(n) => msg += &format!("; the shortest it develops clean is {} - make the length at least that", shop_inches(n + ins)),
        None => msg += "; make it longer or make the two ends closer in size",
    }
    msg
}

// ---------------------------------------------------------------------------------
// the elliptical reducer
// ---------------------------------------------------------------------------------

fn elliptical_core(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let fp = fit(item);
    let w = num_f(item.get("width"), "width", None, gt(0.0), "the ellipse width (end A) in inches")?;
    let d = num_f(item.get("depth"), "depth", None, gt(0.0), "the ellipse depth (end A) in inches")?;
    let dia = num_f(first(&[fp.get("dia"), item.get("diameter")]), "dia", None, gt(0.0), "fit_params.dia is the round end (end B)")?;
    let l = num_f(item.get("length"), "length", None, gt(0.0), "the distance between the two ends")?;
    let ox = num_f(item.get("offset_x"), "offset_x", Some(0.0), Lim::default(), "")?;
    let oy = num_f(item.get("offset_y"), "offset_y", Some(0.0), Lim::default(), "")?;
    if (w - d).abs() < 1e-9 {
        return Err(format!(
            "width {} and depth {} are equal - an ellipse needs two different axes; for a round end use the round reducer",
            shop_inches(w),
            shop_inches(d)
        ));
    }
    let a_sec = ellipse_section(w, d, None, std)?;
    let b_sec = Section::round(dia, a_sec.seam_psi(), std)?;
    let (a, b) = (w.max(d) / 2.0, w.min(d) / 2.0);
    let fc = four_centre(a, b)?;
    let dev = ellipse_deviation(&fc, 400);
    let notes = vec![
        format!(
            "Four-centre ellipse {}\" x {}\": arcs R {:.4}\" (ends of the major axis) and R {:.4}\" (ends of the minor axis), tangent at {:.3} deg from the major axis; girth {:.4}\" (true ellipse {:.4}\"); largest radial miss from the true ellipse {dev:.4}\".",
            fmt_g(w),
            fmt_g(d),
            fc.r_end,
            fc.r_side,
            fc.theta.to_degrees(),
            a_sec.perimeter,
            ellipse_perimeter(a, b)
        ),
        "Every pair of arcs joins the round end in an oblique cone, the cones share their boundary rulings - the body is developable and is unfolded exactly (true 3D lengths).".to_string(),
    ];
    let mut warns = Vec::new();
    let limit = cf_num(&c, "ellipse_dev_warn");
    if dev > limit {
        warns.push(format!(
            "VERIFY: the four-centre oval misses the true ellipse by {dev:.3}\" (more than {}\") at this axis ratio {:.2}:1 - the oval is what is cut; check it against the duct it mates with",
            fmt_g(limit),
            w.max(d) / w.min(d)
        ));
    }
    let t = Transition {
        a: a_sec,
        b: b_sec,
        length: l,
        ox,
        oy,
        pattern: "elliptical_reducer",
        label: "Elliptical reducer",
        default_end_a: "raw",
        default_seam: OVAL_SEAM_DEFAULT,
        extra_notes: notes,
        extra_warnings: warns,
    };
    let mut res = build_transition(t, item, std)?;
    res.warnings.push(
        "FIRST ARTICLE / VERIFY: the elliptical end is the four-centre oval (an approximation of the ellipse by circular arcs) - nothing else has been cut to this shape; confirm the oval against the duct or opening it joins, and the seam / connector allowances.".into(),
    );
    Ok(res)
}

/// Round (fit_params.dia, end B) to four-centre ellipse (width x depth, end A).
pub fn build_elliptical_reducer(item: &Item, std: &Standards) -> Res<PatternResult> {
    let res = elliptical_core(item, std)?;
    if !clean(&res) {
        return Err(too_short("Elliptical reducer", item, elliptical_core, std));
    }
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the split cone with holes
// ---------------------------------------------------------------------------------

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let l2 = vx * vx + vy * vy;
    if l2 <= 0.0 {
        return py_hypot(p.0 - a.0, p.1 - a.1);
    }
    let t = ((p.0 - a.0) * vx + (p.1 - a.1) * vy) / l2;
    let t = 0f64.max(1f64.min(t));
    py_hypot(p.0 - (a.0 + t * vx), p.1 - (a.1 + t * vy))
}

fn inside(p: P2, pts: &[P2]) -> bool {
    let (x, y) = p;
    let mut c = false;
    let n = pts.len();
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (pts[i], pts[(i + 1) % n]);
        if (y0 > y) != (y1 > y) && x < x0 + (y - y0) * (x1 - x0) / (y1 - y0) {
            c = !c;
        }
    }
    c
}

/// The rigid motion (rotation, then shift) that took `before` to `after` (same
/// vertices, same order), and its worst miss.
fn rigid(before: &[P2], after: &[P2]) -> (impl Fn(P2) -> P2 + use<>, f64) {
    let d0 = |i: usize| py_hypot(before[i].0 - before[0].0, before[i].1 - before[0].1);
    let mut i1 = 0;
    for i in 1..before.len() {
        if d0(i) > d0(i1) {
            i1 = i;
        }
    }
    let ang = (after[i1].1 - after[0].1).atan2(after[i1].0 - after[0].0) - (before[i1].1 - before[0].1).atan2(before[i1].0 - before[0].0);
    let (c, s) = (ang.cos(), ang.sin());
    let tx = after[0].0 - (before[0].0 * c - before[0].1 * s);
    let ty = after[0].1 - (before[0].0 * s + before[0].1 * c);
    let f = move |p: P2| (p.0 * c - p.1 * s + tx, p.0 * s + p.1 * c + ty);
    let mut err: f64 = f64::NEG_INFINITY;
    for (b, a) in before.iter().zip(after) {
        let q = f(*b);
        let e = py_hypot(q.0 - a.0, q.1 - a.1);
        if e > err {
            err = e;
        }
    }
    (f, err)
}

/// Hole centres along p0 -> p1, centred in the span left after `margin` at each end,
/// `pitch` apart, moved sideways by `shift`.
fn hole_row(p0: P2, p1: P2, shift: P2, margin: f64, pitch: f64, label: &str, max_holes: i64) -> Res<Vec<P2>> {
    let ln = py_hypot(p1.0 - p0.0, p1.1 - p0.1);
    let room = ln - 2.0 * margin;
    if room < 0.0 {
        return Err(format!(
            "hole_margin {} leaves no room on the {label} ({} long) - use a smaller hole_margin or a longer cone",
            shop_inches(margin),
            shop_inches(ln)
        ));
    }
    let n = (room / pitch + 1e-9).floor() as i64 + 1;
    if n > max_holes {
        return Err(format!("pitch {} puts {n} holes in the {label} (the most is {max_holes}) - use a coarser pitch", shop_inches(pitch)));
    }
    let span = (n - 1) as f64 * pitch;
    let t0 = (ln - span) / 2.0;
    let (ux, uy) = ((p1.0 - p0.0) / ln, (p1.1 - p0.1) / ln);
    Ok((0..n).map(|k| (p0.0 + ux * (t0 + k as f64 * pitch) + shift.0, p0.1 + uy * (t0 + k as f64 * pitch) + shift.1)).collect())
}

fn hole_path(c: P2, r: f64) -> Path {
    Path::new(vec![Arc::new(Pt::new(c.0, c.1), r, 0.0, 360.0).into()], true)
}

fn starts(path: &Path) -> Vec<P2> {
    path.entities
        .iter()
        .map(|e| match e {
            Entity::Line(l) => (l.a.x, l.a.y),
            Entity::Arc(a) => {
                let p = a.start();
                (p.x, p.y)
            }
        })
        .collect()
}

fn split_cone_core(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let fp = fit(item);
    let mut d1 = num_f(fp.get("dia"), "dia", None, gt(0.0), "fit_params.dia is the large end")?;
    let mut d2 = num_f(fp.get("dia2"), "dia2", None, gt(0.0), "fit_params.dia2 is the small end")?;
    if d2 > d1 {
        std::mem::swap(&mut d1, &mut d2);
    }
    if (d1 - d2).abs() < 1e-9 {
        return Err(format!("dia {} and dia2 {} are equal - that is a straight, not a reducer", shop_inches(d1), shop_inches(d2)));
    }
    let l = num_f(item.get("length"), "length", None, gt(0.0), "")?;
    let pitch = num_f(fp.get("pitch"), "pitch", None, gt(0.0), "fit_params.pitch is the centre-to-centre distance of the holes")?;
    let hole = num_f(fp.get("hole_dia"), "hole_dia", None, gt(0.0), "fit_params.hole_dia is the diameter of each hole")?;
    let edge = cf_num(&c, "hole_edge");
    let margin = num_f(fp.get("hole_margin"), "hole_margin", Some(cf_num(&c, "hole_margin")), ge(0.0), "")?;
    if pitch - hole < edge - 1e-9 {
        return Err(format!(
            "pitch {} leaves only {} between {} holes (the least is {}) - use a pitch of at least {} or smaller holes",
            shop_inches(pitch),
            shop_inches((pitch - hole).max(0.0)),
            shop_inches(hole),
            shop_inches(edge),
            shop_inches(hole + edge)
        ));
    }
    let mut row_on = word(fp.get("row_on"), "centre");
    if row_on == "center" {
        row_on = "centre".into();
    }
    if row_on != "centre" && row_on != "seam" {
        return Err(format!(
            "row_on {}: say centre (down the middle element of each half) or seam (in the seam flap)",
            py_repr(&Value::String(row_on))
        ));
    }
    let offset = fp.get("offset");
    let ecc = !missing(offset);
    let e = if ecc { num_f(offset, "offset", Some(0.0), Lim::default(), "")? } else { 0.0 };
    let sp = if ecc { 0.0 } else { three_quarter() };
    let a_sec = Section::round(d1, sp, std)?;
    let b_sec = Section::round(d2, sp, std)?;
    let seam_key = match item.get("seam") {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
        _ => "grooved".to_string(),
    };
    let seam = std.seam(&seam_key)?;
    let (sa, sb) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let end = |k: &str| -> Res<(String, f64, f64)> {
        let key = match item.get(k) {
            Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
            _ => "raw".to_string(),
        };
        let en = std.end(&key)?;
        let splay = match en.get("notch_splay_deg") {
            Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
            _ => 0.0,
        };
        Ok((key, num(en, "allow", 0.0), splay))
    };
    let (eak, aa, spa) = end("end_a")?;
    let (ebk, ab, spb) = end("end_b")?;
    let halves = develop_transition(&a_sec, &b_sec, l, e, 0.0, 0.002, true)?;
    if row_on == "seam" && sa <= 0.0 && sb <= 0.0 {
        return Err(format!(
            "seam {} has no flap to put holes in - pick a lapped seam (lap weld, Pittsburgh) or use row_on centre",
            py_repr(&Value::String(seam_key.clone()))
        ));
    }
    let max_holes = c.get("max_holes").and_then(py_float).unwrap_or(400.0) as i64;
    let edges = StripEdges { allow_a: aa, allow_b: ab, seam_lo: sa, seam_hi: sb, splay_a: spa, splay_b: spb };
    let mut res = PatternResult::new("split_cone_holes");
    let mut counts = Vec::new();
    for (i, h) in halves.iter().enumerate() {
        let tag = format!("HALF {}", i + 1);
        let mut meta = serde_json::Map::new();
        meta.insert("piece".into(), tag.clone().into());
        meta.insert("length".into(), crate::job::num_value(l));
        meta.insert("end_a".into(), eak.clone().into());
        meta.insert("end_b".into(), ebk.clone().into());
        meta.insert("girth_class".into(), "BODY".into());
        meta.insert("girth_even".into(), false.into());
        meta.insert("girth_piece".into(), (i + 1).into());
        meta.insert("girth_pieces".into(), 2.into());
        meta.insert("seam_allow_a".into(), crate::job::num_value(sa));
        meta.insert("seam_allow_b".into(), crate::job::num_value(sb));
        let raw = blank_from(h, &edges, &tag, &meta)?;
        let before = starts(&raw.outline);
        let (fa, fb) = (&h.fine_fa, &h.fine_fb);
        // the middle element: half way round the end-A edge
        let mut cum = vec![0.0];
        for k in 1..fa.len() {
            let last = cum[cum.len() - 1];
            cum.push(last + py_hypot(fa[k].0 - fa[k - 1].0, fa[k].1 - fa[k - 1].1));
        }
        let total = cum[cum.len() - 1];
        let mut mid = 0;
        for k in 1..fa.len() {
            if (cum[k] - total / 2.0).abs() < (cum[mid] - total / 2.0).abs() {
                mid = k;
            }
        }
        let mut centres: Vec<P2> = Vec::new();
        if row_on == "centre" {
            centres.extend(hole_row(fa[mid], fb[mid], (0.0, 0.0), margin, pitch, &format!("middle element of {tag}"), max_holes)?);
        } else {
            let inner = ((fa[mid].0 + fb[mid].0) / 2.0, (fa[mid].1 + fb[mid].1) / 2.0);
            let usable: Vec<(usize, f64)> = [(0, sa), (fa.len() - 1, sb)].into_iter().filter(|&(_, flap)| flap >= hole + 2.0 * edge - 1e-9).collect();
            if usable.is_empty() {
                let best = sa.max(sb);
                return Err(format!(
                    "hole_dia {} does not fit the seam flap ({seam_key}: {} and {}) - the widest flap takes holes up to {}; use smaller holes, a wider lapped seam (lap weld, Pittsburgh pocket side), or row_on centre",
                    shop_inches(hole),
                    shop_inches(sa),
                    shop_inches(sb),
                    shop_inches((best - 2.0 * edge).max(0.0))
                ));
            }
            for (k, flap) in usable {
                let (p0, p1) = (fa[k], fb[k]);
                let ln = py_hypot(p1.0 - p0.0, p1.1 - p0.1);
                let (mut nx, mut ny) = (-(p1.1 - p0.1) / ln, (p1.0 - p0.0) / ln);
                // away from the half's body
                if (inner.0 - p0.0) * nx + (inner.1 - p0.1) * ny > 0.0 {
                    (nx, ny) = (-nx, -ny);
                }
                centres.extend(hole_row(p0, p1, (nx * flap / 2.0, ny * flap / 2.0), margin, pitch, &format!("seam edge of {tag}"), max_holes)?);
            }
        }
        // the strip is laid in its narrowest orientation: carry the holes
        let mut oriented = orient_narrow(raw);
        let after = starts(&oriented.outline);
        let (mv, err) = rigid(&before, &after);
        if err > 1e-6 {
            return Err(format!("{tag}: the strip could not be laid flat with its holes (rigid-motion miss {}\")", super::loft::py_e(err, 2)));
        }
        let poly = after;
        let r = hole / 2.0;
        let mut holes = Vec::new();
        for cc in centres {
            let q = mv(cc);
            let mut dmin = f64::INFINITY;
            for k in 0..poly.len() {
                let dd = seg_dist(q, poly[k], poly[(k + 1) % poly.len()]);
                if dd < dmin {
                    dmin = dd;
                }
            }
            if !inside(q, &poly) || dmin < r + edge - 1e-9 {
                return Err(format!(
                    "{tag}: a {} hole at pitch {} comes within {} of a cut edge (the least is {}) - use smaller holes, a larger hole_margin, or row_on {}",
                    shop_inches(hole),
                    shop_inches(pitch),
                    shop_inches((dmin - r).max(0.0)),
                    shop_inches(edge),
                    if row_on == "seam" { "centre" } else { "seam with a wider seam" }
                ));
            }
            holes.push(hole_path(q, r));
        }
        counts.push(holes.len());
        oriented.set_f64("hole_dia", hole);
        oriented.set_f64("hole_pitch", pitch);
        oriented.set("hole_count", holes.len());
        oriented.set("row_on", row_on.clone());
        oriented.holes = holes;
        res.blanks.push(oriented);
    }
    let purpose = if row_on == "centre" {
        "down the middle element of each half (a perforated cone / diffuser reading)"
    } else {
        "in the seam flaps (a clamshell reducer screwed or riveted round an existing duct)"
    };
    let off = if ecc { format!(", small end offset {}\"", fmt_g(e)) } else { String::new() };
    res.notes.push(format!(
        "Split cone {}\" to {}\", {}\" long{off}: two halves, seam {} ({}/{}), ends {eak} / {ebk}.",
        fmt_g(d1),
        fmt_g(d2),
        fmt_g(l),
        text(seam, "label", &seam_key),
        fmt_g(sa),
        fmt_g(sb)
    ));
    res.notes.push(format!(
        "Holes: {}\" dia at {}\" pitch, {} + {} cut {purpose}; {}\" least web to any edge.",
        fmt_g(hole),
        fmt_g(pitch),
        counts[0],
        counts[1],
        fmt_g(edge)
    ));
    res.warnings.push(
        "FIRST ARTICLE: no reference cut part exists for a split cone with holes - the cone is the exact ruled development; what the hole row is FOR (a clamshell closed round an existing duct, or a perforated diffuser cone) is not known from the shop's own parts, so the row position (row_on) is a reading to confirm.".into(),
    );
    res.kind = "Split cone with holes".into();
    Ok(res)
}

/// A cone reducer split in two halves with a row of holes.
pub fn build_split_cone_holes(item: &Item, std: &Standards) -> Res<PatternResult> {
    let res = split_cone_core(item, std)?;
    if !clean(&res) {
        return Err(too_short("Split cone", item, split_cone_core, std));
    }
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the oval damper
// ---------------------------------------------------------------------------------

struct SleeveInfo {
    girth: f64,
    seam_label: String,
}

/// The sleeve strip with the two shaft holes cut through it.
fn oval_sleeve(w: f64, d: f64, l: f64, std: &Standards, item: &Item, c: &Obj, shaft_dia: f64, axis: &str) -> Res<(Blank, SleeveInfo)> {
    let wide = w > d;
    let sp = if wide { three_quarter() } else { half_turn() };
    let frac = if axis == "major" { 0.5 } else { cf_num(c, "shaft_seam_frac") };
    let s = Section::flat_oval_frac(w, d, Some(sp), frac, std)?;
    let sk = match item.get("seam") {
        Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
        _ => OVAL_SEAM_DEFAULT.to_string(),
    };
    let seam = std.seam(&sk)?;
    let (sa, sb) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let end = |k: &str| -> Res<(&Obj, f64)> {
        let key = match item.get(k) {
            Some(v) if truthy(Some(v)) => crate::pipeline::py_str(v),
            _ => "raw".to_string(),
        };
        let en = std.end(&key)?;
        Ok((en, num(en, "allow", 0.0)))
    };
    let (ea, aa) = end("end_a")?;
    let (eb, ab) = end("end_b")?;
    let p = s.perimeter;
    let tans = tangent_s(&s);
    let nick = match std.block("cam").get("witness_nick_depth") {
        Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(0.0),
        _ => 0.0,
    };
    let nick_a = truthy(ea.get("nick")) && aa <= 0.0 && nick > 0.0;
    let nick_b = truthy(eb.get("nick")) && ab <= 0.0 && nick > 0.0;
    let bottom = if nick_a { nicked_edge(0.0, p, -aa, &tans, nick, 1.0) } else { vec![(0.0, -aa), (p, -aa)] };
    let top = if nick_b { nicked_edge(p, 0.0, l + ab, &tans, nick, -1.0) } else { vec![(p, l + ab), (0.0, l + ab)] };
    let mut pts: Vec<P2> = Vec::new();
    if sa > 0.0 {
        pts.push((-sa, -aa));
    }
    pts.extend(bottom);
    if sb > 0.0 {
        pts.extend([(p + sb, -aa), (p + sb, l + ab)]);
    }
    pts.extend(top);
    if sa > 0.0 {
        pts.push((-sa, l + ab));
    }
    // the shaft holes: at the middles of the flats (shaft on the minor axis) or of the
    // round ends (shaft on the major axis)
    let (wh, dh) = (w / 2.0, d / 2.0);
    let ends = if (axis == "minor") == wide { [(0.0, dh), (0.0, -dh)] } else { [(wh, 0.0), (-wh, 0.0)] };
    let edge = cf_num(c, "hole_edge");
    let r = shaft_dia / 2.0;
    let mut holes = Vec::new();
    let mut xs = Vec::new();
    for (u, v) in ends {
        let x = s.s_of_point(u, v, 1e-7)?;
        xs.push(x);
        if x - r < edge - 1e-9 || (p - x) - r < edge - 1e-9 {
            return Err(format!(
                "shaft_dia {}: the shaft hole sits {} from the sleeve seam (it needs {}) - the flat is too short to keep the seam clear of a minor-axis hole; use a smaller shaft, shaft_axis major, or a larger oval",
                shop_inches(shaft_dia),
                shop_inches(x.min(p - x)),
                shop_inches(r + edge)
            ));
        }
        if l / 2.0 - r < edge - 1e-9 {
            return Err(format!(
                "length {} is too short for a {} shaft hole at its middle (needs {}) - make the sleeve longer or the shaft smaller",
                shop_inches(l),
                shop_inches(shaft_dia),
                shop_inches(2.0 * (r + edge))
            ));
        }
        holes.push(hole_path((x, l / 2.0), r));
    }
    let mut blank = Blank::new("SLEEVE", closed_path(&pts)?);
    blank.holes = holes;
    blank.set("piece", "SLEEVE");
    blank.set_f64("girth", p);
    blank.set_f64("length", l);
    blank.set("shaft_axis", axis);
    blank.set_f64("shaft_dia", shaft_dia);
    blank.set_f64("major", w.max(d));
    blank.set_f64("minor", w.min(d));
    blank.set_f64("flat_span", (w - d).abs());
    blank.set("girth_class", "BODY");
    blank.set("girth_even", true);
    blank.set("girth_axis", "x");
    blank.set_f64("seam_allow_a", sa);
    blank.set_f64("seam_allow_b", sb);
    blank.set("shaft_x", xs.iter().map(|&x| crate::job::num_value(x)).collect::<Vec<_>>());
    blank.set_f64("shaft_y", l / 2.0);
    Ok((blank, SleeveInfo { girth: p, seam_label: text(seam, "label", &sk).to_string() }))
}

/// The flat-oval sleeve with its shaft holes and the flat blade.
pub fn build_oval_damper(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let fp = fit(item);
    let w = num_f(item.get("width"), "width", None, gt(0.0), "")?;
    let d = num_f(item.get("depth"), "depth", None, gt(0.0), "")?;
    if (w - d).abs() < 1e-9 {
        return Err(format!("width {} and depth {} are equal - that is a round: use the round damper", shop_inches(w), shop_inches(d)));
    }
    let l = num_f(item.get("length"), "length", None, gt(0.0), "length is the sleeve; the blade is cut to the oval")?;
    let axis = word(fp.get("shaft_axis"), "minor");
    if axis != "minor" && axis != "major" {
        return Err(format!(
            "shaft_axis {}: say minor (the shaft across the short dimension) or major",
            py_repr(&Value::String(axis))
        ));
    }
    let shaft = num_f(fp.get("shaft_dia"), "shaft_dia", Some(cf_num(&c, "shaft_hole_dia")), gt(0.0), "")?;
    let cl = blade_clearance(std);
    let (bw, bd) = (w - cl, d - cl);
    if bw.min(bd) <= 0.0 || (bw - bd).abs() < 1e-9 {
        return Err(format!(
            "the blade (oval less the {} blade clearance) would be {} x {} - make the oval bigger than the clearance",
            shop_inches(cl),
            shop_inches(bw),
            shop_inches(bd)
        ));
    }
    let (sleeve, info) = oval_sleeve(w, d, l, std, item, &c, shaft, &axis)?;
    let mut blade = Blank::new("BLADE", oval_plate_path(bw, bd, 0.0));
    blade.set("piece", "BLADE");
    blade.set_f64("major", bw.max(bd));
    blade.set_f64("minor", bw.min(bd));
    blade.set_f64("blade_clearance", cl);
    blade.set("shape", "oval plate");
    let swing = if axis == "minor" { bw.max(bd) } else { bw.min(bd) };
    let mut res = PatternResult::new("oval_damper");
    res.notes.push(if axis == "minor" {
        format!(
            "Oval damper {}x{}: sleeve {}\" long (girth {:.4}\", seam {} a quarter of the way along a flat so the shaft holes clear it)",
            fmt_g(w),
            fmt_g(d),
            fmt_g(l),
            info.girth,
            info.seam_label
        )
    } else {
        format!("Oval damper {}x{}: sleeve {}\" long (girth {:.4}\", seam {} mid-flat)", fmt_g(w), fmt_g(d), fmt_g(l), info.girth, info.seam_label)
    });
    res.notes.push(format!(
        "Blade {}\" x {}\" oval plate (the oval less the {}\" blade clearance); shaft {}\" holes on the {axis} axis at the middle of the sleeve ({}\" from each end).",
        fmt_g(bw),
        fmt_g(bd),
        fmt_g(cl),
        fmt_g(shaft),
        fmt_g(l / 2.0)
    ));
    res.warnings.push(
        "FIRST ARTICLE / SCOPE: oval_damper cuts the sleeve with its shaft holes and the flat blade. No quadrant / operator hardware and no blade-to-shaft fastening are cut (none observed on any measured round damper blade); the shaft hole size and the minor-axis reading are placeholders to confirm on the first article.".into(),
    );
    if l < swing {
        res.warnings.push(format!(
            "VERIFY: the sleeve is {} long and the blade swings {} across the shaft - the open blade will stand out of the sleeve",
            shop_inches(l),
            shop_inches(swing)
        ));
    }
    if matches!(std.block("damper").get("blade_clearance"), None | Some(Value::Null)) {
        res.warnings.push("unverified: damper.blade_clearance is not a standards key in this file - round_damper's measured 0.125\" is in use".into());
    }
    res.blanks = vec![sleeve, blade];
    res.kind = "Oval damper".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

/// How far the oval damper's blade is drawn open in its mesh (display only).
fn mesh_blade_open() -> f64 {
    30f64.to_radians()
}

fn dims(item: &Item, key: &str, default: f64) -> f64 {
    match item.get(key).and_then(py_float) {
        Some(v) if v > 0.0 => v,
        _ => default,
    }
}

/// Python's `float(v or 0.0)`.
fn float_or0(v: Option<&Value>) -> Res<f64> {
    match v {
        None | Some(Value::Null) => Ok(0.0),
        Some(x) if !truthy(Some(x)) => Ok(0.0),
        Some(x) => py_float(x).ok_or_else(|| format!("ValueError: could not convert string to float: {}", py_repr(x))),
    }
}

fn mesh_elliptical_reducer(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    let fp = fit(item);
    let w = dims(item, "width", 24.0);
    let mut d = dims(item, "depth", 12.0);
    if (w - d).abs() < 1e-9 {
        d = w / 2.0;
    }
    let dia = num_f(fp.get("dia"), "dia", Some(14.0), gt(0.0), "")?;
    let l = dims(item, "length", 12.0);
    let ox = float_or0(item.get("offset_x"))?;
    let oy = float_or0(item.get("offset_y"))?;
    let a = ellipse_section(w, d, None, std)?;
    let b = Section::round(dia, a.seam_psi(), std)?;
    let (rul, _) = crate::patterns::ruled::rulings_step(&a, &b, l, ox, oy, 0.002, &[], 6.0)?;
    let mut bld = crate::mesh3d::B::default();
    for i in 0..rul.len() - 1 {
        let ((a0, b0), (a1, b1)) = (rul[i], rul[i + 1]);
        bld.add_quad(a0, a1, b1, b0, "BODY");
    }
    let f = crate::mesh3d::f;
    Ok(bld.mesh("elliptical_reducer", crate::mesh3d::KIND_TRUE, vec![("length", f(l)), ("offset_x", f(ox)), ("offset_y", f(oy))]))
}

fn mesh_split_cone_holes(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    let fp = fit(item);
    let d1 = num_f(fp.get("dia"), "dia", Some(14.0), gt(0.0), "")?;
    let d2 = num_f(fp.get("dia2"), "dia2", Some(10.0), gt(0.0), "")?;
    let (d1, mut d2) = (d1.max(d2), d1.min(d2));
    if (d1 - d2).abs() < 1e-9 {
        d2 = d1 / 2.0;
    }
    let l = dims(item, "length", 12.0);
    let ecc = !missing(fp.get("offset"));
    let e = if ecc {
        let v = &fp["offset"];
        py_float(v).ok_or_else(|| format!("ValueError: could not convert string to float: {}", py_repr(v)))?
    } else {
        0.0
    };
    let sp = if ecc { 0.0 } else { three_quarter() };
    let a = Section::round(d1, sp, std)?;
    let b = Section::round(d2, sp, std)?;
    let (rul, psis) = crate::patterns::ruled::rulings_step(&a, &b, l, e, 0.0, 0.002, &[sp + half_turn()], 6.0)?;
    let mut bld = crate::mesh3d::B::default();
    for i in 0..rul.len() - 1 {
        let ((a0, b0), (a1, b1)) = (rul[i], rul[i + 1]);
        let half = if (psis[i] + psis[i + 1]) / 2.0 < sp + half_turn() { "HALF 1" } else { "HALF 2" };
        bld.add_quad(a0, a1, b1, b0, half);
    }
    let f = crate::mesh3d::f;
    Ok(bld.mesh("split_cone_holes", crate::mesh3d::KIND_TRUE, vec![("length", f(l)), ("offset_x", f(e))]))
}

fn mesh_oval_damper(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    use crate::mesh3d::{ring_quads, section_ring};
    let c = cf(std);
    let fp = fit(item);
    let w = dims(item, "width", 24.0);
    let mut d = dims(item, "depth", 12.0);
    if (w - d).abs() < 1e-9 {
        d = w / 2.0;
    }
    let l = dims(item, "length", 12.0);
    let axis = word(fp.get("shaft_axis"), "minor").to_lowercase();
    let cl = blade_clearance(std);
    let wide = w > d;
    // the shaft runs along v for a wide oval's minor axis (u for a tall one)
    let along_v = (axis == "minor") == wide;
    let s = Section::flat_oval(w, d, None, std)?;
    let mut bld = crate::mesh3d::B::default();
    ring_quads(&mut bld, &section_ring(&s, 0.0, 48, 0.0, 0.0), &section_ring(&s, l, 48, 0.0, 0.0), "SLEEVE");
    let sb = Section::flat_oval((w - cl).max(0.1), (d - cl).max(0.05), None, std)?;
    let ring = section_ring(&sb, 0.0, 48, 0.0, 0.0);
    let (ca, sa) = (mesh_blade_open().cos(), mesh_blade_open().sin());
    let turn = |p: (f64, f64, f64)| if along_v { (p.0 * ca, p.1, l / 2.0 + p.0 * sa) } else { (p.0, p.1 * ca, l / 2.0 + p.1 * sa) };
    let cen = turn((0.0, 0.0, 0.0));
    for i in 0..ring.len() - 1 {
        let (a, b) = (turn(ring[i]), turn(ring[i + 1]));
        bld.add_tri(cen, b, a, "BLADE");
        bld.add_tri(cen, a, b, "BLADE");
    }
    let sh = match fp.get("shaft_dia").filter(|v| truthy(Some(v))) {
        Some(v) => py_float(v).ok_or_else(|| format!("ValueError: could not convert string to float: {}", py_repr(v)))?,
        None => cf_num(&c, "shaft_hole_dia"),
    };
    let half = (if along_v { d } else { w }) / 2.0 + 1.0;
    let n = 8;
    let r = sh / 2.0;
    let rod = |t: f64, s_: f64| if along_v { (r * t.cos(), s_, l / 2.0 + r * t.sin()) } else { (s_, r * t.cos(), l / 2.0 + r * t.sin()) };
    for i in 0..n {
        let (t0, t1) = (2.0 * half_turn() * i as f64 / n as f64, 2.0 * half_turn() * (i + 1) as f64 / n as f64);
        bld.add_quad(rod(t0, -half), rod(t1, -half), rod(t1, half), rod(t0, half), "SHAFT (not cut)");
    }
    Ok(bld.mesh("oval_damper", crate::mesh3d::KIND_TRUE, vec![("length", crate::mesh3d::f(l)), ("shaft_axis", json!(axis))]))
}

/// A round special's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    Some(match typ {
        "elliptical_reducer" => mesh_elliptical_reducer(item, std),
        "split_cone_holes" => mesh_split_cone_holes(item, std),
        "oval_damper" => mesh_oval_damper(item, std),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_centre_oval_of_4_by_2_has_the_book_radii() {
        let fc = four_centre(4.0, 2.0).unwrap();
        assert!((fc.r_end - (5.0 - 5f64.sqrt()) / 2.0).abs() < 1e-12);
        assert!((fc.r_side - (5.0 + 5f64.sqrt())).abs() < 1e-12);
        assert!(fc.closure < 1e-12);
    }
}
