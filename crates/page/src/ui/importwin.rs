//! The import report and IMPORT A TAKEOFF TABLE (the classic `jobfiles.js`): what a job
//! file, an engine job or a table held, what became of each item on the takeoff, and the
//! engine's check that each item cuts what the original cut.
//!
//! The engine's side (`/api/jobs/import`, `/api/jobs/compare`, `/api/jobs/import_table`) is
//! the labels crate's `job_import` and `table_import`, called in-process; the mapping of
//! engine items back to takeoff items is [`crate::import`].

use super::{Page, b64, combo_aria, labelled_button};
use crate::import::{self, Added, JobMap, Keyed, Lost, Pair, Unmapped};
use crate::item::{Item, api_item, js_number_text, seed_item};
use almostcam_labels::job_import;
use almostcam_labels::table_import::{self, ImportError};
use egui::RichText;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

// ------------------------------------------------------------------ the report's state

/// An item the engine asks about (the table cannot cut it as asked).
#[derive(Debug, Clone, PartialEq)]
pub struct AskRow {
    pub id: String,
    pub name: String,
    pub index: usize,
    pub typ: String,
    pub message: String,
    pub ask: Value,
}

/// An item or row the engine cannot cut, or a table row not imported.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrRow {
    pub name: String,
    pub message: String,
}

/// An item on the takeoff the engine says cuts a different piece than the original.
#[derive(Debug, Clone)]
pub struct Changed {
    pub name: String,
    pub why: String,
    pub lost: Vec<Lost>,
    pub added: Vec<Added>,
    pub index: usize,
}

/// A count the original left to the engine, stated on the takeoff.
#[derive(Debug, Clone, PartialEq)]
pub struct Refined {
    pub name: String,
    pub field: String,
    pub value: u32,
}

/// Where the engine's check of the items stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Status {
    #[default]
    None,
    /// A saved job: its takeoff was put back as it was.
    Saved,
    Checking,
    Checked,
    Unchecked(String),
}

/// The import report: what a file held and what became of it.
#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub fname: String,
    pub source: String,
    pub total: usize,
    /// A saved job: its takeoff was restored as it was.
    pub takeoff: bool,
    pub asks: Vec<AskRow>,
    /// Engine item name -> `yes` (the construction asked about was set) or `no` (left).
    pub answers: BTreeMap<String, bool>,
    pub id_of: BTreeMap<String, String>,
    pub engine_errors: Vec<ErrRow>,
    pub review: Vec<(String, String)>,
    pub rejected: Vec<(String, String)>,
    pub not_cut_text: String,
    pub notes: Vec<String>,
    pub note: String,
    pub mapped: usize,
    pub exact: usize,
    pub same_cut: usize,
    pub changed: Vec<Changed>,
    pub unmapped: Vec<Unmapped>,
    pub keyed: Vec<Keyed>,
    pub checked: usize,
    pub status: Status,
    pub refined: Vec<Refined>,
    /// Nothing could be put on the takeoff: the job on the page stayed.
    pub kept: bool,
}

fn s(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(t) => t.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

fn pairs_of(v: &Value, a: &str, b: &str) -> Vec<(String, String)> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let first = match &r[a] {
                Value::Null => s(r, "name"),
                _ => s(r, a),
            };
            (first, s(r, b))
        })
        .collect()
}

impl ImportReport {
    /// The report's first half from what the import read (the classic `applyImport`'s `plain`).
    pub fn from_import(res: &Value, fname: &str) -> Self {
        let errs: Vec<&Value> = res["item_errors"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let is_ask = |e: &Value| e.get("ask").is_some_and(|a| !a.is_null());
        Self {
            fname: fname.to_string(),
            source: s(res, "source"),
            total: res["items_total"].as_u64().unwrap_or(0) as usize,
            asks: errs
                .iter()
                .filter(|e| is_ask(e))
                .map(|e| AskRow {
                    id: s(e, "id"),
                    name: s(e, "name"),
                    index: e["index"].as_u64().unwrap_or(0) as usize,
                    typ: s(e, "type"),
                    message: s(e, "message"),
                    ask: e["ask"].clone(),
                })
                .collect(),
            engine_errors: errs
                .iter()
                .filter(|e| !is_ask(e))
                .map(|e| ErrRow {
                    name: s(e, "name"),
                    message: s(e, "message"),
                })
                .collect(),
            review: pairs_of(&res["review"], "id", "reason"),
            rejected: pairs_of(&res["rejected"], "id", "reason"),
            not_cut_text: s(res, "not_cut_text"),
            notes: res["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            note: s(res, "note"),
            ..Self::default()
        }
    }

    /// The source in the words the report's head says.
    pub fn source_words(&self) -> String {
        match self.source.as_str() {
            "engine-job" => "engine job".into(),
            "takeoff-engine" => "takeoff engine job".into(),
            "table" => "takeoff table".into(),
            "" => "job file".into(),
            x if x == almostcam_labels::stores::job_words().format => "saved job".into(),
            x => x.into(),
        }
    }

    /// The construction a question offers, when the page can set it (the classic
    /// `askAction`): (can it, the button's words).
    pub fn ask_action(&self, a: &AskRow) -> (bool, String) {
        let value = s(&a.ask, "value");
        let ok = !self.takeoff
            && self.id_of.contains_key(&a.name)
            && s(&a.ask, "field") == "construction"
            && import::rev_con(&value).is_some();
        let label = [s(&a.ask, "label"), value]
            .into_iter()
            .find(|t| !t.is_empty())
            .unwrap_or_else(|| "this".into());
        (ok, label.to_uppercase())
    }

    /// The report as text (COPY REPORT; the classic `importText_report`).
    pub fn text(&self) -> String {
        let mut l: Vec<String> = Vec::new();
        l.push(format!(
            "Import of {} - {} item(s) read",
            self.fname, self.total
        ));
        if self.takeoff {
            l.push("A saved job: its takeoff was restored as it was.".into());
        } else {
            l.push(format!(
                "{} in the takeoff: {} exactly, {} with the same cut, {} that CUT DIFFERENTLY",
                self.mapped,
                self.exact,
                self.same_cut,
                self.changed.len()
            ));
            l.push(format!(
                "{} not in the takeoff (no tile builds them)",
                self.unmapped.len()
            ));
        }
        fn sec(l: &mut Vec<String>, title: &str, rows: Vec<String>) {
            if rows.is_empty() {
                return;
            }
            l.push(String::new());
            l.push(format!("{title} ({})", rows.len()));
            l.extend(rows.into_iter().map(|r| format!("  {r}")));
        }
        sec(
            &mut l,
            "QUESTIONS (the table cannot cut these as asked - nothing was changed for you)",
            self.asks
                .iter()
                .map(|r| {
                    let what = match self.answers.get(&r.name) {
                        Some(true) => {
                            format!("answered: {} set on the takeoff", s(&r.ask, "label"))
                        }
                        Some(false) => "answered: left as it is".to_string(),
                        None => r.message.replace(&format!("{}: ", r.name), ""),
                    };
                    format!("{} - {what}", r.name)
                })
                .collect(),
        );
        sec(
            &mut l,
            "NOT IN THE TAKEOFF",
            self.unmapped
                .iter()
                .map(|r| format!("{} [{}] - {}", r.name, r.typ, r.reason))
                .collect(),
        );
        sec(
            &mut l,
            "CUT DIFFERENTLY",
            self.changed
                .iter()
                .map(|r| {
                    let lost = if r.lost.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " ({})",
                            r.lost.iter().map(Lost::text).collect::<Vec<_>>().join("; ")
                        )
                    };
                    format!("{} - {}{lost}", r.name, r.why)
                })
                .collect(),
        );
        let table = self.source == "table";
        sec(
            &mut l,
            if table {
                "ROWS NOT IMPORTED"
            } else {
                "THE ENGINE CANNOT CUT"
            },
            self.engine_errors
                .iter()
                .map(|r| {
                    if table {
                        format!("{}: {}", r.name, r.message)
                    } else {
                        r.message.clone()
                    }
                })
                .collect(),
        );
        sec(
            &mut l,
            "REVIEW",
            self.review
                .iter()
                .map(|r| format!("{} - {}", r.0, r.1))
                .collect(),
        );
        sec(
            &mut l,
            "NOT IMPORTED",
            self.rejected
                .iter()
                .map(|r| format!("{} - {}", r.0, r.1))
                .collect(),
        );
        if !self.not_cut_text.is_empty() {
            l.push(String::new());
            l.push(self.not_cut_text.clone());
        }
        l.extend(self.notes.iter().cloned());
        if !self.note.is_empty() {
            l.push(String::new());
            l.push(self.note.clone());
        }
        l.join("\n")
    }
}

// ------------------------------------------------------------------ the check

/// The engine's check that each imported item cuts what the original cut (the classic
/// `compareImport` and `refineCounts`), run a few pairs a frame.
pub struct Check {
    pairs: Vec<Pair>,
    keyed: BTreeMap<String, Keyed>,
    added: BTreeMap<String, Vec<Added>>,
    items: Vec<Item>,
    done: usize,
    exact: usize,
    same_cut: usize,
    changed: Vec<Changed>,
    /// The second stage: which count of an item gives the original's cut.
    refine: Option<Refine>,
}

struct Refine {
    /// (changed item's index in `changed`, the item's index, the counts' pairs).
    jobs: Vec<(String, usize)>,
    pairs: Vec<Pair>,
    done: usize,
    fixed: BTreeMap<usize, u32>,
}

/// Pairs of the check done in one frame.
const PER_FRAME: usize = 3;

impl Check {
    pub fn new(map: &JobMap) -> Self {
        Self {
            pairs: map.pairs.clone(),
            keyed: map
                .keyed
                .iter()
                .map(|k| (k.name.clone(), k.clone()))
                .collect(),
            added: map.added.clone(),
            items: map.items.clone(),
            done: 0,
            exact: 0,
            same_cut: 0,
            changed: Vec::new(),
            refine: None,
        }
    }

    pub fn total(&self) -> usize {
        self.pairs.len()
    }

    pub fn done(&self) -> usize {
        self.done
    }

    fn same(a: &Value, b: &Value, std: &almostcam_engine::Standards) -> (bool, String) {
        let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
            return (false, "the item could not be compared".into());
        };
        let r = job_import::compare_cut(a, b, std);
        (
            r.get("same").and_then(Value::as_bool).unwrap_or(false),
            r.get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        )
    }

    /// A few more pairs checked. True when the check is over.
    fn step(&mut self, std: &almostcam_engine::Standards, n: usize) -> bool {
        if let Some(r) = &mut self.refine {
            for _ in 0..n {
                let Some(p) = r.pairs.get(r.done) else { break };
                let (same, _) = Self::same(&p.a, &p.b, std);
                if same {
                    let (ji, count) = p.name.split_once(':').map_or((0, 0), |(j, c)| {
                        (j.parse().unwrap_or(0), c.parse().unwrap_or(0))
                    });
                    r.fixed.entry(ji).or_insert(count);
                }
                r.done += 1;
            }
            return r.done >= r.pairs.len();
        }
        for _ in 0..n {
            let Some(p) = self.pairs.get(self.done).cloned() else {
                break;
            };
            let (same, why) = Self::same(&p.a, &p.b, std);
            let kd = self.keyed.get(&p.name);
            if same {
                if kd.is_some_and(|k| !k.lost.is_empty() || !k.notes.is_empty()) {
                    self.same_cut += 1;
                } else {
                    self.exact += 1;
                }
            } else {
                self.changed.push(Changed {
                    name: p.name.clone(),
                    why: if why.is_empty() {
                        "the cut differs".into()
                    } else {
                        why
                    },
                    lost: kd.map(|k| k.lost.clone()).unwrap_or_default(),
                    added: self.added.get(&p.name).cloned().unwrap_or_default(),
                    index: self.done,
                });
            }
            self.done += 1;
        }
        if self.done < self.pairs.len() {
            return false;
        }
        // a count the original left to the engine (a flat oval elbow's pieces by turn angle)
        // is a number the takeoff must state: when an item cuts differently only because of
        // one, the engine is asked which count gives the original's cut
        let mut jobs: Vec<(String, usize)> = Vec::new();
        let mut pairs: Vec<Pair> = Vec::new();
        for ch in &self.changed {
            let (Some(it), Some(p)) = (self.items.get(ch.index), self.pairs.get(ch.index)) else {
                continue;
            };
            if !it.f.contains_key("gores") || !ch.added.iter().any(|a| a.field == "Gores") {
                continue;
            }
            let ji = jobs.len();
            jobs.push((ch.name.clone(), ch.index));
            for count in 2..=16u32 {
                let mut alt = it.clone();
                alt.set("gores", &count.to_string());
                pairs.push(Pair {
                    name: format!("{ji}:{count}"),
                    a: p.a.clone(),
                    b: Value::Object(api_item(&alt)),
                });
            }
        }
        pairs.truncate(200);
        if pairs.is_empty() {
            return true;
        }
        self.refine = Some(Refine {
            jobs,
            pairs,
            done: 0,
            fixed: BTreeMap::new(),
        });
        false
    }
}

impl Page {
    /// The check of an import run a little further (each frame while it is on).
    pub(super) fn import_tick(&mut self, ctx: &egui::Context) {
        if self.jf.check.is_none() {
            return;
        }
        self.check_steps(PER_FRAME);
        if self.jf.check.is_some() {
            ctx.request_repaint();
        }
    }

    /// The check run to its end (what the frames do a few pairs at a time).
    pub fn check_all(&mut self) {
        while self.jf.check.is_some() {
            self.check_steps(1000);
        }
    }

    fn check_steps(&mut self, n: usize) {
        let Some(mut c) = self.jf.check.take() else {
            return;
        };
        let over = c.step(&self.setup.standards, n);
        if !over {
            if let Some(r) = &mut self.jf.report {
                r.checked = c.done;
            }
            self.jf.check = Some(c);
            return;
        }
        // over: what the check found goes into the report, a count it settled onto the takeoff
        let mut fixed_ids: BTreeMap<String, u32> = BTreeMap::new();
        let mut refined: Vec<Refined> = Vec::new();
        let mut changed = std::mem::take(&mut c.changed);
        let mut same_cut = c.same_cut;
        if let Some(r) = &c.refine {
            for (ji, count) in &r.fixed {
                let Some((name, index)) = r.jobs.get(*ji) else {
                    continue;
                };
                if let Some(it) = c.items.get(*index) {
                    fixed_ids.insert(it.id.clone(), *count);
                }
                changed.retain(|x| &x.name != name);
                same_cut += 1;
                refined.push(Refined {
                    name: name.clone(),
                    field: "Gores".into(),
                    value: *count,
                });
            }
        }
        if !fixed_ids.is_empty() {
            for it in &mut self.t.items {
                if let Some(n) = fixed_ids.get(&it.id) {
                    it.set("gores", &n.to_string());
                }
            }
            self.changed();
        }
        if let Some(r) = &mut self.jf.report {
            r.exact = c.exact;
            r.same_cut = same_cut;
            r.changed = changed;
            r.refined = refined;
            r.status = Status::Checked;
            r.checked = c.pairs.len();
        }
    }

    /// An imported document put on the takeoff, and the report of what it held. `res` is
    /// what the import read (`job_import::import_doc`).
    pub fn apply_import(&mut self, res: &Value, fname: &str) {
        let doc = res["doc"].clone();
        let mut rep = ImportReport::from_import(res, fname);
        let has_takeoff = doc
            .get("ui")
            .and_then(|u| u.get("items"))
            .is_some_and(Value::is_array);
        self.jf.check = None;
        if has_takeoff {
            if crate::jobfile::apply_doc(&mut self.t, &doc).is_some() {
                self.imported_job();
            }
            rep.takeoff = true;
            rep.status = Status::Saved;
        } else {
            let eng = doc
                .get("engine")
                .cloned()
                .unwrap_or_else(|| json!({"items": []}));
            let std = self.setup.standards.data.clone();
            let map = import::map_engine_job(&eng, Some(&std));
            rep.unmapped = map.unmapped.clone();
            rep.keyed = map.keyed.clone();
            rep.mapped = map.items.len();
            rep.id_of = map.id_of.clone();
            if map.items.is_empty() {
                rep.status = Status::None;
                rep.kept = true;
                self.said(&format!("Nothing in \"{fname}\" could be put on the takeoff - your job was not changed."), true);
            } else {
                let avoid: Vec<String> = rep.asks.iter().map(|a| a.name.clone()).collect();
                import::apply_mapped(&mut self.t, &map, &doc, &avoid);
                self.imported_job();
                rep.status = Status::Checking;
                self.jf.check = Some(Check::new(&map));
            }
        }
        self.jf.report = Some(rep);
        self.open_again("IMPORT REPORT");
    }

    /// The takeoff replaced by an import: the job is no file yet, nothing is cut.
    fn imported_job(&mut self) {
        self.jf.name.clear();
        self.jf.saved_utc.clear();
        self.jf.saved_key = None;
        self.jf.last_auto = None;
        self.cut = Default::default();
        self.changed();
    }

    /// An answer to the questions of an import: YES sets each item to the construction the
    /// engine offered, NO leaves it exactly as it was (the classic `answerAsk`).
    pub fn answer_ask(&mut self, names: &[String], yes: bool) {
        let Some(rep) = self.jf.report.clone() else {
            return;
        };
        let mut answered: Vec<String> = Vec::new();
        let mut set: Vec<(String, &'static str)> = Vec::new();
        for nm in names {
            let Some(a) = rep.asks.iter().find(|a| &a.name == nm) else {
                continue;
            };
            if rep.answers.contains_key(nm) {
                continue;
            }
            if !yes {
                answered.push(nm.clone());
                continue;
            }
            let (ok, _) = rep.ask_action(a);
            if ok
                && let (Some(id), Some(con)) =
                    (rep.id_of.get(nm), import::rev_con(&s(&a.ask, "value")))
            {
                set.push((id.clone(), con));
                answered.push(nm.clone());
            }
        }
        if answered.is_empty() {
            return;
        }
        if yes {
            for it in &mut self.t.items {
                if let Some((_, con)) = set.iter().find(|(id, _)| *id == it.id) {
                    it.set("construction", con);
                }
            }
            self.cut = Default::default();
            self.changed();
            let label = rep
                .asks
                .iter()
                .find(|a| a.name == answered[0])
                .map(|a| s(&a.ask, "label").to_lowercase())
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| "the construction asked about".into());
            self.said(
                &format!(
                    "{} item{} set to {label}.",
                    answered.len(),
                    if answered.len() == 1 { "" } else { "s" }
                ),
                false,
            );
        }
        if let Some(r) = &mut self.jf.report {
            for nm in answered {
                r.answers.insert(nm, yes);
            }
        }
    }
}

// ------------------------------------------------------------------ the report's window

/// A row of the report: the title, the words, and a button when it has one.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub title: String,
    pub text: String,
    pub button: Option<(String, String, String)>,
}

/// A part of the report.
#[derive(Debug, Clone, Default)]
pub struct Section {
    pub title: String,
    pub count: usize,
    pub hint: String,
    pub rows: Vec<Row>,
    pub more: String,
    /// The bulk buttons: (YES words, NO words, the names they answer).
    pub bulk: Option<(String, String, Vec<String>)>,
}

/// An engine sentence without the item name it starts with and with a full stop.
fn bare(msg: &str, name: &str) -> String {
    let mut t = msg.trim().to_string();
    if !name.is_empty()
        && let Some(r) = t.strip_prefix(&format!("{name}: "))
    {
        t = r.to_string();
    }
    if !t.is_empty() && !t.ends_with(['.', '!', '?', ')', '"', '\'']) {
        t.push('.');
    }
    t
}

fn sentence(t: &str) -> String {
    let t = t.trim();
    if !t.is_empty() && !t.ends_with(['.', '!', '?']) {
        format!("{t}.")
    } else {
        t.to_string()
    }
}

/// A value as the report writes it (the classic `valText`).
fn val_text(v: &Value) -> String {
    match v {
        Value::Number(n) => n
            .as_f64()
            .map(|x| js_number_text((x * 1e6).round() / 1e6))
            .unwrap_or_default(),
        Value::String(t) => t.clone(),
        o => o.to_string(),
    }
}

impl ImportReport {
    /// The counts line by line: (words, the number, how it is toned: 0 plain, 1 bad, 2 ask).
    pub fn counts(&self, answers: &BTreeMap<String, bool>) -> Vec<(String, usize, u8)> {
        let mut c: Vec<(String, usize, u8)> = Vec::new();
        if self.takeoff {
            c.push(("items on the takeoff".into(), self.total, 0));
        } else {
            c.push(("items read".into(), self.total, 0));
            c.push(("on the takeoff, cut exactly the same".into(), self.exact, 0));
            c.push((
                "on the takeoff, same cut (names or defaults differ)".into(),
                self.same_cut,
                0,
            ));
            c.push((
                "on the takeoff, CUT DIFFERENTLY".into(),
                self.changed.len(),
                1,
            ));
            c.push((
                "not on the takeoff (no fitting posts them)".into(),
                self.unmapped.len(),
                1,
            ));
        }
        if !self.asks.is_empty() {
            c.push((
                "waiting for your answer (the table cannot cut them as asked)".into(),
                self.asks
                    .iter()
                    .filter(|a| !answers.contains_key(&a.name))
                    .count(),
                2,
            ));
        }
        if !self.engine_errors.is_empty() {
            c.push((
                if self.source == "table" {
                    "table rows NOT imported (see below)"
                } else {
                    "the engine cannot cut"
                }
                .into(),
                self.engine_errors.len(),
                1,
            ));
        }
        if !self.review.is_empty() {
            c.push(("to review".into(), self.review.len(), 0));
        }
        if !self.rejected.is_empty() {
            c.push((
                "not imported (rejected in the source)".into(),
                self.rejected.len(),
                1,
            ));
        }
        c
    }

    /// The report's sections (the classic `impVals`): the questions first, they wait for an
    /// answer. `items` are the takeoff's, to follow a question answered on the takeoff itself.
    pub fn sections(&self, items: &[Item]) -> (BTreeMap<String, bool>, Vec<Section>) {
        let mut answers = self.answers.clone();
        // answered on the takeoff itself (its own FACE LARGER THAN STOCK window)? the report
        // follows what is there
        for a in &self.asks {
            let Some(id) = self.id_of.get(&a.name) else {
                continue;
            };
            let Some(con) = import::rev_con(&s(&a.ask, "value")) else {
                continue;
            };
            if !answers.contains_key(&a.name)
                && s(&a.ask, "field") == "construction"
                && items
                    .iter()
                    .any(|x| &x.id == id && x.get("construction") == con)
            {
                answers.insert(a.name.clone(), true);
            }
        }
        let table = self.source == "table";
        let mut out: Vec<Section> = Vec::new();
        let cap = 200;
        let mut sec = |title: &str,
                       hint: &str,
                       rows: Vec<Row>,
                       bulk: Option<(String, String, Vec<String>)>| {
            if rows.is_empty() {
                return;
            }
            let count = rows.len();
            out.push(Section {
                title: title.into(),
                count,
                hint: hint.into(),
                more: if count > cap {
                    format!("... and {} more (COPY REPORT has them all)", count - cap)
                } else {
                    String::new()
                },
                rows: rows.into_iter().take(cap).collect(),
                bulk,
            });
        };
        let open: Vec<&AskRow> = self
            .asks
            .iter()
            .filter(|a| !answers.contains_key(&a.name) && self.ask_action(a).0)
            .collect();
        let ask_rows = self
            .asks
            .iter()
            .map(|a| {
                let (ok, label) = self.ask_action(a);
                let done = answers.get(&a.name);
                let text = match done {
                    Some(true) => format!("Answered: {} - set on the takeoff.", s(&a.ask, "label").to_lowercase()),
                    Some(false) => "Answered: left as it is. It is not cut (listed as NOT CUT when you generate) until its size or construction changes.".into(),
                    None => bare(&a.message, &a.name),
                };
                let what = [s(&a.ask, "label"), "this".into()].into_iter().find(|t| !t.is_empty()).unwrap_or_default().to_lowercase();
                Row {
                    title: a.name.clone(),
                    text,
                    button: (done.is_none() && ok).then(|| (format!("USE {label}"), format!("Use {what} for {}", a.name), a.name.clone())),
                }
            })
            .collect();
        let bulk = (!open.is_empty()).then(|| {
            let label = self.ask_action(open[0]).1;
            (
                if open.len() > 1 {
                    format!("USE {label} ON ALL {}", open.len())
                } else {
                    format!("USE {label}")
                },
                if open.len() > 1 {
                    format!("LEAVE ALL {} AS THEY ARE", open.len())
                } else {
                    "LEAVE IT AS IT IS".into()
                },
                open.iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
            )
        });
        sec(
            "QUESTIONS",
            if self.takeoff {
                "These items cannot be cut as they stand. The takeoff asks about each one when you select it; nothing is changed for you."
            } else {
                "The table cannot cut these as they were asked for. AlmostCAM does not change how a piece is built by itself - you answer."
            },
            ask_rows,
            bulk,
        );
        sec(
            "CUT DIFFERENTLY",
            "These are on the takeoff, but the engine says they cut a different piece than the original.",
            self.changed
                .iter()
                .map(|r| {
                    let add: Vec<String> = r
                        .added
                        .iter()
                        .map(|a| format!("{} {}", a.field, val_text(&a.now)))
                        .collect();
                    let lost: Vec<String> = r.lost.iter().map(Lost::text).collect();
                    let mut t = sentence(&r.why);
                    if !add.is_empty() {
                        t += &format!(
                            " The takeoff states {} (the original left it to the engine).",
                            add.join(", ")
                        );
                    }
                    if !lost.is_empty() {
                        t += &format!(" Not carried: {}.", lost.join("; "));
                    }
                    Row {
                        title: r.name.clone(),
                        text: t,
                        button: None,
                    }
                })
                .collect(),
            None,
        );
        sec(
            "NOT ON THE TAKEOFF",
            "Nothing was dropped silently: these items are listed here and are not in the job.",
            self.unmapped
                .iter()
                .map(|r| Row {
                    title: r.name.clone(),
                    text: format!(
                        "{}{}",
                        if r.typ.is_empty() {
                            String::new()
                        } else {
                            format!("[{}] ", r.typ)
                        },
                        sentence(&r.reason)
                    ),
                    button: None,
                })
                .collect(),
            None,
        );
        sec(
            if table {
                "ROWS NOT IMPORTED"
            } else {
                "THE ENGINE CANNOT CUT"
            },
            if table {
                "These rows are not on the takeoff. Fix them in the table and import again - COPY REPORT has this list as text."
            } else {
                "These stay on the takeoff, flagged red in the job table; they are listed as NOT CUT when you generate."
            },
            self.engine_errors
                .iter()
                .map(|r| Row {
                    title: r.name.clone(),
                    text: bare(&r.message, &r.name),
                    button: None,
                })
                .collect(),
            None,
        );
        sec(
            "TO REVIEW",
            "Kept in the job. The source asked for a person to look at them.",
            self.review
                .iter()
                .map(|r| Row {
                    title: r.0.clone(),
                    text: sentence(&r.1),
                    button: None,
                })
                .collect(),
            None,
        );
        sec(
            "NOT IMPORTED",
            "Left out on purpose - the source marked them rejected.",
            self.rejected
                .iter()
                .map(|r| Row {
                    title: r.0.clone(),
                    text: sentence(&r.1),
                    button: None,
                })
                .collect(),
            None,
        );
        let keyed: Vec<&Keyed> = if self.takeoff {
            Vec::new()
        } else {
            self.keyed
                .iter()
                .filter(|k| !self.changed.iter().any(|x| x.name == k.name))
                .collect()
        };
        sec(
            "KEPT AS THE TAKEOFF STATES THEM",
            "Same cut as the original; the keys differ (a spelling, a default, an end the takeoff words differently).",
            keyed
                .iter()
                .map(|r| {
                    let mut bits: Vec<String> = r.notes.clone();
                    bits.extend(r.lost.iter().map(Lost::text));
                    if !r.pass.is_empty() {
                        bits.push(format!("kept as engine parameters: {}", r.pass.join(", ")));
                    }
                    Row {
                        title: r.name.clone(),
                        text: sentence(&bits.join("; ")),
                        button: None,
                    }
                })
                .collect(),
            None,
        );
        (answers, out)
    }

    /// The line under the head: where the check stands.
    pub fn status_line(&self) -> String {
        match &self.status {
            Status::Checking => format!("Checking {} of {} items against the engine ...", self.checked, self.mapped),
            Status::Unchecked(why) => format!("The cut check could not finish ({why}) - the counts above are not confirmed."),
            Status::None => "Nothing in this file could be put on the takeoff - the job on the page was not changed.".into(),
            Status::Saved => "A saved job: its takeoff was put back exactly as it was.".into(),
            Status::Checked => String::new(),
        }
    }

    /// The notes under the sections.
    pub fn note_lines(&self) -> Vec<String> {
        let mut n: Vec<String> = Vec::new();
        if !self.not_cut_text.is_empty() {
            n.push(self.not_cut_text.clone());
        }
        n.extend(self.notes.iter().cloned());
        if !self.note.is_empty() {
            n.push(self.note.clone());
        }
        if let Some(r) = self.refined.first() {
            n.push(format!(
                "{} item{} needed a {} the original left to the engine; the engine was asked which one gives the same cut.",
                self.refined.len(),
                if self.refined.len() == 1 { "" } else { "s" },
                r.field.to_lowercase()
            ));
        }
        n
    }
}

impl Page {
    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        let Some(rep) = self.jf.report.clone() else {
            return;
        };
        let (answers, sections) = rep.sections(&self.t.items);
        let (mut copy, mut close) = (false, false);
        let mut answer: Option<(Vec<String>, bool)> = None;
        super::chrome::Win::new("IMPORT REPORT")
            .collapsible(false)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("{} \u{b7} {}", rep.fname, rep.source_words())).strong(),
                );
                let st = rep.status_line();
                if !st.is_empty() {
                    ui.label(st);
                }
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        for (label, n, tone) in rep.counts(&answers) {
                            ui.horizontal(|ui| {
                                let mut t = RichText::new(n.to_string()).strong();
                                if n > 0 && tone == 1 {
                                    t = t.color(ui.visuals().error_fg_color);
                                } else if n > 0 && tone == 2 {
                                    t = t.color(ui.visuals().warn_fg_color);
                                }
                                ui.label(t);
                                ui.label(label);
                            });
                        }
                        for sec in &sections {
                            ui.separator();
                            ui.label(
                                RichText::new(format!("{} ({})", sec.title, sec.count)).strong(),
                            );
                            ui.label(RichText::new(&sec.hint).small().weak());
                            if let Some((yes, no, names)) = &sec.bulk {
                                ui.horizontal(|ui| {
                                    if ui.button(RichText::new(yes).strong()).clicked() {
                                        answer = Some((names.clone(), true));
                                    }
                                    if ui.button(no).clicked() {
                                        answer = Some((names.clone(), false));
                                    }
                                });
                            }
                            for r in &sec.rows {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&r.title).strong());
                                    ui.label(&r.text);
                                    if let Some((btn, aria, name)) = &r.button
                                        && labelled_button(ui, btn, aria).clicked()
                                    {
                                        answer = Some((vec![name.clone()], true));
                                    }
                                });
                            }
                            if !sec.more.is_empty() {
                                ui.label(RichText::new(&sec.more).small().weak());
                            }
                        }
                        let notes = rep.note_lines();
                        if !notes.is_empty() {
                            ui.separator();
                            for n in notes {
                                ui.label(n);
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("COPY REPORT").clicked() {
                        copy = true;
                    }
                    if ui.button(RichText::new("CLOSE").strong()).clicked() {
                        close = true;
                    }
                });
            });
        if let Some((names, yes)) = answer {
            self.answer_ask(&names, yes);
        }
        if copy {
            let t = rep.text();
            ctx.copy_text(t.clone());
            self.jf.copied = Some(t);
            self.said("Import report copied", false);
        }
        if close {
            self.jf.report = None;
        }
    }
}

// ------------------------------------------------------------------ IMPORT A TAKEOFF TABLE

const TB_ROWS_SHOWN: usize = 300;
const UNITS: &[(&str, &str)] = &[
    ("in", "Inches"),
    ("mm", "Millimetres"),
    ("ftin", "Feet-inches"),
];
const HEADER: &[(&str, &str)] = &[
    ("auto", "Auto"),
    ("yes", "First row is a header"),
    ("no", "No header row"),
];

/// IMPORT A TAKEOFF TABLE's window: the table (pasted, or read from a file), how it is
/// read, and what the engine made of each row.
#[derive(Debug, Clone, Default)]
pub struct TableWin {
    /// Where a file is (a .csv, .tsv, .txt, .json or .xlsx file).
    pub path: String,
    pub text: String,
    /// A workbook, as the engine reads it (base64).
    pub xlsx: String,
    pub fname: String,
    pub sheet: String,
    /// `auto`, `yes` or `no`.
    pub header: String,
    pub units: String,
    /// The columns the user set: role -> the column, or none for "taken off".
    pub user_map: BTreeMap<String, Option<usize>>,
    pub res: Option<Value>,
    pub err: String,
    /// `all`, `problems` or `ok`.
    pub filter: String,
    /// The remembered columns were applied to this source.
    pub applied: bool,
    /// The text read, to know when the table is to be read again, and when the text last
    /// changed (the paste is read once it has been still a moment).
    read_key: String,
    changed_at: Option<f64>,
}

fn norm_header(h: &str) -> String {
    let mut out = String::new();
    let mut sep = true;
    for c in h.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            sep = false;
        } else if !sep {
            out.push(' ');
            sep = true;
        }
    }
    out.trim().to_string()
}

/// A file's bytes as text: UTF-8, else Windows-1252 (an Excel "CSV" is often ANSI).
fn decode_text(b: &[u8]) -> String {
    if let Ok(t) = std::str::from_utf8(b) {
        return t.to_string();
    }
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    b.iter()
        .map(|&x| {
            if (0x80..0xa0).contains(&x) {
                HIGH[usize::from(x - 0x80)]
            } else {
                char::from(x)
            }
        })
        .collect()
}

impl TableWin {
    pub fn new(units: &str) -> Self {
        Self {
            header: "auto".into(),
            units: if units.is_empty() {
                "in".into()
            } else {
                units.into()
            },
            filter: "all".into(),
            ..Self::default()
        }
    }

    fn counts(&self) -> (u64, u64, u64) {
        let c = self.res.as_ref().map(|r| &r["counts"]);
        let n = |k: &str| c.and_then(|c| c[k].as_u64()).unwrap_or(0);
        (n("OK"), n("ASK"), n("ERROR"))
    }

    /// The rows that become takeoff items: OK and ASK ones.
    pub fn importable(&self) -> Vec<&Value> {
        self.res
            .as_ref()
            .and_then(|r| r["rows"].as_array())
            .into_iter()
            .flatten()
            .filter(|r| r["item"].is_object() && matches!(r["status"].as_str(), Some("OK" | "ASK")))
            .collect()
    }

    /// The ERROR rows and the questions as text (COPY ERRORS).
    pub fn report_text(&self) -> String {
        let Some(res) = &self.res else {
            return String::new();
        };
        let (ok, ask, err) = self.counts();
        let mut l = vec![format!(
            "Takeoff table import{}: {ok} OK, {ask} ASK, {err} ERROR",
            if self.fname.is_empty() {
                String::new()
            } else {
                format!(" of {}", self.fname)
            }
        )];
        let rows = res["rows"].as_array().cloned().unwrap_or_default();
        l.extend(
            rows.iter()
                .filter(|r| r["status"] == "ERROR")
                .map(|r| format!("ERROR  {}", s(r, "message"))),
        );
        l.extend(
            rows.iter()
                .filter(|r| r["status"] == "ASK")
                .map(|r| format!("ASK    row {}: {}", r["n"], s(r, "message"))),
        );
        l.join("\n")
    }

    fn payload(&self) -> Map<String, Value> {
        let mut p = Map::new();
        p.insert("units".into(), json!(self.units));
        p.insert(
            "header".into(),
            match self.header.as_str() {
                "yes" => json!(true),
                "no" => json!(false),
                _ => json!("auto"),
            },
        );
        if self.xlsx.is_empty() {
            p.insert("text".into(), json!(self.text));
        } else {
            p.insert("xlsx_b64".into(), json!(self.xlsx));
            if !self.sheet.is_empty() {
                p.insert("sheet".into(), json!(self.sheet));
            }
        }
        if !self.user_map.is_empty() {
            p.insert(
                "mapping".into(),
                Value::Object(
                    self.user_map
                        .iter()
                        .map(|(k, v)| (k.clone(), json!(v)))
                        .collect(),
                ),
            );
        }
        p
    }

    fn key(&self) -> String {
        Value::Object(self.payload()).to_string()
    }
}

impl Page {
    /// The columns the user set before, by header (what the next sheet with the same
    /// headers is read with): (units, header -> role).
    fn remembered_columns(&self) -> (String, BTreeMap<String, String>) {
        let p = almostcam_labels::stores::prefs(&self.jobs_dir());
        let m = p.get("import_map");
        let units = m
            .and_then(|m| m["units"].as_str())
            .unwrap_or("in")
            .to_string();
        let by = m
            .and_then(|m| m["byHeader"].as_object())
            .map(|o| {
                o.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                    .collect()
            })
            .unwrap_or_default();
        (units, by)
    }

    fn remember_columns(&mut self, units: Option<&str>, header: Option<(&str, &str)>) {
        let (cur_units, mut by) = self.remembered_columns();
        if let Some((h, role)) = header {
            by.insert(h.to_string(), role.to_string());
        }
        let v = json!({"units": units.unwrap_or(&cur_units), "byHeader": by});
        let _ = almostcam_labels::stores::save_pref(&self.jobs_dir(), "import_map", &v);
    }

    /// IMPORT A TAKEOFF TABLE opened.
    pub fn table_open(&mut self) {
        let (units, _) = self.remembered_columns();
        self.jf.table = Some(TableWin::new(&units));
        self.open_again("IMPORT A TAKEOFF TABLE");
    }

    /// The table read by the engine and shown (the classic `tableAnalyze`).
    pub fn table_analyze(&mut self) {
        let Some(mut w) = self.jf.table.take() else {
            return;
        };
        for _ in 0..2 {
            if w.xlsx.is_empty() && w.text.trim().is_empty() {
                w.res = None;
                w.err.clear();
                break;
            }
            let payload = w.payload();
            match table_import::import_table(&payload, &self.setup.standards) {
                Ok(res) => {
                    w.err.clear();
                    if let Some(sh) = res["sheet"].as_str() {
                        w.sheet = sh.to_string();
                    }
                    // the first answer of a new source: the mapping this user set for these
                    // headers before is applied (one more read when it differs)
                    let mut again = false;
                    if !w.applied {
                        w.applied = true;
                        let (_, by) = self.remembered_columns();
                        let mut um: BTreeMap<String, Option<usize>> = BTreeMap::new();
                        for col in res["columns"].as_array().into_iter().flatten() {
                            let h = norm_header(&s(col, "header"));
                            let Some(role) = (!h.is_empty()).then(|| by.get(&h)).flatten() else {
                                continue;
                            };
                            let have = s(col, "role");
                            if *role == have {
                                continue;
                            }
                            again = true;
                            let idx = col["index"].as_u64().map(|i| i as usize);
                            if !role.is_empty() {
                                um.insert(role.clone(), idx);
                            } else if !have.is_empty() {
                                um.insert(have, None);
                            }
                        }
                        if again {
                            w.user_map = um;
                        }
                    }
                    w.read_key = w.key();
                    w.res = Some(res);
                    if again {
                        continue;
                    }
                }
                Err(ImportError::Source(m) | ImportError::Server(m)) => {
                    w.res = None;
                    w.err = if m.is_empty() {
                        "The table could not be read.".into()
                    } else {
                        m
                    };
                    w.read_key = w.key();
                }
            }
            break;
        }
        self.jf.table = Some(w);
    }

    /// A file chosen: a workbook or a text file, read, then shown.
    pub fn table_file(&mut self, path: &str) {
        let Some(w) = &mut self.jf.table else { return };
        let p = std::path::PathBuf::from(path.trim());
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lower = name.to_lowercase();
        if lower.ends_with(".xls") {
            w.err = "An old .xls workbook cannot be read - in Excel choose SAVE AS and pick .xlsx (or CSV), then choose that file.".into();
            return;
        }
        let Ok(bytes) = std::fs::read(&p) else {
            w.err = format!("The file \"{name}\" could not be read.");
            return;
        };
        w.sheet.clear();
        w.user_map.clear();
        w.applied = false;
        w.err.clear();
        w.fname = name;
        if lower.ends_with(".xlsx") {
            w.xlsx = b64(&bytes);
            w.text.clear();
        } else {
            w.text = decode_text(&bytes);
            w.xlsx.clear();
        }
        self.table_analyze();
    }

    /// The user sets what a column is ("" = not used; the classic `tableMap`).
    pub fn table_map(&mut self, col_index: usize, role: &str) {
        let Some(w) = &mut self.jf.table else { return };
        let Some(res) = &w.res else { return };
        let cols = res["columns"].as_array().cloned().unwrap_or_default();
        let Some(col) = cols.get(col_index) else {
            return;
        };
        let old = s(col, "role");
        // a role belongs to ONE column: whichever column had it loses it
        if !role.is_empty() {
            w.user_map.insert(role.to_string(), Some(col_index));
        }
        if !old.is_empty() && old != role {
            w.user_map.insert(old, None);
        }
        let h = norm_header(&s(col, "header"));
        if !h.is_empty() {
            self.remember_columns(None, Some((&h, role)));
        }
        self.table_analyze();
    }

    /// IMPORT: the OK and ASK rows become takeoff items the way a job file's items do, then
    /// the report (the classic `tableImport`).
    pub fn table_import(&mut self) {
        let Some(mut w) = self.jf.table.clone() else {
            return;
        };
        let rows: Vec<Value> = w.importable().into_iter().cloned().collect();
        if rows.is_empty() {
            return;
        }
        let eng = Value::Array(rows.iter().map(|r| r["item"].clone()).collect());
        let std = self.setup.standards.data.clone();
        let mut map = import::map_engine_job(&json!({"items": eng}), Some(&std));
        // the ids are the tags; a tag already on the takeoff gets (2), (3) ...
        let mut have: Vec<String> = self.t.items.iter().map(|i| i.id.clone()).collect();
        for it in &mut map.items {
            let base = it.id.clone();
            let (mut k, mut id) = (2, base.clone());
            while have.contains(&id) {
                id = format!("{base} ({k})");
                k += 1;
            }
            have.push(id.clone());
            it.id = id;
        }
        let mut left: Vec<Value> = rows.clone();
        let mut mapped: Vec<(Value, usize)> = Vec::new();
        let mut id_of: BTreeMap<String, String> = BTreeMap::new();
        for (j, it) in map.items.iter().enumerate() {
            let nm = map.pairs[j].name.clone();
            if let Some(q) = left.iter().position(|r| s(&r["item"], "name") == nm) {
                let row = left.remove(q);
                mapped.push((row, j));
                id_of.insert(nm, it.id.clone());
            }
        }
        if mapped.is_empty() {
            let why = map
                .unmapped
                .first()
                .map(|u| format!(" - {}", u.reason))
                .unwrap_or_default();
            w.err =
                format!("None of the rows could be put on the takeoff{why}. Nothing was imported.");
            self.jf.table = Some(w);
            return;
        }
        let pristine = self.t.items.len() == 1
            && self.t.items[0] == seed_item(&self.t.items[0].id)
            && !self.t.kept_ui.get("layout").is_some_and(|l| !l.is_null());
        let ask_ids: Vec<String> = mapped
            .iter()
            .filter(|(r, _)| r["status"] == "ASK")
            .map(|(_, j)| map.items[*j].id.clone())
            .collect();
        let keep: Vec<Item> = if pristine {
            Vec::new()
        } else {
            self.t.items.clone()
        };
        let new_items: Vec<Item> = mapped.iter().map(|(_, j)| map.items[*j].clone()).collect();
        let sel = new_items
            .iter()
            .find(|i| !ask_ids.contains(&i.id))
            .or(new_items.first())
            .map(|i| i.id.clone());
        let mut max_n = self.t.next_id.max(1);
        for it in keep.iter().chain(&new_items) {
            if let Some(n) = it
                .id
                .strip_prefix("A-")
                .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|d| d.parse::<u32>().ok())
            {
                max_n = max_n.max(n + 1);
            }
        }
        self.t.items = keep.into_iter().chain(new_items).collect();
        self.t.sel = sel;
        self.t.next_id = max_n;
        self.t.kept_ui.remove("layout");
        self.cut = Default::default();
        self.t.toast = None;
        self.t.item_errs.clear();
        self.t.server_err.clear();
        self.changed();
        let res = w.res.clone().unwrap_or(Value::Null);
        let all_rows = res["rows"].as_array().cloned().unwrap_or_default();
        let errs: Vec<&Value> = all_rows.iter().filter(|r| r["status"] == "ERROR").collect();
        let mut rep = ImportReport {
            fname: if w.fname.is_empty() {
                "pasted table".into()
            } else {
                w.fname.clone()
            },
            source: "table".into(),
            total: all_rows.len(),
            asks: mapped
                .iter()
                .filter(|(r, _)| r["status"] == "ASK")
                .map(|(r, j)| AskRow {
                    id: map.items[*j].id.clone(),
                    name: s(&r["item"], "name"),
                    index: r["n"].as_u64().unwrap_or(0) as usize,
                    typ: s(&r["item"], "type"),
                    message: s(r, "message"),
                    ask: r["ask"].clone(),
                })
                .collect(),
            id_of,
            engine_errors: errs
                .iter()
                .map(|r| {
                    let m = s(r, "message");
                    let m = m
                        .strip_prefix("row ")
                        .and_then(|t| t.split_once(", "))
                        .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
                        .map_or(m.clone(), |(_, t)| t.to_string());
                    ErrRow {
                        name: format!("row {}", r["n"]),
                        message: m,
                    }
                })
                .collect(),
            notes: if left.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "{} row(s) had no fitting on the takeoff to carry them and were not imported.",
                    left.len()
                )]
            },
            mapped: map.items.len(),
            unmapped: map.unmapped.clone(),
            keyed: map.keyed.clone(),
            status: Status::Checking,
            ..ImportReport::default()
        };
        rep.takeoff = false;
        let n = mapped.len();
        let bad = errs.len();
        self.jf.table = None;
        self.jf.report = Some(rep);
        self.open_again("IMPORT REPORT");
        self.jf.check = Some(Check::new(&map));
        self.said(
            &format!(
                "{n} item{} brought in from the table{}",
                if n == 1 { "" } else { "s" },
                if bad > 0 {
                    format!(
                        " - {bad} row{} not imported (listed in the report)",
                        if bad == 1 { "" } else { "s" }
                    )
                } else {
                    String::new()
                }
            ),
            false,
        );
    }

    pub(super) fn table_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.jf.table.clone() else {
            return;
        };
        // a paste is read once the text has been still a moment
        let now = ctx.input(|i| i.time);
        if w.xlsx.is_empty() && w.key() != w.read_key {
            match w.changed_at {
                None => {
                    w.changed_at = Some(now);
                    ctx.request_repaint_after(std::time::Duration::from_millis(400));
                }
                Some(t) if now - t >= 0.35 => {
                    w.changed_at = None;
                    self.jf.table = Some(w.clone());
                    self.table_analyze();
                    ctx.request_repaint();
                    return;
                }
                Some(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        #[derive(Default)]
        struct Acts {
            read_file: bool,
            choose: bool,
            units: Option<String>,
            header: Option<String>,
            sheet: Option<String>,
            map: Option<(usize, String)>,
            copy: bool,
            cancel: bool,
            go: bool,
        }
        let mut a = Acts::default();
        let native = self.native_pick;
        let (ok, ask, err) = w.counts();
        let importable = w.importable().len();
        super::chrome::Win::new("IMPORT A TAKEOFF TABLE").collapsible(false).default_width(760.0).show(ctx, |ui| {
            ui.label("Paste cells from a spreadsheet, or choose or type where a .csv, .tsv, .txt, .json or .xlsx file is. Each column is guessed from its header; change any of them.");
            ui.horizontal(|ui| {
                if let Some(v) = super::text(ui, "FILE", &w.path, "where the file is", 320.0) {
                    w.path = v;
                }
                a.choose = super::pickui::choose_button(ui, native, "a takeoff table");
                if ui.button("READ FILE").clicked() {
                    a.read_file = true;
                }
            });
            let r = ui.add(egui::TextEdit::multiline(&mut w.text).hint_text("or paste the table here").desired_rows(5).desired_width(f32::INFINITY));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "The table's text"));
            if r.changed() {
                w.xlsx.clear();
                w.fname.clear();
                w.sheet.clear();
                w.user_map.clear();
                w.applied = false;
                w.err.clear();
            }
            ui.horizontal(|ui| {
                let units: Vec<(String, String)> = UNITS.iter().map(|(v, t)| (v.to_string(), t.to_string())).collect();
                ui.label("UNITS");
                if let Some(v) = combo_aria(ui, "jd-tb-units", "UNITS", &w.units, &units, 120.0) {
                    a.units = Some(v);
                }
                let header: Vec<(String, String)> = HEADER.iter().map(|(v, t)| (v.to_string(), t.to_string())).collect();
                ui.label("HEADER ROW");
                if let Some(v) = combo_aria(ui, "jd-tb-header", "HEADER ROW", &w.header, &header, 170.0) {
                    a.header = Some(v);
                }
                let sheets: Vec<(String, String)> = w.res.as_ref().and_then(|r| r["sheets"].as_array()).into_iter().flatten().filter_map(Value::as_str).map(|x| (x.to_string(), x.to_string())).collect();
                if sheets.len() > 1 {
                    ui.label("SHEET");
                    if let Some(v) = combo_aria(ui, "jd-tb-sheet", "SHEET", &w.sheet, &sheets, 140.0) {
                        a.sheet = Some(v);
                    }
                }
            });
            if !w.err.is_empty() {
                ui.label(RichText::new(&w.err).color(ui.visuals().error_fg_color));
            }
            if let Some(res) = &w.res {
                let rows = res["rows"].as_array().cloned().unwrap_or_default();
                let cols = res["columns"].as_array().cloned().unwrap_or_default();
                let head = format!(
                    "{} \u{b7} {} row{}{} \u{b7} {} column{}",
                    if res["source"] == "xlsx" { format!("Workbook{}", if w.fname.is_empty() { String::new() } else { format!(" {}", w.fname) }) } else if w.fname.is_empty() { "Pasted text".into() } else { w.fname.clone() },
                    rows.len(),
                    if rows.len() == 1 { "" } else { "s" },
                    res["blank_rows"].as_u64().filter(|n| *n > 0).map(|n| format!(" ({n} blank skipped)")).unwrap_or_default(),
                    cols.len(),
                    if cols.len() == 1 { "" } else { "s" }
                );
                ui.label(RichText::new(head).strong());
                let roles: Vec<(String, String)> = std::iter::once((String::new(), "- not used -".to_string())).chain(res["roles"].as_array().into_iter().flatten().map(|r| (s(r, "role"), s(r, "label")))).collect();
                egui::CollapsingHeader::new("COLUMNS").default_open(true).show(ui, |ui| {
                    egui::Grid::new("jd-tb-cols").num_columns(4).striped(true).show(ui, |ui| {
                        for col in &cols {
                            let header = s(col, "header");
                            let letter = s(col, "letter");
                            let shown = if !header.is_empty() && !header.starts_with("Column ") { format!("{letter} \u{b7} {header}") } else { letter.clone() };
                            ui.label(shown);
                            let sample = rows.first().and_then(|r| r["cells"].get(col["index"].as_u64().unwrap_or(0) as usize)).and_then(Value::as_str).unwrap_or("").to_string();
                            ui.label(RichText::new(sample).small().weak());
                            let role = s(col, "role");
                            let aria = format!("What column {letter}{} holds", if header.is_empty() || header.starts_with("Column ") { String::new() } else { format!(" \"{header}\"") });
                            if let Some(v) = combo_aria(ui, &format!("jd-tb-col-{}", col["index"]), &aria, &role, &roles, 150.0) {
                                a.map = Some((col["index"].as_u64().unwrap_or(0) as usize, v));
                            }
                            let by = if res["mapped_by"][&role] == "user" { "set by you" } else if !role.is_empty() { "guessed" } else { "" };
                            ui.label(RichText::new(by).small().weak());
                            ui.end_row();
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(format!("OK {ok}"));
                    ui.label(RichText::new(format!("ASK {ask}")).color(ui.visuals().warn_fg_color));
                    ui.label(RichText::new(format!("ERROR {err}")).color(ui.visuals().error_fg_color));
                    let filters: Vec<(String, String)> = [("all", "All rows"), ("problems", "ASK and ERROR only"), ("ok", "OK only")].iter().map(|(v, t)| (v.to_string(), t.to_string())).collect();
                    if let Some(v) = combo_aria(ui, "jd-tb-filter", "SHOW", &w.filter, &filters, 170.0) {
                        w.filter = v;
                    }
                });
                let shown: Vec<&Value> = rows.iter().filter(|r| w.filter == "all" || (w.filter == "problems" && r["status"] != "OK") || (w.filter == "ok" && r["status"] == "OK")).collect();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for r in shown.iter().take(TB_ROWS_SHOWN) {
                        let status = s(r, "status");
                        let cells: Vec<String> = r["cells"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|c| !c.trim().is_empty()).map(str::to_string).collect();
                        let mut line = cells.join(" | ");
                        if line.chars().count() > 140 {
                            line = line.chars().take(137).collect::<String>() + "...";
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(s(r, "n")).small().weak());
                            let mut t = RichText::new(&status).strong();
                            if status == "ERROR" {
                                t = t.color(ui.visuals().error_fg_color);
                            } else if status == "ASK" {
                                t = t.color(ui.visuals().warn_fg_color);
                            }
                            ui.label(t);
                            ui.label(line);
                        });
                        let msg = s(r, "message");
                        let what = if r["item"].is_object() {
                            let label = r["fitting"].get("label").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| s(&r["item"], "type"));
                            let q = r["item"]["qty"].as_f64().unwrap_or(1.0);
                            format!("{label}{} \u{2014} ", if q > 1.0 { format!(" (qty {})", js_number_text(q)) } else { String::new() })
                        } else {
                            String::new()
                        };
                        if !msg.is_empty() || !what.is_empty() {
                            ui.label(RichText::new(format!("    {what}{msg}")).small());
                        }
                        let dec: Vec<&str> = r["decisions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                        if !dec.is_empty() {
                            ui.label(RichText::new(format!("    {}", dec.join(" \u{b7} "))).small().weak());
                        }
                    }
                    if shown.len() > TB_ROWS_SHOWN {
                        ui.label(RichText::new(format!("... and {} more rows (COPY ERRORS has every problem row)", shown.len() - TB_ROWS_SHOWN)).small().weak());
                    }
                });
            }
            ui.horizontal(|ui| {
                if w.res.is_some() && ask + err > 0 && ui.button("COPY ERRORS").clicked() {
                    a.copy = true;
                }
                if ui.button("CANCEL").clicked() {
                    a.cancel = true;
                }
                let label = if importable > 0 { format!("IMPORT {importable} {}", if importable == 1 { "ROW" } else { "ROWS" }) } else { "NOTHING TO IMPORT".into() };
                if ui.add_enabled(importable > 0, egui::Button::new(RichText::new(label).strong())).clicked() {
                    a.go = true;
                }
            });
        });
        self.jf.table = Some(w);
        if let Some(v) = a.units {
            self.remember_columns(Some(&v), None);
            if let Some(w) = &mut self.jf.table {
                w.units = v;
            }
            self.table_analyze();
        }
        if let Some(v) = a.header {
            if let Some(w) = &mut self.jf.table {
                w.header = v;
                w.user_map.clear();
                w.applied = false;
            }
            self.table_analyze();
        }
        if let Some(v) = a.sheet {
            if let Some(w) = &mut self.jf.table {
                w.sheet = v;
                w.user_map.clear();
                w.applied = false;
            }
            self.table_analyze();
        }
        if let Some((i, role)) = a.map {
            self.table_map(i, &role);
        }
        if a.choose {
            self.ask_pick(crate::pick::PickFor::Table);
        }
        if a.read_file {
            let p = self
                .jf
                .table
                .as_ref()
                .map(|w| w.path.clone())
                .unwrap_or_default();
            self.table_file(&p);
        }
        if a.copy {
            let t = self
                .jf
                .table
                .as_ref()
                .map(TableWin::report_text)
                .unwrap_or_default();
            ctx.copy_text(t.clone());
            self.jf.copied = Some(t);
            self.said("The ERROR rows were copied", false);
        }
        if a.cancel {
            self.jf.table = None;
        } else if a.go {
            self.table_import();
        }
    }
}
