//! The screen frame (the classic `buildFrame3D`): the band folds in half, so the border is half
//! the flat band wide and two sheets thick, with the wire mesh clamped in the fold across the
//! opening; the corners are mitred.

use super::{Anchors, Cam, Dim, Note, Path, Pt, SFace, Scene, Seam, Sub, dim_line, f, r1};
use crate::item::Item;
use crate::preview3d::View;
use crate::units::parse_in;

/// The frame's inputs: the opening and the flat band (a blank field reads as the classic's
/// defaults 12, 12 and 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameIn {
    pub w: f64,
    pub d: f64,
    pub band: f64,
}

impl FrameIn {
    /// The frame's sizes off an item: a cleared field reads as the classic's own 12, 12 and 2.
    pub fn of(it: &Item) -> FrameIn {
        let or = |v: f64, d: f64| if v == 0.0 || v.is_nan() { d } else { v };
        let band = if it.has("band") { it.get("band") } else { "2" };
        FrameIn { w: or(parse_in(it.get("w")), 12.0), d: or(parse_in(it.get("d")), 12.0), band: or(parse_in(band), 2.0) }
    }
}

pub fn build(inp: FrameIn, view: &View, show_dims: bool) -> Scene {
    let FrameIn { w, d, band: b } = inp;
    let (hw, hd) = (w / 2.0, d / 2.0);
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 300.0 / w.max(d).max(b * 4.0);
    let p = |x: f64, y: f64, z: f64| -> Pt {
        let x1 = x * ca + y * sa;
        let y1 = -x * sa + y * ca;
        let z1 = z * cb - y1 * sb;
        Pt { x: x1 * s, y: -z1 * s - 10.0, dd: y1 * cb + z * sb }
    };
    let nd = |nx: f64, ny: f64, nz: f64| (-nx * sa + ny * ca) * cb + nz * sb;
    let shade = |n: [f64; 3]| cam.shade_z_up(n);
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(q[0], q[1], q[2])).collect::<Vec<_>>());
    // the flat band folds in half: the border is B/2 wide and two sheets thick
    let hb = b / 2.0;
    let (ho, vo) = (hw + hb, hd + hb);
    let t = 0.01_f64.max((w.max(d) * 0.012).min(hb * 0.14));
    let tt = 2.0 * t;
    let mut ents: Vec<(f64, Path, String)> = Vec::new();
    let mut push = |n: [f64; 3], c: Vec<[f64; 3]>| {
        let dd = c.iter().map(|q| p(q[0], q[1], q[2]).dd).sum::<f64>() / c.len() as f64;
        let lit = nd(n[0], n[1], n[2]) > 0.0;
        let nn = if lit { n } else { [-n[0], -n[1], -n[2]] };
        ents.push((dd, quad(&c), shade(nn)));
    };
    let ring: [[[f64; 2]; 4]; 4] = [
        [[-ho, -vo], [ho, -vo], [hw, -hd], [-hw, -hd]],
        [[ho, -vo], [ho, vo], [hw, hd], [hw, -hd]],
        [[ho, vo], [-ho, vo], [-hw, hd], [hw, hd]],
        [[-ho, vo], [-ho, -vo], [-hw, -hd], [-hw, hd]],
    ];
    for fq in &ring {
        push([0.0, 0.0, 1.0], fq.iter().map(|q| [q[0], q[1], tt]).collect());
        push([0.0, 0.0, -1.0], fq.iter().map(|q| [q[0], q[1], 0.0]).collect());
    }
    let mut wall = |a: [f64; 2], b2: [f64; 2], n: [f64; 3]| {
        push(n, vec![[a[0], a[1], 0.0], [b2[0], b2[1], 0.0], [b2[0], b2[1], tt], [a[0], a[1], tt]]);
    };
    wall([-ho, -vo], [ho, -vo], [0.0, -1.0, 0.0]);
    wall([ho, -vo], [ho, vo], [1.0, 0.0, 0.0]);
    wall([ho, vo], [-ho, vo], [0.0, 1.0, 0.0]);
    wall([-ho, vo], [-ho, -vo], [-1.0, 0.0, 0.0]);
    wall([hw, -hd], [-hw, -hd], [0.0, 1.0, 0.0]);
    wall([hw, hd], [hw, -hd], [-1.0, 0.0, 0.0]);
    wall([-hw, hd], [hw, hd], [0.0, -1.0, 0.0]);
    wall([-hw, -hd], [-hw, hd], [1.0, 0.0, 0.0]);
    ents.sort_by(|u, v| u.0.partial_cmp(&v.0).unwrap_or(std::cmp::Ordering::Equal));
    let faces: Vec<SFace> = ents.into_iter().map(|e| SFace::new(e.1, &e.2, Some("#1d2d3d"))).collect();
    // the wire mesh, clamped in the fold, drawn on the hem mid-plane
    let line = |a: [f64; 3], b2: [f64; 3]| -> Sub {
        let (pa, pb) = (p(a[0], a[1], a[2]), p(b2[0], b2[1], b2[2]));
        Sub { pts: vec![[r1(pa.x), r1(pa.y)], [r1(pb.x), r1(pb.y)]], closed: false }
    };
    let nx = 14_i64;
    let ny = 4_i64.max((14.0 * d / w.max(0.01)).round() as i64);
    let mut mesh = Vec::new();
    for i in 1..nx {
        let x = -hw + w * i as f64 / nx as f64;
        mesh.push(line([x, -hd, t], [x, hd, t]));
    }
    for j in 1..ny {
        let y = -hd + d * j as f64 / ny as f64;
        mesh.push(line([-hw, y, t], [hw, y, t]));
    }
    let mut seams = vec![Seam { path: Path(mesh), mesh: true }];
    // 45 degree corner miter seams on the top face
    let mut mit = Vec::new();
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        mit.push(line([sx * ho, sy * vo, tt], [sx * hw, sy * hd, tt]));
    }
    seams.push(Seam { path: Path(mit), mesh: false });
    let mut dims: Vec<Dim> = Vec::new();
    let mut labels: Vec<Note> = Vec::new();
    if show_dims {
        let mut mk = |a: [f64; 3], b2: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a[0], a[1], a[2]), p(b2[0], b2[1], b2[2]), label, off, key);
        };
        mk([-hw, -hd, tt], [hw, -hd, tt], f(w), 26.0, "w");
        mk([hw, -hd, tt], [hw, hd, tt], f(d), 26.0, "d");
        // the field is the flat band; what can be measured on the finished frame is half of it
        mk([-ho, -vo, tt], [-hw, -hd, tt], format!("{}\" fin", f(hb)), 16.0, "band");
        let (mut low_x, mut low_y) = (0.0_f64, -1e9_f64);
        for (px, py) in [(-ho, -vo), (ho, -vo), (ho, vo), (-ho, vo)] {
            for pz in [0.0, tt] {
                let q = p(px, py, pz);
                if q.y > low_y {
                    low_y = q.y;
                    low_x = q.x;
                }
            }
        }
        labels.push(Note { x: r1(low_x * 0.3), y: r1(low_y + 36.0), txt: format!("{} band hems 180\u{b0} on its centreline \u{2014} mesh clamped in the fold", f(b)) });
    }
    let far = w.max(d) * 0.5 + b;
    let anchors = Anchors { a_in: p(0.0, -far, tt), a_out: p(0.0, far, tt), sm: p(ho, 0.0, tt) };
    Scene { faces, seams, dims, anchors, tags: Vec::new(), labels, edge_labels: Vec::new(), warnings: Vec::new() }
}
