//! The nest: cut pieces laid out on coil sheets.
//!
//! A sheet is the coil (`cam.coil_width` across, a `cam.coil_edge_margin` hold-off at
//! each mill edge) cut off by a vertical separation cut (`cam.separation_gap` past the
//! rightmost piece) no further than `cam.max_nest_x` along. Two nesters run:
//!
//! * the column packer - pieces sorted tallest first, stacked up columns from the left
//!   (`cam.part_gap` between), each piece upright or turned 90 degrees, the turns
//!   chosen to use the least coil;
//! * the true-shape nester (`cam.nest_true_shape`) - pieces largest first, each slid to
//!   its leftmost clear spot on a raster of the sheet (`cam.nest_raster_cell`), tried at
//!   the four square turns, the turns that square its long edges, and every
//!   `cam.nest_angle_step_deg`; the gap is checked exactly on the outlines.
//!
//! The true-shape result is kept when it uses fewer sheets or less coil; a job with a
//! coil-edge piece, or more than 80 pieces, takes the columns.

use crate::blank::Blank;
use crate::geometry::{Arc, Entity, Line, Path, Pt};
use crate::standards::{Standards, as_f64, num, truthy};
use std::collections::{BTreeMap, HashMap, HashSet};

/// One piece on a sheet: the blank already moved (and turned) to its place.
#[derive(Clone, Debug)]
pub struct Placement {
    pub blank: Blank,
    pub x: f64,
    pub y: f64,
}

/// One coil sheet of the nest.
#[derive(Clone, Debug, Default)]
pub struct NestSheet {
    pub placements: Vec<Placement>,
    pub separation_x: f64,
    pub coil_edge_seps: Vec<f64>,
    /// (material, gauge) of every piece on the sheet - one coil, one stock; set by the
    /// job run (`None` from a bare nest).
    pub stock: Option<(String, String)>,
    /// The saved remnant the sheet is cut from (`None` = the coil).
    pub remnant: Option<Remnant>,
    /// The sheet's height across when it is not the coil width (a remnant's width): the
    /// separation cut runs this high.
    pub coil_height: Option<f64>,
    /// On a machine (`machines`): the stock the sheet is cut from - "sheet" (a fixed
    /// sheet, its own length), "coil_sheet" (blanked to length on a coil line) or
    /// "coil"; `None` without a machine.
    pub stock_mode: Option<String>,
    pub stock_width: Option<f64>,
    /// A fixed or coil-line sheet's own length (`None` on the coil).
    pub stock_length: Option<f64>,
}

impl NestSheet {
    /// The stock the sheet uses along: its own length on a fixed or coil-line sheet,
    /// else its separation cut.
    pub fn used_length(&self) -> f64 {
        match self.stock_length {
            Some(l) if l != 0.0 => l,
            _ => self.separation_x,
        }
    }
    /// The pieces' own area (outlines, holes not taken out).
    pub fn part_area(&self) -> f64 {
        self.placements.iter().map(|p| p.blank.area()).sum()
    }
}

/// A piece of sheet the shop kept, that a job's nest starts on: its id, width across,
/// length along, gauge and material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remnant {
    pub id: String,
    pub w: f64,
    pub len: f64,
    pub gauge: String,
    pub material: String,
}

/// "sheet 1: 3 piece(s), 100.50\" of coil, 81% utilisation" for each sheet.
pub fn nest_report(sheets: &[NestSheet], coil_width: f64) -> String {
    sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let base = s.used_length() * coil_width;
            let util = if base > 0.0 { s.part_area() / base * 100.0 } else { 0.0 };
            format!("sheet {}: {} piece(s), {:.2}\" of coil, {:.0}% utilisation", i + 1, s.placements.len(), s.used_length(), util)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Python's `round(x, n)`: the exact binary value rounded half to even.
pub fn py_round(x: f64, n: usize) -> f64 {
    format!("{x:.n$}").parse().unwrap_or(x)
}

fn is_coil_edge(b: &Blank) -> bool {
    truthy(b.meta.get("coil_edge"))
}

/// A piece's turn: (degrees, length along, height across).
type Choice = (i32, f64, f64);
/// A spot's ranking key and the spot: ((right + dead, x, y), x, y, turn).
type Spot = ((f64, f64, f64), f64, f64, f64);

struct Cam {
    coil: f64,
    margin: f64,
    gap: f64,
    sep_gap: f64,
    max_x: f64,
    edge_margin: f64,
    allow: bool,
    step: f64,
    cell: f64,
    y_step: f64,
}

fn cam_of(std: &Standards, allow_rotate: bool) -> Cam {
    let cam = std.cam();
    let margin = num(cam, "sheet_margin", 0.125);
    let allow = allow_rotate && cam.get("allow_rotation").map(|v| truthy(Some(v))).unwrap_or(true);
    let cell = num(cam, "nest_raster_cell", 0.125);
    Cam {
        coil: num(cam, "coil_width", 60.0),
        margin,
        gap: num(cam, "part_gap", 0.25),
        sep_gap: num(cam, "separation_gap", 0.125),
        max_x: num(cam, "max_nest_x", 118.0),
        edge_margin: cam.get("coil_edge_margin").and_then(as_f64).unwrap_or(margin),
        allow,
        step: if allow { num(cam, "nest_angle_step_deg", 15.0) } else { 0.0 },
        cell,
        y_step: cell.max(num(cam, "nest_y_step", 1.0)),
    }
}

/// Nest the pieces: the true-shape layout when it beats the columns, else the columns.
pub fn nest(blanks: &[Blank], std: &Standards, allow_rotate: bool) -> Result<Vec<NestSheet>, String> {
    if blanks.is_empty() {
        return Err("nothing to nest - the job has no pieces for the table".into());
    }
    let true_shape = truthy(std.cam().get("nest_true_shape"));
    let legacy = nest_columns(blanks, std, allow_rotate)?;
    if !true_shape || blanks.iter().any(is_coil_edge) || blanks.len() > 80 {
        return Ok(legacy);
    }
    let Ok(ts) = nest_true_shape(blanks, std, allow_rotate) else { return Ok(legacy) };
    let used = |r: &[NestSheet]| py_round(r.iter().map(|s| s.separation_x).sum(), 6);
    Ok(if (ts.len(), used(&ts)) < (legacy.len(), used(&legacy)) { ts } else { legacy })
}

fn edge_hint(edge_margin: f64) -> &'static str {
    if edge_margin <= 0.0 { "" } else { " (or set the coil side hold-off, cam.coil_edge_margin, to 0 to nest against the mill edge and use the full coil width)" }
}

/// The column packer.
pub fn nest_columns(blanks: &[Blank], std: &Standards, allow_rotate: bool) -> Result<Vec<NestSheet>, String> {
    let c = cam_of(std, allow_rotate);
    let usable_h = c.coil - 2.0 * c.edge_margin;
    let mut choices: Vec<Vec<Choice>> = Vec::new();
    for b in blanks {
        let (w, h) = b.size();
        let cand: Vec<Choice> = if c.allow { vec![(0, w, h), (90, h, w)] } else { vec![(0, w, h)] };
        let mut seen: Vec<(f64, f64)> = Vec::new();
        let mut opts = Vec::new();
        for &(deg, cw, ch) in &cand {
            let key = (py_round(cw, 6), py_round(ch, 6));
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            if ch <= usable_h && cw <= c.max_x - c.margin {
                opts.push((deg, cw, ch));
            }
        }
        if opts.is_empty() {
            if h > usable_h && (!c.allow || w > usable_h) {
                return Err(format!("{}: {h:.2}\" tall does not fit the {:.0}\" coil ({usable_h:.2}\" usable){}", b.name, c.coil, edge_hint(c.edge_margin)));
            }
            let long_side = cand.iter().filter(|o| o.2 <= usable_h).map(|o| o.1).fold(f64::INFINITY, f64::min);
            return Err(format!(
                "{}: {long_side:.2}\" long exceeds the {:.0}\" nest limit - the table cuts parts up to {:.2}\" long; cut the piece shorter",
                b.name,
                c.max_x,
                c.max_x - c.margin
            ));
        }
        choices.push(opts);
    }
    let pick = |key: &dyn Fn(&Choice) -> (f64, f64)| -> Vec<usize> {
        choices
            .iter()
            .map(|opts| {
                let mut best = 0;
                for i in 1..opts.len() {
                    if key(&opts[i]) < key(&opts[best]) {
                        best = i;
                    }
                }
                best
            })
            .collect()
    };
    let mut candidates = vec![vec![0usize; choices.len()]];
    if c.allow && choices.iter().any(|o| o.len() > 1) {
        candidates.push(pick(&|o| (o.2, o.1)));
        candidates.push(pick(&|o| (o.1, o.2)));
    }
    let score = |assign: &[usize]| -> Result<(f64, f64), String> {
        let lens = pack_sizes(assign, &choices, blanks, &c, usable_h)?;
        let used: f64 = lens.iter().sum();
        Ok((py_round(used, 6), py_round(used * c.coil, 6)))
    };
    let mut best = candidates[0].clone();
    let mut best_score = score(&best)?;
    for cand in &candidates[1..] {
        let s = score(cand)?;
        if s < best_score {
            best = cand.clone();
            best_score = s;
        }
    }
    if c.allow {
        for i in 0..choices.len() {
            for j in 0..choices[i].len() {
                if j == best[i] {
                    continue;
                }
                let mut trial = best.clone();
                trial[i] = j;
                let s = score(&trial)?;
                if s < best_score {
                    best = trial;
                    best_score = s;
                }
            }
        }
    }
    pack(&best, &choices, blanks, &c, usable_h)
}

/// The column walk shared by the sizing pass and the real pack: calls `place(i, deg,
/// x, y)` for every piece, `new_sheet()` before each sheet.
fn column_walk(assign: &[usize], choices: &[Vec<Choice>], blanks: &[Blank], c: &Cam, usable_h: f64, mut new_sheet: impl FnMut(), mut place: impl FnMut(usize, i32, f64, f64, f64)) -> Result<(), String> {
    let mut items: Vec<(f64, f64, usize, i32)> = (0..blanks.len()).map(|i| {
        let (deg, w, h) = choices[i][assign[i]];
        (h, w, i, deg)
    }).collect();
    items.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    let (mut col_x, mut col_w, mut col_y, mut cur_n, mut col_last_ce) = (c.margin, 0.0f64, c.edge_margin, 0usize, false);
    new_sheet();
    for (h, w, i, deg) in items {
        let ce_item = is_coil_edge(&blanks[i]) && (deg == 0 || deg == 180);
        loop {
            if cur_n == 0 && col_w == 0.0 && ce_item {
                col_x = 0.0;
            }
            if col_y + h <= c.edge_margin + usable_h && col_y + h <= c.coil - c.edge_margin && col_x + w <= c.max_x {
                place(i, deg, col_x, col_y, w);
                col_w = col_w.max(w);
                col_y += h + c.gap;
                cur_n += 1;
                col_last_ce = ce_item;
                break;
            }
            if col_w > 0.0 {
                let use_gap = if col_last_ce && ce_item { 0.0 } else { c.gap };
                col_x += col_w + use_gap;
                col_w = 0.0;
                col_y = c.edge_margin;
                if col_x + w <= c.max_x {
                    continue;
                }
            }
            if cur_n == 0 {
                return Err(format!("{}: cannot place on an empty sheet", blanks[i].name));
            }
            new_sheet();
            (col_x, col_w, col_y, cur_n, col_last_ce) = (c.margin, 0.0, c.edge_margin, 0, false);
        }
    }
    Ok(())
}

fn pack_sizes(assign: &[usize], choices: &[Vec<Choice>], blanks: &[Blank], c: &Cam, usable_h: f64) -> Result<Vec<f64>, String> {
    let rights = std::cell::RefCell::new(Vec::<f64>::new());
    column_walk(assign, choices, blanks, c, usable_h, || rights.borrow_mut().push(0.0), |_, _, x, _, w| {
        let mut r = rights.borrow_mut();
        let last = r.len() - 1;
        r[last] = r[last].max(x + w);
    })?;
    Ok(rights.into_inner().into_iter().map(|r| r + c.sep_gap).collect())
}

fn pack(assign: &[usize], choices: &[Vec<Choice>], blanks: &[Blank], c: &Cam, usable_h: f64) -> Result<Vec<NestSheet>, String> {
    let sheets = std::cell::RefCell::new(Vec::<NestSheet>::new());
    column_walk(assign, choices, blanks, c, usable_h, || sheets.borrow_mut().push(NestSheet::default()), |i, deg, x, y, _| {
        let b = if deg == 0 { blanks[i].clone() } else { rotated(&blanks[i], deg as f64) };
        let [x0, y0, _, _] = b.outline.bbox();
        let moved = b.moved(x - x0, y - y0);
        let mut s = sheets.borrow_mut();
        let last = s.len() - 1;
        s[last].placements.push(Placement { blank: moved, x, y });
    })?;
    let mut sheets = sheets.into_inner();
    for s in &mut sheets {
        finish_seps(s, c.sep_gap, 0.0);
    }
    Ok(sheets)
}

/// The separation cut past the rightmost piece (at its right edge when that piece is a
/// coil-edge piece standing alone there), and the slits coil-edge pieces need.
pub fn finish_seps(sheet: &mut NestSheet, sep_gap: f64, min_sep: f64) {
    let pls = &sheet.placements;
    if pls.is_empty() {
        sheet.separation_x = min_sep;
        sheet.coil_edge_seps.clear();
        return;
    }
    let right_of = |p: &Placement| p.x + p.blank.size().0;
    let mut li = 0;
    for (k, p) in pls.iter().enumerate() {
        if right_of(p) > right_of(&pls[li]) {
            li = k;
        }
    }
    let right = right_of(&pls[li]);
    let on_edge = is_coil_edge(&pls[li].blank) && !pls.iter().enumerate().any(|(k, p)| k != li && right_of(p) > right - 1e-6);
    sheet.separation_x = (if on_edge { right } else { right + sep_gap }).max(min_sep);
    let mut seps = coil_edge_seps_for(pls);
    for p in pls {
        if !is_coil_edge(&p.blank) {
            continue;
        }
        for xe in [py_round(p.x, 6), py_round(right_of(p), 6)] {
            if xe < 1e-4 || (xe - sheet.separation_x).abs() < 1e-4 || seps.iter().any(|q| (xe - q).abs() < 1e-4) {
                continue;
            }
            seps.push(xe);
        }
    }
    seps.sort_by(f64::total_cmp);
    sheet.coil_edge_seps = seps;
}

/// Shared slits between coil-edge pieces standing edge to edge.
pub fn coil_edge_seps_for(pls: &[Placement]) -> Vec<f64> {
    let mut ce: Vec<&Placement> = pls.iter().filter(|p| is_coil_edge(&p.blank)).collect();
    if ce.len() < 2 {
        return vec![];
    }
    ce.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut seps = Vec::new();
    for w in ce.windows(2) {
        let ax1 = w[0].x + w[0].blank.size().0;
        if (ax1 - w[1].x).abs() < 1e-4 {
            seps.push(py_round(ax1, 6));
        }
    }
    seps
}

fn rot_degrees(v: f64) -> f64 {
    let deg = v.rem_euclid(360.0);
    for axis in [0.0, 90.0, 180.0, 270.0, 360.0] {
        if (deg - axis).abs() < 1e-6 {
            return axis % 360.0;
        }
    }
    deg
}

/// The blank turned `deg` counter-clockwise about its box corner and moved back to the
/// origin; holes and bend lines turn with it. A coil-edge piece turned off the coil's
/// axis is cut on its outline.
pub fn rotated(b: &Blank, deg: f64) -> Blank {
    let deg = rot_degrees(deg);
    if deg == 0.0 {
        return b.clone();
    }
    let [x0, y0, _, _] = b.outline.bbox();
    let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
    let rp = |p: Pt| {
        let (dx, dy) = (p.x - x0, p.y - y0);
        if deg == 90.0 {
            Pt::new(-dy, dx)
        } else if deg == 180.0 {
            Pt::new(-dx, -dy)
        } else if deg == 270.0 {
            Pt::new(dy, -dx)
        } else {
            Pt::new(dx * c - dy * s, dx * s + dy * c)
        }
    };
    let re = |e: &Entity| match e {
        Entity::Line(l) => Entity::Line(Line::new(rp(l.a), rp(l.b))),
        Entity::Arc(a) => Entity::Arc(Arc::new(rp(a.center), a.radius, a.start_deg + deg, a.end_deg + deg)),
    };
    let path = Path::new(b.outline.entities.iter().map(re).collect(), b.outline.closed);
    let [nx0, ny0, _, _] = path.bbox();
    let mut out = Blank::new(b.name.clone(), path.moved(-nx0, -ny0));
    out.bend_lines = b.bend_lines.iter().map(|l| Line::new(rp(l.a), rp(l.b)).moved(-nx0, -ny0)).collect();
    out.holes = b.holes.iter().map(|h| Path::new(h.entities.iter().map(re).collect(), h.closed).moved(-nx0, -ny0)).collect();
    if deg == 180.0 {
        out.edge_cuts = b.edge_cuts.iter().map(|h| Path::new(h.entities.iter().map(re).collect(), h.closed).moved(-nx0, -ny0)).collect();
    }
    out.meta = b.meta.clone();
    let acc = (b.meta.get("rot_deg").and_then(as_f64).unwrap_or(0.0) + deg).rem_euclid(360.0);
    if (acc - acc.round()).abs() < 1e-9 && (acc.round() as i64) % 90 == 0 {
        out.set("rot_deg", acc as i64);
    } else {
        out.set_f64("rot_deg", py_round(acc, 4));
    }
    let rotated = out.meta.get("rot_deg").and_then(as_f64).is_some_and(|v| v != 0.0);
    out.set("rotated", rotated);
    if is_coil_edge(b) && deg != 180.0 {
        for k in ["coil_edge", "coil_edge_edges", "coil_edge_notches", "coil_edge_corners", "coil_edge_corner_note"] {
            out.meta.remove(k);
        }
        out.set("coil_edge_off_axis", format!("turned {} deg off the coil - cut on its outline, not against the mill edge", crate::job::fmt_g(deg)));
    }
    out
}

// --- the true-shape nester ------------------------------------------------------

const TS_ARC_TOL: f64 = 0.002;
const PRUNE_EPS: f64 = 1e-9;

fn ts_arc_steps(radius: f64, sweep_deg: f64) -> usize {
    let r = radius.abs();
    let sweep = sweep_deg.to_radians().abs();
    if r <= TS_ARC_TOL || sweep <= 0.0 {
        return 2;
    }
    let half = (1.0 - TS_ARC_TOL / r).max(-1.0).acos();
    ((sweep / (2.0 * half)).ceil() as usize).max(2)
}

/// The outline as a polygon, arcs held within `TS_ARC_TOL`.
pub(crate) fn ts_pts(b: &Blank) -> Vec<(f64, f64)> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for e in &b.outline.entities {
        match e {
            Entity::Arc(a) => {
                let n = ts_arc_steps(a.radius, a.sweep_deg());
                for i in 0..=n {
                    if i == 0 && !pts.is_empty() {
                        continue;
                    }
                    let q = a.point_at(a.start_deg + a.sweep_deg() * i as f64 / n as f64);
                    pts.push((q.x, q.y));
                }
            }
            Entity::Line(l) => {
                if pts.is_empty() {
                    pts.push((l.a.x, l.a.y));
                }
                pts.push((l.b.x, l.b.y));
            }
        }
    }
    pts
}

fn pt_seg(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let (vx, vy) = (x2 - x1, y2 - y1);
    let l2 = vx * vx + vy * vy;
    if l2 <= 1e-18 {
        return (px - x1).hypot(py - y1);
    }
    let u = (((px - x1) * vx + (py - y1) * vy) / l2).clamp(0.0, 1.0);
    (px - (x1 + u * vx)).hypot(py - (y1 + u * vy))
}

pub(crate) fn seg_dist(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> f64 {
    let d1 = (d.0 - c.0) * (a.1 - c.1) - (d.1 - c.1) * (a.0 - c.0);
    let d2 = (d.0 - c.0) * (b.1 - c.1) - (d.1 - c.1) * (b.0 - c.0);
    let d3 = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let d4 = (b.0 - a.0) * (d.1 - a.1) - (b.1 - a.1) * (d.0 - a.0);
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
        return 0.0;
    }
    pt_seg(a.0, a.1, c.0, c.1, d.0, d.1).min(pt_seg(b.0, b.1, c.0, c.1, d.0, d.1)).min(pt_seg(c.0, c.1, a.0, a.1, b.0, b.1)).min(pt_seg(d.0, d.1, a.0, a.1, b.0, b.1))
}

pub(crate) fn point_in(px: f64, py: f64, pts: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % n];
        if (y1 > py) != (y2 > py) {
            let xin = x1 + (py - y1) * (x2 - x1) / (y2 - y1);
            if px < xin {
                inside = !inside;
            }
        }
    }
    inside
}

type Seg = (f64, f64, f64, f64, f64, f64, f64, f64);

fn segs_near(pts: &[(f64, f64)], bx: [f64; 4], gap: f64) -> Vec<Seg> {
    let g = gap + PRUNE_EPS;
    let (bx0, by0, bx1, by1) = (bx[0] - g, bx[1] - g, bx[2] + g, bx[3] + g);
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        let (lx, hx) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
        let (ly, hy) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
        if hx < bx0 || lx > bx1 || hy < by0 || ly > by1 {
            continue;
        }
        out.push((x0, y0, x1, y1, lx, ly, hx, hy));
    }
    out
}

/// Are the two outlines at least `gap` apart (and neither inside the other)?
fn ts_clear(a_pts: &[(f64, f64)], a_box: [f64; 4], b_pts: &[(f64, f64)], b_box: [f64; 4], gap: f64) -> bool {
    if a_box[0] - b_box[2] >= gap || b_box[0] - a_box[2] >= gap || a_box[1] - b_box[3] >= gap || b_box[1] - a_box[3] >= gap {
        return true;
    }
    if a_pts.len() < 2 || b_pts.len() < 2 {
        return true;
    }
    let a_segs = segs_near(a_pts, b_box, gap);
    if !a_segs.is_empty() {
        let b_segs = segs_near(b_pts, a_box, gap);
        if !b_segs.is_empty() {
            let g = gap + PRUNE_EPS;
            let cell = (gap * 4.0).max(1.0);
            let fl = |v: f64| (v / cell).floor() as i64;
            let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
            for (k, s) in b_segs.iter().enumerate() {
                for gx in fl(s.4)..=fl(s.6) {
                    for gy in fl(s.5)..=fl(s.7) {
                        grid.entry((gx, gy)).or_default().push(k);
                    }
                }
            }
            for &(ax, ay, bx, by, lx, ly, hx, hy) in &a_segs {
                let mut seen = HashSet::new();
                for gx in fl(lx - g)..=fl(hx + g) {
                    for gy in fl(ly - g)..=fl(hy + g) {
                        let Some(list) = grid.get(&(gx, gy)) else { continue };
                        for &k in list {
                            if !seen.insert(k) {
                                continue;
                            }
                            let s = b_segs[k];
                            if s.4 - hx > g || lx - s.6 > g || s.5 - hy > g || ly - s.7 > g {
                                continue;
                            }
                            if seg_dist((ax, ay), (bx, by), (s.0, s.1), (s.2, s.3)) < gap {
                                return false;
                            }
                        }
                    }
                }
            }
        }
    }
    !(point_in(a_pts[0].0, a_pts[0].1, b_pts) || point_in(b_pts[0].0, b_pts[0].1, a_pts))
}

/// The turns a piece is tried at.
fn ts_angles(b: &Blank, allow_axis: bool, step: f64) -> Vec<f64> {
    if !allow_axis {
        return vec![0.0];
    }
    let mut angles: Vec<f64> = vec![0.0, 90.0, 180.0, 270.0];
    let add = |angles: &mut Vec<f64>, a: f64| {
        if !angles.contains(&a) {
            angles.push(a);
        }
    };
    let mut edges = Vec::new();
    let mut has_arc = false;
    for e in &b.outline.entities {
        match e {
            Entity::Line(l) => {
                let len = (l.b.x - l.a.x).hypot(l.b.y - l.a.y);
                if len > 1e-9 {
                    edges.push((len, (l.b.y - l.a.y).atan2(l.b.x - l.a.x).to_degrees()));
                }
            }
            Entity::Arc(_) => has_arc = true,
        }
    }
    if !edges.is_empty() {
        let longest = edges.iter().map(|e| e.0).fold(f64::MIN, f64::max);
        for &(len, ang) in &edges {
            if len < 4.0 || len < 0.25 * longest {
                continue;
            }
            let res = (ang + 45.0).rem_euclid(90.0) - 45.0;
            if res.abs() < 1e-6 {
                continue;
            }
            let base = (-res).rem_euclid(360.0);
            for a in [base, (base + 90.0).rem_euclid(360.0), (base + 180.0).rem_euclid(360.0), (base + 270.0).rem_euclid(360.0)] {
                add(&mut angles, a);
            }
        }
    }
    let axis_natured = !has_arc && angles.len() <= 4;
    if step > 0.0 && !axis_natured {
        let mut k = 0.0;
        while k < 360.0 {
            add(&mut angles, k % 360.0);
            k += step;
        }
    }
    let mut out: Vec<f64> = Vec::new();
    for a in angles {
        let v = py_round(a, 2).rem_euclid(360.0);
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out.sort_by(f64::total_cmp);
    out.truncate(64);
    out
}

/// The sheet's right-hand profile per raster row (the gap already added).
struct Raster {
    cell: f64,
    rows: Vec<Option<i64>>,
    r: i64,
}

impl Raster {
    fn new(cell: f64, gap: f64, rows: usize) -> Self {
        Self { cell, rows: vec![None; rows + 2], r: (gap / cell).ceil() as i64 }
    }

    fn cells_of_outline(&self, pts: &[(f64, f64)]) -> HashSet<(i64, i64)> {
        let c = self.cell;
        let mut out = HashSet::new();
        let n = pts.len();
        for i in 0..n {
            let (x1, y1) = pts[i];
            let (x2, y2) = pts[(i + 1) % n];
            let l = (x2 - x1).hypot(y2 - y1);
            let k = ((l / (c * 0.5)) as i64 + 1).max(1);
            for j in 0..=k {
                let t = j as f64 / k as f64;
                out.insert((((x1 + (x2 - x1) * t) / c).floor() as i64, ((y1 + (y2 - y1) * t) / c).floor() as i64));
            }
        }
        out
    }

    fn add(&mut self, pts: &[(f64, f64)]) {
        let c = self.cell;
        let n = pts.len();
        let ymin = pts.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let ymax = pts.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
        let (iy0, iy1) = ((ymin / c).floor() as i64, (ymax / c).floor() as i64);
        let mut rowmax: BTreeMap<i64, i64> = BTreeMap::new();
        for iy in iy0..=iy1 {
            let yc = (iy as f64 + 0.5) * c;
            let mut mx: Option<f64> = None;
            for i in 0..n {
                let (x1, y1) = pts[i];
                let (x2, y2) = pts[(i + 1) % n];
                if (y1 > yc) != (y2 > yc) {
                    let xx = x1 + (yc - y1) * (x2 - x1) / (y2 - y1);
                    if mx.is_none_or(|m| xx > m) {
                        mx = Some(xx);
                    }
                }
            }
            if let Some(m) = mx {
                rowmax.insert(iy, (m / c).floor() as i64);
            }
        }
        for &(x, y) in pts {
            let (iy, ix) = ((y / c).floor() as i64, (x / c).floor() as i64);
            if rowmax.get(&iy).is_none_or(|v| ix > *v) {
                rowmax.insert(iy, ix);
            }
        }
        let r = self.r;
        let len = self.rows.len() as i64;
        for (&iy, &ix) in &rowmax {
            for dy in -r..=r {
                let rr = iy + dy;
                if (0..len).contains(&rr) {
                    let v = ix + r;
                    let slot = &mut self.rows[rr as usize];
                    if slot.is_none_or(|s| v > s) {
                        *slot = Some(v);
                    }
                }
            }
        }
    }

    fn leftmost(&self, profile: &[(i64, i64)], iy: i64, ix_min: i64) -> i64 {
        let n = self.rows.len() as i64;
        let mut best = ix_min;
        for &(r, l) in profile {
            let rr = r + iy;
            if (0..n).contains(&rr)
                && let Some(v) = self.rows[rr as usize]
            {
                best = best.max(v + 1 - l);
            }
        }
        best
    }
}

struct Turned {
    blank: Blank,
    pts: Vec<(f64, f64)>,
    w: f64,
    h: f64,
    profile: Vec<(i64, i64)>,
}

struct Placed {
    pts: Vec<(f64, f64)>,
    bx: [f64; 4],
    blank: Blank,
    x: f64,
    y: f64,
}

type Cache = HashMap<usize, Vec<(f64, Turned)>>;

fn turned(cache: &Cache, i: usize, ang: f64) -> &Turned {
    &cache[&i].iter().find(|(a, _)| *a == ang).expect("prepared").1
}

/// The true-shape nester: every first turn of the largest piece tried, the best kept.
pub fn nest_true_shape(blanks: &[Blank], std: &Standards, allow_rotate: bool) -> Result<Vec<NestSheet>, String> {
    let c = cam_of(std, allow_rotate);
    if blanks.is_empty() {
        return Err("nothing to nest".into());
    }
    let order = ts_order(blanks);
    let mut firsts = ts_angles(&blanks[order[0]], c.allow, c.step);
    if blanks.len() > 12 {
        let mut sweep = Vec::new();
        if c.step > 0.0 {
            let mut k = 0.0;
            while k < 360.0 {
                sweep.push(py_round(k % 360.0, 2));
                k += c.step;
            }
        }
        let kept: Vec<f64> = firsts.iter().copied().filter(|a| !sweep.contains(a) || [0.0, 90.0, 180.0, 270.0].contains(a)).collect();
        firsts = if kept.is_empty() { firsts[..1].to_vec() } else { kept };
    }
    let mut cache: Cache = HashMap::new();
    let mut best: Option<((usize, f64, f64), Vec<NestSheet>)> = None;
    for a0 in firsts {
        let Ok(res) = nest_true_shape_from(blanks, &c, &order, a0, &mut cache) else { continue };
        let key = (res.len(), py_round(res.iter().map(|s| s.separation_x).sum(), 6), a0);
        if best.as_ref().is_none_or(|(k, _)| key.partial_cmp(k) == Some(std::cmp::Ordering::Less)) {
            best = Some((key, res));
        }
    }
    best.map(|b| b.1).ok_or_else(|| "true-shape: no orientation places the first piece".into())
}

fn ts_order(blanks: &[Blank]) -> Vec<usize> {
    let areas: Vec<f64> = blanks.iter().map(Blank::area).collect();
    let mut order: Vec<usize> = (0..blanks.len()).collect();
    order.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]).then_with(|| blanks[a].name.cmp(&blanks[b].name)).then(a.cmp(&b)));
    order
}

fn nest_true_shape_from(blanks: &[Blank], c: &Cam, order: &[usize], first_angle: f64, cache: &mut Cache) -> Result<Vec<NestSheet>, String> {
    let rows = (c.coil / c.cell).ceil() as usize + 1;
    let ix_margin = (c.margin / c.cell - 1e-9).ceil() as i64;
    let usable_h = c.coil - 2.0 * c.edge_margin;
    let mut sheets: Vec<Vec<Placed>> = vec![vec![]];
    let mut rasters = vec![Raster::new(c.cell, c.gap, rows)];
    let probe = Raster::new(c.cell, c.gap, rows);
    for (n_i, &i) in order.iter().enumerate() {
        let b = &blanks[i];
        let angs = if n_i == 0 { vec![first_angle] } else { ts_angles(b, c.allow, c.step) };
        let entry = cache.entry(i).or_default();
        for &ang in &angs {
            if entry.iter().any(|(a, _)| *a == ang) {
                continue;
            }
            let rb = if ang != 0.0 { rotated(b, ang) } else { b.clone() };
            let [x0, y0, x1, y1] = rb.outline.bbox();
            let pts: Vec<(f64, f64)> = ts_pts(&rb).into_iter().map(|p| (p.0 - x0, p.1 - y0)).collect();
            let mut prof: BTreeMap<i64, i64> = BTreeMap::new();
            for (cx, cy) in probe.cells_of_outline(&pts) {
                if prof.get(&cy).is_none_or(|v| cx < *v) {
                    prof.insert(cy, cx);
                }
            }
            entry.push((ang, Turned { blank: rb, pts, w: x1 - x0, h: y1 - y0, profile: prof.into_iter().collect() }));
        }
        let fits = |a: f64| {
            let t = turned(cache, i, a);
            t.h <= usable_h + 1e-9 && t.w <= c.max_x - c.margin + 1e-9
        };
        if !angs.iter().any(|&a| fits(a)) {
            let narrow = angs.iter().map(|&a| turned(cache, i, a).h).fold(f64::INFINITY, f64::min);
            return Err(format!(
                "{}: no turn of this piece fits - the coil gives {usable_h:.2}\" across and the table {:.2}\" along, and at its narrowest the piece is {narrow:.2}\" across; cut it smaller",
                b.name,
                c.max_x - c.margin
            ));
        }
        let mut done = false;
        for si in 0..sheets.len() {
            if let Some((x, y, ang)) = place_on(&sheets[si], &rasters[si], cache, i, &angs, c, ix_margin, usable_h) {
                let p = placed_at(turned(cache, i, ang), x, y);
                rasters[si].add(&p.pts);
                sheets[si].push(p);
                done = true;
                break;
            }
        }
        if !done {
            sheets.push(vec![]);
            rasters.push(Raster::new(c.cell, c.gap, rows));
            let si = sheets.len() - 1;
            let (x, y, ang) = place_on(&sheets[si], &rasters[si], cache, i, &angs, c, ix_margin, usable_h).ok_or_else(|| format!("{}: cannot place on an empty sheet", b.name))?;
            let p = placed_at(turned(cache, i, ang), x, y);
            rasters[si].add(&p.pts);
            sheets[si].push(p);
        }
    }
    let mut out = Vec::new();
    for placed in sheets.into_iter().filter(|s| !s.is_empty()) {
        let mut sheet = NestSheet { placements: placed.into_iter().map(|p| Placement { blank: p.blank, x: p.x, y: p.y }).collect(), ..Default::default() };
        finish_seps(&mut sheet, c.sep_gap, 0.0);
        out.push(sheet);
    }
    if out.is_empty() {
        return Err("nothing to nest".into());
    }
    Ok(out)
}

fn placed_at(t: &Turned, x: f64, y: f64) -> Placed {
    let [bx0, by0, _, _] = t.blank.outline.bbox();
    Placed { pts: t.pts.iter().map(|p| (p.0 + x, p.1 + y)).collect(), bx: [x, y, x + t.w, y + t.h], blank: t.blank.moved(x - bx0, y - by0), x, y }
}

/// The best spot on one sheet: (x, y, turn), or `None` when the piece does not go on.
fn place_on(placed: &[Placed], ras: &Raster, cache: &Cache, i: usize, angles: &[f64], c: &Cam, ix_margin: i64, usable_h: f64) -> Option<(f64, f64, f64)> {
    let right0 = placed.iter().map(|p| p.bx[2]).fold(c.margin, f64::max);
    let mut best: Option<Spot> = None;
    let mut best_right = f64::INFINITY;
    let iy_lo = (c.edge_margin / c.cell - 1e-9).ceil() as i64;
    let y_cells = ((c.y_step / c.cell).round_ties_even() as i64).max(1);
    let mut angs: Vec<f64> = angles.to_vec();
    angs.sort_by(|a, b| turned(cache, i, *a).w.total_cmp(&turned(cache, i, *b).w));
    for ang in angs {
        let t = turned(cache, i, ang);
        let (w, h) = (t.w, t.h);
        if h > usable_h + 1e-9 || w > c.max_x - c.margin + 1e-9 {
            continue;
        }
        if c.margin + w >= best_right - 1e-9 {
            break;
        }
        let area = t.blank.area();
        let iy_hi = ((c.coil - c.edge_margin - h) / c.cell + 1e-9).floor() as i64;
        if iy_hi < iy_lo {
            continue;
        }
        let cands: Vec<(i64, i64)> = if placed.is_empty() {
            vec![(ix_margin, iy_lo)]
        } else {
            let mut coarse = Vec::new();
            let mut iy = iy_lo;
            while iy <= iy_hi {
                coarse.push((ras.leftmost(&t.profile, iy, ix_margin), iy));
                iy += y_cells;
            }
            if coarse[coarse.len() - 1].1 != iy_hi {
                coarse.push((ras.leftmost(&t.profile, iy_hi, ix_margin), iy_hi));
            }
            coarse.sort();
            let mut cands = Vec::new();
            let mut seen = HashSet::new();
            for &(_, iy) in coarse.iter().take(4) {
                for dy in (-y_cells + 1)..y_cells {
                    let jy = iy + dy;
                    if iy_lo <= jy && jy <= iy_hi && seen.insert(jy) {
                        cands.push((ras.leftmost(&t.profile, jy, ix_margin), jy));
                    }
                }
            }
            cands.sort();
            cands
        };
        for (ix, iy) in cands {
            let mut x = ix as f64 * c.cell;
            let y = iy as f64 * c.cell;
            if x + w >= best_right - 1e-9 || x + w > c.max_x + 1e-9 {
                continue;
            }
            let mut ok = false;
            for _ in 0..((1.0 / c.cell) as i64 + 1) {
                let bx = [x, y, x + w, y + h];
                let cand: Vec<(f64, f64)> = t.pts.iter().map(|p| (p.0 + x, p.1 + y)).collect();
                if placed.iter().all(|p| ts_clear(&cand, bx, &p.pts, p.bx, c.gap)) {
                    ok = true;
                    break;
                }
                x += c.cell;
            }
            if !ok || x + w > c.max_x + 1e-9 || x + w >= best_right - 1e-9 {
                continue;
            }
            let right = right0.max(x + w);
            let dead = (w * h - area) / c.coil * 0.5;
            let key = (py_round(right + dead, 6), py_round(x, 6), py_round(y, 6));
            if best.as_ref().is_none_or(|b| key.partial_cmp(&b.0) == Some(std::cmp::Ordering::Less)) {
                best = Some((key, x, y, ang));
                best_right = right;
            }
            break;
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

// --- a layout made by hand --------------------------------------------------------

/// The blank mirrored left to right across its own box; the entities run backwards so
/// the winding stays (outers clockwise, holes counter-clockwise). `meta.flip` toggles.
pub fn mirrored(b: &Blank) -> Blank {
    let [x0, _, x1, _] = b.outline.bbox();
    let sx = x0 + x1;
    let mp = |p: Pt| Pt::new(sx - p.x, p.y);
    let me = |e: &Entity| match e {
        Entity::Line(l) => Entity::Line(Line::new(mp(l.b), mp(l.a))),
        Entity::Arc(a) => Entity::Arc(Arc::new(mp(a.center), a.radius, 180.0 - a.end_deg, 180.0 - a.start_deg)),
    };
    let mpath = |p: &Path| Path::new(p.entities.iter().rev().map(me).collect(), p.closed);
    let mut out = Blank::new(b.name.clone(), mpath(&b.outline));
    out.bend_lines = b.bend_lines.iter().map(|l| Line::new(mp(l.a), mp(l.b))).collect();
    out.holes = b.holes.iter().map(mpath).collect();
    out.edge_cuts = b.edge_cuts.iter().map(mpath).collect();
    out.meta = b.meta.clone();
    let was = truthy(b.meta.get("flip"));
    out.set("flip", if was { 0 } else { 1 });
    out
}

/// A layout's `rot` as degrees in [0, 360): a number, `true` (90) or nothing (0);
/// within 1e-6 of a square turn it is that turn.
pub fn layout_rot(v: Option<&serde_json::Value>, pid: &str) -> Result<f64, String> {
    use serde_json::Value;
    let deg = match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => return Ok(0.0),
        Some(Value::Bool(true)) => return Ok(90.0),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    };
    if !deg.is_finite() {
        return Err(format!("piece '{pid}': invalid rotation {}", v.map(|v| v.to_string()).unwrap_or_default()));
    }
    Ok(rot_degrees(deg))
}

/// How far to move a piece, in shop inches: 16ths rounded up (so the move clears), or
/// thousandths under a sixteenth.
pub fn say_move(v: f64) -> String {
    let v = v.abs();
    if v < 1.0 / 16.0 {
        return format!("{v:.3}\"");
    }
    let n = (v * 16.0 - 1e-6).ceil() as i64;
    let (w, mut r) = (n / 16, n % 16);
    if r == 0 {
        return format!("{w}\"");
    }
    let mut d = 16;
    while r % 2 == 0 {
        r /= 2;
        d /= 2;
    }
    format!("{}{r}/{d}\"", if w != 0 { format!("{w}-") } else { String::new() })
}

/// The clearance between two outlines (0 when they touch, cross or one holds the other).
fn ts_gap(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..a.len().saturating_sub(1) {
        for j in 0..b.len().saturating_sub(1) {
            best = best.min(seg_dist(a[i], a[i + 1], b[j], b[j + 1]));
        }
    }
    if best == f64::INFINITY || point_in(a[0].0, a[0].1, b) || point_in(b[0].0, b[0].1, a) {
        return 0.0;
    }
    best
}

fn gap_message(a: &str, b: &str, d: f64, gap: f64) -> String {
    if d <= 1e-6 {
        return format!("{a} and {b} overlap - parts need {}\" between them; move one clear of the other", crate::job::fmt_g(gap));
    }
    format!("{a} and {b} are only {d:.3}\" apart - parts need {}\" between them; move one {:.3}\" further away", crate::job::fmt_g(gap), gap - d)
}

fn layout_num(v: Option<&serde_json::Value>) -> Option<f64> {
    match v? {
        serde_json::Value::String(s) => s.trim().parse().ok(),
        o => as_f64(o),
    }
}

/// Every piece exactly where the person put it: `layout` maps each piece's `meta.pid`
/// to {sheet, x, y, rot, flip} (turned first, then mirrored), plus `sep` {sheet: x}
/// separation cut overrides. Refused, naming the piece, when one is off the coil or the
/// table, or two pieces are closer than the part gap.
pub fn nest_manual(blanks: &[Blank], layout: &serde_json::Map<String, serde_json::Value>, std: &Standards) -> Result<Vec<NestSheet>, String> {
    use crate::job::fmt_g;
    const TOLQ: f64 = 2.5e-4;
    let cam = std.cam();
    let coil = num(cam, "coil_width", 60.0);
    let margin = num(cam, "sheet_margin", 0.125);
    let gap = num(cam, "part_gap", 0.25);
    let sep_gap = num(cam, "separation_gap", 0.125);
    let max_x = num(cam, "max_nest_x", 118.0);
    let edge_margin = cam.get("coil_edge_margin").and_then(as_f64).unwrap_or(margin);
    let empty = serde_json::Map::new();
    let sep_over = layout.get("sep").and_then(|v| v.as_object()).unwrap_or(&empty);
    let mut by_sheet: BTreeMap<i64, Vec<Placement>> = BTreeMap::new();
    for b in blanks {
        let pid = b.meta.get("pid").and_then(|v| v.as_str()).unwrap_or("");
        let Some(spec) = layout.get(pid).and_then(|v| v.as_object()) else {
            return Err(format!("manual layout missing piece '{pid}'"));
        };
        let deg = layout_rot(spec.get("rot"), pid)?;
        let mut b = if deg != 0.0 { rotated(b, deg) } else { b.clone() };
        if truthy(spec.get("flip")) {
            b = mirrored(&b);
        }
        let [x0, y0, x1, y1] = b.outline.bbox();
        let (Some(x), Some(y)) = (layout_num(spec.get("x")), layout_num(spec.get("y"))) else {
            return Err(format!("manual layout: piece '{pid}' has no place (x and y)"));
        };
        let (w, h) = (x1 - x0, y1 - y0);
        let name = b.name.clone();
        let lead = if is_coil_edge(&b) { 0.0 } else { margin };
        if x < lead - TOLQ {
            let what = if x < -TOLQ {
                format!("starts {} off the start of the sheet", say_move(-x))
            } else {
                format!("starts {} inside the {}\" sheet margin", say_move(lead - x), fmt_g(lead))
            };
            return Err(format!("{name}: {what} - parts stay {}\" in from the start of the sheet; move it {} right", fmt_g(lead), say_move(lead - x)));
        }
        let usable = coil - 2.0 * edge_margin;
        if y + h > coil - edge_margin + TOLQ && h > usable + TOLQ {
            return Err(format!(
                "{name}: is {h:.3}\" across, past the {}\" coil edge wherever it sits ({usable:.3}\" of the coil is usable); turn it so a shorter side runs across the coil{}",
                fmt_g(coil),
                edge_hint(edge_margin)
            ));
        }
        if y < edge_margin - TOLQ || y + h > coil - edge_margin + TOLQ {
            let far = y + h > coil - edge_margin + TOLQ;
            let over = if far { y + h - (coil - edge_margin) } else { edge_margin - y };
            let past = if far { y + h - coil } else { -y };
            let what = if past > TOLQ {
                format!("hangs {} past the {}\" coil edge", say_move(past), fmt_g(coil))
            } else {
                format!("comes {} into the {}\" hold-off at the coil edge", say_move(over), fmt_g(edge_margin))
            };
            return Err(format!(
                "{name}: {what} - it is {h:.3}\" across and {usable:.3}\" of the coil is usable; move it {} back from that edge{}",
                say_move(over),
                edge_hint(edge_margin)
            ));
        }
        if x + w > max_x + TOLQ {
            if w > max_x - lead + TOLQ {
                return Err(format!("{name}: is {w:.3}\" long, longer than the {}\" table wherever it sits; turn it or cut it shorter", fmt_g(max_x)));
            }
            return Err(format!("{name}: runs {} past the end of the {}\" table; move it {} left", say_move(x + w - max_x), fmt_g(max_x), say_move(x + w - max_x)));
        }
        let sheet = spec.get("sheet").and_then(as_f64).map(|v| v.trunc() as i64).unwrap_or(0);
        by_sheet.entry(sheet).or_default().push(Placement { blank: b.moved(x - x0, y - y0), x, y });
    }
    let true_shape = truthy(cam.get("nest_true_shape"));
    let mut sheets = Vec::new();
    for (idx, placements) in by_sheet {
        let boxes: Vec<[f64; 4]> = placements
            .iter()
            .map(|p| {
                let (w, h) = p.blank.size();
                [p.x, p.y, p.x + w, p.y + h]
            })
            .collect();
        let outls: Vec<Vec<(f64, f64)>> = if true_shape { placements.iter().map(|p| ts_pts(&p.blank)).collect() } else { vec![] };
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let (a, bx) = (boxes[i], boxes[j]);
                let sep_x = a[0].max(bx[0]) - a[2].min(bx[2]);
                let sep_y = a[1].max(bx[1]) - a[3].min(bx[3]);
                if is_coil_edge(&placements[i].blank) && is_coil_edge(&placements[j].blank) && sep_x.abs() < 2.5e-4 {
                    continue;
                }
                let (na, nb) = (&placements[i].blank.name, &placements[j].blank.name);
                if true_shape {
                    if !ts_clear(&outls[i], a, &outls[j], bx, gap - 2.5e-4) {
                        return Err(gap_message(na, nb, ts_gap(&outls[i], &outls[j]), gap));
                    }
                } else if sep_x < gap - 2.5e-4 && sep_y < gap - 2.5e-4 {
                    return Err(gap_message(na, nb, sep_x.max(sep_y), gap));
                }
            }
        }
        let mut sheet = NestSheet { placements, ..Default::default() };
        let want = layout_num(sep_over.get(&idx.to_string())).unwrap_or(0.0);
        finish_seps(&mut sheet, sep_gap, want);
        sheets.push(sheet);
    }
    if sheets.is_empty() {
        return Err("manual layout has no pieces".into());
    }
    Ok(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn python_rounding_is_half_even_on_the_exact_value() {
        assert_eq!(py_round(2.675, 2), 2.67);
        assert_eq!(py_round(0.125, 2), 0.12);
        assert_eq!(py_round(1.0000004, 6), 1.0);
    }

    #[test]
    fn a_quarter_turn_keeps_the_piece_at_the_origin() {
        let b = Blank::new("P", Path::rect(2.0, 3.0, 10.0, 4.0));
        let r = rotated(&b, 90.0);
        assert_eq!(r.size(), (4.0, 10.0));
        assert_eq!(r.outline.bbox()[..2], [0.0, 0.0]);
        assert_eq!(r.meta["rot_deg"], Value::from(90));
    }
}
