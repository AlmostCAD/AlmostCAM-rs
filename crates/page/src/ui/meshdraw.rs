//! The 3D preview's drawing: the engine's mesh of the selected item seen from the view buttons'
//! turn, tilt and zoom, with the classic's seven views, rotate and zoom buttons and the DIMS
//! toggle. The classic's own procedural models (`model3d`) are drawn first; an item they do not
//! cover shows the engine's mesh, and a sized box stands in where the engine has no model of it.

use super::Page;
use crate::item::{Item, api_item, cuttable, dims_for, eff_str_con, trans_con_default};
use crate::flat::triangulate;
use crate::preview3d::{Mesh, VIEWS, label_y, project, project_dxf};
use egui::{Color32, Rect, RichText, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2};
use serde_json::Value;

impl Page {
    /// The engine's mesh of the item, asked once per distinct item (none when it does not cut).
    pub fn mesh_of(&mut self, it: &Item) -> Option<Mesh> {
        let a = api_item(it);
        if !cuttable(it, &a) {
            return None;
        }
        let key = crate::jobtable::blank_key(&a);
        if !self.meshes.contains_key(&key) {
            let (code, doc) = almostcam_labels::page::mesh(&Value::Object(a), &self.setup.standards);
            self.meshes.insert(key.clone(), if code == 200 { Mesh::from_doc(&doc) } else { None });
        }
        self.meshes.get(&key).cloned().flatten()
    }

    /// What the engine's blank answer says of the item's seams, joints and Auto ends.
    fn eng_of(&mut self, it: &Item) -> crate::model3d::ctx::Eng {
        let Some(doc) = self.blanks.doc(it, &self.setup.standards) else {
            return crate::model3d::ctx::Eng::default();
        };
        let ends = &self.setup.standards.data["ends"];
        let name = |f: &str| -> Option<String> {
            let key = doc["auto"]["fields"][f]["value"].as_str().filter(|k| !k.is_empty())?;
            Some(conn_name(key).map(String::from).or_else(|| ends[key]["label"].as_str().map(String::from)).unwrap_or_else(|| key.to_string()))
        };
        let auto = [name("end_a"), name("end_b")];
        crate::model3d::ctx::Eng::from_blank(&doc, auto)
    }

    /// The mesh of the selected item.
    pub fn mesh_of_selected(&mut self) -> Option<Mesh> {
        let sel = self.t.selected().cloned()?;
        self.mesh_of(&sel)
    }

    /// The view buttons: the seven views, rotate, zoom, DIMS.
    fn view_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let on = self.view.on();
            for (i, (word, name, _, _)) in VIEWS.iter().enumerate() {
                let r = ui.selectable_label(on[i], *word);
                r.widget_info(|| WidgetInfo::selected(Role::Button, true, on[i], format!("{word} {name}")));
                let r = r.on_hover_text(*name);
                // SKIP TO THE PREVIEW: the first button of the preview's bar
                if i == 0 && self.skip == Some(crate::skip::Skip::Preview) {
                    r.request_focus();
                    self.skip = None;
                }
                if r.clicked() {
                    self.view.set(i);
                }
            }
            let named = |ui: &mut Ui, text: &str, name: &str| {
                let r = ui.button(text);
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                r.on_hover_text(name).clicked()
            };
            if named(ui, "<", "Rotate left 15\u{b0}") {
                self.view.rotate(-15.0);
            }
            if named(ui, ">", "Rotate right 15\u{b0}") {
                self.view.rotate(15.0);
            }
            if named(ui, "+", "Zoom in") {
                self.view.zoom_in();
            }
            if named(ui, "\u{2212}", "Zoom out") {
                self.view.zoom_out();
            }
            if ui.selectable_label(self.dims_on, "DIMS").on_hover_text("Show / hide the dimensions on the 3D preview").clicked() {
                self.dims_on = !self.dims_on;
            }
        });
    }

    /// The construction buttons (the classic `constrOpts`): a plain transition and a straight duct
    /// offer their choices, any other fitting names its own construction on one button that has
    /// nothing to choose; the ogee, a curb, a boot and the other transitions say how they are built.
    fn construction_bar(&mut self, ui: &mut Ui, sel: &Item) {
        let Some(tile) = sel.tile() else { return };
        let plain_trans = tile.family == "trans4" && tile.api == "transition_rect";
        // one fixed construction, named by the fitting (the classic `constrOpts`)
        let fixed = if tile.api == "ogee_offset" {
            Some("2 CHEEKS \u{b7} 2 WRAPPERS".to_string())
        } else if tile.api == "curb" || tile.name == "Curb adapter" {
            Some(
                if tile.api == "curb" {
                    if tile.name == "Curb \u{2014} end flange corner" {
                        "4 WALLS \u{b7} END FLANGES LAP + WELDED"
                    } else {
                        "4 WALLS \u{b7} MITRED + WELDED"
                    }
                } else {
                    "4 SIDES \u{b7} Z SECTION \u{b7} MITRED + WELDED"
                }
                .to_string(),
            )
        } else if plain_trans {
            None
        } else if tile.boot {
            let st = crate::item::boot_str(sel);
            Some(if st > 0.0 {
                format!("STRIP + PLATE \u{b7} STR {} \u{b7} FLAT BACK", crate::units::frac(st))
            } else {
                "U + SCOOP \u{b7} FLAT BACK".to_string()
            })
        } else if tile.family == "trans4" {
            Some(
                if tile.api == "offset_pinwheel" {
                    "2 SKEW + 2 BEND PANELS \u{b7} NO CORNER SEAMS"
                } else {
                    "4 PANELS \u{b7} CORNER SEAMS"
                }
                .to_string(),
            )
        } else {
            None
        };
        if let Some(word) = fixed {
            ui.add_enabled(false, egui::Button::selectable(true, word));
            return;
        }
        let (key, opts): (&str, Vec<(&str, &str)>) = if plain_trans {
            (
                "transCon",
                vec![
                    ("4 panels (tab + pocket)", "4 PANELS \u{b7} TAB PAIR + POCKET PAIR"),
                    ("Wrap w/ breaks", "WRAP W/ BREAKS"),
                    ("Panels + cheeks", "PANELS + CHEEKS"),
                    ("4 panels (book)", "4 PANELS \u{b7} BOOK"),
                ],
            )
        } else if tile.api == "straight_rect" {
            (
                "construction",
                vec![
                    ("Two L pieces", "TWO L PIECES"),
                    ("One-piece wrap", "ONE-PIECE WRAP"),
                    ("4 panels (tab + pocket)", "4 PANELS"),
                    ("Pinwheel (4 broke panels)", "PINWHEEL"),
                ],
            )
        } else {
            let word = tile.chip.map_or_else(|| tile.name.to_uppercase(), str::to_string);
            ui.add_enabled(false, egui::Button::selectable(true, word));
            return;
        };
        let cur = if plain_trans {
            if sel.has("transCon") { sel.get("transCon").to_string() } else { trans_con_default(sel).to_string() }
        } else {
            eff_str_con(sel)
        };
        ui.horizontal_wrapped(|ui| {
            for (v, word) in opts {
                let on = cur == v;
                let r = ui.selectable_label(on, word);
                r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, word));
                if r.on_hover_text(word).clicked() && !on {
                    self.t.set_field(key, v);
                    self.changed();
                }
            }
        });
    }

    /// The model drawn in the classic's 680 by 500 box with the field boxes on it: SIDE A, SIDE B,
    /// SEAM, a size box on each dimension line, flange and lip boxes. What a box edited comes back.
    fn scene_with_boxes(&mut self, ui: &mut Ui, sel: &Item, sc: &crate::model3d::Scene) -> Vec<(String, String)> {
        use crate::model3d::overlay::{Ctl, DimRow, OvIn, layout, short_label};
        // the model box is sized to the room the pane has (the classic's 680 by 500 box at its width),
        // so the field boxes have the room the classic gives them
        // and to the height left above the job table, so no box lands under it
        let w = ui.available_width().max(200.0);
        let h = (w * 500.0 / 680.0).clamp(300.0, 560.0).min((ui.available_height() - 8.0).max(200.0));
        let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        // the part of the pane a person can reach: a box is kept inside it
        let reach = ui.clip_rect();
        // the model box: scaled to fit and never smaller than the classic's floor
        let k = f64::from((rect.width() / 680.0).min(rect.height() / 500.0)).max(0.35);
        let origin = Rect::from_center_size(rect.center(), vec2((680.0 * k) as f32, (500.0 * k) as f32)).min;
        let tile = sel.tile();
        let rows: Vec<DimRow> = tile
            .map(|t| t.fields.to_vec())
            .unwrap_or_else(|| vec![("w", None), ("d", None), ("len", None)])
            .into_iter()
            .filter(|(key, _)| !crate::item::g2_hidden(sel, key))
            .map(|(key, own)| {
                let label = own.unwrap_or(crate::catalog::field_def(key).0);
                DimRow { key: key.to_string(), short: short_label(key, label), val: sel.shown(key) }
            })
            .collect();
        let has_conn = tile.is_none_or(|t| t.conns);
        let has_conn_b = has_conn && tile.is_none_or(|t| t.conn_b);
        let plain_trans = tile.is_some_and(|t| t.family == "trans4" && t.api == "transition_rect");
        let con = if sel.has("transCon") { sel.get("transCon").to_string() } else { trans_con_default(sel).to_string() };
        let oin = OvIn {
            rows,
            has_conn,
            has_conn_b,
            flange_a: crate::catalog::is_raw_flange(sel.get("connIn")),
            flange_b: crate::catalog::is_raw_flange(sel.get("connOut")),
            flange_a_val: String::new(),
            flange_b_val: String::new(),
            wrap_breaks: plain_trans && con == "Wrap w/ breaks",
            lip_a_down: sel.get("lipLeadDir") == "Down",
            lip_b_down: sel.get("lipTrailDir") == "Down",
        };
        let laid = layout(sc, k, &oin);
        let words = crate::model3d::fit::fit_edge_labels(&sc.edge_labels, &laid.placer.boxes, k, &laid.fixed_texts);
        let bg = ui.visuals().panel_fill;
        let things = crate::scenedraw::prims(sc, &words, origin, k as f32, bg);
        crate::scenedraw::paint(&ui.painter_at(rect), &things, bg);
        let conns: Vec<(String, String)> = crate::catalog::conn_options(tile).iter().map(|c| (c.to_string(), c.to_string())).collect();
        let locks: Vec<(String, String)> = crate::catalog::lock_options(tile).iter().map(|c| (c.to_string(), c.to_string())).collect();
        let mut changes = Vec::new();
        // a box with no clear spot leaves them all off the model (the classic's RS-01): the fields are in the list
        let shown: &[crate::model3d::overlay::Ov] = if laid.placer.forced > 0 { &[] } else { &laid.ovs };
        for ov in shown {
            let r = Rect::from_center_size(origin + vec2(ov.x as f32, ov.y as f32), vec2(ov.w as f32, ov.h as f32)).intersect(rect.expand(40.0));
            // moved (not squeezed) back inside the pane: one hanging past its edge sat under the job table
            let r = r.translate(vec2(
                (reach.left() - r.left()).max(0.0) + (reach.right() - r.right()).min(0.0),
                (reach.top() - r.top()).max(0.0) + (reach.bottom() - r.bottom()).min(0.0),
            ));
            let chip = match (&ov.ctl, ov.field.as_str()) {
                (Ctl::Conn('A'), _) => "#d9822b",
                (Ctl::Conn(_), _) => "#3c6fb0",
                (Ctl::Seam, _) => crate::scenedraw::SEAM,
                _ => crate::scenedraw::DIM_CHIP,
            };
            let value = match ov.field.as_str() {
                "connIn" | "connOut" | "lock" | "lipLeadDir" | "lipTrailDir" => sel.get(&ov.field).to_string(),
                "flangeA" | "flangeB" => or_one(sel.get(&ov.field)),
                f => sel.shown(f),
            };
            let value = if value.is_empty() && matches!(ov.field.as_str(), "lipLeadDir" | "lipTrailDir") { "Up".to_string() } else { value };
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.horizontal(|ui| {
                    let chip_w = (14.0 + 7.5 * ov.chip.chars().count() as f32).min(r.width() - 20.0);
                    let (cr, _) = ui.allocate_exact_size(vec2(chip_w, ov.h as f32), Sense::hover());
                    ui.painter().rect_filled(cr, 0.0, crate::scenedraw::hex(chip));
                    ui.painter().text(cr.center(), egui::Align2::CENTER_CENTER, &ov.chip, egui::FontId::proportional(11.0), Color32::WHITE);
                    let w = r.width() - chip_w;
                    let salt = format!("jd-ov-{}", ov.field);
                    match &ov.ctl {
                        Ctl::Conn(_) => {
                            if let Some(v) = super::combo_aria(ui, &salt, &ov.chip, &value, &conns, w - 14.0) {
                                changes.push((ov.field.clone(), v));
                            }
                        }
                        Ctl::Seam => {
                            if let Some(v) = super::combo_aria(ui, &salt, &ov.chip, &value, &locks, w - 14.0) {
                                changes.push((ov.field.clone(), v));
                            }
                        }
                        Ctl::Pick(ws) => {
                            let o: Vec<(String, String)> = ws.iter().map(|x| (x.to_string(), x.to_string())).collect();
                            if let Some(v) = super::combo_aria(ui, &salt, &ov.chip, &value, &o, w - 14.0) {
                                changes.push((ov.field.clone(), v));
                            }
                        }
                        Ctl::Text => {
                            // typed as the property grid's field is: each change is the item's
                            let mut buf = value.clone();
                            let resp = ui.add_sized(vec2(w, ov.h as f32), egui::TextEdit::singleline(&mut buf).id_salt(&salt).align(egui::Align2::CENTER_CENTER));
                            resp.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, ov.chip.clone()));
                            let resp = resp.on_hover_text("Inches \u{2014} fractions OK");
                            if resp.changed() {
                                changes.push((ov.field.clone(), buf));
                            }
                        }
                    }
                });
            });
        }
        if laid.placer.forced > 0 {
            ui.label(RichText::new("The model is too small to type on here \u{2014} the same fields are in the list on the right.").small());
        }
        changes
    }

    /// The preview: the buttons, then the shape (or why there is none).
    pub(super) fn preview_3d(&mut self, ui: &mut Ui, sel: &Item) {
        self.construction_bar(ui, sel);
        self.view_buttons(ui);
        // a custom part is its drawing as a thin slab, as the classic draws it
        if sel.tile().is_some_and(|t| t.dxf) {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 300.0), Sense::hover());
            let Some(d) = crate::item::dxf_of(sel).filter(|d| d.get("outline").is_some_and(|o| o.as_array().is_some_and(|a| !a.is_empty()))) else {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Load a DXF file to draw the part",
                    egui::FontId::proportional(13.0),
                    ui.visuals().weak_text_color(),
                );
                return;
            };
            let polys = project_dxf(&d, sel.get("mirror") == "Turned over", &self.view);
            let k = (rect.width() / 680.0).min(rect.height() / 500.0).max(0.1);
            let c = rect.center();
            let at = |p: [f64; 2]| pos2(c.x + p[0] as f32 * k, c.y + p[1] as f32 * k);
            let painter = ui.painter_at(rect);
            let bg = ui.visuals().panel_fill;
            for f in &polys {
                let fill = Color32::from_rgb(f.fill[0], f.fill[1], f.fill[2]);
                let edge = Color32::from_rgb(f.stroke[0], f.stroke[1], f.stroke[2]);
                for (i, lp) in f.loops.iter().enumerate() {
                    let col = if i == 0 { fill } else { bg };
                    let mut mesh = egui::Mesh::default();
                    for q in lp {
                        mesh.colored_vertex(at(*q), col);
                    }
                    let pts: Vec<[f64; 2]> = lp.clone();
                    for t in triangulate(&pts) {
                        mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
                    }
                    painter.add(Shape::mesh(mesh));
                    let mut ring: Vec<egui::Pos2> = lp.iter().map(|q| at(*q)).collect();
                    if let Some(first) = ring.first().copied() {
                        ring.push(first);
                    }
                    painter.add(Shape::line(ring, Stroke::new(0.8, edge)));
                }
            }
            return;
        }
        let mesh = self.mesh_of(sel);
        let eng = self.eng_of(sel);
        if let Some(sc) = crate::model3d::scene(sel, &eng, &self.view, self.dims_on, mesh.as_ref()) {
            let changes = self.scene_with_boxes(ui, sel, &sc);
            for (k, v) in changes {
                self.t.set_field(&k, &v);
                self.dirty = true;
            }
            for w in &sc.warnings {
                ui.label(RichText::new(w).small().strong());
            }
            return;
        }
        let h = 300.0_f32;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), h), Sense::hover());
        let Some(mesh) = mesh else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No 3D shape for this item yet.",
                egui::FontId::proportional(13.0),
                ui.visuals().weak_text_color(),
            );
            return;
        };
        let (faces, lowest) = project(&mesh, &self.view);
        // the classic's 680 by 500 box, scaled to fit and centred
        let k = (rect.width() / 680.0).min(rect.height() / 500.0).max(0.1);
        let c = Rect::from_center_size(rect.center(), vec2(680.0 * k, 500.0 * k)).center();
        let at = |p: [f64; 2]| pos2(c.x + p[0] as f32 * k, c.y + p[1] as f32 * k);
        let painter = ui.painter_at(rect);
        for f in &faces {
            let col = Color32::from_rgb(f.fill[0], f.fill[1], f.fill[2]);
            painter.add(Shape::convex_polygon(
                f.pts.iter().map(|p| at(*p)).collect(),
                col,
                Stroke::new(0.5, col),
            ));
        }
        if self.dims_on {
            let y = label_y(lowest);
            painter.text(
                at([0.0, y]),
                egui::Align2::CENTER_CENTER,
                dims_for(sel),
                egui::FontId::proportional(13.0),
                ui.visuals().text_color(),
            );
        }
    }
}

/// A flange depth box shows 1 where the field is blank.
fn or_one(v: &str) -> String {
    if v.is_empty() { "1".to_string() } else { v.to_string() }
}

/// The classic's `CONN_KEYS`, read the other way: the shop's name for an end's key.
fn conn_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "s_and_drive" => "Slip & Drive",
        "tdc" => "TDC",
        "tdf" => "TDC/TDF",
        "pocket_2" => "2\" Pocket",
        "pocket_lock" => "Pocket Lock",
        "bar_slip" => "Bar Slip",
        "hammer_lock" => "Hammer Lock",
        "clinch_lock" => "Clinch Lock",
        "ductmate" => "Ductmate",
        "hem_half" => "1/2\" Hem",
        "edge_3_4" => "3/4\" Edge",
        "flange_out" => "Flange out",
        "flange_in" => "Flange in",
        "raw" => "Raw",
        _ => return None,
    })
}
