//! The corner-notch designer: a connector's corner cut as data.
//!
//! `ends.<key>.corner_designer` = {"female" | "male" | "plain": {cut_depth, seam [{angle,
//! pct}] (4 at most), lines [{angle, length}] (8 at most)}}. Female is the corner where
//! the seam strip is the pocket, male the tab, plain where there is no strip.
//!
//! Frame (the notcher's corner frame): origin at the blank corner, +x into the blank
//! along the connector edge, +y up the side; the walk goes from the side to the
//! connector edge. Seam lines run across the strip (width s), line k covering pct_k % of
//! it and dropping angle_k degrees below level; the walk starts on the side at the
//! height that lands it at (s, cut_depth). Lines then go on toward the edge: angle 0 =
//! straight down, + leans into the blank; length 0 = on to the edge; lines that stop
//! short are finished square to the edge, a line that would cross it stops on it.

use crate::geometry::{Pt, py_hypot};
use crate::nest::py_round;
use crate::notch::{EdgeTreatment, corner_chain, notch_points, strip_setback};
use crate::patterns::face_split::py_repr;
use crate::standards::{Obj, Standards};
use serde_json::{Map, Value, json};

pub const MAX_LINES: usize = 8;
pub const MAX_SEAM: usize = 4;

/// Which drawn corner a strip of width `s` takes (`other` = the strip on the same
/// edge's other end): no strip = plain; the wider strip is the pocket; equal or lone
/// strips are classed by their own width (pockets >= 1.0).
pub fn corner_kind(s: f64, other: f64) -> &'static str {
    if s <= 0.0 {
        return "plain";
    }
    if other > 0.0 && (s - other).abs() > 1e-9 {
        return if s > other { "female" } else { "male" };
    }
    if s >= 1.0 { "female" } else { "male" }
}

/// Python's lenient float(): a finite number, else the default.
fn f(v: Option<&Value>, default: f64) -> f64 {
    let x = match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    x.filter(|x| x.is_finite()).unwrap_or(default)
}

/// The corner kinds a design can be drawn for.
pub const KINDS: [&str; 3] = ["female", "male", "plain"];

/// What is wrong with one corner design, as sentences (empty = good). `where_` names the
/// corner ("Slip & drive female corner").
pub fn check_design(d: &Value, where_: &str) -> Vec<String> {
    let Some(d) = d.as_object() else {
        return vec![format!("{where_}: must be a set of values")];
    };
    let mut out = Vec::new();
    if f(d.get("cut_depth"), -1.0) < 0.0 {
        out.push(format!("{where_}: cut depth must be 0 or more"));
    }
    // Python's `d.get(k) or []`: a missing or empty value is no lines
    let list = |k: &str| match d.get(k) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Some(Vec::new()),
        Some(Value::Array(a)) => Some(a.clone()),
        Some(Value::String(t)) if t.is_empty() => Some(Vec::new()),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(Vec::new()),
        Some(Value::Object(o)) if o.is_empty() => Some(Vec::new()),
        _ => None,
    };
    let (Some(seam), Some(lines)) = (list("seam"), list("lines")) else {
        out.push(format!("{where_}: seam and lines must be lists"));
        return out;
    };
    if seam.len() > MAX_SEAM {
        out.push(format!("{where_}: at most {MAX_SEAM} seam lines"));
    }
    if lines.len() > MAX_LINES {
        out.push(format!("{where_}: at most {MAX_LINES} lines"));
    }
    let tot = crate::patterns::gap2::loft::py_sum(seam.iter().filter_map(Value::as_object).map(|x| f(x.get("pct"), 0.0)));
    if tot > 100.0 + 1e-6 {
        out.push(format!("{where_}: the seam lines cover {}% of the strip - 100% at most", crate::job::fmt_g(tot)));
    }
    for (k, x) in seam.iter().enumerate() {
        match x.as_object() {
            Some(x) if (-89.0..=89.0).contains(&f(x.get("angle"), 0.0)) => {
                if f(x.get("pct"), -1.0) < 0.0 {
                    out.push(format!("{where_}: seam line {} percent must be 0 or more", k + 1));
                }
            }
            _ => out.push(format!("{where_}: seam line {} angle must be -89..89 degrees", k + 1)),
        }
    }
    for (k, x) in lines.iter().enumerate() {
        match x.as_object() {
            Some(x) if (-179.0..=179.0).contains(&f(x.get("angle"), 0.0)) => {
                if f(x.get("length"), 0.0) < 0.0 {
                    out.push(format!("{where_}: line {} length must be 0 (to the edge) or more", k + 1));
                }
            }
            _ => out.push(format!("{where_}: line {} angle must be -179..179 degrees", k + 1)),
        }
    }
    out
}

fn objs(d: &Obj, key: &str, max: usize) -> Vec<Obj> {
    d.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).take(max).cloned().collect()).unwrap_or_default()
}

/// The design for one corner kind, when the connector draws one.
pub fn pick_design<'a>(designer: Option<&'a Obj>, kind: &str) -> Option<&'a Obj> {
    designer?.get(kind).and_then(Value::as_object).filter(|d| !d.is_empty())
}

/// The connector carries a shop-drawn corner of this kind.
pub fn draws(end: &Obj, kind: &str) -> bool {
    pick_design(end.get("corner_designer").and_then(Value::as_object), kind).is_some()
}

/// The corner chain (side terminal -> connector edge) a design cuts for a seam strip
/// `s` wide (`s <= 0`: a plain corner).
pub fn chain_from_design(d: &Obj, s: f64) -> Vec<Pt> {
    let e = f(d.get("cut_depth"), 0.0).max(0.0);
    let seam = objs(d, "seam", MAX_SEAM);
    let mut pts: Vec<Pt> = Vec::new();
    if s > 0.0 {
        let mut runs = Vec::new();
        let mut used = 0.0;
        for x in &seam {
            let p = f(x.get("pct"), 0.0).max(0.0).min(100.0 - used);
            if p <= 0.0 {
                continue;
            }
            used += p;
            let dx = s * p / 100.0;
            runs.push((dx, dx * f(x.get("angle"), 0.0).to_radians().tan()));
        }
        if used < 100.0 - 1e-9 {
            runs.push((s * (100.0 - used) / 100.0, 0.0));
        }
        // E + sum(dy): Python's compensated sum first
        let mut y = e + crate::patterns::gap2::loft::py_sum(runs.iter().map(|r| r.1));
        let mut x = 0.0;
        pts.push(Pt::new(0.0, y));
        for (dx, dy) in runs {
            x += dx;
            y -= dy;
            pts.push(Pt::new(x, y));
        }
        let last = pts.len() - 1;
        pts[last] = Pt::new(s, e);
    } else {
        pts.push(Pt::new(0.0, e));
    }
    let (mut cx, mut cy) = (pts[pts.len() - 1].x, pts[pts.len() - 1].y);
    for ln in objs(d, "lines", MAX_LINES) {
        if cy <= 1e-12 {
            break;
        }
        let a = f(ln.get("angle"), 0.0).to_radians();
        let (ux, uy) = (a.sin(), -a.cos());
        let mut l = f(ln.get("length"), 0.0);
        if l <= 0.0 {
            if uy >= -1e-12 {
                continue;
            }
            l = cy / -uy;
        }
        let (mut nx, mut ny) = (cx + ux * l, cy + uy * l);
        if ny < 0.0 {
            let t = cy / (cy - ny);
            (nx, ny) = (cx + (nx - cx) * t, 0.0);
        }
        (cx, cy) = (nx, ny);
        pts.push(Pt::new(cx, cy));
    }
    if cy > 1e-12 {
        pts.push(Pt::new(cx, 0.0));
    }
    let last = pts.len() - 1;
    if pts[last].y.abs() < 1e-12 {
        pts[last] = Pt::new(pts[last].x, 0.0);
    }
    pts
}

/// A coded corner read back as a design (the designer's "start from the current
/// corner"), or `None` when it cannot be written in the designer's terms (it does not
/// start on the side, or runs back past the strip). `chain_from_design` of the answer
/// cuts the same corner.
pub fn design_from_chain(pts: &[Pt], s: f64) -> Option<Value> {
    if pts.is_empty() || pts[0].x.abs() > 1e-9 || pts[pts.len() - 1].y.abs() > 1e-9 {
        return None;
    }
    let (mut seam, mut lines) = (Vec::new(), Vec::new());
    let mut k = 0;
    if s > 0.0 {
        let mut x = 0.0;
        while k + 1 < pts.len() && pts[k].x < s - 1e-9 {
            let (a, b) = (pts[k], pts[k + 1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            if dx <= 1e-12 || b.x > s + 1e-9 {
                return None;
            }
            seam.push(json!({"angle": (-dy).atan2(dx).to_degrees(), "pct": dx / s * 100.0}));
            x = b.x;
            k += 1;
        }
        if (x - s).abs() > 1e-9 {
            return None;
        }
    }
    let cut = pts[k].y;
    for w in pts[k..].windows(2) {
        let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
        let l = py_hypot(dx, dy);
        if l < 1e-12 {
            continue;
        }
        lines.push(json!({"angle": dx.atan2(-dy).to_degrees(), "length": l}));
    }
    if seam.len() > MAX_SEAM || lines.len() > MAX_LINES {
        return None;
    }
    Some(json!({"cut_depth": cut, "seam": seam, "lines": lines}))
}

fn ptl(pts: &[Pt]) -> Value {
    Value::Array(pts.iter().map(|p| json!([py_round(p.x, 6), py_round(p.y, 6)])).collect())
}

/// What the Standards tab's corner designer draws for connector `key` (`entry` stands in
/// for its standards entry when given; `seam_key` picks the seam, else the Pittsburgh or
/// the first seam): per corner kind the strip width, the coded corner (what the engine
/// cuts with no design), its design reading, the drawn design and the corner it cuts,
/// and the V-notch at a fold - inches in the corner frame, points to 6 places. `Err`
/// when the connector is not in the library.
pub fn preview(std: &Standards, key: &str, entry: Option<&Obj>, seam_key: Option<&str>) -> Result<Value, String> {
    let missing = || format!("connector {} is not in the library", py_repr(&json!(key)));
    let mut std2 = std.clone();
    if !std2.data.is_object() {
        std2.data = json!({});
    }
    let ends = std2.data.as_object_mut().ok_or_else(missing)?.entry("ends").or_insert_with(|| json!({}));
    let ends = ends.as_object_mut().ok_or_else(missing)?;
    if let Some(e) = entry {
        ends.insert(key.to_string(), Value::Object(e.clone()));
    }
    if !ends.contains_key(key) {
        return Err(missing());
    }
    let seams = std2.data.get("seams").and_then(Value::as_object).cloned().unwrap_or_default();
    let sk = match seam_key {
        Some(k) if seams.contains_key(k) => Some(k.to_string()),
        _ if seams.contains_key("pittsburgh") => Some("pittsburgh".to_string()),
        _ => seams.keys().find(|k| !k.starts_with('_')).cloned(),
    };
    let sm = sk.as_deref().and_then(|k| seams.get(k)).and_then(Value::as_object).cloned().unwrap_or_default();
    let pocket = f(sm.get("allow_a"), 1.0);
    let tab = f(sm.get("allow_b"), 0.25);
    let e = EdgeTreatment::from_standards(&std2, key, None)?;
    let mut e_coded = e.clone();
    e_coded.designer = None;
    let tn = f(std2.data.get("cam").and_then(|c| c.get("taper_deg")), 10.0).to_radians().tan();
    let mut kinds = Map::new();
    for (kind, s, other) in [("female", pocket, tab), ("male", tab, pocket), ("plain", 0.0, 0.0)] {
        let sb = strip_setback(&e_coded, s, other);
        let coded = corner_chain(&e_coded, s, tn, Some(sb), false, None);
        let d = pick_design(e.designer.as_ref(), kind);
        kinds.insert(
            kind.into(),
            json!({
                "s": s,
                "coded": ptl(&coded),
                "coded_design": design_from_chain(&coded, s),
                "design": d,
                "designed": d.map(|d| ptl(&chain_from_design(d, s))),
            }),
        );
    }
    let vnotch = if e.allow > 0.0 { ptl(&notch_points(0.0, 0.0, 1.0, &e, 0.0)) } else { json!([]) };
    Ok(json!({"key": key, "allow": e.allow, "seam": sk, "pocket": pocket, "tab": tab, "kinds": kinds, "vnotch": vnotch}))
}

/// The design's lines for one corner of a fitting, in that fitting's band-end frame:
/// from where its coded band-end chain starts to the cut edge `depth` away (+x along
/// the band edge into the piece, +y toward the cut edge). `None` when the connector
/// draws no corner of this kind.
pub fn band_lines(end: Option<&Obj>, kind: &str, depth: f64) -> Option<Vec<(f64, f64)>> {
    let end = end?;
    if depth <= 1e-9 {
        return None;
    }
    let d = pick_design(end.get("corner_designer").and_then(Value::as_object), kind)?;
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for ln in objs(d, "lines", MAX_LINES) {
        if cy >= depth - 1e-12 {
            break;
        }
        let a = f(ln.get("angle"), 0.0).to_radians();
        let (ux, uy) = (a.sin(), a.cos());
        let mut l = f(ln.get("length"), 0.0);
        if l <= 0.0 {
            if uy <= 1e-12 {
                continue;
            }
            l = (depth - cy) / uy;
        }
        let (mut nx, mut ny) = (cx + ux * l, cy + uy * l);
        if ny > depth {
            let t = (depth - cy) / (ny - cy);
            (nx, ny) = (cx + (nx - cx) * t, depth);
        }
        if ny < -depth {
            continue;
        }
        (cx, cy) = (nx, ny);
        out.push((cx, cy));
    }
    if cy < depth - 1e-12 {
        out.push((cx, depth));
    }
    let last = out.len() - 1;
    out[last].1 = depth;
    Some(out)
}

/// `band_lines` placed on a blank: `anchor` = where the coded chain starts, `u_in` along
/// the band edge into the piece, `n_out` toward the cut edge.
pub fn band_points(end: Option<&Obj>, kind: &str, anchor: Pt, u_in: (f64, f64), n_out: (f64, f64), depth: f64) -> Option<Vec<Pt>> {
    let loc = band_lines(end, kind, depth)?;
    Some(loc.into_iter().map(|(x, y)| Pt::new(anchor.x + x * u_in.0 + y * n_out.0, anchor.y + x * u_in.1 + y * n_out.1)).collect())
}

/// A seamed elbow wrapper's two corners at one connector end, cut from the connector's
/// drawn female corner as the notcher cuts it on a straight wrap: (left, right), each
/// from the side to the end edge; `None` when the connector draws no female corner.
pub fn wrapper_end(end: Option<&Obj>, pocket: f64, x0n: f64, x1n: f64, y_end: f64, up: bool) -> Option<(Vec<Pt>, Vec<Pt>)> {
    let d = pick_design(end?.get("corner_designer").and_then(Value::as_object), "female")?;
    let ch = chain_from_design(d, pocket);
    let sg = if up { 1.0 } else { -1.0 };
    let left = ch.iter().map(|p| Pt::new(x0n - pocket + p.x, y_end + sg * p.y)).collect();
    let right = ch.iter().map(|p| Pt::new(x1n + pocket - p.x, y_end + sg * p.y)).collect();
    Some((left, right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_design_lands_on_the_strip_and_finishes_square_to_the_edge() {
        let d = json!({"cut_depth": 1.0, "seam": [{"angle": 45, "pct": 50}], "lines": [{"angle": 30, "length": 0.4}]});
        let ch = chain_from_design(d.as_object().unwrap(), 1.0);
        assert!((ch[0].y - 1.5).abs() < 1e-12 && (ch[1].x - 0.5).abs() < 1e-12);
        assert_eq!(ch[2], Pt::new(1.0, 1.0));
        let last = ch[ch.len() - 1];
        assert!(last.y == 0.0 && (last.x - (1.0 + 0.4 * 30f64.to_radians().sin())).abs() < 1e-12);
        assert_eq!(corner_kind(1.25, 0.3125), "female");
        assert_eq!(corner_kind(0.3125, 1.25), "male");
        assert_eq!(corner_kind(0.0, 1.0), "plain");
    }
}
