//! A 3D model as things to paint: the classic's SVG, drawn in egui. The faces (evenodd, so a hole
//! is cut out), the seams (dashed red; a wire mesh's thin grey), the dimension lines, the size
//! words, the edge words that ride along the model's edges and the A / B badges. Everything is
//! computed here, apart from the painter, so a test can read what is drawn.

use crate::model3d::fit::Placed;
use crate::model3d::{Scene, Sub};
use egui::{Color32, Painter, Pos2, Shape, Stroke, pos2, vec2};

/// The classic's colours for the model's own lines and words.
pub const INK: &str = "#1d1f20";
pub const SEAM: &str = "#c23b2c";
pub const MESH_SEAM: &str = "#7b8ca0";
/// An edge word's fill (a dimension's is `INK`).
pub const EDGE_WORD: &str = "#3d4650";
/// The size boxes' chip: the classic's `--color-accent-900`, from its design system's styles.
pub const DIM_CHIP: &str = "#1d2d3d";

/// The classic's `letter-spacing` of a size word and of an edge word, in em.
pub const DIM_SPACING: f32 = 0.04;
pub const EDGE_SPACING: f32 = 0.09;

/// One thing to paint.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    /// A face filled the even-odd way (a ring inside a ring is a hole), as triangles.
    Fill { tris: Vec<[Pos2; 3]>, col: Color32 },
    Line { pts: Vec<Pos2>, w: f32, col: Color32, dash: Option<(f32, f32)> },
    /// A word with its baseline middle at `at`, turned by `angle` degrees about that point, its
    /// letters `spacing` em apart (the classic's `letter-spacing`: 0.04 a size word, 0.09 an edge word).
    Text { at: Pos2, txt: String, size: f32, col: Color32, angle: f32, halo: bool, bold: bool, spacing: f32 },
    Disc { c: Pos2, r: f32, col: Color32 },
}

/// A `#rrggbb` colour.
pub fn hex(c: &str) -> Color32 {
    let p = |i: usize| u8::from_str_radix(c.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    Color32::from_rgb(p(1), p(3), p(5))
}

fn ring(sub: &Sub, at: &impl Fn([f64; 2]) -> Pos2) -> Vec<Pos2> {
    let mut v: Vec<Pos2> = sub.pts.iter().map(|q| at(*q)).collect();
    if sub.closed && let Some(f) = v.first().copied() {
        v.push(f);
    }
    v
}

/// What to paint for a scene in the model box `origin` (its top-left corner) scaled `k` pixels to
/// the model unit, with the edge words as `fit_edge_labels` placed them.
pub fn prims(sc: &Scene, words: &[Placed], origin: Pos2, k: f32, paper: Color32) -> Vec<Prim> {
    let at = |p: [f64; 2]| pos2(origin.x + (p[0] as f32 + 340.0) * k, origin.y + (p[1] as f32 + 250.0) * k);
    let mut out = Vec::new();
    for f in &sc.faces {
        if let Some(fill) = f.fill.as_deref().filter(|c| c.starts_with('#')) {
            let rings: Vec<Vec<[f64; 2]>> = f.path.0.iter().map(|s| s.pts.clone()).collect();
            let tris = crate::flat::fill_triangles(&rings).iter().map(|t| [at(t[0]), at(t[1]), at(t[2])]).collect();
            out.push(Prim::Fill { tris, col: hex(fill) });
        }
        for sub in &f.path.0 {
            out.push(Prim::Line { pts: ring(sub, &at), w: 0.8, col: hex(&f.stroke), dash: None });
        }
    }
    for sm in &sc.seams {
        let (col, w, dash) = if sm.mesh { (hex(MESH_SEAM), 0.7, None) } else { (hex(SEAM), 1.4, Some((6.0 * k, 4.0 * k))) };
        for sub in &sm.path.0 {
            out.push(Prim::Line { pts: ring(sub, &at), w, col, dash });
        }
    }
    for d in &sc.dims {
        for sub in &d.path.0 {
            out.push(Prim::Line { pts: ring(sub, &at), w: 0.9, col: hex(INK), dash: None });
        }
    }
    // the model's own text reads the same size on any screen: 12 px, as the classic's
    for d in &sc.dims {
        out.push(Prim::Text { at: at([d.lx, d.ly]), txt: d.label.clone(), size: 12.0, col: hex(INK), angle: 0.0, halo: true, bold: false, spacing: DIM_SPACING });
    }
    for n in &sc.labels {
        out.push(Prim::Text { at: at([n.x, n.y]), txt: n.txt.clone(), size: 12.0, col: hex(INK), angle: 0.0, halo: true, bold: false, spacing: DIM_SPACING });
    }
    for w in words {
        let dim = w.lab.kind == "dim";
        out.push(Prim::Text {
            at: at([w.x, w.y]),
            txt: w.lab.txt.clone(),
            size: if dim { 12.0 } else { 11.0 },
            col: hex(if dim { INK } else { EDGE_WORD }),
            angle: w.lab.ang as f32,
            halo: true,
            bold: false,
            spacing: if dim { DIM_SPACING } else { EDGE_SPACING },
        });
    }
    for t in &sc.tags {
        let c = at([t.x, t.y]);
        out.push(Prim::Disc { c, r: 10.0, col: hex(&t.fill).gamma_multiply(0.92) });
        out.push(Prim::Text { at: pos2(c.x, c.y + 4.3), txt: t.txt.clone(), size: 12.0, col: paper, angle: 0.0, halo: false, bold: true, spacing: 0.0 });
    }
    out
}

/// Paints the things (the faces' fills first, in their order, as the classic's SVG does).
pub fn paint(p: &Painter, prims: &[Prim], bg: Color32) {
    for pr in prims {
        match pr {
            Prim::Fill { tris, col } => {
                let mut m = egui::Mesh::default();
                for t in tris {
                    let i = m.vertices.len() as u32;
                    for q in t {
                        m.colored_vertex(*q, *col);
                    }
                    m.add_triangle(i, i + 1, i + 2);
                }
                p.add(Shape::mesh(m));
            }
            Prim::Line { pts, w, col, dash } => match dash {
                Some((d, g)) => {
                    p.extend(Shape::dashed_line(pts, Stroke::new(*w, *col), *d, *g));
                }
                None => {
                    p.add(Shape::line(pts.clone(), Stroke::new(*w, *col)));
                }
            },
            Prim::Disc { c, r, col } => {
                p.circle_filled(*c, *r, *col);
            }
            Prim::Text { at, txt, size, col, angle, halo, bold, spacing } => {
                let font = egui::FontId::proportional(*size);
                let a = angle.to_radians();
                let (s, c) = a.sin_cos();
                let one = |col: Color32, off: egui::Vec2| {
                    let mut fmt = egui::TextFormat::simple(font.clone(), col);
                    fmt.extra_letter_spacing = *spacing * *size;
                    // the window's font has no arrow or double prime: written `->` and `"`, as everywhere on this page
                    let g = p.layout_job(egui::text::LayoutJob::single_section(txt.replace('\u{2192}', "->").replace('\u{2033}', "\"").replace('\u{2032}', "'"), fmt));
                    // the baseline's middle (the glyph box's 0.8 down) sits on `at`, the text turned about it
                    let (hx, hy) = (g.size().x / 2.0, g.size().y * 0.8);
                    let corner = *at + off - vec2(hx * c - hy * s, hx * s + hy * c);
                    p.add(egui::epaint::TextShape::new(corner, g, col).with_angle(a));
                };
                if *halo {
                    for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5), (-1.1, -1.1), (1.1, -1.1), (-1.1, 1.1), (1.1, 1.1)] {
                        one(bg, vec2(dx, dy));
                    }
                }
                one(*col, vec2(0.0, 0.0));
                if *bold {
                    one(*col, vec2(0.5, 0.0));
                }
            }
        }
    }
}
