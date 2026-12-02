//! What the beam does on one sheet, before any dialect.
//!
//! [`sheet_toolpath`] turns a laid-out sheet into an ordered list of [`CutOp`]s under a
//! machine's cut options:
//!
//! - `order`: "part" (holes then the outline, piece by piece - the table's order, the
//!   default) or "holes_first" (every hole on the sheet first, every outline after, so the
//!   pieces stay held by the skeleton until their outside is cut);
//! - `outer_direction` / `hole_direction` ("cw" / "ccw", default from `cam`); with
//!   controller kerf the side decides them: kerf left cuts outsides clockwise and holes
//!   counter-clockwise, kerf right the reverse;
//! - `lead_in` / `lead_out` ({type none | line | arc, length, angle_deg, radius}) always on
//!   the scrap side; the start moved off the corners to the middle of the longest
//!   straight (`lead_placement.start` "mid_longest" | "as_drawn"); a lead that would leave
//!   its hole, cross another piece or leave the sheet is shortened (1/2, 1/4) and then
//!   dropped - each a note;
//! - `hole_speed_factor` and `segment_speed` rules (`arc_radius_below` / `shorter_than`,
//!   the smallest factor wins);
//! - `kerf` {mode off | software | controller, width, side}: software offsets the path
//!   here (`kerf`), controller leaves it nominal and the post brackets each contour with
//!   the kerf codes.
//!
//! Open paths (coil-edge notch walks, the shared slits) and the separation cut never take
//! leads, kerf or a turned direction. With every option off this is exactly the table
//! post's cut.

use crate::Sheet;
use crate::kerf;
use almostcam_engine::geometry::{Arc, Entity, Line, Path, Pt, oriented_entities, polyline_points, py_hypot};
use almostcam_engine::notch::coil_edge_walk_paths;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::standards::{Obj, Standards, as_f64, truthy};
use serde_json::Value;

/// One cut: a closed contour, an open walk or the separation cut.
#[derive(Clone, Debug, Default)]
pub struct CutOp {
    /// "contour" | "open" | "separation".
    pub kind: String,
    /// The cut, in travel order.
    pub ents: Vec<Entity>,
    pub lead_in: Vec<Entity>,
    pub lead_out: Vec<Entity>,
    pub hole: bool,
    /// Controller compensation: "left" | "right".
    pub kerf_side: Option<String>,
    /// The contour's feed factor.
    pub factor: f64,
    pub seg_factors: Vec<f64>,
    /// The piece it belongs to.
    pub part: String,
    pub circle: bool,
}

impl CutOp {
    fn new(kind: &str, ents: Vec<Entity>, part: &str) -> Self {
        Self { kind: kind.into(), ents, factor: 1.0, part: part.into(), ..Default::default() }
    }

    /// Where the beam pierces: the start of the lead-in, else of the cut.
    pub fn pierce(&self) -> Pt {
        self.lead_in.first().or(self.ents.first()).map(kerf::start).unwrap_or(Pt::new(0.0, 0.0))
    }
}

/// A machine's cut and kerf options with every default filled in.
#[derive(Clone, Debug)]
pub struct CutOptions {
    pub order: String,
    pub outer_dir: String,
    pub hole_dir: String,
    pub lead_in: Obj,
    pub lead_out: Obj,
    pub start: String,
    pub clearance: f64,
    pub hole_speed_factor: f64,
    pub segment_speed: Vec<Value>,
    pub kerf_mode: String,
    pub kerf_side: String,
    pub kerf_width: f64,
}

fn obj(v: Option<&Value>, key: &str) -> Obj {
    v.and_then(|m| m.get(key)).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// `m[key]` as text when it is truthy, else `default`.
fn word(m: &Obj, key: &str, default: &str) -> String {
    m.get(key).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| default.into())
}

/// `m[key]` as a number when it is truthy, else `default`.
fn number(m: &Obj, key: &str, default: f64) -> f64 {
    m.get(key).filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(default)
}

pub fn cut_options(machine: Option<&Value>, std: &Standards) -> CutOptions {
    let cam = std.cam();
    let cut = obj(machine, "cut");
    let kf = obj(machine, "kerf");
    let mode = word(&kf, "mode", "off");
    let side = word(&kf, "side", "left");
    let mut out_dir = cut.get("outer_direction").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| cam.get("outer_direction").map(py_str).unwrap_or_else(|| "cw".into()));
    let mut hole_dir = cut.get("hole_direction").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| cam.get("hole_direction").map(py_str).unwrap_or_else(|| "ccw".into()));
    if mode == "controller" {
        (out_dir, hole_dir) = if side == "left" { ("cw".into(), "ccw".into()) } else { ("ccw".into(), "cw".into()) };
    }
    let width = match kf.get("width") {
        None | Some(Value::Null) => cam.get("kerf").cloned().unwrap_or(Value::from(0.0)),
        Some(w) => w.clone(),
    };
    let lp = cut.get("lead_placement").and_then(Value::as_object).cloned().unwrap_or_default();
    CutOptions {
        order: word(&cut, "order", "part"),
        outer_dir: out_dir,
        hole_dir,
        lead_in: obj(Some(&Value::Object(cut.clone())), "lead_in"),
        lead_out: obj(Some(&Value::Object(cut.clone())), "lead_out"),
        start: word(&lp, "start", "mid_longest"),
        clearance: number(&lp, "clearance", 0.0),
        hole_speed_factor: number(&cut, "hole_speed_factor", 1.0),
        segment_speed: cut.get("segment_speed").and_then(Value::as_array).cloned().unwrap_or_default(),
        kerf_mode: mode,
        kerf_side: side,
        kerf_width: if truthy(Some(&width)) { as_f64(&width).unwrap_or(0.0) } else { 0.0 },
    }
}

fn lead_type(spec: &Obj) -> String {
    word(spec, "type", "none")
}

/// Does the machine add a lead-in or a lead-out?
pub fn leads_on(o: &CutOptions) -> bool {
    lead_type(&o.lead_in) != "none" || lead_type(&o.lead_out) != "none"
}

// -- the start point ---------------------------------------------------------------

fn split(e: &Entity, frac: f64) -> (Entity, Entity) {
    match e {
        Entity::Line(l) => {
            let m = Pt::new(l.a.x + (l.b.x - l.a.x) * frac, l.a.y + (l.b.y - l.a.y) * frac);
            (Line::new(l.a, m).into(), Line::new(m, l.b).into())
        }
        Entity::Arc(a) => {
            let mid = a.start_deg + a.sweep_deg() * frac;
            (Arc::new(a.center, a.radius, a.start_deg, mid).into(), Arc::new(a.center, a.radius, mid, a.end_deg).into())
        }
    }
}

/// The same closed loop started at the middle of its longest straight (else its longest
/// arc) - away from every corner.
fn restart(ents: &[Entity]) -> Vec<Entity> {
    if ents.len() == 1 {
        return ents.to_vec();
    }
    let lines: Vec<usize> = (0..ents.len()).filter(|&i| matches!(ents[i], Entity::Line(_))).collect();
    let pool: Vec<usize> = if lines.is_empty() { (0..ents.len()).collect() } else { lines };
    let mut k = pool[0];
    for &i in &pool[1..] {
        if ents[i].length() > ents[k].length() {
            k = i;
        }
    }
    let (a, b) = split(&ents[k], 0.5);
    let mut out = vec![b];
    out.extend_from_slice(&ents[k + 1..]);
    out.extend_from_slice(&ents[..k]);
    out.push(a);
    out
}

// -- the leads ---------------------------------------------------------------------

fn lead_spec(spec: &Obj) -> (f64, Option<f64>) {
    let ang = number(spec, "angle_deg", 90.0).to_radians();
    let radius = spec.get("radius").filter(|v| truthy(Some(v))).and_then(as_f64);
    (ang, radius)
}

fn side_normal(t: (f64, f64), scrap_left: bool) -> (f64, f64) {
    if scrap_left { (-t.1, t.0) } else { (t.1, -t.0) }
}

fn lead_radius(radius: Option<f64>, l: f64) -> f64 {
    match radius {
        Some(r) if r != 0.0 => r.min(l),
        _ => l,
    }
}

fn lead_in(p: Pt, t: (f64, f64), scrap_left: bool, spec: &Obj, l: f64) -> Vec<Entity> {
    let (ang, radius) = lead_spec(spec);
    let nl = side_normal(t, scrap_left);
    match lead_type(spec).as_str() {
        "line" => {
            // arrive at p moving cos(a) along the path, sin(a) out of the scrap
            let u = (ang.cos() * t.0 - ang.sin() * nl.0, ang.cos() * t.1 - ang.sin() * nl.1);
            vec![Line::new(Pt::new(p.x - l * u.0, p.y - l * u.1), p).into()]
        }
        "arc" => {
            let r = lead_radius(radius, l);
            let c = Pt::new(p.x + r * nl.0, p.y + r * nl.1);
            let ap = (p.y - c.y).atan2(p.x - c.x).to_degrees();
            let sweep = ang.to_degrees();
            vec![if scrap_left { Arc::new(c, r, ap - sweep, ap) } else { Arc::new(c, r, ap + sweep, ap) }.into()]
        }
        _ => Vec::new(),
    }
}

fn lead_out(p: Pt, t: (f64, f64), scrap_left: bool, spec: &Obj, l: f64) -> Vec<Entity> {
    let (ang, radius) = lead_spec(spec);
    let nl = side_normal(t, scrap_left);
    match lead_type(spec).as_str() {
        "line" => {
            let v = (ang.cos() * t.0 + ang.sin() * nl.0, ang.cos() * t.1 + ang.sin() * nl.1);
            vec![Line::new(p, Pt::new(p.x + l * v.0, p.y + l * v.1)).into()]
        }
        "arc" => {
            let r = lead_radius(radius, l);
            let c = Pt::new(p.x + r * nl.0, p.y + r * nl.1);
            let ap = (p.y - c.y).atan2(p.x - c.x).to_degrees();
            let sweep = ang.to_degrees();
            vec![if scrap_left { Arc::new(c, r, ap, ap + sweep) } else { Arc::new(c, r, ap, ap - sweep) }.into()]
        }
        _ => Vec::new(),
    }
}

fn pip(px: f64, py: f64, pts: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > py) != (yj > py) {
            let x = (xj - xi) * (py - yi) / (yj - yi) + xi;
            if px < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn seg_dist(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / l).clamp(0.0, 1.0) };
    py_hypot(px - ax - dx * t, py - ay - dy * t)
}

fn poly_dist(px: f64, py: f64, pts: &[(f64, f64)]) -> f64 {
    (0..pts.len()).map(|i| seg_dist(px, py, pts[i].0, pts[i].1, pts[(i + 1) % pts.len()].0, pts[(i + 1) % pts.len()].1)).fold(f64::INFINITY, f64::min)
}

fn lead_samples(ents: &[Entity]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for e in ents {
        for k in 1..=8 {
            let f = k as f64 / 8.0;
            let p = match e {
                Entity::Line(l) => Pt::new(l.a.x + (l.b.x - l.a.x) * (1.0 - f), l.a.y + (l.b.y - l.a.y) * (1.0 - f)),
                Entity::Arc(a) => a.point_at(a.start_deg + a.sweep_deg() * (1.0 - f)),
            };
            out.push((p.x, p.y));
        }
    }
    out
}

fn tuples(ents: &[Entity]) -> Vec<(f64, f64)> {
    polyline_points(ents, 48).iter().map(|p| (p.x, p.y)).collect()
}

/// A piece as the lead test sees it: its place on the sheet, its polygon, its box.
type GeoPart = (usize, Vec<(f64, f64)>, [f64; 4]);

/// The pieces on the sheet as polygons, for the lead clearance test.
struct SheetGeo {
    parts: Vec<GeoPart>,
    w: f64,
    l: f64,
}

impl SheetGeo {
    fn new(sheet: &Sheet, w: f64, l: f64) -> Self {
        let mut parts = Vec::new();
        for (i, b) in sheet.pieces.iter().enumerate() {
            let pts = tuples(&b.outline.entities);
            if pts.len() > 2 {
                let bb = pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
                parts.push((i, pts, bb));
            }
        }
        Self { parts, w, l }
    }

    fn lead_ok(&self, ents: &[Entity], own: usize, hole_pts: Option<&[(f64, f64)]>, clear: f64) -> bool {
        let s = lead_samples(ents);
        for &(x, y) in &s[..s.len().saturating_sub(1)] {
            if let Some(h) = hole_pts {
                if !pip(x, y, h) || (clear != 0.0 && poly_dist(x, y, h) < clear) {
                    return false;
                }
                continue;
            }
            if x < 0.0 || y < 0.0 || y > self.w || x > self.l {
                return false;
            }
            for (i, pts, bb) in &self.parts {
                if bb[0] - clear <= x && x <= bb[2] + clear && bb[1] - clear <= y && y <= bb[3] + clear {
                    if pip(x, y, pts) {
                        return false;
                    }
                    if clear != 0.0 && *i != own && poly_dist(x, y, pts) < clear {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn feed_factors(ents: &[Entity], rules: &[Value]) -> Vec<f64> {
    ents.iter()
        .map(|e| {
            let mut f: f64 = 1.0;
            for r in rules {
                let fac = r.get("factor").and_then(as_f64).unwrap_or(1.0);
                if let (Some(rb), Entity::Arc(a)) = (r.get("arc_radius_below").and_then(as_f64), e)
                    && a.radius < rb
                {
                    f = f.min(fac);
                }
                if let Some(st) = r.get("shorter_than").and_then(as_f64)
                    && e.length() < st
                {
                    f = f.min(fac);
                }
            }
            f
        })
        .collect()
}

fn contour_op(path: &Path, hole: bool, o: &CutOptions, geo: Option<&SheetGeo>, own: usize, notes: &mut Vec<String>, name: &str) -> CutOp {
    let want = if hole { &o.hole_dir } else { &o.outer_dir };
    let mut ents = oriented_entities(path, want);
    let ccw = Path::new(ents.clone(), true).signed_area() > 0.0;
    // the scrap side: inside a hole, outside an outline
    let scrap_left = if hole { ccw } else { !ccw };
    let hole_pts = hole.then(|| tuples(&path.entities));
    if o.kerf_mode == "software" && o.kerf_width > 0.0 {
        ents = kerf::offset_closed(&ents, o.kerf_width / 2.0, scrap_left);
    }
    let circle = matches!(ents.as_slice(), [Entity::Arc(a)] if (a.sweep_deg().abs() - 360.0).abs() < 1e-6);
    let mut op = CutOp { hole, circle, ..CutOp::new("contour", ents, name) };
    if o.kerf_mode == "controller" {
        op.kerf_side = Some(o.kerf_side.clone());
    }
    if hole {
        op.factor = o.hole_speed_factor;
    }
    if leads_on(o) {
        if o.start == "mid_longest" && !circle {
            op.ents = restart(&op.ents);
        }
        let (first, last) = (op.ents[0], op.ents[op.ents.len() - 1]);
        let (p_in, t_in) = (kerf::start(&first), kerf::tangent_start(&first));
        let (p_out, t_out) = (kerf::end(&last), kerf::tangent_end(&last));
        type Maker = fn(Pt, (f64, f64), bool, &Obj, f64) -> Vec<Entity>;
        type LeadJob<'a> = (&'a str, &'a Obj, Maker, Pt, (f64, f64));
        let jobs: [LeadJob; 2] = [("lead-in", &o.lead_in, lead_in, p_in, t_in), ("lead-out", &o.lead_out, lead_out, p_out, t_out)];
        for (key, spec, maker, pt, tt) in jobs {
            if lead_type(spec) == "none" {
                continue;
            }
            let mut l0 = number(spec, "length", 0.0);
            if circle && hole
                && let Entity::Arc(a) = op.ents[0]
            {
                l0 = l0.min(0.8 * a.radius);
            }
            let mut got = Vec::new();
            for l in [l0, l0 / 2.0, l0 / 4.0] {
                if l <= 1e-6 {
                    break;
                }
                let cand = maker(pt, tt, scrap_left, spec, l);
                if geo.is_none_or(|g| g.lead_ok(&cand, own, hole_pts.as_deref(), o.clearance)) {
                    got = cand;
                    if l < l0 {
                        notes.push(format!("{name}: {key} shortened to {l:.3}\" to stay {}", if hole { "in the hole" } else { "in the scrap" }));
                    }
                    break;
                }
            }
            if got.is_empty() && l0 > 0.0 {
                notes.push(format!("{name}: no room for a {key} {} - pierced on the contour", if hole { "in this hole" } else { "beside this part" }));
            }
            if key == "lead-in" {
                op.lead_in = got;
            } else {
                op.lead_out = got;
            }
        }
    }
    if !o.segment_speed.is_empty() {
        op.seg_factors = feed_factors(&op.ents, &o.segment_speed);
    }
    op
}

/// Every cut on the sheet in order, the separation cut not included (the post decides
/// on it from the machine's shear rule).
pub fn sheet_toolpath(sheet: &Sheet, machine: Option<&Value>, std: &Standards, notes: &mut Vec<String>) -> Vec<CutOp> {
    let o = cut_options(machine, std);
    let geo = leads_on(&o).then(|| {
        let w = sheet.stock_width.filter(|w| *w != 0.0).unwrap_or_else(|| std.cam_num("coil_width", 60.0));
        let l = sheet.stock_length.filter(|l| *l != 0.0).unwrap_or_else(|| std.cam_num("max_nest_x", 118.0) + std.cam_num("sheet_margin", 0.125));
        SheetGeo::new(sheet, w, l)
    });
    let first = o.order == "holes_first";
    let (mut holes, mut outs, mut ops) = (Vec::new(), Vec::new(), Vec::new());
    for (i, b) in sheet.pieces.iter().enumerate() {
        for h in &b.holes {
            let op = contour_op(h, true, &o, geo.as_ref(), i, notes, &b.name);
            if first { holes.push(op) } else { ops.push(op) }
        }
        if truthy(b.meta.get("coil_edge")) {
            // a coil-edge piece: its holes, then its mill-edge cuts, never the outline
            for p in coil_edge_walk_paths(b) {
                let mut op = CutOp::new("open", oriented_entities(&p, ""), &b.name);
                if !o.segment_speed.is_empty() {
                    op.seg_factors = feed_factors(&op.ents, &o.segment_speed);
                }
                if first { outs.push(op) } else { ops.push(op) }
            }
            continue;
        }
        let op = contour_op(&b.outline, false, &o, geo.as_ref(), i, notes, &b.name);
        if first { outs.push(op) } else { ops.push(op) }
    }
    if first {
        holes.extend(outs);
        return holes;
    }
    ops
}

/// The shared coil-edge slits, then the trailing separation cut, each bottom to top.
pub fn separation_ops(sheet: &Sheet, height: f64) -> Vec<CutOp> {
    sheet.coil_edge_seps.iter().chain(std::iter::once(&sheet.separation_x)).map(|&sx| CutOp::new("separation", vec![Line::new(Pt::new(sx, 0.0), Pt::new(sx, height)).into()], "")).collect()
}
