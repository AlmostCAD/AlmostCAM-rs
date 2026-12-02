//! The flex connector section: the two metal collar bands a fabric flex connector is
//! fastened between (the fabric is added by hand). Each band is a wrap round the duct
//! opening (W, D, W, D panels) of the band width, its duct-side edge the item's `end`
//! connector, its fabric-side edge raw, closed by the seam's lap - the straight duct's own
//! wrap and notch pass.

use crate::blank::PatternResult;
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::notch::notched_outline;
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_sum;
use crate::patterns::gap2::rect_transitions::py_float;
use crate::patterns::panel::wrap_from_panels;
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{Standards, num, truthy};
use serde_json::Value;

/// The band width when the item gives none: a placeholder, not a measured number.
pub const BAND_WIDTH_DEFAULT: f64 = 6.0;

fn py_number(v: &Value) -> Result<f64, String> {
    py_float(v).ok_or_else(|| match v {
        Value::String(s) => format!("could not convert string to float: {}", py_repr(&Value::String(s.clone()))),
        o => format!("float() argument must be a string or a real number, not {o}"),
    })
}

fn flange_depth(raw: Option<&Value>) -> Result<Option<f64>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => {
            let d = py_float(v).ok_or_else(|| format!("flange depth {} is not a number", py_repr(v)))?;
            if d <= 0.0 {
                return Err(format!("flange depth must be positive, got {}", py_repr(&crate::job::num_value(d))));
            }
            Ok(Some(d))
        }
    }
}

/// The two bands: width (W) x depth (D), `end` (default slip & drive), `end_flange`,
/// `seam` (default lap weld), fit_params `band_width`. Returns the pattern and the
/// (seam, end, end flange, band width) it was cut with.
pub fn flex_section(item: &Item, std: &Standards) -> Result<(PatternResult, String, String, Option<f64>, f64), String> {
    let dim = |k: &str| -> Result<f64, String> {
        match item.get(k) {
            Some(v) if truthy(Some(v)) => py_number(v),
            _ => Ok(0.0),
        }
    };
    let (w, d) = (dim("width")?, dim("depth")?);
    if w <= 0.0 || d <= 0.0 {
        return Err("flex_section needs a positive width (W1) and depth (D1)".into());
    }
    let fit = fit_params(item);
    let bw_in = fit.get("band_width").filter(|v| !v.is_null());
    let band_width = match bw_in {
        None => BAND_WIDTH_DEFAULT,
        Some(v) => py_number(v)?,
    };
    if band_width <= 0.0 {
        return Err("flex_section: band_width must be positive".into());
    }
    let word = |k: &str, d: &str| match item.get(k) {
        Some(v) if truthy(Some(v)) => py_str(v),
        _ => d.to_string(),
    };
    let end_key = word("end", "s_and_drive");
    let end_depth = flange_depth(item.get("end_flange"))?;
    std.end(&end_key)?;
    let seam_key = word("seam", "lap_weld");
    let seam = std.seam(&seam_key)?;
    let lap = num(seam, "allow_a", 0.0);
    if lap <= 0.0 {
        return Err(format!("flex_section: seam {} has zero allowance \u{2014} a flex-band lap seam needs one", py_repr(&Value::String(seam_key.clone()))));
    }
    let panels = [w, d, w, d];
    let girth = lap + py_sum(panels);
    let mut res = PatternResult::new("flex_section");
    for label in ["BAND-A", "BAND-B"] {
        let spec = wrap_from_panels(&panels, band_width, std, &end_key, "raw", (lap, 0.0), (end_depth, None), (0.0, 0.0), label)?;
        res.blanks.push(notched_outline(&spec));
    }
    res.notes.push(format!(
        "Flex connector: 2 collar bands, {} x {} duct opening, band width {}\" (placeholder default unless overridden), duct-side end {}, fabric-side edge raw, {} lap {}\" \u{2014} girth {}\" = 2*(W+D) + lap.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(band_width),
        py_repr(&Value::String(end_key.clone())),
        py_repr(&Value::String(seam_key.clone())),
        fmt_g(lap),
        fmt_g(girth)
    ));
    let problems = res.check();
    if !problems.is_empty() {
        return Err(format!("flex_section: engine self-check failed: {problems:?}"));
    }
    if bw_in.is_none() {
        res.warnings.push(format!(
            "VERIFY: placeholder value, not measured: band_width defaults to {}\" \u{2014} confirm the real band width before cutting; pass fit_params.band_width to override.",
            fmt_g(BAND_WIDTH_DEFAULT)
        ));
    }
    if seam_key == "lap_weld" && item.get("seam").is_none_or(Value::is_null) {
        res.warnings.push("note: no seam standard exists at 1.5\" \u{2014} defaulting to the measured 1.000\" welded lap (seams.lap_weld) rather than inventing a 1.5\" number. If the shop uses a wider strip, add a new standards key, do not adjust this default from inference alone.".into());
    }
    res.warnings.push("FIRST ARTICLE: flex_section is NEW geometry \u{2014} the 2-band construction is a best-evidence reading (the duct construction standard's 4/4/4 flex-connection pattern), not checked against a cut part. This machine cuts the two metal bands only; fabric is added by hand, off this pattern.".into());
    Ok((res, seam_key, end_key, end_depth, band_width))
}

/// The flex connector section as a job item (an unnamed item's pieces are marked FLEX).
pub fn flex_section_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let (res, ..) = flex_section(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("FLEX").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
