//! The broke-pinwheel single-axis offset: four loose panels in two classes.
//!
//! * Two BEND panels (the faces perpendicular to the offset): the straight pinwheel's
//!   panel with its flat middle long by two bend allowances (`cam.offset_pinwheel.
//!   bend_allow`), because the panel breaks twice mid-face to ramp across the offset.
//! * Two SKEW panels (the faces parallel to the offset): the offset carried in-plane as
//!   a parallelogram skew, landings held level at each end and the face slanting by the
//!   full offset between them. The girth edges carry a male tab (the end's
//!   `notch_chamfer_45`) along the slant, a V apex on the brake station at the high side,
//!   a square drop at the low side, and a raised tab (`tab_zone` wide) inside each
//!   landing. The run ends are cut net.
//!
//! `fit_params.offset_axis` "x" (default) offsets along the width: the width faces
//! skew, the depth faces bend; "y" swaps the roles.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str};
use crate::patterns::panels_cheeks::closed_lines;
use crate::patterns::pinwheel_rect::{FLANGE_ENDS, Spec, corner_merge, panel_outline, spec_of};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Standards, as_f64, num, truthy};
use serde_json::Value;

fn skew_panel_outline(face: f64, length: f64, offset: f64, s: &Spec, tz: f64) -> Result<Vec<Pt>, String> {
    let landing = s.landing;
    let t = s.chamfer;
    let lead10 = t * s.diag_deg.to_radians().tan();
    let g = face + 2.0 * landing;
    if face <= 0.0 || length <= 0.0 {
        return Err("skew panel needs positive face and length".into());
    }
    if offset <= 0.0 {
        return Err("offset must be positive (use the straight pinwheel for a straight section)".into());
    }
    let theta = offset.atan2(face);
    let p = t / theta.cos();
    let m = -offset / face;
    let phi = theta + s.diag_deg.to_radians();
    let t_lead = p / (phi.cos() - m * phi.sin());
    let (lead_dx, lead_dy) = (t_lead * phi.sin(), t_lead * phi.cos());
    let (y_tr, y_tl) = (t + length, offset + t + length);
    let (y_br, y_bl) = (t, offset + t);
    let top_net = |x: f64| y_tl + m * (x - landing);
    let bot_net = |x: f64| y_bl + m * (x - landing);
    let lean = (t / 2.0) * (theta - s.diag_deg.to_radians()).max(0.0);
    let q = Pt::new;
    Ok(vec![
        q(0.0, y_tl),
        q(landing - tz, y_tl),
        q(landing - tz + lead10, y_tl + t),
        q(landing - lead10, y_tl + t),
        q(landing, y_tl),
        q(landing + lead_dx, y_tl + lead_dy),
        q(g - landing + lean, top_net(g - landing + lean) + p),
        q(g - landing, y_tr),
        q(g - landing + lean + lead10, y_tr + t),
        q(g - landing + tz - lead10, y_tr + t),
        q(g - landing + tz, y_tr),
        q(g, y_tr),
        q(g, y_br),
        q(g - landing + tz, y_br),
        q(g - landing + tz - lead10, y_br - t),
        q(g - landing + lead10, y_br - t),
        q(g - landing, y_br),
        q(g - landing - lead_dx, y_br - lead_dy),
        q(landing - lean, bot_net(landing - lean) - p),
        q(landing, y_bl),
        q(landing - lean - lead10, y_bl - t),
        q(landing - tz + lead10, y_bl - t),
        q(landing - tz, y_bl),
        q(0.0, y_bl),
    ])
}

/// The four panels of an offset pinwheel (final outlines, no notch pass).
pub fn pinwheel_offset(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fp = fit_params(item);
    let axis = fp.get("offset_axis").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("x").to_lowercase();
    if axis != "x" && axis != "y" {
        return Err(format!("fit_params.offset_axis must be 'x' or 'y', got '{axis}'"));
    }
    if truthy(fp.get("offset_both_axes")) {
        return Err("offset pinwheel is a SINGLE-axis offset; an offset in both X and Y is not supported - zero one of them, or use an Offset with 4 panels".into());
    }
    let (mut w, mut d) = (item_num(item, "width").ok_or("width")?, item_num(item, "depth").ok_or("depth")?);
    if axis == "y" {
        (w, d) = (d, w);
    }
    let length = item_num(item, "length").ok_or("length")?;
    let offset = fp.get("offset").and_then(as_f64).unwrap_or(0.0);
    if w.min(d).min(length) <= 0.0 {
        return Err("offset pinwheel needs positive width/depth/length".into());
    }
    if offset <= 0.0 {
        return Err("fit_params.offset must be > 0".into());
    }
    let (ka, kb) = (item_str(item, "end_a", "tdf"), item_str(item, "end_b", "tdf"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    if !FLANGE_ENDS.contains(&ka) || !FLANGE_ENDS.contains(&kb) {
        return Err(format!("offset pinwheel is a TDF/TDC construction; ends '{ka}'/'{kb}' are not supported - pick TDC or TDF, or an Offset with panels + cheeks"));
    }
    let op = std.cam().get("offset_pinwheel").and_then(Value::as_object).cloned().unwrap_or_default();
    let ba = num(&op, "bend_allow", 0.4);
    let tz = num(&op, "tab_zone", 1.125);
    let spec = spec_of(std, ea);
    let allow_b = num(eb, "allow", spec.allow);
    let span = length + spec.allow + allow_b;
    let spec_b = spec_of(std, eb);
    let mut res = PatternResult::new("pinwheel_offset");
    let deep: Vec<f64> = [spec, spec_b].iter().filter(|e| matches!(corner_merge(e), Ok(Some(_)))).map(|e| e.allow).collect();
    if let Some(m) = deep.iter().cloned().reduce(f64::max) {
        res.warnings.push(format!(
            "pinwheel: at a {}\" flange the corner inset meets the corner fold notch, so the two are cut as one where they cross - no reference part has this flange; VERIFY the first article.",
            fmt_g(m)
        ));
    }
    let landing = spec.landing;
    let bend_face = d + 2.0 * ba;
    let (bend_names, skew_names) = if axis == "x" { (["BEND-D1", "BEND-D2"], ["SKEW-W1", "SKEW-W2"]) } else { (["BEND-W1", "BEND-W2"], ["SKEW-D1", "SKEW-D2"]) };
    for name in bend_names {
        let pts = panel_outline(bend_face, span, &spec, &spec_b, Some(ea), Some(eb))?;
        let girth = bend_face + 2.0 * landing;
        let mut b = Blank::new(name, closed_lines(&pts));
        b.bend_lines = vec![
            Line::new(Pt::new(landing, spec.allow), Pt::new(landing, span - allow_b)),
            Line::new(Pt::new(girth - landing, spec.allow), Pt::new(girth - landing, span - allow_b)),
            Line::new(Pt::new(0.0, spec.allow), Pt::new(girth, spec.allow)),
            Line::new(Pt::new(0.0, span - allow_b), Pt::new(girth, span - allow_b)),
        ];
        b.set("piece", "offset_pinwheel_bend");
        b.set_f64("face", d);
        b.set_f64("cut_face", (bend_face * 1e4).round() / 1e4);
        b.set_f64("bend_allow", ba);
        b.set_f64("girth", (girth * 1e4).round() / 1e4);
        b.set_f64("span", (span * 1e4).round() / 1e4);
        b.set("offset_breaks", 2);
        res.blanks.push(b);
    }
    for name in skew_names {
        let pts = skew_panel_outline(w, length, offset, &spec, tz)?;
        let g = w + 2.0 * landing;
        let mut b = Blank::new(name, closed_lines(&pts));
        b.bend_lines = vec![
            Line::new(Pt::new(landing, offset + spec.chamfer), Pt::new(landing, offset + spec.chamfer + length)),
            Line::new(Pt::new(g - landing, spec.chamfer), Pt::new(g - landing, spec.chamfer + length)),
        ];
        b.set("piece", "offset_pinwheel_skew");
        b.set_f64("face", w);
        b.set_f64("offset", offset);
        b.set_f64("girth", (g * 1e4).round() / 1e4);
        b.set_f64("run", length);
        res.blanks.push(b);
    }
    let (along, skews, bends) = if axis == "x" { ("the width", "width", "depth") } else { ("the depth", "depth", "width") };
    res.notes.push(format!(
        "Offset rect {}x{} x {}\", offset {}\" along {along} - 4-piece broke pinwheel: 2 skew panels ({skews} faces, offset in-plane) + 2 bend panels ({bends} faces, face + 2x{}\" bend allowance, two offset breaks each)",
        fmt_g(item_num(item, "width").unwrap_or(0.0)),
        fmt_g(item_num(item, "depth").unwrap_or(0.0)),
        fmt_g(length),
        fmt_g(offset),
        fmt_g(ba)
    ));
    res.warnings.push("offset pinwheel: skew-panel run ends are cut NET (no end allowance) per the reference pieces — flange formed from the neighboring panels' corner laps. VERIFY the first article's connector fit-up.".into());
    res.warnings.push("offset pinwheel: bend_allow is the shop's measured brake allowance per offset break (cam.offset_pinwheel.bend_allow) — it moves with gauge and break angle (0.40-0.48 measured across jobs); confirm against the job's gauge before cutting.".into());
    res.construction = Some("pinwheel_offset".into());
    Ok(res)
}

/// The offset pinwheel as a job item.
pub fn pinwheel_offset_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let res = pinwheel_offset(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).unwrap_or("DUCT").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
