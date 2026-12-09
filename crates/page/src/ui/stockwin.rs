//! FACE LARGER THAN STOCK in the page: the amber notice above the model and the window with the
//! same question. The words and rules are `crate::stockask`'s (the classic page's own); nothing
//! changes until a button is pressed.

use super::{Page, Tab};
use crate::stockask::{self, Act, Question};
use egui::{Color32, RichText, Sense, Ui, Vec2};

/// What the question remembers between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StockUi {
    /// The window is open.
    pub open: bool,
    /// The key KEEP AS IS (or OK) was pressed on: that size and construction asks no more.
    pub dismissed: Option<String>,
    /// The key the window opened by itself for, once.
    pub shown: Option<String>,
}

impl Page {
    /// What the selected item asks, if the engine says it will not fit the table.
    pub fn stock_question(&mut self) -> Option<Question> {
        let sel = self.t.selected().cloned()?;
        if self.t.items.is_empty() {
            return None;
        }
        let std = self.setup.standards.clone();
        let bk = self.blanks.of(&sel, &std);
        let (word, width) = stockask::stock_words(&std, &self.t.machine, &self.t.stock);
        stockask::question(
            &sel,
            self.t.item_err(&sel.id),
            &bk,
            width,
            word,
            self.stock.dismissed.as_deref(),
        )
    }

    /// An answer: a seam rule or 4 panels is written on the item, KEEP AS IS and OK stop asking
    /// for this size, WHY opens the window.
    pub fn stock_act(&mut self, q: &Question, act: Act) {
        match act {
            Act::Centered | Act::FullSheet | Act::At => {
                let cur = self.t.selected().map(|i| i.get("fsplit").to_string());
                let next = q
                    .ask
                    .as_ref()
                    .zip(cur)
                    .and_then(|(a, c)| stockask::choose_split(&c, a, act));
                if let Some(v) = next {
                    self.t.set_field("fsplit", &v);
                    self.stock.open = false;
                    self.changed();
                }
            }
            Act::FourPanels => {
                self.t.set_field("construction", "4 panels (tab + pocket)");
                self.stock.open = false;
                self.changed();
            }
            Act::Keep | Act::Ok => {
                self.stock.dismissed = Some(q.key.clone());
                self.stock.open = false;
            }
            Act::Why => self.stock.open = true,
        }
    }

    /// The amber notice above the model, with its answers.
    pub(super) fn stock_notice(&mut self, ui: &mut Ui, q: &Question) {
        if !q.show_notice() {
            return;
        }
        let mut act = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&q.notice.text).color(ui.visuals().warn_fg_color));
            for b in &q.notice.btns {
                if ui.button(b.label()).clicked() {
                    act = Some(*b);
                }
            }
        });
        if let Some(a) = act {
            self.stock_act(q, a);
        }
    }

    /// The window opens by itself for the engine's question, once per size and construction,
    /// never while a field has the keyboard.
    pub(super) fn stock_tick(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Takeoff || self.stock.open || self.window_open() {
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let Some(q) = self.stock_question() else {
            return;
        };
        if q.ask_open && q.sig != self.stock.shown {
            self.stock.shown.clone_from(&q.sig);
            self.stock.open = true;
        }
    }

    pub(super) fn stock_window(&mut self, ctx: &egui::Context) {
        if !self.stock.open {
            return;
        }
        let Some(q) = self.stock_question() else {
            self.stock.open = false;
            return;
        };
        let mut act = None;
        super::chrome::Win::new(q.title.clone())
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(&q.body1);
                for bar in &q.draw {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&bar.label).small());
                        ui.label(RichText::new(&bar.txt).small());
                    });
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width().min(420.0), 14.0),
                        Sense::hover(),
                    );
                    let p = ui.painter();
                    p.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                    p.rect_stroke(
                        rect,
                        0.0,
                        egui::Stroke::new(1.0, ui.visuals().text_color()),
                        egui::StrokeKind::Inside,
                    );
                    for s in &bar.seams {
                        let x = rect.min.x + rect.width() * *s as f32;
                        p.line_segment(
                            [egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
                            egui::Stroke::new(2.0, Color32::from_gray(90)),
                        );
                    }
                }
                ui.label(RichText::new(&q.body2).weak());
                ui.horizontal(|ui| {
                    for b in &q.window_btns {
                        if ui.button(b.label()).clicked() {
                            act = Some(*b);
                        }
                    }
                });
            });
        if let Some(a) = act {
            self.stock_act(&q, a);
        }
    }
}
