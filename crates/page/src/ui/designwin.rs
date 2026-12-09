//! The LABEL DESIGNER window (the classic `lbl` window and `designerVals`): pick or start a
//! template, set its label stock, place fields on the label by dragging, change the field
//! picked, then SAVE, PREVIEW or USE it for the job.

use super::{Page, combo_aria};
use crate::labeldesign::{self as ld, PX};
use egui::{Color32, Pos2, Rect, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use serde_json::{Value, json};

/// A text box that commits when it loses focus (the classic's `onChange`), named for the reader.
fn commit(ui: &mut Ui, id: &str, label: &str, value: &str, width: f32) -> Option<String> {
    let key = ui.make_persistent_id(("ld-edit", id));
    let focused_before = ui.memory(|m| m.has_focus(key));
    let mut s: String = if focused_before { ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| value.to_string())) } else { value.to_string() };
    let l = ui.label(RichText::new(label).small());
    let r = ui.add(egui::TextEdit::singleline(&mut s).id(key).desired_width(width)).labelled_by(l.id);
    r.widget_info({
        let a = label.to_string();
        move || WidgetInfo::labeled(Role::TextInput, true, a.clone())
    });
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, s.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove_temp::<String>(key));
        if s != value {
            return Some(s);
        }
    }
    None
}

fn parse_or(s: &str) -> Value {
    s.trim().parse::<f64>().map_or_else(|_| json!(s), |v| json!(v))
}

impl Page {
    /// LABEL DESIGNER...: open the window on the job's template.
    pub fn open_label_designer(&mut self) {
        let dir = ld::dir_of(&self.setup.templates);
        let t = self.t.clone();
        self.designer.open_for(&t, &dir);
    }

    pub(super) fn designer_window(&mut self, ctx: &egui::Context) {
        if !self.designer.open {
            return;
        }
        let dir = ld::dir_of(&self.setup.templates);
        let mut close = false;
        let mut act: Option<&'static str> = None;
        let mut pick: Option<String> = None;
        let mut preset: Option<String> = None;
        let mut d = std::mem::take(&mut self.designer);
        let color = self.t.job_color();
        super::chrome::Win::new("LABEL DESIGNER").collapsible(false).default_width(1040.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.label(RichText::new("TEMPLATE").small().strong());
                    let opts: Vec<(String, String)> = d
                        .list
                        .iter()
                        .map(|x| {
                            let n = x["name"].as_str().unwrap_or("");
                            (x["id"].as_str().unwrap_or("").to_string(), if x["builtin"] == true { format!("{n} (built-in)") } else { n.to_string() })
                        })
                        .collect();
                    let cur = d.tpl.as_ref().and_then(|t| t["id"].as_str()).unwrap_or("").to_string();
                    if let Some(v) = combo_aria(ui, "ld-pick", "Open a label template", &cur, &opts, 230.0) {
                        pick = Some(v);
                    }
                    let presets: Vec<(String, String)> = std::iter::once((String::new(), "New template on stock\u{2026}".to_string()))
                        .chain(almostcam_labels::designer::series_presets().as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v["name"].as_str().unwrap_or("").to_string())))
                        .collect();
                    if let Some(v) = combo_aria(ui, "ld-preset", "Start a new template on this label stock", "", &presets, 230.0)
                        && !v.is_empty()
                    {
                        preset = Some(v);
                    }
                    if d.tpl.is_some() {
                        if let Some(v) = commit(ui, "name", "Name", &d.name, 220.0) {
                            d.name = v;
                            d.dirty = true;
                        }
                        ui.label(RichText::new("LABEL STOCK").small().strong());
                        let s = d.tpl.as_ref().map(|t| t["series"].clone()).unwrap_or(json!({}));
                        for (k, lab, unit) in [
                            ("width", "Label width", "in"), ("height", "Label height", "in"), ("rows", "Rows", ""), ("columns", "Columns", ""),
                            ("left", "Left offset", "in"), ("top", "Top offset", "in"), ("col_gap", "Column gap", "in"), ("row_gap", "Row gap", "in"),
                            ("page_width", "Sheet width", "in"), ("page_height", "Sheet height", "in"), ("band_height", "Colour band", "in"), ("dpi", "Printer dpi", "dpi"),
                        ] {
                            let shown = match &s[k] {
                                Value::Number(n) => n.as_f64().map_or(String::new(), |v| ((v * 1e4).round() / 1e4).to_string()),
                                Value::String(t) => t.clone(),
                                _ => String::new(),
                            };
                            ui.horizontal(|ui| {
                                if let Some(v) = commit(ui, k, lab, &shown, 70.0) {
                                    d.set_series(k, parse_or(&v));
                                }
                                ui.label(RichText::new(unit).small().weak());
                            });
                        }
                        for (k, lab) in [("roll", "Roll (one label per page)"), ("border", "Border"), ("landscape", "Landscape")] {
                            let mut on = s[k].as_bool().unwrap_or(false);
                            if ui.checkbox(&mut on, lab).changed() {
                                d.set_series(k, json!(on));
                            }
                        }
                        let jc = s["job_color"].as_str().unwrap_or("band").to_string();
                        let opts = [("band", "Band along the top"), ("background", "Label background"), ("off", "Off")].map(|(a, b)| (a.to_string(), b.to_string()));
                        ui.label(RichText::new("Job colour").small());
                        if let Some(v) = combo_aria(ui, "ld-jobcolor", "Job colour", &jc, &opts, 200.0) {
                            d.set_series("job_color", json!(v));
                        }
                        let has_logo = d.tpl.as_ref().is_some_and(|t| t["logo_png"].as_str().is_some_and(|s| !s.is_empty()));
                        ui.label(RichText::new(if has_logo { "Logo (PNG): one is set" } else { "Logo (PNG): none" }).small());
                        if let Some(p) = commit(ui, "logo", "Logo (PNG file path)", "", 220.0) {
                            match std::fs::read(p.trim()) {
                                Ok(b) if b.starts_with(&[0x89, b'P', b'N', b'G']) => {
                                    let enc = almostcam_labels::png::b64encode(&b);
                                    if let Some(t) = d.tpl.as_mut() {
                                        t["logo_png"] = json!(enc);
                                        d.dirty = true;
                                        d.err.clear();
                                    }
                                }
                                Ok(_) => d.err = "The logo must be a PNG file.".into(),
                                Err(e) => d.err = format!("The logo could not be read: {e}"),
                            }
                        }
                    }
                });
                // (a separator here would be a rule as tall as the room there is, and so grow the window with every frame)
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(520.0);
                    ui.horizontal(|ui| {
                        if ui.button("\u{2212}").on_hover_text("Zoom out").clicked() {
                            d.zoom = (d.zoom / 1.25).max(0.5);
                        }
                        if ui.button("+").on_hover_text("Zoom in").clicked() {
                            d.zoom = (d.zoom * 1.25).min(3.0);
                        }
                        ui.label(RichText::new(d.size_text()).small());
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("ADD").small());
                        let kinds: Vec<(String, String)> = ld::KIND_WORD.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
                        let k = d.add_kind.clone();
                        if let Some(v) = combo_aria(ui, "ld-addk", "What to add to the label", &k, &kinds, 150.0) {
                            d.add_kind = v;
                        }
                        if d.add_kind == "field" {
                            let keys: Vec<(String, String)> = ld::catalog().iter().map(|c| (c.0.to_string(), c.1.to_string())).collect();
                            let k = d.add_key.clone();
                            if let Some(v) = combo_aria(ui, "ld-addkey", "Which value the new field shows", &k, &keys, 150.0) {
                                d.add_key = v;
                            }
                        }
                        if ui.button("ADD").clicked() {
                            let (k, key) = (d.add_kind.clone(), d.add_key.clone());
                            d.add_field(&k, &key);
                        }
                        if ui.add_enabled(d.sel.is_some(), egui::Button::new("REMOVE FIELD")).clicked() {
                            d.del_field();
                        }
                    });
                    if let Some(t) = d.tpl.clone() {
                        let z = f64::from(PX) * d.zoom;
                        let (w, h) = (d.series_f("width", 4.0), d.series_f("height", 3.0));
                        let (rect, bg) = ui.allocate_exact_size(Vec2::new((w * z) as f32, (h * z) as f32), Sense::click());
                        if bg.clicked() {
                            d.sel = None;
                        }
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 0.0, Color32::WHITE);
                        p.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                        if t["series"]["job_color"].as_str().unwrap_or("band") == "band"
                            && let Some(c) = parse_hex(&color)
                        {
                            let bh = d.series_f("band_height", 0.18) * z;
                            p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), bh as f32)), 0.0, c);
                        }
                        let has_logo = t["logo_png"].as_str().is_some_and(|s| !s.is_empty());
                        for (i, f) in d.fields().iter().enumerate() {
                            let n = |k: &str| f[k].as_f64().unwrap_or(0.0);
                            let kind = f["kind"].as_str().unwrap_or("");
                            let fh = if kind == "line" { (n("h").abs() * z).max(2.0) } else { n("h") * z };
                            let fr = Rect::from_min_size(
                                Pos2::new(rect.min.x + (n("x") * z) as f32, rect.min.y + (n("y") * z) as f32),
                                Vec2::new(((n("w").abs() * z).max(4.0)) as f32, fh as f32),
                            );
                            let sel = d.sel == Some(i);
                            let r = ui.interact(fr, ui.make_persistent_id(("ld-field", i)), Sense::click_and_drag());
                            let key = f["key"].as_str().unwrap_or("");
                            let nm = if kind == "field" { ld::catalog().iter().find(|c| c.0 == key).map_or(key, |c| c.1).to_string() } else { kind.to_string() };
                            let aria = format!("{nm} at {}, {} in - arrow keys move it, Alt + arrows size it, Delete removes it", n("x"), n("y"));
                            r.widget_info(move || WidgetInfo::selected(Role::Button, true, sel, aria.clone()));
                            let edge = if sel {
                                Stroke::new(2.0, Color32::from_rgb(0x0f, 0x5c, 0x8c))
                            } else if f["border"] == true || kind == "box" {
                                Stroke::new(1.0, Color32::BLACK)
                            } else {
                                Stroke::new(1.0, Color32::from_gray(160))
                            };
                            if kind == "line" {
                                p.line_segment([fr.left_center(), fr.right_center()], Stroke::new(2.0, Color32::BLACK));
                            } else {
                                p.rect_stroke(fr, 0.0, edge, egui::StrokeKind::Inside);
                            }
                            if kind == "code39" {
                                let mut x = fr.min.x + 2.0;
                                while x < fr.max.x - 2.0 {
                                    p.rect_filled(Rect::from_min_max(Pos2::new(x, fr.min.y + 2.0), Pos2::new(x + 2.0, fr.max.y - 2.0)), 0.0, Color32::BLACK);
                                    x += 5.0;
                                }
                            }
                            let txt = ld::field_text(f, has_logo);
                            if !txt.is_empty() {
                                let size = f["size"].as_f64().map_or(10.0, |s| (s * z / 72.0).max(6.0)) as f32;
                                p.with_clip_rect(fr).text(fr.left_center() + Vec2::new(2.0, 0.0), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(size), Color32::BLACK);
                            }
                            if r.clicked() || r.drag_started() {
                                d.sel = Some(i);
                                r.request_focus();
                            }
                            // the corner sizes the field
                            let hr = Rect::from_center_size(fr.right_bottom(), Vec2::splat(9.0));
                            let hd = ui.interact(hr, ui.make_persistent_id(("ld-size", i)), Sense::drag());
                            hd.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Drag to size"));
                            if sel {
                                p.rect_filled(hr, 0.0, Color32::from_rgb(0x0f, 0x5c, 0x8c));
                            }
                            for (resp, size_mode) in [(&r, false), (&hd, true)] {
                                if resp.drag_started() {
                                    d.sel = Some(i);
                                    d.drag = Some((i, size_mode, [n("x"), n("y"), n("w"), n("h")]));
                                }
                                if resp.dragged()
                                    && let Some((di, sm, from)) = d.drag
                                    && di == i
                                    && sm == size_mode
                                    && let (Some(a), Some(b)) = (ui.input(|inp| inp.pointer.press_origin()), ui.input(|inp| inp.pointer.latest_pos()))
                                {
                                    d.drag_field(i, size_mode, from, f64::from(b.x - a.x) / z, f64::from(b.y - a.y) / z);
                                }
                                if resp.drag_stopped() {
                                    d.drag = None;
                                }
                            }
                            if r.has_focus() {
                                let (dx, dy, del, shift, alt) = ui.input_mut(|inp| {
                                    let mut v = (0, 0, false);
                                    for (k, a, b) in [(egui::Key::ArrowLeft, -1, 0), (egui::Key::ArrowRight, 1, 0), (egui::Key::ArrowUp, 0, -1), (egui::Key::ArrowDown, 0, 1)] {
                                        let alt = inp.modifiers.alt;
                                        let m = if alt { egui::Modifiers::ALT } else if inp.modifiers.shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
                                        if inp.consume_key(m, k) {
                                            v = (a, b, false);
                                        }
                                    }
                                    let del = inp.consume_key(egui::Modifiers::NONE, egui::Key::Delete);
                                    (v.0, v.1, del, inp.modifiers.shift, inp.modifiers.alt)
                                });
                                if del {
                                    d.sel = Some(i);
                                    d.del_field();
                                } else if dx != 0 || dy != 0 {
                                    d.nudge(i, dx, dy, shift, alt);
                                }
                            }
                        }
                        ui.label(RichText::new("Drag a field to place it, its corner to size it (1/16\" steps). Arrow keys move the selected field, Alt + arrows size it, Delete removes it.").small().weak());
                    }
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    ui.label(RichText::new("FIELD").small().strong());
                    let Some(i) = d.sel.filter(|i| *i < d.fields().len()) else {
                        ui.label("Click a field on the label to change it, or ADD one.");
                        return;
                    };
                    let f = d.fields()[i].clone();
                    let kind = f["kind"].as_str().unwrap_or("").to_string();
                    ui.label(ld::kind_word(&kind));
                    if kind == "field" {
                        let keys: Vec<(String, String)> = ld::catalog().iter().map(|c| (c.0.to_string(), c.1.to_string())).collect();
                        let k = f["key"].as_str().unwrap_or("").to_string();
                        if let Some(v) = combo_aria(ui, "ld-fkey", "Shows", &k, &keys, 190.0) {
                            d.set_field(i, "key", json!(v));
                        }
                    }
                    if kind == "text"
                        && let Some(v) = commit(ui, "ftext", "Text", f["text"].as_str().unwrap_or(""), 190.0)
                    {
                        d.set_field(i, "text", json!(v));
                    }
                    for (k, lab) in [("x", "X (in)"), ("y", "Y (in)"), ("w", "Width"), ("h", "Height")] {
                        let shown = f[k].as_f64().map_or(String::new(), |v| v.to_string());
                        if let Some(v) = commit(ui, &format!("f{k}"), lab, &shown, 70.0) {
                            d.set_field(i, k, parse_or(&v));
                        }
                    }
                    if kind == "field" || kind == "text" {
                        let shown = f["size"].as_f64().map_or(String::new(), |v| v.to_string());
                        if let Some(v) = commit(ui, "fsize", "Size (pt)", &shown, 70.0) {
                            d.set_field(i, "size", parse_or(&v));
                        }
                        let al = f["align"].as_str().unwrap_or("l").to_string();
                        let opts = [("l", "Left"), ("c", "Centre"), ("r", "Right")].map(|(a, b)| (a.to_string(), b.to_string()));
                        if let Some(v) = combo_aria(ui, "ld-align", "Align", &al, &opts, 120.0) {
                            d.set_field(i, "align", json!(v));
                        }
                        for (k, lab) in [("bold", "Bold"), ("show_label", "Print its name first")] {
                            let mut on = f[k].as_bool().unwrap_or(false);
                            if ui.checkbox(&mut on, lab).changed() {
                                d.set_field(i, k, json!(on));
                            }
                        }
                        if let Some(v) = commit(ui, "flabel", "The name printed before the value", f["label"].as_str().unwrap_or(""), 190.0) {
                            d.set_field(i, "label", json!(v));
                        }
                    }
                    if kind == "code39" {
                        let mut on = f["human"].as_bool().unwrap_or(false);
                        if ui.checkbox(&mut on, "Print the id under the bars").changed() {
                            d.set_field(i, "human", json!(on));
                        }
                    }
                    let mut on = f["border"].as_bool().unwrap_or(false);
                    if ui.checkbox(&mut on, "Border").changed() {
                        d.set_field(i, "border", json!(on));
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if d.err.is_empty() {
                    ui.label(RichText::new(format!("Saved as a file in {}", dir.display())).small().weak());
                } else {
                    ui.label(RichText::new(&d.err).color(ui.visuals().error_fg_color));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("CLOSE").clicked() {
                        close = true;
                    }
                    if ui.button("SAVE").clicked() {
                        act = Some("save");
                    }
                    if ui.button("SAVE AS NEW").clicked() {
                        act = Some("new");
                    }
                    if ui.button("USE FOR THIS JOB").clicked() {
                        act = Some("use");
                    }
                    if ui.button("PREVIEW").clicked() {
                        act = Some("preview");
                    }
                    let can = d.tpl.as_ref().is_some_and(|t| t["id"].as_str().is_some()) && !d.builtin;
                    if ui.add_enabled(can, egui::Button::new("DELETE")).clicked() {
                        act = Some("delete");
                    }
                });
            });
        });
        if let Some(id) = pick {
            d.pick(&id, &dir);
        }
        if let Some(p) = preset {
            d.new_from_preset(&p);
        }
        match act {
            Some("save") | Some("new") => {
                if let Ok(w) = d.save(act == Some("new"), &dir) {
                    self.t.say(&w, false);
                }
            }
            Some("use") => {
                let id = d.tpl.as_ref().and_then(|t| t["id"].as_str()).map(str::to_string);
                match id {
                    Some(id) if !d.dirty => {
                        let name = d.name.clone();
                        self.t.set_label_template(&id);
                        self.changed();
                        self.t.say(&format!("This job prints its labels with {name}."), false);
                    }
                    _ => self.t.say("Save the template first.", true),
                }
            }
            Some("delete") => {
                let mut t = std::mem::take(&mut self.t);
                let said = d.remove(&mut t, &dir);
                self.t = t;
                if let Some(w) = said {
                    self.changed();
                    self.t.say(&w, false);
                }
            }
            Some("preview") => match d.preview(&self.t, &self.setup.standards) {
                Ok(pdf) => {
                    let job = if self.t.job_number.trim().is_empty() { "JOB".to_string() } else { self.t.job_number.clone() };
                    match self.write_bytes_in_job_dir(&format!("{job}-label-preview.pdf"), &pdf) {
                        Ok(path) => {
                            let opened = if self.open_files { crate::files::open_file(&path) } else { Err("opening is switched off".to_string()) };
                            self.t.say(&match opened {
                                Ok(()) => format!("The preview is open in your PDF viewer \u{2014} the file is {}.", path.display()),
                                Err(e) => format!("The preview is written to {} ({e}).", path.display()),
                            }, false);
                        }
                        Err(e) => self.t.say(&e, true),
                    }
                }
                Err(e) => self.t.say(&e, true),
            },
            _ => {}
        }
        if close {
            d.open = false;
        }
        self.designer = d;
    }
}

fn parse_hex(c: &str) -> Option<Color32> {
    let c = c.trim().trim_start_matches('#');
    if c.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(c, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}
