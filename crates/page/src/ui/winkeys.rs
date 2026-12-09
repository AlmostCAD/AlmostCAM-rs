//! Esc closes the top open window (its cancel, no or close), as the classic page's key
//! handler does; with no window open, Esc retires the change toast (its UNDO stays on Ctrl+Z
//! until then). The classic keeps Tab inside the top modal window; this page does not (egui
//! has no focus trap), so Tab can leave a window: said in docs/page-parity.md.

use super::Page;
use egui::{Key, Modifiers};

/// The windows the Esc key can close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Win {
    Picker,
    Run,
    AskRest,
    SavePreset,
    LoadDxf,
    JfAsk,
    SaveJob,
    OpenJob,
    ImportFile,
    Unlock,
    Leave,
    Checklist,
    Diagnostics,
    Designer,
}

impl Page {
    /// The windows that are open, with the title each is made with (the window chrome makes a
    /// window's layer from its title: `chrome::layer_of`).
    fn open_windows(&self) -> Vec<(Win, String)> {
        let mut v = Vec::new();
        if self.picker {
            v.push((Win::Picker, "CHOOSE A FITTING".to_string()));
        }
        if self.run.open {
            v.push((Win::Run, "ADD A STRAIGHT RUN".into()));
        }
        if self.ask_rest.is_some() {
            v.push((Win::AskRest, "GENERATE THE REST?".into()));
        }
        if self.save_preset.is_some() {
            v.push((Win::SavePreset, "SAVE THIS SPECIFICATION".into()));
        }
        if self.dxf_win.is_some() {
            v.push((Win::LoadDxf, "LOAD DXF".into()));
        }
        if let Some(a) = &self.jf.ask {
            v.push((Win::JfAsk, a.title.clone()));
        }
        if self.jf.save.is_some() {
            v.push((Win::SaveJob, "SAVE JOB".into()));
        }
        if self.jf.open {
            v.push((Win::OpenJob, "OPEN A JOB".into()));
        }
        if self.jf.imp.is_some() {
            v.push((Win::ImportFile, "IMPORT JOB FILE".into()));
        }
        if self.shop.confirm {
            v.push((Win::Unlock, "UNLOCK SHOP STANDARDS?".into()));
        }
        if self.shop.leave.is_some() {
            v.push((Win::Leave, self.shop.leave_words().0));
        }
        if self.first.check.is_some() {
            v.push((Win::Checklist, "FIRST-CUT CHECKLIST".into()));
        }
        if self.diag.open {
            v.push((Win::Diagnostics, "DIAGNOSTICS".into()));
        }
        if self.designer.open {
            v.push((Win::Designer, "LABEL DESIGNER".into()));
        }
        v
    }

    /// The window Esc would close: the top one (the last the person used), else the last
    /// of those open.
    pub fn top_window(&self, ctx: &egui::Context) -> Option<Win> {
        let open = self.open_windows();
        let top = ctx.top_layer_id();
        top.and_then(|t| open.iter().find(|(_, title)| super::chrome::layer_of(title, t.id)).map(|(w, _)| *w))
            .or_else(|| open.last().map(|(w, _)| *w))
    }

    /// A window's cancel (its CANCEL, NO or CLOSE).
    pub fn close_window(&mut self, w: Win) {
        match w {
            Win::Picker => self.picker = false,
            Win::Run => self.run.open = false,
            Win::AskRest => self.ask_rest = None,
            Win::SavePreset => self.save_preset = None,
            Win::LoadDxf => self.dxf_win = None,
            Win::JfAsk => self.answer("cancel"),
            Win::SaveJob => {
                self.jf.save = None;
                self.jf.pending = None;
            }
            Win::OpenJob => self.jf.open = false,
            Win::ImportFile => self.jf.imp = None,
            Win::Unlock => self.shop.confirm = false,
            Win::Leave => self.shop.leave = None,
            Win::Checklist => self.first.check = None,
            Win::Diagnostics => self.diag.open = false,
            Win::Designer => self.designer.open = false,
        }
    }

    /// The Esc key: closes the top window; with none open, retires the change toast.
    pub(super) fn esc_key(&mut self, ctx: &egui::Context) {
        // a menu or a list that is open takes the key first
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        if !ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        if let Some(w) = self.top_window(ctx) {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            self.close_window(w);
        } else if self.t.toast.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.t.toast = None;
        }
    }
}
