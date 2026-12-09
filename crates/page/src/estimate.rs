//! The ESTIMATE tab's numbers and words: the classic `index.html` `itemEstimate`, `estimateJob`
//! and `fmtUsd`, and the strings its `vals` builds for the job totals and the per-item table.
//! Display math only: every rate, weight and area comes from the standards and the engine's own
//! blanks (`jobtable.rs`), nothing is invented here.

use crate::item::{Item, dims_for};
use crate::jobtable::{BlankInfo, Estimate, gauge_word, item_estimate, item_lb, rate};
use almostcam_engine::Standards;
use serde_json::Value;

/// The connector library's totals for the job (the engine's `accessories` roll-up).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibAccessories {
    pub cost: f64,
    pub labor_min: f64,
    /// `(name, unit, qty)` per line.
    pub lines: Vec<(String, String, f64)>,
}

impl LibAccessories {
    /// Read the engine's roll-up (`{lines: [{name, unit, qty}], cost, labor_min}`).
    pub fn from_value(v: &Value) -> Self {
        let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
        Self {
            cost: f("cost"),
            labor_min: f("labor_min"),
            lines: v["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| {
                    (
                        l["name"].as_str().unwrap_or("").to_string(),
                        l["unit"].as_str().unwrap_or("").to_string(),
                        l["qty"].as_f64().unwrap_or(0.0),
                    )
                })
                .collect(),
        }
    }

    /// The line under the totals: `From the connector library: 4 Bolt · 2.5 ft Gasket`
    /// (empty with no lines).
    pub fn words(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = self
            .lines
            .iter()
            .map(|(name, unit, qty)| {
                if unit == "ea" {
                    format!("{} {name}", js_num(*qty))
                } else {
                    format!("{} {unit} {name}", js_num(js_round(qty * 10.0) as f64 / 10.0))
                }
            })
            .collect();
        format!("From the connector library: {}", parts.join(" \u{b7} "))
    }
}

/// A number the way JavaScript prints it (`3`, `2.5`).
fn js_num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// JS `Math.round`.
pub fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// The whole job's roll-up (the classic `estimateJob`).
#[derive(Debug, Clone, PartialEq)]
pub struct JobEstimate {
    pub sf: f64,
    pub lb: f64,
    pub mins: f64,
    pub metal: f64,
    pub acc: f64,
    pub labor: f64,
    pub total: f64,
    pub qty: i64,
    /// Every cut item has a known weight.
    pub lb_ok: bool,
    /// Every cut item has a dollar figure.
    pub d_ok: bool,
}

fn qty_of(it: &Item) -> i64 {
    crate::units::js_parse_int(it.get("qty"))
        .filter(|q| *q != 0)
        .unwrap_or(1)
}

/// The job's estimate: each item's own (`item_estimate`) summed, the weights of every cut item,
/// and the connector library's accessories, cost and shop minutes added on top.
pub fn estimate_job(
    items: &[Item],
    infos: &[BlankInfo],
    std: &Standards,
    lib: Option<&LibAccessories>,
) -> JobEstimate {
    let mut j = JobEstimate {
        sf: 0.0,
        lb: 0.0,
        mins: 0.0,
        metal: 0.0,
        acc: 0.0,
        labor: 0.0,
        total: 0.0,
        qty: 0,
        lb_ok: true,
        d_ok: true,
    };
    for (it, bk) in items.iter().zip(infos) {
        let q = qty_of(it);
        j.qty += q;
        let isf = bk.sf1 * q as f64;
        match item_lb(it, bk, std) {
            Some(l) => j.lb += l,
            None if isf != 0.0 => j.lb_ok = false,
            None => {}
        }
        match item_estimate(it, bk, std) {
            Some(e) => {
                j.sf += e.sf;
                j.mins += e.mins;
                j.metal += e.metal;
                j.acc += e.acc;
                j.labor += e.labor;
                j.total += e.total;
            }
            None if isf != 0.0 => j.d_ok = false,
            None => {}
        }
    }
    if let Some(l) = lib.filter(|l| l.cost > 0.0 || l.labor_min > 0.0) {
        let lab = (l.labor_min / 60.0) * rate(std, "labor_rate_per_hour");
        j.acc += l.cost;
        j.labor += lab;
        j.mins += l.labor_min;
        j.total += l.cost + lab;
    }
    j
}

/// Dollars as the Estimate tab writes them (`fmtUsd`): whole dollars from $100, else cents.
pub fn fmt_usd(v: f64) -> String {
    if v >= 100.0 {
        format!("${}", js_round(v))
    } else {
        format!("${v:.2}")
    }
}

/// True while the standards still carry the shipped placeholder rates (flagged VERIFY).
pub fn rates_are_placeholders(std: &Standards) -> bool {
    let e = std.block("estimating");
    let truthy = |v: Option<&Value>| match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    e.get("verify") == Some(&Value::Bool(true))
        || truthy(e.get("material_per_lb").and_then(|m| m.get("_verify")))
}

/// One row of the PER ITEM table.
#[derive(Debug, Clone, PartialEq)]
pub struct EstRow {
    pub id: String,
    pub fit: String,
    pub dims: String,
    pub qty: String,
    pub mat: String,
    pub sf: String,
    pub lb: String,
    pub cost: String,
}

/// The tab's words, as the classic builds them.
#[derive(Debug, Clone, PartialEq)]
pub struct EstimateView {
    /// The standards carry rates, so the figures show (else the tiles are blank).
    pub on: bool,
    /// The PLACEHOLDER RATES banner shows.
    pub banner: bool,
    pub metal: String,
    pub acc: String,
    pub labor: String,
    pub total: String,
    /// `14.2 sf · 52.1 lb`.
    pub line: String,
    /// `43 shop min`.
    pub min: String,
    /// `From the connector library: ...`, empty with none.
    pub lib_acc: String,
    pub rows: Vec<EstRow>,
    pub tot_qty: String,
    pub tot_sf: String,
    pub tot_lb: String,
    pub tot_cost: String,
}

fn dash() -> String {
    "\u{2014}".into()
}

/// An item's PER ITEM row.
pub fn row_of(it: &Item, bk: &BlankInfo, std: &Standards) -> EstRow {
    let isf = bk.sf1 * qty_of(it) as f64;
    let mat = it.get("mat");
    EstRow {
        id: it.id.clone(),
        fit: if it.get("fit").is_empty() {
            "Straight duct".into()
        } else {
            it.get("fit").into()
        },
        dims: dims_for(it),
        qty: if it.has("qty") {
            it.get("qty").into()
        } else {
            "1".into()
        },
        mat: format!(
            "{} {}",
            gauge_word(it, bk),
            if mat == "Galvanized" { "Galv" } else { mat }
        ),
        sf: if isf != 0.0 { format!("{isf:.1}") } else { dash() },
        lb: item_lb(it, bk, std)
            .filter(|l| *l != 0.0)
            .map_or_else(dash, |l| format!("{l:.1}")),
        cost: item_estimate(it, bk, std)
            .map_or_else(dash, |e: Estimate| format!("${}", js_round(e.total))),
    }
}

/// Everything the Estimate tab shows for the job.
pub fn view(
    items: &[Item],
    infos: &[BlankInfo],
    std: &Standards,
    lib: Option<&LibAccessories>,
) -> EstimateView {
    let j = estimate_job(items, infos, std, lib);
    let on = std.block("estimating").contains_key("material_per_lb");
    let blank = String::new;
    EstimateView {
        on,
        banner: rates_are_placeholders(std),
        metal: if on { fmt_usd(j.metal) } else { blank() },
        acc: if on { fmt_usd(j.acc) } else { blank() },
        labor: if on { fmt_usd(j.labor) } else { blank() },
        total: if on { fmt_usd(j.total) } else { blank() },
        line: if on {
            format!(
                "{:.1} sf \u{b7} {} lb",
                j.sf,
                if j.lb_ok { format!("{:.1}", j.lb) } else { "\u{2014}".into() }
            )
        } else {
            blank()
        },
        min: if on { format!("{:.0} shop min", j.mins) } else { blank() },
        lib_acc: lib.map(LibAccessories::words).unwrap_or_default(),
        rows: items
            .iter()
            .zip(infos)
            .map(|(it, bk)| row_of(it, bk, std))
            .collect(),
        tot_qty: j.qty.to_string(),
        tot_sf: if j.sf != 0.0 { format!("{:.1}", j.sf) } else { dash() },
        tot_lb: if j.lb_ok && j.lb != 0.0 { format!("{:.1}", j.lb) } else { dash() },
        tot_cost: if j.d_ok && j.total != 0.0 {
            format!("${}", js_round(j.total))
        } else {
            dash()
        },
    }
}
