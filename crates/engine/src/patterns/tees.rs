//! Rectangular tees and crosses.
//!
//! A branch smaller than the trunk face it sits on is a TAP: the body is an ordinary
//! one-piece straight trunk (its seam kept off the branch's face pair) with the
//! branch's net footprint cut as a square-cornered hole in that face, and each branch
//! is a one-piece straight stub whose attach end is extended by the seam's male tab
//! (`allow_b`). A branch as tall as its face is a BULLHEAD (`tee_bullhead`): one tee
//! body whose cheeks become the trunk top and bottom. `fit_params.construction` (auto |
//! tap | bullhead) forces either. A cross puts the second branch on the opposite face.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str, num_value};
use crate::params::DuctParams;
use crate::patterns::straight_rect::straight_rect;
use crate::patterns::tee_bullhead::bullhead;
use crate::pipeline::{ItemOutput, end_inset, expand_qty, fmt_typed, gauge_table_key};
use crate::standards::{Obj, Standards, as_f64, num};
use serde_json::{Map, Value};

const FACES: [&str; 4] = ["width1", "width2", "depth1", "depth2"];

fn axis_of(face: &str) -> Result<&'static str, String> {
    if !FACES.contains(&face) {
        return Err(format!("branch_face '{face}' must be one of {FACES:?}"));
    }
    Ok(if face.starts_with("width") { "width" } else { "depth" })
}

fn opposite(face: &str) -> &'static str {
    match face {
        "width1" => "width2",
        "width2" => "width1",
        "depth1" => "depth2",
        _ => "depth1",
    }
}

fn seam_side_for(axis: &str) -> &'static str {
    if axis == "width" { "depth" } else { "width" }
}

pub(crate) fn flange_depth(v: Option<&Value>) -> Result<Option<f64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => as_f64(v).map(Some).ok_or_else(|| format!("flange depth {v} is not a number")),
    }
}

fn fnum(fit: &Obj, key: &str) -> Option<f64> {
    fit.get(key).and_then(as_f64)
}

/// `fit[key] or default` (a missing, null, zero or empty value takes the default).
fn fnum_or(fit: &Obj, key: &str, default: f64) -> f64 {
    match fnum(fit, key) {
        Some(v) if v != 0.0 => v,
        _ => default,
    }
}

fn fstr<'a>(fit: &'a Obj, key: &str, default: &'a str) -> &'a str {
    fit.get(key).and_then(Value::as_str).unwrap_or(default)
}

/// The x range of the face the branch sits on, on the one-piece trunk wrap.
fn face_x_range(body: &Blank, face: &str) -> Result<(f64, f64), String> {
    let flats: Vec<(f64, f64)> = body
        .meta
        .get("segments")
        .and_then(Value::as_array)
        .map(|segs| segs.iter().filter(|s| s[0] == "flat").map(|s| (s[1].as_f64().unwrap_or(0.0), s[2].as_f64().unwrap_or(0.0))).collect())
        .unwrap_or_default();
    if flats.len() != 4 {
        return Err(format!("expected 4 flat sides on a one_piece trunk wrap, got {}", flats.len()));
    }
    Ok(flats[if matches!(face, "width1" | "depth1") { 1 } else { 3 }])
}

fn hole(body: &Blank, face: &str, trunk_length: f64, a_start: f64, bw: f64, bd: f64, offset: f64, tag: &str) -> Result<Path, String> {
    let (x0, x1) = face_x_range(body, face)?;
    let span = x1 - x0;
    if bw <= 0.0 || bd <= 0.0 {
        return Err(format!("{tag}: branch_width/branch_depth must be positive"));
    }
    if bw >= span {
        return Err(format!("{tag}: branch_width {}\" does not fit the {}\" {face} face", fmt_g(bw), fmt_g(span)));
    }
    if bd >= trunk_length {
        return Err(format!("{tag}: branch_depth {}\" does not fit inside the {}\" trunk length", fmt_g(bd), fmt_g(trunk_length)));
    }
    let cx = (x0 + x1) / 2.0;
    let cy = a_start + trunk_length / 2.0 + offset;
    let (y_lo, y_hi) = (cy - bd / 2.0, cy + bd / 2.0);
    if y_lo < a_start - 1e-9 || y_hi > a_start + trunk_length + 1e-9 {
        return Err(format!(
            "{tag}: branch_offset {}\" pushes the {}\" branch footprint past the trunk's own end-connector plane - reduce the offset or lengthen the trunk",
            fmt_g(offset),
            fmt_g(bd)
        ));
    }
    Ok(Path::rect(cx - bw / 2.0, y_lo, bw, bd))
}

pub(crate) fn params(item: &Item, std: &Standards, width: f64, depth: f64, length: f64, ends: (&str, &str), depths: (Option<f64>, Option<f64>), seam_side: &str) -> DuctParams {
    DuctParams {
        width,
        depth,
        length,
        gauge: item_str(item, "gauge", "24").to_string(),
        gauge_table: gauge_table_key(item, std),
        seam: item_str(item, "seam", "pittsburgh").to_string(),
        end_a: ends.0.to_string(),
        end_b: ends.1.to_string(),
        end_a_depth: depths.0,
        end_b_depth: depths.1,
        construction: "one_piece".into(),
        seam_side: seam_side.into(),
        bend_model: item_str(item, "bend_model", "none").to_string(),
        seam_hand: "auto".into(),
        pocket_on: "auto".into(),
        name: String::new(),
        ..Default::default()
    }
}

/// The straight branch stub, its attach end extended by the seam's male tab.
pub(crate) fn branch_blank(item: &Item, std: &Standards, bw: f64, bd: f64, bl: f64, end: &str, end_depth: Option<f64>, name: &str) -> Result<Blank, String> {
    let p = params(item, std, bw, bd, bl, (end, "raw"), (end_depth, None), "width");
    let res = straight_rect(&p, std)?;
    let b = &res.blanks[0];
    let tab = num(std.seam(&p.seam)?, "allow_b", 0.0);
    let girth = b.meta_f64("girth").unwrap_or(0.0);
    let new_height = b.meta_f64("height").unwrap_or(0.0) + tab;
    let mut out = Blank::new(name, Path::rect(0.0, 0.0, girth, new_height));
    out.bend_lines = b.bend_lines.iter().map(|l| Line::new(Pt::new(l.a.x, 0.0), Pt::new(l.b.x, new_height))).collect();
    out.meta = b.meta.clone();
    out.set_f64("height", new_height);
    out.set_f64("attach_tab", tab);
    Ok(out)
}

/// The seam map of a trunk with holes and branch collars: the BODY's and each branch's
/// own one-piece lock (pocket one girth end, tab the other), and each branch's ATTACH
/// edge - the male tab past its net end - against the hole it sits in. The hole is cut
/// to the branch's net footprint with no pocket, so that joint is [tab, plain].
/// `branches` = (blank index, its hole, the hole edge's name).
pub(crate) fn tap_seam_map(blanks: &mut [Blank], body: usize, branches: &[(usize, Path, String)], std: &Standards, key: &str) -> Result<Vec<Value>, String> {
    use crate::seam_map::{EdgeOpts, edges_of, pair, role_kind, seam_edge, set_edges};
    let seam = std.seam(key)?;
    let mut pairs = Vec::new();
    let mut own: Vec<(usize, Vec<Value>)> = Vec::new();
    for i in std::iter::once(body).chain(branches.iter().map(|b| b.0)) {
        let name = blanks[i].name.clone();
        let mut es = edges_of(&blanks[i]);
        for e in &mut es {
            e["piece"] = Value::String(name.clone());
        }
        if es.len() == 2 {
            pairs.push(pair((&name, "right"), (&name, "left")));
        }
        own.push((i, es));
    }
    for (bi, hole, hname) in branches {
        let br = &blanks[*bi];
        let segs = br.meta.get("segments").and_then(Value::as_array).cloned().unwrap_or_default();
        let seam_len = |s: Option<&Value>| s.filter(|s| s[0].as_str() == Some("seam")).map_or(0.0, |s| s[2].as_f64().unwrap_or(0.0) - s[1].as_f64().unwrap_or(0.0));
        let (lead_in, lead_out) = (seam_len(segs.first()), seam_len(segs.last()));
        let tab = br.meta_f64("attach_tab").unwrap_or(0.0);
        let g = br.meta_f64("girth").unwrap_or(0.0);
        let y_net = br.meta_f64("height").unwrap_or(0.0) - tab;
        let attach = seam_edge(&br.name, "attach", role_kind(seam, 'b', key), key, tab, None, &[(lead_in, y_net), (g - lead_out, y_net)], &EdgeOpts { out: Some((0.0, 1.0)), ..Default::default() })?;
        let mut pts: Vec<(f64, f64)> = hole.entities.iter().map(|e| { let a = e.endpoints().0; (a.x, a.y) }).collect();
        pts.push(pts[0]);
        let n = (pts.len() - 1) as f64;
        let cx = crate::patterns::gap2::loft::py_sum(pts[..pts.len() - 1].iter().map(|p| p.0)) / n;
        let cy = crate::patterns::gap2::loft::py_sum(pts[..pts.len() - 1].iter().map(|p| p.1)) / n;
        let body_name = blanks[body].name.clone();
        let hole_edge = seam_edge(&body_name, hname, "plain", key, 0.0, None, &pts, &EdgeOpts { inside: Some((cx, cy)), ..Default::default() })?;
        pairs.push(pair((&blanks[*bi].name, "attach"), (&body_name, hname)));
        own.iter_mut().find(|o| o.0 == *bi).unwrap().1.push(attach);
        own.iter_mut().find(|o| o.0 == body).unwrap().1.push(hole_edge);
    }
    for (i, es) in own {
        set_edges(&mut blanks[i], es);
    }
    crate::seam_map::link(blanks, &pairs, key)
}

/// The trunk wrap (BODY) with its seam off the branch's face pair.
fn common_body(item: &Item, std: &Standards, axis: &str) -> Result<(DuctParams, PatternResult, Blank), String> {
    let need = "tee_rect needs trunk width/depth/length";
    let (w, d, l) = (item_num(item, "width").ok_or(need)?, item_num(item, "depth").ok_or(need)?, item_num(item, "length").ok_or(need)?);
    let depths = (flange_depth(item.get("end_a_flange"))?, flange_depth(item.get("end_b_flange"))?);
    let ends = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let p = params(item, std, w, d, l, ends, depths, seam_side_for(axis));
    let res = straight_rect(&p, std)?;
    let mut body = res.blanks[0].clone();
    body.name = "BODY".into();
    Ok((p, res, body))
}

/// A full-height branch is a bullhead: the bullhead's own item, or `None` for a tap.
fn bullhead_item(item: &Item, construction: Option<&Value>, branch_flange: Option<&Value>, axis: &str, bw: f64, bd: f64, bl: f64, off: f64, end: &str) -> Result<Option<Obj>, String> {
    let need = "tee_rect needs trunk width/depth/length";
    let (w, d) = (item_num(item, "width").ok_or(need)?, item_num(item, "depth").ok_or(need)?);
    let (span, other) = if axis == "width" { (w, d) } else { (d, w) };
    let con = construction.and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("auto").to_lowercase();
    if bw > span + 1e-6 {
        return Err(format!("branch {}\" is wider than the {}\" trunk face it sits on", fmt_g(bw), fmt_g(span)));
    }
    let full = (bw - span).abs() <= 1e-6;
    if con == "tap" || (con == "auto" && !full) {
        return Ok(None);
    }
    if con != "auto" && con != "bullhead" {
        return Err("construction must be auto, bullhead or tap".into());
    }
    if !full {
        return Err(format!("a bullhead needs the branch as tall as the trunk face ({}\"), got {}\"", fmt_g(span), fmt_g(bw)));
    }
    let mut out = Map::new();
    out.insert("trunk_w".into(), num_value(other));
    out.insert("depth".into(), num_value(span));
    out.insert("length".into(), item.get("length").cloned().unwrap_or(Value::Null));
    out.insert("branch_w".into(), num_value(bd));
    out.insert("branch_length".into(), num_value(bl));
    out.insert("branch_offset".into(), num_value(off));
    out.insert("branch_end".into(), Value::String(end.into()));
    out.insert("branch_flange".into(), branch_flange.cloned().unwrap_or(Value::Null));
    for (k, dflt) in [("seam", "pittsburgh"), ("end_a", "s_and_drive"), ("end_b", "s_and_drive")] {
        out.insert(k.into(), Value::String(item_str(item, k, dflt).into()));
    }
    for k in ["end_a_flange", "end_b_flange"] {
        out.insert(k.into(), item.get(k).cloned().unwrap_or(Value::Null));
    }
    Ok(Some(out))
}

/// The rect tee: BODY + BRANCH (or the bullhead tee).
pub fn tee_rect(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let need = "tee_rect needs fit_params.branch_width/branch_depth/branch_length";
    let bw = fnum(&fit, "branch_width").ok_or(need)?;
    let bd = fnum(&fit, "branch_depth").ok_or(need)?;
    let bl = fnum(&fit, "branch_length").ok_or(need)?;
    let end = fstr(&fit, "branch_end", "s_and_drive");
    let end_depth = flange_depth(fit.get("branch_flange"))?;
    let face = fstr(&fit, "branch_face", "width1");
    let off = fnum(&fit, "branch_offset").unwrap_or(0.0);
    let axis = axis_of(face)?;
    if let Some(bh) = bullhead_item(item, fit.get("construction"), fit.get("branch_flange"), axis, bw, bd, bl, off, end)? {
        return bullhead(&bh, std, false);
    }
    let (p, body_res, mut body) = common_body(item, std, axis)?;
    let h = hole(&body, face, p.length, p.end_allowances(std)?.0, bw, bd, off, "branch")?;
    body.holes = vec![h.clone()];
    let branch = branch_blank(item, std, bw, bd, bl, end, end_depth, "BRANCH")?;
    let mut res = PatternResult::new("tee_rect");
    res.notes = body_res.notes.clone();
    res.notes.push(format!(
        "Rect tee: {}\"x{}\" trunk ({}\" long) with a {}\"x{}\" branch on the {face} face, offset {}\" from mid-length.",
        fmt_g(p.width),
        fmt_g(p.depth),
        fmt_g(p.length),
        fmt_g(bw),
        fmt_g(bd),
        fmt_g(off)
    ));
    res.notes.push("Hole cut to the branch's NET footprint, square corners (matches the only confirmed variant, the 'Square Throat / Square Heel Tee') \u{2014} no fold/lip modeled on the body side. No radius-throat/radius-heel variant is implemented.".into());
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    res.warnings.push("VERIFY: limited reference data. There is no reference cut-metal geometry for any tee/cross/wye/pants. The branch-to-body male-tab/female-pocket convention is INFERRED by analogy to the radius elbow's construction-standard sect.4.2 cheek/wrapper rule — not measured. First-article this fitting before cutting.".into());
    res.blanks = vec![body, branch];
    res.joints = tap_seam_map(&mut res.blanks, 0, &[(1, h, "hole".into())], std, &p.seam)?;
    res.construction = Some("tap".into());
    Ok(res)
}

/// The rect cross: BODY + BRANCH1 + BRANCH2 on opposite faces (or the bullhead cross).
pub fn cross_rect(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let fit = fit_params(item);
    let need = "cross_rect needs fit_params.branch_width/branch_depth/branch_length";
    let b1w = fnum(&fit, "branch_width").ok_or(need)?;
    let b1d = fnum(&fit, "branch_depth").ok_or(need)?;
    let b1l = fnum(&fit, "branch_length").ok_or(need)?;
    let b1_end = fstr(&fit, "branch_end", "s_and_drive");
    let b1_depth = flange_depth(fit.get("branch_flange"))?;
    let face1 = fstr(&fit, "branch_face", "width1");
    let b1_off = fnum(&fit, "branch_offset").unwrap_or(0.0);
    let face2 = opposite(face1);
    let b2w = fnum_or(&fit, "branch2_width", b1w);
    let b2d = fnum_or(&fit, "branch2_depth", b1d);
    let b2l = fnum_or(&fit, "branch2_length", b1l);
    let b2_end = fit.get("branch2_end").and_then(Value::as_str).unwrap_or(b1_end);
    let b2_depth = match fit.get("branch2_flange") {
        Some(v) if !v.is_null() => flange_depth(Some(v))?,
        _ if fit.get("branch2_end").is_none_or(Value::is_null) => b1_depth,
        _ => None,
    };
    let b2_off = match fit.get("branch2_offset") {
        None | Some(Value::Null) => b1_off,
        Some(Value::String(s)) if s.is_empty() => b1_off,
        Some(v) => as_f64(v).ok_or("branch2_offset is not a number")?,
    };
    let axis = axis_of(face1)?;
    let con = fit.get("construction");
    let full1 = bullhead_item(item, con, None, axis, b1w, b1d, b1l, b1_off, b1_end)?;
    let full2 = bullhead_item(item, con, None, axis, b2w, b2d, b2l, b2_off, b2_end)?;
    if full1.is_some() != full2.is_some() {
        return Err("cross_rect: one branch is full height (a bullhead) and the other is not - build the full-height one as a bullhead tee and tap the other".into());
    }
    if let Some(mut bh) = full1 {
        bh.insert("branch2_w".into(), num_value(b2d));
        bh.insert("branch2_length".into(), num_value(b2l));
        bh.insert("branch2_offset".into(), num_value(b2_off));
        bh.insert("branch2_end".into(), Value::String(b2_end.into()));
        bh.insert("branch2_flange".into(), fit.get("branch2_flange").cloned().unwrap_or(Value::Null));
        return bullhead(&bh, std, true);
    }
    let (p, body_res, mut body) = common_body(item, std, axis)?;
    let a_start = p.end_allowances(std)?.0;
    let h1 = hole(&body, face1, p.length, a_start, b1w, b1d, b1_off, "branch1")?;
    let h2 = hole(&body, face2, p.length, a_start, b2w, b2d, b2_off, "branch2")?;
    let (ba, bb) = (h1.bbox(), h2.bbox());
    if !(ba[2] <= bb[0] || bb[2] <= ba[0]) {
        return Err("cross_rect: the two branch holes overlap in the unrolled flat pattern - they must land on opposite faces".into());
    }
    body.holes = vec![h1.clone(), h2.clone()];
    let br1 = branch_blank(item, std, b1w, b1d, b1l, b1_end, b1_depth, "BRANCH1")?;
    let br2 = branch_blank(item, std, b2w, b2d, b2l, b2_end, b2_depth, "BRANCH2")?;
    let mut res = PatternResult::new("cross_rect");
    res.notes = body_res.notes.clone();
    res.notes.push(format!(
        "Rect cross: {}\"x{}\" trunk ({}\" long) with a {}\"x{}\" branch on {face1} and a {}\"x{}\" branch directly opposite on {face2}.",
        fmt_g(p.width),
        fmt_g(p.depth),
        fmt_g(p.length),
        fmt_g(b1w),
        fmt_g(b1d),
        fmt_g(b2w),
        fmt_g(b2d)
    ));
    res.notes.push("Both holes cut to their branch's NET footprint, square corners \u{2014} same posture as tee_rect (see its docstring); no corner-radius variant is implemented.".into());
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    res.warnings.push("VERIFY: limited reference data, more so than tee_rect: there is no reference cut-metal geometry for the cross family. This module is a clean parameterization of tee_rect's own construction, which is itself only partly confirmed. Do not cut from this without a first article and confirmation that a cross is built this way.".into());
    res.blanks = vec![body, br1, br2];
    res.joints = tap_seam_map(&mut res.blanks, 0, &[(1, h1, "hole1".into()), (2, h2, "hole2".into())], std, &p.seam)?;
    res.construction = Some("tap".into());
    Ok(res)
}

/// A full-height branch's length is measured from the trunk's throat line to the
/// branch opening, so it takes the branch end's design inset.
fn bullhead_branch_inset(item: &Item, std: &Standards) -> Result<Item, JobError> {
    let mut fit = fit_params(item);
    if fit.get("construction").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("auto").to_lowercase() == "tap" {
        return Ok(item.clone());
    }
    let face = fit.get("branch_face").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("width1");
    let Some(span) = item_num(item, if face.starts_with("width") { "width" } else { "depth" }) else {
        return Ok(item.clone());
    };
    let bw = fnum(&fit, "branch_width").unwrap_or(0.0);
    if (bw - span).abs() > 1e-6 {
        return Ok(item.clone());
    }
    let mut changed = false;
    for (lk, ek) in [("branch_length", "branch_end"), ("branch2_length", "branch2_end")] {
        let v = fnum(&fit, lk).unwrap_or(0.0);
        if v <= 0.0 {
            continue;
        }
        let key = [ek, "branch_end"].iter().find_map(|k| fit.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty())).unwrap_or("s_and_drive").to_string();
        let ins = end_inset(std, &key);
        if ins > 0.0 {
            if v - ins <= 0.0 {
                let what = if lk == "branch_length" { "branch length" } else { "second branch length" };
                return Err(JobError::new(format!(
                    "{}: {what} {} is too short for its connector - the connector design inset takes {} off it, so it must be more than {}",
                    item_str(item, "name", "item"),
                    fmt_typed(v),
                    shop_inches(ins),
                    shop_inches(ins)
                )));
            }
            fit.insert(lk.into(), num_value(v - ins));
            changed = true;
        }
    }
    let mut out = item.clone();
    if changed {
        out.insert("fit_params".into(), Value::Object(fit));
    }
    Ok(out)
}

fn tee_output(item: &Item, std: &Standards, cross: bool) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let norm = bullhead_branch_inset(item, std)?;
    let res = if cross { cross_rect(&norm, std) } else { tee_rect(&norm, std) };
    let mut res = res.map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if cross {
        res.warnings.push("LOUDER VERIFY: cross_rect has no reference cut-metal geometry for any cross fitting - strictly less reference data than tee_rect. Do NOT cut a production run from this without confirming that a cross is built this way.".into());
    }
    let mark = item.get("name").and_then(Value::as_str).unwrap_or(if cross { "CROSS" } else { "TEE" }).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}

/// The rect tee as a job item.
pub fn tee_rect_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    tee_output(item, std, false)
}

/// The rect cross as a job item.
pub fn cross_rect_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    tee_output(item, std, true)
}
