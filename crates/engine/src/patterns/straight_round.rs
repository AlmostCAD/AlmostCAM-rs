//! Straight round duct.
//!
//! Rolling is a continuous bend, so the neutral fibre sits k x t out from the inside
//! surface (k = `bend.k_factor_roll`): the girth is circle_constant x (ID + 2 k t). The
//! blank is a plain rectangle: girth plus the longitudinal seam's two allowances by the
//! length plus the two end allowances. Past the table it is cut as an N-piece wrap
//! (`patterns::girth`): equal pieces, seams evenly spaced from the single-piece seam.

use crate::blank::{Blank, PatternResult};
use crate::geometry::Path;
use crate::job::{Item, JobError, fit_params, item_num, item_str};
use crate::params::DuctParams;
use crate::patterns::girth::{equal_positions, girth_mark, piece_meta, piece_widths, requested_pieces, split_warning};
use crate::pipeline::{ItemOutput, expand_qty, gauge_table_key};
use crate::standards::{Standards, as_f64, num, text};
use serde_json::Value;

/// The diameter the item gives (`diameter`, else `dia`; 0 when none).
pub fn item_diameter(item: &Item) -> f64 {
    match item.get("diameter").filter(|v| !v.is_null()) {
        Some(v) => as_f64(v).unwrap_or(0.0),
        None => item.get("dia").and_then(as_f64).unwrap_or(0.0),
    }
}

/// The round pipe's flat blanks: one roll blank, or `pieces` round the girth.
pub fn straight_round(dia: f64, p: &DuctParams, std: &Standards, pieces: usize) -> Result<PatternResult, String> {
    if p.length <= 0.0 {
        return Err("length must be positive".into());
    }
    if dia <= 0.0 {
        return Err("diameter must be positive".into());
    }
    std.end(&p.end_a)?;
    std.end(&p.end_b)?;
    let seam = std.seam(&p.seam)?;
    let t = p.t(std)?;
    let (a, b) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let (a_start, a_end) = p.end_allowances(std)?;
    let pi = 2.0 * std.arc_constant();
    let girth = if p.bend_model == "none" { pi * dia } else { pi * (dia + 2.0 * num(std.block("bend"), "k_factor_roll", 0.5) * t) };
    let width = girth + a + b;
    let height = p.length + a_start + a_end;
    let n = pieces;
    if n < 1 {
        return Err("girth pieces must be 1 or more".into());
    }
    let meta0 = |bl: &mut Blank| {
        bl.set_f64("girth", girth);
        bl.set_f64("seam_allow_a", a);
        bl.set_f64("seam_allow_b", b);
        bl.set_f64("height", height);
        bl.set_f64("end_allow_a", a_start);
        bl.set_f64("end_allow_b", a_end);
        bl.set("piece_note", "roll across the girth direction (blank X axis)");
        bl.set("girth_class", "BODY");
        bl.set("girth_axis", "x");
    };
    let mut res = PatternResult::new("straight_round");
    if n == 1 {
        let mut bl = Blank::new("ROLL BLANK", Path::rect(0.0, 0.0, width, height));
        meta0(&mut bl);
        res.blanks.push(bl);
    } else {
        let seams = equal_positions(girth, n, 0.0);
        for (k, w) in piece_widths(girth, &seams).into_iter().enumerate() {
            let t0 = seams[k];
            let mut bl = Blank::new(format!("ROLL BLANK {}", girth_mark(k + 1, n)), Path::rect(0.0, 0.0, w + a + b, height));
            meta0(&mut bl);
            piece_meta(&mut bl, k + 1, n, t0, t0 + w, girth, &seams, a, b);
            res.blanks.push(bl);
        }
    }
    let label = text(seam, "label", &p.seam).to_string();
    res.notes.push(format!("Girth {girth:.4}\" at the neutral fibre (k={}, t={t:.4}\").", crate::job::fmt_g(num(std.block("bend"), "k_factor_roll", 0.5))));
    res.notes.push(format!("Seam allowance adds {:.4}\" total; blank is {width:.4}\" x {height:.4}\".", a + b));
    res.notes.push("Roll direction is the blank X axis. Grain, if it matters, runs with X.".into());
    if n > 1 {
        let each = girth / n as f64;
        res.notes.push(format!(
            "{n}-PIECE WRAP: the girth is cut into {n} equal pieces of {each:.4}\" net ({:.4}\" x {height:.4}\" each), seams evenly spaced round the pipe, {n} {label} joints.",
            each + a + b
        ));
    }
    if crate::standards::truthy(seam.get("forms_corner")) {
        res.notes.push(format!("{label} is a corner-forming lock; on round duct its allowances are applied as a flat seam."));
    }
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    if n > 1 {
        res.warnings.push(split_warning(n, &label));
    }
    if p.bend_model == "none" {
        res.warnings.push("bend_model='none': girth is pi*ID, one material thickness short of the rolled neutral fibre.".into());
    }
    Ok(res)
}

/// A round straight as a job item (one build; the girth dispatch picks the pieces).
pub fn straight_round_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let err = |e: String| JobError::new(format!("{name}: {e}"));
    let dia = item_diameter(item);
    let length = item_num(item, "length").ok_or_else(|| err("no length was given - this fitting needs its length (in inches)".into()))?;
    let p = DuctParams {
        width: 0.0,
        depth: 0.0,
        length,
        gauge: crate::pipeline::item_gauge(item),
        gauge_table: gauge_table_key(item, std),
        seam: item_str(item, "seam", "butt_weld").to_string(),
        end_a: item_str(item, "end_a", "raw").to_string(),
        end_b: item_str(item, "end_b", "raw").to_string(),
        end_a_depth: None,
        end_b_depth: None,
        construction: String::new(),
        seam_side: String::new(),
        bend_model: "kfactor".into(),
        seam_hand: "auto".into(),
        pocket_on: "auto".into(),
        name: name.to_string(),
        ..Default::default()
    };
    let fp = fit_params(item);
    let pieces = requested_pieces(fp.get("girth_pieces"), "BODY").map_err(err)?;
    let res = straight_round(dia, &p, std, pieces).map_err(err)?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{}RND", crate::job::fmt_g(dia)));
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
