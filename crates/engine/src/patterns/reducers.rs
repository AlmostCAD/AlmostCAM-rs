//! Round reducers (concentric and eccentric) and the flat-oval transitions (oval to
//! round, rect to oval, oval reducer), all developed exactly by the ruled developer
//! (`patterns::ruled`).
//!
//! The concentric reducer is a right cone frustum, the eccentric one an oblique cone
//! through the two end circles' homothety centre (the default offset (D1 - D2) / 2 puts
//! the small end flat on one side). The large end is end A (z = 0), the small end end B.
//! The longitudinal seam runs on the straight seam ruling (grooved by default); the
//! connector allowances come from the item's end classes (raw by default). A rectangle
//! end with a folded connector has its band V-notched at the four corners. Past the
//! table a transition is cut in two halves (seams mid-flat), or round to round in N
//! equal pieces (`patterns::girth`). Every result is first article.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Line, Path, Pt, py_hypot};
use crate::job::{Item, JobError, fit_params, fmt_g, item_str};
use crate::outline_check::first_defect;
use crate::patterns::girth::{girth_mark, requested_pieces, split_warning};
use crate::patterns::ruled::{Dev, StripEdges, closed_path, develop_pieces, develop_transition, strip_outline};
use crate::patterns::sections::{Kind, OVAL_SEAM_DEFAULT, P2, Section};
use crate::pipeline::{ItemOutput, expand_qty, fmt_typed, gauge_table_key, length_inset};
use crate::standards::{Standards, as_f64, num, text};
use serde_json::Value;
use std::f64::consts::PI;

/// The reducer family: type, what it is called, its mark when unnamed.
pub const REDUCER_TYPES: &[(&str, &str, &str)] = &[
    ("cone_reducer", "Round reducer", "RED"),
    ("ecc_cone_reducer", "Eccentric round reducer", "ERED"),
    ("oval_to_round", "Oval to round", "FOR"),
    ("oval_reducer", "Oval reducer", "FORED"),
    ("rect_to_oval", "Rect to oval", "RTO"),
];

/// A number field (`None` when empty), refused when it is not a number.
pub fn fnum(v: Option<&Value>) -> Result<Option<f64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => as_f64(v).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).map(Some).ok_or_else(|| format!("{v} is not a number")),
    }
}

fn convex_hull(pts: &[P2]) -> Vec<P2> {
    let mut q = pts.to_vec();
    q.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    q.dedup();
    if q.len() < 3 {
        return q;
    }
    let cross = |o: P2, a: P2, b: P2| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let (mut lo, mut hi): (Vec<P2>, Vec<P2>) = (Vec::new(), Vec::new());
    for &p in &q {
        while lo.len() >= 2 && cross(lo[lo.len() - 2], lo[lo.len() - 1], p) <= 0.0 {
            lo.pop();
        }
        lo.push(p);
    }
    for &p in q.iter().rev() {
        while hi.len() >= 2 && cross(hi[hi.len() - 2], hi[hi.len() - 1], p) <= 0.0 {
            hi.pop();
        }
        hi.push(p);
    }
    lo.pop();
    hi.pop();
    lo.extend(hi);
    lo
}

/// A developed strip piece laid in its narrowest orientation (one hull edge flush, the
/// across-the-coil extent as small as it goes; ties the smaller box) and back at the
/// origin - the fit check and the nester read the box. Straight-segment outlines only.
pub fn orient_narrow(b: Blank) -> Blank {
    let ents = &b.outline.entities;
    let mut pts: Vec<P2> = Vec::new();
    for e in ents {
        match e {
            crate::geometry::Entity::Line(l) => pts.push((l.a.x, l.a.y)),
            _ => return b,
        }
    }
    if pts.is_empty() {
        return b;
    }
    let hull = convex_hull(&pts);
    let r9 = |v: f64| crate::nest::py_round(v, 9);
    let mut best: Option<((f64, f64), f64)> = None;
    for i in 0..hull.len() {
        let ((ax, ay), (bx, by)) = (hull[i], hull[(i + 1) % hull.len()]);
        let mut ang = -(by - ay).atan2(bx - ax);
        let (c, s) = (ang.cos(), ang.sin());
        let xs: Vec<f64> = hull.iter().map(|&(x, y)| x * c - y * s).collect();
        let ys: Vec<f64> = hull.iter().map(|&(x, y)| x * s + y * c).collect();
        let span = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max) - v.iter().copied().fold(f64::INFINITY, f64::min);
        let (mut w, mut h) = (span(&xs), span(&ys));
        if h > w {
            ang += 90f64.to_radians();
            std::mem::swap(&mut w, &mut h);
        }
        let key = (r9(h), r9(w * h));
        if best.is_none_or(|(k, _)| key.0 < k.0 || (key.0 == k.0 && key.1 < k.1)) {
            best = Some((key, ang));
        }
    }
    let ang = best.map(|b| b.1).unwrap_or(0.0);
    let (c, s) = (ang.cos(), ang.sin());
    let rot: Vec<P2> = pts.iter().map(|&(x, y)| (x * c - y * s, x * s + y * c)).collect();
    let x0 = rot.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = rot.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let n = rot.len();
    let path = Path::new(
        (0..n).map(|i| Line::new(Pt::new(rot[i].0 - x0, rot[i].1 - y0), Pt::new(rot[(i + 1) % n].0 - x0, rot[(i + 1) % n].1 - y0)).into()).collect(),
        true,
    );
    let mut out = Blank::new(b.name, path);
    out.meta = b.meta;
    out.set_f64("orient_deg", crate::nest::py_round(ang.to_degrees(), 6));
    out
}

pub(crate) fn blank_from(dev: &Dev, e: &StripEdges, name: &str, meta: &serde_json::Map<String, Value>) -> Result<Blank, String> {
    let pts = strip_outline(&dev.fa, &dev.fb, e, &dev.kinks_a, &dev.kinks_b);
    let mut b = Blank::new(name, closed_path(&pts)?);
    b.meta = meta.clone();
    b.set_f64("len_a", dev.len_a);
    b.set_f64("len_b", dev.len_b);
    b.set("rulings", dev.fine_count);
    Ok(b)
}

/// One transition from section A (end A) to section B (end B).
pub(crate) struct Transition<'a> {
    pub a: Section,
    pub b: Section,
    pub length: f64,
    pub ox: f64,
    pub oy: f64,
    pub pattern: &'a str,
    pub label: &'a str,
    pub default_end_a: &'a str,
    pub default_seam: &'a str,
    pub extra_notes: Vec<String>,
    pub extra_warnings: Vec<String>,
}

pub(crate) fn build_transition(t: Transition, item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let label = t.label;
    if t.length.is_nan() || t.length <= 0.0 {
        return Err(format!("{label}: length must be positive"));
    }
    let fit = fit_params(item);
    let pieces: i64 = match fnum(fit.get("pieces"))? {
        Some(0.0) => 1,
        Some(v) => v.trunc() as i64,
        None => requested_pieces(fit.get("girth_pieces"), "BODY")? as i64,
    };
    let both_round = t.a.kind == Kind::Round && t.b.kind == Kind::Round;
    if pieces < 1 || (pieces > 2 && !both_round) {
        return Err(format!(
            "{label}: {pieces} pieces - a transition with a flat or a corner at either end is cut in 1 or 2 pieces (2 = seams at the middle of both flats); more pieces are only built round to round"
        ));
    }
    let pieces = pieces as usize;
    let seam_key = item.get("seam").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(t.default_seam);
    let seam = std.seam(seam_key)?;
    let (sa, sb) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let end = |k: &str, d: &str| -> Result<(String, f64, f64), String> {
        let key = item.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(d).to_string();
        let e = std.end(&key)?;
        Ok((key, num(e, "allow", 0.0), num(e, "notch_splay_deg", 0.0)))
    };
    let (eak, aa, spa) = end("end_a", t.default_end_a)?;
    let (ebk, ab, spb) = end("end_b", "raw")?;
    let mut meta = serde_json::Map::new();
    meta.insert("piece".into(), "BODY".into());
    meta.insert("length".into(), crate::job::num_value(t.length));
    meta.insert("offset_x".into(), crate::job::num_value(t.ox));
    meta.insert("offset_y".into(), crate::job::num_value(t.oy));
    meta.insert("end_a".into(), eak.clone().into());
    meta.insert("end_b".into(), ebk.clone().into());
    meta.insert("girth_class".into(), "BODY".into());
    meta.insert("girth_even".into(), (!both_round).into());
    let edges = StripEdges { allow_a: aa, allow_b: ab, seam_lo: sa, seam_hi: sb, splay_a: spa, splay_b: spb };
    let devs = if pieces > 2 {
        develop_pieces(&t.a, &t.b, t.length, t.ox, t.oy, pieces, 0.002)?
    } else {
        develop_transition(&t.a, &t.b, t.length, t.ox, t.oy, 0.002, pieces == 2)?
    };
    let mut res = PatternResult::new(t.pattern);
    let lens = if pieces == 1 {
        res.blanks.push(blank_from(&devs[0], &edges, "BODY", &meta)?);
        (devs[0].len_a, devs[0].len_b)
    } else {
        let (mut la, mut lb) = (0.0, 0.0);
        for (i, h) in devs.iter().enumerate() {
            let tag = if pieces == 2 { format!("HALF {}", i + 1) } else { format!("BODY {}", girth_mark(i + 1, pieces)) };
            let mut m = meta.clone();
            m.insert("piece".into(), tag.clone().into());
            m.insert("girth_piece".into(), (i + 1).into());
            m.insert("girth_pieces".into(), pieces.into());
            m.insert("seam_allow_a".into(), crate::job::num_value(sa));
            m.insert("seam_allow_b".into(), crate::job::num_value(sb));
            res.blanks.push(orient_narrow(blank_from(h, &edges, &tag, &m)?));
            la += h.len_a;
            lb += h.len_b;
        }
        (la, lb)
    };
    let how = match pieces {
        1 => "One piece".to_string(),
        2 => "Two halves".to_string(),
        n => format!("{n} equal pieces, seams evenly spaced round the girth"),
    };
    let off = if t.ox != 0.0 || t.oy != 0.0 { format!(", offset {}/{}\"", fmt_g(t.ox), fmt_g(t.oy)) } else { String::new() };
    res.notes.push(format!(
        "{label}: {} (end A) to {} (end B), {}\" long{off}; developed edges {:.4}\" / {:.4}\" (true girths {:.4}\" / {:.4}\").",
        t.a.describe(),
        t.b.describe(),
        fmt_g(t.length),
        lens.0,
        lens.1,
        t.a.true_perimeter,
        t.b.true_perimeter
    ));
    let seam_label = text(seam, "label", seam_key).to_string();
    res.notes.push(format!("{how}, seam {seam_label} ({}/{}); ends {eak} / {ebk}.", fmt_g(sa), fmt_g(sb)));
    res.notes.extend(t.extra_notes);
    let lower = label.to_lowercase();
    let art = if lower.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    res.warnings.push(format!(
        "FIRST ARTICLE: no reference cut part exists for {art} {lower}. The development is exact (ruled surface, true lengths); seams, connector allowances and corner notches are verify-flagged."
    ));
    if pieces > 2 {
        res.warnings.push(split_warning(pieces, &seam_label));
    }
    res.warnings.extend(t.extra_warnings);
    res.kind = label.to_string();
    Ok(res)
}

fn reducer_dims(item: &Item) -> Result<(f64, f64, f64), String> {
    let fit = fit_params(item);
    let d1 = match fnum(fit.get("dia"))? {
        Some(v) => Some(v),
        None => fnum(item.get("dia1"))?,
    };
    let d2 = match fnum(fit.get("dia2"))? {
        Some(v) => Some(v),
        None => fnum(item.get("dia2"))?,
    };
    let l = fnum(item.get("length"))?;
    let (Some(mut d1), Some(mut d2)) = (d1.filter(|v| *v > 0.0), d2.filter(|v| *v > 0.0)) else {
        return Err("reducer needs fit_params.dia (large end) and fit_params.dia2 (small end)".into());
    };
    let Some(l) = l.filter(|v| *v > 0.0) else {
        return Err("reducer needs a positive length".into());
    };
    if d2 > d1 {
        std::mem::swap(&mut d1, &mut d2);
    }
    if (d1 - d2).abs() < 1e-9 {
        return Err("equal diameters - that is a straight, not a reducer".into());
    }
    Ok((d1, d2, l))
}

fn transition<'a>(a: Section, b: Section, length: f64, ox: f64, oy: f64, pattern: &'a str, label: &'a str) -> Transition<'a> {
    Transition { a, b, length, ox, oy, pattern, label, default_end_a: "raw", default_seam: "grooved", extra_notes: vec![], extra_warnings: vec![] }
}

pub fn concentric_reducer(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let (d1, d2, l) = reducer_dims(item)?;
    let a = Section::round(d1, 3.0 * PI / 2.0, std)?;
    let b = Section::round(d2, 3.0 * PI / 2.0, std)?;
    let slant = py_hypot(l, (d1 - d2) / 2.0);
    let r1 = (d1 / 2.0) * slant / ((d1 - d2) / 2.0);
    let sector = 360.0 * (d1 / 2.0) / r1;
    let mut t = transition(a, b, l, 0.0, 0.0, "round_reducer", "Concentric round reducer");
    t.extra_notes.push(format!(
        "Radial line: slant {slant:.4}\", pattern radii {r1:.4}\" / {:.4}\", sector {sector:.3} deg; included angle {:.2} deg.",
        r1 * d2 / d1,
        2.0 * ((d1 - d2) / 2.0 / l).atan().to_degrees()
    ));
    build_transition(t, item, std)
}

pub fn eccentric_reducer(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let (d1, d2, l) = reducer_dims(item)?;
    let fit = fit_params(item);
    let e = fnum(fit.get("offset"))?.unwrap_or((d1 - d2) / 2.0);
    let seam_at = match fit.get("seam_at") {
        Some(Value::String(s)) if !s.is_empty() => s.to_lowercase(),
        _ => "flat".into(),
    };
    if seam_at != "flat" && seam_at != "long" {
        return Err("seam_at must be flat or long".into());
    }
    let psi = if seam_at == "flat" { 0.0 } else { PI };
    let a = Section::round(d1, psi, std)?;
    let b = Section::round(d2, psi, std)?;
    let flat = (e - (d1 - d2) / 2.0).abs() < 1e-9;
    let longest = py_hypot(l, e + (d1 - d2) / 2.0);
    let mut t = transition(a, b, l, e, 0.0, "ecc_round_reducer", "Eccentric round reducer");
    t.extra_notes.push(format!(
        "Small end offset {}\"{}; shortest element {:.4}\", longest {longest:.4}\"; seam on the {seam_at} side.",
        fmt_g(e),
        if flat { " - flat on one side" } else { "" },
        py_hypot(l, e - (d1 - d2) / 2.0)
    ));
    build_transition(t, item, std)
}

fn offsets(item: &Item) -> Result<(f64, f64), String> {
    Ok((fnum(item.get("offset_x"))?.unwrap_or(0.0), fnum(item.get("offset_y"))?.unwrap_or(0.0)))
}

fn sizes(item: &Item, keys: &[&str], fit_keys: &[&str], what: &str) -> Result<Vec<f64>, String> {
    let fit = fit_params(item);
    let mut out = Vec::new();
    for k in keys {
        out.push(fnum(item.get(*k))?);
    }
    for k in fit_keys {
        out.push(fnum(fit.get(*k))?);
    }
    if out.iter().any(|v| v.is_none_or(|x| x == 0.0)) || out.iter().any(|v| v.is_some_and(|x| x <= 0.0)) {
        return Err(what.to_string());
    }
    Ok(out.into_iter().flatten().collect())
}

/// The second end of an oval reducer or a rect-to-oval: a flat oval, or a round when
/// its two sizes are equal.
fn oval_or_round(w2: f64, d2: f64, seam_psi: f64, std: &Standards) -> Result<Section, String> {
    if (w2 - d2).abs() > 1e-9 { Section::flat_oval(w2, d2, Some(seam_psi), std) } else { Section::round(w2, seam_psi, std) }
}

pub fn oval_to_round(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let v = sizes(item, &["width", "depth"], &["dia"], "oval-to-round needs width, depth, fit_params.dia and length")?;
    let l = sizes(item, &["length"], &[], "oval-to-round needs width, depth, fit_params.dia and length")?[0];
    let (ox, oy) = offsets(item)?;
    let a = Section::flat_oval(v[0], v[1], None, std)?;
    let b = Section::round(v[2], a.seam_psi(), std)?;
    let mut t = transition(a, b, l, ox, oy, "oval_to_round", "Oval to round");
    t.default_seam = OVAL_SEAM_DEFAULT;
    t.extra_notes.push("Round ends of the oval to the round: oblique cones; the oval's flats: flat triangles.".into());
    build_transition(t, item, std)
}

pub fn oval_reducer(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let what = "oval reducer needs width, depth, width2, depth2, length";
    let v = sizes(item, &["width", "depth", "width2", "depth2", "length"], &[], what)?;
    let (ox, oy) = offsets(item)?;
    let a = Section::flat_oval(v[0], v[1], None, std)?;
    let b = oval_or_round(v[2], v[3], a.seam_psi(), std)?;
    let mut t = transition(a, b, v[4], ox, oy, "oval_reducer", "Oval reducer");
    t.default_seam = OVAL_SEAM_DEFAULT;
    build_transition(t, item, std)
}

pub fn rect_to_oval(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let what = "rect-to-oval needs width, depth, width2, depth2, length";
    let v = sizes(item, &["width", "depth", "width2", "depth2", "length"], &[], what)?;
    let (ox, oy) = offsets(item)?;
    let a = Section::rect(v[0], v[1], 3.0 * PI / 2.0, std)?;
    let b = oval_or_round(v[2], v[3], a.seam_psi(), std)?;
    let mut t = transition(a, b, v[4], ox, oy, "rect_to_oval", "Rect to oval");
    t.default_end_a = "s_and_drive";
    t.default_seam = OVAL_SEAM_DEFAULT;
    t.extra_notes.push("Rectangle corners to the oval's round ends: corner cones; sides to flats: flat trapezoids / triangles (the square-to-round construction with the round opened by the flats).".into());
    t.extra_warnings.push("The rectangle-end connector band is V-notched at the four corners with the end's own notch splay - verify on the first article.".into());
    build_transition(t, item, std)
}

fn builder(typ: &str) -> fn(&Item, &Standards) -> Result<PatternResult, String> {
    match typ {
        "cone_reducer" => concentric_reducer,
        "ecc_cone_reducer" => eccentric_reducer,
        "oval_to_round" => oval_to_round,
        "oval_reducer" => oval_reducer,
        _ => rect_to_oval,
    }
}

/// A reducer too short for its change in size: the shortest length that develops clean
/// (bisection to 1/16", then the first 1/16" step that starts a clean 1/4"), in the
/// sizes the person typed.
fn reducer_cut_refusal(item: &Item, std: &Standards, build: fn(&Item, &Standards) -> Result<PatternResult, String>, label: &str) -> String {
    let name = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(label).to_string();
    let l = item.get("length").and_then(as_f64).unwrap_or(0.0);
    let ins = length_inset(item, std);
    let clean = |v: f64| {
        let mut it = item.clone();
        it.insert("length".into(), crate::job::num_value(v));
        build(&it, std).is_ok_and(|r| r.blanks.iter().all(|b| first_defect(&b.outline).is_none()))
    };
    let fit = fit_params(item);
    let num_only = |v: Option<&Value>| v.filter(|v| v.is_number()).and_then(as_f64);
    let mut sz: Vec<f64> = ["width", "depth", "width2", "depth2"].iter().filter_map(|k| num_only(item.get(*k))).collect();
    sz.extend(["dia", "dia2"].iter().filter_map(|k| num_only(fit.get(*k))));
    let big = sz.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let hi = l + 24f64.max(4.0 * if sz.is_empty() { 24.0 } else { big });
    let mut need = None;
    if clean(hi) {
        let (mut bad, mut good) = (l, hi);
        while good - bad > 1.0 / 16.0 {
            let mid = (bad + good) / 2.0;
            if clean(mid) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        let mut n = (good * 16.0 - 1e-9).ceil() / 16.0;
        need = Some(n);
        while !(0..5).all(|k| clean(n + k as f64 / 16.0)) {
            n += 1.0 / 16.0;
            if n > hi {
                need = None;
                break;
            }
            need = Some(n);
        }
    }
    let mut msg = format!(
        "{name}: this {} is too short for the change in size between its two ends - at {} long the change is too abrupt to develop and the flat piece would fold back over itself at an end",
        label.to_lowercase(),
        fmt_typed(l + ins)
    );
    if let Some(n) = need {
        msg += &format!("; the shortest it develops cleanly is {} - make it at least that long", shop_inches(n + ins));
    }
    msg
}

/// A reducer or flat-oval transition as a job item (one build; the girth dispatch picks
/// the pieces).
pub fn reducer_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let typ = item_str(item, "type", "");
    let (_, label, mark0) = REDUCER_TYPES.iter().find(|(t, _, _)| *t == typ).copied().unwrap_or(REDUCER_TYPES[0]);
    let mut norm = item.clone();
    norm.insert("gauge_table".into(), gauge_table_key(item, std).map(Value::String).unwrap_or(Value::Null));
    let build = builder(typ);
    let res = build(&norm, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if res.blanks.iter().any(|b| first_defect(&b.outline).is_some()) {
        return Err(JobError::new(reducer_cut_refusal(&norm, std, build, label)));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(mark0).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
