//! The boot (the classic `buildBoot3D`): the engine's mesh of the U and scoop (or strip and plate)
//! when it has answered, else a hollow placeholder of three U walls and a kinked plate; with the
//! connector words, the size words and the seam words written on the piece's own edges.

use super::ctx::{Ctx, SideSel};
use super::{Anchors, Cam, EdgeLab, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, edge_lab, f, seam_face_lab};
use crate::item::{Item, boot_str, or_num};
use crate::preview3d::{Mesh, View};
use crate::units::parse_in;

/// The boot's sizes: end A (w by d), end B (w2 by d2), the length and the straight collar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BootIn {
    pub w: f64,
    pub d: f64,
    pub len: f64,
    pub w2: f64,
    pub d2: f64,
    pub str_: f64,
}

impl BootIn {
    pub fn of(it: &Item) -> BootIn {
        let w = or_num(parse_in(it.get("w")), 8.0);
        let d = or_num(parse_in(it.get("d")), 8.0);
        let len = or_num(parse_in(it.get("len")), 6.0);
        let w2 = or_num(parse_in(if it.has("w2") { it.get("w2") } else { it.get("w") }), w);
        let d2 = or_num(parse_in(if it.has("d2") { it.get("d2") } else { it.get("d") }), d);
        let str_ = boot_str(it).min(0.0_f64.max(len - 0.01));
        BootIn { w, d, len, w2, d2, str_ }
    }
}

fn nrm_of(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3]) -> [f64; 3] {
    let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    let nrm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let nl = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
    let nl = if nl == 0.0 { 1.0 } else { nl };
    [nrm[0] / nl, nrm[1] / nl, nrm[2] / nl]
}

pub fn build(cx: &Ctx, bi: BootIn, mesh: Option<&Mesh>, view: &View, show_dims: bool) -> Scene {
    let it = cx.it;
    let BootIn { w, d, len: l, w2: w2v, d2: d2v, str_: str_v } = bi;
    let (oxv, oyv) = (0.0, (d2v - d) / 2.0);
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 340.0 / w.max(d).max(w2v).max(d2v).max(l * 0.9).max(1.0);
    let p = |x: f64, y: f64, z: f64| -> Pt {
        let x1 = x * ca + y * sa;
        let y1 = -x * sa + y * ca;
        let z1 = z * cb - y1 * sb;
        Pt { x: x1 * s, y: -z1 * s - 10.0, dd: y1 * cb + z * sb }
    };
    let nd = |nx: f64, ny: f64, nz: f64| (-nx * sa + ny * ca) * cb + nz * sb;
    let shade = |n: [f64; 3]| cam.shade_z_up(n);
    let (hl, hw, hh, hw2, hh2) = (l / 2.0, w / 2.0, d / 2.0, w2v / 2.0, d2v / 2.0);
    let mut faces: Vec<(f64, SFace)> = Vec::new();
    let push_tri = |faces: &mut Vec<(f64, SFace)>, p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], n: [f64; 3]| {
        if nd(n[0], n[1], n[2]) <= 0.02 {
            return;
        }
        let qs = [p(p0[0], p0[1], p0[2]), p(p1[0], p1[1], p1[2]), p(p2[0], p2[1], p2[2])];
        let dd = (qs[0].dd + qs[1].dd + qs[2].dd) / 3.0;
        let fill = shade(n);
        faces.push((dd, SFace::new(Path::quad(&qs), &fill, Some(&fill))));
    };
    let have = mesh.filter(|m| !m.vertices.is_empty() && !m.faces.is_empty());
    if let Some(m) = have {
        // the mesh's z runs 0 to L (end A wide at 0): shifted by -L/2 to match the camera
        for (i, fc) in m.faces.iter().enumerate() {
            let sh = |k: usize| {
                let v = m.vertices[fc[k]];
                [v[0], v[1], v[2] - hl]
            };
            let (p0, p1, p2) = (sh(0), sh(1), sh(2));
            let n = m.normals.get(i).copied().unwrap_or_else(|| nrm_of(p0, p1, p2));
            push_tri(&mut faces, p0, p1, p2, n);
        }
    } else {
        // the hollow U placeholder: 3 U walls and a kinked plate; the plate runs parallel for STR
        // below the collar, then slants down to the base (STR 0: the old scoop upstand)
        let a = [[-hw, -hh, -hl], [hw, -hh, -hl], [hw, hh, -hl], [-hw, hh, -hl]];
        let b = [[oxv - hw2, oyv - hh2, hl], [oxv + hw2, oyv - hh2, hl], [oxv + hw2, oyv + hh2, hl], [oxv - hw2, oyv + hh2, hl]];
        let upstand = if str_v > 0.0 { str_v.min(l * 0.98) } else { 1.0_f64.min(0.25_f64.max(l * 0.18)) };
        let rise = (l - upstand).max(1e-6);
        let t = rise / l;
        let k0 = [a[3][0] + (b[3][0] - a[3][0]) * t, b[3][1], -hl + rise];
        let k1 = [a[2][0] + (b[2][0] - a[2][0]) * t, b[2][1], -hl + rise];
        let add_q = |faces: &mut Vec<(f64, SFace)>, q0: [f64; 3], q1: [f64; 3], q2: [f64; 3], q3: [f64; 3]| {
            let n = nrm_of(q0, q1, q2);
            push_tri(faces, q0, q1, q2, n);
            push_tri(faces, q0, q2, q3, n);
        };
        add_q(&mut faces, a[0], a[1], b[1], b[0]);
        add_q(&mut faces, a[1], a[2], b[2], b[1]);
        add_q(&mut faces, a[3], a[0], b[0], b[3]);
        add_q(&mut faces, a[2], a[3], k0, k1);
        add_q(&mut faces, k1, k0, b[3], b[2]);
    }
    // the dark hole on the visible small opening (end B); no solid cap on either end
    let quad = |c: &[[f64; 3]]| -> (Path, f64) {
        let qs: Vec<Pt> = c.iter().map(|q| p(q[0], q[1], q[2])).collect();
        let dd = qs.iter().map(|q| q.dd).sum::<f64>() / qs.len() as f64;
        (Path::quad(&qs), dd)
    };
    let z_b = hl;
    let th = w2v.min(d2v) * 0.09;
    let s_rect = |ins: f64| {
        [
            [oxv - hw2 + ins, oyv - hh2 + ins, z_b],
            [oxv + hw2 - ins, oyv - hh2 + ins, z_b],
            [oxv + hw2 - ins, oyv + hh2 - ins, z_b],
            [oxv - hw2 + ins, oyv + hh2 - ins, z_b],
        ]
    };
    if nd(0.0, 0.0, 1.0) > 0.02 {
        let (hole, hdd) = quad(&s_rect(th));
        faces.push((hdd, SFace::new(hole.clone(), "#3c4f63", Some("#3c4f63"))));
        let (rim, rdd) = quad(&s_rect(0.0));
        let c = shade([0.0, 0.0, 1.0]);
        faces.push((rdd, SFace::new(rim.plus(hole), &c, Some(&c))));
    }
    // the flange ring at the base (the wider end A) when side A is a flange
    let conn_in = it.get("connIn");
    if matches!(conn_in, "TDC" | "TDF" | "TDC/TDF") || conn_in == "Flange out" || conn_in == "Flange in" {
        let ex = 0.06 * w.max(d) + 0.9;
        let zf = -(hl + 0.3);
        let outer = [[-hw - ex, -hh - ex, zf], [hw + ex, -hh - ex, zf], [hw + ex, hh + ex, zf], [-hw - ex, hh + ex, zf]];
        let inner = [[-hw, -hh, zf], [hw, -hh, zf], [hw, hh, zf], [-hw, hh, zf]];
        let (fl, fdd) = quad(&outer);
        faces.push((fdd, SFace::new(fl.plus(quad(&inner).0), "#8ba7c4", Some("#8ba7c4"))));
    }
    faces.sort_by(|u, v| u.0.partial_cmp(&v.0).unwrap_or(std::cmp::Ordering::Equal));
    let faces: Vec<SFace> = faces.into_iter().map(|x| x.1).collect();
    let seams: Vec<Seam> = Vec::new();
    // the named corners: A* the base rectangle, B* the collar, K* the kink where the plate stops
    // running parallel (STR below the collar) and starts to slant
    let upstand2 = if str_v > 0.0 { str_v.min(l * 0.98) } else { 1.0_f64.min(0.25_f64.max(l * 0.18)) };
    let rise2 = (l - upstand2).max(1e-6);
    let (zk, yk) = (-hl + rise2, oyv + hh2);
    let (ca0, ca1, ca2, ca3) = ([-hw, -hh, -hl], [hw, -hh, -hl], [hw, hh, -hl], [-hw, hh, -hl]);
    let (cb0, cb1) = ([oxv - hw2, oyv - hh2, hl], [oxv + hw2, oyv - hh2, hl]);
    let (cb2, cb3) = ([oxv + hw2, yk, hl], [oxv - hw2, yk, hl]);
    let ck0 = [ca3[0] + (cb3[0] - ca3[0]) * (rise2 / l), yk, zk];
    let ck1 = [ca2[0] + (cb2[0] - ca2[0]) * (rise2 / l), yk, zk];
    // the plate's slant normal (y-z plane); the STR section above the kink is plumb
    let dyv = yk - hh;
    let nlv = rise2.hypot(dyv);
    let nlv = if nlv == 0.0 { 1.0 } else { nlv };
    let n_plate = [0.0, rise2 / nlv, -dyv / nlv];
    let mut dims = Vec::new();
    if show_dims {
        let sx = if nd(1.0, 0.0, 0.0) > 0.0 { 1.0 } else { -1.0 };
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a[0], a[1], a[2]), p(b[0], b[1], b[2]), label, off, key);
        };
        mk([-hw, -hh, -hl], [hw, -hh, -hl], f(w), 24.0, "w");
        mk([sx * hw, -hh, -hl], [sx * hw, hh, -hl], f(d), 26.0, "d");
        mk([sx * hw2 + oxv, oyv - hh2, hl], [sx * hw2 + oxv, oyv + hh2, hl], f(d2v), 26.0, "d2");
        mk(cb0, cb1, f(w2v), 22.0, "w2");
        mk([sx * hw, -hh, -hl], [sx * hw, -hh, hl], f(l), 30.0, "len");
        if str_v > 0.0 {
            let right = nd(1.0, 0.0, 0.0) > 0.0;
            mk(if right { ck1 } else { ck0 }, if right { cb2 } else { cb3 }, f(str_v), 22.0, "str");
        }
    }
    // the edge names and dimensions on the piece itself: each word rides along its own edge, only
    // when that edge's face is visible
    let mut edge_labels: Vec<EdgeLab> = Vec::new();
    if show_dims {
        let dp = cx.drive_pair(w, d);
        let pf: &dyn Fn(f64, f64, f64) -> Pt = &p;
        struct Side {
            n: [f64; 3],
            a: [[f64; 3]; 2],
            b: [[f64; 3]; 2],
            pair: &'static str,
            dim1: &'static str,
            dim2: &'static str,
            v1: f64,
            v2: f64,
            plate: bool,
        }
        let sides = [
            Side { n: [0.0, -1.0, 0.0], a: [ca0, ca1], b: [cb0, cb1], pair: "W", dim1: "D1", dim2: "D2", v1: w, v2: w2v, plate: false },
            Side { n: n_plate, a: [ca3, ca2], b: [cb3, cb2], pair: "W", dim1: "D1", dim2: "D2", v1: w, v2: w2v, plate: true },
            Side { n: [1.0, 0.0, 0.0], a: [ca1, ca2], b: [cb1, cb2], pair: "D", dim1: "W1", dim2: "W2", v1: d, v2: d2v, plate: false },
            Side { n: [-1.0, 0.0, 0.0], a: [ca3, ca0], b: [cb3, cb0], pair: "D", dim1: "W1", dim2: "W2", v1: d, v2: d2v, plate: false },
        ];
        // the side A badge and its connector box both sit on the base centre: slide each base word
        // to whichever third of its edge projects farther from there
        let busy = [p(0.0, 0.0, -hl), p(0.0, 0.0, 0.0)];
        let away_from_a = |e0: [f64; 3], e1: [f64; 3]| {
            let (q0, q1) = (p(e0[0], e0[1], e0[2]), p(e1[0], e1[1], e1[2]));
            let d_at = |fr: f64| busy.iter().map(|c| (q0.x + (q1.x - q0.x) * fr - c.x).hypot(q0.y + (q1.y - q0.y) * fr - c.y)).fold(f64::INFINITY, f64::min);
            if d_at(0.3) >= d_at(0.7) { 0.3 } else { 0.7 }
        };
        for sd in &sides {
            let seen = if sd.plate { nd(sd.n[0], sd.n[1], sd.n[2]) > 0.02 || nd(0.0, 1.0, 0.0) > 0.02 } else { nd(sd.n[0], sd.n[1], sd.n[2]) > 0.02 };
            if !seen {
                continue;
            }
            let ta = away_from_a(sd.a[0], sd.a[1]);
            edge_labels.extend(edge_lab(pf, sd.a[0], sd.a[1], &cx.conn_edge_text('A', sd.pair, dp), "conn", Some(22.0), Some(ta)));
            edge_labels.extend(edge_lab(pf, sd.a[0], sd.a[1], &format!("{}={}", sd.dim1, f(sd.v1)), "dim", Some(37.0), Some(ta)));
            edge_labels.extend(edge_lab(pf, sd.b[0], sd.b[1], &format!("{} {}={}", cx.conn_edge_text('B', sd.pair, dp), sd.dim2, f(sd.v2)), "conn", Some(12.0), None));
        }
        // the plate's two side edges are the seam: the slant is labelled, and the STR dimension
        // goes on the plumb section above the kink
        let seam_txt = cx.seam_edge_text();
        let gendered = cx.gendered();
        let is_pl = |s: &str| s.starts_with("PLATE") || s.starts_with("BACK") || s.starts_with("SCOOP");
        let is_u = |s: &str| s.starts_with("U-PIECE");
        let pl_txt = cx.seam_side_text(&SideSel { face: None, piece: Some(&is_pl) });
        let u_txt = cx.seam_side_text(&SideSel { face: None, piece: Some(&is_u) });
        for (ab, kk, bb, leg_n) in [(ca2, ck1, cb2, [1.0, 0.0, 0.0]), (ca3, ck0, cb3, [-1.0, 0.0, 0.0])] {
            if nd(leg_n[0], leg_n[1], leg_n[2]) <= 0.02 && nd(n_plate[0], n_plate[1], n_plate[2]) <= 0.02 && nd(0.0, 1.0, 0.0) <= 0.02 {
                continue;
            }
            let both = |out: &mut Vec<EdgeLab>, s0: [f64; 3], s1: [f64; 3], n_pl: [f64; 3]| {
                if nd(n_pl[0], n_pl[1], n_pl[2]) > 0.02 {
                    out.extend(seam_face_lab(pf, s0, s1, [-leg_n[0], 0.0, 0.0], w, pl_txt.as_deref(), None));
                }
                if nd(leg_n[0], leg_n[1], leg_n[2]) > 0.02 {
                    out.extend(seam_face_lab(pf, s0, s1, [0.0, -1.0, 0.0], d, u_txt.as_deref(), None));
                }
            };
            if gendered {
                both(&mut edge_labels, ab, kk, n_plate);
            } else {
                edge_labels.extend(edge_lab(pf, ab, kk, &seam_txt, "seam", Some(12.0), None));
            }
            if str_v > 0.0 {
                edge_labels.extend(edge_lab(pf, kk, bb, &format!("{} STR", f(str_v)), "dim", Some(13.0), None));
            } else if gendered {
                both(&mut edge_labels, kk, bb, [0.0, 1.0, 0.0]);
            } else {
                edge_labels.extend(edge_lab(pf, kk, bb, &seam_txt, "seam", Some(12.0), None));
            }
        }
        // L at the back corner: the vertical the LEN dimension rides, held low on the corner
        let sx_l = if nd(1.0, 0.0, 0.0) > 0.0 { 1.0 } else { -1.0 };
        edge_labels.extend(edge_lab(pf, [sx_l * hw, -hh, -hl], [oxv + sx_l * hw2, oyv - hh2, hl], &format!("L={}", f(l)), "dim", Some(14.0), Some(0.28)));
    }
    let far = w.max(d) * 0.45;
    let anchors = Anchors { a_in: p(0.0, 0.0, -(hl + far)), a_out: p(oxv, oyv, hl + far), sm: p(hw, hh, 0.0) };
    let tags = ab_tags(p(0.0, 0.0, -hl), p(oxv, oyv, hl));
    let warnings = have.map(|m| m.warnings.clone()).unwrap_or_default();
    Scene { faces, seams, dims, anchors, tags, labels: Vec::new(), edge_labels, warnings }
}
