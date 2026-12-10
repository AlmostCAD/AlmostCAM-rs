//! HELP > DIAGNOSTICS...: the window that makes the diagnostics package (the classic's
//! `JF.diagnostics` and its `jfDiag` window) with `almostcam_labels::diagnostics`.

use super::Page;
use almostcam_labels::{diagnostics, job_out, page as lpage};
use egui::{RichText, Role, WidgetInfo};
use std::path::PathBuf;

/// What the window holds: where the logs and the standards file are (the program sets them),
/// and what the last package made was.
#[derive(Debug, Clone, Default)]
pub struct Diag {
    pub logs: Option<PathBuf>,
    pub standards: Option<PathBuf>,
    pub open: bool,
    pub err: String,
    /// The file made: its path, size and when.
    pub made: Option<(PathBuf, u64, i64)>,
}

impl Page {
    /// The program tells the page where its log folder and standards file are.
    pub fn set_diag_paths(&mut self, logs: Option<PathBuf>, standards: Option<PathBuf>) {
        self.diag.logs = logs;
        self.diag.standards = standards;
    }

    /// HELP > DIAGNOSTICS...: make the package and open the window.
    pub fn open_diagnostics(&mut self) {
        self.diag.open = true;
        self.open_again("DIAGNOSTICS");
        self.diag.err.clear();
        self.diag.made = None;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let utc = job_out::iso_of_unix(secs);
        let stamp: String = utc.chars().filter(|c| c.is_ascii_digit() || *c == 'T').collect::<String>().replace('T', "-");
        let std = &self.setup.standards;
        let (name, neutral) = self.profile.as_ref().map_or((String::new(), true), |p| (p.name.clone(), p.neutral));
        let env = lpage::PageEnv {
            version: env!("CARGO_PKG_VERSION").into(),
            license: self.license.clone(),
            profile: serde_json::json!({"name": name, "path": "", "neutral": neutral}),
            can_open_folder: crate::files::can_open_folder(),
            first_run: serde_json::json!({"pending": false, "checklist": []}),
        };
        let options = lpage::options(std, &env);
        let versions = diagnostics::versions_info(&env.version, &utc, Some((&name, neutral)));
        // the standards file the program says it reads, else the one the Shop Standards tab holds
        let sp = self.diag.standards.clone().or_else(|| self.shop.path.clone()).unwrap_or_default();
        match diagnostics::build(&self.setup.out_root, &options, &sp, self.diag.logs.as_deref(), &stamp, &versions) {
            Ok(p) => {
                let m = std::fs::metadata(&p).ok();
                let size = m.as_ref().map_or(0, |m| m.len());
                let when = m
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(secs, |d| d.as_secs_f64().round_ties_even() as i64);
                self.diag.made = Some((p, size, when));
            }
            // the classic's words when the engine gives none
            Err(e) => self.diag.err = if e.is_empty() { "The diagnostics could not be made.".into() } else { format!("OSError: {e}") },
        }
    }

    pub(super) fn diag_window(&mut self, ctx: &egui::Context) {
        if !self.diag.open {
            return;
        }
        let mut close = false;
        let (mut folder, mut copy, mut download) = (false, false, false);
        let made = self.diag.made.clone();
        super::chrome::Win::new("DIAGNOSTICS").collapsible(false).default_width(560.0).show(ctx, |ui| {
            if !self.diag.err.is_empty() {
                ui.label(RichText::new(&self.diag.err).color(ui.visuals().error_fg_color));
            } else if let Some((p, size, when)) = &made {
                ui.label("A diagnostics file was written:");
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(format!("{name} \u{b7} {} \u{b7} {}", crate::files::bytes(*size), crate::files::when(*when))).monospace());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("In the folder {}", p.parent().map(|d| d.display().to_string()).unwrap_or_default())).small());
                    let b = ui.small_button("COPY PATH");
                    b.widget_info(|| WidgetInfo::labeled(Role::Button, true, "COPY PATH"));
                    copy = b.clicked();
                });
                ui.label(RichText::new("It holds the program\u{2019}s logs, the version and the PC it runs on, the standards file in use and the settings the engine offers. It never holds a license file or a key. Send it when something goes wrong.").small().weak());
            }
            ui.horizontal(|ui| {
                if made.is_some() && self.diag.err.is_empty() {
                    if crate::files::can_open_folder() && ui.button("OPEN FOLDER").clicked() {
                        folder = true;
                    }
                    if ui.button("CLOSE").clicked() {
                        close = true;
                    }
                    let name = made.as_ref().and_then(|m| m.0.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if super::labelled_button(ui, "DOWNLOAD", &format!("DOWNLOAD {name}")).clicked() {
                        download = true;
                    }
                } else if ui.button(RichText::new("CLOSE").strong()).clicked() {
                    close = true;
                }
            });
        });
        if let Some((p, _, _)) = made {
            if copy {
                ctx.copy_text(p.display().to_string());
                self.t.say("Diagnostics path copied", false);
            }
            if folder {
                self.folder_open(&p);
            }
            if download {
                self.file_download(&p);
            }
        }
        if close {
            self.diag.open = false;
        }
    }

    /// The HELP menu (DIAGNOSTICS... is its one entry here).
    pub(super) fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(RichText::new("HELP").small(), |ui| {
            if ui
                .button("DIAGNOSTICS...")
                .on_hover_text("A zip of the logs, versions and settings to send when something goes wrong")
                .clicked()
            {
                self.open_diagnostics();
                ui.close();
            }
        });
    }
}
