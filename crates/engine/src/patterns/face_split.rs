//! Standing-seam face split of a four-panel straight.
//!
//! A four-panel face longer than the table is cut as two (or more) sheets joined by a
//! standing seam down the length of the duct. The seam's allowance is a standards
//! value (`seams.standing_seam`: allow_a == allow_b, the same cut on both sheets' seam
//! edges, `height` = how tall the two legs stand).
//!
//! The request an item carries (`fit_params.face_split`):
//!
//! ```text
//! {"width": {"mode": "equal" | "max" | "at", "pieces": n?, "at": [in, ...]?},
//!  "depth": {...},
//!  "stands": "outside" | "inside"}
//! ```
//!
//! * equal - the fewest equal pieces that each fit the table; `pieces` forces the count.
//! * max - pieces as wide as the table allows, the remainder last.
//! * at - the seam centre lines, net distances from the face's left corner.

use crate::job::fmt_g;
use crate::nest::py_round;
use serde_json::Value;

pub const FACES: [&str; 2] = ["width", "depth"];
const EPS: f64 = 1e-6;
/// Software cap on pieces across one face.
pub const MAX_PIECES: usize = 24;

/// One face's request, cleaned.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceSpec {
    pub mode: String,
    pub pieces: Option<usize>,
    pub at: Vec<f64>,
}

/// A cleaned `fit_params.face_split`: each face's request (in `FACES` order) and where
/// the seam stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub faces: Vec<(String, FaceSpec)>,
    pub stands: Option<String>,
}

/// Python's `repr` of a JSON value, for the refusals.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.to_string(),
            (None, Some(f)) => {
                let s = format!("{f:?}");
                if s.contains('e') || s.contains('.') { s } else { format!("{s}.0") }
            }
            _ => n.to_string(),
        },
        Value::String(s) => {
            if s.contains('\'') && !s.contains('"') {
                format!("\"{s}\"")
            } else {
                format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
            }
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("'{k}': {}", py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// Python's `str` of a JSON value.
fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// Python's truth of a JSON value.
fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn num(v: &Value, what: &str) -> Result<f64, String> {
    let x = match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => {
            let t = s.trim().to_ascii_lowercase();
            match t.as_str() {
                "inf" | "+inf" | "infinity" | "+infinity" => Some(f64::INFINITY),
                "-inf" | "-infinity" => Some(f64::NEG_INFINITY),
                "nan" | "+nan" | "-nan" => Some(f64::NAN),
                _ => t.replace('_', "").parse::<f64>().ok().filter(|_| !t.is_empty() && !t.starts_with('_')),
            }
        }
        _ => None,
    };
    let Some(x) = x else {
        return Err(format!("{what} {} is not a number", py_repr(v)));
    };
    if !x.is_finite() {
        return Err(format!("{what} {} is not a finite number", py_repr(v)));
    }
    Ok(x)
}

/// Is the value one of Python's `(None, "", {}, False)` (0 equals False)?
fn is_off(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::Array(_) => false,
    }
}

/// Check a `fit_params.face_split` value and return a clean request; anything else is
/// refused by name.
pub fn normalize(raw: Option<&Value>) -> Result<Request, String> {
    let raw = match raw {
        None | Some(Value::Null) => return Ok(Request::default()),
        Some(Value::String(s)) if s.is_empty() => return Ok(Request::default()),
        Some(Value::Object(o)) if o.is_empty() => return Ok(Request::default()),
        Some(Value::Object(o)) => o,
        Some(_) => return Err("face_split must be {width: {...}, depth: {...}}".into()),
    };
    let mut out = Request::default();
    let mut faces: Vec<(String, FaceSpec)> = Vec::new();
    for (key, val) in raw {
        if key == "stands" {
            let s = if py_truthy(val) { py_str(val) } else { "outside".into() };
            let s = s.trim().to_lowercase();
            if s != "outside" && s != "inside" {
                return Err(format!("the standing seam stands {} - choose outside or inside the duct", py_repr(val)));
            }
            out.stands = Some(s);
            continue;
        }
        if !FACES.contains(&key.as_str()) {
            return Err(format!("face_split names a '{key}' face - a four-panel straight has a width face and a depth face"));
        }
        if is_off(val) {
            continue;
        }
        let Some(spec) = val.as_object() else {
            return Err(format!("face_split.{key} must be {{mode: ...}}"));
        };
        let mode_v = spec.get("mode").cloned().unwrap_or(Value::Null);
        let mode = if py_truthy(&mode_v) { py_str(&mode_v) } else { String::new() };
        let mode = mode.trim().to_lowercase();
        if !["equal", "max", "at"].contains(&mode.as_str()) {
            return Err(format!(
                "the {key} face split mode {} is not one - choose equal (centered), max (full sheet + filler) or at (you place each seam)",
                py_repr(&mode_v)
            ));
        }
        let mut d = FaceSpec { mode: mode.clone(), pieces: None, at: Vec::new() };
        if let Some(pcs) = spec.get("pieces").filter(|v| !(v.is_null() || v.as_str() == Some(""))) {
            let n = num(pcs, &format!("the {key} face piece count"))?;
            if n != n.trunc() || n < 2.0 || n > MAX_PIECES as f64 {
                return Err(format!("the {key} face piece count {} must be a whole number from 2 to {MAX_PIECES}", py_repr(pcs)));
            }
            d.pieces = Some(n as usize);
        }
        if mode == "at" {
            let at = spec.get("at").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or_else(|| {
                format!("the {key} face is split AT positions but none were given - type the distance of each seam from the left corner, in inches")
            })?;
            let mut v = at.iter().map(|a| num(a, &format!("the {key} face seam position"))).collect::<Result<Vec<f64>, String>>()?;
            v.sort_by(f64::total_cmp);
            d.at = v;
        }
        faces.push((key.clone(), d));
    }
    for f in FACES {
        if let Some(i) = faces.iter().position(|(k, _)| k == f) {
            out.faces.push(faces.remove(i));
        }
    }
    Ok(out)
}

impl Request {
    pub fn face(&self, key: &str) -> Option<&FaceSpec> {
        self.faces.iter().find(|(k, _)| k == key).map(|(_, s)| s)
    }
}

/// The widest piece girth the nester can place when the piece is `height` tall (some
/// orientation with height on its coil side and girth on the other); `None` when no
/// girth fits at all.
pub fn max_girth(height: f64, along: f64, across: f64, rotation: bool) -> Option<f64> {
    let mut best = None;
    if height <= across + EPS {
        best = Some(along);
    }
    if rotation && height <= along + EPS {
        best = Some(best.map_or(across, |b: f64| b.max(across)));
    }
    best
}

fn fits(girth: f64, limit: f64) -> bool {
    girth <= limit + EPS
}

/// `[(net width, left allowance, right allowance), ...]` for a face of net width `face`
/// split at the net positions `at`: the outer edges carry the corner seam, every split
/// edge the standing seam.
pub fn segments(face: f64, at: &[f64], corner: f64, standing: f64) -> Vec<(f64, f64, f64)> {
    let mut cuts = vec![0.0];
    cuts.extend_from_slice(at);
    cuts.push(face);
    let n = cuts.len() - 1;
    (0..n)
        .map(|j| (cuts[j + 1] - cuts[j], if j == 0 { corner } else { standing }, if j == n - 1 { corner } else { standing }))
        .collect()
}

/// The seam positions (net distance of each seam centre from the left corner) for one
/// face. `label` is the face letter, `limit` the widest girth a piece may have.
pub fn resolve(label: &str, face: f64, corner: f64, standing: f64, limit: Option<f64>, spec: &FaceSpec) -> Result<Vec<f64>, String> {
    let (f, g, s) = (face, corner, standing);
    let face_word = format!("{label} face");
    let girth = |w: f64, l: f64, r: f64| w + l + r;
    let pos: Vec<f64> = match spec.mode.as_str() {
        "at" => {
            for &a in &spec.at {
                if a <= 0.0 || a >= f - EPS {
                    return Err(format!("the {face_word} seam at {}in is not on the face - the face is {}in between its corners", fmt_g(a), fmt_g(f)));
                }
            }
            for w in spec.at.windows(2) {
                if w[1] - w[0] <= EPS {
                    return Err(format!("the {face_word} has two seams at {}in", fmt_g(w[0])));
                }
            }
            spec.at.clone()
        }
        "equal" => {
            let n = match spec.pieces {
                Some(n) => n,
                None => (2..=MAX_PIECES)
                    .find(|&k| {
                        let w = f / k as f64;
                        let worst = girth(w, g, s).max(girth(w, s, s));
                        limit.is_none_or(|l| fits(worst, l))
                    })
                    .ok_or_else(|| format!("the {face_word} ({}in) cannot be cut in {MAX_PIECES} equal pieces that fit the table", fmt_g(f)))?,
            };
            (1..n).map(|k| py_round(f * k as f64 / n as f64, 4)).collect()
        }
        _ => {
            let Some(limit) = limit else {
                return Err(format!("the {face_word} cannot be split - the joint is too long for the table"));
            };
            let (mut pos, mut x, mut left) = (Vec::new(), 0.0f64, g);
            loop {
                let rem = f - x;
                if fits(girth(rem, left, g), limit) {
                    break;
                }
                let w = limit - left - s;
                if w <= EPS {
                    return Err(format!(
                        "the {face_word}: a full sheet ({}in) is no wider than its two seam strips ({}in)",
                        fmt_g(limit),
                        fmt_g(left + s)
                    ));
                }
                x = ((x + w) * 10000.0).floor() / 10000.0;
                pos.push(x);
                left = s;
                if pos.len() >= MAX_PIECES {
                    return Err(format!("the {face_word} needs more than {MAX_PIECES} sheets"));
                }
            }
            pos
        }
    };
    let segs = segments(f, &pos, g, s);
    let n = segs.len();
    for (j, &(w, l, r)) in segs.iter().enumerate() {
        let lo = l + r;
        if w + EPS < lo {
            return Err(format!(
                "the {face_word} piece {} of {n} would be {}in wide - narrower than the {}in its two seam strips need ({}in + {}in); move the seam away from its neighbour",
                j + 1,
                fmt_g(w),
                fmt_g(lo),
                fmt_g(l),
                fmt_g(r)
            ));
        }
    }
    for (j, &(w, l, r)) in segs.iter().enumerate() {
        if let Some(lim) = limit.filter(|&lim| !fits(girth(w, l, r), lim)) {
            return Err(format!(
                "the {face_word} piece {} of {n} is {}in across with its seam strips - the table takes {}in; add a seam or move one",
                j + 1,
                fmt_g(girth(w, l, r)),
                fmt_g(lim)
            ));
        }
    }
    Ok(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn equal_finds_the_fewest_pieces_and_max_fills_whole_sheets() {
        let eq = FaceSpec { mode: "equal".into(), pieces: None, at: vec![] };
        assert_eq!(resolve("W", 150.0, 1.0, 1.0, Some(117.875), &eq).unwrap(), vec![75.0]);
        let mx = FaceSpec { mode: "max".into(), pieces: None, at: vec![] };
        assert_eq!(resolve("W", 150.0, 1.0, 1.0, Some(117.875), &mx).unwrap(), vec![115.875]);
        let at = FaceSpec { mode: "at".into(), pieces: None, at: vec![1.0] };
        assert!(resolve("W", 150.0, 1.0, 1.0, Some(117.875), &at).unwrap_err().contains("piece 1 of 2 would be 1in wide"));
    }

    #[test]
    fn a_request_is_cleaned_or_refused_by_name() {
        let r = normalize(Some(&json!({"depth": {"mode": "AT", "at": [30, "10"]}, "stands": "Inside", "width": false}))).unwrap();
        assert_eq!(r.faces, vec![("depth".to_string(), FaceSpec { mode: "at".into(), pieces: None, at: vec![10.0, 30.0] })]);
        assert_eq!(r.stands.as_deref(), Some("inside"));
        assert_eq!(normalize(Some(&json!({"width": {"mode": "half"}}))).unwrap_err(), "the width face split mode 'half' is not one - choose equal (centered), max (full sheet + filler) or at (you place each seam)");
        assert_eq!(normalize(Some(&json!({"width": {"mode": "equal", "pieces": 1}}))).unwrap_err(), "the width face piece count 1 must be a whole number from 2 to 24");
    }
}
