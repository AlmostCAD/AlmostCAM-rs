//! The Nest tab's tools beyond picking and moving a part (MEASURE, DIM, NOTE, FILLER, the sketch
//! tools, ERASE, PAN, ITEM, SEP CUT, the marquee), what they draw on a sheet (kerf, shared-edge
//! and mill-edge hints, dimensions, notes, the sketch, the measurement, the box being dragged)
//! and the inspector's CUTTING OPTIONS, FILLER SUGGESTIONS, OVERSIZE PIECES, FILLER PARTS and
//! REMNANTS. The rules are the classic page's (`nestdraw.rs`, `nestopts.rs`); this is the window.

use super::filemenu::{Ask, AskWhat};
use super::{Page, Tab, combo_aria};
use crate::nest::{Coil, NestView, Sheet};
use crate::nestdraw::{self, Anno, Cad, CadKind, Erased, MPoint, Note};
use crate::nestopts;
use crate::units::frac;
use almostcam_labels::stores;
use egui::{Color32, Pos2, Rect, RichText, Role, Shape, Stroke, Ui, Vec2, WidgetInfo};
use serde_json::{Map, Value};

/// A tool of the Nest tab's DRAW, EDIT and SKETCH groups (SELECT, MOVE and LABEL are the tab's own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawTool {
    Pan,
    Measure,
    Item,
    SepCut,
    Dim,
    Note,
    Filler,
    Line,
    Rect,
    Circle,
    Etch,
    Erase,
}

impl DrawTool {
    /// The button's words and its tip (the classic `toolDefs`).
    pub fn words(self, sep_kind: &str, machine: &str) -> (String, String) {
        let (l, t): (&str, String) = match self {
            DrawTool::Pan => ("PAN", "Drag to pan \u{b7} mouse wheel zooms".into()),
            DrawTool::Measure => ("MEASURE", "Measure between points (snaps to corners)".into()),
            DrawTool::Item => ("ITEM", "Click a part to edit its Takeoff item".into()),
            DrawTool::SepCut => match sep_kind {
                "shear" => (
                    "SHEAR CUT",
                    "Drag the red shear cut that frees the rest of the sheet".into(),
                ),
                "none" => (
                    "SEP CUT",
                    format!(
                        "No separation cut: {machine} cuts fixed sheets and does not shear them"
                    ),
                ),
                _ => ("SEP CUT", "Drag the red separation cut".into()),
            },
            DrawTool::Dim => ("DIM", "Place a persistent dimension (two clicks)".into()),
            DrawTool::Note => (
                "NOTE",
                "Pin a note on the sheet \u{b7} click a pin to remove".into(),
            ),
            DrawTool::Filler => (
                "FILLER",
                "Drag a box on empty metal to add a filler blank".into(),
            ),
            DrawTool::Line => (
                "LINE",
                "Drag a straight cut line \u{b7} snaps to corners & 1/16\"".into(),
            ),
            DrawTool::Rect => ("RECT", "Drag a rectangular cutout".into()),
            DrawTool::Circle => ("CIRCLE", "Drag from center to cut a hole".into()),
            DrawTool::Etch => (
                "ETCH",
                "Click to place etched marker text (not cut)".into(),
            ),
            DrawTool::Erase => (
                "ERASE",
                "Click sketch geometry, dims, or notes to delete".into(),
            ),
        };
        (l.to_string(), t)
    }

    /// The line under the bar while the tool is picked and nothing else is said (`nestInfo`).
    pub fn info(self, sep_kind: &str, machine: &str) -> String {
        match self {
            DrawTool::Pan => "Drag to pan \u{b7} Ctrl + mouse wheel zooms".into(),
            DrawTool::Measure => "Click two points \u{2014} snaps to corners, midpoints, and edges \u{b7} shows parallel gap / perpendicular between edges".into(),
            DrawTool::Dim => "Click two points to place a persistent dimension".into(),
            DrawTool::SepCut => match sep_kind {
                "shear" => "Drag the red shear cut to leave extra drop on the sheet".into(),
                "none" => format!("This machine cuts fixed sheets: there is no separation cut to drag ({machine})"),
                _ => "Drag the red separation line to leave extra drop".into(),
            },
            DrawTool::Item => "Click a part to jump to its Takeoff item".into(),
            DrawTool::Note => "Click to pin a note \u{b7} click a pin to remove it".into(),
            DrawTool::Filler => "Drag a box on empty metal to add a filler blank".into(),
            DrawTool::Line => "Drag a cut line \u{2014} snaps to part corners and 1/16\"".into(),
            DrawTool::Rect => "Drag a rectangular cutout \u{2014} cut with the sheet".into(),
            DrawTool::Circle => "Drag from center outward to cut a round hole".into(),
            DrawTool::Etch => "Click to place etched marker text (plate stays)".into(),
            DrawTool::Erase => "Click a sketch entity, dimension, or note to delete it".into(),
        }
    }
}

/// A box being dragged: a marquee or the FILLER tool's blank.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box2 {
    pub sheet: usize,
    pub a: (f64, f64),
    pub b: (f64, f64),
}

/// A sketch stroke being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pend {
    pub sheet: usize,
    pub kind: &'static str,
    pub p0: (f64, f64),
    pub p1: (f64, f64),
    pub ortho: Option<char>,
}

/// The saved remnants as the Nest tab holds them: the open ones, how many are used, and whether
/// the file has been read.
#[derive(Debug, Clone, Default)]
pub struct Remnants {
    pub open: Vec<Map<String, Value>>,
    pub used: usize,
    pub loaded: bool,
}

/// What the tools and options keep between frames.
#[derive(Debug, Clone, Default)]
pub struct Extra {
    pub tool: Option<DrawTool>,
    pub measure: Option<(usize, Vec<MPoint>)>,
    pub annos: Vec<Anno>,
    pub notes: Vec<Note>,
    pub marquee: Option<Box2>,
    pub pend: Option<Pend>,
    /// KERF DISPLAY, COMMON-LINE CUTTING and COIL-EDGE: shown on the sheets.
    pub kerf: bool,
    pub common: bool,
    pub coil_edge: bool,
    /// The separation cut being dragged: its sheet and where it would sit.
    pub sep_drag: Option<(usize, f64)>,
    pub rem: Remnants,
    /// CUT {item} BY HAND, while its window is open.
    pub seg: Option<crate::segcut::SegCut>,
}

const GREEN: Color32 = Color32::from_rgb(0x1d, 0x8a, 0x3c);
const DIM_GREEN: Color32 = Color32::from_rgb(0x1d, 0x5c, 0x2f);
const CAD_BLUE: Color32 = Color32::from_rgb(0x0f, 0x5c, 0x8c);
const NOTE_BROWN: Color32 = Color32::from_rgb(0x9a, 0x5b, 0x16);

impl Page {
    // ---------------------------------------------------------------------------------------
    // the tools in the bar
    // ---------------------------------------------------------------------------------------

    /// A tool picked (or none: SELECT). Picking one drops the other kinds of tool and the
    /// measurement under way (`onClick: setState({nestTool, measure: null})`).
    pub fn nest_pick_tool(&mut self, t: Option<DrawTool>) {
        self.nest.x.tool = t;
        self.nest.x.measure = None;
        self.nest.x.marquee = None;
        self.nest.x.pend = None;
        self.nest.x.sep_drag = None;
        if t.is_some() {
            self.nest.move_tool = false;
            self.nest.label_tool = false;
            self.nest.label_card = None;
        }
    }

    /// The tool buttons: SELECT, then the groups of the classic's column.
    pub(super) fn nest_tool_buttons(&mut self, ui: &mut Ui, view: &NestView) {
        let (sep, mach) = (view.sep_kind, view.machine_label.clone());
        let none_picked =
            self.nest.x.tool.is_none() && !self.nest.move_tool && !self.nest.label_tool;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("TOOLS").small().weak());
            if ui
                .selectable_label(none_picked, "SELECT")
                .on_hover_text(
                    "Select parts \u{b7} shift-click adds \u{b7} drag empty metal = marquee",
                )
                .clicked()
            {
                self.nest.move_tool = false;
                self.nest.label_tool = false;
                self.nest.label_card = None;
                self.nest_pick_tool(None);
            }
            for t in [DrawTool::Pan, DrawTool::Measure, DrawTool::Item, DrawTool::SepCut] {
                self.nest_tool_button(ui, t, sep, &mach);
            }
            ui.label(RichText::new("DRAW").small().weak());
            for t in [DrawTool::Dim, DrawTool::Note, DrawTool::Filler] {
                self.nest_tool_button(ui, t, sep, &mach);
            }
            ui.label(RichText::new("SKETCH").small().weak());
            for t in [
                DrawTool::Line,
                DrawTool::Rect,
                DrawTool::Circle,
                DrawTool::Etch,
                DrawTool::Erase,
            ] {
                self.nest_tool_button(ui, t, sep, &mach);
            }
            if (!self.nest.x.annos.is_empty() || !self.nest.x.notes.is_empty())
                && ui
                    .button("CLEAR DIMS")
                    .on_hover_text("Take every dimension off the sheets")
                    .clicked()
            {
                self.nest.x.annos.clear();
            }
        });
    }

    fn nest_tool_button(&mut self, ui: &mut Ui, t: DrawTool, sep: &str, mach: &str) {
        let (label, tip) = t.words(sep, mach);
        let off = t == DrawTool::SepCut && sep == "none";
        let on = self.nest.x.tool == Some(t) && !off;
        let r = ui.add_enabled(!off, egui::Button::selectable(on, label.clone()));
        if r.on_hover_text(tip).clicked() {
            self.nest_pick_tool(if on { None } else { Some(t) });
        }
    }

    // ---------------------------------------------------------------------------------------
    // a press, a drag and a click on a sheet
    // ---------------------------------------------------------------------------------------

    /// What a sheet does with the pointer under the tool picked. SELECT (no tool) makes the
    /// marquee; MOVE and LABEL have their own handling. Returns true when the click was spent.
    pub(super) fn nest_tool_input(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        rect: Rect,
        s: &Sheet,
        view: &NestView,
    ) -> bool {
        let Some(c) = view.coil else {
            return false;
        };
        let k = rect.width() / s.extent as f32;
        let to_in = |p: Pos2| (f64::from((p.x - rect.min.x) / k), f64::from((p.y - rect.min.y) / k));
        let kd = f64::from(k);
        let grid = self.nest.snap.then_some(1.0);
        let tool = self.nest.x.tool;
        let selecting = tool.is_none() && !self.nest.move_tool && !self.nest.label_tool;
        let shift = ui.input(|i| i.modifiers.shift);
        let press = ui.input(|i| i.pointer.press_origin());
        let now = ui.input(|i| i.pointer.latest_pos());
        // SELECT: a drag on empty metal is a marquee
        if selecting {
            if r.drag_started()
                && let Some(p) = press
                && Self::nest_hit(s, rect, p).is_none()
            {
                let a = to_in(p);
                self.nest.x.marquee = Some(Box2 { sheet: s.index, a, b: a });
                self.nest.act = s.index;
                self.nest.sheet_keys = true;
            }
            if let Some(m) = self.nest.x.marquee.as_mut().filter(|m| m.sheet == s.index) {
                if r.dragged()
                    && let Some(p) = now
                {
                    m.b = to_in(p);
                }
                if r.drag_stopped() {
                    let m = *m;
                    self.nest.x.marquee = None;
                    match nestdraw::marquee_hits(s, m.a, m.b) {
                        Some(hits) => {
                            self.nest.sel = hits;
                            self.nest.act = s.index;
                        }
                        None => self.nest.sel.clear(),
                    }
                }
            }
            return false;
        }
        let Some(tool) = tool else {
            return false;
        };
        let (pts, edges) = nestdraw::snap_set(s, &c);
        match tool {
            DrawTool::Pan => {
                if r.dragged() {
                    ui.scroll_with_delta(r.drag_delta());
                }
            }
            DrawTool::SepCut => {
                if view.sep_kind == "none" || !s.shear {
                    return false;
                }
                let min_x = s.max_x + s.sep_lead;
                if r.drag_started()
                    && let Some(p) = press
                    && (f64::from(p.x - rect.min.x) - s.sep_x * kd).abs() < 8.0
                {
                    self.nest.x.sep_drag = Some((s.index, s.sep_x));
                }
                if let Some((sh, _)) = self.nest.x.sep_drag
                    && sh == s.index
                {
                    if r.dragged()
                        && let Some(p) = now
                    {
                        let x = to_in(p).0;
                        let nx = min_x.max(snap_grid(x, grid));
                        self.nest.x.sep_drag = Some((sh, nx));
                    }
                    if r.drag_stopped()
                        && let Some((_, nx)) = self.nest.x.sep_drag.take()
                    {
                        let std = self.setup.standards.clone();
                        self.nest.s.set_sep(&mut self.t, &std, s.index, nx);
                    }
                }
            }
            DrawTool::Measure | DrawTool::Dim => {
                if r.clicked()
                    && let Some(p) = r.interact_pointer_pos()
                {
                    self.nest.act = s.index;
                    let raw = to_in(p);
                    let first = self
                        .nest
                        .x
                        .measure
                        .as_ref()
                        .filter(|m| m.0 == s.index && m.1.len() == 1)
                        .map(|m| m.1[0]);
                    let pt = nestdraw::measure_pick(raw, &pts, &edges, 14.0 / kd, first.as_ref());
                    match first {
                        Some(f) if tool == DrawTool::Dim => {
                            self.nest.x.annos.push(Anno {
                                sheet: s.index,
                                a: (f.x, f.y),
                                b: (pt.x, pt.y),
                            });
                            self.nest.x.measure = None;
                        }
                        Some(f) => self.nest.x.measure = Some((s.index, vec![f, pt])),
                        None => self.nest.x.measure = Some((s.index, vec![pt])),
                    }
                    return true;
                }
            }
            DrawTool::Item => {
                if r.clicked()
                    && let Some(p) = r.interact_pointer_pos()
                    && let Some(pid) = Self::nest_hit(s, rect, p)
                    && let Some(part) = s.parts.iter().find(|q| q.pid == pid)
                {
                    let id = part.item.clone();
                    let strip = id.rsplit_once(" L").map(|(a, _)| a.to_string());
                    let found = self
                        .t
                        .items
                        .iter()
                        .find(|i| i.id == id)
                        .or_else(|| strip.and_then(|a| self.t.items.iter().find(|i| i.id == a)))
                        .map(|i| i.id.clone());
                    if let Some(f) = found {
                        self.t.sel = Some(f);
                        self.tab = Tab::Takeoff;
                    }
                    return true;
                }
            }
            DrawTool::Note => {
                if r.clicked()
                    && let Some(p) = r.interact_pointer_pos()
                {
                    let (x, y) = to_in(p);
                    // a click on a pin takes it away
                    let tol = 10.0 / kd;
                    if let Some(i) = self
                        .nest
                        .x
                        .notes
                        .iter()
                        .position(|n| n.sheet == s.index && (n.x - x).hypot(n.y - y) < tol * 2.0)
                    {
                        self.nest.x.notes.remove(i);
                        return true;
                    }
                    self.ask(Ask {
                        title: "SHEET NOTE".into(),
                        body: vec!["The note is placed on the sheet where you clicked.".into()],
                        buttons: vec![("no", "CANCEL", false), ("yes", "ADD THE NOTE", true)],
                        what: AskWhat::Note(s.index, x, y),
                        input: Some(("NOTE".into(), String::new())),
                    });
                    return true;
                }
            }
            DrawTool::Etch => {
                if r.clicked()
                    && let Some(p) = r.interact_pointer_pos()
                {
                    let (x, y) = nestdraw::cad_snap(to_in(p), &pts, 10.0 / kd, grid);
                    self.ask(Ask {
                        title: "ETCH TEXT".into(),
                        body: vec!["The text is marked on the sheet where you clicked.".into()],
                        buttons: vec![("no", "CANCEL", false), ("yes", "ETCH IT", true)],
                        what: AskWhat::Etch(s.index, x, y),
                        input: Some(("TEXT TO ETCH".into(), String::new())),
                    });
                    return true;
                }
            }
            DrawTool::Erase => {
                if r.clicked()
                    && let Some(p) = r.interact_pointer_pos()
                {
                    let cad = nestdraw::cad_of(&self.t.kept_ui);
                    let hit = nestdraw::erase_at(
                        s.index,
                        to_in(p),
                        10.0 / kd,
                        &cad,
                        &self.nest.x.annos,
                        &self.nest.x.notes,
                    );
                    match hit {
                        Some(Erased::Cad(i)) => {
                            let mut c2 = cad.clone();
                            c2.remove(i);
                            self.nest.s.cad_change(&mut self.t, &c2);
                        }
                        Some(Erased::Anno(i)) => {
                            self.nest.x.annos.remove(i);
                        }
                        Some(Erased::Note(i)) => {
                            self.nest.x.notes.remove(i);
                        }
                        None => {}
                    }
                    return true;
                }
            }
            DrawTool::Filler => {
                if r.drag_started()
                    && let Some(p) = press
                {
                    let a = to_in(p);
                    self.nest.x.marquee = Some(Box2 { sheet: s.index, a, b: a });
                    self.nest.act = s.index;
                }
                if let Some(m) = self.nest.x.marquee.as_mut().filter(|m| m.sheet == s.index) {
                    if r.dragged()
                        && let Some(p) = now
                    {
                        m.b = to_in(p);
                    }
                    if r.drag_stopped() {
                        let m = *m;
                        self.nest.x.marquee = None;
                        let (w, l) = ((m.b.1 - m.a.1).abs(), (m.b.0 - m.a.0).abs());
                        if w >= 2.0 && l >= 2.0 {
                            let g = s
                                .parts
                                .first()
                                .and_then(|p| self.t.items.iter().find(|i| i.id == p.item))
                                .map(|i| i.get("gauge").to_string())
                                .filter(|g| !g.is_empty())
                                .unwrap_or_else(|| "24".into());
                            self.ask(Ask {
                                title: "ADD A FILLER BLANK?".into(),
                                body: vec![format!(
                                    "A {} \u{d7} {} blank in {g} ga comes in as a new job item and is nested with the rest.",
                                    frac(w),
                                    frac(l)
                                )],
                                buttons: vec![
                                    ("no", "NO, LEAVE IT", false),
                                    ("yes", "ADD THE BLANK", true),
                                ],
                                what: AskWhat::FillerBlank(w, l, g),
                                input: None,
                            });
                        }
                    }
                }
            }
            DrawTool::Line | DrawTool::Rect | DrawTool::Circle => {
                let kind = match tool {
                    DrawTool::Line => "line",
                    DrawTool::Rect => "rect",
                    _ => "circle",
                };
                if r.drag_started()
                    && let Some(p) = press
                {
                    let p0 = nestdraw::cad_snap(to_in(p), &pts, 10.0 / kd, grid);
                    self.nest.x.pend = Some(Pend { sheet: s.index, kind, p0, p1: p0, ortho: None });
                    self.nest.act = s.index;
                }
                if let Some(pd) = self.nest.x.pend.filter(|p| p.sheet == s.index) {
                    if r.dragged()
                        && let Some(p) = now
                    {
                        let raw = nestdraw::cad_snap(to_in(p), &pts, 10.0 / kd, grid);
                        let (p1, ortho) = if kind == "line" {
                            nestdraw::lean_line(pd.p0, raw, shift)
                        } else {
                            (raw, None)
                        };
                        self.nest.x.pend = Some(Pend { p1, ortho, ..pd });
                    }
                    if r.drag_stopped() {
                        let pd = self.nest.x.pend.take().unwrap_or(pd);
                        if let (Some(ent), _) =
                            nestdraw::cad_made(s.index, kind, pd.p0, pd.p1, false)
                        {
                            let mut cad = nestdraw::cad_of(&self.t.kept_ui);
                            cad.push(ent);
                            self.nest.s.cad_change(&mut self.t, &cad);
                        }
                    }
                }
            }
        }
        false
    }

    // ---------------------------------------------------------------------------------------
    // what the sheet shows of them
    // ---------------------------------------------------------------------------------------

    /// PRINT MAP: a PDF of the sheets (a page each), written in the job's folder and opened in
    /// the system's viewer to print from.
    pub fn nest_print_map(&mut self, view: &NestView) {
        if view.sheets.is_empty() {
            self.nest.announce = "There are no sheets to print".into();
            return;
        }
        let job = if self.t.job_number.trim().is_empty() { "JOB".to_string() } else { self.t.job_number.clone() };
        let pdf = crate::printpdf::map_pdf(&nestdraw::with_cad(view, &nestdraw::cad_of(&self.t.kept_ui)), &job);
        match self.write_bytes_in_job_dir(&format!("{job}-nest-map.pdf"), &pdf) {
            Ok(path) => {
                let opened = if self.open_files { crate::files::open_file(&path) } else { Err("opening is switched off".to_string()) };
                self.nest.announce = match opened {
                    Ok(()) => format!("The nest map is open in your PDF viewer to print \u{2014} the file is {}", path.display()),
                    Err(e) => format!("The nest map is written to {} \u{2014} print that file. ({e})", path.display()),
                };
            }
            Err(e) => self.nest.announce = format!("The nest map could not be written \u{2014} {e}"),
        }
    }

    /// The kerf line under a part's outline.
    pub(super) fn nest_kerf_paint(&self, painter: &egui::Painter, pts: &[Pos2], k: f32, c: Option<Coil>) {
        let Some(c) = c.filter(|c| c.kerf > 0.0 && self.nest.x.kerf) else {
            return;
        };
        painter.add(Shape::closed_line(
            pts.to_vec(),
            Stroke::new(
                (c.kerf as f32 * k).max(0.5),
                Color32::from_rgba_unmultiplied(217, 130, 43, 140),
            ),
        ));
    }

    /// The hints, the dimensions, the notes, the sketch, the measurement and the boxes.
    pub(super) fn nest_extra_paint(&self, ui: &Ui, rect: Rect, s: &Sheet, view: &NestView) {
        let Some(c) = view.coil else {
            return;
        };
        let k = rect.width() / s.extent as f32;
        let at = |x: f64, y: f64| Pos2::new(rect.min.x + x as f32 * k, rect.min.y + y as f32 * k);
        let painter = ui.painter_at(rect);
        let font = egui::FontId::proportional(12.0);
        let hints = crate::nestopts::hints_of(s, &c);
        if self.nest.x.common {
            for l in &hints.common_lines {
                painter.extend(Shape::dashed_line(
                    &[at(l[0], l[1]), at(l[0], l[2])],
                    Stroke::new(2.5, GREEN),
                    8.0,
                    5.0,
                ));
            }
        }
        if self.nest.x.coil_edge {
            for l in &hints.edge_lines {
                painter.extend(Shape::dashed_line(
                    &[at(l[0], l[2]), at(l[1], l[2])],
                    Stroke::new(2.5, GREEN),
                    8.0,
                    5.0,
                ));
            }
        }
        if let Some((rw, rl)) = s.remnant {
            let pts = vec![at(0.0, 0.0), at(rl, 0.0), at(rl, rw), at(0.0, rw)];
            let mut closed = pts.clone();
            closed.push(pts[0]);
            painter.extend(Shape::dashed_line(&closed, Stroke::new(3.0, GREEN), 10.0, 4.0));
        }
        for a in self.nest.x.annos.iter().filter(|a| a.sheet == s.index) {
            let (pa, pb) = (at(a.a.0, a.a.1), at(a.b.0, a.b.1));
            let st = Stroke::new(1.3, DIM_GREEN);
            painter.line_segment([pa, pb], st);
            for p in [pa, pb] {
                painter.line_segment([p - Vec2::splat(4.0), p + Vec2::splat(4.0)], st);
                painter.line_segment(
                    [p + Vec2::new(-4.0, 4.0), p + Vec2::new(4.0, -4.0)],
                    st,
                );
            }
            painter.text(
                Pos2::new(((pa.x + pb.x) / 2.0 + 8.0).min(rect.max.x - 60.0), (pa.y + pb.y) / 2.0 - 6.0),
                egui::Align2::LEFT_BOTTOM,
                a.text(),
                font.clone(),
                DIM_GREEN,
            );
        }
        for n in self.nest.x.notes.iter().filter(|n| n.sheet == s.index) {
            let p = at(n.x, n.y);
            painter.circle_filled(p, 5.0, Color32::from_rgb(0xd9, 0x82, 0x2b));
            painter.text(
                p + Vec2::new(9.0, 4.0),
                egui::Align2::LEFT_BOTTOM,
                &n.text,
                font.clone(),
                NOTE_BROWN,
            );
        }
        let cad_stroke = Stroke::new(1.6, CAD_BLUE);
        for e in s.cad.iter() {
            match &e.kind {
                CadKind::Text { x, y, text } => {
                    painter.text(at(*x, *y), egui::Align2::LEFT_BOTTOM, text, font.clone(), CAD_BLUE);
                }
                _ => {
                    if let Some((pl, closed)) = e.polyline() {
                        let pts: Vec<Pos2> = pl.iter().map(|q| at(q.0, q.1)).collect();
                        painter.add(if closed {
                            Shape::closed_line(pts, cad_stroke)
                        } else {
                            Shape::line(pts, cad_stroke)
                        });
                    }
                }
            }
        }
        if let Some(pd) = self.nest.x.pend.filter(|p| p.sheet == s.index) {
            let ent = match pd.kind {
                "line" => Some(CadKind::Line { x1: pd.p0.0, y1: pd.p0.1, x2: pd.p1.0, y2: pd.p1.1 }),
                "rect" => Some(CadKind::Rect {
                    x1: pd.p0.0.min(pd.p1.0),
                    y1: pd.p0.1.min(pd.p1.1),
                    x2: pd.p0.0.max(pd.p1.0),
                    y2: pd.p0.1.max(pd.p1.1),
                }),
                "circle" => Some(CadKind::Circle {
                    cx: pd.p0.0,
                    cy: pd.p0.1,
                    r: (pd.p1.0 - pd.p0.0).hypot(pd.p1.1 - pd.p0.1),
                }),
                _ => None,
            };
            if let Some(kind) = ent
                && let Some((pl, closed)) = (Cad { sheet: s.index, kind }).polyline()
            {
                let mut pts: Vec<Pos2> = pl.iter().map(|q| at(q.0, q.1)).collect();
                if closed && let Some(f) = pts.first().copied() {
                    pts.push(f);
                }
                painter.extend(Shape::dashed_line(&pts, Stroke::new(1.4, CAD_BLUE), 5.0, 4.0));
            }
            if let Some(o) = pd.ortho {
                painter.text(
                    at(pd.p0.0, pd.p0.1) + Vec2::new(12.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                    if o == 'H' { "parallel 0\u{b0}" } else { "parallel 90\u{b0}" },
                    font.clone(),
                    DIM_GREEN,
                );
            }
        }
        if let Some(d) = self.nest.x.sep_drag.filter(|d| d.0 == s.index) {
            painter.line_segment(
                [at(d.1, c.lo), at(d.1, c.hi)],
                Stroke::new(5.0, ui.visuals().error_fg_color),
            );
        }
        if let Some((sh, pts)) = self.nest.x.measure.as_ref().filter(|m| m.0 == s.index) {
            let _ = sh;
            let st = Stroke::new(1.4, DIM_GREEN);
            for q in pts {
                let p = at(q.x, q.y);
                painter.line_segment([p - Vec2::splat(5.0), p + Vec2::splat(5.0)], st);
                painter.line_segment([p + Vec2::new(-5.0, 5.0), p + Vec2::new(5.0, -5.0)], st);
                match q.hit {
                    nestdraw::Hit::Edge => {
                        let r = 8.0;
                        painter.add(Shape::closed_line(
                            vec![
                                p + Vec2::new(0.0, -r),
                                p + Vec2::new(r, 0.0),
                                p + Vec2::new(0.0, r),
                                p + Vec2::new(-r, 0.0),
                            ],
                            st,
                        ));
                    }
                    nestdraw::Hit::Point => {
                        painter.circle_stroke(p, 8.0, st);
                    }
                    nestdraw::Hit::Free => {}
                }
                if let Some(e) = q.edge {
                    painter.line_segment([at(e[0], e[1]), at(e[2], e[3])], st);
                }
            }
            if let [a, b] = pts.as_slice() {
                painter.line_segment([at(a.x, a.y), at(b.x, b.y)], st);
                let txt = nestdraw::measure_text(a, b);
                let mid = at((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                marked_text(
                    &painter,
                    Pos2::new((mid.x + 8.0).min(rect.max.x - 300.0), (mid.y - 8.0).max(rect.min.y + 22.0)),
                    &txt,
                    egui::FontId::proportional(13.0),
                    DIM_GREEN,
                );
            }
        }
        if let Some(m) = self.nest.x.marquee.filter(|m| m.sheet == s.index) {
            let r = Rect::from_two_pos(at(m.a.0, m.a.1), at(m.b.0, m.b.1));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 111, 176, 30));
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(0x3c, 0x6f, 0xb0)),
                egui::StrokeKind::Inside,
            );
        }
    }

    // ---------------------------------------------------------------------------------------
    // the inspector's sections
    // ---------------------------------------------------------------------------------------

    /// CUTTING OPTIONS, FILLER SUGGESTIONS, OVERSIZE PIECES, FILLER PARTS and REMNANTS.
    pub(super) fn nest_insp_more(&mut self, ui: &mut Ui, view: &NestView, s: &Sheet) {
        let Some(c) = view.coil else {
            return;
        };
        self.nest_load_remnants(false);
        // CUTTING OPTIONS
        egui::CollapsingHeader::new(RichText::new("CUTTING OPTIONS").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                for row in nestopts::cutting_options(s, &c) {
                    let mut on = match row.key {
                        "kerf" => self.nest.x.kerf,
                        "common" => self.nest.x.common,
                        _ => self.nest.x.coil_edge,
                    };
                    if ui.checkbox(&mut on, row.label).changed() {
                        match row.key {
                            "kerf" => self.nest.x.kerf = on,
                            "common" => self.nest.x.common = on,
                            _ => self.nest.x.coil_edge = on,
                        }
                    }
                    let col = if row.good { GREEN } else { ui.visuals().weak_text_color() };
                    ui.label(RichText::new(row.sub).small().color(col));
                }
            });
        ui.separator();
        // FILLER SUGGESTIONS
        egui::CollapsingHeader::new(RichText::new("FILLER SUGGESTIONS").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                let sugs = nestopts::filler_suggestions(s, &c);
                let mut add = None;
                for (i, g) in sugs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&g.text).small());
                        let b = ui.button("ADD");
                        let name = format!("ADD {}", g.text);
                        b.widget_info(move || WidgetInfo::labeled(Role::Button, true, name.clone()));
                        if b.clicked() {
                            add = Some(i);
                        }
                    });
                }
                if sugs.is_empty() {
                    ui.label(
                        RichText::new("No usable gaps on this sheet \u{2014} or drag one with the FILLER tool.")
                            .small()
                            .weak(),
                    );
                }
                if let Some(i) = add {
                    let g = sugs[i].clone();
                    self.t.add_filler_item(g.w, g.l, &s.gauge);
                    self.changed();
                }
            });
        ui.separator();
        self.nest_insp_seg(ui);
        ui.separator();
        self.nest_insp_fill(ui, view);
        ui.separator();
        self.nest_insp_rem(ui, view, s, &c);
    }

    fn nest_insp_seg(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("OVERSIZE PIECES").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                let std = self.setup.standards.clone();
                let machines = self.nest.machines.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label("Too big for the table");
                    let cur = nestopts::seg_value(&self.t);
                    if let Some(v) = combo_aria(
                        ui,
                        "jd-nest-seg",
                        "Too big for the table",
                        &cur,
                        &nestopts::seg_choices(&std),
                        200.0,
                    ) {
                        self.t.set_job_opt("seg", Value::String(v));
                        self.changed();
                    }
                });
                ui.label(RichText::new(nestopts::seg_sub(&self.t, &std, &machines)).small());
                let mut cut = None;
                for row in nestopts::seg_rows(&self.t) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&row.text).small().strong());
                        let b = ui.button("CUT BY HAND...");
                        let a = row.aria.clone();
                        b.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                        if b.clicked() {
                            cut = Some(row.id.clone());
                        }
                    });
                }
                if let Some(id) = cut {
                    self.open_seg_cut(&id);
                }
            });
    }

    fn nest_insp_fill(&mut self, ui: &mut Ui, view: &NestView) {
        let std = self.setup.standards.clone();
        let parts = nestopts::fill_parts(&self.t, &std);
        let on = nestopts::fill_on(&self.t, &std);
        let placed: usize = view
            .sheets
            .iter()
            .map(|sh| sh.parts.iter().filter(|p| p.filler).count())
            .sum();
        egui::CollapsingHeader::new(
            RichText::new(format!("FILLER PARTS ({})", parts.len()))
                .small()
                .strong(),
        )
        .id_salt("jd-nest-fill")
        .default_open(true)
        .show(ui, |ui| {
            let mut now = on;
            if ui.checkbox(&mut now, "Fill scrap with filler parts").changed() {
                self.t.set_job_opt("fillOn", Value::Bool(now));
                self.changed();
            }
            ui.label(RichText::new(nestopts::fill_sub(on, parts.len(), placed)).small());
            let mut drop = None;
            let mut max = None;
            for (i, p) in parts.iter().enumerate() {
                let name = p
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .or_else(|| p["item"]["type"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "PART".into());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).small().strong());
                    ui.label(RichText::new("MAX").small());
                    let cur = match p.get("max") {
                        None | Some(Value::Null) => "0".to_string(),
                        Some(v) => crate::item::js_number_text(v.as_f64().unwrap_or(0.0)),
                    };
                    if let Some(v) = super::text_aria(
                        ui,
                        &format!("Most copies of {name} in this job, 0 for as many as fit"),
                        &cur,
                        "",
                        52.0,
                    ) {
                        max = Some((i, v));
                    }
                    let b = ui.button("X");
                    let a = format!("Remove {name} from the filler list");
                    b.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                    if b.clicked() {
                        drop = Some(i);
                    }
                });
            }
            if parts.is_empty() {
                ui.label(RichText::new("No filler parts in the list yet.").small().weak());
            }
            if let Some((i, v)) = max {
                self.t.set_filler_max(&std, i, &v);
                self.changed();
            }
            if let Some(i) = drop {
                self.t.drop_filler_part(&std, i);
                self.changed();
            }
            ui.horizontal_wrapped(|ui| {
                let can = self.t.sel.is_some();
                if ui
                    .add_enabled(can, egui::Button::new("ADD SELECTED ITEM"))
                    .on_hover_text("Add the item selected on the Takeoff to the filler list")
                    .clicked()
                {
                    match self.t.add_selected_as_filler(&std) {
                        Ok(()) => self.changed(),
                        Err(e) => self.t.say(&e, true),
                    }
                }
                if ui.button("ADD PLATE...").clicked() {
                    self.ask(Ask {
                        title: "ADD A FILLER PLATE".into(),
                        body: vec!["A flat plate cut wherever a sheet has room for it, never on a sheet of its own. Type its size, width x length, in inches (e.g. 6 x 8).".into()],
                        buttons: vec![("no", "CANCEL", false), ("yes", "ADD THE PLATE", true)],
                        what: AskWhat::FillerPlate,
                        input: Some(("PLATE SIZE".into(), String::new())),
                    });
                }
                if ui
                    .add_enabled(!parts.is_empty(), egui::Button::new("SAVE AS SHOP LIST"))
                    .on_hover_text("Make this list the shop's filler list - every new job starts with it (Shop Standards)")
                    .clicked()
                {
                    self.save_filler_shop_list(&parts);
                }
            });
        });
    }

    fn nest_insp_rem(&mut self, ui: &mut Ui, view: &NestView, s: &Sheet, c: &Coil) {
        let _ = view;
        egui::CollapsingHeader::new(RichText::new("REMNANTS").small().strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(nestopts::remnant_now(Some(s), c)).small());
                    let date = chrono::Local::now().format("%-m/%-d/%Y").to_string();
                    if let Some(rec) = nestopts::remnant_to_save(s, c, &self.t.job_number, &date)
                        && ui.button("SAVE").clicked()
                    {
                        self.save_remnant(&rec);
                    }
                });
                let start = self.t.kept_ui.get("startRem").and_then(|v| v.get("id")).cloned();
                let mut use_i = None;
                let mut drop_i = None;
                let open = self.nest.x.rem.open.clone();
                for (i, r) in open.iter().enumerate() {
                    let using = start.is_some() && r.get("id") == start.as_ref();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(nestopts::remnant_row(r)).small().strong());
                        let words = if using { "USING" } else { "USE" };
                        let b = ui.selectable_label(using, words);
                        let a = if using {
                            "Stop starting the nest on this remnant".to_string()
                        } else {
                            format!(
                                "Start the next nest on the remnant {} \u{d7} {}",
                                frac(r.get("w").and_then(Value::as_f64).unwrap_or(0.0)),
                                frac(r.get("len").and_then(Value::as_f64).unwrap_or(0.0))
                            )
                        };
                        b.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                        if b.clicked() {
                            use_i = Some(i);
                        }
                        let x = ui.button("X");
                        let a = format!(
                            "Remove the remnant {} \u{d7} {} {} ga",
                            frac(r.get("w").and_then(Value::as_f64).unwrap_or(0.0)),
                            frac(r.get("len").and_then(Value::as_f64).unwrap_or(0.0)),
                            r.get("gauge").and_then(Value::as_str).unwrap_or("")
                        );
                        x.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                        if x.clicked() {
                            drop_i = Some(i);
                        }
                    });
                }
                if let Some(i) = use_i {
                    let r = open[i].clone();
                    let on = self.t.use_remnant(&r);
                    let (w, l) = (
                        frac(r.get("w").and_then(Value::as_f64).unwrap_or(0.0)),
                        frac(r.get("len").and_then(Value::as_f64).unwrap_or(0.0)),
                    );
                    self.nest.announce = if on {
                        format!("The nest starts on the remnant {w} \u{d7} {l}")
                    } else {
                        "The nest starts on the coil".to_string()
                    };
                    self.changed();
                }
                if let Some(i) = drop_i {
                    self.drop_remnant(&open[i]);
                }
                let w = self.t.start_remnant_words();
                if !w.is_empty() {
                    ui.label(w);
                }
                if !open.is_empty() {
                    ui.label(
                        RichText::new(nestopts::remnant_foot(self.nest.x.rem.used))
                            .small()
                            .weak(),
                    );
                }
            });
    }

    // ---------------------------------------------------------------------------------------
    // the remnants file, the shop's filler list
    // ---------------------------------------------------------------------------------------

    /// Read the saved remnants (once, or again when asked), keeping the one the nest starts on only
    /// while it is still open (the classic `remList`).
    pub fn nest_load_remnants(&mut self, again: bool) {
        if self.nest.x.rem.loaded && !again {
            return;
        }
        let d = stores::remnant_listing(&self.jobs_dir());
        self.nest_set_remnants(&d);
    }

    fn nest_set_remnants(&mut self, d: &Value) {
        let rows: Vec<Map<String, Value>> = d
            .get("remnants")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|r| r.as_object().cloned()).collect())
            .unwrap_or_default();
        let is_used = |r: &Map<String, Value>| r.get("used").is_some_and(|u| !u.is_null() && u != &Value::Bool(false));
        let open: Vec<_> = rows.iter().filter(|r| !is_used(r)).cloned().collect();
        self.nest.x.rem.used = rows.len() - open.len();
        // the remnant the nest starts on stays only while it is open
        if let Some(id) = self.t.kept_ui.get("startRem").and_then(|v| v.get("id")).cloned()
            && !open.iter().any(|r| r.get("id") == Some(&id))
        {
            self.t.kept_ui.insert("startRem".into(), Value::Null);
            self.changed();
        }
        self.nest.x.rem.open = open;
        self.nest.x.rem.loaded = true;
    }

    pub fn save_remnant(&mut self, rec: &Value) {
        match stores::save_remnant(&self.jobs_dir(), rec, &mut stores::Clock::system()) {
            Ok(d) => {
                self.nest_set_remnants(&d);
                let n = |k: &str| d["remnant"].get(k).and_then(Value::as_f64).unwrap_or(0.0);
                self.nest.announce =
                    format!("Remnant saved: {} \u{d7} {}", frac(n("w")), frac(n("len")));
            }
            Err(e) => self.nest.announce = format!("Remnant not saved \u{2014} {}", e.message),
        }
    }

    fn drop_remnant(&mut self, r: &Map<String, Value>) {
        let id = r.get("id").cloned().unwrap_or(Value::Null);
        if let Ok(d) = stores::delete_remnant(&self.jobs_dir(), &id) {
            self.nest_set_remnants(&d);
        }
    }

    /// SAVE AS SHOP LIST: this job's filler list becomes the one every new job starts from (the
    /// standards file's `fillers.parts`), cleaned as the engine's own `/api/fillers/shop_list`
    /// does: each part names an item, MAX is a whole number, a name is 80 characters at most.
    fn save_filler_shop_list(&mut self, parts: &[Value]) {
        let n = parts.len();
        match self.write_filler_list(parts) {
            Ok(()) => {
                self.nest.announce = format!(
                    "Saved as the shop's filler list \u{2014} new jobs start with these {n} part{}",
                    if n == 1 { "" } else { "s" }
                );
            }
            Err(e) => self.nest.announce = format!("Not saved \u{2014} {e}"),
        }
    }

    fn write_filler_list(&mut self, parts: &[Value]) -> Result<(), String> {
        let mut clean = Vec::new();
        for (k, prt) in parts.iter().take(200).enumerate() {
            let k = k + 1;
            let item = prt
                .get("item")
                .and_then(Value::as_object)
                .filter(|i| i.get("type").is_some_and(|t| t.as_str().is_some_and(|s| !s.is_empty())));
            let Some(item) = item else {
                return Err(format!(
                    "filler part {k} names no item - add it from the takeoff or as a plate"
                ));
            };
            let mx = match prt.get("max") {
                None | Some(Value::Null) => 0.0,
                Some(Value::Number(x)) => x.as_f64().unwrap_or(0.0),
                Some(Value::String(t)) => t.trim().parse::<f64>().map_err(|_| {
                    format!("filler part {k}: MAX must be a whole number, 0 for as many as fit")
                })?,
                Some(_) => {
                    return Err(format!(
                        "filler part {k}: MAX must be a whole number, 0 for as many as fit"
                    ));
                }
            };
            let name: String = prt
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| item["type"].as_str().unwrap_or("").to_string())
                .chars()
                .take(80)
                .collect();
            clean.push(serde_json::json!({"name": name, "max": mx.trunc().max(0.0) as i64, "item": item}));
        }
        let path = self.shop.path.clone();
        let mut data: Value = match path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(t) => serde_json::from_str(t.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("the standards file cannot be read: {e}"))?,
            None => self.setup.standards.data.clone(),
        };
        let mut blk = match data.get("fillers") {
            Some(Value::Object(o)) => o.clone(),
            _ => almostcam_engine::Standards::neutral().block("fillers").clone(),
        };
        blk.insert("parts".into(), Value::Array(clean));
        let Some(o) = data.as_object_mut() else {
            return Err("the standards file is not a set of values".into());
        };
        o.insert("fillers".into(), Value::Object(blk.clone()));
        if let Some(p) = path {
            almostcam_labels::standards_save::write_standards(&data, &p).map_err(|e| e.to_string())?;
        }
        for d in [&mut self.setup.standards.data, &mut self.shop.data] {
            if let Some(o) = d.as_object_mut() {
                o.insert("fillers".into(), Value::Object(blk.clone()));
            }
        }
        Ok(())
    }
}

fn snap_grid(v: f64, grid: Option<f64>) -> f64 {
    match grid {
        Some(g) => (v / g).round() * g,
        None => crate::hand::snap16(v),
    }
}

/// Text with the marks the program's font does not carry drawn as shapes: the triangle
/// (change in), the angle, the parallel bars and the perpendicular (the words of the classic
/// MEASURE line keep them as characters; only the painting differs).
pub fn marked_text(painter: &egui::Painter, pos: Pos2, text: &str, font: egui::FontId, color: Color32) {
    let size = font.size;
    let mut x = pos.x;
    let base = pos.y; // the text's bottom
    let mut run = String::new();
    let flush = |run: &mut String, x: &mut f32| {
        if run.is_empty() {
            return;
        }
        let g = painter.layout_no_wrap(std::mem::take(run), font.clone(), color);
        let w = g.size().x;
        painter.galley(Pos2::new(*x, base - g.size().y), g, color);
        *x += w;
    };
    let st = Stroke::new(1.3, color);
    for c in text.chars() {
        let (w, shape): (f32, Option<Vec<Shape>>) = match c {
            '\u{394}' => {
                let w = size * 0.7;
                let (l, r, t, b) = (x + 1.0, x + w - 1.0, base - size * 0.8, base - 2.0);
                (w, Some(vec![Shape::closed_line(vec![Pos2::new((l + r) / 2.0, t), Pos2::new(r, b), Pos2::new(l, b)], st)]))
            }
            '\u{2220}' => {
                let w = size * 0.8;
                let (l, r, t, b) = (x + 1.0, x + w - 1.0, base - size * 0.8, base - 2.0);
                (w, Some(vec![Shape::line(vec![Pos2::new(r - 1.0, t), Pos2::new(l, b), Pos2::new(r, b)], st)]))
            }
            '\u{2225}' => {
                let w = size * 0.7;
                let (t, b) = (base - size * 0.8, base - 2.0);
                (w, Some(vec![
                    Shape::line_segment([Pos2::new(x + w * 0.35, t), Pos2::new(x + w * 0.35, b)], st),
                    Shape::line_segment([Pos2::new(x + w * 0.65, t), Pos2::new(x + w * 0.65, b)], st),
                ]))
            }
            '\u{22a5}' => {
                let w = size * 0.7;
                let (t, b) = (base - size * 0.8, base - 2.0);
                (w, Some(vec![
                    Shape::line_segment([Pos2::new(x + w * 0.5, t), Pos2::new(x + w * 0.5, b)], st),
                    Shape::line_segment([Pos2::new(x + 1.0, b), Pos2::new(x + w - 1.0, b)], st),
                ]))
            }
            _ => {
                run.push(c);
                continue;
            }
        };
        flush(&mut run, &mut x);
        painter.extend(shape.unwrap_or_default());
        x += w;
    }
    flush(&mut run, &mut x);
}
