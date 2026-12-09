//! The radius elbow swept round its throat (the classic `buildElbow3D`): the section W (the turn
//! plane) by D (cheek to cheek) turned about the throat radius, the turn in the model's
//! horizontal plane and the cheeks flat at the top and bottom.

use super::ctx::{Ctx, SideSel};
use super::walk::{Wall, corner_path, wall_faces};
use super::{Anchors, Cam, EdgeLab, Note, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, edge_lab, f, r1, seam_face_lab};
use crate::item::{js_number_text, or_num};
use crate::preview3d::View;
use crate::units::{js_parse_float, parse_in};

/// The elbow's sizes: the section, the throat radius and the turn in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElbowIn {
    pub w: f64,
    pub d: f64,
    pub throat: f64,
    pub turn: f64,
}

impl ElbowIn {
    /// The sizes off an item: a cleared throat reads 4 and a cleared angle 90, as the classic's
    /// property grid shows them; the turn is held to 0.5 to 180 degrees.
    pub fn of(it: &crate::item::Item) -> ElbowIn {
        let or_s = |k: &str, d: &'static str| if it.has(k) { it.get(k).to_string() } else { d.to_string() };
        let ang = js_parse_float(&or_s("angle", "90")).filter(|v| !v.is_nan()).unwrap_or(90.0);
        ElbowIn {
            w: or_num(parse_in(it.get("w")), 8.0),
            d: or_num(parse_in(it.get("d")), 8.0),
            throat: or_num(parse_in(&or_s("throat", "4")), 0.0).max(0.0),
            turn: 180.0_f64.min(0.5_f64.max(ang)),
        }
    }
}

/// One edge of an end ring: its two ends, the outward normal of its wall and the pair it runs along.
type RingEdge = ([f64; 3], [f64; 3], [f64; 3], &'static str);

pub fn build(cx: &Ctx, e: ElbowIn, view: &View, show_dims: bool) -> Scene {
    let ElbowIn { w, d, throat: rt, turn: th_deg } = e;
    let a0 = th_deg * std::f64::consts::PI / 180.0;
    let rh = rt + w;
    let hd = d / 2.0;
    let has_throat = rt > 0.01;
    let n = 14_usize;
    let ph: Vec<f64> = (0..=n).map(|i| a0 * i as f64 / n as f64).collect();
    let sec = |r: f64, p: f64, z: f64| [r * p.cos(), r * p.sin(), z];
    let (mut mnx, mut mxx, mut mny, mut mxy) = (1e9_f64, -1e9_f64, 1e9_f64, -1e9_f64);
    for &p in &ph {
        for r in [rt, rh] {
            let q = sec(r, p, 0.0);
            mnx = mnx.min(q[0]);
            mxx = mxx.max(q[0]);
            mny = mny.min(q[1]);
            mxy = mxy.max(q[1]);
        }
    }
    let (ctx, cty) = ((mnx + mxx) / 2.0, (mny + mxy) / 2.0);
    let ext = (mxx - mnx).max(mxy - mny).max(d);
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 300.0 / ext;
    let p0 = |x: f64, y: f64, z: f64| -> Pt {
        let x1 = x * ca + z * sa;
        let z1 = -x * sa + z * ca;
        let y1 = y * cb - z1 * sb;
        Pt { x: x1 * s, y: -y1 * s - 10.0, dd: z1 * cb + y * sb }
    };
    let pp = |u: f64, v: f64, k: f64| p0(u - ctx, k, -(v - cty));
    let p = |q: [f64; 3]| pp(q[0], q[1], q[2]);
    let pf = |u: f64, v: f64, k: f64| pp(u, v, k);
    let nd0 = |nx: f64, ny: f64, nz: f64| (-nx * sa + nz * ca) * cb + ny * sb;
    let nd = |n: [f64; 3]| nd0(n[0], n[2], -n[1]);
    let shade = |n0: [f64; 3]| cam.shade_y_up([n0[0], n0[2], -n0[1]]);
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(*q)).collect::<Vec<_>>());
    let heel_n = |p: f64| [p.cos(), p.sin(), 0.0];
    let throat_n = |p: f64| [-p.cos(), -p.sin(), 0.0];
    let mut walls: Vec<Wall> = vec![
        Wall { n: Box::new(heel_n), c1: Box::new(move |p| sec(rh, p, -hd)), c2: Box::new(move |p| sec(rh, p, hd)) },
        Wall { n: Box::new(|_| [0.0, 0.0, 1.0]), c1: Box::new(move |p| sec(rt, p, hd)), c2: Box::new(move |p| sec(rh, p, hd)) },
        Wall { n: Box::new(|_| [0.0, 0.0, -1.0]), c1: Box::new(move |p| sec(rt, p, -hd)), c2: Box::new(move |p| sec(rh, p, -hd)) },
    ];
    if has_throat {
        walls.push(Wall { n: Box::new(throat_n), c1: Box::new(move |p| sec(rt, p, -hd)), c2: Box::new(move |p| sec(rt, p, hd)) });
    }
    let mut faces: Vec<SFace> = wall_faces(&walls, &ph, &nd, &p, &shade);
    // the end faces: side A at the start of the sweep, side B at its end, with the duct-wall ring
    let thk = w.min(d) * 0.09;
    let e_rect = |p: f64, ins: f64| [sec(rt + ins, p, -hd + ins), sec(rh - ins, p, -hd + ins), sec(rh - ins, p, hd - ins), sec(rt + ins, p, hd - ins)];
    let ends_def: [(f64, [f64; 3]); 2] = [(0.0, [0.0, -1.0, 0.0]), (a0, [-a0.sin(), a0.cos(), 0.0])];
    for (ep, en) in ends_def {
        if nd(en) <= 0.02 {
            continue;
        }
        faces.push(SFace::new(quad(&e_rect(ep, thk)), "#3c4f63", None));
        faces.push(SFace::new(quad(&e_rect(ep, 0.0)).plus(quad(&e_rect(ep, thk))), &shade(en), None));
    }
    // the seam arcs: the cheek-to-wrapper joints run along the corner arcs
    let mut seams: Vec<Seam> = Vec::new();
    type Corner = (f64, f64, fn(f64) -> [f64; 3]);
    let heel_f: fn(f64) -> [f64; 3] = |p| [p.cos(), p.sin(), 0.0];
    let throat_f: fn(f64) -> [f64; 3] = |p| [-p.cos(), -p.sin(), 0.0];
    let mut corner_defs: Vec<Corner> = vec![(rh, -hd, heel_f), (rh, hd, heel_f)];
    if has_throat {
        corner_defs.push((rt, -hd, throat_f));
        corner_defs.push((rt, hd, throat_f));
    }
    for &(r, z, wn) in &corner_defs {
        let cheek = [0.0, 0.0, if z > 0.0 { 1.0 } else { -1.0 }];
        if let Some(path) = corner_path(&ph, &|p| sec(r, p, z), &wn, cheek, &nd, &p) {
            seams.push(Seam { path, mesh: false });
        }
    }
    let mut dims = Vec::new();
    let mut labels = Vec::new();
    if show_dims {
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a), p(b), label, off, key);
        };
        let zn = if nd([0.0, 0.0, 1.0]) > 0.0 { hd } else { -hd };
        mk(sec(rt, 0.0, zn), sec(rh, 0.0, zn), f(w), 24.0, "w");
        mk(sec(rh, 0.0, -hd), sec(rh, 0.0, hd), f(d), 26.0, "d");
        let lp = p(sec(rt, a0 / 2.0, 0.0));
        let ocp = p(sec(0.0, 0.0, 0.0));
        let (vx, vy) = (ocp.x - lp.x, ocp.y - lp.y);
        let vl = vx.hypot(vy);
        let lx = if vl > 1.0 { lp.x + vx / vl * 34.0_f64.min(vl * 0.5 + 14.0) } else { lp.x };
        let ly = if vl > 1.0 { lp.y + vy / vl * 34.0_f64.min(vl * 0.5 + 14.0) } else { lp.y - 18.0 };
        let ang_txt = js_number_text((th_deg * 10.0).round() / 10.0);
        labels.push(Note { x: r1(lx), y: r1(ly), txt: format!("R{} \u{b7} {}\u{b0}", f(rt), ang_txt) });
    }
    // the edge names on the piece: each end ring has two cheek edges (the radial width edges) and
    // two wrapper edges (heel and throat); the corner arcs are the cheek-to-wrapper seams
    let mut edge_labels: Vec<EdgeLab> = Vec::new();
    if show_dims {
        let dp = cx.drive_pair(w, d);
        for (ei, (ep, en)) in ends_def.iter().enumerate() {
            let side = if ei == 0 { 'A' } else { 'B' };
            let ring: [RingEdge; 4] = [
                (sec(rt, *ep, -hd), sec(rh, *ep, -hd), [0.0, 0.0, -1.0], "W"),
                (sec(rh, *ep, -hd), sec(rh, *ep, hd), heel_n(*ep), "D"),
                (sec(rh, *ep, hd), sec(rt, *ep, hd), [0.0, 0.0, 1.0], "W"),
                (sec(rt, *ep, hd), sec(rt, *ep, -hd), throat_n(*ep), "D"),
            ];
            for (ri, (a, b, rn, pair)) in ring.iter().enumerate() {
                if !has_throat && ri == 3 {
                    continue;
                }
                if nd(*rn) <= 0.02 && nd(*en) <= 0.02 {
                    continue;
                }
                edge_labels.extend(edge_lab(&pf, *a, *b, &cx.conn_edge_text(side, pair, dp), "conn", Some(12.0), None));
            }
        }
        let seam_txt = cx.seam_edge_text();
        let gendered = cx.gendered();
        let is_chk = |s: &str| s.starts_with("CHK");
        let chk_txt = cx.seam_side_text(&SideSel { face: None, piece: Some(&is_chk) });
        let mut arc_defs: Vec<Corner> = vec![(rh, hd, heel_f), (rh, -hd, heel_f)];
        if has_throat {
            arc_defs.push((rt, hd, throat_f));
            arc_defs.push((rt, -hd, throat_f));
        }
        let mut drawn = 0;
        for &(r, z, wn) in &arc_defs {
            if drawn >= 2 {
                continue;
            }
            let pm = a0 / 2.0;
            let cheek = [0.0, 0.0, if z > 0.0 { 1.0 } else { -1.0 }];
            if nd(wn(pm)) <= 0.02 && nd(cheek) <= 0.02 {
                continue;
            }
            let span = (a0 * 0.42).min(a0 / 2.0);
            if gendered {
                let heel = r == rh;
                let hlf = r * span.sin();
                let m_p = sec(r, pm, z);
                let tg = [-pm.sin(), pm.cos(), 0.0];
                let a = [m_p[0] - tg[0] * hlf, m_p[1] - tg[1] * hlf, z];
                let b = [m_p[0] + tg[0] * hlf, m_p[1] + tg[1] * hlf, z];
                let sg = if heel { -1.0 } else { 1.0 };
                let rad = [pm.cos() * sg, pm.sin() * sg, 0.0];
                let is_heel = |s: &str| s.starts_with("HEEL");
                let is_thrt = |s: &str| s.starts_with("THRT");
                let wtxt = cx.seam_side_text(&SideSel { face: None, piece: Some(if heel { &is_heel } else { &is_thrt }) });
                let mut o = 0;
                if nd(cheek) > 0.02
                    && let Some(q) = seam_face_lab(&pf, a, b, rad, w, chk_txt.as_deref(), None)
                {
                    edge_labels.push(q);
                    o += 1;
                }
                if nd(wn(pm)) > 0.02
                    && let Some(q) = seam_face_lab(&pf, a, b, [0.0, 0.0, if z > 0.0 { -1.0 } else { 1.0 }], d, wtxt.as_deref(), None)
                {
                    edge_labels.push(q);
                    o += 1;
                }
                if o > 0 {
                    drawn += 1;
                }
                continue;
            }
            if let Some(q) = edge_lab(&pf, sec(r, pm - span, z), sec(r, pm + span, z), &seam_txt, "seam", Some(12.0), None) {
                edge_labels.push(q);
                drawn += 1;
            }
        }
    }
    // the A / B anchors and badges
    let far = w.max(d) * 0.45;
    let rc = (rt + rh) / 2.0;
    let (c_a, c_b) = (sec(rc, 0.0, 0.0), sec(rc, a0, 0.0));
    let (n_a, n_b) = (ends_def[0].1, ends_def[1].1);
    let anchors = Anchors {
        a_in: pf(c_a[0] + n_a[0] * far, c_a[1] + n_a[1] * far, 0.0),
        a_out: pf(c_b[0] + n_b[0] * far, c_b[1] + n_b[1] * far, 0.0),
        sm: p(sec(rh, a0 / 2.0, hd)),
    };
    let tags = ab_tags(p(c_a), p(c_b));
    Scene { faces, seams, dims, anchors, tags, labels, edge_labels, warnings: Vec::new() }
}
