//! The CUT {item} BY HAND window (the classic `segcut` window).

use super::{Page, text};
use crate::segcut;
use egui::{Color32, Pos2, Rect, RichText, Role, Sense, Shape, Stroke, Vec2, WidgetInfo};

const DANGER: Color32 = Color32::from_rgb(0xb0, 0x2a, 0x1c);
const GOOD: Color32 = Color32::from_rgb(0x1d, 0x6b, 0x3c);

impl Page {
    /// `openSegCut`: the window opens on the item's own cut lines and reads its pieces.
    pub fn open_seg_cut(&mut self, id: &str) {
        let Some(mut sc) = self.t.seg_cut_open(id) else { return };
        sc.read(&self.t, &self.setup.standards);
        self.nest.x.seg = Some(sc);
    }

    /// The window's title (it is what the window chrome knows the window by).
    pub(super) fn seg_title(&self, sc: &segcut::SegCut) -> String {
        let fit = self.t.items.iter().find(|i| i.id == sc.id).map(|i| i.fit().to_uppercase()).unwrap_or_default();
        format!("CUT {} {} BY HAND", sc.id, fit)
    }

    pub(super) fn seg_window(&mut self, ctx: &egui::Context) {
        let Some(mut sc) = self.nest.x.seg.take() else { return };
        let std = self.setup.standards.clone();
        let title = self.seg_title(&sc);
        let mut done: Option<Option<bool>> = None; // Some(Some(clear)) saves; Some(None) cancels
        let mut dragging = false;
        super::chrome::Win::new(title).collapsible(false).default_width(760.0).show(ctx, |ui| {
            ui.label(format!(
                "Add cut lines and drag them where the piece should be split. Each cut gets the {} seam from Shop Standards. Every piece must fit the table before the item is cut.",
                segcut::seam_word(&std)
            ));
            if !sc.err.is_empty() {
                ui.label(RichText::new(&sc.err).color(DANGER));
            }
            let Some(base) = sc.base.clone() else {
                ui.label("Reading the pieces\u{2026}");
                return;
            };
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                for b in &base {
                    let n = segcut::lines(&sc.cuts, &b.role);
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{} \u{2014} {} \u{d7} {}", b.role, crate::units::frac(b.w), crate::units::frac(b.h))).strong());
                            let (words, ok) = segcut::res_text(sc.res.get(&b.role), n.len());
                            ui.label(RichText::new(words).small().color(if ok { GOOD } else { DANGER }));
                        });
                        let pad = b.w.max(b.h) * 0.03;
                        let (iw, ih) = (b.w + 2.0 * pad, b.h + 2.0 * pad);
                        let wide = ui.available_width().min(520.0) as f64;
                        let k = (wide / iw).min(300.0 / ih);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new((iw * k) as f32, (ih * k) as f32), Sense::hover());
                        let aria = format!("{} with {} cut line{}", b.role, n.len(), if n.len() == 1 { "" } else { "s" });
                        resp.widget_info(move || WidgetInfo::labeled(Role::Image, true, aria.clone()));
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 0.0, Color32::from_rgb(0xee, 0xf1, 0xf4));
                        let at = |x: f64, y: f64| Pos2::new(rect.left() + ((x + pad) * k) as f32, rect.top() + ((b.h - y + pad) * k) as f32);
                        let ink = Stroke::new(1.0, Color32::from_rgb(0x1d, 0x1f, 0x20));
                        let outline = |pts: &[[f64; 2]]| {
                            let mut v: Vec<Pos2> = pts.iter().map(|q| at(q[0], q[1])).collect();
                            if let Some(f) = v.first().copied() {
                                v.push(f);
                            }
                            Shape::line(v, ink)
                        };
                        p.add(outline(&b.pts));
                        for h in &b.holes {
                            p.add(outline(h));
                        }
                        for (ci, (axis, v)) in n.iter().enumerate() {
                            let (a, z) = if axis == "x" { (at(*v, -pad), at(*v, b.h + pad)) } else { (at(-pad, *v), at(b.w + pad, *v)) };
                            p.line_segment([a, z], Stroke::new(2.0, DANGER));
                            let grab = Rect::from_two_pos(a, z).expand(5.0);
                            let r = ui.interact(grab, ui.make_persistent_id(("seg-line", &b.role, ci)), Sense::drag());
                            let name = if axis == "x" { "Vertical cut line" } else { "Horizontal cut line" };
                            r.widget_info(move || WidgetInfo::labeled(Role::Slider, true, name));
                            if r.dragged() {
                                dragging = true;
                                if let Some(m) = r.interact_pointer_pos() {
                                    let (x, y) = (((m.x - rect.left()) as f64) / k - pad, b.h - (((m.y - rect.top()) as f64) / k - pad));
                                    sc.drag_cut(&b.role, ci, if axis == "x" { x } else { y });
                                }
                            }
                        }
                        let mut drop = None;
                        let mut mv = None;
                        for (ci, (axis, v)) in n.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let label = if axis == "x" {
                                    "Vertical cut \u{2014} inches from the left edge"
                                } else {
                                    "Horizontal cut \u{2014} inches up from the bottom edge"
                                };
                                ui.label(RichText::new(label).small());
                                if let Some(s) = text(ui, label, &crate::units::frac(*v), "", 80.0) {
                                    mv = Some((ci, s));
                                }
                                ui.label(RichText::new("in").small());
                                let x = ui.button("x");
                                x.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Remove this cut line"));
                                if x.clicked() {
                                    drop = Some(ci);
                                }
                            });
                        }
                        if let Some((ci, s)) = mv {
                            sc.move_cut(&b.role, ci, &s);
                        }
                        if let Some(ci) = drop {
                            sc.drop_cut(&b.role, ci);
                        }
                        ui.horizontal(|ui| {
                            if ui.small_button("+ VERTICAL CUT").clicked() {
                                sc.add_cut(&b.role, "x");
                            }
                            if ui.small_button("+ HORIZONTAL CUT").clicked() {
                                sc.add_cut(&b.role, "y");
                            }
                        });
                    });
                }
                if base.is_empty() && sc.err.is_empty() {
                    ui.label("Every piece of this item fits the table \u{2014} nothing to cut.");
                }
            });
            ui.horizontal(|ui| {
                if ui.button("CLEAR CUTS").clicked() {
                    done = Some(Some(true));
                }
                if ui.button("CANCEL").clicked() {
                    done = Some(None);
                }
                if ui.button("SAVE CUTS").clicked() {
                    done = Some(Some(false));
                }
            });
        });
        match done {
            Some(Some(clear)) => {
                let words = self.t.save_seg_cut(&sc.id, &sc.cuts, clear);
                self.nest.announce = words.to_string();
                self.changed();
                return;
            }
            Some(None) => return,
            None => {}
        }
        if sc.stale && !dragging {
            sc.preview(&self.t, &std);
        }
        self.nest.x.seg = Some(sc);
    }
}
