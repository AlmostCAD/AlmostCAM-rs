//! Duplicate and overlapping cut cleanup before every post: a line cut twice burns a
//! wider kerf, slows the table and can blow out a narrow web.
//!
//! [`clean_sheet`] removes only what is cut twice for certain and whose removal leaves
//! every contour whole:
//!
//! * `tiny` - a line or arc whose two ends post at the same coordinate (a move to where
//!   the torch already is; never a full circle);
//! * `dup_hole` - a hole that repeats an earlier hole (or its piece's outline) cut for
//!   cut;
//! * `dup_slit` - a coil-edge slit at the same x as another, or at the separation cut;
//!
//! and reports, never touching, what it cannot remove without opening a contour:
//!
//! * `common_line` - two contours share an edge (the shared length is cut twice);
//! * `dup_piece` - two pieces lie on the same spot.
//!
//! [`dedupe_entities`] is the DXF writer's pass: an exact duplicate on a layer is written
//! once and a line overlapping an earlier collinear line on the same layer is trimmed to
//! the part not yet drawn. The tolerance is `cam.overkill_tol`; `cam.overkill` false turns
//! the removals off (the report still runs). A coil-edge piece's walk is its own law.

use crate::blank::Blank;
use crate::geometry::{Entity, Line, Path, Pt};
use crate::nest::py_round;
use crate::standards::{Standards, as_f64};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const DEFAULT_TOL: f64 = 0.0005;

/// `cam.overkill_tol` (half the post's last decimal when absent or not more than 0).
pub fn tol_of(std: &Standards) -> f64 {
    let v = std.cam().get("overkill_tol").and_then(as_f64).unwrap_or(DEFAULT_TOL);
    if v > 0.0 { v } else { DEFAULT_TOL }
}

/// Does the cleanup remove what it finds (`cam.overkill`, on by default)?
pub fn enabled(std: &Standards) -> bool {
    match std.cam().get("overkill") {
        Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !matches!(s.to_lowercase().as_str(), "0" | "false" | "no" | "off"),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => true,
    }
}

fn q(v: f64, tol: f64) -> i64 {
    (v / tol + 0.5).floor() as i64
}

fn pkey(p: Pt, tol: f64) -> (i64, i64) {
    (q(p.x, tol), q(p.y, tol))
}

/// A direction-free key of one cut (equal keys = the same cut).
type EKey = (u8, [i64; 8]);

fn ekey(e: &Entity, tol: f64) -> EKey {
    let (p0, p1) = e.endpoints();
    let (a, b) = (pkey(p0, tol), pkey(p1, tol));
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    match e {
        Entity::Line(_) => (0, [lo.0, lo.1, hi.0, hi.1, 0, 0, 0, 0]),
        Entity::Arc(r) => {
            let (s, t) = if r.start_deg <= r.end_deg { (r.start_deg, r.end_deg) } else { (r.end_deg, r.start_deg) };
            let sweep = py_round((t - s).abs(), 3).to_bits() as i64;
            (1, [q(r.center.x, tol), q(r.center.y, tol), q(r.radius, tol), sweep, lo.0, lo.1, hi.0, hi.1])
        }
    }
}

/// A contour as the set of its cuts (start and direction free).
pub fn path_key(path: &Path, tol: f64) -> Vec<EKey> {
    let mut k: Vec<EKey> = path.entities.iter().map(|e| ekey(e, tol)).collect();
    k.sort();
    k
}

fn posts_same(p: Pt, q: Pt, dec: usize) -> bool {
    format!("{:.dec$}", p.x) == format!("{:.dec$}", q.x) && format!("{:.dec$}", p.y) == format!("{:.dec$}", q.y)
}

/// The path without entities that post as a move to the same point, and how many went.
pub fn tiny_free(path: &Path, dec: usize) -> (Path, usize) {
    let mut keep = Vec::new();
    let mut n = 0;
    for e in &path.entities {
        if let Entity::Arc(a) = e
            && a.sweep_deg().abs() >= 359.0
        {
            keep.push(*e);
            continue;
        }
        let (p0, p1) = e.endpoints();
        if posts_same(p0, p1, dec) && path.entities.len() > 1 {
            n += 1;
            continue;
        }
        keep.push(*e);
    }
    if n == 0 || keep.is_empty() {
        return (path.clone(), 0);
    }
    (Path::new(keep, path.closed), n)
}

/// (ux, uy, offset, t0, t1) of a line, its direction pointed right (or up).
fn line_frame(l: &Line, tol: f64) -> Option<(f64, f64, f64, f64, f64)> {
    let (dx, dy) = (l.b.x - l.a.x, l.b.y - l.a.y);
    let len = dx.hypot(dy);
    if len <= tol {
        return None;
    }
    let (mut ux, mut uy) = (dx / len, dy / len);
    if ux < -1e-12 || (ux.abs() <= 1e-12 && uy < 0.0) {
        ux = -ux;
        uy = -uy;
    }
    let off = -uy * l.a.x + ux * l.a.y;
    let t0 = ux * l.a.x + uy * l.a.y;
    let t1 = ux * l.b.x + uy * l.b.y;
    Some((ux, uy, off, t0.min(t1), t0.max(t1)))
}

/// Python's `round(x)` for a float: half to even.
fn round_even(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 { (2.0 * (x / 2.0).round()) as i64 } else { r as i64 }
}

/// Python's `repr` of a float (3.0 -> "3.0", 12.5 -> "12.5").
pub fn py_float(v: f64) -> String {
    if v.is_finite() && v == v.trunc() && v.abs() < 1e16 { format!("{v:.1}") } else { format!("{v}") }
}

/// Two different contours running along one line for more than `min_len`: (a, b,
/// shared length, where).
#[derive(Clone, Debug, PartialEq)]
pub struct CommonLine {
    pub a: String,
    pub b: String,
    pub length: f64,
    pub at: (f64, f64),
}

/// Where two DIFFERENT contours run along one line for more than `min_len` (10 x tol
/// when `None`).
pub fn common_lines(contours: &[(String, Path)], tol: f64, min_len: Option<f64>) -> Vec<CommonLine> {
    let min_len = min_len.unwrap_or(10.0 * tol);
    type Seg = (usize, f64, f64, f64, f64, f64);
    let mut order: Vec<(i64, i64)> = Vec::new();
    let mut buckets: HashMap<(i64, i64), Vec<Seg>> = HashMap::new();
    for (cid, (_, path)) in contours.iter().enumerate() {
        for e in &path.entities {
            let Entity::Line(l) = e else { continue };
            let Some((ux, uy, off, t0, t1)) = line_frame(l, tol) else { continue };
            let key = (round_even(uy.atan2(ux).to_degrees() * 100.0), q(off, tol * 4.0));
            buckets
                .entry(key)
                .or_insert_with(|| {
                    order.push(key);
                    Vec::new()
                })
                .push((cid, t0, t1, ux, uy, off));
        }
    }
    let mut out = Vec::new();
    let mut seen: HashSet<(usize, usize, u64, u64)> = HashSet::new();
    for key in &order {
        let segs = &buckets[key];
        let mut near: Vec<Seg> = Vec::new();
        for da in [-1, 0, 1] {
            for d_o in [-1, 0, 1] {
                if let Some(v) = buckets.get(&(key.0 + da, key.1 + d_o)) {
                    near.extend_from_slice(v);
                }
            }
        }
        for &(ci, a0, a1, ux, uy, off) in segs {
            for &(cj, b0, b1, vx, vy, off2) in &near {
                if cj <= ci || (off - off2).abs() > tol || (ux * vy - uy * vx).abs() > 1e-6 {
                    continue;
                }
                let ov = a1.min(b1) - a0.max(b0);
                if ov <= min_len {
                    continue;
                }
                let t = (a0.max(b0) + a1.min(b1)) / 2.0;
                let (x, y) = (ux * t - uy * off, uy * t + ux * off);
                if !seen.insert((ci, cj, py_round(x, 2).to_bits(), py_round(y, 2).to_bits())) {
                    continue;
                }
                out.push(CommonLine { a: contours[ci].0.clone(), b: contours[cj].0.clone(), length: py_round(ov, 4), at: (py_round(x, 3), py_round(y, 3)) });
            }
        }
    }
    out
}

/// One finding of the cleanup.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: &'static str,
    pub piece: String,
    pub what: String,
    pub removed: bool,
}

/// The pieces and slits of one sheet as the post cuts them, and what the cleanup found.
/// `sheet_no` counts from 1. Nothing to remove gives the pieces back as they were.
pub fn clean_sheet(pieces: &[Blank], coil_edge_seps: &[f64], separation_x: f64, sheet_no: usize, std: &Standards, dec: usize) -> (Vec<Blank>, Vec<f64>, Vec<Finding>) {
    let tol = tol_of(std);
    let on = enabled(std);
    let mut report = Vec::new();
    let mut out = Vec::new();
    let mut contours: Vec<(String, Path)> = Vec::new();
    let mut seen_outline: HashMap<Vec<EKey>, String> = HashMap::new();
    for b in pieces {
        let name = b.name.clone();
        if crate::standards::truthy(b.meta.get("coil_edge")) {
            out.push(b.clone());
            continue;
        }
        let (outline, mut n_tiny) = tiny_free(&b.outline, dec);
        let okey = path_key(&outline, tol);
        let mut keys: HashSet<Vec<EKey>> = HashSet::from([okey.clone()]);
        match seen_outline.get(&okey) {
            Some(first) => report.push(Finding {
                kind: "dup_piece",
                piece: name.clone(),
                removed: false,
                what: format!("{name} lies exactly on {first} - two pieces on one spot (check the nest)"),
            }),
            None => {
                seen_outline.insert(okey, name.clone());
            }
        }
        let mut holes = Vec::new();
        let mut n_dup = 0;
        for h in &b.holes {
            let (h2, nt) = tiny_free(h, dec);
            n_tiny += nt;
            if !keys.insert(path_key(&h2, tol)) {
                n_dup += 1;
                continue;
            }
            holes.push(h2);
        }
        if n_tiny > 0 {
            report.push(Finding { kind: "tiny", piece: name.clone(), removed: on, what: format!("{name}: {n_tiny} cut(s) shorter than the post can show (a move to the same point)") });
        }
        if n_dup > 0 {
            report.push(Finding { kind: "dup_hole", piece: name.clone(), removed: on, what: format!("{name}: {n_dup} hole(s) drawn twice - cut once") });
        }
        contours.push((name.clone(), outline.clone()));
        contours.extend(holes.iter().map(|h| (format!("{name} hole"), h.clone())));
        if on && (n_tiny > 0 || n_dup > 0) {
            let mut nb = b.clone();
            nb.outline = outline;
            nb.holes = holes;
            out.push(nb);
        } else {
            out.push(b.clone());
        }
    }
    let mut keep: Vec<f64> = Vec::new();
    let mut n_sep = 0;
    for &sx in coil_edge_seps {
        if keep.iter().any(|k| (sx - k).abs() <= tol) || (sx - separation_x).abs() <= tol {
            n_sep += 1;
            continue;
        }
        keep.push(sx);
    }
    if n_sep > 0 {
        report.push(Finding {
            kind: "dup_slit",
            piece: String::new(),
            removed: on,
            what: format!("sheet {sheet_no}: {n_sep} coil-edge slit(s) on top of another slit or the separation cut"),
        });
    }
    for c in common_lines(&contours, tol, None) {
        report.push(Finding {
            kind: "common_line",
            piece: c.a.clone(),
            removed: false,
            what: format!("{} and {} share {:.3}in of edge at ({}, {}) - cut twice", c.a, c.b, c.length, py_float(c.at.0), py_float(c.at.1)),
        });
    }
    let seps = if n_sep > 0 && on { keep } else { coil_edge_seps.to_vec() };
    (out, seps, report)
}

/// The job notes a cleanup report makes (one per finding).
pub fn report_lines(report: &[Finding]) -> Vec<String> {
    report.iter().map(|r| format!("CLEANUP {}: {}", if r.removed { "REMOVED" } else { "CHECK" }, r.what)).collect()
}

/// (layer, direction x, direction y, offset) of a line's carrier.
type LineKey = (String, u64, u64, i64);

/// The DXF pass over [(entity, layer)]: (kept, removed count, trimmed count). Exact
/// duplicates on a layer go; a line overlapping an earlier collinear line on the same
/// layer keeps only its new part.
pub fn dedupe_entities(ents: &[(Entity, String)], tol: f64) -> (Vec<(Entity, String)>, usize, usize) {
    let mut kept = Vec::new();
    let mut keys: HashSet<(String, EKey)> = HashSet::new();
    let mut lines_by: HashMap<LineKey, Vec<(f64, f64)>> = HashMap::new();
    let (mut removed, mut trimmed) = (0, 0);
    for (e, layer) in ents {
        let k = (layer.clone(), ekey(e, tol));
        if keys.contains(&k) {
            removed += 1;
            continue;
        }
        if let Entity::Line(l) = e
            && let Some((ux, uy, off, t0, t1)) = line_frame(l, tol)
        {
            let lk = (layer.clone(), py_round(ux, 6).to_bits(), py_round(uy, 6).to_bits(), q(off, tol));
            let ivs = lines_by.entry(lk).or_default();
            let mut pieces = vec![(t0, t1)];
            for &(a0, a1) in ivs.iter() {
                let mut nxt = Vec::new();
                for &(p0, p1) in &pieces {
                    if a1 <= p0 + tol || a0 >= p1 - tol {
                        nxt.push((p0, p1));
                        continue;
                    }
                    if p0 < a0 - tol {
                        nxt.push((p0, a0));
                    }
                    if p1 > a1 + tol {
                        nxt.push((a1, p1));
                    }
                }
                pieces = nxt;
            }
            ivs.push((t0, t1));
            if pieces != [(t0, t1)] {
                keys.insert(k);
                if pieces.is_empty() {
                    removed += 1;
                    continue;
                }
                trimmed += 1;
                for (p0, p1) in pieces {
                    let a = Pt::new(ux * p0 - uy * off, uy * p0 + ux * off);
                    let b = Pt::new(ux * p1 - uy * off, uy * p1 + ux * off);
                    kept.push((Entity::Line(Line::new(a, b)), layer.clone()));
                }
                continue;
            }
        }
        keys.insert(k);
        kept.push((*e, layer.clone()));
    }
    (kept, removed, trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_drawn_twice_is_written_once_and_an_overlap_is_trimmed() {
        let l = |a: (f64, f64), b: (f64, f64)| Entity::Line(Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1)));
        let ents = vec![(l((0.0, 0.0), (10.0, 0.0)), "C".to_string()), (l((10.0, 0.0), (0.0, 0.0)), "C".into()), (l((5.0, 0.0), (15.0, 0.0)), "C".into())];
        let (kept, removed, trimmed) = dedupe_entities(&ents, DEFAULT_TOL);
        assert_eq!((kept.len(), removed, trimmed), (2, 1, 1));
        assert_eq!(kept[1].0.endpoints().0, Pt::new(10.0, 0.0));
    }

    #[test]
    fn a_move_to_the_same_point_and_a_hole_cut_twice_are_removed() {
        let std = Standards::neutral();
        let p = |x: f64, y: f64| Pt::new(x, y);
        let mut b = Blank::new("P", Path::polygon(&[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 0.0001), p(10.0, 10.0), p(0.0, 10.0)]));
        let hole = Path::polygon(&[p(2.0, 2.0), p(4.0, 2.0), p(4.0, 4.0), p(2.0, 4.0)]);
        b.holes = vec![hole.clone(), hole];
        let (out, _, report) = clean_sheet(&[b], &[], 10.125, 1, &std, 3);
        assert_eq!(out[0].outline.entities.len(), 4);
        assert_eq!(out[0].holes.len(), 1);
        assert_eq!(report_lines(&report), ["CLEANUP REMOVED: P: 1 cut(s) shorter than the post can show (a move to the same point)", "CLEANUP REMOVED: P: 1 hole(s) drawn twice - cut once"]);
    }

    #[test]
    fn python_rounds_half_to_even() {
        assert_eq!(round_even(2.5), 2);
        assert_eq!(round_even(-0.5), 0);
        assert_eq!(round_even(3.5), 4);
        assert_eq!(py_float(3.0), "3.0");
    }
}
