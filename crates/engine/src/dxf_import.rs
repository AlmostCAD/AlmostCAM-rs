//! Reading a DXF file into custom parts (`POST /api/dxf/parse`): an ASCII DXF, R12 or
//! 2000 and later, read into PARTS - one closed outside loop and the closed loops inside
//! it (the holes), in inches, the outline's lower-left corner at 0, 0.
//!
//! What it reads: LINE, ARC, CIRCLE, LWPOLYLINE and POLYLINE / VERTEX (bulges become
//! arcs), ELLIPSE and SPLINE (flattened to straight pieces within the flatten tolerance
//! of the drawn curve), INSERTed blocks exploded one level deep with their scale, turn
//! and mirror. Everything else (text, dimensions, hatches, points ...) is left out and
//! counted in the warnings. A line on a bend / etch / text layer is a mark, not a cut,
//! unless the layers to cut are picked.
//!
//! How it makes the loops: pieces are chained end to end, two ends closer than the join
//! tolerance being one corner. A loop that does not close is refused with the size and
//! the place of the gap; a corner where three pieces meet is refused. The biggest loop
//! of each nest is an outside, a loop inside it a hole (even-odd, so an island inside a
//! hole is a part of its own); two separate outsides are two parts.
//!
//! What it refuses: a binary DXF, a drawing file that is not a DXF, a block inside a
//! block, an array insert, a 3D mesh, a loop that branches, loops that cross.
//!
//! A part leaves as plain lists: `["L", x0, y0, x1, y1]`, `["A", cx, cy, r, a0, a1]`
//! (degrees, a1 < a0 = clockwise) or one `["C", cx, cy, r]`.

use crate::geometry::{Entity, Path, py_hypot};
use crate::nest::py_round;
use crate::patterns::cutouts::{circle, inside, path_area, path_bbox, path_points, polys_cross};
use crate::patterns::dxf_part::{self, orient_cw};
use crate::patterns::face_split::py_repr;
use crate::patterns::gap2::loft::py_sum;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::PI;

/// The flatten tolerance when the standards give none (`cam.dxf_flatten_tol`).
pub const DEFAULT_FLATTEN_TOL: f64 = 0.002;
/// The join tolerance when the standards give none (`cam.dxf_join_tol`).
pub const DEFAULT_JOIN_TOL: f64 = 0.005;

const TINY: f64 = 1e-9;

type P2 = (f64, f64);

/// Why a DXF was not read.
#[derive(Debug, Clone, PartialEq)]
pub enum DxfFail {
    /// A DXF this reader refuses: one sentence for the person (the answer's `errors`).
    Dxf(String),
    /// A request the program could not read (answered 400).
    Request(String),
    /// What the Python server answers 500 with (its error's type and words).
    Server(String),
}

type R<T> = Result<T, DxfFail>;

fn dxf<T>(m: impl Into<String>) -> R<T> {
    Err(DxfFail::Dxf(m.into()))
}

// ---------------------------------------------------------------------------------------
// Python's text and number readings
// ---------------------------------------------------------------------------------------

fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

/// Python's `str.splitlines()` (the line ends left off).
fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r'
                && let Some(&(_, '\n')) = it.peek()
            {
                it.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// Python's `float()` of a text (already stripped of the line's spaces).
fn py_float(s: &str) -> Option<f64> {
    let t = py_strip(s);
    if t.is_empty() || t.starts_with('_') || t.ends_with('_') || t.contains("__") {
        return None;
    }
    let t = t.replace('_', "");
    let low = t.to_ascii_lowercase();
    let body = low.trim_start_matches(['+', '-']);
    if !matches!(body, "inf" | "infinity" | "nan") && !body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '+' | '-')) {
        return None;
    }
    t.parse::<f64>().ok()
}

/// Python's `int()` of a text (already stripped).
fn py_int_str(s: &str) -> Option<i64> {
    let digits = s.trim_start_matches(['+', '-']);
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") || s.len() - digits.len() > 1 {
        return None;
    }
    s.replace('_', "").parse::<i64>().ok()
}

/// `float(v)` that refuses the request the way Python's ValueError reads.
fn float_or_fail(v: &str) -> R<f64> {
    py_float(v).ok_or_else(|| DxfFail::Request(format!("could not convert string to float: {}", py_repr(&Value::String(v.into())))))
}

/// Python's `int()` of a float.
fn py_int(f: f64) -> R<i64> {
    if f.is_nan() {
        return Err(DxfFail::Request("cannot convert float NaN to integer".into()));
    }
    if f.is_infinite() {
        return Err(DxfFail::Server("OverflowError: cannot convert float infinity to integer".into()));
    }
    Ok(f.trunc() as i64)
}

/// The old 8-bit Western code page (1252), as Python reads it with `errors="replace"`.
fn cp1252(data: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{fffd}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{fffd}', '\u{017d}', '\u{fffd}',
        '\u{fffd}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{fffd}', '\u{017e}', '\u{0178}',
    ];
    data.iter()
        .map(|&b| match b {
            0x80..=0x9f => HIGH[(b - 0x80) as usize],
            _ => char::from(b),
        })
        .collect()
}

/// Does the data start with the 18-byte mark a binary DXF opens with? (Checked by its
/// 64-bit FNV-1a hash, so the mark itself is not written here.)
fn binary_mark(data: &[u8]) -> bool {
    if data.len() < 18 {
        return false;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in &data[..18] {
        h ^= u64::from(c);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h == 0x69a9_4b1d_48a9_00d5
}

const BINARY: &str = "this is a binary DXF - save it as an ASCII DXF (R12 or R2000) and load that";
const DRAWING: &str = "this is a DWG file - export it as an ASCII DXF (R12 or R2000) and load that";

/// "AC" and four digits.
fn ac_version(b: &[u8]) -> bool {
    b.len() >= 6 && &b[..2] == b"AC" && b[2..6].iter().all(u8::is_ascii_digit)
}

/// The text of a DXF file's bytes (a byte-order mark and the old 8-bit code page are
/// both read).
pub fn decode_dxf_bytes(data: &[u8]) -> R<String> {
    if binary_mark(data) {
        return dxf(BINARY);
    }
    let head = &data[..data.len().min(6)];
    if ac_version(head) || (head.len() >= 5 && &head[..4] == b"AC1." && head[4].is_ascii_digit()) {
        return dxf(DRAWING);
    }
    let body = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    match std::str::from_utf8(body) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => Ok(cp1252(data)),
    }
}

/// The file's (group code, value) pairs.
fn pairs(text: &str) -> R<Vec<(i64, String)>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if binary_mark(text.as_bytes()) {
        return dxf(BINARY);
    }
    let head: String = text.chars().take(24).collect();
    let first200: String = text.chars().take(200).collect();
    if ac_version(head.as_bytes()) && !first200.contains("SECTION") {
        return dxf(DRAWING);
    }
    if text.chars().take(4096).any(|c| c == '\0') {
        return dxf("this looks like a binary file, not an ASCII DXF - save it as an ASCII DXF (R12 or R2000) and load that");
    }
    let lines = py_splitlines(text);
    let n = lines.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < n {
        let raw = py_strip(lines[i]);
        if raw.is_empty() && i == 0 {
            i += 1;
            continue;
        }
        let Some(code) = py_int_str(raw) else {
            let cut: String = raw.chars().take(24).collect();
            return dxf(format!("this is not an ASCII DXF (line {}: {} where a group code was expected)", i + 1, py_repr(&Value::String(cut))));
        };
        out.push((code, py_strip(lines[i + 1]).to_string()));
        i += 2;
    }
    let is_section = |p: &(i64, String)| p.0 == 0 && p.1 == "SECTION";
    if out.is_empty() || (!is_section(&out[0]) && !out.iter().take(6).any(is_section)) {
        return dxf("this is not a DXF file (no SECTION found)");
    }
    Ok(out)
}

type Codes = Vec<(i64, String)>;

/// The first value of a group code as a number (`default` when missing or not one).
fn fnum(codes: &[(i64, String)], code: i64, default: f64) -> f64 {
    codes.iter().find(|(c, _)| *c == code).map_or(default, |(_, v)| py_float(v).unwrap_or(default))
}

fn fstr<'a>(codes: &'a [(i64, String)], code: i64, default: &'a str) -> &'a str {
    codes.iter().find(|(c, _)| *c == code).map_or(default, |(_, v)| v.as_str())
}

fn fall(codes: &[(i64, String)], code: i64) -> Vec<f64> {
    codes.iter().filter(|(c, _)| *c == code).map(|(_, v)| py_float(v).unwrap_or(0.0)).collect()
}

/// One drawn entity: its type, layer, group codes, a POLYLINE's vertices, paper space.
struct Ent {
    typ: String,
    layer: String,
    codes: Codes,
    verts: Vec<Codes>,
    paper: bool,
}

impl Ent {
    fn new(typ: String, codes: Codes) -> R<Self> {
        let layer = fstr(&codes, 8, "0").to_string();
        let paper = py_int(fnum(&codes, 67, 0.0))? == 1;
        Ok(Self { typ, layer, codes, verts: Vec::new(), paper })
    }
}

/// `{section name: its pairs}`.
fn sections(pairs: &[(i64, String)]) -> HashMap<String, Codes> {
    let mut secs = HashMap::new();
    let (n, mut i) = (pairs.len(), 0);
    while i < n {
        if pairs[i].0 == 0 && pairs[i].1 == "SECTION" && i + 1 < n && pairs[i + 1].0 == 2 {
            let name = pairs[i + 1].1.to_uppercase();
            let mut j = i + 2;
            let mut body = Vec::new();
            while j < n && !(pairs[j].0 == 0 && pairs[j].1 == "ENDSEC") {
                body.push(pairs[j].clone());
                j += 1;
            }
            secs.insert(name, body);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    secs
}

/// A body split into records, each starting at a code 0 pair.
fn records(body: &[(i64, String)]) -> Vec<Codes> {
    let mut recs: Vec<Codes> = Vec::new();
    for (c, v) in body {
        if *c == 0 {
            recs.push(vec![(0, v.clone())]);
        } else if let Some(cur) = recs.last_mut() {
            cur.push((*c, v.clone()));
        }
    }
    recs
}

/// The entities of an ENTITIES or BLOCK body; a POLYLINE keeps its VERTEXes.
fn entities(body: &[(i64, String)]) -> R<Vec<Ent>> {
    let mut out: Vec<Ent> = Vec::new();
    let mut poly: Option<usize> = None;
    for rec in records(body) {
        let typ = rec[0].1.to_uppercase();
        let codes: Codes = rec[1..].to_vec();
        match (typ.as_str(), poly) {
            ("POLYLINE", _) => {
                out.push(Ent::new(typ, codes)?);
                poly = Some(out.len() - 1);
            }
            ("VERTEX", Some(p)) => out[p].verts.push(codes),
            ("SEQEND", _) => poly = None,
            _ => {
                poly = None;
                out.push(Ent::new(typ, codes)?);
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// primitives: a line, a counter-clockwise arc (a1 > a0), a circle, an ellipse
// p(t) = c + cos(t) A + sin(t) B, a NURBS spline; the curves are flattened last
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Prim {
    L(P2, P2),
    A(P2, f64, f64, f64),
    C(P2, f64),
    E(P2, P2, P2, f64, f64),
    S(usize, Vec<f64>, Vec<P2>, Vec<f64>),
}

/// x' = M x + t, M = [[a, b], [c, d]].
#[derive(Clone, Copy, Debug)]
struct Xf {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

impl Xf {
    fn lin(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self { a, b, c, d, tx: 0.0, ty: 0.0 }
    }
    fn pt(&self, p: P2) -> P2 {
        (self.a * p.0 + self.b * p.1 + self.tx, self.c * p.0 + self.d * p.1 + self.ty)
    }
    fn vec(&self, v: P2) -> P2 {
        (self.a * v.0 + self.b * v.1, self.c * v.0 + self.d * v.1)
    }
    fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    /// (scale, turn in radians, mirrored) when M is a uniform scale with a turn (and
    /// maybe a mirror), else `None`.
    fn similarity(&self) -> Option<(f64, f64, bool)> {
        let c1 = py_hypot(self.a, self.c);
        let c2 = py_hypot(self.b, self.d);
        if c1 < TINY || c2 < TINY {
            return None;
        }
        if (c1 - c2).abs() > 1e-9 * c1.max(c2) {
            return None;
        }
        if (self.a * self.b + self.c * self.d).abs() > 1e-9 * c1 * c2 {
            return None;
        }
        Some((c1, self.c.atan2(self.a), self.det() < 0.0))
    }
    /// This first, then `o`.
    fn then(&self, o: &Xf) -> Xf {
        Xf {
            a: o.a * self.a + o.b * self.c,
            b: o.a * self.b + o.b * self.d,
            c: o.c * self.a + o.d * self.c,
            d: o.c * self.b + o.d * self.d,
            tx: o.a * self.tx + o.b * self.ty + o.tx,
            ty: o.c * self.tx + o.d * self.ty + o.ty,
        }
    }
}

fn ang(c: P2, p: P2) -> f64 {
    (p.1 - c.1).atan2(p.0 - c.0).to_degrees()
}

/// A counter-clockwise arc (a1 > a0), or a full circle.
fn arc_prim(c: P2, r: f64, a0: f64, mut a1: f64) -> Prim {
    while a1 <= a0 && a0.is_finite() && a1.is_finite() {
        a1 += 360.0;
    }
    if a1 - a0 >= 360.0 - 1e-9 { Prim::C(c, r) } else { Prim::A(c, r, a0, a1) }
}

/// The arc a bulge draws from p to q, or a line; `None` when p and q are one point.
fn bulge_prim(p: P2, q: P2, b: f64) -> Option<Prim> {
    let d = py_hypot(q.0 - p.0, q.1 - p.1);
    if d < TINY {
        return None;
    }
    if b.abs() < 1e-12 {
        return Some(Prim::L(p, q));
    }
    let theta = 4.0 * b.atan();
    let r = d * (1.0 + b * b) / (4.0 * b.abs());
    let off = (d / 2.0) * (1.0 - b * b) / (2.0 * b);
    let (mx, my) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
    let (nx, ny) = (-(q.1 - p.1) / d, (q.0 - p.0) / d);
    let c = (mx + nx * off, my + ny * off);
    if b > 0.0 {
        let a0 = ang(c, p);
        return Some(arc_prim(c, r, a0, a0 + theta.to_degrees()));
    }
    let a0 = ang(c, q);
    Some(arc_prim(c, r, a0, a0 + (-theta).to_degrees()))
}

fn extrusion_flip(codes: &[(i64, String)]) -> bool {
    fnum(codes, 230, 1.0) < 0.0
}

fn poly_prims(pts: &[P2], bulges: &[f64], closed: bool) -> Vec<Prim> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let last = if closed { n } else { n - 1 };
    (0..last).filter_map(|i| bulge_prim(pts[i], pts[(i + 1) % n], bulges[i])).collect()
}

fn lwpoly(e: &Ent) -> R<Vec<Prim>> {
    let mut xs: Vec<[f64; 3]> = Vec::new();
    for (c, v) in &e.codes {
        match c {
            10 => xs.push([float_or_fail(v)?, 0.0, 0.0]),
            20 if !xs.is_empty() => xs.last_mut().unwrap()[1] = float_or_fail(v)?,
            42 if !xs.is_empty() => xs.last_mut().unwrap()[2] = float_or_fail(v)?,
            _ => {}
        }
    }
    let closed = py_int(fnum(&e.codes, 70, 0.0))? & 1 != 0;
    let pts: Vec<P2> = xs.iter().map(|p| (p[0], p[1])).collect();
    let bs: Vec<f64> = xs.iter().map(|p| p[2]).collect();
    Ok(poly_prims(&pts, &bs, closed))
}

fn polyline(e: &Ent, warn: &mut Vec<String>) -> R<Vec<Prim>> {
    let flags = py_int(fnum(&e.codes, 70, 0.0))?;
    if flags & 16 != 0 || flags & 64 != 0 {
        return dxf(format!("a 3D mesh / polyface mesh is in the file (layer {}) - a part is drawn flat; remove it or explode it to lines", e.layer));
    }
    if flags & 8 != 0 {
        push(warn, "a 3D polyline was read flat (its heights ignored)".into());
    }
    let (mut pts, mut bulges) = (Vec::new(), Vec::new());
    for v in &e.verts {
        if py_int(fnum(v, 70, 0.0))? & 16 != 0 {
            continue;
        }
        pts.push((fnum(v, 10, 0.0), fnum(v, 20, 0.0)));
        bulges.push(fnum(v, 42, 0.0));
    }
    Ok(poly_prims(&pts, &bulges, flags & 1 != 0))
}

fn ellipse(e: &Ent) -> Prim {
    let mut c = (fnum(&e.codes, 10, 0.0), fnum(&e.codes, 20, 0.0));
    let maj = (fnum(&e.codes, 11, 0.0), fnum(&e.codes, 21, 0.0));
    let ratio = fnum(&e.codes, 40, 1.0);
    let t0 = fnum(&e.codes, 41, 0.0);
    let mut t1 = fnum(&e.codes, 42, 2.0 * PI);
    if t1 <= t0 {
        t1 += 2.0 * PI;
    }
    let mut a = maj;
    let mut b = (-maj.1 * ratio, maj.0 * ratio);
    if fnum(&e.codes, 230, 1.0) < 0.0 {
        c = (-c.0, c.1);
        a = (-a.0, a.1);
        b = (-b.0, b.1);
    }
    Prim::E(c, a, b, t0, t1)
}

fn spline(e: &Ent, warn: &mut Vec<String>) -> R<Option<Vec<Prim>>> {
    let deg = py_int(fnum(&e.codes, 71, 3.0))?;
    let knots = fall(&e.codes, 40);
    let mut ctrl: Vec<[f64; 2]> = Vec::new();
    for (c, v) in &e.codes {
        if *c == 10 {
            ctrl.push([float_or_fail(v)?, 0.0]);
        } else if *c == 20 && !ctrl.is_empty() {
            ctrl.last_mut().unwrap()[1] = float_or_fail(v)?;
        }
    }
    let mut fit: Vec<[f64; 2]> = Vec::new();
    for (c, v) in &e.codes {
        if *c == 11 {
            fit.push([float_or_fail(v)?, 0.0]);
        } else if *c == 21 && !fit.is_empty() {
            fit.last_mut().unwrap()[1] = float_or_fail(v)?;
        }
    }
    let ctrl: Vec<P2> = ctrl.iter().map(|p| (p[0], p[1])).collect();
    let fit: Vec<P2> = fit.iter().map(|p| (p[0], p[1])).collect();
    let mut wts = fall(&e.codes, 41);
    let closed = py_int(fnum(&e.codes, 70, 0.0))? & 1 != 0;
    if ctrl.len() >= 2 && deg >= 1 && knots.len() as i64 == ctrl.len() as i64 + deg + 1 {
        if wts.len() != ctrl.len() {
            wts = vec![1.0; ctrl.len()];
        }
        return Ok(Some(vec![Prim::S(deg as usize, knots, ctrl, wts)]));
    }
    let use_ctrl = ctrl.len() >= 2;
    let pts = if use_ctrl { ctrl } else { fit };
    if pts.len() < 2 {
        push(warn, format!("a SPLINE on layer {} has no usable points and was ignored", e.layer));
        return Ok(None);
    }
    push(warn, format!("a SPLINE without a valid knot list was drawn through its {} points with straight lines - check that outline", if use_ctrl { "control" } else { "fit" }));
    let mut prims: Vec<Prim> = pts.windows(2).map(|w| Prim::L(w[0], w[1])).collect();
    if closed {
        prims.push(Prim::L(pts[pts.len() - 1], pts[0]));
    }
    Ok(Some(prims))
}

/// One primitive mapped; a transform that is not a similarity turns arcs and circles
/// into ellipses (flattened later).
fn xf_prim(pr: &Prim, xf: &Xf) -> Prim {
    match pr {
        Prim::L(p, q) => Prim::L(xf.pt(*p), xf.pt(*q)),
        Prim::E(c, a, b, t0, t1) => Prim::E(xf.pt(*c), xf.vec(*a), xf.vec(*b), *t0, *t1),
        Prim::S(deg, kn, ctrl, w) => Prim::S(*deg, kn.clone(), ctrl.iter().map(|p| xf.pt(*p)).collect(), w.clone()),
        Prim::C(c, r) => match xf.similarity() {
            Some((s, _, _)) => Prim::C(xf.pt(*c), r * s),
            None => Prim::E(xf.pt(*c), xf.vec((*r, 0.0)), xf.vec((0.0, *r)), 0.0, 2.0 * PI),
        },
        Prim::A(c, r, a0, a1) => match xf.similarity() {
            Some((s, rot, false)) => arc_prim(xf.pt(*c), r * s, a0 + rot.to_degrees(), a1 + rot.to_degrees()),
            Some((s, _, true)) => {
                // a reflection reverses the sense: the counter-clockwise arc a0..a1 becomes
                // the counter-clockwise arc that starts where the old one ended
                let c2 = xf.pt(*c);
                let p_end = xf.pt((c.0 + r * a1.to_radians().cos(), c.1 + r * a1.to_radians().sin()));
                let n0 = ang(c2, p_end);
                arc_prim(c2, r * s, n0, n0 + (a1 - a0))
            }
            None => Prim::E(xf.pt(*c), xf.vec((*r, 0.0)), xf.vec((0.0, *r)), a0.to_radians(), a1.to_radians()),
        },
    }
}

// ---------------------------------------------------------------------------------------
// flattening
// ---------------------------------------------------------------------------------------

fn sag(pa: P2, pm: P2, pb: P2) -> f64 {
    let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
    let d = py_hypot(dx, dy);
    if d < TINY {
        return py_hypot(pm.0 - pa.0, pm.1 - pa.1);
    }
    ((pm.0 - pa.0) * dy - (pm.1 - pa.1) * dx).abs() / d
}

fn flatten_rec(f: &dyn Fn(f64) -> P2, ta: f64, pa: P2, tb: f64, pb: P2, depth: u32, tol: f64, pts: &mut Vec<P2>) {
    let tm = (ta + tb) / 2.0;
    let pm = f(tm);
    if depth < 18 && sag(pa, pm, pb) > tol {
        flatten_rec(f, ta, pa, tm, pm, depth + 1, tol, pts);
        flatten_rec(f, tm, pm, tb, pb, depth + 1, tol, pts);
    } else {
        pts.push(pb);
    }
}

/// Points of a curve f(t) on [t0, t1], every chord within `tol` of it.
fn flatten_fn(f: &dyn Fn(f64) -> P2, t0: f64, t1: f64, tol: f64, first: usize) -> Vec<P2> {
    let mut pts = vec![f(t0)];
    for i in 0..first {
        let ta = t0 + (t1 - t0) * i as f64 / first as f64;
        let tb = t0 + (t1 - t0) * (i + 1) as f64 / first as f64;
        flatten_rec(f, ta, f(ta), tb, f(tb), 0, tol, &mut pts);
    }
    pts
}

/// A rational B-spline's point at t (de Boor on the weighted points).
fn nurbs_at(deg: usize, knots: &[f64], hom: &[[f64; 3]], t: f64) -> P2 {
    let n = hom.len();
    let mut k = deg;
    while k < n - 1 && knots[k + 1] <= t {
        k += 1;
    }
    let mut d: Vec<[f64; 3]> = (0..=deg).map(|j| hom[j + k - deg]).collect();
    for r in 1..=deg {
        for j in (r..=deg).rev() {
            let lo = knots[j + k - deg];
            let den = knots[j + 1 + k - r] - lo;
            let al = if den.abs() < 1e-14 { 0.0 } else { (t - lo) / den };
            let (a, b) = (d[j - 1], d[j]);
            d[j] = [(1.0 - al) * a[0] + al * b[0], (1.0 - al) * a[1] + al * b[1], (1.0 - al) * a[2] + al * b[2]];
        }
    }
    let [x, y, w] = d[deg];
    if w.abs() < 1e-14 { (x, y) } else { (x / w, y / w) }
}

/// The line primitives of a curve primitive (any other primitive as it is).
fn flatten(pr: &Prim, tol: f64) -> Vec<Prim> {
    let pts = match pr {
        Prim::E(c, a, b, t0, t1) => {
            let (c, a, b) = (*c, *a, *b);
            let f = move |t: f64| (c.0 + t.cos() * a.0 + t.sin() * b.0, c.1 + t.cos() * a.1 + t.sin() * b.1);
            flatten_fn(&f, *t0, *t1, tol, 16)
        }
        Prim::S(deg, kn, ctrl, w) => {
            let (deg, n) = (*deg, ctrl.len());
            let (lo, hi) = (kn[deg], kn[n]);
            if hi - lo < 1e-12 {
                return Vec::new();
            }
            let hom: Vec<[f64; 3]> = ctrl.iter().zip(w).map(|(p, w)| [p.0 * w, p.1 * w, *w]).collect();
            let f = |t: f64| nurbs_at(deg, kn, &hom, t);
            let mut pts = flatten_fn(&f, lo, hi, tol, 16.max(4 * n));
            // the evaluator stops short of the very end of the span
            if (kn[n] - kn[kn.len() - 1]).abs() < 1e-12 && kn[n] == kn[n + deg] {
                let last = pts.len() - 1;
                pts[last] = ctrl[n - 1];
            }
            pts
        }
        other => return vec![other.clone()],
    };
    pts.windows(2).filter(|w| py_hypot(w[1].0 - w[0].0, w[1].1 - w[0].1) > 1e-9).map(|w| Prim::L(w[0], w[1])).collect()
}

// ---------------------------------------------------------------------------------------
// exploding the file into primitives
// ---------------------------------------------------------------------------------------

/// A warning once.
fn push(warn: &mut Vec<String>, m: String) {
    if !warn.contains(&m) {
        warn.push(m);
    }
}

const CUT_TYPES: [&str; 7] = ["LINE", "ARC", "CIRCLE", "LWPOLYLINE", "POLYLINE", "ELLIPSE", "SPLINE"];

fn entity_prims(e: &Ent, warn: &mut Vec<String>) -> R<Vec<Prim>> {
    let t = e.typ.as_str();
    let mut flip = extrusion_flip(&e.codes) && matches!(t, "ARC" | "CIRCLE" | "LWPOLYLINE" | "POLYLINE" | "ELLIPSE" | "INSERT");
    let c = &e.codes;
    let prims = match t {
        "LINE" => vec![Prim::L((fnum(c, 10, 0.0), fnum(c, 20, 0.0)), (fnum(c, 11, 0.0), fnum(c, 21, 0.0)))],
        "CIRCLE" => {
            let r = fnum(c, 40, 0.0);
            if r > TINY { vec![Prim::C((fnum(c, 10, 0.0), fnum(c, 20, 0.0)), r)] } else { vec![] }
        }
        "ARC" => {
            let r = fnum(c, 40, 0.0);
            if r > TINY { vec![arc_prim((fnum(c, 10, 0.0), fnum(c, 20, 0.0)), r, fnum(c, 50, 0.0), fnum(c, 51, 0.0))] } else { vec![] }
        }
        "LWPOLYLINE" => lwpoly(e)?,
        "POLYLINE" => polyline(e, warn)?,
        "ELLIPSE" => {
            flip = false;
            vec![ellipse(e)]
        }
        "SPLINE" => spline(e, warn)?.unwrap_or_default(),
        _ => return Ok(Vec::new()),
    };
    if flip {
        let fx = Xf::lin(-1.0, 0.0, 0.0, 1.0);
        return Ok(prims.iter().map(|p| xf_prim(p, &fx)).collect());
    }
    Ok(prims)
}

struct Explode<'a> {
    blocks: &'a HashMap<String, (P2, Vec<Ent>)>,
    keep: Option<&'a HashSet<String>>,
    prims: Vec<(Prim, String)>,
    ignored: BTreeMap<String, usize>,
    nonsim: usize,
}

impl Explode<'_> {
    fn add(&mut self, es: &[Ent], xf: Option<&Xf>, parent_layer: Option<&str>, depth: usize, trail: &str, warn: &mut Vec<String>) -> R<()> {
        for e in es {
            if e.paper {
                continue;
            }
            let layer = match parent_layer {
                Some(p) if e.layer == "0" => p.to_string(),
                _ => e.layer.clone(),
            };
            if e.typ == "INSERT" {
                let name = fstr(&e.codes, 2, "");
                let q = |s: &str| py_repr(&Value::String(s.into()));
                if depth >= 1 {
                    return dxf(format!("block {} holds another block ({}) - blocks are exploded one level deep; explode the inner block in your CAD program and save again", q(trail), q(name)));
                }
                let cols = py_int(fnum(&e.codes, 70, 1.0))?;
                if cols > 1 || py_int(fnum(&e.codes, 71, 1.0))? > 1 {
                    let rows = py_int(fnum(&e.codes, 71, 1.0))?;
                    return dxf(format!("block {} is inserted as an array ({cols} x {rows}) - explode the array in your CAD program and save again", q(name)));
                }
                let Some((base, bents)) = self.blocks.get(name) else {
                    push(warn, format!("block {} is inserted but not defined - ignored", q(name)));
                    continue;
                };
                let mut sx = fnum(&e.codes, 41, 1.0);
                let sy = fnum(&e.codes, 42, 1.0);
                let mut rot = fnum(&e.codes, 50, 0.0).to_radians();
                let mut ins = (fnum(&e.codes, 10, 0.0), fnum(&e.codes, 20, 0.0));
                if extrusion_flip(&e.codes) {
                    // a mirrored insert: x flipped before the turn
                    ins = (-ins.0, ins.1);
                    sx = -sx;
                    rot = -rot;
                }
                let (cs, sn) = (rot.cos(), rot.sin());
                let mut m = Xf::lin(cs * sx, -sn * sy, sn * sx, cs * sy);
                let bp = m.pt(*base);
                m.tx = ins.0 - bp.0;
                m.ty = ins.1 - bp.1;
                if Xf::lin(m.a, m.b, m.c, m.d).similarity().is_none() {
                    self.nonsim += 1;
                }
                let inner = m.then(xf.unwrap_or(&Xf::lin(1.0, 0.0, 0.0, 1.0)));
                self.add(bents, Some(&inner), Some(&layer), depth + 1, name, warn)?;
                continue;
            }
            if !CUT_TYPES.contains(&e.typ.as_str()) {
                *self.ignored.entry(e.typ.clone()).or_default() += 1;
                continue;
            }
            if let Some(k) = self.keep
                && !k.contains(&layer.to_lowercase())
            {
                continue;
            }
            for pr in entity_prims(e, warn)? {
                let q = match xf {
                    Some(x) => xf_prim(&pr, x),
                    None => pr,
                };
                self.prims.push((q, layer.clone()));
            }
        }
        Ok(())
    }
}

fn scale_prim(pr: Prim, s: f64) -> Prim {
    if s == 1.0 {
        return pr;
    }
    let sc = |p: P2| (p.0 * s, p.1 * s);
    match pr {
        Prim::L(p, q) => Prim::L(sc(p), sc(q)),
        Prim::A(c, r, a0, a1) => Prim::A(sc(c), r * s, a0, a1),
        Prim::C(c, r) => Prim::C(sc(c), r * s),
        Prim::E(c, a, b, t0, t1) => Prim::E(sc(c), sc(a), sc(b), t0, t1),
        Prim::S(d, k, ctrl, w) => Prim::S(d, k, ctrl.into_iter().map(sc).collect(), w),
    }
}

/// Every primitive of the file in inches, each with its layer.
fn explode(secs: &HashMap<String, Codes>, units_f: f64, flat_tol: f64, keep: Option<&HashSet<String>>, warn: &mut Vec<String>) -> R<Vec<(Prim, String)>> {
    let mut blocks: HashMap<String, (P2, Vec<Ent>)> = HashMap::new();
    let recs = records(secs.get("BLOCKS").map_or(&[][..], |v| v));
    let mut i = 0;
    while i < recs.len() {
        let r = &recs[i];
        if r[0].1.to_uppercase() == "BLOCK" {
            let name = fstr(&r[1..], 2, "").to_string();
            let base = (fnum(&r[1..], 10, 0.0), fnum(&r[1..], 20, 0.0));
            let mut j = i + 1;
            let mut flat: Codes = Vec::new();
            while j < recs.len() && recs[j][0].1.to_uppercase() != "ENDBLK" {
                flat.extend(recs[j].iter().cloned());
                j += 1;
            }
            blocks.insert(name, (base, entities(&flat)?));
            i = j;
        }
        i += 1;
    }
    let ents = entities(secs.get("ENTITIES").map_or(&[][..], |v| v))?;
    if !secs.contains_key("ENTITIES") {
        return dxf("the DXF has no ENTITIES section - there is no drawing in it");
    }
    let mut ex = Explode { blocks: &blocks, keep, prims: Vec::new(), ignored: BTreeMap::new(), nonsim: 0 };
    ex.add(&ents, None, None, 0, "", warn)?;
    if ex.nonsim > 0 {
        push(warn, "a block was inserted with unequal X / Y scale - its curves were drawn as flattened lines".into());
    }
    if !ex.ignored.is_empty() {
        let words: Vec<String> = ex.ignored.iter().map(|(t, n)| format!("{n} {t}")).collect();
        push(warn, format!("ignored (not cut geometry): {}", words.join(", ")));
    }
    let mut out = Vec::new();
    for (pr, layer) in ex.prims {
        let pr = scale_prim(pr, units_f);
        if matches!(pr, Prim::E(..) | Prim::S(..)) {
            out.extend(flatten(&pr, flat_tol).into_iter().map(|l| (l, layer.clone())));
        } else {
            out.push((pr, layer));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// chaining
// ---------------------------------------------------------------------------------------

fn pt_on(c: P2, r: f64, deg: f64) -> P2 {
    let a = deg.to_radians();
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

/// The two ends of a line or an arc.
fn ends(pr: &Prim) -> (P2, P2) {
    match pr {
        Prim::L(a, b) => (*a, *b),
        Prim::A(c, r, a0, a1) => (pt_on(*c, *r, *a0), pt_on(*c, *r, *a1)),
        _ => unreachable!("only lines and arcs are chained"),
    }
}

fn prim_len(pr: &Prim) -> f64 {
    match pr {
        Prim::L(a, b) => py_hypot(b.0 - a.0, b.1 - a.1),
        Prim::A(_, r, a0, a1) => r * (a1 - a0).to_radians(),
        _ => 0.0,
    }
}

fn mid(pr: &Prim) -> P2 {
    match pr {
        Prim::L(a, b) => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        Prim::A(c, r, a0, a1) => pt_on(*c, *r, (a0 + a1) / 2.0),
        _ => unreachable!("only lines and arcs are chained"),
    }
}

/// Ends in a hash grid: who is within the tolerance of a point.
/// A piece's end: (piece, 0 = its start / 1 = its end).
type EndTag = (usize, u8);

struct Grid {
    tol: f64,
    cell: f64,
    g: HashMap<(i64, i64), Vec<(P2, EndTag)>>,
}

impl Grid {
    fn new(tol: f64) -> Self {
        let tol = tol.max(1e-9);
        Self { tol, cell: tol * 2.0, g: HashMap::new() }
    }
    fn k(&self, p: P2) -> (i64, i64) {
        ((p.0 / self.cell).floor() as i64, (p.1 / self.cell).floor() as i64)
    }
    fn add(&mut self, p: P2, tag: (usize, u8)) {
        let k = self.k(p);
        self.g.entry(k).or_default().push((p, tag));
    }
    fn remove(&mut self, p: P2, tag: (usize, u8)) {
        let k = self.k(p);
        if let Some(l) = self.g.get_mut(&k)
            && let Some(i) = l.iter().position(|(_, t)| *t == tag)
        {
            l.remove(i);
        }
    }
    fn near(&self, p: P2) -> Vec<(f64, (usize, u8))> {
        let r = self.tol;
        let (kx, ky) = self.k(p);
        let span = (r / self.cell).ceil() as i64;
        let mut out = Vec::new();
        for dx in -span..=span {
            for dy in -span..=span {
                for (q, t) in self.g.get(&(kx + dx, ky + dy)).into_iter().flatten() {
                    let d = py_hypot(q.0 - p.0, q.1 - p.1);
                    if d <= r {
                        out.push((d, *t));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        out
    }
}

/// A run of pieces end to end: (piece, walked backwards).
#[derive(Default)]
struct Chain {
    items: Vec<(usize, bool)>,
    layers: BTreeSet<String>,
}

fn oriented(segs: &[(Prim, String)], it: (usize, bool)) -> (P2, P2) {
    let (a, b) = ends(&segs[it.0].0);
    if it.1 { (b, a) } else { (a, b) }
}

fn lt(a: P2, b: P2) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
}

/// Python's `round()` of a float, as a key (minus zero is zero).
fn rk(x: f64) -> u64 {
    (x.round_ties_even() + 0.0).to_bits()
}

struct Chained {
    segs: Vec<(Prim, String)>,
    closed: Vec<Chain>,
    opens: Vec<Chain>,
    circles: Vec<(P2, f64)>,
    dup: usize,
}

fn chain_all(prims: Vec<(Prim, String)>, tol: f64) -> R<Chained> {
    let mut circles = Vec::new();
    let mut segs = Vec::new();
    for (pr, layer) in prims {
        match pr {
            Prim::C(c, r) => circles.push((c, r)),
            _ if prim_len(&pr) > 1e-7 => segs.push((pr, layer)),
            _ => {}
        }
    }
    // an exact duplicate (drawn twice) is one cut
    let t = tol.max(1e-6);
    let mut seen: HashSet<Vec<u64>> = HashSet::new();
    let mut uniq = Vec::new();
    let mut dup = 0;
    for (pr, layer) in segs {
        let (a, b) = ends(&pr);
        let (lo, hi) = (if lt(b, a) { b } else { a }, if lt(a, b) { b } else { a });
        let mut key = vec![u64::from(matches!(pr, Prim::A(..))), rk(lo.0 / t * 0.5), rk(lo.1 / t * 0.5), rk(hi.0 / t * 0.5), rk(hi.1 / t * 0.5), rk(prim_len(&pr) / t)];
        if matches!(pr, Prim::A(..)) {
            // two arcs on the same ends are one cut only when they bulge the same way
            let (mx, my) = mid(&pr);
            key.extend([rk(mx / t), rk(my / t)]);
        }
        if !seen.insert(key) {
            dup += 1;
            continue;
        }
        uniq.push((pr, layer));
    }
    let segs = uniq;
    let mut grid = Grid::new(tol);
    for (i, (pr, _)) in segs.iter().enumerate() {
        let (a, b) = ends(pr);
        grid.add(a, (i, 0));
        grid.add(b, (i, 1));
    }
    let mut used = vec![false; segs.len()];
    let (mut closed, mut opens) = (Vec::new(), Vec::new());
    let take = |i: usize, used: &mut Vec<bool>, grid: &mut Grid| {
        used[i] = true;
        let (a, b) = ends(&segs[i].0);
        grid.remove(a, (i, 0));
        grid.remove(b, (i, 1));
    };
    // grow at the end (or the start) until it stops; true if closed
    let extend = |ch: &mut Chain, from_end: bool, used: &mut Vec<bool>, grid: &mut Grid| -> R<bool> {
        loop {
            let pt = if from_end { oriented(&segs, *ch.items.last().unwrap()).1 } else { oriented(&segs, ch.items[0]).0 };
            let cands = grid.near(pt);
            if cands.is_empty() {
                return Ok(false);
            }
            if cands.len() > 1 {
                // two different ends within the tolerance of this corner: a branch
                return dxf(format!(
                    "outline branches at {:.3}, {:.3}: {} drawn pieces meet at one corner - delete the extra lines (or the duplicate outline) there",
                    pt.0,
                    pt.1,
                    cands.len() + 1
                ));
            }
            let (j, e) = cands[0].1;
            take(j, used, grid);
            ch.layers.insert(segs[j].1.clone());
            if from_end {
                ch.items.push((j, e == 1));
            } else {
                ch.items.insert(0, (j, e == 0));
            }
            let s0 = oriented(&segs, ch.items[0]).0;
            let e1 = oriented(&segs, *ch.items.last().unwrap()).1;
            if ch.items.len() > 1 && py_hypot(s0.0 - e1.0, s0.1 - e1.1) <= tol {
                return Ok(true);
            }
        }
    };
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        take(i, &mut used, &mut grid);
        let mut ch = Chain::default();
        ch.items.push((i, false));
        ch.layers.insert(segs[i].1.clone());
        let (s0, e0) = ends(&segs[i].0);
        if let Prim::A(c, r, ..) = segs[i].0
            && py_hypot(s0.0 - e0.0, s0.1 - e0.1) <= tol
        {
            circles.push((c, r));
            continue;
        }
        if extend(&mut ch, true, &mut used, &mut grid)? || extend(&mut ch, false, &mut used, &mut grid)? {
            closed.push(ch);
        } else {
            opens.push(ch);
        }
    }
    Ok(Chained { segs, closed, opens, circles, dup })
}

/// One sentence per open run: the nearest free end it could be joined to.
fn gap_messages(segs: &[(Prim, String)], opens: &[Chain]) -> Vec<String> {
    let mut ends: Vec<(P2, usize, u8)> = Vec::new();
    for (ci, ch) in opens.iter().enumerate() {
        ends.push((oriented(segs, ch.items[0]).0, ci, 0));
        ends.push((oriented(segs, *ch.items.last().unwrap()).1, ci, 1));
    }
    let mut msgs: Vec<(f64, String)> = Vec::new();
    let mut seen = HashSet::new();
    for &(p, ci, w) in &ends {
        let mut best: Option<(f64, P2, usize, u8)> = None;
        for &(q, cj, v) in &ends {
            if (cj, v) == (ci, w) {
                continue;
            }
            let d = py_hypot(q.0 - p.0, q.1 - p.1);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, q, cj, v));
            }
        }
        let Some((d, q, cj, v)) = best else { continue };
        let key = if (ci, w) <= (cj, v) { ((ci, w), (cj, v)) } else { ((cj, v), (ci, w)) };
        if !seen.insert(key) {
            continue;
        }
        let layers: BTreeSet<&String> = opens[ci].layers.iter().chain(&opens[cj].layers).collect();
        let layers: Vec<&str> = layers.into_iter().map(String::as_str).collect();
        msgs.push((
            d,
            format!(
                "open outline: gap of {d:.3}in at {:.3}, {:.3} (drawing inches from the origin; layer {}) - close it in your CAD program, or raise the join tolerance (Standards > cam.dxf_join_tol) if the gap is only drawing slop",
                (p.0 + q.0) / 2.0,
                (p.1 + q.1) / 2.0,
                layers.join(", ")
            ),
        ));
    }
    msgs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.1.cmp(&b.1)));
    msgs.into_iter().map(|(_, m)| m).collect()
}

// ---------------------------------------------------------------------------------------
// loops and parts
// ---------------------------------------------------------------------------------------

fn loop_path(segs: &[(Prim, String)], items: &[(usize, bool)]) -> Path {
    let its: Vec<(dxf_part::Prim, bool)> = items
        .iter()
        .map(|&(i, rev)| {
            let p = match segs[i].0 {
                Prim::L(a, b) => dxf_part::Prim::L(a, b),
                Prim::A(c, r, a0, a1) => dxf_part::Prim::A(c, r, a0, a1),
                _ => unreachable!("only lines and arcs are chained"),
            };
            (p, rev)
        })
        .collect();
    dxf_part::loop_path(&its)
}

fn poly_area(pts: &[P2]) -> f64 {
    let n = pts.len();
    let mut s = 0.0;
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (pts[i], pts[(i + 1) % n]);
        s += x0 * y1 - x1 * y0;
    }
    s / 2.0
}

/// Python's `round(float(v) + 0.0, 6)`.
fn r6(v: f64) -> f64 {
    py_round(v + 0.0, 6)
}

/// A closed path as the plain lists the job file carries.
pub fn path_to_segments(path: &Path) -> Value {
    let out: Vec<Value> = path
        .entities
        .iter()
        .map(|e| match e {
            Entity::Line(l) => json!(["L", r6(l.a.x), r6(l.a.y), r6(l.b.x), r6(l.b.y)]),
            Entity::Arc(a) if (a.sweep_deg().abs() - 360.0).abs() < 1e-9 && path.entities.len() == 1 => json!(["C", r6(a.center.x), r6(a.center.y), r6(a.radius)]),
            Entity::Arc(a) => json!(["A", r6(a.center.x), r6(a.center.y), r6(a.radius), py_round(a.start_deg, 6), py_round(a.end_deg, 6)]),
        })
        .collect();
    Value::Array(out)
}

fn orient_ccw(p: Path) -> Path {
    crate::patterns::cutouts::orient_ccw(p)
}

fn poly_json(pts: &[P2]) -> Value {
    Value::Array(pts.iter().map(|&(x, y)| json!([py_round(x, 4), py_round(y, 4)])).collect())
}

fn part_dict(outline: &Path, holes: &[Path], ox: f64, oy: f64) -> Value {
    let outline = orient_cw(outline.moved(-ox, -oy));
    let holes: Vec<Path> = holes.iter().map(|h| orient_ccw(h.moved(-ox, -oy))).collect();
    let [x0, y0, x1, y1] = path_bbox(&outline);
    let area = path_area(&outline).abs() - py_sum(holes.iter().map(|h| path_area(h).abs()));
    json!({
        "outline": path_to_segments(&outline),
        "holes": holes.iter().map(path_to_segments).collect::<Vec<_>>(),
        "size": [py_round(x1 - x0, 6), py_round(y1 - y0, 6)],
        "area": py_round(area, 6),
        "outline_poly": poly_json(&path_points(&outline, 0.005)),
        "holes_poly": holes.iter().map(|h| poly_json(&path_points(h, 0.005))).collect::<Vec<_>>(),
        "warnings": [],
    })
}

// ---------------------------------------------------------------------------------------
// units and layers
// ---------------------------------------------------------------------------------------

const INSUNITS: [(i64, &str, f64); 5] = [(1, "in", 1.0), (2, "ft", 12.0), (4, "mm", 1.0 / 25.4), (5, "cm", 10.0 / 25.4), (6, "m", 1000.0 / 25.4)];

fn unit_word(u: &str) -> Option<f64> {
    Some(match u {
        "in" | "inch" | "inches" | "\"" => 1.0,
        "ft" | "feet" | "foot" | "'" => 12.0,
        "mm" => 1.0 / 25.4,
        "cm" => 10.0 / 25.4,
        "m" => 1000.0 / 25.4,
        _ => return None,
    })
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// (inches per drawing unit, how it was decided).
fn units_factor(units: &Value, header_units: i64) -> R<(f64, String)> {
    let u = if truthy(units) { py_strip(&py_str(units)).to_lowercase() } else { "auto".into() };
    if u.is_empty() || u == "auto" {
        if let Some((_, w, f)) = INSUNITS.iter().find(|(k, ..)| *k == header_units) {
            return Ok((*f, format!("the file says {w} ($INSUNITS {header_units})")));
        }
        if header_units != 0 {
            return dxf(format!("the file's drawing units ($INSUNITS {header_units}) are not a length a part is drawn in - choose the units: in, mm or ft"));
        }
        return Ok((1.0, "the file carries no units - read as inches (choose the units if not)".into()));
    }
    match unit_word(&u) {
        Some(f) => Ok((f, format!("chosen: {u}"))),
        None => dxf(format!("units {} are not known - choose in, mm or ft", py_repr(units))),
    }
}

/// The layer names a reader takes as marks, never cut (upper case).
const NON_CUT_ALIASES: [&str; 27] = [
    "BEND_UP", "BEND_DOWN", "BEND_EXTENTS", "BEND", "BENDS", "BENDLINES", "BEND_LINES", "FOLD", "FOLDS", "FOLD_LINES", "ETCH", "ETCHING", "SCRIBE", "MARK", "MARKING", "MARKS", "TEXT", "TEXTS", "LABEL",
    "LABELS", "DIM", "DIMS", "DIMENSIONS", "DEFPOINTS", "CENTER", "CENTERLINE", "CENTERLINES",
];

/// Is a layer a mark (fold, bend extents, etch, text), never cut?
pub fn is_non_cut(name: &str) -> bool {
    let n = py_strip(name).to_uppercase();
    NON_CUT_ALIASES.contains(&n.as_str()) || ["BEND_", "ETCH_", "TEXT_"].iter().any(|p| n.starts_with(p))
}

/// The layers a request picks, as Python's `{str(x).lower() for x in layers}`.
fn picked_layers(layers: &Value) -> R<HashSet<String>> {
    let names: Vec<String> = match layers {
        Value::Array(a) => a.iter().map(py_str).collect(),
        Value::String(s) => s.chars().map(String::from).collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        Value::Bool(_) => return Err(DxfFail::Request("'bool' object is not iterable".into())),
        Value::Number(n) => return Err(DxfFail::Request(format!("'{}' object is not iterable", if n.is_f64() { "float" } else { "int" }))),
        Value::Null => Vec::new(),
    };
    Ok(names.into_iter().map(|n| n.to_lowercase()).collect())
}

// ---------------------------------------------------------------------------------------
// the parse
// ---------------------------------------------------------------------------------------

/// What a parse is asked: the units (`auto` or a word), the two tolerances (as the
/// standards hold them: a number, or text Python's `float()` reads), the layers to cut
/// (`null` = every cut layer).
#[derive(Debug, Clone)]
pub struct DxfOpts {
    pub units: Value,
    pub flatten_tol: Value,
    pub join_tol: Value,
    pub layers: Value,
}

impl Default for DxfOpts {
    fn default() -> Self {
        Self { units: json!("auto"), flatten_tol: json!(DEFAULT_FLATTEN_TOL), join_tol: json!(DEFAULT_JOIN_TOL), layers: Value::Null }
    }
}

/// The answer of a refused file: no parts, the reason in `errors`.
pub fn refused(m: String) -> Map<String, Value> {
    let mut res = Map::new();
    res.insert("parts".into(), json!([]));
    res.insert("errors".into(), json!([m]));
    res.insert("warnings".into(), json!([]));
    res.insert("units".into(), Value::Null);
    res.insert("units_note".into(), json!(""));
    res.insert("layers".into(), json!({}));
    res
}

fn tol_of(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => py_float(s),
        _ => None,
    }
}

/// Read an ASCII DXF's text: `{parts, errors, warnings, units, units_note, layers, ...}`.
/// Each part is `{outline, holes, size, area, outline_poly, holes_poly, warnings}` in
/// inches with the outline's lower-left corner at 0, 0. A DXF this reader refuses is
/// `parts == []` and the reasons in `errors`; `Err` is a request that cannot be read (or
/// a tolerance that is not a positive number - `DxfFail::Dxf`).
pub fn parse_dxf(text: &str, opts: &DxfOpts) -> R<Map<String, Value>> {
    let (flatten_tol, join_tol) = match (tol_of(&opts.flatten_tol), tol_of(&opts.join_tol)) {
        (Some(f), Some(j)) if f > 0.0 && j > 0.0 => (f, j),
        _ => return dxf("the DXF flatten and join tolerances must be positive numbers (Standards > cam.dxf_flatten_tol, cam.dxf_join_tol)"),
    };
    let mut res = refused(String::new());
    res.insert("errors".into(), json!([]));
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let out = parse_into(text, opts, flatten_tol, join_tol, &mut res, &mut warnings, &mut errors);
    res.insert("errors".into(), json!(errors));
    res.insert("warnings".into(), json!(warnings));
    out.map(|_| res)
}

fn parse_into(text: &str, opts: &DxfOpts, flatten_tol: f64, join_tol: f64, res: &mut Map<String, Value>, warnings: &mut Vec<String>, errors: &mut Vec<String>) -> R<()> {
    let prims = match read_prims(text, opts, flatten_tol, res, warnings) {
        Ok(p) => p,
        Err(DxfFail::Dxf(m)) => {
            errors.push(m);
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    if prims.is_empty() {
        errors.push(format!("no lines, arcs, circles or polylines were found to cut{}", if truthy(&opts.layers) { " on those layers" } else { "" }));
        return Ok(());
    }
    let ch = match chain_all(prims, join_tol) {
        Ok(c) => c,
        Err(DxfFail::Dxf(m)) => {
            errors.push(m);
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    if ch.dup > 0 {
        push(warnings, format!("{} duplicate line(s) drawn twice were read once", ch.dup));
    }
    if !ch.opens.is_empty() {
        errors.extend(gap_messages(&ch.segs, &ch.opens));
        return Ok(());
    }
    let mut loops: Vec<Path> = ch.closed.iter().map(|c| loop_path(&ch.segs, &c.items)).collect();
    loops.extend(ch.circles.iter().map(|&(c, r)| circle(c, r)));
    if loops.is_empty() {
        errors.push("no closed outline was found".into());
        return Ok(());
    }
    let polys: Vec<Vec<P2>> = loops.iter().map(|p| path_points(p, flatten_tol)).collect();
    let areas: Vec<f64> = polys.iter().map(|p| poly_area(p).abs()).collect();
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by(|&a, &b| areas[b].partial_cmp(&areas[a]).unwrap_or(std::cmp::Ordering::Equal));
    // containment: j holds i when every sample point of i is inside j
    let n = loops.len();
    let mut parent: Vec<Option<usize>> = vec![None; n];
    let mut depth = vec![0usize; n];
    for ii in 0..n {
        let i = order[ii];
        let mut cands = Vec::new();
        for &j in &order[..ii] {
            if let Some(hit) = polys_cross(&polys[i], &polys[j]) {
                errors.push(format!("two outlines cross each other near {:.3}, {:.3} - a hole cannot run through the edge of its part; fix the drawing there", hit.0, hit.1));
                return Ok(());
            }
            let step = 1.max(polys[i].len() / 24);
            if polys[i].iter().step_by(step).all(|&p| inside(p, &polys[j])) {
                cands.push(j);
            }
        }
        if let Some(&p) = cands.iter().min_by(|&&a, &&b| areas[a].partial_cmp(&areas[b]).unwrap_or(std::cmp::Ordering::Equal)) {
            parent[i] = Some(p);
            depth[i] = depth[p] + 1;
        }
    }
    let mut parts = Vec::new();
    for &i in &order {
        if depth[i].is_multiple_of(2) {
            let holes: Vec<Path> = order.iter().filter(|&&k| parent[k] == Some(i) && !depth[k].is_multiple_of(2)).map(|&k| loops[k].clone()).collect();
            let [x0, y0, ..] = path_bbox(&loops[i]);
            parts.push(part_dict(&loops[i], &holes, x0, y0));
        }
    }
    let np = parts.len();
    res.insert("parts".into(), Value::Array(parts));
    if np > 1 {
        push(warnings, format!("the file holds {np} separate parts - each is its own part"));
    }
    Ok(())
}

/// The file read as far as its primitives in inches (the units and layer census filled
/// in on the way).
fn read_prims(text: &str, opts: &DxfOpts, flatten_tol: f64, res: &mut Map<String, Value>, warnings: &mut Vec<String>) -> R<Vec<(Prim, String)>> {
    let pairs = pairs(text)?;
    let secs = sections(&pairs);
    let mut hu = 0i64;
    if let Some(hdr) = secs.get("HEADER") {
        for (i, (c, v)) in hdr.iter().enumerate() {
            if *c == 9 && v == "$INSUNITS" && i + 1 < hdr.len() {
                hu = match py_float(&hdr[i + 1].1) {
                    Some(f) if f.is_infinite() => return Err(DxfFail::Server("OverflowError: cannot convert float infinity to integer".into())),
                    Some(f) if !f.is_nan() => f.trunc() as i64,
                    _ => 0,
                };
            }
        }
    }
    let (factor, note) = units_factor(&opts.units, hu)?;
    let word = if factor == 1.0 {
        "in"
    } else if factor == 12.0 {
        "ft"
    } else if (factor - 1.0 / 25.4).abs() < 1e-12 {
        "mm"
    } else if (factor - 10.0 / 25.4).abs() < 1e-12 {
        "cm"
    } else {
        "m"
    };
    res.insert("units".into(), json!(word));
    res.insert("units_note".into(), json!(note));
    // what the file's own units would be, so the page can offer them again after a pick
    res.insert("units_auto_in".into(), units_factor(&json!("auto"), hu).map_or(Value::Null, |(f, _)| json!(f)));
    if note.contains("assumed") || note.contains("no units") {
        push(warnings, "the file carries no units - read as inches; if the part came out the wrong size choose mm or ft".into());
    }
    let mut keep: Option<HashSet<String>> = if truthy(&opts.layers) { Some(picked_layers(&opts.layers)?) } else { None };
    // the layer census (for a layer pick) off the unfiltered pass
    let allp = explode(&secs, factor, flatten_tol, None, &mut Vec::new())?;
    let mut lay: Map<String, Value> = Map::new();
    for (_, l) in &allp {
        let n = lay.get(l).and_then(Value::as_u64).unwrap_or(0) + 1;
        lay.insert(l.clone(), json!(n));
    }
    res.insert("layers".into(), Value::Object(lay.clone()));
    if keep.is_none() {
        // with no layer picked, a bend / etch / text layer is a mark, not a cut - set aside
        // with a warning (only when something else is left to cut)
        let mut marks: Vec<&String> = lay.keys().filter(|l| is_non_cut(l)).collect();
        marks.sort();
        if !marks.is_empty() && lay.keys().any(|l| !is_non_cut(l)) {
            keep = Some(lay.keys().filter(|l| !is_non_cut(l)).map(|l| l.to_lowercase()).collect());
            res.insert("layers_skipped".into(), json!(marks));
            let names: Vec<&str> = marks.iter().map(|s| s.as_str()).collect();
            push(
                warnings,
                format!("lines on the {} layer{} are bend / etch / text marks and were not cut (pick the layers to cut them anyway)", names.join(", "), if names.len() > 1 { "s" } else { "" }),
            );
        }
    }
    match &keep {
        Some(k) if !k.is_empty() => explode(&secs, factor, flatten_tol, Some(k), warnings),
        Some(_) => Ok(allp),
        None => {
            // the warnings of the unfiltered pass
            explode(&secs, factor, flatten_tol, None, warnings)?;
            Ok(allp)
        }
    }
}

/// Read a DXF file's bytes (see `parse_dxf`).
pub fn parse_dxf_bytes(data: &[u8], opts: &DxfOpts) -> R<Map<String, Value>> {
    match decode_dxf_bytes(data) {
        Ok(text) => parse_dxf(&text, opts),
        Err(DxfFail::Dxf(m)) => Ok(refused(m)),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_file_and_a_file_with_no_sections_are_refused_by_name() {
        assert_eq!(decode_dxf_bytes(b"AC1027xyz"), Err(DxfFail::Dxf(DRAWING.into())));
        assert_eq!(decode_dxf_bytes(b"AC1.50"), Err(DxfFail::Dxf(DRAWING.into())));
        assert_eq!(pairs("0\nLINE\n"), Err(DxfFail::Dxf("this is not a DXF file (no SECTION found)".into())));
        // a look-alike of the binary mark is read as text
        assert!(!binary_mark(b"Somename Binary DXF\r\n"));
    }

    #[test]
    fn the_old_code_page_is_read_when_the_bytes_are_not_utf8() {
        assert_eq!(decode_dxf_bytes(b"\x80a\xe9\x81").unwrap(), "\u{20ac}a\u{e9}\u{fffd}");
        assert_eq!(decode_dxf_bytes(b"\xef\xbb\xbfab").unwrap(), "ab");
    }

    #[test]
    fn mark_layers_follow_the_layer_convention() {
        assert!(is_non_cut(" bend "));
        assert!(is_non_cut("Etch_2"));
        assert!(!is_non_cut("CUT"));
        assert!(!is_non_cut("OUTER_PROFILES"));
    }
}
