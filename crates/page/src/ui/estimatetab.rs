//! The Estimate tab: the job's metal, accessories and labor in dollars from the standards'
//! SHOP RATES, and the same per item. The words and the math are `crate::estimate`'s (the
//! classic page's own); display only, never cut geometry.

use super::{Page, Tab};
use crate::estimate::{self, EstimateView, LibAccessories};
use crate::jobtable::BlankInfo;
use egui::{RichText, Ui};

impl Page {
    /// What the tab shows for the job as it stands.
    pub fn estimate_view(&mut self) -> EstimateView {
        let std = self.setup.standards.clone();
        let infos: Vec<BlankInfo> = self
            .t
            .items
            .iter()
            .map(|it| self.blanks.of(it, &std))
            .collect();
        let lib = self.t.accessories.as_ref().map(LibAccessories::from_value);
        estimate::view(&self.t.items, &infos, &std, lib.as_ref())
    }

    /// EDIT SHOP RATES: the Shop Standards tab (its ESTIMATING card).
    fn edit_shop_rates(&mut self) {
        if self.go_tab(Tab::Standards) {
            self.shop.goto = Some("ESTIMAT".into());
        }
    }

    pub(super) fn estimate_tab(&mut self, ui: &mut Ui) {
        let v = self.estimate_view();
        let mut rates = false;
        let mut to_takeoff = false;
        let mut sample = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("jd-est-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("ESTIMATE").heading());
                    if v.banner {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("PLACEHOLDER RATES.")
                                    .strong()
                                    .color(ui.visuals().warn_fg_color),
                            );
                            ui.label("Every $ figure here comes from the SHOP RATES in Shop Standards, and they are still the shipped placeholders (marked VERIFY there) \u{2014} set your own material, labor and accessory rates before you quote from these numbers.");
                            if ui.button("EDIT SHOP RATES").clicked() {
                                rates = true;
                            }
                        });
                        ui.add_space(6.0);
                    }
                    if self.t.items.is_empty() {
                        ui.add_space(24.0);
                        ui.label(RichText::new("NOTHING TO ESTIMATE").strong().size(16.0));
                        ui.label("The job has no items yet. Add fittings on the Takeoff and their metal, labor and accessories are priced here.");
                        ui.horizontal(|ui| {
                            if ui.button("GO TO TAKEOFF").clicked() {
                                to_takeoff = true;
                            }
                            if ui.button("LOAD SAMPLE JOB").clicked() {
                                sample = true;
                            }
                        });
                    } else {
                        self.estimate_body(ui, &v);
                    }
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Every $ figure on this tab is a display estimate from the editable SHOP RATES keys in Shop Standards (ESTIMATING section) \u{2014} never cut geometry.").small());
                        // the banner's button is named apart from this one
                        let r = ui.button("EDIT SHOP RATES (footer)");
                        if r.clicked() {
                            rates = true;
                        }
                    });
                });
        });
        if rates {
            self.edit_shop_rates();
        }
        if to_takeoff {
            self.tab = Tab::Takeoff;
        }
        if sample {
            self.t.load_sample_job();
            self.changed();
        }
    }

    fn estimate_body(&mut self, ui: &mut Ui, v: &EstimateView) {
        egui::CollapsingHeader::new(RichText::new("JOB TOTALS").small().strong())
            .id_salt("jd-est-sum")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (k, w) in [
                        ("METAL", &v.metal),
                        ("ACCESSORIES", &v.acc),
                        ("LABOR", &v.labor),
                        ("TOTAL", &v.total),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(k).small().weak());
                            ui.label(RichText::new(w).size(20.0).strong());
                        });
                        ui.add_space(16.0);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&v.line).small());
                    ui.label(RichText::new(&v.min).small());
                });
                if !v.lib_acc.is_empty() {
                    ui.label(RichText::new(&v.lib_acc).small());
                }
            });
        egui::CollapsingHeader::new(
            RichText::new(format!("PER ITEM ({})", v.rows.len()))
                .small()
                .strong(),
        )
        .id_salt("jd-est-items")
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("jd-est-grid")
                .striped(true)
                .num_columns(8)
                .show(ui, |ui| {
                    for h in ["#", "FITTING", "SIZE", "QTY", "MAT", "SF", "LB", "$"] {
                        ui.label(RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    for r in &v.rows {
                        for c in [&r.id, &r.fit, &r.dims, &r.qty, &r.mat, &r.sf, &r.lb, &r.cost] {
                            ui.label(c);
                        }
                        ui.end_row();
                    }
                    ui.label(RichText::new("TOTALS").small().strong());
                    ui.label("");
                    ui.label("");
                    for c in [&v.tot_qty, &String::new(), &v.tot_sf, &v.tot_lb, &v.tot_cost] {
                        ui.label(RichText::new(c).strong());
                    }
                    ui.end_row();
                });
        });
    }
}
