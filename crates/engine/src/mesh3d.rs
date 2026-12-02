//! The 3D picture of one fitting (`POST /api/mesh`): a triangle mesh in inches, built
//! from the same construction the pattern engine develops, so the page shows what will
//! be cut. Each triangle carries its own three vertices, a right-hand outward normal and
//! the name of the piece it belongs to. `kind` is "true" when the solid is the fitting's
//! own construction, "proxy" (a sized box) when the type has none or its builder fails.

use crate::geometry::py_hypot;
use crate::job::Item;
use crate::patterns::gap2::rect_transitions::py_float;
use crate::patterns::sections::Section;
use crate::standards::{Standards, truthy};
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

pub type V3 = (f64, f64, f64);

pub const KIND_TRUE: &str = "true";
pub const KIND_PROXY: &str = "proxy";

/// A fitting's triangle mesh.
#[derive(Debug, Clone)]
pub struct Mesh3D {
    pub typ: String,
    pub kind: &'static str,
    pub vertices: Vec<V3>,
    pub faces: Vec<[usize; 3]>,
    pub normals: Vec<V3>,
    pub pieces: Vec<String>,
    pub meta: Map<String, Value>,
}

impl Mesh3D {
    /// The answer the page reads: type, kind, vertices, faces, normals, pieces, meta and
    /// the warnings when there are any.
    pub fn to_json(&self) -> Value {
        let v3 = |v: &V3| json!([v.0, v.1, v.2]);
        let mut body = Map::new();
        body.insert("type".into(), json!(self.typ));
        body.insert("kind".into(), json!(self.kind));
        body.insert("vertices".into(), Value::Array(self.vertices.iter().map(v3).collect()));
        body.insert("faces".into(), Value::Array(self.faces.iter().map(|f| json!(f)).collect()));
        body.insert("normals".into(), Value::Array(self.normals.iter().map(v3).collect()));
        body.insert("pieces".into(), json!(self.pieces));
        body.insert("meta".into(), Value::Object(self.meta.clone()));
        if let Some(w) = self.meta.get("warnings").filter(|w| truthy(Some(w))) {
            body.insert("warnings".into(), w.clone());
        }
        Value::Object(body)
    }
}

/// A float meta value.
pub(crate) fn f(x: f64) -> Value {
    json!(x)
}

/// A pair as the Python writes a tuple.
pub(crate) fn f2(a: f64, b: f64) -> Value {
    json!([a, b])
}

/// The tiny mesh builder.
#[derive(Default)]
pub(crate) struct B {
    pub v: Vec<V3>,
    pub f: Vec<[usize; 3]>,
    pub n: Vec<V3>,
    pub p: Vec<String>,
}

impl B {
    pub fn add_tri(&mut self, a: V3, b: V3, c: V3, piece: &str) {
        let i = self.v.len();
        self.v.extend([a, b, c]);
        let e1 = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
        let e2 = (c.0 - a.0, c.1 - a.1, c.2 - a.2);
        let nx = e1.1 * e2.2 - e1.2 * e2.1;
        let ny = e1.2 * e2.0 - e1.0 * e2.2;
        let nz = e1.0 * e2.1 - e1.1 * e2.0;
        let mut ln = (nx * nx + ny * ny + nz * nz).sqrt();
        if ln == 0.0 {
            ln = 1.0;
        }
        self.f.push([i, i + 1, i + 2]);
        self.n.push((nx / ln, ny / ln, nz / ln));
        self.p.push(piece.to_string());
    }

    pub fn add_quad(&mut self, a: V3, b: V3, c: V3, d: V3, piece: &str) {
        self.add_tri(a, b, c, piece);
        self.add_tri(a, c, d, piece);
    }

    /// The mesh, its meta in the order given then the counts and piece names.
    pub fn mesh(self, typ: &str, kind: &'static str, meta: Vec<(&str, Value)>) -> Mesh3D {
        let mut m: Map<String, Value> = meta.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        m.entry("n_vertices").or_insert(json!(self.v.len()));
        m.entry("n_faces").or_insert(json!(self.f.len()));
        let mut names: Vec<String> = self.p.clone();
        names.sort();
        names.dedup();
        m.entry("piece_names").or_insert(json!(names));
        Mesh3D { typ: typ.into(), kind, vertices: self.v, faces: self.f, normals: self.n, pieces: self.p, meta: m }
    }
}

// ---------------------------------------------------------------------------------------
// reading the item as the Python does
// ---------------------------------------------------------------------------------------

/// Why a builder failed, as the Python names its error ("Type: words").
pub(crate) type Res<T> = Result<T, String>;

pub(crate) fn fit(item: &Item) -> Map<String, Value> {
    match item.get("fit_params") {
        Some(Value::Object(o)) => o.clone(),
        _ => Map::new(),
    }
}

fn given(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| !matches!(v, Value::Null) && *v != &json!(""))
}

/// The first of `keys` with a number on the item or its fit_params, else `default`.
pub(crate) fn fnum(item: &Item, keys: &[&str], default: f64) -> f64 {
    let fp = fit(item);
    for k in keys {
        if let Some(v) = given(item.get(*k)) {
            match py_float(v) {
                Some(x) => return x,
                None => continue,
            }
        }
        if let Some(v) = given(fp.get(*k))
            && let Some(x) = py_float(v)
        {
            return x;
        }
    }
    default
}

/// Python's `float(v)` of a value, or its error.
pub(crate) fn pyf(v: &Value) -> Res<f64> {
    py_float(v).ok_or_else(|| match v {
        Value::String(s) => format!("ValueError: could not convert string to float: {}", crate::patterns::face_split::py_repr(&Value::String(s.clone()))),
        Value::Null => "TypeError: float() argument must be a string or a real number, not 'NoneType'".into(),
        Value::Array(_) => "TypeError: float() argument must be a string or a real number, not 'list'".into(),
        _ => "TypeError: float() argument must be a string or a real number, not 'dict'".into(),
    })
}

/// `float(v or d)`.
pub(crate) fn or_f(v: Option<&Value>, d: f64) -> Res<f64> {
    match v {
        Some(x) if truthy(Some(x)) => pyf(x),
        _ => Ok(d),
    }
}

/// `str(v or d)`.
pub(crate) fn or_s(v: Option<&Value>, d: &str) -> String {
    match v {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(x) if truthy(Some(x)) => crate::patterns::face_split::py_repr(x),
        _ => d.to_string(),
    }
}

/// The first given value (a typed 0 kept), as a float.
fn given_f(vals: &[Option<&Value>], d: f64) -> Res<f64> {
    for v in vals {
        if let Some(x) = given(*v) {
            return pyf(x);
        }
    }
    Ok(d)
}

/// The item's gauge as the Python's `str(item.get("gauge", d))` reads it.
fn gauge_word(item: &Item, d: &str) -> String {
    match item.get("gauge") {
        None => d.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => crate::patterns::face_split::py_repr(v),
    }
}

fn thickness(std: &Standards, item: &Item, d: &str, fallback: f64) -> f64 {
    std.thickness(&gauge_word(item, d), None).unwrap_or(fallback)
}

fn dia(item: &Item, d: f64) -> f64 {
    fnum(item, &["diameter", "dia"], d)
}

// ---------------------------------------------------------------------------------------
// boxes, discs, cylinders
// ---------------------------------------------------------------------------------------

/// The last-resort box sized from the item's own fields.
pub fn proxy_box(typ: &str, w: f64, d: f64, length: f64, reason: &str) -> Mesh3D {
    let or1 = |x: f64| if x.abs() == 0.0 { 1.0 } else { x.abs() };
    let (w, d, length) = (or1(w), or1(d), or1(length));
    let (hw, hh, hl) = (w / 2.0, d / 2.0, length / 2.0);
    let a = [(-hw, -hh, -hl), (hw, -hh, -hl), (hw, hh, -hl), (-hw, hh, -hl)];
    let b = [(-hw, -hh, hl), (hw, -hh, hl), (hw, hh, hl), (-hw, hh, hl)];
    let mut bld = B::default();
    bld.add_quad(a[0], a[1], b[1], b[0], "PROXY");
    bld.add_quad(a[1], a[2], b[2], b[1], "PROXY");
    bld.add_quad(a[2], a[3], b[3], b[2], "PROXY");
    bld.add_quad(a[3], a[0], b[0], b[3], "PROXY");
    bld.mesh(typ, KIND_PROXY, vec![("proxy_reason", json!(reason)), ("opening_a", f2(w, d)), ("opening_b", f2(w, d)), ("length", f(length))])
}

/// An axis-aligned box from its least corner, every face but `skip`.
pub(crate) fn rect_box(bld: &mut B, o: V3, s: V3, piece: &str, skip: Option<&str>) {
    let (x, y, z) = o;
    let (sx, sy, sz) = s;
    let p = [(x, y, z), (x + sx, y, z), (x + sx, y + sy, z), (x, y + sy, z), (x, y, z + sz), (x + sx, y, z + sz), (x + sx, y + sy, z + sz), (x, y + sy, z + sz)];
    let faces = [
        ("BTM", [p[0], p[1], p[5], p[4]]),
        ("TOP", [p[3], p[7], p[6], p[2]]),
        ("LFT", [p[0], p[4], p[7], p[3]]),
        ("RGT", [p[1], p[2], p[6], p[5]]),
        ("A", [p[0], p[3], p[2], p[1]]),
        ("B", [p[4], p[5], p[6], p[7]]),
    ];
    for (name, q) in faces {
        if skip == Some(name) {
            continue;
        }
        bld.add_quad(q[0], q[1], q[2], q[3], piece);
    }
}

pub(crate) fn add_cylinder(bld: &mut B, radius: f64, z0: f64, z1: f64, piece: &str, n: usize) {
    for i in 0..n {
        let t0 = 2.0 * PI * i as f64 / n as f64;
        let t1 = 2.0 * PI * (i + 1) as f64 / n as f64;
        let (c0, s0, c1, s1) = (t0.cos(), t0.sin(), t1.cos(), t1.sin());
        bld.add_quad((radius * c0, radius * s0, z0), (radius * c1, radius * s1, z0), (radius * c1, radius * s1, z1), (radius * c0, radius * s0, z1), piece);
    }
}

fn add_disc(bld: &mut B, radius: f64, z: f64, piece: &str, outward: f64) {
    let n = 32;
    let ctr = (0.0, 0.0, z);
    for i in 0..n {
        let t0 = 2.0 * PI * i as f64 / n as f64;
        let t1 = 2.0 * PI * (i + 1) as f64 / n as f64;
        let a = (radius * t0.cos(), radius * t0.sin(), z);
        let b = (radius * t1.cos(), radius * t1.sin(), z);
        if outward >= 0.0 {
            bld.add_tri(ctr, a, b, piece);
        } else {
            bld.add_tri(ctr, b, a, piece);
        }
    }
}

// ---------------------------------------------------------------------------------------
// the rectangular frustum (four-panel transition) and the boot
// ---------------------------------------------------------------------------------------

const PERIMETER: [&str; 4] = ["BTM", "RGT", "TOP", "LFT"];

fn face_corners(name: &str) -> (usize, usize) {
    match name {
        "BTM" => (0, 1),
        "RGT" => (1, 2),
        "TOP" => (3, 2),
        _ => (0, 3),
    }
}

fn frustum_corners(w1: f64, d1: f64, w2: f64, d2: f64, ox: f64, oy: f64, length: f64) -> ([V3; 4], [V3; 4]) {
    (
        [(-w1 / 2.0, -d1 / 2.0, 0.0), (w1 / 2.0, -d1 / 2.0, 0.0), (w1 / 2.0, d1 / 2.0, 0.0), (-w1 / 2.0, d1 / 2.0, 0.0)],
        [(ox - w2 / 2.0, oy - d2 / 2.0, length), (ox + w2 / 2.0, oy - d2 / 2.0, length), (ox + w2 / 2.0, oy + d2 / 2.0, length), (ox - w2 / 2.0, oy + d2 / 2.0, length)],
    )
}

fn add_frustum_face(bld: &mut B, a: &[V3; 4], b: &[V3; 4], name: &str) {
    let (i0, i1) = face_corners(name);
    if matches!(name, "BTM" | "RGT") {
        bld.add_quad(a[i0], a[i1], b[i1], b[i0], name);
    } else {
        bld.add_quad(a[i1], a[i0], b[i0], b[i1], name);
    }
}

struct BootDims {
    w1: f64,
    d1: f64,
    w2: f64,
    d2: f64,
    ox: f64,
    oy: f64,
    length: f64,
    open_face: String,
}

fn boot_dims(item: &Item) -> Res<BootDims> {
    let w1 = fnum(item, &["width"], 8.0);
    let d1 = fnum(item, &["depth"], 8.0);
    let w2 = fnum(item, &["width2"], w1);
    let w2 = if w2 == 0.0 { w1 } else { w2 };
    let d2 = fnum(item, &["depth2"], d1);
    let d2 = if d2 == 0.0 { d1 } else { d2 };
    let ox = fnum(item, &["offset_x"], 0.0);
    let length = fnum(item, &["length"], 12.0);
    let mut open_face = or_s(item.get("u_open_face"), "TOP");
    if !PERIMETER.contains(&open_face.as_str()) {
        open_face = "TOP".into();
    }
    let con = or_s(item.get("piece_construction"), "").trim().to_string();
    let oy = if item.get("type").and_then(Value::as_str) == Some("boot_rect") || matches!(con.as_str(), "two_piece_u" | "two_piece_u_scoop") {
        (d2 - d1) / 2.0
    } else {
        match given(item.get("offset_y")) {
            None => 0.0,
            Some(v) => pyf(v)?,
        }
    };
    Ok(BootDims { w1, d1, w2, d2, ox, oy, length, open_face })
}

fn wants_scoop(item: &Item, w1: f64, d1: f64, w2: f64, d2: f64) -> bool {
    let con = or_s(item.get("piece_construction"), "").trim().to_string();
    if con == "two_piece_u_scoop" {
        return true;
    }
    if matches!(con.as_str(), "two_piece_u" | "four_piece" | "wrap_breaks" | "panels_cheeks") {
        return false;
    }
    if item.get("type").and_then(Value::as_str) == Some("boot_rect") || item.get("fitting_id").and_then(Value::as_str) == Some("offset_boot_rect") {
        return (d1 - d2).abs() > 1e-6 || (w1 - w2).abs() > 1e-6;
    }
    false
}

fn boot_straight(item: &Item) -> f64 {
    let fp = fit(item);
    for raw in [fp.get("straight"), item.get("straight")] {
        let Some(v) = given(raw) else { continue };
        return py_float(v).map_or(0.0, |x| x.max(0.0));
    }
    0.0
}

fn add_scoop(bld: &mut B, a: &[V3; 4], b: &[V3; 4], open_face: &str, length: f64, upstand: f64) {
    let (i0, i1) = face_corners(open_face);
    let (a0, a1, b0, b1) = (a[i0], a[i1], b[i0], b[i1]);
    let rise = (length - upstand).max(1e-6);
    let t = rise / length;
    let (mut k0, mut k1) = ((a0.0 + (b0.0 - a0.0) * t, b0.1, rise), (a1.0 + (b1.0 - a1.0) * t, b1.1, rise));
    if matches!(open_face, "LFT" | "RGT") {
        k0 = (b0.0, a0.1 + (b0.1 - a0.1) * t, rise);
        k1 = (b1.0, a1.1 + (b1.1 - a1.1) * t, rise);
    }
    if matches!(open_face, "TOP" | "LFT") {
        bld.add_quad(a1, a0, k0, k1, "SCOOP");
        bld.add_quad(k1, k0, b0, b1, "SCOOP");
    } else {
        bld.add_quad(a0, a1, k1, k0, "SCOOP");
        bld.add_quad(k0, k1, b1, b0, "SCOOP");
    }
}

fn mesh_boot_or_transition(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let BootDims { w1, d1, w2, d2, ox, oy, length, open_face } = boot_dims(item)?;
    let (a, bc) = frustum_corners(w1, d1, w2, d2, ox, oy, length);
    let tapered = (d1 - d2).abs() > 1e-6 || (w1 - w2).abs() > 1e-6;
    let want_scoop = wants_scoop(item, w1, d1, w2, d2) && tapered;
    let con = or_s(item.get("piece_construction"), "");
    let is_boot = typ == "boot_rect" || item.get("fitting_id").and_then(Value::as_str) == Some("offset_boot_rect") || con.starts_with("two_piece_u");
    let mut meta = vec![("opening_a", f2(w1, d1)), ("opening_b", f2(w2, d2)), ("offset", f2(ox, oy)), ("length", f(length)), ("u_open_face", json!(open_face))];
    let u_faces = || crate::patterns::boots::u_face_order(&open_face).map_err(|e| format!("ValueError: {e}"));
    let straight = boot_straight(item);
    if is_boot && straight > 0.0 && (w1 - w2).abs() < 1e-6 && d2 < d1 - 1e-6 && straight < length - 0.5 {
        let uf = u_faces()?;
        let mut bld = B::default();
        let (i0, i1) = face_corners(&open_face);
        let rise = length - straight;
        let kx: Vec<V3> = (0..4).map(|k| (bc[k].0, bc[k].1, rise)).collect();
        for name in uf {
            let (j0, j1) = face_corners(name);
            match name {
                "BTM" => bld.add_quad(a[j0], a[j1], bc[j1], bc[j0], name),
                "RGT" => {
                    bld.add_quad(a[j0], a[j1], kx[j1], kx[j0], name);
                    bld.add_quad(kx[j0], kx[j1], bc[j1], bc[j0], name);
                }
                _ => {
                    bld.add_quad(a[j1], a[j0], kx[j0], kx[j1], name);
                    bld.add_quad(kx[j1], kx[j0], bc[j0], bc[j1], name);
                }
            }
        }
        let (a0, a1, k0, k1, b0, b1) = (a[i0], a[i1], kx[i0], kx[i1], bc[i0], bc[i1]);
        if open_face == "TOP" {
            bld.add_quad(a1, a0, k0, k1, "PLATE");
            bld.add_quad(k1, k0, b0, b1, "PLATE");
        } else {
            bld.add_quad(a0, a1, k1, k0, "PLATE");
            bld.add_quad(k0, k1, b1, b0, "PLATE");
        }
        meta.push(("construction", json!("two_piece_u_str")));
        meta.push(("straight", f(straight)));
        meta.push(("scoop", f(py_hypot(d1 - d2, rise))));
        meta.push(("u_faces", json!(uf)));
        return Ok(bld.mesh(typ, KIND_TRUE, meta));
    }
    if is_boot && want_scoop {
        let uf = u_faces()?;
        let mut bld = B::default();
        for name in uf {
            add_frustum_face(&mut bld, &a, &bc, name);
        }
        let dd = if (d1 - d2).abs() >= (w1 - w2).abs() { (d1 - d2).abs() } else { (w1 - w2).abs() };
        let upstand = crate::patterns::boots::scoop_u(std, dd).map_err(|e| format!("ValueError: {e}"))?;
        add_scoop(&mut bld, &a, &bc, &open_face, length, upstand);
        meta.push(("construction", json!("two_piece_u_scoop")));
        meta.push(("scoop_upstand", f(upstand)));
        meta.push(("u_faces", json!(uf)));
        return Ok(bld.mesh(typ, KIND_TRUE, meta));
    }
    let mut bld = B::default();
    if is_boot {
        let uf = u_faces()?;
        for name in uf {
            add_frustum_face(&mut bld, &a, &bc, name);
        }
        if let Some(open) = PERIMETER.iter().find(|n| !uf.contains(n)) {
            add_frustum_face(&mut bld, &a, &bc, open);
            let k = bld.p.len();
            bld.p[k - 1] = "BACK".into();
            bld.p[k - 2] = "BACK".into();
        }
        meta.push(("construction", json!("two_piece_u")));
        meta.push(("u_faces", json!(uf)));
        return Ok(bld.mesh(typ, KIND_TRUE, meta));
    }
    for name in PERIMETER {
        add_frustum_face(&mut bld, &a, &bc, name);
    }
    meta.push(("construction", json!(or_s(item.get("piece_construction"), "four_piece"))));
    Ok(bld.mesh(typ, KIND_TRUE, meta))
}

// ---------------------------------------------------------------------------------------
// round: gored elbow, pipe, collar, coupling, discs
// ---------------------------------------------------------------------------------------

fn mesh_gore_elbow(item: &Item) -> Res<Mesh3D> {
    let d = dia(item, 12.0);
    let fp = fit(item);
    let rt = fnum(item, &["throat"], 6.0);
    let theta = fnum(item, &["angle"], 90.0);
    let theta = if theta == 0.0 { 90.0 } else { theta };
    let raw = fp.get("pieces").filter(|v| truthy(Some(v))).or(item.get("gores").filter(|v| truthy(Some(v))));
    let mut n_pieces = match raw {
        None => 5,
        Some(Value::Number(n)) => n.as_f64().map_or(5, |x| x.trunc() as i64),
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::String(s)) => s.trim().parse::<i64>().map_err(|_| format!("ValueError: invalid literal for int() with base 10: {}", crate::patterns::face_split::py_repr(&Value::String(s.clone()))))?,
        Some(_) => return Err("TypeError: int() argument must be a string, a bytes-like object or a real number".into()),
    };
    if n_pieces < 3 {
        n_pieces = 3;
    }
    if d <= 0.0 {
        return Err("GoredElbowError: diameter must be positive".into());
    }
    if rt <= 0.0 {
        return Err("GoredElbowError: throat radius must be positive".into());
    }
    let (rt, rh, rc) = (rt, rt + d, rt + d / 2.0);
    let divisions = n_pieces * 2 - 2;
    if !(0.0 < theta && theta <= 180.0) {
        return Err(format!("GoredElbowError: turn angle {} out of range (0, 180]", crate::job::fmt_g(theta)));
    }
    let u = theta.to_radians() / divisions as f64;
    let theta_rad = theta.to_radians();
    let r = d / 2.0;
    let (n_psi, n_a) = (24usize, 4usize);
    let mut spans: Vec<(f64, f64, String)> = vec![(0.0, u, "END-GORE-1".into())];
    let mut a0 = u;
    for i in 0..(n_pieces - 2) {
        spans.push((a0, a0 + 2.0 * u, format!("MID-GORE-{}", i + 2)));
        a0 += 2.0 * u;
    }
    spans.push((a0, theta_rad, format!("END-GORE-{n_pieces}")));
    let pt = |alpha: f64, psi: f64| {
        let rr = rc + r * psi.sin();
        (rr * alpha.cos(), rr * alpha.sin(), r * psi.cos())
    };
    let mut bld = B::default();
    for (lo, hi, piece) in &spans {
        for ia in 0..n_a {
            let t0 = ia as f64 / n_a as f64;
            let t1 = (ia + 1) as f64 / n_a as f64;
            let (aa, ab) = (lo + (hi - lo) * t0, lo + (hi - lo) * t1);
            for ip in 0..n_psi {
                let p0 = 2.0 * PI * ip as f64 / n_psi as f64;
                let p1 = 2.0 * PI * (ip + 1) as f64 / n_psi as f64;
                bld.add_quad(pt(aa, p0), pt(ab, p0), pt(ab, p1), pt(aa, p1), piece);
            }
        }
    }
    let warnings = vec!["MUST-CONFIRM: no gored-elbow blank reference exists. Mesh follows the engine handbook construction; it is not checked against a cut part."];
    Ok(bld.mesh(
        "gore_elbow",
        KIND_TRUE,
        vec![
            ("diameter", f(d)),
            ("throat_radius", f(rt)),
            ("heel_radius", f(rh)),
            ("centerline_radius", f(rc)),
            ("angle_deg", f(theta)),
            ("gore_count", json!(n_pieces)),
            ("divisions", json!(divisions)),
            ("unit_angle_deg", f(u.to_degrees())),
            ("warnings", json!(warnings)),
        ],
    ))
}

fn mesh_cylinder_type(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let d = dia(item, 12.0);
    let r = d / 2.0;
    let (height, piece) = match typ {
        "round_collar" => {
            let h = match given(item.get("length")) {
                None => or_f(std.block("sq2r").get("collar_height"), 0.0)?,
                Some(v) => pyf(v)?,
            };
            if h <= 0.0 {
                return Ok(proxy_box(typ, d, d, 2.0, "sq2r.collar_height is zero; nothing to form"));
            }
            (h, "COLLAR")
        }
        "round_coupling" => (fnum(item, &["length"], 6.0), "SLEEVE"),
        _ => (fnum(item, &["length"], 48.0), "PIPE"),
    };
    let mut bld = B::default();
    add_cylinder(&mut bld, r, 0.0, height, piece, 32);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("diameter", f(d)), ("length", f(height)), ("collar_height", if typ == "round_collar" { f(height) } else { Value::Null })]))
}

fn mesh_disc_type(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let mut d = dia(item, 12.0);
    let warnings = if typ == "round_damper" {
        let fp = fit(item);
        if let Some(v) = given(fp.get("duct_diameter")) {
            let clr = match std.block("damper").get("blade_clearance") {
                Some(c) => pyf(c)?,
                None => 0.125,
            };
            d = pyf(v)? - clr;
        }
        "round_damper mesh is the blade disc. VERIFY: blade_clearance is a standards placeholder (0.125\" default)."
    } else {
        "MUST-CONFIRM: no standalone round-cap reference part; disc diameter is the item's own dia (engine construction)."
    };
    let r = d.max(0.01) / 2.0;
    let mut bld = B::default();
    add_disc(&mut bld, r, 0.0, "DISC", 1.0);
    add_disc(&mut bld, r, 0.0, "DISC", -1.0);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("diameter", f(d)), ("warnings", json!([warnings]))]))
}

// ---------------------------------------------------------------------------------------
// square to round
// ---------------------------------------------------------------------------------------

fn mesh_square_to_round(item: &Item) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 12.0);
    let d = fnum(item, &["depth"], 12.0);
    let dm = dia(item, 12.0);
    let length = fnum(item, &["length"], 4.0f64.max(dm));
    let r = dm / 2.0;
    let mut bld = B::default();
    for (a, b, c) in crate::patterns::square_to_round::facets(w, d, r, length, 8) {
        bld.add_tri(a, b, c, "BODY");
        bld.add_tri((c.0, -c.1, c.2), (b.0, -b.1, b.2), (a.0, -a.1, a.2), "BODY");
    }
    Ok(bld.mesh("square_to_round", KIND_TRUE, vec![("opening_a", f2(w, d)), ("diameter", f(dm)), ("length", f(length))]))
}

fn mesh_ecc_square_to_round(item: &Item) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 12.0);
    let d = fnum(item, &["depth"], 12.0);
    let dm = dia(item, 12.0);
    let length = fnum(item, &["length"], 4.0f64.max(dm));
    let ox = fnum(item, &["offset_x"], 0.0);
    let oy = fnum(item, &["offset_y"], 0.0);
    let r = dm / 2.0;
    let (hw, hd) = (w / 2.0, d / 2.0);
    let n = 32usize;
    let h = n / 2;
    let mut bld = B::default();
    let mut outward = |a: V3, b: V3, c: V3| {
        let e1 = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
        let e2 = (c.0 - a.0, c.1 - a.1, c.2 - a.2);
        let nx = e1.1 * e2.2 - e1.2 * e2.1;
        let ny = e1.2 * e2.0 - e1.0 * e2.2;
        let cx = (a.0 + b.0 + c.0) / 3.0 - ox / 2.0;
        let cy = (a.1 + b.1 + c.1) / 3.0 - oy / 2.0;
        if nx * cx + ny * cy < 0.0 {
            bld.add_tri(a, c, b, "BODY");
        } else {
            bld.add_tri(a, b, c, "BODY");
        }
    };
    for sign in [1.0, -1.0] {
        let a = (-hw * sign, -hd * sign, 0.0);
        let b = (hw * sign, -hd * sign, 0.0);
        let (s, sp) = ((-hw * sign, 0.0, 0.0), (hw * sign, 0.0, 0.0));
        let q: Vec<V3> = (0..=n)
            .map(|j| {
                let t = PI + j as f64 * PI / n as f64;
                (ox + sign * r * t.cos(), oy + sign * r * t.sin(), length)
            })
            .collect();
        outward(s, a, q[0]);
        for j in 0..h {
            outward(a, q[j], q[j + 1]);
        }
        outward(a, b, q[h]);
        for j in h..n {
            outward(b, q[j], q[j + 1]);
        }
        outward(b, sp, q[n]);
    }
    Ok(bld.mesh("ecc_square_to_round", KIND_TRUE, vec![("opening_a", f2(w, d)), ("diameter", f(dm)), ("length", f(length)), ("offset", f2(ox, oy))]))
}

// ---------------------------------------------------------------------------------------
// elbows
// ---------------------------------------------------------------------------------------

fn polar(rad: f64, alpha: f64, z: f64) -> V3 {
    (rad * alpha.cos(), rad * alpha.sin(), z)
}

fn mesh_radius_elbow(item: &Item) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 12.0);
    let d = fnum(item, &["depth"], 12.0);
    let fp = fit(item);
    let rt = fnum(item, &["throat"], 4.0);
    let ang = fnum(item, &["angle"], 90.0);
    let ang = if ang == 0.0 { 90.0 } else { ang };
    let hr = or_f(fp.get("heel_radius"), 0.0)?;
    let leg = or_f(fp.get("throat_leg"), 0.0)?;
    if (hr != 0.0 || leg != 0.0) && rt <= 1e-9 && (leg > 0.0 || (hr > 0.0 && (hr - w).abs() > 1e-9)) {
        return Ok(mesh_sq_throat_radius_heel(w, d, hr, leg));
    }
    let rh = rt + w;
    let n = 16;
    let theta = ang.to_radians();
    let hd = d / 2.0;
    let mut bld = B::default();
    for i in 0..n {
        let a0 = theta * i as f64 / n as f64;
        let a1 = theta * (i + 1) as f64 / n as f64;
        bld.add_quad(polar(rh, a0, -hd), polar(rh, a1, -hd), polar(rh, a1, hd), polar(rh, a0, hd), "HEEL");
        bld.add_quad(polar(rt, a0, hd), polar(rt, a1, hd), polar(rt, a1, -hd), polar(rt, a0, -hd), "THROAT");
        bld.add_quad(polar(rt, a0, hd), polar(rh, a0, hd), polar(rh, a1, hd), polar(rt, a1, hd), "CHEEK");
        bld.add_quad(polar(rt, a1, -hd), polar(rh, a1, -hd), polar(rh, a0, -hd), polar(rt, a0, -hd), "CHEEK");
    }
    Ok(bld.mesh("radius_elbow", KIND_TRUE, vec![("opening_a", f2(w, d)), ("opening_b", f2(w, d)), ("throat_radius", f(rt)), ("heel_radius", f(rh)), ("angle_deg", f(ang))]))
}

fn mesh_sq_throat_radius_heel(w: f64, d: f64, hr: f64, leg: f64) -> Mesh3D {
    let half = d / 2.0;
    let n = 12;
    let rt = if hr - w < 0.0 { 0.0 } else { hr - w };
    let mut bld = B::default();
    for i in 0..n {
        let a0 = 90.0f64.to_radians() * i as f64 / n as f64;
        let a1 = 90.0f64.to_radians() * (i + 1) as f64 / n as f64;
        bld.add_quad(polar(hr, a0, -half), polar(hr, a1, -half), polar(hr, a1, half), polar(hr, a0, half), "HEEL");
        bld.add_quad(polar(rt, a0, half), polar(rt, a1, half), polar(rt, a1, -half), polar(rt, a0, -half), "THROAT");
        bld.add_quad(polar(rt, a0, half), polar(hr, a0, half), polar(hr, a1, half), polar(rt, a1, half), "CHEEK");
        bld.add_quad(polar(rt, a1, -half), polar(hr, a1, -half), polar(hr, a0, -half), polar(rt, a0, -half), "CHEEK");
    }
    let mut add_leg = |p_rt: V3, p_rh: V3, dx: f64, dy: f64| {
        let q_rt = (p_rt.0 + dx * leg, p_rt.1 + dy * leg, p_rt.2);
        let q_rh = (p_rh.0 + dx * leg, p_rh.1 + dy * leg, p_rh.2);
        let (a_rt_n, a_rt_p) = ((p_rt.0, p_rt.1, -half), (p_rt.0, p_rt.1, half));
        let (a_rh_n, a_rh_p) = ((p_rh.0, p_rh.1, -half), (p_rh.0, p_rh.1, half));
        let (b_rt_n, b_rt_p) = ((q_rt.0, q_rt.1, -half), (q_rt.0, q_rt.1, half));
        let (b_rh_n, b_rh_p) = ((q_rh.0, q_rh.1, -half), (q_rh.0, q_rh.1, half));
        bld.add_quad(a_rh_n, b_rh_n, b_rh_p, a_rh_p, "HEEL");
        bld.add_quad(a_rt_p, b_rt_p, b_rt_n, a_rt_n, "THROAT");
        bld.add_quad(a_rt_p, a_rh_p, b_rh_p, b_rt_p, "CHEEK");
        bld.add_quad(b_rt_n, b_rh_n, a_rh_n, a_rt_n, "CHEEK");
    };
    if leg > 1e-9 {
        add_leg((rt, 0.0, 0.0), (hr, 0.0, 0.0), -1.0, 0.0);
        add_leg((0.0, rt, 0.0), (0.0, hr, 0.0), 0.0, -1.0);
    }
    bld.mesh("radius_elbow", KIND_TRUE, vec![("opening_a", f2(w, d)), ("opening_b", f2(w, d)), ("heel_radius", f(hr)), ("throat_leg", f(leg)), ("angle_deg", f(90.0))])
}

fn mesh_sq_throat_heel(item: &Item) -> Res<Mesh3D> {
    let ab = fnum(item, &["width"], 12.0);
    let d = fnum(item, &["depth"], 12.0);
    let fp = fit(item);
    let nz = |v: f64, d: f64| if v == 0.0 { d } else { v };
    let bc = nz(or_f(fp.get("throat_vertical"), 0.0)?, ab / 2.0);
    let cd = nz(or_f(fp.get("throat_horizontal"), 0.0)?, ab / 2.0);
    let de = nz(or_f(fp.get("upper_width"), 0.0)?, ab);
    let half = d / 2.0;
    let poly = [(0.0, 0.0), (ab, 0.0), (ab, bc), (ab + cd, bc), (ab + cd, bc + de), (0.0, bc + de)];
    let mut bld = B::default();
    for i in 0..poly.len() {
        let ((x0, y0), (x1, y1)) = (poly[i], poly[(i + 1) % poly.len()]);
        bld.add_quad((x0, y0, -half), (x1, y1, -half), (x1, y1, half), (x0, y0, half), "CHEEK");
    }
    Ok(bld.mesh("elbow_sq_throat_heel", KIND_TRUE, vec![("opening_a", f2(ab, d)), ("opening_b", f2(de, d)), ("throat_vertical", f(bc)), ("throat_horizontal", f(cd))]))
}

pub(crate) fn mesh_drop_cheek(item: &Item) -> Res<Mesh3D> {
    let wa = fnum(item, &["width_a", "width"], 20.0);
    let wb = fnum(item, &["width_b", "width2"], 14.0);
    let d = fnum(item, &["depth"], 12.0);
    let rt = fnum(item, &["throat"], 6.0);
    let ang = fnum(item, &["angle"], 90.0);
    let ang = if ang == 0.0 { 90.0 } else { ang };
    let xrad = rt + wa.min(wb);
    let half = d / 2.0;
    let n = 16;
    let theta = ang.to_radians();
    let mut bld = B::default();
    for i in 0..n {
        let t0 = i as f64 / n as f64;
        let t1 = (i + 1) as f64 / n as f64;
        let (a0, a1) = (theta * t0, theta * t1);
        let (w0, w1) = (wa + (wb - wa) * t0, wa + (wb - wa) * t1);
        let (rt0, rh0, rt1, rh1) = (rt, rt + w0, rt, rt + w1);
        bld.add_quad(polar(rh0, a0, -half), polar(rh1, a1, -half), polar(rh1, a1, half), polar(rh0, a0, half), "HEEL");
        bld.add_quad(polar(rt0, a0, half), polar(rt1, a1, half), polar(rt1, a1, -half), polar(rt0, a0, -half), "THROAT");
        bld.add_quad(polar(rt0, a0, half), polar(rh0, a0, half), polar(rh1, a1, half), polar(rt1, a1, half), "CHEEK");
        bld.add_quad(polar(rt1, a1, -half), polar(rh1, a1, -half), polar(rh0, a0, -half), polar(rt0, a0, -half), "CHEEK");
    }
    Ok(bld.mesh(
        "drop_cheek_elbow",
        KIND_TRUE,
        vec![
            ("opening_a", f2(wa, d)),
            ("opening_b", f2(wb, d)),
            ("throat_radius", f(rt)),
            ("heel_radius_small", f(xrad)),
            ("angle_deg", f(ang)),
            ("warnings", json!(["drop_cheek_elbow has no reference cut part; mesh follows the handbook heel-radius rule (p.72) and the engine end widths. MUST-CONFIRM before production."])),
        ],
    ))
}

fn mesh_ogee(item: &Item) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 8.0);
    let d = fnum(item, &["depth"], 8.0);
    let length = fnum(item, &["length"], 24.0);
    let mut hy = fnum(item, &["offset_y", "offset"], 0.0);
    let hx = fnum(item, &["offset_x"], 0.0);
    if hy == 0.0 && hx == 0.0 {
        hy = if d != 0.0 { d } else { 12.0 };
    }
    let (h, inplane, cross, vertical) = if hy != 0.0 { (hy, d, w, true) } else { (hx, w, d, false) };
    let (theta_deg, _, _) = crate::patterns::ogee_offset::solve_offset_geometry(length, h, inplane).map_err(|e| format!("ValueError: {e}"))?;
    let phi = theta_deg.to_radians();
    let hs = if h >= 0.0 { 1.0 } else { -1.0 };
    let ha = h.abs();
    let slant = py_hypot(length, ha);
    let cl = slant * slant / (4.0 * ha);
    let (half_in, half_cross) = (inplane / 2.0, cross / 2.0);
    let n = 12;
    let q1 = |o: f64, a: f64| ((cl + o) * a.sin(), hs * (cl - (cl + o) * a.cos()));
    let pinfl = q1(0.0, phi);
    let pos2 = |o: f64, u: f64| {
        if u <= phi {
            return q1(o, u);
        }
        let p = q1(-o, 2.0 * phi - u);
        (2.0 * pinfl.0 - p.0, 2.0 * pinfl.1 - p.1)
    };
    let sec = |o: f64, u: f64, z: f64| {
        let p = pos2(o, u);
        if vertical { (p.0, p.1, z) } else { (p.1, p.0, z) }
    };
    let us: Vec<f64> = (0..=2 * n).map(|i| phi * i as f64 / n as f64).collect();
    let mut bld = B::default();
    for i in 0..2 * n {
        let (u0, u1) = (us[i], us[i + 1]);
        bld.add_quad(sec(half_in, u0, -half_cross), sec(half_in, u1, -half_cross), sec(half_in, u1, half_cross), sec(half_in, u0, half_cross), "WRAPPER");
        bld.add_quad(sec(-half_in, u0, half_cross), sec(-half_in, u1, half_cross), sec(-half_in, u1, -half_cross), sec(-half_in, u0, -half_cross), "WRAPPER");
        bld.add_quad(sec(-half_in, u0, half_cross), sec(half_in, u0, half_cross), sec(half_in, u1, half_cross), sec(-half_in, u1, half_cross), "CHEEK");
        bld.add_quad(sec(half_in, u0, -half_cross), sec(-half_in, u0, -half_cross), sec(-half_in, u1, -half_cross), sec(half_in, u1, -half_cross), "CHEEK");
    }
    Ok(bld.mesh("ogee_offset", KIND_TRUE, vec![("opening_a", f2(w, d)), ("opening_b", f2(w, d)), ("length", f(length)), ("offset", f(h)), ("sweep_deg_per_arc", f(theta_deg))]))
}

// ---------------------------------------------------------------------------------------
// tees, crosses, taps
// ---------------------------------------------------------------------------------------

fn branch_box(bld: &mut B, face: &str, tw: f64, td: f64, bw: f64, bd: f64, bl: f64, zc: f64, piece: &str) {
    if matches!(face, "width1" | "width2") {
        let sign = if face == "width1" { 1.0 } else { -1.0 };
        let y0 = if sign > 0.0 { td / 2.0 } else { -td / 2.0 - bl };
        rect_box(bld, (-bw / 2.0, y0, zc - bd / 2.0), (bw, bl, bd), piece, Some(if sign < 0.0 { "BTM" } else { "TOP" }));
    } else {
        let sign = if face == "depth1" { 1.0 } else { -1.0 };
        let x0 = if sign > 0.0 { tw / 2.0 } else { -tw / 2.0 - bl };
        rect_box(bld, (x0, -bw / 2.0, zc - bd / 2.0), (bl, bw, bd), piece, Some(if sign > 0.0 { "LFT" } else { "RGT" }));
    }
}

fn mesh_tee_or_cross(item: &Item, typ: &str) -> Res<Mesh3D> {
    let tw = fnum(item, &["width"], 20.0);
    let td = fnum(item, &["depth"], 12.0);
    let tl = fnum(item, &["length"], 30.0);
    let fp = fit(item);
    let bw = match fp.get("branch_width").filter(|v| truthy(Some(v))).or(item.get("width2").filter(|v| truthy(Some(v)))) {
        Some(v) => pyf(v)?,
        None => tw / 2.0,
    };
    let bd = or_f(fp.get("branch_depth"), td)?;
    let bl = or_f(fp.get("branch_length"), 12.0)?;
    let face = or_s(fp.get("branch_face"), "width1");
    let off = or_f(fp.get("branch_offset"), 0.0)?;
    let mut bld = B::default();
    rect_box(&mut bld, (-tw / 2.0, -td / 2.0, 0.0), (tw, td, tl), "TRUNK", None);
    let zc = tl / 2.0 + off;
    branch_box(&mut bld, &face, tw, td, bw, bd, bl, zc, "BRANCH");
    if typ == "cross_rect" {
        let opp = match face.as_str() {
            "width1" => "width2",
            "width2" => "width1",
            "depth1" => "depth2",
            "depth2" => "depth1",
            other => return Err(format!("KeyError: {}", crate::patterns::face_split::py_repr(&Value::String(other.into())))),
        };
        branch_box(&mut bld, opp, tw, td, bw, bd, bl, zc, "BRANCH2");
    }
    let across = if matches!(face.as_str(), "depth1" | "depth2") { td } else { tw };
    let bull = bw >= across - 1e-9;
    let warning = match (typ == "tee_rect", bull) {
        (true, true) => "bullhead tee: no reference cut metal. Mesh is the one tee body (two T cheeks, two throats, a heel) - VERIFY first article.",
        (true, false) => "tee_rect: no reference cut metal. Mesh is the engine trunk+hole+branch construction, not checked against a cut part.",
        (false, true) => "bullhead cross: no reference cut metal. LOUDER VERIFY than the tee - plus-shaped cheeks and four throats, no reference build.",
        (false, false) => "cross_rect: no reference cut metal. LOUDER VERIFY than the tee. Mesh exists without claiming production.",
    };
    Ok(bld.mesh(
        typ,
        KIND_TRUE,
        vec![
            ("opening_a", f2(tw, td)),
            ("opening_b", f2(tw, td)),
            ("branch", json!([bw, bd, bl])),
            ("branch_face", json!(face)),
            ("construction", json!(if bull { "bullhead" } else { "tap" })),
            ("length", f(tl)),
            ("warnings", json!([warning])),
        ],
    ))
}

fn mesh_rect_tap(item: &Item) -> Res<Mesh3D> {
    let fp = fit(item);
    let pick = |a: Option<&Value>, b: Option<&Value>, d: f64| -> Res<f64> {
        match a.filter(|v| truthy(Some(v))).or(b.filter(|v| truthy(Some(v)))) {
            Some(v) => pyf(v),
            None => Ok(d),
        }
    };
    let tw = pick(fp.get("tap_width"), item.get("width"), 10.0)?;
    let td = pick(fp.get("tap_depth"), item.get("depth"), 6.0)?;
    let ins = pick(fp.get("insertion_depth"), item.get("length"), 2.0)?;
    let mut bld = B::default();
    rect_box(&mut bld, (-tw / 2.0, -td / 2.0, 0.0), (tw, td, ins), "COLLAR", Some("A"));
    Ok(bld.mesh(
        "rect_tap",
        KIND_TRUE,
        vec![("opening_a", f2(tw, td)), ("insertion_depth", f(ins)), ("warnings", json!(["EST/VERIFY \u{2014} rect_tap has no reference cut part; mesh is the engine collar (insertion_depth)."]))],
    ))
}

fn mesh_shoe_tap(item: &Item) -> Res<Mesh3D> {
    let fp = fit(item);
    let dm = match fp.get("dia").filter(|v| truthy(Some(v))).or(item.get("dia").filter(|v| truthy(Some(v)))).or(item.get("diameter").filter(|v| truthy(Some(v)))) {
        Some(v) => pyf(v)?,
        None => 8.0,
    };
    let ang = given_f(&[fp.get("angle_deg"), item.get("angle")], 45.0)?;
    let extra = given_f(&[fp.get("straight_extra"), item.get("length")], 4.0)?;
    let r = dm / 2.0;
    let amp = r * ang.to_radians().tan();
    let top = 2.0 * amp + extra;
    let n = 24;
    let a = ang.to_radians();
    let (ca, sa) = (a.cos(), a.sin());
    let cyl = |beta: f64, s: f64| {
        let (lx, ly, lz) = (r * beta.cos(), r * beta.sin(), s);
        (lx * ca + lz * sa, ly, -lx * sa + lz * ca)
    };
    let mut bld = B::default();
    for i in 0..n {
        let b0 = 2.0 * PI * i as f64 / n as f64;
        let b1 = 2.0 * PI * (i + 1) as f64 / n as f64;
        let (s0a, s0b) = (amp * (1.0 - b0.cos()), amp * (1.0 - b1.cos()));
        bld.add_quad(cyl(b0, s0a), cyl(b1, s0b), cyl(b1, top), cyl(b0, top), "SHOE");
    }
    Ok(bld.mesh(
        "shoe_tap",
        KIND_TRUE,
        vec![
            ("diameter", f(dm)),
            ("angle_deg", f(ang)),
            ("amplitude", f(amp)),
            ("straight_extra", f(extra)),
            ("warnings", json!(["VERIFY \u{2014} no shoe-tap reference cut part; miter uses the engine tangent-form amplitude."])),
        ],
    ))
}

fn mesh_box_on_round(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 24.0);
    let d = fnum(item, &["depth"], 28.0);
    let fp = fit(item);
    let dm = match fp.get("dia").filter(|v| truthy(Some(v))).or(item.get("dia").filter(|v| truthy(Some(v)))) {
        Some(v) => pyf(v)?,
        None => 8.0,
    };
    let thk = 0.05;
    let mut bld = B::default();
    rect_box(&mut bld, (-w / 2.0, -d / 2.0, -thk / 2.0), (w, d, thk), "WALL", None);
    let h = or_f(std.block("sq2r").get("collar_height"), 0.0)?;
    let h = if h == 0.0 { 2.501 } else { h };
    add_cylinder(&mut bld, dm / 2.0, 0.0, h, "COLLAR", 32);
    Ok(bld.mesh("box_on_round", KIND_TRUE, vec![("wall", f2(w, d)), ("diameter", f(dm)), ("collar_height", f(h))]))
}

// ---------------------------------------------------------------------------------------
// flats, caps, frames, curbs, straights
// ---------------------------------------------------------------------------------------

fn mesh_straight_rect(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 20.0);
    let d = fnum(item, &["depth"], 12.0);
    let ln = fnum(item, &["length"], 24.0);
    let mut bld = B::default();
    rect_box(&mut bld, (-w / 2.0, -d / 2.0, 0.0), (w, d, ln), "DUCT", None);
    let seams = standing_seam_fins(&mut bld, item, std, w, d, ln)?;
    let mut meta = vec![("opening_a", f2(w, d)), ("opening_b", f2(w, d)), ("length", f(ln))];
    if !seams.is_empty() {
        meta.push(("standing_seams", Value::Array(seams)));
    }
    Ok(bld.mesh("straight_rect", KIND_TRUE, meta))
}

/// The standing seams of a split four-panel face, thin fins `height` tall down the
/// length (outside unless the item says inside), where the engine puts them.
fn standing_seam_fins(bld: &mut B, item: &Item, std: &Standards, w: f64, d: f64, ln: f64) -> Res<Vec<Value>> {
    let fp = fit(item);
    if !truthy(fp.get("face_split")) || or_s(item.get("construction"), "") != "four_panel" {
        return Ok(Vec::new());
    }
    let mut probe = item.clone();
    probe.insert("qty".into(), json!(1));
    let out = crate::pipeline::blanks_for_item(&probe, std).map_err(|e| format!("JobError: {}", e.message))?;
    let mut res = Vec::new();
    let thk = 0.06;
    for (fk, r) in &out.face_split {
        let h = or_f(r.get("height"), 1.0)?;
        let sign = if r.get("stands").and_then(Value::as_str) == Some("inside") { -1.0 } else { 1.0 };
        for a in r.get("at").and_then(Value::as_array).into_iter().flatten() {
            let a = pyf(a)?;
            if fk == "width" {
                for (x, y, nrm) in [(-w / 2.0 + a, -d / 2.0, -1.0), (w / 2.0 - a, d / 2.0, 1.0)] {
                    let y0 = if nrm * sign > 0.0 { y } else { y - h };
                    rect_box(bld, (x - thk / 2.0, y0, 0.0), (thk, h, ln), "STANDING SEAM", None);
                    res.push(json!({"face": fk, "at": a, "x": crate::nest::py_round(x, 4)}));
                }
            } else {
                for (x, y, nrm) in [(w / 2.0, -d / 2.0 + a, 1.0), (-w / 2.0, d / 2.0 - a, -1.0)] {
                    let x0 = if nrm * sign > 0.0 { x } else { x - h };
                    rect_box(bld, (x0, y - thk / 2.0, 0.0), (h, thk, ln), "STANDING SEAM", None);
                    res.push(json!({"face": fk, "at": a, "y": crate::nest::py_round(y, 4)}));
                }
            }
        }
    }
    Ok(res)
}

fn mesh_end_cap(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 20.0);
    let d = fnum(item, &["depth"], 12.0);
    let fp = fit(item);
    let key = match fp.get("fold").filter(|v| truthy(Some(v))) {
        Some(v) => or_s(Some(v), ""),
        None => or_s(item.get("end_a"), "s_and_drive"),
    };
    let mut fold = std.end(&key).ok().and_then(|e| e.get("allow")).map_or(Ok(0.0), |v| or_f(Some(v), 0.0)).unwrap_or(0.625);
    if fold <= 0.0 {
        fold = 0.625;
    }
    let mut bld = B::default();
    let (hw, hd) = (w / 2.0, d / 2.0);
    rect_box(&mut bld, (-hw, -hd, 0.0), (w, d, 0.05), "FLOOR", None);
    rect_box(&mut bld, (-hw, -hd, 0.0), (w, 0.05, fold), "WALL", None);
    rect_box(&mut bld, (-hw, hd - 0.05, 0.0), (w, 0.05, fold), "WALL", None);
    rect_box(&mut bld, (-hw, -hd, 0.0), (0.05, d, fold), "WALL", None);
    rect_box(&mut bld, (hw - 0.05, -hd, 0.0), (0.05, d, fold), "WALL", None);
    Ok(bld.mesh("end_cap", KIND_TRUE, vec![("opening_a", f2(w, d)), ("fold", f(fold)), ("warnings", json!(["end_cap has no whole-fitting reference cut part; fold height is the engine end allowance."]))]))
}

fn mesh_screen_frame(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 12.0);
    let d = fnum(item, &["depth"], 12.0);
    let mut band = fnum(item, &["band"], 0.0);
    if band <= 0.0 {
        let fp = fit(item);
        band = match fp.get("band").filter(|v| truthy(Some(v))).or(std.block("frame").get("band_width").filter(|v| truthy(Some(v)))) {
            Some(v) => pyf(v)?,
            None => 2.0,
        };
    }
    let fin = band / 2.0;
    let (ow, od) = (w + 2.0 * fin, d + 2.0 * fin);
    let thk = 0.05;
    let mut bld = B::default();
    rect_box(&mut bld, (-ow / 2.0, -od / 2.0, 0.0), (ow, fin, thk), "BAND", None);
    rect_box(&mut bld, (-ow / 2.0, od / 2.0 - fin, 0.0), (ow, fin, thk), "BAND", None);
    rect_box(&mut bld, (-ow / 2.0, -od / 2.0 + fin, 0.0), (fin, od - 2.0 * fin, thk), "BAND", None);
    rect_box(&mut bld, (ow / 2.0 - fin, -od / 2.0 + fin, 0.0), (fin, od - 2.0 * fin, thk), "BAND", None);
    Ok(bld.mesh("screen_frame", KIND_TRUE, vec![("opening_a", f2(w, d)), ("band", f(band)), ("finished_band", f(fin))]))
}

fn mesh_curb_adapter(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let fp = fit(item);
    let w1 = fnum(item, &["width"], 46.5);
    let d1 = fnum(item, &["depth"], w1);
    let w2 = or_f(fp.get("w2"), w1 / 2.0)?;
    let d2 = or_f(fp.get("d2"), d1 / 2.0)?;
    let blk = std.block("curb_adapter");
    let band_default = match blk.get("band_depth") {
        Some(v) => or_f(Some(v), 2.0)?,
        None => 2.0,
    };
    let bo = or_f(fp.get("band_outer"), band_default)?;
    let bi = or_f(fp.get("band_inner"), band_default)?;
    let rise = or_f(fp.get("rise"), 0.0)?;
    let direction = match fp.get("direction").filter(|v| truthy(Some(v))).or(blk.get("direction").filter(|v| truthy(Some(v)))) {
        Some(v) => or_s(Some(v), "z"),
        None => "z".into(),
    }
    .to_lowercase();
    let t = thickness(std, item, "14", 0.0747);
    let outer_up = direction == "up";
    let inner_up = direction != "down";
    let (ho, hd, hi, hdi) = (w1 / 2.0, d1 / 2.0, w2 / 2.0, d2 / 2.0);
    let mut bld = B::default();
    let (zo, zi) = (0.0, rise);
    let shelf = [
        ("W-SIDE1", [(-ho, -hd, zo), (ho, -hd, zo), (hi, -hdi, zi), (-hi, -hdi, zi)]),
        ("W-SIDE2", [(ho, hd, zo), (-ho, hd, zo), (-hi, hdi, zi), (hi, hdi, zi)]),
        ("D-SIDE1", [(ho, -hd, zo), (ho, hd, zo), (hi, hdi, zi), (hi, -hdi, zi)]),
        ("D-SIDE2", [(-ho, hd, zo), (-ho, -hd, zo), (-hi, -hdi, zi), (-hi, hdi, zi)]),
    ];
    for (name, lo) in shelf {
        let up: Vec<V3> = lo.iter().map(|&(x, y, z)| (x, y, z + t)).collect();
        bld.add_quad(up[0], up[1], up[2], up[3], name);
        bld.add_quad(lo[3], lo[2], lo[1], lo[0], name);
        for i in 0..4 {
            let j = (i + 1) % 4;
            bld.add_quad(lo[i], lo[j], up[j], up[i], name);
        }
    }
    let (zb0, zb1) = if outer_up { (t, t + bo) } else { (-bo, t) };
    rect_box(&mut bld, (-ho, -hd - t, zb0), (2.0 * ho, t, zb1 - zb0), "W-SIDE1", None);
    rect_box(&mut bld, (-ho, hd, zb0), (2.0 * ho, t, zb1 - zb0), "W-SIDE2", None);
    rect_box(&mut bld, (ho, -hd, zb0), (t, 2.0 * hd, zb1 - zb0), "D-SIDE1", None);
    rect_box(&mut bld, (-ho - t, -hd, zb0), (t, 2.0 * hd, zb1 - zb0), "D-SIDE2", None);
    let (zc0, zc1) = if inner_up { (zi + t, zi + t + bi) } else { (zi - bi, zi + t) };
    rect_box(&mut bld, (-hi, -hdi - t, zc0), (2.0 * hi, t, zc1 - zc0), "W-SIDE1", None);
    rect_box(&mut bld, (-hi, hdi, zc0), (2.0 * hi, t, zc1 - zc0), "W-SIDE2", None);
    rect_box(&mut bld, (hi, -hdi, zc0), (t, 2.0 * hdi, zc1 - zc0), "D-SIDE1", None);
    rect_box(&mut bld, (-hi - t, -hdi, zc0), (t, 2.0 * hdi, zc1 - zc0), "D-SIDE2", None);
    Ok(bld.mesh(
        "curb_adapter",
        KIND_TRUE,
        vec![("opening_a", f2(w1, d1)), ("opening_b", f2(w2, d2)), ("band_outer", f(bo)), ("band_inner", f(bi)), ("rise", f(rise)), ("direction", json!(direction)), ("thickness", f(t))],
    ))
}

fn mesh_curb(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let fp = fit(item);
    let w = fnum(item, &["width"], 46.0);
    let d = fnum(item, &["depth"], w);
    let blk = std.block("curb");
    let bnum = |k: &str, d: f64| -> Res<f64> {
        match fp.get(k).filter(|v| truthy(Some(v))) {
            Some(v) => pyf(v),
            None => blk.get(k).map_or(Ok(d), pyf),
        }
    };
    let h = bnum("wall", 12.0)?;
    let b = bnum("base_flange", 3.0)?;
    let tf = bnum("top_flange", 2.0)?;
    let r = bnum("return", 1.0)?;
    let word = |k: &str, d: &str| -> String {
        match fp.get(k).filter(|v| truthy(Some(v))).or(blk.get(k).filter(|v| truthy(Some(v)))) {
            Some(v) => or_s(Some(v), d),
            None => d.to_string(),
        }
        .to_lowercase()
    };
    let corner = word("corner", "miter");
    let t = thickness(std, item, "22", 0.0336);
    let (hw, hd) = (w / 2.0, d / 2.0);
    let mut bld = B::default();
    let walls = |bld: &mut B| {
        rect_box(bld, (-hw, -hd, 0.0), (w, t, h), "W-WALL1", None);
        rect_box(bld, (-hw, hd - t, 0.0), (w, t, h), "W-WALL2", None);
        rect_box(bld, (-hw, -hd, 0.0), (t, d, h), "D-WALL1", None);
        rect_box(bld, (hw - t, -hd, 0.0), (t, d, h), "D-WALL2", None);
    };
    let top = |bld: &mut B| {
        rect_box(bld, (-hw, -hd, h), (w, tf, t), "W-WALL1", None);
        rect_box(bld, (-hw, hd - tf, h), (w, tf, t), "W-WALL2", None);
        rect_box(bld, (-hw, -hd, h), (tf, d, t), "D-WALL1", None);
        rect_box(bld, (hw - tf, -hd, h), (tf, d, t), "D-WALL2", None);
    };
    if corner == "end_flange" {
        let hem = match given(fp.get("hem")) {
            Some(v) => pyf(v)?,
            None => blk.get("hem").map_or(Ok(0.5), pyf)?,
        };
        let ef = bnum("end_flange", 1.125)?;
        let on = word("end_flange_on", "depth");
        walls(&mut bld);
        if hem > 0.0 {
            rect_box(&mut bld, (-hw, -hd + t, 0.0), (w, t, hem), "W-WALL1", None);
            rect_box(&mut bld, (-hw, hd - 2.0 * t, 0.0), (w, t, hem), "W-WALL2", None);
            rect_box(&mut bld, (-hw + t, -hd, 0.0), (t, d, hem), "D-WALL1", None);
            rect_box(&mut bld, (hw - 2.0 * t, -hd, 0.0), (t, d, hem), "D-WALL2", None);
        }
        if ef > 0.0 {
            if on == "depth" {
                rect_box(&mut bld, (-hw - t, -hd - t, 0.0), (t, ef + t, h), "D-WALL1", None);
                rect_box(&mut bld, (-hw - t, hd - ef, 0.0), (t, ef + t, h), "D-WALL1", None);
                rect_box(&mut bld, (hw, -hd - t, 0.0), (t, ef + t, h), "D-WALL2", None);
                rect_box(&mut bld, (hw, hd - ef, 0.0), (t, ef + t, h), "D-WALL2", None);
            } else {
                rect_box(&mut bld, (-hw - t, -hd - t, 0.0), (ef + t, t, h), "W-WALL1", None);
                rect_box(&mut bld, (hw - ef, -hd - t, 0.0), (ef + t, t, h), "W-WALL1", None);
                rect_box(&mut bld, (-hw - t, hd, 0.0), (ef + t, t, h), "W-WALL2", None);
                rect_box(&mut bld, (hw - ef, hd, 0.0), (ef + t, t, h), "W-WALL2", None);
            }
        }
        if tf > 0.0 {
            top(&mut bld);
        }
        return Ok(bld.mesh(
            "curb",
            KIND_TRUE,
            vec![
                ("opening_a", f2(w, d)),
                ("opening_b", f2(w - 2.0 * tf, d - 2.0 * tf)),
                ("wall", f(h)),
                ("base_flange", f(0.0)),
                ("top_flange", f(tf)),
                ("return_lip", f(0.0)),
                ("hem", f(hem)),
                ("end_flange", f(ef)),
                ("corner", json!("end_flange")),
                ("end_flange_on", json!(on)),
                ("thickness", f(t)),
            ],
        ));
    }
    walls(&mut bld);
    if b > 0.0 {
        rect_box(&mut bld, (-hw, -hd - b, 0.0), (w, b, t), "W-WALL1", None);
        rect_box(&mut bld, (-hw, hd, 0.0), (w, b, t), "W-WALL2", None);
        rect_box(&mut bld, (-hw - b, -hd, 0.0), (b, d, t), "D-WALL1", None);
        rect_box(&mut bld, (hw, -hd, 0.0), (b, d, t), "D-WALL2", None);
    }
    if tf > 0.0 {
        top(&mut bld);
    }
    if r > 0.0 && tf > 0.0 {
        rect_box(&mut bld, (-hw + tf, -hd + tf - t, h + t), (w - 2.0 * tf, t, r), "W-WALL1", None);
        rect_box(&mut bld, (-hw + tf, hd - tf, h + t), (w - 2.0 * tf, t, r), "W-WALL2", None);
        rect_box(&mut bld, (-hw + tf - t, -hd + tf, h + t), (t, d - 2.0 * tf, r), "D-WALL1", None);
        rect_box(&mut bld, (hw - tf, -hd + tf, h + t), (t, d - 2.0 * tf, r), "D-WALL2", None);
    }
    Ok(bld.mesh(
        "curb",
        KIND_TRUE,
        vec![
            ("opening_a", f2(w, d)),
            ("opening_b", f2(w - 2.0 * tf, d - 2.0 * tf)),
            ("wall", f(h)),
            ("base_flange", f(b)),
            ("top_flange", f(tf)),
            ("return_lip", f(r)),
            ("thickness", f(t)),
        ],
    ))
}

fn mesh_slab(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 20.0);
    let ln = fnum(item, &["length"], 24.0);
    let thk = thickness(std, item, "24", 0.0276);
    let mut bld = B::default();
    rect_box(&mut bld, (0.0, 0.0, 0.0), (w, ln, thk), if typ == "blank" { "BLANK" } else { "PANEL" }, None);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("width", f(w)), ("length", f(ln)), ("thickness", f(thk))]))
}

type P2 = (f64, f64);

fn poly_area(pts: &[P2]) -> f64 {
    let n = pts.len();
    let mut s = 0.0;
    for i in 0..n {
        s += pts[i].0 * pts[(i + 1) % n].1 - pts[(i + 1) % n].0 * pts[i].1;
    }
    s / 2.0
}

fn seg_cross(p1: P2, p2: P2, p3: P2, p4: P2) -> bool {
    let (d1x, d1y) = (p2.0 - p1.0, p2.1 - p1.1);
    let (d2x, d2y) = (p4.0 - p3.0, p4.1 - p3.1);
    let den = d1x * d2y - d1y * d2x;
    if den.abs() < 1e-14 {
        return false;
    }
    let t = ((p3.0 - p1.0) * d2y - (p3.1 - p1.1) * d2x) / den;
    let u = ((p3.0 - p1.0) * d1y - (p3.1 - p1.1) * d1x) / den;
    let eps = 1e-9;
    eps < t && t < 1.0 - eps && eps < u && u < 1.0 - eps
}

/// The triangles of a simple polygon with holes: the holes bridged to the outline, the
/// ring ear-clipped (index triples into the points, counter-clockwise).
pub fn triangulate(outline: &[P2], holes: &[Vec<P2>]) -> (Vec<P2>, Vec<[usize; 3]>) {
    let mut ring: Vec<P2> = outline.to_vec();
    if poly_area(&ring) <= 0.0 {
        ring.reverse();
    }
    let mut hs: Vec<Vec<P2>> = holes
        .iter()
        .map(|h| {
            let mut h = h.clone();
            if poly_area(&h) > 0.0 {
                h.reverse();
            }
            h
        })
        .collect();
    let maxx = |h: &Vec<P2>| h.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    hs.sort_by(|a, b| maxx(b).partial_cmp(&maxx(a)).unwrap_or(std::cmp::Ordering::Equal));
    for h in hs {
        let mut hi = 0;
        for i in 1..h.len() {
            if h[i].0 > h[hi].0 {
                hi = i;
            }
        }
        let hp = h[hi];
        let mut order: Vec<usize> = (0..ring.len()).collect();
        let key = |i: usize| crate::geometry::py_sq(ring[i].0 - hp.0) + crate::geometry::py_sq(ring[i].1 - hp.1);
        let keys: Vec<f64> = (0..ring.len()).map(key).collect();
        order.sort_by(|&a, &b| keys[a].partial_cmp(&keys[b]).unwrap_or(std::cmp::Ordering::Equal));
        let mut best = None;
        for &oi in &order {
            let op = ring[oi];
            let mut ok = true;
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                if a == op || b == op {
                    continue;
                }
                if seg_cross(hp, op, a, b) {
                    ok = false;
                    break;
                }
            }
            if ok {
                for hj in 0..h.len() {
                    let (a, b) = (h[hj], h[(hj + 1) % h.len()]);
                    if a == hp || b == hp {
                        continue;
                    }
                    if seg_cross(hp, op, a, b) {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                best = Some(oi);
                break;
            }
        }
        let best = best.unwrap_or(order[0]);
        let mut rot: Vec<P2> = h[hi..].to_vec();
        rot.extend_from_slice(&h[..hi]);
        let mut nr: Vec<P2> = ring[..=best].to_vec();
        nr.extend_from_slice(&rot);
        nr.push(rot[0]);
        nr.extend_from_slice(&ring[best..]);
        ring = nr;
    }
    let pts = ring;
    let n = pts.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris = Vec::new();
    let area2 = |a: P2, b: P2, c: P2| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let in_tri = |p: P2, a: P2, b: P2, c: P2| {
        let (d1, d2, d3) = (area2(p, a, b), area2(p, b, c), area2(p, c, a));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let mut clipped = false;
        let m = idx.len();
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            if area2(a, b, c) <= 1e-14 {
                continue;
            }
            let mut bad = false;
            for &j in &idx {
                if j == i0 || j == i1 || j == i2 {
                    continue;
                }
                let q = pts[j];
                if q == a || q == b || q == c {
                    continue;
                }
                if in_tri(q, a, b, c) {
                    bad = true;
                    break;
                }
            }
            if bad {
                continue;
            }
            tris.push([i0, i1, i2]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            let m = idx.len();
            let drop = (0..m).find(|&k| area2(pts[idx[(k + m - 1) % m]], pts[idx[k]], pts[idx[(k + 1) % m]]).abs() <= 1e-12);
            match drop {
                Some(k) => {
                    idx.remove(k);
                }
                None => break,
            }
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    (pts, tris)
}

fn mesh_dxf_part(item: &Item, std: &Standards) -> Res<Mesh3D> {
    let thk = thickness(std, item, "24", 0.0276);
    let tol = match std.block("cam").get("dxf_flatten_tol") {
        Some(v) => pyf(v)?,
        None => 0.002,
    };
    let (outline, holes) = crate::patterns::dxf_part::part_paths(item).map_err(|e| format!("DxfError: {e}"))?;
    let otol = tol.max(0.01);
    let op = crate::patterns::cutouts::path_points(&outline, otol);
    let hp: Vec<Vec<P2>> = holes.iter().map(|h| crate::patterns::cutouts::path_points(h, otol)).collect();
    let (pts, tris) = triangulate(&op, &hp);
    let mut bld = B::default();
    for [i, j, k] in tris {
        let (a, b, c) = (pts[i], pts[j], pts[k]);
        bld.add_tri((a.0, a.1, thk), (b.0, b.1, thk), (c.0, c.1, thk), "PART");
        bld.add_tri((a.0, a.1, 0.0), (c.0, c.1, 0.0), (b.0, b.1, 0.0), "PART");
    }
    for ring in std::iter::once(&op).chain(hp.iter()) {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            bld.add_quad((a.0, a.1, 0.0), (b.0, b.1, 0.0), (b.0, b.1, thk), (a.0, a.1, thk), "PART");
        }
    }
    let [x0, y0, x1, y1] = crate::patterns::cutouts::path_bbox(&outline);
    Ok(bld.mesh("dxf_part", KIND_TRUE, vec![("width", f(x1 - x0)), ("length", f(y1 - y0)), ("thickness", f(thk)), ("holes", json!(holes.len()))]))
}

fn mesh_flex(item: &Item) -> Res<Mesh3D> {
    let w = fnum(item, &["width"], 20.0);
    let d = fnum(item, &["depth"], 12.0);
    let band = match given(fit(item).get("band_width")) {
        None => crate::patterns::flex_section::BAND_WIDTH_DEFAULT,
        Some(v) => pyf(v)?,
    };
    let mut bld = B::default();
    rect_box(&mut bld, (-w / 2.0, -d / 2.0, 0.0), (w, d, band), "BAND-A", None);
    Ok(bld.mesh(
        "flex_section",
        KIND_TRUE,
        vec![
            ("opening_a", f2(w, d)),
            ("band_width", f(band)),
            ("warnings", json!(["VERIFY: placeholder value - band_width default from flex_section.BAND_WIDTH_WEAK_DEFAULT; not checked against a cut part."])),
        ],
    ))
}

// ---------------------------------------------------------------------------------------
// round and flat-oval branches, reducers, ovals, the shoe on a round main
// ---------------------------------------------------------------------------------------

pub(crate) fn ring_quads(bld: &mut B, a: &[V3], b: &[V3], piece: &str) {
    for i in 0..a.len() - 1 {
        bld.add_quad(a[i], a[i + 1], b[i + 1], b[i], piece);
    }
}

pub(crate) fn section_ring(s: &Section, z: f64, n: usize, ox: f64, oy: f64) -> Vec<V3> {
    let p = s.perimeter;
    (0..=n)
        .map(|i| {
            let q = s.point(p * i as f64 / n as f64);
            (q.0 + ox, q.1 + oy, z)
        })
        .collect()
}

/// A section built with no standards (the arc constant's stretch exactly 1).
fn plain() -> Standards {
    let mut s = Standards::neutral();
    s.data["geometry"] = json!({"arc_constant": PI / 2.0});
    s
}

fn sec_err(e: String) -> String {
    format!("SectionError: {e}")
}

pub(crate) fn branch_on(bld: &mut B, j: &crate::patterns::round_branch::Junction, length: f64, piece: &str, n: usize, rot: f64, shift: f64) -> Res<()> {
    let (cr, sr) = (rot.cos(), rot.sin());
    let p = j.branch.perimeter;
    let (mut cut, mut top) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let g = p * i as f64 / n as f64;
        let (pp, q) = j.branch.point(g);
        let t = j.at(g).map_err(|e| format!("BranchError: {e}"))?.t;
        for (tt, dst) in [(t, &mut cut), (length, &mut top)] {
            let x = pp * j.ca + tt * j.sa;
            let y = j.e + q;
            let zz = j.z0 - pp * j.sa + tt * j.ca + shift;
            dst.push((x * cr - y * sr, x * sr + y * cr, zz));
        }
    }
    ring_quads(bld, &cut, &top, piece);
    Ok(())
}

pub(crate) fn turn_to_viewer(bld: &mut B) {
    for v in bld.v.iter_mut().chain(bld.n.iter_mut()) {
        *v = (-v.0, -v.1, v.2);
    }
}

fn z_span(j: &crate::patterns::round_branch::Junction, n: usize) -> Res<(f64, f64)> {
    let mut z = Vec::new();
    for i in 0..n {
        z.push(j.at(j.branch.perimeter * i as f64 / n as f64).map_err(|e| format!("BranchError: {e}"))?.z);
    }
    Ok((z.iter().copied().fold(f64::INFINITY, f64::min), z.iter().copied().fold(f64::NEG_INFINITY, f64::max)))
}

fn mesh_round_branch(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    use crate::patterns::round_branch::{BranchKind, Junction, round_branch_fitting};
    let kind = match typ {
        "round_tee" => BranchKind::Tee,
        "round_lateral" => BranchKind::Lateral,
        _ => BranchKind::Cross,
    };
    let res = round_branch_fitting(item, std, kind).map_err(|e| format!("BranchError: {e}"))?;
    let fp = fit(item);
    let d_b = or_f(fp.get("dia"), 8.0)?;
    let d_m = or_f(fp.get("dia2"), 14.0)?;
    let ang = or_f(res.meta.get("angle_deg"), 90.0)?;
    let l = pyf(res.meta.get("main_length").unwrap_or(&Value::Null))?;
    let main = Section::round(d_m, PI, std).map_err(sec_err)?;
    let mut bld = B::default();
    ring_quads(&mut bld, &section_ring(&main, 0.0, 48, 0.0, 0.0), &section_ring(&main, l, 48, 0.0, 0.0), "MAIN");
    let branches: Vec<&crate::blank::Blank> = res.blanks.iter().filter(|b| b.meta.get("piece").and_then(Value::as_str).unwrap_or("").starts_with("BRANCH")).collect();
    let juncs = res.meta.get("junctions").and_then(Value::as_array).cloned().unwrap_or_default();
    for (bl, jd) in branches.iter().zip(&juncs) {
        let br = Section::round(pyf(&jd["dia"])?, PI, std).map_err(sec_err)?;
        let off = or_f(fp.get("branch_offset"), 0.0)?;
        let j = Junction::new(main.clone(), br, ang, off, 0.0).map_err(|e| format!("BranchError: {e}"))?;
        let (lo, hi) = z_span(&j, 24)?;
        let shift = l / 2.0 - (lo + hi) / 2.0;
        let blen = pyf(bl.meta.get("branch_length").unwrap_or(&Value::Null))?;
        branch_on(&mut bld, &j, blen, &bl.name, 48, pyf(&jd["rot"])?, shift)?;
    }
    turn_to_viewer(&mut bld);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("main_dia", f(d_m)), ("branch_dia", f(d_b)), ("angle_deg", f(ang)), ("main_length", f(l))]))
}

pub(crate) fn mesh_ruled(item: &Item, typ: &str) -> Res<Mesh3D> {
    let fp = fit(item);
    let ps = plain();
    let l = fnum(item, &["length"], 8.0);
    let l = if l == 0.0 { 8.0 } else { l };
    let mut ox = or_f(item.get("offset_x"), 0.0)?;
    let mut oy = or_f(item.get("offset_y"), 0.0)?;
    let sec = |r: Result<Section, String>| r.map_err(sec_err);
    let (a, b) = match typ {
        "cone_reducer" | "ecc_cone_reducer" => {
            let d1 = or_f(fp.get("dia"), 14.0)?;
            let d2 = or_f(fp.get("dia2"), 10.0)?;
            let (d1, d2) = (d1.max(d2), d1.min(d2));
            let a = sec(Section::round(d1, 0.0, &ps))?;
            let b = sec(Section::round(d2, 0.0, &ps))?;
            ox = if typ == "ecc_cone_reducer" {
                match given(fp.get("offset")) {
                    Some(v) => pyf(v)?,
                    None => (d1 - d2) / 2.0,
                }
            } else {
                0.0
            };
            oy = 0.0;
            (a, b)
        }
        "oval_to_round" => {
            let a = sec(Section::flat_oval(or_f(item.get("width"), 24.0)?, or_f(item.get("depth"), 12.0)?, None, &ps))?;
            let b = sec(Section::round(or_f(fp.get("dia"), 14.0)?, a.seam_psi(), &ps))?;
            (a, b)
        }
        _ => {
            let (a, w2, d2) = if typ == "oval_reducer" {
                (sec(Section::flat_oval(or_f(item.get("width"), 30.0)?, or_f(item.get("depth"), 12.0)?, None, &ps))?, or_f(item.get("width2"), 24.0)?, or_f(item.get("depth2"), 10.0)?)
            } else {
                (sec(Section::rect(or_f(item.get("width"), 24.0)?, or_f(item.get("depth"), 12.0)?, 3.0 * PI / 2.0, &ps))?, or_f(item.get("width2"), 28.0)?, or_f(item.get("depth2"), 10.0)?)
            };
            let b = if (w2 - d2).abs() > 1e-9 { sec(Section::flat_oval(w2, d2, Some(a.seam_psi()), &ps))? } else { sec(Section::round(w2, a.seam_psi(), &ps))? };
            (a, b)
        }
    };
    let (rul, _) = crate::patterns::ruled::rulings_step(&a, &b, l, ox, oy, 0.002, &[], 6.0).map_err(|e| format!("RuledError: {e}"))?;
    let mut bld = B::default();
    for i in 0..rul.len() - 1 {
        let ((a0, b0), (a1, b1)) = (rul[i], rul[i + 1]);
        bld.add_quad(a0, a1, b1, b0, "BODY");
    }
    Ok(bld.mesh(typ, KIND_TRUE, vec![("length", f(l)), ("offset_x", f(ox)), ("offset_y", f(oy))]))
}

fn mesh_oval(item: &Item, typ: &str) -> Res<Mesh3D> {
    let ps = plain();
    let w = or_f(item.get("width"), 24.0)?;
    let mut d = or_f(item.get("depth"), 12.0)?;
    if (w - d).abs() < 1e-9 {
        d = w * 0.5;
    }
    let fp = fit(item);
    let s = Section::flat_oval(w, d, None, &ps).map_err(sec_err)?;
    let mut bld = B::default();
    match typ {
        "oval_straight" => {
            let l = fnum(item, &["length"], 36.0);
            let l = if l == 0.0 { 36.0 } else { l };
            ring_quads(&mut bld, &section_ring(&s, 0.0, 48, 0.0, 0.0), &section_ring(&s, l, 48, 0.0, 0.0), "OVAL");
            Ok(bld.mesh(typ, KIND_TRUE, vec![("length", f(l))]))
        }
        "oval_cap" => {
            let ring = section_ring(&s, 0.0, 48, 0.0, 0.0);
            for i in 0..ring.len() - 1 {
                bld.add_tri((0.0, 0.0, 0.0), ring[i + 1], ring[i], "PLATE");
            }
            let c = or_f(fp.get("collar"), 0.0)?;
            if c > 0.0 {
                ring_quads(&mut bld, &ring, &section_ring(&s, c, 48, 0.0, 0.0), "COLLAR");
            }
            Ok(bld.mesh(typ, KIND_TRUE, vec![("collar", f(c))]))
        }
        _ => {
            let ang = or_f(fp.get("angle"), 90.0)?;
            let pieces = match fp.get("pieces").filter(|v| truthy(Some(v))) {
                Some(v) => pyf(v)?.trunc() as i64,
                None => 0,
            };
            let pieces = if pieces == 0 { crate::patterns::gap2::gores2::default_pieces(ang) } else { pieces };
            let rc = or_f(fp.get("radius"), 0.0)?;
            let rc = if rc == 0.0 { 1.5 * w } else { rc };
            if pieces < 2 {
                return Err("OvalError: an elbow needs at least 2 pieces (2 = one miter)".into());
            }
            let u = ang.to_radians() / (2 * pieces - 2) as f64;
            let mut spans = Vec::new();
            let mut a0 = 0.0;
            for i in 0..pieces {
                let span = if i == 0 || i == pieces - 1 { u } else { 2.0 * u };
                spans.push((a0, a0 + span, format!("GORE-{}", i + 1)));
                a0 += span;
            }
            let n = 40;
            let p = s.perimeter;
            let sec: Vec<P2> = (0..=n).map(|i| s.point(p * i as f64 / n as f64)).collect();
            let pt = |alpha: f64, uv: P2| {
                let r = rc + uv.0;
                (r * alpha.cos(), r * alpha.sin(), uv.1)
            };
            for (lo, hi, piece) in &spans {
                for k in 0..3 {
                    let aa = lo + (hi - lo) * k as f64 / 3.0;
                    let ab = lo + (hi - lo) * (k + 1) as f64 / 3.0;
                    for i in 0..n {
                        bld.add_quad(pt(aa, sec[i]), pt(ab, sec[i]), pt(ab, sec[i + 1]), pt(aa, sec[i + 1]), piece);
                    }
                }
            }
            Ok(bld.mesh(typ, KIND_TRUE, vec![("radius", f(rc)), ("pieces", json!(pieces)), ("angle_deg", f(ang))]))
        }
    }
}

fn mesh_oval_tee(item: &Item, std: &Standards, typ: &str) -> Res<Mesh3D> {
    use crate::patterns::round_branch::{Junction, oval_tee};
    let ps = plain();
    let mut it = item.clone();
    if typ == "oval_tap" {
        let mut fp = fit(item);
        fp.insert("body".into(), json!(false));
        it.insert("fit_params".into(), Value::Object(fp));
    }
    let res = oval_tee(&it, std).map_err(|e| format!("BranchError: {e}"))?;
    let fp = fit(item);
    let (mw, md) = (or_f(item.get("width"), 30.0)?, or_f(item.get("depth"), 12.0)?);
    let (major, minor) = (mw.max(md), mw.min(md));
    let face = or_s(fp.get("branch_face"), "flat").to_lowercase();
    let main = if face == "flat" { Section::flat_oval(minor, major, None, &ps) } else { Section::flat_oval(major, minor, None, &ps) }.map_err(sec_err)?;
    let d = or_f(fp.get("dia"), 0.0)?;
    let br = if d > 0.0 { Section::round(d, PI, &ps) } else { Section::flat_oval(or_f(fp.get("branch_width"), 16.0)?, or_f(fp.get("branch_depth"), 8.0)?, None, &ps) }.map_err(sec_err)?;
    let j = Junction::new(main.clone(), br, or_f(fp.get("angle"), 90.0)?, or_f(fp.get("branch_offset"), 0.0)?, 0.0).map_err(|e| format!("BranchError: {e}"))?;
    let (lo, hi) = z_span(&j, 24)?;
    let (l, main_piece) = if typ == "oval_tap" { ((hi - lo) + 12.0, "MAIN (not cut)") } else { (or_f(res.meta.get("main_length"), 14.0)?, "MAIN") };
    let shift = l / 2.0 - (lo + hi) / 2.0;
    let mut bld = B::default();
    ring_quads(&mut bld, &section_ring(&main, 0.0, 48, 0.0, 0.0), &section_ring(&main, l, 48, 0.0, 0.0), main_piece);
    let blen = res.blanks.iter().find(|b| b.name == "BRANCH").and_then(|b| b.meta.get("branch_length")).ok_or("IndexError: list index out of range")?;
    branch_on(&mut bld, &j, pyf(blen)?, "BRANCH", 48, 0.0, shift)?;
    turn_to_viewer(&mut bld);
    Ok(bld.mesh(typ, KIND_TRUE, vec![("main_length", f(l))]))
}

fn mesh_shoe_round(item: &Item, std: &Standards) -> Res<Mesh3D> {
    use crate::patterns::round_branch::{Junction, boot_rulings_step, rb_std};
    let ps = plain();
    let fp = fit(item);
    let d = or_f(fp.get("dia"), 8.0)?;
    let mut ang = given_f(&[fp.get("angle_deg")], 45.0)?;
    let s_extra = given_f(&[fp.get("straight_extra")], 4.0)?;
    let dd = or_f(fp.get("trunk_dia"), 0.0)?;
    let style = or_s(fp.get("style"), if dd > 0.0 { "boot" } else { "tilted" }).to_lowercase();
    let r = (dd > 0.0).then_some(dd / 2.0);
    let mut bld = B::default();
    let mut h = 0.0;
    let foot: Vec<f64> = if style == "tilted" && r.is_some() {
        let br = Section::round(d, PI, &ps).map_err(sec_err)?;
        let j = Junction::new(Section::round(dd, PI, &ps).map_err(sec_err)?, br, 90.0 - ang, 0.0, 0.0).map_err(|e| format!("BranchError: {e}"))?;
        let mut tmax = f64::NEG_INFINITY;
        let mut zs = Vec::new();
        for i in 0..48 {
            let smp = j.at(j.branch.perimeter * i as f64 / 48.0).map_err(|e| format!("BranchError: {e}"))?;
            tmax = tmax.max(smp.t);
            zs.push(smp.z);
        }
        branch_on(&mut bld, &j, tmax + s_extra, "SHOE BRANCH", 48, 0.0, 0.0)?;
        zs
    } else {
        let rb = rb_std(std);
        let lead = or_f(fp.get("shoe_lead"), rb.shoe_lead)?;
        h = or_f(fp.get("shoe_height"), rb.shoe_height)?;
        ang = lead.atan2(h).to_degrees();
        let rul = boot_rulings_step(d, h, ang, r, 7.5);
        for i in 0..rul.len() - 1 {
            let ((t0, c0), (t1, c1)) = (rul[i], rul[i + 1]);
            bld.add_quad(c0, c1, t1, t0, "SHOE");
        }
        rul.iter().map(|(_, c)| c.2).collect()
    };
    if let Some(_rr) = r {
        let main = Section::round(dd, PI, &ps).map_err(sec_err)?;
        let lo = foot.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = foot.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        ring_quads(&mut bld, &section_ring(&main, lo - 3.0, 48, 0.0, 0.0), &section_ring(&main, hi + 3.0, 48, 0.0, 0.0), "MAIN (not cut)");
    }
    if !(style == "tilted" && r.is_some()) {
        let x_top = r.unwrap_or(0.0) + h;
        let n = 48;
        for i in 0..n {
            let a0 = 2.0 * PI * i as f64 / n as f64;
            let a1 = 2.0 * PI * (i + 1) as f64 / n as f64;
            let p0 = (x_top, d / 2.0 * a0.sin(), d / 2.0 * a0.cos());
            let p1 = (x_top, d / 2.0 * a1.sin(), d / 2.0 * a1.cos());
            let q0 = (x_top + s_extra, p0.1, p0.2);
            let q1 = (x_top + s_extra, p1.1, p1.2);
            bld.add_quad(p0, p1, q1, q0, "COLLAR");
        }
    }
    Ok(bld.mesh("shoe_tap", KIND_TRUE, vec![("diameter", f(d)), ("angle_deg", f(ang)), ("trunk_dia", f(dd)), ("style", json!(style))]))
}

// ---------------------------------------------------------------------------------------
// the public call
// ---------------------------------------------------------------------------------------

/// The types this module draws as their own solid (the rest are sized boxes).
pub const TRUE_TYPES: &[&str] = &[
    "straight_rect", "transition_rect", "boot_rect", "radius_elbow", "elbow_sq_throat_heel", "drop_cheek_elbow", "square_to_round", "ecc_square_to_round", "ogee_offset", "straight_round", "round_collar",
    "round_coupling", "round_cap", "round_damper", "gore_elbow", "tee_rect", "cross_rect", "rect_tap", "shoe_tap", "box_on_round", "end_cap", "screen_frame", "panel", "blank", "flex_section",
    "offset_pinwheel", "curb_adapter", "curb", "dxf_part", "round_tee", "round_lateral", "round_cross", "cone_reducer", "ecc_cone_reducer", "oval_straight", "oval_elbow", "oval_cap", "oval_tee",
    "oval_tap", "oval_to_round", "oval_reducer", "rect_to_oval",
];

/// "true" or "proxy" for a type.
pub fn mesh_kind_for_type(typ: &str) -> &'static str {
    if TRUE_TYPES.contains(&typ) || crate::patterns::gap2::mesh_types().contains(&typ) { KIND_TRUE } else { KIND_PROXY }
}

fn first_batch(item: &Item, std: &Standards, typ: &str) -> Option<Res<Mesh3D>> {
    Some(match typ {
        "boot_rect" | "transition_rect" => mesh_boot_or_transition(item, std, typ),
        "offset_pinwheel" => {
            let fp = fit(item);
            let off = match fp.get("offset") {
                None => Ok(0.0),
                Some(v) => pyf(v),
            };
            off.and_then(|ox| {
                let mut shim = item.clone();
                shim.insert("type".into(), json!("transition_rect"));
                shim.insert("width2".into(), item.get("width").cloned().unwrap_or(Value::Null));
                shim.insert("depth2".into(), item.get("depth").cloned().unwrap_or(Value::Null));
                shim.insert("offset_x".into(), json!(ox));
                shim.insert("offset_y".into(), json!(0.0));
                shim.shift_remove("fit_params");
                mesh_boot_or_transition(&shim, std, "transition_rect").map(|mut m| {
                    m.typ = typ.into();
                    m
                })
            })
        }
        "gore_elbow" => mesh_gore_elbow(item),
        "straight_round" | "round_collar" | "round_coupling" => mesh_cylinder_type(item, std, typ),
        "round_cap" | "round_damper" => mesh_disc_type(item, std, typ),
        "square_to_round" => mesh_square_to_round(item),
        "ecc_square_to_round" => mesh_ecc_square_to_round(item),
        "radius_elbow" => mesh_radius_elbow(item),
        "elbow_sq_throat_heel" => mesh_sq_throat_heel(item),
        "drop_cheek_elbow" => mesh_drop_cheek(item),
        "ogee_offset" => mesh_ogee(item),
        "tee_rect" | "cross_rect" => mesh_tee_or_cross(item, typ),
        "rect_tap" => mesh_rect_tap(item),
        "shoe_tap" => {
            let fp = fit(item);
            let trunk = or_f(fp.get("trunk_dia"), 0.0);
            match trunk {
                Ok(t) if t > 0.0 || or_s(fp.get("style"), "").to_lowercase() == "boot" => mesh_shoe_round(item, std),
                Ok(_) => mesh_shoe_tap(item),
                Err(e) => Err(e),
            }
        }
        "round_tee" | "round_lateral" | "round_cross" => mesh_round_branch(item, std, typ),
        "cone_reducer" | "ecc_cone_reducer" | "oval_to_round" | "oval_reducer" | "rect_to_oval" => mesh_ruled(item, typ),
        "oval_straight" | "oval_cap" | "oval_elbow" => mesh_oval(item, typ),
        "oval_tee" | "oval_tap" => mesh_oval_tee(item, std, typ),
        "box_on_round" => mesh_box_on_round(item, std),
        "straight_rect" => mesh_straight_rect(item, std),
        "end_cap" => mesh_end_cap(item, std),
        "screen_frame" => mesh_screen_frame(item, std),
        "curb_adapter" => mesh_curb_adapter(item, std),
        "curb" => mesh_curb(item, std),
        "panel" | "blank" => mesh_slab(item, std, typ),
        "dxf_part" => mesh_dxf_part(item, std),
        "flex_section" => mesh_flex(item),
        _ => return None,
    })
}

/// The 3D mesh of one job item (the same item `blanks_for_item` takes). A builder that
/// fails, or a type with no solid, gives a box sized from the item's own fields with the
/// reason.
pub fn mesh_for_item(item: &Item, std: &Standards) -> Mesh3D {
    let typ = item.get("type").filter(|v| truthy(Some(v))).map_or(String::new(), |v| or_s(Some(v), ""));
    if let Some(m) = crate::patterns::gap2::mesh_for(item, std, &typ) {
        return m;
    }
    let size = || {
        let w = fnum(item, &["width", "diameter", "dia"], 12.0);
        let d = fnum(item, &["depth", "diameter", "dia"], w);
        let ln = fnum(item, &["length"], 12.0);
        (w, d, ln)
    };
    let name = if typ.is_empty() { "unknown".to_string() } else { typ.clone() };
    match first_batch(item, std, &typ) {
        Some(Ok(m)) => m,
        Some(Err(e)) => {
            let (w, d, ln) = size();
            proxy_box(&name, w, d, ln, &format!("builder raised {e}"))
        }
        None => {
            let (w, d, ln) = size();
            proxy_box(&name, w, d, ln, "type not in TRUE_TYPES / SUPPORTED_TYPES \u{2014} sized box")
        }
    }
}

/// `mesh_for_item` as the page reads it; `Err` is a second-batch builder's failure (the
/// Python server answers it 500 with the error's type and words).
pub fn mesh_answer(item: &Item, std: &Standards) -> Result<Value, String> {
    let typ = item.get("type").filter(|v| truthy(Some(v))).map_or(String::new(), |v| or_s(Some(v), ""));
    if let Some(m) = crate::patterns::gap2::mesh_try(item, std, &typ) {
        return m.map(|m| m.to_json());
    }
    Ok(mesh_for_item(item, std).to_json())
}
