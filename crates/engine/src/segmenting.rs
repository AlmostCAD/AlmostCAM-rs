//! Oversize segmenting: a piece the table cannot place is cut into two or more pieces it
//! can.
//!
//! The piece is cut straight across, square to one of its own axes, and each cut edge gets
//! a segmenting seam - the male allowance on one piece, the female on the other, the
//! strip notched square the notch depth in from each end so it clears the piece's own
//! edges. The pieces are checked again against the stock and named "SEG k/n".
//!
//! Methods (standards `segmenting.method`, a job's `segmenting` or an item's - the item
//! wins, then the job, then the shop): `off` (the default: a piece too big is refused),
//! `half` (one cut across the middle of the longer side; both halves must fit), `multi`
//! (full segments from the corner both ways, up to `segmenting.max_cuts` each way), `auto`
//! (half, else multi) and `manual` (the cut lines drawn by hand, `fit_params.segment_cuts`
//! {piece role: [{axis, at}]}). A piece that already fits is never touched.
//!
//! The outline (lines and true arcs, split exactly where the cut crosses them) is clipped
//! to each side of the cut; holes stay whole with the piece that holds them (a cut moves
//! to clear a hole), bend lines are clipped to their piece. Every piece must come out a
//! clean cut that keeps all the metal, else the cut slides a quarter inch at a time (up to
//! 3") or the item is refused.

use crate::blank::Blank;
use crate::geometry::{Arc, Entity, Line, Path, Pt};
use crate::job::Item;
use crate::nest::{point_in, py_round, ts_pts};
use crate::outline_check::first_defect;
use crate::patterns::face_split::py_repr;
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards, as_f64, truthy};
use serde_json::{Map, Value};

thread_local! {
    /// Set while an item with segmenting on is being built (`deferring`).
    static DEFER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, the builders' own stock checks step aside (`stock_check_deferred`):
/// the piece comes out whole and is segmented, or refused, by the run. Dropping it puts
/// the flag back as it was.
pub struct Deferring(bool);

impl Drop for Deferring {
    fn drop(&mut self) {
        DEFER.with(|d| d.set(self.0));
    }
}

/// Defer the builders' stock checks (`on`) until the guard is dropped.
pub fn deferring(on: bool) -> Deferring {
    Deferring(DEFER.with(|d| d.replace(on)))
}

/// True while an item with segmenting on is being built.
pub fn stock_check_deferred() -> bool {
    DEFER.with(|d| d.get())
}

pub const METHODS: [&str; 5] = ["off", "half", "multi", "auto", "manual"];

pub fn method_words(m: &str) -> &str {
    match m {
        "off" => "do not segment",
        "half" => "cut in half",
        "multi" => "multiple sheets",
        "auto" => "cut in half, else multiple sheets",
        "manual" => "cut lines drawn by hand",
        other => other,
    }
}

const EPS: f64 = 1e-7;

type Res<T> = Result<T, String>;

/// The shop's `segmenting` block; a file without one reads the neutral file's.
pub fn config(std: &Standards) -> Obj {
    let blk = std.block("segmenting");
    if blk.is_empty() { Standards::neutral().block("segmenting").clone() } else { blk.clone() }
}

/// One segmenting seam: its key, label and the male / female allowances and notch.
#[derive(Clone, Debug)]
pub struct Seam {
    pub key: String,
    pub label: String,
    pub male: f64,
    pub female: f64,
    pub notch: f64,
}

pub fn seam_spec(std: &Standards) -> Res<Seam> {
    let cfg = config(std);
    let seams = cfg.get("seams").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut keys: Vec<&String> = seams.keys().collect();
    keys.sort();
    let key = cfg.get("seam").filter(|v| truthy(Some(v))).map(py_str).or_else(|| keys.first().map(|k| k.to_string())).unwrap_or_default();
    let Some(s) = seams.get(&key).and_then(Value::as_object) else {
        let list = keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ");
        return Err(format!("segmenting seam {} is not in the standards (segmenting.seams) - add it or pick one of {}", py_repr(&Value::String(key)), if list.is_empty() { "none" } else { &list }));
    };
    let n = |k: &str| s.get(k).and_then(as_f64).unwrap_or(0.0);
    Ok(Seam { label: s.get("label").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| key.to_uppercase()), male: n("male"), female: n("female"), notch: n("notch"), key })
}

/// The item's method: item fit_params.segmenting > item segmenting > job segmenting >
/// standards segmenting.method > off.
pub fn resolve_method(item: Option<&Item>, job: Option<&Map<String, Value>>, std: &Standards) -> Res<String> {
    let fp = item.and_then(|i| i.get("fit_params")).and_then(Value::as_object);
    for src in [fp, item, job].into_iter().flatten() {
        let mut v = src.get("segmenting");
        if let Some(Value::Object(o)) = v {
            v = o.get("method");
        }
        let Some(v) = v.filter(|v| !v.is_null() && v.as_str() != Some("")) else { continue };
        let w = py_str(v).trim().to_lowercase();
        if !METHODS.contains(&w.as_str()) {
            return Err(format!("segmenting method {} is not one of {}", py_repr(&Value::String(w)), METHODS.join(", ")));
        }
        return Ok(w);
    }
    let v = config(std).get("method").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "off".into()).trim().to_lowercase();
    Ok(if METHODS.contains(&v.as_str()) { v } else { "off".into() })
}

/// (across, along) a segment may be: the stock's limits, or the shop's per-gauge segment
/// size when it is smaller.
fn limits(std: &Standards, gauge: Option<&str>) -> (f64, f64) {
    let (mut across, mut along) = crate::pipeline::stock_limits(std);
    if let Some(g) = gauge
        && let Some(Value::Array(sz)) = config(std).get("size").and_then(|s| s.get(g))
        && sz.len() == 2
    {
        across = across.min(as_f64(&sz[0]).unwrap_or(across));
        along = along.min(as_f64(&sz[1]).unwrap_or(along));
    }
    (across, along)
}

pub fn fits(b: &Blank, std: &Standards, gauge: Option<&str>) -> bool {
    let (across, along) = limits(std, gauge);
    let (w, h) = b.size();
    let allow = std.cam().get("allow_rotation").map(|v| truthy(Some(v))).unwrap_or(true);
    let opts: &[(f64, f64)] = if allow { &[(w, h), (h, w)] } else { &[(w, h)] };
    opts.iter().any(|(cw, ch)| *cw <= along + 1e-6 && *ch <= across + 1e-6)
}

// -- the clip ----------------------------------------------------------------------

fn u(p: Pt, ax: usize) -> f64 {
    if ax == 0 { p.x } else { p.y }
}

fn v(p: Pt, ax: usize) -> f64 {
    if ax == 0 { p.y } else { p.x }
}

fn pt(uu: f64, vv: f64, ax: usize) -> Pt {
    if ax == 0 { Pt::new(uu, vv) } else { Pt::new(vv, uu) }
}

fn split_line(e: &Line, c: f64, ax: usize) -> Vec<Entity> {
    let (ua, ub) = (u(e.a, ax), u(e.b, ax));
    if (ua - c) * (ub - c) < 0.0 && (ub - ua).abs() > EPS {
        let t = (c - ua) / (ub - ua);
        let m = Pt::new(e.a.x + (e.b.x - e.a.x) * t, e.a.y + (e.b.y - e.a.y) * t);
        let m = pt(c, v(m, ax), ax); // exactly on the line
        return vec![Line::new(e.a, m).into(), Line::new(m, e.b).into()];
    }
    vec![(*e).into()]
}

fn split_arc(e: &Arc, c: f64, ax: usize) -> Vec<Entity> {
    let cu = if ax == 0 { e.center.x } else { e.center.y };
    let r = e.radius;
    let q = if r > 0.0 { (c - cu) / r } else { 2.0 };
    if q.abs() >= 1.0 {
        return vec![(*e).into()];
    }
    let roots = if ax == 0 {
        let base = q.acos().to_degrees();
        [base, -base]
    } else {
        let a = q.asin().to_degrees();
        [a, 180.0 - a]
    };
    let sw = e.sweep_deg();
    let mut ss: Vec<f64> = Vec::new();
    for t in roots {
        let d = if sw > 0.0 { (t - e.start_deg).rem_euclid(360.0) } else { (e.start_deg - t).rem_euclid(360.0) };
        let s = if sw != 0.0 { d / sw.abs() } else { 2.0 };
        if 1e-9 < s && s < 1.0 - 1e-9 {
            ss.push(py_round(s, 12));
        }
    }
    if ss.is_empty() {
        return vec![(*e).into()];
    }
    ss.sort_by(f64::total_cmp);
    ss.dedup();
    let mut out = Vec::new();
    let mut a0 = e.start_deg;
    for s in ss {
        let a1 = e.start_deg + sw * s;
        out.push(Arc::new(e.center, r, a0, a1).into());
        a0 = a1;
    }
    out.push(Arc::new(e.center, r, a0, e.end_deg).into());
    out
}

fn mid(e: &Entity) -> Pt {
    match e {
        Entity::Arc(a) => a.point_at(a.start_deg + a.sweep_deg() / 2.0),
        Entity::Line(l) => Pt::new((l.a.x + l.b.x) / 2.0, (l.a.y + l.b.y) / 2.0),
    }
}

/// A line's ends within 1e-9 of the cut put on it (an arc's split points are exact).
fn snap_on_line(e: Entity, c: f64, ax: usize) -> Entity {
    match e {
        Entity::Line(l) => {
            let snap = |p: Pt| if (u(p, ax) - c).abs() < 1e-9 { pt(c, v(p, ax), ax) } else { p };
            Line::new(snap(l.a), snap(l.b)).into()
        }
        a => a,
    }
}

/// The closed loops of `path` on `side` (-1: u < c, +1: u > c) of the cut u = c (ax 0:
/// x = c, 1: y = c), each cut edge replaced by a seam strip `allow` deep, `notch` short of
/// each end.
pub fn clip_side(path: &Path, c: f64, ax: usize, side: f64, allow: f64, notch: f64) -> Res<Vec<Path>> {
    let mut subs: Vec<Entity> = Vec::new();
    for e in &path.entities {
        let parts = match e {
            Entity::Line(l) => split_line(l, c, ax),
            Entity::Arc(a) => split_arc(a, c, ax),
        };
        subs.extend(parts.into_iter().map(|p| snap_on_line(p, c, ax)));
    }
    let keep: Vec<bool> = subs
        .iter()
        .map(|e| {
            let du = (u(mid(e), ax) - c) * side;
            let (a, b) = e.endpoints();
            let on = (u(a, ax) - c).abs() < 1e-9 && (u(b, ax) - c).abs() < 1e-9 && matches!(e, Entity::Line(_));
            du > 1e-9 && !on
        })
        .collect();
    if keep.iter().all(|k| *k) {
        return Ok(vec![Path::new(path.entities.clone(), true)]);
    }
    if !keep.iter().any(|k| *k) {
        return Ok(Vec::new());
    }
    let n = subs.len();
    let start = (0..n).find(|&i| keep[i] && !keep[(i + n - 1) % n]).expect("a kept run starts somewhere");
    let mut chains: Vec<Vec<Entity>> = Vec::new();
    let mut cur: Vec<Entity> = Vec::new();
    for k in 0..n {
        let i = (start + k) % n;
        if keep[i] {
            cur.push(subs[i]);
        } else if !cur.is_empty() {
            chains.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        chains.push(cur);
    }
    // every chain starts and ends on the cut line
    for ch in &chains {
        let a = ch[0].endpoints().0;
        let b = ch[ch.len() - 1].endpoints().1;
        if (u(a, ax) - c).abs() > 1e-6 || (u(b, ax) - c).abs() > 1e-6 {
            return Err("the cut does not cross the outline cleanly".into());
        }
    }
    // the crossings paired inside the outline: sorted along the cut, (0,1) (2,3) ...
    let mut marks: Vec<(f64, bool, usize)> = Vec::new(); // (v, is_out, chain)
    for (ci, ch) in chains.iter().enumerate() {
        marks.push((v(ch[0].endpoints().0, ax), false, ci));
        marks.push((v(ch[ch.len() - 1].endpoints().1, ax), true, ci));
    }
    marks.sort_by(|a, b| py_round(a.0, 9).total_cmp(&py_round(b.0, 9)).then((!a.1).cmp(&!b.1)));
    if marks.len() % 2 == 1 {
        return Err("odd crossing count".into());
    }
    let mut link: Vec<Option<usize>> = vec![None; chains.len()];
    for k in (0..marks.len()).step_by(2) {
        let (m0, m1) = (marks[k], marks[k + 1]);
        if m0.1 == m1.1 {
            return Err("the cut runs along or through a slit".into());
        }
        let (o, i) = if m0.1 { (m0, m1) } else { (m1, m0) };
        link[o.2] = Some(i.2);
    }
    let mut loops = Vec::new();
    let mut used = vec![false; chains.len()];
    let out_dir = -side; // the strip stands off the piece
    for c0 in 0..chains.len() {
        if used[c0] {
            continue;
        }
        let mut ents: Vec<Entity> = Vec::new();
        let mut ci = c0;
        while !used[ci] {
            used[ci] = true;
            ents.extend_from_slice(&chains[ci]);
            let Some(nxt) = link[ci] else { return Err("unpaired crossing".into()) };
            let p = chains[ci][chains[ci].len() - 1].endpoints().1;
            let q = chains[nxt][0].endpoints().0;
            ents.extend(seam_strip(p, q, c, ax, out_dir * allow, notch));
            ci = nxt;
        }
        loops.push(Path::new(ents.into_iter().filter(|e| e.length() > 1e-9).collect(), true));
    }
    Ok(loops)
}

/// Along the cut from crossing p to crossing q, the seam strip standing `d` off it
/// (signed, in u), `notch` in from each crossing.
fn seam_strip(p: Pt, q: Pt, c: f64, ax: usize, d: f64, notch: f64) -> Vec<Entity> {
    let (vp, vq) = (v(p, ax), v(q, ax));
    let span = (vq - vp).abs();
    if d.abs() <= 1e-9 || span <= 1e-9 {
        return vec![Line::new(p, q).into()];
    }
    let s = if vq > vp { 1.0 } else { -1.0 };
    let n = if span > 2.0 * notch + 0.25 { notch } else { 0.0 };
    let mut pts = vec![p];
    if n > 0.0 {
        pts.push(pt(c, vp + s * n, ax));
    }
    pts.push(pt(c + d, vp + s * n, ax));
    pts.push(pt(c + d, vq - s * n, ax));
    if n > 0.0 {
        pts.push(pt(c, vq - s * n, ax));
    }
    pts.push(q);
    pts.windows(2).map(|w| Line::new(w[0], w[1]).into()).collect()
}

fn poly(path: &Path) -> Vec<(f64, f64)> {
    ts_pts(&Blank::new("", path.clone()))
}

fn inside(p: (f64, f64), path: &Path) -> bool {
    point_in(p.0, p.1, &poly(path))
}

fn clip_line(l: Line, c: f64, ax: usize, side: f64) -> Option<Line> {
    let (ua, ub) = (u(l.a, ax) - c, u(l.b, ax) - c);
    let (mut a, mut b) = (l.a, l.b);
    if ua * side <= 0.0 && ub * side <= 0.0 {
        return None;
    }
    if ua * side < 0.0 || ub * side < 0.0 {
        let t = ua / (ua - ub);
        let m = Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        if ua * side < 0.0 {
            a = m;
        } else {
            b = m;
        }
    }
    Some(Line::new(a, b))
}

// -- one cut, both sides -----------------------------------------------------------

fn hole_ranges(b: &Blank, ax: usize) -> Vec<(f64, f64)> {
    b.holes
        .iter()
        .map(|h| {
            let [x0, y0, x1, y1] = h.bbox();
            if ax == 0 { (x0, x1) } else { (y0, y1) }
        })
        .collect()
}

fn pad_of(seam: &Seam, gap: f64) -> f64 {
    gap + seam.male.max(seam.female)
}

/// The loops of a cut of `b` at u = c, each with its side; or why not.
fn cut_once(b: &Blank, c: f64, ax: usize, seam: &Seam, gap: f64) -> Res<Vec<(f64, Path)>> {
    for (lo, hi) in hole_ranges(b, ax) {
        let pad = pad_of(seam, gap);
        if lo - pad < c && c < hi + pad {
            return Err("the cut runs through a hole".into());
        }
    }
    let mut out = Vec::new();
    for (side, allow) in [(-1.0, seam.male), (1.0, seam.female)] {
        for lp in clip_side(&b.outline, c, ax, side, allow, seam.notch)? {
            if first_defect(&lp).is_some() {
                return Err("a segment does not cut clean".into());
            }
            out.push((side, lp));
        }
    }
    if !out.iter().any(|o| o.0 < 0.0) || !out.iter().any(|o| o.0 > 0.0) {
        return Err("the cut misses the piece".into());
    }
    // the pieces less their strips are the original, metal for metal
    let total = b.outline.signed_area().abs();
    let got: f64 = out.iter().map(|(_, lp)| lp.signed_area().abs()).sum();
    if total > 0.0 && got < total - 1e-3 * total.max(1.0) - 1e-6 {
        return Err("the segments lose metal".into());
    }
    Ok(out)
}

/// A piece for `lp` carrying the holes and bend lines of `b` that fall inside it.
fn piece(b: &Blank, lp: Path, cuts: &[(f64, usize, f64)]) -> Blank {
    let mut out = Blank::new(b.name.clone(), lp);
    out.meta = b.meta.clone();
    out.holes = b
        .holes
        .iter()
        .filter(|h| {
            let [x0, y0, x1, y1] = h.bbox();
            inside(((x0 + x1) / 2.0, (y0 + y1) / 2.0), &out.outline) || inside(poly(h)[0], &out.outline)
        })
        .cloned()
        .collect();
    for l in &b.bend_lines {
        let mut seg = Some(*l);
        for &(c, ax, side) in cuts {
            seg = seg.and_then(|s| clip_line(s, c, ax, side));
        }
        let Some(s) = seg.filter(|s| s.length() > 1e-6) else { continue };
        let m = mid(&s.into());
        if inside((m.x, m.y), &out.outline) {
            out.bend_lines.push(s);
        }
    }
    out
}

/// Cut at c, or at the nearest place within `reach` (inside lo..hi) that cuts clean.
fn try_cut(b: &Blank, c: f64, ax: usize, seam: &Seam, gap: f64, lo: f64, hi: f64) -> Res<(f64, Vec<(f64, Path)>)> {
    let (step, reach) = (0.25, 3.0);
    let mut tries = vec![0.0];
    let mut k = 1.0;
    while k * step <= reach + 1e-9 {
        tries.extend([-k * step, k * step]);
        k += 1.0;
    }
    // just clear of each hole (the gap plus the bigger allowance away)
    let pad = pad_of(seam, gap) + 1e-3;
    for (hlo, hhi) in hole_ranges(b, ax) {
        if hlo - pad < c && c < hhi + pad {
            tries.extend([hlo - pad - c, hhi + pad - c]);
        }
    }
    let mut tries: Vec<f64> = tries.into_iter().map(|t| py_round(t, 9)).collect();
    tries.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then(a.total_cmp(b)));
    tries.dedup();
    let mut last = None;
    for dc in tries {
        let cc = c + dc;
        if !(lo + 0.5 < cc && cc < hi - 0.5) {
            continue;
        }
        match cut_once(b, cc, ax, seam, gap) {
            Ok(p) => return Ok((cc, p)),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| "no clean cut".into()))
}

/// A multiple-sheets cut moved only back toward the start (the piece before it must
/// still fit).
fn try_cut_back(b: &Blank, c: f64, ax: usize, seam: &Seam, gap: f64, lo: f64, hi: f64) -> Res<(f64, Vec<(f64, Path)>)> {
    let mut cands: Vec<f64> = (0..13).map(|k| c - k as f64 * 0.25).collect();
    let pad = pad_of(seam, gap) + 1e-3;
    for (hlo, hhi) in hole_ranges(b, ax) {
        if hlo - pad < c && c < hhi + pad {
            cands.push(hlo - pad);
        }
    }
    cands.sort_by(|a, b| (c - a).total_cmp(&(c - b)));
    cands.dedup();
    let mut last = None;
    for cc in cands {
        if !(lo + 0.5 < cc && cc < hi - 0.5) {
            continue;
        }
        match cut_once(b, cc, ax, seam, gap) {
            Ok(p) => return Ok((cc, p)),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| "no clean cut".into()))
}

fn part_gap(std: &Standards) -> f64 {
    std.cam_num("part_gap", 0.25)
}

fn half(b: &Blank, std: &Standards, seam: &Seam) -> Res<Vec<Blank>> {
    let [x0, y0, x1, y1] = b.outline.bbox();
    let ax = if x1 - x0 >= y1 - y0 { 0 } else { 1 };
    let (lo, hi) = if ax == 0 { (x0, x1) } else { (y0, y1) };
    let (c, parts) = try_cut(b, (lo + hi) / 2.0, ax, seam, part_gap(std), lo, hi)?;
    Ok(parts.into_iter().map(|(side, lp)| piece(b, lp, &[(c, ax, side)])).collect())
}

/// Cut stations from lo: a full segment each (the first piece carries the male strip, the
/// middle ones both, the last the female), the remainder last; `None` past max_cuts.
fn positions(lo: f64, hi: f64, size: f64, m: f64, f: f64, max_cuts: usize) -> Option<Vec<f64>> {
    let mut cuts = Vec::new();
    let mut cur = lo;
    let mut first = true;
    loop {
        let room = size - m - if first { 0.0 } else { f };
        if (hi - cur) + (if first { 0.0 } else { f }) <= size + 1e-9 {
            break;
        }
        if room <= 1.0 {
            return None;
        }
        cur += room;
        cuts.push(cur);
        first = false;
        if cuts.len() > max_cuts {
            return None;
        }
    }
    Some(cuts)
}

fn multi(b: &Blank, std: &Standards, seam: &Seam, gauge: Option<&str>) -> Res<Vec<Blank>> {
    let cfg = config(std);
    let max_cuts = cfg.get("max_cuts").filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(10.0) as usize;
    let (across, along) = limits(std, gauge);
    let gap = part_gap(std);
    let [x0, y0, x1, y1] = b.outline.bbox();
    let allow = std.cam().get("allow_rotation").map(|v| truthy(Some(v))).unwrap_or(true);
    let turns: &[(f64, f64)] = if allow { &[(along, across), (across, along)] } else { &[(along, across)] };
    let mut best: Option<(usize, Vec<f64>, Vec<f64>)> = None;
    for &(sx, sy) in turns {
        let (Some(cx), Some(cy)) = (positions(x0, x1, sx, seam.male, seam.female, max_cuts), positions(y0, y1, sy, seam.male, seam.female, max_cuts)) else { continue };
        let n = (cx.len() + 1) * (cy.len() + 1);
        if best.as_ref().is_none_or(|b| n < b.0) {
            best = Some((n, cx, cy));
        }
    }
    let Some((_, cx, cy)) = best else {
        return Err(format!("more than {max_cuts} cuts each way would be needed (segmenting.max_cuts)"));
    };
    // the X stations first, then each strip in Y
    let mut pieces = vec![b.clone()];
    for (ax, cuts) in [(0, &cx), (1, &cy)] {
        let mut nxt = Vec::new();
        for pb in pieces {
            let mut rest = vec![pb];
            for &c in cuts {
                let mut keep = Vec::new();
                for rb in rest {
                    let [rx0, ry0, rx1, ry1] = rb.outline.bbox();
                    let (lo, hi) = if ax == 0 { (rx0, rx1) } else { (ry0, ry1) };
                    if !(lo + 0.5 < c && c < hi - 0.5) {
                        keep.push(rb);
                        continue;
                    }
                    let (cc, parts) = try_cut_back(&rb, c, ax, seam, gap, lo, hi)?;
                    keep.extend(parts.into_iter().map(|(side, lp)| piece(&rb, lp, &[(cc, ax, side)])));
                }
                rest = keep;
            }
            nxt.extend(rest);
        }
        pieces = nxt;
    }
    Ok(pieces)
}

fn order_key(b: &Blank) -> (f64, f64) {
    let [x0, y0, _, _] = b.outline.bbox();
    (py_round(y0, 3), py_round(x0, 3))
}

fn name_segments(pieces: &mut [Blank], of: &str, method: &str, seam: &Seam) {
    pieces.sort_by(|a, b| {
        let (ka, kb) = (order_key(a), order_key(b));
        ka.0.total_cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    let n = pieces.len();
    for (k, p) in pieces.iter_mut().enumerate() {
        p.name = format!("{of} SEG {}/{n}", k + 1);
        p.set(
            "segment",
            serde_json::json!({"k": k + 1, "n": n, "of": of, "method": method, "seam": seam.key, "label": seam.label,
                "male": seam.male, "female": seam.female, "notch": seam.notch}),
        );
    }
}

/// One oversize piece cut into its segments (each fits), or why it cannot be.
pub fn segment_blank(b: &Blank, std: &Standards, method: &str, gauge: Option<&str>) -> Res<Vec<Blank>> {
    if method == "off" {
        return Err("segmenting is off".into());
    }
    let seam = seam_spec(std)?;
    let mut tried: Vec<String> = Vec::new();
    let mut out: Option<(Vec<Blank>, &str)> = None;
    if method == "half" || method == "auto" {
        match half(b, std, &seam) {
            Ok(parts) if parts.iter().all(|p| fits(p, std, gauge)) => out = Some((parts, "half")),
            Ok(_) => tried.push("cut in half still does not fit".into()),
            Err(e) => tried.push(format!("cut in half: {e}")),
        }
        if out.is_none() && method == "half" {
            return Err(tried.join("; ") + " - choose MULTIPLE SHEETS");
        }
    }
    let (mut parts, used) = match out {
        Some(o) => o,
        None => {
            let parts = multi(b, std, &seam, gauge).map_err(|e| {
                tried.push(format!("multiple sheets: {e}"));
                tried.join("; ")
            })?;
            if parts.iter().any(|p| !fits(p, std, gauge)) {
                tried.push("multiple sheets still leaves a piece too big".into());
                return Err(tried.join("; "));
            }
            (parts, "multi")
        }
    };
    name_segments(&mut parts, &b.name, used, &seam);
    Ok(parts)
}

fn fmt2(v: f64) -> String {
    format!("{v:.2}")
}

/// Every piece that does not fit segmented, the rest untouched: (pieces, notes).
pub fn segment_blanks(blanks: Vec<Blank>, std: &Standards, method: &str, gauge: Option<&str>) -> Res<(Vec<Blank>, Vec<String>)> {
    if method == "off" || blanks.is_empty() {
        return Ok((blanks, Vec::new()));
    }
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    for b in blanks {
        if truthy(b.meta.get("coil_edge")) || fits(&b, std, gauge) {
            out.push(b);
            continue;
        }
        let segs = segment_blank(&b, std, method, gauge)?;
        let (w, h) = b.size();
        let seg = &segs[0].meta["segment"];
        notes.push(format!(
            "{} ({} x {}) does not fit the stock - segmented into {} pieces ({}, {} seam)",
            b.name,
            fmt2(w),
            fmt2(h),
            segs.len(),
            method_words(seg["method"].as_str().unwrap_or("")),
            py_str(&seg["label"])
        ));
        out.extend(segs);
    }
    Ok((out, notes))
}

/// "A-01 #1 CHK1" -> "CHK1" (the piece's name inside its item).
pub fn piece_role(name: &str) -> String {
    match name.split_once(" #") {
        Some((_, rest)) if rest.contains(' ') => rest.split_once(' ').map(|x| x.1).unwrap_or(rest).to_string(),
        _ => name.to_string(),
    }
}

/// One piece's cut lines drawn by hand: its role and each (axis 0 | 1, at).
pub type PieceCuts = (String, Vec<(usize, f64)>);

/// {role: [(axis 0 | 1, at)]} from `fit_params.segment_cuts`.
pub fn manual_cuts(item: Option<&Item>) -> Res<Vec<PieceCuts>> {
    let fp = item.and_then(|i| i.get("fit_params")).and_then(Value::as_object);
    let raw = fp.and_then(|f| f.get("segment_cuts")).filter(|v| truthy(Some(v))).or_else(|| item.and_then(|i| i.get("segment_cuts")).filter(|v| truthy(Some(v))));
    let Some(raw) = raw else { return Ok(Vec::new()) };
    let Some(raw) = raw.as_object() else { return Err("segment_cuts must name each piece and its cut lines".into()) };
    let mut out = Vec::new();
    for (role, cuts) in raw {
        let mut lst = Vec::new();
        for c in cuts.as_array().into_iter().flatten() {
            let Some(c) = c.as_object() else { continue };
            let ax = c.get("axis").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "x".into()).to_lowercase();
            let at = match c.get("at") {
                Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
                Some(Value::Bool(_)) | None | Some(Value::Null) => None,
                Some(v) => as_f64(v),
            };
            let Some(at) = at else { return Err(format!("{role}: a cut line has no position - type where it goes in inches")) };
            lst.push((if matches!(ax.as_str(), "x" | "v" | "vertical") { 0 } else { 1 }, at));
        }
        if !lst.is_empty() {
            out.push((role.clone(), lst));
        }
    }
    Ok(out)
}

/// One piece cut along the lines drawn by hand (x lines first, then every strip along
/// the y lines), the segmenting seam on each cut.
pub fn segment_manual(b: &Blank, cuts: &[(usize, f64)], std: &Standards) -> Res<Vec<Blank>> {
    let seam = seam_spec(std)?;
    let gap = part_gap(std);
    let [x0, y0, _, _] = b.outline.bbox();
    let role = piece_role(&b.name);
    let mut pieces = vec![b.clone()];
    for ax in [0, 1] {
        let base = if ax == 0 { x0 } else { y0 };
        let mut stations: Vec<f64> = cuts.iter().filter(|(a, _)| *a == ax).map(|(_, at)| py_round(base + at, 6)).collect();
        stations.sort_by(f64::total_cmp);
        stations.dedup();
        for c in stations {
            let mut nxt = Vec::new();
            for pb in pieces {
                let [px0, py0, px1, py1] = pb.outline.bbox();
                let (lo, hi) = if ax == 0 { (px0, px1) } else { (py0, py1) };
                if !(lo + 0.5 < c && c < hi - 0.5) {
                    nxt.push(pb);
                    continue;
                }
                let parts = cut_once(&pb, c, ax, &seam, gap).map_err(|e| format!("{role}: the {} cut at {:.3}\" {e} - move it", if ax == 0 { "vertical" } else { "horizontal" }, c - base))?;
                nxt.extend(parts.into_iter().map(|(side, lp)| piece(&pb, lp, &[(c, ax, side)])));
            }
            pieces = nxt;
        }
    }
    name_segments(&mut pieces, &b.name, "manual", &seam);
    Ok(pieces)
}

fn segment_manual_all(blanks: Vec<Blank>, item: Option<&Item>, std: &Standards, gauge: Option<&str>, strict: bool) -> Res<(Vec<Blank>, Vec<String>)> {
    let cuts = manual_cuts(item)?;
    let (mut out, mut notes, mut bad) = (Vec::new(), Vec::<String>::new(), Vec::<String>::new());
    let push = |v: &mut Vec<String>, s: String| {
        if !v.contains(&s) {
            v.push(s);
        }
    };
    for b in blanks {
        let role = piece_role(&b.name);
        let Some((_, mine)) = cuts.iter().find(|(r, _)| *r == role) else {
            if !(truthy(b.meta.get("coil_edge")) || fits(&b, std, gauge)) {
                let (w, h) = b.size();
                push(&mut bad, format!("{role} ({} x {}) has no cut line", fmt2(w), fmt2(h)));
            }
            out.push(b);
            continue;
        };
        let segs = segment_manual(&b, mine, std)?;
        for sp in &segs {
            if !fits(sp, std, gauge) {
                let (w, h) = sp.size();
                push(&mut bad, format!("{role} piece {} of {} is still {} x {}", sp.meta["segment"]["k"], sp.meta["segment"]["n"], fmt2(w), fmt2(h)));
            }
        }
        push(&mut notes, format!("{}: cut by hand into {} pieces ({} seam)", b.name, segs.len(), py_str(&segs[0].meta["segment"]["label"])));
        out.extend(segs);
    }
    if !bad.is_empty() && strict {
        return Err(bad.iter().take(4).cloned().collect::<Vec<_>>().join("; ") + " - draw more cut lines");
    }
    Ok((out, notes))
}

/// The run's hook: the item's method (item > job > standards); with "off" nothing
/// changes. The notes carry the first-article warning once per item segmented.
pub fn segment_item(blanks: Vec<Blank>, item: &Item, job: Option<&Map<String, Value>>, std: &Standards, strict: bool) -> Res<(Vec<Blank>, Vec<String>)> {
    let method = resolve_method(Some(item), job, std)?;
    if method == "off" {
        return Ok((blanks, Vec::new()));
    }
    let g = item.get("gauge").filter(|v| !v.is_null() && v.as_str() != Some("")).or_else(|| job.and_then(|j| j.get("gauge")).filter(|v| !v.is_null() && v.as_str() != Some("")));
    let gauge = g.map(|v| py_str(v).trim().split('.').next().unwrap_or("").to_string());
    let gauge = gauge.as_deref();
    let res = if method == "manual" { segment_manual_all(blanks, Some(item), std, gauge, strict) } else { segment_blanks(blanks, std, &method, gauge) };
    let (out, mut notes) = res.map_err(|e| {
        let name = [item.get("name"), item.get("type")].into_iter().flatten().find(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "item".into());
        format!("{name}: a piece is bigger than the stock and segmenting ({}) cannot cut it - {e}", method_words(&method))
    })?;
    if !notes.is_empty() {
        notes.push("WARNING: FIRST ARTICLE - segmented pieces (no production file carries a segmenting seam); check the seam allowances and notch in Shop Standards > Nest - segmenting seam before production".into());
    }
    Ok((out, notes))
}
