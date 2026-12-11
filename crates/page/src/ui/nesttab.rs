//! The Nest tab: the sheets the engine nested, drawn with zoom and pan, the job's sheet
//! navigator, the machine and stock the job is cut on, the sheet's stats, the order its parts
//! are cut in and the torch simulation, and the hand changes to a part (move, turn, mirror,
//! align, send to another sheet, UNDO and REDO). The filler, oversize pieces and remnants of
//! the classic page are not built here yet.

use super::{Page, Tab, combo_aria, labelled_button};
use crate::hand::{Guide, Op, Session};
use crate::nest::{self, CutPath, Machines, NestView, Part, Sheet};
use egui::{Color32, Pos2, Rect, RichText, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

/// The classic's zoom limits: 40% to 400%, a step of a quarter.
pub const ZOOM_MIN: f64 = 0.4;
pub const ZOOM_MAX: f64 = 4.0;

/// A part (or several) being dragged with the MOVE tool.
#[derive(Debug, Clone)]
struct Drag {
    sheet: usize,
    sel: Vec<String>,
    /// Where each part was: pid, x, y.
    origs: Vec<(String, f64, f64)>,
    /// The press, in screen points.
    press: Pos2,
    /// Where the parts would land now, and the lines they line up with.
    places: Vec<(String, f64, f64)>,
    guides: Vec<Guide>,
}

/// What the Nest tab keeps between frames: the nest and what is done to it (`Session`, which
/// reads through), and how it is looked at.
pub struct NestUi {
    pub s: Session,
    /// Zoom: 1 is the whole sheet across the view.
    pub zoom: f64,
    pub show_order: bool,
    pub grid: bool,
    /// SNAP: a drag goes to the 1 inch grid instead of the sixteenth.
    pub snap: bool,
    /// The room the sheets have, from the frame before.
    view_px: Vec2,
    /// A sheet to scroll into view.
    goto: Option<usize>,
    /// A fit to make once the room is known.
    fit: bool,
    /// The LABEL tool: a click on a part opens its PIECE LABEL card (it does not pick it).
    pub label_tool: bool,
    /// The card open: its rows, and where it opens (beside the part).
    pub label_card: Option<(Vec<(String, String)>, Pos2)>,
    /// The MOVE tool: a drag moves the parts.
    pub move_tool: bool,
    drag: Option<Drag>,
    /// The machines to pick from, read once from the standards in use.
    pub machines: Option<Machines>,
    /// The sheet has the keyboard: the arrows nudge a part and R turns it.
    pub sheet_keys: bool,
    /// The cut order's row that has the keyboard next, and the one the sheet gives it back to.
    focus_pid: Option<String>,
    from_row: Option<String>,
    /// What was last said to a reader of the screen (the classic `announce`).
    pub announce: String,
    /// The tools beyond picking and moving, and the options the inspector sets.
    pub x: super::nestextra::Extra,
    /// A skip link took the keyboard to the sheet, or to the cut order's first row.
    skip_sheet: bool,
    skip_order: bool,
    /// The room the sheets were drawn in last frame (a press outside it takes the keyboard).
    sheets_rect: Rect,
}

impl Deref for NestUi {
    type Target = Session;
    fn deref(&self) -> &Session {
        &self.s
    }
}

impl DerefMut for NestUi {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.s
    }
}

impl Default for NestUi {
    fn default() -> Self {
        Self {
            s: Session::default(),
            zoom: 1.0,
            show_order: false,
            grid: false,
            snap: false,
            view_px: Vec2::new(900.0, 600.0),
            goto: None,
            fit: false,
            label_tool: false,
            label_card: None,
            move_tool: false,
            drag: None,
            machines: None,
            sheet_keys: false,
            focus_pid: None,
            from_row: None,
            announce: String::new(),
            x: super::nestextra::Extra::default(),
            skip_sheet: false,
            skip_order: false,
            sheets_rect: Rect::NOTHING,
        }
    }
}

impl NestUi {
    /// A skip link on the Nest tab was taken.
    pub fn take_skip(&mut self, w: crate::skip::Skip) {
        match w {
            crate::skip::Skip::Sheet => self.skip_sheet = true,
            crate::skip::Skip::CutOrder => self.skip_order = true,
            _ => {}
        }
    }

    /// The sheet view back to the whole sheet across the pane.
    pub fn view_reset(&mut self) {
        self.zoom = 1.0;
        self.fit = false;
    }

    /// ZOOM IN / OUT: a quarter more or less within the limits.
    pub fn zoom_by(&mut self, up: bool) {
        self.zoom = if up {
            (self.zoom * 1.25).min(ZOOM_MAX)
        } else {
            (self.zoom / 1.25).max(ZOOM_MIN)
        };
    }

    /// The zoom that puts a whole sheet in a view (the classic `nestFit`): as wide as the
    /// height allows, never past the full width and never below 40%.
    pub fn fit_zoom(extent: f64, coil_w: f64, view_w: f64, view_h: f64) -> f64 {
        if coil_w <= 0.0 || view_w <= 0.0 {
            return 1.0;
        }
        (view_h * extent / (view_w * coil_w)).clamp(ZOOM_MIN, 1.0)
    }

    /// The sheet shown, kept inside the sheets there are.
    pub fn sheet_no(&self) -> usize {
        let n = self.view.as_ref().map_or(1, |v| v.sheets.len().max(1));
        self.act.min(n - 1)
    }

    /// A sheet's cut order: the one the person made, else the engine's.
    pub fn order_of(&self, s: &Sheet) -> Vec<String> {
        nest::order_for(
            &s.parts,
            self.s.order.get(&s.index).map_or(&[][..], Vec::as_slice),
        )
    }

    /// GO TO a sheet (Page Up / Down, the chips, the arrows).
    pub fn go_sheet(&mut self, i: i64) {
        let n = self.view.as_ref().map_or(0, |v| v.sheets.len()) as i64;
        if n == 0 {
            return;
        }
        self.act = i.clamp(0, n - 1) as usize;
        self.goto = Some(self.act);
    }

    /// The active sheet's cut path in the order it is cut (what the torch follows).
    pub fn path_of(&self, s: &Sheet) -> CutPath {
        let c = self.view.as_ref().and_then(|v| v.coil);
        c.map(|c| {
            let base = nest::cut_segs(&s.parts, &self.order_of(s), s.sep_x, &c);
            if s.cad.is_empty() {
                base
            } else {
                crate::nestdraw::cut_with_cad(&base, &s.cad)
            }
        })
        .unwrap_or_default()
    }
}

impl Page {
    /// The nest for the job as it stands, made again when the job changed.
    pub(super) fn nest_refresh(&mut self) {
        if self.nest.machines.is_none() {
            self.nest.machines = Some(nest::machines_of(&self.setup.standards));
        }
        // a changed job is nested again: the parts picked and the steps to undo are gone
        if self.nest.s.sync(&mut self.t, &self.setup.standards) {
            self.nest.label_card = None;
            self.nest.drag = None;
        }
    }

    /// The torch goes on along the path while it plays.
    fn nest_sim_tick(&mut self, ui: &Ui, dt: f64) {
        if !self.nest.sim.playing {
            return;
        }
        let cad = crate::nestdraw::cad_of(&self.t.kept_ui);
        let Some((total, feed)) = self
            .nest
            .view
            .as_ref()
            .map(|v| crate::nestdraw::with_cad(v, &cad))
            .and_then(|v| {
                v.sheets
                    .get(self.nest.sheet_no())
                    .map(|s| (self.nest.path_of(s).total, s.feed))
            })
        else {
            return;
        };
        self.nest.s.sim.advance(dt, feed, total);
        ui.ctx().request_repaint();
    }

    /// The Nest tab.
    pub(super) fn nest_tab(&mut self, ui: &mut Ui) {
        // a press away from the sheets gives them no more keys (the arrows and R act only there)
        if ui.input(|i| i.pointer.any_pressed())
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && !self.nest.sheets_rect.contains(p)
        {
            self.nest.sheet_keys = false;
        }
        self.nest_refresh();
        let dt = f64::from(ui.input(|i| i.stable_dt));
        self.nest.s.age(dt);
        self.nest_sim_tick(ui, dt);
        self.nest_keys(ui);
        let view = crate::nestdraw::with_cad(
            &self.nest.view.clone().unwrap_or_default(),
            &crate::nestdraw::cad_of(&self.t.kept_ui),
        );
        egui::Panel::top("jd-nest-bar").show(ui, |ui| self.nest_bar(ui, &view));
        let nav = !view.empty_job && !view.all_line && !view.sheets.is_empty();
        let defs: Vec<super::panes::PaneDef> = if nav { vec![super::panes::N_TOOLS, super::panes::N_INSP] } else { vec![super::panes::N_INSP] };
        let cols = self.pane_cols(ui, &defs, 360.0);
        if nav {
            self.pane(ui, &super::panes::N_TOOLS, &cols, 0, |p, ui| p.nest_nav(ui, &view));
        }
        self.pane(ui, &super::panes::N_INSP, &cols, defs.len() - 1, |p, ui| {
            egui::ScrollArea::vertical()
                .id_salt("jd-nest-insp-scroll")
                .show(ui, |ui| p.nest_inspector(ui, &view));
        });
        egui::CentralPanel::default().show(ui, |ui| self.nest_sheets(ui, &view));
        self.label_card_window(ui.ctx());
    }

    /// The PIECE LABEL card: what the shop reads off the part picked with the LABEL tool.
    fn label_card_window(&mut self, ctx: &egui::Context) {
        let Some((rows, at)) = self.nest.label_card.clone() else {
            return;
        };
        let mut open = true;
        super::chrome::Win::new("PIECE LABEL")
            .modal(false)
            .open(&mut open)
            .collapsible(false)
            .default_pos(at)
            .default_width(260.0)
            .show(ctx, |ui| {
                egui::Grid::new("jd-label-card")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (k, v) in &rows {
                            ui.label(RichText::new(k).weak());
                            ui.label(RichText::new(v).strong());
                            ui.end_row();
                        }
                    });
            });
        if !open {
            self.nest.label_card = None;
        }
    }

    /// A hand change to the parts picked (a key, a button, a drag put down).
    pub fn nest_change(&mut self, op: &Op) {
        self.nest.s.change(&mut self.t, &self.setup.standards, op);
    }

    /// UNDO / REDO on the Nest tab.
    pub fn nest_undo(&mut self) {
        self.nest.s.do_undo(&mut self.t, &self.setup.standards);
    }

    pub fn nest_redo(&mut self) {
        self.nest.s.do_redo(&mut self.t, &self.setup.standards);
    }

    /// Ctrl+Z / Ctrl+Y, Page Up / Page Down and Escape; on the sheet the arrows nudge the parts
    /// picked a sixteenth (an inch with Shift) and R turns them.
    fn nest_keys(&mut self, ui: &mut Ui) {
        if ui.ctx().egui_wants_keyboard_input() || self.window_open() {
            return;
        }
        use egui::{Key, Modifiers};
        let cmd = Modifiers::COMMAND;
        let (redo, undo, redo_y) = ui.input_mut(|i| {
            (
                i.consume_key(cmd | Modifiers::SHIFT, Key::Z),
                i.consume_key(cmd, Key::Z),
                i.consume_key(cmd, Key::Y),
            )
        });
        if redo || redo_y {
            self.nest_redo();
        } else if undo {
            self.nest_undo();
        }
        let (up, down, esc) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::PageUp),
                i.consume_key(Modifiers::NONE, Key::PageDown),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let at = self.nest.sheet_no() as i64;
        if up {
            self.nest.go_sheet(at - 1);
        }
        if down {
            self.nest.go_sheet(at + 1);
        }
        if esc {
            self.nest.sel.clear();
            // a part picked from the cut order gives the keyboard back to its row
            self.nest.focus_pid = self.nest.from_row.take();
        }
        if !self.nest.sheet_keys || self.nest.sel.is_empty() {
            return;
        }
        let (l, r, u, d, rot, shift) = ui.input_mut(|i| {
            let n = Modifiers::NONE;
            (
                i.consume_key(n, Key::ArrowLeft),
                i.consume_key(n, Key::ArrowRight),
                i.consume_key(n, Key::ArrowUp),
                i.consume_key(n, Key::ArrowDown),
                i.consume_key(n, Key::R),
                i.modifiers.shift,
            )
        });
        let st = if shift { 1.0 } else { 0.0625 };
        let step = match (l, r, u, d) {
            (true, ..) => Some((-st, 0.0)),
            (_, true, ..) => Some((st, 0.0)),
            (.., true, _) => Some((0.0, -st)),
            (.., true) => Some((0.0, st)),
            _ => None,
        };
        if let Some((dx, dy)) = step {
            self.nest_change(&Op::Nudge(dx, dy));
        }
        if rot {
            self.nest_change(&Op::Rotate);
        }
    }

    fn nest_bar(&mut self, ui: &mut Ui, view: &NestView) {
        let empty = view.empty_job;
        ui.horizontal_wrapped(|ui| {
            let coil = if view.coil.is_some() || view.empty_job {
                view.coil_text.clone()
            } else {
                "READING THE SHOP STANDARDS\u{2026}".into()
            };
            ui.label(
                RichText::new(format!(
                    "NEST \u{2014} {coil} \u{b7} JOB {}",
                    self.t.job_number
                ))
                .strong()
                .size(16.0),
            );
            if view.stale {
                ui.label(
                    RichText::new("STALE \u{2014} LAST GOOD RUN")
                        .small()
                        .strong()
                        .color(ui.visuals().warn_fg_color),
                )
                .on_hover_text("The engine refused the current job; this is the last good run");
            }
            self.nest_machine_row(ui);
            ui.add_enabled_ui(!empty, |ui| {
                ui.horizontal(|ui| {
                    if labelled_button(ui, "-", "Zoom out").on_hover_text("Zoom out (Ctrl + mouse wheel)").clicked() {
                        self.nest.zoom_by(false);
                    }
                    let pct = format!("{}%", (self.nest.zoom * 100.0).round() as i64);
                    let r = ui
                        .button(&pct)
                        .on_hover_text("Back to the full sheet width");
                    r.widget_info({
                        let name = format!("{pct} \u{2014} back to the full sheet width");
                        move || WidgetInfo::labeled(Role::Button, true, name.clone())
                    });
                    if r.clicked() {
                        self.nest.zoom = 1.0;
                    }
                    if labelled_button(ui, "+", "Zoom in").on_hover_text("Zoom in (Ctrl + mouse wheel)").clicked() {
                        self.nest.zoom_by(true);
                    }
                    if ui
                        .button("FIT")
                        .on_hover_text("Fit the whole sheet in view")
                        .clicked()
                    {
                        self.nest.fit = true;
                    }
                });
                let n = view.sheets.len().max(1);
                let at = self.nest.sheet_no();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(at > 0, egui::Button::new("<"))
                        .on_hover_text("Previous sheet (Page Up on the sheet)")
                        .clicked()
                    {
                        self.nest.go_sheet(at as i64 - 1);
                    }
                    ui.label(if view.sheets.is_empty() {
                        "NO SHEETS".to_string()
                    } else {
                        format!("SHEET {} OF {n}", at + 1)
                    });
                    if ui
                        .add_enabled(at + 1 < n, egui::Button::new(">"))
                        .on_hover_text("Next sheet (Page Down on the sheet)")
                        .clicked()
                    {
                        self.nest.go_sheet(at as i64 + 1);
                    }
                });
                let can_undo = !self.nest.undo.is_empty();
                if ui
                    .add_enabled(can_undo, egui::Button::new("UNDO"))
                    .on_hover_text("Undo (Ctrl+Z)")
                    .clicked()
                {
                    self.nest_undo();
                }
                let can_redo = !self.nest.redo.is_empty();
                if ui
                    .add_enabled(can_redo, egui::Button::new("REDO"))
                    .on_hover_text("Redo (Ctrl+Y)")
                    .clicked()
                {
                    self.nest_redo();
                }
                if ui
                    .selectable_label(self.nest.show_order, "CUT ORDER")
                    .on_hover_text("Show pierce order badges + torch travel")
                    .clicked()
                {
                    self.nest.show_order = !self.nest.show_order;
                }
                if ui
                    .selectable_label(self.nest.move_tool, "MOVE")
                    .on_hover_text("Drag parts \u{b7} arrows nudge \u{b7} R rotates")
                    .clicked()
                {
                    self.nest.move_tool = !self.nest.move_tool;
                    if self.nest.move_tool {
                        self.nest.x.tool = None;
                        self.nest.label_tool = false;
                        self.nest.label_card = None;
                    }
                }
                if ui
                    .selectable_label(self.nest.label_tool, "LABEL")
                    .on_hover_text("Piece label preview: click a part")
                    .clicked()
                {
                    self.nest.label_tool = !self.nest.label_tool;
                    if self.nest.label_tool {
                        self.nest.x.tool = None;
                        self.nest.move_tool = false;
                    } else {
                        self.nest.label_card = None;
                    }
                }
                if ui
                    .selectable_label(self.nest.grid, "GRID")
                    .on_hover_text("1\" grid, heavy line every 6\"")
                    .clicked()
                {
                    self.nest.grid = !self.nest.grid;
                }
                if ui
                    .selectable_label(self.nest.snap, "SNAP")
                    .on_hover_text("Snap drag/draw to the grid instead of 1/16\"")
                    .clicked()
                {
                    // SNAP on shows the grid it snaps to
                    self.nest.grid = self.nest.grid || !self.nest.snap;
                    self.nest.snap = !self.nest.snap;
                }
                if ui
                    .button("PRINT MAP")
                    .on_hover_text("Print the sheets: a PDF of every sheet's map, opened in your PDF viewer")
                    .clicked()
                {
                    self.nest_print_map(view);
                }
                if Session::has_layout(&self.t)
                    && ui
                        .button("RE-NEST AUTO")
                        .on_hover_text("Nest the job again as the engine would, dropping the changes made by hand")
                        .clicked()
                {
                    self.nest.s.auto_nest(&mut self.t, &self.setup.standards);
                    self.nest.drag = None;
                    self.nest.announce = "Nested again automatically".into();
                }
            });
        });
        self.nest_tool_buttons(ui, view);
        let (line, bad) = self.nest_info(view);
        if !line.is_empty() {
            let c = if bad {
                ui.visuals().error_fg_color
            } else {
                ui.visuals().weak_text_color()
            };
            ui.label(RichText::new(line).small().color(c));
        }
        if !self.nest.announce.is_empty() {
            ui.label(RichText::new(&self.nest.announce).small().weak());
        }
    }

    /// MACHINE and the stock it cuts (the classic's two selects and the machine's tag).
    fn nest_machine_row(&mut self, ui: &mut Ui) {
        let Some(ms) = self.nest.machines.clone() else {
            return;
        };
        ui.label(RichText::new("MACHINE").small().weak());
        let cur = self.t.machine.clone();
        if let Some(id) = combo_aria(
            ui,
            "jd-nest-machine",
            "Machine this job is cut on",
            &cur,
            &ms.machine_opts(),
            220.0,
        ) {
            self.nest
                .s
                .set_machine(&mut self.t, &self.setup.standards, &id);
            self.nest.announce = String::new();
        }
        if ms.picked(&cur).is_some() {
            let stock = self.t.stock.clone();
            if let Some(id) = combo_aria(
                ui,
                "jd-nest-stock",
                "Stock the machine cuts",
                &stock,
                &ms.stock_opts(&cur),
                200.0,
            ) {
                self.nest
                    .s
                    .set_stock(&mut self.t, &self.setup.standards, &id);
            }
        }
        let (tag, note) = ms.tag(&cur);
        if !tag.is_empty() {
            let r = ui.label(RichText::new(tag).small().strong());
            if !note.is_empty() {
                r.on_hover_text(note);
            }
        }
    }

    /// The line under the bar and whether it reports a failure (the classic `nestInfo`).
    fn nest_info(&self, view: &NestView) -> (String, bool) {
        if view.empty_job {
            return (String::new(), false);
        }
        if view.coil.is_none() {
            return (
                "Reading the stock and margins from Shop Standards\u{2026}".into(),
                false,
            );
        }
        if !self.nest.err.is_empty() {
            return (self.nest.err.clone(), true);
        }
        if !self.nest.flash.is_empty() {
            return (self.nest.flash.clone(), true);
        }
        let parts: Vec<&Part> = view
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .filter(|p| self.nest.sel.contains(&p.pid))
            .collect();
        if let [p] = parts.as_slice() {
            return (
                format!(
                    "{}  \u{b7}  blank {} \u{d7} {}  \u{b7}  at X {}, Y {}  \u{b7}  R rotates \u{b7} MIRROR flips \u{b7} arrows nudge",
                    p.name,
                    crate::units::frac(p.w()),
                    crate::units::frac(p.h()),
                    crate::units::frac(p.bbox[0]),
                    crate::units::frac(p.bbox[1])
                ),
                false,
            );
        }
        if parts.len() > 1 {
            return (
                format!(
                    "{} parts selected \u{b7} arrows nudge 1/16\" \u{b7} R rotates \u{b7} shift+arrow = 1\"",
                    parts.len()
                ),
                false,
            );
        }
        let n = self.t.item_errs.len();
        let mut s = String::new();
        if !view.coil_line.is_empty() {
            s += &format!("{} \u{b7} ", view.coil_line);
        }
        if n > 0 {
            s += &format!(
                "{n} {} not in the nest \u{2014} see the job table \u{b7} ",
                if n == 1 { "item" } else { "items" }
            );
        }
        if let Some(t) = self.nest.x.tool {
            s += &t.info(view.sep_kind, &view.machine_label);
            return (s, n > 0);
        }
        s += if self.nest.move_tool {
            "Drag parts \u{b7} arrows nudge 1/16\" \u{b7} R rotates"
        } else {
            "Click a part to select it \u{b7} drag to pan \u{b7} Ctrl + mouse wheel zooms"
        };
        (s, n > 0)
    }

    fn nest_nav(&mut self, ui: &mut Ui, view: &NestView) {
        egui::ScrollArea::vertical()
            .id_salt("jd-nest-nav-scroll")
            .show(ui, |ui| {
                let n = view.sheets.len();
                let avg = nest::avg_util(&view.sheets);
                let aria = format!("Job: {n} sheets, average {avg}% utilization - go to sheet 1");
                let job = format!(
                    "JOB\n{n} sheet{}\navg {avg}%",
                    if n == 1 { "" } else { "s" }
                );
                let r = ui.add(egui::Button::new(job).min_size(Vec2::new(88.0, 0.0)));
                r.widget_info(move || WidgetInfo::labeled(Role::Button, true, aria.clone()));
                if r.clicked() {
                    self.nest.go_sheet(0);
                }
                for s in &view.sheets {
                    let on = s.index == self.nest.sheet_no();
                    let rem = if s.remnant.is_some() { " REM" } else { "" };
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(88.0, 64.0), Sense::click());
                    let v = ui.visuals();
                    let stroke = if on {
                        Stroke::new(2.0, v.selection.stroke.color)
                    } else {
                        v.widgets.noninteractive.bg_stroke
                    };
                    ui.painter().rect_filled(rect, 0.0, v.extreme_bg_color);
                    ui.painter()
                        .rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
                    let draw = Rect::from_min_max(
                        rect.min + Vec2::new(4.0, 14.0),
                        rect.max - Vec2::new(4.0, 16.0),
                    );
                    self.nest_paint_sheet(ui, draw, s, false, None);
                    ui.painter().text(
                        rect.min + Vec2::new(4.0, 2.0),
                        egui::Align2::LEFT_TOP,
                        format!("SHEET {}{rem}", s.index + 1),
                        egui::FontId::proportional(10.0),
                        ui.visuals().text_color(),
                    );
                    ui.painter().text(
                        rect.left_bottom() + Vec2::new(4.0, -2.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{}%", s.util),
                        egui::FontId::proportional(11.0),
                        self.nest_util_color(ui, s.util),
                    );
                    let aria = format!(
                        "SHEET {}{}, {} parts, {}% utilization",
                        s.index + 1,
                        if s.remnant.is_some() {
                            ", cut from a saved remnant"
                        } else {
                            ""
                        },
                        s.parts.len(),
                        s.util
                    );
                    r.widget_info(move || WidgetInfo::labeled(Role::Button, true, aria.clone()));
                    if r.clicked() {
                        self.nest.go_sheet(s.index as i64);
                    }
                }
            });
    }

    fn nest_util_color(&self, ui: &Ui, u: i64) -> Color32 {
        match nest::util_class(u) {
            "low" => ui.visuals().error_fg_color,
            "fair" => ui.visuals().warn_fg_color,
            _ => ui.visuals().text_color(),
        }
    }

    /// A sheet's parts in `rect`, scaled so the sheet's length across and the coil's width
    /// down fill it; the part picked is marked. `shift` moves parts (the ones being dragged).
    fn nest_paint_sheet(
        &self,
        ui: &Ui,
        rect: Rect,
        s: &Sheet,
        detail: bool,
        shift: Option<&BTreeMap<String, (f64, f64)>>,
    ) {
        let sx = f64::from(rect.width()) / s.extent;
        let sy = f64::from(rect.height()) / s.width.max(1.0);
        let k = sx.min(sy) as f32;
        let v = ui.visuals();
        let painter = ui.painter_at(rect.expand(1.0));
        for p in &s.parts {
            let (ox, oy) = shift
                .and_then(|m| m.get(&p.pid))
                .copied()
                .unwrap_or((0.0, 0.0));
            let at = |x: f64, y: f64| {
                Pos2::new(
                    rect.min.x + (x + ox) as f32 * k,
                    rect.min.y + (y + oy) as f32 * k,
                )
            };
            let sel = self.nest.sel.contains(&p.pid);
            let fill = if sel {
                v.selection.bg_fill
            } else if p.filler {
                v.faint_bg_color
            } else {
                v.selection.bg_fill.gamma_multiply(0.45)
            };
            let pts: Vec<Pos2> = p.pts.iter().map(|q| at(q.0, q.1)).collect();
            let mut mesh = egui::Mesh::default();
            for t in nest::triangulate(&p.pts) {
                let base = mesh.vertices.len() as u32;
                for i in t {
                    mesh.colored_vertex(pts[i], fill);
                }
                mesh.add_triangle(base, base + 1, base + 2);
            }
            painter.add(Shape::mesh(mesh));
            // the holes show the sheet through them
            for h in &p.holes {
                let hp: Vec<Pos2> = h.iter().map(|q| at(q.0, q.1)).collect();
                let mut m = egui::Mesh::default();
                for t in nest::triangulate(h) {
                    let base = m.vertices.len() as u32;
                    for i in t {
                        m.colored_vertex(hp[i], v.extreme_bg_color);
                    }
                    m.add_triangle(base, base + 1, base + 2);
                }
                painter.add(Shape::mesh(m));
                painter.add(Shape::closed_line(hp, Stroke::new(1.0, v.text_color())));
            }
            let w = if sel { 2.0 } else { 1.0 };
            let ink = if sel {
                v.selection.stroke.color
            } else {
                v.text_color()
            };
            self.nest_kerf_paint(&painter, &pts, k, self.nest.view.as_ref().and_then(|v| v.coil));
            painter.add(Shape::closed_line(pts, Stroke::new(w, ink)));
            if detail {
                for b in &p.bends {
                    painter.extend(Shape::dashed_line(
                        &[at(b[0], b[1]), at(b[2], b[3])],
                        Stroke::new(0.8, v.hyperlink_color),
                        4.0,
                        3.0,
                    ));
                }
                // the name, when it fits inside the part
                let (bw, bh) = (p.w() as f32 * k, p.h() as f32 * k);
                let font = egui::FontId::proportional(12.0);
                let fits = |t: &str| t.chars().count() as f32 * 6.8 <= bw * 0.92 && 15.0 <= bh;
                let lab = if fits(&p.name) {
                    p.name.as_str()
                } else if fits(&p.item) {
                    p.item.as_str()
                } else {
                    ""
                };
                if !lab.is_empty() {
                    painter.text(
                        at((p.bbox[0] + p.bbox[2]) / 2.0, (p.bbox[1] + p.bbox[3]) / 2.0),
                        egui::Align2::CENTER_CENTER,
                        lab,
                        font,
                        v.text_color(),
                    );
                }
            }
        }
        let at = |x: f64, y: f64| Pos2::new(rect.min.x + x as f32 * k, rect.min.y + y as f32 * k);
        if s.shear
            && s.sep_x > 0.0
            && let Some(c) = self.nest.view.as_ref().and_then(|n| n.coil)
        {
            painter.line_segment(
                [at(s.sep_x, c.lo), at(s.sep_x, c.hi)],
                Stroke::new(if detail { 2.0 } else { 1.0 }, v.error_fg_color),
            );
        }
    }

    /// The sheets, one card each, in a view that scrolls both ways (a drag pans).
    fn nest_sheets(&mut self, ui: &mut Ui, view: &NestView) {
        self.nest.view_px = ui.available_size();
        self.nest.sheets_rect = ui.max_rect();
        if view.empty_job {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("NOTHING TO NEST").strong().size(20.0));
                ui.label(
                    "The job has no items yet. Add fittings on the Takeoff and their pieces are nested here.",
                );
                ui.horizontal(|ui| {
                    if ui.button("GO TO TAKEOFF").clicked() {
                        self.tab = Tab::Takeoff;
                    }
                    if ui.button("LOAD SAMPLE JOB").clicked() {
                        self.t.load_sample_job();
                        self.changed();
                    }
                });
            });
            return;
        }
        if view.all_line {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("EVERYTHING GOES TO THE COIL LINE")
                        .strong()
                        .size(20.0),
                );
                ui.label(format!(
                    "No piece of this job is cut on the table, so there is no sheet to nest and no table program. {}",
                    view.coil_line
                ));
            });
            return;
        }
        if let Some(c) = view.coil
            && self.nest.fit
        {
            self.nest.fit = false;
            if let Some(s) = view.sheets.get(self.nest.sheet_no()) {
                let (w, h) = (
                    f64::from(self.nest.view_px.x) - 60.0,
                    f64::from(self.nest.view_px.y) - 84.0,
                );
                self.nest.zoom = NestUi::fit_zoom(s.extent, c.w, w.max(1.0), h.max(1.0));
                self.nest.goto = Some(self.nest.sheet_no());
            }
        }
        // Ctrl + the mouse wheel zooms (the classic page's)
        let z = ui.input(|i| i.zoom_delta());
        if z != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
            self.nest.zoom_by(z > 1.0);
        }
        let room = (self.nest.view_px.x - 40.0).max(120.0);
        let goto = self.nest.goto.take();
        egui::ScrollArea::both()
            .id_salt("jd-nest-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for s in &view.sheets {
                    let on = s.index == self.nest.sheet_no();
                    let card = ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&s.label).strong());
                            ui.label(RichText::new(&s.stock).small());
                            ui.label(RichText::new(&s.meta).small().weak());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{}% UTILIZATION", s.util))
                                            .strong()
                                            .color(self.nest_util_color(ui, s.util)),
                                    )
                                    .on_hover_text(&s.util_title);
                                },
                            );
                        });
                        let w = room * self.nest.zoom as f32;
                        let h = w * (s.width / s.extent) as f32;
                        let sense = Sense::click_and_drag();
                        let (rect, r) = ui.allocate_exact_size(Vec2::new(w, h), sense);
                        let name = format!(
                            "{}, {} parts, {}% utilization",
                            s.label,
                            s.parts.len(),
                            s.util
                        );
                        r.widget_info(move || WidgetInfo::labeled(Role::Image, true, name.clone()));
                        let spent = self.nest_tool_input(ui, &r, rect, s, view);
                        // SKIP TO THE SHEET: the sheet shown takes the keyboard
                        if on && self.nest.skip_sheet {
                            r.request_focus();
                            self.nest.sheet_keys = true;
                            self.nest.skip_sheet = false;
                        }
                        if self.nest.move_tool {
                            self.nest_drag(ui, &r, rect, s, view);
                        }
                        self.nest_draw_card(ui, rect, s);
                        self.nest_extra_paint(ui, rect, s, view);
                        if r.clicked()
                            && !spent
                            && self.nest.x.tool.is_none()
                            && let Some(pos) = r.interact_pointer_pos()
                        {
                            self.nest.sheet_keys = true;
                            self.nest_click(s, rect, pos, ui.input(|i| i.modifiers.shift));
                        }
                    });
                    if on && goto == Some(s.index) {
                        ui.scroll_to_rect(card.response.rect, Some(egui::Align::TOP));
                    }
                    ui.add_space(8.0);
                }
            });
    }

    /// The MOVE tool on a sheet: a drag that starts on a part takes it (and the parts picked with
    /// it); it follows the pointer, lining up with the other parts, and is put down where it is
    /// let go (the engine refuses a place it cannot cut).
    fn nest_drag(&mut self, ui: &Ui, r: &egui::Response, rect: Rect, s: &Sheet, view: &NestView) {
        let k = rect.width() / s.extent as f32;
        if r.drag_started()
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
            && let Some(pid) = Self::nest_hit(s, rect, press)
        {
            let sel = if self.nest.sel.contains(&pid) && self.nest.sel.len() > 1 {
                self.nest.sel.clone()
            } else {
                vec![pid]
            };
            let origs = sel
                .iter()
                .filter_map(|q| {
                    s.parts
                        .iter()
                        .find(|p| &p.pid == q)
                        .map(|p| (q.clone(), p.bbox[0], p.bbox[1]))
                })
                .collect();
            self.nest.sel = sel.clone();
            self.nest.act = s.index;
            self.nest.sheet_keys = true;
            self.nest.drag = Some(Drag {
                sheet: s.index,
                sel,
                origs,
                press,
                places: Vec::new(),
                guides: Vec::new(),
            });
        }
        let Some(mut d) = self.nest.drag.take() else {
            return;
        };
        if d.sheet != s.index {
            self.nest.drag = Some(d);
            return;
        }
        if r.dragged()
            && let Some(now) = ui.input(|i| i.pointer.latest_pos())
            && let Some(c) = view.coil
        {
            let delta = ((now.x - d.press.x) / k, (now.y - d.press.y) / k);
            let grid = self.nest.snap.then_some(1.0);
            let (places, guides) = crate::hand::drag_to(
                view,
                &c,
                &d.sel,
                &d.origs,
                (f64::from(delta.0), f64::from(delta.1)),
                grid,
            );
            d.places = places;
            d.guides = guides;
        }
        if r.drag_stopped() {
            if !d.places.is_empty() {
                self.nest_change(&Op::Place(d.places));
            }
            return;
        }
        self.nest.drag = Some(d);
    }

    fn nest_draw_card(&self, ui: &Ui, rect: Rect, s: &Sheet) {
        let v = ui.visuals();
        ui.painter().rect_filled(rect, 0.0, v.extreme_bg_color);
        ui.painter().rect_stroke(
            rect,
            0.0,
            v.widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let k = rect.width() / s.extent as f32;
        let at = |x: f64, y: f64| Pos2::new(rect.min.x + x as f32 * k, rect.min.y + y as f32 * k);
        let painter = ui.painter_at(rect);
        if self.nest.grid {
            let weak = v.widgets.noninteractive.bg_stroke.color;
            for gx in 0..=(s.extent.ceil() as i64) {
                let heavy = gx % 6 == 0;
                painter.line_segment(
                    [at(gx as f64, 0.0), at(gx as f64, s.width)],
                    Stroke::new(if heavy { 0.8 } else { 0.4 }, weak),
                );
            }
            for gy in 0..=(s.width.ceil() as i64) {
                let heavy = gy % 6 == 0;
                painter.line_segment(
                    [at(0.0, gy as f64), at(s.extent, gy as f64)],
                    Stroke::new(if heavy { 0.8 } else { 0.4 }, weak),
                );
            }
        }
        if s.stock_len > 0.0 {
            painter.add(Shape::closed_line(
                vec![
                    at(0.0, 0.0),
                    at(s.stock_len, 0.0),
                    at(s.stock_len, s.width),
                    at(0.0, s.width),
                ],
                Stroke::new(1.2, v.weak_text_color()),
            ));
        }
        let shift: Option<BTreeMap<String, (f64, f64)>> = self
            .nest
            .drag
            .as_ref()
            .filter(|d| d.sheet == s.index)
            .map(|d| {
                d.places
                    .iter()
                    .filter_map(|(pid, x, y)| {
                        let (_, ox, oy) = d.origs.iter().find(|o| &o.0 == pid)?;
                        Some((pid.clone(), (x - ox, y - oy)))
                    })
                    .collect()
            });
        self.nest_paint_sheet(ui, rect, s, true, shift.as_ref());
        for l in &s.leads {
            let pts: Vec<Pos2> = l.iter().map(|q| at(q.0, q.1)).collect();
            painter.add(Shape::line(pts, Stroke::new(1.6, v.warn_fg_color)));
        }
        if self.nest.show_order {
            let order = self.nest.order_of(s);
            let mut trail = Vec::new();
            for (n, pid) in order.iter().enumerate() {
                let Some(p) = s.parts.iter().find(|p| &p.pid == pid) else {
                    continue;
                };
                let Some(q) = p.pts.first() else {
                    continue;
                };
                let c = at(q.0, q.1);
                trail.push(c);
                painter.circle_filled(c, 9.0, v.selection.stroke.color);
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    (n + 1).to_string(),
                    egui::FontId::proportional(11.0),
                    v.extreme_bg_color,
                );
            }
            painter.extend(Shape::dashed_line(
                &trail,
                Stroke::new(1.2, v.selection.stroke.color),
                2.0,
                3.0,
            ));
        }
        // the torch on the sheet the inspector speaks of
        if s.index == self.nest.sheet_no() {
            let sim = &self.nest.sim;
            if sim.dist > 0.0 || sim.playing {
                let path = self.nest.path_of(s);
                let (lines, torch) = nest::torch_at(&path, sim.dist);
                for l in lines {
                    let pts: Vec<Pos2> = l.iter().map(|q| at(q.0, q.1)).collect();
                    painter.add(Shape::line(pts, Stroke::new(3.0, v.warn_fg_color)));
                }
                if let Some(t) = torch {
                    let c = at(t.0, t.1);
                    painter.circle(
                        c,
                        7.0,
                        Color32::from_rgb(0xff, 0xb3, 0x47),
                        Stroke::new(2.0, v.error_fg_color),
                    );
                }
            }
        }
        // the lines a dragged part lines up with
        if let Some(d) = self.nest.drag.as_ref().filter(|d| d.sheet == s.index) {
            let teal = Color32::from_rgb(0x0e, 0x95, 0x94);
            for g in &d.guides {
                let line = match (g.v, g.h) {
                    (Some(x), _) => [at(x, g.a.max(0.0)), at(x, g.b.min(s.width))],
                    (_, Some(y)) => [at(g.a.max(0.0), y), at(g.b.min(s.extent), y)],
                    _ => continue,
                };
                painter.extend(Shape::dashed_line(&line, Stroke::new(1.1, teal), 7.0, 4.0));
            }
        }
        // where a refused move put the part (red) and the nearest clear spot (green dashes)
        if let Some(rf) = self
            .nest
            .refused
            .as_ref()
            .filter(|r| r.sheet == s.index && !r.pts.is_empty())
        {
            let red = v.error_fg_color;
            let pts: Vec<Pos2> = rf.pts.iter().map(|q| at(q.0, q.1)).collect();
            let mut mesh = egui::Mesh::default();
            for t in nest::triangulate(&rf.pts) {
                let base = mesh.vertices.len() as u32;
                for i in t {
                    mesh.colored_vertex(pts[i], red.gamma_multiply(0.18));
                }
                mesh.add_triangle(base, base + 1, base + 2);
            }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::closed_line(pts, Stroke::new(2.4, red)));
            painter.text(
                at(rf.at.0, rf.at.1) + Vec2::new(4.0, -6.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{} \u{2014} NOT HERE", rf.name),
                egui::FontId::proportional(12.0),
                red,
            );
            if let Some((rx, ry)) = rf.room {
                let green = Color32::from_rgb(0x1d, 0x8a, 0x3c);
                let (dx, dy) = (rx - rf.at.0, ry - rf.at.1);
                let spot: Vec<Pos2> = rf.pts.iter().map(|q| at(q.0 + dx, q.1 + dy)).collect();
                let mut closed = spot.clone();
                if let Some(f) = spot.first() {
                    closed.push(*f);
                }
                painter.extend(Shape::dashed_line(
                    &closed,
                    Stroke::new(2.0, green),
                    6.0,
                    4.0,
                ));
            }
        }
    }

    /// The part under a point of the sheet's card.
    pub(super) fn nest_hit(s: &Sheet, rect: Rect, pos: Pos2) -> Option<String> {
        let k = rect.width() / s.extent as f32;
        let (x, y) = (
            f64::from((pos.x - rect.min.x) / k),
            f64::from((pos.y - rect.min.y) / k),
        );
        s.parts
            .iter()
            .rev()
            .find(|p| inside(&p.pts, x, y) && !p.holes.iter().any(|h| inside(h, x, y)))
            .map(|p| p.pid.clone())
    }

    /// A click on a sheet: the part under it is picked (shift adds), empty metal clears.
    fn nest_click(&mut self, s: &Sheet, rect: Rect, pos: Pos2, shift: bool) {
        self.nest.act = s.index;
        let hit = Self::nest_hit(s, rect, pos);
        if self.nest.label_tool
            && let Some(pid) = &hit
            && let Some(p) = s.parts.iter().find(|p| p.pid == *pid)
        {
            let std = self.setup.standards.clone();
            let bk = self
                .t
                .items
                .iter()
                .find(|i| i.id == p.item)
                .map(|i| self.blanks.of(i, &std))
                .unwrap_or_default();
            let rows = nest::label_card(p, &self.t.items, &bk);
            self.nest.sel = vec![pid.clone()];
            self.nest.label_card = Some((rows, pos + Vec2::new(12.0, 12.0)));
            return;
        }
        match hit {
            Some(pid) if shift => {
                if let Some(i) = self.nest.sel.iter().position(|q| *q == pid) {
                    self.nest.sel.remove(i);
                } else {
                    self.nest.sel.push(pid);
                }
            }
            Some(pid) => self.nest.sel = vec![pid],
            None => self.nest.sel.clear(),
        }
    }

    fn nest_inspector(&mut self, ui: &mut Ui, view: &NestView) {
        if view.empty_job {
            ui.add_space(12.0);
            ui.label("No sheets yet \u{2014} nothing is nested until the job has items.");
            return;
        }
        let Some(s) = view.sheets.get(self.nest.sheet_no()) else {
            return;
        };
        self.nest_insp_selection(ui, view);
        ui.separator();
        egui::CollapsingHeader::new(
            RichText::new(format!("SHEET {} \u{2014} STATS", s.index + 1))
                .small()
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("jd-nest-stats")
                .num_columns(2)
                .show(ui, |ui| {
                    for (k, val, bad) in nest::stats(s) {
                        ui.label(RichText::new(k).small());
                        let t = RichText::new(val).strong();
                        ui.label(if bad {
                            t.color(ui.visuals().error_fg_color)
                        } else {
                            t
                        });
                        ui.end_row();
                    }
                });
        });
        ui.separator();
        self.nest_insp_sim(ui, s);
        ui.separator();
        self.nest_insp_order(ui, s);
        ui.separator();
        self.nest_insp_more(ui, view, s);
    }

    /// SELECTION: the part picked, ROTATE 90, MIRROR, ALIGN LEFT / TOP and SEND TO.
    fn nest_insp_selection(&mut self, ui: &mut Ui, view: &NestView) {
        let picked: Vec<(usize, &Part)> = view
            .sheets
            .iter()
            .flat_map(|sh| sh.parts.iter().map(move |p| (sh.index, p)))
            .filter(|(_, p)| self.nest.sel.contains(&p.pid))
            .collect();
        egui::CollapsingHeader::new(
            RichText::new(format!("SELECTION ({})", picked.len()))
                .small()
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            if picked.is_empty() {
                ui.label("Click a part \u{2014} shift-click adds \u{2014} or pick one in CUT ORDER.");
                return;
            }
            let rows: Vec<(&str, String)> = if let [(sh, p)] = picked.as_slice() {
                vec![
                    ("Part", p.name.clone()),
                    (
                        "Blank",
                        format!("{} \u{d7} {}", crate::units::frac(p.w()), crate::units::frac(p.h())),
                    ),
                    (
                        "Position",
                        format!(
                            "X {} \u{b7} Y {}",
                            crate::units::frac(p.bbox[0]),
                            crate::units::frac(p.bbox[1])
                        ),
                    ),
                    ("Rotation", format!("{}\u{b0}", crate::item::js_number_text(p.rot))),
                    ("Sheet", (sh + 1).to_string()),
                ]
            } else {
                let area: f64 = picked.iter().map(|(_, p)| p.w() * p.h()).sum();
                vec![
                    ("Parts", picked.len().to_string()),
                    (
                        "Total area",
                        format!(
                            "{} sqft",
                            crate::item::js_number_text(crate::cut::js_round(area / 144.0 * 10.0) / 10.0)
                        ),
                    ),
                ]
            };
            for (k, val) in rows {
                ui.horizontal(|ui| {
                    ui.label(k);
                    ui.label(RichText::new(val).strong());
                });
            }
            ui.horizontal_wrapped(|ui| {
                for (label, op) in [
                    ("ROTATE 90\u{b0}", Op::Rotate),
                    ("MIRROR", Op::Mirror),
                    ("ALIGN LEFT", Op::AlignLeft),
                    ("ALIGN TOP", Op::AlignTop),
                ] {
                    if ui.button(label).clicked() {
                        self.nest_change(&op);
                    }
                }
            });
            let n = view.sheets.len().max(1);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("SEND TO").small().weak());
                for si in 0..=n {
                    if picked.iter().all(|(sh, _)| *sh == si) {
                        continue;
                    }
                    let label = if si < n {
                        format!("SHEET {}", si + 1)
                    } else {
                        "+ NEW SHEET".to_string()
                    };
                    if ui.button(label).clicked() {
                        self.nest_change(&Op::Send(si));
                    }
                }
            });
            ui.label(
                RichText::new(
                    "On the sheet: arrow keys nudge 1/16\" \u{b7} Shift + arrow 1\" \u{b7} R rotates \u{b7} Esc clears",
                )
                .small()
                .weak(),
            );
        });
    }

    /// TORCH SIMULATION: play, pause and the speeds, along the sheet's cut path.
    fn nest_insp_sim(&mut self, ui: &mut Ui, s: &Sheet) {
        egui::CollapsingHeader::new(RichText::new("TORCH SIMULATION").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                let path = self.nest.path_of(s);
                ui.horizontal(|ui| {
                    let label = if self.nest.sim.playing {
                        "PAUSE"
                    } else {
                        "SIMULATE"
                    };
                    if ui.button(label).clicked() {
                        self.nest.sim.toggle(path.total);
                    }
                    for sp in crate::hand::Sim::SPEEDS {
                        let on = self.nest.sim.speed == sp;
                        let r = ui.selectable_label(on, format!("{sp}\u{d7}"));
                        r.widget_info({
                            let name = format!("{sp}\u{d7}");
                            move || {
                                let mut w = WidgetInfo::labeled(Role::Button, true, name.clone());
                                w.selected = Some(on);
                                w
                            }
                        });
                        if r.clicked() {
                            self.nest.sim.speed = sp;
                        }
                    }
                });
                let done = if path.total > 0.0 {
                    (self.nest.sim.dist.min(path.total) / path.total) as f32
                } else {
                    0.0
                };
                ui.add(egui::ProgressBar::new(done).desired_height(6.0));
                ui.label(
                    RichText::new(crate::hand::sim_text(&self.nest.sim, path.total, s.feed))
                        .small()
                        .weak(),
                );
            });
    }

    /// CUT ORDER: the parts in the order they are cut; a row picks its part, Enter moves it on
    /// the sheet and Alt + Up / Down cut it earlier or later.
    fn nest_insp_order(&mut self, ui: &mut Ui, s: &Sheet) {
        let order = self.nest.order_of(s);
        egui::CollapsingHeader::new(
            RichText::new(format!("CUT ORDER ({})", order.len()))
                .small()
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            ui.label(
                RichText::new("ENTER MOVES IT ON THE SHEET \u{b7} ALT+UP / DOWN REORDERS")
                    .small()
                    .weak(),
            );
            let mut moved = None;
            let mut picked = None;
            let mut walk = None;
            let mut enter = None;
            for (oi, pid) in order.iter().enumerate() {
                let Some(p) = s.parts.iter().find(|p| &p.pid == pid) else {
                    continue;
                };
                let on = self.nest.sel.contains(pid);
                ui.push_id(("jd-orow", pid), |ui| {
                    ui.horizontal(|ui| {
                        let label = format!(
                            "{}  {}  {} \u{d7} {}",
                            oi + 1,
                            p.name,
                            crate::units::frac(p.w()),
                            crate::units::frac(p.h())
                        );
                        let r = ui.selectable_label(on, label.clone());
                        r.widget_info({
                            let l = label.clone();
                            move || {
                                let mut w = WidgetInfo::labeled(Role::Button, true, l.clone());
                                w.selected = Some(on);
                                w
                            }
                        });
                        if self.nest.focus_pid.as_deref() == Some(pid.as_str()) {
                            r.request_focus();
                            self.nest.focus_pid = None;
                        }
                        // SKIP TO THE CUT ORDER: the row that is picked, else the first
                        if self.nest.skip_order && (on || oi == 0) && (on || !order.iter().any(|q| self.nest.sel.contains(q))) {
                            r.request_focus();
                            self.nest.skip_order = false;
                        }
                        if r.has_focus() {
                            use egui::{Key, Modifiers};
                            let (aup, adown, up, down, home, end, ent) = ui.input_mut(|i| {
                                let (alt, n) = (Modifiers::ALT, Modifiers::NONE);
                                (
                                    i.consume_key(alt, Key::ArrowUp),
                                    i.consume_key(alt, Key::ArrowDown),
                                    i.consume_key(n, Key::ArrowUp),
                                    i.consume_key(n, Key::ArrowDown),
                                    i.consume_key(n, Key::Home),
                                    i.consume_key(n, Key::End),
                                    i.key_pressed(Key::Enter),
                                )
                            });
                            let last = order.len().saturating_sub(1);
                            if aup {
                                moved = Some((oi, -1));
                            } else if adown {
                                moved = Some((oi, 1));
                            } else if up || down || home || end {
                                let j = if home {
                                    0
                                } else if end {
                                    last
                                } else if up {
                                    oi.saturating_sub(1)
                                } else {
                                    (oi + 1).min(last)
                                };
                                walk = order.get(j).cloned();
                            }
                            if ent {
                                enter = Some((pid.clone(), p.name.clone()));
                            }
                        }
                        if r.clicked() {
                            picked = Some(pid.clone());
                        }
                        if labelled_button(ui, "UP", &format!("Cut {} earlier", p.name)).clicked() {
                            moved = Some((oi, -1));
                        }
                        if labelled_button(ui, "DOWN", &format!("Cut {} later", p.name)).clicked()
                        {
                            moved = Some((oi, 1));
                        }
                    });
                });
            }
            if let Some(pid) = picked {
                self.nest.sel = vec![pid];
                self.nest.act = s.index;
            }
            if let Some(pid) = walk {
                self.nest.focus_pid = Some(pid);
            }
            if let Some((pid, name)) = enter {
                self.nest.sel = vec![pid.clone()];
                self.nest.act = s.index;
                self.nest.sheet_keys = true;
                self.nest.from_row = Some(pid);
                self.nest.goto = Some(s.index);
                self.nest.announce = format!(
                    "{name} selected - the arrow keys move it, R rotates it, Escape goes back to the list"
                );
            }
            if let Some((oi, dir)) = moved {
                let j = oi as i64 + i64::from(dir);
                self.nest
                    .s
                    .move_cut(&mut self.t, s.index, oi, dir, &order);
                if j >= 0
                    && (j as usize) < order.len()
                    && let Some(p) = s.parts.iter().find(|p| p.pid == order[oi])
                {
                    // the keyboard stays with the part moved, whatever row it is on now
                    self.nest.focus_pid = Some(order[oi].clone());
                    self.nest.announce =
                        format!("{} is cut {} of {}", p.name, j + 1, order.len());
                }
            }
        });
    }
}

/// Whether a point is inside a closed outline (even-odd).
fn inside(pts: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}
