//! Filler parts: small standard parts nested into the scrap of each sheet after the main
//! nest.
//!
//! The shop keeps a filler list (plates, collars, caps, tabs - any item the engine can
//! build), each with the most copies a job should make (0 = as many as fit). With fillers
//! on, every sheet is searched for room the job does not use - between and above the
//! pieces, and inside the holes cut in them. A filler is placed only where it keeps the
//! part gap from every cut on the sheet and inside the sheet's own used length: it never
//! lengthens a sheet or adds one.
//!
//! Fillers are tried in list order, each at 0 and 90 degrees (when the shop turns pieces),
//! bottom-left first, on an occupancy grid (`fillers.step` / 2 cells) of every outline and
//! hole dilated by the part gap, each candidate then checked exactly. A filler inside a
//! piece's hole is cut before that piece. A filler moved by hand (`fillers.pins`) is put
//! back where it was while it still fits, else placed again with a note.

use crate::blank::Blank;
use crate::nest::{Placement, mirrored, point_in, rotated, seg_dist, ts_pts};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards, as_f64, truthy};
use serde_json::{Map, Value};

/// The piece's role in a filler's name, unless the filler's own name already says it.
fn role_word(name: &str, role: &str) -> String {
    let r = role.trim();
    if r.is_empty() || name.to_lowercase().contains(&r.to_lowercase()) { String::new() } else { r.to_string() }
}

/// The shop's `fillers` block; a file without one reads the neutral file's.
pub fn config(std: &Standards) -> Obj {
    let blk = std.block("fillers");
    if blk.is_empty() { Standards::neutral().block("fillers").clone() } else { blk.clone() }
}

/// (on, parts) for a job: the job's own `fillers` {on, parts} wins over the shop's.
pub fn job_fillers(job: &Map<String, Value>, std: &Standards) -> (bool, Vec<Obj>) {
    let cfg = config(std);
    let mut on = truthy(cfg.get("on"));
    let mut parts: Vec<Value> = cfg.get("parts").and_then(Value::as_array).cloned().unwrap_or_default();
    match job.get("fillers") {
        Some(Value::Object(jf)) => {
            if jf.contains_key("on") {
                on = truthy(jf.get("on"));
            }
            if let Some(Value::Array(p)) = jf.get("parts") {
                parts = p.clone();
            }
        }
        Some(Value::Bool(b)) => on = *b,
        _ => {}
    }
    (on, parts.into_iter().filter_map(|p| p.as_object().cloned()).collect())
}

// -- the occupancy grid ------------------------------------------------------------

struct Grid {
    c: f64,
    nx: usize,
    ny: usize,
    occ: Vec<Vec<u8>>,
    sat: Option<Vec<Vec<i64>>>,
}

fn floor_i(v: f64) -> i64 {
    v.floor() as i64
}

impl Grid {
    fn new(x_max: f64, y_max: f64, cell: f64) -> Self {
        let nx = (x_max / cell).ceil() as usize + 1;
        let ny = (y_max / cell).ceil() as usize + 1;
        Self { c: cell, nx, ny, occ: vec![vec![0; nx]; ny], sat: None }
    }

    /// Every cell within `gap` of the metal of `loops` (outer + holes, even-odd) is taken.
    fn mark_region(&mut self, loops: &[Vec<(f64, f64)>], gap: f64) {
        let c = self.c;
        let ys: Vec<f64> = loops.iter().flatten().map(|p| p.1).collect();
        if ys.is_empty() {
            return;
        }
        let ymin = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let ymax = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let j0 = floor_i((ymin - gap) / c).max(0);
        let j1 = floor_i((ymax + gap) / c).min(self.ny as i64 - 1);
        let mut segs = Vec::new();
        for lp in loops {
            for k in 0..lp.len() {
                segs.push((lp[k], lp[(k + 1) % lp.len()]));
            }
        }
        let mut verts: Vec<f64> = ys.iter().map(|y| crate::nest::py_round(*y, 9)).collect();
        verts.sort_by(f64::total_cmp);
        verts.dedup();
        let mut j = j0;
        while j <= j1 {
            let (ya, yb) = (j as f64 * c - gap, (j + 1) as f64 * c + gap);
            let mut ivs: Vec<(f64, f64)> = Vec::new();
            // edges inside the band
            for &((x1, y1), (x2, y2)) in &segs {
                let (lo, hi) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
                if hi < ya || lo > yb {
                    continue;
                }
                if (y2 - y1).abs() < 1e-12 {
                    ivs.push((x1.min(x2), x1.max(x2)));
                    continue;
                }
                let ta = (ya.max(lo) - y1) / (y2 - y1);
                let tb = (yb.min(hi) - y1) / (y2 - y1);
                let (xa, xb) = (x1 + (x2 - x1) * ta, x1 + (x2 - x1) * tb);
                ivs.push((xa.min(xb), xa.max(xb)));
            }
            // the interior at the band's edges and at every vertex inside it
            let mut samples = vec![ya, yb];
            samples.extend(verts.iter().copied().filter(|v| ya < *v && *v < yb));
            for y in samples {
                let mut xs: Vec<f64> = Vec::new();
                for &((x1, y1), (x2, y2)) in &segs {
                    if (y1 > y) != (y2 > y) {
                        xs.push(x1 + (y - y1) * (x2 - x1) / (y2 - y1));
                    }
                }
                xs.sort_by(f64::total_cmp);
                let mut k = 0;
                while k + 1 < xs.len() {
                    ivs.push((xs[k], xs[k + 1]));
                    k += 2;
                }
            }
            if !ivs.is_empty() {
                let row = &mut self.occ[j as usize];
                for (a, b) in ivs {
                    let i0 = floor_i((a - gap) / c).max(0);
                    let i1 = floor_i((b + gap) / c).min(self.nx as i64 - 1);
                    let mut i = i0;
                    while i <= i1 {
                        row[i as usize] = 1;
                        i += 1;
                    }
                }
            }
            j += 1;
        }
        self.sat = None;
    }

    fn build(&mut self) {
        let (nx, ny) = (self.nx, self.ny);
        let mut s = vec![vec![0i64; nx + 1]; ny + 1];
        for j in 0..ny {
            let mut run = 0;
            for i in 0..nx {
                run += self.occ[j][i] as i64;
                s[j + 1][i + 1] = s[j][i + 1] + run;
            }
        }
        self.sat = Some(s);
    }

    /// Cells i0..=i1 x j0..=j1 all free.
    fn free(&mut self, i0: usize, j0: usize, i1: usize, j1: usize) -> bool {
        if self.sat.is_none() {
            self.build();
        }
        let s = self.sat.as_ref().expect("built");
        s[j1 + 1][i1 + 1] - s[j0][i1 + 1] - s[j1 + 1][i0] + s[j0][i0] == 0
    }
}

// -- exact clearance -----------------------------------------------------------------

type Loop = Vec<(f64, f64)>;
type BoxF = (f64, f64, f64, f64);

fn loops_of(b: &Blank) -> Vec<Loop> {
    let mut out = vec![ts_pts(b)];
    for h in &b.holes {
        out.push(ts_pts(&Blank::new("", h.clone())));
    }
    out
}

fn bbox(pts: &[(f64, f64)]) -> BoxF {
    pts.iter().fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)))
}

fn min_dist(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..a.len().saturating_sub(1) {
        for k in 0..b.len().saturating_sub(1) {
            let d = seg_dist(a[i], a[i + 1], b[k], b[k + 1]);
            if d < best {
                best = d;
                if best <= 0.0 {
                    return 0.0;
                }
            }
        }
    }
    best
}

fn in_metal(px: f64, py: f64, loops: &[Loop]) -> bool {
    point_in(px, py, &loops[0]) && !loops[1..].iter().any(|h| point_in(px, py, h))
}

/// A piece already on the sheet: its loops, their boxes, the outline's box, and which
/// placement it is (an index into the sheet's placements as they were).
struct Placed {
    loops: Vec<Loop>,
    boxes: Vec<BoxF>,
    bx: BoxF,
    id: usize,
}

fn apart(a: BoxF, b: BoxF, gap: f64) -> bool {
    a.0 - b.2 >= gap || b.0 - a.2 >= gap || a.1 - b.3 >= gap || b.1 - a.3 >= gap
}

/// (clear, the index of the piece whose hole holds the candidate).
fn clear(cand: &[(f64, f64)], cbox: BoxF, placed: &[Placed], gap: f64) -> (bool, Option<usize>) {
    let mut host = None;
    for (k, p) in placed.iter().enumerate() {
        if apart(cbox, p.bx, gap) {
            continue;
        }
        for (lp, lb) in p.loops.iter().zip(&p.boxes) {
            if apart(cbox, *lb, gap) {
                continue;
            }
            let mut closed = lp.clone();
            closed.push(lp[0]);
            if min_dist(cand, &closed) < gap {
                return (false, None);
            }
        }
        if in_metal(cand[0].0, cand[0].1, &p.loops) {
            return (false, None);
        }
        // the candidate holds the piece?
        if point_in(p.loops[0][0].0, p.loops[0][0].1, cand) {
            return (false, None);
        }
        if point_in(cand[0].0, cand[0].1, &p.loops[0]) {
            host = Some(k);
        }
    }
    (true, host)
}

/// One filler's copy as the templates give it: the part's spec and its pieces.
pub type Template = (Obj, Vec<Blank>);

/// What a filler may use on one sheet: (x limit, height, edge margin).
pub type Bounds = (f64, f64, f64);

/// The sheet a filler search runs on: its placements, separation cut, stock and index.
pub struct FillSheet<'a> {
    pub placements: &'a mut Vec<Placement>,
    pub separation_x: f64,
    pub stock: Option<(String, String)>,
    pub index: usize,
    pub bounds: Option<Bounds>,
}

/// "FILLER <name> #<k>[ <role>]" read back.
fn pin_name(s: &str) -> Option<(String, usize, String)> {
    let rest = s.strip_prefix("FILLER ")?;
    // the name may hold " #", the copy number is the last " #<digits>" followed by the
    // end or a space
    let mut best = None;
    let bytes: Vec<(usize, char)> = rest.char_indices().collect();
    for (pos, _) in bytes.iter().filter(|(_, c)| *c == '#') {
        if *pos == 0 || !rest[..*pos].ends_with(' ') {
            continue;
        }
        let after = &rest[pos + 1..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        let tail = &after[digits.len()..];
        let role = if tail.is_empty() {
            String::new()
        } else if let Some(r) = tail.strip_prefix(' ') {
            r.to_string()
        } else {
            continue;
        };
        // the regex is greedy on the name: the last match wins
        best = Some((rest[..pos - 1].to_string(), digits.parse().ok()?, role));
    }
    best
}

fn num_of(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(v) => as_f64(v),
        None => None,
    }
}

/// Place filler parts on every sheet in place. `templates(stock)` gives the parts for a
/// sheet's stock; each sheet's `bounds` (else the coil up to the separation cut). Returns
/// the filler pieces placed and the notes.
pub fn fill_sheets(sheets: &mut [FillSheet], mut templates: impl FnMut(&(String, String)) -> Vec<Template>, std: &Standards, pins: &[Value]) -> (Vec<Blank>, Vec<String>) {
    let cam = std.cam();
    let cfg = config(std);
    let n = |k: &str, d: f64| cam.get(k).and_then(as_f64).unwrap_or(d);
    let coil = n("coil_width", 60.0);
    let margin = n("sheet_margin", 0.125);
    let gap = n("part_gap", 0.25);
    let sep_gap = n("separation_gap", 0.125);
    let edge = cam.get("coil_edge_margin").and_then(as_f64).unwrap_or(margin);
    let allow = cam.get("allow_rotation").map(|v| truthy(Some(v))).unwrap_or(true);
    let step = cfg.get("step").filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(0.5).max(0.125);
    let per_sheet = cfg.get("max_per_sheet").filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(40.0) as usize;
    let cell = step / 2.0;
    let mut placed_all: Vec<Blank> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut cache: Vec<((String, String), Vec<Template>)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut by_sheet: Vec<(i64, Vec<&Obj>)> = Vec::new();
    for pn in pins {
        let Some(p) = pn.as_object().filter(|p| truthy(p.get("name"))) else { continue };
        let Some(si) = num_of(Some(p.get("sheet").unwrap_or(&Value::from(-1)))).filter(|f| f.is_finite()) else { continue };
        let si = si.trunc() as i64;
        match by_sheet.iter_mut().find(|(k, _)| *k == si) {
            Some((_, l)) => l.push(p),
            None => by_sheet.push((si, vec![p])),
        }
    }
    let n_sheets = sheets.len() as i64;
    for (si, lst) in &by_sheet {
        if !(0..n_sheets).contains(si) {
            for pn in lst {
                notes.push(format!("{}: its sheet is gone - placed automatically", py_str(&pn["name"])));
            }
        }
    }
    for sh in sheets.iter_mut() {
        if sh.placements.is_empty() {
            continue;
        }
        let stock = sh.stock.clone().unwrap_or_else(|| ("galvanized".into(), String::new()));
        if !cache.iter().any(|(k, _)| *k == stock) {
            let t = templates(&stock);
            cache.push((stock.clone(), t));
        }
        let tmpl = &cache.iter().find(|(k, _)| *k == stock).expect("cached").1;
        if tmpl.is_empty() {
            continue;
        }
        if counts.len() < tmpl.len() {
            counts.resize(tmpl.len(), 0);
        }
        let x_lo = margin;
        let (x_hi, top, e_m) = sh.bounds.unwrap_or((sh.separation_x - sep_gap, coil, edge));
        let (y_lo, y_hi) = (e_m, top - e_m);
        if x_hi - x_lo < 1.0 {
            continue;
        }
        let mut grid = Grid::new(x_hi + 1.0, top + 1.0, cell);
        let mut placed: Vec<Placed> = Vec::new();
        // the placements' identities, so an insertion before a host finds it
        let mut ids: Vec<usize> = (0..sh.placements.len()).collect();
        for (k, pl) in sh.placements.iter().enumerate() {
            let loops = loops_of(&pl.blank);
            let boxes: Vec<BoxF> = loops.iter().map(|l| bbox(l)).collect();
            grid.mark_region(&loops, gap);
            placed.push(Placed { bx: boxes[0], loops, boxes, id: k });
        }
        let mut next_id = sh.placements.len();
        let mut n_here = 0;
        let insert = |sh: &mut FillSheet, ids: &mut Vec<usize>, placed: &[Placed], host: Option<usize>, pl: Placement, id: usize| match host {
            Some(h) => {
                let at = ids.iter().position(|x| *x == placed[h].id).expect("the host is on the sheet");
                sh.placements.insert(at, pl);
                ids.insert(at, id);
            }
            None => {
                sh.placements.push(pl);
                ids.push(id);
            }
        };
        // fillers moved by hand first, where they were put
        let my_pins: Vec<&Obj> = by_sheet.iter().find(|(k, _)| *k == sh.index as i64).map(|(_, l)| l.clone()).unwrap_or_default();
        for pn in my_pins {
            let pname = py_str(&pn["name"]);
            let mut hit = None;
            if let Some((nm, k, role)) = pin_name(&pname) {
                for (ti, (spec, blanks)) in tmpl.iter().enumerate() {
                    if spec.get("name").map(py_str).as_deref() != Some(nm.as_str()) {
                        continue;
                    }
                    for b0 in blanks {
                        let r0 = b0.name.split_once(" #1 ").map(|x| x.1).unwrap_or("");
                        if role_word(&nm, r0) == role {
                            hit = Some((ti, spec, b0, nm.clone(), k));
                        }
                    }
                }
            }
            let Some((ti, spec, b0, nm, k)) = hit else {
                notes.push(format!("{pname}: no longer in the filler list - left out"));
                continue;
            };
            let mx = num_of(spec.get("max")).filter(|v| *v != 0.0).unwrap_or(0.0) as i64;
            if mx > 0 && counts[ti] as i64 >= mx {
                continue;
            }
            let deg = num_of(Some(pn.get("rot").filter(|v| truthy(Some(v))).unwrap_or(&Value::from(0))));
            let (x, y) = (num_of(pn.get("x")), num_of(pn.get("y")));
            let (Some(deg), Some(x), Some(y)) = (deg, x, y) else {
                notes.push(format!("{pname}: its place could not be read - placed automatically"));
                continue;
            };
            let deg = deg.rem_euclid(360.0);
            let mut tb = b0.clone();
            if deg != 0.0 {
                tb = rotated(&tb, deg);
            }
            if truthy(pn.get("flip")) {
                tb = mirrored(&tb);
            }
            let [bx0, by0, bx1, by1] = tb.outline.bbox();
            let (w, h) = (bx1 - bx0, by1 - by0);
            let mut mv = tb.moved(x - bx0, y - by0);
            let loops = loops_of(&mv);
            let bx = bbox(&loops[0]);
            let mut ok = x >= x_lo - 1e-6 && x + w <= x_hi + 1e-6 && y >= y_lo - 1e-6 && y + h <= y_hi + 1e-6;
            let mut host = None;
            if ok {
                (ok, host) = clear(&loops[0], bx, &placed, gap);
            }
            if !ok {
                notes.push(format!("{pname}: no longer fits where it was put - placed automatically"));
                continue;
            }
            mv.name = pname.clone();
            mv.set("filler", true);
            mv.set("filler_name", nm.as_str());
            mv.set("filler_pinned", true);
            counts[ti] = counts[ti].max(k);
            let id = next_id;
            next_id += 1;
            insert(sh, &mut ids, &placed, host, Placement { blank: mv.clone(), x, y }, id);
            grid.mark_region(&loops, gap);
            let boxes = loops.iter().map(|l| bbox(l)).collect();
            placed.push(Placed { loops, boxes, bx, id });
            placed_all.push(mv);
            n_here += 1;
        }
        for (ti, (spec, blanks)) in tmpl.iter().enumerate() {
            let mx = num_of(spec.get("max")).unwrap_or(0.0) as i64;
            for b0 in blanks {
                let mut turns = vec![b0.clone()];
                if allow {
                    turns.push(rotated(b0, 90.0));
                }
                let shapes: Vec<(Blank, f64, f64, f64, f64)> = turns
                    .into_iter()
                    .map(|tb| {
                        let [x0, y0, x1, y1] = tb.outline.bbox();
                        (tb, x1 - x0, y1 - y0, x0, y0)
                    })
                    .collect();
                while n_here < per_sheet && (mx <= 0 || (counts[ti] as i64) < mx) {
                    let Some((si, x, y)) = find(&mut grid, &shapes, &placed, gap, (x_lo, x_hi, y_lo, y_hi), cell) else { break };
                    let (tb, _, _, x0, y0) = &shapes[si];
                    let mut mv = tb.moved(x - x0, y - y0);
                    counts[ti] += 1;
                    let k = counts[ti];
                    let nm = spec.get("name").filter(|v| truthy(Some(v))).or_else(|| spec.get("item").and_then(|i| i.get("name")).filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_else(|| "FILLER".into());
                    let role = b0.name.split_once(" #1 ").map(|x| x.1).unwrap_or("");
                    mv.name = format!("FILLER {nm} #{k} {}", role_word(&nm, role)).trim_end().to_string();
                    mv.set("filler", true);
                    mv.set("filler_name", nm.as_str());
                    let loops = loops_of(&mv);
                    let boxes: Vec<BoxF> = loops.iter().map(|l| bbox(l)).collect();
                    let bx = boxes[0];
                    let (_, host) = clear(&loops[0], bx, &placed, gap);
                    let id = next_id;
                    next_id += 1;
                    insert(sh, &mut ids, &placed, host, Placement { blank: mv.clone(), x, y }, id);
                    grid.mark_region(&loops, gap);
                    placed.push(Placed { loops, boxes, bx, id });
                    placed_all.push(mv);
                    n_here += 1;
                }
            }
        }
    }
    if !placed_all.is_empty() {
        let mut by: Vec<(String, usize)> = Vec::new();
        for b in &placed_all {
            let nm = b.meta.get("filler_name").map(py_str).unwrap_or_default();
            match by.iter_mut().find(|(k, _)| *k == nm) {
                Some((_, c)) => *c += 1,
                None => by.push((nm, 1)),
            }
        }
        notes.push(format!("filler parts nested into scrap: {} (no sheet made longer)", by.iter().map(|(k, n)| format!("{n} x {k}")).collect::<Vec<_>>().join(", ")));
    }
    (placed_all, notes)
}

/// The bottom-left free spot for one of `shapes` (the first turn that fits at the lowest
/// x, then y), checked exactly: (which shape, x, y).
fn find(grid: &mut Grid, shapes: &[(Blank, f64, f64, f64, f64)], placed: &[Placed], gap: f64, lim: (f64, f64, f64, f64), cell: f64) -> Option<(usize, f64, f64)> {
    let (x_lo, x_hi, y_lo, y_hi) = lim;
    let mut best: Option<(usize, f64, f64)> = None;
    for (si, (tb, w, h, x0, y0)) in shapes.iter().enumerate() {
        if *w > x_hi - x_lo + 1e-9 || *h > y_hi - y_lo + 1e-9 {
            continue;
        }
        let cw = (w / cell).ceil() as i64;
        let ch = (h / cell).ceil() as i64;
        let i_start = (x_lo / cell).ceil() as i64;
        let j_start = (y_lo / cell).ceil() as i64;
        let i_end = ((x_hi - w) / cell).floor() as i64;
        let j_end = ((y_hi - h) / cell).floor() as i64;
        let pts0 = ts_pts(tb);
        let mut found = None;
        let mut i = i_start;
        'outer: while i <= i_end {
            if best.is_some_and(|b| i as f64 * cell >= b.1 - 1e-9) {
                break;
            }
            let mut j = j_start;
            while j <= j_end {
                let (gi1, gj1) = ((grid.nx as i64 - 1).min(i + cw), (grid.ny as i64 - 1).min(j + ch));
                if i >= 0 && j >= 0 && grid.free(i as usize, j as usize, gi1 as usize, gj1 as usize) {
                    let (x, y) = (i as f64 * cell, j as f64 * cell);
                    let pts: Vec<(f64, f64)> = pts0.iter().map(|(px, py)| (px - x0 + x, py - y0 + y)).collect();
                    if clear(&pts, (x, y, x + w, y + h), placed, gap).0 {
                        found = Some((si, x, y));
                        break 'outer;
                    }
                }
                j += 2;
            }
            i += 2;
        }
        if let Some(f) = found
            && best.is_none_or(|b| (f.1, f.2) < (b.1, b.2))
        {
            best = Some(f);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_fillers_name_reads_back() {
        assert_eq!(pin_name("FILLER PLATE 4 #2 BLANK"), Some(("PLATE 4".into(), 2, "BLANK".into())));
        assert_eq!(pin_name("FILLER TAB #12"), Some(("TAB".into(), 12, String::new())));
        assert_eq!(pin_name("FILLER #1"), None);
    }
}
