//! The ogee, the true S offset (the classic `buildOgee3D`): two mirrored tangent arcs joined at an
//! inflection so the S returns to axis-parallel at both ends; the section stays a plain W by D
//! rectangle the whole run, D sweeping in the turn plane and W the extrusion.

use super::walk::{Wall, corner_path, wall_faces};
use super::{Anchors, Cam, Note, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, f, r1};
use crate::item::{Item, js_number_text, or_num};
use crate::preview3d::View;
use crate::units::parse_in;

/// The ogee's sizes: the section, the run and the jog (offset Y).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OgeeIn {
    pub w: f64,
    pub d: f64,
    pub len: f64,
    pub jog: f64,
}

impl OgeeIn {
    /// The sizes off an item; the jog, which the engine needs nonzero, reads as D before it is set.
    pub fn of(it: &Item) -> OgeeIn {
        let d = or_num(parse_in(it.get("d")), 8.0);
        let jog = parse_in(it.get("offy"));
        OgeeIn { w: or_num(parse_in(it.get("w")), 8.0), d, len: or_num(parse_in(it.get("len")), 24.0), jog: if jog == 0.0 || jog.is_nan() { or_num(d, 12.0) } else { jog } }
    }
}

pub fn build(i: OgeeIn, view: &View, show_dims: bool) -> Scene {
    let OgeeIn { w, d, len: l, jog: h } = i;
    let hs = if h < 0.0 { -1.0 } else { 1.0 };
    let ha = h.abs();
    let slant = l.hypot(ha);
    // the sweep per arc is twice the chord angle; CL is the shared centreline radius
    let phi = 2.0 * ha.atan2(l);
    let cl = (slant * slant) / (4.0 * ha);
    let (half_d, half_w) = (d / 2.0, w / 2.0);
    let ang = move |u: f64| if u <= phi { u } else { 2.0 * phi - u };
    let q1 = move |o: f64, a: f64| [(cl + o) * a.sin(), hs * (cl - (cl + o) * a.cos())];
    let pinfl = q1(0.0, phi);
    let pos2 = move |o: f64, u: f64| -> [f64; 2] {
        if u <= phi {
            return q1(o, u);
        }
        let p = q1(-o, 2.0 * phi - u);
        [2.0 * pinfl[0] - p[0], 2.0 * pinfl[1] - p[1]]
    };
    let sec = move |o: f64, u: f64, z: f64| {
        let p = pos2(o, u);
        [p[0], p[1], z]
    };
    let n = 12_usize;
    let us: Vec<f64> = (0..=2 * n).map(|i| phi * i as f64 / n as f64).collect();
    let (mut mnx, mut mxx, mut mny, mut mxy) = (1e9_f64, -1e9_f64, 1e9_f64, -1e9_f64);
    for &u in &us {
        for o in [-half_d, half_d] {
            let q = sec(o, u, 0.0);
            mnx = mnx.min(q[0]);
            mxx = mxx.max(q[0]);
            mny = mny.min(q[1]);
            mxy = mxy.max(q[1]);
        }
    }
    let (ctx, cty) = ((mnx + mxx) / 2.0, (mny + mxy) / 2.0);
    let ext = (mxx - mnx).max(mxy - mny).max(w);
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 300.0 / ext;
    let pf = |x: f64, y: f64, z: f64| -> Pt {
        let (x, y) = (x - ctx, y - cty);
        let x1 = x * ca + z * sa;
        let z1 = -x * sa + z * ca;
        let y1 = y * cb - z1 * sb;
        Pt { x: x1 * s, y: -y1 * s - 10.0, dd: z1 * cb + y * sb }
    };
    let p = |q: [f64; 3]| pf(q[0], q[1], q[2]);
    let nd = |n: [f64; 3]| (-n[0] * sa + n[2] * ca) * cb + n[1] * sb;
    let shade = |n: [f64; 3]| cam.shade_y_up(n);
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(*q)).collect::<Vec<_>>());
    let out_n = move |u: f64| {
        let g = ang(u);
        [g.sin(), -hs * g.cos(), 0.0]
    };
    let in_n = move |u: f64| {
        let n = out_n(u);
        [-n[0], -n[1], -n[2]]
    };
    let walls: Vec<Wall> = vec![
        Wall { n: Box::new(out_n), c1: Box::new(move |u| sec(half_d, u, -half_w)), c2: Box::new(move |u| sec(half_d, u, half_w)) },
        Wall { n: Box::new(in_n), c1: Box::new(move |u| sec(-half_d, u, -half_w)), c2: Box::new(move |u| sec(-half_d, u, half_w)) },
        Wall { n: Box::new(|_| [0.0, 0.0, 1.0]), c1: Box::new(move |u| sec(-half_d, u, half_w)), c2: Box::new(move |u| sec(half_d, u, half_w)) },
        Wall { n: Box::new(|_| [0.0, 0.0, -1.0]), c1: Box::new(move |u| sec(-half_d, u, -half_w)), c2: Box::new(move |u| sec(half_d, u, -half_w)) },
    ];
    let mut faces: Vec<SFace> = wall_faces(&walls, &us, &nd, &p, &shade);
    // the end faces: side A at u = 0, side B at u = 2 phi, with the duct-wall ring
    let thk = w.min(d) * 0.09;
    let e_rect = |u: f64, ins: f64| {
        [sec(-half_d + ins, u, -half_w + ins), sec(half_d - ins, u, -half_w + ins), sec(half_d - ins, u, half_w - ins), sec(-half_d + ins, u, half_w - ins)]
    };
    let ends_def: [(f64, [f64; 3]); 2] = [(0.0, [-1.0, 0.0, 0.0]), (2.0 * phi, [1.0, 0.0, 0.0])];
    for (u, en) in ends_def {
        if nd(en) <= 0.02 {
            continue;
        }
        faces.push(SFace::new(quad(&e_rect(u, thk)), "#3c4f63", None));
        faces.push(SFace::new(quad(&e_rect(u, 0.0)).plus(quad(&e_rect(u, thk))), &shade(en), None));
    }
    // the four long cheek-to-wrapper corners, each a curve over the whole S
    let mut seams: Vec<Seam> = Vec::new();
    type Corner = (f64, f64, bool);
    let corner_defs: [Corner; 4] = [(half_d, -half_w, true), (half_d, half_w, true), (-half_d, -half_w, false), (-half_d, half_w, false)];
    for (o, z, outer) in corner_defs {
        let cheek = [0.0, 0.0, if z > 0.0 { 1.0 } else { -1.0 }];
        let wn = move |u: f64| if outer { out_n(u) } else { in_n(u) };
        if let Some(path) = corner_path(&us, &|u| sec(o, u, z), &wn, cheek, &nd, &p) {
            seams.push(Seam { path, mesh: false });
        }
    }
    let mut dims = Vec::new();
    let mut labels = Vec::new();
    if show_dims {
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a), p(b), label, off, key);
        };
        let zn = if nd([0.0, 0.0, 1.0]) > 0.0 { half_w } else { -half_w };
        mk(sec(-half_d, 0.0, zn), sec(half_d, 0.0, zn), f(d), 24.0, "d");
        mk(sec(half_d, 0.0, -half_w), sec(half_d, 0.0, half_w), f(w), 26.0, "w");
        mk([0.0, mny, 0.0], [l, mny, 0.0], f(l), 14.0, "len");
        mk([l, 0.0, 0.0], [l, h, 0.0], f(h.abs()), 30.0, "offy");
        let lp = pf(pinfl[0], pinfl[1], 0.0);
        labels.push(Note { x: r1(lp.x), y: r1(lp.y - 16.0), txt: format!("S-offset \u{b7} {}\u{b0}/arc", js_number_text((phi * 1800.0 / std::f64::consts::PI).round() / 10.0)) });
    }
    let far = w.max(d) * 0.45;
    let anchors = Anchors { a_in: pf(-far, 0.0, 0.0), a_out: pf(l + far, h, 0.0), sm: p(sec(half_d, phi, half_w)) };
    let tags = ab_tags(pf(0.0, 0.0, 0.0), pf(l, h, 0.0));
    Scene { faces, seams, dims, anchors, tags, labels, edge_labels: Vec::new(), warnings: Vec::new() }
}
