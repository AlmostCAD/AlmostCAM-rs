//! The curb adapter: four mitred, welded sides stepping a W1 x D1 opening down to a
//! W2 x D2 one - a shelf with a leg bent at each fold line (Z section by default: the
//! outer leg down over the curb, the inner leg up as the collar). The fold lines carry
//! the finished openings, so a side's mitre is a rise of (outer - inner) / 2 along its
//! length over the shelf's flat run; the shelf may rise toward the collar. The flats copy
//! the shop's practice: no bend deduction, each leg carries
//! `curb_adapter.flange_allowance`, the shelf `curb_adapter.shelf_allowance`.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt, py_hypot};
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::patterns::gap2::rect_transitions::py_float;
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{Standards, truthy};
use serde_json::{Value, json};

const DIRECTIONS: [&str; 3] = ["z", "up", "down"];

/// Python's forgiving `float(v)` with a default for missing or unreadable.
pub(crate) fn f_or(v: Option<&Value>, default: f64) -> f64 {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::String(s)) if s.is_empty() => default,
        Some(v) => py_float(v).unwrap_or(default),
    }
}

/// One side's flat: its eight vertices (the free inner edge on x = 0, centred on
/// y = 0) and the inner and outer fold lines' x.
pub fn side_outline(outer: f64, inner: f64, run: f64, band_outer: f64, band_inner: f64, flange_allow: f64, rise: f64, shelf_allow: f64) -> (Vec<Pt>, f64, f64) {
    let shelf_flat = py_hypot(run, rise) + shelf_allow;
    let x1 = band_inner + flange_allow;
    let x2 = x1 + shelf_flat;
    let x3 = x2 + band_outer + flange_allow;
    let (hi, ho) = (inner / 2.0, outer / 2.0);
    let pts = vec![Pt::new(0.0, -hi), Pt::new(x1, -hi), Pt::new(x2, -ho), Pt::new(x3, -ho), Pt::new(x3, ho), Pt::new(x2, ho), Pt::new(x1, hi), Pt::new(0.0, hi)];
    (pts, x1, x2)
}

/// The four sides: width x depth = the outer opening, fit_params `w2` x `d2` the inner,
/// `band_outer` / `band_inner`, `rise`, `direction`.
pub fn curb_adapter(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let blk = std.block("curb_adapter");
    let fit = fit_params(item);
    let (w1, d1) = (f_or(item.get("width"), 0.0), f_or(item.get("depth"), 0.0));
    let (w2, d2) = (f_or(fit.get("w2"), 0.0), f_or(fit.get("d2"), 0.0));
    if w1.min(d1).min(w2).min(d2) <= 0.0 {
        return Err("curb_adapter needs a positive outer opening (width x depth) and inner opening (fit_params w2 x d2)".into());
    }
    if w2 >= w1 || d2 >= d1 {
        return Err(format!(
            "curb_adapter: the inner opening {} x {} must be smaller than the outer {} x {} in BOTH directions (a side with no shelf run is a collar, not an adapter)",
            fmt_g(w2),
            fmt_g(d2),
            fmt_g(w1),
            fmt_g(d1)
        ));
    }
    let band_default = f_or(blk.get("band_depth"), 2.0);
    let band_o = f_or(fit.get("band_outer"), band_default);
    let band_i = f_or(fit.get("band_inner"), band_default);
    if band_o <= 0.0 || band_i <= 0.0 {
        return Err("curb_adapter: band depths must be positive".into());
    }
    let rise = f_or(fit.get("rise"), 0.0);
    if rise < 0.0 {
        return Err("curb_adapter: rise must be >= 0".into());
    }
    let word = |v: Option<&Value>| v.filter(|x| truthy(Some(x))).map(py_str);
    let direction = word(fit.get("direction")).or_else(|| word(blk.get("direction"))).unwrap_or_else(|| "z".into()).to_lowercase();
    if !DIRECTIONS.contains(&direction.as_str()) {
        return Err("curb_adapter: direction must be one of ('z', 'up', 'down')".into());
    }
    let fa = f_or(blk.get("flange_allowance"), 0.0);
    let sa = f_or(blk.get("shelf_allowance"), 0.0);
    let policy = word(blk.get("bend_policy")).unwrap_or_else(|| "copy".into());
    if policy != "copy" {
        return Err(format!(
            "curb_adapter: bend_policy {} has no construction - the only measured policy is 'copy' (the shop's flats carry no bend deduction; the flange carries curb_adapter.flange_allowance)",
            crate::patterns::face_split::py_repr(&Value::String(policy))
        ));
    }
    let run_w = (d1 - d2) / 2.0;
    let run_d = (w1 - w2) / 2.0;
    let slope = |run: f64| if rise != 0.0 { rise.atan2(run).to_degrees() } else { 0.0 };
    let (slope_w, slope_d) = (slope(run_w), slope(run_d));
    let r4 = |x: f64| crate::nest::py_round(x, 4);
    let mut res = PatternResult::new("curb_adapter");
    let mut shelf = 0.0;
    for (name, outer, inner, run, sl, axis) in [("W-SIDE", w1, w2, run_w, slope_w, "W"), ("D-SIDE", d1, d2, run_d, slope_d, "D")] {
        let (pts, x1, x2) = side_outline(outer, inner, run, band_o, band_i, fa, rise, sa);
        shelf = x2 - x1;
        let (ho, hi) = (outer / 2.0, inner / 2.0);
        let up = |p: Pt| Pt::new(p.x, p.y + ho);
        let outline = Path::new((0..8).map(|i| Line::new(up(pts[i]), up(pts[(i + 1) % 8])).into()).collect(), true);
        let bends = [Line::new(up(Pt::new(x1, -hi)), up(Pt::new(x1, hi))), Line::new(up(Pt::new(x2, -ho)), up(Pt::new(x2, ho)))];
        for k in 1..=2 {
            let mut b = Blank::new(format!("{name}{k}"), outline.clone());
            b.bend_lines = bends.to_vec();
            b.set("side", axis);
            b.set_f64("outer_length", outer);
            b.set_f64("inner_length", inner);
            b.set_f64("shelf_run", run);
            b.set_f64("shelf_flat", x2 - x1);
            b.set_f64("rise", rise);
            b.set("rise_toward", "inner");
            b.set_f64("slope_deg", r4(sl));
            b.set_f64("bend_outer_deg", r4(90.0 + sl));
            b.set_f64("bend_inner_deg", r4(90.0 - sl));
            b.set_f64("band_outer", band_o);
            b.set_f64("band_inner", band_i);
            b.set_f64("flange_allowance", fa);
            b.set_f64("shelf_allowance", sa);
            b.set("bend_policy", policy.clone());
            b.set("direction", direction.clone());
            b.set_f64("mitre_rise", (outer - inner) / 2.0);
            b.set("fold_x", json!([x1, x2]));
            res.blanks.push(b);
        }
    }
    let dirs = match direction.as_str() {
        "z" => "outer leg DOWN (skirt over the curb), inner leg UP (collar)",
        "up" => "both legs UP",
        _ => "both legs DOWN",
    };
    res.notes.push(format!(
        "Curb adapter {} x {} -> {} x {}: four mitred sides, welded at the corners; legs {} (outer) / {} (inner) bent 90 deg at the fold lines - section {}: {dirs}",
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(w2),
        fmt_g(d2),
        fmt_g(band_o),
        fmt_g(band_i),
        direction.to_uppercase()
    ));
    res.notes.push(format!(
        "Flat = copy of the shop's practice (no bend deduction): band {} + {} | shelf {shelf:.3} | band {} + {} on the D sides; the fold lines carry the finished openings (inner {}/{}, outer {}/{}) so the mitre is a rise of {}/{} along the length over the shelf's flat run",
        fmt_g(band_i),
        fmt_g(fa),
        fmt_g(band_o),
        fmt_g(fa),
        fmt_g(w2),
        fmt_g(d2),
        fmt_g(w1),
        fmt_g(d1),
        fmt_g(run_d),
        fmt_g(run_w)
    ));
    if rise != 0.0 {
        res.notes.push(format!(
            "Shelf RISES {} toward the collar (inner fold line {} above the outer; slope {slope_w:.2} deg on the W sides, {slope_d:.2} on the D sides). Legs plumb: skirt bend {:.2} / {:.2} deg, collar bend {:.2} / {:.2} deg (interior)",
            fmt_g(rise),
            fmt_g(rise),
            90.0 + slope_w,
            90.0 + slope_d,
            90.0 - slope_w,
            90.0 - slope_d
        ));
    }
    res.warnings.push("FIRST ARTICLE: curb_adapter is new geometry - checked against real cut parts (46.5 -> 23.5, 53.5 -> 46.625, 29 -> 23.5 at 14 ga); verify the first cut on any other size or gauge before production.".into());
    if truthy(blk.get("verify")) {
        res.warnings.push("unverified shop standard: curb_adapter block (band_depth, flange_allowance, shelf_allowance)".into());
    }
    let g = word(item.get("gauge")).unwrap_or_default();
    let measured = word(blk.get("flange_allowance_gauge")).unwrap_or_default();
    if !measured.is_empty() && !g.is_empty() && g != measured {
        res.warnings.push(format!(
            "curb_adapter.flange_allowance {} was measured at {measured} ga only; this item is {g} ga - the bend allowance for another thickness has not been measured (VERIFY)",
            fmt_g(fa)
        ));
    }
    Ok(res)
}

/// The curb adapter as a job item (an unnamed item's pieces are marked CURB-ADPT).
pub fn curb_adapter_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let res = curb_adapter(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("CURB-ADPT").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
