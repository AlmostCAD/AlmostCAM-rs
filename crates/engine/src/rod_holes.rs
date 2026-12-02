//! Tie-rod holes cut in the blanks from the spec's reinforcing.
//!
//! When an item's spec puts tie rods on a side, the rods run ACROSS the duct between the
//! two faces of that side, so every face of that side gets a row of holes:
//! - JOINT rods: a row at each connector end, `rod_setback` from the edge of the metal
//!   (the connector's own `ends.<key>.rod_setback`, else its allowance +
//!   `reinforcing.rod_setback`);
//! - INTERMEDIATE rods: a row at every intermediate set, spaced equally along the net
//!   length between the two fold lines.
//!
//! Across a face n rods are spaced equally (W / (n + 1)). On a straight duct a hole is
//! cut only when its setback is more than half the hole plus `reinforcing.rod_edge_margin`
//! (otherwise the job says so); hole size = `reinforcing.rod_hole_dia`.
//!
//! A straight duct lays its holes out by its flats (`meta.segments`). A rectangular
//! FITTING lays them out on every piece that has a PLAIN RECTANGLE face of that side on
//! its blank: a band exactly the side wide, between two of the outline's own vertex
//! columns, running at least half the piece's net length with nothing of the outline
//! cutting into it; every hole must also sit inside the metal by half the hole + the edge
//! margin and clear every bend line. A piece with no such face is named in the note -
//! its rods are marked by hand. An item with no rods is never touched.

use crate::blank::Blank;
use crate::geometry::{Arc, Entity, Path, Pt, py_sq};
use crate::job::fmt_g;
use crate::pipeline::py_str;
use crate::specs::{self, py_float};
use crate::standards::{Standards, truthy};
use serde_json::{Map, Value, json};

/// The types laid out by their flats; every other rectangular type is a fitting.
pub const ROD_TYPES: &[&str] = &["straight_rect"];

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(py_float)
}

/// `float(x or d)` of a standards value.
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    match v.filter(|v| truthy(Some(v))) {
        Some(v) => py_float(v).unwrap_or(d),
        None => d,
    }
}

/// Spans along the girth, (x0, x1) each.
pub type Spans = Vec<(f64, f64)>;

/// The flat zones of a straight blank along its girth (x), per side: by the piece's own
/// face when it names one (a four-panel piece), else by the flat's width, and on a
/// SQUARE duct by order round the girth (the seam side's face first): (width, depth).
pub fn faces(b: &Blank, w: f64, d: f64, seam_side: &str) -> (Spans, Spans) {
    let (mut wid, mut dep) = (Vec::new(), Vec::new());
    let face = b.meta.get("face").and_then(Value::as_str);
    let flats: Vec<(f64, f64)> = b
        .meta
        .get("segments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get(0).and_then(Value::as_str) == Some("flat"))
        .map(|s| (s[1].as_f64().unwrap_or(0.0), s[2].as_f64().unwrap_or(0.0)))
        .collect();
    let depth_first = seam_side == "depth";
    for (k, (sx, ex)) in flats.into_iter().enumerate() {
        match face {
            Some("width") => wid.push((sx, ex)),
            Some("depth") => dep.push((sx, ex)),
            _ if (w - d).abs() > 1e-6 => {
                if ((ex - sx) - w).abs() < 1e-6 {
                    wid.push((sx, ex));
                } else if ((ex - sx) - d).abs() < 1e-6 {
                    dep.push((sx, ex));
                }
            }
            _ => {
                if (k % 2 == 0) == depth_first {
                    dep.push((sx, ex));
                } else {
                    wid.push((sx, ex));
                }
            }
        }
    }
    (wid, dep)
}

/// How far a joint rod row sits from the edge of the metal at a connector end.
pub fn setback(std: &Standards, key: Option<&str>) -> f64 {
    let empty = Map::new();
    let e = key.and_then(|k| std.block("ends").get(k)).and_then(Value::as_object).unwrap_or(&empty);
    if let Some(v) = e.get("rod_setback").filter(|v| !v.is_null() && v.as_str() != Some("")) {
        return py_float(v).unwrap_or(0.0);
    }
    let extra = match std.block("reinforcing").get("rod_setback") {
        None => 1.0,
        v => num_or(v, 0.0),
    };
    num_or(e.get("allow"), 0.0) + extra
}

fn allow(std: &Standards, key: Option<&str>) -> f64 {
    num_or(key.and_then(|k| std.block("ends").get(k)).and_then(|e| e.get("allow")), 0.0)
}

/// The hole size and the edge margin.
fn hole_size(std: &Standards) -> (f64, f64) {
    let rb = std.block("reinforcing");
    let dia = num_or(rb.get("rod_hole_dia"), 0.4375);
    let margin = match rb.get("rod_edge_margin") {
        None => 0.125,
        v => num_or(v, 0.0),
    };
    (dia, margin)
}

fn hole(x: f64, y: f64, r: f64) -> Path {
    Path::new(vec![Entity::Arc(Arc::new(Pt::new(x, y), r, 0.0, 360.0))], true)
}

/// A piece's connector at one end: its own meta's, else the item's.
fn end_key(b: &Blank, item: &Map<String, Value>, k: &str) -> Option<String> {
    b.meta.get(k).filter(|v| truthy(Some(v))).or_else(|| item.get(k).filter(|v| truthy(Some(v)))).map(py_str)
}

fn sub<'a>(e: &'a Value, k: &str) -> &'a Value {
    e.get(k).filter(|v| truthy(Some(v))).unwrap_or(&Value::Null)
}

/// Cut the rod holes the spec's report (`item._auto`) asks for; the notes for the job.
pub fn add_rod_holes(blanks: &mut [Blank], item: &Map<String, Value>, report: &Value, std: &Standards) -> Vec<String> {
    let wanted: Vec<&Value> = report.get("reinforcing").and_then(Value::as_array).into_iter().flatten().filter(|e| truthy(sub(e, "joint").get("rods")) || truthy(sub(e, "inter").get("rods"))).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let typ = item.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into());
    if !ROD_TYPES.contains(&typ.as_str()) {
        return fitting_rod_holes(blanks, item, &wanted, std);
    }
    let (dia, margin) = hole_size(std);
    let r = dia / 2.0;
    let name = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "item".into());
    let mut notes: Vec<String> = Vec::new();
    let w = num(item.get("width")).unwrap_or(0.0);
    let d = num(item.get("depth")).unwrap_or(0.0);
    let seam_side = item.get("seam_side").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "width".into());
    for b in blanks.iter_mut() {
        let h = match b.meta.get("height").filter(|v| truthy(Some(v))) {
            Some(v) => py_float(v).unwrap_or(0.0),
            None => b.outline.bbox()[3],
        };
        let (ea, eb) = (end_key(b, item, "end_a"), end_key(b, item, "end_b"));
        let (aa, ab) = (allow(std, ea.as_deref()), allow(std, eb.as_deref()));
        let (wid, dep) = faces(b, w, d, &seam_side);
        let mut holes = Vec::new();
        for e in &wanted {
            let spans: &[(f64, f64)] = match e.get("side").and_then(Value::as_str) {
                Some("width") => &wid,
                Some("depth") => &dep,
                _ => &[],
            };
            let (j, i) = (sub(e, "joint"), sub(e, "inter"));
            let mut rows: Vec<(f64, f64)> = Vec::new();
            if truthy(j.get("rods")) {
                for (key, at_b) in [(&ea, false), (&eb, true)] {
                    let s = setback(std, key.as_deref());
                    if s <= r + margin + 1e-9 {
                        let n = format!(
                            "{name}: no joint rod hole at the {} end - the rod setback {}\" is not more than half the {}\" hole + {}\"",
                            key.clone().unwrap_or_else(|| "None".into()),
                            fmt_g(s),
                            fmt_g(dia),
                            fmt_g(margin)
                        );
                        if !notes.contains(&n) {
                            notes.push(n);
                        }
                        continue;
                    }
                    rows.push((num(j.get("rods")).unwrap_or(0.0), if at_b { h - s } else { s }));
                }
            }
            if truthy(i.get("rods")) && truthy(i.get("sets")) {
                let net = h - aa - ab;
                let n_sets = num(i.get("sets")).unwrap_or(0.0).trunc() as i64;
                for k in 0..n_sets {
                    rows.push((num(i.get("rods")).unwrap_or(0.0), aa + net * (k + 1) as f64 / (n_sets + 1) as f64));
                }
            }
            for (n, y) in rows {
                let n = n.trunc() as i64;
                for (x0, x1) in spans {
                    for k in 0..n {
                        let x = x0 + (x1 - x0) * (k + 1) as f64 / (n + 1) as f64;
                        holes.push(hole(x, y, r));
                    }
                }
            }
        }
        if !holes.is_empty() {
            b.meta.insert("rod_holes".into(), json!(holes.len()));
            b.holes.extend(holes);
        }
    }
    let total: i64 = blanks.iter().map(|b| b.meta.get("rod_holes").and_then(Value::as_i64).unwrap_or(0)).sum();
    if total != 0 {
        notes.push(format!("{name}: {total} tie-rod hole(s) of {}\" cut from the spec's reinforcing - VERIFY the rod setback and hole size on a first article", fmt_g(dia)));
    }
    notes
}

// --- rectangular fittings: plain rectangle faces found on the blank itself --------------

/// The outline as a closed vertex list (arcs sampled), chained end to end whatever way
/// each entity runs.
pub fn polygon(path: &Path) -> Vec<(f64, f64)> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for e in &path.entities {
        let mut seg: Vec<(f64, f64)> = match e {
            Entity::Arc(a) => {
                let n = 4.max((a.sweep_deg().abs() / 5.0) as i64);
                (0..=n).map(|k| a.point_at(a.start_deg + a.sweep_deg() * k as f64 / n as f64)).map(|p| (p.x, p.y)).collect()
            }
            Entity::Line(l) => vec![(l.a.x, l.a.y), (l.b.x, l.b.y)],
        };
        if let Some(&(lx, ly)) = pts.last() {
            let d0 = (seg[0].0 - lx).abs() + (seg[0].1 - ly).abs();
            let last = seg[seg.len() - 1];
            let d1 = (last.0 - lx).abs() + (last.1 - ly).abs();
            if d1 < d0 {
                seg.reverse();
            }
            if (seg[0].0 - lx).abs() + (seg[0].1 - ly).abs() < 1e-6 {
                seg.remove(0);
            }
        }
        pts.extend(seg);
    }
    if pts.len() > 1 {
        let (f, l) = (pts[0], pts[pts.len() - 1]);
        if (f.0 - l.0).abs() + (f.1 - l.1).abs() < 1e-6 {
            pts.pop();
        }
    }
    pts
}

fn inside(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let ((x1, y1), (x2, y2)) = (poly[i], poly[(i + 1) % n]);
        if (y1 > y) != (y2 > y) {
            let xi = x1 + (y - y1) * (x2 - x1) / (y2 - y1);
            if xi > x {
                c = !c;
            }
        }
    }
    c
}

fn seg_dist(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= 1e-18 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) };
    (py_sq(px - ax - t * dx) + py_sq(py - ay - t * dy)).powf(std::hint::black_box(0.5))
}

fn edge_dist(poly: &[(f64, f64)], x: f64, y: f64) -> f64 {
    let n = poly.len();
    (0..n).map(|i| seg_dist(x, y, poly[i].0, poly[i].1, poly[(i + 1) % n].0, poly[(i + 1) % n].1)).fold(f64::INFINITY, f64::min)
}

/// Does an outline edge enter the open rectangle?
fn crosses(poly: &[(f64, f64)], x0: f64, x1: f64, y0: f64, y1: f64) -> bool {
    let e = 1e-6;
    let n = poly.len();
    for i in 0..n {
        let ((ax, ay), (bx, by)) = (poly[i], poly[(i + 1) % n]);
        // Liang-Barsky clip of the edge to the shrunk rectangle
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let (dx, dy) = (bx - ax, by - ay);
        let mut ok = true;
        for (p, q) in [(-dx, ax - (x0 + e)), (dx, (x1 - e) - ax), (-dy, ay - (y0 + e)), (dy, (y1 - e) - ay)] {
            if p.abs() < 1e-15 {
                if q < 0.0 {
                    ok = false;
                    break;
                }
                continue;
            }
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                ok = false;
                break;
            }
        }
        if ok && t1 - t0 > 1e-9 {
            return true;
        }
    }
    false
}

/// Bands of the blank exactly `dim` wide (between two of its own vertex columns) that
/// are whole metal over at least half the net length y0..y1.
pub fn plain_faces(b: &Blank, dim: f64, y0: f64, y1: f64) -> Vec<(f64, f64)> {
    let poly = polygon(&b.outline);
    if poly.len() < 3 || y1 - y0 <= 1e-6 {
        return Vec::new();
    }
    let mut xs: Vec<f64> = poly.iter().map(|p| crate::nest::py_round(p.0, 6)).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| a == b);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for &xa in &xs {
        let xb = xa + dim;
        if !xs.iter().any(|x| (x - xb).abs() < 1e-4) {
            continue;
        }
        if out.last().is_some_and(|l| xa < l.1 - 1e-6) {
            continue; // overlaps the last band
        }
        // the band's own length: between the outline's corners ON its two edge columns
        let mut ys: Vec<f64> = poly.iter().filter(|p| (p.0 - xa).abs() < 1e-4 || (p.0 - xb).abs() < 1e-4).map(|p| p.1).filter(|y| y0 - 1e-6 <= *y && *y <= y1 + 1e-6).collect();
        if ys.is_empty() {
            ys = vec![y0, y1];
        }
        let ya = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let yb = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if yb - ya < 0.5 * (y1 - y0) {
            continue;
        }
        let (cx, cy) = ((xa + xb) / 2.0, (ya + yb) / 2.0);
        if !inside(&poly, cx, cy) || crosses(&poly, xa, xb, ya, yb) {
            continue;
        }
        out.push((xa, xb));
    }
    out
}

fn clear_of_bends(b: &Blank, x: f64, y: f64, clear: f64) -> bool {
    b.bend_lines.iter().all(|l| seg_dist(x, y, l.a.x, l.a.y, l.b.x, l.b.y) >= clear)
}

fn fitting_rod_holes(blanks: &mut [Blank], item: &Map<String, Value>, wanted: &[&Value], std: &Standards) -> Vec<String> {
    let (dia, margin) = hole_size(std);
    let r = dia / 2.0;
    let name = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "item".into());
    let mut notes = Vec::new();
    let mut by_hand: Vec<String> = Vec::new();
    let mut bare: Vec<usize> = Vec::new();
    let mut bands: Vec<(f64, usize)> = Vec::new();
    let is_rect = |e: &Value| e.get("shape").is_none_or(|s| s.as_str() == Some("rect"));
    let dim_of = |e: &Value| num(e.get("dim")).unwrap_or(0.0);
    let rod_dims: Vec<f64> = wanted.iter().map(|e| dim_of(e)).collect();
    let mut free_dims: Vec<f64> = specs::openings(item).iter().filter(|o| o.shape == "rect").flat_map(|o| o.dims.clone()).filter(|d| !rod_dims.iter().any(|r| (d - r).abs() < 1e-6)).collect();
    free_dims.sort_by(f64::total_cmp);
    free_dims.dedup_by(|a, b| a == b);
    for (bi, b) in blanks.iter_mut().enumerate() {
        let bb = b.outline.bbox();
        let (y_lo, y_hi) = (bb[1], bb[3]);
        let (ea, eb) = (end_key(b, item, "end_a"), end_key(b, item, "end_b"));
        let (aa, ab) = (allow(std, ea.as_deref()), allow(std, eb.as_deref()));
        let poly = polygon(&b.outline);
        let mut holes = Vec::new();
        let mut done: Vec<f64> = Vec::new();
        for e in wanted {
            if !is_rect(e) {
                continue;
            }
            let dim = dim_of(e);
            if done.iter().any(|d| (dim - d).abs() < 1e-6) {
                continue; // a square duct: one side per piece
            }
            let spans = plain_faces(b, dim, y_lo + aa, y_hi - ab);
            if spans.is_empty() {
                continue;
            }
            done.push(dim);
            match bands.iter_mut().find(|x| x.0 == dim) {
                Some(x) => x.1 += spans.len(),
                None => bands.push((dim, spans.len())),
            }
            let (j, i) = (sub(e, "joint"), sub(e, "inter"));
            let mut rows: Vec<(f64, f64)> = Vec::new();
            if truthy(j.get("rods")) {
                let n = num(j.get("rods")).unwrap_or(0.0);
                rows.push((n, y_lo + setback(std, ea.as_deref())));
                rows.push((n, y_hi - setback(std, eb.as_deref())));
            }
            if truthy(i.get("rods")) && truthy(i.get("sets")) {
                let net = (y_hi - ab) - (y_lo + aa);
                let n_sets = num(i.get("sets")).unwrap_or(0.0).trunc() as i64;
                for k in 0..n_sets {
                    rows.push((num(i.get("rods")).unwrap_or(0.0), y_lo + aa + net * (k + 1) as f64 / (n_sets + 1) as f64));
                }
            }
            for (n, y) in rows {
                let n = n.trunc() as i64;
                for (x0, x1) in &spans {
                    for k in 0..n {
                        let x = x0 + (x1 - x0) * (k + 1) as f64 / (n + 1) as f64;
                        if !inside(&poly, x, y) || edge_dist(&poly, x, y) <= r + margin + 1e-9 || !clear_of_bends(b, x, y, r + margin) {
                            continue;
                        }
                        holes.push(hole(x, y, r));
                    }
                }
            }
        }
        if !holes.is_empty() {
            b.meta.insert("rod_holes".into(), json!(holes.len()));
            b.holes.extend(holes);
        } else if !free_dims.iter().any(|d| !plain_faces(b, *d, y_lo + aa, y_hi - ab).is_empty()) {
            // a piece that is a plain face of a side WITHOUT rods needs none
            bare.push(bi);
        }
    }
    // every rodded side has two faces per fitting: a side whose faces were all found needs
    // nothing marked; otherwise the pieces left bare are the ones to mark by hand
    let qty = match item.get("qty").filter(|v| truthy(Some(v))) {
        None => 1,
        Some(v) => py_float(v).filter(|x| x.is_finite()).map_or(1, |x| (x.trunc() as i64).max(1)),
    };
    let short = wanted.iter().filter(|e| is_rect(e)).any(|e| bands.iter().find(|b| b.0 == dim_of(e)).map_or(0, |b| b.1) < 2 * qty as usize);
    if short {
        for bi in bare {
            let b = &mut blanks[bi];
            b.meta.insert("rod_holes_by_hand".into(), json!(true));
            if !by_hand.contains(&b.name) {
                by_hand.push(b.name.clone());
            }
        }
    }
    let total: i64 = blanks.iter().map(|b| b.meta.get("rod_holes").and_then(Value::as_i64).unwrap_or(0)).sum();
    if total != 0 {
        notes.push(format!("{name}: {total} tie-rod hole(s) of {}\" cut on the fitting's plain rectangle faces from the spec's reinforcing - VERIFY the rod setback and hole size on a first article", fmt_g(dia)));
    }
    if !by_hand.is_empty() {
        notes.push(format!("{name}: the spec calls for tie rods - no plain rectangle face to lay their holes out on, mark them by hand on: {}", by_hand.join(", ")));
    }
    notes
}
