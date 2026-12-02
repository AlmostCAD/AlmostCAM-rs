//! The custom part: an outline and holes the item carries (read from a DXF by the
//! program), cut exactly as drawn - no allowances, no notch pass. The outline is wound
//! clockwise and the holes counter-clockwise; `mirror` turns the part over.
//!
//! An item's shapes are plain lists: `["L", x0, y0, x1, y1]`, `["A", cx, cy, r, a0, a1]`
//! (a0 > a1 = walked clockwise) or one `["C", cx, cy, r]`.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Entity, Line, Path, Pt};
use crate::job::{Item, JobError};
use crate::patterns::cutouts::{circle, orient_ccw, path_area, path_bbox};
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{as_f64, truthy};
use serde_json::{Value, json};

type P2 = (f64, f64);

/// One drawn piece: a line (a, b) or an arc (centre, r, low, high degrees), and whether
/// the walk runs it backwards.
pub(crate) enum Prim {
    L(P2, P2),
    A(P2, f64, f64, f64),
}

pub(crate) fn pt_on(c: P2, r: f64, deg: f64) -> P2 {
    let a = deg.to_radians();
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

pub(crate) fn ends(p: &Prim) -> (P2, P2) {
    match *p {
        Prim::L(a, b) => (a, b),
        Prim::A(c, r, a0, a1) => (pt_on(c, r, a0), pt_on(c, r, a1)),
    }
}

pub(crate) fn mid(p: &Prim) -> P2 {
    match *p {
        Prim::L(a, b) => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        Prim::A(c, r, a0, a1) => pt_on(c, r, (a0 + a1) / 2.0),
    }
}

/// The arc through p, m, q walked p -> m -> q, or `None` when they are in a line.
fn three_arc(p: P2, m: P2, q: P2) -> Option<Arc> {
    let ((ax, ay), (bx, by), (cx, cy)) = (p, m, q);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return None;
    }
    let ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
    let r = crate::geometry::py_hypot(ax - ux, ay - uy);
    let a0 = (ay - uy).atan2(ax - ux).to_degrees();
    let mut a1 = (cy - uy).atan2(cx - ux).to_degrees();
    if (bx - ax) * (cy - by) - (by - ay) * (cx - bx) > 0.0 {
        while a1 <= a0 {
            a1 += 360.0;
        }
    } else {
        while a1 >= a0 {
            a1 -= 360.0;
        }
    }
    Some(Arc::new(Pt::new(ux, uy), r, a0, a1))
}

/// The plain lists back into a closed path, corners snapped.
pub fn segments_to_path(segs: Option<&Value>, what: &str) -> Result<Path, String> {
    let segs = segs.and_then(Value::as_array).filter(|s| !s.is_empty()).ok_or_else(|| format!("the {what} has no pieces"))?;
    let bad = |s: &Value| {
        let t = crate::patterns::face_split::py_repr(s);
        format!("the {what} carries a piece that is not a line, an arc or a circle: {}", t.chars().take(60).collect::<String>())
    };
    let mut items: Vec<(Prim, bool)> = Vec::new();
    for s in segs {
        let a = s.as_array().ok_or_else(|| bad(s))?;
        let nums = |k: usize| -> Result<Vec<f64>, String> {
            let v: Option<Vec<f64>> = a.iter().skip(1).take(k).map(as_f64).collect();
            v.filter(|v| v.len() == k && v.iter().all(|x| x.is_finite())).ok_or_else(|| bad(s))
        };
        match a.first().and_then(Value::as_str) {
            Some("C") => {
                if segs.len() != 1 {
                    return Err(format!("the {what} mixes a full circle with other pieces"));
                }
                let v = nums(3).map_err(|_| format!("the {what} has a circle without a size"))?;
                if v[2] <= 0.0 {
                    return Err(format!("the {what} has a circle without a size"));
                }
                return Ok(circle((v[0], v[1]), v[2]));
            }
            Some("L") => {
                let v = nums(4)?;
                items.push((Prim::L((v[0], v[1]), (v[2], v[3])), false));
            }
            Some("A") => {
                let v = nums(5)?;
                if v[2] <= 0.0 {
                    return Err(bad(s));
                }
                if v[4] >= v[3] {
                    items.push((Prim::A((v[0], v[1]), v[2], v[3], v[4]), false));
                } else {
                    items.push((Prim::A((v[0], v[1]), v[2], v[4], v[3]), true));
                }
            }
            _ => return Err(bad(s)),
        }
    }
    if items.len() < 2 {
        return Err(format!("the {what} is one piece - a closed shape needs at least two lines or arcs (or one circle)"));
    }
    let path = loop_path(&items);
    let gap = path.continuity_error();
    if gap > 5e-5 {
        return Err(format!("the {what} does not close (a {gap:.4}in gap between its pieces)"));
    }
    Ok(path)
}

/// A closed path from pieces in walking order (each maybe walked backwards), every corner
/// snapped to the middle of the two ends that meet there; an arc is redrawn through its
/// two corners and its own middle.
pub(crate) fn loop_path(items: &[(Prim, bool)]) -> Path {
    let n = items.len();
    let ori: Vec<(P2, P2)> = items.iter().map(|(p, rev)| {
        let (a, b) = ends(p);
        if *rev { (b, a) } else { (a, b) }
    }).collect();
    let nodes: Vec<P2> = (0..n).map(|i| {
        let (e, s) = (ori[i].1, ori[(i + 1) % n].0);
        ((e.0 + s.0) / 2.0, (e.1 + s.1) / 2.0)
    }).collect();
    let mut ents: Vec<Entity> = Vec::new();
    for (i, (p, _)) in items.iter().enumerate() {
        let (a, b) = (nodes[(i + n - 1) % n], nodes[i]);
        let line = Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1));
        ents.push(match p {
            Prim::L(..) => line.into(),
            Prim::A(..) => three_arc(a, mid(p), b).map_or(line.into(), Entity::Arc),
        });
    }
    Path::new(ents, true)
}

fn mirror_path(p: &Path) -> Path {
    let ents = p
        .entities
        .iter()
        .map(|e| match e {
            Entity::Line(l) => Line::new(Pt::new(-l.a.x, l.a.y), Pt::new(-l.b.x, l.b.y)).into(),
            Entity::Arc(a) => Entity::Arc(Arc::new(Pt::new(-a.center.x, a.center.y), a.radius, 180.0 - a.start_deg, 180.0 - a.end_deg)),
        })
        .collect();
    Path::new(ents, p.closed)
}

pub(crate) fn orient_cw(p: Path) -> Path {
    if path_area(&p) > 0.0 { Path::new(p.entities.iter().rev().map(Entity::reversed).collect(), p.closed) } else { p }
}

/// (outline clockwise, holes counter-clockwise), mirrored if asked, the outline's
/// lower-left corner at 0, 0.
pub fn part_paths(item: &Item) -> Result<(Path, Vec<Path>), String> {
    let name = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "custom part".into());
    if !item.get("outline").is_some_and(|v| truthy(Some(v))) {
        return Err(format!("{name}: the custom part has no outline - load a DXF file that holds one closed shape"));
    }
    let named = |e: String| format!("{name}: {e}");
    let mut outline = segments_to_path(item.get("outline"), "outline").map_err(named)?;
    let mut holes = Vec::new();
    match item.get("holes") {
        None | Some(Value::Null) => {}
        Some(Value::Array(hs)) => {
            for (i, h) in hs.iter().enumerate() {
                holes.push(segments_to_path(Some(h), &format!("hole {}", i + 1)).map_err(named)?);
            }
        }
        Some(v) if !truthy(Some(v)) => {}
        Some(_) => return Err(named("the holes must be a list of closed shapes".into())),
    }
    if truthy(item.get("mirror")) {
        outline = mirror_path(&outline);
        holes = holes.iter().map(mirror_path).collect();
    }
    let b = path_bbox(&outline);
    let outline = orient_cw(outline.moved(-b[0], -b[1]));
    let holes = holes.into_iter().map(|h| orient_ccw(h.moved(-b[0], -b[1]))).collect();
    Ok((outline, holes))
}

/// The custom part as a job item.
pub fn dxf_part_blanks(item: &Item) -> Result<ItemOutput, JobError> {
    let (outline, holes) = part_paths(item).map_err(JobError::new)?;
    let [x0, y0, x1, y1] = path_bbox(&outline);
    let mut b = Blank::new("CUSTOM PART", outline);
    let nh = holes.len();
    b.holes = holes;
    b.meta.insert("net_box".into(), json!([x0, y0, x1, y1]));
    let mut res = PatternResult::new("dxf_part");
    res.notes.push(format!(
        "Custom part {} x {}, {nh} hole(s){}",
        shop_inches(x1 - x0),
        shop_inches(y1 - y0),
        if truthy(item.get("mirror")) { ", turned over (mirror)" } else { "" }
    ));
    res.blanks.push(b);
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    res.warnings.push("FIRST ARTICLE: a custom part is cut exactly as drawn in the DXF - no allowances, notches or bend deductions are added; check the size of the first piece against the drawing".into());
    let part = item.get("part_name").map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mark = part.or_else(|| item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)).unwrap_or_else(|| "PART".into());
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
