//! The FIRST RUN setup card and the first-cut checklist window of the Shop Standards tab. What
//! they say is `crate::firstrun`'s (the classic page's own words).

use super::stdtab::named_button;
use super::{Page, labelled_button};
use crate::firstrun::Kind;
use egui::{RichText, Role, Ui, WidgetInfo};

impl Page {
    fn neutral_now(&self) -> bool {
        self.profile.as_ref().is_none_or(|p| p.neutral)
    }

    pub(super) fn setup_card(&mut self, ui: &mut Ui) {
        if !self.first.open || !self.first.available() {
            return;
        }
        let (mut print, mut done) = (false, false);
        let mut toggled: Option<String> = None;
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(2.0, ui.visuals().selection.bg_fill)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("FIRST RUN \u{2014} SET UP YOUR SHOP").strong());
                super::stdtab::tag(ui, &self.first.progress(), true);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(RichText::new(self.first.done_label()).strong()).clicked() {
                        done = true;
                    }
                    if named_button(ui, "PRINT CHECKLIST...", "Print the first-cut checklist", true).on_hover_text("Show the first-cut checklist here, to read, copy or print").clicked() {
                        print = true;
                    }
                });
            });
            ui.label(self.first.intro());
            ui.columns(3, |c| {
                let steps = [
                    ("STEP 1 \u{2014} COMPANY & MACHINE", "Unlock editing, then fill the COMPANY / SHOP INFO card below: your shop name and the machine (they print on every label and the header)."),
                    ("STEP 2 \u{2014} COIL & FEEDS", "In NESTING & MACHINE set the coil width, margins and the feed per gauge your table actually runs. SAVE & LOCK writes them to your shop's standards file."),
                    ("STEP 3 \u{2014} FIRST ARTICLES", "Cut one of each family you use, measure it, replace every VERIFY number below with what your machine cut. Tick the box as you go."),
                ];
                for (i, (t, b)) in steps.iter().enumerate() {
                    egui::Frame::group(c[i].style()).show(&mut c[i], |ui| {
                        ui.label(RichText::new(*t).small().strong());
                        ui.label(RichText::new(*b).small());
                    });
                }
            });
            egui::ScrollArea::vertical().id_salt("jd-setup-rows").max_height(260.0).show(ui, |ui| {
                for it in self.first.items() {
                    ui.horizontal(|ui| {
                        let mut on = it.on;
                        let r = ui.add(egui::Checkbox::without_text(&mut on)).on_hover_text("tick when the first article of this family measured right");
                        let a = format!("First article measured: {}", it.label);
                        r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, a.clone()));
                        if r.changed() {
                            toggled = Some(it.key.clone());
                        }
                        ui.add_sized([170.0, 18.0], egui::Label::new(RichText::new(&it.label).strong()).truncate());
                        ui.add_sized([150.0, 18.0], egui::Label::new(RichText::new(&it.key).small().monospace()).truncate());
                        ui.label(RichText::new(&it.vals).small().monospace());
                    });
                }
            });
            ui.label(RichText::new("Nothing on this list is guessed for you: these are the shipped placeholders. The NEUTRAL DEFAULTS banner in the header reads the flags off the standards file and clears itself once your own MEASURED values are in. This guide reopens from the SETUP GUIDE button.").small().weak());
        });
        ui.add_space(6.0);
        if let Some(k) = toggled {
            self.first.toggle(&k);
        }
        if print {
            self.first.open_checklist(&self.setup.standards.data);
        }
        if done {
            let n = self.neutral_now();
            self.first.finish(&self.setup.standards.data.clone(), n);
        }
    }

    /// FIRST-CUT CHECKLIST: the text in a window, to read, copy or print.
    pub(super) fn check_window(&mut self, ctx: &egui::Context) {
        let Some(chk) = self.first.check.clone() else { return };
        let (mut close, mut copy, mut print) = (false, false, false);
        let lines = self.first.lines();
        super::chrome::Win::new("FIRST-CUT CHECKLIST").modal(false).collapsible(false).default_width(680.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(ui.available_width() - 28.0);
                if labelled_button(ui, "\u{d7}", "Close the first-cut checklist").clicked() {
                    close = true;
                }
            });
            if let Err(e) = &chk {
                ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
            }
            egui::ScrollArea::vertical().id_salt("jd-check-doc").max_height(420.0).show(ui, |ui| {
                for (k, t) in &lines {
                    match k {
                        Kind::H1 => {
                            ui.label(RichText::new(t).heading());
                        }
                        Kind::H2 => {
                            ui.add_space(4.0);
                            ui.label(RichText::new(t).strong());
                        }
                        Kind::Li => {
                            ui.horizontal_top(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                                ui.painter().rect_stroke(r, 1.0, egui::Stroke::new(1.0, ui.visuals().text_color()), egui::StrokeKind::Inside);
                                ui.add(egui::Label::new(t).wrap());
                            });
                        }
                        Kind::P => {
                            ui.add(egui::Label::new(t).wrap());
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(if self.first.note.is_empty() { "Read from the standards this app is using now. Tick a line when its first article measures right." } else { self.first.note.as_str() }).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let on = chk.is_ok();
                    if ui.add_enabled(on, egui::Button::new(RichText::new("PRINT").strong())).on_hover_text("The checklist is made into a PDF and opened in your PDF viewer to print").clicked() {
                        print = true;
                    }
                    if ui.add_enabled(on, egui::Button::new("COPY")).clicked() {
                        copy = true;
                    }
                });
            });
        });
        if copy && let Ok(t) = &chk {
            ctx.copy_text(t.clone());
            self.first.note = "Checklist copied \u{2014} paste it where you need it.".into();
        }
        if print && let Ok(t) = &chk {
            let path = self.setup.out_root.join("first_cut_checklist.pdf");
            let plain: String = t.lines().map(|l| l.trim_start_matches('#').trim_start().replace("**", "").replace('`', "")).collect::<Vec<_>>().join("\n");
            let pdf = crate::printpdf::text_pdf("AlmostCAM first-cut checklist", "first-cut checklist", "", &plain);
            let r = std::fs::create_dir_all(&self.setup.out_root).and_then(|()| std::fs::write(&path, pdf));
            self.first.note = match r {
                Ok(()) => match if self.open_files { crate::files::open_file(&path) } else { Err("opening is switched off".to_string()) } {
                    Ok(()) => format!("The checklist is open in your PDF viewer to print \u{2014} the file is {}.", path.display()),
                    Err(e) => format!("Written to {} \u{2014} open it and print it from there. ({e})", path.display()),
                },
                Err(e) => format!("The checklist could not be written ({e}) \u{2014} COPY it instead."),
            };
        }
        if close {
            self.first.close_checklist();
        }
    }
}
