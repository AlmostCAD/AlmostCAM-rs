//! Box on round: a round branch tap cut through a flat rectangular trunk wall - the wall
//! panel (width x depth, a plain rectangle) with the tap's round hole at its centre (or
//! moved by fit_params `offset_x` / `offset_y`), and by default a round collar sized to
//! the hole, the square-to-round's own collar strip (an inferred pairing, warned).

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::rect_transitions::py_float;
use crate::patterns::square_to_round::collar_blank;
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::{Standards, truthy};
use serde_json::{Value, json};

/// The wall with its tap hole and the collar.
pub fn box_on_round(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let need = |k: &str| item.get(k).and_then(py_float);
    let (Some(w), Some(h)) = (need("width"), need("depth")) else {
        return Err("box_on_round needs a wall width and depth".into());
    };
    if w <= 0.0 || h <= 0.0 {
        return Err("wall width and depth must be positive".into());
    }
    let fit = fit_params(item);
    let dia = fit.get("dia").and_then(py_float).ok_or("box_on_round needs fit_params.dia (the tap diameter)")?;
    if dia <= 0.0 {
        return Err("tap diameter must be positive".into());
    }
    let r = dia / 2.0;
    let off = |k: &str| -> Result<f64, String> {
        match fit.get(k) {
            Some(v) if truthy(Some(v)) => py_float(v).ok_or_else(|| format!("could not convert string to float: {}", py_repr(v))),
            _ => Ok(0.0),
        }
    };
    let (ox, oy) = (off("offset_x")?, off("offset_y")?);
    let (cx, cy) = (w / 2.0 + ox, h / 2.0 + oy);
    let margin = cx.min(w - cx).min(cy).min(h - cy);
    if r >= margin {
        return Err(format!(
            "tap dia {}\" (radius {}\") does not fit inside the {}\" x {}\" wall at offset ({}, {}) \u{2014} only {}\" of clearance to the nearest edge",
            fmt_g(dia),
            fmt_g(r),
            fmt_g(w),
            fmt_g(h),
            fmt_g(ox),
            fmt_g(oy),
            fmt_g(margin)
        ));
    }
    let mut wall = Blank::new("WALL", Path::rect(0.0, 0.0, w, h));
    wall.holes = vec![Path::new(vec![Arc::new(Pt::new(cx, cy), r, 0.0, 360.0).into()], true)];
    wall.set("piece", "WALL");
    wall.set_f64("tap_dia", dia);
    wall.set("tap_center", json!([cx, cy]));
    let mut res = PatternResult::new("box_on_round");
    res.blanks.push(wall);
    res.notes.push(format!("Box-on-round wall: {}\" x {}\" with a {}\" dia tap centered at ({}, {})", fmt_g(w), fmt_g(h), fmt_g(dia), fmt_g(cx), fmt_g(cy)));
    res.warnings.push("WALL + HOLE is checked against real cut parts \u{2014} first-article the OVERALL box assembly regardless: how this wall is joined to the rest of the box (fold vs. weld vs. rivet) is not part of the cut file, and a FLANGED wall variant also exists that is NOT what this item builds.".into());
    let want_collar = match fit.get("collar") {
        None => true,
        Some(v) => truthy(Some(v)),
    };
    if want_collar {
        let mark = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "TAP".into());
        match collar_blank(std, dia, &mark, None, None) {
            Some(cb) => {
                res.blanks.push(cb);
                res.warnings.push("collar is INFERRED, not reference-paired: no box-on-round reference part carries a round-collar strip alongside its wall+hole \u{2014} this reuses the measured square-to-round collar recipe (sq2r.collar_*) rather than inventing new numbers, but the PAIRING itself is a guess. First-article the collar fit before cutting a production run.".into());
            }
            None => res.warnings.push("collar requested (fit_params.collar) but standards sq2r.collar_height is zero/missing \u{2014} no collar emitted, wall+hole only".into()),
        }
    }
    res.kind = "Box on round".into();
    let problems = res.check();
    if !problems.is_empty() {
        return Err(format!("engine self-check failed: {problems:?}"));
    }
    Ok(res)
}

/// Box on round as a job item (an unnamed item's pieces are marked BOR).
pub fn box_on_round_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let res = box_on_round(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("BOR").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
