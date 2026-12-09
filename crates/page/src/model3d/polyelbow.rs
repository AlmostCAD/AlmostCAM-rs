//! The square elbows (the classic `sqElbowProfile` and `buildPolyElbow3D`): the square throat
//! with a radius heel, and the square throat and heel elbow, drawn as the true cheek outline
//! extruded between the two cheeks.

use super::ctx::{Ctx, SideSel};
use super::{Anchors, Cam, EdgeLab, Note, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, edge_lab, r1, seam_face_lab};
use crate::catalog::Tile;
use crate::item::{Item, or_num, sq_leg_s};
use crate::preview3d::View;
use crate::units::{frac, js_parse_float, parse_in};

/// A dimension the elbow's own field controls, drawn on the feature it controls.
#[derive(Debug, Clone, PartialEq)]
pub struct DimSpec {
    pub key: &'static str,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub txt: String,
}

/// The cheek outline of a square elbow (the classic `sqElbowProfile`).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub pts: Vec<[f64; 2]>,
    /// The two edges that are the openings (A, B).
    pub opens: [usize; 2],
    pub label: String,
    pub dim_spec: Vec<DimSpec>,
    /// What the cheek develops to: the heel's and the throat's stretchout.
    pub heel_len: f64,
    pub thrt_len: f64,
    /// The radius elbow's arm and straight leg (none for the throat and heel elbow).
    pub arm: Option<f64>,
    pub leg_s: f64,
}

fn tile_has(t: &Tile, k: &str) -> bool {
    t.fields.iter().any(|f| f.0 == k)
}

/// The cheek outline of the item's square elbow, or none for any other elbow (the polar sweep
/// draws those) or when the sizes are degenerate or the engine would refuse them.
pub fn profile(it: &Item, t: &Tile) -> Option<Profile> {
    let w = or_num(parse_in(it.get("w")), 8.0);
    if t.api == "elbow_sq_throat_heel" {
        let ab = w;
        let bc = or_num(parse_in(it.get("bc")), 6.0);
        let cd = or_num(parse_in(it.get("cd")), 6.0);
        let de = or_num(parse_in(it.get("w2")), w);
        let ang_in = js_parse_float(if it.has("ang") { it.get("ang") } else { "90" }).filter(|v| !v.is_nan()).unwrap_or(90.0);
        let ang_deg = 90.0_f64.min(15.0_f64.max(or_num(ang_in, 90.0)));
        let th = ang_deg * std::f64::consts::PI / 180.0;
        let ua = [0.0, 1.0];
        let nb = [th.cos(), -th.sin()];
        let ub = [th.sin(), th.cos()];
        let add = |p: [f64; 2], k: f64, v: [f64; 2]| [p[0] + k * v[0], p[1] + k * v[1]];
        let a = [0.0, 0.0];
        let b = [ab, 0.0];
        let c = add(b, bc, ua);
        let d = add(c, cd, ub);
        let e = add(d, -de, nb);
        let ff = if (ang_deg - 90.0).abs() < 1e-9 { [0.0, bc + de] } else { add(e, -e[0] / ub[0], ub) };
        let pts = vec![a, b, c, d, e, ff];
        let ang_txt = format!("{}\u{b0}", if ang_deg % 1.0 != 0.0 { format!("{ang_deg:.1}") } else { format!("{ang_deg:.0}") });
        let (bis_x, bis_y) = (-ua[0] + ub[0], -ua[1] + ub[1]);
        let bl = bis_x.hypot(bis_y);
        let bl = if bl == 0.0 { 1.0 } else { bl };
        let ang_len = or_num(bc.min(cd).min(3.0) * 0.6, 1.5);
        let dist = |p: [f64; 2], q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
        let heel_len = dist(a, ff) + dist(ff, e);
        let thrt_len = dist(b, c) + dist(c, d);
        let ang_a = c;
        let ang_b = add(c, ang_len, [bis_x / bl, bis_y / bl]);
        return Some(Profile {
            pts,
            opens: [0, 3],
            label: format!("legs {} / {}{}", frac(bc), frac(cd), if (ang_deg - 90.0).abs() > 1e-6 { format!(" \u{b7} {ang_txt}") } else { String::new() }),
            dim_spec: vec![
                DimSpec { key: "bc", a: b, b: c, txt: frac(bc) },
                DimSpec { key: "cd", a: c, b: d, txt: frac(cd) },
                DimSpec { key: "w2", a: d, b: e, txt: frac(de) },
                DimSpec { key: "ang", a: ang_a, b: ang_b, txt: ang_txt },
            ],
            heel_len,
            thrt_len,
            arm: None,
            leg_s: 0.0,
        });
    }
    if !tile_has(t, "heelR") {
        return None;
    }
    let rh = or_num(parse_in(it.get("heelR")), w);
    let s = sq_leg_s(it, w);
    let leg = s + rh - w;
    if s <= 1e-9 && (rh - w).abs() <= 1e-9 {
        return None;
    }
    if rh <= 0.0 || leg < -1e-9 {
        return None;
    }
    let c = rh - w;
    let n = 16_usize;
    let mut pts = vec![[c, -s], [rh, -s]];
    for i in 0..=n {
        let t = std::f64::consts::PI / 2.0 * i as f64 / n as f64;
        pts.push([rh * t.cos(), rh * t.sin()]);
    }
    pts.push([-s, rh]);
    pts.push([-s, c]);
    if leg > 1e-9 {
        pts.push([c, c]);
    }
    Some(Profile {
        pts,
        opens: [0, n + 2],
        label: format!("ARM {} \u{b7} Rh {} \u{b7} straight leg {}", frac(rh + s), frac(rh), frac(s)),
        dim_spec: vec![
            DimSpec { key: "armA", a: [-s, -s], b: [rh, -s], txt: frac(rh + s) },
            DimSpec { key: "armB", a: [-s, -s], b: [-s, rh], txt: frac(rh + s) },
            DimSpec { key: "heelR", a: [0.0, 0.0], b: [rh * std::f64::consts::FRAC_1_SQRT_2, rh * std::f64::consts::FRAC_1_SQRT_2], txt: format!("R{}", frac(rh)) },
        ],
        heel_len: std::f64::consts::FRAC_PI_2 * rh + 2.0 * s,
        thrt_len: 2.0 * leg,
        arm: Some(rh + s),
        leg_s: s,
    })
}

pub fn build(cx: &Ctx, sq: &Profile, view: &View, show_dims: bool) -> Scene {
    let it = cx.it;
    let d = or_num(parse_in(it.get("d")), 8.0);
    let hd = d / 2.0;
    let pts = &sq.pts;
    let n = pts.len();
    let (mut mnx, mut mxx, mut mny, mut mxy) = (1e9_f64, -1e9_f64, 1e9_f64, -1e9_f64);
    for p in pts {
        mnx = mnx.min(p[0]);
        mxx = mxx.max(p[0]);
        mny = mny.min(p[1]);
        mxy = mxy.max(p[1]);
    }
    let (ctx, cty) = ((mnx + mxx) / 2.0, (mny + mxy) / 2.0);
    let ext = (mxx - mnx).max(mxy - mny).max(d);
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 300.0 / ext;
    // the cheek polygon (u, v) lies in the horizontal plane, the cheeks at k = +-D/2; model
    // (x, y, z) = (u, k, v): only these projectors permute
    let p0 = |x: f64, y: f64, z: f64| -> Pt {
        let x1 = x * ca + z * sa;
        let z1 = -x * sa + z * ca;
        let y1 = y * cb - z1 * sb;
        Pt { x: x1 * s, y: -y1 * s - 10.0, dd: z1 * cb + y * sb }
    };
    let p = |u: f64, v: f64, k: f64| p0(u - ctx, k, -(v - cty));
    let nd0 = |nx: f64, ny: f64, nz: f64| (-nx * sa + nz * ca) * cb + ny * sb;
    let nd = |nu: f64, nv: f64, nk: f64| nd0(nu, nk, -nv);
    let shade = |n0: [f64; 3]| cam.shade_y_up([n0[0], n0[2], -n0[1]]);
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(q[0], q[1], q[2])).collect::<Vec<_>>());
    let mut ar = 0.0;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        ar += a[0] * b[1] - b[0] * a[1];
    }
    let ccw = ar > 0.0;
    let edge_n = |i: usize| -> [f64; 3] {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        if ccw { [dy / l, -dx / l, 0.0] } else { [-dy / l, dx / l, 0.0] }
    };
    let is_open = |i: usize| sq.opens.contains(&i);
    let mut faces: Vec<SFace> = Vec::new();
    let mut ents: Vec<(f64, Path, String)> = Vec::new();
    let mut seams: Vec<Seam> = Vec::new();
    for i in 0..n {
        if is_open(i) {
            continue;
        }
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let nv = edge_n(i);
        if nd(nv[0], nv[1], nv[2]) <= 0.02 {
            continue;
        }
        let c = [[a[0], a[1], -hd], [b[0], b[1], -hd], [b[0], b[1], hd], [a[0], a[1], hd]];
        let dd = c.iter().map(|q| p(q[0], q[1], q[2]).dd).sum::<f64>() / 4.0;
        ents.push((dd, quad(&c), shade(nv)));
    }
    for z in [hd, -hd] {
        let nv = [0.0, 0.0, if z > 0.0 { 1.0 } else { -1.0 }];
        if nd(nv[0], nv[1], nv[2]) <= 0.02 {
            continue;
        }
        let c: Vec<[f64; 3]> = pts.iter().map(|q| [q[0], q[1], z]).collect();
        let dd = c.iter().map(|q| p(q[0], q[1], q[2]).dd).sum::<f64>() / c.len() as f64;
        ents.push((dd, quad(&c), shade(nv)));
    }
    ents.sort_by(|u, v| u.0.partial_cmp(&v.0).unwrap_or(std::cmp::Ordering::Equal));
    for e in ents {
        faces.push(SFace::new(e.1, &e.2, Some(&e.2)));
    }
    let thk = d.min(mxx - mnx).min(mxy - mny) * 0.09;
    for &i in &sq.opens {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let nv = edge_n(i);
        if nd(nv[0], nv[1], nv[2]) <= 0.02 {
            continue;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        let (ux, uy) = (dx / l, dy / l);
        let ring = |ins: f64| {
            [
                [a[0] + ux * ins, a[1] + uy * ins, -hd + ins],
                [b[0] - ux * ins, b[1] - uy * ins, -hd + ins],
                [b[0] - ux * ins, b[1] - uy * ins, hd - ins],
                [a[0] + ux * ins, a[1] + uy * ins, hd - ins],
            ]
        };
        faces.push(SFace::new(quad(&ring(thk)), "#3c4f63", None));
        faces.push(SFace::new(quad(&ring(0.0)).plus(quad(&ring(thk))), &shade(nv), None));
    }
    for i in 0..n {
        if is_open(i) {
            continue;
        }
        let nv = edge_n(i);
        for z in [hd, -hd] {
            let cn = [0.0, 0.0, if z > 0.0 { 1.0 } else { -1.0 }];
            if nd(nv[0], nv[1], nv[2]) <= 0.02 && nd(cn[0], cn[1], cn[2]) <= 0.02 {
                continue;
            }
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (q0, q1) = (p(a[0], a[1], z), p(b[0], b[1], z));
            seams.push(Seam { path: Path::poly(&[q0, q1]), mesh: false });
        }
    }
    let mut dims = Vec::new();
    let mut labels = Vec::new();
    let mid = |i: usize| -> [f64; 2] {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    };
    if show_dims {
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a[0], a[1], a[2]), p(b[0], b[1], b[2]), label, off, key);
        };
        let zn = if nd(0.0, 0.0, 1.0) > 0.0 { hd } else { -hd };
        let oa = sq.opens[0];
        let (a0, b0) = (pts[oa], pts[(oa + 1) % n]);
        let w_open = (b0[0] - a0[0]).hypot(b0[1] - a0[1]);
        mk([a0[0], a0[1], zn], [b0[0], b0[1], zn], frac(w_open), 24.0, "w");
        mk([a0[0], a0[1], -hd], [a0[0], a0[1], hd], frac(d), 26.0, "d");
        for ds in &sq.dim_spec {
            mk([ds.a[0], ds.a[1], zn], [ds.b[0], ds.b[1], zn], ds.txt.clone(), 30.0, ds.key);
        }
        let lm = mid(sq.opens[1]);
        let lp = p(lm[0], lm[1], 0.0);
        labels.push(Note { x: r1(lp.x + 26.0), y: r1(lp.y - 14.0), txt: sq.label.clone() });
    }
    // the edge names on the piece: the cheeks carry the opening's width edge, the heel and throat
    // wraps its depth edge, and every cheek-to-wrap corner is a seam edge
    let mut edge_labels: Vec<EdgeLab> = Vec::new();
    if show_dims {
        let dp = cx.drive_pair(or_num(parse_in(it.get("w")), 8.0), d);
        let zc: Option<f64> = if nd(0.0, 0.0, 1.0) > 0.02 {
            Some(hd)
        } else if nd(0.0, 0.0, -1.0) > 0.02 {
            Some(-hd)
        } else {
            None
        };
        let pf: &dyn Fn(f64, f64, f64) -> Pt = &p;
        for (oi, &i) in sq.opens.iter().enumerate() {
            let side = if oi == 0 { 'A' } else { 'B' };
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if let Some(zc) = zc {
                edge_labels.extend(edge_lab(pf, [a[0], a[1], zc], [b[0], b[1], zc], &cx.conn_edge_text(side, "W", dp), "conn", Some(12.0), None));
            }
            for (pt, adj) in [(a, (i + n - 1) % n), (b, (i + 1) % n)] {
                let en = edge_n(adj);
                if is_open(adj) || nd(en[0], en[1], en[2]) <= 0.02 {
                    continue;
                }
                edge_labels.extend(edge_lab(pf, [pt[0], pt[1], -hd], [pt[0], pt[1], hd], &cx.conn_edge_text(side, "D", dp), "conn", Some(12.0), None));
            }
        }
        if let Some(zc) = zc {
            let seam_txt = cx.seam_edge_text();
            let gendered = cx.gendered();
            let is_chk = |s: &str| s.starts_with("CHK");
            let is_wrap = |s: &str| s.starts_with("HEEL") || s.starts_with("THRT");
            let chk_txt = cx.seam_side_text(&SideSel { face: None, piece: Some(&is_chk) });
            let wrp_txt = cx.seam_side_text(&SideSel { face: None, piece: Some(&is_wrap) });
            let wc = or_num(parse_in(it.get("w")), 8.0);
            let mut cands: Vec<(usize, f64)> = Vec::new();
            for i in 0..n {
                if is_open(i) {
                    continue;
                }
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                let en = edge_n(i);
                if nd(en[0], en[1], en[2]) <= 0.02 && nd(0.0, 0.0, if zc > 0.0 { 1.0 } else { -1.0 }) <= 0.02 {
                    continue;
                }
                cands.push((i, (b[0] - a[0]).hypot(b[1] - a[1])));
            }
            cands.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal));
            for &(ci, _) in cands.iter().take(2) {
                let (a, b) = (pts[ci], pts[(ci + 1) % n]);
                let (pa, pb) = ([a[0], a[1], zc], [b[0], b[1], zc]);
                if !gendered {
                    edge_labels.extend(edge_lab(pf, pa, pb, &seam_txt, "seam", Some(12.0), None));
                    continue;
                }
                let nv = edge_n(ci);
                if nd(0.0, 0.0, if zc > 0.0 { 1.0 } else { -1.0 }) > 0.02 {
                    edge_labels.extend(seam_face_lab(pf, pa, pb, [-nv[0], -nv[1], 0.0], wc, chk_txt.as_deref(), None));
                }
                if nd(nv[0], nv[1], nv[2]) > 0.02 {
                    edge_labels.extend(seam_face_lab(pf, pa, pb, [0.0, 0.0, if zc > 0.0 { -1.0 } else { 1.0 }], d, wrp_txt.as_deref(), None));
                }
            }
        }
    }
    let far = (mxx - mnx).max(mxy - mny).max(d) * 0.22;
    let anch = |i: usize| {
        let (m, nv) = (mid(i), edge_n(i));
        p(m[0] + nv[0] * far, m[1] + nv[1] * far, 0.0)
    };
    let (ma, mb) = (mid(sq.opens[0]), mid(sq.opens[1]));
    let sm_i = if sq.opens.contains(&1) { 2 } else { 1 };
    let sm_m = mid(sm_i % n);
    let anchors = Anchors { a_in: anch(sq.opens[0]), a_out: anch(sq.opens[1]), sm: p(sm_m[0], sm_m[1], hd) };
    let tags = ab_tags(p(ma[0], ma[1], 0.0), p(mb[0], mb[1], 0.0));
    Scene { faces, seams, dims, anchors, tags, labels, edge_labels, warnings: Vec::new() }
}
