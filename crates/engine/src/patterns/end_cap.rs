//! The end cap: one flat open-corner pan, a net W x D rectangle with the fold end's
//! allowance folded up on all four sides. The corners are the open box notch, or a 45
//! degree clip (the notch's inner corner dropped) on a raw flange that clips its corners.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fmt_g};
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{Standards, as_f64, num, truthy};
use serde_json::{Value, json};

fn flange_depth(raw: Option<&Value>) -> Result<Option<f64>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => {
            let d = as_f64(v).ok_or_else(|| format!("flange depth {} is not a number", crate::patterns::face_split::py_repr(v)))?;
            if d <= 0.0 {
                return Err(format!("flange depth must be positive, got {}", crate::patterns::face_split::py_repr(&json!(d))));
            }
            Ok(Some(d))
        }
    }
}

/// The end cap's one blank.
pub fn end_cap(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let get = |k: &str| item.get(k).filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(0.0);
    let (w, d) = (get("width"), get("depth"));
    if w <= 0.0 || d <= 0.0 {
        return Err("end_cap needs a positive width (W1) and depth (D1)".into());
    }
    let fit = crate::job::fit_params(item);
    let fold_key = fit.get("fold").filter(|v| truthy(Some(v))).or_else(|| item.get("end_a").filter(|v| truthy(Some(v)))).map(py_str).unwrap_or_else(|| "s_and_drive".into());
    let fold = std.end(&fold_key)?;
    let raw = match fit.get("fold_depth") {
        None | Some(Value::Null) => item.get("end_a_flange"),
        v => v,
    };
    let depth = flange_depth(raw)?;
    let f = match depth {
        Some(dd) if crate::params::FLANGE_KEYS.contains(&fold_key.as_str()) => dd,
        _ => num(fold, "allow", 0.0),
    };
    if f <= 0.0 {
        return Err(format!("end_cap: end treatment '{fold_key}' has zero allowance — an end cap needs a folded edge"));
    }
    if 2.0 * f >= w.min(d) {
        return Err(format!("end_cap: fold {}\" is too wide for a {} x {}\" opening (the four flanges would overlap at the center)", fmt_g(f), fmt_g(w), fmt_g(d)));
    }
    let clip = truthy(fold.get("corner_clip_45")) && crate::params::FLANGE_KEYS.contains(&fold_key.as_str());
    let (g, h) = (w + 2.0 * f, d + 2.0 * f);
    let mut pts = vec![Pt::new(f, 0.0), Pt::new(f + w, 0.0)];
    if !clip {
        pts.push(Pt::new(f + w, f));
    }
    pts.extend([Pt::new(g, f), Pt::new(g, f + d)]);
    if !clip {
        pts.push(Pt::new(f + w, f + d));
    }
    pts.extend([Pt::new(f + w, h), Pt::new(f, h)]);
    if !clip {
        pts.push(Pt::new(f, f + d));
    }
    pts.extend([Pt::new(0.0, f + d), Pt::new(0.0, f)]);
    if !clip {
        pts.push(Pt::new(f, f));
    }
    let n = pts.len();
    let path = Path::new((0..n).map(|i| Line::new(pts[i], pts[(i + 1) % n]).into()).collect(), true);
    let mut b = Blank::new("CAP", path);
    b.bend_lines = vec![
        Line::new(Pt::new(f, f), Pt::new(f + w, f)),
        Line::new(Pt::new(f + w, f), Pt::new(f + w, f + d)),
        Line::new(Pt::new(f + w, f + d), Pt::new(f, f + d)),
        Line::new(Pt::new(f, f + d), Pt::new(f, f)),
    ];
    b.set_f64("opening_width", w);
    b.set_f64("opening_depth", d);
    b.set("fold", fold_key.clone());
    b.set_f64("fold_allow", f);
    b.set("outer_size", json!([g, h]));
    b.set("corner_style", if clip { "corner_clip_45" } else { "open_corner_box_notch" });
    // the net opening on the flat (the item's cut-outs count from its lower-left)
    b.set("net_box", json!([f, f, f + w, f + d]));
    let mut res = PatternResult::new("end_cap");
    res.notes.push(format!(
        "End cap: {} x {} opening, {fold_key} fold {}\" all 4 sides, outer {} x {}, {} corners.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(f),
        fmt_g(g),
        fmt_g(h),
        if clip { "45-deg clipped (corner_clip_45)" } else { "open (notched)" }
    ));
    res.blanks.push(b);
    let problems = res.check();
    if !problems.is_empty() {
        return Err(format!("end_cap: engine self-check failed: {problems:?}"));
    }
    if truthy(fold.get("verify")) {
        res.warnings.push(format!("unverified shop standard: ends.{fold_key}"));
    }
    if clip {
        res.warnings.push(format!(
            "end_cap flange fold ({}\"): all 4 corners cut the MEASURED 45-deg corner_clip_45 diagonal (leg == the flange depth; this fitting's own open-corner box-notch topology IS that construction once the interior L-corner point is dropped, so this is the best-supported corner case in the flange rollout, not a generic fallback). No whole end cap has been checked against a cut part either way — VERIFY first article before cutting a flanged end cap.",
            fmt_g(f)
        ));
    }
    res.warnings.push("FIRST ARTICLE: end_cap is NEW geometry. The fold allowance reuses the measured ends.s_and_drive (0.625\") or, for a raw flange, the flange's own per-item depth; the default corner relief is the generic trade-standard open-corner box/pan notch, NOT a shop-measured construction — no whole end cap has been checked against a cut part. Verify the first cut piece before production.".into());
    Ok(res)
}

/// The end cap as a job item.
pub fn end_cap_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let res = end_cap(item, std).map_err(|e| JobError::new(format!("{}: {e}", item.get("name").and_then(Value::as_str).unwrap_or("item"))))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("CAP").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
