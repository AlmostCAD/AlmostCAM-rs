//! The plain box (the classic `build3D` after its special builders): a straight duct, a
//! transition or offset warped from the box, the flat panels and the round proxies, with the
//! connector bands, the seam lines, the dimension lines and the edge words.

use super::ctx::{Ctx, SideSel};
use super::{Anchors, Cam, EdgeLab, Note, Path, Pt, SFace, Scene, Seam, ab_tags, dim_line, edge_lab, f, r1, seam_face_lab};
use crate::catalog::Tile;
use crate::item::{eff_str_con, or_num, panel_breaks};
use crate::preview3d::View;
use crate::units::parse_in;

fn is_flange(v: &str) -> bool {
    matches!(v, "TDC" | "TDF" | "TDC/TDF")
}

/// The box's own sizes, worked out from the item and its tile as the classic does.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxIn {
    pub w: f64,
    pub d: f64,
    pub len: f64,
    pub w2: f64,
    pub d2: f64,
    pub ox: f64,
    pub oy: f64,
    /// A transition or an offset: the box is warped from end A to end B.
    pub is_t: bool,
    /// A reducer drawn as a taper.
    pub tpr: bool,
    /// A round proxy: one diameter callout.
    pub dia_gen: bool,
    pub main_dia: f64,
    pub dia2: f64,
    pub dia_key_far: bool,
    pub has_len: bool,
    pub panel_flat: bool,
}

impl BoxIn {
    pub fn of(it: &crate::item::Item, tile: Option<&Tile>) -> BoxIn {
        let g0 = tile.map_or("straight", |t| t.family);
        let flds: Vec<&str> = tile.map_or(vec!["w", "d", "len"], |t| t.fields.iter().map(|f| f.0).collect());
        let or_s = |k: &str, d: &'static str| if it.has(k) { it.get(k).to_string() } else { d.to_string() };
        let dia1 = or_num(parse_in(&or_s("dia", "12")), 12.0);
        let dia2v = or_num(parse_in(it.get("dia2")), 0.0);
        let dia_gen = matches!(g0, "rwrap" | "cone" | "gore" | "disc" | "fish" | "rtee");
        let fish_like = matches!(g0, "fish" | "rtee");
        let main_dia = if fish_like { or_num(dia2v, dia1) } else { dia1 };
        let w = if dia_gen { main_dia } else { or_num(or_num(parse_in(it.get("w")), parse_in(&or_s("dia", "12"))), 8.0) };
        let d = if dia_gen {
            main_dia
        } else if g0 == "flatpanel" {
            0.75_f64.max(0.045 * or_num(parse_in(it.get("w")), 8.0).max(or_num(parse_in(it.get("len")), 8.0)))
        } else {
            or_num(or_num(parse_in(it.get("d")), parse_in(&or_s("dia", "12"))), 8.0)
        };
        let has_len = flds.contains(&"len");
        let flat_gen = matches!(g0, "disc" | "panel" | "endcap" | "plate" | "flatpanel");
        let len_v = or_num(parse_in(it.get("len")), 4.0_f64.max(dia1));
        let len = if has_len {
            len_v
        } else if flat_gen {
            0.75_f64.max(0.06 * w.max(d))
        } else {
            len_v
        };
        // the classic `normFit`: a transition tile with a same-size offset is an Offset
        let is_t = tile.is_some_and(|t| t.family == "trans4");
        let fit_is_transition = is_t && !tile.is_some_and(|t| t.same_size);
        let tpr = !is_t && g0 == "cone" && dia2v > 0.0 && dia2v != dia1;
        let w2v = if is_t {
            if fit_is_transition { or_num(parse_in(if it.has("w2") { it.get("w2") } else { it.get("w") }), w) } else { w }
        } else if tpr {
            dia2v
        } else {
            w
        };
        let d2v = if is_t {
            if fit_is_transition { or_num(parse_in(if it.has("d2") { it.get("d2") } else { it.get("d") }), d) } else { d }
        } else if tpr {
            dia2v
        } else {
            d
        };
        let off = |k: &str| if is_t { or_num(parse_in(&or_s(k, "0")), 0.0) } else { 0.0 };
        BoxIn { w, d, len, w2: w2v, d2: d2v, ox: off("offx"), oy: off("offy"), is_t, tpr, dia_gen, main_dia, dia2: dia2v, dia_key_far: fish_like, has_len, panel_flat: g0 == "flatpanel" }
    }
}

pub fn build(cx: &Ctx, bi: &BoxIn, view: &View, show_dims: bool) -> Scene {
    let it = cx.it;
    let BoxIn { w, d, len: l, w2: w2v, d2: d2v, ox: oxv, oy: oyv, is_t, tpr, dia_gen, main_dia, dia2: dia2v, has_len, panel_flat, .. } = *bi;
    let cam = Cam::new(view);
    let Cam { ca, sa, cb, sb, .. } = cam;
    let s = view.zoom * 340.0 / w.max(d).max(w2v).max(d2v).max(l * 0.9);
    // the taper / offset warp: straight-box coordinates to the transition's shape; t = 0 at end A
    // (z = -L / 2), 1 at end B
    let tz = |x: f64, y: f64, z: f64| -> [f64; 3] {
        if !is_t && !tpr {
            return [x, y, z];
        }
        let t = 1.0_f64.min(0.0_f64.max(z / l + 0.5));
        [x * (1.0 + (w2v / w - 1.0) * t) + oxv * t, y * (1.0 + (d2v / d - 1.0) * t) + oyv * t, z]
    };
    let p = |x0: f64, y0: f64, z0: f64| -> Pt {
        let [x, y, z] = tz(x0, y0, z0);
        let x1 = x * ca + z * sa;
        let z1 = -x * sa + z * ca;
        let y1 = y * cb - z1 * sb;
        Pt { x: x1 * s, y: -y1 * s - 10.0, dd: z1 * cb + y * sb }
    };
    let nd = |nx: f64, ny: f64, nz: f64| (-nx * sa + nz * ca) * cb + ny * sb;
    let (hw, hh, hl) = (w / 2.0, d / 2.0, l / 2.0);
    let shade = |n: [f64; 3]| cam.shade_y_up(n);
    let quad = |c: &[[f64; 3]]| Path::quad(&c.iter().map(|q| p(q[0], q[1], q[2])).collect::<Vec<_>>());
    let mut faces: Vec<SFace> = Vec::new();
    struct W {
        n: [f64; 3],
        c: [[f64; 3]; 4],
        pair: &'static str,
    }
    let walls = [
        W { n: [0.0, 1.0, 0.0], c: [[-hw, hh, -hl], [hw, hh, -hl], [hw, hh, hl], [-hw, hh, hl]], pair: "W" },
        W { n: [0.0, -1.0, 0.0], c: [[-hw, -hh, -hl], [hw, -hh, -hl], [hw, -hh, hl], [-hw, -hh, hl]], pair: "W" },
        W { n: [1.0, 0.0, 0.0], c: [[hw, -hh, -hl], [hw, hh, -hl], [hw, hh, hl], [hw, -hh, hl]], pair: "D" },
        W { n: [-1.0, 0.0, 0.0], c: [[-hw, -hh, -hl], [-hw, hh, -hl], [-hw, hh, hl], [-hw, -hh, hl]], pair: "D" },
    ];
    let vis: Vec<&W> = walls.iter().filter(|f| nd(f.n[0], f.n[1], f.n[2]) > 0.02).collect();
    for f in &vis {
        faces.push(SFace::new(quad(&f.c), &shade(f.n), None));
    }
    let near_s = if nd(0.0, 0.0, 1.0) >= 0.0 { 1.0 } else { -1.0 };
    let th = w.min(d) * 0.09;
    let rect = |z: f64, ins: f64| [[-hw + ins, -hh + ins, z], [hw - ins, -hh + ins, z], [hw - ins, hh - ins, z], [-hw + ins, hh - ins, z]];
    faces.push(SFace::new(quad(&rect(near_s * hl, th)), "#3c4f63", None));
    faces.push(SFace::new(quad(&rect(near_s * hl, 0.0)).plus(quad(&rect(near_s * hl, th))), &shade([0.0, 0.0, near_s]), None));
    // the connector bands
    let drive_pair = cx.drive_pair(w, d);
    for (e, conn) in [(-1.0, it.get("connIn")), (1.0, it.get("connOut"))] {
        if is_flange(conn) {
            let ex = 0.06 * w.max(d) + 0.9;
            let zf = e * (hl + 0.3);
            let outer = [[-hw - ex, -hh - ex, zf], [hw + ex, -hh - ex, zf], [hw + ex, hh + ex, zf], [-hw - ex, hh + ex, zf]];
            faces.push(SFace::new(quad(&outer).plus(quad(&rect(zf, 0.0))), "#8ba7c4", None));
            continue;
        }
        if conn == "Ductmate" {
            let ex = 0.06 * w.max(d) + 0.7;
            let zf = e * (hl + 0.25);
            let outer = [[-hw - ex, -hh - ex, zf], [hw + ex, -hh - ex, zf], [hw + ex, hh + ex, zf], [-hw - ex, hh + ex, zf]];
            faces.push(SFace::new(quad(&outer).plus(quad(&rect(zf, 0.0))), "#9aa8b8", None));
            continue;
        }
        let bd = match conn {
            "2\" Pocket" => 2.0,
            "Pocket Lock" => 1.0,
            "Bar Slip" => 0.7,
            "Hammer Lock" => 2.0,
            "Clinch Lock" => 2.25,
            "1/2\" Hem" => 0.5,
            "3/4\" Edge" => 0.75,
            "Slip & Drive" => 0.9,
            _ => 0.0,
        };
        if bd == 0.0 {
            continue;
        }
        for f in &vis {
            let (z0, z1) = (e * hl, e * (hl - bd));
            let c: Vec<[f64; 3]> = f.c.iter().map(|q| [q[0], q[1], 0.0]).collect();
            let band = [[c[0][0], c[0][1], z0], [c[1][0], c[1][1], z0], [c[1][0], c[1][1], z1], [c[0][0], c[0][1], z1]];
            let mut fill = "#9aa1a8";
            if conn == "Slip & Drive" {
                fill = if f.pair == drive_pair { "#d9822b" } else { "#9aa1a8" };
            }
            if conn == "2\" Pocket" {
                fill = "#7d99b8";
            }
            if conn == "3/4\" Edge" {
                fill = "#b9c6d4";
            }
            faces.push(SFace::new(quad(&band), fill, None));
        }
    }
    // the seams: a flat panel has no wrap seam corners (its break marks stand instead), the
    // pinwheel none at all; a transition's corner seams are the engine's joints once it answered
    let mut seams: Vec<Seam> = Vec::new();
    let str_con = if panel_flat { None } else { Some(eff_str_con(it)) };
    let t_j = if is_t { cx.eng.joints } else { None };
    let seam_corners: Vec<[f64; 2]> = if panel_flat || str_con.as_deref() == Some("Pinwheel (4 broke panels)") {
        Vec::new()
    } else if let Some(j) = t_j {
        if j >= 4 {
            vec![[hw, hh], [-hw, hh], [-hw, -hh], [hw, -hh]]
        } else if j > 0 {
            vec![[hw, hh], [-hw, -hh]]
        } else {
            Vec::new()
        }
    } else if str_con.as_deref() == Some("One-piece wrap") {
        vec![[hw, hh]]
    } else if str_con.as_deref() == Some("4 panels (tab + pocket)") {
        vec![[hw, hh], [-hw, hh], [-hw, -hh], [hw, -hh]]
    } else {
        vec![[hw, hh], [-hw, -hh]]
    };
    let sgn = |v: f64| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 1.0 };
    for [sx, sy] in &seam_corners {
        // a corner whose two faces both turn away from the eye is behind the duct
        if nd(0.0, sgn(*sy), 0.0) <= 0.02 && nd(sgn(*sx), 0.0, 0.0) <= 0.02 {
            continue;
        }
        seams.push(Seam { path: Path::poly(&[p(*sx, *sy, -hl), p(*sx, *sy, hl)]), mesh: false });
    }
    // the standing seams of a split 4-panel face: the engine's resolved positions, each measured
    // from its panel's own left corner
    struct Stand {
        a: [f64; 3],
        b: [f64; 3],
    }
    let mut stand_lines: Vec<Stand> = Vec::new();
    let fs_e = if !panel_flat && str_con.as_deref() == Some("4 panels (tab + pocket)") { cx.eng.face_split.as_ref().and_then(|v| v.as_object()) } else { None };
    if let Some(fs) = fs_e {
        for (fk, v) in fs {
            for a in v.get("at").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|x| x.as_f64()) {
                let runs: [[f64; 4]; 2] = if fk == "width" { [[-hw + a, -hh, 0.0, -1.0], [hw - a, hh, 0.0, 1.0]] } else { [[hw, -hh + a, 1.0, 0.0], [-hw, hh - a, -1.0, 0.0]] };
                for [x, y, nx, ny] in runs {
                    if nd(nx, ny, 0.0) <= 0.02 {
                        continue;
                    }
                    stand_lines.push(Stand { a: [x, y, -hl], b: [x, y, hl] });
                    seams.push(Seam { path: Path::poly(&[p(x, y, -hl), p(x, y, hl)]), mesh: false });
                }
            }
        }
    }
    if panel_flat {
        for bx in panel_breaks(it) {
            if bx <= 0.0 || bx >= w {
                continue;
            }
            seams.push(Seam { path: Path::poly(&[p(bx - hw, hh, -hl), p(bx - hw, hh, hl)]), mesh: false });
        }
    }
    // the dimension lines
    let mut dims = Vec::new();
    if show_dims {
        let sx = if nd(1.0, 0.0, 0.0) > 0.0 { 1.0 } else { -1.0 };
        let mut mk = |a: [f64; 3], b: [f64; 3], label: String, off: f64, key: &str| {
            dim_line(&mut dims, p(a[0], a[1], a[2]), p(b[0], b[1], b[2]), label, off, key);
        };
        if dia_gen {
            // one diameter callout on the near end and the length: w and d would edit fields these
            // fittings do not expose
            let near_dia = if tpr && near_s > 0.0 { dia2v } else { main_dia };
            let dkey = if (tpr && near_s > 0.0) || bi.dia_key_far { "dia2" } else { "dia" };
            mk([-hw, -hh, near_s * hl], [hw, -hh, near_s * hl], f(near_dia), 24.0, dkey);
            if has_len {
                mk([sx * hw, -hh, -hl], [sx * hw, -hh, hl], f(l), 30.0, "len");
            }
        } else {
            let (w_near, d_near) = if near_s > 0.0 { (w2v, d2v) } else { (w, d) };
            mk([-hw, -hh, near_s * hl], [hw, -hh, near_s * hl], f(w_near), 24.0, "w");
            // a flat panel's y axis is sheet thickness, not an item field
            if !panel_flat {
                mk([sx * hw, -hh, near_s * hl], [sx * hw, hh, near_s * hl], f(d_near), 26.0, "d");
            }
            if has_len {
                mk([sx * hw, -hh, -hl], [sx * hw, -hh, hl], f(l), 30.0, "len");
            }
            if is_t && near_s < 0.0 && (w2v != w || d2v != d) {
                mk([-hw, hh, hl], [hw, hh, hl], format!("{} \u{d7} {}", f(w2v), f(d2v)), 20.0, "w2");
            }
        }
    }
    // the edge names on the piece: connector edges take the shop's own words (SLIP / DRIVE per the
    // drive-side rule, flange words ...) and seam corners the lock name; rectangular boxes only
    let mut edge_labels: Vec<EdgeLab> = Vec::new();
    if show_dims && !dia_gen && !panel_flat {
        let pf: &dyn Fn(f64, f64, f64) -> Pt = &p;
        for f in &vis {
            edge_labels.extend(edge_lab(pf, f.c[0], f.c[1], &cx.conn_edge_text('A', f.pair, drive_pair), "conn", Some(12.0), None));
            edge_labels.extend(edge_lab(pf, f.c[3], f.c[2], &cx.conn_edge_text('B', f.pair, drive_pair), "conn", Some(12.0), None));
        }
        let seam_txt = cx.seam_edge_text();
        let w_txt = cx.seam_side_text(&SideSel { face: Some("width"), piece: None });
        let d_txt = cx.seam_side_text(&SideSel { face: Some("depth"), piece: None });
        let gendered = cx.gendered() && (w_txt.is_some() || d_txt.is_some());
        let mut seam_mid: Vec<Pt> = Vec::new();
        for [sxc, syc] in &seam_corners {
            if nd(0.0, sgn(*syc), 0.0) <= 0.02 && nd(sgn(*sxc), 0.0, 0.0) <= 0.02 {
                continue;
            }
            if gendered {
                let (sxs, sys) = (sgn(*sxc), sgn(*syc));
                let (a, b) = ([*sxc, *syc, -hl], [*sxc, *syc, hl]);
                if nd(0.0, sys, 0.0) > 0.02 {
                    edge_labels.extend(seam_face_lab(pf, a, b, [-sxs, 0.0, 0.0], w, w_txt.as_deref(), None));
                }
                if nd(sxs, 0.0, 0.0) > 0.02 {
                    edge_labels.extend(seam_face_lab(pf, a, b, [0.0, -sys, 0.0], d, d_txt.as_deref(), None));
                }
                continue;
            }
            // two corners that project onto one edge get one word, not two stacked
            let m = p(*sxc, *syc, 0.0);
            if seam_mid.iter().any(|q| (q.x - m.x).hypot(q.y - m.y) < 28.0) {
                continue;
            }
            seam_mid.push(m);
            edge_labels.extend(edge_lab(pf, [*sxc, *syc, -hl], [*sxc, *syc, hl], &seam_txt, "seam", Some(12.0), None));
        }
        if let Some(st) = cx.standing_text() {
            for l in &stand_lines {
                edge_labels.extend(edge_lab(pf, l.a, l.b, &st, "seam", Some(12.0), None));
            }
        }
    }
    let mut labels = Vec::new();
    if show_dims && dia_gen {
        let lp = p(0.0, hh, 0.0);
        labels.push(Note {
            x: r1(lp.x),
            y: r1(lp.y - 16.0),
            txt: format!("\u{f8}{}{}", f(main_dia), if tpr { format!(" \u{2192} \u{f8}{}", f(dia2v)) } else { String::new() }),
        });
    }
    let far = w.max(d) * 0.45;
    let anchors = Anchors { a_in: p(0.0, 0.0, -(hl + far)), a_out: p(0.0, 0.0, hl + far), sm: p(hw, hh, 0.0) };
    let tags = ab_tags(p(0.0, 0.0, -hl), p(0.0, 0.0, hl));
    Scene { faces, seams, dims, anchors, tags, labels, edge_labels, warnings: Vec::new() }
}
