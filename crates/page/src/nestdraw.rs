//! What is drawn on a nest sheet by hand and how it is read, as the classic page does it:
//! the sketch lines, rectangles, circles and etched text (`cadEnts`, saved with the job and
//! cut with the sheet), the dimensions (`annos`) and notes (`sheetNotes`) that live only while
//! the page is open, the MEASURE tool's two points and the words it writes, the marquee, and the
//! ERASE tool. Sizes are inches on the sheet. The functions carry the classic's own rules
//! (`onNestSvgDown`, `cadSnap`, `startCadDrag`, `eraseAt`, `startMarquee`, `buildCutPath`) and
//! know nothing of egui.

use crate::hand::snap16;
use crate::nest::{Coil, CutPath, NestView, Seg, Sheet};
use crate::units::frac;
use serde_json::{Map, Value, json};

/// One thing sketched on a sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum CadKind {
    Line { x1: f64, y1: f64, x2: f64, y2: f64 },
    Rect { x1: f64, y1: f64, x2: f64, y2: f64 },
    Circle { cx: f64, cy: f64, r: f64 },
    /// Etched marker text: marked on the plate, never cut.
    Text { x: f64, y: f64, text: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cad {
    pub sheet: usize,
    pub kind: CadKind,
}

fn n(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

impl Cad {
    /// An entity as the job file holds it (`{sheet, kind: 'line', x1, y1, x2, y2}` ...).
    pub fn from_json(v: &Value) -> Option<Cad> {
        let sheet = v.get("sheet").and_then(Value::as_u64)? as usize;
        let kind = match v.get("kind").and_then(Value::as_str)? {
            "line" => CadKind::Line {
                x1: n(v, "x1"),
                y1: n(v, "y1"),
                x2: n(v, "x2"),
                y2: n(v, "y2"),
            },
            "rect" => CadKind::Rect {
                x1: n(v, "x1"),
                y1: n(v, "y1"),
                x2: n(v, "x2"),
                y2: n(v, "y2"),
            },
            "circle" => CadKind::Circle {
                cx: n(v, "cx"),
                cy: n(v, "cy"),
                r: n(v, "r"),
            },
            "text" => CadKind::Text {
                x: n(v, "x"),
                y: n(v, "y"),
                text: v.get("text").and_then(Value::as_str)?.to_string(),
            },
            _ => return None,
        };
        Some(Cad { sheet, kind })
    }

    pub fn to_json(&self) -> Value {
        let s = self.sheet;
        match &self.kind {
            CadKind::Line { x1, y1, x2, y2 } => {
                json!({"sheet": s, "kind": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2})
            }
            CadKind::Rect { x1, y1, x2, y2 } => {
                json!({"sheet": s, "kind": "rect", "x1": x1, "y1": y1, "x2": x2, "y2": y2})
            }
            CadKind::Circle { cx, cy, r } => {
                json!({"sheet": s, "kind": "circle", "cx": cx, "cy": cy, "r": r})
            }
            CadKind::Text { x, y, text } => {
                json!({"sheet": s, "kind": "text", "x": x, "y": y, "text": text})
            }
        }
    }

    /// The path the torch follows for it (`buildCutPath`): its points and whether it closes.
    /// A circle is 24 chords; text is not cut.
    pub fn polyline(&self) -> Option<(Vec<(f64, f64)>, bool)> {
        match &self.kind {
            CadKind::Line { x1, y1, x2, y2 } => Some((vec![(*x1, *y1), (*x2, *y2)], false)),
            CadKind::Rect { x1, y1, x2, y2 } => {
                Some((vec![(*x1, *y1), (*x2, *y1), (*x2, *y2), (*x1, *y2)], true))
            }
            CadKind::Circle { cx, cy, r } => Some((
                (0..24)
                    .map(|i| {
                        let a = f64::from(i) * std::f64::consts::PI / 12.0;
                        (cx + r * a.cos(), cy + r * a.sin())
                    })
                    .collect(),
                true,
            )),
            CadKind::Text { .. } => None,
        }
    }
}

/// The job's sketched entities (`kept_ui` `cadEnts`).
pub fn cad_of(kept: &Map<String, Value>) -> Vec<Cad> {
    kept.get("cadEnts")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Cad::from_json).collect())
        .unwrap_or_default()
}

/// Put the entities back in the job (the key stays once the job has had any).
pub fn store_cad(kept: &mut Map<String, Value>, cad: &[Cad]) {
    if cad.is_empty() && !kept.contains_key("cadEnts") {
        return;
    }
    kept.insert(
        "cadEnts".into(),
        Value::Array(cad.iter().map(Cad::to_json).collect()),
    );
}

/// The sketch's strokes added to a sheet's cut path, each one pierce (`buildCutPath`): they are
/// cut after the parts and before the separation cut.
pub fn cut_with_cad(base: &CutPath, cad: &[Cad]) -> CutPath {
    // the base path ends with the separation cut (one segment, one pierce): the sketch goes
    // in front of it
    let mut out = base.clone();
    let tail = out.segs.pop();
    let tail_len = tail.as_ref().map_or(0.0, |t| t.len);
    if tail.is_some() {
        out.total -= tail_len;
        out.pierces -= 1;
    }
    for c in cad {
        let Some((pl, closed)) = c.polyline() else {
            continue;
        };
        out.pierces += 1;
        let m = if closed { pl.len() } else { pl.len() - 1 };
        for i in 0..m {
            let (a, b) = (pl[i], pl[(i + 1) % pl.len()]);
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            out.segs.push(Seg {
                a,
                b,
                len,
                pierce: i == 0,
            });
            out.total += len;
        }
    }
    if let Some(t) = tail {
        out.segs.push(t);
        out.total += tail_len;
        out.pierces += 1;
    }
    out
}

/// The view with each sheet's cut length, pierces and time counting the sketch drawn on it (the
/// classic reads them off the same path).
pub fn with_cad(view: &NestView, cad: &[Cad]) -> NestView {
    let mut v = view.clone();
    for s in &mut v.sheets {
        let mine: Vec<Cad> = cad.iter().filter(|c| c.sheet == s.index).cloned().collect();
        if mine.is_empty() {
            continue;
        }
        for c in &mine {
            let Some((pl, closed)) = c.polyline() else {
                continue;
            };
            s.pierces += 1;
            let m = if closed { pl.len() } else { pl.len() - 1 };
            for i in 0..m {
                let (a, b) = (pl[i], pl[(i + 1) % pl.len()]);
                s.cut_len += (b.0 - a.0).hypot(b.1 - a.1);
            }
        }
        s.time_min = (s.feed > 0.0).then(|| s.cut_len / s.feed + s.pierces as f64 * 1.5 / 60.0);
        s.meta = format!("{} \u{b7} {} parts \u{b7} {} pierces", s.meta_head, s.parts.len(), s.pierces);
        if let Some(t) = s.time_min {
            s.meta += &format!(" \u{b7} ~{t:.1} min");
        }
        s.cad = mine;
    }
    v
}

// -------------------------------------------------------------------------------------------
// the points the MEASURE and DIM tools snap to
// -------------------------------------------------------------------------------------------

/// How a measured point was found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// Free, to the sixteenth.
    Free,
    /// On a corner, a bend end or an edge's middle.
    Point,
    /// On an edge.
    Edge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MPoint {
    pub x: f64,
    pub y: f64,
    pub hit: Hit,
    /// The edge it snapped to or was near (for the parallel / perpendicular words).
    pub edge: Option<[f64; 4]>,
}

/// The sheet's snap points and edges (the classic `renderVals`: every outline corner, bend end
/// and edge middle; every edge and bend line; the margins and the separation cut).
pub fn snap_set(s: &Sheet, c: &Coil) -> (Vec<(f64, f64)>, Vec<[f64; 4]>) {
    let mut pts = Vec::new();
    let mut edges = Vec::new();
    for p in &s.parts {
        for q in &p.pts {
            pts.push(*q);
        }
        for b in &p.bends {
            pts.push((b[0], b[1]));
            pts.push((b[2], b[3]));
        }
        let m = p.pts.len();
        for i in 0..m {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % m]);
            let e = [a.0, a.1, b.0, b.1];
            if (e[2] - e[0]).hypot(e[3] - e[1]) < 0.02 {
                continue;
            }
            edges.push(e);
            pts.push(((e[0] + e[2]) / 2.0, (e[1] + e[3]) / 2.0));
        }
        for b in &p.bends {
            edges.push(*b);
        }
    }
    pts.push((c.side, c.lo));
    pts.push((c.side, c.hi));
    pts.push((s.sep_x, c.lo));
    pts.push((s.sep_x, c.hi));
    edges.push([c.side, c.lo, s.sep_x, c.lo]);
    edges.push([c.side, c.hi, s.sep_x, c.hi]);
    edges.push([c.side, c.lo, c.side, c.hi]);
    edges.push([s.sep_x, c.lo, s.sep_x, c.hi]);
    (pts, edges)
}

/// A click of MEASURE or DIM: the point it lands on (`onNestSvgDown`). `thr` is 14 screen points
/// in inches on the sheet. The second point lines up with the first when it is within 0.35" of
/// its x or y and did not snap.
pub fn measure_pick(
    raw: (f64, f64),
    pts: &[(f64, f64)],
    edges: &[[f64; 4]],
    thr: f64,
    first: Option<&MPoint>,
) -> MPoint {
    let mut best: Option<(f64, f64)> = None;
    let mut bd = thr;
    for c in pts {
        let d = (c.0 - raw.0).hypot(c.1 - raw.1);
        if d < bd {
            bd = d;
            best = Some(*c);
        }
    }
    let mut bde = thr;
    let mut b_edge: Option<[f64; 4]> = None;
    let mut b_proj: Option<(f64, f64)> = None;
    for e in edges {
        let (vx, vy) = (e[2] - e[0], e[3] - e[1]);
        let l2 = vx * vx + vy * vy;
        if l2 < 1e-9 {
            continue;
        }
        let t = (((raw.0 - e[0]) * vx + (raw.1 - e[1]) * vy) / l2).clamp(0.0, 1.0);
        let (qx, qy) = (e[0] + t * vx, e[1] + t * vy);
        let dd = (qx - raw.0).hypot(qy - raw.1);
        if dd < bde {
            bde = dd;
            b_edge = Some(*e);
            b_proj = Some((qx, qy));
        }
    }
    let mut pt = if let Some(b) = best {
        MPoint {
            x: b.0,
            y: b.1,
            hit: Hit::Point,
            edge: b_edge,
        }
    } else if let Some(q) = b_proj {
        MPoint {
            x: q.0,
            y: q.1,
            hit: Hit::Edge,
            edge: b_edge,
        }
    } else {
        MPoint {
            x: snap16(raw.0),
            y: snap16(raw.1),
            hit: Hit::Free,
            edge: None,
        }
    };
    if let Some(f) = first
        && pt.hit == Hit::Free
    {
        if (pt.x - f.x).abs() < 0.35 {
            pt.x = f.x;
        } else if (pt.y - f.y).abs() < 0.35 {
            pt.y = f.y;
        }
    }
    pt
}

/// The words beside a two-point measurement (the classic's `mText`): the distance, the two
/// legs, the angle of the line (0 to 180, X axis = 0) and, between two different edges, whether
/// they are parallel (and the gap), perpendicular, or at an angle.
pub fn measure_text(a: &MPoint, b: &MPoint) -> String {
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    let mut txt = format!(
        "{}  (\u{394}X {}  \u{394}Y {})",
        frac(dx.hypot(dy)),
        frac(dx),
        frac(dy)
    );
    if dx > 1e-6 && dy > 1e-6 {
        let la = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        txt += &format!("  \u{2220}{:.1}\u{b0}", ((la % 180.0) + 180.0) % 180.0);
    }
    if let (Some(ea), Some(eb)) = (a.edge, b.edge)
        && ea != eb
    {
        let a1 = (ea[3] - ea[1]).atan2(ea[2] - ea[0]).to_degrees();
        let a2 = (eb[3] - eb[1]).atan2(eb[2] - eb[0]).to_degrees();
        let mut da = ((((a1 - a2) % 180.0) + 180.0) % 180.0).abs();
        if da > 90.0 {
            da = 180.0 - da;
        }
        if da < 0.5 {
            let (ux, uy) = (ea[2] - ea[0], ea[3] - ea[1]);
            let l3 = ux.hypot(uy);
            let l3 = if l3 == 0.0 { 1.0 } else { l3 };
            let gap = (((eb[0] - ea[0]) * -uy + (eb[1] - ea[1]) * ux) / l3).abs();
            txt += &format!("  \u{2225} PARALLEL \u{b7} gap {}", frac(gap));
        } else if (da - 90.0).abs() < 0.5 {
            txt += "  \u{22a5} PERPENDICULAR";
        } else {
            txt += &format!("  edges \u{2220}{da:.1}\u{b0}");
        }
    }
    txt
}

/// A dimension left on the sheet (DIM): two points. It lives while the page is open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anno {
    pub sheet: usize,
    pub a: (f64, f64),
    pub b: (f64, f64),
}

impl Anno {
    /// The number written beside it.
    pub fn text(&self) -> String {
        frac((self.b.0 - self.a.0).hypot(self.b.1 - self.a.1))
    }
}

/// A note pinned on a sheet (NOTE).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub sheet: usize,
    pub x: f64,
    pub y: f64,
    pub text: String,
}

/// A part's id when the sheet's parts overlap a marquee box (`startMarquee`): the box counts
/// only when it is more than half an inch each way, else the click clears the picks.
pub fn marquee_hits(s: &Sheet, a: (f64, f64), b: (f64, f64)) -> Option<Vec<String>> {
    if (b.0 - a.0).abs() <= 0.5 || (b.1 - a.1).abs() <= 0.5 {
        return None;
    }
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    Some(
        s.parts
            .iter()
            .filter(|p| p.bbox[0] < x1 && p.bbox[2] > x0 && p.bbox[1] < y1 && p.bbox[3] > y0)
            .map(|p| p.pid.clone())
            .collect(),
    )
}

/// The sketch's snap (`cadSnap`): a point within 10 screen points (`thr` inches) of a corner,
/// bend end or edge middle, else the grid (or the sixteenth).
pub fn cad_snap(raw: (f64, f64), pts: &[(f64, f64)], thr: f64, grid: Option<f64>) -> (f64, f64) {
    let mut best: Option<(f64, f64)> = None;
    let mut bd = thr;
    for c in pts {
        let d = (c.0 - raw.0).hypot(c.1 - raw.1);
        if d < bd {
            bd = d;
            best = Some(*c);
        }
    }
    best.unwrap_or_else(|| match grid {
        Some(g) => ((raw.0 / g).round() * g, (raw.1 / g).round() * g),
        None => (snap16(raw.0), snap16(raw.1)),
    })
}

/// A line's end leaning to horizontal or vertical (`startCadDrag`): within a few degrees, or (Shift)
/// to whichever axis it is nearer. Returns the end and the lean (`H`, `V` or none).
pub fn lean_line(p0: (f64, f64), mut p1: (f64, f64), shift: bool) -> ((f64, f64), Option<char>) {
    let (adx, ady) = ((p1.0 - p0.0).abs(), (p1.1 - p0.1).abs());
    let to_h = if shift { adx >= ady } else { ady < (0.35f64).max(adx * 0.055) };
    let to_v = if shift { ady > adx } else { adx < (0.35f64).max(ady * 0.055) };
    if to_h {
        p1.1 = p0.1;
        (p1, Some('H'))
    } else if to_v {
        p1.0 = p0.0;
        (p1, Some('V'))
    } else {
        (p1, None)
    }
}

/// What a sketch drag makes (`startCadDrag`): a stroke under a quarter inch makes nothing; a
/// circle's radius is at least 1/4" to the sixteenth; a line leans to horizontal or vertical when
/// it is within a few degrees (Shift: to whichever axis it is nearer). Returns the entity and
/// the lean (`H`, `V` or none) used for the on-screen hint.
pub fn cad_made(
    sheet: usize,
    kind: &str,
    p0: (f64, f64),
    mut p1: (f64, f64),
    shift: bool,
) -> (Option<Cad>, Option<char>) {
    let mut ortho = None;
    if kind == "line" {
        (p1, ortho) = lean_line(p0, p1, shift);
    }
    if (p1.0 - p0.0).hypot(p1.1 - p0.1) < 0.25 {
        return (None, ortho);
    }
    let k = match kind {
        "line" => CadKind::Line {
            x1: p0.0,
            y1: p0.1,
            x2: p1.0,
            y2: p1.1,
        },
        "rect" => CadKind::Rect {
            x1: p0.0.min(p1.0),
            y1: p0.1.min(p1.1),
            x2: p0.0.max(p1.0),
            y2: p0.1.max(p1.1),
        },
        "circle" => CadKind::Circle {
            cx: p0.0,
            cy: p0.1,
            r: (0.25f64).max(snap16((p1.0 - p0.0).hypot(p1.1 - p0.1))),
        },
        _ => return (None, ortho),
    };
    (Some(Cad { sheet, kind: k }), ortho)
}

fn d2seg(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let l2 = vx * vx + vy * vy;
    let l2 = if l2 == 0.0 { 1e-9 } else { l2 };
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / l2).clamp(0.0, 1.0);
    (p.0 - a.0 - t * vx).hypot(p.1 - a.1 - t * vy)
}

/// What ERASE takes (`eraseAt`): the first sketch entity under the click, else a dimension, else
/// a note. `tol` is 10 screen points in inches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Erased {
    Cad(usize),
    Anno(usize),
    Note(usize),
}

pub fn erase_at(
    sheet: usize,
    pt: (f64, f64),
    tol: f64,
    cad: &[Cad],
    annos: &[Anno],
    notes: &[Note],
) -> Option<Erased> {
    let hit = |c: &Cad| match &c.kind {
        CadKind::Text { x, y, .. } => (pt.0 - x).hypot(pt.1 - y) < tol * 2.0,
        CadKind::Line { x1, y1, x2, y2 } => d2seg(pt, (*x1, *y1), (*x2, *y2)) < tol,
        CadKind::Rect { x1, y1, x2, y2 } => {
            let cs = [(*x1, *y1), (*x2, *y1), (*x2, *y2), (*x1, *y2)];
            (0..4).any(|i| d2seg(pt, cs[i], cs[(i + 1) % 4]) < tol)
        }
        CadKind::Circle { cx, cy, r } => ((pt.0 - cx).hypot(pt.1 - cy) - r).abs() < tol,
    };
    if let Some(i) = cad.iter().position(|c| c.sheet == sheet && hit(c)) {
        return Some(Erased::Cad(i));
    }
    if let Some(i) = annos
        .iter()
        .position(|a| a.sheet == sheet && d2seg(pt, a.a, a.b) < tol)
    {
        return Some(Erased::Anno(i));
    }
    notes
        .iter()
        .position(|n| n.sheet == sheet && (pt.0 - n.x).hypot(pt.1 - n.y) < tol * 2.0)
        .map(Erased::Note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_is_cut_as_twenty_four_chords_and_text_is_not_cut() {
        let c = Cad {
            sheet: 0,
            kind: CadKind::Circle {
                cx: 10.0,
                cy: 10.0,
                r: 2.0,
            },
        };
        let (pl, closed) = c.polyline().unwrap();
        assert_eq!(pl.len(), 24);
        assert!(closed);
        let t = Cad {
            sheet: 0,
            kind: CadKind::Text {
                x: 1.0,
                y: 1.0,
                text: "A".into(),
            },
        };
        assert!(t.polyline().is_none());
    }
}
