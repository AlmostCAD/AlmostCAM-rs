//! The rectangular sleeve, damper, plate and tray family of the second batch.
//!
//! A straight here is the straight-duct one-piece wrap (`rect_boxes::wrap_blank`) cut with
//! its holes in place; a plate or cap is the end cap pan; a collar is the round collar
//! strip or the rectangular tap collar. Faces of a straight, looking along it from end A
//! (x right, y up): bottom, left, top, right; `u` is a feature's centre from the middle
//! of its face (toward +x on top and bottom, toward +y on the sides, seen from outside),
//! `z` its station from end A's connector line. The wrap runs bottom -> left -> top ->
//! right, the pocket strip at the start of the flat and the tab strip at the end.

use super::rect_boxes::{HoleSpec, check_stock, circle_path, collar_blank, rect_hole_path, rect_path, wrap_blank};
use super::rect_transitions::{ANY, FIRST_ARTICLE, POS, Res, cf_num, cf_str, cfg, fit_of, given, num, py_float, word_or};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::job::{Item, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_sum;
use crate::standards::{Obj, Standards, truthy};
use serde_json::{Value, json};

pub(crate) fn defaults() -> Obj {
    json!({
        "hole_margin": 1.0,
        "door_overlap": 1.0,
        "frame_band": 1.0,
        "cap_end": "s_and_drive",
        "plate_edge": "flange_out",
        "tap_insertion": 1.5,
        "shaft_hole_clearance": 0.0625,
        "swing_clearance": 0.125,
        "damper_box_end": "tdc",
        "vane_tab_w": 1.0,
        "vane_tab_len": 0.75,
        "vane_slot_t": 0.125,
        "vane_end_margin": 2.0,
        "vane_min_clear": 0.5,
        "vane_tab_count": 2,
        "branch_end": "s_and_drive",
        "attach_end": "flange_out",
        "tray_hem": "hem_half"
    })
    .as_object()
    .unwrap()
    .clone()
}

fn cf(std: &Standards) -> Obj {
    cfg(std, "rect_misc", &defaults())
}

// ---------------------------------------------------------------------------------
// the straight: faces and coordinates
// ---------------------------------------------------------------------------------

const STRAIGHT_FACES: [&str; 4] = ["bottom", "left", "top", "right"];

/// A W x D x L straight, wrapped bottom -> left -> top -> right.
pub(crate) struct StraightPlan {
    pub w: f64,
    pub d: f64,
    pub l: f64,
}

impl StraightPlan {
    fn panels(&self) -> [f64; 4] {
        [self.w, self.d, self.w, self.d]
    }
    fn face_width(&self, face: &str) -> f64 {
        if face == "top" || face == "bottom" { self.w } else { self.d }
    }
    /// x of a feature `u` from the face centre, on the flat.
    fn flat_x(&self, face: &str, u: f64, seam_left: f64) -> f64 {
        let k = STRAIGHT_FACES.iter().position(|f| *f == face).unwrap();
        let half = self.face_width(face) / 2.0;
        let s = match face {
            "bottom" | "right" => half - u,
            _ => half + u,
        };
        seam_left + py_sum(self.panels()[..k].iter().copied()) + s
    }
}

fn face_arg(fp: &Obj, key: &str, default: &str) -> Res<String> {
    let f = word_or(fp.get(key), default).to_lowercase();
    if !STRAIGHT_FACES.contains(&f.as_str()) {
        return Err(format!("{key} {} is not a face - use top, bottom, left or right", py_repr(&json!(f))));
    }
    Ok(f)
}

/// A raw flange depth as the transition reads it.
fn flange_depth(raw: Option<&Value>) -> Res<Option<f64>> {
    if !given(raw) {
        return Ok(None);
    }
    let raw = raw.unwrap();
    let v = py_float(raw).ok_or_else(|| format!("flange depth {} is not a number", py_repr(raw)))?;
    if v <= 0.0 {
        return Err(format!("flange depth must be positive, got {}", py_repr(&json!(v))));
    }
    Ok(Some(v))
}

type Ends = (String, String, Option<f64>, Option<f64>);

fn straight_ends(item: &Item, default_a: &str, default_b: &str) -> Res<Ends> {
    let ka = word_or(item.get("end_a"), default_a);
    let kb = word_or(item.get("end_b"), default_b);
    let da = flange_depth(item.get("end_a_flange"))?;
    let db = flange_depth(item.get("end_b_flange"))?;
    Ok((ka, kb, da, db))
}

fn straight_body(item: &Item, std: &Standards, plan: &StraightPlan, name: &str, ends: Option<Ends>) -> Res<Blank> {
    let (ka, kb, da, db) = match ends {
        Some(e) => e,
        None => straight_ends(item, "s_and_drive", "s_and_drive")?,
    };
    wrap_blank(std, &plan.panels(), plan.l, &ka, &kb, &word_or(item.get("seam"), "pittsburgh"), name, (da, db))
}

/// A hole `across` x `along` (or round) at (u, z) of a face.
fn cut_hole(body: &mut Blank, plan: &StraightPlan, face: &str, u: f64, z: f64, across: f64, along: f64, round_dia: Option<f64>) {
    let cx = plan.flat_x(face, u, body.meta_f64("seam_left").unwrap_or(0.0));
    let cy = body.meta_f64("end_allow_a").unwrap_or(0.0) + z;
    body.holes.push(match round_dia {
        Some(dia) => circle_path(cx, cy, dia),
        None => rect_hole_path(cx, cy, across, along),
    });
}

fn check_cutout(plan: &StraightPlan, face: &str, u: f64, z: f64, across: f64, along: f64, margin: f64, what: &str) -> Res<()> {
    let fw = plan.face_width(face);
    if u.abs() + across / 2.0 > fw / 2.0 - margin + 1e-9 {
        return Err(format!(
            "{what} ({} across, {} off centre) does not fit the {} {face} face with {} of metal each side - make it smaller, move it toward the middle, or make the duct bigger",
            shop_inches(across),
            shop_inches(u),
            shop_inches(fw),
            shop_inches(margin)
        ));
    }
    if z - along / 2.0 < margin - 1e-9 || z + along / 2.0 > plan.l - margin + 1e-9 {
        return Err(format!(
            "{what} ({} long at {} from end A) does not fit the {} length with {} of metal at each end - move it toward the middle, make it smaller, or make the duct longer",
            shop_inches(along),
            shop_inches(z),
            shop_inches(plan.l),
            shop_inches(margin)
        ));
    }
    Ok(())
}

fn plan_of(item: &Item) -> Res<StraightPlan> {
    Ok(StraightPlan { w: num(item, "width", None, Some("width"), POS)?, d: num(item, "depth", None, Some("depth"), POS)?, l: num(item, "length", None, Some("length"), POS)? })
}

fn finish(pattern: &str, kind: &str, blanks: Vec<Blank>, std: &Standards, notes: Vec<String>, extra_warn: Vec<String>) -> Res<PatternResult> {
    check_stock(&blanks, std, kind)?;
    let mut res = PatternResult::new(pattern);
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = vec![FIRST_ARTICLE.to_string()];
    res.warnings.extend(extra_warn);
    res.kind = kind.to_string();
    Ok(res)
}

/// A station typed from end A's design line, on the net body.
fn station(item: &Item, std: &Standards, fp: &Obj, key: &str, default: f64, label: &str) -> Res<f64> {
    if !given(fp.get(key)) {
        return Ok(default);
    }
    let ea = word_or(item.get("end_a"), "s_and_drive");
    let ia = std.end(&ea).ok().and_then(|e| e.get("design_inset")).filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0);
    Ok(num(fp, key, Some(default), Some(label), ANY)? - ia)
}

// ---------------------------------------------------------------------------------
// straight_access_door
// ---------------------------------------------------------------------------------

/// A rectangular straight with a door cutout, the door and its frame plate.
pub fn build_straight_access_door(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let face = face_arg(&fp, "door_face", "top")?;
    let dw = num(&fp, "door_w", None, Some("door width (across the face)"), POS)?;
    let dh = num(&fp, "door_h", None, Some("door height (along the duct)"), POS)?;
    let z = station(item, std, &fp, "door_x", plan.l / 2.0, "door station from end A")?;
    let u = num(&fp, "door_u", Some(0.0), Some("door offset from the face centre"), ANY)?;
    check_cutout(&plan, &face, u, z, dw, dh, cf_num(&c, "hole_margin"), "the door cutout")?;
    let mut body = straight_body(item, std, &plan, "STRAIGHT", None)?;
    cut_hole(&mut body, &plan, &face, u, z, dw, dh, None);
    let (ov, fb) = (cf_num(&c, "door_overlap"), cf_num(&c, "frame_band"));
    let mut door = Blank::new("DOOR", rect_path(0.0, 0.0, dw + 2.0 * ov, dh + 2.0 * ov));
    door.set("role", "door");
    let (fw, fh) = (dw + 2.0 * fb, dh + 2.0 * fb);
    let mut frame = Blank::new("FRAME", rect_path(0.0, 0.0, fw, fh));
    frame.set("role", "frame");
    frame.holes.push(rect_hole_path(fw / 2.0, fh / 2.0, dw, dh));
    finish(
        "straight_access_door",
        "Access door",
        vec![body, door, frame],
        std,
        vec![format!(
            "Straight {} x {} x {} with a {} x {} access door on the {face} face, {}\" from end A{}",
            fmt_g(plan.w),
            fmt_g(plan.d),
            fmt_g(plan.l),
            fmt_g(dw),
            fmt_g(dh),
            fmt_g(z),
            if u != 0.0 { format!(" and {}\" off centre", fmt_g(u)) } else { String::new() }
        )],
        vec![format!(
            "VERIFY: the door is a plain plate overlapping the cutout {} each side and the frame a {} band round it - no production file cuts either; hinge and latch holes are not cut",
            shop_inches(ov),
            shop_inches(fb)
        )],
    )
}

// ---------------------------------------------------------------------------------
// plates: cap_with_hole and tap_plate
// ---------------------------------------------------------------------------------

fn plate_hole(fp: &Obj, w: f64, h: f64, c: &Obj, what: &str) -> Res<HoleSpec> {
    let shape = word_or(fp.get("hole_shape"), if given(fp.get("hole_w")) { "rect" } else { "round" }).to_lowercase();
    if shape != "round" && shape != "rect" {
        return Err(format!("{what}: hole_shape must be round or rect"));
    }
    let (hw, hh) = if shape == "round" {
        let dia = num(fp, "hole_dia", None, Some("hole diameter"), POS)?;
        (dia / 2.0, dia / 2.0)
    } else {
        let a = num(fp, "hole_w", None, Some("hole width"), POS)?;
        let b = num(fp, "hole_h", None, Some("hole height"), POS)?;
        (a / 2.0, b / 2.0)
    };
    let u = num(fp, "hole_x", Some(w / 2.0), Some("hole x (from the left of the plate)"), ANY)?;
    let v = num(fp, "hole_y", Some(h / 2.0), Some("hole y (from the bottom of the plate)"), ANY)?;
    let m = cf_num(c, "hole_margin");
    if u - hw < m - 1e-9 || u + hw > w - m + 1e-9 || v - hh < m - 1e-9 || v + hh > h - m + 1e-9 {
        return Err(format!(
            "the hole ({} x {} at {}, {}) does not fit the {} x {} plate with {} of metal round it - make it smaller, move it toward the middle, or make the plate bigger",
            shop_inches(2.0 * hw),
            shop_inches(2.0 * hh),
            shop_inches(u),
            shop_inches(v),
            shop_inches(w),
            shop_inches(h),
            shop_inches(m)
        ));
    }
    Ok(HoleSpec { face: "plate".into(), round: shape == "round", u, v, collar: true, hw, hh, name: "collar hole".into(), length: None })
}

fn plate(item: &Item, std: &Standards, h_key: &str, h_label: &str, fold_default: &str, need_collar: bool, kind: &str, pattern: &str) -> Res<PatternResult> {
    let c = cf(std);
    let w = num(item, "width", None, Some("width"), POS)?;
    let h = num(item, h_key, None, Some(h_label), POS)?;
    let fp = fit_of(item);
    let fold = word_or(if truthy(item.get("end_a")) { item.get("end_a") } else { fp.get("fold") }, fold_default);
    let mut spec = plate_hole(&fp, w, h, &c, kind)?;
    let depth = flange_depth(item.get("end_a_flange")).map_err(|e| format!("the {}: {e}", kind.to_lowercase()))?;
    let it = json!({"width": w, "depth": h, "fit_params": {"fold": fold, "fold_depth": depth}});
    let r = crate::patterns::end_cap::end_cap(it.as_object().unwrap(), std).map_err(|e| format!("the {}: {e}", kind.to_lowercase()))?;
    let mut pl = r.blanks.into_iter().next().ok_or("the plate vanished")?;
    let f = pl.meta_f64("fold_allow").unwrap_or(0.0);
    pl.name = if pattern == "tap_plate" { "PLATE" } else { "CAP" }.into();
    pl.set("role", "plate");
    let (cx, cy) = (f + spec.u, f + spec.v);
    pl.holes.push(if spec.round { circle_path(cx, cy, 2.0 * spec.hw) } else { rect_hole_path(cx, cy, 2.0 * spec.hw, 2.0 * spec.hh) });
    let mut blanks = vec![pl];
    let has_collar = match fp.get("collar") {
        v if !given(v) => need_collar,
        Some(v) => !matches!(crate::pipeline::py_str(v).to_lowercase().as_str(), "no" | "0" | "false" | "none"),
        None => need_collar,
    };
    if has_collar {
        if given(fp.get("collar_length")) {
            spec.length = Some(num(&fp, "collar_length", None, Some("collar length"), POS)?);
        }
        blanks.push(collar_blank(std, &spec, &c, "COLLAR")?);
    }
    let mut warns = vec!["VERIFY: the plate is the open-corner pan of end_cap (flange classes cut the 45 deg clip) - no production file cuts it; the hole is the collar's net size".to_string()];
    if has_collar {
        warns.push("VERIFY: the collar reuses the round collar strip / the rectangular tap collar (taps.rect.*, never shop-measured)".into());
    }
    let size = if spec.round { format!("{} round", shop_inches(2.0 * spec.hw)) } else { format!("{} x {}", shop_inches(2.0 * spec.hw), shop_inches(2.0 * spec.hh)) };
    finish(
        pattern,
        kind,
        blanks,
        std,
        vec![format!(
            "{kind} {} x {}, {fold} edge {}\" all round, {size} hole at {}, {}{}",
            fmt_g(w),
            fmt_g(h),
            fmt_g(f),
            fmt_g(spec.u),
            fmt_g(spec.v),
            if has_collar { " with its collar" } else { "" }
        )],
        warns,
    )
}

/// An end cap with a round or rectangular hole and an optional collar.
pub fn build_cap_with_hole(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    plate(item, std, "depth", "depth", &cf_str(&c, "cap_end"), false, "End cap with hole", "cap_with_hole")
}

/// A flat plate with edge folds, a collar hole and its collar.
pub fn build_tap_plate(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    plate(item, std, "length", "height", &cf_str(&c, "plate_edge"), true, "Tap plate", "tap_plate")
}


// ---------------------------------------------------------------------------------
// dampers
// ---------------------------------------------------------------------------------

/// The end a damper box cuts when the item names none.
pub(crate) fn damper_box_end(std: &Standards) -> String {
    cf_str(&cf(std), "damper_box_end")
}

fn blade_clearance(std: &Standards) -> f64 {
    std.block("damper").get("blade_clearance").and_then(py_float).unwrap_or(0.125)
}

/// `length` after the pipeline's design inset took the Python's default end for an
/// unnamed side, put right for the end this builder cuts there.
fn rebase_length(item: &Item, std: &Standards, mine: &str) -> f64 {
    let mut length = item.get("length").and_then(py_float).unwrap_or(0.0);
    for e in ["a", "b"] {
        if !truthy(item.get(&format!("end_{e}"))) {
            let assumed = cf_str(&defaults(), "damper_box_end");
            length += crate::pipeline::end_inset(std, &assumed) - crate::pipeline::end_inset(std, mine);
        }
    }
    length
}

struct Damper {
    plan: StraightPlan,
    n: usize,
    action: String,
    hole: f64,
    d2: f64,
    taper: bool,
    clr: f64,
    sx: f64,
    pitch: f64,
    chord: f64,
    span: f64,
    margin: f64,
    shaft: f64,
}

fn damper(item: &Item, std: &Standards, c: &Obj) -> Res<Damper> {
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let nf = num(&fp, "blades", Some(1.0), Some("number of blades"), super::rect_transitions::Chk { lo: Some(1.0), hi: Some(24.0), ..ANY })?;
    let n = nf.trunc();
    let typed = match fp.get("blades") {
        Some(v) if truthy(Some(v)) => py_float(v).unwrap_or(1.0),
        _ => 1.0,
    };
    if (typed - n).abs() > 1e-9 {
        return Err("blades must be a whole number".into());
    }
    let action = word_or(fp.get("action"), "parallel").to_lowercase();
    if action != "parallel" && action != "opposed" {
        return Err("action must be 'parallel' or 'opposed' - how the blades turn together".into());
    }
    let shaft = num(&fp, "shaft_dia", None, Some("shaft diameter"), POS)?;
    let d2 = num(item, "depth2", Some(plan.d), Some("depth at end B"), POS)?;
    let w2 = num(item, "width2", Some(plan.w), Some("width at end B"), POS)?;
    if (w2 - plan.w).abs() > 1e-9 {
        return Err(format!(
            "width at end B {} differs from the width {} - a tapered damper sleeve tapers in DEPTH only (the shafts run across the width); change the depth at end B, or leave the width alone",
            shop_inches(w2),
            shop_inches(plan.w)
        ));
    }
    let clr = blade_clearance(std);
    let sx = num(&fp, "shaft_x", Some(plan.l / 2.0), Some("shaft station from end A"), ANY)?;
    let taper = (d2 - plan.d).abs() > 1e-9;
    let d_here = plan.d + (d2 - plan.d) * sx / plan.l;
    let n = n as usize;
    let pitch = d_here / n as f64;
    let chord = pitch - clr;
    let span = plan.w - clr;
    if chord <= 0.0 {
        return Err(format!(
            "{n} blades in a {} depth leave {} each - less than the {} blade clearance; use fewer blades or a deeper duct",
            shop_inches(d_here),
            shop_inches(pitch),
            shop_inches(clr)
        ));
    }
    let swing = chord + cf_num(c, "swing_clearance");
    if swing > plan.l + 1e-9 {
        return Err(format!(
            "the blades swing {} but the casing is only {} long - lengthen it, use more (narrower) blades, or fewer",
            shop_inches(swing),
            shop_inches(plan.l)
        ));
    }
    let hole = shaft + cf_num(c, "shaft_hole_clearance");
    Ok(Damper { plan, n, action, hole, d2, taper, clr, sx, pitch, chord, span, margin: cf_num(c, "hole_margin"), shaft })
}

fn damper_build(item: &Item, std: &Standards, boxed: bool) -> Res<PatternResult> {
    let c = cf(std);
    let mut item = item.clone();
    if boxed {
        let l = rebase_length(&item, std, &cf_str(&c, "damper_box_end"));
        item.insert("length".into(), json!(l));
    }
    let p = damper(&item, std, &c)?;
    let plan = &p.plan;
    if boxed {
        item.insert("length".into(), json!(plan.l));
    }
    let de = if boxed { cf_str(&c, "damper_box_end") } else { "s_and_drive".into() };
    let ends = straight_ends(&item, &de, &de)?;
    let (mut blanks, mut notes, mut warns);
    if p.taper {
        let mut item2 = item.clone();
        item2.insert("end_a".into(), json!(ends.0));
        item2.insert("end_b".into(), json!(ends.1));
        if let Some(v) = ends.2 {
            item2.insert("end_a_flange".into(), json!(v));
        }
        if let Some(v) = ends.3 {
            item2.insert("end_b_flange".into(), json!(v));
        }
        let res = taper_sleeve(&item2, std, &p)?;
        blanks = res.blanks;
        notes = res.notes;
        warns = res.warnings;
    } else {
        let mut body = straight_body(&item, std, plan, if boxed { "CASING" } else { "SLEEVE" }, Some(ends))?;
        for i in 0..p.n {
            let v = (i as f64 + 0.5) * p.pitch - plan.d / 2.0;
            for face in ["left", "right"] {
                if v.abs() + p.hole / 2.0 > plan.d / 2.0 - p.margin + 1e-9 {
                    return Err(format!(
                        "shaft {} ({} hole) is too near the edge of the {} {face} face - leave {} of metal, or use fewer blades",
                        i + 1,
                        shop_inches(p.hole),
                        shop_inches(plan.d),
                        shop_inches(p.margin)
                    ));
                }
                cut_hole(&mut body, plan, face, v, p.sx, 0.0, 0.0, Some(p.hole));
            }
        }
        blanks = vec![body];
        notes = Vec::new();
        warns = vec![FIRST_ARTICLE.to_string()];
    }
    for i in 0..p.n {
        let mut b = Blank::new(format!("BLADE-{}", i + 1), rect_path(0.0, 0.0, p.span, p.chord));
        b.bend_lines = vec![crate::geometry::Line::new(crate::geometry::Pt::new(0.0, p.chord / 2.0), crate::geometry::Pt::new(p.span, p.chord / 2.0))];
        b.set("role", "blade");
        b.set_f64("shaft_dia", p.shaft);
        blanks.push(b);
    }
    let kind = if boxed { "Damper box" } else { "Damper sleeve" };
    notes.push(format!(
        "{kind} {} x {} x {}: {} {} blade(s) {:.4} x {:.4} (opening less the {}\" blade clearance), {} shaft holes at {}\" from end A{}",
        fmt_g(plan.w),
        fmt_g(plan.d),
        fmt_g(plan.l),
        p.n,
        p.action,
        p.span,
        p.chord,
        fmt_g(p.clr),
        shop_inches(p.hole),
        fmt_g(p.sx),
        if p.taper { format!(", tapering to {} deep", fmt_g(p.d2)) } else { String::new() }
    ));
    warns.push("VERIFY: blade size = the opening less damper.blade_clearance (round damper's key); the shaft hole is the shaft + gap2.rect_misc.shaft_hole_clearance - no production file cuts a rectangular damper".into());
    check_stock(&blanks, std, kind)?;
    let mut res = PatternResult::new(if boxed { "damper_box_rect" } else { "damper_sleeve_rect" });
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = kind.into();
    Ok(res)
}

/// A damper sleeve that tapers in depth: four Pittsburgh panels, the shaft holes cut in
/// the two side panels.
fn taper_sleeve(item: &Item, std: &Standards, p: &Damper) -> Res<PatternResult> {
    let plan = &p.plan;
    let (d1, d2) = (plan.d, p.d2);
    let f0 = crate::patterns::gap2::loft::Frame::new((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?;
    let f1 = crate::patterns::gap2::loft::Frame::new((0.0, 0.0, plan.l), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?;
    let rings = [super::rect_transitions::rect_ring(&f0, plan.w, d1), super::rect_transitions::rect_ring(&f1, plan.w, d2)];
    let mut ask = super::rect_transitions::RingAsk::new("Damper sleeve", format!("Tapered damper sleeve {} x {} -> {} x {}", fmt_g(plan.w), fmt_g(d1), fmt_g(plan.w), fmt_g(d2)));
    ask.pattern = "damper_sleeve_rect";
    ask.family = "rect_misc";
    let mut all = super::rect_transitions::defaults();
    all.extend(defaults());
    ask.defaults = all;
    let mut res = super::rect_transitions::ring_panels(item, std, &rings, &ask)?;
    let t = p.sx / plan.l;
    for (nm, flip) in [("RGT", false), ("LFT", true)] {
        let b = res.blanks.iter_mut().find(|b| b.name == nm).unwrap();
        let rungs: Vec<[[f64; 2]; 2]> = serde_json::from_value(b.meta["net_rungs"].clone()).unwrap();
        let ([l0, r0], [l1, r1]) = (rungs[0], rungs[rungs.len() - 1]);
        for i in 0..p.n {
            let s = (i as f64 + 0.5) / p.n as f64;
            let s_ = if flip { 1.0 - s } else { s };
            let lt = (l0[0] + (l1[0] - l0[0]) * t, l0[1] + (l1[1] - l0[1]) * t);
            let rt = (r0[0] + (r1[0] - r0[0]) * t, r0[1] + (r1[1] - r0[1]) * t);
            let cx = lt.0 + (rt.0 - lt.0) * s_;
            let cy = lt.1 + (rt.1 - lt.1) * s_;
            b.holes.push(circle_path(cx, cy, p.hole));
        }
    }
    res.warnings.push("VERIFY: on a tapered sleeve the shaft hole is cut round on the slanted side panel (the shaft is square to the side faces only when the width is constant, which it is)".into());
    Ok(res)
}

/// A straight sleeve with shaft holes and N blades, parallel or opposed, optionally
/// tapered in depth.
pub fn build_damper_sleeve_rect(item: &Item, std: &Standards) -> Res<PatternResult> {
    damper_build(item, std, false)
}

/// The flanged damper casing with its blades.
pub fn build_damper_box_rect(item: &Item, std: &Standards) -> Res<PatternResult> {
    damper_build(item, std, true)
}

// ---------------------------------------------------------------------------------
// straight_splitter
// ---------------------------------------------------------------------------------

/// A straight with a splitter vane and the slots its tabs pass through.
pub fn build_straight_splitter(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let split = num(&fp, "split_pos", Some(plan.w / 2.0), Some("splitter position from the left side"), ANY)?;
    if !(0.0 < split && split < plan.w) {
        return Err(format!("split_pos {} is outside the {} width - the vane stands between the sides", shop_inches(split), shop_inches(plan.w)));
    }
    let em = cf_num(&c, "vane_end_margin");
    let vl = num(&fp, "vane_len", Some(plan.l - 2.0 * em), Some("vane length"), POS)?;
    let tabs = num(&fp, "tabs", Some(cf_num(&c, "vane_tab_count")), Some("tabs per edge"), super::rect_transitions::Chk { lo: Some(1.0), hi: Some(12.0), ..ANY })?.trunc() as usize;
    let tw = num(&fp, "tab_w", Some(cf_num(&c, "vane_tab_w")), Some("tab width"), POS)?;
    let tl = num(&fp, "tab_len", Some(cf_num(&c, "vane_tab_len")), Some("tab length"), POS)?;
    let st = num(&fp, "slot_t", Some(cf_num(&c, "vane_slot_t")), Some("slot thickness"), POS)?;
    if vl > plan.l - 2.0 * cf_num(&c, "vane_min_clear") {
        return Err(format!("the vane {} is as long as the duct {} - make it shorter, it must stand clear of the end connectors", shop_inches(vl), shop_inches(plan.l)));
    }
    let z0 = (plan.l - vl) / 2.0;
    let pitch = vl / tabs as f64;
    if tw >= pitch - 1e-9 {
        return Err(format!("{tabs} tabs {} wide do not fit along {} - use fewer or narrower tabs", shop_inches(tw), shop_inches(vl)));
    }
    let zs: Vec<f64> = (0..tabs).map(|i| z0 + (i as f64 + 0.5) * pitch).collect();
    let margin = cf_num(&c, "hole_margin");
    let u = split - plan.w / 2.0;
    for face in ["top", "bottom"] {
        for &z in &zs {
            check_cutout(&plan, face, u, z, st, tw, margin, "a vane slot")?;
        }
    }
    let mut body = straight_body(item, std, &plan, "STRAIGHT", None)?;
    for face in ["top", "bottom"] {
        for &z in &zs {
            cut_hole(&mut body, &plan, face, u, z, st, tw, None);
        }
    }
    let d = plan.d;
    let (mut top_edge, mut bot_edge) = (Vec::new(), Vec::new());
    for &z in &zs {
        let a = z - z0;
        top_edge.extend([(a - tw / 2.0, tl + d), (a - tw / 2.0, 2.0 * tl + d), (a + tw / 2.0, 2.0 * tl + d), (a + tw / 2.0, tl + d)]);
        bot_edge.extend([(a - tw / 2.0, tl), (a - tw / 2.0, 0.0), (a + tw / 2.0, 0.0), (a + tw / 2.0, tl)]);
    }
    let mut outline = vec![(0.0, tl)];
    outline.extend(bot_edge);
    outline.extend([(vl, tl), (vl, tl + d)]);
    outline.extend(top_edge.into_iter().rev());
    outline.push((0.0, tl + d));
    let n = outline.len();
    let path = crate::geometry::Path::new((0..n).map(|i| crate::geometry::Line::new(crate::geometry::Pt::new(outline[i].0, outline[i].1), crate::geometry::Pt::new(outline[(i + 1) % n].0, outline[(i + 1) % n].1)).into()).collect(), true);
    let mut vane = Blank::new("VANE", path);
    vane.bend_lines = vec![
        crate::geometry::Line::new(crate::geometry::Pt::new(0.0, tl), crate::geometry::Pt::new(vl, tl)),
        crate::geometry::Line::new(crate::geometry::Pt::new(0.0, tl + d), crate::geometry::Pt::new(vl, tl + d)),
    ];
    vane.set("role", "vane");
    vane.set_f64("height", d);
    finish(
        "straight_splitter",
        "Splitter",
        vec![body, vane],
        std,
        vec![format!(
            "Straight {} x {} x {} with a {}\" splitter vane {}\" from the left, {tabs} tab(s) per edge through {} slots",
            fmt_g(plan.w),
            fmt_g(plan.d),
            fmt_g(plan.l),
            fmt_g(vl),
            fmt_g(split),
            2 * tabs
        )],
        vec![format!(
            "VERIFY: the vane stands square between the top and bottom faces, held by tabs through slots - the slot is the tab width by {} (gap2.rect_misc.vane_slot_t); the vane's leading edge is not angled",
            shop_inches(st)
        )],
    )
}

// ---------------------------------------------------------------------------------
// trunking_rising_branch
// ---------------------------------------------------------------------------------

fn design_inset(std: &Standards, key: &str) -> Res<f64> {
    Ok(std.end(key)?.get("design_inset").filter(|v| truthy(Some(v))).and_then(py_float).unwrap_or(0.0))
}

/// A rectangular straight with a rectangular branch rising from its top face.
pub fn build_trunking_rising_branch(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let bw = num(&fp, "branch_w", None, Some("branch width (across the main)"), POS)?;
    let bd = num(&fp, "branch_d", None, Some("branch depth (along the main)"), POS)?;
    let rise = num(&fp, "branch_len", None, Some("branch height"), POS)?;
    let z = station(item, std, &fp, "branch_x", plan.l / 2.0, "branch station from end A")?;
    let u = num(&fp, "branch_u", Some(0.0), Some("branch offset from the centre"), ANY)?;
    check_cutout(&plan, "top", u, z, bw, bd, cf_num(&c, "hole_margin"), "the branch hole")?;
    let ae = word_or(fp.get("attach_end"), &cf_str(&c, "attach_end"));
    let be = word_or(fp.get("branch_end"), &cf_str(&c, "branch_end"));
    let inset = design_inset(std, &be)? + design_inset(std, &ae)?;
    let net = rise - inset;
    if net <= 0.0 {
        return Err(format!("the branch height {} is too short for its connectors - the design inset takes {}; make it taller", shop_inches(rise), shop_inches(inset)));
    }
    let mut body = straight_body(item, std, &plan, "STRAIGHT", None)?;
    cut_hole(&mut body, &plan, "top", u, z, bw, bd, None);
    let mut br = wrap_blank(std, &[bw, bd, bw, bd], net, &ae, &be, &word_or(item.get("seam"), "pittsburgh"), "BRANCH", (None, None))?;
    br.set("role", "branch");
    finish(
        "trunking_rising_branch",
        "Trunking with rising branch",
        vec![body, br],
        std,
        vec![format!(
            "Straight {} x {} x {} with a {} x {} branch rising {}\" from the top face at {}\" from end A",
            fmt_g(plan.w),
            fmt_g(plan.d),
            fmt_g(plan.l),
            fmt_g(bw),
            fmt_g(bd),
            fmt_g(rise),
            fmt_g(z)
        )],
        vec![format!(
            "VERIFY: the branch is a straight wrap with a {ae} lip on the end that lands on the main (the hole is the branch's net size) - the same attach the round tee uses is a swedged flange; check the fit on the first article"
        )],
    )
}

// ---------------------------------------------------------------------------------
// tray_holes
// ---------------------------------------------------------------------------------

/// A flat tray with folded edges and a pattern of round holes centred on its floor.
pub fn build_tray_holes(item: &Item, std: &Standards) -> Res<PatternResult> {
    let c = cf(std);
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let h = num(item, "length", None, Some("fold height"), POS)?;
    let fp = fit_of(item);
    let whole = |key: &str, label: &str| -> Res<usize> { Ok(num(&fp, key, None, Some(label), super::rect_transitions::Chk { lo: Some(1.0), hi: Some(200.0), ..ANY })?.trunc() as usize) };
    let rows = whole("rows", "rows")?;
    let cols = whole("cols", "columns")?;
    let dia = num(&fp, "hole_dia", None, Some("hole diameter"), POS)?;
    let px = num(&fp, "pitch_x", None, Some("pitch across the columns"), POS)?;
    let py = num(&fp, "pitch_y", None, Some("pitch down the rows"), POS)?;
    let m = cf_num(&c, "hole_margin");
    for (what, pitch) in [("pitch_x", px), ("pitch_y", py)] {
        if pitch < dia + m - 1e-9 {
            return Err(format!(
                "{what} {} leaves less than {} of metal between {} holes - open the pitch or make the holes smaller",
                shop_inches(pitch),
                shop_inches(m),
                shop_inches(dia)
            ));
        }
    }
    let (span_x, span_y) = ((cols - 1) as f64 * px + dia, (rows - 1) as f64 * py + dia);
    if span_x > w - 2.0 * m + 1e-9 || span_y > d - 2.0 * m + 1e-9 {
        return Err(format!(
            "{cols} x {rows} holes of {} at {} x {} cover {} x {} - more than the {} x {} of floor that leaves {} of metal at the folds; use fewer, make the pitch tighter, or make the tray bigger",
            shop_inches(dia),
            shop_inches(px),
            shop_inches(py),
            shop_inches(span_x),
            shop_inches(span_y),
            shop_inches(w - 2.0 * m),
            shop_inches(d - 2.0 * m),
            shop_inches(m)
        ));
    }
    let mut hem_key = word_or(fp.get("hem_end"), &cf_str(&c, "tray_hem"));
    let hem = if given(fp.get("hem")) {
        let hm = num(&fp, "hem", None, Some("hem depth"), super::rect_transitions::NONNEG)?;
        hem_key = format!("hem {}", fmt_g(hm));
        hm
    } else {
        crate::patterns::radius_elbow::end_allow(std.end(&hem_key)?, &hem_key, None)
    };
    let mut bl = super::rect_boxes::pan_blank("TRAY", w, d, h, hem);
    bl.set("role", "tray");
    bl.set("hem_end", hem_key);
    let t = h + hem;
    let x0 = t + w / 2.0 - (cols - 1) as f64 * px / 2.0;
    let y0 = t + d / 2.0 - (rows - 1) as f64 * py / 2.0;
    for r in 0..rows {
        for cc in 0..cols {
            bl.holes.push(circle_path(x0 + cc as f64 * px, y0 + r as f64 * py, dia));
        }
    }
    finish(
        "tray_holes",
        "Perforated tray",
        vec![bl],
        std,
        vec![format!(
            "Tray {} x {} x {}: {rows} x {cols} holes {} dia at {} x {}, centred on the floor, {}\" hem on the top edge",
            fmt_g(w),
            fmt_g(d),
            fmt_g(h),
            fmt_g(dia),
            fmt_g(px),
            fmt_g(py),
            fmt_g(hem)
        )],
        vec!["VERIFY: the corners are cut open (the pan corner notch) for welding or riveting - no corner tab is cut; the hole pattern is centred on the floor".into()],
    )
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

impl StraightPlan {
    /// The 3D point on a face (x right, y up, z from end A).
    fn point(&self, face: &str, u: f64, z: f64) -> (f64, f64, f64) {
        match face {
            "top" => (u, self.d / 2.0, z),
            "bottom" => (u, -self.d / 2.0, z),
            "left" => (-self.w / 2.0, u, z),
            _ => (self.w / 2.0, u, z),
        }
    }
}

fn mesh_straight(typ: &str, plan: &StraightPlan, w2: Option<f64>, d2: Option<f64>) -> Res<crate::mesh3d::Mesh3D> {
    use super::loft::Frame;
    use super::rect_transitions::{RING, mesh_from_rings, rect_ring};
    let nz = |v: Option<f64>, d: f64| v.filter(|x| *x != 0.0).unwrap_or(d);
    let rings = [
        rect_ring(&Frame::new((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?, plan.w, plan.d),
        rect_ring(&Frame::new((0.0, 0.0, plan.l), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))?, nz(w2, plan.w), nz(d2, plan.d)),
    ];
    Ok(mesh_from_rings(typ, &rings, &RING, Vec::new()))
}

/// The extra pieces drawn into a mesh (its counts and piece names put right).
fn merge(mut m: crate::mesh3d::Mesh3D, extra: crate::mesh3d::B) -> crate::mesh3d::Mesh3D {
    let off = m.vertices.len();
    m.vertices.extend(extra.v);
    m.faces.extend(extra.f.iter().map(|f| [f[0] + off, f[1] + off, f[2] + off]));
    m.normals.extend(extra.n);
    m.pieces.extend(extra.p);
    m.meta.insert("n_vertices".into(), json!(m.vertices.len()));
    m.meta.insert("n_faces".into(), json!(m.faces.len()));
    let mut names = m.pieces.clone();
    names.sort();
    names.dedup();
    m.meta.insert("piece_names".into(), json!(names));
    m
}

fn mesh_door(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    use super::loft::{add, cross, dot, mul, sub};
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let face = face_arg(&fp, "door_face", "top")?;
    let dw = num(&fp, "door_w", None, Some("door width (across the face)"), POS)?;
    let dh = num(&fp, "door_h", None, Some("door height (along the duct)"), POS)?;
    let z = station(item, std, &fp, "door_x", plan.l / 2.0, "door station from end A")?;
    let u = num(&fp, "door_u", Some(0.0), Some("door offset from the face centre"), ANY)?;
    check_cutout(&plan, &face, u, z, dw, dh, cf_num(&c, "hole_margin"), "the door cutout")?;
    let m = mesh_straight("straight_access_door", &plan, None, None)?;
    let t = 0.0625;
    let n = match face.as_str() {
        "top" => (0.0, 1.0, 0.0),
        "bottom" => (0.0, -1.0, 0.0),
        "left" => (-1.0, 0.0, 0.0),
        _ => (1.0, 0.0, 0.0),
    };
    let ax = if face == "top" || face == "bottom" { (1.0, 0.0, 0.0) } else { (0.0, 1.0, 0.0) };
    let ov = cf_num(&c, "door_overlap");
    let (hu, hz) = (dw / 2.0 + ov, dh / 2.0 + ov);
    let ctr = plan.point(&face, u, z);
    let pts: Vec<(f64, f64, f64)> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(sa, sb)| add(add(add(ctr, mul(ax, sa * hu)), mul((0.0, 0.0, 1.0), sb * hz)), mul(n, t))).collect();
    let cr = cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]));
    let mut bld = crate::mesh3d::B::default();
    if dot(cr, n) > 0.0 {
        bld.add_quad(pts[0], pts[1], pts[2], pts[3], "DOOR");
    } else {
        bld.add_quad(pts[0], pts[3], pts[2], pts[1], "DOOR");
    }
    Ok(merge(m, bld))
}

fn mesh_plate(item: &Item, std: &Standards, typ: &str) -> Res<crate::mesh3d::Mesh3D> {
    let c = cf(std);
    let fp = fit_of(item);
    let w = num(item, "width", None, Some("width"), POS)?;
    let h = num(item, "length", None, Some("height"), POS)?;
    let spec = plate_hole(&fp, w, h, &c, typ)?;
    let mut bld = crate::mesh3d::B::default();
    let (u0, u1, v0, v1) = (spec.u - spec.hw, spec.u + spec.hw, spec.v - spec.hh, spec.v + spec.hh);
    for (a, b, cc, d) in [(0.0, 0.0, w, v0), (0.0, v1, w, h), (0.0, v0, u0, v1), (u1, v0, w, v1)] {
        if cc - a > 1e-9 && d - b > 1e-9 {
            bld.add_quad((a, b, 0.0), (cc, b, 0.0), (cc, d, 0.0), (a, d, 0.0), "PLATE");
        }
    }
    let has_collar = match fp.get("collar") {
        None | Some(Value::Null) => typ == "tap_plate",
        Some(Value::String(s)) if s.is_empty() => typ == "tap_plate",
        Some(v) => !matches!(crate::pipeline::py_str(v).to_lowercase().as_str(), "no" | "0" | "false" | "none"),
    };
    if has_collar {
        let length = match fp.get("collar_length").filter(|v| truthy(Some(v))) {
            Some(v) => super::rect_transitions::py_float(v).ok_or_else(|| format!("ValueError: could not convert string to float: {}", py_repr(v)))?,
            None => cf_num(&c, "tap_insertion"),
        };
        let ring: Vec<(f64, f64)> = if spec.round {
            (0..33).map(|i| (spec.u + spec.hw * (360f64.to_radians() * i as f64 / 32.0).cos(), spec.v + spec.hw * (360f64.to_radians() * i as f64 / 32.0).sin())).collect()
        } else {
            vec![(u0, v0), (u1, v0), (u1, v1), (u0, v1), (u0, v0)]
        };
        for i in 0..ring.len() - 1 {
            let (a, b) = (ring[i], ring[i + 1]);
            bld.add_quad((a.0, a.1, 0.0), (b.0, b.1, 0.0), (b.0, b.1, length), (a.0, a.1, length), "COLLAR");
        }
    }
    Ok(bld.mesh(typ, crate::mesh3d::KIND_TRUE, Vec::new()))
}

fn mesh_damper(item: &Item, std: &Standards, typ: &str, boxed: bool) -> Res<crate::mesh3d::Mesh3D> {
    let c = cf(std);
    let mut item = item.clone();
    if boxed {
        let l = rebase_length(&item, std, &cf_str(&c, "damper_box_end"));
        item.insert("length".into(), json!(l));
    }
    let p = damper(&item, std, &c)?;
    let plan = &p.plan;
    let m = mesh_straight(typ, plan, Some(plan.w), Some(p.d2))?;
    let d_here = plan.d + (p.d2 - plan.d) * p.sx / plan.l;
    let mut bld = crate::mesh3d::B::default();
    for i in 0..p.n {
        let v = (i as f64 + 0.5) * p.pitch - d_here / 2.0;
        let ang = 45f64.to_radians() * if p.action == "opposed" && i % 2 == 1 { -1.0 } else { 1.0 };
        let (hc, hs) = (p.chord / 2.0, p.span / 2.0);
        let (dy, dz) = (hc * ang.cos(), hc * ang.sin());
        bld.add_quad((-hs, v - dy, p.sx - dz), (hs, v - dy, p.sx - dz), (hs, v + dy, p.sx + dz), (-hs, v + dy, p.sx + dz), &format!("BLADE-{}", i + 1));
    }
    Ok(merge(m, bld))
}

fn mesh_splitter(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let split = num(&fp, "split_pos", Some(plan.w / 2.0), Some("splitter position from the left side"), ANY)?;
    if !(0.0 < split && split < plan.w) {
        return Err(format!("split_pos {} is outside the {} width - the vane stands between the sides", shop_inches(split), shop_inches(plan.w)));
    }
    let em = cf_num(&c, "vane_end_margin");
    let vl = num(&fp, "vane_len", Some(plan.l - 2.0 * em), Some("vane length"), POS)?;
    let tabs = num(&fp, "tabs", Some(cf_num(&c, "vane_tab_count")), Some("tabs per edge"), super::rect_transitions::Chk { lo: Some(1.0), hi: Some(12.0), ..ANY })?.trunc() as usize;
    let tw = num(&fp, "tab_w", Some(cf_num(&c, "vane_tab_w")), Some("tab width"), POS)?;
    num(&fp, "tab_len", Some(cf_num(&c, "vane_tab_len")), Some("tab length"), POS)?;
    let st = num(&fp, "slot_t", Some(cf_num(&c, "vane_slot_t")), Some("slot thickness"), POS)?;
    if vl > plan.l - 2.0 * cf_num(&c, "vane_min_clear") {
        return Err(format!("the vane {} is as long as the duct {} - make it shorter, it must stand clear of the end connectors", shop_inches(vl), shop_inches(plan.l)));
    }
    let z0 = (plan.l - vl) / 2.0;
    let pitch = vl / tabs as f64;
    if tw >= pitch - 1e-9 {
        return Err(format!("{tabs} tabs {} wide do not fit along {} - use fewer or narrower tabs", shop_inches(tw), shop_inches(vl)));
    }
    let u = split - plan.w / 2.0;
    for face in ["top", "bottom"] {
        for i in 0..tabs {
            check_cutout(&plan, face, u, z0 + (i as f64 + 0.5) * pitch, st, tw, cf_num(&c, "hole_margin"), "a vane slot")?;
        }
    }
    let m = mesh_straight("straight_splitter", &plan, None, None)?;
    let mut bld = crate::mesh3d::B::default();
    let (z1, hd) = (z0 + vl, plan.d / 2.0);
    bld.add_quad((u, -hd, z0), (u, hd, z0), (u, hd, z1), (u, -hd, z1), "VANE");
    Ok(merge(m, bld))
}

fn mesh_rising_branch(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    use super::loft::Frame;
    use super::rect_transitions::{RING, mesh_from_rings, rect_ring};
    let c = cf(std);
    let plan = plan_of(item)?;
    let fp = fit_of(item);
    let bw = num(&fp, "branch_w", None, Some("branch width (across the main)"), POS)?;
    let bd = num(&fp, "branch_d", None, Some("branch depth (along the main)"), POS)?;
    let rise = num(&fp, "branch_len", None, Some("branch height"), POS)?;
    let z = station(item, std, &fp, "branch_x", plan.l / 2.0, "branch station from end A")?;
    let u = num(&fp, "branch_u", Some(0.0), Some("branch offset from the centre"), ANY)?;
    check_cutout(&plan, "top", u, z, bw, bd, cf_num(&c, "hole_margin"), "the branch hole")?;
    let ae = word_or(fp.get("attach_end"), &cf_str(&c, "attach_end"));
    let be = word_or(fp.get("branch_end"), &cf_str(&c, "branch_end"));
    let inset = design_inset(std, &be)? + design_inset(std, &ae)?;
    if rise - inset <= 0.0 {
        return Err(format!("the branch height {} is too short for its connectors - the design inset takes {}; make it taller", shop_inches(rise), shop_inches(inset)));
    }
    let m = mesh_straight("trunking_rising_branch", &plan, None, None)?;
    let top = plan.d / 2.0;
    let rings = [
        rect_ring(&Frame::new((u, top, z), (1.0, 0.0, 0.0), (0.0, 0.0, 1.0))?, bw, bd),
        rect_ring(&Frame::new((u, top + rise, z), (1.0, 0.0, 0.0), (0.0, 0.0, 1.0))?, bw, bd),
    ];
    let b = mesh_from_rings("trunking_rising_branch", &rings, &RING, Vec::new());
    let extra = crate::mesh3d::B { v: b.vertices, f: b.faces, n: b.normals, p: b.pieces };
    Ok(merge(m, extra))
}

fn mesh_tray(item: &Item, std: &Standards) -> Res<crate::mesh3d::Mesh3D> {
    let c = cf(std);
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let h = num(item, "length", None, Some("fold height"), POS)?;
    let fp = fit_of(item);
    let whole = |key: &str, label: &str| -> Res<usize> { Ok(num(&fp, key, None, Some(label), super::rect_transitions::Chk { lo: Some(1.0), hi: Some(200.0), ..ANY })?.trunc() as usize) };
    let rows = whole("rows", "rows")?;
    let cols = whole("cols", "columns")?;
    let dia = num(&fp, "hole_dia", None, Some("hole diameter"), POS)?;
    let px = num(&fp, "pitch_x", None, Some("pitch across the columns"), POS)?;
    let py = num(&fp, "pitch_y", None, Some("pitch down the rows"), POS)?;
    let m = cf_num(&c, "hole_margin");
    for (what, pitch) in [("pitch_x", px), ("pitch_y", py)] {
        if pitch < dia + m - 1e-9 {
            return Err(format!("{what} {} leaves less than {} of metal between {} holes - open the pitch or make the holes smaller", shop_inches(pitch), shop_inches(m), shop_inches(dia)));
        }
    }
    let (span_x, span_y) = ((cols - 1) as f64 * px + dia, (rows - 1) as f64 * py + dia);
    if span_x > w - 2.0 * m + 1e-9 || span_y > d - 2.0 * m + 1e-9 {
        return Err(format!(
            "{cols} x {rows} holes of {} at {} x {} cover {} x {} - more than the {} x {} of floor that leaves {} of metal at the folds; use fewer, make the pitch tighter, or make the tray bigger",
            shop_inches(dia),
            shop_inches(px),
            shop_inches(py),
            shop_inches(span_x),
            shop_inches(span_y),
            shop_inches(w - 2.0 * m),
            shop_inches(d - 2.0 * m),
            shop_inches(m)
        ));
    }
    if given(fp.get("hem")) {
        num(&fp, "hem", None, Some("hem depth"), super::rect_transitions::NONNEG)?;
    } else {
        std.end(&word_or(fp.get("hem_end"), &cf_str(&c, "tray_hem")))?;
    }
    let plan = super::rect_boxes::BoxPlan::new(w, d, h, "top")?;
    let mut bld = crate::mesh3d::B::default();
    for face in ["top", "bottom", "front", "back", "left", "right"] {
        if face != "top" {
            super::rect_boxes::outward_quad(&mut bld, super::rect_boxes::face_quad(&plan, face), face, "TRAY");
        }
    }
    Ok(bld.mesh("tray_holes", crate::mesh3d::KIND_TRUE, Vec::new()))
}

/// A misc type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    Some(match typ {
        "straight_access_door" => mesh_door(item, std),
        "cap_with_hole" => {
            let mut it = item.clone();
            it.insert("length".into(), item.get("depth").cloned().unwrap_or(Value::Null));
            mesh_plate(&it, std, typ)
        }
        "tap_plate" => mesh_plate(item, std, typ),
        "damper_sleeve_rect" => mesh_damper(item, std, typ, false),
        "damper_box_rect" => mesh_damper(item, std, typ, true),
        "straight_splitter" => mesh_splitter(item, std),
        "trunking_rising_branch" => mesh_rising_branch(item, std),
        "tray_holes" => mesh_tray(item, std),
        _ => return None,
    })
}
