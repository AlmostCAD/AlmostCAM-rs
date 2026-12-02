//! The unbent panel: one flat piece with connector treatments on its two ends, break
//! marks across its width and optional seam strips on its side edges - the straight-duct
//! notch pass driven with zero or more girth bends.

use crate::blank::{PatternResult, shop_inches};
use crate::job::{Item, JobError, fmt_g, item_num, item_str};
use crate::notch::{EdgeTreatment, NICK_DEPTH_DEFAULT, TAPER_DEG_DEFAULT, WrapSpec, notched_outline};
use crate::outline_check::first_defect;
use crate::pipeline::{ItemOutput, end_label, expand_qty, first_clean, fmt_typed};
use crate::standards::{Standards, as_f64, num};
use serde_json::{Value, json};

/// A wrap spec straight from panel widths (no bend deduction).
pub fn wrap_from_panels(panels: &[f64], length: f64, std: &Standards, end_a: &str, end_b: &str, seams: (f64, f64), depths: (Option<f64>, Option<f64>), miters: (f64, f64), name: &str) -> Result<WrapSpec, String> {
    let ea = EdgeTreatment::from_standards(std, end_a, depths.0)?;
    let eb = EdgeTreatment::from_standards(std, end_b, depths.1)?;
    let (seam_left, seam_right) = seams;
    let girth = seam_left + panels.iter().sum::<f64>() + seam_right;
    let mut xs = Vec::new();
    let mut x = seam_left;
    for p in &panels[..panels.len() - 1] {
        x += p;
        xs.push(x);
    }
    Ok(WrapSpec {
        girth,
        height: length + ea.allow + eb.allow,
        bend_xs: xs,
        end_a: ea,
        end_b: eb,
        seam_left,
        seam_right,
        taper_deg: std.cam_num("taper_deg", TAPER_DEG_DEFAULT),
        nick_depth: std.cam_num("witness_nick_depth", NICK_DEPTH_DEFAULT),
        miter_left: miters.0,
        miter_right: miters.1,
        loose_panel: false,
        standing_left: false,
        standing_right: false,
        name: name.into(),
        meta: Default::default(),
    })
}

fn flange_depth(item: &Item, key: &str) -> Result<Option<f64>, JobError> {
    match item.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => as_f64(v).map(Some).ok_or_else(|| JobError::new(format!("flange depth {} is not a number", crate::patterns::face_split::py_repr(v)))),
    }
}

/// The unbent panel as a job item.
pub fn panel_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let nm = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("panel").to_string();
    let err = |m: String| JobError::new(format!("{nm}: {m}"));
    let fit = crate::job::fit_params(item);
    let (Some(w), Some(ln)) = (item_num(item, "width"), item_num(item, "length")) else {
        return Err(err("a panel needs width and length".into()));
    };
    if w <= 0.0 || ln <= 0.0 {
        return Err(err("panel width and length must be positive".into()));
    }
    let mut breaks = Vec::new();
    if let Some(Value::Array(raw)) = fit.get("breaks") {
        for b in raw {
            if b.is_null() || crate::pipeline::py_str(b).trim().is_empty() {
                continue;
            }
            breaks.push(as_f64(b).ok_or_else(|| err("break marks must be numbers (inches across the panel)".into()))?);
        }
    }
    breaks.sort_by(f64::total_cmp);
    for &b in &breaks {
        if !(0.01 < b && b < w - 0.01) {
            return Err(err(format!("break mark at {}\" is outside the panel (0..{})", fmt_g(b), fmt_g(w))));
        }
    }
    let panels_of = |bks: &[f64], width: f64| -> Vec<f64> {
        let mut e = vec![0.0];
        e.extend_from_slice(bks);
        e.push(width);
        e.windows(2).map(|p| p[1] - p[0]).collect()
    };
    let panels = panels_of(&breaks, w);
    if panels.iter().cloned().fold(f64::INFINITY, f64::min) <= 0.01 {
        return Err(err("break marks are too close together".into()));
    }
    let seam_key = item_str(item, "seam", "pittsburgh");
    let seam_strip = |role: &str| -> Result<f64, JobError> {
        let v = fit.get(&format!("seam_{role}")).filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "none".into());
        let v = v.trim().to_lowercase();
        if matches!(v.as_str(), "" | "none" | "0") {
            return Ok(0.0);
        }
        if v != "pocket" && v != "tab" {
            return Err(err(format!("seam_{role} must be 'pocket', 'tab' or 'none' (got '{v}')")));
        }
        let sd = std.seam(seam_key).map_err(|_| err(format!("unknown seam '{seam_key}'")))?;
        Ok(num(sd, if v == "pocket" { "allow_a" } else { "allow_b" }, 0.0))
    };
    let (seam_left, seam_right) = (seam_strip("left")?, seam_strip("right")?);
    let uses_seam = seam_left > 0.0 || seam_right > 0.0;
    let (end_a, end_b) = (item_str(item, "end_a", "raw"), item_str(item, "end_b", "raw"));
    let depths = (flange_depth(item, "end_a_flange")?, flange_depth(item, "end_b_flange")?);
    let miter = match fit.get("miter") {
        None | Some(Value::Null) => 0.0,
        Some(v) if !crate::standards::truthy(Some(v)) => 0.0,
        Some(v) => as_f64(v).ok_or_else(|| err("miter must be a number (inches off the width)".into()))?,
    };
    let side = fit.get("miter_side").filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| "left".into()).trim().to_lowercase();
    if side != "left" && side != "right" {
        return Err(err(format!("miter_side must be 'left' or 'right' (got '{side}')")));
    }
    if miter < 0.0 || miter >= w {
        return Err(err(format!("miter {}\" does not fit in a {}\" panel", fmt_g(miter), fmt_g(w))));
    }
    if miter > 0.0 && !breaks.is_empty() {
        return Err(err("a mitred panel cannot also carry break marks".into()));
    }
    let miters = if side == "left" { (miter, 0.0) } else { (0.0, miter) };
    let build = |pn: &[f64], miters: (f64, f64)| -> Result<(WrapSpec, crate::blank::Blank), String> {
        let mut spec = wrap_from_panels(pn, ln, std, end_a, end_b, (seam_left, seam_right), depths, miters, "PANEL")?;
        spec.loose_panel = !uses_seam;
        let b = notched_outline(&spec);
        Ok((spec, b))
    };
    let (spec, mut blank) = build(&panels, miters).map_err(|e| err(format!("unknown end treatment or bad geometry: {e}")))?;
    if !breaks.is_empty() && first_defect(&blank.outline).is_some() {
        let is_simple = |bks: &[f64], width: f64| {
            let pn = panels_of(bks, width);
            pn.iter().cloned().fold(f64::INFINITY, f64::min) > 0.01 && build(&pn, (0.0, 0.0)).is_ok_and(|(_, b)| first_defect(&b.outline).is_none())
        };
        if let Some(msg) = panel_break_refusal(item, w, &breaks, &is_simple, std) {
            return Err(JobError::new(msg));
        }
    }
    let ya = spec.end_a.allow;
    blank.meta.insert("net_box".into(), json!([seam_left, ya, seam_left + w, ya + ln]));
    if uses_seam {
        // the seam map: a loose panel's side strips - its partner is another item, so
        // `mates` stays empty
        let sd = std.seam(seam_key).map_err(|_| err(format!("unknown seam '{seam_key}'")))?;
        let (y0, y1) = (ya, ya + ln);
        let mut es = Vec::new();
        for (side, allow, x, out) in [("left", seam_left, seam_left, (-1.0, 0.0)), ("right", seam_right, spec.girth - seam_right, (1.0, 0.0))] {
            if allow <= 0.0 {
                continue;
            }
            let pocket = fit.get(&format!("seam_{side}")).filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_default().to_lowercase() == "pocket";
            let kind = crate::seam_map::role_kind(sd, if pocket { 'a' } else { 'b' }, seam_key);
            let o = crate::seam_map::EdgeOpts { out: Some(out), ..Default::default() };
            es.push(crate::seam_map::seam_edge("PANEL", side, kind, seam_key, allow, None, &[(x, y0), (x, y1)], &o).map_err(err)?);
        }
        crate::seam_map::set_edges(&mut blank, es);
    }
    let mut res = PatternResult::new("panel");
    res.notes.push(format!(
        "Unbent panel {} x {}{}{}",
        fmt_g(w),
        fmt_g(ln),
        if breaks.is_empty() { String::new() } else { format!(", {} break mark(s)", breaks.len()) },
        if uses_seam { ", seam strip(s) on side edge(s)" } else { "" }
    ));
    res.blanks.push(blank);
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    res.warnings.push("panel uses the straight-duct notch/corner machinery (checked against real cut parts for straight duct); panel corner details vary from shop to shop - verify first article before cutting a production run".into());
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{}x{}", fmt_g(w), fmt_g(ln)));
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}

/// The sentence for a break mark too close to a side edge or to another break, with the
/// clearance these ends need (found on a wide panel of the same ends).
fn panel_break_refusal(item: &Item, w: f64, breaks: &[f64], is_simple: &dyn Fn(&[f64], f64) -> bool, std: &Standards) -> Option<String> {
    let name = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("panel");
    let big = w + 48.0;
    let (ka, kb) = (item_str(item, "end_a", "raw"), item_str(item, "end_b", "raw"));
    let ends = if ka == kb { end_label(std, ka) } else { format!("{} / {}", end_label(std, ka), end_label(std, kb)) };
    let edge_l = first_clean(|d| is_simple(&[d], big), 0.0, 24.0, 8);
    let edge_r = first_clean(|d| is_simple(&[big - d], big), 0.0, 24.0, 8);
    if let Some(el) = edge_l.filter(|el| breaks[0] < el - 1e-9) {
        return Some(format!(
            "{name}: the break mark at {} is too close to the left side edge - its notch falls inside the corner cut of the {ends} band there; with these ends a break must be at least {} from a side edge",
            fmt_typed(breaks[0]),
            shop_inches(el)
        ));
    }
    let last = breaks[breaks.len() - 1];
    if let Some(er) = edge_r.filter(|er| w - last < er - 1e-9) {
        return Some(format!(
            "{name}: the break mark at {} is too close to the right side edge ({} from it) - its notch falls inside the corner cut of the {ends} band there; with these ends a break must be at least {} from a side edge",
            fmt_typed(last),
            fmt_typed(w - last),
            shop_inches(er)
        ));
    }
    let gap = first_clean(|g| is_simple(&[big / 2.0 - g / 2.0, big / 2.0 + g / 2.0], big), 0.0, 24.0, 8);
    for p in breaks.windows(2) {
        if let Some(g) = gap.filter(|g| p[1] - p[0] < g - 1e-9) {
            return Some(format!(
                "{name}: the break marks at {} and {} are too close together - their notches run into each other; with these ends breaks must be at least {} apart",
                fmt_typed(p[0]),
                fmt_typed(p[1]),
                shop_inches(g)
            ));
        }
    }
    None
}
