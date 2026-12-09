//! A flat piece of the engine's blank, turned the way the classic page draws it (length along the
//! page, girth down it), the paths of its thumbnail and BLANK OUTLINES drawings, and the
//! triangles that fill it (the classic `fetchBlank` transpose `T`, `pathFrom`, `bendPath`).

use crate::units::frac;
use serde_json::Value;

/// One piece, in the page's frame (inches).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flat {
    pub name: String,
    /// Along the page (the engine's H).
    pub x: f64,
    /// Down the page (the engine's W).
    pub h: f64,
    pub pts: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
    pub bends: Vec<[f64; 4]>,
    pub fits: bool,
    /// The seam edges the engine names: (edge, allowance in inches).
    pub seam_edges: Vec<(String, f64)>,
    /// The face of a four-panel straight the piece belongs to (`width` or `depth`), else "".
    pub face: String,
    /// The corner seam the piece carries, (kind, word): `("pocket", "PITTS F")`; never the
    /// standing seam of a split face.
    pub corner: Option<(String, String)>,
}

fn pair(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

fn pairs(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default()
}

impl Flat {
    /// A piece of the engine's `blanks` list, transposed as the classic's `T` does.
    pub fn from_blank(b: &Value) -> Option<Flat> {
        let swap = |p: [f64; 2]| [p[1], p[0]];
        Some(Flat {
            name: b["name"].as_str().unwrap_or("").to_string(),
            x: b["H"].as_f64()?,
            h: b["W"].as_f64()?,
            pts: pairs(&b["pts"]).into_iter().map(swap).collect(),
            holes: b["holes"]
                .as_array()
                .map(|a| a.iter().map(|h| pairs(h).into_iter().map(swap).collect()).collect())
                .unwrap_or_default(),
            bends: b["bends"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|l| Some([l.get(1)?.as_f64()?, l.get(0)?.as_f64()?, l.get(3)?.as_f64()?, l.get(2)?.as_f64()?]))
                        .collect()
                })
                .unwrap_or_default(),
            fits: b["fits"] != Value::Bool(false),
            seam_edges: b["seam_edges"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|e| (e["edge"].as_str().unwrap_or("").to_string(), e["allow"].as_f64().unwrap_or(0.0)))
                        .collect()
                })
                .unwrap_or_default(),
            face: b["face"].as_str().unwrap_or("").to_string(),
            corner: b["seam_edges"]
                .as_array()
                .and_then(|a| a.iter().find(|e| matches!(e["kind"].as_str(), Some("pocket" | "tab"))))
                .map(|e| (e["kind"].as_str().unwrap_or("").to_string(), e["text"].as_str().unwrap_or("").to_string())),
        })
    }

    /// Every piece of an engine blank answer.
    pub fn all(doc: &Value) -> Vec<Flat> {
        doc["blanks"]
            .as_array()
            .map(|a| a.iter().filter_map(Flat::from_blank).collect())
            .unwrap_or_default()
    }

    /// The outline (and the holes) as the classic's `pathFrom`: `M x,y L ... Z` with a place and a
    /// scale, one decimal.
    pub fn path(&self, k: f64, ox: f64, oy: f64) -> String {
        let lp = |q: &[[f64; 2]]| {
            let body: Vec<String> = q
                .iter()
                .map(|p| format!("{:.1},{:.1}", ox + p[0] * k, oy + p[1] * k))
                .collect();
            format!("M{}Z", body.join("L"))
        };
        let mut s = lp(&self.pts);
        for h in &self.holes {
            s.push_str(&lp(h));
        }
        s
    }

    /// The bend lines as the classic's `bendPath`.
    pub fn bend_path(&self, k: f64, ox: f64, oy: f64) -> String {
        self.bends
            .iter()
            .map(|b| {
                format!(
                    "M{:.1},{:.1}L{:.1},{:.1}",
                    ox + b[0] * k,
                    oy + b[1] * k,
                    ox + b[2] * k,
                    oy + b[3] * k
                )
            })
            .collect()
    }

    /// The scale and place that fit the piece in a 62 by 36 box (an item row's thumbnail).
    pub fn thumb_fit(&self) -> (f64, f64, f64) {
        let k = (58.0 / self.x).min(32.0 / self.h);
        (k, (62.0 - self.x * k) / 2.0, (36.0 - self.h * k) / 2.0)
    }

    /// The thumbnail's two paths: the outline and the bends, in the 62 by 36 box.
    pub fn thumb(&self) -> (String, String) {
        let (k, ox, oy) = self.thumb_fit();
        (self.path(k, ox, oy), self.bend_path(k, ox, oy))
    }

    /// The scale for a BLANK OUTLINES drawing (at most 300 by 120) and its box in whole units.
    pub fn outline_fit(&self) -> (f64, f64, f64) {
        let k = (300.0 / self.x).min(120.0 / self.h);
        (k, (self.x * k + 12.0).round(), (self.h * k + 12.0).round())
    }

    /// The size words under a piece: `12-1/2" x 40" blank` the classic way (`H x X blank`).
    pub fn size_words(&self) -> String {
        format!("{} \u{d7} {} blank", frac(self.h), frac(self.x))
    }
}

/// Triangles that fill a simple polygon (ear clipping); indices into `pts`. A polygon of fewer
/// than three points has none.
pub fn triangulate(pts: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    let mut idx: Vec<usize> = if area >= 0.0 { (0..n).collect() } else { (0..n).rev().collect() };
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let inside = |p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
    };
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if cross(a, b, c) <= 1e-12 {
                continue;
            }
            let ear = !idx.iter().any(|&j| {
                j != ia && j != ib && j != ic && {
                    let p = pts[j];
                    p != a && p != b && p != c && inside(p, a, b, c)
                }
            });
            if ear {
                out.push([ia, ib, ic]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // a degenerate corner: drop the first point that adds no area and go on
            let m = idx.len();
            let at = (0..m).find(|&i| cross(pts[idx[(i + m - 1) % m]], pts[idx[i]], pts[idx[(i + 1) % m]]).abs() <= 1e-12);
            match at {
                Some(i) => {
                    idx.remove(i);
                }
                None => break,
            }
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The area of the triangles (for the tests).
pub fn triangles_area(pts: &[[f64; 2]], tris: &[[usize; 3]]) -> f64 {
    tris.iter()
        .map(|t| {
            let (a, b, c) = (pts[t[0]], pts[t[1]], pts[t[2]]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        })
        .sum()
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let n = r.len();
    (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>() / 2.0
}

fn in_ring(p: [f64; 2], r: &[[f64; 2]]) -> bool {
    let (mut c, n) = (false, r.len());
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

fn on_ring(p: [f64; 2], r: &[[f64; 2]]) -> bool {
    let n = r.len();
    (0..n).any(|i| {
        let (a, b) = (r[i], r[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
        (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy)) < 1e-6
    })
}

/// True when ring `a` lies inside ring `b`: no vertex outside it, and not just touching.
fn within(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    ring_area(a).abs() < ring_area(b).abs() && a.iter().all(|p| on_ring(*p, b) || in_ring(*p, b)) && a.iter().any(|p| !on_ring(*p, b) && in_ring(*p, b))
}

/// True when the open segments a-b and c-d cross (one that only touches at an end does not).
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let eps = 1e-9;
    let (d1, d2, d3, d4) = (o(a, b, c), o(a, b, d), o(c, d, a), o(c, d, b));
    ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps)) && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
}

/// Triangles that fill rings the way an SVG path does with its even-odd rule: a ring inside one
/// ring is a hole, a ring inside the hole fills again. Each hole is joined to its outer ring by
/// a bridge, and the one polygon that comes out is ear clipped.
pub fn fill_triangles(rings: &[Vec<[f64; 2]>]) -> Vec<[[f64; 2]; 3]> {
    let rings: Vec<Vec<[f64; 2]>> = rings
        .iter()
        .map(|r| {
            let mut r = r.clone();
            if r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            r
        })
        .filter(|r| r.len() >= 3 && ring_area(r).abs() > 1e-12)
        .collect();
    // how many other rings hold each ring
    let holders: Vec<Vec<usize>> = (0..rings.len()).map(|i| (0..rings.len()).filter(|&j| j != i && within(&rings[i], &rings[j])).collect()).collect();
    let mut out = Vec::new();
    for (i, outer) in rings.iter().enumerate() {
        if holders[i].len() % 2 == 1 {
            continue;
        }
        // the holes whose nearest holder is this ring
        let mut holes: Vec<Vec<[f64; 2]>> = (0..rings.len())
            .filter(|&h| holders[h].len() % 2 == 1 && holders[h].len() == holders[i].len() + 1 && holders[h].contains(&i))
            .map(|h| rings[h].clone())
            .collect();
        let mut poly = outer.clone();
        if ring_area(&poly) < 0.0 {
            poly.reverse();
        }
        for h in &mut holes {
            if ring_area(h) > 0.0 {
                h.reverse();
            }
        }
        // the hole with the rightmost vertex goes first
        holes.sort_by(|a, b| {
            let mx = |h: &Vec<[f64; 2]>| h.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
            mx(b).total_cmp(&mx(a))
        });
        while !holes.is_empty() {
            let h = holes.remove(0);
            let m = (0..h.len()).max_by(|&a, &b| h[a][0].total_cmp(&h[b][0])).unwrap_or(0);
            let seen = |p: [f64; 2], q: [f64; 2], poly: &[[f64; 2]], rest: &[Vec<[f64; 2]>]| {
                let edges = |r: &[[f64; 2]]| (0..r.len()).any(|k| crosses(p, q, r[k], r[(k + 1) % r.len()]));
                !edges(poly) && !edges(&h) && !rest.iter().any(|r| edges(r))
            };
            let mut order: Vec<usize> = (0..poly.len()).collect();
            order.sort_by(|&a, &b| {
                let d = |i: usize| (poly[i][0] - h[m][0]).hypot(poly[i][1] - h[m][1]);
                d(a).total_cmp(&d(b))
            });
            let v = order.iter().copied().find(|&v| seen(h[m], poly[v], &poly, &holes)).unwrap_or(order[0]);
            let mut merged: Vec<[f64; 2]> = poly[..=v].to_vec();
            merged.extend((0..h.len()).map(|k| h[(m + k) % h.len()]));
            merged.push(h[m]);
            merged.extend_from_slice(&poly[v..]);
            poly = merged;
        }
        for t in triangulate(&poly) {
            out.push([poly[t[0]], poly[t[1]], poly[t[2]]]);
        }
    }
    out
}
