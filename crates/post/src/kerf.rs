//! Kerf offset: the cut path moved off the part by half the beam's width.
//!
//! A beam burns away a slot `kerf` wide centred on its path: cut on the nominal outline,
//! a part comes out kerf/2 small all round and a hole kerf/2 big. A machine whose
//! controller does not compensate (kerf mode "software") gets its path offset here, outer
//! contours outward and holes inward - always to the scrap side - by kerf / 2.
//!
//! Exact on lines and arcs: a line moves sideways, an arc changes radius (one that would
//! shrink to nothing drops out); at a convex corner the beam swings round the part's
//! corner on an arc of radius kerf/2 centred on it, so the part keeps its sharp corner; at
//! a concave corner the two offset entities are trimmed to where they meet, nearest the
//! original corner; an entity whose trimmed piece runs backwards (a feature smaller than
//! the kerf) drops out and its neighbours are joined again; a zero-width slit (out and
//! back on one line) is cut on its line. Open paths are never offset.

use almostcam_engine::geometry::{Arc, Entity, Line, Pt, py_hypot};

const EPS: f64 = 1e-9;

fn unit(dx: f64, dy: f64) -> (f64, f64) {
    let n = py_hypot(dx, dy);
    if n > EPS { (dx / n, dy / n) } else { (0.0, 0.0) }
}

pub fn start(e: &Entity) -> Pt {
    e.endpoints().0
}

pub fn end(e: &Entity) -> Pt {
    e.endpoints().1
}

fn arc_tangent(a: &Arc, deg: f64) -> (f64, f64) {
    let t = deg.to_radians();
    let s = if a.sweep_deg() > 0.0 { 1.0 } else { -1.0 };
    (-t.sin() * s, t.cos() * s)
}

/// The unit direction of travel where `e` starts.
pub fn tangent_start(e: &Entity) -> (f64, f64) {
    match e {
        Entity::Line(l) => unit(l.b.x - l.a.x, l.b.y - l.a.y),
        Entity::Arc(a) => arc_tangent(a, a.start_deg),
    }
}

/// The unit direction of travel where `e` ends.
pub fn tangent_end(e: &Entity) -> (f64, f64) {
    match e {
        Entity::Line(l) => unit(l.b.x - l.a.x, l.b.y - l.a.y),
        Entity::Arc(a) => arc_tangent(a, a.end_deg),
    }
}

/// `e` moved `d` to its left (d < 0 = right); `None` when it collapses.
fn offset_entity(e: &Entity, d: f64) -> Option<Entity> {
    if d == 0.0 {
        return Some(*e);
    }
    match e {
        Entity::Line(l) => {
            let (tx, ty) = unit(l.b.x - l.a.x, l.b.y - l.a.y);
            let (nx, ny) = (-ty * d, tx * d);
            Some(Line::new(Pt::new(l.a.x + nx, l.a.y + ny), Pt::new(l.b.x + nx, l.b.y + ny)).into())
        }
        Entity::Arc(a) => {
            // left of a counter-clockwise arc is toward the centre
            let s = if a.sweep_deg() > 0.0 { 1.0 } else { -1.0 };
            let r = a.radius - s * d;
            if r <= 1e-6 {
                return None;
            }
            Some(Arc::new(a.center, r, a.start_deg, a.end_deg).into())
        }
    }
}

/// True for each line that is half of a zero-width out-and-back slit.
fn slit_flags(ents: &[Entity]) -> Vec<bool> {
    let n = ents.len();
    let mut flags = vec![false; n];
    for i in 0..n {
        let (Entity::Line(a), Entity::Line(b)) = (&ents[i], &ents[(i + 1) % n]) else { continue };
        let (ta, tb) = (tangent_end(&ents[i]), tangent_start(&ents[(i + 1) % n]));
        if ta.0 * tb.0 + ta.1 * tb.1 > -0.99999 {
            continue;
        }
        // collinear: b's far end lies on a's line
        let cx = (b.b.x - a.a.x) * ta.1 - (b.b.y - a.a.y) * ta.0;
        if cx.abs() < 1e-6 {
            flags[i] = true;
            flags[(i + 1) % n] = true;
        }
    }
    flags
}

fn line_line(p1: Pt, d1: (f64, f64), p2: Pt, d2: (f64, f64)) -> Option<Pt> {
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((p2.x - p1.x) * d2.1 - (p2.y - p1.y) * d2.0) / den;
    Some(Pt::new(p1.x + d1.0 * t, p1.y + d1.1 * t))
}

fn line_circle(p: Pt, d: (f64, f64), c: Pt, r: f64) -> Vec<Pt> {
    let (fx, fy) = (p.x - c.x, p.y - c.y);
    let b = fx * d.0 + fy * d.1;
    let cc = fx * fx + fy * fy - r * r;
    let disc = b * b - cc;
    if disc < -1e-12 {
        return Vec::new();
    }
    let disc = disc.max(0.0).sqrt();
    [-b - disc, -b + disc].iter().map(|t| Pt::new(p.x + d.0 * t, p.y + d.1 * t)).collect()
}

fn circle_circle(c1: Pt, r1: f64, c2: Pt, r2: f64) -> Vec<Pt> {
    let (dx, dy) = (c2.x - c1.x, c2.y - c1.y);
    let dd = py_hypot(dx, dy);
    if dd < 1e-12 || dd > r1 + r2 + 1e-9 || dd < (r1 - r2).abs() - 1e-9 {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + dd * dd) / (2.0 * dd);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let (mx, my) = (c1.x + a * dx / dd, c1.y + a * dy / dd);
    vec![Pt::new(mx - h * dy / dd, my + h * dx / dd), Pt::new(mx + h * dy / dd, my - h * dx / dd)]
}

fn intersections(a: &Entity, b: &Entity) -> Vec<Pt> {
    let dir = |l: &Line| unit(l.b.x - l.a.x, l.b.y - l.a.y);
    match (a, b) {
        (Entity::Line(p), Entity::Line(q)) => line_line(p.a, dir(p), q.a, dir(q)).into_iter().collect(),
        (Entity::Line(p), Entity::Arc(q)) => line_circle(p.a, dir(p), q.center, q.radius),
        (Entity::Arc(p), Entity::Line(q)) => line_circle(q.a, dir(q), p.center, p.radius),
        (Entity::Arc(p), Entity::Arc(q)) => circle_circle(p.center, p.radius, q.center, q.radius),
    }
}

fn ang(c: Pt, p: Pt) -> f64 {
    (p.y - c.y).atan2(p.x - c.x).to_degrees()
}

/// `e` trimmed or extended to end at `p` (on its own curve); `None` when the new piece
/// runs backwards.
fn with_end(e: &Entity, p: Pt) -> Option<Entity> {
    match e {
        Entity::Line(l) => {
            let (ox, oy) = (l.b.x - l.a.x, l.b.y - l.a.y);
            if (p.x - l.a.x) * ox + (p.y - l.a.y) * oy <= EPS {
                return None;
            }
            Some(Line::new(l.a, p).into())
        }
        Entity::Arc(a) => {
            let mut t = ang(a.center, p);
            let sw = a.sweep_deg();
            while t - a.end_deg > 180.0 {
                t -= 360.0;
            }
            while t - a.end_deg < -180.0 {
                t += 360.0;
            }
            let new = t - a.start_deg;
            if new * sw <= 1e-9 || new.abs() > 360.0 {
                return None;
            }
            Some(Arc::new(a.center, a.radius, a.start_deg, t).into())
        }
    }
}

fn with_start(e: &Entity, p: Pt) -> Option<Entity> {
    match e {
        Entity::Line(l) => {
            let (ox, oy) = (l.b.x - l.a.x, l.b.y - l.a.y);
            if (l.b.x - p.x) * ox + (l.b.y - p.y) * oy <= EPS {
                return None;
            }
            Some(Line::new(p, l.b).into())
        }
        Entity::Arc(a) => {
            let mut t = ang(a.center, p);
            let sw = a.sweep_deg();
            while t - a.start_deg > 180.0 {
                t -= 360.0;
            }
            while t - a.start_deg < -180.0 {
                t += 360.0;
            }
            let new = a.end_deg - t;
            if new * sw <= 1e-9 || new.abs() > 360.0 {
                return None;
            }
            Some(Arc::new(a.center, a.radius, t, a.end_deg).into())
        }
    }
}

fn dist(a: Pt, b: Pt) -> f64 {
    py_hypot(a.x - b.x, a.y - b.y)
}

/// The closed loop `ents` (in travel order) offset by `d` to its left (`left`) or right,
/// in the same travel order. A full circle just changes radius; a loop that cannot be
/// offset is cut as it is.
pub fn offset_closed(ents: &[Entity], d: f64, left: bool) -> Vec<Entity> {
    if d <= 0.0 || ents.is_empty() {
        return ents.to_vec();
    }
    let s = if left { 1.0 } else { -1.0 };
    if let [e @ Entity::Arc(_)] = ents {
        return vec![offset_entity(e, s * d).unwrap_or(*e)];
    }
    let slit = slit_flags(ents);
    let mut keep: Vec<(Entity, usize)> = ents.iter().enumerate().filter_map(|(i, e)| offset_entity(e, if slit[i] { 0.0 } else { s * d }).map(|o| (o, i))).collect();
    for _ in 0..ents.len() + 2 {
        match join(&keep, ents, &slit, d, s) {
            Ok(out) => return out,
            Err(bad) => {
                keep = keep.into_iter().enumerate().filter(|(j, _)| !bad.contains(j)).map(|(_, k)| k).collect();
                if keep.len() < 2 {
                    break;
                }
            }
        }
    }
    ents.to_vec()
}

/// Consecutive offset entities joined: the loop, or the indexes into `keep` that ran
/// backwards.
fn join(keep: &[(Entity, usize)], ents: &[Entity], slit: &[bool], d: f64, s: f64) -> Result<Vec<Entity>, Vec<usize>> {
    let n = keep.len();
    let ne = ents.len();
    let mut cur: Vec<Entity> = keep.iter().map(|k| k.0).collect();
    let mut inserts: Vec<Option<Entity>> = vec![None; n];
    let mut bad: Vec<usize> = Vec::new();
    for j in 0..n {
        let (ia, ib) = (keep[j].1, keep[(j + 1) % n].1);
        let (a_e, b_e) = (cur[j], cur[(j + 1) % n]);
        let (ea, sb) = (end(&a_e), start(&b_e));
        if dist(ea, sb) < 1e-9 {
            continue;
        }
        // the original corner between them (the end of ents[ia] when they are
        // neighbours; else the middle of the dropped run)
        let neighbours = (ia + 1) % ne == ib;
        let v = if neighbours { end(&ents[ia]) } else { Pt::new((ea.x + sb.x) / 2.0, (ea.y + sb.y) / 2.0) };
        let (ta, tb) = (tangent_end(&ents[ia]), tangent_start(&ents[ib]));
        let cross = ta.0 * tb.1 - ta.1 * tb.0;
        let dot = ta.0 * tb.0 + ta.1 * tb.1;
        let nominal = slit[ia] || slit[ib];
        let concave = s * cross > 1e-9;
        if !nominal && !concave && neighbours && (dist(ea, v) - d).abs() < 1e-6 && (dist(sb, v) - d).abs() < 1e-6 {
            let (a0, a1) = (ang(v, ea), ang(v, sb));
            let sgn = if cross.abs() < 1e-9 && dot < 0.0 {
                -s
            } else if cross > 0.0 {
                1.0
            } else {
                -1.0
            };
            let mut sw = a1 - a0;
            while sw * sgn <= 0.0 {
                sw += 360.0 * sgn;
            }
            while sw.abs() > 360.0 {
                sw -= 360.0 * sgn;
            }
            inserts[j] = Some(Arc::new(v, d, a0, a0 + sw).into());
            continue;
        }
        let mut best: Option<(f64, Entity, Entity)> = None;
        for q in intersections(&a_e, &b_e) {
            let dq = dist(q, v);
            if dq > 40.0 * d + 1e-6 {
                continue;
            }
            let (Some(na), Some(nb)) = (with_end(&a_e, q), with_start(&b_e, q)) else { continue };
            if best.as_ref().is_none_or(|b| dq < b.0) {
                best = Some((dq, na, nb));
            }
        }
        if let Some((_, na, nb)) = best {
            cur[j] = na;
            cur[(j + 1) % n] = nb;
            continue;
        }
        if concave && !nominal {
            // no meeting point: one of the two is shorter than the kerf
            bad.push(if a_e.length() <= b_e.length() { j } else { (j + 1) % n });
            continue;
        }
        inserts[j] = Some(Line::new(ea, sb).into());
    }
    if !bad.is_empty() {
        return Err(bad);
    }
    let mut out = Vec::new();
    for j in 0..n {
        out.push(cur[j]);
        out.extend(inserts[j]);
    }
    // continuity after the trims: a trim of B at one join moves the start an earlier
    // insert used, so the connectors are rebuilt
    let mut fixed: Vec<Entity> = Vec::new();
    for e in out {
        if let Some(last) = fixed.last() {
            let (pe, ps) = (end(last), start(&e));
            if dist(pe, ps) > 1e-7 {
                fixed.push(Line::new(pe, ps).into());
            }
        }
        fixed.push(e);
    }
    if let (Some(last), Some(first)) = (fixed.last(), fixed.first()) {
        let (pe, ps) = (end(last), start(first));
        if dist(pe, ps) > 1e-7 {
            fixed.push(Line::new(pe, ps).into());
        }
    }
    Ok(fixed)
}
