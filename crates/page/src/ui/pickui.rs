//! CHOOSE FILE...: a window asks for the system's file dialog and takes the answer
//! (`crate::pick`). The typed FILE line stays for a page without a dialog.

use super::Page;
use crate::pick::{Picked, PickFor, PickReq};
use egui::Ui;

impl Page {
    /// The file dialogs the windows have asked for since the last call; the app shows them.
    pub fn take_picks(&mut self) -> Vec<PickReq> {
        std::mem::take(&mut self.picks)
    }

    /// A dialog's answer: the chosen file goes into the window that asked (and a table is read at
    /// once, as the classic's CHOOSE FILE reads the file it is given).
    pub fn picked(&mut self, what: PickFor, got: Picked) {
        match (what, got) {
            (_, Picked::Cancelled) => {}
            (PickFor::Dxf, Picked::File(p)) => {
                if let Some(w) = &mut self.dxf_win {
                    w.path = p.to_string_lossy().into_owned();
                    w.err.clear();
                }
            }
            (PickFor::JobFile, Picked::File(p)) => {
                if let Some(w) = &mut self.jf.imp {
                    w.path = p.to_string_lossy().into_owned();
                    w.err.clear();
                }
            }
            (PickFor::Table, Picked::File(p)) => {
                if let Some(w) = &mut self.jf.table {
                    w.path = p.to_string_lossy().into_owned();
                }
                self.table_file(&p.to_string_lossy());
            }
            (PickFor::Dxf, Picked::Unavailable(e)) => {
                if let Some(w) = &mut self.dxf_win {
                    w.err = e;
                }
            }
            (PickFor::JobFile, Picked::Unavailable(e)) => {
                if let Some(w) = &mut self.jf.imp {
                    w.err = e;
                }
            }
            (PickFor::Table, Picked::Unavailable(e)) => {
                if let Some(w) = &mut self.jf.table {
                    w.err = e;
                }
            }
        }
    }

    /// The window's request for the dialog (one at a time per window).
    pub(super) fn ask_pick(&mut self, what: PickFor) {
        if self.native_pick && !self.picks.iter().any(|r| r.what == what) {
            self.picks.push(PickReq::new(what));
        }
    }
}

/// CHOOSE FILE... beside the FILE line (nothing when the page has no dialog to ask).
pub(super) fn choose_button(ui: &mut Ui, native: bool, what: &str) -> bool {
    if !native {
        return false;
    }
    let b = ui.button("CHOOSE FILE...");
    let a = format!("Choose {what} with the system's file dialog");
    b.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, true, a.clone()));
    b.clicked()
}
