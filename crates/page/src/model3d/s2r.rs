//! The square to round (the classic `buildS2R3D`): the same fan the engine develops, four corner
//! cones and four flat side panels, one quadrant per arc quarter, mirrored top and bottom to close
//! the solid; the eccentric one moves the round's centre off the square's.

use super::{Anchors, Cam, Note, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, f, r1};
use crate::item::{Item, or_num};
use crate::preview3d::View;
use crate::units::parse_in;

/// The sizes of the square to round and where its round sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct S2rIn {
    pub w: f64,
    pub d: f64,
    pub dia: f64,
    pub len: f64,
    /// The eccentric tile's round position (offset X along W, Y along D).
    pub ox: f64,
    pub oy: f64,
    /// The seam rulings stand on the width sides.
    pub seam_w: bool,
}

impl S2rIn {
    /// The sizes off an item; `ecc` is the eccentric tile, `seam_on` whether the tile has the
    /// Seam on row.
    pub fn of(it: &Item, ecc: bool, seam_on: bool) -> S2rIn {
        let w = or_num(parse_in(it.get("w")), 12.0);
        let d = or_num(parse_in(it.get("d")), 12.0);
        let dia = or_num(parse_in(if it.has("dia") { it.get("dia") } else { "12" }), 12.0);
        let len = or_num(parse_in(it.get("len")), 4.0_f64.max(dia));
        let off = |k: &str| if ecc { or_num(parse_in(if it.has(k) { it.get(k) } else { "0" }), 0.0) } else { 0.0 };
        let so = if seam_on && it.has("seamOn") { it.get("seamOn") } else { "depth" };
        let seam_w = so == "width" || (so == "shortest" && w < d - 1e-9) || (so == "longest" && w > d + 1e-9);
        S2rIn { w, d, dia, len, ox: off("offx"), oy: off("offy"), seam_w }
    }
}

pub fn build(i: S2rIn, view: &View, show_dims: bool) -> Scene {
    let S2rIn { w, d, dia, len, ox, oy, seam_w } = i;
    let r = dia / 2.0;
    let (hw, hh, hz) = (w / 2.0, d / 2.0, len / 2.0);
    let nq = 8_usize;
    let c = |deg: f64| -> [f64; 3] {
        let t = deg * std::f64::consts::PI / 180.0;
        [ox + r * t.cos(), oy + r * t.sin(), hz]
    };
    let (a1, a2) = ([hw, hh, -hz], [-hw, hh, -hz]);
    let (mr, ml) = ([hw, 0.0, -hz], [-hw, 0.0, -hz]);
    let step = 90.0 / nq as f64;
    let mut upper: Vec<[[f64; 3]; 3]> = vec![[mr, a1, c(0.0)]];
    for j in 0..nq {
        upper.push([a1, c(j as f64 * step), c((j + 1) as f64 * step)]);
    }
    upper.push([a1, c(90.0), a2]);
    for j in 0..nq {
        upper.push([a2, c(90.0 + j as f64 * step), c(90.0 + (j + 1) as f64 * step)]);
    }
    upper.push([a2, c(180.0), ml]);
    let mirror = |p: [f64; 3]| [p[0], -p[1], p[2]];
    let lower: Vec<[[f64; 3]; 3]> = upper.iter().map(|t| [mirror(t[2]), mirror(t[1]), mirror(t[0])]).collect();
    let tris: Vec<[[f64; 3]; 3]> = upper.iter().chain(lower.iter()).copied().collect();
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 300.0 / w.max(d).max(dia).max(len * 0.9);
    let p = |x: f64, y: f64, z: f64| -> Pt {
        let x1 = x * ca + z * sa;
        let z1 = -x * sa + z * ca;
        let y1 = y * cb - z1 * sb;
        Pt { x: x1 * s, y: -y1 * s - 10.0, dd: z1 * cb + y * sb }
    };
    let nd = |nx: f64, ny: f64, nz: f64| (-nx * sa + nz * ca) * cb + ny * sb;
    let mut tri_faces: Vec<(f64, SFace)> = Vec::new();
    for tri in &tris {
        let [p0, p1, p2] = *tri;
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let nrm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let nl = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
        let nl = if nl == 0.0 { 1.0 } else { nl };
        let mut n = [nrm[0] / nl, nrm[1] / nl, nrm[2] / nl];
        // the solid is convex and centred: outward means n . g > 0
        let g = [(p0[0] + p1[0] + p2[0]) / 3.0 - ox / 2.0, (p0[1] + p1[1] + p2[1]) / 3.0 - oy / 2.0, (p0[2] + p1[2] + p2[2]) / 3.0];
        if n[0] * g[0] + n[1] * g[1] + n[2] * g[2] < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        if nd(n[0], n[1], n[2]) <= 0.02 {
            continue;
        }
        let pts: Vec<Pt> = tri.iter().map(|q| p(q[0], q[1], q[2])).collect();
        let dd = (pts[0].dd + pts[1].dd + pts[2].dd) / 3.0;
        let fill = cam.shade_y_up(n);
        tri_faces.push((dd, SFace::new(Path::quad(&pts), &fill, Some(&fill))));
    }
    tri_faces.sort_by(|u, v| u.0.partial_cmp(&v.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut faces: Vec<SFace> = tri_faces.into_iter().map(|t| t.1).collect();
    // the end faces: the square base at -hz, the round at +hz, each with the duct-wall ring
    let thk = w.min(d).min(dia) * 0.09;
    let quad_path = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(q[0], q[1], q[2])).collect::<Vec<_>>());
    if nd(0.0, 0.0, -1.0) > 0.02 {
        let sq = |ins: f64| [[-hw + ins, -hh + ins, -hz], [hw - ins, -hh + ins, -hz], [hw - ins, hh - ins, -hz], [-hw + ins, hh - ins, -hz]];
        faces.push(SFace::new(quad_path(&sq(thk)), "#3c4f63", None));
        faces.push(SFace::new(quad_path(&sq(0.0)).plus(quad_path(&sq(thk))), &cam.shade_y_up([0.0, 0.0, -1.0]), None));
    }
    if nd(0.0, 0.0, 1.0) > 0.02 {
        let ring = |rr: f64| -> Vec<[f64; 3]> {
            (0..4 * nq)
                .map(|k| {
                    let t = k as f64 * std::f64::consts::PI / (2 * nq) as f64;
                    [ox + rr * t.cos(), oy + rr * t.sin(), hz]
                })
                .collect()
        };
        faces.push(SFace::new(quad_path(&ring(r - thk)), "#3c4f63", None));
        faces.push(SFace::new(quad_path(&ring(r)).plus(quad_path(&ring(r - thk))), &cam.shade_y_up([0.0, 0.0, 1.0]), None));
    }
    // the seam rulings: from the side midpoint to the round's split point
    let feet: [[f64; 3]; 2] = if seam_w { [[0.0, hh, -hz], [0.0, -hh, -hz]] } else { [mr, ml] };
    let seams: Vec<Seam> = feet
        .iter()
        .map(|m| {
            let p1 = p(m[0], m[1], -hz);
            let p2 = if seam_w { p(ox, oy + if m[1] > 0.0 { r } else { -r }, hz) } else { p(ox + if m[0] > 0.0 { r } else { -r }, oy, hz) };
            Seam { path: Path::poly(&[p1, p2]), mesh: false }
        })
        .collect();
    let mut dims = Vec::new();
    let mut labels = Vec::new();
    if show_dims {
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a[0], a[1], a[2]), p(b[0], b[1], b[2]), label, off, key);
        };
        mk([-hw, -hh, -hz], [hw, -hh, -hz], f(w), 24.0, "w");
        mk([hw, -hh, -hz], [hw, hh, -hz], f(d), 26.0, "d");
        mk([hw, hh, -hz], [hw, hh, hz], f(len), 26.0, "len");
        let lp = p(ox, oy, hz);
        labels.push(Note { x: r1(lp.x), y: r1(lp.y), txt: format!("\u{f8}{}", f(dia)) });
    }
    let far = w.max(d).max(dia) * 0.45;
    let anchors = Anchors { a_in: p(0.0, 0.0, -(hz + far)), a_out: p(0.0, 0.0, hz + far), sm: p(hw, hh, 0.0) };
    let tags = ab_tags(p(0.0, 0.0, -hz), p(0.0, 0.0, hz));
    Scene { faces, seams, dims, anchors, tags, labels, edge_labels: Vec::new(), warnings: Vec::new() }
}
