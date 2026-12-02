//! The rectangular cheek-and-wrapper families of the second batch: two flat cheeks cut to
//! the fitting's plan outline plus wrappers bent round every edge that is not an
//! opening (`cheek_core` walks them); this module is each fitting's plan geometry.
//!
//! rect_y_branch (trunk to two flared legs, mitred or radiused), rect_three_way (three
//! legs, the centre one straight on), rect_pants (two legs that bend away on concentric
//! radii, opposed or twin), reducing_elbow (the drop-cheek elbow or the square-throat
//! elbow under its own name), radius_tee (a bullhead tee with radiused throats),
//! sq_elbow_angled_back (the heel corner chamfered), radius_elbow_angled_front (end B
//! cut at an angle), radius_elbow_adj_back (its own heel radius), octagonal_elbow (a
//! heel of flat facets), offset_tee_rect (a bullhead tee whose branch jogs sideways),
//! radius_transition (curved side walls in plan).

use super::cheek_core::{self as k, Edge, Geo, Res, SegDef, XY, arc, dist, fillet, line_isect, seg, v_add, v_mul, v_sub, v_unit};
use crate::blank::{PatternResult, shop_inches};
use crate::job::{Item, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::tee_bullhead::{C, EndP};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards};
use serde_json::Value;

const FIRST_ARTICLE: &str = "FIRST ARTICLE / VERIFY: no {what} has been cut on this machine. The sizes are book geometry (checked here against the construction); the corner, connector-end and break-notch profiles are carried over from the measured square-elbow / bullhead family and have never been cut on this shape. Unproven: {unproven}. Cut ONE, fold it dry and measure every opening and break before a production run.";

const CURVE_ARM: &str = "a corner that meets a curved wall is cut with its arm measured along the curve";

/// `gap2.rect_cheek.*` with its defaults.
struct Cfg {
    facet_turn_deg: f64,
    chamfer_angle_deg: f64,
    max_end_angle_deg: f64,
    min_leg_angle_deg: f64,
    max_leg_angle_deg: f64,
    max_pants_angle_deg: f64,
}

fn cfg(std: &Standards) -> Cfg {
    let blk = std.block("gap2").get("rect_cheek").and_then(Value::as_object).cloned().unwrap_or_default();
    let get = |k: &str, d: f64| match blk.get(k) {
        None | Some(Value::Null) => d,
        Some(Value::String(s)) if s.is_empty() => d,
        Some(v) => super::rect_transitions::py_float(v).unwrap_or(d),
    };
    Cfg {
        facet_turn_deg: get("facet_turn_deg", 45.0),
        chamfer_angle_deg: get("chamfer_angle_deg", 45.0),
        max_end_angle_deg: get("max_end_angle_deg", 60.0),
        min_leg_angle_deg: get("min_leg_angle_deg", 5.0),
        max_leg_angle_deg: get("max_leg_angle_deg", 80.0),
        max_pants_angle_deg: get("max_pants_angle_deg", 90.0),
    }
}

// ---------------------------------------------------------------------------------
// reading the item
// ---------------------------------------------------------------------------------

/// A shop fraction: "20-1/2", "20 1/2", "1/2", "-3".
fn shop_frac(t: &str) -> Option<f64> {
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let digits = |s: &str| -> Option<(f64, usize)> {
        let n = s.chars().take_while(char::is_ascii_digit).count();
        (n > 0).then(|| (s[..n].parse::<f64>().ok().unwrap(), n))
    };
    let (whole, n) = digits(rest)?;
    let rest = &rest[n..];
    let sign = if neg { -1.0 } else { 1.0 };
    if rest.is_empty() {
        return Some(sign * whole);
    }
    if let Some(r) = rest.strip_prefix('/') {
        let (den, m) = digits(r)?;
        return (m == r.len()).then(|| sign * whole / den);
    }
    let sep = rest.chars().take_while(|c| c.is_whitespace() || *c == '-').count();
    if sep == 0 {
        return None;
    }
    let r = &rest[rest.char_indices().nth(sep).map_or(rest.len(), |(i, _)| i)..];
    let (num, m) = digits(r)?;
    let r = r[m..].strip_prefix('/')?;
    let (den, m2) = digits(r)?;
    (m2 == r.len()).then(|| sign * (whole + num / den))
}

/// A number read the way this family reads it (a boolean is not one).
fn as_float(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim().replace('"', "");
            super::rect_transitions::py_float(&Value::String(t.clone())).or_else(|| shop_frac(&t))
        }
        _ => None,
    }
}

/// What the item gives, read from `fit_params` then the item, refused by name.
struct In<'a> {
    item: &'a Item,
    fit: Obj,
}

#[derive(Clone, Copy, Default)]
struct N {
    default: Option<f64>,
    positive: bool,
    nonneg: bool,
    lo: Option<f64>,
    hi: Option<f64>,
}

const POS: N = N { default: None, positive: true, nonneg: false, lo: None, hi: None };
const NONNEG0: N = N { default: Some(0.0), positive: false, nonneg: true, lo: None, hi: None };

fn dflt(d: f64) -> N {
    N { default: Some(d), ..N::default() }
}

fn given(v: &Value) -> bool {
    !v.is_null() && v != &Value::String(String::new())
}

impl<'a> In<'a> {
    fn new(item: &'a Item) -> Self {
        Self { item, fit: item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default() }
    }
    fn get(&self, keys: &[&str]) -> Option<&Value> {
        for k in keys {
            if let Some(v) = self.fit.get(*k).filter(|v| given(v)) {
                return Some(v);
            }
            if let Some(v) = self.item.get(*k).filter(|v| given(v)) {
                return Some(v);
            }
        }
        None
    }
    fn has(&self, keys: &[&str]) -> bool {
        self.get(keys).is_some()
    }
    fn num(&self, keys: &[&str], label: &str, o: N) -> Res<f64> {
        let Some(raw) = self.get(keys) else {
            return o.default.ok_or_else(|| {
                let unit = if label.contains("angle") { "degrees" } else { "inches" };
                format!("no {label} was given - type the {label} (in {unit}) on the fitting")
            });
        };
        let v = as_float(raw).filter(|v| v.is_finite()).ok_or_else(|| format!("{label} {} is not a size - type it in inches (20, 20.5 or 20-1/2)", py_repr(raw)))?;
        if o.positive && v <= 0.0 {
            return Err(format!("{label} {} must be more than 0 - type a positive {label}", shop_inches(v)));
        }
        if o.nonneg && v < 0.0 {
            return Err(format!("{label} {} cannot be negative - type it as 0 or more", shop_inches(v)));
        }
        if let Some(lo) = o.lo.filter(|&lo| v < lo - 1e-12) {
            return Err(format!("{label} {} is under the {} minimum - type {} or more", fmt_g(v), fmt_g(lo), fmt_g(lo)));
        }
        if let Some(hi) = o.hi.filter(|&hi| v > hi + 1e-12) {
            return Err(format!("{label} {} is over the {} maximum - type {} or less", fmt_g(v), fmt_g(hi), fmt_g(hi)));
        }
        Ok(v)
    }
    fn text(&self, keys: &[&str], default: &str) -> String {
        self.get(keys).map_or_else(|| default.to_string(), |v| py_str(v).trim().to_lowercase())
    }
}

fn depth_width(inp: &In) -> Res<(f64, f64)> {
    Ok((inp.num(&["width", "trunk_w"], "width", POS)?, inp.num(&["depth"], "depth", POS)?))
}

fn ctx<'s>(std: &'s Standards, item: &Item) -> Res<C<'s>> {
    let sk = super::rect_transitions::word_or(item.get("seam"), "pittsburgh");
    if !std.block("seams").contains_key(&sk) {
        return Err(format!("seam {} is not in the shop standards", py_repr(&Value::String(sk))));
    }
    crate::patterns::tee_bullhead::ctx(std, &sk)
}

fn truthy(v: Option<&Value>) -> bool {
    crate::standards::truthy(v)
}

/// The end of side `which` (a side that names none takes `fallback`'s).
fn end<'s>(std: &'s Standards, c: &C, item: &Item, which: &str, what: &str, fallback: Option<&str>) -> Res<EndP<'s>> {
    let fit = item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let pick = |w: &str| -> (Option<Value>, Option<Value>) {
        let kk = format!("end_{w}");
        let k = if truthy(item.get(&kk)) { item.get(&kk).cloned() } else { fit.get(&kk).cloned() };
        let fk = format!("end_{w}_flange");
        let f = match item.get(&fk) {
            Some(v) if given(v) => Some(v.clone()),
            _ => fit.get(&fk).cloned(),
        };
        (k, f)
    };
    let (mut kv, mut f) = pick(which);
    if !truthy(kv.as_ref())
        && let Some(fb) = fallback
    {
        (kv, f) = pick(fb);
    }
    let key = if truthy(kv.as_ref()) { py_str(kv.as_ref().unwrap()) } else { "s_and_drive".into() };
    k::make_end(std, &key, f.as_ref(), c, what)
}

fn branch_end<'s>(std: &'s Standards, c: &C, item: &Item) -> Res<EndP<'s>> {
    let fit = item.get("fit_params").and_then(Value::as_object).cloned().unwrap_or_default();
    let key = [fit.get("branch_end"), item.get("branch_end")].into_iter().find(|v| truthy(*v)).flatten().map_or_else(|| "s_and_drive".into(), py_str);
    let fl = match fit.get("branch_flange") {
        Some(v) if given(v) => Some(v.clone()),
        _ => item.get("branch_flange").cloned(),
    };
    k::make_end(std, &key, fl.as_ref(), c, "branch connector")
}

thread_local! {
    /// Set while a mesh draws the fitting at its design size (the item as typed): only a
    /// cut takes the connector inset off.
    static DESIGN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A design length that runs to a connector plane -> the net length.
fn net(std: &Standards, ep: &EndP, v: f64, field: &str) -> Res<f64> {
    if DESIGN.with(|d| d.get()) {
        return Ok(v);
    }
    let ins = std.end(&ep.key).ok().and_then(|e| e.get("design_inset")).filter(|v| truthy(Some(v))).and_then(super::rect_transitions::py_float).unwrap_or(0.0);
    if ins <= 0.0 {
        return Ok(v);
    }
    if v - ins <= 1e-9 {
        return Err(format!(
            "{field} {} is too short for its connector - the connector design inset takes {} off it, so it must be more than {}",
            shop_inches(v),
            shop_inches(ins),
            shop_inches(ins)
        ));
    }
    Ok(v - ins)
}

/// A plan outline built vertex by vertex (counter-clockwise).
#[derive(Default)]
struct Poly<'s> {
    v: Vec<XY>,
    s: Vec<SegDef<'s>>,
    label: Vec<Option<String>>,
    r: Vec<f64>,
    n: Vec<String>,
}

impl<'s> Poly<'s> {
    fn open(&mut self, p: XY, end: &EndP<'s>, label: &str) {
        self.v.push(p);
        self.s.push(SegDef::Open { end: end.clone(), label: label.into() });
        self.label.push(None);
        self.r.push(0.0);
        self.n.push(label.into());
    }
    fn wall(&mut self, p: XY, name: &str, r: f64, label: &str, at: &str) {
        self.v.push(p);
        self.s.push(SegDef::Wall { wall: name.into() });
        self.label.push((!label.is_empty()).then(|| label.to_string()));
        self.r.push(r);
        self.n.push(if at.is_empty() { name.into() } else { at.into() });
    }
    fn edges(&self) -> Res<Vec<Edge<'s>>> {
        let mut edges = k::poly_edges(&self.v, &self.s, &self.r, &self.n)?;
        let key = |p: XY| (crate::nest::py_round(p.0, 9), crate::nest::py_round(p.1, 9));
        let by: Vec<((f64, f64), String)> = self.label.iter().enumerate().filter_map(|(i, l)| l.clone().map(|l| (key(self.v[i]), l))).collect();
        for e in &mut edges {
            if !e.is_open() && !e.arc
                && let Some((_, lab)) = by.iter().rev().find(|(kk, _)| *kk == key(e.p0))
            {
                e.label = lab.clone();
            }
        }
        Ok(edges)
    }
}

fn first_article(what: &str, unproven: &str) -> String {
    FIRST_ARTICLE.replace("{what}", what).replace("{unproven}", unproven)
}

// ---------------------------------------------------------------------------------
// the turn frame
// ---------------------------------------------------------------------------------

struct Turn {
    a: XY,
    b: XY,
    c: XY,
    d: XY,
    e: XY,
    f: XY,
    ub: XY,
}

fn vv(p: XY, terms: &[(f64, XY)]) -> XY {
    let (mut x, mut y) = p;
    for &(kk, v) in terms {
        x += kk * v.0;
        y += kk * v.1;
    }
    (x, y)
}

/// A..F of the square throat & heel elbow, any angle.
fn turn_points(ab: f64, bc: f64, cd: f64, de: f64, angle: f64) -> Turn {
    let (ub, nb) = if (angle - 90.0).abs() < 1e-9 {
        ((1.0, 0.0), (0.0, -1.0))
    } else {
        let th = angle.to_radians();
        ((th.sin(), th.cos()), (th.cos(), -th.sin()))
    };
    let ua = (0.0, 1.0);
    let a = (0.0, 0.0);
    let b = (ab, 0.0);
    let c = vv(b, &[(bc, ua)]);
    let d = vv(c, &[(cd, ub)]);
    let e = vv(d, &[(de, (-nb.0, -nb.1))]);
    let f = if (angle - 90.0).abs() < 1e-9 { (0.0, bc + de) } else { vv(e, &[(-e.0 / ub.0, ub)]) };
    Turn { a, b, c, d, e, f, ub }
}

fn sin_cot(theta: f64) -> (f64, f64) {
    if (theta - 90.0).abs() < 1e-9 {
        return (1.0, 0.0);
    }
    let t = theta.to_radians();
    (t.sin(), t.cos() / t.sin())
}

fn closes(p: &Turn, ab: f64, de: f64, theta: f64) -> Res<()> {
    let fa = p.f.1;
    let fe = dist(p.f, p.e);
    if fa <= 1e-6 || fe <= 1e-6 || p.e.0 <= 1e-6 {
        return Err(format!(
            "at {} deg a {} opening A cannot turn into a {} opening B - the heel walls do not meet; turn the elbow further, lengthen the throat legs or bring the two widths closer",
            fmt_g(theta),
            shop_inches(ab),
            shop_inches(de)
        ));
    }
    Ok(())
}

fn geo<'s>(pattern: &str, kind: &str, edges: Vec<Edge<'s>>, depth: f64, c: C<'s>, notes: Vec<String>, why: &str, reverse: &[&str]) -> Geo<'s> {
    Geo {
        pattern: pattern.into(),
        kind: kind.into(),
        edges,
        depth,
        c,
        symmetric: None,
        notes,
        warnings: Vec::new(),
        why: why.into(),
        reverse_runs: reverse.iter().map(|s| s.to_string()).collect(),
    }
}

// ---------------------------------------------------------------------------------
// the four elbows
// ---------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Chamfer,
    Octagonal,
    Angled,
    Radius,
}

fn elbow_geo<'s>(item: &Item, std: &'s Standards, slug: &str, label: &str, mode: Mode) -> Res<Geo<'s>> {
    let inp = In::new(item);
    let cf = cfg(std);
    let c = ctx(std, item)?;
    let (ab, d) = depth_width(&inp)?;
    let de = inp.num(&["upper_width", "width_b"], "width at side B", N { default: Some(ab), ..POS })?;
    let theta = inp.num(&["angle_deg", "angle"], "turn angle", N { default: Some(90.0), lo: Some(15.0), hi: Some(90.0), ..N::default() })?;
    let ea = end(std, &c, item, "a", "side A connector", None)?;
    let eb = end(std, &c, item, "b", "side B connector", None)?;
    let mut notes = Vec::new();
    let mut heel_r = 0.0;
    let mut rt = 0.0;
    let mut skew_b = 0.0;
    let p = if mode == Mode::Chamfer {
        let bc = inp.num(&["throat_vertical"], "throat leg A", POS)?;
        let cd = inp.num(&["throat_horizontal"], "throat leg B", POS)?;
        let p = turn_points(ab, bc, cd, de, theta);
        closes(&p, ab, de, theta)?;
        p
    } else {
        rt = inp.num(&["throat", "throat_radius"], "throat radius", NONNEG0)?;
        let heel_default = rt + if (ab - de).abs() < 1e-9 { ab } else { ab.min(de) };
        let rh = inp.num(&["heel_radius"], "heel radius", N { default: Some(heel_default), ..POS })?;
        let mut sa = inp.num(&["throat_leg", "throat_leg_a"], "throat leg", NONNEG0)?;
        let mut sb = inp.num(&["throat_leg_b"], "throat leg B", N { default: Some(sa), nonneg: true, ..N::default() })?;
        if sa > 0.0 {
            sa = net(std, &ea, sa, "throat leg")?;
        }
        if sb > 0.0 {
            sb = net(std, &eb, sb, "throat leg B")?;
        }
        let (s, ct) = sin_cot(theta);
        let half = (theta.to_radians() / 2.0).tan();
        let th = rh * half;
        let mut bc = th + sa - de / s + ab * ct;
        let mut cd = th + sb - ab / s + de * ct;
        let tl_t = rt * half;
        if bc < -1e-9 || cd < -1e-9 {
            let need = (de / s - ab * ct - sa).max(ab / s - de * ct - sb) / half;
            return Err(format!(
                "the {} heel radius is too small for a {} to {} elbow turning {} deg - the throat leg would come out negative; use a heel radius of at least {}, or add a straight throat leg",
                shop_inches(rh),
                shop_inches(ab),
                shop_inches(de),
                fmt_g(theta),
                shop_inches(need)
            ));
        }
        if rt > 0.0 && (bc < tl_t - 1e-9 || cd < tl_t - 1e-9) {
            return Err(format!(
                "the {} throat radius needs {} of throat leg on each side but the {} heel radius leaves {} - use a smaller throat radius, a larger heel radius or add a straight throat leg",
                shop_inches(rt),
                shop_inches(tl_t),
                shop_inches(rh),
                shop_inches(bc.min(cd).max(0.0))
            ));
        }
        bc = bc.max(0.0);
        cd = cd.max(0.0);
        let p = turn_points(ab, bc, cd, de, theta);
        closes(&p, ab, de, theta)?;
        heel_r = rh;
        p
    };
    let mut e = p.e;
    if mode == Mode::Angled {
        let beta = inp.num(&["end_angle_deg"], "end angle", N { lo: Some(-cf.max_end_angle_deg), hi: Some(cf.max_end_angle_deg), ..N::default() })?;
        skew_b = beta;
        e = v_add(e, v_mul(p.ub, de * beta.to_radians().tan()));
    }
    let (f, a) = (p.f, p.a);
    let heel_vs: Vec<XY>;
    let mut notes_extra = String::new();
    match mode {
        Mode::Chamfer => {
            let ca = inp.num(&["chamfer"], "chamfer (inches along the heel)", POS)?;
            let cb = if inp.has(&["chamfer_b"]) {
                inp.num(&["chamfer_b"], "chamfer along heel B", POS)?
            } else {
                let alpha = inp.num(&["chamfer_angle_deg"], "chamfer angle", N { default: Some(cf.chamfer_angle_deg), lo: Some(5.0), hi: Some(85.0), ..N::default() })?;
                let beta_in = 180.0 - theta;
                let den = (beta_in + alpha).to_radians().sin();
                if den <= 1e-9 {
                    return Err(format!(
                        "a {} deg chamfer cannot be cut across a heel corner of {} deg - lower the chamfer angle or give the chamfer along both heel legs",
                        fmt_g(alpha),
                        fmt_g(beta_in)
                    ));
                }
                ca * alpha.to_radians().sin() / den
            };
            let (fa, fe) = (dist(f, a), dist(f, e));
            if ca >= fa - 1e-9 || cb >= fe - 1e-9 {
                return Err(format!(
                    "the chamfer ({} along heel A, {} along heel B) is as long as the heel legs ({}, {}) - use a smaller chamfer",
                    shop_inches(ca),
                    shop_inches(cb),
                    shop_inches(fa),
                    shop_inches(fe)
                ));
            }
            let (ue, ua) = (v_unit(v_sub(e, f))?, v_unit(v_sub(a, f))?);
            let (f2, f1) = (v_add(f, v_mul(ue, cb)), v_add(f, v_mul(ua, ca)));
            heel_vs = vec![f2, f1];
            notes_extra = format!(
                "heel corner chamfered {} x {} (line {}); the heel wrapper breaks at both chamfer corners",
                shop_inches(ca),
                shop_inches(cb),
                shop_inches(dist(f1, f2))
            );
        }
        Mode::Octagonal => {
            let n_default = (((theta / cf.facet_turn_deg).round_ties_even() as i64) - 1).max(1) as f64;
            let n = inp.num(&["facets"], "number of facets", N { default: Some(n_default), lo: Some(1.0), hi: Some(24.0), ..N::default() })?;
            if (n - n.round_ties_even()).abs() > 1e-9 {
                return Err(format!("number of facets {} must be a whole number - type 1 or more", fmt_g(n)));
            }
            let n = n.round_ties_even() as usize;
            let (_ti, _to, cc, a0, a1, tl) = fillet(e, f, a, heel_r)?;
            let phi = (a1 - a0) / (n + 1) as f64;
            let rv = heel_r / (phi.abs() / 2.0).to_radians().cos();
            heel_vs = (0..=n).map(|kk| {
                let t = (a0 + (kk as f64 + 0.5) * phi).to_radians();
                (cc.0 + rv * t.cos(), cc.1 + rv * t.sin())
            }).collect();
            if tl > dist(f, a) + 1e-9 || tl > dist(f, e) + 1e-9 {
                return Err(format!(
                    "the {} heel radius needs {} of heel wall each side of the heel corner but the heel legs are {} and {} - use a smaller heel radius",
                    shop_inches(heel_r),
                    shop_inches(tl),
                    shop_inches(dist(f, a)),
                    shop_inches(dist(f, e))
                ));
            }
            notes_extra = format!("heel of {n} flat facet{} ({} deg per turn) about a {} heel radius", if n > 1 { "s" } else { "" }, fmt_g(phi.abs()), shop_inches(heel_r));
        }
        _ => heel_vs = vec![f],
    }
    let mut poly = Poly::default();
    poly.open(p.a, &ea, "opening A");
    poly.wall(p.b, "THRT", 0.0, "", "throat leg A");
    poly.wall(p.c, "THRT", rt, "", "throat corner");
    poly.open(p.d, &eb, "opening B");
    poly.wall(e, "HEEL", 0.0, "", "heel corner");
    let one = heel_vs.len() == 1;
    for (kk, hv) in heel_vs.iter().enumerate() {
        let arc_here = matches!(mode, Mode::Radius | Mode::Angled) && heel_r > 0.0;
        let at = if one { "heel corner".to_string() } else { format!("heel corner {}", kk + 1) };
        poly.wall(*hv, "HEEL", if arc_here { heel_r } else { 0.0 }, "", &at);
    }
    let edges = poly.edges()?;
    let why = "lengthen the throat legs, turn the elbow further or use smaller radii / chamfers";
    let what = match mode {
        Mode::Chamfer => format!("Square-throat elbow {} x {} with the heel corner chamfered", fmt_g(ab), fmt_g(d)),
        Mode::Octagonal => format!("Octagonal elbow {} x {}", fmt_g(ab), fmt_g(d)),
        Mode::Angled => format!("Radius elbow {} x {} with end B cut {} deg off square", fmt_g(ab), fmt_g(d), fmt_g(skew_b)),
        Mode::Radius => format!("Radius elbow {} x {} with its own heel radius", fmt_g(ab), fmt_g(d)),
    };
    notes.push(format!(
        "{label}: {what}, turn {} deg{}{}.",
        fmt_g(theta),
        if rt > 0.0 { format!(", throat radius {}", shop_inches(rt)) } else { ", square throat".into() },
        if matches!(mode, Mode::Radius | Mode::Angled) { format!(", heel radius {}", shop_inches(heel_r)) } else { String::new() }
    ));
    if matches!(mode, Mode::Chamfer | Mode::Octagonal) {
        notes.push(notes_extra);
    }
    let unproven = match mode {
        Mode::Chamfer => "the break notches at the two chamfer corners (the heel wrapper takes two extra breaks)".to_string(),
        Mode::Octagonal => "the facet break notches on the heel wrapper and the corner cut between facets".to_string(),
        Mode::Angled => format!("the connector band on the slanted end - the wrapper strip ends are cut square across the strip and the cheek band stands square to the slanted face; {CURVE_ARM}"),
        Mode::Radius => format!("the heel radius that is not throat + width (the two arcs are no longer concentric, so the cheek is not an annular sector); {CURVE_ARM}"),
    };
    let mut g = geo(slug, label, edges, d, c, notes, why, &["HEEL"]);
    g.warnings.push(first_article(&label.to_lowercase(), &unproven));
    Ok(g)
}

// ---------------------------------------------------------------------------------
// Y / three-way: legs flared off the trunk
// ---------------------------------------------------------------------------------

fn flare_geo<'s>(item: &Item, std: &'s Standards, slug: &str, label: &str, three: bool) -> Res<Geo<'s>> {
    let inp = In::new(item);
    let cf = cfg(std);
    let c = ctx(std, item)?;
    let (w, d) = depth_width(&inp)?;
    let ea = end(std, &c, item, "a", "trunk connector", None)?;
    let e_left = end(std, &c, item, "b", "left leg connector", None)?;
    let (e_cent, e_right) = if three {
        (Some(end(std, &c, item, "c", "centre leg connector", Some("b"))?), end(std, &c, item, "d", "right leg connector", Some("b"))?)
    } else {
        (None, end(std, &c, item, "c", "right leg connector", Some("b"))?)
    };
    let cons = inp.text(&["construction"], "mitred");
    if cons != "mitred" && cons != "radius" {
        return Err(format!("construction {} is not one the shop cuts - choose mitred or radius", py_repr(&Value::String(cons))));
    }
    let (mut rt, mut rh) = (0.0, 0.0);
    if cons == "radius" {
        rt = inp.num(&["throat_radius", "throat"], "throat radius", POS)?;
        rh = inp.num(&["heel_radius"], "heel radius", NONNEG0)?;
    }
    let lt = net(std, &ea, inp.num(&["trunk_straight"], "trunk straight", POS)?, "trunk straight")?;
    let wl = inp.num(&["width_left", "w_left"], "left leg width", N { default: Some(w), ..POS })?;
    let wr = inp.num(&["width_right", "w_right"], "right leg width", N { default: Some(w), ..POS })?;
    let leg = N { lo: Some(cf.min_leg_angle_deg), hi: Some(cf.max_leg_angle_deg), ..N::default() };
    let al = inp.num(&["angle_left", "angle"], "left leg angle", leg)?;
    let ar = inp.num(&["angle_right", "angle"], "right leg angle", leg)?;
    let ll = net(std, &e_left, inp.num(&["leg_length_left", "leg_length"], "left leg length", POS)?, "left leg length")?;
    let lr = net(std, &e_right, inp.num(&["leg_length_right", "leg_length"], "right leg length", POS)?, "right leg length")?;
    let ur = (ar.to_radians().sin(), ar.to_radians().cos());
    let ul = (-al.to_radians().sin(), al.to_radians().cos());
    let nlr = (-ur.1, ur.0);
    let nrl = (ul.1, -ul.0);
    let (fr, fl) = ((w / 2.0, lt), (-w / 2.0, lt));
    let rout = v_add(fr, v_mul(ur, lr));
    let rin = v_add(rout, v_mul(nlr, wr));
    let lout = v_add(fl, v_mul(ul, ll));
    let lin = v_add(lout, v_mul(nrl, wl));
    let why = "change the leg widths, angles or lengths so the legs leave the trunk without running into each other";
    let mut poly = Poly::default();
    poly.open((-w / 2.0, 0.0), &ea, "trunk opening");
    poly.wall((w / 2.0, 0.0), "THRT-R", 0.0, "", "trunk right wall");
    poly.wall(fr, "THRT-R", rt, "", "right throat corner");
    poly.open(rout, &e_right, "right leg opening");
    let mut wc = 0.0;
    if !three {
        let Some((tr, tl)) = line_isect(rin, ur, lin, ul) else {
            return Err("the two legs run parallel - give them different angles or use the pants".into());
        };
        let x = v_add(rin, v_mul(ur, tr));
        if tr >= -0.02 || tl >= -0.02 {
            return Err(format!(
                "the legs are too short to reach the crotch - at {} / {} deg and {} / {} wide the crotch sits {} back from the leg openings; lengthen the legs",
                fmt_g(al),
                fmt_g(ar),
                shop_inches(wl),
                shop_inches(wr),
                shop_inches((-tr).max(-tl).max(0.0))
            ));
        }
        poly.wall(rin, "HEEL", 0.0, "", "right leg opening corner");
        poly.wall(x, "HEEL", rh, "", "crotch");
        poly.open(lin, &e_left, "left leg opening");
    } else {
        let e_cent = e_cent.unwrap();
        wc = inp.num(&["width_centre", "width_center", "w_centre"], "centre leg width", POS)?;
        let lc = net(std, &e_cent, inp.num(&["leg_length_centre", "leg_length_center"], "centre leg length", POS)?, "centre leg length")?;
        let yc = lt + lc;
        if ur.0 <= 1e-9 || ul.0 >= -1e-9 {
            return Err("the side legs must lean away from the trunk axis".into());
        }
        let tr = ((wc / 2.0) - rin.0) / ur.0;
        let xr = v_add(rin, v_mul(ur, tr));
        let tl = ((-wc / 2.0) - lin.0) / ul.0;
        let xl = v_add(lin, v_mul(ul, tl));
        if tr >= -0.02 || tl >= -0.02 {
            return Err(format!("the side legs are too short to reach the {} centre leg - lengthen them or narrow the centre leg", shop_inches(wc)));
        }
        if yc <= xr.1.max(xl.1) + 0.02 {
            return Err(format!("the {} centre leg ends before the crotches ({} up the trunk) - lengthen it", shop_inches(lc), shop_inches(xr.1.max(xl.1) - lt)));
        }
        poly.wall(rin, "HEEL-R", 0.0, "", "right leg opening corner");
        poly.wall(xr, "HEEL-R", rh, "", "right crotch");
        poly.open((wc / 2.0, yc), &e_cent, "centre leg opening");
        poly.wall((-wc / 2.0, yc), "HEEL-L", 0.0, "", "centre leg corner");
        poly.wall(xl, "HEEL-L", rh, "", "left crotch");
        poly.open(lin, &e_left, "left leg opening");
    }
    poly.wall(lout, "THRT-L", 0.0, "", "left leg opening corner");
    poly.wall(fl, "THRT-L", rt, "", "left throat corner");
    let edges = poly.edges()?;
    let legs = if three { "three legs" } else { "two legs" };
    let note = format!(
        "{label}: trunk {} x {}, {legs} ({} left at {} deg{}, {} right at {} deg), {cons}{}.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(wl),
        fmt_g(al),
        if three { format!(", {} centre", fmt_g(wc)) } else { String::new() },
        fmt_g(wr),
        fmt_g(ar),
        if cons == "radius" {
            format!(", throat radius {}{}", shop_inches(rt), if rh > 0.0 { format!(", crotch radius {}", shop_inches(rh)) } else { String::new() })
        } else {
            String::new()
        }
    );
    let mut unproven = "the crotch corner and the break notches at the leg bends (measured on elbows, never on a branch)".to_string();
    if cons == "radius" {
        unproven += &format!("; {CURVE_ARM}");
    }
    let mut g = geo(slug, label, edges, d, c, vec![note], why, &[]);
    g.warnings.push(first_article(&label.to_lowercase(), &unproven));
    Ok(g)
}

// ---------------------------------------------------------------------------------
// pants: the legs bend away on concentric radii
// ---------------------------------------------------------------------------------

fn pants_geo<'s>(item: &Item, std: &'s Standards) -> Res<Geo<'s>> {
    let inp = In::new(item);
    let cf = cfg(std);
    let c = ctx(std, item)?;
    let (w, d) = depth_width(&inp)?;
    let (slug, label) = ("rect_pants", "Junction twin bend");
    let ea = end(std, &c, item, "a", "trunk connector", None)?;
    let e_left = end(std, &c, item, "b", "left leg connector", None)?;
    let e_right = end(std, &c, item, "c", "right leg connector", Some("b"))?;
    let bend = inp.text(&["bend"], "opposed");
    if bend != "opposed" && bend != "twin" {
        return Err(format!(
            "bend {} is not one the shop cuts - choose opposed (legs turn away from each other) or twin (both legs turn the same way)",
            py_repr(&Value::String(bend))
        ));
    }
    let phi = inp.num(&["leg_angle", "angle"], "leg angle", N { default: Some(90.0), lo: Some(cf.min_leg_angle_deg), hi: Some(cf.max_pants_angle_deg), ..N::default() })?;
    let rt = inp.num(&["throat_radius", "throat"], "throat radius", NONNEG0)?;
    let ls = net(std, &ea, inp.num(&["trunk_straight"], "trunk straight", POS)?, "trunk straight")?;
    let wa = inp.num(&["width_right", "w_right", "width_inner"], "right leg width", POS)?;
    let wb = inp.num(&["width_left", "w_left", "width_outer"], "left leg width", POS)?;
    let mut sr = inp.num(&["leg_length_right", "leg_length"], "right leg length", NONNEG0)?;
    let mut sl = inp.num(&["leg_length_left", "leg_length"], "left leg length", N { default: Some(sr), nonneg: true, ..N::default() })?;
    if sr > 0.0 {
        sr = net(std, &e_right, sr, "right leg length")?;
    }
    if sl > 0.0 {
        sl = net(std, &e_left, sl, "left leg length")?;
    }
    let g = w - wa - wb;
    if g <= 1e-9 {
        return Err(format!(
            "the two legs ({} and {}) fill the {} trunk - a twin bend needs a divider gap between the legs; narrow them so they add up to less than {}, or use the Y branch for legs that flare out of the trunk",
            shop_inches(wa),
            shop_inches(wb),
            shop_inches(w),
            shop_inches(w)
        ));
    }
    let tn = (phi.to_radians() / 2.0).tan();
    let u = (phi.to_radians().sin(), phi.to_radians().cos());
    let nl = (-u.1, u.0);
    let mut poly = Poly::default();
    if bend == "opposed" {
        let ul = (-u.0, u.1);
        let nrl = (ul.1, -ul.0);
        let tr = (w / 2.0, ls + rt * tn);
        let tl = (-w / 2.0, ls + rt * tn);
        let out_r = v_add(tr, v_mul(u, rt * tn + sr));
        let hr = v_add(out_r, v_mul(nl, wa));
        let kr = (w / 2.0 - wa, tr.1 + wa * tn);
        let out_l = v_add(tl, v_mul(ul, rt * tn + sl));
        let hl = v_add(out_l, v_mul(nrl, wb));
        let kl = (-w / 2.0 + wb, tl.1 + wb * tn);
        let cr = (w / 2.0 - wa, ls);
        let cl = (-w / 2.0 + wb, ls);
        poly.open((-w / 2.0, 0.0), &ea, "trunk opening");
        poly.wall((w / 2.0, 0.0), "THRT-R", 0.0, "", "trunk right wall");
        poly.wall(tr, "THRT-R", rt, "", "right throat corner");
        poly.open(out_r, &e_right, "right leg opening");
        poly.wall(hr, "HEEL", 0.0, "", "right leg heel");
        poly.wall(kr, "HEEL", rt + wa, "", "right heel corner");
        poly.wall(cr, "HEEL", 0.0, "slot floor (right)", "slot corner");
        poly.wall(cl, "HEEL", 0.0, "slot floor", "slot corner");
        poly.wall(kl, "HEEL", rt + wb, "", "left heel corner");
        poly.open(hl, &e_left, "left leg opening");
        poly.wall(out_l, "THRT-L", 0.0, "", "left leg throat");
        poly.wall(tl, "THRT-L", rt, "", "left throat corner");
    } else {
        let (wi, wo) = (wa, wb);
        let t1 = (w / 2.0, ls + rt * tn);
        let out1 = v_add(t1, v_mul(u, rt * tn + sr));
        let h1 = v_add(out1, v_mul(nl, wi));
        let k1 = (w / 2.0 - wi, t1.1 + wi * tn);
        let t2 = (-w / 2.0 + wo, t1.1 + (wi + g) * tn);
        let out2 = v_add(t2, v_mul(u, (rt + wi + g) * tn + sl));
        let h2 = v_add(out2, v_mul(nl, wo));
        let k2 = (-w / 2.0, t1.1 + w * tn);
        let (ca, cb) = ((w / 2.0 - wi, ls), (-w / 2.0 + wo, ls));
        poly.open((-w / 2.0, 0.0), &ea, "trunk opening");
        poly.wall((w / 2.0, 0.0), "THRT-R", 0.0, "", "trunk right wall");
        poly.wall(t1, "THRT-R", rt, "", "inner throat corner");
        poly.open(out1, &e_right, "inner leg opening");
        poly.wall(h1, "HEEL-C", 0.0, "", "inner leg heel");
        poly.wall(k1, "HEEL-C", rt + wi, "", "inner heel corner");
        poly.wall(ca, "HEEL-C", 0.0, "slot floor", "slot corner");
        poly.wall(cb, "HEEL-C", 0.0, "", "slot corner (outer)");
        poly.wall(t2, "HEEL-C", rt + wi + g, "", "outer throat corner");
        poly.open(out2, &e_left, "outer leg opening");
        poly.wall(h2, "HEEL-L", 0.0, "", "outer leg heel");
        poly.wall(k2, "HEEL-L", rt + w, "", "outer heel corner");
    }
    let edges = poly.edges()?;
    let why = "lengthen the trunk straight, narrow the legs (they must leave a gap) or use a smaller throat radius";
    let note = format!(
        "{label}: trunk {} x {} splitting into {} and {} wide legs, {bend} bend of {} deg on a {} throat radius (heel radii concentric), {} between the legs.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(wa),
        fmt_g(wb),
        fmt_g(phi),
        shop_inches(rt),
        shop_inches(g)
    );
    let mut gg = geo(slug, label, edges, d, c, vec![note], why, &[]);
    gg.warnings.push(first_article(&label.to_lowercase(), &format!("the slot floor between the legs and the corner cuts where a wall turns back on itself; the concentric radii; {CURVE_ARM}")));
    Ok(gg)
}

// ---------------------------------------------------------------------------------
// tees with a radius throat or an offset branch
// ---------------------------------------------------------------------------------

fn tee_geo<'s>(item: &Item, std: &'s Standards, slug: &str, label: &str, offset_tee: bool) -> Res<Geo<'s>> {
    let inp = In::new(item);
    let c = ctx(std, item)?;
    let (wt, d) = depth_width(&inp)?;
    let l = inp.num(&["length"], "trunk length", POS)?;
    let wb = inp.num(&["branch_width", "branch_w"], "branch width", POS)?;
    let lb_design = inp.num(&["branch_length"], "branch length", POS)?;
    let ea = end(std, &c, item, "a", "trunk side A connector", None)?;
    let eb = end(std, &c, item, "b", "trunk side B connector", None)?;
    let ebr = branch_end(std, &c, item)?;
    let lb = net(std, &ebr, lb_design, "branch length")?;
    let rt = if !offset_tee || inp.has(&["throat_radius", "throat"]) { inp.num(&["throat_radius", "throat"], "throat radius", NONNEG0)? } else { 0.0 };
    let (pos, jog, lj, s1);
    if offset_tee {
        pos = inp.num(&["branch_position"], "branch position", dflt(0.0))?;
        jog = inp.num(&["branch_offset"], "branch offset (the jog)", N::default())?;
        let mut lj0 = if jog.abs() > 1e-12 { inp.num(&["offset_length"], "offset length", POS)? } else { inp.num(&["offset_length"], "offset length", NONNEG0)? };
        if jog.abs() <= 1e-12 {
            lj0 = 0.0;
        }
        lj = lj0;
        s1 = inp.num(&["branch_straight"], "branch straight (before the jog)", N { default: Some(((lb - lj) / 2.0).max(0.0)), nonneg: true, ..N::default() })?;
        if s1 + lj >= lb - 1e-9 && lj > 0.0 {
            return Err(format!(
                "the branch is {} long but the {} straight and the {} jog use {} of it - lengthen the branch or shorten the jog",
                shop_inches(lb_design),
                shop_inches(s1),
                shop_inches(lj),
                shop_inches(s1 + lj)
            ));
        }
    } else {
        pos = inp.num(&["branch_offset"], "branch offset", dflt(0.0))?;
        (jog, lj, s1) = (0.0, 0.0, 0.0);
    }
    let xb0 = l / 2.0 + pos - wb / 2.0;
    let xb1 = l / 2.0 + pos + wb / 2.0;
    if xb0 <= 1e-9 || xb1 >= l - 1e-9 {
        return Err(format!(
            "the {} branch at {} off centre does not leave a throat leg on both sides of the {} trunk (that is an elbow) - narrow the branch, shorten its offset or lengthen the trunk",
            shop_inches(wb),
            shop_inches(pos),
            shop_inches(l)
        ));
    }
    let (y_t, y_h) = (lb, lb + wt);
    let why = "lengthen the trunk or branch, or use a smaller throat radius / jog";
    let mut poly = Poly::default();
    poly.open((xb0 + jog, 0.0), &ebr, "branch opening");
    poly.wall((xb1 + jog, 0.0), "THRT-R", 0.0, "", "branch right wall");
    if jog.abs() > 1e-12 {
        poly.wall((xb1 + jog, lb - s1 - lj), "THRT-R", 0.0, "", "right jog corner (outer)");
        poly.wall((xb1, lb - s1), "THRT-R", 0.0, "", "right jog corner (inner)");
    }
    poly.wall((xb1, y_t), "THRT-R", rt, "", "right throat corner");
    poly.open((l, y_t), &eb, "trunk side B opening");
    poly.wall((l, y_h), "HEEL", 0.0, "", "heel corner (B)");
    poly.open((0.0, y_h), &ea, "trunk side A opening");
    poly.wall((0.0, y_t), "THRT-L", 0.0, "", "left trunk wall");
    poly.wall((xb0, y_t), "THRT-L", rt, "", "left throat corner");
    if jog.abs() > 1e-12 {
        poly.wall((xb0, lb - s1), "THRT-L", 0.0, "", "left jog corner (inner)");
        poly.wall((xb0 + jog, lb - s1 - lj), "THRT-L", 0.0, "", "left jog corner (outer)");
    }
    let edges = poly.edges()?;
    let (note, unproven) = if offset_tee {
        (
            format!(
                "{label}: trunk {} x {} x {}, {} wide branch {} long jogging {} sideways over {}{}.",
                fmt_g(wt),
                fmt_g(d),
                fmt_g(l),
                fmt_g(wb),
                fmt_g(lb_design),
                shop_inches(jog),
                shop_inches(lj),
                if rt > 0.0 { format!(", throat radius {}", shop_inches(rt)) } else { String::new() }
            ),
            "the two jog corners on each branch wall (wrapper breaks) and the branch opening cut off the trunk line".to_string(),
        )
    } else {
        (
            format!(
                "{label}: trunk {} x {} x {}, {} wide branch {} long{}, throat radius {}.",
                fmt_g(wt),
                fmt_g(d),
                fmt_g(l),
                fmt_g(wb),
                fmt_g(lb_design),
                if pos.abs() > 1e-12 { format!(" at {} off centre", shop_inches(pos)) } else { String::new() },
                shop_inches(rt)
            ),
            format!("the throat arcs (the tab on a concave arc) - {CURVE_ARM}"),
        )
    };
    let mut g = geo(slug, label, edges, d, c, vec![note], why, &[]);
    g.warnings.push(first_article(&label.to_lowercase(), &unproven));
    Ok(g)
}

// ---------------------------------------------------------------------------------
// radius transition: curved side walls in plan
// ---------------------------------------------------------------------------------

/// The wall rising from (x0, y0): lead A, the curve (shift s over an axial lc), lead B.
fn wall_chain<'s>(x0: f64, y0: f64, s: f64, lc: f64, s_curve: bool, lead_a: f64, lead_b: f64, name: &str) -> Vec<Edge<'s>> {
    let mut edges = Vec::new();
    let mut y = y0;
    if lead_a > 1e-12 {
        edges.push(seg((x0, y), (x0, y + lead_a), name, name));
        y += lead_a;
    }
    if s.abs() <= 1e-9 {
        edges.push(seg((x0, y), (x0, y + lc), name, name));
        y += lc;
    } else if s_curve {
        let th = 2.0 * (s.abs() / lc).atan().to_degrees();
        let r = lc / (2.0 * th.to_radians().sin());
        let dd = 2.0 * r * (1.0 - th.to_radians().cos());
        if s > 0.0 {
            edges.push(arc((x0 + r, y), r, 180.0, 180.0 - th, name, name));
            edges.push(arc((x0 + dd - r, y + 2.0 * r * th.to_radians().sin()), r, -th, 0.0, name, name));
        } else {
            edges.push(arc((x0 - r, y), r, 0.0, th, name, name));
            edges.push(arc((x0 - r + 2.0 * r * th.to_radians().cos(), y + 2.0 * r * th.to_radians().sin()), r, 180.0 + th, 180.0, name, name));
        }
        y += lc;
    } else {
        let r = (lc * lc + s * s) / (2.0 * s.abs());
        let th = lc.atan2(r - s.abs()).to_degrees();
        if s > 0.0 {
            edges.push(arc((x0 + r, y), r, 180.0, 180.0 - th, name, name));
        } else {
            edges.push(arc((x0 - r, y), r, 0.0, th, name, name));
        }
        y += lc;
    }
    let x1 = x0 + s;
    if lead_b > 1e-12 {
        edges.push(seg((x1, y), (x1, y + lead_b), name, name));
    }
    edges
}

fn reverse<'s>(edges: Vec<Edge<'s>>) -> Vec<Edge<'s>> {
    edges
        .into_iter()
        .rev()
        .map(|e| {
            let w = e.wall.clone().unwrap_or_default();
            if !e.arc { seg(e.p1, e.p0, &w, &e.label) } else { arc(e.c, e.r, e.a1, e.a0, &w, &e.label) }
        })
        .collect()
}

fn transition_geo<'s>(item: &Item, std: &'s Standards) -> Res<Geo<'s>> {
    let inp = In::new(item);
    let c = ctx(std, item)?;
    let (w1, d) = depth_width(&inp)?;
    let w2 = inp.num(&["width_b", "width2"], "width at side B", N { default: Some(w1), ..POS })?;
    let l = inp.num(&["length"], "length", POS)?;
    let off = inp.num(&["offset_x", "offset"], "offset", dflt(0.0))?;
    let mode = inp.text(&["curve", "construction"], "s_curve");
    if mode != "s_curve" && mode != "arc" {
        return Err(format!("curve {} is not one the shop cuts - choose s_curve (tangent both ends) or arc (one arc)", py_repr(&Value::String(mode))));
    }
    let sa = inp.num(&["straight_a"], "straight at side A", NONNEG0)?;
    let sb = inp.num(&["straight_b"], "straight at side B", NONNEG0)?;
    let ea = end(std, &c, item, "a", "side A connector", None)?;
    let eb = end(std, &c, item, "b", "side B connector", None)?;
    let lc = l - sa - sb;
    if lc <= 1e-6 {
        return Err(format!(
            "the {} and {} straight leads leave no length ({}) for the curve in a {} transition - shorten the leads or lengthen the transition",
            shop_inches(sa),
            shop_inches(sb),
            shop_inches(lc),
            shop_inches(l)
        ));
    }
    let s_curve = mode == "s_curve";
    let s_l = (-w2 / 2.0 + off) - (-w1 / 2.0);
    let s_r = (w2 / 2.0 + off) - (w1 / 2.0);
    let right = wall_chain(w1 / 2.0, 0.0, s_r, lc, s_curve, sa, sb, "HEEL-R");
    let left = reverse(wall_chain(-w1 / 2.0, 0.0, s_l, lc, s_curve, sa, sb, "HEEL-L"));
    let mut edges = vec![k::open_edge((-w1 / 2.0, 0.0), (w1 / 2.0, 0.0), ea, "opening A")];
    edges.extend(right);
    edges.push(k::open_edge((w2 / 2.0 + off, l), (-w2 / 2.0 + off, l), eb, "opening B"));
    edges.extend(left);
    let why = "lengthen the transition, or change the offset / the curve";
    let note = format!(
        "Radius transition: {} x {} to {} x {} over {}, {} side walls{}.",
        fmt_g(w1),
        fmt_g(d),
        fmt_g(w2),
        fmt_g(d),
        fmt_g(l),
        if s_curve { "S-curve" } else { "single-arc" },
        if off.abs() > 1e-12 { format!(", offset {}", shop_inches(off)) } else { String::new() }
    );
    let mut g = geo("radius_transition", "Radius transition", edges, d, c, vec![note], why, &[]);
    g.warnings.push(first_article(
        "radius transition",
        &format!("the curved side walls (two flat cheeks and two wrappers rolled to the plan curve) and the band at a slanted wall end; {CURVE_ARM}"),
    ));
    Ok(g)
}

// ---------------------------------------------------------------------------------
// builders
// ---------------------------------------------------------------------------------

pub fn build_rect_y_branch(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(flare_geo(item, std, "rect_y_branch", "Rectangular Y branch", false)?, std)
}

pub fn build_rect_three_way(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(flare_geo(item, std, "rect_three_way", "Three-way branch", true)?, std)
}

pub fn build_rect_pants(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(pants_geo(item, std)?, std)
}

pub fn build_radius_tee(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(tee_geo(item, std, "radius_tee", "Radius throat tee", false)?, std)
}

pub fn build_offset_tee_rect(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(tee_geo(item, std, "offset_tee_rect", "Offset-branch tee", true)?, std)
}

pub fn build_sq_elbow_angled_back(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(elbow_geo(item, std, "sq_elbow_angled_back", "Square-throat elbow, angled back", Mode::Chamfer)?, std)
}

pub fn build_octagonal_elbow(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(elbow_geo(item, std, "octagonal_elbow", "Octagonal elbow", Mode::Octagonal)?, std)
}

pub fn build_radius_elbow_adj_back(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(elbow_geo(item, std, "radius_elbow_adj_back", "Radius elbow, adjustable back", Mode::Radius)?, std)
}

pub fn build_radius_elbow_angled_front(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(elbow_geo(item, std, "radius_elbow_angled_front", "Radius elbow, angled front", Mode::Angled)?, std)
}

/// The reducing elbow: the drop-cheek elbow (radius) or the square throat & heel elbow
/// with a different upper width (square), under its own name.
pub fn build_reducing_elbow(item: &Item, std: &Standards) -> Res<PatternResult> {
    let inp = In::new(item);
    let cons = inp.text(&["construction"], "radius");
    if cons != "radius" && cons != "square" {
        return Err(format!("construction {} is not one the shop cuts - choose radius or square", py_repr(&Value::String(cons))));
    }
    let wa = inp.num(&["width_a", "width"], "width at side A", POS)?;
    let wb = inp.num(&["width_b", "upper_width"], "width at side B", POS)?;
    let d = inp.num(&["depth"], "depth", POS)?;
    let mut mapped = Obj::new();
    for key in ["gauge", "gauge_table", "seam", "end_a", "end_b", "end_a_flange", "end_b_flange", "name", "qty", "material"] {
        if let Some(v) = item.get(key) {
            mapped.insert(key.into(), v.clone());
        }
    }
    let n = crate::job::num_value;
    let via;
    let res = if cons == "radius" {
        let throat = inp.num(&["throat", "throat_radius"], "throat radius", NONNEG0)?;
        let angle = inp.num(&["angle", "angle_deg"], "turn angle", N { default: Some(90.0), positive: true, hi: Some(179.0), ..N::default() })?;
        mapped.insert("type".into(), "drop_cheek_elbow".into());
        mapped.insert("width_a".into(), n(wa));
        mapped.insert("width_b".into(), n(wb));
        mapped.insert("depth".into(), n(d));
        mapped.insert("fit_params".into(), serde_json::json!({"throat": n(throat), "angle": n(angle)}));
        via = "drop_cheek_elbow";
        crate::patterns::drop_cheek::drop_cheek(&mapped, std)
    } else {
        let tv = inp.num(&["throat_vertical"], "throat leg A", POS)?;
        let th = inp.num(&["throat_horizontal"], "throat leg B", POS)?;
        let angle = inp.num(&["angle_deg", "angle"], "turn angle", N { default: Some(90.0), lo: Some(15.0), hi: Some(90.0), ..N::default() })?;
        mapped.insert("type".into(), "elbow_sq_throat_heel".into());
        mapped.insert("width".into(), n(wa));
        mapped.insert("depth".into(), n(d));
        mapped.insert("fit_params".into(), serde_json::json!({"throat_vertical": n(tv), "throat_horizontal": n(th), "upper_width": n(wb), "angle_deg": n(angle)}));
        via = "elbow_sq_throat_heel";
        crate::patterns::square_elbow::square_throat_heel(&mapped, std, false).map(|mut r| {
            crate::seam_map::stamp(&mut r.blanks, &mapped, std);
            r
        })
    };
    let mut res = res.map_err(|ex| format!("reducing elbow: {ex} - lengthen the legs, change the radius or the widths"))?;
    res.notes.insert(
        0,
        format!(
            "Reducing elbow {} to {} x {} ({cons}): an alias of {via} - the width changes through the turn, built by that fitting's own construction",
            fmt_g(wa),
            fmt_g(wb),
            fmt_g(d)
        ),
    );
    res.pattern = "reducing_elbow".into();
    res.warnings.push(first_article("reducing elbow", &format!("this is the {via} construction under a new name - it has no cut part of its own")));
    res.kind = "Reducing elbow".into();
    res.construction = Some(cons.to_string());
    Ok(res)
}

pub fn build_radius_transition(item: &Item, std: &Standards) -> Res<PatternResult> {
    k::assemble(transition_geo(item, std)?, std)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

/// The square construction's own plan of the reducing elbow.
fn sq_plan_geo<'s>(mapped: &Item, std: &'s Standards) -> Res<Geo<'s>> {
    let inp = In::new(mapped);
    let c = ctx(std, mapped)?;
    let (ab, d) = depth_width(&inp)?;
    let de = inp.num(&["upper_width"], "width at side B", POS)?;
    let theta = inp.num(&["angle_deg"], "turn angle", N { lo: Some(15.0), hi: Some(90.0), ..N::default() })?;
    let bc = inp.num(&["throat_vertical"], "throat leg A", POS)?;
    let cd = inp.num(&["throat_horizontal"], "throat leg B", POS)?;
    let p = turn_points(ab, bc, cd, de, theta);
    closes(&p, ab, de, theta)?;
    let ea = end(std, &c, mapped, "a", "side A connector", None)?;
    let eb = end(std, &c, mapped, "b", "side B connector", None)?;
    let mut poly = Poly::default();
    poly.open(p.a, &ea, "opening A");
    poly.wall(p.b, "THRT", 0.0, "", "");
    poly.wall(p.c, "THRT", 0.0, "", "");
    poly.open(p.d, &eb, "opening B");
    poly.wall(p.e, "HEEL", 0.0, "", "");
    poly.wall(p.f, "HEEL", 0.0, "", "");
    Ok(geo("reducing_elbow", "Reducing elbow", poly.edges()?, d, c, Vec::new(), "", &["HEEL"]))
}

fn mesh_reducing_elbow(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    let inp = In::new(item);
    let cons = inp.text(&["construction"], "radius");
    if cons != "radius" && cons != "square" {
        return Err(format!("construction {} is not one the shop cuts - choose radius or square", py_repr(&Value::String(cons))));
    }
    let wa = inp.num(&["width_a", "width"], "width at side A", POS)?;
    let wb = inp.num(&["width_b", "upper_width"], "width at side B", POS)?;
    let d = inp.num(&["depth"], "depth", POS)?;
    let mut mapped = Obj::new();
    for key in ["gauge", "gauge_table", "seam", "end_a", "end_b", "end_a_flange", "end_b_flange", "name", "qty", "material"] {
        if let Some(v) = item.get(key) {
            mapped.insert(key.into(), v.clone());
        }
    }
    let n = crate::job::num_value;
    if cons == "radius" {
        let throat = inp.num(&["throat", "throat_radius"], "throat radius", NONNEG0)?;
        let angle = inp.num(&["angle", "angle_deg"], "turn angle", N { default: Some(90.0), positive: true, hi: Some(179.0), ..N::default() })?;
        mapped.insert("type".into(), "drop_cheek_elbow".into());
        mapped.insert("width_a".into(), n(wa));
        mapped.insert("width_b".into(), n(wb));
        mapped.insert("depth".into(), n(d));
        mapped.insert("throat".into(), n(throat));
        mapped.insert("angle".into(), n(angle));
        let mut m = crate::mesh3d::mesh_drop_cheek(&mapped)?;
        m.typ = "reducing_elbow".into();
        m.meta.insert("alias_of".into(), "drop_cheek_elbow".into());
        Ok(m)
    } else {
        let tv = inp.num(&["throat_vertical"], "throat leg A", POS)?;
        let th = inp.num(&["throat_horizontal"], "throat leg B", POS)?;
        let angle = inp.num(&["angle_deg", "angle"], "turn angle", N { default: Some(90.0), lo: Some(15.0), hi: Some(90.0), ..N::default() })?;
        mapped.insert("type".into(), "elbow_sq_throat_heel".into());
        mapped.insert("width".into(), n(wa));
        mapped.insert("depth".into(), n(d));
        mapped.insert("fit_params".into(), serde_json::json!({"throat_vertical": n(tv), "throat_horizontal": n(th), "upper_width": n(wb), "angle_deg": n(angle)}));
        k::mesh_from_geo(&sq_plan_geo(&mapped, std)?, "reducing_elbow")
    }
}

/// A cheek type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    if typ == "reducing_elbow" {
        return Some(mesh_reducing_elbow(item, std));
    }
    let known = ["rect_y_branch", "rect_three_way", "rect_pants", "radius_tee", "offset_tee_rect", "sq_elbow_angled_back", "octagonal_elbow", "radius_elbow_adj_back", "radius_elbow_angled_front", "radius_transition"];
    if !known.contains(&typ) {
        return None;
    }
    DESIGN.with(|d| d.set(true));
    let g = match typ {
        "rect_y_branch" => flare_geo(item, std, "rect_y_branch", "Rectangular Y branch", false),
        "rect_three_way" => flare_geo(item, std, "rect_three_way", "Three-way branch", true),
        "rect_pants" => pants_geo(item, std),
        "radius_tee" => tee_geo(item, std, "radius_tee", "Radius throat tee", false),
        "offset_tee_rect" => tee_geo(item, std, "offset_tee_rect", "Offset-branch tee", true),
        "sq_elbow_angled_back" => elbow_geo(item, std, "sq_elbow_angled_back", "Square-throat elbow, angled back", Mode::Chamfer),
        "octagonal_elbow" => elbow_geo(item, std, "octagonal_elbow", "Octagonal elbow", Mode::Octagonal),
        "radius_elbow_adj_back" => elbow_geo(item, std, "radius_elbow_adj_back", "Radius elbow, adjustable back", Mode::Radius),
        "radius_elbow_angled_front" => elbow_geo(item, std, "radius_elbow_angled_front", "Radius elbow, angled front", Mode::Angled),
        _ => transition_geo(item, std),
    };
    DESIGN.with(|d| d.set(false));
    Some(g.and_then(|g| k::mesh_from_geo(&g, typ)))
}
