//! Unfolding a triangulated surface.
//!
//! Every facet is planar, so it lays flat without distortion; the work is bookkeeping -
//! placing each facet against the one it already shares an edge with, on the far side.
//! Which edge is shared is looked up, never assumed: a cone fan round a corner shares
//! the apex edge, not the trailing one, and strip logic would develop the wrong
//! triangles with every edge length still right. The facet area against the outline's
//! area is what catches an overlapping development.

use crate::geometry::{py_hypot, py_sq};
use std::collections::HashMap;

pub type P3 = (f64, f64, f64);
pub type P2 = (f64, f64);
pub type Tri = (P3, P3, P3);

const TOL: f64 = 1e-9;

/// A vertex's identity: its coordinates rounded to 9 places.
pub type Key = [u64; 3];

pub fn key(p: P3) -> Key {
    let r = |v: f64| (crate::nest::py_round(v, 9) + 0.0).to_bits();
    [r(p.0), r(p.1), r(p.2)]
}

pub fn key_z(k: &Key) -> f64 {
    f64::from_bits(k[2])
}

fn dist3(a: P3, b: P3) -> f64 {
    (py_sq(a.0 - b.0) + py_sq(a.1 - b.1) + py_sq(a.2 - b.2)).sqrt()
}

fn dist2(a: P2, b: P2) -> f64 {
    py_hypot(b.0 - a.0, b.1 - a.1)
}

fn tri_area3(a: P3, b: P3, c: P3) -> f64 {
    let (ux, uy, uz) = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    let (vx, vy, vz) = (c.0 - a.0, c.1 - a.1, c.2 - a.2);
    let (cx, cy, cz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}

fn tri_area2(a: P2, b: P2, c: P2) -> f64 {
    ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0
}

pub fn polygon_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    let mut s = 0.0;
    for i in 0..n {
        let j = (i + 1) % n;
        s += poly[i].0 * poly[j].1 - poly[j].0 * poly[i].1;
    }
    s.abs() / 2.0
}

/// A developed triangulated surface: each vertex's flat point (in the order placed),
/// the ordered outline, the fold lines, and the checks.
#[derive(Clone, Debug, Default)]
pub struct Development {
    pub flat: Vec<(Key, P2)>,
    index: HashMap<Key, usize>,
    pub tris: Vec<Tri>,
    pub boundary: Vec<P2>,
    pub folds: Vec<(P2, P2)>,
    pub worst_edge_error: f64,
    pub area_3d: f64,
    pub area_flat: f64,
    pub boundary_area: f64,
}

impl Development {
    pub fn get(&self, k: &Key) -> Option<P2> {
        self.index.get(k).map(|&i| self.flat[i].1)
    }
    fn put(&mut self, k: Key, p: P2) {
        match self.index.get(&k) {
            Some(&i) => self.flat[i].1 = p,
            None => {
                self.index.insert(k, self.flat.len());
                self.flat.push((k, p));
            }
        }
    }
    fn at(&self, k: &Key) -> P2 {
        self.get(k).expect("a placed vertex")
    }

    /// What fails verification: a true length off, the facet areas apart, or the
    /// outline enclosing less than the facets (the development folds over itself).
    pub fn checks(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.worst_edge_error > 1e-9 {
            out.push(format!("true-length error {:.3e} in", self.worst_edge_error));
        }
        if (self.area_3d - self.area_flat).abs() > 1e-6 {
            out.push(format!("facet area mismatch: 3D {:.6} vs flat {:.6} sq in", self.area_3d, self.area_flat));
        }
        if (self.boundary_area - self.area_flat).abs() > 1e-4 {
            out.push(format!("development overlaps itself: outline encloses {:.4} sq in vs {:.4} sq in of facets", self.boundary_area, self.area_flat));
        }
        out
    }

    /// Each flat point's vertex key (the last vertex placed there wins).
    pub fn back(&self) -> HashMap<[u64; 2], Key> {
        self.flat.iter().map(|(k, p)| ([p.0.to_bits(), p.1.to_bits()], *k)).collect()
    }
}

/// The point `la` from a2 and `lb` from b2, on the far side of a2-b2 from `away_from`.
fn place_third(a2: P2, b2: P2, la: f64, lb: f64, away_from: Option<P2>) -> Result<P2, String> {
    let d = dist2(a2, b2);
    if d < TOL {
        return Err("degenerate shared edge".into());
    }
    let x = (la * la - lb * lb + d * d) / (2.0 * d);
    let h = (la * la - x * x).max(0.0).sqrt();
    let (ux, uy) = ((b2.0 - a2.0) / d, (b2.1 - a2.1) / d);
    let (nx, ny) = (-uy, ux);
    let cands = [(a2.0 + ux * x + nx * h, a2.1 + uy * x + ny * h), (a2.0 + ux * x - nx * h, a2.1 + uy * x - ny * h)];
    let Some(away) = away_from else { return Ok(cands[0]) };
    let side = |p: P2| (b2.0 - a2.0) * (p.1 - a2.1) - (b2.1 - a2.1) * (p.0 - a2.0);
    let s_ref = side(away);
    Ok(cands.into_iter().find(|c| s_ref * side(*c) < 0.0).unwrap_or(cands[0]))
}

fn edge(a: Key, b: Key) -> (Key, Key) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Develop a triangulated surface whose facets each share an edge with one already
/// placed and bring exactly one new vertex.
pub fn unfold(tris: &[Tri]) -> Result<Development, String> {
    if tris.is_empty() {
        return Err("no facets".into());
    }
    let mut dev = Development { tris: tris.to_vec(), ..Default::default() };
    let (a, b, c) = tris[0];
    dev.put(key(a), (0.0, 0.0));
    dev.put(key(b), (dist3(a, b), 0.0));
    let pc = place_third(dev.at(&key(a)), dev.at(&key(b)), dist3(a, c), dist3(b, c), None)?;
    dev.put(key(c), pc);
    let mut opposite: HashMap<(Key, Key), P2> = HashMap::new();
    let record = |t: &Tri, dev: &Development, opposite: &mut HashMap<(Key, Key), P2>| {
        let (ka, kb, kc) = (key(t.0), key(t.1), key(t.2));
        for (e, o) in [(edge(ka, kb), kc), (edge(kb, kc), ka), (edge(ka, kc), kb)] {
            opposite.entry(e).or_insert_with(|| dev.at(&o));
        }
    };
    record(&tris[0], &dev, &mut opposite);
    for (idx, t) in tris.iter().enumerate().skip(1) {
        let pts = [t.0, t.1, t.2];
        let keys = pts.map(key);
        let known: Vec<usize> = (0..3).filter(|&i| dev.get(&keys[i]).is_some()).collect();
        if known.len() != 2 {
            return Err(format!("facet {idx} has {} already-placed vertices; the facet order must introduce exactly one new vertex per facet", known.len()));
        }
        let i_new = (0..3).find(|i| !known.contains(i)).expect("one new vertex");
        let (ia, ib) = (known[0], known[1]);
        let shared = edge(keys[ia], keys[ib]);
        let p = place_third(dev.at(&keys[ia]), dev.at(&keys[ib]), dist3(pts[ia], pts[i_new]), dist3(pts[ib], pts[i_new]), opposite.get(&shared).copied())?;
        dev.put(keys[i_new], p);
        record(t, &dev, &mut opposite);
    }
    measure(&mut dev);
    extract_edges(&mut dev)?;
    Ok(dev)
}

fn measure(dev: &mut Development) {
    let (mut worst, mut a3, mut a2): (f64, f64, f64) = (0.0, 0.0, 0.0);
    for t in &dev.tris {
        let v = [t.0, t.1, t.2];
        let f = v.map(|p| dev.at(&key(p)));
        a3 += tri_area3(v[0], v[1], v[2]);
        a2 += tri_area2(f[0], f[1], f[2]);
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            worst = worst.max((dist3(v[i], v[j]) - dist2(f[i], f[j])).abs());
        }
    }
    dev.worst_edge_error = worst;
    dev.area_3d = a3;
    dev.area_flat = a2;
}

/// The outline is every edge one facet uses, chained into one loop; edges two facets
/// share are the folds.
fn extract_edges(dev: &mut Development) -> Result<(), String> {
    let mut order: Vec<(Key, Key)> = Vec::new();
    let mut use_: HashMap<(Key, Key), (usize, (Key, Key))> = HashMap::new();
    for t in &dev.tris {
        let ks = [key(t.0), key(t.1), key(t.2)];
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let e = edge(ks[i], ks[j]);
            let ent = use_.entry(e).or_insert_with(|| {
                order.push(e);
                (0, (ks[i], ks[j]))
            });
            ent.0 += 1;
            ent.1 = (ks[i], ks[j]);
        }
    }
    let boundary_edges: Vec<(Key, Key)> = order.iter().filter(|e| use_[*e].0 == 1).map(|e| use_[e].1).collect();
    dev.folds = order.iter().filter(|e| use_[*e].0 == 2).map(|e| {
        let (a, b) = use_[e].1;
        (dev.at(&a), dev.at(&b))
    }).collect();
    let mut adj: HashMap<Key, Vec<Key>> = HashMap::new();
    for &(a, b) in &boundary_edges {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    if adj.values().any(|v| v.len() != 2) {
        return Err("boundary is not a single closed loop".into());
    }
    let start = boundary_edges.first().ok_or("no boundary")?.0;
    let mut lp = vec![start];
    let (mut prev, mut cur): (Option<Key>, Key) = (None, start);
    loop {
        let nxt = adj[&cur].iter().find(|n| Some(**n) != prev).copied();
        match nxt {
            None => break,
            Some(n) if n == start => break,
            Some(n) => {
                lp.push(n);
                prev = Some(cur);
                cur = n;
            }
        }
    }
    if lp.len() != adj.len() {
        return Err("boundary loop did not close over every edge".into());
    }
    dev.boundary = lp.iter().map(|k| dev.at(k)).collect();
    dev.boundary_area = polygon_area(&dev.boundary);
    Ok(())
}

fn is_ccw(poly: &[P2]) -> bool {
    let n = poly.len();
    let mut s = 0.0;
    for i in 0..n {
        let j = (i + 1) % n;
        s += poly[i].0 * poly[j].1 - poly[j].0 * poly[i].1;
    }
    s > 0.0
}

fn intersect(l1: (P2, P2), l2: (P2, P2)) -> Option<P2> {
    let ((p1, d1), (p2, d2)) = (l1, l2);
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((p2.0 - p1.0) * d2.1 - (p2.1 - p1.1) * d2.0) / den;
    Some((p1.0 + d1.0 * t, p1.1 + d1.1 * t))
}

/// The chosen edges of a closed polygon pushed outward by `distance` (a seam or
/// connector allowance grows the cut boundary); the neighbouring edges run on to meet
/// them. The point count and order are kept.
pub fn offset_edges(poly: &[P2], indices: &[usize], distance: f64) -> Result<Vec<P2>, String> {
    if distance == 0.0 || indices.is_empty() {
        return Ok(poly.to_vec());
    }
    let n = poly.len();
    let ccw = is_ccw(poly);
    let mut lines: Vec<(P2, P2)> = Vec::with_capacity(n);
    for i in 0..n {
        let (mut a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let ln = py_hypot(dx, dy);
        if ln < TOL {
            return Err("zero-length edge in polygon".into());
        }
        let (ux, uy) = (dx / ln, dy / ln);
        if indices.contains(&i) {
            let (nx, ny) = if ccw { (uy, -ux) } else { (-uy, ux) };
            a = (a.0 + nx * distance, a.1 + ny * distance);
        }
        lines.push((a, (ux, uy)));
    }
    Ok((0..n).map(|i| intersect(lines[(i + n - 1) % n], lines[i]).unwrap_or(poly[i])).collect())
}
