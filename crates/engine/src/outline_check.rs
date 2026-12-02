//! Does a cut outline cross or touch itself? A torch path that crosses itself cuts a
//! part that falls apart. Pure geometry, no shop numbers: arcs are walked as chords no
//! longer than 2 degrees; a crossing is proper (the two edges' interiors cross by more
//! than a hair), so edges that only touch are not crossings; a touch is two edges that
//! are not neighbours meeting (a deliberate zero-width slit is not a touch).

use crate::geometry::{Entity, Path, py_hypot};
use crate::patterns::gap2::loft::py_sum;

type Seg = [f64; 4];

fn segments(path: &Path, arc_step_deg: f64) -> Vec<Seg> {
    let mut out = Vec::new();
    for e in &path.entities {
        match e {
            Entity::Line(l) => out.push([l.a.x, l.a.y, l.b.x, l.b.y]),
            Entity::Arc(a) => {
                let n = ((a.sweep_deg().abs() / arc_step_deg).ceil() as usize).max(2);
                let mut p = a.point_at(a.start_deg);
                for k in 1..=n {
                    let q = a.point_at(a.start_deg + a.sweep_deg() * k as f64 / n as f64);
                    out.push([p.x, p.y, q.x, q.y]);
                    p = q;
                }
            }
        }
    }
    out.retain(|s| (s[0], s[1]) != (s[2], s[3]) && s.iter().all(|v| v.is_finite()));
    out
}

/// Every point of the outline is a number.
pub fn is_finite(path: &Path) -> bool {
    path.entities.iter().all(|e| match e {
        Entity::Line(l) => [l.a.x, l.a.y, l.b.x, l.b.y].iter().all(|v| v.is_finite()),
        Entity::Arc(a) => [a.center.x, a.center.y, a.radius, a.start_deg, a.sweep_deg()].iter().all(|v| v.is_finite()),
    })
}

fn orient(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn proper_cross(s: &Seg, t: &Seg, eps: f64) -> Option<(f64, f64)> {
    let [ax, ay, bx, by] = *s;
    let [cx, cy, dx, dy] = *t;
    let ls = (bx - ax).hypot(by - ay);
    let lt = (dx - cx).hypot(dy - cy);
    if ls <= 0.0 || lt <= 0.0 {
        return None;
    }
    let d1 = orient(ax, ay, bx, by, cx, cy) / ls;
    let d2 = orient(ax, ay, bx, by, dx, dy) / ls;
    let d3 = orient(cx, cy, dx, dy, ax, ay) / lt;
    let d4 = orient(cx, cy, dx, dy, bx, by) / lt;
    let straddle = |p: f64, q: f64| (p > eps && q < -eps) || (p < -eps && q > eps);
    if straddle(d1, d2) && straddle(d3, d4) {
        let f = d3 / (d3 - d4);
        return Some((ax + f * (bx - ax), ay + f * (by - ay)));
    }
    None
}

fn bx(s: &Seg) -> [f64; 4] {
    [s[0].min(s[2]), s[1].min(s[3]), s[0].max(s[2]), s[1].max(s[3])]
}

fn apart(a: &[f64; 4], b: &[f64; 4], pad: f64) -> bool {
    a[0] > b[2] + pad || b[0] > a[2] + pad || a[1] > b[3] + pad || b[1] > a[3] + pad
}

/// The grid cell for the pair search: a 48th of the part, never more than four typical
/// edges long, never under a quarter inch nor under the edges' total length over 64 per
/// edge (only the speed moves: every pair of edges that can meet shares a cell).
fn cell_of(segs: &[Seg], span: f64) -> f64 {
    let mut lens: Vec<f64> = segs.iter().map(|s| py_hypot(s[2] - s[0], s[3] - s[1])).collect();
    lens.sort_by(f64::total_cmp);
    let typical = if lens.is_empty() { span } else { lens[lens.len() / 2] };
    let cell = (span / 48.0).min(4.0 * typical).max(0.25);
    let n = lens.len().max(1) as f64;
    cell.max(py_sum(lens.iter().copied()) / (64.0 * n))
}

/// Cell -> indices of the edges that pass within `pad` of it, the cells in the order
/// they were first filled (the order the pair search walks them). A short edge goes in
/// every cell of its box grown by `pad`; a long one (more than 64 cells of box) in the
/// cells along it - points every half cell and their eight neighbours.
fn grid(segs: &[Seg], x0: f64, y0: f64, cell: f64, pad: f64) -> Vec<Vec<usize>> {
    if !cell.is_finite() || !pad.is_finite() {
        return vec![(0..segs.len()).collect()];
    }
    let mut order: Vec<Vec<usize>> = Vec::new();
    let mut at: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
    let mut put = |c: (i64, i64), i: usize, order: &mut Vec<Vec<usize>>| {
        let k = *at.entry(c).or_insert_with(|| {
            order.push(Vec::new());
            order.len() - 1
        });
        order[k].push(i);
    };
    for (i, s) in segs.iter().enumerate() {
        let gx0 = ((s[0].min(s[2]) - pad - x0) / cell) as i64;
        let gx1 = ((s[0].max(s[2]) + pad - x0) / cell) as i64;
        let gy0 = ((s[1].min(s[3]) - pad - y0) / cell) as i64;
        let gy1 = ((s[1].max(s[3]) + pad - y0) / cell) as i64;
        if (gx1 - gx0 + 1) * (gy1 - gy0 + 1) <= 64 {
            for gx in gx0..=gx1 {
                for gy in gy0..=gy1 {
                    put((gx, gy), i, &mut order);
                }
            }
            continue;
        }
        let n = (py_hypot(s[2] - s[0], s[3] - s[1]) / (0.5 * cell)).ceil() as i64 + 1;
        let mut seen = std::collections::HashSet::new();
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let cx = ((s[0] + (s[2] - s[0]) * t - x0) / cell) as i64;
            let cy = ((s[1] + (s[3] - s[1]) * t - y0) / cell) as i64;
            for dx in [-1, 0, 1] {
                for dy in [-1, 0, 1] {
                    let c = (cx + dx, cy + dy);
                    if seen.insert(c) {
                        put(c, i, &mut order);
                    }
                }
            }
        }
    }
    order
}

/// The corner of the edges' box and the part's larger extent.
fn origin_span(segs: &[Seg]) -> (f64, f64, f64) {
    let xs = segs.iter().flat_map(|s| [s[0], s[2]]);
    let ys = segs.iter().flat_map(|s| [s[1], s[3]]);
    let (x0, x1) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (y0, y1) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    (x0, y0, (x1 - x0).max(y1 - y0).max(1e-6))
}

/// Where the outline first crosses itself, or `None` when it is simple. The pairs are
/// walked cell by cell, so the crossing named is the one the Python engine names.
pub fn first_crossing(path: &Path) -> Option<(f64, f64)> {
    let eps = 1e-6;
    let segs = segments(path, 2.0);
    let n = segs.len();
    if n < 4 {
        return None;
    }
    let (x0, y0, span) = origin_span(&segs);
    let cells = grid(&segs, x0, y0, cell_of(&segs, span), eps);
    let boxes: Vec<_> = segs.iter().map(bx).collect();
    let mut seen = std::collections::HashSet::new();
    for members in &cells {
        for (a, &i) in members.iter().enumerate() {
            for &j in &members[a + 1..] {
                if j - i == 1 || j - i == n - 1 || !seen.insert((i, j)) {
                    continue;
                }
                if apart(&boxes[i], &boxes[j], eps) {
                    continue;
                }
                if let Some(hit) = proper_cross(&segs[i], &segs[j], eps) {
                    return Some(hit);
                }
            }
        }
    }
    None
}

/// Index pairs that belong to a deliberate zero-width slit (the walk runs out along a
/// line and straight back).
fn slit_pairs(segs: &[Seg]) -> std::collections::HashSet<(usize, usize)> {
    let n = segs.len();
    let mut lines = Vec::new();
    let mut out = std::collections::HashSet::new();
    for i in 0..n {
        let (a, b) = (segs[i], segs[(i + 1) % n]);
        let (ux, uy, vx, vy) = (a[2] - a[0], a[3] - a[1], b[2] - b[0], b[3] - b[1]);
        let (la, lb) = (ux.hypot(uy), vx.hypot(vy));
        if la < 1e-9 || lb < 1e-9 {
            continue;
        }
        if (ux * vx + uy * vy) / (la * lb) < -1.0 + 1e-9 && (ux * vy - uy * vx).abs() <= 1e-9 * la * lb {
            lines.push((a[0], a[1], a[2], a[3], la));
            let ring: Vec<usize> = [n - 1, 0, 1, 2].iter().map(|d| (i + d) % n).collect();
            for &x in &ring {
                for &y in &ring {
                    if x < y {
                        out.insert((x, y));
                    }
                }
            }
        }
    }
    for (x0, y0, x1, y1, ll) in lines {
        let on: Vec<usize> = (0..n)
            .filter(|&i| {
                let s = segs[i];
                [(s[0], s[1]), (s[2], s[3])].iter().all(|&(px, py)| orient(x0, y0, x1, y1, px, py).abs() <= 1e-7 * ll.max(1.0))
            })
            .collect();
        for &x in &on {
            for &y in &on {
                if x < y {
                    out.insert((x, y));
                }
            }
        }
    }
    out
}

fn near(px: f64, py: f64, s: &Seg, eps: f64) -> bool {
    let [ax, ay, bxx, byy] = *s;
    let (vx, vy) = (bxx - ax, byy - ay);
    let den = vx * vx + vy * vy;
    let t = if den != 0.0 { ((px - ax) * vx + (py - ay) * vy) / den } else { 0.0 };
    let t = t.clamp(0.0, 1.0);
    (px - (ax + t * vx)).hypot(py - (ay + t * vy)) <= eps
}

/// Where the outline first touches itself (two edges that are not neighbours meet), or
/// `None`.
pub fn first_touch(path: &Path) -> Option<(f64, f64)> {
    let eps = 1e-7;
    let segs = segments(path, 2.0);
    let n = segs.len();
    if n < 4 {
        return None;
    }
    let slits = slit_pairs(&segs);
    let (x0, y0, span) = origin_span(&segs);
    let cell = cell_of(&segs, span);
    let tol: Vec<f64> = segs.iter().map(|s| eps * py_hypot(s[2] - s[0], s[3] - s[1]).max(1.0)).collect();
    let pad = tol.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let cells = grid(&segs, x0, y0, cell, pad);
    let boxes: Vec<_> = segs.iter().map(bx).collect();
    let mut seen = std::collections::HashSet::new();
    for members in &cells {
        for (a, &i) in members.iter().enumerate() {
            for &j in &members[a + 1..] {
                if !seen.insert((i, j)) {
                    continue;
                }
                let gap = j - i;
                if gap == 1 || gap == 2 || gap == n - 1 || gap == n - 2 || slits.contains(&(i, j)) {
                    continue;
                }
                let (es, et) = (tol[i], tol[j]);
                if apart(&boxes[i], &boxes[j], es.max(et)) {
                    continue;
                }
                let (s, t) = (&segs[i], &segs[j]);
                for (px, py, seg, e) in [(s[0], s[1], t, et), (s[2], s[3], t, et), (t[0], t[1], s, es), (t[2], t[3], s, es)] {
                    if near(px, py, seg, e) {
                        return Some((px, py));
                    }
                }
            }
        }
    }
    None
}

/// What is wrong with a cut that the torch cannot make into one part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Defect {
    Crosses(f64, f64),
    Touches(f64, f64),
}

pub fn first_defect(path: &Path) -> Option<Defect> {
    if let Some((x, y)) = first_crossing(path) {
        return Some(Defect::Crosses(x, y));
    }
    first_touch(path).map(|(x, y)| Defect::Touches(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;

    #[test]
    fn a_bow_tie_crosses_and_a_square_does_not() {
        let sq = Path::polygon(&[Pt::new(0.0, 0.0), Pt::new(2.0, 0.0), Pt::new(2.0, 2.0), Pt::new(0.0, 2.0)]);
        assert_eq!(first_defect(&sq), None);
        let bow = Path::polygon(&[Pt::new(0.0, 0.0), Pt::new(2.0, 2.0), Pt::new(2.0, 0.0), Pt::new(0.0, 2.0)]);
        assert!(matches!(first_defect(&bow), Some(Defect::Crosses(..))));
    }

    #[test]
    fn a_zero_width_slit_is_not_a_touch() {
        let p = Path::polygon(&[
            Pt::new(0.0, 0.0),
            Pt::new(2.0, 0.0),
            Pt::new(2.0, 1.0),
            Pt::new(1.0, 1.0),
            Pt::new(1.0, 0.5),
            Pt::new(1.0, 1.0),
            Pt::new(0.0, 1.0),
        ]);
        assert_eq!(first_defect(&p), None);
    }
}
