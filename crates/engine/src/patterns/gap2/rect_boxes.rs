//! The rectangular box family of the second batch: plenum box, grille box (flat or
//! sloped), filter box, slotted plenum, skip box.
//!
//! A box is a rectangular duct of cross-section a x b and length c, wrapped around the
//! axis square to its open face (the vertical axis when it is closed). The BODY is one
//! wrap cut by the straight-duct notch pass (connector notches at the bends, the corner
//! chains, one longitudinal seam: pocket at one end of the girth, tab at the other).
//! Each closed end is an end-cap pan sized to the cross-section; an open end is a flange
//! on the body (the face a grille or diffuser screws to). A hole in a side face is cut in
//! the body, a hole in an end face in its cap; a collar is its own blank (the round
//! collar strip, or the rectangular tap collar). Sizes are net, fold line to fold line.
//!
//! A hole is placed by the centre of its feature, measured from the lower-left corner of
//! the face seen from outside with up = +z; top and bottom are drawn as on the plan (x
//! from the left side, y from the front).

use super::rect_transitions::{ANY, Chk, FIRST_ARTICLE, NONNEG, POS, Res, RingAsk, cf_num, cf_str, cfg, fit_of, given, num, ring_panels, word_or};
use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Line, Path, Pt, py_hypot};
use crate::job::{Item, fmt_g};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_sum;
use crate::pipeline::{piece_fits_stock, stock_limit_text};
use crate::standards::{Obj, Standards, num as snum};
use serde_json::{Value, json};

fn defaults() -> Obj {
    json!({
        "collar_margin": 1.0,
        "cap_end": "s_and_drive",
        "open_end": "flange_out",
        "tap_insertion": 1.5,
        "rail_lip": 0.75,
        "rail_clearance": 0.125,
        "rail_end_margin": 1.0,
        "hem_end": "hem_half",
        "max_slope_deg": 45.0
    })
    .as_object()
    .unwrap()
    .clone()
}

const FACES: [&str; 6] = ["top", "bottom", "front", "back", "left", "right"];

// ---------------------------------------------------------------------------------
// holes
// ---------------------------------------------------------------------------------

/// A full circle as one endpoint-less arc, counter-clockwise.
pub fn circle_path(cx: f64, cy: f64, dia: f64) -> Path {
    Path::new(vec![Arc::new(Pt::new(cx, cy), dia / 2.0, 0.0, 360.0).into()], true)
}

/// An axis-square rectangle from its lower-left corner.
pub fn rect_path(x: f64, y: f64, w: f64, h: f64) -> Path {
    Path::polygon(&[Pt::new(x, y), Pt::new(x + w, y), Pt::new(x + w, y + h), Pt::new(x, y + h)])
}

pub(crate) fn rect_hole_path(cx: f64, cy: f64, w: f64, h: f64) -> Path {
    rect_path(cx - w / 2.0, cy - h / 2.0, w, h)
}

/// Refuse, by name, a piece the table cannot cut - unless segmenting is on for the item,
/// which cuts it.
pub fn check_stock(blanks: &[Blank], std: &Standards, what: &str) -> Res<()> {
    if crate::segmenting::stock_check_deferred() {
        return Ok(());
    }
    for b in blanks {
        if piece_fits_stock(b, std) {
            continue;
        }
        let (w, h) = b.size();
        return Err(format!(
            "{}{} develops {} x {} - {}; make the box smaller, cut it as flat panels (the panel type) joined on the job, or turn on OVERSIZE PIECES on the Nest (segmenting)",
            if what.is_empty() { String::new() } else { format!("{what} ") },
            b.name,
            shop_inches(w.max(h)),
            shop_inches(w.min(h)),
            stock_limit_text(std)
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------
// a wrap blank
// ---------------------------------------------------------------------------------

/// One closed wrap: `panels` around, `length` between the connector lines (net), the
/// pocket strip at the left end of the girth and the tab strip at the right.
pub fn wrap_blank(std: &Standards, panels: &[f64], length: f64, end_a: &str, end_b: &str, seam_key: &str, name: &str, depths: (Option<f64>, Option<f64>)) -> Res<Blank> {
    let seam = std.seam(seam_key)?;
    let (pocket, tab) = (snum(seam, "allow_a", 0.0), snum(seam, "allow_b", 0.0));
    let spec = crate::patterns::panel::wrap_from_panels(panels, length, std, end_a, end_b, (pocket, tab), depths, (0.0, 0.0), name)?;
    let mut bl = crate::notch::notched_outline(&spec);
    let kinds = [crate::seam_map::role_kind(seam, 'a', seam_key).to_string(), crate::seam_map::role_kind(seam, 'b', seam_key).to_string()];
    let mut sorted = kinds.to_vec();
    sorted.sort();
    sorted.dedup();
    bl.set("seam_kinds", json!(sorted));
    // the seam map: the one-piece wrap's pocket strip on the left of the girth, its tab
    // on the right, locking into each other
    let (y0, y1) = (spec.end_a.allow, spec.end_a.allow + length);
    let o = |out| crate::seam_map::EdgeOpts { out: Some(out), ..Default::default() };
    let edges = vec![
        crate::seam_map::seam_edge(name, "left", &kinds[0], seam_key, pocket, None, &[(pocket, y0), (pocket, y1)], &o((-1.0, 0.0)))?,
        crate::seam_map::seam_edge(name, "right", &kinds[1], seam_key, tab, None, &[(spec.girth - tab, y0), (spec.girth - tab, y1)], &o((1.0, 0.0)))?,
    ];
    crate::seam_map::set_edges(&mut bl, edges);
    let joints = crate::seam_map::link(std::slice::from_mut(&mut bl), &[crate::seam_map::pair((name, "right"), (name, "left"))], seam_key)?;
    bl.set("joints", Value::Array(joints));
    bl.set_f64("seam_left", pocket);
    bl.set_f64("seam_right", tab);
    bl.set_f64("end_allow_a", spec.end_a.allow);
    bl.set_f64("end_allow_b", spec.end_b.allow);
    bl.set_f64("length", length);
    Ok(bl)
}

// ---------------------------------------------------------------------------------
// the box: faces, axes and coordinates
// ---------------------------------------------------------------------------------

/// A W x D x H box wrapped round the axis square to its open face.
pub(crate) struct BoxPlan {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    open_face: String,
    axis: char,
    a: f64,
    b: f64,
    c: f64,
    panel_faces: [&'static str; 4],
    end_faces: [&'static str; 2],
}

impl BoxPlan {
    pub(crate) fn new(w: f64, d: f64, h: f64, open_face: &str) -> Res<Self> {
        if open_face != "none" && !FACES.contains(&open_face) {
            return Err(format!("open_face {} is not a face - use none, top, bottom, front, back, left or right", py_repr(&json!(open_face))));
        }
        let (axis, a, b, c, panel_faces, end_faces) = match open_face {
            "front" | "back" => ('y', h, w, d, ["left", "top", "right", "bottom"], ["front", "back"]),
            "left" | "right" => ('x', d, h, w, ["bottom", "back", "top", "front"], ["left", "right"]),
            _ => ('z', w, d, h, ["front", "right", "back", "left"], ["bottom", "top"]),
        };
        Ok(Self { w, d, h, open_face: open_face.to_string(), axis, a, b, c, panel_faces, end_faces })
    }

    pub(crate) fn panels(&self) -> [f64; 4] {
        [self.a, self.b, self.a, self.b]
    }

    fn pqw(&self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        match self.axis {
            'z' => (x, y, z),
            'y' => (z, x, y),
            _ => (y, z, x),
        }
    }

    pub(crate) fn face_dims(&self, face: &str) -> (f64, f64) {
        match face {
            "top" | "bottom" => (self.w, self.d),
            "front" | "back" => (self.w, self.h),
            _ => (self.d, self.h),
        }
    }

    pub(crate) fn face_point(&self, face: &str, u: f64, v: f64) -> (f64, f64, f64) {
        let (w, d, h) = (self.w, self.d, self.h);
        match face {
            "top" => (u, v, h),
            "bottom" => (u, v, 0.0),
            "front" => (u, 0.0, v),
            "back" => (w - u, d, v),
            "left" => (0.0, d - u, v),
            _ => (w, u, v),
        }
    }

    fn on_wrap(&self, face: &str) -> bool {
        self.panel_faces.contains(&face)
    }

    pub(crate) fn wrap_xy(&self, p3: (f64, f64, f64), face: &str, seam_left: f64, ea_allow: f64) -> (f64, f64) {
        let (p, q, w) = self.pqw(p3.0, p3.1, p3.2);
        let k = self.panel_faces.iter().position(|f| *f == face).unwrap();
        let s = [p, q, self.a - p, self.b - q][k];
        (seam_left + py_sum(self.panels()[..k].iter().copied()) + s, ea_allow + w)
    }

    fn cap_xy(&self, p3: (f64, f64, f64), face: &str, f: f64) -> (f64, f64) {
        let (p, q, _w) = self.pqw(p3.0, p3.1, p3.2);
        if face == self.end_faces[0] { (f + (self.a - p), f + q) } else { (f + p, f + q) }
    }
}

/// One collar or slot, read and placed on its face.
#[derive(Clone, Debug)]
pub(crate) struct HoleSpec {
    pub face: String,
    pub round: bool,
    pub u: f64,
    pub v: f64,
    pub collar: bool,
    pub hw: f64,
    pub hh: f64,
    pub name: String,
    pub length: Option<f64>,
}

fn lower_word(v: Option<&Value>, default: &str) -> String {
    word_or(v, default).to_lowercase()
}

fn hole_specs(fp: &Obj, plan: &BoxPlan, cf: &Obj) -> Res<Vec<HoleSpec>> {
    let raw = match fp.get("collars") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("collars must be a list of {face, shape, dia | w and h, x, y, length}".into()),
    };
    let mut out = Vec::new();
    for (i, c) in raw.iter().enumerate() {
        let Some(c) = c.as_object() else {
            return Err(format!("collar {} must be {{face, shape, dia | w and h, x, y, length}}", i + 1));
        };
        out.push(one_hole(c, plan, &format!("collar {}", i + 1), true)?);
    }
    check_holes(&out, plan, cf)?;
    Ok(out)
}

pub(crate) fn one_hole(c: &Obj, plan: &BoxPlan, what: &str, collar: bool) -> Res<HoleSpec> {
    let face = lower_word(c.get("face"), "top");
    if !FACES.contains(&face.as_str()) {
        return Err(format!("{what}: face {} is not a face - use top, bottom, front, back, left or right", py_repr(&json!(face))));
    }
    if face == plan.open_face {
        return Err(format!("{what}: the {face} face is the open face - put it on a closed face"));
    }
    let shape = lower_word(c.get("shape"), if c.contains_key("w") && !c.contains_key("dia") { "rect" } else { "round" });
    if shape != "round" && shape != "rect" {
        return Err(format!("{what}: shape must be round or rect"));
    }
    let (hw, hh) = if shape == "round" {
        let dia = num(c, "dia", None, Some(&format!("{what} diameter")), POS)?;
        (dia / 2.0, dia / 2.0)
    } else {
        let w = num(c, "w", None, Some(&format!("{what} width")), POS)?;
        let h = num(c, "h", None, Some(&format!("{what} height")), POS)?;
        (w / 2.0, h / 2.0)
    };
    let (fw, fh) = plan.face_dims(&face);
    let u = num(c, "x", Some(fw / 2.0), Some(&format!("{what} x")), ANY)?;
    let v = num(c, "y", Some(fh / 2.0), Some(&format!("{what} y")), ANY)?;
    let length = if given(c.get("length")) { Some(num(c, "length", None, Some(&format!("{what} length")), POS)?) } else { None };
    Ok(HoleSpec { face, round: shape == "round", u, v, collar, hw, hh, name: what.to_string(), length })
}

pub(crate) fn check_holes(specs: &[HoleSpec], plan: &BoxPlan, cf: &Obj) -> Res<()> {
    let m = cf_num(cf, "collar_margin");
    for s in specs {
        let (fw, fh) = plan.face_dims(&s.face);
        if s.u - s.hw < m - 1e-9 || s.u + s.hw > fw - m + 1e-9 || s.v - s.hh < m - 1e-9 || s.v + s.hh > fh - m + 1e-9 {
            let size = if s.round { format!("{} round", shop_inches(2.0 * s.hw)) } else { format!("{} x {}", shop_inches(2.0 * s.hw), shop_inches(2.0 * s.hh)) };
            return Err(format!(
                "{} ({size} on the {} face at {}, {}) does not fit the {} x {} face with {} of metal round it - make it smaller, move it toward the middle, or make the box bigger",
                s.name,
                s.face,
                shop_inches(s.u),
                shop_inches(s.v),
                shop_inches(fw),
                shop_inches(fh),
                shop_inches(m)
            ));
        }
    }
    for (i, a) in specs.iter().enumerate() {
        for b in &specs[i + 1..] {
            if a.face != b.face {
                continue;
            }
            if (a.u - b.u).abs() < a.hw + b.hw + m - 1e-9 && (a.v - b.v).abs() < a.hh + b.hh + m - 1e-9 {
                return Err(format!(
                    "{} and {} overlap on the {} face (they need {} of metal between them) - move one or make them smaller",
                    a.name,
                    b.name,
                    a.face,
                    shop_inches(m)
                ));
            }
        }
    }
    Ok(())
}

/// Cut the hole of `s` in `blank`, its corners carried through `to_xy`.
pub(crate) fn place_hole(blank: &mut Blank, to_xy: &dyn Fn((f64, f64, f64)) -> (f64, f64), plan: &BoxPlan, s: &HoleSpec) {
    let mut pts = Vec::new();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            pts.push(to_xy(plan.face_point(&s.face, s.u + sx * s.hw, s.v + sy * s.hh)));
        }
    }
    let fold = |f: fn(f64, f64) -> f64, k: usize, init: f64| pts.iter().map(|p| if k == 0 { p.0 } else { p.1 }).fold(init, f);
    let (x0, x1) = (fold(f64::min, 0, f64::INFINITY), fold(f64::max, 0, f64::NEG_INFINITY));
    let (y0, y1) = (fold(f64::min, 1, f64::INFINITY), fold(f64::max, 1, f64::NEG_INFINITY));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    blank.holes.push(if s.round { circle_path(cx, cy, 2.0 * s.hw) } else { rect_hole_path(cx, cy, x1 - x0, y1 - y0) });
}

// ---------------------------------------------------------------------------------
// collars
// ---------------------------------------------------------------------------------

/// The collar of one hole as its own blank.
pub(crate) fn collar_blank(std: &Standards, s: &HoleSpec, cf: &Obj, label: &str) -> Res<Blank> {
    if s.round {
        let r = crate::patterns::round_hardware::round_collar(2.0 * s.hw, std, label, s.length, None, 1)?;
        let mut b = r.blanks.into_iter().next().ok_or("the collar strip vanished")?;
        b.name = label.to_string();
        b.set("role", "collar");
        b.set("shape", "round");
        b.set_f64("dia", 2.0 * s.hw);
        return Ok(b);
    }
    let ins = s.length.filter(|l| *l != 0.0).unwrap_or_else(|| cf_num(cf, "tap_insertion"));
    let it = json!({"fit_params": {"tap_width": 2.0 * s.hw, "tap_depth": 2.0 * s.hh, "insertion_depth": ins}});
    let r = crate::patterns::taps::rect_tap(it.as_object().unwrap(), std)?;
    let mut b = r.blanks.into_iter().next().ok_or("the tap collar vanished")?;
    b.name = label.to_string();
    b.set("role", "collar");
    b.set("shape", "rect");
    b.set_f64("w", 2.0 * s.hw);
    b.set_f64("h", 2.0 * s.hh);
    Ok(b)
}

// ---------------------------------------------------------------------------------
// the plenum core
// ---------------------------------------------------------------------------------

/// A raw flange depth as the transition reads it.
fn flange_depth(raw: Option<&Value>) -> Res<Option<f64>> {
    if !given(raw) {
        return Ok(None);
    }
    let raw = raw.unwrap();
    let v = super::rect_transitions::py_float(raw).ok_or_else(|| format!("flange depth {} is not a number", py_repr(raw)))?;
    if v <= 0.0 {
        return Err(format!("flange depth must be positive, got {}", py_repr(&json!(v))));
    }
    Ok(Some(v))
}

fn truthy_or<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    if crate::standards::truthy(a) { a } else { b }
}

/// (end class, depth override, allowance, face) at one end of the body.
type EndInfo = (String, Option<f64>, f64, &'static str);

/// The body's two ends.
fn ends_for(plan: &BoxPlan, item: &Item, std: &Standards, cf: &Obj) -> Res<Vec<EndInfo>> {
    let closed_a = word_or(item.get("end_a"), &cf_str(cf, "cap_end"));
    let closed_b = word_or(item.get("end_b"), &cf_str(cf, "cap_end"));
    let fp = fit_of(item);
    let mut out = Vec::new();
    for (side, face, closed) in [("a", plan.end_faces[0], &closed_a), ("b", plan.end_faces[1], &closed_b)] {
        let open = face == plan.open_face;
        let key = if open { cf_str(cf, "open_end") } else { closed.clone() };
        let e = std.end(&key)?;
        let fl = if open { fp.get("flange") } else { None };
        let depth = flange_depth(truthy_or(item.get(&format!("end_{side}_flange")), fl))?;
        let allow = crate::patterns::radius_elbow::end_allow(e, &key, depth);
        out.push((key, depth, allow, face));
    }
    Ok(out)
}

/// Body + caps + collars for a box; `specs` = its collars and slots.
fn build_box(item: &Item, std: &Standards, open_face: &str, specs: &[HoleSpec], kind: &str, note: String, cf: &Obj, extra: Vec<Blank>) -> Res<PatternResult> {
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let h = num(item, "length", None, Some("height"), POS)?;
    let plan = BoxPlan::new(w, d, h, open_face)?;
    let seam_key = word_or(item.get("seam"), "pittsburgh");
    let ends = ends_for(&plan, item, std, cf)?;
    for s in specs {
        if s.face == open_face {
            return Err(format!("{} is on the open {open_face} face", s.name));
        }
    }
    let mut body = wrap_blank(std, &plan.panels(), plan.c, &ends[0].0, &ends[1].0, &seam_key, "BODY", (ends[0].1, ends[1].1))?;
    let mut notes = vec![note];
    let mut caps: Vec<(&'static str, Blank, f64)> = Vec::new();
    for (key, depth, allow, face) in &ends {
        if *face == open_face {
            notes.push(format!("The {face} face is open: a {}\" flange on the body (for the grille or diffuser)", fmt_g(*allow)));
            continue;
        }
        let it = json!({"width": plan.a, "depth": plan.b, "fit_params": {"fold": key, "fold_depth": depth}});
        let r = crate::patterns::end_cap::end_cap(it.as_object().unwrap(), std).map_err(|e| format!("the {face} cap: {e}"))?;
        let mut cap = r.blanks.into_iter().next().ok_or("the cap vanished")?;
        cap.name = format!("CAP-{}", face.to_uppercase());
        cap.set("role", "cap");
        cap.set("face", *face);
        cap.set("fold", key.clone());
        caps.push((face, cap, *allow));
    }
    let (seam_left, ea_allow) = (body.meta_f64("seam_left").unwrap_or(0.0), body.meta_f64("end_allow_a").unwrap_or(0.0));
    let mut collars = Vec::new();
    for s in specs {
        if plan.on_wrap(&s.face) {
            place_hole(&mut body, &|p| plan.wrap_xy(p, &s.face, seam_left, ea_allow), &plan, s);
        } else {
            let (_, cap, f) = caps.iter_mut().find(|c| c.0 == s.face).ok_or_else(|| format!("'{}'", s.face))?;
            let f = *f;
            place_hole(cap, &|p| plan.cap_xy(p, &s.face, f), &plan, s);
        }
        if s.collar {
            let mut cb = collar_blank(std, s, cf, &format!("COLLAR-{}", collars.len() + 1))?;
            cb.set("face", s.face.clone());
            collars.push(cb);
        }
    }
    let mut blanks = vec![body];
    blanks.extend(caps.into_iter().map(|c| c.1));
    blanks.extend(collars);
    blanks.extend(extra);
    check_stock(&blanks, std, kind)?;
    let mut warns = vec![
        FIRST_ARTICLE.to_string(),
        "VERIFY: the box is cut as one wrap + end caps with the straight-duct and S&D-head constructions; no production file cuts a plenum - check the corners and the cap fit on the first article".to_string(),
    ];
    if specs.iter().any(|s| s.collar) {
        warns.push("VERIFY: collars reuse the round collar strip and the rectangular tap collar (taps.rect.*, never shop-measured) - the hole is the collar's net size".into());
    }
    let mut res = PatternResult::new("plenum_box");
    res.blanks = blanks;
    res.notes = notes;
    res.warnings = warns;
    res.kind = kind.to_string();
    Ok(res)
}

fn plan_for(item: &Item, open_face: &str) -> Res<BoxPlan> {
    BoxPlan::new(
        num(item, "width", None, Some("width"), POS)?,
        num(item, "depth", None, Some("depth"), POS)?,
        num(item, "length", None, Some("height"), POS)?,
        open_face,
    )
}

fn open_face_of(fp: &Obj, default: &str) -> String {
    let v = lower_word(fp.get("open_face"), default);
    if matches!(v.as_str(), "" | "none" | "closed") { "none".into() } else { v }
}

/// A plenum box: closed or open on one face, with collars.
pub fn build_plenum_box(item: &Item, std: &Standards) -> Res<PatternResult> {
    let cf = cfg(std, "rect_boxes", &defaults());
    let fp = fit_of(item);
    let of = open_face_of(&fp, "none");
    let plan = plan_for(item, &of)?;
    let specs = hole_specs(&fp, &plan, &cf)?;
    let word = if of == "none" { "closed".to_string() } else { format!("open {of}") };
    let note = format!(
        "Plenum box {} x {} x {} net, {word}, {} collar(s)",
        fmt_g(plan.w),
        fmt_g(plan.d),
        fmt_g(plan.h),
        specs.iter().filter(|s| s.collar).count()
    );
    build_box(item, std, &of, &specs, "Plenum box", note, &cf, Vec::new())
}

/// The slot's x or y as typed, else the face's middle.
fn slot_at(fp: &Obj, key: &str, mid: f64) -> Value {
    match fp.get(key) {
        Some(v) if given(Some(v)) => v.clone(),
        _ => json!(mid),
    }
}

/// A plenum whose face carries a slot (a linear diffuser).
pub fn build_slotted_plenum(item: &Item, std: &Standards) -> Res<PatternResult> {
    let cf = cfg(std, "rect_boxes", &defaults());
    let fp = fit_of(item);
    let face = lower_word(fp.get("slot_face"), "bottom");
    if !FACES.contains(&face.as_str()) {
        return Err("slot_face must be top, bottom, front, back, left or right".into());
    }
    let plan = plan_for(item, "none")?;
    let sw = num(&fp, "slot_w", None, Some("slot width"), POS)?;
    let sl = num(&fp, "slot_l", None, Some("slot length"), POS)?;
    let (fw, fh) = plan.face_dims(&face);
    let c = json!({"face": face, "shape": "rect", "w": sl, "h": sw, "x": slot_at(&fp, "slot_x", fw / 2.0), "y": slot_at(&fp, "slot_y", fh / 2.0)});
    let mut specs = vec![one_hole(c.as_object().unwrap(), &plan, "slot", false)?];
    specs.extend(hole_specs(&fp, &plan, &cf)?);
    check_holes(&specs, &plan, &cf)?;
    let s = &specs[0];
    let note = format!(
        "Slotted plenum {} x {} x {} net, {} x {} slot in the {face} face",
        fmt_g(plan.w),
        fmt_g(plan.d),
        fmt_g(plan.h),
        shop_inches(2.0 * s.hh),
        shop_inches(2.0 * s.hw)
    );
    build_box(item, std, "none", &specs, "Slotted plenum", note, &cf, Vec::new())
}

/// A plenum with a slide-in filter slot, rails and two collars.
pub fn build_filter_box(item: &Item, std: &Standards) -> Res<PatternResult> {
    let cf = cfg(std, "rect_boxes", &defaults());
    let fp = fit_of(item);
    let plan = plan_for(item, "none")?;
    let face = lower_word(fp.get("slot_face"), "front");
    if !["front", "back", "left", "right"].contains(&face.as_str()) {
        return Err("slot_face of a filter box must be front, back, left or right - the filter slides in through a side".into());
    }
    let sw = num(&fp, "slot_w", None, Some("slot width (the filter width)"), POS)?;
    let sh = num(&fp, "slot_h", None, Some("slot height (the filter thickness + clearance)"), POS)?;
    let (fw, fh) = plan.face_dims(&face);
    let c = json!({"face": face, "shape": "rect", "w": sw, "h": sh, "x": slot_at(&fp, "slot_x", fw / 2.0), "y": slot_at(&fp, "slot_y", fh / 2.0)});
    let slot = one_hole(c.as_object().unwrap(), &plan, "filter slot", false)?;
    let collars = hole_specs(&fp, &plan, &cf)?;
    if collars.iter().filter(|c| c.collar).count() != 2 {
        return Err("a filter box has two collars (air in, air out) - give collars: [{face, dia, ...}, {face, dia, ...}]".into());
    }
    let mut specs = vec![slot];
    specs.extend(collars);
    check_holes(&specs, &plan, &cf)?;
    let (lip, clr, em) = (cf_num(&cf, "rail_lip"), cf_num(&cf, "rail_clearance"), cf_num(&cf, "rail_end_margin"));
    let slide = if face == "front" || face == "back" { plan.d } else { plan.w };
    let rail_len = slide - 2.0 * em;
    if rail_len <= 0.0 {
        return Err(format!("the box is too shallow for slide rails - make it deeper than {}", shop_inches(2.0 * em)));
    }
    let web = sh + 2.0 * clr;
    let mut rails = Vec::new();
    for i in 1..=2 {
        let mut rb = Blank::new(format!("RAIL-{i}"), rect_path(0.0, 0.0, rail_len, 2.0 * lip + web));
        rb.bend_lines = vec![Line::new(Pt::new(0.0, lip), Pt::new(rail_len, lip)), Line::new(Pt::new(0.0, lip + web), Pt::new(rail_len, lip + web))];
        rb.set("role", "rail");
        rb.set_f64("rail_lip", lip);
        rb.set_f64("web", web);
        rb.set("piece", format!("RAIL-{i}"));
        rails.push(rb);
    }
    let note = format!(
        "Filter box {} x {} x {} net, {} x {} slide slot in the {face} face, two slide rails {} long",
        fmt_g(plan.w),
        fmt_g(plan.d),
        fmt_g(plan.h),
        shop_inches(sw),
        shop_inches(sh),
        shop_inches(rail_len)
    );
    let mut res = build_box(item, std, "none", &specs, "Filter box", note, &cf, rails)?;
    res.warnings.push("VERIFY: slide rails are a plain U channel (lip + filter thickness + clearance + lip) with gap2.rect_boxes.rail_* numbers - never measured".into());
    Ok(res)
}

/// A grille box whose closed top is not square to the sides: four panels, the grille
/// flange at the bottom, a sloped cap on top.
fn sloped_grille(item: &Item, std: &Standards, cf: &Obj, fp: &Obj) -> Res<PatternResult> {
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let h = num(item, "length", None, Some("front height"), POS)?;
    let slope = num(fp, "slope_deg", None, Some("slope"), Chk { hi: Some(cf_num(cf, "max_slope_deg")), ..POS })?;
    let rise = d * slope.to_radians().tan();
    let a = [(-w / 2.0, -d / 2.0, 0.0), (w / 2.0, -d / 2.0, 0.0), (w / 2.0, d / 2.0, 0.0), (-w / 2.0, d / 2.0, 0.0)];
    let b = [(-w / 2.0, -d / 2.0, h), (w / 2.0, -d / 2.0, h), (w / 2.0, d / 2.0, h + rise), (-w / 2.0, d / 2.0, h + rise)];
    let mut it = item.clone();
    let key = word_or(item.get("end_b"), &cf_str(cf, "cap_end"));
    it.insert("end_a".into(), json!(cf_str(cf, "open_end")));
    it.insert("end_b".into(), json!(key));
    let mut ask = RingAsk::new(
        "Angled grille box",
        format!("Angled grille box {} x {}, front height {}\", back height {:.3}\" ({} deg), cut as 4 panels", fmt_g(w), fmt_g(d), fmt_g(h), h + rise, fmt_g(slope)),
    );
    ask.pattern = "plenum_box";
    let mut res = ring_panels(&it, std, &[a, b], &ask)?;
    let slant = py_hypot(d, rise);
    let capit = json!({"width": w, "depth": slant, "fit_params": {"fold": key}});
    let mut cap = crate::patterns::end_cap::end_cap(capit.as_object().unwrap(), std)?.blanks.into_iter().next().ok_or("the cap vanished")?;
    cap.name = "CAP-TOP".into();
    cap.set("role", "cap");
    cap.set("face", "top");
    cap.set("fold", key.clone());
    cap.set_f64("slant", slant);
    let mut extra = Vec::new();
    if let Some(cols) = fp.get("collars").filter(|v| crate::standards::truthy(Some(v))) {
        let cols = cols.as_array().ok_or_else(|| format!("'{}' object is not iterable", py_type(cols)))?;
        for (i, c) in cols.iter().enumerate() {
            let n = i + 1;
            let c = c.as_object().ok_or_else(|| format!("'{}' object has no attribute 'get'", py_type(c)))?;
            let face = lower_word(c.get("face"), "top");
            if face != "top" {
                return Err(format!("collar {n}: a sloped grille box carries its collars on the top (sloped) face"));
            }
            let round = lower_word(c.get("shape"), "round") == "round";
            let (hw, hh) = if round {
                let dia = num(c, "dia", None, Some(&format!("collar {n} diameter")), POS)?;
                (dia / 2.0, dia / 2.0)
            } else {
                let cw = num(c, "w", None, Some(&format!("collar {n} width")), POS)? / 2.0;
                (cw, num(c, "h", None, Some(&format!("collar {n} height")), POS)? / 2.0)
            };
            let u = num(c, "x", Some(w / 2.0), Some(&format!("collar {n} x")), ANY)?;
            let v = num(c, "y", Some(slant / 2.0), Some(&format!("collar {n} y")), ANY)?;
            let m = cf_num(cf, "collar_margin");
            if u - hw < m || u + hw > w - m || v - hh < m || v + hh > slant - m {
                return Err(format!("collar {n} does not fit the {} x {} sloped top with {} round it", shop_inches(w), shop_inches(slant), shop_inches(m)));
            }
            let fa = crate::patterns::radius_elbow::end_allow(std.end(&key)?, &key, None);
            let (cx, cy) = (fa + u, fa + v);
            cap.holes.push(if round { circle_path(cx, cy, 2.0 * hw) } else { rect_hole_path(cx, cy, 2.0 * hw, 2.0 * hh) });
            let length = match c.get("length") {
                v if !given(v) => None,
                Some(v) => Some(super::rect_transitions::py_float(v).ok_or_else(|| format!("could not convert string to float: {}", py_repr(v)))?),
                None => None,
            };
            let spec = HoleSpec { face: "top".into(), round, u, v, collar: true, hw, hh, name: format!("collar {n}"), length };
            extra.push(collar_blank(std, &spec, cf, &format!("COLLAR-{n}"))?);
        }
    }
    res.blanks.push(cap);
    res.blanks.extend(extra);
    check_stock(&res.blanks, std, "Angled grille box")?;
    res.warnings.push("VERIFY: the sloped top is a cap pan of the slant size and the four sloped sides are cut as panels - no production file cuts an angled grille box".into());
    Ok(res)
}

fn py_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// A box open on one face with a flange for a grille or diffuser; flat or sloped.
pub fn build_grille_box(item: &Item, std: &Standards) -> Res<PatternResult> {
    let cf = cfg(std, "rect_boxes", &defaults());
    let fp = fit_of(item);
    let slope = match fp.get("slope_deg") {
        v if !crate::standards::truthy(v) => 0.0,
        Some(v) => super::rect_transitions::py_float(v).ok_or_else(|| format!("could not convert string to float: {}", py_repr(v)))?,
        None => 0.0,
    };
    if slope > 0.0 {
        return sloped_grille(item, std, &cf, &fp);
    }
    let of = open_face_of(&fp, "bottom");
    if of == "none" {
        return Err("a grille box has an open face (the grille's) - give open_face: bottom, front, back, left or right".into());
    }
    let plan = plan_for(item, &of)?;
    let specs = hole_specs(&fp, &plan, &cf)?;
    let note = format!("Grille box {} x {} x {} net, open {of} with a flange for the grille", fmt_g(plan.w), fmt_g(plan.d), fmt_g(plan.h));
    build_box(item, std, &of, &specs, "Grille box", note, &cf, Vec::new())
}

/// The open-corner pan: a w x d floor with a flap `t` deep on each side and the t x t
/// corner squares removed.
fn pan_path(w: f64, d: f64, t: f64) -> Path {
    let (g, hh) = (w + 2.0 * t, d + 2.0 * t);
    let pts = [(t, 0.0), (t + w, 0.0), (t + w, t), (g, t), (g, t + d), (t + w, t + d), (t + w, hh), (t, hh), (t, t + d), (0.0, t + d), (0.0, t), (t, t)];
    Path::polygon(&pts.iter().map(|p| Pt::new(p.0, p.1)).collect::<Vec<_>>())
}

/// A pan: floor w x d, sides `h` high folded up, `hem` more folded at the top edge of
/// every side; bend lines at the floor and at every hem.
pub(crate) fn pan_blank(name: &str, w: f64, d: f64, h: f64, hem: f64) -> Blank {
    let t = h + hem;
    let l = |a: (f64, f64), b: (f64, f64)| Line::new(Pt::new(a.0, a.1), Pt::new(b.0, b.1));
    let mut bends = vec![l((t, t), (t + w, t)), l((t + w, t), (t + w, t + d)), l((t + w, t + d), (t, t + d)), l((t, t + d), (t, t))];
    if hem > 0.0 {
        bends.extend([l((t, hem), (t + w, hem)), l((t + w + h, t), (t + w + h, t + d)), l((t, t + d + h), (t + w, t + d + h)), l((hem, t), (hem, t + d))]);
    }
    let mut b = Blank::new(name, pan_path(w, d, t));
    b.bend_lines = bends;
    b.set_f64("width", w);
    b.set_f64("depth", d);
    b.set_f64("height", h);
    b.set_f64("hem", hem);
    b.set_f64("flap", t);
    b.set_f64("girth", w + 2.0 * t);
    b
}

/// An open-top five-sided tray with a hem on the top edge.
pub fn build_skip_box(item: &Item, std: &Standards) -> Res<PatternResult> {
    let cf = cfg(std, "rect_boxes", &defaults());
    let w = num(item, "width", None, Some("width"), POS)?;
    let d = num(item, "depth", None, Some("depth"), POS)?;
    let h = num(item, "length", None, Some("height"), POS)?;
    let fp = fit_of(item);
    let hem_key = word_or(truthy_or(item.get("end_a"), fp.get("hem_end")), &cf_str(&cf, "hem_end"));
    let mut hem = crate::patterns::radius_elbow::end_allow(std.end(&hem_key)?, &hem_key, None);
    if given(fp.get("hem")) {
        hem = num(&fp, "hem", None, Some("hem depth"), NONNEG)?;
    }
    if 2.0 * (h + hem) >= w.min(d) * 4.0 {
        return Err(format!(
            "a {} side with a {} hem on a {} x {} floor leaves no floor - make the side lower or the floor larger",
            shop_inches(h),
            shop_inches(hem),
            shop_inches(w),
            shop_inches(d)
        ));
    }
    let mut bl = pan_blank("SKIP", w, d, h, hem);
    bl.set("role", "skip");
    bl.set("hem_end", hem_key);
    check_stock(std::slice::from_ref(&bl), std, "Skip box")?;
    let mut res = PatternResult::new("plenum_box");
    res.blanks = vec![bl];
    res.notes = vec![format!(
        "Skip box {} x {} x {}: one open-corner pan, four sides folded up {}\", {}\" hem on the top edge (corners welded or riveted)",
        fmt_g(w),
        fmt_g(d),
        fmt_g(h),
        fmt_g(h),
        fmt_g(hem)
    )];
    res.warnings = vec![FIRST_ARTICLE.to_string(), "VERIFY: the corners are cut open (the box/pan corner notch) for welding - no corner tab is cut".into()];
    res.kind = "Skip box".into();
    Ok(res)
}

// ---------------------------------------------------------------------------------
// the 3D pictures
// ---------------------------------------------------------------------------------

fn outward(face: &str) -> (f64, f64, f64) {
    match face {
        "top" => (0.0, 0.0, 1.0),
        "bottom" => (0.0, 0.0, -1.0),
        "front" => (0.0, -1.0, 0.0),
        "back" => (0.0, 1.0, 0.0),
        "left" => (-1.0, 0.0, 0.0),
        _ => (1.0, 0.0, 0.0),
    }
}

pub(crate) fn face_quad(plan: &BoxPlan, face: &str) -> [(f64, f64, f64); 4] {
    let (fw, fh) = plan.face_dims(face);
    [plan.face_point(face, 0.0, 0.0), plan.face_point(face, fw, 0.0), plan.face_point(face, fw, fh), plan.face_point(face, 0.0, fh)]
}

pub(crate) fn outward_quad(bld: &mut crate::mesh3d::B, q: [(f64, f64, f64); 4], face: &str, piece: &str) {
    use super::loft::{cross, dot, sub};
    let cr = cross(sub(q[1], q[0]), sub(q[2], q[0]));
    if dot(cr, outward(face)) < 0.0 {
        bld.add_quad(q[0], q[3], q[2], q[1], piece);
    } else {
        bld.add_quad(q[0], q[1], q[2], q[3], piece);
    }
}

fn collar_mesh(bld: &mut crate::mesh3d::B, plan: &BoxPlan, s: &HoleSpec, cf: &Obj, std: &Standards, piece: &str) -> Res<()> {
    use super::loft::{add, mul, sub};
    let length = match s.length.filter(|l| *l != 0.0) {
        Some(l) => l,
        None if !s.round => cf_num(cf, "tap_insertion"),
        None => match std.block("sq2r").get("collar_height") {
            None => 2.0,
            Some(v) => super::rect_transitions::py_float(v).ok_or("TypeError: float() argument must be a string or a real number")?,
        },
    };
    let n = outward(&s.face);
    let c0 = plan.face_point(&s.face, s.u, s.v);
    let uvec = sub(plan.face_point(&s.face, s.u + 1.0, s.v), c0);
    let vvec = sub(plan.face_point(&s.face, s.u, s.v + 1.0), c0);
    let ring: Vec<(f64, f64, f64)> = if s.round {
        (0..=32)
            .map(|i| {
                let t = 360f64.to_radians() * i as f64 / 32.0;
                add(c0, add(mul(uvec, s.hw * t.cos()), mul(vvec, s.hw * t.sin())))
            })
            .collect()
    } else {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().map(|&(sx, sy)| add(c0, add(mul(uvec, sx * s.hw), mul(vvec, sy * s.hh)))).collect()
    };
    let far: Vec<(f64, f64, f64)> = ring.iter().map(|p| add(*p, mul(n, length))).collect();
    for i in 0..ring.len() - 1 {
        bld.add_quad(ring[i], ring[i + 1], far[i + 1], far[i], piece);
    }
    Ok(())
}

fn mesh_box(item: &Item, std: &Standards, typ: &str, open_face: &str, specs: &[HoleSpec], cf: &Obj) -> Res<crate::mesh3d::Mesh3D> {
    let plan = plan_for(item, open_face)?;
    let mut bld = crate::mesh3d::B::default();
    for face in FACES {
        if face != open_face {
            outward_quad(&mut bld, face_quad(&plan, face), face, "BODY");
        }
    }
    for (i, s) in specs.iter().enumerate() {
        if s.collar {
            collar_mesh(&mut bld, &plan, s, cf, std, &format!("COLLAR-{}", i + 1))?;
        }
    }
    Ok(bld.mesh(typ, crate::mesh3d::KIND_TRUE, vec![("open_face", json!(open_face))]))
}

/// A box type's mesh, `None` for a type of another module.
pub fn mesh(item: &Item, std: &Standards, typ: &str) -> Option<Res<crate::mesh3d::Mesh3D>> {
    let cf = || cfg(std, "rect_boxes", &defaults());
    let fp = fit_of(item);
    Some(match typ {
        "plenum_box" => (|| {
            let cf = cf();
            let of = open_face_of(&fp, "none");
            let specs = hole_specs(&fp, &plan_for(item, &of)?, &cf)?;
            mesh_box(item, std, typ, &of, &specs, &cf)
        })(),
        "slotted_plenum" | "filter_box" => (|| {
            let cf = cf();
            let specs = hole_specs(&fp, &plan_for(item, "none")?, &cf)?;
            mesh_box(item, std, typ, "none", &specs, &cf)
        })(),
        "grille_box" => (|| {
            let cf = cf();
            let slope = match fp.get("slope_deg").filter(|v| crate::standards::truthy(Some(v))) {
                Some(v) => super::rect_transitions::py_float(v).ok_or_else(|| format!("ValueError: could not convert string to float: {}", py_repr(v)))?,
                None => 0.0,
            };
            if slope > 0.0 {
                let w = num(item, "width", None, Some("width"), POS)?;
                let d = num(item, "depth", None, Some("depth"), POS)?;
                let h = num(item, "length", None, Some("front height"), POS)?;
                let rise = d * slope.to_radians().tan();
                let a = [(-w / 2.0, -d / 2.0, 0.0), (w / 2.0, -d / 2.0, 0.0), (w / 2.0, d / 2.0, 0.0), (-w / 2.0, d / 2.0, 0.0)];
                let b = [(-w / 2.0, -d / 2.0, h), (w / 2.0, -d / 2.0, h), (w / 2.0, d / 2.0, h + rise), (-w / 2.0, d / 2.0, h + rise)];
                let mut m = super::rect_transitions::mesh_from_rings(typ, &[a, b], &["FRONT", "RIGHT", "BACK", "LEFT"], vec![("slope_deg", crate::mesh3d::f(slope))]);
                let mut top = crate::mesh3d::B::default();
                top.add_quad(b[0], b[1], b[2], b[3], "TOP");
                let off = m.vertices.len();
                m.vertices.extend(top.v);
                m.faces.extend(top.f.iter().map(|f| [f[0] + off, f[1] + off, f[2] + off]));
                m.normals.extend(top.n);
                m.pieces.extend(top.p);
                m.meta.insert("n_vertices".into(), json!(m.vertices.len()));
                m.meta.insert("n_faces".into(), json!(m.faces.len()));
                return Ok(m);
            }
            let of = open_face_of(&fp, "bottom");
            let specs = hole_specs(&fp, &plan_for(item, &of)?, &cf)?;
            mesh_box(item, std, typ, &of, &specs, &cf)
        })(),
        "skip_box" => (|| {
            num(item, "width", None, Some("width"), POS)?;
            num(item, "depth", None, Some("depth"), POS)?;
            num(item, "length", None, Some("height"), POS)?;
            let plan = plan_for(item, "top")?;
            let mut bld = crate::mesh3d::B::default();
            for face in FACES {
                if face != "top" {
                    outward_quad(&mut bld, face_quad(&plan, face), face, "SKIP");
                }
            }
            Ok(bld.mesh(typ, crate::mesh3d::KIND_TRUE, Vec::new()))
        })(),
        _ => return None,
    })
}
