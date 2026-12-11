//! The FILE menu and the job files behind it: NEW, OPEN, SAVE, SAVE AS, IMPORT JOB FILE, the
//! recent list, the file's name and its unsaved mark, the autosave and the restore bar
//! (the classic `jobfiles.js`). The files are read and written by the labels crate's stores,
//! the code behind the classic page's `/api/jobs*` routes.

use super::importwin::{Check, ImportReport, TableWin};
use super::{Page, labelled_button};
use crate::jobfile;
use almostcam_labels::stores::{self, Clock, StoreError};
use egui::{Key, Modifiers, RichText, Ui};
use serde_json::{Value, json};
use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A saved job in a list: what the OPEN window and the recent list show.
#[derive(Debug, Clone, PartialEq)]
pub struct JobRow {
    pub name: String,
    /// The name the store opens it by (the file's name without its ending).
    pub stem: String,
    pub job: String,
    pub proj: String,
    pub items: usize,
    pub saved_utc: String,
    pub bytes: u64,
    pub error: String,
}

/// What waits while the unsaved changes are dealt with.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    New,
    Open(String),
    /// What the import read of a file (the document, the questions, the notes), and the
    /// file's name.
    Import(Box<Value>, String),
}

/// A question window: title, lines and buttons (id, words, the one pressed by Enter).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub title: String,
    pub body: Vec<String>,
    pub buttons: Vec<(&'static str, &'static str, bool)>,
    /// What the answer applies to.
    pub what: AskWhat,
    /// A line to type (label, what is typed), as the classic's question window can hold.
    pub input: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AskWhat {
    Unsaved,
    Delete(String),
    Damaged(String),
    DiscardRestore,
    /// ADD A FILLER PLATE: the size typed as width x length.
    FillerPlate,
    /// ADD A FILLER BLANK?: width, length and gauge of the box dragged on the sheet.
    FillerBlank(f64, f64, String),
    /// SHEET NOTE: where the note is pinned.
    Note(usize, f64, f64),
    /// ETCH TEXT: where the text is marked.
    Etch(usize, f64, f64),
}

/// SAVE JOB's window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveWin {
    pub name: String,
    pub err: String,
    /// The name is saved already: REPLACE IT is asked.
    pub ask: bool,
}

/// The autosaved job offered back (the restore bar).
#[derive(Debug, Clone, PartialEq)]
pub struct Restore {
    pub n: usize,
    pub job: String,
    pub when: String,
    pub doc: Value,
}

/// IMPORT JOB FILE's window: the text of a job file, pasted, or a path to read it from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportWin {
    pub path: String,
    pub text: String,
    pub err: String,
}

/// The job files' state on the page.
#[derive(Default)]
pub struct Jf {
    /// The job file this page is ("" = not saved yet) and when it was saved.
    pub name: String,
    pub saved_utc: String,
    /// The content key when the job was last saved or opened (`None`: never, so changed).
    pub saved_key: Option<String>,
    pub open: bool,
    pub list: Vec<JobRow>,
    pub list_err: String,
    pub jobs_dir: String,
    pub recent: Vec<JobRow>,
    pub save: Option<SaveWin>,
    pub ask: Option<Ask>,
    pub pending: Option<Then>,
    pub restore: Option<Restore>,
    pub imp: Option<ImportWin>,
    pub report: Option<ImportReport>,
    /// The engine's check of an import's items, run a few at a time.
    pub check: Option<Check>,
    /// IMPORT A TAKEOFF TABLE's window.
    pub table: Option<TableWin>,
    /// The words of the last autosave ("autosaved 1:29 PM") and what it kept.
    pub autosaved: String,
    pub last_auto: Option<String>,
    pub auto_msg: String,
    pub(super) auto_at: Option<f64>,
    pub archived: bool,
    /// What the last COPY REPORT put on the clipboard.
    pub copied: Option<String>,
}

fn text(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

fn row_of(v: &Value) -> JobRow {
    let file = text(v, "file");
    let ext = stores::job_words().ext.clone();
    let name = text(v, "name");
    let stem = if file.to_lowercase().ends_with(&ext.to_lowercase()) {
        file[..file.len() - ext.len()].to_string()
    } else if !name.is_empty() {
        name.clone()
    } else {
        file.clone()
    };
    JobRow {
        name,
        stem,
        job: text(v, "job"),
        proj: text(v, "proj"),
        items: v["items"].as_u64().unwrap_or(0) as usize,
        saved_utc: text(v, "saved_utc"),
        bytes: v["bytes"].as_u64().unwrap_or(0),
        error: text(v, "error"),
    }
}

/// `1:29 PM`.
pub fn time_of(utc: &str) -> String {
    match when_parts(utc) {
        Some((_, t)) => t,
        None => String::new(),
    }
}

/// `10/09/2026 1:29 PM`.
pub fn when_of(utc: &str) -> String {
    match when_parts(utc) {
        Some((d, t)) => format!("{d} {t}"),
        None => String::new(),
    }
}

fn when_parts(utc: &str) -> Option<(String, String)> {
    let secs = chrono::DateTime::parse_from_rfc3339(utc).ok()?.timestamp();
    let off = almostcam_labels::local_time::offset_at(secs);
    Some((
        almostcam_labels::local_time::day_at(secs, off),
        almostcam_labels::local_time::clock_at(secs, off),
    ))
}

/// `3 items` / `1 item`.
fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// A byte count in words (the classic `bytes`).
pub fn bytes_of(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{} KB", (n as f64 / 1024.0).round().max(1.0))
    } else {
        format!("{:.1} MB", n as f64 / 1024.0 / 1024.0)
    }
}

impl Page {
    pub(super) fn jobs_dir(&self) -> PathBuf {
        self.setup.jobs_dir.clone()
    }

    /// The job has changed since it was saved or opened.
    pub fn job_dirty(&self) -> bool {
        self.jf.saved_key.as_deref() != Some(jobfile::content_key(&self.t).as_str())
    }

    pub(super) fn mark_clean(&mut self) {
        self.jf.saved_key = Some(jobfile::content_key(&self.t));
    }

    /// The saved jobs, newest first (the OPEN window's list and the recent five).
    pub fn load_list(&mut self) {
        let v = stores::list_jobs(&self.jobs_dir());
        self.jf.jobs_dir = text(&v, "dir");
        self.jf.list = v["jobs"]
            .as_array()
            .map(|a| a.iter().map(row_of).collect())
            .unwrap_or_default();
        self.jf.recent = self
            .jf
            .list
            .iter()
            .filter(|j| j.error.is_empty())
            .take(5)
            .cloned()
            .collect();
    }

    /// On start: the autosaved job, when it holds more than a new job (the restore bar).
    pub(super) fn check_restore(&mut self) {
        let v = stores::read_autosave(&self.jobs_dir());
        let doc = &v["doc"];
        let Some(items) = doc["ui"]["items"]
            .as_array()
            .filter(|a| !a.is_empty() || doc["ui"]["items"].is_array())
        else {
            return;
        };
        let mut probe = crate::Takeoff::new();
        if jobfile::apply_doc(&mut probe, doc).is_none()
            || jobfile::content_key(&probe) == jobfile::pristine_key()
        {
            return;
        }
        self.jf.restore = Some(Restore {
            n: items.len(),
            job: Some(text(doc, "job"))
                .filter(|j| !j.is_empty())
                .unwrap_or_else(|| "\u{2014}".into()),
            when: text(doc, "saved_utc"),
            doc: doc.clone(),
        });
    }

    /// `Previous session found from <when> - <n> items, job <job>.`
    pub fn restore_text(r: &Restore) -> String {
        let when = if r.when.is_empty() {
            String::new()
        } else {
            format!(" from {}", when_of(&r.when))
        };
        format!(
            "Previous session found{when} \u{2014} {}, job {}.",
            plural(r.n, "item"),
            r.job
        )
    }

    pub(super) fn said(&mut self, msg: &str, error: bool) {
        self.t.say(msg, error);
    }

    pub(super) fn ask(&mut self, a: Ask) {
        self.jf.ask = Some(a);
    }

    /// Runs `then` now, or after the unsaved changes have been dealt with.
    pub fn guard(&mut self, then: Then) {
        if !self.job_dirty() {
            self.run_then(then);
            return;
        }
        let name = if self.jf.name.is_empty() {
            String::new()
        } else {
            format!("\"{}\" ", self.jf.name)
        };
        self.jf.pending = Some(then);
        self.ask(Ask {
            title: "UNSAVED CHANGES".into(),
            body: vec![
                format!("The job {name}has changes that are not saved."),
                "SAVE keeps them in a job file. DISCARD CHANGES goes on without them.".into(),
            ],
            buttons: vec![
                ("cancel", "CANCEL", false),
                ("discard", "DISCARD CHANGES", false),
                ("save", "SAVE", true),
            ],
            what: AskWhat::Unsaved,
            input: None,
        });
    }

    fn run_then(&mut self, then: Then) {
        match then {
            Then::New => self.new_job(),
            Then::Open(stem) => self.open_job(&stem, false),
            Then::Import(res, fname) => self.apply_import(&res, &fname),
        }
    }

    /// NEW JOB: a seed item, job 1001, nothing saved.
    pub fn new_job(&mut self) {
        jobfile::new_job(&mut self.t);
        self.jf.name.clear();
        self.jf.saved_utc.clear();
        self.mark_clean();
        self.jf.last_auto = None;
        self.cut = Default::default();
        self.changed();
        self.said("New job", false);
    }

    /// SAVE: the job's file, or SAVE AS when it has none.
    pub fn save_job(&mut self) {
        if self.jf.name.is_empty() {
            self.save_as();
        } else {
            let n = self.jf.name.clone();
            self.do_save(&n, true);
        }
    }

    pub fn save_as(&mut self) {
        let name = if self.jf.name.is_empty() {
            self.suggest_name()
        } else {
            self.jf.name.clone()
        };
        self.jf.save = Some(SaveWin {
            name,
            ..SaveWin::default()
        });
    }

    /// The name SAVE AS offers: the job number and the project, as a file name.
    pub fn suggest_name(&self) -> String {
        let raw = format!("{} {}", self.t.job_number, self.t.proj);
        let mut s: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || " _.-".contains(c) {
                    c
                } else {
                    ' '
                }
            })
            .collect();
        s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let s = s
            .trim_start_matches(['_', '.'])
            .trim_end_matches(['.', ' '])
            .to_string();
        let s: String = s.chars().take(80).collect();
        if s.is_empty() { "My job".into() } else { s }
    }

    fn save_submit(&mut self, overwrite: bool) {
        let raw = self
            .jf
            .save
            .as_ref()
            .map(|s| s.name.trim().to_string())
            .unwrap_or_default();
        if raw.is_empty() {
            if let Some(s) = &mut self.jf.save {
                s.err = "Type a name for the job.".into();
            }
            return;
        }
        // a name already saved is asked about here, before anything is written
        if !overwrite && let Ok(key) = stores::clean_name(&json!(raw)) {
            {
                self.load_list();
                if self.jf.list.iter().any(|j| {
                    stores::clean_name(&json!(j.name))
                        .is_ok_and(|n| n.to_lowercase() == key.to_lowercase())
                }) {
                    if let Some(s) = &mut self.jf.save {
                        s.ask = true;
                        s.err.clear();
                    }
                    return;
                }
            }
        }
        self.do_save(&raw, overwrite);
    }

    pub fn do_save(&mut self, name: &str, overwrite: bool) {
        let key = jobfile::content_key(&self.t);
        let doc = jobfile::build_doc(&self.t, name);
        match stores::save_job(
            &self.jobs_dir(),
            &json!(name),
            &doc,
            overwrite,
            &Clock::system(),
            VERSION,
        ) {
            Ok(d) => {
                self.jf.name = text(&d, "name");
                self.jf.saved_utc = text(&d, "saved_utc");
                self.jf.saved_key = Some(key);
                self.jf.save = None;
                let msg = format!("Saved \"{}\" {}", self.jf.name, time_of(&self.jf.saved_utc));
                self.said(&msg, false);
                self.load_list();
                if let Some(then) = self.jf.pending.take() {
                    self.run_then(then);
                }
            }
            Err(StoreError {
                status: 409,
                kind: "exists",
                ..
            }) => {
                self.jf.save = Some(SaveWin {
                    name: name.to_string(),
                    err: String::new(),
                    ask: true,
                });
            }
            Err(e) => {
                if let Some(s) = &mut self.jf.save {
                    s.err = e.message.clone();
                }
                self.said(&format!("Not saved - {}", e.message), true);
                self.jf.pending = None;
            }
        }
    }

    pub fn open_window(&mut self) {
        self.jf.open = true;
        self.open_again("OPEN A JOB");
        self.jf.list_err.clear();
        self.load_list();
    }

    /// Opens a saved job (its backup copy when `backup`).
    pub fn open_job(&mut self, stem: &str, backup: bool) {
        match stores::open_job(&self.jobs_dir(), &json!(stem), backup) {
            Ok(d) => {
                let doc = d["doc"].clone();
                let from = format!("{stem}{}", if backup { " (backup)" } else { "" });
                let name = if backup {
                    String::new()
                } else {
                    Some(text(&doc, "name"))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| stem.to_string())
                };
                match jobfile::apply_doc(&mut self.t, &doc) {
                    Some(n) => {
                        self.jf.name = name;
                        self.jf.saved_utc = if backup { String::new() } else { text(&doc, "saved_utc") };
                        if backup {
                            self.jf.saved_key = None;
                        } else {
                            self.mark_clean();
                        }
                        self.jf.last_auto = None;
                        self.jf.open = false;
                        self.cut = Default::default();
                        self.changed();
                        let msg = format!("{} \"{from}\" - {}", if backup { "Loaded" } else { "Opened" }, plural(n, "item"));
                        self.said(&msg, false);
                    }
                    None => self.said(&format!("Nothing in \"{from}\" could be put on the takeoff - the job on the page was not changed."), true),
                }
            }
            Err(e) => {
                if e.backup == Some(true) && !backup {
                    self.ask(Ask {
                        title: "THIS JOB FILE IS DAMAGED".into(),
                        body: vec![e.message.clone(), "Its backup copy (the version before the last save) can be opened instead.".into()],
                        buttons: vec![("cancel", "CANCEL", false), ("backup", "OPEN THE BACKUP", true)],
                        what: AskWhat::Damaged(stem.to_string()),
                        input: None,
                    });
                } else {
                    self.said(&e.message, true);
                }
            }
        }
    }

    pub fn delete_ask(&mut self, stem: &str) {
        self.ask(Ask {
            title: format!("DELETE \"{stem}\"?"),
            body: vec!["The job file is moved to the _deleted folder beside your jobs - it is not erased, and can be put back by hand.".into()],
            buttons: vec![("cancel", "CANCEL", false), ("delete", "DELETE JOB", true)],
            what: AskWhat::Delete(stem.to_string()),
            input: None,
        });
    }

    pub fn answer(&mut self, id: &str) {
        let Some(a) = self.jf.ask.take() else { return };
        let typed = a.input.as_ref().map(|i| i.1.clone()).unwrap_or_default();
        match (a.what, id) {
            (AskWhat::FillerPlate, "yes") => {
                let std = self.setup.standards.clone();
                match self.t.add_filler_plate(&std, &typed) {
                    Ok(()) => self.changed(),
                    Err(e) => self.said(&e, true),
                }
            }
            (AskWhat::FillerBlank(w, l, g), "yes") => {
                self.t.add_filler_item(w, l, &g);
                self.changed();
            }
            (AskWhat::Note(sheet, x, y), "yes") => {
                let text = typed.trim().to_string();
                if !text.is_empty() {
                    self.nest.x.notes.push(crate::nestdraw::Note { sheet, x, y, text });
                }
            }
            (AskWhat::Etch(sheet, x, y), "yes") => {
                let text = typed.trim().to_string();
                if !text.is_empty() {
                    let mut cad = crate::nestdraw::cad_of(&self.t.kept_ui);
                    cad.push(crate::nestdraw::Cad {
                        sheet,
                        kind: crate::nestdraw::CadKind::Text { x, y, text },
                    });
                    self.nest.s.cad_change(&mut self.t, &cad);
                }
            }
            (AskWhat::Unsaved, "discard") => {
                if let Some(t) = self.jf.pending.take() {
                    self.run_then(t);
                }
            }
            (AskWhat::Unsaved, "save") => self.save_job(),
            (AskWhat::Unsaved, _) => self.jf.pending = None,
            (AskWhat::Delete(stem), "delete") => {
                match stores::delete_job(&self.jobs_dir(), &json!(stem), &Clock::system()) {
                    Ok(_) => {
                        if self.jf.name == stem {
                            self.jf.name.clear();
                            self.jf.saved_utc.clear();
                            self.jf.saved_key = None;
                        }
                        self.said(&format!("Deleted \"{stem}\" (moved to _deleted)"), false);
                        self.load_list();
                    }
                    Err(e) => self.said(&e.message, true),
                }
            }
            (AskWhat::Damaged(stem), "backup") => self.guard_open_backup(&stem),
            (AskWhat::DiscardRestore, "discard") => {
                self.jf.restore = None;
                let _ = stores::autosave(&self.jobs_dir(), None, &Clock::system(), VERSION);
            }
            _ => {}
        }
    }

    fn guard_open_backup(&mut self, stem: &str) {
        self.open_job(stem, true);
    }

    /// RESTORE: the autosaved job on the page, unsaved.
    pub fn restore_session(&mut self) {
        let Some(r) = self.jf.restore.take() else {
            return;
        };
        if jobfile::apply_doc(&mut self.t, &r.doc).is_some() {
            self.jf.name = text(&r.doc, "name");
            self.jf.saved_utc.clear();
            self.jf.saved_key = None;
            self.cut = Default::default();
            self.changed();
        }
    }

    /// IMPORT JOB FILE's text read (from the pasted text, else the path), asked about unsaved
    /// changes, then put on the takeoff.
    fn import_go(&mut self) {
        let Some(w) = self.jf.imp.clone() else { return };
        let (text_in, fname) = if !w.text.trim().is_empty() {
            (w.text.clone(), "pasted job file".to_string())
        } else if !w.path.trim().is_empty() {
            let p = PathBuf::from(w.path.trim());
            match std::fs::read(&p) {
                Ok(b) => (
                    String::from_utf8_lossy(&b).into_owned(),
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
                Err(_) => {
                    if let Some(i) = &mut self.jf.imp {
                        i.err = format!("The file \"{}\" could not be read.", w.path.trim());
                    }
                    return;
                }
            }
        } else {
            if let Some(i) = &mut self.jf.imp {
                i.err = "Paste the job file's text, or type where the file is.".into();
            }
            return;
        };
        match almostcam_labels::job_import::import_doc(
            &json!({"text": text_in}),
            &self.setup.standards,
        ) {
            Ok(res) => {
                self.jf.imp = None;
                self.guard(Then::Import(Box::new(res), fname));
            }
            Err(e) => {
                if let Some(i) = &mut self.jf.imp {
                    i.err = format!("Not imported - {}", e.message);
                }
            }
        }
    }

    /// The FILE menu, the job file's name with its unsaved mark.
    pub(super) fn file_menu(&mut self, ui: &mut Ui) {
        let recent = self.jf.recent.clone();
        ui.menu_button(RichText::new("FILE").small(), |ui| {
            if ui.button("NEW JOB").clicked() {
                self.guard(Then::New);
                ui.close();
            }
            if ui.button("OPEN\u{2026}").clicked() {
                self.open_window();
                ui.close();
            }
            if ui
                .add(egui::Button::new("SAVE").shortcut_text("Ctrl+S"))
                .clicked()
            {
                self.save_job();
                ui.close();
            }
            if ui
                .add(egui::Button::new("SAVE AS\u{2026}").shortcut_text("Ctrl+Shift+S"))
                .clicked()
            {
                self.save_as();
                ui.close();
            }
            if ui.button("IMPORT JOB FILE\u{2026}").clicked() {
                self.jf.imp = Some(ImportWin::default());
                self.open_again("IMPORT JOB FILE");
                ui.close();
            }
            if ui
                .button("IMPORT TAKEOFF TABLE (CSV / EXCEL / PASTE)\u{2026}")
                .clicked()
            {
                self.table_open();
                ui.close();
            }
            ui.separator();
            ui.label(RichText::new("RECENT").small().weak());
            for j in &recent {
                let tip = format!(
                    "{} \u{b7} {}{}",
                    j.name,
                    plural(j.items, "item"),
                    if j.job.is_empty() {
                        String::new()
                    } else {
                        format!(" \u{b7} job {}", j.job)
                    }
                );
                if ui
                    .add(egui::Button::new(&j.name).shortcut_text(time_of(&j.saved_utc)))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.guard(Then::Open(j.stem.clone()));
                    ui.close();
                }
            }
            if recent.is_empty() {
                ui.label(RichText::new("No saved jobs yet").small().weak());
            }
        });
        let dirty = self.job_dirty();
        let shown = if self.jf.name.is_empty() {
            "NOT SAVED YET".to_string()
        } else {
            self.jf.name.clone()
        };
        let tip = [
            if self.jf.name.is_empty() {
                "This job is not saved to a file yet (FILE > SAVE)".to_string()
            } else {
                format!("Job file: {}", self.jf.name)
            },
            if dirty {
                "unsaved changes".into()
            } else {
                String::new()
            },
            if self.jf.saved_utc.is_empty() {
                String::new()
            } else {
                format!("saved {}", time_of(&self.jf.saved_utc))
            },
            if self.jf.autosaved.is_empty() {
                String::new()
            } else {
                format!("autosaved {}", self.jf.autosaved)
            },
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
        let r = ui.label(RichText::new(shown).small());
        r.on_hover_text(tip);
        if dirty {
            let d = ui.label(
                RichText::new("UNSAVED")
                    .small()
                    .color(ui.visuals().warn_fg_color),
            );
            d.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Unsaved changes"));
            d.on_hover_text("Unsaved changes");
        }
    }

    /// The restore bar under the tabs.
    pub(super) fn restore_bar(&mut self, ui: &mut Ui) {
        let Some(r) = self.jf.restore.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(Self::restore_text(&r));
            if ui.button("RESTORE").clicked() {
                self.restore_session();
            }
            if ui.button("DISMISS").clicked() {
                self.ask(Ask {
                    title: "DISCARD THE SAVED JOB?".into(),
                    body: vec![
                        format!(
                            "Discard the saved job{} ({}) ?",
                            if r.when.is_empty() {
                                String::new()
                            } else {
                                format!(" from {}", when_of(&r.when))
                            },
                            plural(r.n, "item")
                        )
                        .replace(") ?", ")?"),
                        "The copy on the engine is moved to its _deleted folder.".into(),
                    ],
                    buttons: vec![("keep", "KEEP IT", false), ("discard", "DISCARD IT", true)],
                    what: AskWhat::DiscardRestore,
                    input: None,
                });
            }
        });
    }

    /// Ctrl+S saves, Ctrl+Shift+S saves as.
    pub(super) fn file_keys(&mut self, ui: &mut Ui) {
        let (save, save_as) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S),
                i.consume_key(Modifiers::COMMAND, Key::S),
            )
        });
        if save {
            self.save_as();
        } else if save_as {
            self.save_job();
        }
    }

    /// The autosave: one rolling file a second after the job last changed (the classic
    /// `autosave`). While the restore bar waits, an edit first keeps the waiting session as a
    /// job file ("Recovered <date time>").
    pub(super) fn autosave_tick(&mut self, ui: &Ui) {
        let key = jobfile::content_key(&self.t);
        if self.jf.restore.is_some() {
            if key == jobfile::pristine_key() || self.jf.archived {
                return;
            }
            let Some(r) = self.jf.restore.clone() else {
                return;
            };
            let (day, clock) = (
                almostcam_labels::local_time::today(),
                almostcam_labels::local_time::clock(),
            );
            let name = format!(
                "Recovered {} {}",
                day.replace('/', "-"),
                clock.replace([':', ' '], "")
            );
            let mut doc = r.doc.clone();
            if !doc["engine"].is_object() {
                doc["engine"] = json!({"job": doc["job"], "proj": doc["proj"], "items": []});
            }
            if stores::save_job(
                &self.jobs_dir(),
                &json!(name),
                &doc,
                true,
                &Clock::system(),
                VERSION,
            )
            .is_ok()
            {
                self.jf.archived = true;
                self.jf.restore = None;
                self.load_list();
                self.said(&format!("The previous session was kept as the job \"{name}\" (FILE > OPEN brings it back)."), false);
            }
            return;
        }
        if self.jf.last_auto.as_deref() == Some(key.as_str()) {
            self.jf.auto_at = None;
            return;
        }
        let now = ui.input(|i| i.time);
        let due = *self.jf.auto_at.get_or_insert(now + 1.0);
        if now < due {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }
        self.jf.auto_at = None;
        let doc = jobfile::build_doc(&self.t, &self.jf.name);
        match stores::autosave(&self.jobs_dir(), Some(&doc), &Clock::system(), VERSION) {
            Ok(_) => {
                self.jf.last_auto = Some(key);
                self.jf.auto_msg.clear();
                self.jf.autosaved = almostcam_labels::local_time::clock();
            }
            Err(e) => {
                let msg = format!(
                    "Not autosaved - {} - SAVE the job to a file.",
                    e.message.trim_end_matches(['.', ' '])
                );
                if self.jf.auto_msg != msg {
                    self.jf.auto_msg = msg.clone();
                    self.said(&msg, true);
                }
            }
        }
    }

    /// The windows of the job files: the question, SAVE JOB, OPEN A JOB, IMPORT JOB FILE and
    /// its report.
    pub(super) fn file_windows(&mut self, ctx: &egui::Context) {
        if self.jf.ask.is_none() {
            ctx.data_mut(|d| d.remove::<bool>(egui::Id::unique("jd-ask-first")));
        }
        if let Some(a) = self.jf.ask.clone() {
            let mut answered = None;
            super::chrome::Win::new(a.title.clone())
                .collapsible(false)
                .show(ctx, |ui| {
                    for l in &a.body {
                        ui.label(l);
                    }
                    if let Some((label, val)) = &a.input {
                        let l = ui.label(label);
                        let mut t = val.clone();
                        let r = ui.add(egui::TextEdit::singleline(&mut t).desired_width(280.0)).labelled_by(l.id);
                        // the keyboard starts in the line (the classic's first field), and Enter in it is the primary button
                        let seen = egui::Id::unique("jd-ask-first");
                        if !ui.data(|d| d.get_temp::<bool>(seen)).unwrap_or(false) {
                            ui.data_mut(|d| d.insert_temp(seen, true));
                            r.request_focus();
                        }
                        if r.changed()
                            && let Some(live) = self.jf.ask.as_mut()
                        {
                            live.input = Some((label.clone(), t));
                        }
                        if r.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && let Some(b) = a.buttons.iter().find(|b| b.2)
                        {
                            answered = Some(b.0);
                        }
                    }
                    ui.horizontal(|ui| {
                        for (id, words, primary) in &a.buttons {
                            let b = if *primary {
                                egui::Button::new(RichText::new(*words).strong())
                            } else {
                                egui::Button::new(*words)
                            };
                            if ui.add(b).clicked() {
                                answered = Some(*id);
                            }
                        }
                    });
                });
            if let Some(id) = answered {
                self.answer(id);
            }
        }
        if let Some(mut w) = self.jf.save.clone() {
            let (mut go, mut cancel) = (false, false);
            super::chrome::Win::new("SAVE JOB").collapsible(false).show(ctx, |ui| {
                ui.label("Give the job a name. It is kept in a job file you can open again, copy or send to someone.");
                if let Some(v) = super::text(ui, "JOB NAME", &w.name, "", 280.0) {
                    w.name = v;
                    w.err.clear();
                    w.ask = false;
                }
                if !w.err.is_empty() {
                    ui.label(RichText::new(&w.err).color(ui.visuals().error_fg_color));
                }
                if w.ask {
                    ui.label(format!("A job named \"{}\" is already saved. Replace it? The version it replaces is kept beside it as a .bak copy.", w.name));
                }
                let dir = if self.jf.jobs_dir.is_empty() { self.setup.jobs_dir.display().to_string() } else { self.jf.jobs_dir.clone() };
                ui.label(RichText::new(format!("Saved in {dir} as a {} file.", stores::job_words().ext)).small());
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        cancel = true;
                    }
                    if ui.button(RichText::new(if w.ask { "REPLACE IT" } else { "SAVE" }).strong()).clicked() {
                        go = true;
                    }
                });
                if ui.input(|i| i.key_pressed(Key::Enter)) && ctx.egui_wants_keyboard_input() {
                    go = true;
                }
            });
            self.jf.save = Some(w.clone());
            if cancel {
                self.jf.save = None;
                self.jf.pending = None;
            } else if go {
                self.save_submit(w.ask);
            }
        }
        if self.jf.open {
            let mut open = true;
            let (mut del, mut opn) = (None, None);
            super::chrome::Win::new("OPEN A JOB").collapsible(false).open(&mut open).light_dismiss().default_width(480.0).show(ctx, |ui| {
                if !self.jf.list_err.is_empty() {
                    ui.label(RichText::new(&self.jf.list_err).color(ui.visuals().error_fg_color));
                }
                if self.jf.list.is_empty() && self.jf.list_err.is_empty() {
                    ui.label("No saved jobs yet. FILE > SAVE keeps the job on this page in a job file.");
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for j in &self.jf.list {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&j.name).strong());
                                let meta = if j.error.is_empty() {
                                    [plural(j.items, "item"), if j.job.is_empty() { String::new() } else { format!("job {}", j.job) }, j.proj.clone(), when_of(&j.saved_utc), bytes_of(j.bytes)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")
                                } else {
                                    j.error.clone()
                                };
                                ui.label(RichText::new(meta).small());
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if labelled_button(ui, "OPEN", &format!("Open the job {}", j.name)).clicked() {
                                    opn = Some(j.stem.clone());
                                }
                                if labelled_button(ui, "DELETE", &format!("Delete the job {}", j.name)).clicked() {
                                    del = Some(j.stem.clone());
                                }
                            });
                        });
                        ui.separator();
                    }
                });
                if !self.jf.jobs_dir.is_empty() {
                    ui.label(RichText::new(format!("Saved jobs live in {}", self.jf.jobs_dir)).small());
                }
                if ui.button("CLOSE").clicked() {
                    self.jf.open = false;
                }
            });
            if !open {
                self.jf.open = false;
            }
            if let Some(s) = del {
                self.delete_ask(&s);
            }
            if let Some(s) = opn {
                self.guard(Then::Open(s));
            }
        }
        if let Some(mut w) = self.jf.imp.clone() {
            let (mut go, mut cancel, mut choose) = (false, false, false);
            let native = self.native_pick;
            super::chrome::Win::new("IMPORT JOB FILE").collapsible(false).show(ctx, |ui| {
                ui.label("A saved job file, an engine job or a drawing-set reader's job. Choose the file, type where it is, or paste its text.");
                ui.horizontal(|ui| {
                    if let Some(v) = super::text(ui, "FILE", &w.path, "where the file is", 320.0) {
                        w.path = v;
                        w.err.clear();
                    }
                    choose = super::pickui::choose_button(ui, native, "a job file");
                });
                let r = ui.add(egui::TextEdit::multiline(&mut w.text).hint_text("or paste the job file's text here").desired_rows(6).desired_width(420.0));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "The job file's text"));
                if r.changed() {
                    w.err.clear();
                }
                if !w.err.is_empty() {
                    ui.label(RichText::new(&w.err).color(ui.visuals().error_fg_color));
                }
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        cancel = true;
                    }
                    if ui.button(RichText::new("IMPORT").strong()).clicked() {
                        go = true;
                    }
                });
            });
            self.jf.imp = Some(w);
            if choose {
                self.ask_pick(crate::pick::PickFor::JobFile);
            }
            if cancel {
                self.jf.imp = None;
            } else if go {
                self.import_go();
            }
        }
        self.report_window(ctx);
        self.table_window(ctx);
    }

    pub(super) fn file_window_open(&self) -> bool {
        self.jf.ask.is_some()
            || self.jf.save.is_some()
            || self.jf.open
            || self.jf.imp.is_some()
            || self.jf.report.is_some()
            || self.jf.table.is_some()
    }
}
