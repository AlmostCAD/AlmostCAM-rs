//! Round gored (mitered) elbow: the parallel-line development of a cylinder cut by
//! equally stepped miter planes.
//!
//! divisions = pieces x 2 - 2; u = turn / divisions (the end gore's miter angle); throat
//! radius Rt, heel Rh = Rt + D, centreline Rc = Rt + D/2; stretchout C = D x
//! circle_constant. Round the girth (psi = 0 at the seam, +90 heel, -90 throat) the cut
//! curve is h(psi) = (Rc + D/2 sin psi) tan u. An end gore runs from its flat connector
//! edge (less the end's allowance) up to h; a middle gore is two end gores back to back,
//! from h_max - h to h_max + h. The longitudinal seam's allowances are plain flaps at
//! x = 0 and x = C. Every result is first article (no reference cut part exists).

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_str};
use crate::patterns::girth::{cut_periodic, girth_mark, gore_positions, piece_meta, piece_widths, requested_pieces, split_warning};
use crate::patterns::straight_round::item_diameter;
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Standards, as_f64, num, text, truthy};
use serde_json::Value;

const DEFAULT_N_PROF: usize = 360;

type P2 = (f64, f64);

fn gore_path(bottom: &[P2], top: &[P2], a_allow: f64, b_allow: f64) -> Path {
    let c = bottom[bottom.len() - 1].0;
    let mut pts: Vec<P2> = Vec::new();
    if a_allow > 0.0 {
        pts.push((-a_allow, bottom[0].1));
    }
    pts.extend_from_slice(bottom);
    if b_allow > 0.0 {
        pts.push((c + b_allow, bottom[bottom.len() - 1].1));
        pts.push((c + b_allow, top[top.len() - 1].1));
    }
    pts.extend(top.iter().rev().copied());
    if a_allow > 0.0 {
        pts.push((-a_allow, top[0].1));
    }
    let n = pts.len();
    let mut ents = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (b.0 - a.0).hypot(b.1 - a.1) > 1e-9 {
            ents.push(Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1)).into());
        }
    }
    Path::new(ents, true)
}

/// A witness nick cut into the flat connector edge near each corner.
fn nick_corners(p0: P2, p1: P2, depth: f64) -> Vec<P2> {
    let ((x0, y), (x1, _)) = (p0, p1);
    if x1 - x0 <= 4.0 * depth || depth <= 0.0 {
        return vec![p0, p1];
    }
    vec![(x0, y), (x0 + depth, y), (x0 + depth * 0.5, y + depth), (x0 + depth * 1.5, y), (x1 - depth * 1.5, y), (x1 - depth * 0.5, y + depth), (x1 - depth, y), (x1, y)]
}

fn fnum(fp: &serde_json::Map<String, Value>, k: &str) -> Option<f64> {
    fp.get(k).and_then(as_f64)
}

/// The gores: two end gores and `pieces - 2` middle gores, each split round the girth
/// when the item asks (`fit_params.girth_pieces`).
pub fn gored_elbow(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fp = fit_params(item);
    let d = item_diameter(item);
    let rt = fnum(&fp, "throat").unwrap_or(0.0);
    let angle = fnum(&fp, "angle").filter(|v| *v != 0.0).unwrap_or(90.0);
    let n_pieces = fnum(&fp, "pieces").filter(|v| *v != 0.0).map(|v| v.trunc() as i64).unwrap_or(5);
    let n_prof = fnum(&fp, "n_prof").filter(|v| *v != 0.0).map(|v| v.trunc() as i64).unwrap_or(DEFAULT_N_PROF as i64);
    if n_prof < 12 {
        return Err("n_prof below 12 (the handbook's own hand-drafting floor) is not a usable CNC profile resolution".into());
    }
    if d <= 0.0 {
        return Err("diameter must be positive".into());
    }
    if rt <= 0.0 {
        return Err("throat radius must be positive".into());
    }
    let (rh, rc) = (rt + d, rt + d / 2.0);
    if n_pieces < 3 {
        return Err("a gored elbow needs at least 3 pieces (2 end gores + >=1 middle)".into());
    }
    let n_pieces = n_pieces as usize;
    let divisions = n_pieces * 2 - 2;
    if !(angle > 0.0 && angle <= 180.0) {
        return Err(format!("turn angle {} out of range (0, 180]", fmt_g(angle)));
    }
    let u = angle.to_radians() / divisions as f64;
    let c = d * 2.0 * std.arc_constant();
    let seam_key = item_str(item, "seam", "grooved");
    let seam = std.seam(seam_key)?;
    let (a_allow, b_allow) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let end_a_key = item_str(item, "end_a", "raw");
    let end_b_key = item_str(item, "end_b", "raw");
    let end_a = std.end(end_a_key)?;
    let end_b = std.end(end_b_key)?;
    let nick_depth = std.cam_num("witness_nick_depth", 0.0);
    let h_of = |psi: f64| (rc + (d / 2.0) * psi.sin()) * u.tan();
    let n_prof = n_prof as usize;
    let end_top: Vec<P2> = (0..=n_prof).map(|k| (k as f64 * c / n_prof as f64, h_of(2.0 * std::f64::consts::PI * k as f64 / n_prof as f64))).collect();
    let h_max = h_of(std::f64::consts::PI / 2.0);
    let h_min = h_of(-std::f64::consts::PI / 2.0);
    let mid_bottom: Vec<P2> = end_top.iter().map(|&(x, h)| (x, h_max - h)).collect();
    let mid_top: Vec<P2> = end_top.iter().map(|&(x, h)| (x, h_max + h)).collect();
    let mut res = PatternResult::new("gored_elbow");
    res.notes = vec![
        format!(
            "Round gored elbow: {n_pieces} pieces, dia {}\", throat radius {}\", heel radius {}\", centerline radius {}\", turn {} deg.",
            fmt_g(d),
            fmt_g(rt),
            fmt_g(rh),
            fmt_g(rc),
            fmt_g(angle)
        ),
        format!("divisions={divisions}, unit angle u={:.4} deg (divisions = pieces*2-2), stretchout C={c:.4}\".", u.to_degrees()),
        format!("Cut-curve swing: throat {h_min:.4}\" .. heel {h_max:.4}\" (TANGENT form r*tan(u), not the arc form r*u)."),
        "Seams staggered 180 deg gore-to-gore is a FABRICATION/assembly instruction, not a flat-pattern change — every end gore shares one master pattern and every middle gore shares another (per the handbook); this module emits both master shapes once each and expects the shop to alternate physical orientation on assembly (recorded per-blank as meta['stagger_flip']).".into(),
    ];
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("GORE").to_string();
    let end_bottom = |end: &crate::standards::Obj, w: f64| {
        let y0 = -num(end, "allow", 0.0);
        if truthy(end.get("nick")) { nick_corners((0.0, y0), (w, y0), nick_depth) } else { vec![(0.0, y0), (w, y0)] }
    };
    let mut blanks = Vec::new();
    for idx in 0..n_pieces {
        let is_end = idx == 0 || idx == n_pieces - 1;
        let mut b = if is_end {
            let (key, end) = if idx == 0 { (end_a_key, end_a) } else { (end_b_key, end_b) };
            let mut b = Blank::new(format!("{mark} END GORE {}", idx + 1), gore_path(&end_bottom(end, c), &end_top, a_allow, b_allow));
            b.set("piece", "END_GORE");
            b.set("gore_index", idx);
            b.set("divisions", 1);
            b.set("end", key);
            b.set_f64("bbox_height_predicted", h_max + num(end, "allow", 0.0));
            b
        } else {
            let mut b = Blank::new(format!("{mark} MID GORE {}", idx + 1), gore_path(&mid_bottom, &mid_top, a_allow, b_allow));
            b.set("piece", "MID_GORE");
            b.set("gore_index", idx);
            b.set("divisions", 2);
            b.set_f64("bbox_height_predicted", 2.0 * rh * u.tan());
            b
        };
        b.set("stagger_flip", idx % 2 == 1);
        b.set("girth_class", "GORE");
        b.set("girth_axis", "x");
        blanks.push(b);
    }
    let n_split = requested_pieces(fp.get("girth_pieces"), "GORE")?;
    if n_split < 1 {
        return Err("girth pieces must be 1 or more".into());
    }
    let label = text(seam, "label", seam_key).to_string();
    if n_split > 1 {
        let seams = gore_positions(c, n_split, c / 4.0, 3.0 * c / 4.0);
        let widths = piece_widths(c, &seams);
        let mut split = Vec::new();
        for b in &blanks {
            let is_end = b.meta.get("piece").and_then(Value::as_str) == Some("END_GORE");
            let end = if b.meta.get("gore_index").and_then(Value::as_u64) == Some(0) { end_a } else { end_b };
            let top_src = if is_end { &end_top } else { &mid_top };
            for (k, (&t0, &w)) in seams.iter().zip(&widths).enumerate() {
                let top = cut_periodic(top_src, t0, t0 + w, c)?;
                let bottom = if is_end { end_bottom(end, w) } else { cut_periodic(&mid_bottom, t0, t0 + w, c)? };
                let mut nb = Blank::new(format!("{} {}", b.name, girth_mark(k + 1, n_split)), gore_path(&bottom, &top, a_allow, b_allow));
                nb.meta = b.meta.clone();
                piece_meta(&mut nb, k + 1, n_split, t0, t0 + w, c, &seams, a_allow, b_allow);
                split.push(nb);
            }
        }
        blanks = split;
        res.notes.push(format!(
            "{n_split}-PIECE GORES: every gore is cut into {n_split} equal pieces of {:.4}\" net girth, seams at {} deg from the side (heel 90, throat 270) - {n_split} {label} joints per gore.",
            c / n_split as f64,
            seams.iter().map(|s| format!("{:.1}", 360.0 * s / c)).collect::<Vec<_>>().join(", ")
        ));
    }
    res.blanks = blanks;
    res.warnings = vec![
        "MUST-CONFIRM: no reference gored-elbow blank exists. First-article REQUIRED before production — same precedent as the ogee offset.".into(),
        format!(
            "Each gore ships as its own independent bounding-box blank — this does NOT exploit the handbook's Fig. 52 complementary-curve ('fish') true-shape nesting, so it uses more stock than the shop's theoretical minimum ({:.3}\" stacked height for all pieces combined). True-shape nesting is future work.",
            divisions as f64 * rc * u.tan()
        ),
    ];
    if n_split > 1 {
        res.warnings.push(split_warning(n_split, &label));
    }
    Ok(res)
}

/// A gored elbow as a job item (one build; the girth dispatch picks the pieces).
pub fn gored_elbow_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let res = gored_elbow(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("GORE").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
