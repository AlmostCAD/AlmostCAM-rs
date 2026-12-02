//! The job on the page: its items, the selected one, and every change the takeoff makes
//! to them (add, copy, delete, a field, a fitting, a preset, a straight run), each the
//! classic page's own rule.

use crate::catalog::{self, Tile};
use crate::item::{Item, api_item, derive_round_pos, dims_for, postable, seed_item};
use crate::units::{fmt_in, parse_ft_in, parse_in};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// A named set of spec fields the PRESET row applies.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub v: BTreeMap<String, String>,
}

fn preset(name: &str, gauge: &str, conn: &str, pressure: &str) -> Preset {
    let mut v = BTreeMap::new();
    for (k, x) in [
        ("gauge", gauge),
        ("connIn", conn),
        ("connOut", conn),
        ("driveOn", "Auto (smaller side)"),
        ("lock", "Pittsburgh"),
        ("construction", "Two L pieces"),
        ("pressure", pressure),
    ] {
        v.insert(k.to_string(), x.to_string());
    }
    Preset { name: name.into(), v }
}

/// The items, the selection and the next id, as they were before a change.
pub type Snapshot = (Vec<Item>, Option<String>, u32);

/// The message under the page that says what just changed, with UNDO when it can be put back.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub msg: String,
    /// The items, selection and next id before the change.
    pub undo: Option<Box<Snapshot>>,
    pub error: bool,
}

/// An item the engine refused or is asking about (from the job run).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemErr {
    pub name: String,
    pub message: String,
    pub kind: String,
    pub ask: Option<Value>,
}

impl ItemErr {
    /// The line the item's row shows: the engine's sentence without the item's name, or
    /// what a question waits on.
    pub fn line(&self) -> String {
        if let Some(ask) = &self.ask {
            return if ask.get("field").and_then(Value::as_str) == Some("face_split") {
                "Not cut \u{2014} a face will not fit the table: pick where the standing seam goes".into()
            } else {
                "Not cut \u{2014} a Two-L this size will not fit the table: pick 4 panels or a shorter joint".into()
            };
        }
        let head = format!("{}: ", self.name);
        self.message.strip_prefix(&head).unwrap_or(&self.message).to_string()
    }
}

/// A straight run worked out of the run window's fields.
#[derive(Debug, Clone, PartialEq)]
pub enum RunCalc {
    Err(&'static str),
    Ok { w: f64, d: f64, total: f64, joint: f64, n_full: u32, rem: f64, drop: bool },
}

/// The job on the page.
#[derive(Debug, Clone)]
pub struct Takeoff {
    pub items: Vec<Item>,
    pub sel: Option<String>,
    pub next_id: u32,
    pub job_number: String,
    pub proj: String,
    /// NEW ITEMS COPY: size, spec, location.
    pub carry_size: bool,
    pub carry_spec: bool,
    pub carry_loc: bool,
    pub presets: Vec<Preset>,
    pub preset_name: String,
    pub toast: Option<Toast>,
    /// The engine's answer for the job as it stands.
    pub item_errs: Vec<ItemErr>,
    pub server_err: String,
    pub pieces: Option<usize>,
    pub sheets: Option<usize>,
}

impl Default for Takeoff {
    fn default() -> Self {
        Self::new()
    }
}

/// The keys a fitting's own fields use; a new fitting drops the ones it does not list.
const FIT_KEYS: &[&str] = &[
    "throat", "angle", "dia", "dia2", "gores", "heelR", "armA", "armB", "legS", "bc", "cd", "de", "ang", "vaneCount", "str", "band", "breaks", "wall", "base", "top", "ret", "hem",
    "endFl", "legOut", "legIn", "rise", "bl", "bd", "shoeStyle", "offx", "offy", "rxm", "rxe", "rym", "rye", "seamOn", "w2", "d2", "transCon", "lipLeadDepth", "lipLeadDir",
    "lipTrailDepth", "lipTrailDir", "fit_params", "piece_construction", "fsplit", "dxf", "dxfSample", "dxfUnits", "mirror", "partName",
];

fn id_of(n: u32) -> String {
    format!("A-{n:02}")
}

impl Takeoff {
    /// A new page: one seed straight, job 1001 (the classic page's first state).
    pub fn new() -> Self {
        Self {
            items: vec![seed_item("A-01")],
            sel: Some("A-01".into()),
            next_id: 2,
            job_number: "1001".into(),
            proj: String::new(),
            carry_size: true,
            carry_spec: true,
            carry_loc: true,
            presets: vec![preset("24ga S&D Pittsburgh", "24", "Slip & Drive", "2\" wg"), preset("22ga TDC Pittsburgh", "22", "TDC", "3\" wg")],
            preset_name: "24ga S&D Pittsburgh".into(),
            toast: None,
            item_errs: Vec::new(),
            server_err: String::new(),
            pieces: None,
            sheets: None,
        }
    }

    pub fn selected(&self) -> Option<&Item> {
        let id = self.sel.as_deref()?;
        self.items.iter().find(|i| i.id == id)
    }

    fn selected_mut(&mut self) -> Option<&mut Item> {
        let id = self.sel.clone()?;
        self.items.iter_mut().find(|i| i.id == id)
    }

    fn snap(&self) -> Option<Box<Snapshot>> {
        Some(Box::new((self.items.clone(), self.sel.clone(), self.next_id)))
    }

    fn offer_undo(&mut self, msg: String, snap: Option<Box<Snapshot>>) {
        self.toast = Some(Toast { msg, undo: snap, error: false });
    }

    /// A toast that only says something (an error is red).
    pub fn say(&mut self, msg: &str, error: bool) {
        self.toast = Some(Toast { msg: msg.into(), undo: None, error });
    }

    /// UNDO on the toast: the items as they were before the change.
    pub fn undo_change(&mut self) {
        if let Some(Toast { undo: Some(s), .. }) = self.toast.take() {
            let (items, sel, next) = *s;
            self.items = items;
            self.sel = sel;
            self.next_id = next;
        }
    }

    /// The seed item added to the job (the empty page's + STRAIGHT DUCT).
    pub fn add_seed_item(&mut self) {
        let first = self.items.is_empty();
        let id = if first { "A-01".to_string() } else { id_of(self.next_id) };
        self.items.push(seed_item(&id));
        self.sel = Some(id);
        self.next_id = if first { 2 } else { self.next_id + 1 };
    }

    /// A new item copying the last one as NEW ITEMS COPY says (the classic `duplicateLast`).
    pub fn duplicate_last(&mut self) {
        let Some(last) = self.items.last().cloned() else {
            self.add_seed_item();
            return;
        };
        let id = id_of(self.next_id);
        let seed = seed_item(&id);
        let mut nx = last.clone();
        nx.id = id.clone();
        let piece = crate::units::js_parse_int(last.get("piece")).filter(|v| *v != 0).unwrap_or(100) + 1;
        nx.set("piece", &piece.to_string());
        if !self.carry_size {
            for k in ["w", "d", "len"] {
                nx.set(k, seed.get(k));
            }
            nx.set("w2", "");
            nx.set("d2", "");
        }
        if !self.carry_spec {
            for k in ["gauge", "mat", "connIn", "connOut", "lock", "pressure", "liner"] {
                nx.set(k, seed.get(k));
            }
        }
        if !self.carry_loc {
            nx.f.remove("system");
            for k in ["phase", "tag", "location"] {
                nx.set(k, "");
            }
        }
        self.items.push(nx);
        self.next_id += 1;
        self.sel = Some(id);
    }

    /// The + ADD button: a new item (a copy of the last as NEW ITEMS COPY says); the caller
    /// opens the fitting picker on it.
    pub fn add_item(&mut self) {
        let snap = self.snap();
        self.duplicate_last();
        let id = self.sel.clone().unwrap_or_default();
        self.offer_undo(format!("Added {id} \u{2014} choose its fitting"), snap);
    }

    /// Ctrl+D / DUPLICATE: an exact copy of an item at the end of the job.
    pub fn duplicate_item(&mut self, id: &str) {
        let Some(src) = self.items.iter().find(|x| x.id == id).cloned() else {
            self.duplicate_last();
            return;
        };
        let snap = self.snap();
        let nid = id_of(self.next_id);
        let piece = self.items.iter().map(|x| crate::units::js_parse_int(x.get("piece")).unwrap_or(0)).fold(100, i64::max) + 1;
        let mut nx = src;
        nx.id = nid.clone();
        nx.set("piece", &piece.to_string());
        self.items.push(nx);
        self.next_id += 1;
        self.sel = Some(nid.clone());
        self.offer_undo(format!("Added {nid} \u{2014} a copy of {id}"), snap);
    }

    /// The row's x / Delete: the item out of the job; the selection moves to the next.
    pub fn remove_item(&mut self, id: &str) {
        let Some(idx) = self.items.iter().position(|x| x.id == id) else { return };
        let snap = self.snap();
        let it = self.items.remove(idx);
        if self.sel.as_deref() == Some(id) {
            self.sel = self.items.get(idx.min(self.items.len().saturating_sub(1))).map(|i| i.id.clone());
        }
        self.offer_undo(format!("Deleted {id} \u{2014} {}", dims_for(&it)), snap);
    }

    /// A field of the selected item set as typed.
    pub fn set_field(&mut self, k: &str, v: &str) {
        self.toast = self.toast.take().filter(|t| t.undo.is_none());
        if let Some(it) = self.selected_mut() {
            it.set(k, v);
            derive_round_pos(it);
        }
    }

    /// A fitting picked for the selected item (or, on an empty job, the first item).
    pub fn set_fit(&mut self, name: &str) {
        let Some(m) = catalog::tile_of(name) else { return };
        if self.items.is_empty() {
            let mut nx = seed_item("A-01");
            nx.set("fit", name);
            apply_preset(&mut nx, m);
            seed_far_end(&mut nx, m);
            snap_to_fitting(&mut nx, m, name);
            preset_fn(&mut nx, m);
            derive_round_pos(&mut nx);
            self.items = vec![nx];
            self.sel = Some("A-01".into());
            self.next_id = 2;
            return;
        }
        let Some(cur) = self.selected().cloned() else { return };
        if cur.get("fit") == name {
            return;
        }
        let snap = self.snap();
        let from = cur.fit().to_string();
        let mut nx = cur.clone();
        nx.set("fit", name);
        let keep: Vec<&str> = m.keys().collect();
        // a gap2 field of the tile just left (g_<engine key>) is dropped unless the new tile lists it
        nx.f.retain(|k, _| !k.starts_with("g_") || keep.contains(&k.as_str()));
        for k in FIT_KEYS {
            if !keep.contains(k) {
                nx.f.remove(*k);
            }
        }
        apply_preset(&mut nx, m);
        if !crate::units::pos(parse_in(nx.get("len"))) && !catalog::LEN_AUTO_APIS.contains(&m.api) && !m.preset.iter().any(|p| p.0 == "len") {
            nx.set("len", "59");
        }
        seed_far_end(&mut nx, m);
        preset_fn(&mut nx, m);
        derive_round_pos(&mut nx);
        let said = snap_to_fitting(&mut nx, m, name);
        if let Some(it) = self.selected_mut() {
            *it = nx;
        }
        if from != name {
            let tail = if said.is_empty() { String::new() } else { format!(" \u{b7} {}", said.join(" \u{b7} ")) };
            self.offer_undo(format!("{} changed from {from} to {name}{tail}", cur.id), snap);
        }
    }

    /// The PRESET row: its fields set on the selected item.
    pub fn apply_preset_named(&mut self, name: &str) {
        let Some(p) = self.presets.iter().find(|p| p.name == name).cloned() else { return };
        self.preset_name = p.name.clone();
        if let Some(it) = self.selected_mut() {
            for (k, v) in &p.v {
                it.set(k, v);
            }
        }
    }

    /// SAVE AS...: the selected item's spec fields kept under a name.
    pub fn save_preset(&mut self, name: &str) {
        let name = name.trim();
        let Some(sel) = self.selected().cloned() else { return };
        if name.is_empty() {
            return;
        }
        let mut v = BTreeMap::new();
        for k in ["gauge", "connIn", "connOut", "driveOn", "lock", "construction", "pressure"] {
            v.insert(k.to_string(), sel.get(k).to_string());
        }
        self.presets.retain(|p| p.name != name);
        self.presets.push(Preset { name: name.into(), v });
        self.preset_name = name.into();
    }

    /// The run window's numbers (the classic `runCalc`).
    pub fn run_calc(w: &str, d: &str, total: &str, joint: &str) -> RunCalc {
        let (w, d) = (parse_in(w), parse_in(d));
        let (total, joint) = (parse_ft_in(total), parse_in(joint));
        if !crate::units::pos(w) || !crate::units::pos(d) {
            return RunCalc::Err("Enter width and depth.");
        }
        if !crate::units::pos(joint) {
            return RunCalc::Err("Enter a joint length.");
        }
        if !crate::units::pos(total) {
            return RunCalc::Err("Enter the total run \u{2014} e.g. 32' 6");
        }
        let n_full = ((total + 1e-6) / joint).floor() as u32;
        let mut rem = ((total - f64::from(n_full) * joint) * 16.0).round() / 16.0;
        if rem < 0.0 {
            rem = 0.0;
        }
        let drop = rem > 0.0 && rem < 1.0;
        RunCalc::Ok { w, d, total, joint, n_full, rem: if drop { 0.0 } else { rem }, drop }
    }

    /// ADD RUN: the full joints as one item and the odd piece as another; false when the
    /// run's numbers are not there.
    pub fn add_run(&mut self, w: &str, d: &str, total: &str, joint: &str) -> bool {
        let RunCalc::Ok { w, d, joint, n_full, rem, .. } = Self::run_calc(w, d, total, joint) else { return false };
        let last = self.items.last().cloned().unwrap_or_else(|| seed_item("A-00"));
        let mut nid = if self.items.is_empty() { 1 } else { self.next_id };
        let mut base = last.clone();
        base.set("fit", "Straight duct");
        base.set("w", &fmt_in(w));
        base.set("d", &fmt_in(d));
        let mut piece = crate::units::js_parse_int(last.get("piece")).filter(|v| *v != 0).unwrap_or(100);
        let mut add = Vec::new();
        if n_full > 0 {
            let mut it = base.clone();
            it.id = id_of(nid);
            nid += 1;
            piece += 1;
            it.set("len", &fmt_in(joint));
            it.set("qty", &n_full.to_string());
            it.set("piece", &piece.to_string());
            add.push(it);
        }
        if rem > 0.0 {
            let mut it = base.clone();
            it.id = id_of(nid);
            nid += 1;
            piece += 1;
            it.set("len", &fmt_in(rem));
            it.set("qty", "1");
            it.set("piece", &piece.to_string());
            it.set("special", last.get("special"));
            add.push(it);
        }
        if add.is_empty() {
            return false;
        }
        self.sel = add.last().map(|i| i.id.clone());
        self.items.extend(add);
        self.next_id = nid;
        true
    }

    /// The sample job: a straight, a radius elbow and a transition from the seed item.
    pub fn load_sample_job(&mut self) {
        let mut a = seed_item("A-01");
        a.set("fit", "Straight duct");
        let mut b = seed_item("A-02");
        b.set("fit", "Radius elbow");
        b.set("piece", "102");
        b.set("throat", "4");
        b.set("angle", "90");
        let mut c = seed_item("A-03");
        c.set("fit", "Transition");
        c.set("piece", "103");
        c.set("w2", "12");
        c.set("d2", "8");
        c.set("len", "24");
        self.items = vec![a, b, c];
        self.sel = Some("A-01".into());
        self.next_id = 4;
    }

    /// What the engine is sent for the job (the classic `jobPayload`): the job number, the
    /// project and every item it can be asked to cut.
    pub fn job_payload(&self) -> Map<String, Value> {
        let mut p = Map::new();
        p.insert("job".into(), json!(if self.job_number.is_empty() { "0000" } else { &self.job_number }));
        p.insert("proj".into(), json!(self.proj));
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|it| (it, api_item(it)))
            .filter(|(it, a)| postable(it, a))
            .map(|(_, a)| Value::Object(a))
            .collect();
        p.insert("items".into(), Value::Array(items));
        p
    }

    /// The items the engine is never asked to cut (a type it does not build).
    pub fn not_cuttable(&self) -> usize {
        self.items.iter().filter(|it| !crate::item::cuttable(it, &api_item(it))).count()
    }

    /// The engine's refusal of an item, when it has one.
    pub fn item_err(&self, id: &str) -> Option<&ItemErr> {
        self.item_errs.iter().find(|e| e.name == id)
    }
}

fn apply_preset(nx: &mut Item, m: &Tile) {
    for (k, v) in m.preset {
        nx.set(k, v);
    }
}

/// A new transition starts with a far end smaller than the near one (the classic `seedFarEnd`).
fn seed_far_end(nx: &mut Item, m: &Tile) {
    if m.family != "trans4" || m.preset.iter().any(|p| p.0 == "w2" || p.0 == "d2") {
        return;
    }
    let (w, d) = (nx.inches("w"), nx.inches("d"));
    let (w2, d2) = (nx.inches("w2"), nx.inches("d2"));
    let blank = |v: f64, r: f64| !crate::units::pos(v) || (v - r).abs() < 1e-6;
    if !(crate::units::pos(w) && crate::units::pos(d)) || !blank(w2, w) || !blank(d2, d) {
        return;
    }
    let far = |v: f64, f: f64| (v * f).round().max(4.0);
    if far(w, 0.6) < w {
        nx.set("w2", &far(w, 0.6).to_string());
    }
    if far(d, 2.0 / 3.0) < d {
        nx.set("d2", &far(d, 2.0 / 3.0).to_string());
    }
}

/// The offset that keeps a side flat (flat back / flat side tiles).
fn preset_fn(nx: &mut Item, m: &Tile) {
    let half = |a: &Item, k: &str, k2: &str| {
        let near = a.inches(k);
        let far = parse_in(if a.has(k2) { a.get(k2) } else { a.get(k) });
        crate::item::js_number_text((near - far) / 2.0)
    };
    match m.preset_fn {
        Some("flatBack") => {
            let v = half(nx, "d", "d2");
            nx.set("offy", &v);
        }
        Some("flatSide") => {
            let v = half(nx, "w", "w2");
            nx.set("offx", &v);
        }
        _ => {}
    }
}

/// A value the new fitting does not offer snapped to its default (the classic `snapToFitting`).
fn snap_to_fitting(nx: &mut Item, m: &Tile, name: &str) -> Vec<String> {
    let mut said = Vec::new();
    if !catalog::flange_allowed(Some(m)) {
        for (k, lab) in [("connIn", "Side A"), ("connOut", "Side B")] {
            if catalog::is_raw_flange(nx.get(k)) {
                let pre = m.preset.iter().find(|p| p.0 == k).map(|p| p.1).filter(|v| !catalog::is_raw_flange(v)).unwrap_or("Slip & Drive");
                said.push(format!("{lab} {} is not used on a {name} \u{2014} now {pre}", nx.get(k)));
                nx.set(k, pre);
            }
        }
    }
    if nx.has("lock") && !catalog::lock_options(Some(m)).contains(&nx.get("lock")) {
        let pre = m.preset.iter().find(|p| p.0 == "lock").map(|p| p.1).unwrap_or("Pittsburgh");
        said.push(format!("seam {} is not used on a {name} \u{2014} now {pre}", nx.get("lock")));
        nx.set("lock", pre);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_copy_and_delete_number_items_as_the_classic_page() {
        let mut t = Takeoff::new();
        t.add_item();
        assert_eq!(t.sel.as_deref(), Some("A-02"));
        assert_eq!(t.items[1].get("piece"), "102");
        assert_eq!(t.toast.as_ref().unwrap().msg, "Added A-02 \u{2014} choose its fitting");
        t.duplicate_item("A-01");
        assert_eq!(t.items[2].id, "A-03");
        assert_eq!(t.items[2].get("piece"), "103");
        t.remove_item("A-03");
        assert_eq!(t.sel.as_deref(), Some("A-02"));
        assert_eq!(t.toast.as_ref().unwrap().msg, "Deleted A-03 \u{2014} 20\u{d7}12 \u{d7} 59");
        t.undo_change();
        assert_eq!(t.items.len(), 3);
    }

    #[test]
    fn a_new_fitting_takes_its_preset_and_says_what_it_snapped() {
        let mut t = Takeoff::new();
        t.set_field("connIn", "Flange out");
        t.set_fit("Round duct");
        let it = t.selected().unwrap();
        assert_eq!((it.get("dia"), it.get("len"), it.get("lock"), it.get("connIn")), ("12", "48", "Butt weld", "Raw"));
        t.set_fit("Transition");
        let it = t.selected().unwrap();
        assert_eq!((it.get("w2"), it.get("d2")), ("12", "8"));
        assert!(it.get("dia").is_empty());
        let mut s = Takeoff::new();
        s.set_field("connIn", "Flange out");
        s.set_fit("Sq-to-round");
        assert!(s.toast.as_ref().unwrap().msg.contains("Side A Flange out is not used on a Sq-to-round \u{2014} now Slip & Drive"), "{:?}", s.toast);
    }

    #[test]
    fn a_run_is_full_joints_and_the_odd_piece() {
        assert_eq!(Takeoff::run_calc("", "12", "32'", "59"), RunCalc::Err("Enter width and depth."));
        assert_eq!(Takeoff::run_calc("20", "12", "32'", ""), RunCalc::Err("Enter a joint length."));
        assert_eq!(Takeoff::run_calc("20", "12", "", "59"), RunCalc::Err("Enter the total run \u{2014} e.g. 32' 6"));
        let mut t = Takeoff::new();
        assert!(t.add_run("20", "12", "32' 6", "59"));
        assert_eq!(t.items.len(), 3);
        assert_eq!((t.items[1].get("qty"), t.items[1].get("len")), ("6", "59"));
        assert_eq!((t.items[2].get("qty"), t.items[2].get("len")), ("1", "36"));
    }

    #[test]
    fn the_payload_leaves_out_what_the_engine_cannot_be_asked() {
        let mut t = Takeoff::new();
        t.add_item();
        t.set_fit("Tap");
        let p = t.job_payload();
        assert_eq!(p["job"], json!("1001"));
        assert_eq!(p["items"].as_array().unwrap().len(), 1);
        assert_eq!(t.not_cuttable(), 1);
    }
}
