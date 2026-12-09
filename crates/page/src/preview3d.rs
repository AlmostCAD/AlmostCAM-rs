//! The 3D preview of the selected item: the engine's mesh of it (`/api/mesh`) turned and shaded the
//! way the classic page draws an engine mesh (`buildTrueMesh3D`, `perspProject`, `mix`): the view's
//! turn and tilt in degrees, its zoom, flat shading by the face's normal, the faces painted far to
//! near, a face seen from behind drawn in the dark inside colour.

use serde_json::Value;

/// The view buttons' state (the classic `view`: turn 35, tilt 22, zoom 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub turn: f64,
    pub tilt: f64,
    pub zoom: f64,
}

impl Default for View {
    fn default() -> Self {
        View { turn: 35.0, tilt: 22.0, zoom: 1.0 }
    }
}

/// One view button: (word, reader name, turn, tilt); the classic `viewBtns`.
pub const VIEWS: [(&str, &str, f64, f64); 7] = [
    ("ISO", "Isometric", 35.0, 22.0),
    ("FRT", "Front (Side A toward you)", 0.0, 4.0),
    ("BCK", "Back (Side B toward you)", 180.0, 4.0),
    ("LFT", "Left side", -90.0, 4.0),
    ("RGT", "Right side", 90.0, 4.0),
    ("TOP", "Top", 35.0, 78.0),
    ("BTM", "Bottom", 35.0, -78.0),
];

impl View {
    /// The view buttons that are pressed: the classic tests turn and tilt as it does (a turn of 90
    /// and a tilt of 78 press two).
    pub fn on(&self) -> [bool; 7] {
        [
            self.turn == 35.0 && self.tilt == 22.0,
            self.turn == 0.0 && self.tilt == 4.0,
            self.turn == 180.0,
            self.turn == -90.0,
            self.turn == 90.0,
            self.tilt == 78.0,
            self.tilt == -78.0,
        ]
    }

    pub fn set(&mut self, i: usize) {
        self.turn = VIEWS[i].2;
        self.tilt = VIEWS[i].3;
    }

    pub fn rotate(&mut self, deg: f64) {
        self.turn += deg;
    }

    pub fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.2).min(2.2);
    }

    pub fn zoom_out(&mut self) {
        self.zoom = (self.zoom / 1.2).max(0.4);
    }
}

/// The engine's mesh of an item.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<[usize; 3]>,
    pub normals: Vec<[f64; 3]>,
    /// `true` for the fitting's own model, `proxy` for a sized box standing in for it.
    pub kind: String,
    pub warnings: Vec<String>,
}

fn v3(v: &Value) -> Option<[f64; 3]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?])
}

impl Mesh {
    /// The mesh out of the engine's answer; none when it has no vertices or faces.
    pub fn from_doc(d: &Value) -> Option<Mesh> {
        let vertices: Vec<[f64; 3]> = d.get("vertices")?.as_array()?.iter().filter_map(v3).collect();
        let faces: Vec<[usize; 3]> = d
            .get("faces")?
            .as_array()?
            .iter()
            .filter_map(|f| Some([f.get(0)?.as_u64()? as usize, f.get(1)?.as_u64()? as usize, f.get(2)?.as_u64()? as usize]))
            .filter(|f| f.iter().all(|&i| i < vertices.len()))
            .collect();
        let normals = d
            .get("normals")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(v3).collect())
            .unwrap_or_default();
        let warnings = d
            .get("warnings")
            .or_else(|| d.get("meta").and_then(|m| m.get("warnings")))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|w| w.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Some(Mesh {
            vertices,
            faces,
            normals,
            kind: d.get("kind").and_then(Value::as_str).unwrap_or("").to_string(),
            warnings,
        })
    }

    fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut lo = [1e9_f64; 3];
        let mut hi = [-1e9_f64; 3];
        for v in &self.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        if self.vertices.is_empty() {
            return ([-6.0, -6.0, 0.0], [6.0, 6.0, 12.0]);
        }
        (lo, hi)
    }
}

/// A face on the screen, in the preview's 680 by 500 box centred on the origin.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub pts: [[f64; 2]; 3],
    pub fill: [u8; 3],
    /// Depth, the key the faces are painted by (far first).
    pub dd: f64,
}

impl Face {
    /// The classic's path text of the face (`M x,y L x,y L x,y Z`, one decimal).
    pub fn path(&self) -> String {
        let p: Vec<String> = self.pts.iter().map(|q| format!("{:.1},{:.1}", q[0], q[1])).collect();
        format!("M{}Z", p.join("L"))
    }

    /// The fill as `#rrggbb`.
    pub fn colour(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.fill[0], self.fill[1], self.fill[2])
    }
}

/// The classic `mix`: two `#rrggbb` colours blended by `f`.
fn mix(a: [f64; 3], b: [f64; 3], f: f64) -> [u8; 3] {
    // JS `Math.round` rounds halves up
    let r = |x: f64| (x + 0.5).floor().clamp(0.0, 255.0) as u8;
    [r(a[0] + (b[0] - a[0]) * f), r(a[1] + (b[1] - a[1]) * f), r(a[2] + (b[2] - a[2]) * f)]
}

/// The mesh seen from `view`: its faces, far to near, and the lowest screen y of its box (where the
/// size words go under it).
pub fn project(m: &Mesh, view: &View) -> (Vec<Face>, f64) {
    let (lo, hi) = m.bounds();
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1.0);
    let (a, b) = (view.turn.to_radians(), view.tilt.to_radians());
    let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
    let s = view.zoom * 340.0 / span;
    let p = |x: f64, y: f64, z: f64| -> (f64, f64, f64) {
        let (x, y, z) = (x - c[0], y - c[1], z - c[2]);
        let x1 = x * ca + y * sa;
        let y1 = -x * sa + y * ca;
        let z1 = z * cb - y1 * sb;
        let dd = y1 * cb + z * sb;
        (x1 * s, -z1 * s - 10.0, dd)
    };
    let nd = |n: [f64; 3]| (-n[0] * sa + n[1] * ca) * cb + n[2] * sb;
    let light = [0.35_f64, 0.75, 0.55];
    let ll = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let shade = |n: [f64; 3], inside: bool| -> [u8; 3] {
        if inside {
            return [0x3c, 0x4f, 0x63];
        }
        let nx1 = n[0] * ca + n[1] * sa;
        let ny1 = -n[0] * sa + n[1] * ca;
        let nz1 = n[2] * cb - ny1 * sb;
        let dot = ((nx1 * light[0] + nz1 * light[1] + (ny1 * cb + n[2] * sb) * light[2]) / ll).max(0.0);
        mix([0x4d as f64, 0x6f as f64, 0x94 as f64], [0xe9 as f64, 0xef as f64, 0xf6 as f64], 0.25 + 0.75 * dot)
    };
    let mut faces: Vec<Face> = m
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let n = m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            let front = nd(n) > 0.0;
            let nn = if front { n } else { [-n[0], -n[1], -n[2]] };
            let q: Vec<(f64, f64, f64)> = f.iter().map(|&k| p(m.vertices[k][0], m.vertices[k][1], m.vertices[k][2])).collect();
            Face {
                pts: [[q[0].0, q[0].1], [q[1].0, q[1].1], [q[2].0, q[2].1]],
                fill: shade(nn, !front),
                dd: (q[0].2 + q[1].2 + q[2].2) / 3.0,
            }
        })
        .collect();
    faces.sort_by(|u, v| u.dd.partial_cmp(&v.dd).unwrap_or(std::cmp::Ordering::Equal));
    let mut ly = -1e9_f64;
    for (px, py) in [(lo[0], lo[1]), (hi[0], lo[1]), (hi[0], hi[1]), (lo[0], hi[1])] {
        for pz in [lo[2], hi[2]] {
            ly = ly.max(p(px, py, pz).1);
        }
    }
    (faces, ly)
}

/// Where the size words stand: under the shape at its lowest y + 56, never lower than the band the
/// notes cover at the foot of the preview (y 196).
pub fn label_y(lowest: f64) -> f64 {
    (lowest + 56.0).min(196.0)
}

/// A custom part's face on the screen: one or more loops filled together (a hole is a loop).
#[derive(Debug, Clone, PartialEq)]
pub struct Poly {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub fill: [u8; 3],
    /// The edge colour: the fill's own for a wall, a dark line for the top and bottom.
    pub stroke: [u8; 3],
    pub dd: f64,
}

impl Poly {
    /// The classic's path text (`M x,y L x,y ... Z` for each loop, one decimal).
    pub fn path(&self) -> String {
        self.loops
            .iter()
            .map(|lp| {
                let p: Vec<String> = lp.iter().map(|q| format!("{:.1},{:.1}", q[0], q[1])).collect();
                format!("M{}Z", p.join("L"))
            })
            .collect()
    }

    pub fn colour(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.fill[0], self.fill[1], self.fill[2])
    }

    pub fn stroke_colour(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.stroke[0], self.stroke[1], self.stroke[2])
    }
}

/// A drawing's segments as points (the classic `dxfPoly`): a line gives its start, an arc or a
/// circle its points every six degrees.
pub fn dxf_poly(segs: &Value) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for s in segs.as_array().into_iter().flatten() {
        let n = |i: usize| s.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        match s.get(0).and_then(Value::as_str) {
            Some("L") => out.push([n(1), n(2)]),
            kind => {
                let circle = kind == Some("C");
                let (a0, sw) = if circle { (0.0, 360.0) } else { (n(4), n(5) - n(4)) };
                let count = (if circle { 48.0 } else { 2.0_f64 }).max((sw.abs() / 6.0).ceil()) as usize;
                for i in 0..count {
                    let a = (a0 + sw * i as f64 / count as f64).to_radians();
                    out.push([n(1) + n(3) * a.cos(), n(2) + n(3) * a.sin()]);
                }
            }
        }
    }
    out
}

/// A drawing as it lies on the screen: the outline, the holes, its width and its height.
pub type DxfShape = (Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>, f64, f64);

/// The part as drawn on the screen (the classic `dxfShape`): polygons from the lower left corner,
/// the mirror applied; its width and height. None without a drawing.
pub fn dxf_shape(dxf: &Value, turned_over: bool) -> Option<DxfShape> {
    let o = dxf_poly(dxf.get("outline")?);
    if o.is_empty() {
        return None;
    }
    let hs: Vec<Vec<[f64; 2]>> = dxf.get("holes").and_then(Value::as_array).into_iter().flatten().map(dxf_poly).collect();
    let fold = |f: fn(f64, f64) -> f64, k: usize, z: f64| o.iter().map(|p| p[k]).fold(z, f);
    let (x0, x1) = (fold(f64::min, 0, f64::INFINITY), fold(f64::max, 0, f64::NEG_INFINITY));
    let (y0, y1) = (fold(f64::min, 1, f64::INFINITY), fold(f64::max, 1, f64::NEG_INFINITY));
    let mv = |p: &[f64; 2]| [(if turned_over { x0 + x1 - p[0] } else { p[0] }) - x0, p[1] - y0];
    Some((o.iter().map(mv).collect(), hs.iter().map(|h| h.iter().map(mv).collect()).collect(), x1 - x0, y1 - y0))
}

/// The custom part seen from `view` (the classic `buildDxf3D`): a thin slab of the drawing, its
/// walls that face the viewer painted far to near between the bottom and top faces.
pub fn project_dxf(dxf: &Value, turned_over: bool, view: &View) -> Vec<Poly> {
    let Some((outline, holes, w, h)) = dxf_shape(dxf, turned_over) else { return Vec::new() };
    let t = (0.012 * w.max(h)).max(0.06);
    let (a, b) = (view.turn.to_radians(), view.tilt.to_radians());
    let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
    let s = view.zoom * 340.0 / w.max(h).max(1.0);
    let p = |x: f64, y: f64, z: f64| {
        let (x, y, z) = (x - w / 2.0, -(y - h / 2.0), z - t / 2.0);
        let x1 = x * ca + y * sa;
        let y1 = -x * sa + y * ca;
        let z1 = z * cb - y1 * sb;
        ([x1 * s, -z1 * s - 10.0], y1 * cb + z * sb)
    };
    let nd = |n: [f64; 3]| (-n[0] * sa + (-n[1]) * ca) * cb + n[2] * sb;
    let light = [0.35_f64, 0.75, 0.55];
    let ll = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let shade = |n: [f64; 3]| {
        let ny = -n[1];
        let nx1 = n[0] * ca + ny * sa;
        let ny1 = -n[0] * sa + ny * ca;
        let nz1 = n[2] * cb - ny1 * sb;
        let dot = ((nx1 * light[0] + nz1 * light[1] + (ny1 * cb + n[2] * sb) * light[2]) / ll).max(0.0);
        mix([0x4d as f64, 0x6f as f64, 0x94 as f64], [0xe9 as f64, 0xef as f64, 0xf6 as f64], 0.25 + 0.75 * dot)
    };
    let mut loops = vec![outline];
    loops.extend(holes);
    let area2 = |lp: &Vec<[f64; 2]>| {
        lp.iter().enumerate().map(|(i, q)| {
            let r = lp[(i + 1) % lp.len()];
            q[0] * r[1] - r[0] * q[1]
        }).sum::<f64>()
    };
    let mut walls: Vec<Poly> = Vec::new();
    for (li, lp) in loops.iter().enumerate() {
        let sg = if area2(lp) >= 0.0 { 1.0 } else { -1.0 };
        for i in 0..lp.len() {
            let (pa, pb) = (lp[i], lp[(i + 1) % lp.len()]);
            let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
            let ln = dx.hypot(dy);
            let ln = if ln == 0.0 { 1.0 } else { ln };
            let mut n = if sg > 0.0 { [dy / ln, -dx / ln, 0.0] } else { [-dy / ln, dx / ln, 0.0] };
            if li > 0 {
                n = [-n[0], -n[1], 0.0];
            }
            if nd(n) <= 0.02 {
                continue;
            }
            let c = [p(pa[0], pa[1], 0.0), p(pb[0], pb[1], 0.0), p(pb[0], pb[1], t), p(pa[0], pa[1], t)];
            let fill = shade(n);
            walls.push(Poly { loops: vec![c.iter().map(|q| q.0).collect()], fill, stroke: fill, dd: c.iter().map(|q| q.1).sum::<f64>() / 4.0 });
        }
    }
    walls.sort_by(|u, v| u.dd.partial_cmp(&v.dd).unwrap_or(std::cmp::Ordering::Equal));
    let face = |z: f64, nz: f64| Poly {
        loops: loops.iter().map(|lp| lp.iter().map(|q| p(q[0], q[1], z).0).collect()).collect(),
        fill: shade([0.0, 0.0, nz]),
        stroke: [0x2c, 0x3e, 0x50],
        dd: 0.0,
    };
    let mut out = Vec::new();
    if sb < -0.02 {
        out.push(face(0.0, -1.0));
    }
    out.extend(walls);
    if sb > 0.02 {
        out.push(face(t, 1.0));
    }
    out
}
