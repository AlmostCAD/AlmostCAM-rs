//! The Job Files tab's LABELS panel (the label template for the job, PREVIEW, LABEL DESIGNER...)
//! and its RECUT / REPRINT A LABEL list (the classic's `jobfiles.js` `recutVals`, `JF.recut` and
//! `JF.reprint`, and `paper.js` `P.preview`).

use super::{Page, combo_aria};
use crate::engine::{self, Generated};
use crate::labeldesign as ld;
use crate::nest;
use crate::item::dims_for;
use almostcam_labels::stores;
use egui::{RichText, Role, Ui, WidgetInfo};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Item rows drawn at once (the classic's `RC_SHOW`); a filter narrows the list.
pub const RC_SHOW: usize = 60;

/// The nest's pieces by item: (item, [(piece, sheet)]).
pub type Pieces = Vec<(String, Vec<(String, usize)>)>;

/// A RECUT or REPRINT asked for: item, piece, the words for the message, labels only.
type Act = (String, Option<String>, String, bool);

/// One row of the RECUT / REPRINT list: an item, or a piece of the item above it.
#[derive(Debug, Clone, PartialEq)]
pub struct RcRow {
    /// The item's id, and the piece's name (none on an item's own row).
    pub item: String,
    pub piece: Option<String>,
    pub name: String,
    pub sub: String,
    pub can_act: bool,
    pub has_pieces: bool,
    pub open: bool,
}

/// What the list says: its rows, the note above them and the "showing the first" line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RcList {
    pub rows: Vec<RcRow>,
    pub note: String,
    pub more: String,
}

/// The recut list's own state.
#[derive(Default)]
pub struct Rc {
    pub copies: String,
    pub filter: String,
    /// Items whose pieces are shown.
    pub open: BTreeSet<String>,
    /// The nest's pieces by item as (piece, sheet), for the job they were read from.
    pieces: Option<(String, Result<Pieces, String>)>,
    /// The saved label templates: (id, name).
    tpls: Option<Vec<(String, String)>>,
}

pub use crate::files::copies_of;

/// The `only` list the engine takes for one item or piece.
pub fn only_of(item: &str, piece: Option<&str>, copies: usize) -> Value {
    json!([{"item": item, "piece": piece, "copies": copies}])
}

impl Page {
    /// The templates the select offers, as (id, words): the shop's own 6-up label first, then each
    /// template (a built-in one marked). Read once, and again after the label designer closes.
    pub fn template_options(&mut self) -> Vec<(String, String)> {
        if self.rc.tpls.is_none() {
            let dir = ld::dir_of(&self.setup.templates);
            let list = stores::list_templates(&dir).as_array().cloned().unwrap_or_default();
            let mut opts = vec![(String::new(), "Default shop label (6-up)".to_string())];
            for x in list.iter().filter(|x| x.get("error").is_none()) {
                let n = x["name"].as_str().unwrap_or("");
                opts.push((x["id"].as_str().unwrap_or("").to_string(), if x["builtin"] == true { format!("{n} (built-in)") } else { n.to_string() }));
            }
            self.rc.tpls = Some(opts);
        }
        self.rc.tpls.clone().unwrap_or_default()
    }

    /// The job's template id ("" = the shop's own label).
    pub fn label_template_id(&self) -> String {
        self.t.label_tpl()
    }

    /// PREVIEW (`P.preview` with the job's template): up to 12 of the job's labels on that template,
    /// as a PDF in the job's folder, opened in the PDF viewer.
    pub fn label_preview(&mut self) {
        let id = self.label_template_id();
        if id.is_empty() {
            self.t.say("The default label is previewed by GENERATE - pick a template to preview it here.", true);
            return;
        }
        let dir = ld::dir_of(&self.setup.templates);
        let pdf = ld::preview_template(&self.t, &self.setup.standards, &id, &dir);
        match pdf {
            Ok(pdf) => {
                let job = if self.t.job_number.trim().is_empty() { "JOB".to_string() } else { self.t.job_number.clone() };
                match self.write_bytes_in_job_dir(&format!("{job}-label-preview.pdf"), &pdf) {
                    Ok(path) => {
                        let opened = if self.open_files { crate::files::open_file(&path) } else { Err("opening is switched off".to_string()) };
                        self.t.say(
                            &match opened {
                                Ok(()) => format!("The preview is open in your PDF viewer \u{2014} the file is {}.", path.display()),
                                Err(e) => format!("The preview is written to {} ({e}).", path.display()),
                            },
                            false,
                        );
                    }
                    Err(e) => self.t.say(&e, true),
                }
            }
            Err(e) => self.t.say(&e, true),
        }
    }

    /// LABELS: the template for this job, PREVIEW and LABEL DESIGNER....
    pub(super) fn labels_panel(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("LABELS").strong());
        ui.label(RichText::new("The label every piece gets at GENERATE (and REPRINT). The default is the shop's 6-up label; a template lays the fields out your way on sheets or a roll, with a Code 39 barcode, the blank picture and your logo. Templates are files in label_templates beside the program.").small());
        ui.horizontal(|ui| {
            let opts = self.template_options();
            let cur = self.label_template_id();
            if let Some(v) = combo_aria(ui, "jd-label-tpl", "Label template for this job", &cur, &opts, 260.0) {
                self.t.set_label_template(&v);
                self.changed();
            }
            if ui.button("PREVIEW").on_hover_text("The job's labels on this template, as a PDF").clicked() {
                self.label_preview();
            }
            if ui.button("LABEL DESIGNER...").on_hover_text("Design the label: its stock, its fields and what each shows").clicked() {
                self.open_label_designer();
                // the designer may save a template: the list is read again when it closes
                self.rc.tpls = None;
            }
        });
        ui.separator();
    }

    /// The pieces the nest holds, by item (what RECUT / REPRINT can name), read again when the job changes.
    fn rc_pieces(&mut self) -> Result<Pieces, String> {
        let key = serde_json::to_string(&self.t.job_payload()).unwrap_or_default();
        if self.rc.pieces.as_ref().is_none_or(|p| p.0 != key) {
            let got = nest::compute(&self.t, &self.setup.standards).map(|v| {
                let mut by: Pieces = Vec::new();
                for (si, sh) in v.sheets.iter().enumerate() {
                    for p in sh.parts.iter().filter(|p| !p.filler) {
                        match by.iter_mut().find(|b| b.0 == p.item) {
                            Some(b) => b.1.push((p.engine_name.clone(), si + 1)),
                            None => by.push((p.item.clone(), vec![(p.engine_name.clone(), si + 1)])),
                        }
                    }
                }
                by
            });
            self.rc.pieces = Some((key, got));
        }
        self.rc.pieces.as_ref().map(|p| p.1.clone()).unwrap_or_else(|| Ok(Vec::new()))
    }

    /// RECUT or REPRINT LABEL for an item (every piece) or one piece.
    pub fn recut_now(&mut self, item: &str, piece: Option<&str>, label: &str, labels_only: bool) {
        let only = only_of(item, piece, copies_of(&self.rc.copies));
        let tpl = self.setup.templates.clone();
        let got = engine::recut(&mut self.t, &self.setup.standards, &self.setup.out_root, tpl.as_deref(), only, labels_only);
        match got {
            Generated::Written { files, .. } => {
                self.fl.rows = None;
                let msg = if labels_only {
                    format!("LABEL REPRINT written - {label}: {}", files.iter().filter(|f| !f.ends_with("-job.json")).cloned().collect::<Vec<_>>().join(", "))
                } else {
                    let cnc: Vec<&String> = files.iter().filter(|f| f.to_lowercase().ends_with(".cnc")).collect();
                    format!("RECUT written - {label}: {}", if cnc.is_empty() { format!("{} files", files.len()) } else { cnc.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ") })
                };
                self.t.say(&msg, false);
            }
            Generated::Refused(e) => self.t.say(&format!("{} - {e}", if labels_only { "Label not written" } else { "Recut not written" }), true),
            Generated::AskRest(_) => self.t.say("Recut not written - the job has items that cannot be cut.", true),
        }
    }

    /// The list's rows for the FILTER typed (the classic's `recutVals`): an item row each, its
    /// pieces under it while it is open, at most `RC_SHOW` items.
    pub fn rc_list(&mut self) -> RcList {
        if self.t.items.is_empty() {
            return RcList { note: "There are no items in the job.".into(), ..RcList::default() };
        }
        let by = match self.rc_pieces() {
            Ok(b) => b,
            Err(e) => return RcList { note: format!("The engine has not nested the job - {e}"), ..RcList::default() },
        };
        let q = self.rc.filter.trim().to_lowercase();
        let (mut rows, mut shown, mut total) = (Vec::new(), 0usize, 0usize);
        for it in &self.t.items {
            let pcs: Vec<(String, usize)> = by.iter().find(|b| b.0 == it.id).map(|b| b.1.clone()).unwrap_or_default();
            let hay = format!("{} {} {}", it.id, it.fit(), pcs.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase();
            if !q.is_empty() && !hay.contains(&q) {
                continue;
            }
            total += 1;
            if shown >= RC_SHOW {
                continue;
            }
            shown += 1;
            let open = self.rc.open.contains(&it.id) || (!q.is_empty() && !pcs.is_empty() && pcs.len() <= 8);
            let qty = if it.get("qty").is_empty() { "1" } else { it.get("qty") };
            let pieces = if pcs.is_empty() { " \u{b7} not in the nest".to_string() } else { format!(" \u{b7} {} piece{}", pcs.len(), if pcs.len() == 1 { "" } else { "s" }) };
            rows.push(RcRow { item: it.id.clone(), piece: None, name: it.id.clone(), sub: format!("{} \u{b7} qty {qty}{pieces}", dims_for(it)), can_act: !pcs.is_empty(), has_pieces: !pcs.is_empty(), open });
            if open {
                for (name, sheet) in pcs {
                    rows.push(RcRow { item: it.id.clone(), piece: Some(name.clone()), name, sub: format!("on sheet {sheet}"), can_act: true, has_pieces: false, open: false });
                }
            }
        }
        let mut l = RcList { rows, ..RcList::default() };
        if total > shown {
            l.more = format!("Showing the first {shown} of {total} items - type in the filter to narrow the list.");
        }
        if l.rows.is_empty() {
            l.note = if q.is_empty() { "There are no items in the job.".into() } else { format!("No item or piece matches \"{}\".", self.rc.filter) };
        }
        l
    }

    /// RECUT / REPRINT A LABEL.
    pub(super) fn recut_card(&mut self, ui: &mut Ui) {
        if self.rc.copies.is_empty() {
            self.rc.copies = "1".into();
        }
        ui.add_space(10.0);
        egui::CollapsingHeader::new(RichText::new("RECUT / REPRINT A LABEL").small().strong()).default_open(true).show(ui, |ui| {
            ui.label(RichText::new("A RECUT writes new programs for the pieces you pick and nothing else (files named <job>-RC1-...); the programs already written are not touched. REPRINT LABEL writes the label sheet for those pieces only. COPIES says how many of each.").small());
            ui.horizontal(|ui| {
                if let Some(v) = super::text(ui, "COPIES", &self.rc.copies, "", 56.0) {
                    self.rc.copies = v;
                }
                if let Some(v) = super::text(ui, "FILTER", &self.rc.filter, "item or piece", 200.0) {
                    self.rc.filter = v;
                }
            });
            let list = self.rc_list();
            if !list.note.is_empty() {
                ui.label(RichText::new(&list.note).small());
            }
            let mut act: Option<Act> = None;
            let mut toggle: Option<String> = None;
            for r in &list.rows {
                ui.horizontal(|ui| {
                    if r.piece.is_some() {
                        ui.add_space(28.0);
                    } else if r.has_pieces {
                        let b = ui.small_button(if r.open { "v" } else { ">" });
                        let a = format!("{} the pieces of {}", if r.open { "Hide" } else { "Show" }, r.item);
                        b.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                        if b.clicked() {
                            toggle = Some(r.item.clone());
                        }
                    }
                    ui.label(RichText::new(&r.name).strong());
                    ui.label(RichText::new(&r.sub).small());
                    if r.can_act {
                        let btns = match &r.piece {
                            Some(p) => [("REPRINT LABEL", true, format!("Reprint the label of {p}")), ("RECUT", false, format!("Recut {p}"))],
                            None => [
                                ("REPRINT LABELS", true, format!("Reprint the labels of every piece of {}", r.item)),
                                ("RECUT ALL", false, format!("Recut every piece of {}", r.item)),
                            ],
                        };
                        for (words, labels_only, aria) in btns {
                            let b = ui.button(words);
                            b.widget_info(move || WidgetInfo::labeled(Role::Button, true, aria.clone()));
                            if b.clicked() {
                                act = Some((r.item.clone(), r.piece.clone(), r.name.clone(), labels_only));
                            }
                        }
                    }
                });
            }
            if !list.more.is_empty() {
                ui.label(RichText::new(&list.more).small());
            }
            if let Some(id) = toggle
                && !self.rc.open.remove(&id)
            {
                self.rc.open.insert(id);
            }
            if let Some((item, piece, label, labels_only)) = act {
                self.recut_now(&item, piece.as_deref(), &label, labels_only);
            }
        });
    }
}
