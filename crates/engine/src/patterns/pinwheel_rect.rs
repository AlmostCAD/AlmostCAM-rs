//! The broke-pinwheel straight: four flat broke panels (two of the width face, two of
//! the depth face), each a full duct face with a corner leg (`cam.broke_pinwheel.landing`)
//! at each girth end that brakes 90 degrees at the duct corner and laps onto the next
//! face. The span edges carry the flange allowance with kite fold-notches at each
//! corner brake (45 degree chamfer + splay to an allowance-deep apex) and allowance-deep
//! corner insets closed by `cam.taper_deg` diagonals. No longitudinal seam.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, fmt_g, item_num, item_str};
use crate::notch_designer::band_points;
use crate::standards::{Obj, Standards, num};

pub(crate) const FLANGE_ENDS: [&str; 2] = ["tdf", "tdc"];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spec {
    pub landing: f64,
    pub inset_len: f64,
    pub allow: f64,
    pub chamfer: f64,
    pub splay_deg: f64,
    pub diag_deg: f64,
}

pub(crate) fn spec_of(std: &Standards, end: &Obj) -> Spec {
    let bp = std.cam().get("broke_pinwheel").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    Spec {
        landing: num(&bp, "landing", 3.25),
        inset_len: num(&bp, "inset_len", 2.5),
        allow: num(end, "allow", 1.25),
        chamfer: num(end, "notch_chamfer_45", 0.313),
        splay_deg: num(end, "notch_splay_deg", 5.0),
        diag_deg: std.cam_num("taper_deg", 10.0),
    }
}

/// (allowance, chamfer, inset diagonal run, kite taper run) of one flange edge.
fn edge_geom(s: &Spec) -> Result<(f64, f64, f64, f64), String> {
    let d = s.allow;
    let diag_dx = d * s.diag_deg.to_radians().tan();
    let taper_dx = (d - s.chamfer) * s.splay_deg.to_radians().tan();
    if taper_dx < 0.0 {
        return Err(format!("flange chamfer {}\" exceeds allowance {}\"", fmt_g(s.chamfer), fmt_g(d)));
    }
    Ok((d, s.chamfer, diag_dx, taper_dx))
}

/// On a deep flange the corner-inset diagonal ends past the start of the kite notch;
/// where they cross the two cuts are one. (kite start, how far below the edge they meet).
pub(crate) fn corner_merge(s: &Spec) -> Result<Option<(f64, f64)>, String> {
    let (d, chamfer, diag_dx, taper_dx) = edge_geom(s)?;
    let k0 = s.landing - taper_dx - chamfer;
    let over = s.inset_len + diag_dx - k0;
    if over <= 1e-9 {
        return Ok(None);
    }
    let u = over / (1.0 + s.diag_deg.to_radians().tan());
    if u > chamfer + 1e-9 {
        return Err(format!("a {}\" flange is too deep for the broke pinwheel: the corner inset runs past the fold notch's chamfer", fmt_g(d)));
    }
    Ok(Some((k0, u)))
}

pub(crate) fn panel_outline(face: f64, span: f64, s: &Spec, st: &Spec, end_a: Option<&Obj>, end_b: Option<&Obj>) -> Result<Vec<Pt>, String> {
    let (landing, inset_len) = (s.landing, s.inset_len);
    let (db, chb, ddb, tdb) = edge_geom(s)?;
    let (dt, cht, ddt, tdt) = edge_geom(st)?;
    if face <= 0.0 {
        return Err(format!("face {}\" must be positive", fmt_g(face)));
    }
    if span - db - dt <= 0.0 {
        return Err(format!("length leaves no core between the two {}\" / {}\" flange allowances", fmt_g(db), fmt_g(dt)));
    }
    let g = face + 2.0 * landing;
    let sp = span;
    let p = Pt::new;
    let mut top = vec![
        p(0.0, sp - dt),
        p(inset_len, sp - dt),
        p(inset_len + ddt, sp),
        p(landing - tdt - cht, sp),
        p(landing - tdt, sp - cht),
        p(landing, sp - dt),
        p(landing + tdt, sp - cht),
        p(landing + tdt + cht, sp),
        p(g - landing - tdt - cht, sp),
        p(g - landing - tdt, sp - cht),
        p(g - landing, sp - dt),
        p(g - landing + tdt, sp - cht),
        p(g - landing + tdt + cht, sp),
        p(g - inset_len - ddt, sp),
        p(g - inset_len, sp - dt),
    ];
    let right = [p(g, sp - dt), p(g, db)];
    let mut bottom = vec![
        p(g - inset_len, db),
        p(g - inset_len - ddb, 0.0),
        p(g - landing + tdb + chb, 0.0),
        p(g - landing + tdb, chb),
        p(g - landing, db),
        p(g - landing - tdb, chb),
        p(g - landing - tdb - chb, 0.0),
        p(landing + tdb + chb, 0.0),
        p(landing + tdb, chb),
        p(landing, db),
        p(landing - tdb, chb),
        p(landing - tdb - chb, 0.0),
        p(inset_len + ddb, 0.0),
        p(inset_len, db),
    ];
    let left = [p(0.0, db)];
    if let Some((k0, u)) = corner_merge(st)? {
        let mut t = top[..2].to_vec();
        t.push(p(k0 + u, sp - u));
        t.extend_from_slice(&top[4..12]);
        t.push(p(g - k0 - u, sp - u));
        t.extend_from_slice(&top[14..]);
        top = t;
    }
    if let Some((k0, u)) = corner_merge(s)? {
        let mut b = bottom[..1].to_vec();
        b.push(p(g - k0 - u, u));
        b.extend_from_slice(&bottom[3..11]);
        b.push(p(k0 + u, u));
        b.extend_from_slice(&bottom[13..]);
        bottom = b;
    }
    // drawn corners: the panel's girth-end corners carry no seam strip, so the
    // connector's plain drawing is cut from the fold-line corner out to the flange edge
    // in place of the inset + diagonal (and the merged corner)
    let tl = band_points(end_b, "plain", p(0.0, sp - dt), (1.0, 0.0), (0.0, 1.0), dt);
    let tr = band_points(end_b, "plain", p(g, sp - dt), (-1.0, 0.0), (0.0, 1.0), dt);
    if tl.is_some() || tr.is_some() {
        let mid = [
            p(landing - tdt - cht, sp),
            p(landing - tdt, sp - cht),
            p(landing, sp - dt),
            p(landing + tdt, sp - cht),
            p(landing + tdt + cht, sp),
            p(g - landing - tdt - cht, sp),
            p(g - landing - tdt, sp - cht),
            p(g - landing, sp - dt),
            p(g - landing + tdt, sp - cht),
            p(g - landing + tdt + cht, sp),
        ];
        let mut t = match tl {
            Some(v) => std::iter::once(p(0.0, sp - dt)).chain(v).collect(),
            None => vec![p(0.0, sp - dt), p(inset_len, sp - dt), p(inset_len + ddt, sp)],
        };
        t.extend(mid);
        match tr {
            Some(v) => t.extend(v.into_iter().rev()),
            None => t.extend([p(g - inset_len - ddt, sp), p(g - inset_len, sp - dt)]),
        }
        top = t;
    }
    let br = band_points(end_a, "plain", p(g, db), (-1.0, 0.0), (0.0, -1.0), db);
    let bl = band_points(end_a, "plain", p(0.0, db), (1.0, 0.0), (0.0, -1.0), db);
    if br.is_some() || bl.is_some() {
        let mid = [
            p(g - landing + tdb + chb, 0.0),
            p(g - landing + tdb, chb),
            p(g - landing, db),
            p(g - landing - tdb, chb),
            p(g - landing - tdb - chb, 0.0),
            p(landing + tdb + chb, 0.0),
            p(landing + tdb, chb),
            p(landing, db),
            p(landing - tdb, chb),
            p(landing - tdb - chb, 0.0),
        ];
        let mut b = br.unwrap_or_else(|| vec![p(g - inset_len, db), p(g - inset_len - ddb, 0.0)]);
        b.extend(mid);
        match bl {
            Some(v) => b.extend(v.into_iter().rev()),
            None => b.extend([p(inset_len + ddb, 0.0), p(inset_len, db)]),
        }
        bottom = b;
    }
    let pts: Vec<Pt> = top.into_iter().chain(right).chain(bottom).chain(left).collect();
    let mut clean = vec![pts[0]];
    for q in &pts[1..] {
        let last = clean[clean.len() - 1];
        if (q.x - last.x).abs() > 1e-9 || (q.y - last.y).abs() > 1e-9 {
            clean.push(*q);
        }
    }
    if clean.len() > 1 {
        let (f, l) = (clean[0], clean[clean.len() - 1]);
        if (f.x - l.x).abs() <= 1e-9 && (f.y - l.y).abs() <= 1e-9 {
            clean.pop();
        }
    }
    Ok(clean)
}

/// The four panels of a broke-pinwheel straight (final outlines, no notch pass).
pub fn pinwheel_rect(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let w = item_num(item, "width").ok_or("width")?;
    let d = item_num(item, "depth").ok_or("depth")?;
    let length = item_num(item, "length").ok_or("length")?;
    if w.min(d).min(length) <= 0.0 {
        return Err("pinwheel needs positive width/depth/length".into());
    }
    let (ka, kb) = (item_str(item, "end_a", "tdf"), item_str(item, "end_b", "tdf"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    let mut res = PatternResult::new("pinwheel_rect");
    if !FLANGE_ENDS.contains(&ka) || !FLANGE_ENDS.contains(&kb) {
        res.warnings.push(format!(
            "pinwheel: checked against TDF-class ends only; ends '{ka}'/'{kb}' are outside it — VERIFY the first article."
        ));
    }
    if (num(ea, "allow", 0.0) - num(eb, "allow", 0.0)).abs() > 1e-9 {
        res.warnings.push(
            "pinwheel: ends with different allowances have no reference part (every reference piece is symmetric) — the span uses each end's own allowance; VERIFY the first article."
                .into(),
        );
    }
    let (s, sb) = (spec_of(std, ea), spec_of(std, eb));
    let allow_b = num(eb, "allow", s.allow);
    let span = length + s.allow + allow_b;
    let deep: Vec<f64> = [s, sb].iter().filter(|e| matches!(corner_merge(e), Ok(Some(_)))).map(|e| e.allow).collect();
    if let Some(m) = deep.iter().cloned().reduce(f64::max) {
        res.warnings.push(format!(
            "pinwheel: at a {}\" flange the corner inset meets the corner fold notch, so the two are cut as one where they cross - no reference part has this flange; VERIFY the first article.",
            fmt_g(m)
        ));
    }
    for (name, face) in [("PANEL-W1", w), ("PANEL-W2", w), ("PANEL-D1", d), ("PANEL-D2", d)] {
        let pts = panel_outline(face, span, &s, &sb, Some(ea), Some(eb))?;
        let landing = s.landing;
        let girth = face + 2.0 * landing;
        let mut b = Blank::new(name, Path::polygon(&pts));
        b.bend_lines = vec![
            Line::new(Pt::new(landing, s.allow), Pt::new(landing, span - allow_b)),
            Line::new(Pt::new(girth - landing, s.allow), Pt::new(girth - landing, span - allow_b)),
            Line::new(Pt::new(0.0, s.allow), Pt::new(girth, s.allow)),
            Line::new(Pt::new(0.0, span - allow_b), Pt::new(girth, span - allow_b)),
        ];
        b.set_f64("face", face);
        b.set_f64("girth", (girth * 1e4).round() / 1e4);
        b.set_f64("span", (span * 1e4).round() / 1e4);
        b.set_f64("corner_leg", landing);
        res.blanks.push(b);
    }
    res.notes.push(format!(
        "Straight rect {}x{} x {}\" - 4-piece broke pinwheel: each face + two 3.25\" corner legs braked at the corners, no longitudinal seam",
        fmt_g(w),
        fmt_g(d),
        fmt_g(length)
    ));
    res.warnings.push(
        "pinwheel: item width/depth map to the cut flat middles verbatim - whether the shop's ordered nominal carries a corner bend deduction is unresolved (needs one order cross reference). VERIFY the first article's finished outside dimensions."
            .into(),
    );
    res.warnings.push("pinwheel: checked against real cut parts (30 contours, <=0.001\" every vertex)".into());
    res.construction = Some("pinwheel".into());
    Ok(res)
}
