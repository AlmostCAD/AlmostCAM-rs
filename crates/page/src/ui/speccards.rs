//! The SPECIFICATIONS and CONNECTOR & SEAM LIBRARY cards of the Shop Standards tab. What they
//! show and what a click does is `crate::speclib::Draft`'s; this file only draws it.

use super::stdtab::{named_button, tag};
use super::{Page, combo_aria, labelled_button};
use crate::speclib::{Draft, FKind, FieldView, LibGroup, Pts, RowView, Tbl, KINDS, FSTD_FIELDS};
use crate::standards::Msg;
use egui::{Role, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2};

/// What a click or a typed value asks of the draft (applied after the card is drawn).
enum Act {
    Edit(FieldView, String),
    Blur(Vec<String>),
    PickSpec(String),
    SpecAdd(bool),
    SpecRename,
    SpecDelete,
    SpecDefault,
    Table(Tbl),
    RowAdd,
    RowDel(usize),
    FstdType(String, String, String),
    FstdField(String, String, String),
    FstdDel(String, String),
    Group(LibGroup),
    LibPick(String),
    LibAdd(bool),
    LibRename,
    LibDelete,
    LibHide,
    AccAdd,
    AccDel(usize),
    Kind(&'static str),
    DesignStart,
    DesignCoded,
    SeamAdd,
    LineAdd,
    DesignDel(&'static str, usize),
}

fn fld(ui: &mut Ui, f: &FieldView, locked: bool, w: f32, acts: &mut Vec<Act>) {
    match f.kind {
        FKind::Opt | FKind::Bool => {
            ui.add_enabled_ui(!locked, |ui| {
                if let Some(v) = combo_aria(ui, &Draft::fid(&f.path), &f.label, &f.shown, &f.opts, w) {
                    acts.push(Act::Edit(f.clone(), v));
                }
            });
        }
        k => {
            let mut s = f.shown.clone();
            let mut te = TextEdit::singleline(&mut s).desired_width(w).id_salt(Draft::fid(&f.path));
            if matches!(k, FKind::Num | FKind::Int | FKind::Signed) {
                te = te.align(egui::Align2::RIGHT_CENTER);
            }
            if f.bad {
                te = te.text_color(ui.visuals().error_fg_color);
            }
            let r = ui.add_enabled(!locked, te);
            let a = f.label.clone();
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, !locked, a.clone()));
            if r.changed() {
                acts.push(Act::Edit(f.clone(), s));
            }
            if r.lost_focus() {
                acts.push(Act::Blur(f.path.clone()));
            }
        }
    }
}

/// A row of a card's own fields: the words, the field, its unit.
fn labelled(ui: &mut Ui, f: &FieldView, locked: bool, w: f32, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.add_sized([230.0, 20.0], egui::Label::new(&f.label).wrap());
        fld(ui, f, locked, w, acts);
        if !f.unit.is_empty() {
            ui.label(egui::RichText::new(&f.unit).small().weak());
        }
    });
    if f.bad {
        ui.label(egui::RichText::new("Not a number - type inches (3/8, 1 1/4, 0.3125).").small().color(ui.visuals().error_fg_color));
    }
}

/// How a table of rows is laid out.
struct Tab<'a> {
    id: &'a str,
    heads: &'a [&'a str],
    widths: &'a [f32],
    del: fn(usize) -> String,
    on_del: fn(usize) -> Act,
}

fn table(ui: &mut Ui, t: &Tab, rows: &[RowView], locked: bool, acts: &mut Vec<Act>) {
    let (id, heads, widths, del, on_del) = (t.id, t.heads, t.widths, t.del, t.on_del);
    egui::ScrollArea::horizontal().id_salt(("jd-sl-scroll", id)).show(ui, |ui| {
        egui::Grid::new(("jd-sl-grid", id)).striped(true).show(ui, |ui| {
            ui.label(egui::RichText::new("#").small().strong());
            for h in heads {
                ui.label(egui::RichText::new(*h).small().strong());
            }
            ui.end_row();
            for r in rows {
                ui.label((r.i + 1).to_string());
                for (c, w) in r.cells.iter().zip(widths) {
                    fld(ui, c, locked, *w, acts);
                }
                if !r.basis.is_empty() || heads.last() == Some(&"WHY") {
                    ui.label(egui::RichText::new(&r.basis).small().weak());
                }
                ui.add_enabled_ui(!locked, |ui| {
                    if labelled_button(ui, "\u{d7}", &del(r.i)).clicked() {
                        acts.push(on_del(r.i));
                    }
                });
                ui.end_row();
            }
        });
    });
}

fn plot(ui: &mut Ui, pts: &Pts, to: &dyn Fn((f64, f64)) -> egui::Pos2, stroke: Stroke) {
    let p: Vec<egui::Pos2> = pts.iter().map(|q| to(*q)).collect();
    if p.len() > 1 {
        ui.painter().add(egui::Shape::line(p, stroke));
    }
}

impl Page {
    fn spec_say(&mut self, r: Result<(), String>) {
        if let Err(text) = r {
            self.shop.msg = Some(Msg { error: true, text, undo: false, discard: false });
        }
    }

    fn spec_act(&mut self, a: Act) {
        let locked = self.shop.locked;
        let lib = &mut self.shop.lib;
        let std = &self.setup.standards;
        let r: Result<(), String> = match a {
            Act::Edit(f, raw) => {
                lib.edit(&f.path, f.kind, &f.label, &raw);
                Ok(())
            }
            Act::Blur(p) => {
                lib.blur(&p);
                Ok(())
            }
            Act::PickSpec(k) => {
                lib.pick_spec(&k);
                Ok(())
            }
            Act::SpecAdd(c) => lib.spec_add(locked, c),
            Act::SpecRename => lib.spec_rename(locked),
            Act::SpecDelete => lib.spec_delete(locked),
            Act::SpecDefault => lib.spec_default(locked),
            Act::Table(t) => {
                lib.tbl = t;
                Ok(())
            }
            Act::RowAdd => lib.row_add(locked),
            Act::RowDel(i) => {
                lib.row_del(locked, i);
                Ok(())
            }
            Act::FstdType(t, f, n) => {
                lib.fstd_type(&t, &f, &n);
                Ok(())
            }
            Act::FstdField(t, f, n) => {
                lib.fstd_field(&t, &f, &n);
                Ok(())
            }
            Act::FstdDel(t, f) => {
                lib.fstd_del(locked, &t, &f);
                Ok(())
            }
            Act::Group(g) => {
                lib.lib_group_pick(g);
                Ok(())
            }
            Act::LibPick(k) => {
                lib.lib_pick(&k);
                Ok(())
            }
            Act::LibAdd(c) => lib.lib_add(locked, c),
            Act::LibRename => lib.lib_rename(locked),
            Act::LibDelete => lib.lib_delete(locked),
            Act::LibHide => lib.lib_hide(locked),
            Act::AccAdd => {
                lib.acc_add(locked);
                Ok(())
            }
            Act::AccDel(i) => {
                lib.acc_del(locked, i);
                Ok(())
            }
            Act::Kind(k) => {
                lib.pick_kind(k);
                Ok(())
            }
            Act::DesignStart => lib.design_start(locked, std),
            Act::DesignCoded => {
                lib.design_coded(locked);
                Ok(())
            }
            Act::SeamAdd => lib.design_seam_add(locked),
            Act::LineAdd => lib.design_line_add(locked),
            Act::DesignDel(k, i) => {
                lib.design_del(locked, k, i);
                Ok(())
            }
        };
        self.spec_say(r);
    }

    fn card_frame(&mut self, ui: &mut Ui, title: &str, id: &str, body: impl FnOnce(&mut Self, &mut Ui)) {
        let goto = self.shop.goto.as_deref().is_some_and(|p| title.starts_with(p));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut h = egui::CollapsingHeader::new(egui::RichText::new(title).small().strong()).id_salt(id).default_open(true);
            if goto {
                h = h.open(Some(true));
            }
            h.show(ui, |ui| body(self, ui));
        });
        ui.add_space(6.0);
    }

    /// The SPECIFICATIONS card.
    pub(super) fn spec_card(&mut self, ui: &mut Ui) {
        self.card_frame(ui, "SPECIFICATIONS", "jd-spec-card", |this, ui| {
            let v = this.shop.lib.spec_view();
            let locked = this.shop.locked;
            let tbl = this.shop.lib.tbl;
            let mut acts: Vec<Act> = Vec::new();
            ui.label(egui::RichText::new("A spec is how this shop builds duct for one pressure class: the gauge, the joint and the reinforcing by size, and how a straight is built by perimeter. Any takeoff field left on Auto (spec) takes the spec\u{2019}s answer; precedence is the item\u{2019}s own field, then a fitting standard, then the spec.").small());
            ui.horizontal_wrapped(|ui| {
                ui.label("Spec");
                if let Some(k) = combo_aria(ui, "jd-sl-spec", "Spec", &v.key, &v.opts, 300.0) {
                    acts.push(Act::PickSpec(k));
                }
                if !v.flag.is_empty() {
                    tag(ui, v.flag, false);
                }
                ui.add_enabled_ui(!locked, |ui| {
                    if named_button(ui, "ADD", "Add a spec", !locked).clicked() {
                        acts.push(Act::SpecAdd(false));
                    }
                    if named_button(ui, "CLONE", "Clone this spec", !locked).clicked() {
                        acts.push(Act::SpecAdd(true));
                    }
                    if named_button(ui, "RENAME", "Rename this spec", !locked).clicked() {
                        acts.push(Act::SpecRename);
                    }
                    if named_button(ui, "DELETE", "Delete this spec", !locked).clicked() {
                        acts.push(Act::SpecDelete);
                    }
                    if named_button(ui, v.default_text, v.default_text, !locked).clicked() {
                        acts.push(Act::SpecDefault);
                    }
                });
            });
            if v.has {
                for f in v.head.iter().chain(v.sels.iter()) {
                    labelled(ui, f, locked, if f.kind == FKind::Opt || f.kind == FKind::Bool { 200.0 } else { 90.0 }, &mut acts);
                }
                if !v.source.is_empty() {
                    ui.label(egui::RichText::new(format!("Source: {}", v.source)).small().weak());
                }
                if !v.note.is_empty() {
                    ui.label(egui::RichText::new(&v.note).small().weak());
                }
            }
            ui.horizontal_wrapped(|ui| {
                for (t, name) in Tbl::ALL {
                    if ui.selectable_label(tbl == t, name).clicked() {
                        acts.push(Act::Table(t));
                    }
                }
                ui.label(egui::RichText::new(&v.counts).small().weak());
                if named_button(ui, v.row_add_text, v.row_add_text, !locked).clicked() {
                    acts.push(Act::RowAdd);
                }
            });
            match tbl {
                Tbl::Rect => {
                    let t = Tab {
                        id: "rect",
                        heads: &["LARGEST SIDE UP TO", "GAUGE", "NO REINF. AT", "JOINT", "JOINT CLASS", "JOINT ANGLE", "JOINT ROD EVERY", "INTER. CLASS", "INTER. ANGLE", "INTER. ROD EVERY", "INTER. SPACING", "WHY"],
                        widths: &[60.0, 44.0, 44.0, 150.0, 34.0, 100.0, 50.0, 34.0, 100.0, 50.0, 50.0],
                        del: |i| format!("Delete rect row {}", i + 1),
                        on_del: Act::RowDel,
                    };
                    table(ui, &t, &v.rows, locked, &mut acts);
                }
                Tbl::Round => table(ui, &Tab { id: "round", heads: &["DIAMETER UP TO", "GAUGE", "WHY"], widths: &[60.0, 44.0], del: |i| format!("Delete round row {}", i + 1), on_del: Act::RowDel }, &v.rows, locked, &mut acts),
                Tbl::Oval => table(ui, &Tab { id: "oval", heads: &["LARGEST SIDE UP TO", "GAUGE", "WHY"], widths: &[60.0, 44.0], del: |i| format!("Delete oval row {}", i + 1), on_del: Act::RowDel }, &v.rows, locked, &mut acts),
                Tbl::Styles => table(ui, &Tab { id: "styles", heads: &["PERIMETER UP TO", "UNLINED", "LINED"], widths: &[70.0, 150.0, 150.0], del: |i| format!("Delete style row {}", i + 1), on_del: Act::RowDel }, &v.rows, locked, &mut acts),
                Tbl::Fstd => {
                    egui::Grid::new("jd-sl-grid-fstd").striped(true).show(ui, |ui| {
                        for h in ["FITTING TYPE", "FIELD", "VALUE (A KEY: 22, pittsburgh, tdc ...)", ""] {
                            ui.label(egui::RichText::new(h).small().strong());
                        }
                        ui.end_row();
                        for (n, r) in v.fstd.iter().enumerate() {
                            let ty: Vec<(String, String)> = r.type_opts.iter().map(|t| (t.clone(), t.clone())).collect();
                            let mut fo: Vec<(String, String)> = FSTD_FIELDS.iter().map(|t| (t.to_string(), t.to_string())).collect();
                            if !FSTD_FIELDS.contains(&r.field.as_str()) {
                                fo.insert(0, (r.field.clone(), r.field.clone()));
                            }
                            ui.add_enabled_ui(!locked, |ui| {
                                if let Some(n2) = combo_aria(ui, &format!("jd-fstd-t-{n}"), &format!("Fitting type {}", n + 1), &r.ftype, &ty, 220.0) {
                                    acts.push(Act::FstdType(r.ftype.clone(), r.field.clone(), n2));
                                }
                                if let Some(n2) = combo_aria(ui, &format!("jd-fstd-f-{n}"), &format!("Field {}", n + 1), &r.field, &fo, 130.0) {
                                    acts.push(Act::FstdField(r.ftype.clone(), r.field.clone(), n2));
                                }
                            });
                            fld(ui, &r.val, locked, 140.0, &mut acts);
                            ui.add_enabled_ui(!locked, |ui| {
                                if labelled_button(ui, "\u{d7}", &format!("Delete the fitting standard {} {}", r.ftype, r.field)).clicked() {
                                    acts.push(Act::FstdDel(r.ftype.clone(), r.field.clone()));
                                }
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(egui::RichText::new("A fitting standard is the value a field left on Auto takes for that fitting type BEFORE the spec is asked (an item\u{2019}s own field still wins).").small().weak());
                }
            }
            for a in acts {
                this.spec_act(a);
            }
        });
    }

    /// The CONNECTOR & SEAM LIBRARY card.
    pub(super) fn lib_card(&mut self, ui: &mut Ui) {
        self.card_frame(ui, "CONNECTOR & SEAM LIBRARY", "jd-lib-card", |this, ui| {
            let v = this.shop.lib.lib_view();
            let locked = this.shop.locked;
            let g = this.shop.lib.lib_group;
            let mut acts: Vec<Act> = Vec::new();
            ui.horizontal_wrapped(|ui| {
                for (k, name) in LibGroup::ALL {
                    if ui.selectable_label(g == k, name).clicked() {
                        acts.push(Act::Group(k));
                    }
                }
                if let Some(k) = combo_aria(ui, "jd-sl-lib", "Library entry", &v.key, &v.opts, 260.0) {
                    acts.push(Act::LibPick(k));
                }
                if !v.flag.is_empty() {
                    tag(ui, v.flag, v.flag == "MEASURED");
                }
                ui.label(egui::RichText::new(v.kind_text).small().weak());
                if named_button(ui, "ADD", "Add a library entry", !locked).clicked() {
                    acts.push(Act::LibAdd(false));
                }
                if named_button(ui, "CLONE", "Clone this library entry", !locked).clicked() {
                    acts.push(Act::LibAdd(true));
                }
                if named_button(ui, "RENAME", "Rename this library entry", !locked).clicked() {
                    acts.push(Act::LibRename);
                }
                if named_button(ui, v.hide_text, &format!("{} this library entry", if v.hide_text == "SHOW" { "Show" } else { "Hide" }), !locked).clicked() {
                    acts.push(Act::LibHide);
                }
                if named_button(ui, "DELETE", "Delete this library entry", !locked).clicked() {
                    acts.push(Act::LibDelete);
                }
            });
            if v.has {
                for f in &v.fields {
                    labelled(ui, f, locked, if f.kind == FKind::Opt { 160.0 } else if f.kind == FKind::Text { 100.0 } else { 80.0 }, &mut acts);
                }
                if g == LibGroup::Ends {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("ACCESSORIES PER CONNECTOR END").small().strong());
                        if named_button(ui, "+ ACCESSORY", "Add an accessory", !locked).clicked() {
                            acts.push(Act::AccAdd);
                        }
                    });
                    if !v.acc.is_empty() {
                        table(ui, &Tab { id: "acc", heads: &["ACCESSORY", "COUNTED", "QTY", "UNIT", "COST"], widths: &[180.0, 170.0, 60.0, 44.0, 60.0], del: |i| format!("Delete accessory {}", i + 1), on_del: Act::AccDel }, &v.acc, locked, &mut acts);
                    }
                    ui.label(egui::RichText::new("Each connector END is counted: enter joint hardware as half per mating end (2 of a joint\u{2019}s 4 bolts, gasket 0.5 per foot of perimeter). The shop ticket and the estimate total them.").small().weak());
                    this.designer(ui, &mut acts);
                }
            }
            for a in acts {
                this.spec_act(a);
            }
        });
    }

    fn designer(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let locked = self.shop.locked;
        let d = self.shop.lib.design_view(&self.setup.standards);
        let kind = self.shop.lib.kind;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("CORNER NOTCH DESIGNER").small().strong());
            for (k, name) in KINDS {
                if ui.selectable_label(kind == k, name).clicked() {
                    acts.push(Act::Kind(k));
                }
            }
            tag(ui, d.mode, false);
            ui.label(egui::RichText::new(&d.strip).small().weak());
            if !d.drawn && named_button(ui, "START FROM THE CURRENT CORNER", "Start a drawn corner from the current one", !locked).clicked() {
                acts.push(Act::DesignStart);
            }
            if d.drawn && named_button(ui, "USE THE CODED CORNER", "Go back to the coded corner", !locked).clicked() {
                acts.push(Act::DesignCoded);
            }
        });
        let scale = ((300.0 / d.max_x).min(220.0 / d.max_y)) as f32;
        let (w, h) = ((d.max_x as f32 * scale).max(60.0), (d.max_y as f32 * scale).max(60.0));
        let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let aria = d.aria.clone();
        resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, aria.clone()));
        let v = ui.visuals().clone();
        ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
        let to = |p: (f64, f64)| pos2(r.left() + p.0 as f32 * scale, r.bottom() - p.1 as f32 * scale);
        let band = Stroke::new(1.0, v.weak_text_color());
        // the band line, the allowance and the seam strip, as the classic draws them: the
        // band line solid, the other two dashed 4 on 4 off
        ui.painter().add(egui::Shape::line(vec![to((0.0, 0.0)), to((d.max_x, 0.0))], band));
        if d.allow > 0.0 {
            ui.painter().extend(egui::Shape::dashed_line(&[to((0.0, d.allow)), to((d.max_x, d.allow))], band, 4.0, 4.0));
        }
        if d.s_w > 0.0 {
            ui.painter().extend(egui::Shape::dashed_line(&[to((d.s_w, 0.0)), to((d.s_w, d.max_y))], band, 4.0, 4.0));
        }
        if d.drawn && d.coded.len() > 1 {
            // the coded corner under a drawn one: thin, dashed 6 on 4 off
            let pts: Vec<egui::Pos2> = d.coded.iter().map(|q| to(*q)).collect();
            ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5, v.weak_text_color()), 6.0, 4.0));
        } else {
            plot(ui, &d.coded, &to, Stroke::new(2.5, v.text_color()));
        }
        plot(ui, &d.drawn_pts, &to, Stroke::new(2.5, v.selection.bg_fill));
        // the ruler: a tick word at every whole inch along the bottom
        for (t, word) in crate::speclib::ruler(d.max_x).into_iter().enumerate() {
            let at = to((t as f64, 0.0));
            ui.painter().text(pos2(at.x, r.bottom() - 2.0), egui::Align2::CENTER_BOTTOM, word, egui::FontId::proportional(9.0), v.weak_text_color());
        }
        ui.label(egui::RichText::new(&d.legend).small().weak());
        if !d.err.is_empty() {
            ui.label(egui::RichText::new(&d.err).small().color(v.error_fg_color));
        }
        if !d.drawn {
            ui.label(egui::RichText::new("This corner is the one the engine cuts for this connector today. START FROM THE CURRENT CORNER copies it into lines you can change; until you do, nothing about it changes.").small().weak());
            return;
        }
        if let Some(c) = &d.cut {
            let mut c = c.clone();
            c.label = "Cut depth (edge of the metal to where the seam starts)".into();
            labelled(ui, &c, locked, 80.0, acts);
        }
        if d.seam_on {
            ui.horizontal(|ui| {
                ui.label("Across the seam strip (angle below level, share of the strip)");
                if named_button(ui, "+ SEAM LINE", "Add a seam line", !locked && !d.seam_full).clicked() {
                    acts.push(Act::SeamAdd);
                }
            });
            table(ui, &Tab { id: "dseam", heads: &["ANGLE (DEG)", "% OF STRIP"], widths: &[70.0, 70.0], del: |i| format!("Delete seam line {}", i + 1), on_del: |i| Act::DesignDel("seam", i) }, &d.seam, locked, acts);
        }
        ui.horizontal(|ui| {
            ui.label("Then down to the edge (0 deg = straight down, + leans into the blank; length 0 = to the edge; up to 8)");
            if named_button(ui, "+ LINE", "Add a line", !locked && !d.lines_full).clicked() {
                acts.push(Act::LineAdd);
            }
        });
        table(ui, &Tab { id: "dlines", heads: &["ANGLE (DEG)", "LENGTH (IN)"], widths: &[70.0, 70.0], del: |i| format!("Delete line {}", i + 1), on_del: |i| Act::DesignDel("lines", i) }, &d.lines, locked, acts);
        ui.label(egui::RichText::new("Lines that stop short of the edge are finished by a square drop to it. A drawn corner is used on straight duct, panels and wraps cut through the notcher; SAVE & LOCK writes it.").small().weak());
    }

    /// The question window of the cards (ADD, CLONE, RENAME, DELETE).
    pub(super) fn spec_windows(&mut self, ctx: &egui::Context) {
        let Some(a) = self.shop.lib.ask.clone() else { return };
        let mut text = a.input.as_ref().map(|i| i.1.clone());
        let mut pressed: Option<&'static str> = None;
        let mut open = true;
        super::chrome::Win::new(&a.title).modal(false).collapsible(false).open(&mut open).show(ctx, |ui| {
            for l in &a.body {
                ui.label(l);
            }
            if let (Some((label, _)), Some(t)) = (&a.input, text.as_mut()) {
                ui.horizontal(|ui| {
                    ui.label(label);
                    let r = ui.add(TextEdit::singleline(t).desired_width(240.0));
                    let l = label.clone();
                    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, l.clone()));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    if r.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && let Some(b) = a.buttons.iter().find(|b| b.2)
                    {
                        pressed = Some(b.0);
                    }
                });
            }
            ui.horizontal(|ui| {
                for (id, words, primary) in &a.buttons {
                    let b = if *primary { egui::Button::new(egui::RichText::new(*words).strong()) } else { egui::Button::new(*words) };
                    if ui.add(b).clicked() {
                        pressed = Some(id);
                    }
                }
            });
        });
        if let (Some(i), Some(t)) = (self.shop.lib.ask.as_mut().and_then(|a| a.input.as_mut()), text) {
            i.1 = t;
        }
        if let Some(id) = pressed {
            let t = self.shop.lib.ask.as_ref().and_then(|a| a.input.as_ref()).map(|i| i.1.clone()).unwrap_or_default();
            let r = self.shop.lib.answer(id, &t);
            self.spec_say(r);
        } else if !open {
            self.shop.lib.dismiss_ask();
        }
    }
}
