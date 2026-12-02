//! The round volume damper: the flat blade disc only. The item gives the blade's own
//! cut size (`diameter`), or the size of the duct or collar it turns in
//! (`fit_params.duct_diameter`), the blade then cut the standards' blade clearance under
//! it (`damper.blade_clearance`, the measured 0.125" when the standards carry none). No
//! collar is built (the round housing is the square-to-round's collar) and no shaft or
//! operator hardware is cut.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g};
use crate::patterns::gap2::rect_transitions::py_float;
use crate::pipeline::{ItemOutput, expand_qty, py_str};
use crate::standards::Standards;
use serde_json::Value;

/// The blade clearance measured on cut parts, used when the standards carry none.
pub const BLADE_CLEARANCE_MEASURED: f64 = 0.125;

/// The blade's clearance under the duct it turns in.
pub fn blade_clearance(std: &Standards) -> f64 {
    match std.block("damper").get("blade_clearance") {
        None | Some(Value::Null) => BLADE_CLEARANCE_MEASURED,
        Some(v) => py_float(v).unwrap_or(BLADE_CLEARANCE_MEASURED),
    }
}

/// Python's `v in (None, "", 0)`.
fn unset(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::Bool(b)) => !b,
        _ => false,
    }
}

fn number(v: &Value) -> Result<f64, String> {
    py_float(v).ok_or_else(|| match v {
        Value::String(s) => format!("could not convert string to float: {}", crate::patterns::face_split::py_repr(&Value::String(s.clone()))),
        o => format!("float() argument must be a string or a real number, not {o}"),
    })
}

/// The blade disc: (the pattern, the blade's diameter).
pub fn round_damper(item: &Item, std: &Standards) -> Result<(PatternResult, f64), String> {
    let fit = fit_params(item);
    let (dia, derived) = if unset(item.get("diameter")) {
        let duct = fit.get("duct_diameter");
        if unset(duct) {
            return Err("round_damper needs either 'diameter' (the blade's own cut size) or fit_params.duct_diameter (the mating collar size, from which the blade is derived by the measured clearance)".into());
        }
        (number(duct.unwrap())? - blade_clearance(std), true)
    } else {
        (number(item.get("diameter").unwrap())?, false)
    };
    if dia <= 0.0 {
        return Err(format!("round_damper: blade diameter must be positive (got {})", fmt_g(dia)));
    }
    let r = dia / 2.0;
    let mut blank = Blank::new("DAMPER BLADE", Path::new(vec![Arc::new(Pt::new(r, r), r, 0.0, 360.0).into()], true));
    blank.set_f64("diameter", dia);
    blank.set("shape", "disc");
    blank.set("derived_from_duct_diameter", derived);
    let mut note = format!("Round damper blade: {}\" dia flat disc", fmt_g(dia));
    if derived {
        let duct = number(fit.get("duct_diameter").unwrap())?;
        blank.set_f64("duct_diameter", duct);
        blank.set_f64("blade_clearance_used", blade_clearance(std));
        note += &format!(" (duct {}\" - {}\" clearance)", fmt_g(duct), fmt_g(blade_clearance(std)));
    }
    let mut res = PatternResult::new("round_damper");
    res.blanks.push(blank);
    res.notes.push(note);
    let problems = res.check();
    if !problems.is_empty() {
        return Err(format!("round_damper: engine self-check failed: {problems:?}"));
    }
    res.warnings.push(
        "FIRST ARTICLE / SCOPE: round_damper builds ONLY the flat blade disc. No axle/quadrant-operator hardware is cut (none observed on any measured disc) and no separate collar is built (the round housing is the square_to_round collar, shared). Confirm hardware and mounting before cutting a production run.".into(),
    );
    if matches!(std.block("damper").get("blade_clearance"), None | Some(Value::Null)) {
        res.warnings.push(
            "unverified: damper.blade_clearance is not yet a standards key - the round damper's own measured 0.125\" default is in use; add the real key when this fitting is wired".into(),
        );
    }
    Ok((res, dia))
}

/// The round damper as a job item: the blade, quantity expanded (an unnamed item's
/// pieces are marked DAMPER).
pub fn round_damper_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    let (res, _) = round_damper(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("DAMPER").to_string();
    let blanks = expand_qty(item, &res, &mark);
    Ok(ItemOutput { pattern: res.pattern, blanks, notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
