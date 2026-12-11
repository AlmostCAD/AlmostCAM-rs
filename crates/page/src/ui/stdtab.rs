//! The Shop Standards tab: the head (state, unsaved words, UNLOCK EDITING..., CANCEL,
//! SAVE & LOCK), the message line with UNDO, and a card of rows for each group of the file.
//! The rows, the checks and the save are `crate::standards`'s (the classic page's own words).

use super::{Page, Tab, labelled_button};
use crate::standards::{self, Flag, fid};
use almostcam_engine::Standards;
use egui::{Align, Key, RichText, Role, TextEdit, Ui, WidgetInfo};
use serde_json::Value;

/// A small tag: filled when it is the page's accent, outlined when it is not.
pub(super) fn tag(ui: &mut Ui, text: &str, accent: bool) {
    let v = ui.visuals();
    let (fill, fg) = if accent { (v.selection.bg_fill, v.selection.stroke.color) } else { (egui::Color32::TRANSPARENT, v.text_color()) };
    let stroke = egui::Stroke::new(1.0, if accent { v.selection.bg_fill } else { v.widgets.noninteractive.fg_stroke.color });
    egui::Frame::new().fill(fill).stroke(stroke).corner_radius(3).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(text).small().strong().color(fg));
    });
}

/// A button that is named for the reader by `aria` and drawn as `words`.
pub(super) fn named_button(ui: &mut Ui, words: &str, aria: &str, enabled: bool) -> egui::Response {
    let r = ui.add_enabled(enabled, egui::Button::new(words));
    let a = aria.to_string();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, a.clone()));
    r
}

/// A colour of the classic's drawings: `#rgb` or `#rrggbb`.
fn thumb_colour(s: &str) -> Option<egui::Color32> {
    let h = s.strip_prefix('#')?;
    let v = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok();
    match h.len() {
        3 => Some(egui::Color32::from_rgb(v(0, 1)? * 17, v(1, 1)? * 17, v(2, 1)? * 17)),
        6 => Some(egui::Color32::from_rgb(v(0, 2)?, v(2, 2)?, v(4, 2)?)),
        _ => None,
    }
}

/// A row's drawing in its 76 by 42 box (the classic's `viewBox`).
fn draw_thumb(ui: &mut Ui, t: &crate::thumbs::Thumb) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(76.0, 42.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, egui::Color32::from_rgb(0xf4, 0xf7, 0xfa));
    p.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(0xdd, 0xe2, 0xe6)), egui::StrokeKind::Inside);
    for path in &t.paths {
        for sub in crate::thumbs::flatten(&path.d) {
            let pts: Vec<egui::Pos2> = sub.iter().map(|q| egui::pos2(rect.min.x + q.0 as f32, rect.min.y + q.1 as f32)).collect();
            if pts.len() < 2 {
                continue;
            }
            if let Some(f) = thumb_colour(&path.fill)
                && pts.len() >= 3
            {
                p.add(egui::Shape::convex_polygon(pts.clone(), f, egui::Stroke::NONE));
            }
            if let Some(c) = thumb_colour(&path.stroke) {
                let st = egui::Stroke::new(path.w as f32, c);
                if path.dash.is_empty() {
                    p.add(egui::Shape::line(pts, st));
                } else {
                    p.extend(egui::Shape::dashed_line(&pts, st, 3.0, 2.0));
                }
            }
        }
    }
}

impl Page {
    /// Go to a tab, asking first when typed, unsaved shop numbers would be left behind.
    pub fn go_tab(&mut self, to: Tab) -> bool {
        if self.tab == Tab::Standards && to != Tab::Standards && !self.shop.locked && !self.shop.dirty_rows().is_empty() {
            self.shop.leave = Some(to);
            return false;
        }
        self.tab = to;
        true
    }

    /// The file the standards are saved to.
    pub fn set_standards_path(&mut self, path: std::path::PathBuf) {
        self.shop.path = Some(path);
    }

    /// The first run: the program's folder (where the engine keeps its marker) and the folder
    /// the page's own choices live in. A first run that is still pending opens the Shop
    /// Standards tab on the setup guide, as the classic page does.
    pub fn set_first_run(&mut self, dir: std::path::PathBuf) {
        self.first.dir = Some(dir);
        self.first.prefs = Some(self.jobs_dir());
        let neutral = self.profile.as_ref().is_none_or(|p| p.neutral);
        if self.first.start(&self.setup.standards.data, neutral) {
            self.tab = Tab::Standards;
        }
    }

    /// The standards the file now holds are the ones the page cuts with: every answer the
    /// engine gave on the old ones (the blanks, the meshes, the cut programs, the nest) is
    /// asked again, as the classic empties its blank caches and posts the job again after a save.
    pub(super) fn apply_standards(&mut self, d: Value) {
        self.setup.standards = Standards { data: d };
        self.blanks = super::BlankCache::default();
        self.meshes.clear();
        self.cut.key.clear();
        self.nest.key.clear();
        self.changed();
    }

    /// The saved specifications go into the standards file (`ui.presets`), as the classic's
    /// `persistPresets` posts the standards it holds with them. A window with no standards file
    /// keeps them for this session only; a file the engine refuses is left as it was.
    pub fn persist_presets(&mut self) {
        let mut d = self.shop.data.clone();
        let Some(o) = d.as_object_mut() else { return };
        let ui = o.entry("ui").or_insert_with(|| serde_json::json!({}));
        if !ui.is_object() {
            *ui = serde_json::json!({});
        }
        ui["presets"] = self.t.presets_value();
        let Some(path) = self.shop.path.clone() else { return };
        let (status, body) = almostcam_labels::standards_save::save_answer(&d, &path);
        if status == 200 && body.get("error").is_none() {
            self.shop.data = d.clone();
            self.setup.standards = Standards { data: d };
        }
    }

    pub(super) fn std_save(&mut self) -> bool {
        match self.shop.save() {
            Some(d) => {
                self.apply_standards(d);
                true
            }
            None => false,
        }
    }

    pub(super) fn standards_tab(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("jd-std-scroll").auto_shrink([false, false]).show(ui, |ui| {
                self.std_head(ui);
                self.std_msg(ui);
                ui.label(RichText::new("Every value below drives the plasma table. MEASURED = confirmed by your shop on cut parts. VERIFY = carried over, not yet confirmed \u{2014} check before relying on it.").small());
                ui.add_space(6.0);
                self.setup_card(ui);
                let order = standards::order(&self.shop.groups);
                for pair in order.chunks(2) {
                    ui.columns(2, |cols| {
                        for (j, gi) in pair.iter().enumerate() {
                            self.std_card(&mut cols[j], *gi);
                        }
                    });
                }
                self.spec_card(ui);
                self.lib_card(ui);
                self.licence_card(ui);
            });
        });
    }

    /// The license card (the classic's, under the library): what the licence allows, and the
    /// PRIVACY line.
    fn licence_card(&mut self, ui: &mut Ui) {
        let v = crate::licence::view(Some(&self.license));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&v.card).small().strong());
            if !v.badge.is_empty() {
                tag(ui, &v.badge, true);
            }
            for (k, val) in &v.rows {
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 18.0], egui::Label::new(RichText::new(k).weak()));
                    ui.label(RichText::new(val).monospace());
                });
            }
            ui.label(RichText::new(&v.help).small().weak());
            ui.separator();
            ui.label(RichText::new(crate::licence::PRIVACY).small().weak());
        });
    }

    fn std_head(&mut self, ui: &mut Ui) {
        let (mut unlock, mut cancel, mut save) = (false, false, false);
        ui.horizontal(|ui| {
            ui.label(RichText::new("SHOP STANDARDS").heading());
            tag(ui, self.shop.state_word(), true);
            if self.shop.dirty_count() > 0 {
                tag(ui, &self.shop.dirty_words(), true);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if self.first.available() && named_button(ui, "SETUP GUIDE", "Setup guide", true).on_hover_text("First-run setup guide and the first-cut checklist").clicked() {
                    self.first.open = true;
                }
                if self.shop.locked {
                    if ui.button("UNLOCK EDITING...").clicked() {
                        unlock = true;
                    }
                } else {
                    if ui.button(RichText::new("SAVE & LOCK").strong()).clicked() {
                        save = true;
                    }
                    if ui.button("CANCEL").on_hover_text(self.shop.cancel_title()).clicked() {
                        cancel = true;
                    }
                }
            });
        });
        if unlock {
            self.shop.confirm = true;
        }
        if cancel {
            self.shop.cancel();
        }
        if save {
            self.std_save();
        }
    }

    fn std_msg(&mut self, ui: &mut Ui) {
        let Some(m) = self.shop.msg.clone() else { return };
        let (mut undo, mut close) = (false, false);
        egui::Frame::new().stroke(egui::Stroke::new(1.0, if m.error { ui.visuals().error_fg_color } else { ui.visuals().widgets.noninteractive.fg_stroke.color })).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let t = RichText::new(&m.text);
                ui.label(if m.error { t.color(ui.visuals().error_fg_color) } else { t });
                if self.shop.undo_ready() && ui.button("UNDO").clicked() {
                    undo = true;
                }
                if labelled_button(ui, "\u{d7}", "Dismiss this message").clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(4.0);
        if undo
            && let Some(d) = self.shop.undo()
        {
            self.apply_standards(d);
        }
        if close {
            self.shop.msg = None;
        }
    }

    /// One card of rows: the group's title and a row for each key.
    fn std_card(&mut self, ui: &mut Ui, gi: usize) {
        let title = self.shop.groups[gi].title.clone();
        let goto = self.shop.goto.as_deref().is_some_and(|p| title.starts_with(p));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut h = egui::CollapsingHeader::new(RichText::new(&title).small().strong()).id_salt(("jd-std-card", gi)).default_open(true);
            if goto {
                h = h.open(Some(true));
            }
            let r = h.show(ui, |ui| {
                let n = self.shop.groups[gi].rows.len();
                let mut ids: Vec<egui::Id> = Vec::new();
                let mut advance = None;
                for ri in 0..n {
                    self.std_row(ui, gi, ri, &mut ids, &mut advance);
                }
                if let Some(i) = advance
                    && let Some(id) = ids.get(i + 1)
                {
                    let id = *id;
                    ui.memory_mut(|m| m.request_focus(id));
                }
            });
            if goto {
                r.header_response.scroll_to_me(Some(Align::Min));
                r.header_response.request_focus();
                self.shop.goto = None;
            }
        });
        ui.add_space(6.0);
    }

    fn std_row(&mut self, ui: &mut Ui, gi: usize, ri: usize, ids: &mut Vec<egui::Id>, advance: &mut Option<usize>) {
        let r = self.shop.groups[gi].rows[ri].clone();
        let id = fid(&r);
        let (err, was, hint) = (self.shop.show_error(&r), self.shop.was(&r), self.shop.hint(&r));
        let locked = self.shop.locked;
        let mut s = r.val.clone();
        let thumb = crate::thumbs::std_thumb(&r.label, &self.shop.groups[gi].title);
        // a row that differs from the file reads on an accent ground with an accent bar at its
        // left (the classic's `data-changed`)
        let changed = !was.is_empty();
        // (the frame is always there, so a row keeps its widget ids while it is typed into)
        let frame = egui::Frame::new()
            .fill(if changed { ui.visuals().selection.bg_fill.gamma_multiply(0.35) } else { egui::Color32::TRANSPARENT })
            .inner_margin(egui::Margin { left: if changed { 8 } else { 0 }, right: 0, top: 0, bottom: 0 });
        let top = ui.cursor().top();
        let shown = frame.show(ui, |ui| {
          ui.vertical(|ui| {
            ui.horizontal(|ui| {
                if thumb.has {
                    draw_thumb(ui, &thumb);
                }
                ui.add_sized([230.0, 20.0], egui::Label::new(&r.label).wrap());
                let w = if r.text { 190.0 } else { 82.0 };
                let mut te = TextEdit::singleline(&mut s).desired_width(w).id_salt(&id);
                if !r.text {
                    te = te.align(egui::Align2::RIGHT_CENTER);
                }
                if !err.is_empty() {
                    te = te.text_color(ui.visuals().error_fg_color);
                }
                // a refused value: a red border and a red tint (the classic's `showErr` field)
                let resp = ui
                    .scope(|ui| {
                        if !err.is_empty() {
                            let bad = ui.visuals().error_fg_color;
                            let v = ui.visuals_mut();
                            v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, bad);
                            v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, bad);
                            v.extreme_bg_color = bad.gamma_multiply(0.12);
                        }
                        ui.add_enabled(!locked, te)
                    })
                    .inner;
                let a = r.label.clone();
                resp.widget_info(|| WidgetInfo::labeled(Role::TextInput, !locked, a.clone()));
                if self.shop.focus.as_deref() == Some(id.as_str()) {
                    resp.request_focus();
                    self.shop.focus = None;
                }
                if resp.lost_focus() {
                    self.shop.touch(&id);
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        *advance = Some(ids.len());
                    }
                }
                ids.push(resp.id);
                ui.add_sized([34.0, 20.0], egui::Label::new(RichText::new(&r.unit).small().weak()));
                match r.flag {
                    Flag::Measured => tag(ui, "MEASURED", true),
                    Flag::Info => tag(ui, "INFO", false),
                    Flag::Verify => tag(ui, "VERIFY", false),
                }
            });
            if !was.is_empty() {
                ui.label(RichText::new(was).small());
            }
            if !hint.is_empty() {
                ui.label(RichText::new(hint).small().weak());
            }
            if !err.is_empty() {
                ui.label(RichText::new(err).small().color(ui.visuals().error_fg_color));
            }
          });
        });
        if changed {
            let bar = egui::Rect::from_min_max(egui::pos2(shown.response.rect.left(), top), egui::pos2(shown.response.rect.left() + 3.4, shown.response.rect.bottom()));
            ui.painter().rect_filled(bar, 0.0, ui.visuals().selection.stroke.color);
        }
        if s != r.val {
            self.shop.groups[gi].rows[ri].val = s;
        }
    }

    /// UNLOCK SHOP STANDARDS? and the question asked on leaving with typed numbers.
    pub(super) fn std_windows(&mut self, ctx: &egui::Context) {
        self.spec_windows(ctx);
        self.check_window(ctx);
        if self.shop.confirm {
            let (mut yes, mut no) = (false, false);
            super::chrome::Win::new("UNLOCK SHOP STANDARDS?").collapsible(false).show(ctx, |ui| {
                ui.label("These allowances, notch dimensions, and feeds drive the plasma table directly. Values marked MEASURED are ones your shop confirmed on cut parts; VERIFY values are placeholders \u{2014} change either only from a first-article measurement.");
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        no = true;
                    }
                    if ui.button(RichText::new("UNLOCK EDITING").strong()).clicked() {
                        yes = true;
                    }
                });
            });
            if yes {
                self.shop.unlock();
            }
            if no {
                self.shop.confirm = false;
            }
        }
        if let Some(to) = self.shop.leave {
            let (title, text, rows) = self.shop.leave_words();
            let (mut stay, mut discard, mut save) = (false, false, false);
            super::chrome::Win::new(title).collapsible(false).show(ctx, |ui| {
                ui.label(text);
                for l in &rows {
                    ui.label(RichText::new(l).small());
                }
                ui.horizontal(|ui| {
                    if ui.button("STAY HERE").clicked() {
                        stay = true;
                    }
                    if named_button(ui, "DISCARD CHANGES", "Discard the changes and go on", true).clicked() {
                        discard = true;
                    }
                    if named_button(ui, "SAVE & LOCK", "Save and lock, then go on", true).clicked() {
                        save = true;
                    }
                });
            });
            if stay {
                self.shop.leave = None;
            }
            if discard {
                self.shop.cancel();
                self.shop.leave = None;
                self.tab = to;
            }
            if save {
                self.shop.leave = None;
                if self.std_save() {
                    self.tab = to;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PageSetup, Takeoff};

    /// A new standards file does not leave the old answers on the screen: the same item is cut
    /// again on a narrower coil and the engine now says it does not fit.
    #[test]
    fn new_standards_ask_the_engine_again() {
        let std = Standards::neutral();
        let mut p = Page::new(PageSetup { standards: std.clone(), out_root: std::env::temp_dir(), templates: None, jobs_dir: std::env::temp_dir() });
        let mut t = Takeoff::new();
        t.set_fit("Blank");
        t.set_field("w", "50");
        t.set_field("len", "70");
        let it = t.selected().cloned().expect("a blank");
        assert!(p.blanks.of(&it, &p.setup.standards.clone()).no_fit.is_empty(), "the 60 inch coil takes it");
        let mut d = std.data;
        d["cam"]["coil_width"] = serde_json::json!(40.0);
        p.apply_standards(d);
        assert!(!p.blanks.of(&it, &p.setup.standards.clone()).no_fit.is_empty(), "a 40 inch coil does not");
    }
}
