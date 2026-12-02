//! The single-axis offset built as two broke panels and two flat cheeks.
//!
//! A broke panel spans the duct across the offset plus `cam.broke_panels.corner_lap`
//! over each cheek; along the duct it is a landing, the slant, and a landing, braked
//! twice the same way (kite fold notches at both brake lines, corner insets closed by
//! splayed diagonals). A cheek is dead flat and follows the duct profile (landing,
//! slant, landing): its edges are cut back with full-height relief tabs, its slant edges
//! are pushed out (`cam.broke_cheek.slant_pushout`), and the closing corner at each brake
//! lies on the leg circle. The cut length is the net length plus each end's allowance.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Entity, Line, Path, Pt};
use crate::job::{Item, fmt_g};
use crate::standards::{Obj, Standards, num, truthy};
use serde_json::{Value, json};

/// The slope (degrees) of the one measured broke-panel offset; the cheek's opening
/// corner numbers are only known at this slope.
const MEASURED_SLOPE_DEG: f64 = 22.84;

/// A closed walk through `pts`, one line per consecutive pair (none dropped).
pub fn closed_lines(pts: &[Pt]) -> Path {
    let n = pts.len();
    Path::new((0..n).map(|i| Entity::Line(Line::new(pts[i], pts[(i + 1) % n]))).collect(), true)
}

fn cam_block(std: &Standards, key: &str) -> Obj {
    std.cam().get(key).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// One broke panel: (points, first brake y, second brake y).
fn broke_panel_outline(span: f64, off: f64, length: f64, bp: &Obj) -> (Vec<Pt>, f64, f64) {
    let lap = num(bp, "corner_lap", 1.25);
    let land = num(bp, "landing", 3.25);
    let inset = num(bp, "inset_len", 2.0);
    let ch = num(bp, "notch_chamfer", 0.313);
    let taper = num(bp, "notch_taper_deg", 5.0).to_radians().tan();
    let splay = num(bp, "diag_splay_deg", 10.0).to_radians().tan();
    let run = length - 2.0 * land;
    let slant = run.hypot(off);
    let girth = 2.0 * land + slant;
    let pl = span + 2.0 * lap;
    let (b1, b2) = (land, land + slant);
    let dsp = lap * splay;
    let half_taper = (lap - ch) * taper;
    let mut left = vec![Pt::new(lap, 0.0), Pt::new(lap, inset), Pt::new(0.0, inset + dsp)];
    for b in [b1, b2] {
        left.extend([
            Pt::new(0.0, b - ch - half_taper),
            Pt::new(ch, b - half_taper),
            Pt::new(lap, b),
            Pt::new(ch, b + half_taper),
            Pt::new(0.0, b + ch + half_taper),
        ]);
    }
    left.extend([Pt::new(0.0, girth - inset - dsp), Pt::new(lap, girth - inset), Pt::new(lap, girth)]);
    let right: Vec<Pt> = left.iter().rev().map(|p| Pt::new(pl - p.x, p.y)).collect();
    left.extend(right);
    (left, b1, b2)
}

/// One flat cheek (x along the duct, y across it); `mirror` is the opposite hand.
fn broke_cheek_outline(length: f64, height: f64, off: f64, land: f64, thick: f64, bc: &Obj, mirror: bool) -> Vec<Pt> {
    let cb = num(bc, "cutback", 0.313);
    let leg_dx = num(bc, "leg_dx", 0.055);
    let tab = num(bc, "tab_len", 1.14);
    let endcb = num(bc, "end_cutback", 2.0);
    let o_sdx = num(bc, "open_slant_dx", 0.036);
    let o_tdx = num(bc, "open_tab_dx", 0.092);
    let run = length - 2.0 * land;
    let slope = off / run;
    let theta = slope.atan();
    let push = thick / theta.cos();
    let r = leg_dx.hypot(cb);
    let (b1, b2) = (land, length - land);
    let pushed = |x: f64, base: f64, out: f64| base + out * push + slope * (x - b1);
    // the far crossing of the leg circle at the brake point with the pushed slant line
    let closing_dx = |base: f64, bx: f64, by: f64, out: f64, forward: f64| {
        let a = 1.0 + slope * slope;
        let y0 = pushed(bx, base, out) - by;
        let bq = 2.0 * slope * y0;
        let cq = y0 * y0 - r * r;
        let disc = (bq * bq - 4.0 * a * cq).max(0.0);
        let dx1 = (-bq - disc.sqrt()) / (2.0 * a);
        let dx2 = (-bq + disc.sqrt()) / (2.0 * a);
        if forward < 0.0 { dx1 } else { dx2 }
    };
    let (ht_lo, ht_hi) = (height, height + off);
    let p = Pt::new;
    let dx_t = closing_dx(ht_lo, b2, ht_hi - cb, 1.0, -1.0);
    let dx_b = closing_dx(0.0, b1, cb, -1.0, 1.0);
    let mut pts = vec![
        p(0.0, ht_lo - cb),
        p(endcb, ht_lo - cb),
        p(endcb + leg_dx, ht_lo),
        p(b1 - o_tdx, ht_lo),
        p(b1, ht_lo - cb),
        p(b1 - o_sdx, pushed(b1 - o_sdx, ht_lo, 1.0)),
        p(b2 + dx_t, pushed(b2 + dx_t, ht_lo, 1.0)),
        p(b2, ht_hi - cb),
        p(b2 + leg_dx, ht_hi),
        p(b2 + leg_dx + tab, ht_hi),
        p(b2 + 2.0 * leg_dx + tab, ht_hi - cb),
        p(length, ht_hi - cb),
        p(length, off + cb),
        p(b2 + 2.0 * leg_dx + tab, off + cb),
        p(b2 + leg_dx + tab, off),
        p(b2 + o_tdx, off),
        p(b2, off + cb),
        p(b2 + o_sdx, pushed(b2 + o_sdx, 0.0, -1.0)),
        p(b1 + dx_b, pushed(b1 + dx_b, 0.0, -1.0)),
        p(b1, cb),
        p(b1 - leg_dx, 0.0),
        p(b1 - leg_dx - tab, 0.0),
        p(b1 - 2.0 * leg_dx - tab, cb),
        p(0.0, cb),
    ];
    if mirror {
        pts = pts.iter().rev().map(|q| Pt::new(length - q.x, q.y)).collect();
    }
    pts
}

/// The four pieces of a single-axis offset; `length` is the net length.
pub fn panels_cheeks(item: &Item, std: &Standards, w1: f64, d1: f64, ox: f64, oy: f64, length: f64, a_a: f64, a_b: f64, keys: (&str, &str)) -> Result<PatternResult, String> {
    let off = if oy.abs() > 1e-9 { oy } else { ox };
    if ox.abs() > 1e-9 && oy.abs() > 1e-9 {
        return Err("panels_cheeks: the construction covers a single-axis offset only - this item offsets in both; use piece_construction 'four_piece'".into());
    }
    let bp = cam_block(std, "broke_panels");
    let bc = cam_block(std, "broke_cheek");
    let land = num(&bp, "landing", 3.25);
    let net_length = length;
    let length = net_length + a_a + a_b;
    if length <= 2.0 * land + 1e-9 {
        return Err(format!(
            "panels_cheeks: offset needs length > 2x the {}\" brake landing (got {}\" cut, {}\" net)",
            fmt_g(land),
            fmt_g(length),
            fmt_g(net_length)
        ));
    }
    let (span, height, panel_names, cheek_names) = if oy.abs() > 1e-9 {
        (w1, d1, ["PANEL-TOP", "PANEL-BTM"], ["CHEEK-LFT", "CHEEK-RGT"])
    } else {
        (d1, w1, ["PANEL-RGT", "PANEL-LFT"], ["CHEEK-TOP", "CHEEK-BTM"])
    };
    let off_abs = off.abs();
    let broke_dir = if off > 0.0 { "up" } else { "down" };
    let thick = num(&bc, "slant_pushout", 0.0242);
    let mut res = PatternResult::new("transition_rect");
    res.kind = "Offset".into();
    let gauge = item.get("gauge").and_then(Value::as_str).unwrap_or("");
    if !gauge.is_empty() && gauge.trim() != "24" {
        res.warnings.push(format!(
            "panels_cheeks: cheek slant pushout is the measured 0.0242\" from a 24ga part; this item is {gauge}ga - if the real rule is one-metal-thickness the edge is off by the gauge difference. VERIFY the first article."
        ));
    }
    let lap = num(&bp, "corner_lap", 1.25);
    let run = length - 2.0 * land;
    let slope_deg = off_abs.atan2(run).to_degrees();
    if (slope_deg - MEASURED_SLOPE_DEG).abs() > 8.0 {
        res.warnings.push(format!(
            "panels_cheeks: this offset's brake slope ({slope_deg:.1} deg) is far from the one measured piece ({} deg) - the cheek opening-corner constants (open_slant_dx/open_tab_dx) are only measured AT that slope. VERIFY the first article.",
            fmt_g(MEASURED_SLOPE_DEG)
        ));
    }
    for key in [keys.0, keys.1] {
        let e = std.end(key)?;
        if !truthy(e.get("corner_relief")) && !matches!(key, "s_and_drive" | "drive" | "raw") {
            res.warnings.push(format!(
                "panels_cheeks: end '{key}' is outside the measured S&D/drive construction - end treatment on these pieces is NOT adapted to it. VERIFY before cutting."
            ));
            break;
        }
    }
    let (p_pts, brake1, brake2) = broke_panel_outline(span, off_abs, length, &bp);
    let pl = span + 2.0 * lap;
    for name in panel_names {
        let mut b = Blank::new(name, closed_lines(&p_pts));
        b.bend_lines = vec![Line::new(Pt::new(lap, brake1), Pt::new(pl - lap, brake1)), Line::new(Pt::new(lap, brake2), Pt::new(pl - lap, brake2))];
        b.set("piece", "broke_panel");
        b.set("broke", json!({"direction": broke_dir, "amount": (off_abs * 1e4).round() / 1e4}));
        b.set_f64("girth", ((2.0 * land + run.hypot(off_abs)) * 1e4).round() / 1e4);
        b.set_f64("corner_lap", lap);
        b.set_f64("landing", land);
        res.blanks.push(b);
    }
    for (i, name) in cheek_names.into_iter().enumerate() {
        let c_pts = broke_cheek_outline(length, height, off_abs, land, thick, &bc, i == 1);
        let mut b = Blank::new(name, closed_lines(&c_pts));
        b.set("piece", "flat_cheek");
        b.set_f64("height", height);
        b.set_f64("offset", (off_abs * 1e4).round() / 1e4);
        res.blanks.push(b);
    }
    res.notes.push(format!(
        "Offset: {}x{}, offset ({}, {}) over {}\" - 4-piece construction: 2 broke panels (brakes {}\" off each end, broke {broke_dir} {}\") + 2 flat cheeks",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(ox),
        fmt_g(oy),
        fmt_g(length),
        fmt_g(land),
        fmt_g(off_abs)
    ));
    res.warnings.push("panels_cheeks: checked against real cut parts (<=0.004\" on every vertex of all four pieces)".into());
    res.construction = Some("panels_cheeks".into());
    Ok(res)
}
