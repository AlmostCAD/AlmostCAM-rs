//! The rectangular cheek-and-wrapper kernel: two flat cheeks cut to the fitting's plan
//! outline, one depth apart, and a wrapper folded round every edge that is not an
//! opening.
//!
//! The bullhead tee's cheek walk generalised to any closed outline of straight segments
//! and circular arcs, each edge an OPENING (a connector band goes there) or a WALL (a
//! wrapper goes there): the male tab on every wall edge of the cheek and the female
//! pocket on both long edges of every wrapper; a connector band on every opening (plain
//! extension, the 45 degree flange clip or the band-end relief chain); every kink
//! between two wall edges cut by the square elbow's corner rule (inside corner a V on
//! the notch bisector, outside corner the arms stopping one corner run short), a smooth
//! junction carrying the tab straight on; a wrapper per run of wall edges, its length
//! the sum of the net edge lengths (an arc developed through the standards' arc
//! constant), V-notched at every kink.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Entity, Line, Path, Pt, cut_entities, polyline_points, py_hypot};
use crate::outline_check::{Defect, first_defect};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_sum;
use crate::patterns::square_elbow::{WrapKw, corner_meet, mirror, pocket_end, wrap_taper, wrapper_blank};
use crate::patterns::tee_bullhead::{C, EndP, endp};
use crate::seam_map::{piece_gender, role_kind};
use crate::standards::{Standards, num, truthy};
use serde_json::{Value, json};

pub(crate) type XY = (f64, f64);
pub(crate) type Res<T> = Result<T, String>;

/// The shortest edge a cut may carry.
pub(crate) const MIN_EDGE: f64 = 0.02;

pub(crate) fn v_add(a: XY, b: XY) -> XY {
    (a.0 + b.0, a.1 + b.1)
}
pub(crate) fn v_sub(a: XY, b: XY) -> XY {
    (a.0 - b.0, a.1 - b.1)
}
pub(crate) fn v_mul(a: XY, k: f64) -> XY {
    (a.0 * k, a.1 * k)
}
pub(crate) fn v_len(a: XY) -> f64 {
    py_hypot(a.0, a.1)
}
pub(crate) fn v_unit(a: XY) -> Res<XY> {
    let n = v_len(a);
    if n <= 1e-15 {
        return Err("internal: a zero-length direction".into());
    }
    Ok((a.0 / n, a.1 / n))
}
pub(crate) fn v_dot(a: XY, b: XY) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
pub(crate) fn v_cross(a: XY, b: XY) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
pub(crate) fn dist(a: XY, b: XY) -> f64 {
    py_hypot(b.0 - a.0, b.1 - a.1)
}

/// (t, u) with p + t d == q + u e, or None when parallel.
pub(crate) fn line_isect(p: XY, d: XY, q: XY, e: XY) -> Option<(f64, f64)> {
    let den = v_cross(d, e);
    if den.abs() < 1e-12 {
        return None;
    }
    let w = v_sub(q, p);
    Some((v_cross(w, e) / den, v_cross(w, d) / den))
}

pub(crate) fn ang_deg(v: XY) -> f64 {
    v.1.atan2(v.0).to_degrees()
}

// ---------------------------------------------------------------------------------
// the net edge
// ---------------------------------------------------------------------------------

/// One edge of the net cheek outline, walked counter-clockwise (the cheek on the left,
/// the tab on the right): a straight segment p0 -> p1, or an arc about `c` from angle
/// `a0` to `a1` (degrees); an opening carries its connector end.
#[derive(Clone)]
pub(crate) struct Edge<'a> {
    pub arc: bool,
    pub p0: XY,
    pub p1: XY,
    pub c: XY,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
    pub end: Option<EndP<'a>>,
    pub label: String,
    pub wall: Option<String>,
    pub width: f64,
    pub sgn: f64,
}

impl<'a> Edge<'a> {
    pub fn is_open(&self) -> bool {
        self.end.is_some()
    }
    pub fn sweep(&self) -> f64 {
        (self.a1 - self.a0).abs()
    }
    pub fn length(&self) -> f64 {
        if !self.arc { dist(self.p0, self.p1) } else { self.r * self.sweep().to_radians() }
    }
    /// The flat length of the wrapper round this edge.
    pub fn dev_len(&self, std: &Standards) -> f64 {
        if !self.arc { dist(self.p0, self.p1) } else { self.r * std.arc_radians(self.sweep()) }
    }
    pub fn ang(&self, s: f64) -> f64 {
        self.a0 + self.sgn * (s / self.r).to_degrees()
    }
    /// The point `s` along the net edge, pushed `off` to its outward side.
    pub fn pt(&self, s: f64, off: f64) -> Res<XY> {
        if !self.arc {
            let t = self.tan(0.0)?;
            let n = (t.1, -t.0);
            return Ok((self.p0.0 + t.0 * s + n.0 * off, self.p0.1 + t.1 * s + n.1 * off));
        }
        let a = self.ang(s).to_radians();
        let rr = self.r + self.sgn * off;
        Ok((self.c.0 + rr * a.cos(), self.c.1 + rr * a.sin()))
    }
    pub fn tan(&self, s: f64) -> Res<XY> {
        if !self.arc {
            return v_unit(v_sub(self.p1, self.p0));
        }
        let a = self.ang(s).to_radians();
        Ok((-self.sgn * a.sin(), self.sgn * a.cos()))
    }
    pub fn nrm(&self, s: f64) -> Res<XY> {
        let t = self.tan(s)?;
        Ok((t.1, -t.0))
    }
    pub fn off_radius(&self, off: f64) -> f64 {
        self.r + self.sgn * off
    }
    pub fn samples(&self, step_deg: f64) -> Res<Vec<XY>> {
        if !self.arc {
            return Ok(vec![self.p0, self.p1]);
        }
        let n = ((self.sweep() / step_deg).ceil() as i64 + 1).max(2) as usize;
        (0..n).map(|i| self.pt(self.length() * i as f64 / (n - 1) as f64, 0.0)).collect()
    }
}

fn edge<'a>(p0: XY, p1: XY, end: Option<EndP<'a>>, label: &str, wall: Option<&str>, width: f64) -> Edge<'a> {
    Edge { arc: false, p0, p1, c: (0.0, 0.0), r: 0.0, a0: 0.0, a1: 0.0, end, label: label.into(), wall: wall.map(str::to_string), width, sgn: 1.0 }
}

/// A straight wall segment.
pub(crate) fn seg<'a>(p0: XY, p1: XY, wall: &str, label: &str) -> Edge<'a> {
    edge(p0, p1, None, label, Some(wall), 0.0)
}

/// A circular wall arc.
pub(crate) fn arc<'a>(c: XY, r: f64, a0: f64, a1: f64, wall: &str, label: &str) -> Edge<'a> {
    let p0 = (c.0 + r * a0.to_radians().cos(), c.1 + r * a0.to_radians().sin());
    let p1 = (c.0 + r * a1.to_radians().cos(), c.1 + r * a1.to_radians().sin());
    Edge { arc: true, p0, p1, c, r, a0, a1, end: None, label: label.into(), wall: Some(wall.into()), width: 0.0, sgn: if a1 >= a0 { 1.0 } else { -1.0 } }
}

/// The corner `v` of the walk pin -> v -> pout rounded with radius r: (in tangent point,
/// out tangent point, centre, a0, a1, tangent length).
pub(crate) type Fillet = (XY, XY, XY, f64, f64, f64);

pub(crate) fn fillet(pin: XY, v: XY, pout: XY, r: f64) -> Res<Fillet> {
    let u1 = v_unit(v_sub(v, pin))?;
    let u2 = v_unit(v_sub(pout, v))?;
    let cr = v_cross(u1, u2);
    let dt = v_dot(u1, u2);
    let phi = cr.abs().atan2(dt);
    if phi < 1e-9 {
        return Err("internal: a fillet on a straight run".into());
    }
    let t = r * (phi / 2.0).tan();
    let t_in = v_sub(v, v_mul(u1, t));
    let t_out = v_add(v, v_mul(u2, t));
    let (c, a0, a1);
    if cr > 0.0 {
        c = v_add(t_in, v_mul((-u1.1, u1.0), r));
        a0 = ang_deg(v_sub(t_in, c));
        a1 = a0 + phi.to_degrees();
    } else {
        c = v_add(t_in, v_mul((u1.1, -u1.0), r));
        a0 = ang_deg(v_sub(t_in, c));
        a1 = a0 - phi.to_degrees();
    }
    Ok((t_in, t_out, c, a0, a1, t))
}

// ---------------------------------------------------------------------------------
// the pen
// ---------------------------------------------------------------------------------

#[derive(Default)]
struct Pen {
    ents: Vec<Entity>,
    cur: Option<XY>,
    first: Option<XY>,
}

impl Pen {
    fn pt(&mut self, q: XY) {
        let Some(cur) = self.cur else {
            self.cur = Some(q);
            self.first = Some(q);
            return;
        };
        if dist(q, cur) > 1e-9 {
            self.ents.push(Line::new(Pt::new(cur.0, cur.1), Pt::new(q.0, q.1)).into());
            self.cur = Some(q);
        }
    }
    fn arc(&mut self, c: XY, r: f64, a0: f64, a1: f64) {
        if r <= 1e-9 || (a1 - a0).abs() < 1e-12 {
            return;
        }
        let s = (c.0 + r * a0.to_radians().cos(), c.1 + r * a0.to_radians().sin());
        let e = (c.0 + r * a1.to_radians().cos(), c.1 + r * a1.to_radians().sin());
        self.pt(s);
        self.ents.push(Arc::new(Pt::new(c.0, c.1), r, a0, a1).into());
        self.cur = Some(e);
    }
    fn close(&mut self) {
        if let (Some(cur), Some(first)) = (self.cur, self.first)
            && dist(cur, first) > 1e-9
        {
            self.ents.push(Line::new(Pt::new(cur.0, cur.1), Pt::new(first.0, first.1)).into());
            self.cur = Some(first);
        }
    }
}

/// Fuse consecutive collinear same-way lines, cyclically.
fn merge_collinear(ents: Vec<Entity>) -> Vec<Entity> {
    let eps = 1e-6;
    let mut cur = ents;
    let mut changed = true;
    while changed && cur.len() > 3 {
        changed = false;
        let n = cur.len();
        for i in 0..n {
            let (Entity::Line(a), Entity::Line(b)) = (cur[i], cur[(i + 1) % n]) else { continue };
            let u = (a.b.x - a.a.x, a.b.y - a.a.y);
            let w = (b.b.x - b.a.x, b.b.y - b.a.y);
            let (lu, lw) = (v_len(u), v_len(w));
            if lu <= eps || lw <= eps {
                continue;
            }
            if v_cross(u, w).abs() / (lu * lw) < eps && v_dot(u, w) > 0.0 {
                let merged: Entity = Line::new(a.a, b.b).into();
                if (i + 1) % n == 0 {
                    let mut nx = vec![merged];
                    nx.extend_from_slice(&cur[1..n - 1]);
                    cur = nx;
                } else {
                    let mut nx = cur[..i].to_vec();
                    nx.push(merged);
                    nx.extend_from_slice(&cur[i + 2..]);
                    cur = nx;
                }
                changed = true;
                break;
            }
        }
    }
    cur
}

// ---------------------------------------------------------------------------------
// ends and outlines
// ---------------------------------------------------------------------------------

/// The connector end `key` as the walk needs it; an unknown end is refused by name.
pub(crate) fn make_end<'a>(std: &'a Standards, key: &str, flange: Option<&Value>, c: &C, what: &str) -> Res<EndP<'a>> {
    if !std.block("ends").contains_key(key) || key.starts_with('_') {
        return Err(format!("{} {} is not in the shop standards - pick one of the ends the shop has", if what.is_empty() { "connector" } else { what }, py_repr(&json!(key))));
    }
    endp(std, key, flange, c)
}

/// A connector opening from p0 to p1.
pub(crate) fn open_edge<'a>(p0: XY, p1: XY, end: EndP<'a>, label: &str) -> Edge<'a> {
    edge(p0, p1, Some(end), label, None, dist(p0, p1))
}

fn wall_seg<'a>(p0: XY, p1: XY, wall: &str) -> Option<Edge<'a>> {
    (dist(p0, p1) > 1e-9).then(|| seg(p0, p1, wall, wall))
}

fn wall_arc<'a>(c: XY, r: f64, a0: f64, a1: f64, wall: &str) -> Option<Edge<'a>> {
    ((a1 - a0).abs() >= 1e-9 && r > 1e-9).then(|| arc(c, r, a0, a1, wall, wall))
}

/// What leaves a vertex of a plan polygon.
#[derive(Clone)]
pub(crate) enum SegDef<'a> {
    Open { end: EndP<'a>, label: String },
    Wall { wall: String },
}

impl SegDef<'_> {
    fn is_wall(&self) -> bool {
        matches!(self, SegDef::Wall { .. })
    }
}

/// The counter-clockwise net outline as an edge list: vertex i starts segment i,
/// `radii[i]` > 0 rounds vertex i (a wall-to-wall corner only), `names[i]` is the shop
/// word for vertex i in a refusal.
pub(crate) fn poly_edges<'a>(verts: &[XY], segs: &[SegDef<'a>], radii: &[f64], names: &[String]) -> Res<Vec<Edge<'a>>> {
    let n = verts.len();
    if segs.len() != n {
        return Err("internal: one segment per vertex".into());
    }
    let area2 = py_sum((0..n).map(|i| v_cross(verts[i], verts[(i + 1) % n])));
    if area2 <= 0.0 {
        return Err("internal: the net outline is not counter-clockwise".into());
    }
    let mut fil: Vec<Option<Fillet>> = vec![None; n];
    for (i, &r) in radii.iter().enumerate() {
        if r != 0.0 && r > 1e-9 {
            if !segs[(i + n - 1) % n].is_wall() || !segs[i].is_wall() {
                let nm = names.get(i).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| i.to_string());
                return Err(format!("internal: a corner radius at {nm} touches an opening"));
            }
            fil[i] = fillet(verts[(i + n - 1) % n], verts[i], verts[(i + 1) % n], r).ok();
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let ln = dist(verts[i], verts[j]);
        let used = fil[i].map_or(0.0, |f| f.5) + fil[j].map_or(0.0, |f| f.5);
        if used > ln + 1e-9 {
            let who: Vec<String> = [(i, fil[i]), (j, fil[j])].iter().filter(|(_, f)| f.is_some()).map(|(k, _)| names.get(*k).cloned().unwrap_or_else(|| k.to_string())).collect();
            return Err(format!(
                "the corner radius at {} needs {} of straight wall but only {} is there between the two corners - use a smaller radius or lengthen that wall",
                who.join(", "),
                shop_inches(used),
                shop_inches(ln)
            ));
        }
    }
    let mut edges = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = fil[i].map_or(verts[i], |f| f.1);
        let p1 = fil[j].map_or(verts[j], |f| f.0);
        let wall = match &segs[i] {
            SegDef::Open { end, label } => {
                edges.push(open_edge(p0, p1, end.clone(), label));
                None
            }
            SegDef::Wall { wall } => {
                if let Some(e) = wall_seg(p0, p1, wall) {
                    edges.push(e);
                }
                Some(wall.clone())
            }
        };
        if let Some((_ti, _to, c, a0, a1, _tl)) = fil[j] {
            // a fillet only ever sits between two walls
            let w = wall.unwrap_or_default();
            if let Some(ae) = wall_arc(c, radii[j], a0, a1, &w) {
                edges.push(ae);
            }
        }
    }
    Ok(edges)
}

fn defect_words(d: Defect) -> (&'static str, f64, f64) {
    match d {
        Defect::Crosses(x, y) => ("crosses", x, y),
        Defect::Touches(x, y) => ("touches", x, y),
    }
}

/// The net outline must be a simple closed curve.
pub(crate) fn net_check(edges: &[Edge], why: &str) -> Res<()> {
    let mut pts: Vec<XY> = Vec::new();
    for e in edges {
        let s = e.samples(4.0)?;
        pts.extend_from_slice(&s[..s.len() - 1]);
    }
    let n = pts.len();
    let ents: Vec<Entity> = (0..n).filter(|&i| dist(pts[i], pts[(i + 1) % n]) > 1e-9).map(|i| Line::new(Pt::new(pts[i].0, pts[i].1), Pt::new(pts[(i + 1) % n].0, pts[(i + 1) % n].1)).into()).collect();
    if let Some(d) = first_defect(&Path::new(ents, true)) {
        let (what, x, y) = defect_words(d);
        return Err(format!("the fitting's plan outline {what} itself near x {x:.2}\", y {y:.2}\" - {why}"));
    }
    Ok(())
}

fn pts_of(path: &Path) -> Vec<XY> {
    let mut pts: Vec<XY> = polyline_points(&path.entities, 16).iter().map(|p| (p.x, p.y)).collect();
    if pts.len() > 1 {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        if (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9 {
            pts.pop();
        }
    }
    pts
}

fn norm_pts(pts: &[XY]) -> Vec<XY> {
    let x0 = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    pts.iter().map(|p| (p.0 - x0, p.1 - y0)).collect()
}

fn same_pts(a: &[XY], b: &[XY], tol: f64) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut rest = b.to_vec();
    for p in a {
        match rest.iter().position(|q| (p.0 - q.0).abs() <= tol && (p.1 - q.1).abs() <= tol) {
            Some(k) => {
                rest.remove(k);
            }
            None => return false,
        }
    }
    true
}

/// Is the cheek's mirror image the same cut turned a quarter-turn multiple?
pub(crate) fn congruent_to_mirror(path: &Path) -> bool {
    let pts = pts_of(path);
    let mir = norm_pts(&pts.iter().map(|p| (-p.0, p.1)).collect::<Vec<_>>());
    let mut cur = norm_pts(&pts);
    for _ in 0..4 {
        if same_pts(&cur, &mir, 1e-5) {
            return true;
        }
        cur = norm_pts(&cur.iter().map(|p| (-p.1, p.0)).collect::<Vec<_>>());
    }
    false
}

// ---------------------------------------------------------------------------------
// the walk
// ---------------------------------------------------------------------------------

fn check_closed(edges: &[Edge]) -> Res<()> {
    let n = edges.len();
    for (i, e) in edges.iter().enumerate() {
        let nx = &edges[(i + 1) % n];
        if dist(e.p1, nx.p0) > 1e-6 {
            let a = if e.label.is_empty() { i.to_string() } else { e.label.clone() };
            let b = if nx.label.is_empty() { (i + 1).to_string() } else { nx.label.clone() };
            return Err(format!("internal: the cheek outline is open between {a} and {b} ({:.4}\")", dist(e.p1, nx.p0)));
        }
    }
    Ok(())
}

/// The cycle rotated to start at an opening and grouped: (opening, wall edges after it).
pub(crate) fn split_runs<'a>(edges: &[Edge<'a>]) -> Res<Vec<(Edge<'a>, Vec<Edge<'a>>)>> {
    let n = edges.len();
    let start = (0..n).find(|&i| edges[i].is_open() && !edges[(i + n - 1) % n].is_open()).or_else(|| (0..n).find(|&i| edges[i].is_open()));
    let Some(start) = start else {
        return Err("internal: a cheek with no opening".into());
    };
    let mut groups: Vec<(Edge<'a>, Vec<Edge<'a>>)> = Vec::new();
    for k in 0..n {
        let e = &edges[(start + k) % n];
        if e.is_open() {
            groups.push((e.clone(), Vec::new()));
        } else {
            groups.last_mut().unwrap().1.push(e.clone());
        }
    }
    Ok(groups)
}

/// ("smooth" | "inside" | "outside", turn degrees) at the junction e1 -> e2.
fn junction(e1: &Edge, e2: &Edge) -> Res<(&'static str, f64)> {
    let (t1, t2) = (e1.tan(e1.length())?, e2.tan(0.0)?);
    let (cr, dt) = (v_cross(t1, t2), v_dot(t1, t2));
    if cr.abs() < 1e-7 && dt > 0.0 {
        return Ok(("smooth", 0.0));
    }
    if dt <= -1.0 + 1e-9 {
        return Err(format!("{} folds straight back onto {}", e1.label, e2.label));
    }
    Ok((if cr > 0.0 { "outside" } else { "inside" }, cr.abs().atan2(dt).to_degrees()))
}

/// The corner arm: how far along each edge the tab cut stops from the kink.
fn arm(e1: &Edge, e2: &Edge, c: &C, inside: bool) -> Res<f64> {
    let k = e1.p1;
    let u1 = v_mul(e1.tan(e1.length())?, -1.0);
    let n1 = e1.nrm(e1.length())?;
    let u2 = e2.tan(0.0)?;
    let n2 = e2.nrm(0.0)?;
    let [p1, _, _] = corner_meet(k, u1, n1, u2, n2, c.tab, c.run_c, inside);
    Ok(v_dot(v_sub(p1, k), u1).abs())
}

fn vv(p: XY, terms: &[(f64, XY)]) -> XY {
    let (mut x, mut y) = p;
    for &(k, v) in terms {
        x += k * v.0;
        y += k * v.1;
    }
    (x, y)
}

/// The connector extension of one opening.
fn opening_pts(pen: &mut Pen, op: &Edge, kind: &str) -> Res<()> {
    let (p, q) = (op.p0, op.p1);
    let ep = op.end.as_ref().unwrap();
    let e = v_unit(v_sub(q, p))?;
    let o = (e.1, -e.0);
    let a = ep.a;
    if !ep.flush {
        pen.pt(p);
    }
    let band = |net: XY, inward: XY| -> Option<Vec<XY>> {
        if a > 0.0 { crate::notch_designer::band_points(Some(ep.e), kind, Pt::new(net.0, net.1), inward, o, a).map(|v| v.iter().map(|p| (p.x, p.y)).collect()) } else { None }
    };
    let dp = band(p, e);
    let dq = band(q, (-e.0, -e.1));
    if dp.is_some() || dq.is_some() {
        for x in dp.unwrap_or_else(|| vec![vv(p, &[(a, o)])]) {
            pen.pt(x);
        }
        let mut qs = dq.unwrap_or_else(|| vec![vv(q, &[(a, o)])]);
        qs.reverse();
        for x in qs {
            pen.pt(x);
        }
    } else if a > 0.0 {
        if ep.clip {
            if op.width <= 2.0 * a + 1e-9 {
                return Err(format!(
                    "{} opening {} is too narrow for a {} flange corner clip on both sides (it must be wider than {}) - use a different connector or a wider opening",
                    op.label,
                    shop_inches(op.width),
                    shop_inches(a),
                    shop_inches(2.0 * a)
                ));
            }
            pen.pt(vv(p, &[(a, e), (a, o)]));
            pen.pt(vv(q, &[(-a, e), (a, o)]));
        } else if let Some((xw, yw, xd, yd)) = ep.chain {
            pen.pt(vv(p, &[(xw, e), (yw, o)]));
            pen.pt(vv(p, &[(xw + xd, e), (yw + yd, o)]));
            pen.pt(vv(q, &[(-xw - xd, e), (yw + yd, o)]));
            pen.pt(vv(q, &[(-xw, e), (yw, o)]));
        } else {
            pen.pt(vv(p, &[(a, o)]));
            pen.pt(vv(q, &[(a, o)]));
        }
    }
    if !ep.flush {
        pen.pt(q);
    }
    Ok(())
}

/// The offset curve of edge e between arc lengths lo and hi.
fn emit(pen: &mut Pen, e: &Edge, lo: f64, hi: f64, off: f64) -> Res<()> {
    if (hi - lo).abs() <= 1e-12 {
        pen.pt(e.pt(lo, off)?);
        return Ok(());
    }
    if !e.arc {
        pen.pt(e.pt(lo, off)?);
        pen.pt(e.pt(hi, off)?);
        return Ok(());
    }
    let r = e.off_radius(off);
    if r <= 0.02 {
        return Err(format!("{}: the {} radius is too tight for the seam tab (it would cut to {}) - use a larger radius", e.label, shop_inches(e.r), shop_inches(r.max(0.0))));
    }
    pen.arc(e.c, r, e.ang(lo), e.ang(hi));
    Ok(())
}

fn emit_run(pen: &mut Pen, run: &[Edge], ex: &EndP, ey: &EndP, c: &C) -> Res<()> {
    let tab = c.tab;
    if !(c.seamed && tab > 0.0) {
        for e in run {
            emit(pen, e, 0.0, e.length(), 0.0)?;
        }
        return Ok(());
    }
    let n = run.len();
    let mut junc = Vec::new();
    for i in 0..n - 1 {
        junc.push(junction(&run[i], &run[i + 1])?);
    }
    let mut arms = Vec::new();
    for i in 0..n - 1 {
        arms.push(if junc[i].0 != "smooth" { arm(&run[i], &run[i + 1], c, junc[i].0 == "inside")? } else { 0.0 });
    }
    let (hold_x, run_x, hold_y, run_y) = (ex.hold, ex.run, ey.hold, ey.run);
    let mut lo = vec![0.0; n];
    let mut hi: Vec<f64> = run.iter().map(Edge::length).collect();
    lo[0] = hold_x + run_x;
    hi[n - 1] = run[n - 1].length() - (hold_y + run_y);
    for (i, a) in arms.iter().enumerate() {
        hi[i] -= a;
        lo[i + 1] += a;
    }
    for (i, e) in run.iter().enumerate() {
        if hi[i] - lo[i] <= 1e-9 {
            let nm = if e.label.is_empty() { format!("edge {}", i + 1) } else { e.label.clone() };
            let need = (lo[i] - 0.0) + (e.length() - hi[i]);
            return Err(format!(
                "{nm} is {} long - too short for the {} seam tab and its corner/end terminations (it must be longer than {}) - lengthen it",
                shop_inches(e.length()),
                shop_inches(tab),
                shop_inches(need)
            ));
        }
    }
    let (e0, en) = (&run[0], &run[n - 1]);
    if !ex.flush {
        if hold_x > 1e-12 {
            emit(pen, e0, 0.0, hold_x, 0.0)?;
        } else {
            pen.pt(e0.pt(hold_x.max(0.0), 0.0)?);
        }
    }
    for (i, e) in run.iter().enumerate() {
        emit(pen, e, lo[i], hi[i], tab)?;
        if i < n - 1 && junc[i].0 != "smooth" {
            pen.pt(e.p1);
        }
    }
    pen.pt(en.pt(en.length() - hold_y, 0.0)?);
    if hold_y > 1e-12 {
        emit(pen, en, en.length() - hold_y, en.length(), 0.0)?;
    }
    Ok(())
}

/// The cut outline of one cheek from its net edge list.
pub(crate) fn walk_cheek(edges: &[Edge], c: &C) -> Res<Path> {
    check_closed(edges)?;
    let groups = split_runs(edges)?;
    let mut pen = Pen::default();
    let ng = groups.len();
    let kind = if c.seamed && c.tab > 0.0 { "male" } else { "plain" };
    for (k, (op, run)) in groups.iter().enumerate() {
        opening_pts(&mut pen, op, kind)?;
        if !run.is_empty() {
            let nxt = &groups[(k + 1) % ng].0;
            emit_run(&mut pen, run, op.end.as_ref().unwrap(), nxt.end.as_ref().unwrap(), c)?;
        }
    }
    pen.close();
    Ok(Path::new(merge_collinear(cut_entities(pen.ents)), true))
}

/// The shortest entity in an outline.
pub(crate) fn min_vertex_gap(path: &Path) -> f64 {
    path.entities.iter().map(Entity::length).fold(f64::INFINITY, f64::min)
}

/// Refuse a piece whose cut crosses itself or carries an edge too short to cut.
pub(crate) fn check_piece(path: &Path, name: &str, why: &str) -> Res<()> {
    if let Some(d) = first_defect(path) {
        let (what, x, y) = defect_words(d);
        return Err(format!("the {name} cut {what} itself near x {x:.2}\", y {y:.2}\" on the flat - {why}"));
    }
    let g = min_vertex_gap(path);
    if g < MIN_EDGE - 1e-9 {
        return Err(format!("the {name} cut has an edge only {g:.3}\" long (under the {}\" the cutter and the round-trip referee can tell apart) - {why}", crate::job::fmt_g(MIN_EDGE)));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------
// the assembly
// ---------------------------------------------------------------------------------

/// What a type's geometry hands the assembler.
pub(crate) struct Geo<'a> {
    pub pattern: String,
    pub kind: String,
    pub edges: Vec<Edge<'a>>,
    pub depth: f64,
    pub c: C<'a>,
    pub symmetric: Option<bool>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    pub why: String,
    /// Wrappers laid out end for end from the walk.
    pub reverse_runs: Vec<String>,
}

fn run_name(run: &[Edge]) -> Res<String> {
    run.iter().find_map(|e| e.wall.clone().filter(|w| !w.is_empty())).ok_or_else(|| "internal: a wall run with no name".into())
}

/// (developed length, division stations) of a run of wall edges.
pub(crate) fn run_dev(run: &[Edge], std: &Standards) -> Res<(f64, Vec<f64>)> {
    let mut total = 0.0;
    let mut divs = Vec::new();
    for (i, e) in run.iter().enumerate() {
        total += e.dev_len(std);
        if i < run.len() - 1 && junction(e, &run[i + 1])?.0 != "smooth" {
            divs.push(total);
        }
    }
    Ok((total, divs))
}

/// A wrapper's run: its name, edges, developed length, breaks, end-A strip and whether
/// it is laid end for end.
type RunInfo<'a> = (String, Vec<Edge<'a>>, f64, Vec<f64>, f64, bool);

/// Cheeks (a pair, identical or mirrored), one wrapper per run of wall edges, the seam
/// kinds, as a pattern result.
pub(crate) fn assemble(mut geo: Geo, std: &Standards) -> Res<PatternResult> {
    let c = &geo.c;
    let d = geo.depth;
    let seam = c.seam;
    let seam_key = c.seam_key.clone();
    let groups = split_runs(&geo.edges)?;
    let why = if geo.why.is_empty() { "change the sizes".to_string() } else { geo.why.clone() };
    net_check(&geo.edges, &why)?;
    let cheek = walk_cheek(&geo.edges, c)?;
    let rb = cheek.bbox();
    let (x0, y0) = (rb[0], rb[1]);
    let cheek = cheek.normalized();
    let cb = cheek.bbox();
    check_piece(&cheek, "cheek", &why)?;
    let symmetric = match geo.symmetric {
        Some(s) => s,
        None => congruent_to_mirror(&cheek),
    };
    geo.symmetric = Some(symmetric);
    let c_kind = if c.seamed { role_kind(seam, 'b', &seam_key) } else { "plain" };
    let mut cheeks = if symmetric {
        vec![Blank::new("CHK1", cheek.clone()), Blank::new("CHK2", cheek.clone())]
    } else {
        vec![Blank::new("CHK-L", cheek.clone()), Blank::new("CHK-R", mirror(&cheek))]
    };
    for b in &mut cheeks {
        b.set_f64("depth", d);
        b.set("seamed", c.seamed);
        b.set("role", "cheek");
        b.set("seam_kinds", json!([c_kind]));
        b.set("seam_gender", piece_gender(&[c_kind.to_string()]));
    }
    let wrap_why = if geo.why.is_empty() { "lengthen the legs or change the sizes".to_string() } else { geo.why.clone() };
    let splay = match seam.get("notch_splay_deg") {
        v if truthy(v) => num(seam, "notch_splay_deg", 2.0),
        _ => 2.0,
    };
    let chamfer = num(seam, "notch_chamfer_45", 0.0);
    let mut walls = Vec::new();
    // each run's (name, edges, developed length, breaks, end-A strip, laid end for end)
    let mut info: Vec<RunInfo> = Vec::new();
    let ng = groups.len();
    for (k, (op, run)) in groups.iter().enumerate() {
        if run.is_empty() {
            continue;
        }
        let nxt = &groups[(k + 1) % ng].0;
        let name = run_name(run)?;
        let (ln, mut divs) = run_dev(run, std)?;
        let rev = geo.reverse_runs.contains(&name);
        let (e1, e2) = if rev { (nxt.end.as_ref().unwrap(), op.end.as_ref().unwrap()) } else { (op.end.as_ref().unwrap(), nxt.end.as_ref().unwrap()) };
        if rev {
            divs = divs.iter().rev().map(|dv| ln - dv).collect();
        }
        let kw = WrapKw {
            seamed: c.seamed,
            pocket: c.pocket,
            lap: c.lap,
            relief: c.relief,
            ea: pocket_end(e1.e),
            eb: pocket_end(e2.e),
            a_a: e1.a,
            a_b: e2.a,
            clip_a: e1.clip,
            clip_b: e2.clip,
            taper_t: Some(wrap_taper(e1.e, e1.park_t)),
            taper_tb: Some(wrap_taper(e2.e, e2.park_t)),
            chain_a: e1.chain,
            chain_b: e2.chain,
            chamfer_45: chamfer,
            splay_deg: splay,
        };
        let mut b = wrapper_blank(&name, ln, d, &kw, &divs).map_err(|ex| format!("the {name} wrapper cannot be cut at {} long: {ex} - lengthen the legs or shorten the connectors", shop_inches(ln)))?;
        check_piece(&b.outline, &format!("{name} wrapper"), &wrap_why)?;
        b.set("seamed", c.seamed);
        b.set_f64("pocket", if c.seamed { c.pocket } else { 0.0 });
        b.set("role", "wrapper");
        b.set("piece", name.clone());
        b.set_f64("dev_len", ln);
        let kinds: Vec<&str> = if c.seamed {
            vec![role_kind(seam, 'a', &seam_key)]
        } else if c.lap > 0.0 {
            vec!["lap", "plain"]
        } else {
            vec!["plain"]
        };
        let ks: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
        b.set("seam_kinds", json!(ks));
        b.set("seam_gender", piece_gender(&ks));
        walls.push(b);
        info.push((name, run.clone(), ln, divs, e1.a, rev));
    }
    // the seam map: each cheek run that meets a wrapper (its net line, middle off its
    // kinks) against that wrapper's long edges; the mirrored right cheek reflected
    let joints = {
        use crate::patterns::gap2::loft::py_sum;
        use crate::seam_map::{EdgeOpts, mirrored_x, pair, seam_edge, set_edges, shifted};
        let mv = |p: XY| (p.0 - x0, p.1 - y0);
        let (c0, c1) = (cheeks[0].name.clone(), cheeks[1].name.clone());
        let mut base = Vec::new();
        for (name, run, _, _, _, _) in &info {
            let mut net = vec![mv(run[0].p0)];
            for e in run {
                if e.arc {
                    net.extend(e.samples(3.0)?.into_iter().skip(1).map(mv));
                } else {
                    net.push(mv(e.p1));
                }
            }
            let mut stations = Vec::new();
            let mut st = 0.0;
            for i in 0..run.len().saturating_sub(1) {
                st += run[i].length();
                if junction(&run[i], &run[i + 1])?.0 != "smooth" {
                    stations.push(st);
                }
            }
            let mids: Vec<XY> = run.iter().map(|e| e.nrm(e.length() / 2.0)).collect::<Res<_>>()?;
            let hint = (py_sum(mids.iter().map(|m| m.0)), py_sum(mids.iter().map(|m| m.1)));
            let o = EdgeOpts { out: Some(hint), avoid: if stations.is_empty() { None } else { Some(stations) }, net_len: Some(py_sum(run.iter().map(|e| e.length()))), ..Default::default() };
            base.push(seam_edge(&c0, &name.to_lowercase(), c_kind, &seam_key, if c.seamed { c.tab } else { 0.0 }, None, &net, &o)?);
        }
        let other: Vec<Value> = if symmetric {
            base.iter().map(|e| {
                let mut e = e.clone();
                e["piece"] = Value::String(c1.clone());
                e
            }).collect()
        } else {
            shifted(&mirrored_x(&base, Some(&c1)), cb[2], 0.0 - cb[1])
        };
        set_edges(&mut cheeks[0], base);
        set_edges(&mut cheeks[1], other);
        let mut pairs = Vec::new();
        for (wb, (name, _, ln, divs, a1, rev)) in walls.iter_mut().zip(&info) {
            crate::patterns::square_elbow::wrap_edges(wb, *ln, d, (c.seamed, c.pocket, c.lap, *a1), seam, &seam_key, if divs.is_empty() { None } else { Some(divs.clone()) })?;
            let (lft, rgt) = if *rev { ("right", "left") } else { ("left", "right") };
            pairs.push(pair((&c0, &name.to_lowercase()), (name, lft)));
            pairs.push(pair((&c1, &name.to_lowercase()), (name, rgt)));
        }
        let mut all: Vec<Blank> = cheeks.iter().chain(walls.iter()).cloned().collect();
        let mut j = crate::seam_map::link(&mut all, &pairs, &seam_key)?;
        let nc = cheeks.len();
        cheeks = all[..nc].to_vec();
        walls = all[nc..].to_vec();
        if !c.seamed {
            for x in &mut j {
                x["family"] = Value::String("weld".into());
            }
        }
        j
    };
    let label = seam.get("label").map(crate::pipeline::py_str).unwrap_or_else(|| seam_key.clone());
    let mut notes = geo.notes.clone();
    notes.push(if c.seamed {
        format!("seamed ({label}): male tab on every cheek edge that meets a wrapper, female pocket on both long edges of every wrapper; kinks cut by the square elbow's measured corner rule, wrappers V-notched at each break")
    } else {
        format!("weld/lap construction ({label})")
    });
    let mut res = PatternResult::new(&geo.pattern);
    res.blanks = cheeks;
    res.blanks.extend(walls);
    res.notes = notes;
    res.warnings = geo.warnings.clone();
    res.kind = geo.kind.clone();
    res.joints = joints;
    res.construction = Some(geo.pattern.clone());
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D picture
// ---------------------------------------------------------------------------------

/// Triangulate a simple counter-clockwise polygon (indices).
fn ear_clip(poly: &[XY]) -> Vec<[usize; 3]> {
    let n = poly.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris = Vec::new();
    let inside = |p: XY, a: XY, b: XY, c: XY| {
        let d1 = v_cross(v_sub(b, a), v_sub(p, a));
        let d2 = v_cross(v_sub(c, b), v_sub(p, b));
        let d3 = v_cross(v_sub(a, c), v_sub(p, c));
        d1 >= -1e-12 && d2 >= -1e-12 && d3 >= -1e-12
    };
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * n * n {
        guard += 1;
        let m = idx.len();
        let mut cut = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (poly[i0], poly[i1], poly[i2]);
            if v_cross(v_sub(b, a), v_sub(c, b)) <= 1e-12 {
                continue;
            }
            if idx.iter().any(|&j| j != i0 && j != i1 && j != i2 && inside(poly[j], a, b, c)) {
                continue;
            }
            tris.push([i0, i1, i2]);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut {
            // a degenerate sliver: drop a collinear vertex and go on
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

/// The fitting as a closed shell: cheek plates at +/- depth/2 and the wrapper surfaces
/// round every wall edge (the openings are left open).
pub(crate) fn mesh_from_geo(geo: &Geo, type_name: &str) -> Res<crate::mesh3d::Mesh3D> {
    let half = geo.depth / 2.0;
    let mut bld = crate::mesh3d::B::default();
    let mut pts: Vec<XY> = Vec::new();
    let mut is_open: Vec<bool> = Vec::new();
    for e in &geo.edges {
        let s = e.samples(4.0)?;
        for p in &s[..s.len() - 1] {
            pts.push(*p);
            is_open.push(e.is_open());
        }
    }
    let n = pts.len();
    let area2 = py_sum((0..n).map(|i| v_cross(pts[i], pts[(i + 1) % n])));
    if area2 < 0.0 {
        // keep the walk counter-clockwise; the edge flag belongs to the edge ending at each point
        pts.reverse();
        is_open.reverse();
        is_open.rotate_left(1);
    }
    for i in 0..n {
        if is_open[i] {
            continue;
        }
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        bld.add_quad((a.0, a.1, -half), (b.0, b.1, -half), (b.0, b.1, half), (a.0, a.1, half), "WRAPPER");
    }
    for [i0, i1, i2] in ear_clip(&pts) {
        let (p0, p1, p2) = (pts[i0], pts[i1], pts[i2]);
        bld.add_tri((p0.0, p0.1, half), (p1.0, p1.1, half), (p2.0, p2.1, half), "CHEEK");
        bld.add_tri((p0.0, p0.1, -half), (p2.0, p2.1, -half), (p1.0, p1.1, -half), "CHEEK");
    }
    let ops: Vec<&Edge> = geo.edges.iter().filter(|e| e.is_open()).collect();
    Ok(bld.mesh(
        type_name,
        crate::mesh3d::KIND_TRUE,
        vec![
            ("openings", json!(ops.len())),
            ("depth", crate::mesh3d::f(geo.depth)),
            ("opening_widths", Value::Array(ops.iter().map(|e| crate::mesh3d::f(crate::nest::py_round(e.width, 6))).collect())),
        ],
    ))
}
