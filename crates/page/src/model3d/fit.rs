//! The classic's `fitEdgeLabels`: the edge words, sized from the model box's scale so they read 11
//! px (12 for a dimension) at any box size, and kept clear of the field boxes on the model, of the
//! badges and notes and of each other: slid along their own edge, or left off when the edge has no
//! clear spot. Seam words are placed first, then connector words, then dimensions.

use super::{EdgeLab, fx1};

/// A box on the screen, turned by `a`: centre, the two axes and the half sizes.
#[derive(Debug, Clone, Copy)]
pub struct Obb {
    cx: f64,
    cy: f64,
    ux: f64,
    uy: f64,
    vx: f64,
    vy: f64,
    hw: f64,
    hh: f64,
}

impl Obb {
    pub fn new(cx: f64, cy: f64, hw: f64, hh: f64, a: f64) -> Obb {
        Obb { cx, cy, ux: a.cos(), uy: a.sin(), vx: -a.sin(), vy: a.cos(), hw, hh }
    }
}

/// A field box on the model, in pixels: centre and size.
#[derive(Debug, Clone, Copy)]
pub struct FieldBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// An edge word placed: the word, its size and halo in model units, and where it sits.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub lab: EdgeLab,
    pub fs: String,
    pub sw: String,
    pub x: f64,
    pub y: f64,
}

impl Placed {
    /// The classic's `transform` text.
    pub fn tf(&self) -> String {
        format!("translate({}px,{}px) rotate({}deg)", fx1(self.x), fx1(self.y), fx1(self.lab.ang))
    }
}

fn apart(a: &Obb, b: &Obb) -> bool {
    for (ax, ay) in [(a.ux, a.uy), (a.vx, a.vy), (b.ux, b.uy), (b.vx, b.vy)] {
        let ra = a.hw * (a.ux * ax + a.uy * ay).abs() + a.hh * (a.vx * ax + a.vy * ay).abs();
        let rb = b.hw * (b.ux * ax + b.uy * ay).abs() + b.hh * (b.vx * ax + b.vy * ay).abs();
        if ((b.cx - a.cx) * ax + (b.cy - a.cy) * ay).abs() > ra + rb {
            return true;
        }
    }
    false
}

/// The unturned box of a badge or a note, for the words to keep clear of.
pub fn fixed_box(cx: f64, cy: f64, hw: f64, hh: f64) -> Obb {
    Obb::new(cx, cy, hw, hh, 0.0)
}

pub fn fit_edge_labels(labels: &[EdgeLab], boxes: &[FieldBox], k: f64, fixed_texts: &[Obb]) -> Vec<Placed> {
    let rank = |l: &EdgeLab| match l.kind.as_str() {
        "seam" => 0,
        "conn" => 1,
        "dim" => 2,
        _ => 3,
    };
    let mut fixed: Vec<Obb> = boxes.iter().map(|b| Obb::new(b.x, b.y, b.w / 2.0 + 3.0, b.h / 2.0 + 3.0, 0.0)).collect();
    fixed.extend_from_slice(fixed_texts);
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by_key(|i| (rank(&labels[*i]), *i));
    let mut kept: Vec<Obb> = Vec::new();
    let mut out = Vec::new();
    for i in order {
        let l = &labels[i];
        let dim = l.kind == "dim";
        let px = if dim { 12.0 } else { 11.0 };
        let fs_u = px / k;
        let w_px = l.txt.chars().count() as f64 * px * if dim { 0.6 } else { 0.66 } + 6.0;
        if l.len * k < w_px {
            continue;
        }
        let a = l.ang * std::f64::consts::PI / 180.0;
        let grow = (fs_u / 9.5).max(1.0);
        let mut tries: Vec<f64> = Vec::new();
        for f in [l.f, 0.32, 0.68, 0.2, 0.8] {
            if !tries.contains(&f) {
                tries.push(f);
            }
        }
        for f in tries {
            let (mx, my) = (l.ax + (l.bx - l.ax) * f, l.ay + (l.by - l.ay) * f);
            let x = mx + l.nx * l.o * grow;
            let y = my + l.ny * l.o * grow + 0.32 * fs_u;
            let (cx_u, cy_u) = (x + 0.35 * fs_u * a.sin(), y - 0.35 * fs_u * a.cos());
            let b = Obb::new((cx_u + 340.0) * k, (cy_u + 250.0) * k, w_px / 2.0, px * 0.62, a);
            let clear = Obb { hw: b.hw + 4.0, hh: b.hh + 3.0, ..b };
            if fixed.iter().all(|o| apart(&b, o)) && kept.iter().all(|o| apart(&clear, o)) {
                kept.push(b);
                out.push(Placed { lab: l.clone(), fs: format!("{:.2}", fs_u), sw: format!("{:.2}", 3.0 / k), x, y });
                break;
            }
        }
    }
    out
}
