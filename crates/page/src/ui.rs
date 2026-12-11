//! The page drawn with egui: the header (project, job number, totals, GENERATE JOB), the
//! tab bar, the Takeoff (quick entry bar, fitting library, job items, the selected item's
//! properties) and Job Files, and the windows they open.

use crate::catalog::{self, SPEC_AUTO};
use crate::cut::{self, CutView};
use crate::engine::{self, Generated};
use crate::item::{Item, dims_for, eff_str_con, trans_con_default};
use crate::jobtable::{self, BlankCache, JobTable};
use crate::library::Lib;
use crate::takeoff::{RunCalc, Takeoff};
use crate::units::{frac, parse_in};
use almostcam_engine::Standards;
use egui::{Key, Modifiers, RichText, Role, TextEdit, Ui, WidgetInfo};
use std::path::PathBuf;

pub mod chrome;
mod estimatetab;
mod filemenu;
mod flatdraw;
mod libtab;
pub mod pickwin;
mod pickui;
mod verify;
pub mod recutui;
mod meshdraw;
mod setupcard;
mod speccards;
mod stdtab;
pub mod stockwin;
pub mod importwin;
pub mod nestextra;
pub mod segwin;
pub mod diagwin;
pub mod designwin;
pub mod nesttab;
pub mod panes;
pub mod winkeys;
pub use verify::verify_words;
pub use filemenu::{Ask, AskWhat, ImportWin, Jf, JobRow, SaveWin, Then};

/// Where the page reads its standards and writes its jobs.
pub struct PageSetup {
    pub standards: Standards,
    /// The folder each job's folder is written in (`<out>/<job number>/`).
    pub out_root: PathBuf,
    /// The label templates folder, when the program has one.
    pub templates: Option<PathBuf>,
    /// The folder saved jobs, the autosave and the recent list live in.
    pub jobs_dir: PathBuf,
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

/// A COPY / SAVE / PRINT note under the program's head: its words, whether it is an error,
/// and the program it was about (the classic keeps a note with its program).
#[derive(Debug, Clone, PartialEq)]
pub struct ProgNote {
    pub msg: String,
    pub error: bool,
    pub key: String,
}

/// The Cut Programs the engine last made, for the job it was made for.
#[derive(Default)]
struct CutCache {
    key: String,
    view: Option<CutView>,
    /// The last run the engine accepted, kept while it refuses the job (marked STALE).
    last_good: Option<CutView>,
    err: String,
}

/// LOAD DXF's window: the typed path of a .dxf file and why it was not read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DxfWin {
    pub path: String,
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
    /// The fitting library's choices: tile size, SHOW, family, favourites.
    pub lib: Lib,
    /// The item row that lights for a second after a change (its id and when it goes out), and
    /// the page's clock in seconds.
    pub flash: Option<(String, f64)>,
    pub now: f64,
    /// How many property rows sit below the pane's visible edge (the cue's count).
    pub fields_more: usize,
    /// The 3D preview's view buttons, its DIMS toggle and the engine's meshes by item.
    pub view: crate::preview3d::View,
    pub dims_on: bool,
    meshes: std::collections::HashMap<String, Option<crate::preview3d::Mesh>>,
    pub run: RunWin,
    /// GENERATE's question (GENERATE THE REST?), its lines.
    pub ask_rest: Option<Vec<String>>,
    /// SAVE THIS SPECIFICATION's name, while its window is open.
    pub save_preset: Option<String>,
    /// LOAD DXF's window (where the file is) and the words the last load left under the
    /// button: the item it was for, whether it was refused, and what it said.
    pub dxf_win: Option<DxfWin>,
    pub dxf_msg: Option<(String, bool, String)>,
    /// The verify flash over the preview: its words and when it goes out.
    pub verify_flash: Option<(String, f64)>,
    pub last_gen: GenState,
    /// The Job Files tab: the folder read and the reports written.
    pub fl: crate::files::FilesState,
    /// The Nest tab: the sheets, the zoom, the parts picked.
    pub nest: nesttab::NestUi,
    /// The Cut Programs tab: the program shown, the note under its head, and the last text
    /// COPY put on the clipboard.
    pub prog_sel: usize,
    pub prog_note: Option<ProgNote>,
    /// The program note was on the screen in the last frame (it belongs to one program).
    prog_shown: bool,
    pub copied: Option<String>,
    cut: CutCache,
    /// The JOB table's SHOW / SORT / SET choices and the blanks it asked the engine for.
    pub jt: JobTable,
    blanks: BlankCache,
    /// The quick entry bar's W and D.
    pub rap_w: String,
    pub rap_d: String,
    dirty: bool,
    focus_row: Option<String>,
    /// Job files: the name, the unsaved mark, the windows and the autosave.
    pub jf: filemenu::Jf,
    /// HELP > DIAGNOSTICS: the paths it needs and the file it made.
    pub diag: diagwin::Diag,
    /// PRINT and PRINT MAP hand their PDF to the system's viewer (a test turns this off).
    pub open_files: bool,
    /// The LABELS panel and the RECUT / REPRINT list.
    pub rc: recutui::Rc,
    /// The app can show the system's file dialog (it answers `take_picks` with `picked`); when it
    /// cannot, the windows keep their typed FILE line and show no CHOOSE FILE... button.
    pub native_pick: bool,
    picks: Vec<crate::pick::PickReq>,
    /// The LABEL DESIGNER window.
    pub designer: crate::labeldesign::Ld,
    /// FACE LARGER THAN STOCK: the window and what was answered.
    pub stock: stockwin::StockUi,
    /// The standards profile in use (the program sets it); none shows no badge.
    pub profile: Option<crate::shell::Profile>,
    /// The Shop Standards tab: the rows as typed, the head's words and the cards' draft.
    pub shop: crate::standards::StdUi,
    /// The FIRST RUN setup card and the first-cut checklist.
    pub first: crate::firstrun::FirstRun,
    /// The licence state the header badge, the GENERATE button and the Shop Standards license
    /// card read (the engine's answer: "off in this build" until the program sets another).
    pub license: serde_json::Value,
    /// The live regions that carry the page's messages to a screen reader.
    pub live: crate::announce::Announcer,
    /// A skip link was taken: where the keyboard goes next.
    pub skip: Option<crate::skip::Skip>,
    /// The side panes' widths and folds, and the windows asked for again.
    pub lay: panes::Layout,
}

impl Page {
    /// The page on a setup, its job run once.
    pub fn new(setup: PageSetup) -> Self {
        let shop = crate::standards::StdUi::load(&setup.standards.data);
        let lib = Lib::load(&setup.jobs_dir);
        let mut p = Self {
            t: Takeoff::new(),
            setup,
            tab: Tab::Takeoff,
            picker: false,
            fit_search: String::new(),
            lib,
            flash: None,
            now: 0.0,
            run: RunWin {
                joint: "59".into(),
                ..RunWin::default()
            },
            ask_rest: None,
            save_preset: None,
            dxf_win: None,
            dxf_msg: None,
            verify_flash: None,
            last_gen: GenState::default(),
            fl: crate::files::FilesState::default(),
            nest: nesttab::NestUi::default(),
            prog_sel: 0,
            prog_note: None,
            prog_shown: false,
            copied: None,
            cut: CutCache::default(),
            jt: JobTable::default(),
            blanks: BlankCache::default(),
            view: crate::preview3d::View::default(),
            dims_on: true,
            fields_more: 0,
            meshes: Default::default(),
            rap_w: String::new(),
            rap_d: String::new(),
            dirty: true,
            focus_row: None,
            jf: filemenu::Jf::default(),
            diag: diagwin::Diag::default(),
            open_files: true,
            rc: recutui::Rc::default(),
            native_pick: false,
            picks: Vec::new(),
            designer: crate::labeldesign::Ld::default(),
            stock: stockwin::StockUi::default(),
            profile: None,
            shop,
            first: crate::firstrun::FirstRun::default(),
            license: almostcam_labels::page::unrestricted_license(),
            live: crate::announce::Announcer::default(),
            skip: None,
            lay: panes::Layout::default(),
        };
        let std_data = p.setup.standards.data.clone();
        p.t.presets_from_standards(&std_data);
        p.refresh();
        p.mark_clean();
        p.load_list();
        p.check_restore();
        p
    }

    /// The job run again on the engine (after a change).
    pub fn refresh(&mut self) {
        // an edit drops the nest made by hand: it belongs to the pieces it was made for
        self.t.sync_hand();
        engine::refresh(&mut self.t, &self.setup.standards);
        self.dirty = false;
    }

    fn changed(&mut self) {
        self.dirty = true;
    }

    /// The selected item's row lights for a second (the classic `flashRow`).
    pub fn flash_sel(&mut self) {
        if let Some(id) = self.t.sel.clone() {
            self.flash = Some((id, self.now + 1.0));
        }
    }

    /// The id of the row that is lit, while it is.
    pub fn flashed(&self) -> Option<&str> {
        self.flash
            .as_ref()
            .filter(|f| self.now < f.1)
            .map(|f| f.0.as_str())
    }

    fn window_open(&self) -> bool {
        self.picker
            || self.run.open
            || self.file_window_open()
            || self.ask_rest.is_some()
            || self.nest.x.seg.is_some()
            || self.diag.open
            || self.designer.open
            || self.save_preset.is_some()
            || self.dxf_win.is_some()
            || self.stock.open
            || self.shop.confirm
            || self.shop.leave.is_some()
    }

    /// GENERATE JOB (`asked`: the question was answered GENERATE THE REST).
    pub fn generate(&mut self, asked: bool) {
        // the cut gate: a licence that does not allow cutting writes nothing
        if !crate::licence::view(Some(&self.license)).can_cut {
            self.last_gen.err = crate::licence::refusal(&self.license);
            self.tab = Tab::Files;
            return;
        }
        let tpl = self.setup.templates.clone();
        match engine::generate(
            &mut self.t,
            &self.setup.standards,
            &self.setup.out_root,
            tpl.as_deref(),
            asked,
        ) {
            Generated::Written { dir, files } => {
                // a job that started on a saved remnant has now used it (the server's rule)
                if let Some(id) = self.t.kept_ui.get("startRem").and_then(|r| r.get("id")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    let job = self.t.job_number.clone();
                    if let Err(e) = almostcam_labels::stores::mark_remnant_used(&self.setup.jobs_dir, id, &job, &almostcam_labels::stores::Clock::system()) {
                        self.t.say(&format!("Remnant not marked used \u{2014} {}", e.message), true);
                    }
                    self.nest.x.rem.loaded = false;
                }
                self.fl.rows = None;
                self.last_gen = GenState {
                    files,
                    dir: Some(dir),
                    err: String::new(),
                };
                self.tab = Tab::Files;
            }
            Generated::AskRest(lines) => self.ask_rest = Some(lines),
            Generated::Refused(msg) if msg == "Add at least one item first." => {
                self.t.say(&msg, true)
            }
            Generated::Refused(msg) => {
                self.last_gen.err = msg;
                self.tab = Tab::Files;
            }
        }
    }

    /// The whole page in `ui`.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.now = ui.input(|i| i.time);
        self.blanks.job_spec = self.t.job_spec();
        self.blanks.machine = self.t.machine.clone();
        self.blanks.stock = self.t.stock.clone();
        if let Some((_, until)) = &self.flash {
            if self.now >= *until {
                self.flash = None;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        self.skip_links(ui.ctx());
        self.keys(ui);
        egui::Panel::top("jd-head").show(ui, |ui| self.header(ui));
        egui::Panel::top("jd-tabs").show(ui, |ui| self.tabs(ui));
        if self.jf.restore.is_some() {
            egui::Panel::top("jd-restore").show(ui, |ui| self.restore_bar(ui));
        }
        if self.t.toast.is_some() {
            egui::Panel::bottom("jd-toast").show(ui, |ui| self.toast(ui));
        }
        self.page_anchor(ui);
        match self.tab {
            Tab::Takeoff => self.takeoff(ui),
            Tab::Files => {
                egui::CentralPanel::default().show(ui, |ui| self.files(ui));
            }
            Tab::Nest => self.nest_tab(ui),
            Tab::Cut => self.cut_tab(ui),
            Tab::Estimate => self.estimate_tab(ui),
            Tab::Standards => self.standards_tab(ui),
        }
        self.windows(ui);
        self.std_windows(ui.ctx());
        self.stock_window(ui.ctx());
        self.stock_tick(ui.ctx());
        self.file_windows(ui.ctx());
        self.import_tick(ui.ctx());
        // the tray of minimised windows, after every window has been drawn
        chrome::tray(ui.ctx());
        if self.dirty {
            self.refresh();
        }
        self.autosave_tick(ui);
        self.live_regions(ui.ctx());
    }

    /// The skip links: hidden until the keyboard reaches one (a one pixel target that opens to
    /// its words while it has the keyboard); Enter takes the keyboard to its place.
    fn skip_links(&mut self, ctx: &egui::Context) {
        let links = crate::skip::links(self.tab, self.t.items.is_empty());
        let mut taken = None;
        egui::Area::new(egui::Id::unique("jd-skip"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(8.0, 8.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (which, words) in &links {
                        let id = egui::Id::unique(("jd-skip-link", *words));
                        let on = ui.memory(|m| m.has_focus(id));
                        let size = if on { egui::vec2(220.0, 28.0) } else { egui::vec2(1.0, 1.0) };
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        let r = ui.interact(rect, id, egui::Sense::click());
                        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, *words));
                        if on {
                            let p = ui.painter();
                            p.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
                            p.rect_stroke(rect, 2.0, egui::Stroke::new(2.0, ui.visuals().selection.bg_fill), egui::StrokeKind::Inside);
                            p.text(rect.center(), egui::Align2::CENTER_CENTER, *words, egui::FontId::proportional(12.0), ui.visuals().strong_text_color());
                        }
                        if r.clicked() {
                            taken = Some(*which);
                        }
                    }
                });
            });
        if let Some(w) = taken {
            self.take_skip(w);
        }
    }

    /// The start of the page's body: SKIP TO THE PAGE lands here, and the next Tab reaches the
    /// page's first control.
    fn page_anchor(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique("jd-page-anchor");
        // the link landed on the anchor last frame: hand the keyboard on to the page's first control
        // (this must come before the anchor registers, or the move has nothing after it to land on)
        let go = egui::Id::unique("jd-page-anchor-go");
        if ui.data(|d| d.get_temp::<bool>(go)).unwrap_or(false) && ui.memory(|m| m.has_focus(id)) {
            ui.data_mut(|d| d.insert_temp(go, false));
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
        }
        let at = ui.available_rect_before_wrap().min;
        let r = ui.interact(egui::Rect::from_min_size(at, egui::vec2(1.0, 1.0)), id, egui::Sense::focusable_noninteractive());
        r.widget_info(|| WidgetInfo::labeled(Role::GenericContainer, true, "Page"));
        if self.skip == Some(crate::skip::Skip::Page) {
            r.request_focus();
            ui.data_mut(|d| d.insert_temp(go, true));
            self.skip = None;
        }
    }

    /// Takes the keyboard to the place a skip link names (the places read `skip` as they draw).
    pub fn take_skip(&mut self, w: crate::skip::Skip) {
        use crate::skip::Skip;
        match w {
            Skip::JobItems => self.focus_row = self.t.sel.clone(),
            other => self.skip = Some(other),
        }
        self.nest.take_skip(w);
    }

    /// What the live regions say now: the toast (with the UNDO the classic adds), the Shop
    /// Standards line, the Cut Programs note, the LOAD DXF line, the Nest's words and a refused
    /// GENERATE.
    fn watch_live(&mut self) {
        let toast = self.t.toast.as_ref().map(|t| {
            (
                if t.undo.is_some() { format!("{} \u{2014} UNDO puts it back (Ctrl+Z)", t.msg) } else { t.msg.clone() },
                t.error,
            )
        });
        self.live.watch("toast", toast);
        let std = self.shop.msg.as_ref().map(|m| (m.text.clone(), m.error));
        self.live.watch("std", std);
        let shown = std::mem::take(&mut self.prog_shown);
        let prog = self.prog_note.as_ref().filter(|_| shown).map(|n| (n.msg.clone(), n.error));
        self.live.watch("prog", prog);
        let dxf = self.dxf_msg.as_ref().map(|(_, e, t)| (t.clone(), *e));
        self.live.watch("dxf", dxf);
        let verify = self.verify_flash.as_ref().map(|(w, _)| (w.clone(), false));
        self.live.watch("verify", verify);
        let nest = (!self.nest.announce.is_empty()).then(|| (self.nest.announce.clone(), false));
        self.live.watch("nest", nest);
        let gen_err = (!self.last_gen.err.is_empty()).then(|| (self.last_gen.err.clone(), true));
        self.live.watch("gen", gen_err);
    }

    /// The two regions: one polite, one assertive, a pixel each, in the accessibility tree
    /// only.
    fn live_regions(&mut self, ctx: &egui::Context) {
        self.watch_live();
        egui::Area::new(egui::Id::unique("jd-live"))
            .order(egui::Order::Background)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .interactable(false)
            .show(ctx, |ui| {
                for (key, text, live, role) in [
                    ("jd-live-polite", self.live.msg.clone(), egui::accesskit::Live::Polite, Role::Status),
                    ("jd-live-assertive", self.live.err.clone(), egui::accesskit::Live::Assertive, Role::Alert),
                ] {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 1.0), egui::Sense::hover());
                    let r = ui.interact(rect, egui::Id::unique(key), egui::Sense::hover());
                    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text.clone()));
                    ui.ctx().accesskit_node_builder(r.id, |n| {
                        n.set_role(role);
                        n.set_live(live);
                        n.set_live_atomic();
                        n.set_label(text.clone());
                    });
                }
            });
    }

    fn keys(&mut self, ui: &mut Ui) {
        self.esc_key(ui.ctx());
        self.file_keys(ui);
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_d, ctrl_z) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::D),
                i.key_pressed(Key::Z) && i.modifiers.command && !i.modifiers.shift,
            )
        });
        if ctrl_d
            && !typing
            && !self.window_open()
            && self.tab == Tab::Takeoff
            && !self.t.items.is_empty()
        {
            let id = self.t.sel.clone().unwrap_or_default();
            self.t.duplicate_item(&id);
            self.flash_sel();
            self.changed();
        }
        if ctrl_z
            && !typing
            && !self.window_open()
            && self.tab == Tab::Takeoff
            && self.t.toast.as_ref().is_some_and(|t| t.undo.is_some())
        {
            self.t.undo_change();
            self.changed();
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        let row = ui.horizontal(|ui| {
            ui.label(RichText::new("AlmostCAM").strong().size(18.0));
            let co = crate::shell::company_line(&self.setup.standards);
            if !co.is_empty() {
                ui.label(RichText::new(co.to_uppercase()).small());
            }
            let badge = crate::shell::profile_badge(self.profile.as_ref());
            if !badge.is_empty() {
                let neutral = self.profile.as_ref().is_some_and(|p| p.neutral);
                let col = if neutral {
                    ui.visuals().warn_fg_color
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.label(RichText::new(badge.to_uppercase()).small().color(col))
                    .on_hover_text("Shop Standards profile driving every allowance/notch number");
            }
            let lic = crate::licence::view(Some(&self.license));
            if !lic.badge.is_empty() {
                let col = match lic.tone {
                    crate::licence::Tone::Quiet => ui.visuals().weak_text_color(),
                    crate::licence::Tone::Warn => ui.visuals().warn_fg_color,
                    crate::licence::Tone::Error => ui.visuals().error_fg_color,
                };
                ui.label(RichText::new(&lic.badge).small().color(col)).on_hover_text(&lic.title);
            }
            self.file_menu(ui);
            ui.separator();
            if let Some(v) = text(ui, "PROJ", &self.t.proj, "project", 160.0) {
                self.t.proj = v;
            }
            if let Some(v) = text(ui, "JOB #", &self.t.job_number, "", 70.0) {
                self.t.job_number = v;
                self.changed();
            }
            self.job_colour(ui);
            ui.separator();
            let n = self.t.items.len();
            ui.label(format!("{n} {}", if n == 1 { "ITEM" } else { "ITEMS" }));
            let pieces = self
                .t
                .pieces
                .map(|p| p.to_string())
                .unwrap_or_else(|| "\u{2014}".into());
            ui.label(format!(
                "{pieces} {}",
                if pieces == "1" { "PIECE" } else { "PIECES" }
            ));
            let sheets = self
                .t
                .sheets
                .map(|p| p.to_string())
                .unwrap_or_else(|| "\u{2014}".into());
            ui.label(format!(
                "{sheets} {}",
                if sheets == "1" { "SHEET" } else { "SHEETS" }
            ));
            let (word, _) = crate::stockask::stock_words(
                &self.setup.standards,
                &self.t.machine,
                &self.t.stock,
            );
            let (used, kw) = crate::shell::coil_kpi(self.t.coil_used.filter(|_| self.t.sheets.is_some()), word);
            ui.label(format!("{used} {kw}")).on_hover_text(if self.t.sheets.is_some() {
                if word == "sheet" {
                    "Counted by the engine: pieces placed, sheets and sheet length used of the current nest"
                } else {
                    "Counted by the engine: pieces placed, sheets and coil of the current nest"
                }
            } else {
                "Waiting for the engine"
            });
            ui.label(crate::shell::weight_kpi(
                self.t.items.is_empty(),
                !self.t.server_err.is_empty(),
                self.t.weight_lb,
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut b = RichText::new(&lic.gen_label).strong();
                if !lic.can_cut {
                    b = b.color(ui.visuals().error_fg_color);
                }
                if ui.button(b).on_hover_text(&lic.gen_title).clicked()
                {
                    self.generate(false);
                }
            });
        });
        // the job colour as a band along the foot of the header
        let col = self.t.job_color();
        if let Some(c) = parse_hex(&col) {
            let r = row.response.rect;
            ui.painter().rect_filled(
                egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 3.0), r.max),
                0.0,
                c,
            );
        }
    }

    /// The job colour: a picker (the classic default shown while none is set) and a clear button.
    fn job_colour(&mut self, ui: &mut Ui) {
        let cur = self.t.job_color();
        let set = parse_hex(&cur);
        let c = set.unwrap_or(egui::Color32::from_rgb(0xd9, 0x82, 0x2b));
        let mut rgb = [c.r(), c.g(), c.b()];
        let r = egui::color_picker::color_edit_button_srgb(ui, &mut rgb).on_hover_text(if set.is_some() {
            format!("Job colour {cur} - on every label and along the top of the page")
        } else {
            "No job colour - pick one to band every label of this job".to_string()
        });
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Job colour"));
        if r.changed() {
            self.t
                .set_job_color(&format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
            self.changed();
        }
        if set.is_some() && labelled_button(ui, "x", "Clear the job colour").on_hover_text("Clear the job colour").clicked() {
            self.t.set_job_color("");
            self.changed();
        }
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
        let mut reset = false;
        ui.horizontal(|ui| {
            let mut ids = Vec::new();
            for (tab, label, group) in defs {
                if !group.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(group).small().weak());
                }
                let r = ui.selectable_label(self.tab == tab, label.to_uppercase());
                if r.clicked() {
                    self.go_tab(tab);
                    self.fl.rows = None;
                }
                // the arrows belong to the tab bar while a tab has the keyboard (egui would
                // otherwise move the focus to the nearest widget)
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        r.id,
                        egui::EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                ids.push((tab, r.id, r.has_focus()));
            }
            // the tab keys: Left and Right move to the next tab, Home and End to the ends
            if let Some(i) = ids.iter().position(|t| t.2) {
                let n = ids.len();
                let j = ui.input_mut(|inp| {
                    if inp.consume_key(Modifiers::NONE, Key::ArrowRight) {
                        Some((i + 1) % n)
                    } else if inp.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                        Some((i + n - 1) % n)
                    } else if inp.consume_key(Modifiers::NONE, Key::Home) {
                        Some(0)
                    } else if inp.consume_key(Modifiers::NONE, Key::End) {
                        Some(n - 1)
                    } else {
                        None
                    }
                });
                if let Some(j) = j {
                    self.go_tab(ids[j].0);
                    self.fl.rows = None;
                    ui.memory_mut(|m| m.request_focus(ids[j].1));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(RichText::new("RESET LAYOUT").small())
                    .on_hover_text("Put every pane and window back to its default size, place and state")
                    .clicked()
                {
                    reset = true;
                }
                self.help_menu(ui);
            });
        });
        if reset {
            self.reset_layout(ui.ctx());
        }
    }

    /// RESET LAYOUT: every pane and window back to its default size and place.
    pub fn reset_layout(&mut self, ctx: &egui::Context) {
        ctx.memory_mut(|m| m.reset_areas());
        ctx.data_mut(|d| d.remove_by_type::<egui::containers::panel::PanelState>());
        self.nest.view_reset();
        self.lay.reset();
        chrome::forget_all(ctx);
    }

    /// An opener asked for a window again: one that sits in the tray comes back out of it.
    pub fn open_again(&mut self, title: &str) {
        self.lay.again.push(title.to_string());
    }

    fn toast(&mut self, ui: &mut Ui) {
        let Some(t) = self.t.toast.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            // the window's font has no double prime: the classic's `1/2″` is shown `1/2"`
            let words = t.msg.replace('\u{2033}', "\"");
            let msg = if t.error {
                RichText::new(words).color(ui.visuals().error_fg_color)
            } else {
                RichText::new(words)
            };
            ui.label(msg);
            if t.undo.is_some()
                && ui
                    .button("UNDO")
                    .on_hover_text("Put it back (Ctrl+Z)")
                    .clicked()
            {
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
        egui::Panel::bottom("jd-jobt")
            .resizable(true)
            .default_size(220.0)
            .min_size(190.0)
            .show(ui, |ui| self.job_table(ui));
        let cols = self.pane_cols(ui, &[panes::TO_LEFT, panes::TO_PROPS], 520.0);
        self.pane(ui, &panes::TO_LEFT, &cols, 0, |p, ui| {
            egui::ScrollArea::vertical()
                .id_salt("jd-left-scroll")
                .show(ui, |ui| {
                    p.library(ui);
                    ui.separator();
                    p.items_list(ui);
                });
        });
        self.pane(ui, &panes::TO_PROPS, &cols, 1, |p, ui| {
            egui::ScrollArea::vertical()
                .id_salt("jd-props-scroll")
                .show(ui, |ui| p.props(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.preview(ui));
    }

    /// The quick entry bar: size chips, W x D SET, NEW ITEMS COPY, system / phase / tag, + RUN.
    fn rap(&mut self, ui: &mut Ui) {
        // a custom part is cut as drawn: its size is the drawing's, so a typed size changes nothing
        let dxf_sel = self
            .t
            .selected()
            .and_then(Item::tile)
            .is_some_and(|t| t.dxf);
        let off = self.t.items.is_empty() || dxf_sel;
        ui.horizontal_wrapped(|ui| {
            let sel = self.t.selected().cloned();
            ui.label(RichText::new("SIZE").small());
            if dxf_sel {
                ui.label(RichText::new("A custom part is cut as drawn \u{2014} its size comes from the drawing, so setting a width and depth here would change nothing.").small());
            }
            let mut chip_ids = Vec::new();
            for (w, d) in [
                (8, 8),
                (10, 8),
                (12, 8),
                (12, 10),
                (14, 8),
                (14, 10),
                (16, 8),
                (16, 10),
                (16, 12),
                (18, 10),
                (20, 12),
                (24, 12),
            ] {
                let on = sel.as_ref().is_some_and(|s| {
                    parse_in(s.get("w")) == f64::from(w) && parse_in(s.get("d")) == f64::from(d)
                });
                let r = ui.add_enabled(!off, egui::Button::selectable(on, format!("{w}\u{d7}{d}")));
                chip_ids.push(r.id);
                if r.clicked() {
                    self.set_sel_size(&w.to_string(), &d.to_string());
                }
            }
            libtab::rove(ui, &chip_ids);
            ui.add_enabled_ui(!off, |ui| {
                if let Some(v) = text_aria(ui, "Width to set", &self.rap_w, "W", 44.0) {
                    self.rap_w = v;
                }
                ui.label("\u{d7}");
                if let Some(v) = text_aria(ui, "Depth to set", &self.rap_d, "D", 44.0) {
                    self.rap_d = v;
                }
                if ui.button("SET").clicked()
                    && parse_in(&self.rap_w) > 0.0
                    && parse_in(&self.rap_d) > 0.0
                {
                    let (w, d) = (self.rap_w.clone(), self.rap_d.clone());
                    self.set_sel_size(&w, &d);
                }
            });
            ui.separator();
            ui.label(RichText::new("NEW ITEMS COPY").small());
            ui.checkbox(&mut self.t.carry_size, "SIZE")
                .on_hover_text("New items start with the size of the last item");
            ui.checkbox(&mut self.t.carry_spec, "SPEC")
                .on_hover_text("New items start with its gauge, seam and connectors");
            ui.checkbox(&mut self.t.carry_loc, "LOCATION")
                .on_hover_text("New items start with its system, phase and location tags");
            ui.separator();
            if let Some(s) = sel {
                let sys = if s.f.contains_key("system") {
                    s.get("system").to_string()
                } else {
                    "SA".into()
                };
                let opts: Vec<(String, String)> = ["SA", "RA", "EA", "OA", "GEX"]
                    .iter()
                    .map(|v| (v.to_string(), v.to_string()))
                    .chain([(String::new(), "\u{2014}".to_string())])
                    .collect();
                if let Some(v) = combo_aria(
                    ui,
                    "rap-sys",
                    &format!("System of {}", s.id),
                    &sys,
                    &opts,
                    60.0,
                ) {
                    self.t.set_field("system", &v);
                    self.changed();
                }
                if let Some(v) = text_aria(
                    ui,
                    &format!("Phase of {}", s.id),
                    s.get("phase"),
                    "Phase",
                    56.0,
                ) {
                    self.t.set_field("phase", &v);
                    self.changed();
                }
                if let Some(v) = text_aria(
                    ui,
                    &format!("Tag of {}", s.id),
                    s.get("tag"),
                    "Tag / AHU",
                    76.0,
                ) {
                    self.t.set_field("tag", &v);
                    self.changed();
                }
            }
            ui.separator();
            if ui
                .button("+ RUN\u{2026}")
                .on_hover_text("Add a whole straight run - full joints + the odd piece")
                .clicked()
            {
                self.run.open = true;
                self.open_again("ADD A STRAIGHT RUN");
            }
        });
    }

    fn set_sel_size(&mut self, w: &str, d: &str) {
        self.t.set_field("w", w);
        self.t.set_field("d", d);
        self.flash_sel();
        self.changed();
    }

    /// A custom part was picked: its file chooser opens (the classic `dxfOnPick`).
    fn dxf_on_pick(&mut self, name: &str) {
        if catalog::tile_of(name).is_some_and(|t| t.dxf) {
            self.dxf_msg = None;
            // the part is shown flat: the classic turns 0 and tilts 90 (not the TOP button's pair)
            self.view.turn = 0.0;
            self.view.tilt = 90.0;
            self.dxf_win = Some(DxfWin::default());
            self.open_again("LOAD DXF");
        }
    }

    /// JOB ITEMS: a row per item, + ADD, + RUN..., DUPLICATE.
    fn items_list(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new(format!("JOB ITEMS ({})", self.t.items.len()))
                .small()
                .strong(),
        );
        ui.label(
            RichText::new("ENTER ADVANCES \u{b7} CTRL+D DUPLICATES \u{b7} DELETE REMOVES")
                .small()
                .weak(),
        );
        if self.t.items.is_empty() {
            ui.label("No items \u{2014} click a fitting above to add the first one.");
        }
        let mut select = None;
        let mut delete = None;
        let flashed = self.flashed().map(String::from);
        let ids: Vec<String> = self.t.items.iter().map(|i| i.id.clone()).collect();
        for (k, it) in self.t.items.iter().enumerate() {
            let selected = self.t.sel.as_deref() == Some(&it.id);
            let lit = flashed.as_deref() == Some(it.id.as_str());
            let fill = if lit {
                ui.visuals().selection.bg_fill.gamma_multiply(0.5)
            } else {
                egui::Color32::TRANSPARENT
            };
            ui.push_id(&it.id, |ui| {
              egui::Frame::new().fill(fill).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::Button::selectable(
                        selected,
                        RichText::new(&it.id).strong(),
                    ));
                    if self.focus_row.as_deref() == Some(&it.id) {
                        r.request_focus();
                    }
                    if r.clicked() {
                        select = Some(it.id.clone());
                    }
                    if r.has_focus() {
                        let (down, up, del) = ui.input(|i| {
                            (
                                i.key_pressed(Key::ArrowDown),
                                i.key_pressed(Key::ArrowUp),
                                i.key_pressed(Key::Delete),
                            )
                        });
                        if down || up {
                            let j = if down {
                                (k + 1).min(ids.len() - 1)
                            } else {
                                k.saturating_sub(1)
                            };
                            select = Some(ids[j].clone());
                        }
                        if del {
                            delete = Some(it.id.clone());
                        }
                    }
                    ui.label(dims_for(it));
                    ui.label(format!("\u{d7}{}", it.get("qty")));
                    flatdraw::row_thumb(&mut self.blanks, &self.setup.standards, ui, it);
                    if labelled_button(ui, "\u{d7}", &format!("Remove {}", it.id))
                        .on_hover_text(format!("Remove {} (Delete on the row)", it.id))
                        .clicked()
                    {
                        delete = Some(it.id.clone());
                    }
                });
                ui.label(RichText::new(spec_line(it)).small());
                if let Some(e) = self.t.item_err(&it.id) {
                    ui.label(
                        RichText::new(format!("(!) {}", e.line()))
                            .small()
                            .color(ui.visuals().error_fg_color),
                    )
                    .on_hover_text(&e.message);
                }
              });
            });
        }
        self.focus_row = None;
        if let Some(id) = select {
            self.t.sel = Some(id.clone());
            self.focus_row = Some(id);
        }
        if let Some(id) = delete {
            let i = ids.iter().position(|x| *x == id).unwrap_or(0);
            let next = ids
                .get(i + 1)
                .or_else(|| i.checked_sub(1).and_then(|j| ids.get(j)))
                .cloned();
            self.t.remove_item(&id);
            self.focus_row = next;
            self.changed();
        }
        ui.horizontal(|ui| {
            if ui
                .button("+ ADD")
                .on_hover_text("Add a new item and choose its fitting")
                .clicked()
            {
                self.t.add_item();
                self.flash_sel();
                self.picker = true;
                self.open_again("CHOOSE A FITTING");
                self.changed();
            }
            if ui
                .button("+ RUN\u{2026}")
                .on_hover_text("Add a whole straight run \u{2014} full joints + the odd piece")
                .clicked()
            {
                self.run.open = true;
                self.open_again("ADD A STRAIGHT RUN");
            }
            let dup = format!("DUPLICATE {}", self.t.sel.clone().unwrap_or_default());
            if ui
                .add_enabled(!self.t.items.is_empty(), egui::Button::new(dup))
                .on_hover_text("Copy the selected item (Ctrl+D)")
                .clicked()
            {
                let id = self.t.sel.clone().unwrap_or_default();
                self.t.duplicate_item(&id);
                self.flash_sel();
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
        let Some(sel) = self.t.selected().cloned() else {
            return;
        };
        ui.label(RichText::new(format!("PREVIEW \u{2014} ITEM {}", sel.id)).strong());
        let tile = sel.tile();
        let cut = crate::item::cuttable(&sel, &crate::item::api_item(&sel));
        // the bar's chip (the classic's `previewChip`): not cut, or a shape the engine has no model of
        let chip = if !cut {
            Some(if tile.is_some_and(|t| t.est) { "EST \u{2014} DISPLAY ONLY" } else { "PREVIEW ONLY \u{2014} NOT CUT YET" })
        } else if self.mesh_of_selected().is_some_and(|m| m.kind == "proxy") {
            Some("SHAPE NOT DRAWN YET")
        } else {
            None
        };
        if let Some(chip) = chip {
            let warn = ui.visuals().warn_fg_color;
            egui::Frame::new()
                .fill(warn.gamma_multiply(0.12))
                .stroke(egui::Stroke::new(1.0, warn.gamma_multiply(0.7)))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| ui.label(RichText::new(chip).small().color(warn)));
        }
        ui.label(dims_for(&sel));
        for n in notes(&sel) {
            ui.label(format!("\u{2022} {n}"));
        }
        let q = self.stock_question();
        if let Some(q) = &q {
            self.stock_notice(ui, q);
        }
        if let Some(e) = self.t.item_err(&sel.id).filter(|e| e.ask.is_none() || q.is_none()) {
            ui.label(RichText::new(e.message.clone()).color(ui.visuals().error_fg_color));
        }
        if !self.t.server_err.is_empty() && self.t.item_errs.is_empty() {
            ui.label(RichText::new(self.t.server_err.clone()).color(ui.visuals().error_fg_color));
        }
        self.blank_strip(ui, &sel);
        ui.add_space(8.0);
        self.preview_3d(ui, &sel);
        self.verify_flash_ui(ui);
    }

    /// The selected item's property grid.
    fn props(&mut self, ui: &mut Ui) {
        let Some(sel) = self.t.selected().cloned() else {
            ui.label("Properties appear when the first item is added. Enter advances fields \u{b7} Ctrl+D duplicates the item.");
            return;
        };
        let mut g = Grid::default();
        let tile = sel.tile();
        // the spec rows read the live standards, the job's spec and the engine's Auto answer
        let std_data = self.setup.standards.data.clone();
        let job_spec = self.t.job_spec();
        let auto_lines = {
            let std = self.setup.standards.clone();
            let doc = self.blanks.doc(&sel, &std);
            let err = self.blanks.refusal(&sel, &std);
            crate::speclib::auto_lines(&sel, doc.as_ref().map(|d| &d["auto"]), Some(err.as_str()), &std_data)
        };
        // PRESET
        ui.horizontal(|ui| {
            let opts: Vec<(String, String)> = self
                .t
                .presets
                .iter()
                .map(|p| (p.name.clone(), p.name.clone()))
                .collect();
            if let Some(v) = combo(ui, "jd-preset", "PRESET", &self.t.preset_name, &opts, 160.0) {
                self.t.apply_preset_named(&v);
                self.changed();
            }
            if ui
                .button("SAVE AS\u{2026}")
                .on_hover_text("Save current fields as a named custom preset")
                .clicked()
            {
                self.save_preset = Some(format!("{}ga custom", sel.get("gauge")));
            }
        });
        // a custom part is cut as drawn: its size is the drawing's, and it has no connectors,
        // seam or construction (the classic `showDimHead` / `showEnds`)
        let is_dxf = tile.is_some_and(|t| t.dxf);
        let dxf_say = match &self.dxf_msg {
            Some((id, err, text)) if *id == sel.id => Some((*err, text.clone())),
            _ if !sel.get("dxfSample").is_empty() && sel.get("dxfSample") != "false" => Some((
                false,
                "Sample plate shown \u{2014} load a DXF file to replace it".to_string(),
            )),
            _ => crate::item::dxf_of(&sel)
                .and_then(|d| d.get("file").and_then(|f| f.as_str().map(str::to_string)))
                .filter(|f| !f.is_empty())
                .map(|f| (false, format!("From \"{f}\""))),
        };
        egui::Grid::new("jd-fields").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            if !is_dxf {
                head(ui, "DIMENSIONS \u{2014} INSIDE, INCHES");
            }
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
                ui.add(egui::Label::new(format!("Round centre works out {} along W / {} along D off the square centre", frac(parse_in(&or(&sel, "offx", "0")).abs()), frac(parse_in(&or(&sel, "offy", "0")).abs()))).wrap());
                ui.end_row();
            }
            if tile.is_some_and(|t| t.seam_on) {
                let v = or(&sel, "seamOn", "depth");
                g.combo(ui, "seamOn", "Seam on", &v, catalog::SEAM_ON);
                if v != "depth" {
                    ui.label("");
                    ui.add(egui::Label::new(RichText::new("First article: the standard construction splits the depth sides.").small()).wrap());
                    ui.end_row();
                }
            }
            if tile.is_some_and(|t| t.shoe_style) {
                // the tilted branch leans the shoe angle; the boot stands square to the main
                let v = crate::item::eff_shoe_style(&sel);
                g.combo(
                    ui,
                    "shoeStyle",
                    "Shoe style",
                    &v,
                    &[("boot", "Boot (90\u{b0} shoe tap)"), ("tilted", "Tilted branch")],
                );
            }
            if is_dxf {
                ui.label("");
                ui.horizontal(|ui| {
                    if ui
                        .button("LOAD DXF\u{2026}")
                        .on_hover_text("Choose a .dxf file (ASCII DXF, R12 or R2000 and later). The outline and the holes are read from it and kept on this item.")
                        .clicked()
                    {
                        g.load_dxf = true;
                    }
                    if let Some((err, text)) = &dxf_say {
                        let mut t = RichText::new(text).small();
                        if *err {
                            t = t.color(ui.visuals().error_fg_color);
                        }
                        ui.label(t);
                    }
                });
                ui.label("");
                ui.end_row();
                g.combo(
                    ui,
                    "dxfUnits",
                    "Units",
                    &or(&sel, "dxfUnits", "auto"),
                    &[("auto", "Auto (from file)"), ("in", "Inches"), ("mm", "Millimetres"), ("ft", "Feet")],
                );
                g.combo(ui, "mirror", "Mirror", &or(&sel, "mirror", "As drawn"), &[("As drawn", "As drawn"), ("Turned over", "Turned over")]);
                g.text(ui, "partName", "Name", sel.get("partName"), "", "");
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
            let elbow = tile.is_some_and(|t| t.elbowish());
            let drive = [
                ("Auto (smaller side)".to_string(), if w == d { "Auto \u{2014} square: throat & heel".to_string() } else { "Auto \u{2014} shorter side".to_string() }),
                ("Width sides".to_string(), format!("{}{} sides", if elbow { "Cheeks \u{2014} " } else { "Width \u{2014} " }, frac(w))),
                ("Depth sides".to_string(), format!("{}{} sides", if elbow { "Throat & heel \u{2014} " } else { "Depth \u{2014} " }, frac(d))),
            ];
            if !is_dxf {
                g.combo_owned(ui, "driveOn", "Drive on", sel.get("driveOn"), &drive);
                head(ui, "SEAM & CONSTRUCTION");
                g.combo_words(ui, "lock", "Lock", sel.get("lock"), &catalog::lock_options(tile));
            }
            if !is_dxf && tile.is_some_and(|t| t.api == "straight_rect" || t.api == "blank") {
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
            } else if !is_dxf {
                let shown = if sel.get("construction") == SPEC_AUTO { SPEC_AUTO.to_string() } else { eff_str_con(&sel) };
                g.combo_words(ui, "construction", "Construction", &shown, catalog::CONSTRUCTIONS);
            }
            if !is_dxf && tile.is_some_and(|t| t.api == "straight_rect") && eff_str_con(&sel) == "4 panels (tab + pocket)" {
                let doc = self.blanks.doc(&sel, &self.setup.standards.clone());
                let split: serde_json::Value = serde_json::from_str(sel.get("fsplit")).unwrap_or_default();
                for (fk, label) in [("width", "W face seam"), ("depth", "D face seam")] {
                    let cur = split.get(fk).filter(|c| c.is_object());
                    let mode = cur.and_then(|c| c["mode"].as_str()).unwrap_or("");
                    g.combo(
                        ui,
                        &format!("__fsplit:{fk}"),
                        label,
                        mode,
                        &[("", "Not split"), ("equal", "Centered"), ("max", "Full sheet + filler"), ("at", "At\u{2026}")],
                    );
                    if mode == "at" {
                        let at = cur
                            .and_then(|c| c["at"].as_array())
                            .map(|a| a.iter().filter_map(serde_json::Value::as_f64).map(|v| format!("{}", (v * 10000.0).round() / 10000.0)).collect::<Vec<_>>().join(", "))
                            .unwrap_or_default();
                        g.text(ui, &format!("__fsplitat:{fk}"), "Seam at", &at, "in", "");
                    }
                    if let Some(r) = doc.as_ref().and_then(|d| d["face_split"].get(fk)).filter(|r| r.is_object()) {
                        let at: Vec<String> = r["at"].as_array().map(|a| a.iter().filter_map(serde_json::Value::as_f64).map(frac).collect()).unwrap_or_default();
                        ui.label("");
                        ui.add(egui::Label::new(RichText::new(format!("{} sheets \u{b7} seam at {} from the left corner", r["pieces"].as_u64().unwrap_or(0), at.join(", "))).small()).wrap());
                        ui.end_row();
                    }
                }
                if split.get("width").is_some() || split.get("depth").is_some() {
                    let stands = split.get("stands").and_then(|v| v.as_str()).unwrap_or("outside");
                    g.combo(ui, "__fstands", "Seam stands", stands, &[("outside", "Outside the duct"), ("inside", "Inside the duct")]);
                }
            }
            g.combo_words(ui, "pressure", "Pressure class", sel.get("pressure"), catalog::PRESSURES);
            // the spec engine's rows: the item's spec, the job's spec and what Auto resolved to
            g.combo_owned(
                ui,
                "spec",
                "Spec",
                sel.get("spec"),
                &crate::speclib::spec_pick(&std_data, "Auto \u{2014} by pressure class"),
            );
            g.combo_owned(
                ui,
                "__jobSpec",
                "Job spec",
                &job_spec,
                &crate::speclib::spec_pick(&std_data, "None \u{2014} the shop\u{2019}s default spec"),
            );
            for (line, warn) in &auto_lines {
                ui.label("");
                let mut t = RichText::new(line.replace('\u{2192}', "->")).small();
                if *warn {
                    t = t.color(ui.visuals().error_fg_color);
                }
                // wrapped to the column: a long line must not widen the pane (and move the model) a frame later
                ui.add(egui::Label::new(t).wrap());
                ui.end_row();
            }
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
        // SKIP TO THE PROPERTIES: the first field
        if self.skip == Some(crate::skip::Skip::Properties)
            && let Some(first) = g.ids.first()
        {
            ui.memory_mut(|m| m.request_focus(*first));
            self.skip = None;
        }
        // the cue stuck to the pane's bottom edge while fields hide below it (the classic's
        // `fieldsMeasure`: rows whose bottom is past the edge, less the cue's own height)
        let edge = ui.clip_rect().bottom() - 24.0 + 2.0;
        let more = g.rows.iter().filter(|y| **y + 20.0 > edge).count();
        self.fields_more = more;
        if more > 0 {
            let text = if more == 1 { "1 MORE FIELD BELOW".to_string() } else { format!("{more} MORE FIELDS BELOW") };
            let clip = ui.clip_rect();
            let bg = ui.visuals().panel_fill;
            let p = ui.painter().clone();
            let band = egui::Rect::from_min_max(egui::pos2(clip.left(), clip.bottom() - 24.0), clip.right_bottom());
            p.rect_filled(band, 0.0, bg.gamma_multiply(0.92));
            p.text(
                band.center(),
                egui::Align2::CENTER_CENTER,
                format!("v {text}"),
                egui::FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );
        }
        for (k, v) in g.changes {
            if k == "dxfUnits" {
                self.t.set_dxf_units(&v);
            } else if k == "__jobSpec" {
                self.t.set_job_spec(&v);
            } else if let Some(face) = k.strip_prefix("__fsplit:") {
                let net = self.t.selected().map_or(0.0, |s| parse_in(s.get(if face == "width" { "w" } else { "d" })));
                let eq = self.blanks.doc(&self.t.selected().cloned().unwrap_or_default(), &self.setup.standards.clone());
                let seams: Vec<serde_json::Value> = eq
                    .as_ref()
                    .and_then(|d| d["face_split"].get(face))
                    .and_then(|r| r["at"].as_array().cloned())
                    .filter(|a| !a.is_empty())
                    .unwrap_or_else(|| vec![serde_json::json!(net / 2.0)]);
                let rule = match v.as_str() {
                    "" => None,
                    "at" => Some(serde_json::json!({"mode": "at", "at": seams})),
                    m => Some(serde_json::json!({"mode": m})),
                };
                self.t.fsplit_set(face, rule);
            } else if let Some(face) = k.strip_prefix("__fsplitat:") {
                let at: Vec<serde_json::Value> = v
                    .split([',', ';'])
                    .map(|t| parse_in(t.trim()))
                    .filter(|x| x.is_finite())
                    .map(|x| serde_json::json!(x))
                    .collect();
                self.t.fsplit_set(face, Some(serde_json::json!({"mode": "at", "at": at})));
            } else if k == "__fstands" {
                self.t.fsplit_stands(&v);
            } else {
                self.t.set_field(&k, &v);
            }
            self.changed();
        }
        if g.load_dxf {
            self.dxf_win = Some(DxfWin::default());
            self.open_again("LOAD DXF");
        }
        self.computed_card(ui, &sel);
    }

    /// COMPUTED - THIS ITEM: the engine's numbers for the selected item, folded to one line.
    fn computed_card(&mut self, ui: &mut Ui, sel: &Item) {
        let std = self.setup.standards.clone();
        let card = crate::stockask::stock_card(&std, &self.t.machine, &self.t.stock);
        let (word, _) = crate::stockask::stock_words(&std, &self.t.machine, &self.t.stock);
        let stock = crate::computed::Stock { sheet: word == "sheet", width: card.map(|c| c.width), usable: card.map(|c| c.hi - c.lo) };
        let doc = self.blanks.doc(sel, &std);
        let refusal = self.blanks.refusal(sel, &std);
        let info = self.blanks.of(sel, &std);
        let lb = jobtable::lb_per_sf(sel, &info, &std);
        let seam = |key: &str| {
            let s = std.block("seams").get(key).cloned().unwrap_or_default();
            (s.get("allow_a").and_then(|v| v.as_f64()).unwrap_or(0.0), s.get("allow_b").and_then(|v| v.as_f64()).unwrap_or(0.0))
        };
        let est = crate::estflat::estimate(sel, &seam).unwrap_or_default();
        let mut rows = crate::computed::rows_est(sel, doc.as_ref(), &refusal, stock, lb, &est);
        // the job run's word on the item: refused, or asking (the classic's `selErr` row, first)
        if let Some(e) = self.t.item_err(&sel.id) {
            rows.retain(|r| r.k != "Engine");
            let field = e.ask.as_ref().map(|a| a["field"].as_str());
            rows.insert(0, crate::computed::engine_row(field));
        }
        if rows.is_empty() {
            return;
        }
        ui.separator();
        let (sum, tone) = crate::computed::summary(&rows);
        let head = egui::CollapsingHeader::new(RichText::new("COMPUTED \u{2014} THIS ITEM").small().strong())
            .id_salt("jd-computed")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("jd-computed-grid").num_columns(2).show(ui, |ui| {
                    for r in &rows {
                        ui.label(RichText::new(&r.k).small());
                        let mut t = RichText::new(&r.v).strong();
                        match r.tone {
                            crate::computed::Tone::Danger => t = t.color(ui.visuals().error_fg_color),
                            crate::computed::Tone::Accent => t = t.color(ui.visuals().selection.stroke.color),
                            crate::computed::Tone::Warn => t = t.color(ui.visuals().warn_fg_color),
                            crate::computed::Tone::Plain => {}
                        }
                        // the value wraps to the pane: a long piece list must not widen it
                        ui.add(egui::Label::new(t).wrap());
                        ui.end_row();
                    }
                });
            });
        if head.body_response.is_none() && !sum.is_empty() {
            let mut t = RichText::new(sum).small();
            if tone == crate::computed::Tone::Danger {
                t = t.color(ui.visuals().error_fg_color);
            }
            ui.label(t);
        }
    }

    /// Job Files: what the last GENERATE wrote, or why nothing was.
    /// The JOB table: the totals line, the SHOW / SORT / SET bar and a row per item.
    fn job_table(&mut self, ui: &mut Ui) {
        let std = self.setup.standards.clone();
        let infos: Vec<jobtable::BlankInfo> = self
            .t
            .items
            .iter()
            .map(|it| self.blanks.of(it, &std))
            .collect();
        let totals = jobtable::job_totals(&self.t.items, &infos, &std);
        let head = ui.horizontal(|ui| {
            let chev = if self.jt.open { "HIDE" } else { "SHOW" };
            let r = ui.add(
                egui::Button::new(RichText::new(format!("JOB   {totals}")).strong()).frame(false),
            );
            let r = r.on_hover_text("Show or hide the job table");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(chev).small().weak())
            });
            r
        });
        if head.inner.clicked() {
            self.jt.open = !self.jt.open;
        }
        if !self.jt.open {
            return;
        }
        ui.separator();
        let items = self.t.items.clone();
        let key_opts: Vec<(String, String)> = catalog::SCOPES
            .iter()
            .map(|s| (s.0.to_string(), s.1.to_string()))
            .collect();
        let mut clear = false;
        let mut set = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("SHOW").small());
            if let Some(v) = combo_aria(
                ui,
                "jt-fkey",
                "Filter by which scope tag",
                &self.jt.f_key,
                &key_opts,
                110.0,
            ) {
                self.jt.f_key = v;
                self.jt.f_val.clear();
            }
            let mut vals: Vec<(String, String)> =
                vec![(String::new(), "Any".into()), ("-".into(), "(none)".into())];
            vals.extend(
                JobTable::values(&items, &self.jt.f_key)
                    .into_iter()
                    .map(|v| (v.clone(), v)),
            );
            if let Some(v) = combo_aria(
                ui,
                "jt-fval",
                "Show only items with this value",
                &self.jt.f_val,
                &vals,
                110.0,
            ) {
                self.jt.f_val = v;
            }
            ui.label(RichText::new("SORT").small());
            let mut sorts = vec![(String::new(), "Takeoff order".to_string())];
            sorts.extend(key_opts.iter().cloned());
            if let Some(v) = combo_aria(ui, "jt-sort", "SORT", &self.jt.sort, &sorts, 120.0) {
                self.jt.sort = v;
            }
            let co = ui
                .add(egui::Button::selectable(
                    self.jt.co_view,
                    JobTable::co_label(&items),
                ))
                .on_hover_text("Only the items with a change order, grouped by change order");
            if co.clicked() {
                self.jt.co_view = !self.jt.co_view;
            }
            let shown = self.jt.shown_words(&items);
            if !shown.is_empty() {
                ui.label(RichText::new(shown).small());
                if ui.button("SHOW ALL").clicked() {
                    clear = true;
                }
            }
            ui.separator();
            ui.label(RichText::new("SET").small());
            if let Some(v) = combo_aria(ui, "jt-bkey", "SET", &self.jt.bulk_key, &key_opts, 110.0) {
                self.jt.bulk_key = v;
            }
            if let Some(v) = text_aria(
                ui,
                "The value to set",
                &self.jt.bulk_val,
                "value (empty = clear)",
                140.0,
            ) {
                self.jt.bulk_val = v;
            }
            let n = self.jt.n_checked(&items);
            let tip = format!(
                "Set the tag on {} (an empty value clears it)",
                if n > 0 {
                    format!("{n} ticked {}", if n == 1 { "item" } else { "items" })
                } else {
                    "the selected item".into()
                }
            );
            if ui
                .button(self.jt.bulk_button(&items))
                .on_hover_text(tip)
                .clicked()
            {
                set = true;
            }
        });
        if clear {
            self.jt.clear();
        }
        if set {
            let (msg, err) = self.jt.clone().bulk_set(&mut self.t);
            self.t.say(&msg, err);
            if !err {
                self.changed();
            }
        }
        let vis: Vec<jobtable::Row> = self
            .jt
            .visible(&items)
            .into_iter()
            .map(|it| {
                let bk = self.blanks.of(it, &std);
                jobtable::row_of(it, &bk, &std)
            })
            .collect();
        let mut tick_all = None;
        let mut tick = None;
        let mut select = None;
        let mut delete = None;
        egui::ScrollArea::both()
            .id_salt("jd-jobt-scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("jd-jobt-grid")
                    .striped(true)
                    .num_columns(13)
                    .show(ui, |ui| {
                        let all =
                            !vis.is_empty() && vis.iter().all(|r| self.jt.checked.contains(&r.id));
                        let mut a = all;
                        let r = ui.checkbox(&mut a, "");
                        r.widget_info(|| {
                            WidgetInfo::selected(Role::CheckBox, true, all, "Tick every item shown")
                        });
                        if r.changed() {
                            tick_all = Some(a);
                        }
                        for h in [
                            "#", "FITTING", "SIZE", "QTY", "MAT", "CONN", "SF", "LOC", "DWG", "CO",
                            "$", "",
                        ] {
                            ui.label(RichText::new(h).small().strong());
                        }
                        ui.end_row();
                        for r in &vis {
                            let on = self.jt.checked.contains(&r.id);
                            let mut b = on;
                            let c = ui.checkbox(&mut b, "");
                            let aria = format!("Tick {} for SET ON TICKED", r.id);
                            c.widget_info(|| {
                                WidgetInfo::selected(Role::CheckBox, true, on, aria.clone())
                            });
                            if c.changed() {
                                tick = Some((r.id.clone(), b));
                            }
                            let sel = self.t.sel.as_deref() == Some(&r.id);
                            let idr = ui
                                .add(egui::Button::selectable(sel, RichText::new(&r.id).strong()));
                            // named apart from the item list's own row button of the same id
                            let name = format!("{} in the job table", r.id);
                            idr.widget_info(|| {
                                WidgetInfo::labeled(Role::Button, true, name.clone())
                            });
                            if idr.clicked() {
                                select = Some(r.id.clone());
                            }
                            if idr.has_focus() && ui.input(|i| i.key_pressed(Key::Delete)) {
                                delete = Some(r.id.clone());
                            }
                            let mut row_hit = false;
                            ui.vertical(|ui| {
                                row_hit |= ui.add(egui::Label::new(&r.fit).sense(egui::Sense::CLICK)).clicked();
                                if let Some(e) = self.t.item_err(&r.id) {
                                    let col = if e.ask.is_some() {
                                        ui.visuals().warn_fg_color
                                    } else {
                                        ui.visuals().error_fg_color
                                    };
                                    ui.label(
                                        RichText::new(format!("(!) {}", e.line()))
                                            .small()
                                            .color(col),
                                    )
                                    .on_hover_text(&e.message);
                                }
                            });
                            for cell in [
                                &r.dims, &r.qty, &r.mat, &r.conn, &r.sf, &r.loc, &r.dwg, &r.co,
                                &r.cost,
                            ] {
                                row_hit |= ui.add(egui::Label::new(cell).sense(egui::Sense::CLICK)).clicked();
                            }
                            if row_hit {
                                select = Some(r.id.clone());
                            }
                            if labelled_button(ui, "DEL", &format!("Remove {}", r.id))
                                .on_hover_text(format!("Remove {}", r.id))
                                .clicked()
                            {
                                delete = Some(r.id.clone());
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(on) = tick_all {
            for r in &vis {
                if on {
                    self.jt.checked.insert(r.id.clone());
                } else {
                    self.jt.checked.remove(&r.id);
                }
            }
        }
        if let Some((id, on)) = tick {
            if on {
                self.jt.checked.insert(id);
            } else {
                self.jt.checked.remove(&id);
            }
        }
        if let Some(id) = select {
            self.t.sel = Some(id);
        }
        if let Some(id) = delete {
            self.t.remove_item(&id);
            self.jt.checked.remove(&id);
            self.changed();
        }
    }

    /// The Cut Programs for the job as it stands, made again when the job changed.
    fn cut_refresh(&mut self) {
        let key = serde_json::to_string(&self.t.job_payload()).unwrap_or_default()
            + &self.t.items.len().to_string();
        if self.cut.view.is_some() && self.cut.key == key {
            return;
        }
        self.cut.key = key;
        match cut::compute(&self.t, &self.setup.standards) {
            Ok(v) => {
                self.cut.err.clear();
                self.cut.last_good = Some(v.clone()).filter(|v| !v.programs.is_empty());
                self.cut.view = Some(v);
            }
            Err(e) => {
                // the engine refused the job: the last good run stays, marked STALE
                self.cut.err = e.clone();
                let mut v = self.cut.last_good.clone().unwrap_or_default();
                v.stale = !v.programs.is_empty();
                if v.programs.is_empty() {
                    v.note = cut::note_for(&v, "", &e);
                }
                self.cut.view = Some(v);
            }
        }
    }

    /// The key a note belongs to: the program's name and the end of its text.
    fn prog_key(view: &CutView, i: usize) -> String {
        let name = view
            .programs
            .get(i)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let text = view.text(i);
        let tail: String = text
            .chars()
            .rev()
            .take(24)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("{name}:{}:{tail}", text.chars().count())
    }

    fn prog_say(&mut self, key: String, msg: String, error: bool) {
        self.prog_note = Some(ProgNote { msg, error, key });
    }

    /// COPY: the program's text on the clipboard.
    fn prog_copy(&mut self, ui: &Ui, view: &CutView, i: usize) {
        let text = view.text(i);
        let name = view
            .programs
            .get(i)
            .map_or_else(|| "The program".to_string(), |p| p.name.clone());
        ui.ctx().copy_text(text.clone());
        self.copied = Some(text);
        self.prog_say(
            Self::prog_key(view, i),
            format!("{name} copied \u{2014} paste it where you need it."),
            false,
        );
    }

    /// The job's own folder, where a program saved from this tab goes.
    fn job_dir(&self) -> Result<PathBuf, String> {
        engine::job_folder_name(&self.t.job_number).map(|n| self.setup.out_root.join(n))
    }

    /// Writes `text` as `name` in the job's folder (a temporary file renamed into place).
    /// Writes bytes as `name` in the job's folder.
    pub(super) fn write_bytes_in_job_dir(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let dir = self.job_dir()?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("the job's folder could not be made: {e}"))?;
        let to = dir.join(name);
        std::fs::write(&to, bytes).map_err(|e| format!("{name} could not be written: {e}"))?;
        Ok(to)
    }

    fn write_in_job_dir(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let dir = self.job_dir()?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("the job's folder could not be made: {e}"))?;
        let tmp = dir.join(format!(".{name}.part"));
        let to = dir.join(name);
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, &to))
            .map_err(|e| format!("{name} could not be written: {e}"))?;
        Ok(to)
    }

    /// SAVE .CNC: the engine's own text, the same file GENERATE JOB writes, in the job's folder.
    fn prog_save(&mut self, view: &CutView, i: usize) {
        let name = view
            .programs
            .get(i)
            .map_or_else(|| format!("{}.cnc", self.t.job_number), |p| p.name.clone());
        let key = Self::prog_key(view, i);
        match self.write_in_job_dir(&name, &view.text(i)) {
            Ok(p) => self.prog_say(
                key,
                format!(
                    "{name} saved to {} \u{2014} the same file GENERATE JOB writes.",
                    p.parent()
                        .map(|d| d.display().to_string())
                        .unwrap_or_default()
                ),
                false,
            ),
            Err(e) => self.prog_say(key, e, true),
        }
    }

    /// PRINT: the program's title, its summary and the whole text as one print file in the
    /// job's folder (this window has no printer of its own).
    fn prog_print(&mut self, view: &CutView, i: usize) {
        let Some(p) = view.programs.get(i) else {
            return;
        };
        let key = Self::prog_key(view, i);
        let pdf = crate::printpdf::program_pdf(&p.name, &p.sum, &p.gcode);
        let file = format!("{}-print.pdf", p.name);
        match self.write_bytes_in_job_dir(&file, &pdf) {
            Ok(path) => {
                let opened = if self.open_files { crate::files::open_file(&path) } else { Err("opening is switched off".to_string()) };
                let words = match opened {
                    Ok(()) => format!("The program is open in your PDF viewer to print \u{2014} the file is {}.", path.display()),
                    Err(e) => format!("The program is written to {} \u{2014} print that file. ({e})", path.display()),
                };
                self.prog_say(key, words, false)
            }
            Err(e) => self.prog_say(key, e, true),
        }
    }

    /// The Cut Programs tab: a program per sheet on the left, its G-code on the right.
    fn cut_tab(&mut self, ui: &mut Ui) {
        self.cut_refresh();
        let view = self.cut.view.clone().unwrap_or_default();
        let sel = self.prog_sel.min(view.programs.len().saturating_sub(1));
        let mut pick = None;
        let cols = self.pane_cols(ui, &[panes::C_LIST], 300.0);
        self.pane(ui, &panes::C_LIST, &cols, 0, |_, ui| {
                egui::ScrollArea::vertical()
                    .id_salt("jd-cut-list-scroll")
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("CUT PROGRAMS ({})", view.programs.len()))
                                .small()
                                .strong(),
                        );
                        if view.empty_job {
                            ui.label("No programs yet \u{2014} the job has no items.");
                        }
                        if !view.note.is_empty() && !view.empty_job {
                            ui.label(RichText::new(&view.note).color(ui.visuals().error_fg_color));
                        }
                        for (i, p) in view.programs.iter().enumerate() {
                            let words = format!("{}\n{}\n{}", p.name, p.meta, p.stock);
                            let r = ui.add(
                                egui::Button::selectable(i == sel, words)
                                    .min_size(egui::vec2(ui.available_width(), 0.0)),
                            );
                            if r.clicked() {
                                pick = Some(i);
                            }
                        }
                    });
        });
        let mut act = None;
        egui::CentralPanel::default().show(ui, |ui| {
            let name = view.programs.get(sel).map_or("NO PROGRAM", |p| p.name.as_str());
            let why = view.why_off(sel);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("G-CODE \u{2014} {name}")).small().strong());
                if view.stale {
                    ui.label(RichText::new("STALE \u{2014} LAST GOOD RUN").small().strong()).on_hover_text("The engine refused the current job; these programs are from the last good run");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let off = !why.is_empty();
                    let tip = |on: &str| if off { why.clone() } else { on.to_string() };
                    if ui.add_enabled(!off, egui::Button::new("PRINT")).on_hover_text(tip("Print this program on its own")).on_disabled_hover_text(why.clone()).clicked() {
                        act = Some(2);
                    }
                    if ui.add_enabled(!off, egui::Button::new("SAVE .CNC")).on_hover_text(tip("Save this program as a .cnc file (the same file GENERATE JOB writes)")).on_disabled_hover_text(why.clone()).clicked() {
                        act = Some(1);
                    }
                    if ui.add_enabled(!off, egui::Button::new("COPY")).on_hover_text(tip("Copy this program to the clipboard")).on_disabled_hover_text(why.clone()).clicked() {
                        act = Some(0);
                    }
                });
            });
            if let Some(p) = view.programs.get(sel) {
                ui.label(RichText::new(&p.sum).small());
            }
            // a reason the actions are off wins over a COPY / SAVE note; a note belongs to its program
            if !why.is_empty() {
                if !view.empty_job {
                    ui.label(RichText::new(&why).small().color(ui.visuals().warn_fg_color));
                }
            } else if let Some(n) = self.prog_note.clone().filter(|n| n.key == Self::prog_key(&view, sel)) {
                let col = if n.error { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                self.prog_shown = true;
                ui.label(RichText::new(n.msg).small().color(col));
            }
            ui.separator();
            if view.empty_job {
                ui.add_space(24.0);
                ui.label(RichText::new("NO CUT PROGRAMS").strong().size(16.0));
                ui.label("The job has no items yet. Add fittings on the Takeoff: each sheet the Nest cuts becomes one program here.");
                ui.horizontal(|ui| {
                    if ui.button("GO TO TAKEOFF").clicked() {
                        self.tab = Tab::Takeoff;
                    }
                    if ui.button("LOAD SAMPLE JOB").clicked() {
                        self.t.load_sample_job();
                        self.changed();
                    }
                });
                return;
            }
            let text = view.text(sel);
            let lines: Vec<&str> = text.lines().collect();
            let h = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both().id_salt("jd-cut-text").auto_shrink([false, false]).show_rows(ui, h, lines.len(), |ui, range| {
                for l in &lines[range] {
                    ui.label(RichText::new(*l).monospace());
                }
            });
        });
        if let Some(i) = pick {
            self.prog_sel = i;
            self.prog_note = None;
        }
        match act {
            Some(0) => self.prog_copy(ui, &view, sel),
            Some(1) => self.prog_save(&view, sel),
            Some(2) => self.prog_print(&view, sel),
            _ => {}
        }
    }

    /// REPORTS: write a report of the takeoff beside the programs.
    pub fn report_write(&mut self, kind: &str, fmt: &str) {
        use crate::files;
        match engine::report(
            &self.t,
            &self.setup.standards,
            &self.setup.out_root,
            kind,
            fmt,
        ) {
            Ok(w) => {
                let mtime = std::fs::metadata(&w.path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                self.fl.last.insert(
                    format!("{kind}.{fmt}"),
                    files::Last {
                        file: w.file.clone(),
                        pages: w.pages,
                        mtime,
                    },
                );
                self.fl.rows = None;
                let msg = files::written_line(kind, &w.file, w.pages);
                self.t.say(&msg, false);
            }
            Err(e) if e == "Add at least one item first." => self.t.say(&e, true),
            Err(e) => self.t.say(&format!("Report not written - {e}"), true),
        }
    }

    /// OPEN FOLDER: show the job's folder (or a file's folder) in the file manager.
    pub(super) fn folder_open(&mut self, path: &std::path::Path) {
        if let Err(e) = crate::files::open_folder(path) {
            self.t.say(&e, true);
        }
    }

    /// DOWNLOAD: a copy of a job file in the Downloads folder.
    pub(super) fn file_download(&mut self, path: &std::path::Path) {
        let Some(to) = crate::files::downloads_dir() else {
            self.t.say(
                &format!(
                    "There is no Downloads folder on this PC - the file is {}",
                    path.display()
                ),
                true,
            );
            return;
        };
        match crate::files::download(path, &to) {
            Ok(p) => self
                .t
                .say(&format!("Saved a copy to {}", p.display()), false),
            Err(e) => self.t.say(&e, true),
        }
    }

    /// One REPORTS row: its title and words, the last file written and its two buttons.
    fn report_row(
        &mut self,
        ui: &mut Ui,
        kind: &str,
        title: &str,
        desc: &str,
        rows: &[(&str, &str)],
    ) {
        use crate::files;
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width(560.0);
                ui.label(RichText::new(title).strong());
                ui.label(RichText::new(desc).small());
                for (_, fmt) in rows {
                    if let Some(l) = self.fl.last.get(&format!("{kind}.{fmt}")) {
                        ui.label(RichText::new(format!("Last written: {}", l.line())).small());
                    }
                }
            });
            for (_, fmt) in rows {
                if ui.button(files::report_label(kind, fmt)).clicked() {
                    self.report_write(kind, fmt);
                }
            }
        });
        ui.separator();
    }

    fn files(&mut self, ui: &mut Ui) {
        use crate::files;
        let folder = engine::job_folder_name(&self.t.job_number);
        let name = folder.clone().unwrap_or_default();
        let dir = self.setup.out_root.join(&name);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("JOB FILES \u{2014} {}", self.t.job_number)).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("REFRESH")
                    .on_hover_text("Read the folder again")
                    .clicked()
                {
                    self.fl.rows = None;
                }
                if files::can_open_folder()
                    && ui
                        .button("OPEN FOLDER")
                        .on_hover_text("Show this job's folder")
                        .clicked()
                {
                    self.folder_open(&dir);
                }
            });
        });
        if !self.last_gen.err.is_empty() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "NOTHING WAS WRITTEN \u{2014} {}",
                        self.last_gen.err
                    ))
                    .color(ui.visuals().error_fg_color),
                );
                if ui.button("RETRY").clicked() {
                    self.last_gen.err.clear();
                    self.generate(false);
                }
                if labelled_button(ui, "\u{d7}", "Dismiss").clicked() {
                    self.last_gen.err.clear();
                }
            });
        }
        // a folder that cannot be listed (a job number that is no folder name): FILES NOT LISTED
        if let Err(why) = &folder
            && self.last_gen.err.is_empty()
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("FILES NOT LISTED").strong().color(ui.visuals().error_fg_color));
                ui.label(format!("\u{2014} {why}"));
                if ui.button("TRY AGAIN").on_hover_text("Read the folder again").clicked() {
                    self.fl.rows = None;
                }
            });
        }
        if self.fl.rows.is_none() {
            self.fl.rows = Some(if folder.is_ok() { files::list(&dir) } else { Vec::new() });
        }
        let rows = self.fl.rows.clone().unwrap_or_default();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if rows.is_empty() && folder.is_err() {
                ui.add_space(8.0);
            } else if rows.is_empty() {
                ui.add_space(16.0);
                ui.label(RichText::new("NO FILES FOR THIS JOB YET").strong());
                ui.label("Generate the job to write cut programs, DXF and labels. Reports and recuts are below.");
                if ui.button("GENERATE JOB").clicked() {
                    self.generate(false);
                }
            } else {
                self.file_table(ui, &dir, &rows);
            }
            ui.add_space(10.0);
            self.reports_section(ui);
            self.recut_card(ui);
        });
    }

    fn file_table(&mut self, ui: &mut Ui, dir: &std::path::Path, rows: &[crate::files::FileRow]) {
        use crate::files;
        egui::CollapsingHeader::new(
            RichText::new(format!("FILES ({})", rows.len()))
                .small()
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            let mut down = None;
            let mut show = None;
            egui::Grid::new("jd-files").striped(true).show(ui, |ui| {
                for h in ["FILE", "TYPE", "SIZE", "WRITTEN", ""] {
                    ui.label(RichText::new(h).small().strong());
                }
                ui.end_row();
                for f in rows {
                    ui.label(RichText::new(&f.name).monospace());
                    ui.label(files::file_type(&f.name));
                    ui.label(files::bytes(f.size));
                    ui.label(files::when(f.mtime));
                    ui.horizontal(|ui| {
                        if labelled_button(ui, "DOWNLOAD", &format!("DOWNLOAD {}", f.name))
                            .clicked()
                        {
                            down = Some(f.name.clone());
                        }
                        if files::can_open_folder()
                            && labelled_button(
                                ui,
                                "OPEN FOLDER",
                                &format!("OPEN FOLDER of {}", f.name),
                            )
                            .clicked()
                        {
                            show = Some(f.name.clone());
                        }
                    });
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Written to {}", dir.display()));
                if ui.button("COPY PATH").clicked() {
                    ui.ctx().copy_text(dir.display().to_string());
                    self.t.say("Folder path copied", false);
                }
            });
            if let Some(n) = down {
                self.file_download(&dir.join(n));
            }
            if let Some(n) = show {
                self.folder_open(&dir.join(n));
            }
        });
    }

    fn reports_section(&mut self, ui: &mut Ui) {
        use crate::files;
        self.labels_panel(ui);
        egui::CollapsingHeader::new(RichText::new("REPORTS").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("DXF LAYERS").strong());
                    ui.label(files::dxf_layer_text(&self.setup.standards));
                });
                ui.separator();
                let both = [("", "pdf"), ("", "csv")];
                for r in [&files::TICKET, &files::CUT_LIST] {
                    self.report_row(ui, r.kind, r.title, r.desc, &both);
                }
                for r in files::PACK.iter() {
                    self.report_row(ui, r.kind, r.title, r.desc, &both);
                }
                ui.label(RichText::new("Reports are written beside the programs, from the engine's own nest. They never cut anything and never touch the programs already written.").small());
            });
    }

    fn windows(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        for t in std::mem::take(&mut self.lay.again) {
            chrome::show_again(&ctx, &t);
        }
        self.seg_window(&ctx);
        self.diag_window(&ctx);
        self.designer_window(&ctx);
        if self.picker {
            self.picker_window(&ctx);
        } else {
            ctx.data_mut(|d| d.remove::<bool>(egui::Id::unique("jd-picker-seen")));
        }
        if self.run.open {
            let mut close = false;
            chrome::Win::new("ADD A STRAIGHT RUN").collapsible(false).show(&ctx, |ui| {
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
            chrome::Win::new("GENERATE THE REST?")
                .collapsible(false)
                .show(&ctx, |ui| {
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
            chrome::Win::new("SAVE THIS SPECIFICATION").modal(false).collapsible(false).show(&ctx, |ui| {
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
                    self.persist_presets();
                    self.save_preset = None;
                }
                Some(false) => self.save_preset = None,
                None => self.save_preset = Some(cur),
            }
        }
        if let Some(mut w) = self.dxf_win.clone() {
            let (mut go, mut cancel, mut choose) = (false, false, false);
            let native = self.native_pick;
            chrome::Win::new("LOAD DXF").modal(false).collapsible(false).show(&ctx, |ui| {
                ui.label("A .dxf file (ASCII DXF, R12 or R2000 and later). Choose it, or type where it is; its outline and holes are read and kept on this item.");
                ui.horizontal(|ui| {
                    if let Some(v) = text(ui, "FILE", &w.path, "where the file is", 320.0) {
                        w.path = v;
                        w.err.clear();
                    }
                    choose = pickui::choose_button(ui, native, "a DXF drawing");
                });
                if !w.err.is_empty() {
                    ui.label(RichText::new(&w.err).color(ui.visuals().error_fg_color));
                }
                ui.horizontal(|ui| {
                    if ui.button("CANCEL").clicked() {
                        cancel = true;
                    }
                    if ui.button(RichText::new("LOAD").strong()).clicked() {
                        go = true;
                    }
                });
            });
            if choose {
                self.ask_pick(crate::pick::PickFor::Dxf);
            }
            if cancel {
                self.dxf_win = None;
            } else if go {
                match self.dxf_load(&w.path) {
                    Ok(()) => self.dxf_win = None,
                    Err(e) => {
                        w.err = e;
                        self.dxf_win = Some(w);
                    }
                }
            } else {
                self.dxf_win = Some(w);
            }
        }
    }

    /// LOAD DXF: the file read, parsed by the engine and put on the selected custom part
    /// (the classic `dxfLoadFile`). `Err` is a file that could not be read; a file the engine
    /// refuses leaves its reasons under the LOAD DXF button.
    fn dxf_load(&mut self, path: &str) -> Result<(), String> {
        let path = path.trim();
        if path.is_empty() {
            return Err("Type where the .dxf file is.".into());
        }
        let Some(sel) = self.t.selected().cloned() else {
            return Err("There is no item to load the part onto.".into());
        };
        let name = PathBuf::from(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        let Ok(bytes) = std::fs::read(path) else {
            return Err(format!("The file \"{name}\" could not be read."));
        };
        // a binary DXF or a DWG goes up as bytes so the engine names it; text goes as text
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(22)]).into_owned();
        let bin = bytes.iter().take(64).any(|b| *b == 0)
            || head.starts_with("AutoCAD Binary DXF")
            || (head.starts_with("AC") && head.chars().nth(2).is_some_and(|c| c.is_ascii_digit()));
        let mut body = serde_json::json!({"units": or(&sel, "dxfUnits", "auto")});
        if bin {
            body["b64"] = b64(&bytes).into();
        } else {
            body["text"] = String::from_utf8_lossy(&bytes).into_owned().into();
        }
        let (status, d) = almostcam_labels::page::dxf_parse(&body, &self.setup.standards);
        let res = if status == 200 {
            self.t.dxf_apply_parts(&d, &name)
        } else {
            Err(format!(
                "Not loaded \u{2014} {}",
                d.get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("the engine refused the file")
            ))
        };
        self.dxf_msg = Some(match res {
            Ok(m) => (sel.id.clone(), false, m),
            Err(m) => (sel.id.clone(), true, m),
        });
        self.changed();
        Ok(())
    }
}

/// Base64 of bytes (the DXF reader takes a binary file as text in this form).
fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The row's spec line: fitting, gauge, connectors, seam.
pub fn spec_line(it: &Item) -> String {
    let fit = if it.has("fit") && it.get("fit") != "Straight duct" {
        format!("{} \u{b7} ", it.get("fit"))
    } else {
        String::new()
    };
    let g = if it.get("gauge") == "Auto" {
        "Auto gauge".to_string()
    } else {
        format!("{}ga", it.get("gauge"))
    };
    let conn = if it.get("connIn") == it.get("connOut") {
        it.get("connIn").to_string()
    } else {
        format!("{} / {}", it.get("connIn"), it.get("connOut"))
    };
    // the window's font has no double prime: the classic's `1/2″ Lap` is shown `1/2" Lap`
    format!("{fit}{g} \u{b7} {conn} \u{b7} {}", it.get("lock").replace('\u{2033}', "\""))
}

/// The preview's notes for an item (the drive side, a flange meeting a Pittsburgh, the
/// wrap with breaks).
pub fn notes(it: &Item) -> Vec<String> {
    let mut out = Vec::new();
    let (w, d) = (it.inches("w"), it.inches("d"));
    let elbow = it.tile().is_some_and(|t| t.elbowish());
    let drive = match it.get("driveOn") {
        "Width sides" => 'W',
        "Depth sides" => 'D',
        _ if w < d => 'W',
        _ => 'D',
    };
    let side = |p: char| {
        if elbow {
            if p == 'W' {
                format!("cheeks ({} sides)", frac(w))
            } else {
                format!("throat & heel ({} sides)", frac(d))
            }
        } else {
            format!("{} sides", frac(if p == 'W' { w } else { d }))
        }
    };
    let auto = matches!(it.get("driveOn"), "Width sides" | "Depth sides");
    if (it.get("connIn") == "Slip & Drive" || it.get("connOut") == "Slip & Drive")
        && !it.tile().is_some_and(|t| t.dxf)
    {
        let pair = side(drive)
            + if auto {
                ""
            } else if w == d {
                ", auto: square"
            } else {
                ", auto: shorter side"
            };
        out.push(format!(
            "Drives on {pair} \u{b7} slips on {} \u{2014} labeling + folding only",
            side(if drive == 'W' { 'D' } else { 'W' })
        ));
    }
    if it.get("lock") == "Pittsburgh"
        && (catalog::is_flange(it.get("connIn")) || catalog::is_flange(it.get("connOut")))
    {
        out.push("Flange meets Pittsburgh: seam starts 2\" from TDC/TDF edge \u{b7} half-notch at strip boundary, no cutback".into());
    }
    let api = it.tile().map_or("", |t| t.api);
    if api == "ogee_offset" {
        out.push(
            "Ogee S-offset: 2 cheeks (two-arc-center S) + 2 wrappers \u{b7} VERIFY first article"
                .into(),
        );
    } else if api == "offset_pinwheel" {
        out.push("Offset pinwheel: 2 skew panels + 2 bend panels (face + 2 x bend allowance), the TDF/TDC broke pinwheel \u{2014} NO corner seams, Lock setting has no effect \u{b7} VERIFY first article".into());
    } else if api == "boot_rect" {
        out.push(if crate::item::boot_str(it) > 0.0 {
            format!(
                "Boot: STRIP (LEG|BACK|LEG) + PLATE \u{b7} {} straight collar then the slant \u{b7} the back is always flat \u{b7} VERIFY first article",
                frac(crate::item::boot_str(it))
            )
        } else {
            "Boot: U + SCOOP (STR 0) \u{b7} the back is always flat \u{b7} VERIFY first article".into()
        });
    }
    if it
        .tile()
        .is_some_and(|t| t.family == "trans4" && t.api == "transition_rect")
    {
        let con = if it.has("transCon") {
            it.get("transCon").to_string()
        } else {
            trans_con_default(it).to_string()
        };
        if con == "Wrap w/ breaks" {
            let word = if it.tile().is_some_and(|t| t.same_size) {
                "Offset"
            } else {
                "Transition"
            };
            out.push(format!("{word}: wrap w/ breaks \u{2014} 2 combined-panel wraps (BTM+RGT, TOP+LFT), notched at the break"));
        }
    }
    if it.tile().is_some_and(|t| t.dxf) {
        out.push("Custom part: the DXF outline and holes are cut as drawn \u{2014} no allowances are added".into());
    }
    if it.tile().is_some_and(|t| t.est) {
        out.push("EST pattern \u{2014} display-grade until this fitting is built \u{b7} verify first article".into());
    }
    out
}

/// The run window's summary line, in the classic's words (`runSummary`): the joints, the odd piece,
/// a dropped stub and the run's feet and size. Its arrow is written `->` (the window's font has none).
pub fn run_summary(c: &RunCalc) -> String {
    match c {
        RunCalc::Err(e) => (*e).to_string(),
        RunCalc::Ok { w, d, total, joint, n_full, rem, drop } => {
            let frac = crate::units::frac;
            let mut s = format!("-> {n_full} joint{} @ {}", if *n_full == 1 { "" } else { "s" }, frac(*joint));
            if *rem > 0.0 {
                s += &format!("  +  1 odd piece @ {}", frac(*rem));
            }
            if *drop {
                s += "  (sub-1\" stub dropped)";
            }
            let ft = (*total / 12.0).floor();
            let inch = *total - ft * 12.0;
            s += &format!("   =   {ft}'{} of {}\u{d7}{}", if inch != 0.0 { format!(" {}", frac(inch)) } else { String::new() }, crate::units::fmt_in(*w), crate::units::fmt_in(*d));
            s
        }
    }
}

fn or(it: &Item, k: &str, d: &str) -> String {
    if it.has(k) {
        it.get(k).to_string()
    } else {
        d.to_string()
    }
}

fn head(ui: &mut Ui, t: &str) {
    let l = ui.label(RichText::new(t).small().strong());
    if let Some(tip) = crate::tips::property_tip(t) {
        l.on_hover_text(tip);
    }
    ui.end_row();
}

/// A label and a one-line text field labelled by it; the new text when it changed.
pub fn text(ui: &mut Ui, label: &str, value: &str, hint: &str, width: f32) -> Option<String> {
    let l = ui.label(label);
    let mut s = value.to_string();
    let r = ui
        .add(
            TextEdit::singleline(&mut s)
                .hint_text(hint)
                .desired_width(width),
        )
        .labelled_by(l.id);
    r.changed().then_some(s)
}

/// A one-line text field with no label on screen, named for the reader (an aria label).
pub fn text_aria(ui: &mut Ui, aria: &str, value: &str, hint: &str, width: f32) -> Option<String> {
    let mut s = value.to_string();
    let r = ui.add(
        TextEdit::singleline(&mut s)
            .hint_text(hint)
            .desired_width(width),
    );
    let a = aria.to_string();
    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, a.clone()));
    r.changed().then_some(s)
}

/// A button whose reader name differs from its glyph.
/// A `#rrggbb` colour.
fn parse_hex(s: &str) -> Option<egui::Color32> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(egui::Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn labelled_button(ui: &mut Ui, glyph: &str, aria: &str) -> egui::Response {
    let r = ui.button(glyph);
    let a = aria.to_string();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, a.clone()));
    r
}

/// A label and a drop-down of (value, words); the value picked.
pub fn combo(
    ui: &mut Ui,
    salt: &str,
    label: &str,
    current: &str,
    opts: &[(String, String)],
    width: f32,
) -> Option<String> {
    combo_tipped(ui, salt, label, None, current, opts, width)
}

/// `combo` with the words shown over its label.
pub fn combo_tipped(
    ui: &mut Ui,
    salt: &str,
    label: &str,
    tip: Option<&str>,
    current: &str,
    opts: &[(String, String)],
    width: f32,
) -> Option<String> {
    let l = ui.label(label);
    if let Some(t) = tip {
        l.on_hover_text(t);
    }
    combo_aria(ui, salt, label, current, opts, width)
}

/// A drop-down named `aria` for the reader; the value picked.
pub fn combo_aria(
    ui: &mut Ui,
    salt: &str,
    aria: &str,
    current: &str,
    opts: &[(String, String)],
    width: f32,
) -> Option<String> {
    let shown = opts
        .iter()
        .find(|o| o.0 == current)
        .map(|o| o.1.clone())
        .unwrap_or_else(|| current.to_string());
    // the window's font has no double prime: the classic's `1/2″` is shown `1/2"`
    let shown = shown.replace('\u{2033}', "\"");
    let mut out = None;
    let ir = egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .width(width)
        // a list never taller than half the window, so it opens whole above or below its box
        .height((ui.ctx().content_rect().height() * 0.45).clamp(160.0, 640.0))
        .show_ui(ui, |ui| {
            for (v, t) in opts {
                if ui.selectable_label(v == current, t.replace('\u{2033}', "\"")).clicked() {
                    out = Some(v.clone());
                }
            }
        });
    let a = aria.to_string();
    ir.response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, a.clone()));
    out
}

/// The property grid's rows: each change kept to be set after drawing, the text fields'
/// ids in order (Enter moves to the next).
#[derive(Default)]
struct Grid {
    load_dxf: bool,
    changes: Vec<(String, String)>,
    ids: Vec<egui::Id>,
    advance: Option<usize>,
    /// The top of each field row, to count the rows that sit below the pane's edge.
    rows: Vec<f32>,
}

impl Grid {
    fn text(&mut self, ui: &mut Ui, key: &str, label: &str, value: &str, unit: &str, hint: &str) {
        self.field(ui, key, label, value, unit, true, hint);
    }

    fn text_enabled(
        &mut self,
        ui: &mut Ui,
        key: &str,
        label: &str,
        value: &str,
        unit: &str,
        enabled: bool,
    ) {
        self.field(ui, key, label, value, unit, enabled, "");
    }

    fn field(
        &mut self,
        ui: &mut Ui,
        key: &str,
        label: &str,
        value: &str,
        unit: &str,
        enabled: bool,
        hint: &str,
    ) {
        self.rows.push(ui.cursor().top());
        let l = ui.label(label);
        let l = match crate::tips::property_tip(label) {
            Some(t) => l.on_hover_text(t),
            None => l,
        };
        let mut s = value.to_string();
        let r = ui
            .add_enabled(
                enabled,
                TextEdit::singleline(&mut s)
                    .hint_text(hint)
                    .desired_width(120.0)
                    .id_salt(("jd-f", key)),
            )
            .labelled_by(l.id);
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
        let o: Vec<(String, String)> = opts
            .iter()
            .map(|(v, t)| (v.to_string(), t.to_string()))
            .collect();
        self.combo_owned(ui, key, label, current, &o);
    }

    fn combo_words(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str, opts: &[&str]) {
        let o: Vec<(String, String)> = opts
            .iter()
            .map(|v| (v.to_string(), v.to_string()))
            .collect();
        self.combo_owned(ui, key, label, current, &o);
    }

    fn combo_owned(
        &mut self,
        ui: &mut Ui,
        key: &str,
        label: &str,
        current: &str,
        opts: &[(String, String)],
    ) {
        self.rows.push(ui.cursor().top());
        let tip = crate::tips::property_tip(label);
        if let Some(v) = combo_tipped(ui, &format!("jd-f-{key}"), label, tip, current, opts, 170.0) {
            self.changes.push((key.into(), v));
        }
        ui.label("");
        ui.end_row();
    }
}
