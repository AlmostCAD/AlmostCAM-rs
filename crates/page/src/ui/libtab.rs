//! The fitting library on the Takeoff and in CHOOSE A FITTING: the tile size, the search, the
//! SHOW buttons, the family buttons and the tiles with their icons and stars; and the keys that
//! rove a row of choices (the classic `onRoveKey`, `onTileKey`).

use super::{Page, labelled_button, text_aria};
use crate::library::{self, Density, FAMILIES, Show};
use egui::{Color32, EventFilter, Id, Key, Modifiers, Rect, RichText, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// A row of choices keeps one place for the keys: the arrows, Home and End move the focus from
/// the choice that has it to its neighbour (the classic `onRoveKey`). Call it after the row.
pub(crate) fn rove(ui: &Ui, ids: &[Id]) {
    let ctx = ui.ctx();
    let Some(i) = ids.iter().position(|id| ctx.memory(|m| m.has_focus(*id))) else {
        return;
    };
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            ids[i],
            EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            },
        )
    });
    let (fwd, back, home, end) = ui.input_mut(|inp| {
        let n = Modifiers::NONE;
        (
            inp.consume_key(n, Key::ArrowRight) | inp.consume_key(n, Key::ArrowDown),
            inp.consume_key(n, Key::ArrowLeft) | inp.consume_key(n, Key::ArrowUp),
            inp.consume_key(n, Key::Home),
            inp.consume_key(n, Key::End),
        )
    });
    let j = if fwd {
        (i + 1).min(ids.len() - 1)
    } else if back {
        i.saturating_sub(1)
    } else if home {
        0
    } else if end {
        ids.len() - 1
    } else {
        return;
    };
    ctx.memory_mut(|m| m.request_focus(ids[j]));
}

/// The tile the arrows reach from tile `i`: left / right by one, Home / End the ends, up / down the
/// nearest tile in the row above / below (the classic `onTileKey`).
pub(crate) fn tile_step(rects: &[Rect], i: usize, key: Key) -> Option<usize> {
    let last = rects.len().checked_sub(1)?;
    match key {
        Key::ArrowRight => Some((i + 1).min(last)),
        Key::ArrowLeft => Some(i.saturating_sub(1)),
        Key::Home => Some(0),
        Key::End => Some(last),
        Key::ArrowDown | Key::ArrowUp => {
            let down = key == Key::ArrowDown;
            let r0 = rects[i];
            let (cx, cy) = (r0.center().x, r0.center().y);
            let mut best: Option<(usize, f32)> = None;
            for (k, r) in rects.iter().enumerate() {
                if k == i {
                    continue;
                }
                let dy = r.center().y - cy;
                if if down { dy <= r0.height() / 2.0 } else { dy >= -r0.height() / 2.0 } {
                    continue;
                }
                let d = dy.abs() * 4.0 + (r.center().x - cx).abs();
                if best.is_none_or(|b| d < b.1) {
                    best = Some((k, d));
                }
            }
            best.map(|b| b.0)
        }
        _ => None,
    }
}

pub(crate) fn star_points(c: egui::Pos2, r: f32) -> Vec<egui::Pos2> {
    (0..10)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            let rr = if k % 2 == 0 { r } else { r * 0.45 };
            pos2(c.x + rr * a.cos(), c.y + rr * a.sin())
        })
        .collect()
}

/// A tile's icon, drawn into `rect` (the classic's 72 by 72 box): each baked path filled the
/// even-odd way (a ring inside a ring is a hole the parts beneath show through) and outlined.
pub(crate) fn draw_icon(p: &egui::Painter, name: &str, rect: Rect) {
    let Some(parts) = library::icon_of(name) else { return };
    let k = rect.width() / 72.0;
    let stroke = egui::Stroke::new(0.55 * k.max(0.5), Color32::from_rgb(0x4a, 0x5a, 0x6c));
    let at = |q: [f32; 2]| pos2(rect.min.x + q[0] * k, rect.min.y + q[1] * k);
    for (rgb, polys) in parts {
        let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let rings: Vec<Vec<[f64; 2]>> = polys.iter().map(|r| r.iter().map(|q| [f64::from(q[0]), f64::from(q[1])]).collect()).collect();
        let mut m = egui::Mesh::default();
        for t in crate::flat::fill_triangles(&rings) {
            let i = m.vertices.len() as u32;
            for q in t {
                m.colored_vertex(at([q[0] as f32, q[1] as f32]), fill);
            }
            m.add_triangle(i, i + 1, i + 2);
        }
        p.add(egui::Shape::mesh(m));
        for poly in polys.iter().filter(|r| r.len() >= 3) {
            p.add(egui::Shape::closed_line(poly.iter().map(|q| at(*q)).collect(), stroke));
        }
    }
}

/// The family button's reader name.
pub(crate) fn family_aria(full: &str) -> String {
    if full == "ALL" {
        "All families".into()
    } else {
        let mut c = full.chars();
        let first: String = c.next().map(|x| x.to_string()).unwrap_or_default();
        format!("{first}{}", c.as_str().to_lowercase())
    }
}

impl Page {
    /// The docked library: tile size, search, SHOW, families and the tiles. On a window narrower
    /// than 900 points it gives way to a FITTINGS button (the classic's phone layout).
    pub(super) fn library(&mut self, ui: &mut Ui) {
        if ui.ctx().content_rect().width() < 900.0 {
            if ui
                .button("FITTINGS")
                .on_hover_text("Open the full fitting picker")
                .clicked()
            {
                self.picker = true;
                self.open_again("CHOOSE A FITTING");
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("FITTING LIBRARY").small().strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if labelled_button(ui, "ALL", "Open the full fitting picker").clicked() {
                    self.picker = true;
                    self.open_again("CHOOSE A FITTING");
                }
                let mut ids = Vec::new();
                for d in Density::EACH.into_iter().rev() {
                    let on = self.lib.density == d;
                    let r = ui.add(egui::Button::selectable(on, d.key()));
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, d.aria()));
                    let r = r.on_hover_text(d.aria());
                    if r.clicked() {
                        self.lib.set_density(d);
                    }
                    ids.push(r.id);
                }
                ids.reverse();
                rove(ui, &ids);
            });
        });
        if let Some(v) = text_aria(
            ui,
            "Find a fitting",
            &self.fit_search,
            "Find a fitting\u{2026} e.g. square bend, boot, takeoff",
            ui.available_width().min(260.0),
        ) {
            self.fit_search = v;
        }
        let picked = self.lib_body(ui, "dock", 320.0);
        if let Some(name) = picked {
            self.pick_fitting(&name);
        }
    }

    /// A tile was picked: the selected item takes the fitting (its row lights).
    pub(super) fn pick_fitting(&mut self, name: &str) {
        self.t.set_fit(name);
        self.flash_sel();
        self.changed();
        self.dxf_on_pick(name);
    }

    /// SHOW, the family buttons and the tiles; the name of the tile clicked.
    pub(super) fn lib_body(&mut self, ui: &mut Ui, salt: &str, max_h: f32) -> Option<String> {
        let mut picked = None;
        ui.push_id(salt, |ui| {
            ui.horizontal(|ui| {
                let mut ids = Vec::new();
                for s in Show::EACH {
                    let on = self.lib.show == s;
                    let r = ui.add(egui::Button::selectable(on, s.label()));
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, s.label()));
                    if r.clicked() {
                        self.lib.show = s;
                    }
                    ids.push(r.id);
                }
                rove(ui, &ids);
            });
            egui::ScrollArea::vertical()
                .id_salt(format!("jd-lib-scroll-{salt}"))
                .max_height(max_h)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            let mut ids = Vec::new();
                            for (full, word) in FAMILIES {
                                let on = self.lib.fam == full;
                                let aria = family_aria(full);
                                let r = ui.add(egui::Button::selectable(on, RichText::new(word).small()));
                                r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, aria.clone()));
                                let r = r.on_hover_text(if full == "ALL" { "All families" } else { full });
                                if r.clicked() {
                                    self.lib.fam = full;
                                }
                                ids.push(r.id);
                            }
                            rove(ui, &ids);
                        });
                        ui.vertical(|ui| {
                            picked = self.tiles(ui, salt);
                        });
                    });
                });
        });
        picked
    }

    /// The tiles that pass the search, family and SHOW, by group; the name of the one clicked.
    pub(super) fn tiles(&mut self, ui: &mut Ui, salt: &str) -> Option<String> {
        let q = self.fit_search.to_lowercase();
        let sel_fit = self
            .t
            .selected()
            .map(|s| s.fit().to_string())
            .unwrap_or_default();
        let rows = self.lib.rows(&q);
        let density = self.lib.density;
        let cols = density.cols();
        let icon_w = density.icon_w();
        let mut picked = None;
        let mut star = None;
        let mut order: Vec<(Id, Rect, &'static str)> = Vec::new();
        ui.push_id(salt, |ui| {
            let gap = 3.0;
            let w = ui.available_width().max(60.0);
            let cell_w = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(40.0);
            for (gi, (cat, tiles)) in rows.iter().enumerate() {
                ui.label(RichText::new(cat.as_str()).small().weak());
                for (ri, row) in tiles.chunks(cols).enumerate() {
                    let font = egui::FontId::proportional(10.5);
                    let galleys: Vec<_> = row
                        .iter()
                        .map(|t| {
                            ui.painter().layout(
                                t.name.to_string(),
                                font.clone(),
                                ui.visuals().text_color(),
                                cell_w - 8.0,
                            )
                        })
                        .collect();
                    let label_h = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max);
                    let cell_h = 4.0 + icon_w + 2.0 + label_h + 4.0;
                    let (row_rect, _) =
                        ui.allocate_exact_size(vec2(w, cell_h + gap), Sense::hover());
                    for (ci, (t, g)) in row.iter().zip(galleys).enumerate() {
                        let rect = Rect::from_min_size(
                            row_rect.min + vec2(ci as f32 * (cell_w + gap), 0.0),
                            vec2(cell_w, cell_h),
                        );
                        let id = ui.scope_id().with((gi, ri, ci, t.name));
                        let r = ui.interact(rect, id, Sense::click());
                        let on = t.name == sel_fit;
                        let name = t.name;
                        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
                        let fav = self.lib.is_fav(name);
                        let p = ui.painter();
                        let v = ui.visuals();
                        let bg = if on {
                            v.selection.bg_fill.gamma_multiply(0.45)
                        } else if r.hovered() {
                            v.widgets.hovered.bg_fill
                        } else {
                            v.extreme_bg_color
                        };
                        let edge = if r.has_focus() {
                            v.selection.stroke.color
                        } else if on {
                            v.selection.bg_fill
                        } else {
                            v.widgets.noninteractive.bg_stroke.color
                        };
                        p.rect_filled(rect, 2.0, bg);
                        p.rect_stroke(rect, 2.0, egui::Stroke::new(if on { 1.5 } else { 1.0 }, edge), egui::StrokeKind::Inside);
                        let irect = Rect::from_min_size(
                            pos2(rect.center().x - icon_w / 2.0, rect.min.y + 4.0),
                            vec2(icon_w, icon_w),
                        );
                        draw_icon(p, name, irect);
                        let tx = pos2(rect.center().x - g.size().x / 2.0, irect.max.y + 2.0);
                        p.galley(tx, g, v.text_color());
                        if t.est {
                            // top right, in the warm word colour, with the classic's tip
                            let mut fmt = egui::TextFormat::simple(egui::FontId::proportional(8.0), v.warn_fg_color);
                            fmt.extra_letter_spacing = 0.08 * 8.0;
                            let tag = p.layout_job(egui::text::LayoutJob::single_section("EST".into(), fmt));
                            let at = pos2(rect.max.x - 3.4 - tag.size().x, rect.min.y + 3.4);
                            let trect = Rect::from_min_size(at, tag.size());
                            p.galley(at, tag, v.warn_fg_color);
                            ui.interact(trect, id.with("est"), Sense::hover()).on_hover_text("Display only - not cut yet");
                        }
                        // the star: a favourite is filled; it is not a tab stop (F on the tile does it)
                        let srect = Rect::from_center_size(pos2(rect.min.x + 9.0, rect.min.y + 9.0), vec2(16.0, 16.0));
                        let sr = ui.interact(
                            srect,
                            id.with("star"),
                            Sense::CLICK,
                        );
                        let aria = if fav {
                            format!("Remove {name} from favorites")
                        } else {
                            format!("Add {name} to favorites")
                        };
                        sr.widget_info(|| WidgetInfo::selected(Role::Button, true, fav, aria.clone()));
                        let sr = sr.on_hover_text(aria);
                        let col = if fav {
                            Color32::from_rgb(0xd9, 0x9a, 0x1c)
                        } else {
                            v.weak_text_color()
                        };
                        let pts = star_points(srect.center(), 6.0);
                        if fav {
                            ui.painter().add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
                        } else {
                            ui.painter().add(egui::Shape::closed_line(pts, egui::Stroke::new(1.0, col)));
                        }
                        let r = r.on_hover_text(library::tile_tip(name));
                        if sr.clicked() {
                            star = Some(name);
                        } else if r.clicked() {
                            picked = Some(name.to_string());
                        }
                        order.push((id, rect, name));
                    }
                }
            }
        });
        // the keys on the tile that has the focus: arrows move by the grid, F the favourite
        let ctx = ui.ctx().clone();
        if let Some(i) = order.iter().position(|o| ctx.memory(|m| m.has_focus(o.0))) {
            ctx.memory_mut(|m| {
                m.set_focus_lock_filter(
                    order[i].0,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                )
            });
            let rects: Vec<Rect> = order.iter().map(|o| o.1).collect();
            for k in [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End] {
                if ui.input_mut(|inp| inp.consume_key(Modifiers::NONE, k)) {
                    if let Some(j) = tile_step(&rects, i, k) {
                        ctx.memory_mut(|m| m.request_focus(order[j].0));
                        ui.scroll_to_rect(rects[j], None);
                    }
                    break;
                }
            }
            if ui.input_mut(|inp| inp.consume_key(Modifiers::NONE, Key::F)) {
                star = Some(order[i].2);
            }
        }
        if let Some(name) = star {
            self.lib.toggle_fav(name);
        }
        picked
    }
}
