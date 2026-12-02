//! Branches cut into a CONE and branches that are CONES.
//!
//! * `reducer_tap`: a round reducer - concentric, or eccentric (the small end shifted
//!   `ecc` toward the flat side) - carrying 1 to 4 branches cut into the cone itself:
//!   round taps (a cylinder, or a frustum when the tap reduces), a tap that turns once at
//!   a mitre, or the boot shoe.
//! * `conical_tee`: a round main with a CONICAL (bellmouth) branch: a frustum whose big
//!   end sits on the main and whose small end is the collar; one branch (tee), two
//!   opposite (cross), or the saddle alone with its mounting plate.
//!
//! The reducer is a `loft::Cone` (an oblique cone when eccentric, laid flat by
//! triangulation - its quads are planar, so the development is exact); a branch's rulings
//! run from a ring on the reference plane through the branch axis to its open end and
//! are cut where they leave the cone - the exact line-against-cone crossing, a quadratic
//! in the ruling parameter. The hole is that ring of saddle points walked into the
//! developed cone (`Strip::map`); the branch blank is the development of the cut
//! rulings plus the attach flange swedged out onto the cone.
//!
//! The branch frame: the branch axis meets the cone's axis line at `station` (from end
//! A); `around` is its azimuth about the flow direction, 0 on the flat side of an
//! eccentric reducer; `angle` is between the branch axis and the cone axis (90 = square);
//! `offset` shifts the branch axis sideways off the cone axis.
//!
//! New numbers live in `gap2.cone_branches.*` (`ck`); every result warns FIRST ARTICLE.

use super::breeches::{blank_from_strip, cw_path, develop_safe, num, truthy};
use super::loft::{Cone, Frame, Strip, add, degrees, dist, dot, mul, nondevelopable_note, py_mod, radians, section_params, sub, unit};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Path, Pt, py_hypot};
use crate::job::{Item, fmt_g};
use crate::nest::py_round;
use crate::patterns::face_split::py_repr;
use crate::patterns::round_branch::{RbStd, branch_seam_psi, rb_std};
use crate::patterns::ruled::{P3, closed_path, simplify};
use crate::patterns::sections::{P2, Section};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards};
use serde_json::{Map, Value};
use std::f64::consts::PI;

type Res<T> = Result<T, String>;
const FULL_TURN: f64 = 2.0 * PI;

/// The family's numbers (`gap2.cone_branches.*`).
#[derive(Clone, Copy, Debug)]
pub struct Ck {
    pub end_clear: f64,
    pub hole_gap: f64,
    pub seam_clear: f64,
    pub branch_clear: f64,
    pub min_straight: f64,
    pub miter_min: f64,
    pub min_angle: f64,
    pub max_branches: f64,
    pub max_branch_half_angle: f64,
    pub plate_margin: f64,
    pub warn_taper_div: f64,
    pub warn_taper_conv: f64,
    pub warn_taper_ecc: f64,
    pub ring_turn_deg: f64,
    pub dev_tol: f64,
}

pub fn ck(std: &Standards) -> Ck {
    let blk = std.block("gap2").get("cone_branches").and_then(Value::as_object);
    let n = |k: &str, d: f64| blk.and_then(|b| b.get(k)).filter(|v| v.is_number()).and_then(Value::as_f64).unwrap_or(d);
    Ck {
        end_clear: n("end_clear", 0.5),
        hole_gap: n("hole_gap", 0.5),
        seam_clear: n("seam_clear", 0.5),
        branch_clear: n("branch_clear", 0.25),
        min_straight: n("min_straight", 0.5),
        miter_min: n("miter_min", 0.5),
        min_angle: n("min_angle", 20.0),
        max_branches: n("max_branches", 4.0),
        max_branch_half_angle: n("max_branch_half_angle", 45.0),
        plate_margin: n("plate_margin", 1.5),
        warn_taper_div: n("warn_taper_div", 45.0),
        warn_taper_conv: n("warn_taper_conv", 60.0),
        warn_taper_ecc: n("warn_taper_ecc", 30.0),
        ring_turn_deg: n("ring_turn_deg", 1.0),
        dev_tol: n("dev_tol", 0.002),
    }
}

fn inch(v: f64) -> String {
    shop_inches(v)
}

fn flag(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "y" | "on"),
        _ => truthy(v),
    }
}

fn wrap_pi(a: f64) -> f64 {
    let a = py_mod(a + PI, FULL_TURN) - PI;
    if a <= -PI + 1e-15 { PI } else { a }
}

fn hole_from(pts: &[P2], tol: f64) -> Res<Path> {
    let mut ring = pts.to_vec();
    ring.push(pts[0]);
    let keep = simplify(&ring, tol / 2.0, &[ring.len() / 2]);
    let mut q: Vec<P2> = keep.iter().map(|i| ring[*i]).collect();
    q.pop();
    if q.len() < 3 {
        q = pts.to_vec();
    }
    let path = closed_path(&q)?;
    if path.signed_area() < 0.0 {
        q.reverse();
        return closed_path(&q);
    }
    Ok(path)
}

fn circle(cx: f64, cy: f64, r: f64) -> Path {
    Path::new(vec![Arc::new(Pt::new(cx, cy), r, 0.0, 360.0).into()], true)
}

// ---------------------------------------------------------------------------------
// the cone, and its crossing with a straight line (exact)
// ---------------------------------------------------------------------------------

fn make_cone(r0: f64, r1: f64, l: f64, ecc: f64, seam: f64, turn: f64) -> Res<Cone> {
    Cone::new(r0, r1, l, Frame::new((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?, (ecc, 0.0), seam, turn)
}

/// The line p + tau d against the cone's surface: the quadratic a tau^2 + b tau + c and
/// the radius r(tau) = r0 + r1 tau.
fn quad(cone: &Cone, p: P3, d: P3) -> (f64, f64, f64, f64, f64) {
    let l = cone.l;
    let (ku, kv) = (cone.ex / l, cone.ey / l);
    let s = (cone.r1 - cone.r0) / l;
    let (u0, v0, w0) = p;
    let (u1, v1, w1) = d;
    let (x0, x1) = (u0 - ku * w0, u1 - ku * w1);
    let (y0, y1) = (v0 - kv * w0, v1 - kv * w1);
    let (r0, r1) = (cone.r0 + s * w0, s * w1);
    let a = x1 * x1 + y1 * y1 - r1 * r1;
    let b = 2.0 * (x0 * x1 + y0 * y1 - r0 * r1);
    let c = x0 * x0 + y0 * y0 - r0 * r0;
    (a, b, c, r0, r1)
}

fn roots(a: f64, b: f64, c: f64) -> Vec<f64> {
    let scale = a.abs() + b.abs() + c.abs();
    if scale == 0.0 {
        return vec![];
    }
    if a.abs() <= 1e-13 * scale {
        return if b.abs() <= 1e-13 * scale { vec![] } else { vec![-c / b] };
    }
    let mut disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        if disc > -1e-12 * scale * scale {
            disc = 0.0;
        } else {
            return vec![];
        }
    }
    let sq = disc.sqrt();
    vec![(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)]
}

/// tau where the line LEAVES the cone (inside -> outside); `None` when it misses.
fn exit_tau(cone: &Cone, p: P3, d: P3) -> Option<f64> {
    let (a, b, c, r0, r1) = quad(cone, p, d);
    let mut best: Option<f64> = None;
    for t in roots(a, b, c) {
        if r0 + r1 * t <= 1e-9 || 2.0 * a * t + b <= 0.0 {
            continue;
        }
        if best.is_none_or(|bb| t > bb) {
            best = Some(t);
        }
    }
    best
}

/// tau >= 0 where the line first ENTERS the cone from outside.
fn entry_tau(cone: &Cone, p: P3, d: P3) -> Option<f64> {
    let (a, b, c, r0, r1) = quad(cone, p, d);
    let mut best: Option<f64> = None;
    for t in roots(a, b, c) {
        if t < -1e-12 || r0 + r1 * t <= 1e-9 || 2.0 * a * t + b >= 0.0 {
            continue;
        }
        if best.is_none_or(|bb| t < bb) {
            best = Some(t);
        }
    }
    best
}

/// True element lengths every `step_deg` from azimuth 0 (the flat side) round the cone.
fn elements_every(cone: &Cone, step_deg: f64) -> Vec<f64> {
    let n = (360.0 / step_deg).round_ties_even() as usize;
    (0..=n / 2)
        .map(|k| {
            let th = radians(step_deg * k as f64);
            dist(cone.point(th - cone.seam, 0.0), cone.point(th - cone.seam, 1.0))
        })
        .collect()
}

// ---------------------------------------------------------------------------------
// the parsed spec
// ---------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Tap {
    n: usize,
    shape: String,
    dia: f64,
    dia_end: Option<f64>,
    angle: f64,
    station: Option<f64>,
    around: f64,
    offset: f64,
    length: f64,
    turn: f64,
    turn_to: String,
    length2: f64,
    seam: String,
}

fn word_of(raw: &Obj, k: &str, d: &str) -> String {
    let w = if truthy(raw.get(k)) { py_str(&raw[k]) } else { d.to_string() };
    w.trim().to_lowercase()
}

fn nz(v: Option<f64>) -> f64 {
    v.unwrap_or(0.0)
}

fn tap_from(raw: &Obj, k: usize, what: &str, g: &Ck) -> Res<Tap> {
    let shape = word_of(raw, "shape", "round");
    if shape != "round" && shape != "shoe" {
        return Err(format!("{what}: shape {} - use round or shoe", py_repr(&Value::String(shape))));
    }
    let dia = num(raw.get("dia"), &format!("{what} dia (the branch diameter)"), None)?;
    let dia = match dia {
        Some(d) if d > 0.0 => d,
        _ => return Err(format!("{what}: the branch diameter is needed - type dia in inches, above 0")),
    };
    let dia2 = nz(num(raw.get("dia2"), &format!("{what} dia2 (the reduced end)"), Some(0.0))?);
    if dia2 < 0.0 {
        return Err(format!("{what}: dia2 {} is below 0 - type the reduced end in inches, or 0 for a straight branch", fmt_g(dia2)));
    }
    if dia2 != 0.0 && dia2 >= dia - 1e-9 {
        return Err(format!(
            "{what}: dia2 {} must be smaller than the branch {} (a reducing branch tapers toward its open end) - make it smaller, or leave dia2 at 0 for a straight branch",
            inch(dia2),
            inch(dia)
        ));
    }
    let angle = nz(num(raw.get("angle"), &format!("{what} angle"), Some(90.0))?);
    let lo = g.min_angle;
    if !(lo - 1e-9 <= angle && angle <= 180.0 - lo + 1e-9) {
        return Err(format!(
            "{what}: angle {} deg is outside {}..{} (90 = square to the cone's axis, under 90 leans toward end B) - type an angle in that range",
            fmt_g(angle),
            fmt_g(lo),
            fmt_g(180.0 - lo)
        ));
    }
    let st = raw.get("station");
    let station = if matches!(st, None | Some(Value::Null)) || st.and_then(Value::as_str) == Some("") { None } else { num(st, &format!("{what} station"), None)? };
    let around = nz(num(raw.get("around"), &format!("{what} around"), Some(0.0))?);
    let offset = nz(num(raw.get("offset"), &format!("{what} offset"), Some(0.0))?);
    let length = nz(num(raw.get("length"), &format!("{what} length"), Some(0.0))?);
    if length < 0.0 {
        return Err(format!("{what}: length {} is below 0 - type it in inches (0 = automatic)", fmt_g(length)));
    }
    let turn = nz(num(raw.get("turn"), &format!("{what} turn"), Some(0.0))?);
    let turn_to = word_of(raw, "turn_to", "b");
    if turn_to != "a" && turn_to != "b" {
        return Err(format!("{what}: turn_to {} - use b (toward the small-end side of the flow, end B) or a", py_repr(&Value::String(turn_to))));
    }
    let length2 = nz(num(raw.get("length2"), &format!("{what} length2"), Some(0.0))?);
    let seam = word_of(raw, "seam", "throat");
    if branch_seam_psi(&seam).is_none() {
        return Err(format!("{what}: branch seam {} - use throat, heel or side", py_repr(&Value::String(seam))));
    }
    if shape == "shoe" {
        if (angle - 90.0).abs() > 1e-9 {
            return Err(format!("{what}: a shoe stands square to the cone's axis (angle 90, not {}) - use a round tap for an angled branch", fmt_g(angle)));
        }
        if dia2 != 0.0 {
            return Err(format!("{what}: a shoe is a straight collar - dia2 (reducing) is for a round tap; set dia2 to 0"));
        }
        if turn != 0.0 {
            return Err(format!("{what}: a shoe cannot also turn at a mitre - set the turn to 0 or use a round tap"));
        }
    }
    if turn != 0.0 {
        if !(5.0..=150.0).contains(&turn) {
            return Err(format!("{what}: mitre turn {} deg is outside 5..150 - type the angle the tap turns through, or 0 for no mitre", fmt_g(turn)));
        }
        if dia2 != 0.0 {
            return Err(format!("{what}: a tap that reduces cannot also turn at a mitre - set dia2 or the turn to 0"));
        }
    }
    Ok(Tap { n: k, shape, dia, dia_end: (dia2 != 0.0).then_some(dia2), angle, station, around, offset, length, turn, turn_to, length2, seam })
}

fn taps_from_fit(fit: &Obj, g: &Ck) -> Res<Vec<Tap>> {
    let maxn = g.max_branches.round_ties_even() as i64;
    let raw_list = fit.get("branches");
    let listed = match raw_list {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        _ => true,
    };
    let raws: Vec<Obj> = if listed {
        let Some(list) = raw_list.and_then(Value::as_array) else {
            return Err("fit_params.branches must be a list of branch entries {shape, dia, angle, station, around, offset, length ...}".into());
        };
        let raws: Vec<Obj> = list.iter().filter_map(Value::as_object).cloned().collect();
        if raws.len() != list.len() {
            return Err("fit_params.branches: every entry must be an object".into());
        }
        raws
    } else {
        let c = num(fit.get("branch_count"), "fit_params.branch_count", Some(1.0))?;
        let c = match c {
            Some(x) if x != 0.0 => x,
            _ => 1.0,
        };
        let count = c.round_ties_even() as i64;
        let keys = [
            ("shape", "branch_shape"),
            ("dia", "branch_dia"),
            ("dia2", "branch_dia2"),
            ("angle", "branch_angle"),
            ("station", "branch_station"),
            ("around", "branch_around"),
            ("offset", "branch_offset"),
            ("length", "branch_length"),
            ("turn", "branch_turn"),
            ("turn_to", "branch_turn_to"),
            ("length2", "branch_length2"),
            ("seam", "branch_seam"),
        ];
        let mut base = Map::new();
        for (k, fk) in keys {
            base.insert(k.into(), fit.get(fk).cloned().unwrap_or(Value::Null));
        }
        if count < 1 {
            return Err(format!("fit_params.branch_count {count} - type 1 to {maxn} branches"));
        }
        let around0 = nz(num(base.get("around"), "fit_params.branch_around", Some(0.0))?);
        (0..count)
            .map(|i| {
                let mut r = base.clone();
                r.insert("around".into(), crate::job::num_value(around0 + 360.0 * i as f64 / count as f64));
                r
            })
            .collect()
    };
    if raws.is_empty() {
        return Err("a reducer tap needs at least one branch - type fit_params.branch_dia (or fit_params.branches)".into());
    }
    if raws.len() as i64 > maxn {
        return Err(format!("{} branches - a reducer carries at most {maxn}; remove {} or make a second fitting", raws.len(), raws.len() as i64 - maxn));
    }
    raws.iter().enumerate().map(|(i, r)| tap_from(r, i + 1, &format!("branch {}", i + 1), g)).collect()
}

fn ecc_value(fit: &Obj, r0: f64, r1: f64) -> Res<f64> {
    let v = fit.get("ecc");
    let zero = match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.is_empty() || s == "0",
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::Bool(b)) => !*b,
        _ => false,
    };
    if zero {
        return Ok(0.0);
    }
    let flush = (r0 - r1).abs();
    let m = match v {
        Some(Value::String(s)) if matches!(s.trim().to_lowercase().as_str(), "flat" | "flush") => flush,
        _ => nz(num(v, "fit_params.ecc", Some(0.0))?),
    };
    if m < 0.0 {
        return Err(format!(
            "fit_params.ecc {} is below 0 - type how far the small end is shifted toward the flat side (inches), or 0 for a concentric reducer",
            fmt_g(m)
        ));
    }
    if m > flush + 1e-9 {
        return Err(format!(
            "fit_params.ecc {} is more than (large end - small end) / 2 = {}: the small end would hang over the large end - type {} or less (\"flat\" = {})",
            inch(m),
            inch(flush),
            inch(flush),
            inch(flush)
        ));
    }
    Ok(if r0 > r1 { m } else { -m })
}

#[derive(Clone, Debug)]
struct Spec {
    reducer: bool,
    d_a: f64,
    d_b: f64,
    r0: f64,
    r1: f64,
    l: f64,
    ecc: f64,
    ecc_in: f64,
    taps: Vec<Tap>,
    equal: bool,
    seam_at: Option<f64>,
    cyl: bool,
    center: bool,
    position: f64,
    plate: bool,
    body: bool,
    d_s: f64,
    d_big: f64,
    label: String,
    attach: f64,
}

fn fit_of(item: &Item) -> Obj {
    item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default()
}

fn parse_reducer_tap(item: &Item, std: &Standards) -> Res<Spec> {
    let g = ck(std);
    let fit = fit_of(item);
    let da = num(fit.get("dia"), "fit_params.dia (the diameter at end A)", None)?;
    let db = num(fit.get("dia2"), "fit_params.dia2 (the diameter at end B)", None)?;
    let l = num(item.get("length"), "length", None)?;
    let (Some(da), Some(db)) = (da.filter(|x| *x > 0.0), db.filter(|x| *x > 0.0)) else {
        return Err("a reducer tap needs both end diameters - type fit_params.dia (end A) and fit_params.dia2 (end B) in inches, above 0".into());
    };
    let Some(l) = l.filter(|x| *x > 0.0) else {
        return Err("a reducer tap needs its length - type the length of the cone in inches, above 0".into());
    };
    if (da - db).abs() < 1e-9 {
        return Err(format!("both ends are {} - that is a straight round duct, not a reducer; use the Round tee, or make the ends different sizes", inch(da)));
    }
    let (r0, r1) = (da / 2.0, db / 2.0);
    let ecc = ecc_value(&fit, r0, r1)?;
    let mut taps = taps_from_fit(&fit, &g)?;
    let equal = flag(fit.get("equal_length"));
    for tp in taps.iter_mut() {
        let st = *tp.station.get_or_insert(l / 2.0);
        if st < 0.0 || st > l {
            return Err(format!(
                "branch {}: station {} is not on the {} cone - type a station between 0 and {} (measured from end A)",
                tp.n,
                inch(st),
                inch(l),
                inch(l)
            ));
        }
    }
    let sa = fit.get("seam_at");
    let seam_at = if matches!(sa, None | Some(Value::Null)) || sa.and_then(Value::as_str) == Some("") { None } else { num(sa, "fit_params.seam_at", None)? };
    let label = if taps.len() == 1 { "Reducer + tap".to_string() } else { format!("Reducer + {} taps", taps.len()) };
    Ok(Spec {
        reducer: true,
        d_a: da,
        d_b: db,
        r0,
        r1,
        l,
        ecc,
        ecc_in: ecc.abs(),
        taps,
        equal,
        seam_at,
        cyl: false,
        center: false,
        position: 0.0,
        plate: false,
        body: true,
        d_s: 0.0,
        d_big: 0.0,
        label,
        attach: 0.0,
    })
}

fn parse_conical_tee(item: &Item, std: &Standards) -> Res<Spec> {
    let g = ck(std);
    let fit = fit_of(item);
    let ds = num(fit.get("dia"), "fit_params.dia (the branch's small end / collar)", None)?;
    let dbig = num(fit.get("dia_big"), "fit_params.dia_big (the cone's big end)", None)?;
    let dm = num(fit.get("dia2"), "fit_params.dia2 (the main)", None)?;
    let (Some(ds), Some(dm)) = (ds.filter(|x| *x > 0.0), dm.filter(|x| *x > 0.0)) else {
        return Err("a conical tee needs fit_params.dia (the small end), fit_params.dia_big (the big end) and fit_params.dia2 (the main) - type all three in inches, above 0".into());
    };
    let dbig = dbig.filter(|x| *x > 0.0).unwrap_or(ds);
    if dbig < ds - 1e-9 {
        return Err(format!("the big end {} is smaller than the small end {} - type dia_big at least as large as dia (equal = a straight branch)", inch(dbig), inch(ds)));
    }
    if dbig >= dm - 1e-9 {
        return Err(format!(
            "the cone's big end {} is as wide as the {} main - the saddle would run round the main; make dia_big smaller than the main, or use a reducer on the main",
            inch(dbig),
            inch(dm)
        ));
    }
    let style = word_of(&fit, "style", "tee");
    if !matches!(style.as_str(), "tee" | "cross" | "saddle_plate") {
        return Err(format!("style {} - use tee, cross or saddle_plate", py_repr(&Value::String(style))));
    }
    let h = nz(num(fit.get("height"), "fit_params.height", Some(0.0))?);
    if h < 0.0 {
        return Err(format!("fit_params.height {} is below 0 - type it in inches (0 = automatic)", fmt_g(h)));
    }
    let angle = nz(num(fit.get("angle"), "fit_params.angle", Some(90.0))?);
    let l = nz(num(item.get("length"), "length", Some(0.0))?);
    if l < 0.0 {
        return Err(format!("length {} is below 0 - type the main's length (0 = automatic)", fmt_g(l)));
    }
    let pos = nz(num(fit.get("position"), "fit_params.position", Some(0.0))?);
    let seam = if truthy(fit.get("branch_seam")) { fit["branch_seam"].clone() } else { Value::from("throat") };
    let offset = nz(num(fit.get("branch_offset"), "fit_params.branch_offset", Some(0.0))?);
    let mut base = Map::new();
    base.insert("shape".into(), "round".into());
    base.insert("dia".into(), crate::job::num_value(dbig));
    base.insert("dia2".into(), if dbig - ds > 1e-9 { crate::job::num_value(ds) } else { Value::Null });
    base.insert("angle".into(), crate::job::num_value(angle));
    base.insert("station".into(), Value::Null);
    base.insert("around".into(), crate::job::num_value(0.0));
    base.insert("offset".into(), crate::job::num_value(offset));
    base.insert("length".into(), crate::job::num_value(h));
    base.insert("seam".into(), seam);
    let mut taps = vec![tap_from(&base, 1, "branch 1", &g)?];
    if style == "cross" {
        let mut r2 = base.clone();
        r2.insert("around".into(), crate::job::num_value(180.0));
        r2.insert("offset".into(), crate::job::num_value(-offset));
        taps.push(tap_from(&r2, 2, "branch 2", &g)?);
    }
    let r = dm / 2.0;
    let label = match style.as_str() {
        "tee" => "Conical tee",
        "cross" => "Conical cross",
        _ => "Conical saddle + plate",
    };
    Ok(Spec {
        reducer: false,
        d_a: dm,
        d_b: dm,
        r0: r,
        r1: r,
        l,
        ecc: 0.0,
        ecc_in: 0.0,
        taps,
        equal: true,
        seam_at: None,
        cyl: true,
        center: true,
        position: pos,
        plate: style == "saddle_plate",
        body: style != "saddle_plate",
        d_s: ds,
        d_big: dbig,
        label: label.into(),
        attach: 0.0,
    })
}

// ---------------------------------------------------------------------------------
// the branch frame and the solved taps
// ---------------------------------------------------------------------------------

/// The branch axis frame: `o` on the reference plane through the cone axis, `d` the
/// axis, `n1` in the plane of `d` and the cone axis (upstream), `lam` sideways.
#[derive(Clone, Copy, Debug)]
struct TapFrame {
    o: P3,
    d: P3,
    n1: P3,
    lam: P3,
    f: P3,
    station: f64,
}

impl TapFrame {
    fn new(cone: &Cone, station: f64, around: f64, angle: f64, offset: f64) -> Self {
        let phi = radians(around);
        let (sa, ca) = if (angle - 90.0).abs() < 1e-9 {
            (1.0, 0.0)
        } else {
            let a = radians(angle);
            (a.sin(), a.cos())
        };
        let (cp, sp) = (phi.cos(), phi.sin());
        let d = (sa * cp, sa * sp, ca);
        let n1 = (ca * cp, ca * sp, -sa);
        let lam = (-sp, cp, 0.0);
        let c = (cone.ex * station / cone.l, cone.ey * station / cone.l, station);
        Self { o: add(c, mul(lam, offset)), d, n1, lam, f: mul(n1, -1.0), station }
    }
}

fn local_dia(spec: &Spec, station: f64) -> f64 {
    2.0 * (spec.r0 + (spec.r1 - spec.r0) * station / spec.l)
}

#[derive(Clone, Debug)]
enum Geo {
    Round { girth: f64, gs: Vec<f64>, x: Vec<P3>, q: Vec<P3>, ax: Vec<f64>, lb: f64, cyl: bool },
    Mitre { girth: f64, gs: Vec<f64>, x: Vec<P3>, y: Vec<P3>, z: Vec<P3>, sat: Vec<f64>, lam_m: Vec<f64>, ay2: Vec<f64>, l1: f64, l2: f64, d2: P3, m: P3, r: f64 },
    Shoe { rul: Vec<(P3, P3)>, xt: f64, slope: f64, lead: f64, h: f64, s: f64, r: f64 },
}

#[derive(Clone, Debug)]
struct TapSol {
    tp: Tap,
    fr: TapFrame,
    geo: Geo,
    hole3: Vec<P3>,
    ax_max: f64,
    err: f64,
}

impl TapSol {
    fn lb(&self) -> f64 {
        match &self.geo {
            Geo::Round { lb, .. } => *lb,
            _ => 0.0,
        }
    }
}

fn ring(s: &Section, turn: f64) -> Vec<f64> {
    let mut v = section_params(s, 0.25, turn);
    v.push(s.perimeter);
    v
}

fn miss(spec: &Spec, tp: &Tap, station: f64, what: &str) -> String {
    format!(
        "branch {}: the {} {what}tap at station {} does not fit the cone there (its elements miss the surface - the cone is {} across at that station{}) - make the branch smaller, or move it toward the large end",
        tp.n,
        inch(tp.dia),
        inch(station),
        inch(local_dia(spec, station)),
        if tp.offset != 0.0 { format!(", the tap sits {} off the axis", inch(tp.offset.abs())) } else { String::new() }
    )
}

fn ring_base(s: &Section, gs: &[f64], fr: &TapFrame) -> Vec<P3> {
    gs.iter()
        .map(|g| {
            let (p, q) = s.point(*g);
            add(mul(fr.n1, p), mul(fr.lam, q))
        })
        .collect()
}

fn fmax(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a })
}

fn fmin(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, |a, b| if b < a { b } else { a })
}

fn solve_round(spec: &Spec, cone: &Cone, tp: &Tap, fr: TapFrame, std: &Standards, g: &Ck, rb: &RbStd, turn: f64) -> Res<TapSol> {
    let s = Section::round(tp.dia, branch_seam_psi(&tp.seam).unwrap_or(PI), std)?;
    let r_b = tp.dia / 2.0;
    let r_s = tp.dia_end.unwrap_or(tp.dia) / 2.0;
    let ratio = r_s / r_b;
    let gs = ring(&s, turn);
    let base = ring_base(&s, &gs, &fr);
    let hits = |lb: f64| -> Res<(Vec<P3>, Vec<P3>, Vec<f64>)> {
        let (mut x, mut q, mut t) = (Vec::new(), Vec::new(), Vec::new());
        for off in &base {
            let p = add(fr.o, *off);
            let qp = add(add(fr.o, mul(fr.d, lb)), mul(*off, ratio));
            let d = sub(qp, p);
            let tau = exit_tau(cone, p, d).ok_or_else(|| miss(spec, tp, fr.station, ""))?;
            x.push(add(p, mul(d, tau)));
            q.push(qp);
            t.push(tau);
        }
        Ok((x, q, t))
    };
    let straight = rb.branch_straight;
    let mut lb;
    let (x, q, t);
    if tp.length > 0.0 {
        lb = tp.length;
        (x, q, t) = hits(lb)?;
    } else {
        let rmax = cone.r0.max(cone.r1) + cone.ex.abs() + tp.offset.abs() + r_b;
        lb = 2.0 * rmax + cone.l + straight;
        for _ in 0..16 {
            let (xx, _, tt) = hits(lb)?;
            let ax = fmax(xx.iter().map(|p| dot(sub(*p, fr.o), fr.d)));
            let new = ax + straight;
            let tmax = fmax(tt.iter().copied());
            if (new - lb).abs() < 1e-9 && tmax < 1.0 {
                break;
            }
            lb = if tmax < 1.0 { new } else { lb * 2.0 };
        }
        (x, q, t) = hits(lb)?;
    }
    let ax: Vec<f64> = x.iter().map(|p| dot(sub(*p, fr.o), fr.d)).collect();
    let ax_max = fmax(ax.iter().copied());
    if fmax(t.iter().copied()) >= 1.0 - 1e-9 || lb - ax_max < g.min_straight - 1e-9 {
        return Err(format!(
            "branch {}: its length {} from the cone's axis does not clear the saddle (the highest point of the saddle is {} out) - type a length of at least {}, or 0 for the automatic length",
            tp.n,
            inch(lb),
            inch(ax_max),
            inch(ax_max + g.min_straight)
        ));
    }
    let half = degrees((r_b - r_s).atan2(lb));
    if let Some(de) = tp.dia_end
        && half > g.max_branch_half_angle + 1e-9
    {
        return Err(format!(
            "branch {}: the reducing branch narrows {} -> {} over {} - {half:.1} deg a side, steeper than {} deg; lengthen the branch or make dia2 larger",
            tp.n,
            inch(tp.dia),
            inch(de),
            inch(lb),
            fmt_g(g.max_branch_half_angle)
        ));
    }
    let hole3 = x[..x.len() - 1].to_vec();
    Ok(TapSol {
        tp: tp.clone(),
        fr,
        geo: Geo::Round { girth: s.perimeter, gs, x, q, ax, lb, cyl: (r_b - r_s).abs() < 1e-9 },
        hole3,
        ax_max,
        err: 0.0,
    })
}

/// A cylinder tap that turns once at a mitre: leg A from the saddle to the mitre plane,
/// leg B from the plane to the open end.
fn solve_mitre(spec: &Spec, cone: &Cone, tp: &Tap, fr: TapFrame, std: &Standards, g: &Ck, rb: &RbStd, turn: f64) -> Res<TapSol> {
    let s = Section::round(tp.dia, branch_seam_psi(&tp.seam).unwrap_or(PI), std)?;
    let r = tp.dia / 2.0;
    let gs = ring(&s, turn);
    let base = ring_base(&s, &gs, &fr);
    let tau_deg = radians(tp.turn);
    let sgn = if tp.turn_to == "b" { -1.0 } else { 1.0 };
    let d2 = add(mul(fr.d, tau_deg.cos()), mul(fr.n1, sgn * tau_deg.sin()));
    let nm = unit(add(fr.d, d2))?;
    let dn = dot(fr.d, nm);
    let mut sat = Vec::new();
    for off in &base {
        let p = add(fr.o, *off);
        sat.push(exit_tau(cone, p, fr.d).ok_or_else(|| miss(spec, tp, fr.station, "mitred "))?);
    }
    let ax_max = fmax(sat.iter().copied());
    let offs: Vec<f64> = base.iter().map(|off| -dot(*off, nm) / dn).collect();
    let need = fmax((0..sat.len()).map(|i| sat[i] - offs[i]));
    let straight = rb.branch_straight;
    let m = if tp.length > 0.0 {
        if tp.length < need + g.miter_min - 1e-9 {
            return Err(format!(
                "branch {}: the first leg {} (from the cone's axis to the mitre) is too short for a {} deg mitre at this size - type at least {}, or 0 for the automatic length",
                tp.n,
                inch(tp.length),
                fmt_g(tp.turn),
                inch(need + g.miter_min)
            ));
        }
        tp.length
    } else {
        need + straight
    };
    let mm = add(fr.o, mul(fr.d, m));
    let lam_m: Vec<f64> = offs.iter().map(|o| m + o).collect();
    let y: Vec<P3> = (0..base.len()).map(|i| add(add(fr.o, base[i]), mul(fr.d, lam_m[i]))).collect();
    let ay2: Vec<f64> = y.iter().map(|p| dot(sub(*p, mm), d2)).collect();
    let ay2max = fmax(ay2.iter().copied());
    let l2 = if tp.length2 > 0.0 { tp.length2 } else { ay2max + straight };
    if l2 - ay2max < g.min_straight - 1e-9 {
        return Err(format!(
            "branch {}: the second leg {} (from the mitre centre to the open end) does not clear the mitre - type at least {}, or 0 for the automatic length",
            tp.n,
            inch(l2),
            inch(ay2max + g.min_straight)
        ));
    }
    let z: Vec<P3> = (0..y.len()).map(|i| add(y[i], mul(d2, l2 - ay2[i]))).collect();
    let x: Vec<P3> = (0..base.len()).map(|i| add(add(fr.o, base[i]), mul(fr.d, sat[i]))).collect();
    let hole3 = x[..x.len() - 1].to_vec();
    Ok(TapSol {
        tp: tp.clone(),
        fr,
        geo: Geo::Mitre { girth: s.perimeter, gs, x, y, z, sat, lam_m, ay2, l1: m, l2, d2, m: mm, r },
        hole3,
        ax_max,
        err: 0.0,
    })
}

/// The boot shoe carried to a cone: the downstream half a vertical half cylinder, the
/// upstream half a half cylinder leaning back, flat gussets between; every element is
/// carried down to the cone.
fn solve_shoe(spec: &Spec, cone: &Cone, tp: &Tap, fr: TapFrame, rb: &RbStd, turn: f64) -> Res<TapSol> {
    let r = tp.dia / 2.0;
    let (lead, h) = (rb.shoe_lead, rb.shoe_height);
    if lead <= 0.0 || h <= 0.0 {
        return Err(format!("branch {}: the shoe lead-in and rise must be positive", tp.n));
    }
    let ta = lead / h;
    let tc = exit_tau(cone, fr.o, fr.d).ok_or_else(|| miss(spec, tp, fr.station, "shoe "))?;
    let xt = tc + h;
    let (f, lam, d) = (fr.f, fr.lam, fr.d);
    let dv = mul(d, -1.0);
    let dl = add(mul(d, -1.0), mul(f, -ta));
    let top = |phi: f64| -> P3 { add(add(fr.o, mul(d, xt)), add(mul(lam, r * phi.sin()), mul(f, r * phi.cos()))) };
    let foot = |t: P3, dd: P3| -> Res<P3> {
        let tau = entry_tau(cone, t, dd).ok_or_else(|| miss(spec, tp, fr.station, "shoe "))?;
        Ok(add(t, mul(dd, tau)))
    };
    let vertical = |phi: f64| -> Res<(P3, P3)> {
        let t = top(phi);
        Ok((foot(t, dv)?, t))
    };
    let leaning = |phi: f64| -> Res<(P3, P3)> {
        let t = top(phi);
        Ok((foot(t, dl)?, t))
    };
    let n = ((180.0 / turn).ceil() as usize).max(8);
    let half = n / 2;
    let mut rul: Vec<(P3, P3)> = Vec::new();
    for i in 0..=half {
        rul.push(vertical(0.5 * PI * i as f64 / half as f64)?);
    }
    let tpp = top(0.5 * PI);
    let (vp, lp) = (vertical(0.5 * PI)?.0, leaning(0.5 * PI)?.0);
    let m = ((dist(vp, lp) / 0.1).ceil() as usize).max(2);
    let (uv_, ul_) = (unit(dv)?, unit(dl)?);
    for i in 1..=m {
        let t = i as f64 / m as f64;
        rul.push((foot(tpp, unit(add(mul(uv_, 1.0 - t), mul(ul_, t)))?)?, tpp));
    }
    for i in 1..=n {
        rul.push(leaning(0.5 * PI + PI * i as f64 / n as f64)?);
    }
    let tm = top(-0.5 * PI);
    let (vm, lm) = (vertical(-0.5 * PI)?.0, leaning(-0.5 * PI)?.0);
    let m2 = ((dist(vm, lm) / 0.1).ceil() as usize).max(2);
    for i in 1..=m2 {
        let t = i as f64 / m2 as f64;
        rul.push((foot(tm, unit(add(mul(ul_, 1.0 - t), mul(uv_, t)))?)?, tm));
    }
    for i in 1..=half {
        rul.push(vertical(-0.5 * PI + 0.5 * PI * i as f64 / half as f64)?);
    }
    let feet: Vec<P3> = rul.iter().map(|r| r.0).collect();
    let ax_max = fmax(feet.iter().map(|x| dot(sub(*x, fr.o), d)));
    let s_collar = if tp.length > 0.0 { tp.length } else { rb.branch_straight };
    Ok(TapSol {
        tp: tp.clone(),
        fr,
        geo: Geo::Shoe { rul, xt, slope: degrees(lead.atan2(h)), lead, h, s: s_collar, r },
        hole3: feet[..feet.len() - 1].to_vec(),
        ax_max,
        err: 0.0,
    })
}

fn solve_tap(spec: &Spec, cone: &Cone, tp: &Tap, station: f64, std: &Standards, g: &Ck, rb: &RbStd, turn: f64) -> Res<TapSol> {
    let fr = TapFrame::new(cone, station, tp.around, tp.angle, tp.offset);
    if tp.shape == "shoe" {
        return solve_shoe(spec, cone, tp, fr, rb, turn);
    }
    if tp.turn != 0.0 {
        return solve_mitre(spec, cone, tp, fr, std, g, rb, turn);
    }
    solve_round(spec, cone, tp, fr, std, g, rb, turn)
}

// ---------------------------------------------------------------------------------
// land to the ends, and between taps
// ---------------------------------------------------------------------------------

fn azimuth(cone: &Cone, p: P3) -> f64 {
    let (cu, cv, _) = cone.centre_r(p.2);
    (p.1 - cv).atan2(p.0 - cu)
}

/// (least distance from the hole to end A, to end B, least t) along the cone's own
/// elements.
fn land(cone: &Cone, pts: &[P3]) -> (f64, f64, f64) {
    let (mut da, mut db, mut tmin) = (1e18f64, 1e18f64, 1.0f64);
    for p in pts {
        let (th, t) = cone.uv(*p);
        let ln = dist(cone.point(th, 0.0), cone.point(th, 1.0));
        da = da.min(t * ln);
        db = db.min((1.0 - t) * ln);
        tmin = tmin.min(t).min(1.0 - t);
    }
    (da, db, tmin)
}

/// The stations at which this tap fits the cone (`None` when none does) and the best
/// slack, found on a coarse ring.
fn station_window(spec: &Spec, tp: &Tap, std: &Standards, g: &Ck, rb: &RbStd, attach: f64) -> Res<(Option<(f64, f64)>, f64)> {
    let cone = make_cone(spec.r0, spec.r1, spec.l, spec.ecc, PI, 15.0)?;
    let need = attach + g.end_clear;
    let mut ok: Vec<f64> = Vec::new();
    let mut best = -1e18f64;
    let n = ((spec.l / 0.25) as usize).max(8);
    let mut t0 = tp.clone();
    t0.length = 0.0;
    for i in 0..=n {
        let s = spec.l * i as f64 / n as f64;
        let Ok(sol) = solve_tap(spec, &cone, &t0, s, std, g, rb, 15.0) else { continue };
        let (da, db, _) = land(&cone, &sol.hole3);
        let slack = da.min(db) - need;
        best = best.max(slack);
        if slack >= -1e-9 {
            ok.push(s);
        }
    }
    if ok.is_empty() {
        return Ok((None, best));
    }
    Ok((Some((fmin(ok.iter().copied()), fmax(ok.iter().copied()))), best))
}

fn seg3(p: P3, q: P3, r: P3) -> f64 {
    let d = sub(q, p);
    let dd = dot(d, d);
    let t = if dd < 1e-18 { 0.0 } else { 0.0f64.max(1.0f64.min(dot(sub(r, p), d) / dd)) };
    dist(r, add(p, mul(d, t)))
}

fn min_dist_poly(a: &[P3], b: &[P3]) -> f64 {
    let keep = 90;
    let thin = |p: &[P3]| -> Vec<P3> {
        if p.len() <= keep {
            return p.to_vec();
        }
        let step = p.len() as f64 / keep as f64;
        (0..keep).map(|i| p[(i as f64 * step) as usize]).collect()
    };
    let (a, b) = (thin(a), thin(b));
    let mut best = 1e18f64;
    for r in &a {
        for i in 0..b.len() {
            best = best.min(seg3(b[i], b[(i + 1) % b.len()], *r));
        }
    }
    for r in &b {
        for i in 0..a.len() {
            best = best.min(seg3(a[i], a[(i + 1) % a.len()], *r));
        }
    }
    best
}

/// (centre, radius) samples along a tap's body above the cone.
fn body_axes(sol: &TapSol) -> Vec<(P3, f64)> {
    let k = 14;
    let fr = &sol.fr;
    let mut out = Vec::new();
    match &sol.geo {
        Geo::Round { lb, .. } => {
            let (lb, rb, rs) = (*lb, sol.tp.dia / 2.0, sol.tp.dia_end.unwrap_or(sol.tp.dia) / 2.0);
            let a0 = sol.ax_max;
            for i in 0..=k {
                let lam = a0 + (lb - a0) * i as f64 / k as f64;
                out.push((add(fr.o, mul(fr.d, lam)), rb + (rs - rb) * lam / lb));
            }
        }
        Geo::Mitre { l1, l2, d2, m, r, .. } => {
            for i in 0..=k {
                out.push((add(fr.o, mul(fr.d, sol.ax_max + (l1 - sol.ax_max) * i as f64 / k as f64)), *r));
            }
            for i in 0..=k {
                out.push((add(*m, mul(*d2, l2 * i as f64 / k as f64)), *r));
            }
        }
        Geo::Shoe { xt, s, r, .. } => {
            for i in 0..=k {
                out.push((add(fr.o, mul(fr.d, xt + s * i as f64 / k as f64)), *r));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------
// the seam
// ---------------------------------------------------------------------------------

fn intervals(cone: &Cone, sols: &[TapSol], pad_len: f64) -> Vec<(f64, f64)> {
    sols.iter()
        .map(|s| {
            let phi = radians(s.tp.around);
            let mut ds = Vec::new();
            let mut rmin = 1e18f64;
            for p in &s.hole3 {
                ds.push(wrap_pi(azimuth(cone, *p) - phi));
                rmin = rmin.min(cone.centre_r(p.2).2);
            }
            let (lo, hi) = (fmin(ds.iter().copied()), fmax(ds.iter().copied()));
            let pad = pad_len / rmin.max(1e-6);
            (phi + lo - pad, phi + hi + pad)
        })
        .collect()
}

fn free_gaps(iv: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut segs = Vec::new();
    for &(lo, hi) in iv {
        if hi - lo >= FULL_TURN {
            return vec![];
        }
        let lo_n = py_mod(lo, FULL_TURN);
        segs.push((lo_n, lo_n + (hi - lo)));
    }
    let cmp = |a: &(f64, f64), b: &(f64, f64)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1));
    segs.sort_by(cmp);
    let mut merged: Vec<(f64, f64)> = Vec::new();
    let all: Vec<(f64, f64)> = segs.iter().copied().chain(segs.iter().map(|(a, b)| (a + FULL_TURN, b + FULL_TURN))).collect();
    for (lo, hi) in all {
        match merged.last_mut() {
            Some(m) if lo <= m.1 => m.1 = m.1.max(hi),
            _ => merged.push((lo, hi)),
        }
    }
    let mut out = Vec::new();
    for i in 0..merged.len().saturating_sub(1) {
        let (a, b) = (merged[i].1, merged[i + 1].0);
        if b > a && a < segs[0].0 + 2.0 * FULL_TURN {
            let a0 = py_mod(a, FULL_TURN);
            out.push((py_round(a0, 12), py_round(a0 + (b - a), 12)));
        }
    }
    out.sort_by(cmp);
    out.dedup();
    out
}

fn choose_seam(cone: &Cone, sols: &[TapSol], pad_len: f64, ecc: bool, seam_at: Option<f64>) -> Res<f64> {
    let gaps = free_gaps(&intervals(cone, sols, pad_len));
    let inside = |az: f64| gaps.iter().any(|&(a, b)| [0.0, FULL_TURN].iter().any(|sh| a <= az + sh && az + sh <= b));
    if let Some(sa) = seam_at {
        let az = py_mod(radians(sa), FULL_TURN);
        if !inside(az) {
            return Err(format!(
                "fit_params.seam_at {} deg runs through a branch hole (or within a flange and the seam land of one) - type a seam azimuth that clears every branch, or leave it blank for the automatic seam",
                fmt_g(sa)
            ));
        }
        return Ok(az);
    }
    if gaps.is_empty() {
        return Err("the branches leave no room for the seam: their holes (with the attach flange and seam land) cover the whole way round the cone - make the branches smaller, move them to different stations, or use fewer".into());
    }
    if ecc && inside(0.0) {
        return Ok(0.0);
    }
    let mut best = gaps[0];
    for g in &gaps[1..] {
        if g.1 - g.0 > best.1 - best.0 {
            best = *g;
        }
    }
    Ok(py_mod((best.0 + best.1) / 2.0, FULL_TURN))
}

// ---------------------------------------------------------------------------------
// the whole solve
// ---------------------------------------------------------------------------------

struct Solved {
    sols: Vec<TapSol>,
    seam: f64,
    cone: Cone,
}

/// A cylindrical main: centre the hole run on the main - sets the main's length and
/// every tap's station; returns (run, margin).
fn centre_stations(spec: &mut Spec, std: &Standards, g: &Ck, rb: &RbStd, turn: f64) -> Res<(f64, f64)> {
    let r = spec.r0;
    let cone = make_cone(r, r, 4000.0, 0.0, PI, turn)?;
    let (mut zlo, mut zhi) = (1e18f64, -1e18f64);
    for tp in &spec.taps {
        let sol = solve_tap(spec, &cone, tp, 2000.0, std, g, rb, turn)?;
        for p in &sol.hole3 {
            zlo = zlo.min(p.2 - 2000.0);
            zhi = zhi.max(p.2 - 2000.0);
        }
    }
    let run = zhi - zlo;
    let margin = rb.main_margin;
    let l = if spec.l > 0.0 { spec.l } else { run + 2.0 * margin };
    let pos = spec.position;
    let centre = if pos <= 0.0 { l / 2.0 } else { pos };
    let shift = centre - (zlo + zhi) / 2.0;
    spec.l = l;
    for tp in spec.taps.iter_mut() {
        tp.station = Some(shift);
    }
    Ok((run, margin))
}

fn solve(spec: &mut Spec, std: &Standards) -> Res<Solved> {
    let g = ck(std);
    let rb = rb_std(std);
    let turn = g.ring_turn_deg;
    if spec.center {
        let (run, margin) = centre_stations(spec, std, &g, &rb, turn)?;
        let st = spec.taps[0].station.unwrap();
        if st - run / 2.0 <= 1e-6 || st + run / 2.0 >= spec.l - 1e-6 {
            let (l, pos) = (spec.l, spec.position);
            let what = format!("the {} cone base runs {} along the main", inch(spec.d_big), inch(run));
            if pos > 0.0 {
                return Err(format!(
                    "{what} - at {} along the {} main it would run onto the main's end; place the branch between {} and {} (fit_params.position)",
                    inch(pos),
                    inch(l),
                    inch(run / 2.0),
                    inch(l - run / 2.0)
                ));
            }
            return Err(format!(
                "{what} - the {} main is too short for it; make the main longer than {}, or leave its length 0 for the automatic {}",
                inch(l),
                inch(run),
                inch(run + 2.0 * margin)
            ));
        }
    }
    let l = spec.l;
    let cone0 = make_cone(spec.r0, spec.r1, l, spec.ecc, PI, turn)?;
    if spec.equal && spec.taps.len() > 1 {
        // every round branch ends the same distance from the cone's axis
        let auto: Vec<usize> = (0..spec.taps.len()).filter(|i| spec.taps[*i].shape == "round" && spec.taps[*i].turn == 0.0 && spec.taps[*i].length <= 0.0).collect();
        if auto.len() > 1 {
            let mut longest: f64 = 0.0;
            for &i in &auto {
                let tp = &spec.taps[i];
                let s0 = solve_tap(spec, &cone0, tp, tp.station.unwrap(), std, &g, &rb, turn)?;
                longest = longest.max(s0.lb());
            }
            for &i in &auto {
                spec.taps[i].length = longest;
            }
        }
    }
    let mut sols: Vec<TapSol> = Vec::new();
    for tp in &spec.taps {
        let att = spec.attach;
        let st = tp.station.unwrap();
        let sol = solve_tap(spec, &cone0, tp, st, std, &g, &rb, turn)?;
        let (da, db, tmin) = land(&cone0, &sol.hole3);
        let need = att + g.end_clear;
        if tmin <= 0.0 || da.min(db) < need - 1e-9 {
            let (win, best) = station_window(spec, tp, std, &g, &rb, att)?;
            let end = if da <= db { "A" } else { "B" };
            let gap = 0.0f64.max(da.min(db));
            if !spec.reducer {
                let run = fmax(sol.hole3.iter().map(|p| p.2)) - fmin(sol.hole3.iter().map(|p| p.2));
                return Err(format!(
                    "branch {}: the {} cone base runs {} along the main and its flange needs {} clear of the main's end; the {} main is too short - make it at least {} long, or leave its length 0",
                    tp.n,
                    inch(spec.d_big),
                    inch(run),
                    inch(need),
                    inch(l),
                    inch(run + 2.0 * need)
                ));
            }
            let mut msg = format!(
                "branch {}: the {} {} at station {} runs off the cone - its saddle comes within {} of end {end} and the {} flange needs {} of cone beyond the hole",
                tp.n,
                inch(tp.dia),
                if tp.shape == "shoe" { "shoe" } else { "tap" },
                inch(st),
                inch(gap),
                inch(att),
                inch(need)
            );
            match win {
                Some((lo, hi)) => msg += &format!("; at this size it fits between stations {} and {} (from end A) - move the station there", inch(lo), inch(hi)),
                None => msg += &format!("; no station on this {} cone works - lengthen the cone by about {} or make the branch smaller", inch(l), inch(0.0f64.max(-best) * 2.0 + 0.0625)),
            }
            return Err(msg);
        }
        sols.push(sol);
    }
    let need_gap = 2.0 * spec.attach + g.hole_gap;
    for i in 0..sols.len() {
        for j in i + 1..sols.len() {
            let gp = min_dist_poly(&sols[i].hole3, &sols[j].hole3);
            if gp < need_gap - 1e-9 {
                return Err(format!(
                    "branches {} and {} overlap: their saddle holes are {} apart and the two {} flanges plus a {} land need {} - move them apart (a different station or around angle), make them smaller, or use fewer branches",
                    sols[i].tp.n,
                    sols[j].tp.n,
                    inch(gp),
                    inch(spec.attach),
                    inch(g.hole_gap),
                    inch(need_gap)
                ));
            }
            let (ci, cj) = (body_axes(&sols[i]), body_axes(&sols[j]));
            let mut worst = 1e18f64;
            for (pa, ra) in &ci {
                for (pb, rbb) in &cj {
                    worst = worst.min(dist(*pa, *pb) - ra - rbb);
                }
            }
            if worst < g.branch_clear - 1e-9 {
                return Err(format!(
                    "branches {} and {} collide above the cone: their bodies come within {} of each other (they need {} of air) - turn them farther apart (around), lean them away from each other (angle), or make them smaller",
                    sols[i].tp.n,
                    sols[j].tp.n,
                    inch(worst.max(0.0)),
                    inch(g.branch_clear)
                ));
            }
        }
    }
    let pad = spec.attach + g.seam_clear;
    let seam = choose_seam(&cone0, &sols, pad, spec.ecc != 0.0, spec.seam_at)?;
    let cone = make_cone(spec.r0, spec.r1, l, spec.ecc, seam, turn)?;
    Ok(Solved { sols, seam, cone })
}

// ---------------------------------------------------------------------------------
// blanks
// ---------------------------------------------------------------------------------

fn end_allow(std: &Standards, item: &Item, key: &str) -> Res<(String, f64)> {
    let k = if truthy(item.get(key)) { py_str(&item[key]) } else { "raw".to_string() };
    let a = std.end(&k)?.get("allow").and_then(Value::as_f64).unwrap_or(0.0);
    Ok((k, a))
}

fn flat_strip(gs: &[f64], a: &[f64], b: impl Fn(usize) -> f64, src: Vec<(P3, P3)>) -> Strip {
    let n = gs.len();
    Strip {
        us: gs.to_vec(),
        a2: gs.iter().zip(a).map(|(s, v)| (*s, *v)).collect(),
        b2: gs.iter().enumerate().map(|(i, s)| (*s, b(i))).collect(),
        t0: vec![0.0; n],
        t1: vec![1.0; n],
        max_error: 0.0,
        src,
    }
}

fn tap_blanks(sol: &mut TapSol, std: &Standards, g: &Ck, rb: &RbStd, sa: f64, sb: f64, be: f64, jn: f64, attach: f64) -> Res<(Vec<Blank>, Vec<String>)> {
    let tol = g.dev_tol;
    let tp = sol.tp.clone();
    let k = tp.n;
    let tag = |base: &str| format!("{base}-{k}");
    let mut notes = Vec::new();
    let mut out = Vec::new();
    match &sol.geo {
        Geo::Round { girth, gs, x, q, ax, lb, cyl } => {
            let src: Vec<(P3, P3)> = x.iter().copied().zip(q.iter().copied()).collect();
            let st = if *cyl { flat_strip(gs, ax, |_| *lb, src) } else { develop_safe(gs, &src, None, None)? };
            sol.err = st.max_error;
            let n = st.a2.len();
            let (mut b, _) = blank_from_strip(&st, &tag("BRANCH"), &vec![1; n], &[], be, sa, sb, tol, attach)?;
            b.set("piece", tag("BRANCH"));
            b.set("role", "branch");
            b.set_f64("girth", *girth);
            out.push(b);
            let kind = if *cyl { "cylinder".to_string() } else { format!("frustum {} to {}", inch(tp.dia), inch(tp.dia_end.unwrap_or(0.0))) };
            notes.push(format!(
                "{}: {kind}, {} at {} deg to the axis, station {}, around {} deg{}; {} from the cone's axis to its open end (saddle {} to {} out), attach flange {} swedged out onto the cone.",
                tag("BRANCH"),
                inch(tp.dia),
                fmt_g(tp.angle),
                inch(tp.station.unwrap_or(0.0)),
                fmt_g(tp.around),
                if tp.offset != 0.0 { format!(", {} off the axis", inch(tp.offset.abs())) } else { String::new() },
                inch(*lb),
                inch(fmin(ax.iter().copied())),
                inch(sol.ax_max),
                inch(attach)
            ));
        }
        Geo::Mitre { girth, gs, x, y, z, sat, lam_m, ay2, l1, l2, .. } => {
            let s1 = flat_strip(gs, sat, |i| lam_m[i], x.iter().copied().zip(y.iter().copied()).collect());
            let s2 = flat_strip(gs, ay2, |_| *l2, y.iter().copied().zip(z.iter().copied()).collect());
            sol.err = s1.max_error.max(s2.max_error);
            let n = s1.a2.len();
            let (mut b1, _) = blank_from_strip(&s1, &format!("{}A", tag("BRANCH")), &vec![1; n], &[], jn, sa, sb, tol, attach)?;
            b1.set("role", "branch");
            b1.set_f64("girth", *girth);
            let (mut b2, _) = blank_from_strip(&s2, &format!("{}B", tag("BRANCH")), &vec![1; n], &[(1, jn)], be, sa, sb, tol, 0.0)?;
            b2.set("role", "branch_mitre");
            b2.set_f64("girth", *girth);
            out.push(b1);
            out.push(b2);
            notes.push(format!(
                "{}: {} tap that turns {} deg toward end {} at a mitre {} from the cone's axis (leg A), then runs {} from the mitre centre to its open end (leg B); the two mitre edges are the same ellipse.",
                tag("BRANCH"),
                inch(tp.dia),
                fmt_g(tp.turn),
                tp.turn_to.to_uppercase(),
                inch(*l1),
                inch(*l2)
            ));
        }
        Geo::Shoe { rul, slope, lead, h, s, .. } => {
            let n = rul.len();
            let us: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
            let st = develop_safe(&us, rul, None, None)?;
            sol.err = st.max_error;
            let (mut b, _) = blank_from_strip(&st, &tag("SHOE"), &vec![1; st.a2.len()], &[(1, attach)], rb.collar_lap, sa, sb, tol, 0.0)?;
            b.set("role", "shoe");
            out.push(b);
            if *s > 0.0 {
                let p = Section::round(tp.dia, PI, std)?.perimeter;
                let y1 = s + rb.collar_lap + be;
                let cb = cw_path(&[(-sa, 0.0), (p + sb, 0.0), (p + sb, y1), (-sa, y1)])?;
                let mut c = Blank::new(tag("COLLAR"), cb);
                c.set("role", "collar");
                c.set_f64("girth", p);
                c.set("girth_class", "COLLAR");
                c.set("girth_axis", "x");
                out.push(c);
            }
            notes.push(format!(
                "{}: boot shoe, {} collar square to the cone's axis; the base runs {} farther toward end A over a {} rise ({slope:.2} deg off square), carried down to the cone; collar straight {}, collar lap {}.",
                tag("SHOE"),
                inch(tp.dia),
                inch(*lead),
                inch(*h),
                inch(*s),
                inch(rb.collar_lap)
            ));
        }
    }
    Ok((out, notes))
}

/// The main: the cylinder's rolled girth, or the cone laid flat; every hole walked in.
fn build_main(spec: &Spec, solved: &Solved, std: &Standards, g: &Ck, sa: f64, sb: f64, ea: f64, eb: f64) -> Res<(Blank, f64)> {
    let tol = g.dev_tol;
    if spec.cyl {
        let s = Section::round(2.0 * spec.r0, solved.seam, std)?;
        let p = s.perimeter;
        let mut holes = Vec::new();
        for sol in &solved.sols {
            let pts = sol.hole3.iter().map(|q| Ok((s.s_of_point(q.0, q.1, 1e-6)?, q.2))).collect::<Res<Vec<P2>>>()?;
            holes.push(hole_from(&pts, tol)?);
        }
        let outline = cw_path(&[(-sa, -ea), (p + sb, -ea), (p + sb, spec.l + eb), (-sa, spec.l + eb)])?;
        let mut b = Blank::new("MAIN", outline);
        b.set("role", "main");
        b.set_f64("girth", p);
        b.set("girth_class", "MAIN");
        b.set("girth_axis", "x");
        b.holes = holes;
        return Ok((b, 0.0));
    }
    let cone = &solved.cone;
    let strip = cone.develop()?;
    let mut holes = Vec::new();
    for sol in &solved.sols {
        let pts: Vec<P2> = sol
            .hole3
            .iter()
            .map(|q| {
                let (th, t) = cone.uv(*q);
                strip.map(th, t)
            })
            .collect();
        holes.push(hole_from(&pts, tol)?);
    }
    let n = strip.a2.len();
    let (mut b, _) = blank_from_strip(&strip, "MAIN", &vec![0; n], &[(0, ea)], eb, sa, sb, tol, 0.0)?;
    b.set("role", "main");
    b.holes = holes;
    Ok((b, strip.max_error))
}

fn taper_warnings(spec: &Spec, g: &Ck) -> Vec<String> {
    let (r0, r1, l, e) = (spec.r0, spec.r1, spec.l, spec.ecc);
    if spec.cyl {
        return vec![];
    }
    let inc = degrees((r0 - e - r1).abs().atan2(l) + (r0 + e - r1).abs().atan2(l));
    let (lim, what) = if e == 0.0 {
        let word = if r1 > r0 { "diverging" } else { "converging" };
        (if r1 > r0 { g.warn_taper_div } else { g.warn_taper_conv }, format!("a {word} concentric transition"))
    } else {
        (g.warn_taper_ecc, "an eccentric transition".to_string())
    };
    if inc > lim + 1e-9 {
        return vec![format!(
            "VERIFY: the cone's included angle is {inc:.1} deg - past the {} deg the duct construction standard gives for {what}; lengthen the cone if the system allows",
            fmt_g(lim)
        )];
    }
    vec![]
}

fn assemble(item: &Item, std: &Standards, mut spec: Spec, pattern: &str) -> Res<PatternResult> {
    let fit = fit_of(item);
    let rb = rb_std(std);
    spec.attach = num(fit.get("attach"), "fit_params.attach", Some(rb.attach_allow))?.unwrap_or(rb.attach_allow);
    if spec.attach < 0.0 {
        return Err(format!("fit_params.attach {} is below 0 - type the flange in inches (0 = a branch cut to the line)", fmt_g(spec.attach)));
    }
    let mut solved = solve(&mut spec, std)?;
    let g = ck(std);
    let seam_key = if truthy(item.get("seam")) { py_str(&item["seam"]) } else { "grooved".into() };
    let seam = std.seam(&seam_key)?;
    let sa = seam.get("allow_a").and_then(Value::as_f64).unwrap_or(0.0);
    let sb = seam.get("allow_b").and_then(Value::as_f64).unwrap_or(0.0);
    let (ea_key, ea) = end_allow(std, item, "end_a")?;
    let (eb_key, eb) = end_allow(std, item, "end_b")?;
    let be_val = if truthy(fit.get("branch_end")) { fit["branch_end"].clone() } else { Value::from("raw") };
    let be_key = py_str(&be_val);
    let jk = if truthy(fit.get("join_end")) { py_str(&fit["join_end"]) } else { "raw".into() };
    let (be, jn) = match (std.end(&be_key), std.end(&jk)) {
        (Ok(b), Ok(j)) => (b.get("allow").and_then(Value::as_f64).unwrap_or(0.0), j.get("allow").and_then(Value::as_f64).unwrap_or(0.0)),
        _ => return Err(format!("branch_end / join_end {} is not an end class in the shop standards", py_repr(&be_val))),
    };
    let mut blanks = Vec::new();
    let mut notes = Vec::new();
    let mut warns = Vec::new();
    let label = spec.label.clone();
    let mut main_err = 0.0f64;
    if spec.body {
        let (b, e) = build_main(&spec, &solved, std, &g, sa, sb, ea, eb)?;
        blanks.push(b);
        main_err = e;
    }
    for sol in solved.sols.iter_mut() {
        let (bl, nt) = tap_blanks(sol, std, &g, &rb, sa, sb, be, jn, spec.attach)?;
        blanks.extend(bl);
        notes.extend(nt);
    }
    let cone = &solved.cone;
    let seam_label = seam.get("label").and_then(Value::as_str).map_or(seam_key.clone(), str::to_string);
    if spec.reducer {
        let el = elements_every(cone, 30.0);
        let d_ = spec.r0 - spec.r1;
        if spec.ecc == 0.0 {
            let slant = py_hypot(spec.l, d_);
            let rp = spec.r0 * slant / d_.abs();
            let rq = spec.r1 * slant / d_.abs();
            let sector = 360.0 * spec.r0 / rp;
            notes.insert(
                0,
                format!(
                    "{label}: {} (end A) to {} (end B), {} long, concentric - radial line: slant {slant:.4}\", pattern radii {rp:.4}\" / {rq:.4}\", sector {sector:.3} deg.",
                    inch(spec.d_a),
                    inch(spec.d_b),
                    inch(spec.l)
                ),
            );
        } else {
            notes.insert(
                0,
                format!(
                    "{label}: {} (end A) to {} (end B), {} long, eccentric - the small end shifted {}\" toward the flat side; elements every 30 deg from the flat side: {}\".",
                    inch(spec.d_a),
                    inch(spec.d_b),
                    inch(spec.l),
                    fmt_g(spec.ecc_in),
                    el.iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join(" ")
                ),
            );
        }
        notes.push(format!(
            "Seam {seam_label} ({}/{}) at {:.1} deg round from the flat side, clear of every hole; ends {ea_key} / {eb_key}, branch end {be_key}.",
            fmt_g(sa),
            fmt_g(sb),
            degrees(solved.seam)
        ));
        warns.extend(taper_warnings(&spec, &g));
        warns.insert(
            0,
            format!(
                "FIRST ARTICLE: no reference cut part exists for {}. The cone is developed exactly (radial line, or the oblique cone by triangulation), the saddles are the exact intersection of each branch with the cone (hole = the saddle walked into the developed cone), and the {} swedged-out attach flange, the 2\" straights, the grooved seam and the gap2.cone_branches lands are the round tee's / verify-flagged - nothing here is measured.",
                label.to_lowercase(),
                inch(spec.attach)
            ),
        );
        if solved.sols.iter().any(|s| matches!(s.geo, Geo::Shoe { .. })) {
            warns.push("VERIFY: the shoe is the round-main boot (the 3\" lead over 4\" rise) carried to a cone; on a sloping cone the shoe's side gussets are planar but its base is not square to the cone - cut and fit one first.".into());
        }
        if solved.sols.iter().any(|s| matches!(s.geo, Geo::Mitre { .. })) {
            warns.push("VERIFY: the mitred tap is a two-piece cylinder turning once at the bisecting mitre plane; the two mitre edges are the same ellipse and the join allowance is the join_end class (raw by default).".into());
        }
    } else {
        notes.insert(
            0,
            format!(
                "{label}: {} cone base on the main's axis tapering to the {} collar over {} (from the main's axis), on a {} main{}.",
                inch(spec.d_big),
                inch(spec.d_s),
                inch(solved.sols[0].lb()),
                inch(spec.d_a),
                if spec.body { format!(" x {}", inch(spec.l)) } else { String::new() }
            ),
        );
        warns.insert(
            0,
            format!(
                "FIRST ARTICLE: no reference cut part exists for a {}. The cone is a ruled frustum cut exactly by the main cylinder (hole = the saddle on the main's own girth); the {} swedged-out flange and the 2\" straights are the round tee's - verify-flagged. The cone base is taken on the main's axis (assumed - see the open question).",
                label.to_lowercase(),
                inch(spec.attach)
            ),
        );
        if spec.plate {
            let w = spec.d_s + 2.0 * g.plate_margin;
            let mut plate = Blank::new("PLATE", cw_path(&[(0.0, 0.0), (0.0, w), (w, w), (w, 0.0)])?);
            plate.set("role", "plate");
            plate.holes = vec![circle(w / 2.0, w / 2.0, spec.d_s / 2.0)];
            blanks.push(plate);
            notes.push(format!(
                "PLATE: flat plate {w:.3}\" square with the {} collar opening, {} of plate round it (assumed construction - see the open question).",
                inch(spec.d_s),
                inch(g.plate_margin)
            ));
            let pts: Vec<P2> = solved.sols[0].hole3.iter().map(|p| (p.0, p.1)).collect();
            let mut marker = Blank::new("TRUNK HOLE (CONE)", hole_from(&pts, g.dev_tol)?);
            marker.set("piece", "TRUNK_HOLE");
            marker.set("role", "hole_for_parent");
            blanks.push(marker);
        }
    }
    let max_err = solved.sols.iter().map(|s| s.err).fold(0.0f64.max(main_err), f64::max);
    if let Some(nd) = nondevelopable_note(max_err, &label, 0.005) {
        warns.push(format!("VERIFY: {nd}"));
    }
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = label;
    Ok(res)
}

/// A round reducer carrying 1 to 4 branches cut into the cone itself.
pub fn build_reducer_tap(item: &Item, std: &Standards) -> Res<PatternResult> {
    let spec = parse_reducer_tap(item, std)?;
    assemble(item, std, spec, "reducer_tap")
}

/// A round main with a conical (bellmouth) branch: tee, cross or the saddle and its
/// plate.
pub fn build_conical_tee(item: &Item, std: &Standards) -> Res<PatternResult> {
    let spec = parse_conical_tee(item, std)?;
    assemble(item, std, spec, "conical_tee")
}

// ---------------------------------------------------------------------------------
// the 3D picture
// ---------------------------------------------------------------------------------

/// The cone main and every branch (round, mitred, or the shoe with its collar), from the
/// same solve the blanks are cut from.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Result<crate::mesh3d::Mesh3D, String>> {
    if !matches!(typ, "reducer_tap" | "conical_tee") {
        return None;
    }
    Some((|| {
        use crate::mesh3d::{B, KIND_TRUE, f};
        let mut spec = if typ == "reducer_tap" { parse_reducer_tap(item, std)? } else { parse_conical_tee(item, std)? };
        let fit = fit_of(item);
        let rb = rb_std(std);
        spec.attach = num(fit.get("attach"), "fit_params.attach", Some(rb.attach_allow))?.unwrap_or(rb.attach_allow);
        let sv = solve(&mut spec, std)?;
        let mut bld = B::default();
        let (_, rul) = sv.cone.rulings();
        for i in 0..rul.len() {
            let (a, b) = (rul[i], rul[(i + 1) % rul.len()]);
            bld.add_quad(a.0, b.0, b.1, a.1, "MAIN");
        }
        for sol in &sv.sols {
            let k = sol.tp.n;
            match &sol.geo {
                Geo::Round { x, q, .. } => {
                    for i in 0..x.len() - 1 {
                        bld.add_quad(x[i], x[i + 1], q[i + 1], q[i], &format!("BRANCH-{k}"));
                    }
                }
                Geo::Mitre { x, y, z, .. } => {
                    for i in 0..x.len() - 1 {
                        bld.add_quad(x[i], x[i + 1], y[i + 1], y[i], &format!("BRANCH-{k}A"));
                        bld.add_quad(y[i], y[i + 1], z[i + 1], z[i], &format!("BRANCH-{k}B"));
                    }
                }
                Geo::Shoe { rul, s, .. } => {
                    for i in 0..rul.len() - 1 {
                        let (a, b) = (rul[i], rul[i + 1]);
                        bld.add_quad(a.0, b.0, b.1, a.1, &format!("SHOE-{k}"));
                    }
                    let top: Vec<P3> = rul.iter().map(|r| r.1).collect();
                    let d = sol.fr.d;
                    for i in 0..top.len() - 1 {
                        bld.add_quad(top[i], top[i + 1], add(top[i + 1], mul(d, *s)), add(top[i], mul(d, *s)), &format!("COLLAR-{k}"));
                    }
                }
            }
        }
        Ok(bld.mesh(typ, KIND_TRUE, vec![("branches", serde_json::json!(sv.sols.len())), ("seam_deg", f(degrees(sv.seam)))]))
    })()
    .map_err(|e: String| format!("{}: {e}", error_class(&e))))
}

/// The Python's error class for a refusal's words (the station and room refusals are
/// TapOffConeError, the crowded ones BranchOverlapError).
fn error_class(m: &str) -> &'static str {
    const OFF: [&str; 5] = ["cone - type a station", "along the main and its flange needs", "it would run onto the main's end", "main is too short for it", "runs off the cone - its saddle"];
    const OVER: [&str; 3] = ["leave no room for the seam", "overlap: their saddle holes", "collide above the cone"];
    if OFF.iter().any(|k| m.contains(k)) {
        "TapOffConeError"
    } else if OVER.iter().any(|k| m.contains(k)) {
        "BranchOverlapError"
    } else {
        "ConeBranchError"
    }
}
