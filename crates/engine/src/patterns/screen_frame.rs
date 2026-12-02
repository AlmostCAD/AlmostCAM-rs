//! The wire-mesh screen frame: an outer rectangle with the opening (the screen size) cut
//! in its middle, a band of `frame.band_width` on every side and a 45-degree miter at each
//! outer corner whose leg is the band. Each miter is cut as two collinear cuts broken at
//! its midpoint, where the two centreline fold lines cross: the band is hemmed 180 degrees
//! on its centreline, the mesh clamped in the fold - the two side hems first, the mesh
//! laid in, then the top and bottom hems lock it.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::patterns::gap2::rect_transitions::py_float;
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{Standards, truthy};
use serde_json::{Value, json};

fn size(item: &Item, key: &str) -> Result<f64, String> {
    let v = item.get(key).ok_or_else(|| format!("no {key} was given - this fitting needs its {key} (in inches)"))?;
    py_float(v).ok_or_else(|| format!("could not convert string to float: {}", crate::patterns::face_split::py_repr(v)))
}

/// The frame: opening `width` x `depth`, fit_params `band` (else `frame.band_width`).
pub fn screen_frame(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let w = size(item, "width")?;
    let d = size(item, "depth")?;
    if w <= 0.0 || d <= 0.0 {
        return Err("screen_frame needs a positive width and depth".into());
    }
    let fs = std.block("frame");
    let fit = fit_params(item);
    let band = match fit.get("band") {
        Some(v) if truthy(Some(v)) => py_float(v).ok_or("band is not a number")?,
        _ => fs.get("band_width").and_then(py_float).unwrap_or(2.0),
    };
    if band <= 0.0 {
        return Err("screen_frame band width must be positive".into());
    }
    let miter = fs.get("corner_miter_deg").and_then(py_float).unwrap_or(45.0);
    if (miter - 45.0).abs() > 1e-6 {
        return Err(format!(
            "screen_frame: corner_miter_deg {} is not 45 - no measured construction for a non-45-degree screen-frame miter; add one before using this value",
            fmt_g(miter)
        ));
    }
    if 2.0 * band > w.min(d) {
        return Err(format!("screen_frame: band {}\" too wide for opening {} x {}\" (miters would overlap)", fmt_g(band), fmt_g(w), fmt_g(d)));
    }
    let (ow, od) = (w + 2.0 * band, d + 2.0 * band);
    let mid = |p: Pt, q: Pt| Pt::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
    let t = [
        Pt::new(band, 0.0),
        Pt::new(ow - band, 0.0),
        Pt::new(ow, band),
        Pt::new(ow, od - band),
        Pt::new(ow - band, od),
        Pt::new(band, od),
        Pt::new(0.0, od - band),
        Pt::new(0.0, band),
    ];
    let pts = [t[0], t[1], mid(t[1], t[2]), t[2], t[3], mid(t[3], t[4]), t[4], t[5], mid(t[5], t[6]), t[6], t[7], mid(t[7], t[0])];
    let n = pts.len();
    let outer = Path::new((0..n).map(|i| Line::new(pts[i], pts[(i + 1) % n]).into()).collect(), true);
    let opening = Path::polygon(&[Pt::new(band, band), Pt::new(band + w, band), Pt::new(band + w, band + d), Pt::new(band, band + d)]);
    let h = band / 2.0;
    let mut blank = Blank::new("FRAME", outer);
    blank.bend_lines = vec![
        Line::new(Pt::new(h, h), Pt::new(ow - h, h)),
        Line::new(Pt::new(ow - h, h), Pt::new(ow - h, od - h)),
        Line::new(Pt::new(ow - h, od - h), Pt::new(h, od - h)),
        Line::new(Pt::new(h, od - h), Pt::new(h, h)),
    ];
    blank.holes = vec![opening];
    blank.set_f64("opening_width", w);
    blank.set_f64("opening_depth", d);
    blank.set_f64("band", band);
    blank.set_f64("corner_miter_deg", miter);
    blank.set("bend_order", json!([["left", "right"], ["top", "bottom"]]));
    blank.set("bend_type", "hem_180");
    blank.set_f64("finished_band", band / 2.0);
    let mut res = PatternResult::new("screen_frame");
    res.blanks.push(blank);
    res.notes.push(format!(
        "Screen frame: opening {} x {}, band {}\" all sides, outer {} x {}, 45-deg miters (leg = band)",
        fmt_g(w),
        fmt_g(d),
        fmt_g(band),
        fmt_g(ow),
        fmt_g(od)
    ));
    res.notes.push(format!(
        "180-deg HEM on the band centreline ({}\" in from the outer edge): finished frame is a double-thickness {}\" border, outer {} x {}, opening {} x {}, mesh clamped inside the fold.",
        fmt_g(band / 2.0),
        fmt_g(band / 2.0),
        fmt_g(ow - band),
        fmt_g(od - band),
        fmt_g(w),
        fmt_g(d)
    ));
    res.notes.push("Shop build sequence: fold the two SIDE (left/right) hems first, lay the wire mesh in, then close the top and bottom hems last to lock the screen in.".into());
    if truthy(fs.get("_band_width_verify")) || truthy(fs.get("verify")) {
        res.warnings.push("unverified shop standard: frame.band_width".into());
    }
    res.warnings.push("FIRST ARTICLE: screen_frame is new geometry \u{2014} checked against a real cut part, but verify the first cut piece on any other combination before production.".into());
    Ok(res)
}

/// The screen frame as a job item (an unnamed item's pieces are marked FRAME).
pub fn screen_frame_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let res = screen_frame(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("FRAME").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
