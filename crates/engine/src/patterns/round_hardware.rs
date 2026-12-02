//! Round hardware: the standalone collar (starter), the coupling (sleeve) and the end
//! cap.
//!
//! The collar is the square-to-round's collar strip on its own (the `sq2r.collar_*`
//! numbers; an item `length` is its height, `fit_params.collar_lap` its lap). The
//! coupling is a plain rolled wrapper - the round straight's own development - with a
//! lap-weld seam by default. The cap is a disc at the duct's diameter, with a flange ring
//! only when the item gives the ring's width (`fit_params.ring_width`; no shop number
//! exists for it). Past the table the collar and the coupling are cut as N-piece wraps
//! (`patterns::girth`); a cap plate is never pieced. Every one is first article.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str};
use crate::params::DuctParams;
use crate::patterns::girth::{girth_mark, piece_meta, requested_pieces, split_warning};
use crate::patterns::square_to_round::collar_blank;
use crate::patterns::straight_round::{item_diameter, straight_round};
use crate::pipeline::{ItemOutput, expand_qty, gauge_table_key, item_gauge};
use crate::standards::{Standards, as_f64};
use serde_json::Value;

fn opt_num(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => as_f64(v),
    }
}

/// The standalone collar strip: one piece, or `pieces` equal strips each with its own
/// lap tab.
pub fn round_collar(diameter: f64, std: &Standards, mark: &str, height: Option<f64>, lap: Option<f64>, pieces: usize) -> Result<PatternResult, String> {
    if diameter <= 0.0 {
        return Err("round_collar needs a positive diameter".into());
    }
    if height.is_some_and(|h| h <= 0.0) {
        return Err("round_collar height override must be positive".into());
    }
    if lap.is_some_and(|l| l <= 0.0) {
        return Err("round_collar lap override must be positive".into());
    }
    let mk = if mark.is_empty() { "ROUND" } else { mark };
    let Some(mut blank) = collar_blank(std, diameter, mk, height, lap) else {
        return Err("sq2r.collar_height/collar_lap are zero in the active standards - nothing to cut (set sq2r.collar_height first)".into());
    };
    blank.name = format!("{mk} COLLAR");
    blank.set("girth_class", "COLLAR");
    blank.set("girth_axis", "y");
    let n = pieces;
    if n < 1 {
        return Err("girth pieces must be 1 or more".into());
    }
    let h = blank.meta_f64("collar_height").unwrap_or(0.0);
    let l = blank.meta_f64("length").unwrap_or(0.0);
    let lap_v = blank.meta_f64("collar_lap").unwrap_or(0.0);
    let mut res = PatternResult::new("round_collar");
    res.notes.push(format!(
        "Round collar/starter: {}\" wide x {l:.3}\" (pi x {}\" dia) with a {}\" lap tab - the square-to-round's own collar strip (sq2r.collar_*).",
        fmt_g(h),
        fmt_g(diameter),
        fmt_g(lap_v)
    ));
    if n > 1 {
        let seams: Vec<f64> = (0..n).map(|k| l * k as f64 / n as f64).collect();
        for (k, &t0) in seams.iter().enumerate() {
            let mut pc = collar_blank(std, diameter / n as f64, mk, height, lap).ok_or("collar strip vanished")?;
            pc.name = format!("{mk} COLLAR {}", girth_mark(k + 1, n));
            piece_meta(&mut pc, k + 1, n, t0, t0 + l / n as f64, l, &seams, 0.0, lap_v);
            pc.set_f64("dia", diameter);
            pc.set("girth_class", "COLLAR");
            pc.set("girth_axis", "y");
            res.blanks.push(pc);
        }
        res.notes.push(format!("{n}-PIECE COLLAR: {n} equal strips of {:.3}\" plus each one's own {}\" lap tab - {n} lap joints.", l / n as f64, fmt_g(lap_v)));
    } else {
        res.blanks.push(blank);
    }
    res.warnings.push("first-article VERIFY: no reference cut part exists for a STANDALONE round collar item (the measured collar geometry itself is checked via square_to_round; only the standalone-item wiring is new)".into());
    if n > 1 {
        res.warnings.push(split_warning(n, "collar lap"));
    }
    Ok(res)
}

/// The coupling: the round straight's wrapper, renamed.
pub fn round_coupling(dia: f64, p: &DuctParams, std: &Standards, mark: &str, pieces: usize) -> Result<PatternResult, String> {
    let mut res = straight_round(dia, p, std, pieces)?;
    let mk = if mark.is_empty() { "SLEEVE" } else { mark };
    let single = res.blanks.len() == 1;
    for b in &mut res.blanks {
        if single {
            b.name = mk.to_string();
        } else if let (Some(k), Some(n)) = (b.meta.get("girth_piece").and_then(Value::as_u64), b.meta.get("girth_pieces").and_then(Value::as_u64)) {
            b.name = format!("{mk} {}", girth_mark(k as usize, n as usize));
        }
        b.set("piece", "SLEEVE");
    }
    res.pattern = "round_coupling".into();
    res.notes.push("Round coupling/sleeve: a wrap-around sleeve joining two duct ends, cut as a plain rolled wrapper with a 1\" lap seam (seams.lap_weld), NOT a snaplock.".into());
    res.warnings.push("first-article VERIFY: no reference cut part for the round coupling/sleeve item; the underlying girth/seam math is the same straight_round construction.".into());
    Ok(res)
}

fn circle(r: f64) -> Path {
    Path::new(vec![Arc::new(Pt::new(0.0, 0.0), r, 0.0, 360.0).into()], true)
}

/// The end cap: a disc, and a flange ring when the item gives its width.
pub fn round_end_cap(diameter: f64, ring_width: Option<f64>, mark: &str) -> Result<PatternResult, String> {
    if diameter <= 0.0 {
        return Err("round_end_cap needs a positive diameter".into());
    }
    let mk = if mark.is_empty() { "CAP" } else { mark };
    let r = diameter / 2.0;
    let mut disc = Blank::new(format!("{mk} DISC"), circle(r));
    disc.set("piece", "DISC");
    disc.set_f64("diameter", diameter);
    let mut res = PatternResult::new("round_end_cap");
    res.blanks.push(disc);
    res.notes.push(format!("Round end cap disc: {}\" dia, raw edge (a plain disc that can be paired with collars to make round end caps).", fmt_g(diameter)));
    if let Some(rw) = ring_width.filter(|w| *w > 0.0) {
        let outer = r + rw;
        let mut ring = Blank::new(format!("{mk} FLANGE RING"), circle(outer));
        ring.holes.push(circle(r));
        ring.set("piece", "FLANGE RING");
        ring.set_f64("inner_dia", diameter);
        ring.set_f64("outer_dia", outer * 2.0);
        res.blanks.push(ring);
        res.notes.push(format!(
            "Flange ring: {}\" wide, given on the item - not a shop standard (no width for a tap flange ring or an end-cap reinforcing ring exists in the standards); VERIFY against a real ring before cutting.",
            fmt_g(rw)
        ));
    }
    res.warnings.push("first-article VERIFY: no reference cut part exists for a standalone round end cap disc or flange ring.".into());
    Ok(res)
}

fn output(item: &Item, res: Result<PatternResult, String>, mark: &str) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let res = res.map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}

fn mark_of(item: &Item, default: &str) -> String {
    item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(default).to_string()
}

/// The standalone round collar as a job item.
pub fn round_collar_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let fp = fit_params(item);
    let mark = mark_of(item, "COLLAR");
    let pieces = requested_pieces(fp.get("girth_pieces"), "COLLAR").map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let res = round_collar(item_diameter(item), std, &mark, item_num(item, "length"), opt_num(fp.get("collar_lap")), pieces);
    output(item, res, &mark)
}

/// The round coupling (sleeve) as a job item: lap-weld seam and raw ends by default.
pub fn round_coupling_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let err = |e: String| JobError::new(format!("{name}: {e}"));
    let length = item_num(item, "length").ok_or_else(|| err("no length was given - this fitting needs its length (in inches)".into()))?;
    let p = DuctParams {
        width: 0.0,
        depth: 0.0,
        length,
        gauge: item_gauge(item),
        gauge_table: gauge_table_key(item, std),
        seam: item_str(item, "seam", "lap_weld").to_string(),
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
    let mark = mark_of(item, "SLEEVE");
    let pieces = requested_pieces(fit_params(item).get("girth_pieces"), "BODY").map_err(err)?;
    output(item, round_coupling(item_diameter(item), &p, std, &mark, pieces), &mark)
}

/// The round end cap as a job item.
pub fn round_cap_blanks(item: &Item, _std: &Standards) -> Result<ItemOutput, JobError> {
    let mark = mark_of(item, "CAP");
    output(item, round_end_cap(item_diameter(item), opt_num(fit_params(item).get("ring_width")), &mark), &mark)
}
