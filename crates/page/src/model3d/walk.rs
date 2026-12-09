//! The machinery the swept models share (the elbow's polar sweep and the ogee's S): walls walked
//! in segments with the shade of each segment's own normal, a clean outline round every visible
//! run of a wall, and the seam lines along the corner arcs.

use super::{Path, Pt, SFace, Sub, r1};

/// One wall of a swept model: its outward normal at a sweep step and its two edges.
pub struct Wall<'a> {
    pub n: Box<dyn Fn(f64) -> [f64; 3] + 'a>,
    pub c1: Box<dyn Fn(f64) -> [f64; 3] + 'a>,
    pub c2: Box<dyn Fn(f64) -> [f64; 3] + 'a>,
}

/// The walls' faces: every visible segment (far to near), then the outline of each visible run.
pub fn wall_faces(
    walls: &[Wall],
    steps: &[f64],
    nd: &dyn Fn([f64; 3]) -> f64,
    p: &dyn Fn([f64; 3]) -> Pt,
    shade: &dyn Fn([f64; 3]) -> String,
) -> Vec<SFace> {
    let segs = steps.len() - 1;
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(*q)).collect::<Vec<_>>());
    let mut ents: Vec<(f64, Path, String)> = Vec::new();
    let mut outlines: Vec<SFace> = Vec::new();
    for wl in walls {
        let mut seg_vis = Vec::with_capacity(segs);
        for i in 0..segs {
            let pm = (steps[i] + steps[i + 1]) / 2.0;
            let n = (wl.n)(pm);
            let v = nd(n) > 0.02;
            seg_vis.push(v);
            if !v {
                continue;
            }
            let c = [(wl.c1)(steps[i]), (wl.c2)(steps[i]), (wl.c2)(steps[i + 1]), (wl.c1)(steps[i + 1])];
            let dd = c.iter().map(|q| p(*q).dd).sum::<f64>() / 4.0;
            ents.push((dd, quad(&c), shade(n)));
        }
        let mut i = 0;
        while i < segs {
            if !seg_vis[i] {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < segs && seg_vis[j] {
                j += 1;
            }
            let mut fwd: Vec<[f64; 3]> = Vec::new();
            let mut bck: Vec<[f64; 3]> = Vec::new();
            for &st in &steps[i..=j] {
                fwd.push((wl.c1)(st));
                bck.push((wl.c2)(st));
            }
            bck.reverse();
            fwd.extend(bck);
            outlines.push(SFace::outline(quad(&fwd)));
            i = j;
        }
    }
    ents.sort_by(|u, v| u.0.partial_cmp(&v.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut faces: Vec<SFace> = ents.into_iter().map(|e| SFace::new(e.1, &e.2, Some(&e.2))).collect();
    faces.extend(outlines);
    faces
}

/// The seam line along one corner: the runs of segments where the wall or the cheek faces the
/// viewer, each a polyline.
pub fn corner_path(
    steps: &[f64],
    corner: &dyn Fn(f64) -> [f64; 3],
    wall_n: &dyn Fn(f64) -> [f64; 3],
    cheek_n: [f64; 3],
    nd: &dyn Fn([f64; 3]) -> f64,
    p: &dyn Fn([f64; 3]) -> Pt,
) -> Option<Path> {
    let segs = steps.len() - 1;
    let mut subs: Vec<Sub> = Vec::new();
    let mut open = false;
    for i in 0..segs {
        let pm = (steps[i] + steps[i + 1]) / 2.0;
        let v = nd(wall_n(pm)) > 0.02 || nd(cheek_n) > 0.02;
        if v {
            if !open {
                let q0 = p(corner(steps[i]));
                subs.push(Sub { pts: vec![[r1(q0.x), r1(q0.y)]], closed: false });
                open = true;
            }
            let q1 = p(corner(steps[i + 1]));
            if let Some(s) = subs.last_mut() {
                s.pts.push([r1(q1.x), r1(q1.y)]);
            }
        } else {
            open = false;
        }
    }
    (!subs.is_empty()).then_some(Path(subs))
}
