//! The four-panel Pittsburgh transition / offset (`piece_construction`
//! `four_panel_pitts`): every face of the transition cut as one flat panel.
//!
//! Both connector edges carry the end's band (`ends.<end>.allow`) with the end's
//! `corner_relief` chain at each corner (flush point `cutback` in from the corner, the
//! diagonal, the wall landing on the net corner) - or a plain taper where the end has
//! no chain. Both slant edges carry the seam strip outside the net slant: the tab on one
//! opposite pair, the pocket on the other. By default the tab is on the width pair
//! (BTM / TOP) and the pocket on the depth pair; `fit_params.pocket_on` = "width" flips
//! it. Each strip end leaves its net corner strip / cos(taper) long, leaning the chain's
//! taper into the panel off the normal of a reference slant running to the far net
//! corner pushed the far end's `design_inset` past its band line.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, fit_params, fmt_g};
use crate::patterns::transition_rect::Face;
use crate::standards::{Obj, Standards, num, sub, text};
use serde_json::Value;

pub type Vec2 = (f64, f64);

pub fn unit(dx: f64, dy: f64) -> Vec2 {
    let l = dx.hypot(dy);
    (dx / l, dy / l)
}

/// A closed walk through `pts`, consecutive repeats dropped and a closing repeat popped.
pub fn pitts_path(pts: &[Pt]) -> Path {
    let mut out: Vec<Pt> = Vec::new();
    for &p in pts {
        if out.last().is_none_or(|l| p.dist(*l) > 1e-9) {
            out.push(p);
        }
    }
    if out.len() > 1 && out[0].dist(out[out.len() - 1]) < 1e-9 {
        out.pop();
    }
    let n = out.len();
    Path::new((0..n).map(|i| Line::new(out[i], out[(i + 1) % n]).into()).collect(), true)
}

/// The end's band corner chain (`corner_relief`, wall height defaulting to the band).
pub fn band_chain(end: &Obj, allow: f64) -> Option<Obj> {
    let mut d = sub(end, "corner_relief")?.clone();
    d.entry("wall_h").or_insert_with(|| crate::job::num_value(allow));
    Some(d)
}

/// From the band's outer edge down to the net corner: [flush, after the diagonal, net]
/// with a chain, else [taper foot, net]. `along` runs up the band, `inward` along the
/// band edge into the body.
pub fn band_corner(net: Pt, along: Vec2, inward: Vec2, allow: f64, chain: Option<&Obj>, taper_deg: f64, end: Option<&Obj>, kind: &str) -> Vec<Pt> {
    if let Some(d) = crate::notch_designer::band_points(end, kind, net, inward, along, allow) {
        // a shop-drawn corner, cut from the net corner out to the band edge
        let mut pts: Vec<Pt> = d.into_iter().rev().collect();
        pts.push(net);
        return pts;
    }
    if let Some(ch) = chain.filter(|c| !c.is_empty()) {
        let cb = num(ch, "cutback", 0.0);
        let dh = num(ch, "diag_h", 0.0);
        let dd = num(ch, "diag_deg", 30.0).to_radians();
        let flush = Pt::new(net.x + allow * along.0 + cb * inward.0, net.y + allow * along.1 + cb * inward.1);
        let after = Pt::new(flush.x - dh * along.0 - dh * dd.tan() * inward.0, flush.y - dh * along.1 - dh * dd.tan() * inward.1);
        return vec![flush, after, net];
    }
    let lean = allow * taper_deg.to_radians().tan();
    vec![Pt::new(net.x + allow * along.0 + lean * inward.0, net.y + allow * along.1 + lean * inward.1), net]
}

fn panel(
    f: &Face,
    strip: f64,
    a_a: f64,
    a_b: f64,
    chain_a: Option<&Obj>,
    chain_b: Option<&Obj>,
    taper_a: f64,
    taper_b: f64,
    plain: f64,
    inset_a: f64,
    inset_b: f64,
    end_a: &Obj,
    end_b: &Obj,
    kind: &str,
) -> Path {
    let (p1, p2) = (Pt::new(0.0, 0.0), Pt::new(f.wb, 0.0));
    let (q1, q2) = (Pt::new(f.skew, f.hs), Pt::new(f.skew + f.wt, f.hs));
    let (down, up, right, left) = ((0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0));
    let taper_end = |net: Pt, other: Pt, out_sign: f64, ang_deg: f64, away_y: f64, far_inset: f64| {
        let ur = unit(other.x - net.x, other.y + far_inset * away_y - net.y);
        let nr = (ur.1 * out_sign, -ur.0 * out_sign);
        let a = ang_deg.to_radians();
        let l = strip / a.cos();
        let d = (nr.0 * a.cos() + ur.0 * a.sin(), nr.1 * a.cos() + ur.1 * a.sin());
        Pt::new(net.x + l * d.0, net.y + l * d.1)
    };
    let ca1 = band_corner(p1, down, right, a_a, chain_a, plain, Some(end_a), kind);
    let ca2 = band_corner(p2, down, left, a_a, chain_a, plain, Some(end_a), kind);
    let cb1 = band_corner(q1, up, right, a_b, chain_b, plain, Some(end_b), kind);
    let cb2 = band_corner(q2, up, left, a_b, chain_b, plain, Some(end_b), kind);
    let mut pts = vec![ca1[0], ca2[0]];
    pts.extend(&ca2[1..]);
    pts.push(taper_end(p2, q2, 1.0, taper_a, 1.0, inset_b));
    pts.push(taper_end(q2, p2, -1.0, taper_b, -1.0, inset_a));
    pts.extend(cb2.iter().rev());
    pts.extend(&cb1);
    pts.push(taper_end(q1, p1, 1.0, taper_b, -1.0, inset_a));
    pts.push(taper_end(p1, q1, -1.0, taper_a, 1.0, inset_b));
    let rev: Vec<Pt> = ca1.iter().rev().copied().collect();
    pts.extend(&rev[..rev.len() - 1]);
    pitts_path(&pts)
}

/// The four panels of a four-panel Pittsburgh transition.
pub(crate) fn four_panel_pitts(item: &Item, std: &Standards, faces: &[Face], seam: &Obj, pocket: f64, tab: f64, ea: &Obj, eb: &Obj, a_a: f64, a_b: f64, dims: [f64; 7]) -> Result<PatternResult, String> {
    let [w1, d1, w2, d2, ox, oy, length] = dims;
    if a_a <= 0.0 || a_b <= 0.0 {
        return Err("four_panel_pitts needs a connector band on both ends (the corner chain lands on it)".into());
    }
    let fp = fit_params(item);
    let pocket_on = fp
        .get("pocket_on")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| item.get("pocket_on").and_then(Value::as_str).filter(|s| !s.is_empty()))
        .unwrap_or("depth")
        .to_lowercase();
    if pocket_on != "width" && pocket_on != "depth" {
        return Err("pocket_on must be 'width' or 'depth'".into());
    }
    let female: [&str; 2] = if pocket_on == "width" { ["BTM", "TOP"] } else { ["RGT", "LFT"] };
    let seam_key = crate::job::item_str(item, "seam", "pittsburgh").to_string();
    let chain_a = band_chain(ea, a_a);
    let chain_b = band_chain(eb, a_b);
    let plain = std.cam_num("taper_deg", 10.0);
    let taper_a = chain_a.as_ref().map(|c| num(c, "taper_deg", plain)).unwrap_or(plain);
    let taper_b = chain_b.as_ref().map(|c| num(c, "taper_deg", plain)).unwrap_or(plain);
    let inset_a = num(ea, "design_inset", 0.0);
    let inset_b = num(eb, "design_inset", 0.0);
    let mut res = PatternResult::new("transition_rect");
    for f in faces {
        let is_female = female.contains(&f.name);
        let strip = if is_female { pocket } else { tab };
        let raw = panel(f, strip, a_a, a_b, chain_a.as_ref(), chain_b.as_ref(), taper_a, taper_b, plain, inset_a, inset_b, ea, eb, if is_female { "female" } else { "male" });
        let rb = raw.bbox();
        let outline = raw.normalized();
        let mut b = Blank::new(f.name, outline);
        b.set("panel", f.name);
        b.set_f64("slant_height", (f.hs * 1e4).round() / 1e4);
        b.set_f64("girth", f.wb);
        b.set_f64("height", ((f.hs + a_a + a_b) * 1e4).round() / 1e4);
        b.set("seam_gender", if is_female { "female" } else { "male" });
        b.set_f64("seam_allow_each_edge", (strip * 1e4).round() / 1e4);
        let kind = crate::seam_map::role_kind(seam, if is_female { 'a' } else { 'b' }, &seam_key);
        b.set("seam_edges", Value::Array(crate::seam_map::slant_seam_edges((f.name, f.wb, f.wt, f.skew, f.hs), kind, &seam_key, strip, (0.0 - rb[0], 0.0 - rb[1]), None, None)?));
        res.blanks.push(b);
    }
    res.joints = crate::seam_map::ring_joints(&mut res.blanks, &seam_key)?;
    let kind = if (w1 - w2).abs() < 1e-9 && (d1 - d2).abs() < 1e-9 && (ox.abs() > 1e-9 || oy.abs() > 1e-9) { "Offset" } else { "Transition" };
    res.kind = kind.to_string();
    let label = text(seam, "label", "");
    res.notes.push(format!(
        "{kind}: {}x{} -> {}x{}{} over {}\" net - 4 panels: {label} tab on the {} pair, pocket on the {pocket_on} pair; band corner chain both ends, strip ends lean {} deg",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        if ox != 0.0 || oy != 0.0 { format!(", offset ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() },
        fmt_g(length),
        if pocket_on == "width" { "depth" } else { "width" },
        fmt_g(taper_a)
    ));
    res.warnings.push("four_panel_pitts is checked against real cut panels; which pair takes the pocket follows the drawing's width/depth (fit_params.pocket_on), not a size rule".into());
    res.construction = Some("four_panel_pitts".into());
    Ok(res)
}
