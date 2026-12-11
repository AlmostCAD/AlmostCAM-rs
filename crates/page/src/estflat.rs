//! The flat patterns the classic page draws for a tile the engine does not cut (the display-only
//! tiles): its own client-side estimators (`flatTap`, `flatEndCap`, `flatPanel`, `flatRoundWrap`,
//! `flatCone`, `flatGore`, `flatFish`, `flatPants`, `flatRTee`, `flatPlateTap`). They are drawn
//! as the item row's thumbnail; they are never cut. Held to the classic's own code on made-up items
//! (`tools/golden/page_estflats.py`, `tests/estflat.rs`).

use crate::catalog::{is_raw_flange, map_lock};
use crate::flat::Flat;
use crate::item::Item;
use crate::units::{js_parse_float, js_parse_int, parse_in};
use std::f64::consts::PI;

/// A field in inches, or `fallback` when it is empty or zero (the classic `parseIn(x) || fallback`).
fn inches(it: &Item, k: &str, dflt: &str, fallback: f64) -> f64 {
    let s = if it.get(k).is_empty() { dflt } else { it.get(k) };
    let v = parse_in(s);
    if v == 0.0 { fallback } else { v }
}

/// What a connector adds at its end (the classic `endAllow`).
fn end_allow(c: &str, flange_depth: &str) -> f64 {
    if is_raw_flange(c) {
        let v = parse_in(flange_depth);
        return if v == 0.0 { 1.0 } else { v };
    }
    match c {
        "Slip & Drive" | "Bar Slip" => 0.625,
        "TDC" => 1.875,
        "TDF" | "TDC/TDF" => 1.25,
        "2\" Pocket" | "Hammer Lock" => 2.0,
        "Pocket Lock" => 1.0,
        "Clinch Lock" => 2.25,
        "1/2\" Hem" => 0.5,
        "3/4\" Edge" => 0.75,
        _ => 0.0,
    }
}

fn piece(name: &str, x: f64, h: f64, pts: Vec<[f64; 2]>, bends: Vec<[f64; 4]>) -> Flat {
    Flat { name: name.to_string(), x, h, pts, holes: Vec::new(), bends, fits: true, seam_edges: Vec::new(), face: String::new(), corner: None }
}

fn rect(name: &str, x: f64, h: f64, bends: Vec<[f64; 4]>) -> Flat {
    piece(name, x, h, vec![[0.0, 0.0], [x, 0.0], [x, h], [0.0, h]], bends)
}

fn round_wrap(dia: f64, len: f64) -> Flat {
    let g = PI * dia;
    rect("", len, g, vec![[0.0, g / 2.0, len, g / 2.0]])
}

fn fish(it: &Item, len_override: Option<f64>) -> Flat {
    let dia = inches(it, "dia", "8", 8.0);
    let r = dia / 2.0;
    let big = (inches(it, "dia2", "14", 14.0) / 2.0).max(r + 0.01);
    let len = len_override.unwrap_or_else(|| inches(it, "len", "", 6.0));
    let g = 2.0 * PI * r;
    let m = 28;
    let mut pts = vec![[0.0, 0.0], [g, 0.0]];
    for i in (0..=m).rev() {
        let th = 2.0 * PI * i as f64 / m as f64;
        let drop = big - (big * big - r * r * th.sin() * th.sin()).max(0.0).sqrt();
        pts.push([g * i as f64 / m as f64, len + drop]);
    }
    piece("", g, len + (big - (big * big - r * r).max(0.0).sqrt()), pts, Vec::new())
}

/// The classic's flat estimate for the item's tile, when it has one: its pieces (the first is
/// the one the thumbnail draws). `seam` gives a lock's (pocket, tab) allowances.
pub fn estimate(it: &Item, seam: &dyn Fn(&str) -> (f64, f64)) -> Option<Vec<Flat>> {
    let t = it.tile()?;
    Some(match t.family {
        "tap" => {
            let (w, d, l) = (inches(it, "w", "", 8.0), inches(it, "d", "", 8.0), inches(it, "len", "", 6.0));
            let (p, tt) = seam(map_lock(it.get("lock")));
            let segs = [w, d, w, d];
            let g: f64 = segs.iter().sum();
            let h = p + g + tt;
            let base = 1.0;
            let e_out = end_allow(it.get("connOut"), it.get("flangeB"));
            let x = base + l + e_out;
            let mut bends = vec![[base, 0.0, base, h]];
            if e_out > 0.0 {
                bends.push([base + l, 0.0, base + l, h]);
            }
            if p > 0.0 {
                bends.push([0.0, p, x, p]);
            }
            let mut acc = p;
            for s in segs.iter().take(3) {
                acc += s;
                bends.push([0.0, acc, x, acc]);
            }
            if tt > 0.0 {
                bends.push([0.0, p + g, x, p + g]);
            }
            vec![rect("", x, h, bends)]
        }
        "endcap" => {
            let (w, d, f) = (inches(it, "w", "", 8.0), inches(it, "d", "", 8.0), 1.0);
            let pts = vec![
                [f, 0.0], [w + f, 0.0], [w + f, f], [w + 2.0 * f, f], [w + 2.0 * f, d + f], [w + f, d + f],
                [w + f, d + 2.0 * f], [f, d + 2.0 * f], [f, d + f], [0.0, d + f], [0.0, f], [f, f],
            ];
            let bends = vec![[f, f, w + f, f], [f, d + f, w + f, d + f], [f, f, f, d + f], [w + f, f, w + f, d + f]];
            vec![piece("", w + 2.0 * f, d + 2.0 * f, pts, bends)]
        }
        "panel" => vec![rect("", inches(it, "w", "", 8.0), inches(it, "d", "", 8.0), Vec::new())],
        "cone" => {
            let d1 = inches(it, "dia", "12", 12.0);
            let d2 = inches(it, "dia2", "8", 8.0);
            let (r1, r2) = (d1.max(d2) / 2.0, d1.min(d2) / 2.0);
            let l = inches(it, "len", "", 8.0);
            if r1 - r2 < 0.05 {
                return Some(vec![round_wrap(2.0 * r1, l)]);
            }
            let s = l.hypot(r1 - r2);
            let big = r1 * s / (r1 - r2);
            let small = big - s;
            let th = 2.0 * PI * r1 / big;
            let n = 40;
            let mut pts = Vec::new();
            for i in 0..=n {
                let a = -th / 2.0 + th * i as f64 / n as f64;
                pts.push([big * a.sin(), big * a.cos()]);
            }
            for i in (0..=n).rev() {
                let a = -th / 2.0 + th * i as f64 / n as f64;
                pts.push([small * a.sin(), small * a.cos()]);
            }
            let mnx = pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let mny = pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let mxx = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            let mxy = pts.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
            vec![piece("", mxx - mnx, mxy - mny, pts.iter().map(|p| [p[0] - mnx, p[1] - mny]).collect(), Vec::new())]
        }
        "gore" => {
            let dia = inches(it, "dia", "12", 12.0);
            let r = dia / 2.0;
            let ang = if it.get("angle").is_empty() { "90" } else { it.get("angle") };
            let a = js_parse_float(ang).filter(|v| !v.is_nan()).unwrap_or(90.0).clamp(0.5, 180.0) * PI / 180.0;
            let gs = if it.get("gores").is_empty() { "5" } else { it.get("gores") };
            let n = js_parse_int(gs).filter(|v| *v != 0).unwrap_or(5).max(2);
            let phi = a / (2.0 * (n - 1) as f64);
            let tt = r * phi.tan();
            let g = 2.0 * PI * r;
            let (cst, m) = (1.0, 28);
            let curve = |base: f64, sgn: f64| -> Vec<[f64; 2]> {
                (0..=m)
                    .map(|i| {
                        let th = 2.0 * PI * i as f64 / m as f64;
                        [g * i as f64 / m as f64, base + sgn * tt * (1.0 - th.cos())]
                    })
                    .collect()
            };
            let end_gore = |nm: &str| {
                let h = 2.0 * tt + cst + 1.5;
                let mut pts = curve(0.0, 1.0);
                pts.push([g, h]);
                pts.push([0.0, h]);
                piece(nm, g, h, pts, vec![[0.0, h - 1.0, g, h - 1.0]])
            };
            let mid_gore = |nm: &str| {
                let h = 4.0 * tt + cst;
                let mut pts = curve(0.0, 1.0);
                let mut bot = curve(h, -1.0);
                bot.reverse();
                pts.extend(bot);
                piece(nm, g, h, pts, Vec::new())
            };
            let mut out = vec![end_gore("GORE1")];
            for i in 2..n {
                out.push(mid_gore(&format!("GORE{i}")));
            }
            out.push(end_gore(&format!("GORE{n}")));
            out
        }
        "fish" => vec![fish(it, None)],
        "pants" => {
            let w = inches(it, "w", "", 20.0);
            let d = inches(it, "d", "", 12.0);
            let w2 = inches(it, "w2", "10", 10.0);
            let l = inches(it, "len", "", 18.0);
            let g = (w * 0.12).max(1.5);
            let tw = w.max(2.0 * w2 + g);
            let bx = (tw - w) / 2.0;
            let cheek_pts = vec![[0.0, 0.0], [w2, 0.0], [tw / 2.0, l * 0.55], [tw - w2, 0.0], [tw, 0.0], [bx + w, l], [bx, l]];
            let leg_l = (l * 0.5).hypot((tw - w2) / 2.0 - bx) + 2.0;
            vec![
                piece("CHK1", tw, l, cheek_pts.clone(), Vec::new()),
                piece("CHK2", tw, l, cheek_pts, Vec::new()),
                rect("WRP-IN", w + 2.0, d, Vec::new()),
                rect("WRP-L", leg_l, d, Vec::new()),
                rect("WRP-R", leg_l, d, Vec::new()),
            ]
        }
        "rtee" => {
            let n_br = if it.get("fit").contains("cross") || it.get("fit") == "Round cross" { 2 } else { 1 };
            // `flatRoundWrap({dia: it.dia2 || '14', len: it.len || '12'})`: its own fallbacks are 12 and 4
            let mut main = round_wrap(inches(it, "dia2", "14", 12.0), inches(it, "len", "12", 4.0));
            main.name = "MAIN".into();
            let mut out = vec![main];
            for bi in 0..n_br {
                let mut b = fish(it, Some(4.0));
                b.name = format!("BR{}", bi + 1);
                out.push(b);
            }
            out
        }
        "plate" => {
            let (w, d) = (inches(it, "w", "", 12.0), inches(it, "d", "", 12.0));
            let mut col = round_wrap(inches(it, "dia", "8", 12.0), 3.0);
            col.name = "COLLAR".into();
            vec![rect("PLATE", w, d, Vec::new()), col]
        }
        // an item no engine piece answers (the exhaust hood is never cut): the classic's
        // transition trapezoid, the bottom panel from end to end
        "trans4" => {
            let (w, d, l) = (parse_in(it.get("w")), parse_in(it.get("d")), parse_in(it.get("len")));
            let or_w = |k: &str, base: f64| if t.same_size || it.get(k).is_empty() { base } else { parse_in(it.get(k)) };
            let (w2, d2) = (or_w("w2", w), or_w("d2", d));
            let num = |k: &str| {
                let v = if it.get(k).is_empty() { 0.0 } else { parse_in(it.get(k)) };
                if v.is_finite() { v } else { 0.0 }
            };
            let (ox, oy) = (num("offx"), num("offy"));
            let (a_in, a_out) = (end_allow(it.get("connIn"), it.get("flangeA")), end_allow(it.get("connOut"), it.get("flangeB")));
            let hs = (oy - (d2 - d) / 2.0).hypot(l);
            let skew = ox - (w2 - w) / 2.0;
            let x = a_in + hs + a_out;
            let ymin = 0.0_f64.min(skew);
            let pts: Vec<[f64; 2]> = [[0.0, 0.0], [0.0, w], [x, skew + w2], [x, skew]].iter().map(|q| [q[0], q[1] - ymin]).collect();
            let h = w.max(skew + w2) - ymin;
            vec![piece("", x, h, pts, Vec::new())]
        }
        // a straight duct the engine has not answered: the classic's own blank, the pocket seam on
        // the top edge, a tab on the bottom, notched ends where a connector folds
        "straight" => {
            let (w, d, l) = (parse_in(it.get("w")), parse_in(it.get("d")), parse_in(it.get("len")));
            let (p, t) = seam(map_lock(it.get("lock")));
            let two_l = it.get("construction") != "One-piece wrap";
            let segs: Vec<f64> = if two_l { vec![d, w] } else { vec![w, d, w, d] };
            let g: f64 = segs.iter().sum();
            let h = p + g + t;
            let (e_in, e_out) = (end_allow(it.get("connIn"), it.get("flangeA")), end_allow(it.get("connOut"), it.get("flangeB")));
            let x = e_in + l + e_out;
            let y3 = p + g;
            let mut ybs = Vec::new();
            let mut acc = p;
            for s in segs.iter().take(segs.len() - 1) {
                acc += s;
                ybs.push(acc);
            }
            let (nw, ch) = (0.25, p.min(1.25));
            let ct = (if t == 0.0 { 0.2 } else { t }).min(0.5);
            // seam strips start 2" from the blank edge on a flange end
            let sb_in = if crate::catalog::is_flange(it.get("connIn")) { e_in.max(2.0) } else { e_in };
            let sb_out = if crate::catalog::is_flange(it.get("connOut")) { e_out.max(2.0) } else { e_out };
            let (p_s, p_l) = (sb_in, x - sb_out);
            let mut pts = vec![[p_s + ch, 0.0], [p_l - ch, 0.0], [p_l, p]];
            if e_out > 0.0 {
                pts.push([x, p]);
                for yb in &ybs {
                    pts.extend([[x, yb - nw], [e_in + l, *yb], [x, yb + nw]]);
                }
                pts.push([x, y3]);
                pts.push([e_in + l, y3]);
            } else {
                pts.push([e_in + l, y3]);
            }
            if t > 0.0 {
                pts.extend([[p_l, y3], [p_l - ct, h], [p_s + ct, h], [p_s, y3]]);
            }
            pts.push([e_in, y3]);
            if e_in > 0.0 {
                pts.push([0.0, y3]);
                for yb in ybs.iter().rev() {
                    pts.extend([[0.0, yb + nw], [e_in, *yb], [0.0, yb - nw]]);
                }
                pts.push([0.0, p]);
            }
            pts.extend([[e_in, p], [p_s, p]]);
            let mut bends = Vec::new();
            if e_in > 0.0 {
                bends.push([e_in, p, e_in, y3]);
            }
            if e_out > 0.0 {
                bends.push([e_in + l, p, e_in + l, y3]);
            }
            if p > 0.0 {
                bends.push([p_s, p, p_l, p]);
            }
            for yb in &ybs {
                bends.push([0.0, *yb, x, *yb]);
            }
            if t > 0.0 {
                bends.push([p_s, y3, p_l, y3]);
            }
            vec![piece("", x, h, pts, bends)]
        }
        _ => return None,
    })
}
