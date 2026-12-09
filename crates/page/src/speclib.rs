//! The SPECIFICATIONS and CONNECTOR & SEAM LIBRARY cards' draft (the classic page's
//! `speclib.js`): the four blocks of the standards they edit (`ends`, `seams`, `specs`,
//! `fitting_standards`) are kept as a draft beside what the file holds; the tab's one
//! SAVE & LOCK writes the entries that differ, CANCEL puts the draft back. Nothing here holds
//! a shop number: every value shown is the file's, every drawing the engine's or the design's.

use crate::standards::{get, inch_strict, js_string, num_value, set_path, show};
use crate::units::{frac, js_parse_float};
use almostcam_engine::Standards;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The blocks the cards edit.
pub const BLOCKS: [&str; 4] = ["ends", "seams", "specs", "fitting_standards"];
/// What a field left on Auto reads.
pub const AUTO: &str = "Auto (spec)";
/// The words that tell a locked card to be unlocked.
const UNLOCK_FIRST: &str = "Unlock editing first - UNLOCK EDITING at the top of this tab.";
/// The fields a fitting standard can set.
pub const FSTD_FIELDS: [&str; 6] = ["gauge", "seam", "end_a", "end_b", "construction", "material"];
/// The duct styles a row can name: (key, words).
pub const STYLES: [(&str, &str); 5] = [("one_piece", "1-piece wrap"), ("two_L", "L (two pieces)"), ("U", "U + flat panel"), ("four_panel", "4 pieces"), ("pinwheel", "Pinwheel")];

type Blocks = Map<String, Value>;

fn blocks(d: &Value) -> Blocks {
    BLOCKS
        .iter()
        .map(|b| {
            let v = d.get(*b).filter(|v| v.is_object()).cloned().unwrap_or_else(|| Value::Object(Map::new()));
            ((*b).to_string(), v)
        })
        .collect()
}

/// Two stored values are the same when they hold the same numbers and words (`12` and
/// `12.0` are one).
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// A change the draft holds: the block, the entry, its name and what happened to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub grp: &'static str,
    pub key: String,
    pub label: String,
    pub kind: &'static str,
}

fn gword(g: &str) -> &'static str {
    match g {
        "ends" => "connector",
        "seams" => "seam",
        "specs" => "spec",
        _ => "fitting standard",
    }
}

/// The spec tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tbl {
    Rect,
    Round,
    Oval,
    Styles,
    Fstd,
}

impl Tbl {
    pub const ALL: [(Tbl, &'static str); 5] = [(Tbl::Rect, "RECTANGULAR"), (Tbl::Round, "ROUND"), (Tbl::Oval, "FLAT OVAL"), (Tbl::Styles, "DUCT STYLES"), (Tbl::Fstd, "FITTING STANDARDS")];

    fn key(self) -> &'static str {
        match self {
            Tbl::Rect => "rect",
            Tbl::Round => "round",
            Tbl::Oval => "oval",
            Tbl::Styles => "styles",
            Tbl::Fstd => "fstd",
        }
    }
}

/// The library's two groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibGroup {
    Ends,
    Seams,
}

impl LibGroup {
    pub const ALL: [(LibGroup, &'static str); 2] = [(LibGroup::Ends, "CONNECTORS"), (LibGroup::Seams, "SEAMS")];

    fn key(self) -> &'static str {
        if self == LibGroup::Ends { "ends" } else { "seams" }
    }
}

/// The corner kinds the designer draws.
pub const KINDS: [(&str, &str); 3] = [("female", "FEMALE (POCKET)"), ("male", "MALE (TAB)"), ("plain", "PLAIN END")];

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FKind {
    /// A number (inches, degrees, dollars): blank = none.
    Num,
    /// A whole number.
    Int,
    /// A number that may be below zero.
    Signed,
    Text,
    /// Yes or no.
    Bool,
    /// One of a list (blank = none).
    Opt,
}

/// A typed value that is not (yet) a number.
#[derive(Debug, Clone, PartialEq)]
pub struct TextState {
    pub raw: String,
    pub bad: bool,
    pub label: String,
}

/// One editable value as a card shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldView {
    pub path: Vec<String>,
    pub kind: FKind,
    pub label: String,
    pub shown: String,
    pub bad: bool,
    pub unit: String,
    pub opts: Vec<(String, String)>,
}

/// One row of a spec table: its position, its cells and the words of its basis.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub i: usize,
    pub cells: Vec<FieldView>,
    pub basis: String,
}

/// One fitting standard row.
#[derive(Debug, Clone, PartialEq)]
pub struct FstdView {
    pub ftype: String,
    pub type_opts: Vec<String>,
    pub field: String,
    pub val: FieldView,
}

/// The SPECIFICATIONS card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpecView {
    pub opts: Vec<(String, String)>,
    pub key: String,
    pub has: bool,
    pub flag: &'static str,
    pub is_default: bool,
    pub default_text: &'static str,
    pub head: Vec<FieldView>,
    pub sels: Vec<FieldView>,
    pub source: String,
    pub note: String,
    pub counts: String,
    pub row_add_text: &'static str,
    pub rows: Vec<RowView>,
    pub fstd: Vec<FstdView>,
}

/// The CONNECTOR & SEAM LIBRARY card (without the designer).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibView {
    pub opts: Vec<(String, String)>,
    pub key: String,
    pub has: bool,
    pub flag: &'static str,
    pub kind_text: &'static str,
    pub hide_text: &'static str,
    pub fields: Vec<FieldView>,
    pub acc: Vec<RowView>,
}

/// One drawn line of the designer, in inches.
pub type Pts = Vec<(f64, f64)>;

/// The ruler's tick words along the corner drawing: a whole inch each, from 0 to the last
/// inch inside the drawing (the classic's `for (t = 0; t <= Math.floor(maxX); t++)`).
pub fn ruler(max_x: f64) -> Vec<String> {
    (0..=(max_x.floor() as i64)).map(|t| format!("{t}\"")).collect()
}

/// The CORNER NOTCH DESIGNER as drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesignView {
    pub drawn: bool,
    pub mode: &'static str,
    pub strip: String,
    pub err: String,
    pub seam_on: bool,
    pub cut: Option<FieldView>,
    pub seam: Vec<RowView>,
    pub lines: Vec<RowView>,
    pub seam_full: bool,
    pub lines_full: bool,
    pub coded: Pts,
    pub drawn_pts: Pts,
    pub s_w: f64,
    pub allow: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub legend: String,
    pub aria: String,
}

/// A question window: its title, lines, the one text field and the buttons (id, words).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub title: String,
    pub body: Vec<String>,
    pub input: Option<(String, String)>,
    pub buttons: Vec<(&'static str, &'static str, bool)>,
    pub cancel_id: &'static str,
    then: Then,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    SpecAdd(bool),
    SpecRename,
    SpecDelete,
    LibAdd(bool),
    LibRename,
    LibDelete,
}

fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => js_parse_float(s).filter(|f| f.is_finite()).unwrap_or(0.0),
        _ => 0.0,
    }
}

fn keys_of(o: Option<&Value>) -> Vec<String> {
    o.and_then(Value::as_object).map(|m| m.iter().filter(|(k, v)| !k.starts_with('_') && v.is_object()).map(|(k, _)| k.clone()).collect()).unwrap_or_default()
}

/// A name for a new entry: `user_` and the name's letters and digits, made unique.
pub fn slug(name: &str, have: &[String]) -> String {
    let mut s = String::new();
    let mut gap = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if gap && !s.is_empty() {
                s.push('_');
            }
            gap = false;
            s.push(c);
        } else {
            gap = true;
        }
    }
    let b = format!("user_{}", if s.is_empty() { "new" } else { &s });
    let (mut k, mut n) = (b.clone(), 2);
    while have.contains(&k) {
        k = format!("{b}_{n}");
        n += 1;
    }
    k
}

fn sort_names(v: &mut [(String, String)]) {
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.1.cmp(&b.1)));
}

fn word_of(e: Option<&Value>, key: &str) -> String {
    e.and_then(|o| o.get("label")).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(key).to_string()
}

/// A corner design's outline (`chain_from_design`): the points from the edge of the metal,
/// over the seam strip `s` wide, down to the edge.
pub fn chain(d: &Value, s: f64) -> Pts {
    let e = num(d.get("cut_depth")).max(0.0);
    let mut pts: Pts = Vec::new();
    if s > 0.0 {
        let mut runs: Vec<(f64, f64)> = Vec::new();
        let mut used = 0.0;
        for q in d.get("seam").and_then(Value::as_array).into_iter().flatten().take(4) {
            let pc = num(q.get("pct")).max(0.0).min(100.0 - used);
            if pc <= 0.0 {
                continue;
            }
            used += pc;
            let dx = s * pc / 100.0;
            runs.push((dx, dx * (num(q.get("angle")) * std::f64::consts::PI / 180.0).tan()));
        }
        if used < 100.0 - 1e-9 {
            runs.push((s * (100.0 - used) / 100.0, 0.0));
        }
        let mut y = e;
        for r in &runs {
            y += r.1;
        }
        let mut x = 0.0;
        pts.push((0.0, y));
        for r in &runs {
            x += r.0;
            y -= r.1;
            pts.push((x, y));
        }
        if let Some(l) = pts.last_mut() {
            *l = (s, e);
        }
    } else {
        pts.push((0.0, e));
    }
    let (mut cx, mut cy) = pts.last().copied().unwrap_or((0.0, 0.0));
    for ln in d.get("lines").and_then(Value::as_array).into_iter().flatten().take(8) {
        if cy <= 1e-12 {
            continue;
        }
        let a = num(ln.get("angle")) * std::f64::consts::PI / 180.0;
        let (ux, uy) = (a.sin(), -a.cos());
        let mut len = num(ln.get("length"));
        if len <= 0.0 {
            if uy >= -1e-12 {
                continue;
            }
            len = cy / -uy;
        }
        let (mut nx, mut ny) = (cx + ux * len, cy + uy * len);
        if ny < 0.0 {
            let t = cy / (cy - ny);
            nx = cx + (nx - cx) * t;
            ny = 0.0;
        }
        cx = nx;
        cy = ny;
        pts.push((cx, cy));
    }
    if cy > 1e-12 {
        pts.push((cx, 0.0));
    }
    pts
}

/// The draft of the library and spec cards.
#[derive(Debug, Clone)]
pub struct Draft {
    base: Blocks,
    draft: Blocks,
    /// The file's materials (the spec's material list).
    materials: Value,
    /// Typed values that have not been read as numbers (or are being typed), by field.
    text: BTreeMap<String, TextState>,
    discard: Option<(Blocks, BTreeMap<String, TextState>)>,
    pub spec_key: String,
    pub tbl: Tbl,
    pub lib_group: LibGroup,
    pub lib_key: String,
    pub kind: &'static str,
    /// The question window that is open.
    pub ask: Option<Ask>,
    /// The engine's drawing of the corner for the entry as it stands: what it was asked for
    /// and what it answered.
    notch: Option<(String, Result<Value, String>)>,
}

impl Draft {
    pub fn load(d: &Value) -> Self {
        let mut s = Self {
            base: blocks(d),
            draft: blocks(d),
            materials: d.get("materials").cloned().unwrap_or(Value::Null),
            text: BTreeMap::new(),
            discard: None,
            spec_key: String::new(),
            tbl: Tbl::Rect,
            lib_group: LibGroup::Ends,
            lib_key: String::new(),
            kind: "female",
            ask: None,
            notch: None,
        };
        s.reselect();
        s
    }

    /// After a load: the spec and the entry shown are the ones that are still there, else the
    /// default spec and the slip & drive connector.
    fn reselect(&mut self) {
        let specs = keys_of(self.draft.get("specs"));
        let ends = keys_of(self.draft.get("ends"));
        if !specs.contains(&self.spec_key) {
            self.spec_key = self.draft["specs"].get("_default").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).or_else(|| specs.first().cloned()).unwrap_or_default();
        }
        let have = keys_of(self.draft.get(self.lib_group.key()));
        if !have.contains(&self.lib_key) {
            self.lib_key = if ends.iter().any(|k| k == "s_and_drive") { "s_and_drive".into() } else { ends.first().cloned().unwrap_or_default() };
        }
    }

    // ------------------------------------------------------------ the draft
    fn blk_mut(&mut self, g: &str) -> &mut Map<String, Value> {
        let v = self.draft.entry(g.to_string()).or_insert_with(|| Value::Object(Map::new()));
        if !v.is_object() {
            *v = Value::Object(Map::new());
        }
        match v {
            Value::Object(o) => o,
            _ => unreachable!("a block is a set of values"),
        }
    }

    fn draft_value(&self) -> Value {
        Value::Object(self.draft.clone())
    }

    fn path_get(&self, p: &[String]) -> Option<Value> {
        get(&self.draft_value(), p).cloned()
    }

    /// Set (or, with `None`, remove) a value of the draft at a path.
    fn path_put(&mut self, p: &[String], v: Option<Value>) {
        let mut root = self.draft_value();
        match v {
            Some(v) => set_path(&mut root, p, v),
            None => del_path(&mut root, p),
        }
        if let Value::Object(o) = root {
            self.draft = o;
        }
    }

    /// The changes the draft holds, one per entry.
    pub fn changes(&self) -> Vec<Change> {
        let mut out = Vec::new();
        for g in BLOCKS {
            let (dg, bg) = (self.draft[g].as_object(), self.base[g].as_object());
            let mut all: Vec<&String> = Vec::new();
            for o in [dg, bg].into_iter().flatten() {
                for k in o.keys() {
                    if !all.contains(&k) {
                        all.push(k);
                    }
                }
            }
            for k in all {
                let (a, b) = (dg.and_then(|o| o.get(k)), bg.and_then(|o| o.get(k)));
                let equal = match (a, b) {
                    (Some(x), Some(y)) => same(x, y),
                    (None, None) => true,
                    _ => false,
                };
                if equal {
                    continue;
                }
                let ent = a.or(b);
                let label = ent.and_then(Value::as_object).map_or(k.clone(), |o| o.get("label").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(k).to_string());
                let kind = if a.is_none() { "deleted" } else if b.is_none() { "added" } else { "changed" };
                out.push(Change { grp: g, key: k.clone(), label, kind });
            }
        }
        out
    }

    /// What the leave question and the unsaved count add: one line per change.
    pub fn dirty_rows(&self) -> Vec<String> {
        self.changes().iter().map(|c| format!("{} {} ({})", gword(c.grp), c.label, c.kind)).collect()
    }

    /// Typed values that do not read as numbers: nothing is saved while any is left.
    pub fn invalid(&self) -> Vec<String> {
        self.text.values().filter(|t| t.bad).map(|t| t.label.clone()).collect()
    }

    /// Write the draft's changed entries into the file to save; the words for each.
    pub fn merge(&self, d: &mut Value) -> Vec<String> {
        let ch = self.changes();
        for c in &ch {
            if !d.get(c.grp).is_some_and(Value::is_object) {
                d[c.grp] = Value::Object(Map::new());
            }
            let Some(o) = d[c.grp].as_object_mut() else { continue };
            if c.kind == "deleted" {
                o.shift_remove(&c.key);
            } else if let Some(v) = self.draft[c.grp].get(&c.key) {
                o.insert(c.key.clone(), v.clone());
            }
        }
        ch.iter().map(|c| format!("{} {} {}", gword(c.grp), c.label, c.kind)).collect()
    }

    /// The file was written: the draft and its base are what it holds.
    pub fn saved(&mut self, d: &Value) {
        self.base = blocks(d);
        self.draft = blocks(d);
        self.materials = d.get("materials").cloned().unwrap_or(Value::Null);
        self.text.clear();
        self.reselect();
    }

    /// CANCEL: the draft back to what the file holds (UNDO brings it back).
    pub fn reset(&mut self) {
        self.discard = Some((self.draft.clone(), self.text.clone()));
        self.draft = self.base.clone();
        self.text.clear();
    }

    pub fn undo_reset(&mut self) {
        if let Some((d, t)) = self.discard.take() {
            self.draft = d;
            self.text = t;
        }
    }

    // ------------------------------------------------------------ editing a value
    /// The id a field has (also its key among the typed values).
    pub fn fid(p: &[String]) -> String {
        let j: String = p.join("-").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        format!("jd-sl-{j}")
    }

    /// A value typed in a field (what `on` does in the classic).
    pub fn edit(&mut self, p: &[String], kind: FKind, label: &str, raw: &str) {
        let id = Self::fid(p);
        match kind {
            FKind::Num | FKind::Int | FKind::Signed => {
                let s = raw.trim();
                if s.is_empty() {
                    self.text.remove(&id);
                    self.path_put(p, None);
                    return;
                }
                let n = inch_strict(s);
                let bad = match n {
                    None => true,
                    Some(n) => (kind != FKind::Signed && n < 0.0) || (kind == FKind::Int && n != n.round()),
                };
                let label = if label.is_empty() { p.join(".") } else { label.to_string() };
                self.text.insert(id, TextState { raw: s.to_string(), bad, label });
                if let (false, Some(n)) = (bad, n) {
                    self.path_put(p, Some(num_value(n)));
                }
            }
            FKind::Bool => self.path_put(p, Some(Value::Bool(raw == "yes"))),
            FKind::Opt => self.path_put(p, if raw.is_empty() { None } else { Some(Value::String(raw.to_string())) }),
            FKind::Text => self.path_put(p, Some(Value::String(raw.to_string()))),
        }
    }

    /// A field that was left: a number that read stops showing what was typed.
    pub fn blur(&mut self, p: &[String]) {
        let id = Self::fid(p);
        if self.text.get(&id).is_some_and(|t| !t.bad) {
            self.text.remove(&id);
        }
    }

    fn field(&self, p: Vec<String>, kind: FKind, label: &str, opts: Vec<(String, String)>) -> FieldView {
        let id = Self::fid(&p);
        let t = self.text.get(&id);
        let shown = t.map_or_else(|| show(self.path_get(&p).as_ref()), |t| t.raw.clone());
        FieldView { bad: t.is_some_and(|t| t.bad), shown, label: label.to_string(), kind, unit: String::new(), opts, path: p }
    }

    // ------------------------------------------------------------ SPECIFICATIONS
    fn spec(&self) -> Option<&Value> {
        self.draft["specs"].get(&self.spec_key).filter(|v| v.is_object())
    }

    fn end_opts(&self, blank: bool) -> Vec<(String, String)> {
        let mut o: Vec<(String, String)> = Vec::new();
        if blank {
            o.push((String::new(), "(none)".into()));
        }
        let e = &self.draft["ends"];
        for k in keys_of(Some(e)) {
            if !crate::standards::js_truthy(e[&k].get("hidden")) {
                o.push((k.clone(), word_of(Some(&e[&k]), &k)));
            }
        }
        o
    }

    fn seam_opts(&self, blank: bool) -> Vec<(String, String)> {
        let mut o: Vec<(String, String)> = Vec::new();
        if blank {
            o.push((String::new(), "(none)".into()));
        }
        let e = &self.draft["seams"];
        for k in keys_of(Some(e)) {
            if !crate::standards::js_truthy(e[&k].get("hidden")) && e[&k].get("joins").and_then(Value::as_str) != Some("face") {
                o.push((k.clone(), word_of(Some(&e[&k]), &k)));
            }
        }
        o
    }

    fn mat_opts(&self) -> Vec<(String, String)> {
        keys_of(Some(&self.materials)).into_iter().map(|k| (k.clone(), word_of(self.materials.get(&k), &k))).collect()
    }

    fn say(&self, locked: bool) -> Result<(), String> {
        if locked { Err(UNLOCK_FIRST.into()) } else { Ok(()) }
    }

    /// ADD / CLONE: asks for the new spec's name.
    pub fn spec_add(&mut self, locked: bool, clone: bool) -> Result<(), String> {
        self.say(locked)?;
        let src = if clone { self.spec().cloned() } else { None };
        self.ask = Some(Ask {
            title: if clone { "CLONE THIS SPEC" } else { "ADD A SPEC" }.into(),
            body: vec![if clone { "The copy keeps every row; give it its own name." } else { "A new spec starts with this spec\u{2019}s duct styles and no size rows - add the rows your shop builds to." }.into()],
            input: Some(("NAME".into(), src.as_ref().map(|s| format!("{} (copy)", s.get("label").and_then(Value::as_str).unwrap_or(""))).unwrap_or_default())),
            buttons: vec![("no", "CANCEL", false), ("ok", if clone { "CLONE" } else { "ADD" }, true)],
            cancel_id: "no",
            then: Then::SpecAdd(clone),
        });
        Ok(())
    }

    pub fn spec_rename(&mut self, locked: bool) -> Result<(), String> {
        let Some(sp) = self.spec().cloned() else { return Ok(()) };
        self.say(locked)?;
        self.ask = Some(Ask {
            title: "RENAME THIS SPEC".into(),
            body: vec!["The takeoff lists the spec by this name.".into()],
            input: Some(("NAME".into(), sp.get("label").and_then(Value::as_str).unwrap_or("").into())),
            buttons: vec![("no", "CANCEL", false), ("ok", "RENAME", true)],
            cancel_id: "no",
            then: Then::SpecRename,
        });
        Ok(())
    }

    pub fn spec_delete(&mut self, locked: bool) -> Result<(), String> {
        let Some(sp) = self.spec().cloned() else { return Ok(()) };
        self.say(locked)?;
        let name = word_of(Some(&sp), &self.spec_key);
        if self.draft["specs"].get("_default").and_then(Value::as_str) == Some(self.spec_key.as_str()) {
            return Err(format!("{name} is the default spec - make another spec the default first."));
        }
        self.ask = Some(Ask {
            title: "DELETE THIS SPEC?".into(),
            body: vec![format!("Items and jobs that name {name} will be refused until they pick another spec. SAVE & LOCK makes it final; CANCEL brings it back.")],
            input: None,
            buttons: vec![("no", "KEEP IT", false), ("yes", "DELETE", true)],
            cancel_id: "no",
            then: Then::SpecDelete,
        });
        Ok(())
    }

    /// MAKE DEFAULT.
    pub fn spec_default(&mut self, locked: bool) -> Result<(), String> {
        self.say(locked)?;
        let k = self.spec_key.clone();
        self.blk_mut("specs").insert("_default".into(), Value::String(k));
        Ok(())
    }

    /// + ROW (or + FITTING STANDARD).
    pub fn row_add(&mut self, locked: bool) -> Result<(), String> {
        self.say(locked)?;
        if self.tbl == Tbl::Fstd {
            let free = {
                let f = self.draft["fitting_standards"].get("straight_rect").and_then(Value::as_object);
                FSTD_FIELDS.iter().find(|x| !f.is_some_and(|f| f.contains_key(**x))).copied()
            };
            let Some(f) = free else {
                return Err("Straight duct already has every field - change its type to add another fitting.".into());
            };
            self.path_put(&["fitting_standards".into(), "straight_rect".into(), f.into()], Some(Value::String(String::new())));
            return Ok(());
        }
        let Some(sp) = self.spec().cloned() else { return Ok(()) };
        let key = self.tbl.key();
        let last = sp.get(key).and_then(Value::as_array).and_then(|a| a.last()).cloned();
        let row = match self.tbl {
            Tbl::Styles => json!({"max_perimeter": last.as_ref().map_or(64.0, |l| num(l.get("max_perimeter")) + 24.0), "unlined": "two_L", "lined": "two_L"}),
            Tbl::Rect => {
                let mut r = Map::new();
                r.insert("max".into(), json!(last.as_ref().map_or(12.0, |l| num(l.get("max")) + 6.0)));
                r.insert("gauge".into(), last.as_ref().and_then(|l| l.get("gauge").cloned()).unwrap_or_else(|| json!("24")));
                r.insert("unreinf".into(), json!(""));
                r.insert("joint".into(), last.as_ref().and_then(|l| l.get("joint").cloned()).unwrap_or_else(|| json!("s_and_drive")));
                r.insert("joint_reinf".into(), json!({"class": "", "angle": "", "rod_sep": 0}));
                r.insert("inter".into(), json!({"class": "", "angle": "", "rod_sep": 0, "spacing": 0}));
                r.insert("basis".into(), json!("shop"));
                Value::Object(r)
            }
            _ => {
                let mut r = Map::new();
                r.insert("max".into(), json!(last.as_ref().map_or(12.0, |l| num(l.get("max")) + 6.0)));
                r.insert("gauge".into(), last.as_ref().and_then(|l| l.get("gauge").cloned()).unwrap_or_else(|| json!("24")));
                r.insert("basis".into(), json!("shop"));
                Value::Object(r)
            }
        };
        let k = self.spec_key.clone();
        if let Some(s) = self.blk_mut("specs").get_mut(&k).and_then(Value::as_object_mut) {
            let rows = s.entry(key).or_insert_with(|| Value::Array(Vec::new()));
            if !rows.is_array() {
                *rows = Value::Array(Vec::new());
            }
            if let Value::Array(a) = rows {
                a.push(row);
            }
        }
        Ok(())
    }

    /// A row's delete button.
    pub fn row_del(&mut self, locked: bool, i: usize) {
        if locked {
            return;
        }
        let (k, key) = (self.spec_key.clone(), self.tbl.key());
        if let Some(a) = self.blk_mut("specs").get_mut(&k).and_then(|s| s.get_mut(key)).and_then(Value::as_array_mut)
            && i < a.len()
        {
            a.remove(i);
        }
    }

    /// The spec in the pick list order: by the size of the pressure, then the key.
    fn spec_order(&self) -> Vec<String> {
        let mut keys = keys_of(self.draft.get("specs"));
        let sp = &self.draft["specs"];
        keys.sort_by(|a, b| {
            let (pa, pb) = (num(sp[a].get("pressure")), num(sp[b].get("pressure")));
            pa.abs().partial_cmp(&pb.abs()).unwrap_or(std::cmp::Ordering::Equal).then(pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)))
        });
        keys
    }

    /// What the SPECIFICATIONS card shows.
    pub fn spec_view(&self) -> SpecView {
        let def = self.draft["specs"].get("_default").and_then(Value::as_str).map(String::from);
        let mut v = SpecView {
            opts: self.spec_order().into_iter().map(|k| (k.clone(), format!("{}{}", word_of(self.draft["specs"].get(&k), &k), if def.as_deref() == Some(k.as_str()) { " \u{2014} default" } else { "" }))).collect(),
            key: self.spec_key.clone(),
            has: self.spec().is_some(),
            is_default: def.as_deref() == Some(self.spec_key.as_str()),
            default_text: if def.as_deref() == Some(self.spec_key.as_str()) { "DEFAULT SPEC" } else { "MAKE DEFAULT" },
            row_add_text: if self.tbl == Tbl::Fstd { "+ FITTING STANDARD" } else { "+ ROW" },
            ..SpecView::default()
        };
        v.fstd = self.fstd_rows();
        let Some(sp) = self.spec().cloned() else { return v };
        let p = ["specs".to_string(), self.spec_key.clone()];
        let at = |more: &[&str]| -> Vec<String> { p.iter().cloned().chain(more.iter().map(|s| s.to_string())).collect() };
        v.flag = if crate::standards::js_truthy(sp.get("verify")) { "VERIFY" } else { "" };
        let mut head = vec![
            self.field(at(&["pressure"]), FKind::Signed, "Pressure class (in. w.g., - for negative)", vec![]),
            self.field(at(&["joint_spacing"]), FKind::Num, "Joint spacing (in.) - the section length the rows are read at", vec![]),
            self.field(at(&["rod_spacing"]), FKind::Num, "Tie rod spacing across a side (in., blank = 60)", vec![]),
        ];
        for f in &mut head {
            f.unit = if f.label.contains("w.g") { "in. w.g." } else { "in" }.into();
        }
        v.head = head;
        let mut allow = self.field(at(&["allow_rods"]), FKind::Bool, "Use the tie-rod alternatives", vec![("no".into(), "No".into()), ("yes".into(), "Yes - cut rod holes".into())]);
        allow.shown = if crate::standards::js_truthy(sp.get("allow_rods")) { "yes" } else { "no" }.into();
        v.sels = vec![self.field(at(&["material"]), FKind::Opt, "Material", self.mat_opts()), self.field(at(&["seam"]), FKind::Opt, "Seam", self.seam_opts(false)), allow];
        v.source = js_string(sp.get("source")).to_string();
        v.note = js_string(sp.get("note")).to_string();
        let count = |k: &str| sp.get(k).and_then(Value::as_array).map_or(0, Vec::len);
        v.counts = format!("{} rect \u{b7} {} round \u{b7} {} oval rows", count("rect"), count("round"), count("oval"));
        let row = |i: usize, r: &Value, cells: Vec<FieldView>, basis: String| RowView { i, cells, basis: { let _ = r; basis } };
        match self.tbl {
            Tbl::Rect => {
                for (i, r) in sp.get("rect").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    let q = |more: &[&str]| -> Vec<String> { at(&["rect", &i.to_string()]).into_iter().chain(more.iter().map(|s| s.to_string())).collect() };
                    let n = i + 1;
                    let cells = vec![
                        self.field(q(&["max"]), FKind::Num, &format!("Rect row {n} up to"), vec![]),
                        self.field(q(&["gauge"]), FKind::Text, &format!("Rect row {n} gauge"), vec![]),
                        self.field(q(&["unreinf"]), FKind::Text, &format!("Rect row {n} no-reinforcing gauge"), vec![]),
                        self.field(q(&["joint"]), FKind::Opt, &format!("Rect row {n} joint"), self.end_opts(true)),
                        self.field(q(&["joint_reinf", "class"]), FKind::Text, &format!("Rect row {n} joint class"), vec![]),
                        self.field(q(&["joint_reinf", "angle"]), FKind::Text, &format!("Rect row {n} joint angle"), vec![]),
                        self.field(q(&["joint_reinf", "rod_sep"]), FKind::Num, &format!("Rect row {n} joint rod spacing"), vec![]),
                        self.field(q(&["inter", "class"]), FKind::Text, &format!("Rect row {n} intermediate class"), vec![]),
                        self.field(q(&["inter", "angle"]), FKind::Text, &format!("Rect row {n} intermediate angle"), vec![]),
                        self.field(q(&["inter", "rod_sep"]), FKind::Num, &format!("Rect row {n} intermediate rod spacing"), vec![]),
                        self.field(q(&["inter", "spacing"]), FKind::Num, &format!("Rect row {n} intermediate spacing"), vec![]),
                    ];
                    let basis = format!("{}{}", r.get("check").filter(|c| crate::standards::js_truthy(Some(c))).map(|c| format!("CHECK: {} \u{b7} ", js_string(Some(c)))).unwrap_or_default(), js_string(r.get("basis")));
                    v.rows.push(row(i, r, cells, basis));
                }
            }
            Tbl::Round | Tbl::Oval => {
                let tb = self.tbl.key();
                for (i, r) in sp.get(tb).and_then(Value::as_array).into_iter().flatten().enumerate() {
                    let q = at(&[tb, &i.to_string()]);
                    let n = i + 1;
                    let cells = vec![
                        self.field(q.iter().cloned().chain(["max".to_string()]).collect(), FKind::Num, &format!("{} row {n} up to", tb), vec![]),
                        self.field(q.iter().cloned().chain(["gauge".to_string()]).collect(), FKind::Text, &format!("{} row {n} gauge", tb), vec![]),
                    ];
                    v.rows.push(row(i, r, cells, js_string(r.get("basis"))));
                }
            }
            Tbl::Styles => {
                let st: Vec<(String, String)> = STYLES.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
                for (i, r) in sp.get("styles").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    let q = at(&["styles", &i.to_string()]);
                    let n = i + 1;
                    let f = |k: &str| q.iter().cloned().chain([k.to_string()]).collect::<Vec<_>>();
                    let cells = vec![
                        self.field(f("max_perimeter"), FKind::Num, &format!("Style row {n} perimeter up to"), vec![]),
                        self.field(f("unlined"), FKind::Opt, &format!("Style row {n} unlined"), st.clone()),
                        self.field(f("lined"), FKind::Opt, &format!("Style row {n} lined"), st.clone()),
                    ];
                    v.rows.push(row(i, r, cells, String::new()));
                }
            }
            Tbl::Fstd => {}
        }
        v
    }

    fn fstd_rows(&self) -> Vec<FstdView> {
        let f = &self.draft["fitting_standards"];
        let mut types: Vec<String> = almostcam_engine::pipeline::SUPPORTED_TYPES.iter().map(|s| s.to_string()).collect();
        types.sort();
        let mut out = Vec::new();
        for t in keys_of(Some(f)) {
            for fld in f[&t].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                let mut type_opts = types.clone();
                if !types.contains(&t) {
                    type_opts.insert(0, t.clone());
                }
                out.push(FstdView {
                    ftype: t.clone(),
                    type_opts,
                    val: self.field(vec!["fitting_standards".into(), t.clone(), fld.clone()], FKind::Text, &format!("Fitting standard {t} {fld}"), vec![]),
                    field: fld,
                });
            }
        }
        out
    }

    /// A fitting standard row's fitting type changed.
    pub fn fstd_type(&mut self, t: &str, f: &str, nt: &str) {
        if nt == t {
            return;
        }
        let blk = self.blk_mut("fitting_standards");
        let v = blk.get_mut(t).and_then(Value::as_object_mut).and_then(|o| o.shift_remove(f)).unwrap_or(Value::Null);
        if blk.get(t).and_then(Value::as_object).is_some_and(Map::is_empty) {
            blk.shift_remove(t);
        }
        let e = blk.entry(nt.to_string()).or_insert_with(|| Value::Object(Map::new()));
        if let Some(o) = e.as_object_mut() {
            o.insert(f.to_string(), v);
        }
    }

    /// A fitting standard row's field changed.
    pub fn fstd_field(&mut self, t: &str, f: &str, nf: &str) {
        if nf == f {
            return;
        }
        if let Some(o) = self.blk_mut("fitting_standards").get_mut(t).and_then(Value::as_object_mut) {
            let v = o.shift_remove(f).unwrap_or(Value::Null);
            o.insert(nf.to_string(), v);
        }
    }

    pub fn fstd_del(&mut self, locked: bool, t: &str, f: &str) {
        if locked {
            return;
        }
        let blk = self.blk_mut("fitting_standards");
        if let Some(o) = blk.get_mut(t).and_then(Value::as_object_mut) {
            o.shift_remove(f);
        }
        if blk.get(t).and_then(Value::as_object).is_some_and(Map::is_empty) {
            blk.shift_remove(t);
        }
    }

    /// Pick another spec.
    pub fn pick_spec(&mut self, k: &str) {
        self.spec_key = k.to_string();
    }

    // ------------------------------------------------------------ THE LIBRARY
    fn lib_entry(&self) -> Option<&Value> {
        self.draft[self.lib_group.key()].get(&self.lib_key).filter(|v| v.is_object())
    }

    /// The entry the library card shows.
    pub fn entry(&self) -> Option<&Value> {
        self.lib_entry()
    }

    pub fn lib_group_pick(&mut self, g: LibGroup) {
        self.lib_group = g;
        let ks = keys_of(self.draft.get(g.key()));
        self.lib_key = if g == LibGroup::Ends && ks.iter().any(|k| k == "s_and_drive") { "s_and_drive".into() } else { ks.first().cloned().unwrap_or_default() };
    }

    pub fn lib_pick(&mut self, k: &str) {
        self.lib_key = k.to_string();
    }

    pub fn lib_add(&mut self, locked: bool, clone: bool) -> Result<(), String> {
        self.say(locked)?;
        let word = if self.lib_group == LibGroup::Ends { "connector" } else { "seam" };
        let src = if clone { self.lib_entry().cloned() } else { None };
        self.ask = Some(Ask {
            title: format!("{}{}", if clone { "CLONE THIS " } else { "ADD A " }, word.to_uppercase()),
            body: vec![if clone { "The copy keeps every number and its corner design; give it its own name.".to_string() } else { format!("A new {word} starts with placeholder numbers (VERIFY) - set its allowances from a first article.") }],
            input: Some(("NAME".into(), src.as_ref().map(|s| format!("{} (copy)", s.get("label").and_then(Value::as_str).unwrap_or(""))).unwrap_or_default())),
            buttons: vec![("no", "CANCEL", false), ("ok", if clone { "CLONE" } else { "ADD" }, true)],
            cancel_id: "no",
            then: Then::LibAdd(clone),
        });
        Ok(())
    }

    pub fn lib_rename(&mut self, locked: bool) -> Result<(), String> {
        let Some(e) = self.lib_entry().cloned() else { return Ok(()) };
        self.say(locked)?;
        self.ask = Some(Ask {
            title: "RENAME".into(),
            body: vec!["The takeoff, the labels and the shop ticket print this name.".into()],
            input: Some(("NAME".into(), e.get("label").and_then(Value::as_str).unwrap_or("").into())),
            buttons: vec![("no", "CANCEL", false), ("ok", "RENAME", true)],
            cancel_id: "no",
            then: Then::LibRename,
        });
        Ok(())
    }

    pub fn lib_delete(&mut self, locked: bool) -> Result<(), String> {
        let Some(e) = self.lib_entry().cloned() else { return Ok(()) };
        self.say(locked)?;
        let name = word_of(Some(&e), &self.lib_key);
        if !crate::standards::js_truthy(e.get("user")) {
            return Err(format!("{name} is built into the engine and cannot be deleted - HIDE it to take it off the lists."));
        }
        self.ask = Some(Ask {
            title: format!("DELETE {}?", name.to_uppercase()),
            body: vec!["Items that use it will be refused until they pick another. SAVE & LOCK makes it final; CANCEL brings it back.".into()],
            input: None,
            buttons: vec![("no", "KEEP IT", false), ("yes", "DELETE", true)],
            cancel_id: "no",
            then: Then::LibDelete,
        });
        Ok(())
    }

    /// HIDE / SHOW.
    pub fn lib_hide(&mut self, locked: bool) -> Result<(), String> {
        if self.lib_entry().is_none() {
            return Ok(());
        }
        self.say(locked)?;
        let (g, k) = (self.lib_group.key(), self.lib_key.clone());
        if let Some(e) = self.blk_mut(g).get_mut(&k).and_then(Value::as_object_mut) {
            if e.contains_key("hidden") && crate::standards::js_truthy(e.get("hidden")) {
                e.shift_remove("hidden");
            } else {
                e.insert("hidden".into(), Value::Bool(true));
            }
        }
        Ok(())
    }

    /// + ACCESSORY.
    pub fn acc_add(&mut self, locked: bool) {
        if locked || self.lib_entry().is_none() {
            return;
        }
        let (g, k) = (self.lib_group.key(), self.lib_key.clone());
        if let Some(e) = self.blk_mut(g).get_mut(&k).and_then(Value::as_object_mut) {
            let a = e.entry("accessories").or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(a) = a {
                a.push(json!({"name": "Accessory", "per": "count", "qty": 1, "unit": "ea", "cost": 0}));
            }
        }
    }

    pub fn acc_del(&mut self, locked: bool, i: usize) {
        if locked {
            return;
        }
        let (g, k) = (self.lib_group.key(), self.lib_key.clone());
        if let Some(e) = self.blk_mut(g).get_mut(&k).and_then(Value::as_object_mut) {
            if let Some(a) = e.get_mut("accessories").and_then(Value::as_array_mut)
                && i < a.len()
            {
                a.remove(i);
            }
            if e.get("accessories").and_then(Value::as_array).is_some_and(Vec::is_empty) {
                e.shift_remove("accessories");
            }
        }
    }

    /// What the library card shows.
    pub fn lib_view(&self) -> LibView {
        let g = self.lib_group.key();
        let group = &self.draft[g];
        let mut names: Vec<(String, String)> = keys_of(Some(group)).into_iter().map(|k| (k.clone(), word_of(group.get(&k), &k))).collect();
        sort_names(&mut names);
        let opts = names
            .into_iter()
            .map(|(k, lab)| {
                let x = &group[&k];
                (k, format!("{lab}{}{}", if crate::standards::js_truthy(x.get("hidden")) { " (hidden)" } else { "" }, if crate::standards::js_truthy(x.get("user")) { " \u{2014} shop" } else { "" }))
            })
            .collect();
        let mut v = LibView { opts, key: self.lib_key.clone(), has: self.lib_entry().is_some(), hide_text: "HIDE", ..LibView::default() };
        let Some(e) = self.lib_entry().cloned() else { return v };
        v.flag = if crate::standards::js_truthy(e.get("verify")) { "VERIFY" } else if crate::standards::js_truthy(e.get("measured")) { "MEASURED" } else { "" };
        v.kind_text = if crate::standards::js_truthy(e.get("user")) { "ADDED BY THE SHOP" } else { "BUILT IN" };
        v.hide_text = if crate::standards::js_truthy(e.get("hidden")) { "SHOW" } else { "HIDE" };
        let defs: Vec<(&str, &str, &str)> = if self.lib_group == LibGroup::Ends { almostcam_labels::page::END_FIELDS.to_vec() } else { almostcam_labels::page::SEAM_FIELDS.to_vec() };
        for (key, label, kind) in defs.into_iter().filter(|d| d.0 != "label") {
            let p = vec![g.to_string(), self.lib_key.clone(), key.to_string()];
            let fk = match kind {
                "text" | "ga" => FKind::Text,
                "key" => FKind::Opt,
                _ => FKind::Num,
            };
            let opts = if kind == "key" { (if self.lib_group == LibGroup::Ends { self.end_opts(true) } else { self.seam_opts(true) }).into_iter().filter(|o| o.0 != self.lib_key).collect() } else { vec![] };
            let mut f = self.field(p, fk, label, opts);
            f.unit = match kind {
                "in" => "in",
                "deg" => "deg",
                "$" => "$",
                "min" => "min",
                "ga" => "ga",
                _ => "",
            }
            .into();
            v.fields.push(f);
        }
        if self.lib_group == LibGroup::Ends {
            let per = vec![("count".to_string(), "per end".to_string()), ("perimeter".to_string(), "per ft of perimeter".to_string())];
            for (i, _) in e.get("accessories").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let p = |k: &str| vec!["ends".to_string(), self.lib_key.clone(), "accessories".to_string(), i.to_string(), k.to_string()];
                let n = i + 1;
                v.acc.push(RowView {
                    i,
                    cells: vec![
                        self.field(p("name"), FKind::Text, &format!("Accessory {n} name"), vec![]),
                        self.field(p("per"), FKind::Opt, &format!("Accessory {n} counted"), per.clone()),
                        self.field(p("qty"), FKind::Num, &format!("Accessory {n} quantity"), vec![]),
                        self.field(p("unit"), FKind::Text, &format!("Accessory {n} unit"), vec![]),
                        self.field(p("cost"), FKind::Num, &format!("Accessory {n} cost"), vec![]),
                    ],
                    basis: String::new(),
                });
            }
        }
        v
    }

    // ------------------------------------------------------------ the corner designer
    /// The engine's drawing of the corner for the entry as it stands (asked again only when the
    /// entry changed).
    pub fn notch(&mut self, std: &Standards) -> Option<&Result<Value, String>> {
        if self.lib_group != LibGroup::Ends || self.lib_key.is_empty() {
            return None;
        }
        let e = self.lib_entry()?.clone();
        let want = format!("{}{}", self.lib_key, e);
        if self.notch.as_ref().map(|n| n.0.as_str()) != Some(want.as_str()) {
            let r = almostcam_engine::notch_designer::preview(std, &self.lib_key, e.as_object(), None);
            self.notch = Some((want, r));
        }
        self.notch.as_ref().map(|n| &n.1)
    }

    /// The corner kind shown.
    pub fn pick_kind(&mut self, k: &'static str) {
        self.kind = k;
    }

    /// START FROM THE CURRENT CORNER.
    pub fn design_start(&mut self, locked: bool, std: &Standards) -> Result<(), String> {
        self.say(locked)?;
        let kind0 = self.kind;
        let coded = self.notch(std).and_then(|r| r.as_ref().ok()).and_then(|n| n["kinds"][kind0].get("coded_design").filter(|c| !c.is_null()).cloned());
        let Some(e) = self.lib_entry().cloned() else { return Ok(()) };
        let design = match coded {
            Some(cd) => {
                let list = |k: &str, f: [&str; 2]| -> Vec<Value> {
                    cd.get(k).and_then(Value::as_array).into_iter().flatten().map(|q| json!({f[0]: num_value(r6(num(q.get(f[0])))), f[1]: num_value(r6(num(q.get(f[1]))))})).collect()
                };
                json!({"cut_depth": num_value(r6(num(cd.get("cut_depth")))), "seam": list("seam", ["angle", "pct"]), "lines": list("lines", ["angle", "length"])})
            }
            None => json!({"cut_depth": num_value(num(e.get("allow"))), "seam": [{"angle": 10, "pct": 100}], "lines": []}),
        };
        let kind = self.kind;
        let k = self.lib_key.clone();
        if let Some(o) = self.blk_mut("ends").get_mut(&k).and_then(Value::as_object_mut) {
            let cd = o.entry("corner_designer").or_insert_with(|| Value::Object(Map::new()));
            if !cd.is_object() {
                *cd = Value::Object(Map::new());
            }
            if let Some(m) = cd.as_object_mut() {
                m.insert(kind.to_string(), design);
            }
        }
        Ok(())
    }

    /// USE THE CODED CORNER.
    pub fn design_coded(&mut self, locked: bool) {
        if locked {
            return;
        }
        let (kind, k) = (self.kind, self.lib_key.clone());
        if let Some(o) = self.blk_mut("ends").get_mut(&k).and_then(Value::as_object_mut)
            && let Some(cd) = o.get_mut("corner_designer").and_then(Value::as_object_mut)
        {
            cd.shift_remove(kind);
            if cd.is_empty() {
                o.shift_remove("corner_designer");
            }
        }
    }

    fn design_list(&mut self, locked: bool, key: &str, max: usize, said: &str, row: Value) -> Result<(), String> {
        if locked {
            return Ok(());
        }
        let (kind, k) = (self.kind, self.lib_key.clone());
        let full = self.lib_entry().and_then(|e| e.get("corner_designer")).and_then(|c| c.get(kind)).map(|d| d.get(key).and_then(Value::as_array).map_or(0, Vec::len));
        let Some(n) = full else { return Ok(()) };
        if n >= max {
            return Err(said.into());
        }
        if let Some(d) = self.blk_mut("ends").get_mut(&k).and_then(|o| o.get_mut("corner_designer")).and_then(|c| c.get_mut(kind)).and_then(Value::as_object_mut) {
            let a = d.entry(key.to_string()).or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(a) = a {
                a.push(row);
            }
        }
        Ok(())
    }

    /// + SEAM LINE.
    pub fn design_seam_add(&mut self, locked: bool) -> Result<(), String> {
        self.design_list(locked, "seam", 4, "Four seam lines at most.", json!({"angle": 0, "pct": 0}))
    }

    /// + LINE.
    pub fn design_line_add(&mut self, locked: bool) -> Result<(), String> {
        self.design_list(locked, "lines", 8, "Eight lines at most on one corner.", json!({"angle": 0, "length": 0}))
    }

    /// A seam line's or a line's delete button.
    pub fn design_del(&mut self, locked: bool, key: &str, i: usize) {
        if locked {
            return;
        }
        let (kind, k) = (self.kind, self.lib_key.clone());
        if let Some(a) = self.blk_mut("ends").get_mut(&k).and_then(|o| o.get_mut("corner_designer")).and_then(|c| c.get_mut(kind)).and_then(|d| d.get_mut(key)).and_then(Value::as_array_mut)
            && i < a.len()
        {
            a.remove(i);
        }
    }

    /// What the designer draws for the corner kind shown.
    pub fn design_view(&mut self, std: &Standards) -> DesignView {
        let kind = self.kind;
        let notch = self.notch(std).cloned();
        let e = self.lib_entry().cloned().unwrap_or(Value::Null);
        let des = e.get("corner_designer").and_then(|c| c.get(kind)).filter(|d| d.is_object()).cloned();
        let (k_val, err) = match &notch {
            Some(Ok(n)) => (n["kinds"].get(kind).cloned(), String::new()),
            Some(Err(m)) => (None, m.clone()),
            None => (None, String::new()),
        };
        let s_w = k_val.as_ref().map_or(0.0, |k| num(k.get("s")));
        let allow = num(e.get("allow"));
        let pair = |v: Option<&Value>| -> Pts { v.and_then(Value::as_array).into_iter().flatten().map(|p| (num(p.get(0)), num(p.get(1)))).collect() };
        let mut v = DesignView {
            drawn: des.is_some(),
            mode: if des.is_some() { "DRAWN BY THE SHOP" } else { "THE CORNER THE ENGINE CUTS TODAY" },
            strip: if kind == "plain" { "no seam strip".to_string() } else { format!("{}{}", if kind == "female" { "pocket strip " } else { "tab strip " }, frac(s_w)) },
            err,
            seam_on: kind != "plain",
            s_w,
            allow,
            ..DesignView::default()
        };
        v.coded = pair(k_val.as_ref().and_then(|k| k.get("coded")));
        if let Some(d) = &des {
            let p = |more: &[&str]| -> Vec<String> { ["ends".to_string(), self.lib_key.clone(), "corner_designer".to_string(), kind.to_string()].into_iter().chain(more.iter().map(|s| s.to_string())).collect() };
            v.cut = Some(self.field(p(&["cut_depth"]), FKind::Num, "Cut depth", vec![]));
            for (i, _) in d.get("seam").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let q = |k: &str| p(&["seam", &i.to_string(), k]);
                v.seam.push(RowView { i, cells: vec![self.field(q("angle"), FKind::Signed, &format!("Seam line {} angle", i + 1), vec![]), self.field(q("pct"), FKind::Num, &format!("Seam line {} percent", i + 1), vec![])], basis: String::new() });
            }
            for (i, _) in d.get("lines").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let q = |k: &str| p(&["lines", &i.to_string(), k]);
                v.lines.push(RowView { i, cells: vec![self.field(q("angle"), FKind::Signed, &format!("Line {} angle", i + 1), vec![]), self.field(q("length"), FKind::Num, &format!("Line {} length (0 = to the edge)", i + 1), vec![])], basis: String::new() });
            }
            v.seam_full = d.get("seam").and_then(Value::as_array).is_some_and(|a| a.len() >= 4);
            v.lines_full = d.get("lines").and_then(Value::as_array).is_some_and(|a| a.len() >= 8);
            v.drawn_pts = chain(d, s_w);
        }
        let mut max_x = (s_w + 1.5).max(allow + 1.5);
        let mut max_y = (allow + 0.75).max(1.5);
        for q in v.coded.iter().chain(v.drawn_pts.iter()) {
            max_x = max_x.max(q.0 + 0.5);
            max_y = max_y.max(q.1 + 0.5);
        }
        v.max_x = max_x;
        v.max_y = max_y;
        v.legend = if des.is_some() {
            "Solid = your drawn corner \u{b7} dashed = the corner the engine cuts without it".into()
        } else {
            format!("The corner the engine cuts today, at true size \u{b7} dashed lines = the band line{}", if s_w > 0.0 { " and the seam strip" } else { "" })
        };
        v.aria = format!("The {kind} corner of {} at true size: {}", e.get("label").and_then(Value::as_str).unwrap_or(""), if des.is_some() { "the drawn corner over the coded one" } else { "the corner the engine cuts" });
        v
    }

    // ------------------------------------------------------------ the question windows
    /// The window's answer: the button pressed and the text typed. A refusal to show.
    pub fn answer(&mut self, id: &str, text: &str) -> Result<(), String> {
        let Some(a) = self.ask.take() else { return Ok(()) };
        let name = text.trim();
        match a.then {
            Then::SpecAdd(clone) => {
                if id != "ok" {
                    return Ok(());
                }
                let src = if clone { self.spec().cloned() } else { None };
                let name = if name.is_empty() { "New spec" } else { name };
                let have: Vec<String> = self.draft["specs"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                let k = slug(name, &have);
                let cur = self.spec().cloned().unwrap_or(Value::Null);
                let mut e = match src {
                    Some(s) => s,
                    None => {
                        let mut m = Map::new();
                        m.insert("pressure".into(), cur.get("pressure").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!(1)));
                        m.insert("material".into(), cur.get("material").filter(|v| crate::standards::js_truthy(Some(v))).cloned().unwrap_or_else(|| json!("galvanized")));
                        m.insert("seam".into(), cur.get("seam").filter(|v| crate::standards::js_truthy(Some(v))).cloned().unwrap_or_else(|| json!("pittsburgh")));
                        m.insert("joint_spacing".into(), cur.get("joint_spacing").filter(|v| crate::standards::js_truthy(Some(v))).cloned().unwrap_or_else(|| json!(60)));
                        m.insert("allow_rods".into(), json!(false));
                        m.insert("rect".into(), json!([]));
                        m.insert("round".into(), json!([]));
                        m.insert("oval".into(), json!([]));
                        m.insert("styles".into(), cur.get("styles").cloned().unwrap_or_else(|| json!([])));
                        Value::Object(m)
                    }
                };
                let was_clone = clone;
                if let Some(o) = e.as_object_mut() {
                    o.insert("label".into(), json!(name));
                    o.insert("user".into(), json!(true));
                    o.insert("verify".into(), json!(true));
                    if !was_clone {
                        o.insert("source".into(), json!("shop"));
                    }
                }
                self.blk_mut("specs").insert(k.clone(), e);
                self.spec_key = k;
            }
            Then::SpecRename => {
                if id == "ok" && !name.is_empty() {
                    let k = self.spec_key.clone();
                    if let Some(o) = self.blk_mut("specs").get_mut(&k).and_then(Value::as_object_mut) {
                        o.insert("label".into(), json!(name));
                    }
                }
            }
            Then::SpecDelete => {
                if id == "yes" {
                    let k = self.spec_key.clone();
                    self.blk_mut("specs").shift_remove(&k);
                    self.spec_key = self.draft["specs"].get("_default").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).or_else(|| keys_of(self.draft.get("specs")).first().cloned()).unwrap_or_default();
                }
            }
            Then::LibAdd(clone) => {
                if id != "ok" {
                    return Ok(());
                }
                let g = self.lib_group;
                let word = if g == LibGroup::Ends { "connector" } else { "seam" };
                let src = if clone { self.lib_entry().cloned() } else { None };
                let name = if name.is_empty() { format!("New {word}") } else { name.to_string() };
                let have: Vec<String> = self.draft[g.key()].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                let k = slug(&name, &have);
                let mut e = src.unwrap_or_else(|| {
                    if g == LibGroup::Ends {
                        json!({"allow": 0.5, "notch_splay_deg": 15, "notch_chamfer_45": 0, "end_cutback": 0})
                    } else {
                        json!({"allow_a": 1.0, "allow_b": 0.25, "forms_corner": true, "taper_deg": 10})
                    }
                });
                if let Some(o) = e.as_object_mut() {
                    o.insert("label".into(), json!(name));
                    o.insert("user".into(), json!(true));
                    o.insert("verify".into(), json!(true));
                    o.shift_remove("hidden");
                }
                self.blk_mut(g.key()).insert(k.clone(), e);
                self.lib_key = k;
            }
            Then::LibRename => {
                if id == "ok" && !name.is_empty() {
                    let (g, k) = (self.lib_group.key(), self.lib_key.clone());
                    if let Some(o) = self.blk_mut(g).get_mut(&k).and_then(Value::as_object_mut) {
                        o.insert("label".into(), json!(name));
                    }
                }
            }
            Then::LibDelete => {
                if id == "yes" {
                    let (g, k) = (self.lib_group.key(), self.lib_key.clone());
                    self.blk_mut(g).shift_remove(&k);
                    self.lib_key = keys_of(self.draft.get(g)).first().cloned().unwrap_or_default();
                }
            }
        }
        Ok(())
    }

    /// The window was closed without an answer.
    pub fn dismiss_ask(&mut self) {
        self.ask = None;
    }
}

/// Remove the value at a path.
fn del_path(root: &mut Value, path: &[String]) {
    let Some((last, head)) = path.split_last() else { return };
    let mut cur = root;
    for k in head {
        let next = match cur {
            Value::Object(o) => o.get_mut(k),
            Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
            _ => None,
        };
        match next {
            Some(n) => cur = n,
            None => return,
        }
    }
    match cur {
        Value::Object(o) => {
            o.shift_remove(last);
        }
        Value::Array(a) => {
            if let Ok(i) = last.parse::<usize>()
                && i < a.len()
            {
                a.remove(i);
            }
        }
        _ => {}
    }
}

// ---- the takeoff's spec rows (the classic `SL.specPick`, `SL.autoLines`) ----

/// The spec picker of the property grid: Auto first (its words are the caller's), then every saved
/// spec by the size of its pressure (the larger first among equals), as (key, label).
pub fn spec_pick(data: &Value, auto_word: &str) -> Vec<(String, String)> {
    let sp = data.get("specs");
    let mut keys = keys_of(sp);
    let at = |k: &String| num(sp.and_then(|s| s.get(k)).and_then(|e| e.get("pressure")));
    keys.sort_by(|a, b| {
        let (pa, pb) = (at(a), at(b));
        pa.abs()
            .partial_cmp(&pb.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal))
    });
    std::iter::once((String::new(), auto_word.to_string()))
        .chain(keys.into_iter().map(|k| {
            let w = word_of(sp.and_then(|s| s.get(&k)), &k);
            (k, w)
        }))
        .collect()
}

/// JS `String(v)` of a number or text.
fn js_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// The Auto lines under the spec rows: what Auto resolved each field to and why. `auto` is the
/// engine's report of the item (none while it has none) and `err` the engine's refusal of the
/// item; each line is its words and whether it is a warning. No lines when nothing is on Auto.
pub fn auto_lines(item: &crate::item::Item, auto: Option<&Value>, err: Option<&str>, data: &Value) -> Vec<(String, bool)> {
    use crate::catalog::SPEC_AUTO;
    let any_auto = item.get("gauge") == "Auto"
        || [item.get("lock"), item.get("connIn"), item.get("connOut"), item.get("construction")].contains(&SPEC_AUTO)
        || !item.get("spec").is_empty();
    if !any_auto {
        return Vec::new();
    }
    let Some(a) = auto.filter(|a| !a.is_null()) else {
        return vec![match err.filter(|e| !e.is_empty()) {
            Some(e) => (format!("Auto could not be resolved: {e}"), true),
            None => ("Auto: asking the engine\u{2026}".to_string(), false),
        }];
    };
    let mut out = Vec::new();
    if let Some(sp) = a.get("spec").filter(|s| !s.is_null()) {
        out.push((
            format!("Spec: {} \u{2014} {}", sp.get("label").map(js_str).unwrap_or_else(|| "undefined".into()), sp.get("why").map(js_str).unwrap_or_else(|| "undefined".into())),
            false,
        ));
    }
    let label_in = |grp: &str, key: &str| {
        data.get(grp)
            .and_then(|g| g.get(key))
            .and_then(|e| e.get("label"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    if let Some(fields) = a.get("fields").and_then(Value::as_object) {
        for (k, f) in fields {
            let value = f.get("value").filter(|v| !v.is_null());
            let mut val = value.map(js_str).unwrap_or_else(|| "the fitting\u{2019}s own default".into());
            if k == "gauge" && value.is_some() {
                val.push_str(" ga");
            }
            let truthy = value.is_some_and(|v| !matches!(v, Value::Bool(false)) && v != &Value::String(String::new()) && v.as_f64() != Some(0.0));
            if (k == "end_a" || k == "end_b") && truthy {
                val = label_in("ends", &val).unwrap_or(val);
            }
            if k == "seam" && truthy {
                val = label_in("seams", &val).unwrap_or(val);
            }
            let word = match k.as_str() {
                "spec" => "Spec",
                "gauge" => "Gauge",
                "seam" => "Seam",
                "end_a" => "Side A",
                "end_b" => "Side B",
                "construction" => "Construction",
                "material" => "Material",
                other => other,
            };
            out.push((
                format!("{word} \u{2192} {val} ({}): {}", f.get("source").map(js_str).unwrap_or_else(|| "undefined".into()), f.get("why").map(js_str).unwrap_or_else(|| "undefined".into())),
                false,
            ));
        }
    }
    for w in a.get("reinforcing_words").and_then(Value::as_array).into_iter().flatten() {
        out.push((format!("Reinforcing: {}", js_str(w)), false));
    }
    out
}
