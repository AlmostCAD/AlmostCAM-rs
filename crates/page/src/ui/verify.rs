//! The verify flash: the classic's dark notice at the bottom left of the preview that says a mid-face
//! split needs a first article and how many pieces it made, with a button to dismiss it and a
//! fourteen-second life. The classic raises it in `applyStockSplit` only, which nothing in its page
//! calls (the face question writes the item's `fsplit` instead), so nothing in this page raises it
//! either; `raise_verify_flash` is the one door, and the words are the classic's.

use super::Page;
use egui::{Align2, Color32, RichText, Ui, vec2};

/// How long it stays up (the classic's 14 seconds).
pub const VERIFY_SECS: f64 = 14.0;
/// The classic's words when the engine named none.
const DEFAULT_WORDS: &str = "mid-face split: VERIFY first article";

/// What the flash says: the engine's first warning (or the default) and the piece count.
pub fn verify_words(first_warning: &str, pieces: usize) -> String {
    let w = if first_warning.is_empty() { DEFAULT_WORDS } else { first_warning };
    if pieces > 0 { format!("{w}  \u{b7}  {pieces} pieces") } else { w.to_string() }
}

impl Page {
    /// Puts the verify flash up for 14 seconds (the live region reads it).
    pub fn raise_verify_flash(&mut self, first_warning: &str, pieces: usize) {
        let words = verify_words(first_warning, pieces);
        self.verify_flash = Some((words, self.now + VERIFY_SECS));
    }

    /// DISMISS (the classic's `onVerifyDismiss`).
    pub fn dismiss_verify_flash(&mut self) {
        self.verify_flash = None;
    }

    /// Draws the flash over the preview, when it is up.
    pub(super) fn verify_flash_ui(&mut self, ui: &mut Ui) {
        let Some((words, until)) = self.verify_flash.clone() else { return };
        if self.now >= until {
            self.verify_flash = None;
            return;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        let mut dismiss = false;
        egui::Area::new(egui::Id::unique("jd-verify-flash"))
            .anchor(Align2::LEFT_BOTTOM, vec2(20.0, -76.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new().fill(Color32::from_rgb(0x3d, 0x2d, 0x1d)).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_max_width(ui.ctx().content_rect().width() * 0.7);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&words).color(Color32::from_rgb(0xff, 0xe8, 0xc7)));
                        if super::labelled_button(ui, "\u{d7}", "Dismiss this message").on_hover_text("Dismiss").clicked() {
                            dismiss = true;
                        }
                    });
                });
            });
        if dismiss {
            self.dismiss_verify_flash();
        }
    }
}
