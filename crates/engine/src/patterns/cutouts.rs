//! The flat blank (a plain width x length sheet) and cut-outs: circles, rectangles and
//! obrounds cut as holes in a flat piece.
//!
//! A cut-out's x, y are its centre in inches from the lower-left corner of the piece's
//! net area. It must sit wholly inside the net area, cross no cut edge and no other hole
//! (refused by name). Only flat pieces take cut-outs; a folded fitting's hole is not
//! built yet (refused by name).

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Entity, Line, Path, Pt};
use crate::job::{Item, JobError, item_num, item_str};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::as_f64;
use serde_json::Value;

/// The item types that take cut-outs.
pub const CUTOUT_TYPES: &[&str] = &["blank", "panel", "end_cap", "dxf_part"];

const FLATTEN_TOL: f64 = 0.002;

type P2 = (f64, f64);

pub(crate) fn circle(c: P2, r: f64) -> Path {
    Path::new(vec![Arc::new(Pt::new(c.0, c.1), r, 0.0, 360.0).into()], true)
}

/// One cut-out as a closed path (counter-clockwise), or why it is not one.
pub fn cutout_path(cut: &Value, name: &str, n: usize) -> Result<Path, String> {
    let label = format!("{name}: cutout {n}");
    let Some(c) = cut.as_object() else { return Err(format!("{label} must be a set of named fields (shape, x, y, ...)")) };
    let raw = c.get("shape").map(crate::pipeline::py_str).unwrap_or_default();
    let mut shape = if c.get("shape").is_some_and(|v| !v.is_null()) { raw.trim().to_lowercase() } else { String::new() };
    if matches!(shape.as_str(), "round" | "hole") {
        shape = "circle".into();
    }
    if matches!(shape.as_str(), "rectangle" | "square") {
        shape = "rect".into();
    }
    if shape == "slot" {
        shape = "obround".into();
    }
    if !matches!(shape.as_str(), "circle" | "rect" | "obround") {
        let said = match c.get("shape") {
            None | Some(Value::Null) => "None".to_string(),
            Some(Value::String(s)) => format!("'{s}'"),
            Some(v) => v.to_string(),
        };
        return Err(format!("{label}: shape {said} is not one - choose circle, rect or obround"));
    }
    let num = |key: &str, words: &str, positive: bool| -> Result<f64, String> {
        let v = c.get(key);
        let f = match v {
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            Some(Value::Bool(_)) | None | Some(Value::Null) => None,
            Some(v) => as_f64(v),
        };
        let Some(f) = f else {
            let said = match v {
                None | Some(Value::Null) => "None".to_string(),
                Some(Value::String(s)) => format!("'{s}'"),
                Some(v) => v.to_string(),
            };
            return Err(format!("{label} ({shape}): {words} {said} is not a number"));
        };
        if !f.is_finite() || (positive && f <= 0.0) {
            return Err(format!("{label} ({shape}): {words} must be {}", if positive { "more than 0" } else { "a number" }));
        }
        Ok(f)
    };
    let x = num("x", "x (centre, from the left net edge)", false)?;
    let y = num("y", "y (centre, from the bottom net edge)", false)?;
    if shape == "circle" {
        return Ok(circle((x, y), num("dia", "diameter", true)? / 2.0));
    }
    let w = num("w", "width", true)?;
    let h = num("h", "height", true)?;
    let (x0, y0, x1, y1) = (x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0);
    if shape == "rect" {
        return Ok(Path::polygon(&[Pt::new(x0, y0), Pt::new(x1, y0), Pt::new(x1, y1), Pt::new(x0, y1)]));
    }
    let r = w.min(h) / 2.0;
    if (w - h).abs() < 1e-9 {
        return Ok(circle((x, y), r));
    }
    let ents: Vec<Entity> = if w > h {
        let (a, b) = (x0 + r, x1 - r);
        vec![
            Line::new(Pt::new(a, y0), Pt::new(b, y0)).into(),
            Arc::new(Pt::new(b, y), r, -90.0, 90.0).into(),
            Line::new(Pt::new(b, y1), Pt::new(a, y1)).into(),
            Arc::new(Pt::new(a, y), r, 90.0, 270.0).into(),
        ]
    } else {
        let (a, b) = (y0 + r, y1 - r);
        vec![
            Line::new(Pt::new(x1, a), Pt::new(x1, b)).into(),
            Arc::new(Pt::new(x, b), r, 0.0, 180.0).into(),
            Line::new(Pt::new(x0, b), Pt::new(x0, a)).into(),
            Arc::new(Pt::new(x, a), r, 180.0, 360.0).into(),
        ]
    };
    Ok(Path::new(ents, true))
}

/// Exact signed area (positive counter-clockwise), arcs by their circular segments.
pub(crate) fn path_area(p: &Path) -> f64 {
    let mut a = 0.0;
    for e in &p.entities {
        let (s, t) = e.endpoints();
        a += (s.x * t.y - t.x * s.y) / 2.0;
        if let Entity::Arc(r) = e {
            let th = r.sweep_deg().to_radians();
            a += r.radius * r.radius * (th - th.sin()) / 2.0;
        }
    }
    a
}

pub(crate) fn orient_ccw(p: Path) -> Path {
    if path_area(&p) > 0.0 { p } else { Path::new(p.entities.iter().rev().map(Entity::reversed).collect(), p.closed) }
}

/// Exact box (arc extremes found, not sampled).
pub(crate) fn path_bbox(p: &Path) -> [f64; 4] {
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for e in &p.entities {
        match e {
            Entity::Line(l) => {
                xs.extend([l.a.x, l.b.x]);
                ys.extend([l.a.y, l.b.y]);
            }
            Entity::Arc(r) => {
                let (lo, hi) = if r.start_deg <= r.end_deg { (r.start_deg, r.end_deg) } else { (r.end_deg, r.start_deg) };
                for a in [lo, hi] {
                    let q = r.point_at(a);
                    xs.push(q.x);
                    ys.push(q.y);
                }
                let mut k = (lo / 90.0).ceil();
                while k * 90.0 <= hi + 1e-12 {
                    let q = r.point_at(k * 90.0);
                    xs.push(q.x);
                    ys.push(q.y);
                    k += 1.0;
                }
            }
        }
    }
    let f = |v: &[f64], max: bool| v.iter().copied().fold(if max { f64::NEG_INFINITY } else { f64::INFINITY }, if max { f64::max } else { f64::min });
    [f(&xs, false), f(&ys, false), f(&xs, true), f(&ys, true)]
}

/// The closed path as a polygon (arcs chorded within `tol`), first point not repeated.
pub(crate) fn path_points(p: &Path, tol: f64) -> Vec<P2> {
    let mut pts = Vec::new();
    for e in &p.entities {
        match e {
            Entity::Line(l) => pts.push((l.a.x, l.a.y)),
            Entity::Arc(r) => {
                let sweep = r.sweep_deg();
                let rad = r.radius.max(1e-9);
                let step = 2.0 * (1.0 - (tol / rad).min(1.0)).max(0.0).acos();
                let n = 2usize.max((sweep.to_radians().abs() / step.max(1e-3)).ceil() as usize);
                for i in 0..n {
                    let q = r.point_at(r.start_deg + sweep * i as f64 / n as f64);
                    pts.push((q.x, q.y));
                }
            }
        }
    }
    pts
}

fn seg_cross(p1: P2, p2: P2, p3: P2, p4: P2) -> Option<P2> {
    let (d1x, d1y) = (p2.0 - p1.0, p2.1 - p1.1);
    let (d2x, d2y) = (p4.0 - p3.0, p4.1 - p3.1);
    let den = d1x * d2y - d1y * d2x;
    if den.abs() < 1e-14 {
        return None;
    }
    let t = ((p3.0 - p1.0) * d2y - (p3.1 - p1.1) * d2x) / den;
    let u = ((p3.0 - p1.0) * d1y - (p3.1 - p1.1) * d1x) / den;
    let eps = 1e-9;
    (eps < t && t < 1.0 - eps && eps < u && u < 1.0 - eps).then_some((p1.0 + t * d1x, p1.1 + t * d1y))
}

pub(crate) fn polys_cross(a: &[P2], b: &[P2]) -> Option<P2> {
    let bx = |v: &[P2]| {
        let f = |g: fn(&P2) -> f64, max: bool| v.iter().map(g).fold(if max { f64::NEG_INFINITY } else { f64::INFINITY }, if max { f64::max } else { f64::min });
        (f(|p| p.0, false), f(|p| p.0, true), f(|p| p.1, false), f(|p| p.1, true))
    };
    let ((ax0, ax1, ay0, ay1), (bx0, bx1, by0, by1)) = (bx(a), bx(b));
    if ax1 < bx0 || bx1 < ax0 || ay1 < by0 || by1 < ay0 {
        return None;
    }
    let (na, nb) = (a.len(), b.len());
    for i in 0..na {
        let (p1, p2) = (a[i], a[(i + 1) % na]);
        if p1.0.max(p2.0) < bx0 || p1.0.min(p2.0) > bx1 || p1.1.max(p2.1) < by0 || p1.1.min(p2.1) > by1 {
            continue;
        }
        for j in 0..nb {
            if let Some(hit) = seg_cross(p1, p2, b[j], b[(j + 1) % nb]) {
                return Some(hit);
            }
        }
    }
    None
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let d2 = dx * dx + dy * dy;
    if d2 < 1e-18 {
        return (p.0 - a.0).hypot(p.1 - a.1);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / d2).clamp(0.0, 1.0);
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

pub(crate) fn inside(pt: P2, poly: &[P2]) -> bool {
    let n = poly.len();
    let mut inn = false;
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (poly[i], poly[(i + 1) % n]);
        if seg_dist(pt, (x0, y0), (x1, y1)) < 1e-7 {
            return true;
        }
        if (y0 > pt.1) != (y1 > pt.1) && x0 + (pt.1 - y0) * (x1 - x0) / (y1 - y0) > pt.0 {
            inn = !inn;
        }
    }
    inn
}

fn hole_name(i: usize, p: &Path, what: &str) -> String {
    let [x0, y0, x1, y1] = path_bbox(p);
    let size = if matches!(p.entities.as_slice(), [Entity::Arc(_)]) { format!("dia {:.3}", x1 - x0) } else { format!("{:.3} x {:.3}", x1 - x0, y1 - y0) };
    format!("{what} {} ({size} at {:.3}, {:.3})", i + 1, (x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

fn every(v: &[P2], k: usize) -> Vec<P2> {
    v.iter().step_by(1.max(v.len() / k)).copied().collect()
}

/// Refuse a hole outside the outline, across its edge or another hole, or inside
/// another hole.
fn check_loops(name: &str, outline: &Path, holes: &[Path], what: &str) -> Result<(), String> {
    let op = path_points(outline, FLATTEN_TOL);
    let hp: Vec<Vec<P2>> = holes.iter().map(|h| path_points(h, FLATTEN_TOL)).collect();
    for (i, h) in holes.iter().enumerate() {
        let label = hole_name(i, h, what);
        if let Some(hit) = polys_cross(&hp[i], &op) {
            return Err(format!("{name}: {label} crosses the edge of the part near {:.3}, {:.3}", hit.0, hit.1));
        }
        if !every(&hp[i], 24).iter().all(|p| inside(*p, &op)) {
            return Err(format!("{name}: {label} is outside the part"));
        }
    }
    for i in 0..holes.len() {
        for j in i + 1..holes.len() {
            let (li, lj) = (hole_name(i, &holes[i], what), hole_name(j, &holes[j], what));
            if let Some(hit) = polys_cross(&hp[i], &hp[j]) {
                return Err(format!("{name}: {li} crosses {lj} near {:.3}, {:.3}", hit.0, hit.1));
            }
            if every(&hp[i], 12).iter().all(|p| inside(*p, &hp[j])) {
                return Err(format!("{name}: {li} lies inside {lj}"));
            }
            if every(&hp[j], 12).iter().all(|p| inside(*p, &hp[i])) {
                return Err(format!("{name}: {lj} lies inside {li}"));
            }
        }
    }
    Ok(())
}

/// The item's cut-outs as holes in a piece whose net area is `net_box`.
pub fn cutouts_for_piece(item: &Item, outline: &Path, net_box: [f64; 4], existing: &[Path]) -> Result<Vec<Path>, String> {
    let Some(cuts) = item.get("cutouts").filter(|v| crate::standards::truthy(Some(v))) else { return Ok(vec![]) };
    let name = item.get("name").filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
    let Some(cuts) = cuts.as_array() else { return Err(format!("{name}: cutouts must be a list")) };
    let [nx0, ny0, nx1, ny1] = net_box;
    let mut paths = Vec::new();
    for (i, c) in cuts.iter().enumerate() {
        let p = cutout_path(c, &name, i + 1)?.moved(nx0, ny0);
        let [bx0, by0, bx1, by1] = path_bbox(&p);
        let eps = 1e-6;
        if bx0 < nx0 + eps || by0 < ny0 + eps || bx1 > nx1 - eps || by1 > ny1 - eps {
            let shape = c.get("shape").map(crate::pipeline::py_str).unwrap_or_else(|| "None".into()).to_lowercase();
            return Err(format!(
                "{name}: cutout {} ({shape}, {:.3} x {:.3} at {:.3}, {:.3}) is not inside the piece - it must sit wholly inside the {:.3} x {:.3} net area, not touching an edge",
                i + 1,
                bx1 - bx0,
                by1 - by0,
                (bx0 + bx1) / 2.0 - nx0,
                (by0 + by1) / 2.0 - ny0,
                nx1 - nx0,
                ny1 - ny0
            ));
        }
        paths.push(orient_ccw(p));
    }
    let mut all = existing.to_vec();
    all.extend(paths.iter().cloned());
    check_loops(&name, outline, &all, "cutout")?;
    Ok(paths)
}

/// Cut the item's cut-outs in every piece it built (a flat type only).
pub fn apply_cutouts(out: &mut ItemOutput, item: &Item) -> Result<(), JobError> {
    let has = item.get("cutouts").is_some_and(|v| crate::standards::truthy(Some(v)));
    if !has {
        return Ok(());
    }
    let name = item.get("name").filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "item".into());
    let typ = item_str(item, "type", "straight_rect");
    if !CUTOUT_TYPES.contains(&typ) {
        return Err(JobError::new(format!(
            "{name}: cutouts are cut on flat pieces only (blank, panel, end cap, custom part) - a {} is folded, so a hole in it is not built yet",
            typ.replace('_', " ")
        )));
    }
    let mut done: Option<Vec<Path>> = None;
    for b in &mut out.blanks {
        let nb = match b.meta.remove("net_box").and_then(|v| v.as_array().cloned()) {
            Some(a) if a.len() == 4 => [0, 1, 2, 3].map(|k| a[k].as_f64().unwrap_or(0.0)),
            _ => b.outline.bbox(),
        };
        if done.is_none() {
            done = Some(cutouts_for_piece(item, &b.outline, nb, &b.holes).map_err(JobError::new)?);
        }
        b.holes.extend(done.iter().flatten().cloned());
    }
    if let Some(d) = &done {
        out.notes.push(format!("{} cutout(s) cut as holes in {}", d.len(), if out.blanks.len() > 1 { "each piece" } else { "the piece" }));
    }
    Ok(())
}

/// A flat blank: a plain width x length rectangle (length along x), no seams, no
/// connectors, no bends.
pub fn blank_blanks(item: &Item) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "blank");
    let (Some(w), Some(ln)) = (item_num(item, "width"), item_num(item, "length")) else {
        return Err(JobError::new(format!("{name}: a blank needs width and length")));
    };
    if w <= 0.0 || ln <= 0.0 {
        return Err(JobError::new(format!("{name}: blank width and length must be positive")));
    }
    let mut b = Blank::new("BLANK", Path::polygon(&[Pt::new(0.0, 0.0), Pt::new(ln, 0.0), Pt::new(ln, w), Pt::new(0.0, w)]));
    b.meta.insert("net_box".into(), serde_json::json!([0.0, 0.0, ln, w]));
    let mut res = PatternResult::new("blank");
    res.blanks.push(b);
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("BLANK").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, ..Default::default() })
}
