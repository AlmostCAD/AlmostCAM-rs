//! The page drawn with egui: the header (project, job number, totals, GENERATE JOB), the
//! tab bar, the Takeoff (quick entry bar, fitting library, job items, the selected item's
//! properties) and Job Files, and the windows they open.

use crate::catalog::{self, SPEC_AUTO};
use crate::engine::{self, Generated};
use crate::item::{Item, dims_for, eff_str_con, trans_con_default};
use crate::takeoff::{RunCalc, Takeoff};
use crate::units::{frac, parse_in};
use almostcam_engine::Standards;
use egui::{Key, Modifiers, RichText, TextEdit, Ui, Role, WidgetInfo};
use std::path::PathBuf;

/// Where the page reads its standards and writes its jobs.
pub struct PageSetup {
    pub standards: Standards,
    /// The folder each job's folder is written in (`<out>/<job number>/`).
    pub out_root: PathBuf,
    /// The label templates folder, when the program has one.
    pub templates: Option<PathBuf>,
}

/// The page's tabs, in the classic order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Takeoff,
    Nest,
    Cut,
    Estimate,
    Standards,
    Files,
}

/// The ADD A STRAIGHT RUN window's fields.
#[derive(Debug, Clone, Default)]
pub struct RunWin {
    pub open: bool,
    pub w: String,
    pub d: String,
    pub total: String,
    pub joint: String,
}

/// The last GENERATE JOB: the files written and their folder, or why nothing was.
#[derive(Debug, Clone, Default)]
pub struct GenState {
    pub files: Vec<String>,
    pub dir: Option<PathBuf>,
    pub err: String,
}

/// The page.
pub struct Page {
    pub t: Takeoff,
    pub setup: PageSetup,
    pub tab: Tab,
    /// The fitting picker (CHOOSE A FITTING) is open.
    pub picker: bool,
    pub fit_search: String,
    pub run: RunWin,
    /// GENERATE's question (GENERATE THE REST?), its lines.
    pub ask_rest: Option<Vec<String>>,
    /// SAVE THIS SPECIFICATION's name, while its window is open.
    pub save_preset: Option<String>,
    pub last_gen: GenState,
    /// The quick entry bar's W and D.
    pub rap_w: String,
    pub rap_d: String,
    dirty: bool,
    focus_row: Option<String>,
}

impl Page {
    /// The page on a setup, its job run once.
    pub fn new(setup: PageSetup) -> Self {
        let mut p = Self {
            t: Takeoff::new(),
            setup,
            tab: Tab::Takeoff,
            picker: false,
            fit_search: String::new(),
            run: RunWin { joint: "59".into(), ..RunWin::default() },
            ask_rest: None,
            save_preset: None,
            last_gen: GenState::default(),
            rap_w: String::new(),
            rap_d: String::new(),
            dirty: true,
            focus_row: None,
        };
        p.refresh();
        p
    }

    /// The job run again on the engine (after a change).
    pub fn refresh(&mut self) {
        engine::refresh(&mut self.t, &self.setup.standards);
        self.dirty = false;
    }

    fn changed(&mut self) {
        self.dirty = true;
    }

    fn window_open(&self) -> bool {
        self.picker || self.run.open || self.ask_rest.is_some() || self.save_preset.is_some()
    }

    /// GENERATE JOB (`asked`: the question was answered GENERATE THE REST).
    pub fn generate(&mut self, asked: bool) {
        let tpl = self.setup.templates.clone();
        match engine::generate(&mut self.t, &self.setup.standards, &self.setup.out_root, tpl.as_deref(), asked) {
            Generated::Written { dir, files } => {
                self.last_gen = GenState { files, dir: Some(dir), err: String::new() };
                self.tab = Tab::Files;
            }
            Generated::AskRest(lines) => self.ask_rest = Some(lines),
            Generated::Refused(msg) if msg == "Add at least one item first." => self.t.say(&msg, true),
            Generated::Refused(msg) => {
                self.last_gen.err = msg;
                self.tab = Tab::Files;
            }
        }
    }

    /// The whole page in `ui`.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.keys(ui);
        egui::Panel::top("jd-head").show(ui, |ui| self.header(ui));
        egui::Panel::top("jd-tabs").show(ui, |ui| self.tabs(ui));
        if self.t.toast.is_some() {
            egui::Panel::bottom("jd-toast").show(ui, |ui| self.toast(ui));
        }
        match self.tab {
            Tab::Takeoff => self.takeoff(ui),
            Tab::Files => {
                egui::CentralPanel::default().show(ui, |ui| self.files(ui));
            }
            _ => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.add_space(24.0);
                    ui.label("This tab is not built in the Rust page yet \u{2014} the classic page has it (docs/page-parity.md).");
                });
            }
        }
        self.windows(ui);
        if self.dirty {
            self.refresh();
        }
    }

    fn keys(&mut self, ui: &mut Ui) {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_d, ctrl_z) = ui.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key::D), i.key_pressed(Key::Z) && i.modifiers.command && !i.modifiers.shift));
        if ctrl_d && !typing && !self.window_open() && self.tab == Tab::Takeoff && !self.t.items.is_empty() {
            let id = self.t.sel.clone().unwrap_or_default();
            self.t.duplicate_item(&id);
            self.changed();
        }
        if ctrl_z && !typing && !self.window_open() && self.tab == Tab::Takeoff && self.t.toast.as_ref().is_some_and(|t| t.undo.is_some()) {
            self.t.undo_change();
            self.changed();
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("AlmostCAM").strong().size(18.0));
            ui.separator();
            if let Some(v) = text(ui, "PROJ", &self.t.proj, "project", 160.0) {
                self.t.proj = v;
            }
            if let Some(v) = text(ui, "JOB #", &self.t.job_number, "", 70.0) {
                self.t.job_number = v;
                self.changed();
            }
            ui.separator();
            let n = self.t.items.len();
            ui.label(format!("{n} {}", if n == 1 { "ITEM" } else { "ITEMS" }));
            let pieces = self.t.pieces.map(|p| p.to_string()).unwrap_or_else(|| "\u{2014}".into());
            ui.label(format!("{pieces} {}", if pieces == "1" { "PIECE" } else { "PIECES" }));
            let sheets = self.t.sheets.map(|p| p.to_string()).unwrap_or_else(|| "\u{2014}".into());
            ui.label(format!("{sheets} {}", if sheets == "1" { "SHEET" } else { "SHEETS" }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(RichText::new("GENERATE JOB").strong()).on_hover_text("Write cut programs, DXF, labels and the job report").clicked() {
                    self.generate(false);
                }
            });
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let sheets = self.t.sheets.unwrap_or(0);
        let defs = [
            (Tab::Takeoff, "Takeoff".to_string(), "DESIGN"),
            (Tab::Nest, format!("Nest ({sheets})"), "CAM"),
            (Tab::Cut, "Cut Programs".into(), ""),
            (Tab::Estimate, "Estimate".into(), "SHOP DATA"),
            (Tab::Standards, "Shop Standards".into(), ""),
            (Tab::Files, "Job Files".into(), ""),
        ];
        ui.horizontal(|ui| {
            for (tab, label, group) in defs {
                if !group.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(group).small().weak());
                }
                if ui.selectable_label(self.tab == tab, label.to_uppercase()).clicked() {
                    self.tab = tab;
                }
            }
        });
    }

    fn toast(&mut self, ui: &mut Ui) {
        let Some(t) = self.t.toast.clone() else { return };
        ui.horizontal(|ui| {
            let msg = if t.error { RichText::new(&t.msg).color(ui.visuals().error_fg_color) } else { RichText::new(&t.msg) };
            ui.label(msg);
            if t.undo.is_some() && ui.button("UNDO").on_hover_text("Put it back (Ctrl+Z)").clicked() {
                self.t.undo_change();
                self.changed();
            }
            if labelled_button(ui, "\u{d7}", "Dismiss").clicked() {
                self.t.toast = None;
            }
        });
    }

    fn takeoff(&mut self, ui: &mut Ui) {
        egui::Panel::top("jd-rap").show(ui, |ui| self.rap(ui));
        egui::Panel::left("jd-left").default_size(300.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("jd-left-scroll").show(ui, |ui| {
                self.library(ui);
                ui.separator();
                self.items_list(ui);
            });
        });
        egui::Panel::right("jd-props").default_size(330.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("jd-props-scroll").show(ui, |ui| self.props(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.preview(ui));
    }

    /// The quick entry bar: size chips, W x D SET, NEW ITEMS COPY, system / phase / tag, + RUN.
    fn rap(&mut self, ui: &mut Ui) {
        let off = self.t.items.is_empty();
        ui.horizontal_wrapped(|ui| {
            let sel = self.t.selected().cloned();
            ui.label(RichText::new("SIZE").small());
            for (w, d) in [(8, 8), (10, 8), (12, 8), (12, 10), (14, 8), (14, 10), (16, 8), (16, 10), (16, 12), (18, 10), (20, 12), (24, 12)] {
                let on = sel.as_ref().is_some_and(|s| parse_in(s.get("w")) == f64::from(w) && parse_in(s.get("d")) == f64::from(d));
                if ui.add_enabled(!off, egui::Button::selectable(on, format!("{w}\u{d7}{d}"))).clicked() {
                    self.set_sel_size(&w.to_string(), &d.to_string());
                }
            }
            ui.add_enabled_ui(!off, |ui| {
                if let Some(v) = text_aria(ui, "Width to set", &self.rap_w, "W", 44.0) {
                    self.rap_w = v;
                }
                ui.label("\u{d7}");
                if let Some(v) = text_aria(ui, "Depth to set", &self.rap_d, "D", 44.0) {
                    self.rap_d = v;
                }
                if ui.button("SET").clicked() && parse_in(&self.rap_w) > 0.0 && parse_in(&self.rap_d) > 0.0 {
                    let (w, d) = (self.rap_w.clone(), self.rap_d.clone());
                    self.set_sel_size(&w, &d);
                }
            });
            ui.separator();
            ui.label(RichText::new("NEW ITEMS COPY").small());
            ui.checkbox(&mut self.t.carry_size, "SIZE").on_hover_text("New items start with the size of the last item");
            ui.checkbox(&mut self.t.carry_spec, "SPEC").on_hover_text("New items start with its gauge, seam and connectors");
            ui.checkbox(&mut self.t.carry_loc, "LOCATION").on_hover_text("New items start with its system, phase and location tags");
            ui.separator();
            if let Some(s) = sel {
                let sys = if s.f.contains_key("system") { s.get("system").to_string() } else { "SA".into() };
                let opts: Vec<(String, String)> = ["SA", "RA", "EA", "OA", "GEX"].iter().map(|v| (v.to_string(), v.to_string())).chain([(String::new(), "\u{2014}".to_string())]).collect();
                if let Some(v) = combo_aria(ui, "rap-sys", &format!("System of {}", s.id), &sys, &opts, 60.0) {
                    self.t.set_field("system", &v);
                    self.changed();
                }
                if let Some(v) = text_aria(ui, &format!("Phase of {}", s.id), s.get("phase"), "Phase", 56.0) {
                    self.t.set_field("phase", &v);
                    self.changed();
                }
                if let Some(v) = text_aria(ui, &format!("Tag of {}", s.id), s.get("tag"), "Tag / AHU", 76.0) {
                    self.t.set_field("tag", &v);
                    self.changed();
                }
            }
            ui.separator();
            if ui.button("+ RUN\u{2026}").on_hover_text("Add a whole straight run - full joints + the odd piece").clicked() {
                self.run.open = true;
            }
        });
    }

    fn set_sel_size(&mut self, w: &str, d: &str) {
        self.t.set_field("w", w);
        self.t.set_field("d", d);
        self.changed();
    }

    /// The fitting library: search and the tiles by group.
    fn library(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("FITTING LIBRARY").small().strong());
        ui.horizontal(|ui| {
            if let Some(v) = text_aria(ui, "Find a fitting", &self.fit_search, "Find a fitting\u{2026} e.g. square bend, boot, takeoff", 200.0) {
                self.fit_search = v;
            }
            if labelled_button(ui, "ALL", "Open the full fitting picker").clicked() {
                self.picker = true;
            }
        });
        // the library scrolls on its own, so JOB ITEMS stays in view under it
        let picked = egui::ScrollArea::vertical().id_salt("jd-lib-scroll").max_height(320.0).show(ui, |ui| self.tiles(ui, "dock")).inner;
        if let Some(name) = picked {
            self.t.set_fit(&name);
            self.changed();
        }
    }

    /// The tiles matching the search; the name of the one clicked.
    fn tiles(&mut self, ui: &mut Ui, salt: &str) -> Option<String> {
        let q = self.fit_search.trim().to_lowercase();
        let sel_fit = self.t.selected().map(|s| s.fit().to_string()).unwrap_or_default();
        let mut picked = None;
        ui.push_id(salt, |ui| {
            for (cat, tiles) in catalog::groups() {
                let shown: Vec<_> = tiles.into_iter().filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q) || t.cat.to_lowercase().contains(&q)).collect();
                if shown.is_empty() {
                    continue;
                }
                ui.label(RichText::new(cat).small().weak());
                ui.horizontal_wrapped(|ui| {
                    for t in shown {
                        if ui.selectable_label(t.name == sel_fit, t.name).clicked() {
                            picked = Some(t.name.to_string());
                        }
                    }
                });
            }
        });
        picked
    }

    /// JOB ITEMS: a row per item, + ADD, + RUN..., DUPLICATE.
    fn items_list(&mut self, ui: &mut Ui) {
        ui.label(RichText::new(format!("JOB ITEMS ({})", self.t.items.len())).small().strong());
        ui.label(RichText::new("ENTER ADVANCES \u{b7} CTRL+D DUPLICATES \u{b7} DELETE REMOVES").small().weak());
        if self.t.items.is_empty() {
            ui.label("No items \u{2014} click a fitting above to add the first one.");
        }
        let mut select = None;
        let mut delete = None;
        let ids: Vec<String> = self.t.items.iter().map(|i| i.id.clone()).collect();
        for (k, it) in self.t.items.iter().enumerate() {
            let selected = self.t.sel.as_deref() == Some(&it.id);
            ui.push_id(&it.id, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::Button::selectable(selected, RichText::new(&it.id).strong()));
                    if self.focus_row.as_deref() == Some(&it.id) {
                        r.request_focus();
                    }
                    if r.clicked() {
                        select = Some(it.id.clone());
                    }
                    if r.has_focus() {
                        let (down, up, del) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Delete)));
                        if down || up {
                            let j = if down { (k + 1).min(ids.len() - 1) } else { k.saturating_sub(1) };
                            select = Some(ids[j].clone());
                        }
                        if del {
                            delete = Some(it.id.clone());
                        }
                    }
                    ui.label(dims_for(it));
                    ui.label(format!("\u{d7}{}", it.get("qty")));
                    if labelled_button(ui, "\u{d7}", &format!("Remove {}", it.id)).on_hover_text(format!("Remove {} (Delete on the row)", it.id)).clicked() {
                        delete = Some(it.id.clone());
                    }
                });
                ui.label(RichText::new(spec_line(it)).small());
                if let Some(e) = self.t.item_err(&it.id) {
                    ui.label(RichText::new(format!("(!) {}", e.line())).small().color(ui.visuals().error_fg_color)).on_hover_text(&e.message);
                }
            });
        }
        self.focus_row = None;
        if let Some(id) = select {
            self.t.sel = Some(id.clone());
            self.focus_row = Some(id);
        }
        if let Some(id) = delete {
            let i = ids.iter().position(|x| *x == id).unwrap_or(0);
            let next = ids.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| ids.get(j))).cloned();
            self.t.remove_item(&id);
            self.focus_row = next;
            self.changed();
        }
        ui.horizontal(|ui| {
            if ui.button("+ ADD").on_hover_text("Add a new item and choose its fitting").clicked() {
                self.t.add_item();
                self.picker = true;
                self.changed();
            }
            if ui.button("+ RUN\u{2026}").on_hover_text("Add a whole straight run \u{2014} full joints + the odd piece").clicked() {
                self.run.open = true;
            }
            let dup = format!("DUPLICATE {}", self.t.sel.clone().unwrap_or_default());
            if ui.add_enabled(!self.t.items.is_empty(), egui::Button::new(dup)).on_hover_text("Copy the selected item (Ctrl+D)").clicked() {
                let id = self.t.sel.clone().unwrap_or_default();
                self.t.duplicate_item(&id);
                self.changed();
            }
        });
    }

    /// The middle of the takeoff: the empty job's card, or the selected item's title, chip,
    /// notes and the engine's word on it (the 3D preview is not built yet).
    fn preview(&mut self, ui: &mut Ui) {
        if self.t.items.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("NO ITEMS").strong().size(20.0));
                ui.label("Pick a fitting from the palette to start the takeoff \u{2014} or load the sample job.");
                if ui.button("LOAD SAMPLE JOB").clicked() {
                    self.t.load_sample_job();
                    self.changed();
                }
                if ui.button("+ STRAIGHT DUCT").clicked() {
                    self.t.add_seed_item();
                    self.changed();
                }
            });
            return;
        }
        let Some(sel) = self.t.selected().cloned() else { return };
        ui.label(RichText::new(format!("PREVIEW \u{2014} ITEM {}", sel.id)).strong());
        let tile = sel.tile();
        let cut = crate::item::cuttable(&sel, &crate::item::api_item(&sel));
        if !cut {
            ui.label(RichText::new("PREVIEW ONLY \u{2014} NOT CUT YET").small().strong());
        } else if let Some(chip) = tile.and_then(|t| t.chip) {
            ui.label(RichText::new(chip).small());
        }
        ui.label(dims_for(&sel));
        for n in notes(&sel) {
            ui.label(format!("\u{2022} {n}"));
        }
        if let Some(e) = self.t.item_err(&sel.id) {
            ui.label(RichText::new(e.message.clone()).color(ui.visuals().error_fg_color));
        }
        if !self.t.server_err.is_empty() && self.t.item_errs.is_empty() {
            ui.label(RichText::new(self.t.server_err.clone()).color(ui.visuals().error_fg_color));
        }
        ui.add_space(12.0);
        ui.label(RichText::new("The 3D preview and the blank outlines are not built in the Rust page yet.").small().weak());
    }

    /// The selected item's property grid.
    fn props(&mut self, ui: &mut Ui) {
        let Some(sel) = self.t.selected().cloned() else {
            ui.label("Properties appear when the first item is added. Enter advances fields \u{b7} Ctrl+D duplicates the item.");
            return;
        };
        let mut g = Grid::default();
        let tile = sel.tile();
        // PRESET
        ui.horizontal(|ui| {
            let opts: Vec<(String, String)> = self.t.presets.iter().map(|p| (p.name.clone(), p.name.clone())).collect();
            if let Some(v) = combo(ui, "jd-preset", "PRESET", &self.t.preset_name, &opts, 160.0) {
                self.t.apply_preset_named(&v);
                self.changed();
            }
            if ui.button("SAVE AS\u{2026}").on_hover_text("Save current fields as a named custom preset").clicked() {
                self.save_preset = Some(format!("{}ga custom", sel.get("gauge")));
            }
        });
        egui::Grid::new("jd-fields").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            head(ui, "DIMENSIONS \u{2014} INSIDE, INCHES");
            let fields: Vec<(&str, Option<&str>)> = tile.map(|t| t.fields.to_vec()).unwrap_or_else(|| vec![("w", None), ("d", None), ("len", None)]);
            for (k, own) in fields {
                // a row of the other construction is neither shown nor posted (the classic `gate`)
                if crate::item::g2_hidden(&sel, k) {
                    continue;
                }
                let (label, unit) = catalog::field_def(k);
                let label = own.unwrap_or(label);
                g.text(ui, k, label, &sel.shown(k), unit, "");
            }
            // the tile's choice rows (construction, face, shape ...)
            for s in tile.map(|t| t.sels).unwrap_or(&[]) {
                g.combo(ui, s.key, s.label, &sel.shown(s.key), s.options);
            }
            if tile.is_some_and(|t| t.round_pos) {
                head(ui, "ROUND POSITION");
                let rxm = or(&sel, "rxm", "central");
                g.combo(ui, "rxm", "Along width", &rxm, catalog::ALONG_WIDTH);
                g.text_enabled(ui, "rxe", "Along width - inches past the side", &or(&sel, "rxe", "0"), "in", rxm.starts_with("past_"));
                let rym = or(&sel, "rym", "central");
                g.combo(ui, "rym", "Along depth", &rym, catalog::ALONG_DEPTH);
                g.text_enabled(ui, "rye", "Along depth - inches past the side", &or(&sel, "rye", "0"), "in", rym.starts_with("past_"));
                ui.label("");
                ui.label(format!("Round centre works out {} along W / {} along D off the square centre", frac(parse_in(&or(&sel, "offx", "0")).abs()), frac(parse_in(&or(&sel, "offy", "0")).abs())));
                ui.end_row();
            }
            if tile.is_some_and(|t| t.seam_on) {
                let v = or(&sel, "seamOn", "depth");
                g.combo(ui, "seamOn", "Seam on", &v, catalog::SEAM_ON);
                if v != "depth" {
                    ui.label("");
                    ui.label(RichText::new("First article: the standard construction splits the depth sides.").small());
                    ui.end_row();
                }
            }
            g.text(ui, "qty", "Quantity", sel.get("qty"), "", "");
            head(ui, "MATERIAL");
            g.combo(ui, "gauge", "Gauge", sel.get("gauge"), catalog::GAUGES);
            g.combo_words(ui, "mat", "Material", sel.get("mat"), catalog::MATERIALS);
            // a tile whose flanges are the connection has no connector rows
            let conns_on = tile.is_none_or(|t| t.conns);
            let conns = catalog::conn_options(tile);
            if conns_on {
                head(ui, "CONNECTORS");
                g.combo_words(ui, "connIn", "Side A conn.", sel.get("connIn"), &conns);
                if catalog::is_raw_flange(sel.get("connIn")) {
                    g.text(ui, "flangeA", "Side A flange depth", &or(&sel, "flangeA", "1"), "in", "");
                }
            }
            let conn_b = conns_on && tile.is_none_or(|t| t.conn_b);
            if conn_b {
                g.combo_words(ui, "connOut", "Side B conn.", sel.get("connOut"), &conns);
                if catalog::is_raw_flange(sel.get("connOut")) {
                    g.text(ui, "flangeB", "Side B flange depth", &or(&sel, "flangeB", "1"), "in", "");
                }
            }
            let (w, d) = (sel.inches("w"), sel.inches("d"));
            let elbow = tile.is_some_and(|t| t.family == "elbow");
            let drive = [
                ("Auto (smaller side)".to_string(), if w == d { "Auto \u{2014} square: throat & heel".to_string() } else { "Auto \u{2014} shorter side".to_string() }),
                ("Width sides".to_string(), format!("{}{} sides", if elbow { "Cheeks \u{2014} " } else { "Width \u{2014} " }, frac(w))),
                ("Depth sides".to_string(), format!("{}{} sides", if elbow { "Throat & heel \u{2014} " } else { "Depth \u{2014} " }, frac(d))),
            ];
            g.combo_owned(ui, "driveOn", "Drive on", sel.get("driveOn"), &drive);
            head(ui, "SEAM & CONSTRUCTION");
            g.combo_words(ui, "lock", "Lock", sel.get("lock"), &catalog::lock_options(tile));
            if tile.is_some_and(|t| t.api == "straight_rect" || t.api == "blank") {
                g.combo(ui, "cutOn", "Cut on", if sel.get("cutOn") == "coil_line" { "coil_line" } else { "table" }, catalog::CUT_ON);
            }
            let plain_trans = tile.is_some_and(|t| t.family == "trans4" && t.api == "transition_rect");
            if plain_trans {
                let con = if sel.has("transCon") { sel.get("transCon").to_string() } else { trans_con_default(&sel).to_string() };
                g.combo_words(ui, "transCon", "Wrap construction", &con, catalog::WRAP_CONSTRUCTIONS);
                if con == "Wrap w/ breaks" {
                    g.text(ui, "lipLeadDepth", "Lip, start (depth)", sel.get("lipLeadDepth"), "in", "0 = none");
                    g.combo_words(ui, "lipLeadDir", "Lip, start (dir)", &or(&sel, "lipLeadDir", "Up"), catalog::UP_DOWN);
                    g.text(ui, "lipTrailDepth", "Lip, end (depth)", sel.get("lipTrailDepth"), "in", "0 = none");
                    g.combo_words(ui, "lipTrailDir", "Lip, end (dir)", &or(&sel, "lipTrailDir", "Up"), catalog::UP_DOWN);
                }
            } else {
                let shown = if sel.get("construction") == SPEC_AUTO { SPEC_AUTO.to_string() } else { eff_str_con(&sel) };
                g.combo_words(ui, "construction", "Construction", &shown, catalog::CONSTRUCTIONS);
            }
            g.combo_words(ui, "pressure", "Pressure class", sel.get("pressure"), catalog::PRESSURES);
            head(ui, "JOB METADATA");
            g.text(ui, "piece", "Piece #", sel.get("piece"), "", "");
            g.text(ui, "location", "Location / Zone", sel.get("location"), "", "");
            g.combo_words(ui, "liner", "Liner", &or(&sel, "liner", "No Liner"), catalog::LINERS);
            g.text(ui, "special", "Special instr.", sel.get("special"), "", "e.g. SEE ME BEFORE FORMING");
            ui.label("Bought out");
            let mut b = sel.has("buyout");
            if ui.checkbox(&mut b, "not cut - on the bought-out list").on_hover_text("Bought, not cut: the item is left out of the nest and listed on the BOUGHT OUT report").changed() {
                g.changes.push(("buyout".into(), if b { "1".into() } else { String::new() }));
            }
            ui.end_row();
            head(ui, "SCOPE");
            for (k, label, ph) in catalog::SCOPES {
                g.text(ui, k, label, sel.get(k), "", ph);
            }
        });
        if let Some(i) = g.advance
            && let Some(next) = g.ids.get(i + 1)
        {
            ui.memory_mut(|m| m.request_focus(*next));
        }
        for (k, v) in g.changes {
            self.t.set_field(&k, &v);
            self.changed();
        }
    }

    /// Job Files: what the last GENERATE wrote, or why nothing was.
    fn files(&mut self, ui: &mut Ui) {
        let name = engine::job_folder_name(&self.t.job_number).unwrap_or_default();
        ui.label(RichText::new(format!("JOB FILES \u{2014} {}", self.t.job_number)).strong());
        if !self.last_gen.err.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("NOTHING WAS WRITTEN \u{2014} {}", self.last_gen.err)).color(ui.visuals().error_fg_color));
                if ui.button("RETRY").clicked() {
                    self.last_gen.err.clear();
                    self.generate(false);
                }
                if labelled_button(ui, "\u{d7}", "Dismiss").clicked() {
                    self.last_gen.err.clear();
                }
            });
        }
        let dir = self.setup.out_root.join(&name);
        let mut rows: Vec<(String, u64)> = std::fs::read_dir(&dir)
            .map(|r| r.filter_map(|e| e.ok()).filter(|e| e.path().is_file()).map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().map(|m| m.len()).unwrap_or(0))).collect())
            .unwrap_or_default();
        rows.retain(|r| !r.0.starts_with('.'));
        rows.sort();
        if rows.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("NO FILES FOR THIS JOB YET").strong());
            ui.label("Generate the job to write cut programs, DXF and labels. Reports and recuts are below.");
            if ui.button("GENERATE JOB").clicked() {
                self.generate(false);
            }
            return;
        }
        ui.label(RichText::new(format!("FILES ({})", rows.len())).small().strong());
        egui::Grid::new("jd-files").striped(true).show(ui, |ui| {
            ui.label("FILE");
            ui.label("TYPE");
            ui.label("SIZE");
            ui.end_row();
            for (f, size) in &rows {
                ui.label(f);
                ui.label(file_type(f));
                ui.label(file_size(*size));
                ui.end_row();
            }
        });
        ui.label(format!("Written to {}", dir.display()));
    }

    fn windows(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.picker {
            let mut open = true;
            let mut picked = None;
            egui::Window::new("CHOOSE A FITTING").open(&mut open).default_width(520.0).show(&ctx, |ui| {
                if let Some(v) = text_aria(ui, "Find a fitting in the picker", &self.fit_search, "Find a fitting\u{2026} e.g. square bend, boot, takeoff", 260.0) {
                    self.fit_search = v;
                }
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| picked = self.tiles(ui, "picker"));
            });
            if let Some(name) = picked {
                self.t.set_fit(&name);
                self.changed();
                open = false;
            }
            self.picker = open;
        }
        if self.run.open {
            let mut close = false;
            egui::Window::new("ADD A STRAIGHT RUN").collapsible(false).show(&ctx, |ui| {
                ui.label("Enter the total run \u{2014} full joints go in as one line item and the odd piece finishes the run. Gauge, material, connectors, and seam copy from the last job item.");
                egui::Grid::new("jd-run").show(ui, |ui| {
                    for (label, f) in [("WIDTH (IN)", 0), ("DEPTH (IN)", 1), ("TOTAL RUN (FT-IN, e.g. 32' 6)", 2), ("JOINT LENGTH (IN)", 3)] {
                        let cur = [&self.run.w, &self.run.d, &self.run.total, &self.run.joint][f].clone();
                        if let Some(v) = text(ui, label, &cur, "", 90.0) {
                            *[&mut self.run.w, &mut self.run.d, &mut self.run.total, &mut self.run.joint][f] = v;
                        }
                        ui.end_row();
                    }
                });
                ui.label(run_summary(&Takeoff::run_calc(&self.run.w, &self.run.d, &self.run.total, &self.run.joint)));
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        close = true;
                    }
                    if ui.button("ADD RUN").clicked() && self.t.add_run(&self.run.w, &self.run.d, &self.run.total, &self.run.joint) {
                        close = true;
                        self.changed();
                    }
                });
            });
            if close {
                self.run.open = false;
            }
        }
        if let Some(lines) = self.ask_rest.clone() {
            let mut answer = None;
            egui::Window::new("GENERATE THE REST?").collapsible(false).show(&ctx, |ui| {
                for l in &lines {
                    ui.label(l);
                }
                ui.label("The rest of the job is cut as it stands.");
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        answer = Some(false);
                    }
                    if ui.button("GENERATE THE REST").clicked() {
                        answer = Some(true);
                    }
                });
            });
            if let Some(a) = answer {
                self.ask_rest = None;
                if a {
                    self.generate(true);
                }
            }
        }
        if let Some(name) = self.save_preset.clone() {
            let mut answer = None;
            let mut cur = name;
            egui::Window::new("SAVE THIS SPECIFICATION").collapsible(false).show(&ctx, |ui| {
                ui.label("Gauge, connectors, drive side, lock, construction and pressure class are kept under a name you can pick again.");
                if let Some(v) = text(ui, "NAME", &cur, "", 180.0) {
                    cur = v;
                }
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        answer = Some(false);
                    }
                    if ui.button("SAVE").clicked() {
                        answer = Some(true);
                    }
                });
            });
            match answer {
                Some(true) => {
                    self.t.save_preset(&cur);
                    self.save_preset = None;
                }
                Some(false) => self.save_preset = None,
                None => self.save_preset = Some(cur),
            }
        }
    }
}

/// The row's spec line: fitting, gauge, connectors, seam.
pub fn spec_line(it: &Item) -> String {
    let fit = if it.has("fit") && it.get("fit") != "Straight duct" { format!("{} \u{b7} ", it.get("fit")) } else { String::new() };
    let g = if it.get("gauge") == "Auto" { "Auto gauge".to_string() } else { format!("{}ga", it.get("gauge")) };
    let conn = if it.get("connIn") == it.get("connOut") { it.get("connIn").to_string() } else { format!("{} / {}", it.get("connIn"), it.get("connOut")) };
    format!("{fit}{g} \u{b7} {conn} \u{b7} {}", it.get("lock"))
}

/// The preview's notes for an item (the drive side, a flange meeting a Pittsburgh, the
/// wrap with breaks).
pub fn notes(it: &Item) -> Vec<String> {
    let mut out = Vec::new();
    let (w, d) = (it.inches("w"), it.inches("d"));
    let elbow = it.tile().is_some_and(|t| t.family == "elbow");
    let drive = match it.get("driveOn") {
        "Width sides" => 'W',
        "Depth sides" => 'D',
        _ if w < d => 'W',
        _ => 'D',
    };
    let side = |p: char| {
        if elbow {
            if p == 'W' { format!("cheeks ({} sides)", frac(w)) } else { format!("throat & heel ({} sides)", frac(d)) }
        } else {
            format!("{} sides", frac(if p == 'W' { w } else { d }))
        }
    };
    let auto = matches!(it.get("driveOn"), "Width sides" | "Depth sides");
    if it.get("connIn") == "Slip & Drive" || it.get("connOut") == "Slip & Drive" {
        let pair = side(drive) + if auto { "" } else if w == d { ", auto: square" } else { ", auto: shorter side" };
        out.push(format!("Drives on {pair} \u{b7} slips on {} \u{2014} labeling + folding only", side(if drive == 'W' { 'D' } else { 'W' })));
    }
    if it.get("lock") == "Pittsburgh" && (catalog::is_flange(it.get("connIn")) || catalog::is_flange(it.get("connOut"))) {
        out.push("Flange meets Pittsburgh: seam starts 2\" from TDC/TDF edge \u{b7} half-notch at strip boundary, no cutback".into());
    }
    if it.tile().is_some_and(|t| t.family == "trans4" && t.api == "transition_rect") {
        let con = if it.has("transCon") { it.get("transCon").to_string() } else { trans_con_default(it).to_string() };
        if con == "Wrap w/ breaks" {
            let word = if it.tile().is_some_and(|t| t.same_size) { "Offset" } else { "Transition" };
            out.push(format!("{word}: wrap w/ breaks \u{2014} 2 combined-panel wraps (BTM+RGT, TOP+LFT), notched at the break"));
        }
    }
    out
}

/// The run window's summary line.
pub fn run_summary(c: &RunCalc) -> String {
    match c {
        RunCalc::Err(e) => (*e).to_string(),
        RunCalc::Ok { total, joint, n_full, rem, drop, .. } => {
            let mut s = format!("{} run: {n_full} \u{d7} {} joint{}", crate::units::feet_in(*total), crate::units::fmt_in(*joint), if *n_full == 1 { "" } else { "s" });
            if *rem > 0.0 {
                s += &format!(" + 1 \u{d7} {} odd piece", crate::units::fmt_in(*rem));
            }
            if *drop {
                s += " (a stub under 1\" is left off)";
            }
            s
        }
    }
}

fn file_type(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.ends_with(".cnc") || lower.ends_with(".nc") {
        "PROGRAM"
    } else if lower.ends_with(".dxf") {
        "DXF"
    } else if lower.ends_with(".pdf") {
        "PDF"
    } else if lower.ends_with(".zpl") {
        "LABELS"
    } else if lower.ends_with(".json") {
        "JOB FILE"
    } else if lower.ends_with(".csv") {
        "CSV"
    } else {
        "TEXT"
    }
}

fn file_size(n: u64) -> String {
    if n < 1024 { format!("{n} B") } else if n < 1024 * 1024 { format!("{:.1} KB", n as f64 / 1024.0) } else { format!("{:.1} MB", n as f64 / 1048576.0) }
}

fn or(it: &Item, k: &str, d: &str) -> String {
    if it.has(k) { it.get(k).to_string() } else { d.to_string() }
}

fn head(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).small().strong());
    ui.end_row();
}

/// A label and a one-line text field labelled by it; the new text when it changed.
pub fn text(ui: &mut Ui, label: &str, value: &str, hint: &str, width: f32) -> Option<String> {
    let l = ui.label(label);
    let mut s = value.to_string();
    let r = ui.add(TextEdit::singleline(&mut s).hint_text(hint).desired_width(width)).labelled_by(l.id);
    r.changed().then_some(s)
}

/// A one-line text field with no label on screen, named for the reader (an aria label).
pub fn text_aria(ui: &mut Ui, aria: &str, value: &str, hint: &str, width: f32) -> Option<String> {
    let mut s = value.to_string();
    let r = ui.add(TextEdit::singleline(&mut s).hint_text(hint).desired_width(width));
    let a = aria.to_string();
    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, a.clone()));
    r.changed().then_some(s)
}

/// A button whose reader name differs from its glyph.
pub fn labelled_button(ui: &mut Ui, glyph: &str, aria: &str) -> egui::Response {
    let r = ui.button(glyph);
    let a = aria.to_string();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, a.clone()));
    r
}

/// A label and a drop-down of (value, words); the value picked.
pub fn combo(ui: &mut Ui, salt: &str, label: &str, current: &str, opts: &[(String, String)], width: f32) -> Option<String> {
    ui.label(label);
    combo_aria(ui, salt, label, current, opts, width)
}

/// A drop-down named `aria` for the reader; the value picked.
pub fn combo_aria(ui: &mut Ui, salt: &str, aria: &str, current: &str, opts: &[(String, String)], width: f32) -> Option<String> {
    let shown = opts.iter().find(|o| o.0 == current).map(|o| o.1.clone()).unwrap_or_else(|| current.to_string());
    let mut out = None;
    let ir = egui::ComboBox::from_id_salt(salt).selected_text(shown).width(width).height(640.0).show_ui(ui, |ui| {
        for (v, t) in opts {
            if ui.selectable_label(v == current, t).clicked() {
                out = Some(v.clone());
            }
        }
    });
    let a = aria.to_string();
    ir.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, a.clone()));
    out
}

/// The property grid's rows: each change kept to be set after drawing, the text fields'
/// ids in order (Enter moves to the next).
#[derive(Default)]
struct Grid {
    changes: Vec<(String, String)>,
    ids: Vec<egui::Id>,
    advance: Option<usize>,
}

impl Grid {
    fn text(&mut self, ui: &mut Ui, key: &str, label: &str, value: &str, unit: &str, hint: &str) {
        self.field(ui, key, label, value, unit, true, hint);
    }

    fn text_enabled(&mut self, ui: &mut Ui, key: &str, label: &str, value: &str, unit: &str, enabled: bool) {
        self.field(ui, key, label, value, unit, enabled, "");
    }

    fn field(&mut self, ui: &mut Ui, key: &str, label: &str, value: &str, unit: &str, enabled: bool, hint: &str) {
        let l = ui.label(label);
        let mut s = value.to_string();
        let r = ui.add_enabled(enabled, TextEdit::singleline(&mut s).hint_text(hint).desired_width(120.0).id_salt(("jd-f", key))).labelled_by(l.id);
        if r.changed() {
            self.changes.push((key.into(), s));
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.advance = Some(self.ids.len());
        }
        self.ids.push(r.id);
        ui.label(unit);
        ui.end_row();
    }

    fn combo(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str, opts: &[(&str, &str)]) {
        let o: Vec<(String, String)> = opts.iter().map(|(v, t)| (v.to_string(), t.to_string())).collect();
        self.combo_owned(ui, key, label, current, &o);
    }

    fn combo_words(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str, opts: &[&str]) {
        let o: Vec<(String, String)> = opts.iter().map(|v| (v.to_string(), v.to_string())).collect();
        self.combo_owned(ui, key, label, current, &o);
    }

    fn combo_owned(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str, opts: &[(String, String)]) {
        if let Some(v) = combo(ui, &format!("jd-f-{key}"), label, current, opts, 170.0) {
            self.changes.push((key.into(), v));
        }
        ui.label("");
        ui.end_row();
    }
}
