//! The rectangular hood family of the second batch: pyramid hood (a four-panel taper
//! from a big base to a smaller top, the top off to one side if asked), canopy hood (the
//! same over a vertical skirt), weather skirt (a band round a duct with a sloped apron),
//! rectangular cowl (two 90 degree elbows turned the same way, a straight between) and
//! twin roof hood (a wall box with an opening in each side wall and a pitched roof).
//!
//! The hoods and the skirt are ring-panel bodies (four Pittsburgh panels); the cowl is
//! two of the shop's radius elbows; the twin roof hood is one wrap for the walls, one
//! roof sheet folded on its ridge and two gable plates with a lip on their slanted edges.

use super::rect_boxes::{self as rb, BoxPlan, check_stock, rect_path, wrap_blank};
use super::rect_transitions::{ANY, Chk, FIRST_ARTICLE, NONNEG, POS, Res, Ring, RingAsk, cf_num, cf_str, cfg, fit_of, given, num, rect_ring, ring_panels, word_or};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt};
use crate::job::{Item, fmt_g};
use crate::patterns::gap2::loft::Frame;
use crate::standards::{Obj, Standards};
use serde_json::{Value, json};

fn defaults() -> Obj {
    let mut all = super::rect_transitions::defaults();
    let own = json!({
        "base_end": "flange_out",
        "top_end": "s_and_drive",
        "skirt_end": "hem_half",
        "band_clearance": 0.5,
        "apron_slope_deg": 30.0,
        "band_top_end": "raw",
        "roof_overhang": 1.0,
        "gable_lip": 0.75,
        "roof_pitch_deg": 30.0,
        "opening_margin": 1.0,
        "wall_end": "s_and_drive",
        "wall_top_end": "raw",
        "cowl_joint_end": "s_and_drive"
    });
    all.extend(own.as_object().unwrap().clone());
    all
}

fn cf(std: &Standards) -> Obj {
    cfg(std, "rect_hoods", &defaults())
}

/// The end a hood cuts at side `e` when the item names none.
pub fn default_end(typ: &str, e: char, std: &Standards) -> String {
    let c = cf(std);
    match (typ, e) {
        (_, 'b') => cf_str(&c, "top_end"),
        ("canopy_hood", _) => cf_str(&c, "skirt_end"),
        _ => cf_str(&c, "base_end"),
    }
}

fn ask<'a>(kind: &'a str, note: String) -> RingAsk<'a> {
    let mut a = RingAsk::new(kind, note);
    a.family = "rect_hoods";
    a.defaults = defaults();
    a.pattern = "pyramid_hood";
    a
}

fn origin() -> Frame {
    Frame::new((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)).unwrap()
}

// ---------------------------------------------------------------------------------
// pyramid and canopy hoods
// ---------------------------------------------------------------------------------

struct Hood {
    w1: f64,
    d1: f64,
    w2: f64,
    d2: f64,
    ox: f64,
    oy: f64,
    h: f64,
    skirt: f64,
}

fn hood_rings(item: &Item, canopy: bool) -> Res<(Vec<Ring>, Hood)> {
    let w1 = num(item, "width", None, Some("base width"), POS)?;
    let d1 = num(item, "depth", None, Some("base depth"), POS)?;
    let w2 = num(item, "width2", None, Some("top width"), POS)?;
    let d2 = num(item, "depth2", None, Some("top depth"), POS)?;
    let ox = num(item, "offset_x", Some(0.0), Some("offset X"), ANY)?;
    let oy = num(item, "offset_y", Some(0.0), Some("offset Y"), ANY)?;
    if w2 > w1 + 1e-9 || d2 > d1 + 1e-9 {
        return Err(format!(
            "a hood narrows to its top: the top {} x {} is bigger than the base {} x {} - swap the two, or cut a transition",
            shop_inches(w2),
            shop_inches(d2),
            shop_inches(w1),
            shop_inches(d1)
        ));
    }
    if ox.abs() > (w1 - w2) / 2.0 + 1e-9 || oy.abs() > (d1 - d2) / 2.0 + 1e-9 {
        return Err(format!(
            "the top is off by {} / {} but the base only leaves {} / {} each way - the top would hang past the base; offset it less or make the base bigger",
            shop_inches(ox),
            shop_inches(oy),
            shop_inches((w1 - w2) / 2.0),
            shop_inches((d1 - d2) / 2.0)
        ));
    }
    let h = num(item, "length", None, Some("height"), POS)?;
    let a = origin();
    let mut rings = vec![rect_ring(&a, w1, d1)];
    let mut skirt = 0.0;
    if canopy {
        skirt = num(&fit_of(item), "h_skirt", None, Some("skirt height"), POS)?;
        if skirt >= h {
            return Err(format!(
                "the skirt {} is as tall as the whole hood {} - make the height more than the skirt, so there is a taper above it",
                shop_inches(skirt),
                shop_inches(h)
            ));
        }
        rings.push(rect_ring(&a.moved(skirt)?, w1, d1));
    }
    rings.push(rect_ring(&Frame::new((ox, oy, h), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?, w2, d2));
    Ok((rings, Hood { w1, d1, w2, d2, ox, oy, h, skirt }))
}

fn off_words(ox: f64, oy: f64) -> String {
    if ox != 0.0 || oy != 0.0 { format!(", top off ({}, {})", fmt_g(ox), fmt_g(oy)) } else { String::new() }
}

/// A four-panel tapered hood, big base to a smaller top.
pub fn build_pyramid_hood(item: &Item, std: &Standards) -> Res<PatternResult> {
    let (rings, g) = hood_rings(item, false)?;
    let c = cf(std);
    let mut it = item.clone();
    it.insert("end_a".into(), json!(word_or(item.get("end_a"), &cf_str(&c, "base_end"))));
    it.insert("end_b".into(), json!(word_or(item.get("end_b"), &cf_str(&c, "top_end"))));
    let note = format!(
        "Pyramid hood: base {} x {} -> top {} x {}, {}\" net high{}",
        fmt_g(g.w1),
        fmt_g(g.d1),
        fmt_g(g.w2),
        fmt_g(g.d2),
        fmt_g(g.h),
        off_words(g.ox, g.oy)
    );
    ring_panels(&it, std, &rings, &ask("Pyramid hood", note))
}

/// A pyramid hood over a vertical skirt.
pub fn build_canopy_hood(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let (rings, g) = hood_rings(item, true)?;
    let mut it = item.clone();
    it.insert("end_a".into(), json!(word_or(item.get("end_a"), &cf_str(&c, "skirt_end"))));
    it.insert("end_b".into(), json!(word_or(item.get("end_b"), &cf_str(&c, "top_end"))));
    let note = format!(
        "Canopy hood: base {} x {} with a {}\" vertical skirt, tapering to {} x {} at {}\" net{}",
        fmt_g(g.w1),
        fmt_g(g.d1),
        fmt_g(g.skirt),
        fmt_g(g.w2),
        fmt_g(g.d2),
        fmt_g(g.h),
        off_words(g.ox, g.oy)
    );
    ring_panels(&it, std, &rings, &ask("Canopy hood", note))
}

// ---------------------------------------------------------------------------------
// weather skirt
// ---------------------------------------------------------------------------------

/// A band round a duct with a sloped apron: four strips, mitred or on the seam.
pub fn build_weather_skirt(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let w = num(item, "width", None, Some("duct width"), POS)?;
    let d = num(item, "depth", None, Some("duct depth"), POS)?;
    let band = num(item, "length", None, Some("band height"), POS)?;
    let fp = fit_of(item);
    let clr = num(&fp, "clearance", Some(cf_num(&c, "band_clearance")), Some("clearance round the duct"), NONNEG)?;
    let run = num(&fp, "apron_run", None, Some("apron run (out from the band)"), POS)?;
    let drop = if given(fp.get("apron_drop")) {
        num(&fp, "apron_drop", None, Some("apron drop"), POS)?
    } else {
        let slope = num(&fp, "apron_slope_deg", Some(cf_num(&c, "apron_slope_deg")), Some("apron slope"), Chk { hi: Some(80.0), ..POS })?;
        run * slope.to_radians().tan()
    };
    let (cw, cd) = (w + 2.0 * clr, d + 2.0 * clr);
    let b = origin();
    let rings = [rect_ring(&b, cw + 2.0 * run, cd + 2.0 * run), rect_ring(&b.moved(drop)?, cw, cd), rect_ring(&b.moved(drop + band)?, cw, cd)];
    let mut it = item.clone();
    let corner = word_or(fp.get("corner"), "mitre").to_lowercase();
    if corner != "mitre" && corner != "pittsburgh" {
        return Err("corner must be 'mitre' (welded, no seam strip) or 'pittsburgh' (the item's seam on the corners)".into());
    }
    if corner == "mitre" {
        it.insert("seam".into(), json!("butt_weld"));
    }
    it.insert("end_a".into(), json!(word_or(item.get("end_a"), &cf_str(&c, "skirt_end"))));
    it.insert("end_b".into(), json!(word_or(item.get("end_b"), &cf_str(&c, "band_top_end"))));
    let note = format!(
        "Weather skirt round a {} x {} duct: {}\" band at {} x {} ({}\" clear), apron {}\" out and {drop:.3}\" down",
        fmt_g(w),
        fmt_g(d),
        fmt_g(band),
        fmt_g(cw),
        fmt_g(cd),
        fmt_g(clr),
        fmt_g(run)
    );
    let mut res = ring_panels(&it, std, &rings, &ask("Weather skirt", note))?;
    res.notes.push(if corner == "mitre" { "Four strips, corners mitred and welded (no seam strip)" } else { "Four strips, corners on the item's seam" }.into());
    Ok(res)
}

// ---------------------------------------------------------------------------------
// rectangular cowl
// ---------------------------------------------------------------------------------

/// Two 90 degree elbows turned the same way (square throat or radius), a straight
/// between if asked.
pub fn build_cowl_rect(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let w = num(item, "width", None, Some("width (the turn plane)"), POS)?;
    let d = num(item, "depth", None, Some("depth (between the cheeks)"), POS)?;
    let fp = fit_of(item);
    let ctype = num(&fp, "cowl_type", Some(1.0), Some("cowl type"), Chk { lo: Some(1.0), hi: Some(2.0), ..ANY })?.trunc() as i64;
    let throat = if ctype == 1 {
        if given(fp.get("throat")) && super::rect_transitions::py_float(&fp["throat"]).is_some_and(|t| t > 0.0) {
            return Err("a Type 1 cowl has square-throat elbows - leave the throat radius off, or pick Type 2 (radius elbows)".into());
        }
        0.0
    } else {
        num(&fp, "throat", None, Some("throat radius"), POS)?
    };
    let straight = num(&fp, "straight", Some(0.0), Some("straight between the elbows"), NONNEG)?;
    let joint = word_or(fp.get("joint_end"), &cf_str(&c, "cowl_joint_end"));
    let ij = std.end(&joint)?.get("design_inset").filter(|v| crate::standards::truthy(Some(v))).and_then(super::rect_transitions::py_float).unwrap_or(0.0);
    let mut net_straight = 0.0;
    if straight > 0.0 {
        net_straight = straight - 2.0 * ij;
        if net_straight <= 0.0 {
            return Err(format!(
                "the straight {} is too short for its two connectors - the design inset takes {} off each end; make it more than {}, or set it to 0 for elbow to elbow",
                shop_inches(straight),
                shop_inches(ij),
                shop_inches(2.0 * ij)
            ));
        }
    }
    let ka = word_or(item.get("end_a"), "s_and_drive");
    let kb = word_or(item.get("end_b"), "s_and_drive");
    let seam = word_or(item.get("seam"), "pittsburgh");
    let mut base = Obj::new();
    base.insert("type".into(), json!("radius_elbow"));
    base.insert("width".into(), json!(w));
    base.insert("depth".into(), json!(d));
    base.insert("gauge".into(), item.get("gauge").cloned().unwrap_or(json!("24")));
    base.insert("gauge_table".into(), item.get("gauge_table").cloned().unwrap_or(Value::Null));
    base.insert("material".into(), item.get("material").cloned().unwrap_or(json!("galvanized")));
    base.insert("seam".into(), json!(seam));
    base.insert("fit_params".into(), json!({"throat": throat, "angle": 90.0}));
    let mut e1 = base.clone();
    e1.insert("end_a".into(), json!(ka));
    e1.insert("end_b".into(), json!(joint));
    let mut e2 = base;
    e2.insert("end_a".into(), json!(joint));
    e2.insert("end_b".into(), json!(kb));
    if given(item.get("end_a_flange")) {
        e1.insert("end_a_flange".into(), item["end_a_flange"].clone());
    }
    if given(item.get("end_b_flange")) {
        e2.insert("end_b_flange".into(), item["end_b_flange"].clone());
    }
    let elbow = |e: &Obj| -> Res<PatternResult> {
        let mut r = crate::patterns::radius_elbow::radius_elbow(e, std).map_err(|ex| format!("the cowl's elbow: {ex}"))?;
        crate::seam_map::stamp(&mut r.blanks, e, std);
        Ok(r)
    };
    let r1 = elbow(&e1)?;
    let r2 = elbow(&e2)?;
    let mut blanks = Vec::new();
    for (tag, r) in [("E1", &r1), ("E2", &r2)] {
        for b in &r.blanks {
            let mut cb = b.clone();
            cb.name = format!("{tag}-{}", b.name);
            cb.set("elbow", tag);
            blanks.push(cb);
        }
    }
    if net_straight > 0.0 {
        blanks.push(wrap_blank(std, &[w, d, w, d], net_straight, &joint, &joint, &seam, "STRAIGHT", (None, None))?);
    }
    check_stock(&blanks, std, "Rectangular cowl")?;
    let word = if ctype == 1 { "square-throat elbows".to_string() } else { format!("radius elbows (throat radius {}\")", fmt_g(throat)) };
    let mut warns = vec![
        FIRST_ARTICLE.to_string(),
        "VERIFY: the cowl is two copies of the shop's radius elbow (its pieces are named E1-... and E2-...) turned the same way, and a straight between; no production file cuts a cowl".to_string(),
    ];
    for w_ in &r1.warnings {
        if !warns.contains(w_) {
            warns.push(w_.clone());
        }
    }
    let mut res = PatternResult::new("cowl_rect");
    res.blanks = blanks;
    res.notes = vec![format!(
        "Rectangular cowl Type {ctype}: {} x {}, two 90 deg {word}{}",
        fmt_g(w),
        fmt_g(d),
        if straight > 0.0 { format!(" with a {}\" straight between", fmt_g(straight)) } else { " (elbow to elbow)".into() }
    )];
    res.warnings = warns;
    res.kind = "Rectangular cowl".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// twin roof hood
// ---------------------------------------------------------------------------------

fn gable(d: f64, pitch: f64, lip: f64, name: &str) -> Blank {
    let a = pitch.to_radians();
    let r = (d / 2.0) * a.tan();
    let (s, c) = (a.sin(), a.cos());
    let pts = [(0.0, 0.0), (-lip * s, lip * c), (d / 2.0, r + lip / c), (d + lip * s, lip * c), (d, 0.0)];
    let path = Path::polygon(&pts.iter().map(|p| Pt::new(p.0, p.1)).collect::<Vec<_>>());
    let bb = path.bbox();
    let (x0, y0) = (bb[0], bb[1]);
    let mut b = Blank::new(name, path.moved(-x0, -y0));
    b.bend_lines = vec![Line::new(Pt::new(0.0 - x0, 0.0 - y0), Pt::new(d / 2.0 - x0, r - y0)), Line::new(Pt::new(d / 2.0 - x0, r - y0), Pt::new(d - x0, 0.0 - y0))];
    b.set("role", "gable");
    b.set_f64("rise", r);
    b
}

/// A wall box with an opening in each side wall and a pitched (twin) roof.
pub fn build_twin_roof_hood(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let w = num(item, "width", None, Some("width (along the ridge)"), POS)?;
    let d = num(item, "depth", None, Some("depth (across the roof)"), POS)?;
    let h = num(item, "length", None, Some("wall height"), POS)?;
    let fp = fit_of(item);
    let pitch = num(&fp, "pitch_deg", Some(cf_num(&c, "roof_pitch_deg")), Some("roof pitch"), Chk { hi: Some(70.0), ..POS })?;
    let over = num(&fp, "overhang", Some(cf_num(&c, "roof_overhang")), Some("roof overhang"), NONNEG)?;
    let ow = num(&fp, "open_w", None, Some("opening width (along the depth)"), POS)?;
    let oh = num(&fp, "open_h", None, Some("opening height"), POS)?;
    let plan = BoxPlan::new(w, d, h, "none")?;
    let mut mcf = Obj::new();
    mcf.insert("collar_margin".into(), c["opening_margin"].clone());
    let at = |k: &str, mid: f64| match fp.get(k) {
        Some(v) if given(Some(v)) => v.clone(),
        _ => json!(mid),
    };
    let mut specs = Vec::new();
    for (k, face) in [(1, "left"), (2, "right")] {
        let spec = json!({"face": face, "shape": "rect", "w": ow, "h": oh, "x": at("open_y", plan.d / 2.0), "y": at("open_z", plan.h / 2.0)});
        specs.push(rb::one_hole(spec.as_object().unwrap(), &plan, &format!("side opening {k}"), false)?);
    }
    rb::check_holes(&specs, &plan, &mcf)?;
    let ka = word_or(item.get("end_a"), &cf_str(&c, "wall_end"));
    let kb = word_or(item.get("end_b"), &cf_str(&c, "wall_top_end"));
    let seam_key = word_or(item.get("seam"), "pittsburgh");
    let mut body = wrap_blank(std, &plan.panels(), h, &ka, &kb, &seam_key, "WALLS", (None, None))?;
    let (sl, ea) = (body.meta_f64("seam_left").unwrap_or(0.0), body.meta_f64("end_allow_a").unwrap_or(0.0));
    for s in &specs {
        rb::place_hole(&mut body, &|p| plan.wrap_xy(p, &s.face, sl, ea), &plan, s);
    }
    let a = pitch.to_radians();
    let slope = (d / 2.0) / a.cos() + over;
    let lip = cf_num(&c, "gable_lip");
    let (roof_w, roof_l) = (w + 2.0 * over, 2.0 * slope);
    let mut roof = Blank::new("ROOF", rect_path(0.0, 0.0, roof_w, roof_l));
    roof.bend_lines = vec![Line::new(Pt::new(0.0, roof_l / 2.0), Pt::new(roof_w, roof_l / 2.0))];
    roof.set("role", "roof");
    let blanks = vec![body, roof, gable(d, pitch, lip, "GABLE-1"), gable(d, pitch, lip, "GABLE-2")];
    check_stock(&blanks, std, "Twin roof hood")?;
    let rise = (d / 2.0) * a.tan();
    let mut res = PatternResult::new("twin_roof_hood");
    res.blanks = blanks;
    res.notes = vec![format!(
        "Twin roof hood {} x {} x {}\" walls, {} deg roof (ridge {rise:.3}\" above the eave), two {} x {} side openings",
        fmt_g(w),
        fmt_g(d),
        fmt_g(h),
        fmt_g(pitch),
        fmt_g(ow),
        fmt_g(oh)
    )];
    res.warnings = vec![
        FIRST_ARTICLE.to_string(),
        "VERIFY: the wall box is one wrap with a raw top edge, the roof one sheet folded on the ridge, the gables plain triangles with a lip - no production file cuts a twin roof hood; check how the roof laps the gables on the first article".into(),
    ];
    res.kind = "Twin roof hood".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

fn skirt_rings(item: &Item, std: &Standards) -> Res<Vec<Ring>> {
    let c = cf(std);
    let w = num(item, "width", None, Some("duct width"), POS)?;
    let d = num(item, "depth", None, Some("duct depth"), POS)?;
    let band = num(item, "length", None, Some("band height"), POS)?;
    let fp = fit_of(item);
    let clr = num(&fp, "clearance", Some(cf_num(&c, "band_clearance")), Some("clearance round the duct"), NONNEG)?;
    let run = num(&fp, "apron_run", None, Some("apron run (out from the band)"), POS)?;
    let drop = if given(fp.get("apron_drop")) {
        num(&fp, "apron_drop", None, Some("apron drop"), POS)?
    } else {
        run * num(&fp, "apron_slope_deg", Some(cf_num(&c, "apron_slope_deg")), Some("apron slope"), Chk { hi: Some(80.0), ..POS })?.to_radians().tan()
    };
    let (cw, cd) = (w + 2.0 * clr, d + 2.0 * clr);
    let b = origin();
    Ok(vec![rect_ring(&b, cw + 2.0 * run, cd + 2.0 * run), rect_ring(&b.moved(drop)?, cw, cd), rect_ring(&b.moved(drop + band)?, cw, cd)])
}

fn cowl_rings(item: &Item, std: &Standards) -> Res<Vec<Ring>> {
    use super::loft::cross;
    let c = cf(std);
    let w = num(item, "width", None, Some("width (the turn plane)"), POS)?;
    let d = num(item, "depth", None, Some("depth (between the cheeks)"), POS)?;
    let fp = fit_of(item);
    let ctype = num(&fp, "cowl_type", Some(1.0), Some("cowl type"), Chk { lo: Some(1.0), hi: Some(2.0), ..ANY })?.trunc() as i64;
    let throat = if ctype == 1 {
        if given(fp.get("throat")) && super::rect_transitions::py_float(&fp["throat"]).is_some_and(|t| t > 0.0) {
            return Err("a Type 1 cowl has square-throat elbows - leave the throat radius off, or pick Type 2 (radius elbows)".into());
        }
        0.0
    } else {
        num(&fp, "throat", None, Some("throat radius"), POS)?
    };
    let straight = num(&fp, "straight", Some(0.0), Some("straight between the elbows"), NONNEG)?;
    let joint = word_or(fp.get("joint_end"), &cf_str(&c, "cowl_joint_end"));
    let ij = std.end(&joint)?.get("design_inset").filter(|v| crate::standards::truthy(Some(v))).and_then(super::rect_transitions::py_float).unwrap_or(0.0);
    let mut net_straight = 0.0;
    if straight > 0.0 {
        net_straight = straight - 2.0 * ij;
        if net_straight <= 0.0 {
            return Err(format!(
                "the straight {} is too short for its two connectors - the design inset takes {} off each end; make it more than {}, or set it to 0 for elbow to elbow",
                shop_inches(straight),
                shop_inches(ij),
                shop_inches(2.0 * ij)
            ));
        }
    }
    let rc = throat + w / 2.0;
    let s = if net_straight > 0.0 { net_straight } else { 0.0 };
    let steps = 20;
    let mut frames: Vec<Frame> = Vec::new();
    let frame = |pt: crate::patterns::ruled::P3, tang: crate::patterns::ruled::P3, norm: crate::patterns::ruled::P3| Frame::new(pt, norm, cross(tang, norm));
    let arc = |cx: f64, cz: f64, a0: f64, a1: f64, frames: &mut Vec<Frame>| -> Res<()> {
        for k in 0..=steps {
            let a = a0 + (a1 - a0) * k as f64 / steps as f64;
            let pt = (cx + rc * a.cos(), 0.0, cz + rc * a.sin());
            let sgn = if a1 < a0 { 1.0 } else { -1.0 };
            frames.push(frame(pt, (sgn * a.sin(), 0.0, -sgn * a.cos()), (a.cos(), 0.0, a.sin()))?);
        }
        Ok(())
    };
    arc(rc, 0.0, 180f64.to_radians(), 90f64.to_radians(), &mut frames)?;
    if s > 0.0 {
        frames.push(frame((rc + s, 0.0, rc), (1.0, 0.0, 0.0), (0.0, 0.0, 1.0))?);
    }
    arc(rc + s, 0.0, 90f64.to_radians(), 0.0, &mut frames)?;
    Ok(frames.iter().map(|f| rect_ring(f, w, d)).collect())
}

/// A refusal of the box checks, named as the box module names it.
fn box_error(e: String) -> String {
    if e.starts_with("RectGap2Error: ") { e } else { format!("BoxError: {e}") }
}

fn twin_roof_mesh(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    use super::loft::{cross, dot, sub};
    let c = cf(std);
    let w = num(item, "width", None, Some("width (along the ridge)"), POS)?;
    let d = num(item, "depth", None, Some("depth (across the roof)"), POS)?;
    let h = num(item, "length", None, Some("wall height"), POS)?;
    let fp = fit_of(item);
    let pitch = num(&fp, "pitch_deg", Some(cf_num(&c, "roof_pitch_deg")), Some("roof pitch"), Chk { hi: Some(70.0), ..POS })?;
    let over = num(&fp, "overhang", Some(cf_num(&c, "roof_overhang")), Some("roof overhang"), NONNEG)?;
    let ow = num(&fp, "open_w", None, Some("opening width (along the depth)"), POS)?;
    let oh = num(&fp, "open_h", None, Some("opening height"), POS)?;
    let plan = BoxPlan::new(w, d, h, "none").map_err(box_error)?;
    let mut mcf = Obj::new();
    mcf.insert("collar_margin".into(), c["opening_margin"].clone());
    let at = |k: &str, mid: f64| match fp.get(k) {
        Some(v) if given(Some(v)) => v.clone(),
        _ => json!(mid),
    };
    let mut specs = Vec::new();
    for (k, face) in [(1, "left"), (2, "right")] {
        let spec = json!({"face": face, "shape": "rect", "w": ow, "h": oh, "x": at("open_y", plan.d / 2.0), "y": at("open_z", plan.h / 2.0)});
        specs.push(rb::one_hole(spec.as_object().unwrap(), &plan, &format!("side opening {k}"), false).map_err(box_error)?);
    }
    rb::check_holes(&specs, &plan, &mcf).map_err(box_error)?;
    let mut bld = crate::mesh3d::B::default();
    for face in ["front", "back"] {
        rb::outward_quad(&mut bld, rb::face_quad(&plan, face), face, "WALLS");
    }
    for s in &specs {
        let face = s.face.as_str();
        let (fw, fh) = plan.face_dims(face);
        let (u0, u1, v0, v1) = (s.u - s.hw, s.u + s.hw, s.v - s.hh, s.v + s.hh);
        for (a, b, c_, d_) in [(0.0, 0.0, fw, v0), (0.0, v1, fw, fh), (0.0, v0, u0, v1), (u1, v0, fw, v1)] {
            if c_ - a > 1e-9 && d_ - b > 1e-9 {
                let q = [plan.face_point(face, a, b), plan.face_point(face, c_, b), plan.face_point(face, c_, d_), plan.face_point(face, a, d_)];
                rb::outward_quad(&mut bld, q, face, "WALLS");
            }
        }
    }
    let a = pitch.to_radians();
    let rise = (d / 2.0) * a.tan();
    let ex = d / 2.0 + over * a.cos();
    let ez = rise - over * a.sin();
    let xs = (-over, w + over);
    let cy = d / 2.0;
    for sgn in [-1.0, 1.0] {
        let p0 = (xs.0, cy, h + rise);
        let p1 = (xs.1, cy, h + rise);
        let p2 = (xs.1, cy + sgn * ex, h + ez);
        let p3 = (xs.0, cy + sgn * ex, h + ez);
        let cr = cross(sub(p1, p0), sub(p2, p0));
        if dot(cr, (0.0, 0.0, 1.0)) > 0.0 {
            bld.add_quad(p0, p1, p2, p3, "ROOF");
        } else {
            bld.add_quad(p0, p3, p2, p1, "ROOF");
        }
    }
    for x in [0.0, w] {
        let tri = [(x, 0.0, h), (x, d, h), (x, cy, h + rise)];
        let cr = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        let sgn = if x > 0.0 { 1.0 } else { -1.0 };
        if dot(cr, (sgn, 0.0, 0.0)) < 0.0 {
            bld.add_tri(tri[0], tri[2], tri[1], "GABLE");
        } else {
            bld.add_tri(tri[0], tri[1], tri[2], "GABLE");
        }
    }
    Ok(bld.mesh("twin_roof_hood", crate::mesh3d::KIND_TRUE, Vec::new()))
}

/// A hood type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    use super::rect_transitions::{RING, mesh_from_rings};
    Some(match typ {
        "pyramid_hood" | "canopy_hood" => hood_rings(item, typ == "canopy_hood").map(|(r, _)| mesh_from_rings(typ, &r, &RING, Vec::new())),
        "weather_skirt" => skirt_rings(item, std).map(|r| mesh_from_rings(typ, &r, &RING, Vec::new())),
        "cowl_rect" => cowl_rings(item, std).map(|r| mesh_from_rings(typ, &r, &RING, Vec::new())),
        "twin_roof_hood" => twin_roof_mesh(item, std),
        _ => return None,
    })
}
