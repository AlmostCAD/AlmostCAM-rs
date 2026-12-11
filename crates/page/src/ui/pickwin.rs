//! CHOOSE A FITTING: the classic's full picker (its `libOpen` window). The search and the SHOW
//! buttons sit in the head, the families run down the left by their full names (ALL FAMILIES
//! first), and the tiles are wide (a 78 point icon, the name, the tile's own description and the
//! EST tag) in cards of 168 points or more by group, each with its star. A tile picked closes the
//! window; the search has the keyboard when it opens.

use super::libtab::{draw_icon, family_aria, rove, star_points, tile_step};
use super::Page;
use crate::library::{self, FAMILIES, Show};
use egui::{Color32, Context, EventFilter, Id, Key, Modifiers, Rect, RichText, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// The narrowest a tile card is (the classic's `minmax(168px,1fr)`).
const CARD_MIN: f32 = 168.0;
const GAP: f32 = 10.0;
const ICON: f32 = 78.0;

/// How many cards of at least `CARD_MIN` fit a row `w` wide (the grid's `auto-fill`).
pub fn card_columns(w: f32) -> usize {
    (((w + GAP) / (CARD_MIN + GAP)).floor() as usize).max(1)
}

/// A tile's description as the program's font can draw it: the inch and foot marks become the
/// plain quote marks, and a mark the font lacks becomes a question mark (egui refuses to draw one).
fn printable(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '\u{2033}' => '"',
            '\u{2032}' => '\'',
            c if c.is_ascii() || (c as u32) <= 0xff || matches!(c, '\u{2013}' | '\u{2014}' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}' | '\u{2026}') => c,
            _ => '?',
        })
        .collect()
}

impl Page {
    pub(super) fn picker_window(&mut self, ctx: &Context) {
        let seen = Id::unique("jd-picker-seen");
        let first = !ctx.data(|d| d.get_temp::<bool>(seen)).unwrap_or(false);
        ctx.data_mut(|d| d.insert_temp(seen, true));
        let screen = ctx.content_rect();
        let mut open = true;
        let mut picked = None;
        super::chrome::Win::new("CHOOSE A FITTING")
            .open(&mut open)
            .light_dismiss()
            .default_pos(screen.min + vec2(24.0, 24.0))
            .default_size(vec2((screen.width() - 48.0).max(480.0), (screen.height() - 48.0).max(320.0)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.fit_search).hint_text("Find a fitting\u{2026} e.g. square bend, boot, takeoff").desired_width(280.0));
                    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Find a fitting in the picker"));
                    if first {
                        r.request_focus();
                    }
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
                ui.separator();
                let h = (screen.height() - 150.0).max(200.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(150.0);
                        let mut ids = Vec::new();
                        for (full, _) in FAMILIES {
                            let on = self.lib.fam == full;
                            let word = if full == "ALL" { "ALL FAMILIES" } else { full };
                            let aria = family_aria(full);
                            let r = ui.add(egui::Button::selectable(on, RichText::new(word).small()));
                            r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, aria.clone()));
                            if r.clicked() {
                                self.lib.fam = full;
                            }
                            ids.push(r.id);
                        }
                        rove(ui, &ids);
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("jd-picker-scroll").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                        picked = self.wide_tiles(ui);
                    });
                });
            });
        if !open || picked.is_some() {
            ctx.data_mut(|d| d.remove::<bool>(seen));
        }
        if let Some(name) = picked {
            self.pick_fitting(&name);
            open = false;
        }
        self.picker = open;
    }

    /// The wide tiles by group; the name of the one clicked.
    fn wide_tiles(&mut self, ui: &mut Ui) -> Option<String> {
        let q = self.fit_search.to_lowercase();
        let sel_fit = self.t.selected().map(|s| s.fit().to_string()).unwrap_or_default();
        let rows = self.lib.rows(&q);
        let mut picked = None;
        let mut star = None;
        let mut order: Vec<(Id, Rect, &'static str)> = Vec::new();
        let w = ui.available_width().max(CARD_MIN);
        let cols = card_columns(w);
        let cw = ((w - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        for (gi, (cat, tiles)) in rows.iter().enumerate() {
            ui.add_space(6.0);
            ui.label(RichText::new(cat.as_str()).small().weak());
            for (ri, row) in tiles.chunks(cols).enumerate() {
                let v = ui.visuals().clone();
                let lay: Vec<_> = row
                    .iter()
                    .map(|t| {
                        let tip = library::find_of(t.name).map(|f| f.tip).unwrap_or("");
                        let name = ui.painter().layout(t.name.to_string(), egui::FontId::proportional(12.0), v.strong_text_color(), cw - 16.0);
                        let desc = ui.painter().layout(printable(tip), egui::FontId::proportional(10.5), v.weak_text_color(), cw - 16.0);
                        (name, desc)
                    })
                    .collect();
                let name_h = lay.iter().map(|g| g.0.size().y).fold(0.0, f32::max);
                let desc_h = lay.iter().map(|g| g.1.size().y).fold(0.0, f32::max).max(2.0 * 13.0);
                let cell_h = 6.0 + ICON + 4.0 + name_h + 2.0 + desc_h + 6.0;
                let (row_rect, _) = ui.allocate_exact_size(vec2(w, cell_h + GAP), Sense::hover());
                for (ci, (t, (ng, dg))) in row.iter().zip(lay).enumerate() {
                    let rect = Rect::from_min_size(row_rect.min + vec2(ci as f32 * (cw + GAP), 0.0), vec2(cw, cell_h));
                    let id = ui.scope_id().with(("wide", gi, ri, ci, t.name));
                    let r = ui.interact(rect, id, Sense::click());
                    let on = t.name == sel_fit;
                    let name = t.name;
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
                    let fav = self.lib.is_fav(name);
                    let p = ui.painter();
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
                    let irect = Rect::from_min_size(pos2(rect.center().x - ICON / 2.0, rect.min.y + 6.0), vec2(ICON, ICON));
                    draw_icon(p, name, irect);
                    let ny = irect.max.y + 4.0;
                    p.galley(pos2(rect.min.x + 8.0, ny), ng.clone(), v.strong_text_color());
                    p.galley(pos2(rect.min.x + 8.0, ny + name_h + 2.0), dg, v.weak_text_color());
                    if t.est {
                        let tag = p.layout_no_wrap("EST".into(), egui::FontId::proportional(8.5), v.weak_text_color());
                        p.galley(pos2(rect.min.x + 4.0, rect.min.y + 3.0), tag, v.weak_text_color());
                    }
                    let srect = Rect::from_center_size(pos2(rect.max.x - 11.0, rect.min.y + 11.0), vec2(18.0, 18.0));
                    let sr = ui.interact(srect, id.with("star"), Sense::CLICK);
                    let aria = if fav { format!("Remove {name} from favorites") } else { format!("Add {name} to favorites") };
                    sr.widget_info(|| WidgetInfo::selected(Role::Button, true, fav, aria.clone()));
                    let sr = sr.on_hover_text(aria);
                    let col = if fav { Color32::from_rgb(0xd9, 0x9a, 0x1c) } else { v.weak_text_color() };
                    let pts = star_points(srect.center(), 7.0);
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
        if rows.is_empty() {
            ui.label("No fitting matches.");
        }
        let ctx = ui.ctx().clone();
        if let Some(i) = order.iter().position(|o| ctx.memory(|m| m.has_focus(o.0))) {
            ctx.memory_mut(|m| m.set_focus_lock_filter(order[i].0, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() }));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_never_holds_a_mark_the_font_lacks() {
        assert_eq!(printable("12\u{2033} by 8\u{2032} \u{d7} 2 \u{2300}"), "12\" by 8' \u{d7} 2 ?");
    }

    #[test]
    fn the_grid_fits_as_many_cards_as_the_classics_auto_fill() {
        assert_eq!(card_columns(100.0), 1);
        assert_eq!(card_columns(168.0), 1);
        assert_eq!(card_columns(356.0), 2);
        assert_eq!(card_columns(1000.0), 5);
    }
}
