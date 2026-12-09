//! The engine's flat pieces drawn: the thumbnail on an item's row and the BLANK OUTLINES strip
//! under a boot's preview (the classic `thumbD`, `bendD` and `flats`).

use super::Page;
use crate::jobtable::BlankCache;
use almostcam_engine::Standards;
use crate::flat::{Flat, triangulate};
use crate::item::{Item, boot_str};
use egui::{Color32, Pos2, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

/// A piece drawn at `origin` with the scale and place of `Flat::path`: the outline filled with the
/// accent's light tone and stroked, the holes cut out, the bends dashed (the classic svg: the paths
/// fill even-odd).
pub(crate) fn paint_flat(ui: &Ui, origin: Pos2, f: &Flat, k: f64, ox: f64, oy: f64) {
    let at = |p: [f64; 2]| pos2(origin.x + (ox + p[0] * k) as f32, origin.y + (oy + p[1] * k) as f32);
    let v = ui.visuals();
    let fill = v.selection.bg_fill.gamma_multiply(0.25);
    let line = v.selection.stroke.color;
    let painter = ui.painter();
    let poly = |pts: &[[f64; 2]], col: Color32| {
        let mut mesh = egui::Mesh::default();
        for p in pts {
            mesh.colored_vertex(at(*p), col);
        }
        for t in triangulate(pts) {
            mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
        }
        painter.add(Shape::mesh(mesh));
    };
    poly(&f.pts, fill);
    for h in &f.holes {
        poly(h, v.panel_fill);
    }
    let stroke = Stroke::new(1.0, line);
    for ring in std::iter::once(&f.pts).chain(f.holes.iter()) {
        if ring.len() > 1 {
            let mut pts: Vec<Pos2> = ring.iter().map(|p| at(*p)).collect();
            pts.push(pts[0]);
            painter.add(Shape::line(pts, stroke));
        }
    }
    let bend = Stroke::new(0.7, line.gamma_multiply(0.7));
    for b in &f.bends {
        painter.extend(Shape::dashed_line(&[at([b[0], b[1]]), at([b[2], b[3]])], bend, 3.0, 2.5));
    }
}

/// An item's thumbnail: the engine's first piece fitted in a 62 by 36 box (nothing for an item
/// the engine does not cut).
pub(super) fn row_thumb(blanks: &mut BlankCache, std: &Standards, ui: &mut Ui, it: &Item) {
    let (rect, _) = ui.allocate_exact_size(vec2(62.0, 36.0), Sense::hover());
    // the engine's piece, or the classic's own estimate for a tile it does not cut
    let engine = blanks.doc(it, std).and_then(|d| Flat::all(&d).into_iter().next());
    let Some(f) = engine.or_else(|| {
        let seam = |key: &str| {
            let s = std.block("seams").get(key).cloned().unwrap_or_default();
            (s.get("allow_a").and_then(|v| v.as_f64()).unwrap_or(0.0), s.get("allow_b").and_then(|v| v.as_f64()).unwrap_or(0.0))
        };
        crate::estflat::estimate(it, &seam).and_then(|p| p.into_iter().next())
    }) else {
        return;
    };
    if !(f.x > 0.0 && f.h > 0.0) {
        return;
    }
    let (k, ox, oy) = f.thumb_fit();
    paint_flat(ui, rect.min, &f, k, ox, oy);
}

impl Page {
    /// BLANK OUTLINES - THIS ITEM: the pieces the engine cuts a boot from, each with its size
    /// (the classic shows the strip for the boot only). Before the engine has pieces for the item
    /// the strip holds the two placeholders the classic does.
    pub(super) fn blank_strip(&mut self, ui: &mut Ui, sel: &Item) {
        if !sel.tile().is_some_and(|t| t.boot) {
            return;
        }
        let std = self.setup.standards.clone();
        let pieces = self
            .blanks
            .doc(sel, &std)
            .map(|d| Flat::all(&d))
            .unwrap_or_default();
        ui.separator();
        ui.label(RichText::new("BLANK OUTLINES \u{2014} THIS ITEM").small().strong());
        egui::ScrollArea::horizontal()
            .id_salt("jd-flats")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    if pieces.is_empty() {
                        let second = if boot_str(sel) > 0.0 { "PLATE" } else { "SCOOP" };
                        for label in ["U-PIECE", second] {
                            ui.group(|ui| {
                                ui.label(RichText::new(format!("{label} \u{b7} computing\u{2026}")).small());
                                ui.allocate_space(vec2(80.0, 48.0));
                            });
                        }
                    }
                    for p in &pieces {
                        ui.group(|ui| {
                            let label = if p.name.is_empty() { "BLANK".to_string() } else { p.name.replace('_', " ") };
                            ui.label(RichText::new(format!("{label} \u{b7} {}", p.size_words())).small());
                            let (k, w, h) = p.outline_fit();
                            let (rect, _) = ui.allocate_exact_size(vec2(w as f32, h as f32), Sense::hover());
                            paint_flat(ui, rect.min, p, k, 6.0, 6.0);
                        });
                    }
                });
            });
    }
}
