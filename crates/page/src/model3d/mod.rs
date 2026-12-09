//! The classic page's own 3D models of a fitting, drawn from the fitting's fields (the classic
//! `build3D` and the builders it picks): the screen frame, the elbows, the square to round, the
//! ogee, the boot and the plain straight / transition box. Each builder returns what the classic's
//! returns: faces, seam lines, dimension lines, the A / B badges, notes on the model and the edge
//! words that ride along the model's edges. Every point is rounded to a tenth as the classic's
//! path text is, so a test can hold each builder to the classic's own output.

use crate::preview3d::View;
use crate::units::frac;

pub mod boot;
pub mod boxm;
pub mod ctx;
pub mod fit;
pub mod elbow;
pub mod frame;
pub mod ogee;
pub mod overlay;
pub mod polyelbow;
pub mod s2r;
mod walk;

/// A point on the screen with its depth (the classic's `{ x, y, dd }`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    pub dd: f64,
}

/// A number as JavaScript's `toFixed(1)` writes it: halves round away from zero, and a value that
/// is exactly zero has no sign.
pub fn fx1(v: f64) -> String {
    if v == 0.0 {
        return "0.0".into();
    }
    let mut s = format!("{:.1}", v);
    // Rust rounds an exact half to even, JavaScript to the larger magnitude
    let t = v.abs() * 10.0;
    if t.fract() == 0.5 {
        let up = (t.floor() + 1.0) / 10.0;
        s = format!("{}{:.1}", if v < 0.0 { "-" } else { "" }, up);
    }
    s
}

/// A value rounded to a tenth the way the classic's path text is.
pub fn r1(v: f64) -> f64 {
    fx1(v).parse().unwrap_or(0.0)
}

/// One run of a path: its points (rounded to a tenth) and whether it closes (`Z`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sub {
    pub pts: Vec<[f64; 2]>,
    pub closed: bool,
}

/// A path as the classic writes it: `M x,y L x,y ... Z` for each run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path(pub Vec<Sub>);

impl Path {
    pub fn d(&self) -> String {
        let mut s = String::new();
        for sub in &self.0 {
            s.push('M');
            let p: Vec<String> = sub.pts.iter().map(|q| format!("{:.1},{:.1}", q[0], q[1])).collect();
            s.push_str(&p.join("L"));
            if sub.closed {
                s.push('Z');
            }
        }
        s
    }

    /// One closed run through the points.
    pub fn quad(pts: &[Pt]) -> Path {
        Path(vec![Sub { pts: pts.iter().map(|q| [r1(q.x), r1(q.y)]).collect(), closed: true }])
    }

    /// One open run through the points.
    pub fn poly(pts: &[Pt]) -> Path {
        Path(vec![Sub { pts: pts.iter().map(|q| [r1(q.x), r1(q.y)]).collect(), closed: false }])
    }

    /// The runs of two paths one after the other (the classic joins their text).
    pub fn plus(mut self, o: Path) -> Path {
        self.0.extend(o.0);
        self
    }
}

/// A face of the model: its outline, its fill (none for an outline only) and its edge colour.
#[derive(Debug, Clone, PartialEq)]
pub struct SFace {
    pub path: Path,
    pub fill: Option<String>,
    pub stroke: String,
}

/// The stroke a face has when the builder names none.
pub const FACE_STROKE: &str = "#33465c";

impl SFace {
    pub fn new(path: Path, fill: &str, stroke: Option<&str>) -> SFace {
        SFace { path, fill: Some(fill.to_string()), stroke: stroke.unwrap_or(FACE_STROKE).to_string() }
    }

    /// An outline with no fill (the classic's `fill: 'none'`).
    pub fn outline(path: Path) -> SFace {
        SFace { path, fill: None, stroke: FACE_STROKE.to_string() }
    }
}

/// A seam line: a plain one is the dashed red seam, the frame's wire mesh a thin grey one.
#[derive(Debug, Clone, PartialEq)]
pub struct Seam {
    pub path: Path,
    pub mesh: bool,
}

/// A dimension line with its size word and the field it is keyed to.
#[derive(Debug, Clone, PartialEq)]
pub struct Dim {
    pub path: Path,
    pub label: String,
    pub key: String,
    pub lx: f64,
    pub ly: f64,
}

/// A badge on an end (A orange, B blue).
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub x: f64,
    pub y: f64,
    pub txt: String,
    pub fill: String,
}

/// A note written on the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub x: f64,
    pub y: f64,
    pub txt: String,
}

/// A word that rides along an edge of the model (the classic `edgeLab`).
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeLab {
    pub txt: String,
    /// `seam`, `conn` or `dim`.
    pub kind: String,
    pub ax: f64,
    pub ay: f64,
    pub bx: f64,
    pub by: f64,
    pub nx: f64,
    pub ny: f64,
    pub o: f64,
    pub f: f64,
    pub ang: f64,
    pub len: f64,
}

/// Where the on-model pickers hang: before the A end, after the B end, on the seam.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Anchors {
    pub a_in: Pt,
    pub a_out: Pt,
    pub sm: Pt,
}

/// What a builder makes (the classic's `{ faces, seams, dims, anchors, tags, labels, edgeLabels }`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub faces: Vec<SFace>,
    pub seams: Vec<Seam>,
    pub dims: Vec<Dim>,
    pub anchors: Anchors,
    pub tags: Vec<Tag>,
    pub labels: Vec<Note>,
    pub edge_labels: Vec<EdgeLab>,
    pub warnings: Vec<String>,
}

/// The classic's `mix`: two `#rrggbb` colours blended by `f`.
pub fn mix(c1: &str, c2: &str, f: f64) -> String {
    let h = |c: &str| -> [f64; 3] {
        let p = |i: usize| i64::from_str_radix(c.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
        [p(1), p(3), p(5)]
    };
    let (a, b) = (h(c1), h(c2));
    let mut s = String::from("#");
    for i in 0..3 {
        // JavaScript's Math.round: halves go up
        let v = (a[i] + (b[i] - a[i]) * f + 0.5).floor();
        s.push_str(&format!("{:02x}", v.clamp(0.0, 255.0) as u8));
    }
    s
}

/// The light the faces are shaded by (the classic's `light`).
const LIGHT: [f64; 3] = [0.35, 0.75, 0.55];

/// The turn and tilt of a view as the builders use them.
#[derive(Debug, Clone, Copy)]
pub struct Cam {
    pub ca: f64,
    pub sa: f64,
    pub cb: f64,
    pub sb: f64,
    pub zoom: f64,
}

impl Cam {
    pub fn new(view: &View) -> Cam {
        let (a, b) = (view.turn * std::f64::consts::PI / 180.0, view.tilt * std::f64::consts::PI / 180.0);
        Cam { ca: a.cos(), sa: a.sin(), cb: b.cos(), sb: b.sin(), zoom: view.zoom }
    }

    /// The flat shade of a face with normal `n` in a frame where y is up and the run goes along z
    /// (the box, the elbows, the square to round, the ogee).
    pub fn shade_y_up(&self, n: [f64; 3]) -> String {
        let ll = (LIGHT[0] * LIGHT[0] + LIGHT[1] * LIGHT[1] + LIGHT[2] * LIGHT[2]).sqrt();
        let nx1 = n[0] * self.ca + n[2] * self.sa;
        let nz1 = -n[0] * self.sa + n[2] * self.ca;
        let ny1 = n[1] * self.cb - nz1 * self.sb;
        let nzz = nz1 * self.cb + n[1] * self.sb;
        let dot = ((nx1 * LIGHT[0] + ny1 * LIGHT[1] + nzz * LIGHT[2]) / ll).max(0.0);
        mix("#4d6f94", "#e9eff6", 0.25 + 0.75 * dot)
    }

    /// The same for a frame where z is up (the screen frame, the boot).
    pub fn shade_z_up(&self, n: [f64; 3]) -> String {
        let ll = (LIGHT[0] * LIGHT[0] + LIGHT[1] * LIGHT[1] + LIGHT[2] * LIGHT[2]).sqrt();
        let nx1 = n[0] * self.ca + n[1] * self.sa;
        let ny1 = -n[0] * self.sa + n[1] * self.ca;
        let nz1 = n[2] * self.cb - ny1 * self.sb;
        let dot = ((nx1 * LIGHT[0] + nz1 * LIGHT[1] + (ny1 * self.cb + n[2] * self.sb) * LIGHT[2]) / ll).max(0.0);
        mix("#4d6f94", "#e9eff6", 0.25 + 0.75 * dot)
    }
}

/// A projector from model points to the screen (the builder's own `P`).
pub type Proj<'a> = &'a dyn Fn(f64, f64, f64) -> Pt;

/// The dimension line of the classic's `mk`: the two ends carried out by `off` pixels across the
/// line, a tick at each end and the size word beyond.
pub fn dim_line(dims: &mut Vec<Dim>, a2: Pt, b2: Pt, label: String, off: f64, key: &str) {
    let mut px = -(b2.y - a2.y);
    let mut py = b2.x - a2.x;
    let pl = px.hypot(py);
    let pl = if pl == 0.0 { 1.0 } else { pl };
    px /= pl;
    py /= pl;
    let (mx, my) = ((a2.x + b2.x) / 2.0, (a2.y + b2.y) / 2.0);
    if px * mx + py * my < 0.0 {
        px = -px;
        py = -py;
    }
    let (ea, eb) = (Pt { x: a2.x + px * off, y: a2.y + py * off, dd: 0.0 }, Pt { x: b2.x + px * off, y: b2.y + py * off, dd: 0.0 });
    let t1 = 5.0;
    let tick = |q: Pt| Sub { pts: vec![[r1(q.x - t1), r1(q.y + t1)], [r1(q.x + t1), r1(q.y - t1)]], closed: false };
    let seg = |p: Pt, q: Pt| Sub { pts: vec![[r1(p.x), r1(p.y)], [r1(q.x), r1(q.y)]], closed: false };
    let path = Path(vec![seg(a2, ea), seg(b2, eb), seg(ea, eb), tick(ea), tick(eb)]);
    dims.push(Dim {
        path,
        label,
        key: key.to_string(),
        lx: r1((ea.x + eb.x) / 2.0 + px * 18.0),
        ly: r1((ea.y + eb.y) / 2.0 + py * 18.0 + 4.0),
    });
}

/// The classic's `edgeLab`: one model edge as a word that rides along it, kept upright and pushed
/// to the inside of the model. None when the edge is too short on the screen to carry the word.
pub fn edge_lab(p: Proj, a: [f64; 3], b: [f64; 3], txt: &str, kind: &str, off: Option<f64>, at: Option<f64>) -> Option<EdgeLab> {
    let (pa, pb) = (p(a[0], a[1], a[2]), p(b[0], b[1], b[2]));
    let (mut dx, mut dy) = (pb.x - pa.x, pb.y - pa.y);
    let len = dx.hypot(dy);
    let need = 8.0 + 4.6 * txt.chars().count() as f64 * if kind == "dim" { 0.62 } else { 0.55 };
    if len < need.min(46.0) {
        return None;
    }
    if dx < 0.0 {
        dx = -dx;
        dy = -dy;
    }
    let ang = dy.atan2(dx) * 180.0 / std::f64::consts::PI;
    let ln = if len == 0.0 { 1.0 } else { len };
    let (mut px, mut py) = (-dy / ln, dx / ln);
    let f = at.map_or(0.5, |a| a.clamp(0.15, 0.85));
    let (mx, my) = (pa.x + (pb.x - pa.x) * f, pa.y + (pb.y - pa.y) * f);
    if px * mx + py * my > 0.0 {
        px = -px;
        py = -py;
    }
    Some(EdgeLab {
        txt: txt.to_string(),
        kind: kind.to_string(),
        ax: pa.x,
        ay: pa.y,
        bx: pb.x,
        by: pb.y,
        nx: px,
        ny: py,
        o: off.unwrap_or(11.0),
        f,
        ang,
        len,
    })
}

/// The classic's `seamFaceLab`: a seam name written just inside one face of a seam corner.
pub fn seam_face_lab(p: Proj, a: [f64; 3], b: [f64; 3], u: [f64; 3], room: f64, txt: Option<&str>, at: Option<f64>) -> Option<EdgeLab> {
    let txt = txt.filter(|t| !t.is_empty())?;
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    let (p0, p1) = (p(m[0], m[1], m[2]), p(m[0] + u[0], m[1] + u[1], m[2] + u[2]));
    let px_in = (p1.x - p0.x).hypot(p1.y - p0.y);
    if px_in.is_nan() || px_in <= 1e-6 {
        return None;
    }
    let dd = (10.0 / px_in).min(room.max(0.0) * 0.4);
    let mv = |q: [f64; 3]| [q[0] + u[0] * dd, q[1] + u[1] * dd, q[2] + u[2] * dd];
    edge_lab(p, mv(a), mv(b), txt, "seam", Some(0.0), at)
}

/// The A and B badges, the one nearer the viewer last (the classic sorts them by depth).
pub fn ab_tags(tag_a: Pt, tag_b: Pt) -> Vec<Tag> {
    let mut v = vec![
        (tag_a.dd, Tag { x: r1(tag_a.x), y: r1(tag_a.y), txt: "A".into(), fill: "#d9822b".into() }),
        (tag_b.dd, Tag { x: r1(tag_b.x), y: r1(tag_b.y), txt: "B".into(), fill: "#3c6fb0".into() }),
    ];
    // the classic's comparator answers `dd(p) - dd(q)` with the A's depth for the A and the B's for
    // the B, whichever of the two is `p`: for two entries that puts the smaller depth first
    v.sort_by(|p, q| {
        let dp = if p.1.txt == "A" { tag_a.dd } else { tag_b.dd };
        let dq = if q.1.txt == "A" { tag_a.dd } else { tag_b.dd };
        (dp - dq).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    v.into_iter().map(|t| t.1).collect()
}

/// A size as the classic's `frac` writes it.
pub fn f(v: f64) -> String {
    frac(v)
}

/// Which model the preview draws for an item (the classic `build3D`'s choice).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The custom part: a slab of its drawing.
    Dxf,
    /// The boot (U body).
    Boot,
    /// The engine's own mesh of the fitting (the curbs, and the tiles whose model the engine builds).
    EngineMesh,
    Frame,
    /// A square elbow: its cheek outline extruded.
    SqElbow,
    /// A radius elbow swept round its throat.
    Elbow,
    S2r,
    Ogee,
    /// The plain straight or transition box.
    Box,
}

/// Tiles whose 3D the engine builds (the classic `tmesh` and `mesh` flags): the curbs, every
/// gap2 tile, the flat ovals, the round tees and the few named ones.
pub fn engine_mesh_tile(t: &crate::catalog::Tile) -> bool {
    matches!(t.family, "curb" | "curbadp" | "gap2" | "oval" | "rtee")
        || matches!(t.name, "Round reducer" | "Ecc round reducer" | "Round lateral 45\u{b0}" | "Shoe tap 45\u{b0}" | "Square tee" | "Rect cross")
}

/// The tiles the page draws as a plain box where the engine has no true model of them.
fn box_drawn(t: &crate::catalog::Tile) -> bool {
    !t.boot && !engine_mesh_tile(t) && matches!(t.family, "gore" | "cone" | "rwrap" | "fish" | "disc" | "pants")
}

/// The classic `build3D`'s choice: `mesh_kind` is what the engine's mesh of the item says it is
/// (`true` for the fitting's own model), when it has answered.
pub fn pick(it: &crate::item::Item, mesh_kind: Option<&str>) -> Pick {
    let Some(t) = it.tile() else { return Pick::Box };
    if t.dxf {
        return Pick::Dxf;
    }
    if t.boot {
        return Pick::Boot;
    }
    if matches!(t.family, "curb" | "curbadp") {
        return Pick::EngineMesh;
    }
    if engine_mesh_tile(t) || (box_drawn(t) && mesh_kind == Some("true")) {
        return Pick::EngineMesh;
    }
    if t.family == "frame" {
        return Pick::Frame;
    }
    if t.family == "elbow" {
        return if polyelbow::profile(it, t).is_some() { Pick::SqElbow } else { Pick::Elbow };
    }
    if t.api == "square_to_round" || t.api == "ecc_square_to_round" {
        return Pick::S2r;
    }
    if t.api == "ogee_offset" {
        return Pick::Ogee;
    }
    Pick::Box
}

/// The model of an item as the classic draws it, with what the engine answered for it (its seam
/// map and its mesh); none for the choices drawn from the engine's own mesh or from a drawing.
pub fn scene(it: &crate::item::Item, eng: &ctx::Eng, view: &View, show_dims: bool, mesh: Option<&crate::preview3d::Mesh>) -> Option<Scene> {
    let mesh_kind = mesh.map(|m| m.kind.as_str());
    let cx = ctx::Ctx { it, eng };
    match pick(it, mesh_kind) {
        Pick::Frame => Some(frame::build(frame::FrameIn::of(it), view, show_dims)),
        Pick::SqElbow => {
            let t = it.tile()?;
            Some(polyelbow::build(&cx, &polyelbow::profile(it, t)?, view, show_dims))
        }
        Pick::Elbow => Some(elbow::build(&cx, elbow::ElbowIn::of(it), view, show_dims)),
        Pick::S2r => {
            let t = it.tile()?;
            Some(s2r::build(s2r::S2rIn::of(it, t.api == "ecc_square_to_round", t.seam_on), view, show_dims))
        }
        Pick::Ogee => Some(ogee::build(ogee::OgeeIn::of(it), view, show_dims)),
        Pick::Box => Some(boxm::build(&cx, &boxm::BoxIn::of(it, it.tile()), view, show_dims)),
        Pick::Boot => Some(boot::build(&cx, boot::BootIn::of(it), mesh, view, show_dims)),
        Pick::Dxf | Pick::EngineMesh => None,
    }
}
