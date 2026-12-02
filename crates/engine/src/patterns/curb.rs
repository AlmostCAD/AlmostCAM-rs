//! The curb: four mitred, welded walls - base flange OUT, wall UP, top flange IN, return
//! UP - every size the item's (W x D are the wall lengths at the fold lines). A wall's
//! flat: return | top | wall | base across; the return and the top flange's free edge
//! run W - 2t (square ends), the wall W at both folds, the base flange flares 45 degrees
//! to W + 2b at its free edge; `curb.flange_allowance` is added per bent band (0 = flats at
//! nominal).
//!
//! The end-flange corner (`corner: end_flange`): no base flange, a hem at the bottom, the
//! depth walls (or the width walls, `end_flange_on`) carry an end flange at each end that
//! folds out to lap the outside of the other walls, welded; the hem's free edge and the
//! flange sides lean at `cam.taper_deg`, the top flange is clipped 45 degrees, the hem
//! corner and top clip stop `end_flange_relief` short of the fold, the flange tip
//! `end_flange_tip_cutback` inside the outline end.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::outline_check::first_defect;
use crate::patterns::curb_adapter::f_or;
use crate::patterns::gap2::rect_transitions::py_float;
use crate::pipeline::{ItemOutput, a_an, clean_edge, expand_qty, fmt_typed, py_str};
use crate::standards::{Obj, Standards, as_f64, truthy};
use serde_json::{Value, json};

fn collapse(raw: &[(f64, f64)]) -> Vec<Pt> {
    let mut pts: Vec<Pt> = Vec::new();
    for &(x, y) in raw {
        if let Some(l) = pts.last()
            && (l.x - x).abs() < 1e-9
            && (l.y - y).abs() < 1e-9
        {
            continue;
        }
        pts.push(Pt::new(x, y));
    }
    if pts.len() > 1 && (pts[0].x - pts[pts.len() - 1].x).abs() < 1e-9 && (pts[0].y - pts[pts.len() - 1].y).abs() < 1e-9 {
        pts.pop();
    }
    pts
}

/// One mitred wall's flat (the return's free edge on x = 0, centred on y = 0) and its
/// fold lines' x; a band of 0 collapses.
pub fn wall_outline(length: f64, wall: f64, base: f64, top: f64, ret: f64, allow: f64) -> (Vec<Pt>, (f64, f64, f64)) {
    let x1 = ret + if ret > 0.0 { allow } else { 0.0 };
    let x2 = x1 + top + if top > 0.0 { allow } else { 0.0 };
    let x3 = x2 + wall;
    let x4 = x3 + base + if base > 0.0 { allow } else { 0.0 };
    let hw = length / 2.0;
    let hr = hw - top;
    let hb = hw + base;
    let raw = [(0.0, -hr), (x1, -hr), (x2, -hw), (x3, -hw), (x4, -hb), (x4, hb), (x3, hw), (x2, hw), (x1, hr), (0.0, hr)];
    (collapse(&raw), (x1, x2, x3))
}

/// The plain wall of the end-flange corner: hem | wall | top across, square ends, the
/// hem's free edge set in hem x lean at each end, the top flange clipped 45 degrees.
pub fn plain_wall_outline(length: f64, hem: f64, wall: f64, top: f64, lean: f64) -> (Vec<Pt>, (f64, f64)) {
    let x1 = hem;
    let x2 = x1 + wall;
    let x3 = x2 + top;
    let hw = length / 2.0;
    let hi = if hem > 0.0 { hw - hem * lean } else { hw };
    let raw = [(0.0, -hi), (x1, -hw), (x2, -hw), (x3, -(hw - top)), (x3, hw - top), (x2, hw), (x1, hw), (0.0, hi)];
    (collapse(&raw), (x1, x2))
}

/// The flanged wall of the end-flange corner: `depth` between its two end-flange folds,
/// an end flange at each end. Returns the vertices, the fold x and the end folds' y.
pub fn end_flange_wall_outline(depth: f64, hem: f64, wall: f64, top: f64, ef: f64, relief: f64, cutback: f64, lean: f64) -> (Vec<Pt>, (f64, f64), (f64, f64)) {
    let x1 = hem;
    let x2 = x1 + wall;
    let x3 = x2 + top;
    let l = depth + 2.0 * ef;
    let h = l / 2.0;
    let yc = h - (ef - relief);
    let xl = x1 + (ef - relief) * lean;
    let xt = x2 - (ef - relief - cutback) * lean;
    let raw = [
        (xl, -(h - cutback)),
        (xl, -h),
        (x1, -yc),
        (0.0, -(yc - hem * lean)),
        (0.0, yc - hem * lean),
        (x1, yc),
        (xl, h),
        (xl, h - cutback),
        (xt, h - cutback),
        (x2, yc),
        (x3, yc - top),
        (x3, -(yc - top)),
        (x2, -yc),
        (xt, -(h - cutback)),
    ];
    (collapse(&raw), (x1, x2), (-(h - ef), h - ef))
}

fn closed(pts: &[Pt]) -> Path {
    let n = pts.len();
    Path::new((0..n).map(|i| Line::new(pts[i], pts[(i + 1) % n]).into()).collect(), true)
}

fn moved(lines: &[Line], dy: f64) -> Vec<Line> {
    lines.iter().map(|l| Line::new(Pt::new(l.a.x, l.a.y + dy), Pt::new(l.b.x, l.b.y + dy))).collect()
}

fn word(v: Option<&Value>) -> Option<String> {
    v.filter(|x| truthy(Some(x))).map(py_str)
}

/// The four walls: width x depth, fit_params `wall`, `base_flange`, `top_flange`,
/// `return`, `corner` (miter | end_flange), `hem`, `end_flange`, `end_flange_on`.
pub fn curb(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let blk = std.block("curb");
    let fit = fit_params(item);
    let (w, d) = (f_or(item.get("width"), 0.0), f_or(item.get("depth"), 0.0));
    if w <= 0.0 || d <= 0.0 {
        return Err("curb needs a positive width and depth (the wall lengths)".into());
    }
    let dflt = |k: &str, d: f64| f_or(blk.get(k), d);
    let h = f_or(fit.get("wall"), dflt("wall", 12.0));
    let b = f_or(fit.get("base_flange"), dflt("base_flange", 3.0));
    let t = f_or(fit.get("top_flange"), dflt("top_flange", 2.0));
    let r = f_or(fit.get("return"), dflt("return", 1.0));
    let corner = word(fit.get("corner")).or_else(|| word(blk.get("corner"))).unwrap_or_else(|| "miter".into()).to_lowercase();
    if corner != "miter" && corner != "end_flange" {
        return Err(format!("curb: corner {} has no construction yet (built: ('miter', 'end_flange'))", crate::patterns::face_split::py_repr(&Value::String(corner))));
    }
    let hem = f_or(fit.get("hem"), if corner == "end_flange" { dflt("hem", 0.0) } else { 0.0 });
    if h <= 0.0 {
        return Err("curb: the wall must be positive".into());
    }
    if b.min(t).min(r).min(hem) < 0.0 {
        return Err("curb: flanges cannot be negative".into());
    }
    if r > 0.0 && t <= 0.0 {
        return Err("curb: a return needs a top flange to stand on".into());
    }
    if 2.0 * t >= w.min(d) {
        return Err(format!("curb: top flange {} x 2 closes the {} x {} opening", fmt_g(t), fmt_g(w), fmt_g(d)));
    }
    let fa = dflt("flange_allowance", 0.0);
    if corner == "end_flange" {
        return curb_end_flange(std, blk, &fit, (w, d, h, t, hem, b, r, fa));
    }
    if hem > 0.0 {
        return Err("curb: a bottom hem on the mitred corner is not supported yet - use the end-flange corner for a hem".into());
    }
    let mut res = PatternResult::new("curb");
    for (name, length, axis) in [("W-WALL", w, "W"), ("D-WALL", d, "D")] {
        let (pts, (x1, x2, x3)) = wall_outline(length, h, b, t, r, fa);
        let outline = closed(&pts);
        let (hw, hr) = (length / 2.0, length / 2.0 - t);
        let mut bends = Vec::new();
        if r > 0.0 {
            bends.push(Line::new(Pt::new(x1, -hr), Pt::new(x1, hr)));
        }
        if t > 0.0 {
            bends.push(Line::new(Pt::new(x2, -hw), Pt::new(x2, hw)));
        }
        if b > 0.0 {
            bends.push(Line::new(Pt::new(x3, -hw), Pt::new(x3, hw)));
        }
        let shift = hw + b;
        for k in 1..=2 {
            let mut bl = Blank::new(format!("{name}{k}"), outline.moved(0.0, shift));
            bl.bend_lines = moved(&bends, shift);
            bl.set("side", axis);
            bl.set_f64("length", length);
            bl.set_f64("wall", h);
            bl.set_f64("base_flange", b);
            bl.set_f64("top_flange", t);
            bl.set_f64("return", r);
            bl.set("corner", corner.clone());
            bl.set_f64("flange_allowance", fa);
            bl.set("fold_x", json!([x1, x2, x3]));
            bl.set("opening", json!([w - 2.0 * t, d - 2.0 * t]));
            res.blanks.push(bl);
        }
    }
    res.notes.push(format!(
        "Curb {} x {} (wall lengths at the fold lines - ID or OD is the job's call), wall {}, base flange {} OUT, top flange {} IN, return {} UP; four walls mitred (45-deg clips at the flanges, wall ends square) and WELDED at the corners",
        fmt_g(w),
        fmt_g(d),
        fmt_g(h),
        fmt_g(b),
        fmt_g(t),
        fmt_g(r)
    ));
    res.notes.push(format!(
        "Top opening {} x {} inside the return; flat per wall {} wide{}",
        fmt_g(w - 2.0 * t),
        fmt_g(d - 2.0 * t),
        fmt_g(r + t + h + b),
        if fa != 0.0 { format!(" (+{} per bend)", fmt_g(fa)) } else { " - no bend allowance (the shop's flat)".into() }
    ));
    res.warnings.push("FIRST ARTICLE: curb is new geometry - checked against real cut parts (46 x 46 and 28.5 x 28.5, 3 / 12 / 2 / 1); verify the first cut on any other proportions or gauge before production.".into());
    if truthy(blk.get("verify")) {
        res.warnings.push("unverified shop standard: curb block".into());
    }
    Ok(res)
}

fn curb_end_flange(std: &Standards, blk: &Obj, fit: &Obj, sizes: (f64, f64, f64, f64, f64, f64, f64, f64)) -> Result<PatternResult, String> {
    let (w, d, h, t, hem, b, r, fa) = sizes;
    if b > 0.0 {
        return Err("curb: the end-flange corner does not support a base flange - it cuts a hem at the bottom (base_flange 0)".into());
    }
    if r > 0.0 {
        return Err("curb: the end-flange corner does not support a return (return 0)".into());
    }
    if t <= 0.0 {
        return Err("curb: the end-flange corner needs a top flange (1)".into());
    }
    let relief = f_or(blk.get("end_flange_relief"), 0.125);
    let cutback = f_or(blk.get("end_flange_tip_cutback"), 0.25);
    let efd = f_or(fit.get("end_flange"), f_or(blk.get("end_flange"), 1.125));
    let ef = efd + cutback;
    let on = word(fit.get("end_flange_on")).or_else(|| word(blk.get("end_flange_on"))).unwrap_or_else(|| "depth".into()).to_lowercase();
    if on != "depth" && on != "width" {
        return Err("curb: end_flange_on must be 'depth' or 'width'".into());
    }
    if efd <= relief {
        return Err(format!("curb: end flange {} is shorter than its bend relief {}", fmt_g(efd), fmt_g(relief)));
    }
    if fa != 0.0 {
        return Err("curb: the end-flange corner is built with no bend allowance - curb.flange_allowance must be 0".into());
    }
    let lean = std.block("cam").get("taper_deg").and_then(as_f64).unwrap_or(10.0).to_radians().tan();
    let (plain_axis, flanged_axis) = if on == "depth" { ("W", "D") } else { ("D", "W") };
    let (plain_len, flanged_len) = if on == "depth" { (w, d) } else { (d, w) };
    let mut res = PatternResult::new("curb");
    let (pts, (x1, x2)) = plain_wall_outline(plain_len, hem, h, t, lean);
    let outline = closed(&pts);
    let hw = plain_len / 2.0;
    let mut bends = Vec::new();
    if hem > 0.0 {
        bends.push(Line::new(Pt::new(x1, -hw), Pt::new(x1, hw)));
    }
    bends.push(Line::new(Pt::new(x2, -hw), Pt::new(x2, hw)));
    let meta = |bl: &mut Blank, axis: &str, length: f64, end_flange: f64| {
        bl.set("side", axis);
        bl.set_f64("length", length);
        bl.set_f64("wall", h);
        bl.set_f64("base_flange", 0.0);
        bl.set_f64("top_flange", t);
        bl.set_f64("return", 0.0);
        bl.set_f64("hem", hem);
        bl.set("corner", "end_flange");
        bl.set_f64("end_flange", end_flange);
        bl.set_f64("flange_allowance", 0.0);
        bl.set("opening", json!([w - 2.0 * t, d - 2.0 * t]));
        bl.set("end_flange_on", on.clone());
    };
    for k in 1..=2 {
        let mut bl = Blank::new(format!("{plain_axis}-WALL{k}"), outline.moved(0.0, hw));
        bl.bend_lines = moved(&bends, hw);
        meta(&mut bl, plain_axis, plain_len, 0.0);
        bl.set("fold_x", json!([x1, x2]));
        res.blanks.push(bl);
    }
    let (pts, (x1, x2), (ya, yb)) = end_flange_wall_outline(flanged_len, hem, h, t, ef, relief, cutback, lean);
    let outline = closed(&pts);
    let hf = flanged_len / 2.0 + ef;
    let mut bends = Vec::new();
    if hem > 0.0 {
        bends.push(Line::new(Pt::new(x1, ya), Pt::new(x1, yb)));
    }
    bends.push(Line::new(Pt::new(x2, ya), Pt::new(x2, yb)));
    bends.push(Line::new(Pt::new(x1, ya), Pt::new(x2, ya)));
    bends.push(Line::new(Pt::new(x1, yb), Pt::new(x2, yb)));
    for k in 1..=2 {
        let mut bl = Blank::new(format!("{flanged_axis}-WALL{k}"), outline.moved(0.0, hf));
        bl.bend_lines = moved(&bends, hf);
        meta(&mut bl, flanged_axis, flanged_len, ef - cutback);
        bl.set("fold_x", json!([x1, x2]));
        bl.set_f64("end_flange_fold", ef);
        bl.set("fold_y", json!([ya, yb]));
        res.blanks.push(bl);
    }
    res.notes.push(format!(
        "Curb {} x {} outside (corner: END FLANGE - the {flanged_axis} walls carry a {} end flange at each end, folded out to lap the OUTSIDE of the {plain_axis} walls, welded), wall {}, hem {} at the bottom, top flange {} IN with 45-deg clips",
        fmt_g(w),
        fmt_g(d),
        fmt_g(ef - cutback),
        fmt_g(h),
        fmt_g(hem),
        fmt_g(t)
    ));
    res.notes.push(format!(
        "Flats: {plain_axis} walls {} x {}; {flanged_axis} walls {} x {} (fold {} from each end, flange tip {} inside it) - no bend allowance (the shop's flat)",
        fmt_g(hem + h + t),
        fmt_g(plain_len),
        fmt_g(hem + h + t),
        fmt_g(flanged_len + 2.0 * ef),
        fmt_g(ef),
        fmt_g(cutback)
    ));
    res.warnings.push("FIRST ARTICLE: end-flange curb is checked against real cut parts (38 x 25 x 9, hem 0.5, top 1, flange 1.125); verify the first cut on other proportions or gauge before production.".into());
    if truthy(blk.get("verify")) {
        res.warnings.push("unverified shop standard: curb block".into());
    }
    Ok(res)
}

/// A curb whose hem or end flange is past what its walls carry: the deepest of each that
/// cuts (None when neither is the reason).
fn curb_refusal(item: &Item, std: &Standards) -> Option<String> {
    let fit = fit_params(item);
    let blk = std.block("curb");
    let name = word(item.get("name")).unwrap_or_else(|| "CURB".into());
    let mut ways: Vec<(&str, f64, f64)> = Vec::new();
    for (key, what, good) in [("hem", "hem", 0.0), ("end_flange", "end flange", blk.get("end_flange").and_then(as_f64).unwrap_or(1.125))] {
        let Some(v) = fit.get(key).and_then(py_float) else { continue };
        if v <= good {
            continue;
        }
        let clean = |x: f64| {
            let mut it = item.clone();
            let mut fp = fit.clone();
            fp.insert(key.into(), crate::job::num_value(x));
            it.insert("fit_params".into(), Value::Object(fp));
            curb(&it, std).is_ok_and(|r| !r.blanks.iter().any(|b| first_defect(&b.outline).is_some()))
        };
        if !clean(good) {
            continue;
        }
        if let Some(lim) = clean_edge(&clean, good, v)
            && lim < v
        {
            ways.push((what, v, lim));
        }
    }
    if ways.is_empty() {
        return None;
    }
    let said: Vec<String> = ways
        .iter()
        .map(|&(what, v, lim)| {
            let typed = fmt_typed(v);
            format!("{} {typed} {what} is past what the walls carry - the deepest {what} these walls cut is {}", a_an(&typed), crate::blank::shop_inches(lim))
        })
        .collect();
    Some(format!(
        "{name}: {} (the {} leans in at each end of the wall and at this depth the two leans run into each other, so the cut crosses itself)",
        said.join("; "),
        ways[0].0
    ))
}

/// The curb as a job item (an unnamed item's pieces are marked CURB).
pub fn curb_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let res = curb(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    if res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
        && let Some(msg) = curb_refusal(item, std)
    {
        return Err(JobError::new(msg));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("CURB").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
