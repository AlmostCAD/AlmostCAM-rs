//! CUT {item} BY HAND: the window that draws cut lines across an oversize piece (the
//! classic `openSegCut`, `previewSegCut`, `addSegCut`, `moveSegCut`, `startSegDrag` and
//! `saveSegCut`). The rules live here, free of egui, so a test holds them to the classic's.

use crate::item::Item;
use crate::takeoff::Takeoff;
use crate::units::parse_in;
use almostcam_engine::Standards;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// One piece the table cannot place as it is (or that has cut lines), drawn flat.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Base {
    pub role: String,
    pub w: f64,
    pub h: f64,
    pub pts: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
}

/// What the cut lines make of a piece: how many pieces, and the ones still too big.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Res {
    pub n: usize,
    pub bad: Vec<String>,
}

/// The window's state (`segCut`).
#[derive(Debug, Clone, Default)]
pub struct SegCut {
    pub id: String,
    /// The pieces to cut: none until the engine has read them (the window says "Reading").
    pub base: Option<Vec<Base>>,
    /// `{role: [{axis, at}]}`.
    pub cuts: Map<String, Value>,
    pub res: BTreeMap<String, Res>,
    pub err: String,
    /// The cut lines changed and the engine has not been asked since.
    pub stale: bool,
}

/// The part name after `#n ` ("Body #1 Top" gives "Top"); a name with no `#` is its own role.
pub fn seg_role(name: &str) -> String {
    let mut it = name.split(" #");
    let _ = it.next();
    match it.next() {
        None => name.to_string(),
        Some(t) => {
            let mut w = t.split(' ');
            let _ = w.next();
            w.collect::<Vec<_>>().join(" ")
        }
    }
}

/// `snap16`: the nearest sixteenth of an inch.
pub fn snap16(v: f64) -> f64 {
    (v * 16.0).round() / 16.0
}

/// The engine's blank of the item with the cut lines given (`segFetch`): the page's `/api/blank`.
pub fn seg_fetch(it: &Item, cuts: &Map<String, Value>, std: &Standards) -> Result<Value, String> {
    seg_fetch_on(it, cuts, std, "", "", "")
}

/// [`seg_fetch`] on the job's machine and stock and with its spec, as the classic's `segFetch`
/// posts the item (`engItem`): the piece is cut against the stock the job is cut from.
pub fn seg_fetch_on(it: &Item, cuts: &Map<String, Value>, std: &Standards, job_spec: &str, machine: &str, stock: &str) -> Result<Value, String> {
    let mut a = crate::jobtable::eng_item(it, job_spec, machine, stock);
    a.insert("qty".into(), json!(1));
    a.insert("segmenting".into(), json!("manual"));
    a.insert("segment_cuts".into(), Value::Object(cuts.clone()));
    let (_, d) = almostcam_labels::page::blank_answer(&Value::Object(a), std);
    match d.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(d),
    }
}

fn pts_of(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|q| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0)])
        .collect()
}

/// The pieces the window draws: those the table cannot place and those with cut lines.
pub fn seg_base(d: &Value, cuts: &Map<String, Value>) -> Vec<Base> {
    d["blanks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["fits"] == Value::Bool(false) || cuts.contains_key(&seg_role(b["name"].as_str().unwrap_or(""))))
        .map(|b| Base {
            role: seg_role(b["name"].as_str().unwrap_or("")),
            w: b["W"].as_f64().unwrap_or(0.0),
            h: b["H"].as_f64().unwrap_or(0.0),
            pts: pts_of(&b["pts"]),
            holes: b["holes"].as_array().into_iter().flatten().map(pts_of).collect(),
        })
        .collect()
}

/// What the cut lines made, by role (`previewSegCut`): a piece cut from another counts under
/// the one it came from.
pub fn seg_res(d: &Value) -> BTreeMap<String, Res> {
    let mut res: BTreeMap<String, Res> = BTreeMap::new();
    for b in d["blanks"].as_array().into_iter().flatten() {
        let role = match b["segment"]["of"].as_str() {
            Some(of) => seg_role(of),
            None => seg_role(b["name"].as_str().unwrap_or("")),
        };
        let r = res.entry(role).or_default();
        r.n += 1;
        if b["fits"] == Value::Bool(false) {
            r.bad.push(format!(
                "{} \u{d7} {}",
                crate::units::frac(b["W"].as_f64().unwrap_or(0.0)),
                crate::units::frac(b["H"].as_f64().unwrap_or(0.0))
            ));
        }
    }
    res
}

/// The words under a piece's title, and whether they are good news.
pub fn res_text(r: Option<&Res>, cuts: usize) -> (String, bool) {
    match r {
        None => ("reading\u{2026}".into(), false),
        Some(r) if !r.bad.is_empty() => (format!("{} pieces \u{b7} still too big: {}", r.n, r.bad.join(", ")), false),
        Some(r) if cuts > 0 => (format!("{} pieces \u{b7} every piece fits", r.n), true),
        Some(_) => ("no cut lines yet \u{2014} too big for the table".into(), false),
    }
}

fn lines_of<'a>(cuts: &'a Map<String, Value>, role: &str) -> &'a [Value] {
    cuts.get(role).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// The cut lines of a role as (axis, at).
pub fn lines(cuts: &Map<String, Value>, role: &str) -> Vec<(String, f64)> {
    lines_of(cuts, role)
        .iter()
        .map(|c| (c["axis"].as_str().unwrap_or("x").to_string(), c["at"].as_f64().unwrap_or(0.0)))
        .collect()
}

impl SegCut {
    pub fn base_of(&self, role: &str) -> Option<&Base> {
        self.base.as_ref().and_then(|b| b.iter().find(|q| q.role == role))
    }

    /// `addSegCut`: a new cut goes between the ones already there along its axis.
    pub fn add_cut(&mut self, role: &str, axis: &str) {
        let Some(b) = self.base_of(role) else { return };
        let span = if axis == "x" { b.w } else { b.h };
        let l = self.cuts.entry(role.to_string()).or_insert_with(|| json!([]));
        let Some(l) = l.as_array_mut() else { return };
        let n = l.iter().filter(|q| q["axis"] == axis).count() as f64;
        l.push(json!({"axis": axis, "at": snap16(span * (n + 1.0) / (n + 2.0))}));
        self.stale = true;
    }

    /// `dropSegCut`.
    pub fn drop_cut(&mut self, role: &str, i: usize) {
        if let Some(l) = self.cuts.get_mut(role).and_then(Value::as_array_mut) {
            if i < l.len() {
                l.remove(i);
            }
            if l.is_empty() {
                self.cuts.remove(role);
            }
        }
        self.stale = true;
    }

    /// `moveSegCut`: typed inches; nothing above zero leaves the line where it is.
    pub fn move_cut(&mut self, role: &str, i: usize, text: &str) {
        let x = parse_in(text);
        if x.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        self.set_at(role, i, snap16(x));
        self.stale = true;
    }

    /// `startSegDrag`: the line follows the pointer, at least half an inch inside the edge.
    pub fn drag_cut(&mut self, role: &str, i: usize, at: f64) {
        let Some(b) = self.base_of(role) else { return };
        let axis = lines_of(&self.cuts, role).get(i).and_then(|c| c["axis"].as_str()).unwrap_or("x").to_string();
        let lim = if axis == "x" { b.w } else { b.h };
        self.set_at(role, i, snap16(at.min(lim - 0.5).max(0.5)));
    }

    fn set_at(&mut self, role: &str, i: usize, at: f64) {
        if let Some(c) = self.cuts.get_mut(role).and_then(Value::as_array_mut).and_then(|l| l.get_mut(i)) {
            c["at"] = json!(at);
        }
    }

    /// Read the pieces (`openSegCut`) and then what the cut lines make.
    pub fn read(&mut self, t: &Takeoff, std: &Standards) {
        let Some(it) = t.items.iter().find(|i| i.id == self.id) else { return };
        match seg_fetch_on(it, &Map::new(), std, &t.job_spec(), &t.machine, &t.stock) {
            Err(e) => {
                self.err = e;
                self.base = Some(Vec::new());
            }
            Ok(d) => {
                self.base = Some(seg_base(&d, &self.cuts));
                self.preview(t, std);
            }
        }
    }

    /// `previewSegCut`.
    pub fn preview(&mut self, t: &Takeoff, std: &Standards) {
        self.stale = false;
        let Some(it) = t.items.iter().find(|i| i.id == self.id) else { return };
        match seg_fetch_on(it, &self.cuts, std, &t.job_spec(), &t.machine, &t.stock) {
            Err(e) => {
                self.err = e;
                self.res.clear();
            }
            Ok(d) => {
                self.res = seg_res(&d);
                self.err.clear();
            }
        }
    }
}

/// The seam's name in the window's first line: the shop's segmenting seam, else "segmenting".
pub fn seam_word(std: &Standards) -> String {
    let blk = std.data.get("segmenting");
    blk.and_then(|b| b["seams"].get(b["seam"].as_str().unwrap_or("")))
        .and_then(|s| s["label"].as_str())
        .unwrap_or("segmenting")
        .to_string()
}

impl Takeoff {
    /// A window to draw the cut lines of an item opens with the ones it already has.
    pub fn seg_cut_open(&self, id: &str) -> Option<SegCut> {
        let it = self.items.iter().find(|i| i.id == id)?;
        let cuts = crate::nestopts::seg_cuts_of(it);
        Some(SegCut { id: id.to_string(), cuts, ..SegCut::default() })
    }

    /// SAVE CUTS and CLEAR CUTS (`saveSegCut`): the item keeps the lines (none: it keeps no
    /// field), the nest by hand and the cut order are dropped. The words it announces.
    pub fn save_seg_cut(&mut self, id: &str, cuts: &Map<String, Value>, clear: bool) -> &'static str {
        let mut cuts = if clear { Map::new() } else { cuts.clone() };
        cuts.retain(|_, v| v.as_array().is_some_and(|l| !l.is_empty()));
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            if cuts.is_empty() {
                it.f.remove("segCuts");
            } else {
                it.set("segCuts", &Value::Object(cuts.clone()).to_string());
            }
        }
        self.kept_ui.remove("layout");
        self.kept_ui.remove("cutOrder");
        if cuts.is_empty() {
            "Cut lines cleared"
        } else {
            "Cut lines saved \u{2014} the item is cut along them"
        }
    }
}
