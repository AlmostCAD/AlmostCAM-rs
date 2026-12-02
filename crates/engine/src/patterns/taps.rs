//! Taps: the rectangular tap collar and the shoe tap (a round branch on a flat wall).
//!
//! Rect tap: a four-sided collar developed as one girth strip (`tap_width`,
//! `tap_depth`, three corner bends), `insertion_depth` tall, with fastening tabs
//! castellated along the edge that lands on the trunk wall (`taps.rect.*`: tab width,
//! gap, length and the margin kept clear of each corner). Shoe tap: the branch
//! cylinder unrolled (`dia`), its trunk edge the plane-cut sine curve of amplitude
//! r tan(`angle_deg`), `straight_extra` of straight pipe past the highest point of the
//! cut. The trunk's own cut-out is a marker for the parent wall and is not cut stock,
//! so neither builder returns it.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_str};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Standards, as_f64, opt_num};
use serde_json::Value;
use std::f64::consts::PI;

/// One straight run from `x0` to `x1` with whole tabs dipping to `-tab_len`, kept
/// `margin` clear of both ends.
fn castellated_run(x0: f64, x1: f64, tab_w: f64, gap: f64, margin: f64, tab_len: f64) -> Vec<(f64, f64)> {
    let usable = (x1 - x0) - 2.0 * margin;
    let period = tab_w + gap;
    let n = if period > 0.0 { (py_floordiv(usable + gap, period) as i64).max(0) } else { 0 };
    if n <= 0 || usable <= 0.0 {
        return vec![(x0, 0.0), (x1, 0.0)];
    }
    let used = n as f64 * period - gap;
    let extra = (usable - used) / 2.0;
    let mut pts = vec![(x0, 0.0)];
    let mut x = x0 + margin + extra;
    for _ in 0..n {
        if x > pts[pts.len() - 1].0 {
            pts.push((x, 0.0));
        }
        pts.extend([(x, -tab_len), (x + tab_w, -tab_len), (x + tab_w, 0.0)]);
        x += period;
    }
    if pts[pts.len() - 1].0 < x1 {
        pts.push((x1, 0.0));
    }
    pts
}

/// Python's float `//` (floor of the exact quotient, through fmod).
fn py_floordiv(vx: f64, wx: f64) -> f64 {
    let m = vx % wx;
    let mut div = (vx - m) / wx;
    if m != 0.0 && (wx < 0.0) != (m < 0.0) {
        div -= 1.0;
    }
    if div == 0.0 {
        return 0f64.copysign(vx / wx);
    }
    let fd = div.floor();
    if div - fd > 0.5 { fd + 1.0 } else { fd }
}

fn fit_num(fit: &crate::standards::Obj, key: &str) -> Option<f64> {
    fit.get(key).and_then(as_f64)
}

/// The rect tap collar.
pub fn rect_tap(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let need = "rect_tap needs fit_params.tap_width, .tap_depth and .insertion_depth";
    let tw = fit_num(&fit, "tap_width").ok_or(need)?;
    let td = fit_num(&fit, "tap_depth").ok_or(need)?;
    let ins = fit_num(&fit, "insertion_depth").ok_or(need)?;
    if tw <= 0.0 || td <= 0.0 || ins <= 0.0 {
        return Err("tap_width, tap_depth and insertion_depth must all be positive".into());
    }
    let tp = std.block("taps").get("rect").and_then(Value::as_object).cloned().unwrap_or_default();
    let missing: Vec<&str> = ["tab_width", "tab_gap", "tab_length", "corner_margin"].into_iter().filter(|k| opt_num(&tp, k).is_none()).collect();
    if !missing.is_empty() {
        return Err(format!("standards taps.rect.{} missing - set them before cutting a tap collar", missing.join(",")));
    }
    let (tab_w, gap, tab_len, margin) = (opt_num(&tp, "tab_width").unwrap_or(0.0), opt_num(&tp, "tab_gap").unwrap_or(0.0), opt_num(&tp, "tab_length").unwrap_or(0.0), opt_num(&tp, "corner_margin").unwrap_or(0.0));
    if tab_w <= 0.0 || tab_len <= 0.0 || margin < 0.0 || gap < 0.0 {
        return Err("taps.rect.* values must be positive (corner_margin may be zero)".into());
    }
    let runs = [(0.0, tw), (tw, tw + td), (tw + td, 2.0 * tw + td), (2.0 * tw + td, 2.0 * tw + 2.0 * td)];
    let girth = runs[3].1;
    let mut base: Vec<(f64, f64)> = Vec::new();
    for (x0, x1) in runs {
        let mut seg = castellated_run(x0, x1, tab_w, gap, margin, tab_len);
        if !base.is_empty() && base.last() == seg.first() {
            seg.remove(0);
        }
        base.extend(seg);
    }
    let mut pts: Vec<Pt> = base.iter().map(|&(x, y)| Pt::new(x, y)).collect();
    pts.extend([Pt::new(girth, ins), Pt::new(0.0, ins)]);
    let mut collar = Blank::new("TAP COLLAR", Path::polygon(&pts));
    collar.bend_lines = [runs[1].0, runs[2].0, runs[3].0].iter().map(|&x| Line::new(Pt::new(x, 0.0), Pt::new(x, ins))).collect();
    collar.set("piece", "TAP_COLLAR");
    collar.set_f64("tap_width", tw);
    collar.set_f64("tap_depth", td);
    collar.set_f64("insertion_depth", ins);
    collar.set_f64("girth", girth);
    let mut res = PatternResult::new("rect_tap");
    res.blanks.push(collar);
    res.notes.push(format!("Rect tap: {}\" x {}\" opening, {}\" insertion, girth {}\"", fmt_g(tw), fmt_g(td), fmt_g(ins), fmt_g(girth)));
    res.notes.push(format!("rect_tap: TRUNK HOLE is {tw:.3}\" x {td:.3}\" - a marker only, not cut stock; transfer this cut-out to the parent wall by hand"));
    res.warnings.push("EST/VERIFY — no reference cut part or handbook construction exists for a standalone rectangular tap collar; tab layout uses new standards keys taps.rect.* (never shop-measured). TRUNK HOLE is a marker blank for the parent wall cutout, not stock to cut on its own.".into());
    Ok(res)
}

/// The shoe tap's branch.
pub fn shoe_tap(item: &Item) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let need = "shoe_tap needs fit_params.dia, .angle_deg and .straight_extra";
    let dia = fit_num(&fit, "dia").ok_or(need)?;
    let angle = fit_num(&fit, "angle_deg").ok_or(need)?;
    let straight_extra = fit_num(&fit, "straight_extra").ok_or(need)?;
    if dia <= 0.0 {
        return Err("dia must be positive".into());
    }
    if !(0.0..90.0).contains(&angle) {
        return Err("angle_deg must be in [0, 90) — 90 is a graze, not a tap".into());
    }
    if straight_extra < 0.0 {
        return Err("straight_extra must be non-negative".into());
    }
    let r = dia / 2.0;
    let amp = r * angle.to_radians().tan();
    let n = ((2.0 * PI * r) / 0.05).ceil().max(64.0) as usize;
    let mut pts: Vec<Pt> = (0..=n)
        .map(|i| {
            let beta = 2.0 * PI * i as f64 / n as f64;
            Pt::new(r * beta, amp * (1.0 - beta.cos()))
        })
        .collect();
    let top_y = 2.0 * amp + straight_extra;
    let circ = pts[n].x;
    pts.extend([Pt::new(circ, top_y), Pt::new(0.0, top_y)]);
    let cos_a = angle.to_radians().cos();
    if cos_a <= 1e-12 {
        return Err("angle_deg too close to 90 - the wall hole would be unbounded".into());
    }
    let semi_major = r / cos_a;
    let mut branch = Blank::new("SHOE BRANCH", Path::polygon(&pts));
    branch.set("piece", "SHOE_BRANCH");
    branch.set_f64("dia", dia);
    branch.set_f64("angle_deg", angle);
    branch.set_f64("amplitude", amp);
    branch.set_f64("girth", circ);
    let mut res = PatternResult::new("shoe_tap");
    res.blanks.push(branch);
    res.notes.push(format!("Shoe tap: {}\" dia at {}\" deg off the wall normal, miter amplitude {amp:.4}\"", fmt_g(dia), fmt_g(angle)));
    res.notes.push(format!(
        "shoe_tap: TRUNK HOLE (SHOE) is {:.3}\" x {:.3}\" - a marker only, not cut stock; transfer this cut-out to the parent wall by hand",
        2.0 * semi_major,
        2.0 * r
    ));
    res.warnings.push("VERIFY — no reference cut part for a shoe tap and no handbook coverage either; the miter/ellipse geometry itself reuses the handbook-confirmed tangent-form gore cut math, so the SHAPE is solid — the connector/allowance treatment at the branch's top edge is NOT modeled (raw/plain edge only). First-article before a production run.".into());
    Ok(res)
}

fn tap_output(item: &Item, res: Result<PatternResult, String>, default_mark: &str) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let res = res.map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).unwrap_or(default_mark).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}

/// The rect tap as a job item.
pub fn rect_tap_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    tap_output(item, rect_tap(item, std), "TAP")
}

/// The shoe tap as a job item: on a flat wall, or on a round main (`trunk_dia`) or as a
/// boot (`patterns::round_branch::shoe_tap_round`).
pub fn shoe_tap_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let fit = fit_params(item);
    let trunk = match fit.get("trunk_dia") {
        None | Some(Value::Null) => 0.0,
        Some(Value::String(s)) if s.is_empty() => 0.0,
        Some(v) => as_f64(v).ok_or_else(|| JobError::new(format!("{name}: trunk_dia {v} is not a number")))?,
    };
    let style = fit.get("style").and_then(Value::as_str).unwrap_or("").to_lowercase();
    if trunk > 0.0 || style == "boot" {
        let mut res = crate::patterns::round_branch::shoe_tap_round(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
        let problems = res.check();
        if !problems.is_empty() {
            return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
        }
        crate::patterns::round_branch::strip_hole_markers(&mut res, "shoe_tap");
        return tap_output(item, Ok(res), "SHOE");
    }
    tap_output(item, shoe_tap(item), "SHOE")
}
