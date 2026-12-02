//! Turning vanes for a square-throat or radius-throat elbow (`fit_params.vanes`,
//! `fit_params.vane_count`): an option on the elbow item, never a fitting of its own.
//!
//! N vanes sit on concentric radii splitting the radial gap between the throat (Rt) and
//! the heel (Rt + W) into N + 1 equal bands: radius_k = Rt + k W / (N + 1). Each blade
//! is a plain flat blank, its developed arc (radius x the standards' arc constant for
//! the turn) by the duct depth, rolled to its radius after blanking; no seam, no end
//! allowance. The count is the shop's input - no count is ever inferred. The blade
//! profile is not measured from cut parts (first article).

use crate::blank::{Blank, PatternResult};
use crate::geometry::Path;
use crate::job::{Item, fit_params, fmt_g};
use crate::standards::{Standards, as_f64, truthy};
use serde_json::Value;

/// The longest single-thickness vane run left unbraced (inches), from the duct
/// construction standard the Python engine cites; a warning only.
const MAX_UNSUPPORTED_SINGLE_VANE: f64 = 36.0;

/// The vane radii, throat-ward first.
pub fn vane_positions(rt: f64, w: f64, count: usize) -> Result<Vec<f64>, String> {
    if count < 1 {
        return Err("vane count must be >= 1".into());
    }
    if rt < 0.0 {
        return Err("throat radius cannot be negative".into());
    }
    if w <= 0.0 {
        return Err("elbow width must be positive".into());
    }
    let step = w / (count + 1) as f64;
    Ok((1..=count).map(|k| rt + k as f64 * step).collect())
}

/// One flat vane blade: developed arc length by depth.
fn vane_blank(name: String, radius: f64, depth: f64, theta: f64, std: &Standards) -> Result<Blank, String> {
    if radius <= 0.0 {
        return Err("vane radius must be positive".into());
    }
    if depth <= 0.0 {
        return Err("depth must be positive".into());
    }
    let length = radius * std.arc_radians(theta);
    let mut b = Blank::new(name, Path::rect(0.0, 0.0, length, depth));
    b.set_f64("radius", radius);
    b.set_f64("developed_length", length);
    b.set_f64("theta", theta);
    Ok(b)
}

/// The vane blades of an elbow item (none when `fit_params.vanes` is off).
pub fn vanes_for_elbow(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let mut res = PatternResult::new("vanes");
    if !truthy(fit.get("vanes")) {
        return Ok(res);
    }
    let (Some(w), Some(d)) = (item.get("width").and_then(as_f64), item.get("depth").and_then(as_f64)) else {
        return Err("vanes need the elbow's width and depth".into());
    };
    let rt = fit.get("throat").and_then(as_f64).unwrap_or(0.0);
    let theta = match fit.get("angle") {
        None | Some(Value::Null) => 90.0,
        Some(Value::String(s)) if s.is_empty() => 90.0,
        Some(v) => as_f64(v).ok_or_else(|| format!("angle {v} is not a number"))?,
    };
    if w <= 0.0 || d <= 0.0 {
        return Err("vanes need a positive elbow width and depth".into());
    }
    if !(theta > 0.0 && theta < 180.0) {
        return Err(format!("turn angle {} out of range (0..180)", fmt_g(theta)));
    }
    if rt < 0.0 {
        return Err("throat radius cannot be negative".into());
    }
    let Some(count) = fit.get("vane_count").and_then(as_f64) else {
        return Err("fit_params.vane_count is required when vanes are on - the vane count is a shop call, never guessed".into());
    };
    let count = count.trunc().max(0.0) as usize;
    let radii = vane_positions(rt, w, count)?;
    for (k, r) in radii.iter().enumerate() {
        res.blanks.push(vane_blank(format!("VANE-{}", k + 1), *r, d, theta, std)?);
    }
    res.warnings.push("Vane blade profile is TEXT-SOURCED from the duct construction standard, not measured from cut parts -- VERIFY against a first-article vane before production (Fig. 4-3/4-4).".into());
    res.warnings.push("Single-thickness vane minimum gauge: 26 ga (the duct construction standard's Fig. 4-3, p.4.5) -- not enforced here (no gauge-floor key in the standards), confirm against the item's own gauge before cutting.".into());
    res.warnings.push("Vane count is a SHOP INPUT (fit_params.vane_count), not derived -- the duct construction standard's own count-vs-R/W chart (4-1/4-1M) has zero recoverable data.".into());
    if d > MAX_UNSUPPORTED_SINGLE_VANE {
        res.warnings.push(format!(
            "Depth {}\" exceeds the duct construction standard's {}\" max unsupported single-vane length (Fig. 4-4, p.4.6) -- brace with tie rods or a sectioned runner.",
            fmt_g(d),
            fmt_g(MAX_UNSUPPORTED_SINGLE_VANE)
        ));
    }
    let rs: Vec<String> = radii.iter().map(|r| format!("{r:.4}")).collect();
    res.notes.push(format!("{count} vane(s) at radii {} between throat {} and heel {}", rs.join(", "), fmt_g(rt), fmt_g(rt + w)));
    Ok(res)
}

/// The elbow's own result with its vane blades added.
pub fn add_vanes(res: &mut PatternResult, item: &Item, std: &Standards) -> Result<(), String> {
    let v = vanes_for_elbow(item, std)?;
    if !v.blanks.is_empty() {
        res.blanks.extend(v.blanks);
        res.warnings.extend(v.warnings);
        res.notes.extend(v.notes);
    }
    Ok(())
}
