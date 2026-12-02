//! A whole job run: every item cut, the pieces nested, one gauge and one material per
//! sheet.
//!
//! `run_job` builds each item (an item the engine refuses, or with a piece the table
//! cannot place, is left out and listed when the run skips failures), tags each piece
//! with its stock (material, gauge), and nests: a hand layout when the job carries one
//! for exactly these pieces, a saved remnant first when the job starts on one, else each
//! stock on its own sheets in the order the stocks first appear. The notes say what each
//! item made, what was left out, which sheets are which stock, a stock with no feed of
//! its own, and the metal weight.

use crate::blank::{Blank, shop_inches};
use crate::job::{ErrorKind, Item, Job, JobError, default_item_name, fmt_g};
use crate::nest::{NestSheet, Remnant, nest, nest_manual};
use crate::pipeline::{blanks_for_item, gauge_word, piece_fits_stock, py_str, stock_limit_text, stock_limits};
use crate::standards::{Standards, as_f64, num, truthy};
use serde_json::{Map, Value};

/// One item left out of the run: which, and why (`kind` "job" = the engine refused it,
/// "stock" = a piece does not fit the table).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemError {
    pub id: String,
    pub name: String,
    pub index: usize,
    pub typ: String,
    pub message: String,
    pub kind: String,
    /// What the person can pick when the engine is asking (a construction question).
    pub ask: Option<Value>,
}

/// What a job run made.
#[derive(Clone, Debug, Default)]
pub struct JobRun {
    /// Every piece built, in item and copy order (`meta.pid` p0, p1 ...).
    pub blanks: Vec<Blank>,
    /// The sheets, each tagged with its stock.
    pub sheets: Vec<NestSheet>,
    pub coil_width: f64,
    pub notes: Vec<String>,
    /// The job's gauge, else the first built item's.
    pub gauge: Option<String>,
    /// The first built item's material.
    pub material: String,
    pub item_errors: Vec<ItemError>,
    /// The pieces sheared to length on the coil line (never nested or posted).
    pub coil_line: Vec<Blank>,
    /// The standards the run used: the job's machine and stock laid over the standards
    /// (`machines::apply_machine`), the posts read the machine from it.
    pub std: Option<Standards>,
}

impl JobRun {
    /// The standards the run used, else `std`.
    pub fn std_or<'a>(&'a self, std: &'a Standards) -> &'a Standards {
        self.std.as_ref().unwrap_or(std)
    }

    /// "sheet 1: 3 piece(s), 100.50" of coil, 81% utilisation" ...
    pub fn report(&self) -> String {
        crate::nest::nest_report(&self.sheets, self.coil_width)
    }
}

/// Python's truth of a JSON value (0, "", [], {} and null are false).
fn given(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| truthy(Some(v)))
}

/// The item with its default name when it has none.
fn named_item(item: &Item, index: usize) -> Item {
    let mut it = item.clone();
    let blank = match it.get("name") {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    };
    if blank {
        it.insert("name".into(), Value::String(default_item_name(index)));
    }
    it
}

/// The job's `scope_filter` {tag: value} checked (tags left empty dropped): a tag that
/// is not a scope tag is refused, and so is a filter no item passes (an empty nest would
/// look like a bug). `None` = cut every item.
pub fn scope_filter(job: &Map<String, Value>, items: &[Item]) -> Result<Option<Map<String, Value>>, JobError> {
    let Some(f) = given(job.get("scope_filter")) else { return Ok(None) };
    let Some(f) = f.as_object() else { return Err(JobError::new("scope_filter must be a set of tag: value pairs")) };
    let flt: Map<String, Value> = f.iter().filter(|(_, v)| !(v.is_null() || v.as_str() == Some(""))).map(|(k, v)| (k.clone(), v.clone())).collect();
    let tags: Vec<&str> = crate::scopes::SCOPE_FIELDS.iter().map(|f| f.0).collect();
    if let Some(k) = flt.keys().find(|k| !tags.contains(&k.as_str())) {
        return Err(JobError::new(format!("scope_filter: {} is not a scope tag - use one of {}", crate::patterns::face_split::py_repr(&Value::String(k.clone())), tags.join(", "))));
    }
    if flt.is_empty() {
        return Ok(None);
    }
    if !items.iter().any(|i| crate::scopes::matches(i, Some(&flt))) {
        return Err(JobError::new(format!("no item matches the scope filter {}", filter_line(&flt))));
    }
    Ok(Some(flt))
}

/// The filter's tags as the note words them, in the scope tags' own order (the Python
/// keeps the file's order, which a parsed job does not).
fn filter_line(flt: &Map<String, Value>) -> String {
    let words: Map<String, Value> = flt.iter().map(|(k, v)| (k.clone(), Value::String(py_str(v)))).collect();
    let keys: Vec<&str> = crate::scopes::SCOPE_FIELDS.iter().map(|f| f.0).filter(|k| flt.contains_key(*k)).collect();
    crate::scopes::scope_line(&words, &keys)
}

/// "scope filter SYS SA-1: 3 of 7 item(s) cut".
pub fn scope_filter_note(flt: &Map<String, Value>, items: &[Item]) -> String {
    let n = items.iter().filter(|i| crate::scopes::matches(i, Some(flt))).count();
    format!("scope filter {}: {n} of {} item(s) cut", filter_line(flt), items.len())
}

// --- recut one piece / reprint one label ---------------------------------------------
//
// A job posted with "only": [{"item": name, "piece": blank name or null, "copies": n}]
// nests, posts and labels ONLY those pieces: piece null = every piece of the item, a
// blank name = that one physical piece; copies (default 1) repeats what is picked. A
// recut of a whole item nests exactly what a job holding just that item nests.

/// The most copies one entry may ask for.
pub const ONLY_MAX_COPIES: i64 = 99;

/// One entry of a recut.
#[derive(Clone, Debug, PartialEq)]
pub struct OnlyEntry {
    pub item: String,
    /// `None` = every piece of the item.
    pub piece: Option<String>,
    pub copies: usize,
}

/// The `only` request checked, or `None` (no recut); anything that is not that shape is
/// refused in one sentence.
pub fn parse_only(only: Option<&Value>) -> Result<Option<Vec<OnlyEntry>>, JobError> {
    let only = match only {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(a)) if !a.is_empty() => a,
        _ => return Err(JobError::new(r#""only" must be a list of {"item": name, "piece": blank name or null, "copies": n} - nothing to cut was named"#)),
    };
    let mut out = Vec::new();
    for (k, e) in only.iter().enumerate() {
        let k = k + 1;
        let Some(e) = e.as_object() else {
            return Err(JobError::new(format!(r#""only" entry {k} must be a set of named values like {{"item": "A-01", "piece": null}}"#)));
        };
        let item = match e.get("item") {
            Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
            _ => return Err(JobError::new(format!(r#""only" entry {k} needs the name of the item"#))),
        };
        let piece = match e.get("piece") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.trim().is_empty() => None,
            Some(Value::String(s)) => Some(s.clone()),
            _ => return Err(JobError::new(format!(r#""only" entry {k}: piece must be a blank name or null"#))),
        };
        let copies = e.get("copies").filter(|v| !v.is_null()).cloned().unwrap_or(Value::from(1));
        let n = match &copies {
            Value::Number(n) => n.as_f64().filter(|f| f.is_finite() && *f == f.trunc() && (1.0..=ONLY_MAX_COPIES as f64).contains(f)),
            _ => None,
        };
        let Some(n) = n else {
            return Err(JobError::new(format!(r#""only" entry {k}: copies must be a whole number from 1 to {ONLY_MAX_COPIES}, not {}"#, crate::patterns::face_split::py_repr(&copies))));
        };
        out.push(OnlyEntry { item, piece, copies: n as usize });
    }
    Ok(Some(out))
}

/// The first entry that picks this item (and, with a blank name, this piece).
pub fn only_match(entries: &[OnlyEntry], item_name: &str, blank_name: Option<&str>) -> Option<usize> {
    entries.iter().position(|e| e.item == item_name && (blank_name.is_none() || e.piece.is_none() || e.piece.as_deref() == blank_name))
}

/// (the blanks kept, the entries that matched): the first entry that picks a piece
/// decides its copies; the kept blanks stay in the item's own order.
pub fn only_pick(entries: &[OnlyEntry], item_name: &str, blanks: Vec<Blank>) -> (Vec<Blank>, Vec<usize>) {
    let (mut kept, mut hit) = (Vec::new(), Vec::new());
    for b in blanks {
        let Some(k) = only_match(entries, item_name, Some(&b.name)) else { continue };
        // every entry that names this piece counts as matched
        hit.extend(entries.iter().enumerate().filter(|(_, e)| e.item == item_name && (e.piece.is_none() || e.piece.as_deref() == Some(b.name.as_str()))).map(|(j, _)| j));
        for _ in 1..entries[k].copies {
            kept.push(b.clone());
        }
        kept.push(b);
    }
    (kept, hit)
}

/// The sentence for the entries that picked nothing: an item the job does not have, or
/// a piece the item does not make (its pieces listed).
pub fn only_unmatched_message(entries: &[OnlyEntry], hit: &[usize], names: &[String], pieces: &[(String, Vec<String>)]) -> String {
    for (k, e) in entries.iter().enumerate() {
        if hit.contains(&k) {
            continue;
        }
        if !names.contains(&e.item) {
            return format!(r#"recut: the job has no item named "{}""#, e.item);
        }
        let have: &[String] = pieces.iter().rev().find(|p| p.0 == e.item).map(|p| p.1.as_slice()).unwrap_or(&[]);
        let mut s = format!(r#"recut: item "{}" has no piece named "{}""#, e.item, e.piece.clone().unwrap_or_else(|| "None".into()));
        if !have.is_empty() {
            s.push_str(&format!(" - its pieces are {}{}", have.iter().take(6).cloned().collect::<Vec<_>>().join(", "), if have.len() > 6 { " ..." } else { "" }));
        }
        return s;
    }
    String::new()
}

// --- the coil line -------------------------------------------------------------------
//
// An item with "route": "coil_line" is not nested or cut on the table: each of its pieces
// is a sheet sheared to length straight off the coil (the full coil width across - a
// shear line cannot rip). Numbers from the standards' `coil_line` block (null = the cam
// value).

/// Does the item go to the coil line?
pub fn routed(item: &Item) -> bool {
    item.get("route").filter(|v| truthy(Some(v))).map(py_str).as_deref() == Some("coil_line")
}

/// The coil line's numbers: coil width, width tolerance, the length step it rounds up
/// to, the shortest and longest length it cuts (0 = no limit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineCfg {
    pub coil_width: f64,
    pub width_tol: f64,
    pub round_up: f64,
    pub min_length: f64,
    pub max_length: f64,
}

pub fn line_cfg(std: &Standards) -> LineCfg {
    let cl = std.block("coil_line");
    let cam = crate::machines::cam_base(std);
    let camn = |k: &str, d: f64| cam.get(k).and_then(as_f64).unwrap_or(d);
    let n = |k: &str, d: f64| cl.get(k).filter(|v| !v.is_null()).and_then(as_f64).unwrap_or(d);
    LineCfg {
        coil_width: n("coil_width", camn("coil_width", 60.0)),
        width_tol: n("width_tol", camn("coil_edge_tol", 0.05)),
        round_up: n("round_up", 0.0625),
        min_length: n("min_length", 0.0),
        max_length: n("max_length", 0.0),
    }
}

/// The length the line shears for a routed piece, rounded up to its step; a piece that
/// is not the coil's full width across, or longer / shorter than the line cuts, is
/// refused.
pub fn piece_length(b: &Blank, std: &Standards) -> Result<f64, String> {
    let c = line_cfg(std);
    let (w, h) = b.size();
    let l = if (h - c.coil_width).abs() <= c.width_tol {
        w
    } else if (w - c.coil_width).abs() <= c.width_tol {
        h
    } else {
        return Err(format!(
            "{}: {:.3}\" x {:.3}\" is not the full {}\" coil width across - a shear line cuts lengths off the coil, it cannot rip; cut this item on the table (Cut on: Table)",
            b.name,
            w.min(h),
            w.max(h),
            fmt_g(c.coil_width)
        ));
    };
    let l = if c.round_up > 0.0 { crate::nest::py_round((l / c.round_up - 1e-9).ceil() * c.round_up, 4) } else { crate::nest::py_round(l, 4) };
    if c.max_length != 0.0 && l > c.max_length + 1e-9 {
        return Err(format!("{}: {}\" is longer than the coil line's {}\" (Shop Standards > coil_line.max_length); cut a shorter joint", b.name, fmt_g(l), fmt_g(c.max_length)));
    }
    if c.min_length != 0.0 && l < c.min_length - 1e-9 {
        return Err(format!("{}: {}\" is shorter than the coil line cuts ({}\", coil_line.min_length); cut it on the table", b.name, fmt_g(l), fmt_g(c.min_length)));
    }
    Ok(l)
}

/// Every piece of a routed item checked against the line, refused with the item's name.
pub fn check_routed(item: &Item, blanks: &[Blank], std: &Standards) -> Result<(), JobError> {
    for b in blanks {
        if let Err(msg) = piece_length(b, std) {
            let name = item.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "item".into());
            return Err(JobError::new(if msg.starts_with(&name) { msg } else { format!("{name}: {msg}") }));
        }
    }
    Ok(())
}

/// An item marked BOUGHT OUT is bought, never cut: true / 1 / "yes" mark it.
pub fn is_buyout(item: &Item) -> bool {
    match item.get("buyout") {
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "y" | "on"),
        v => truthy(v),
    }
}

/// (material, gauge) of a piece: its `meta.stock`, else its item meta.
pub fn stock_key(b: &Blank) -> (String, String) {
    if let Some(st) = b.meta.get("stock").and_then(Value::as_array).filter(|a| a.len() == 2) {
        return (py_str(&st[0]), py_str(&st[1]));
    }
    let it = b.meta.get("item").and_then(Value::as_object);
    let material = b
        .meta
        .get("material")
        .filter(|v| truthy(Some(v)))
        .or_else(|| it.and_then(|i| i.get("material")).filter(|v| truthy(Some(v))))
        .map(py_str)
        .unwrap_or_else(|| "galvanized".into());
    let gauge = it.and_then(|i| i.get("gauge")).map(py_str).unwrap_or_default();
    (material, gauge_word(&gauge))
}

/// Is segmenting on for this item (never for a coil-line item)? A method that is not
/// one is refused with the item's name.
fn segmenting_on(item: &Item, job: &Map<String, Value>, std: &Standards) -> Result<bool, JobError> {
    if routed(item) {
        // a coil-line item is sheared off the coil, never segmented
        return Ok(false);
    }
    let name = item.get("name").map(py_str).unwrap_or_else(|| "item".into());
    crate::segmenting::resolve_method(Some(item), Some(job), std).map(|m| m != "off").map_err(|e| JobError::new(format!("{name}: {e}")))
}

fn kind_word(e: &JobError) -> &'static str {
    match e.kind {
        ErrorKind::Job | ErrorKind::ItemsFailed => "job",
        ErrorKind::Stock | ErrorKind::Question { .. } | ErrorKind::Nest => "stock",
    }
}

/// One failed item, the way the page, the reports and the written job list it.
pub fn item_error(index: usize, item: &Item, e: &JobError) -> ItemError {
    let name = item.get("name").map(py_str).unwrap_or_else(|| default_item_name(index));
    let mut message = e.message.clone();
    if !message.starts_with(&name) {
        message = format!("{name}: {message}");
    }
    ItemError {
        id: item.get("id").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| name.clone()),
        name,
        index,
        typ: item.get("type").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "straight_rect".into()),
        message,
        kind: kind_word(e).into(),
        ask: match &e.kind {
            ErrorKind::Question { ask } => Some(ask.clone()),
            _ => None,
        },
    }
}

/// "S8: 3 of 5 item(s) cannot be cut: ..." - every failed item, eight at most.
pub fn items_failed_message(errors: &[ItemError], total: usize) -> String {
    let n = errors.len();
    let head = if total > 1 { format!("{n} of {total} item(s) cannot be cut: ") } else { String::new() };
    let mut s = head + &errors.iter().take(8).map(|e| e.message.as_str()).collect::<Vec<_>>().join("; ");
    if n > 8 {
        s += &format!("; ... and {} more", n - 8);
    }
    s
}

fn piece_label(b: &Blank) -> String {
    match b.name.split_once(" #") {
        Some((_, rest)) => rest.split_once(' ').map(|(_, p)| p).unwrap_or(rest).to_string(),
        None => b.name.clone(),
    }
}

fn size_groups(bad: &[&Blank]) -> String {
    let mut sorted: Vec<&Blank> = bad.to_vec();
    let big = |b: &Blank| b.size().0.max(b.size().1);
    sorted.sort_by(|a, b| big(b).total_cmp(&big(a)));
    let mut groups: Vec<((String, String), Vec<String>)> = Vec::new();
    for q in sorted {
        let (w, h) = q.size();
        let key = (shop_inches(w.max(h)), shop_inches(w.min(h)));
        let lab = piece_label(q);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, labs)) => {
                if !labs.contains(&lab) {
                    labs.push(lab);
                }
            }
            None => groups.push((key, vec![lab])),
        }
    }
    let out: Vec<String> = groups
        .iter()
        .map(|((a, b), labs)| format!("{}{} {a} x {b}", labs.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if labs.len() > 4 { " ..." } else { "" }))
        .collect();
    let mut s = out.iter().take(3).cloned().collect::<Vec<_>>().join("; ");
    if out.len() > 3 {
        s += &format!("; +{} more size(s)", out.len() - 3);
    }
    s
}

/// An item that built but has a piece the table cannot place: the verdict, what to do
/// first, then the pieces by size and the stock limit.
fn stock_refusal(item: &Item, bad: &[&Blank], std: &Standards) -> String {
    let name = given(item.get("name")).or_else(|| item.get("type")).map(py_str).unwrap_or_else(|| "item".into());
    let (across, along) = stock_limits(std);
    let wide: Vec<&Blank> = bad.iter().copied().filter(|q| q.size().0.min(q.size().1) > across + 1e-6).collect();
    let long: Vec<&Blank> = bad.iter().copied().filter(|q| q.size().0.min(q.size().1) <= across + 1e-6).collect();
    let mut fixes = Vec::new();
    if !long.is_empty() {
        let long_side = long.iter().map(|q| q.size().0.max(q.size().1)).fold(f64::MIN, f64::max);
        let l = item.get("length").and_then(as_f64).unwrap_or(0.0);
        fixes.push(if l > 0.0 && long_side - l >= 0.0 && along - (long_side - l) > 0.0 {
            format!("split the run into joints of {} or less", shop_inches(along - (long_side - l)))
        } else {
            format!("a piece is longer than the {} the table cuts", shop_inches(along))
        });
    }
    if !wide.is_empty() {
        fixes.push(format!(
            "{} wider than the {} coil both ways (cut it in parts: turn on OVERSIZE PIECES on the Nest - segmenting)",
            if wide.len() == 1 { "a piece is" } else { "pieces are" },
            shop_inches(across)
        ));
    }
    format!("{name}: not in the nest - {}. {} - {}.", fixes.join("; "), size_groups(bad), stock_limit_text(std))
}

/// Every piece must fit across the coil at its narrowest allowed turn (a coil-edge
/// piece, cut against the mill edges, is exempt).
fn coil_fit_errors(blanks: &[Blank], std: &Standards) -> Result<(), JobError> {
    let cam = std.cam();
    let coil = num(cam, "coil_width", 60.0);
    let margin = num(cam, "sheet_margin", 0.125);
    let edge = cam.get("coil_edge_margin").and_then(as_f64).unwrap_or(margin);
    let allow = cam.get("allow_rotation").map(|v| truthy(Some(v))).unwrap_or(true);
    let usable = coil - 2.0 * edge;
    for b in blanks {
        if truthy(b.meta.get("coil_edge")) {
            continue;
        }
        let (w, h) = b.size();
        let min_dim = if allow { h.min(w) } else { h };
        if min_dim > usable + 1e-6 {
            return Err(nest_err(format!(
                "{}: {min_dim:.2}\" across at its narrowest turn - wider than the {coil:.0}\" coil ({usable:.2}\" usable); cut it as smaller pieces (narrower faces, shorter joints or 4 panels), or set a wider coil in Standards > Nesting & machine > Coil width if the machine takes one",
                b.name
            )));
        }
    }
    Ok(())
}

fn nest_err(message: String) -> JobError {
    JobError { message, kind: ErrorKind::Nest }
}

/// The remnant a job starts its nest on (`start_remnant` {id, w, len, gauge,
/// material}), or `None`.
pub fn start_remnant(job: &Map<String, Value>) -> Result<Option<Remnant>, JobError> {
    let Some(r) = job.get("start_remnant").and_then(Value::as_object).filter(|r| !r.is_empty()) else { return Ok(None) };
    let f = |k: &str| match r.get(k) {
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(v) => as_f64(v),
        None => None,
    };
    let (Some(w), Some(len)) = (f("w"), f("len")) else {
        return Err(JobError::new("the remnant to start on needs its width and length"));
    };
    if !(w > 0.0 && len > 0.0) {
        return Err(JobError::new("the remnant to start on needs a width and length more than 0"));
    }
    let text = |k: &str| given(r.get(k)).map(py_str).unwrap_or_default();
    Ok(Some(Remnant {
        id: text("id"),
        w,
        len,
        gauge: gauge_word(&text("gauge")),
        material: text("material").trim().to_lowercase().replace(' ', "_"),
    }))
}

/// The standards a remnant is nested with: its width is the coil and its length the
/// table; all four edges are cut edges, so they keep the sheet margin.
fn remnant_std(std: &Standards, rem: &Remnant) -> Standards {
    let mut s = std.clone();
    let margin = std.cam_num("sheet_margin", 0.125);
    let max_x = std.cam_num("max_nest_x", 118.0).min(rem.len);
    if let Some(obj) = s.data.as_object_mut() {
        let cam = obj.entry("cam").or_insert_with(|| Value::Object(Map::new()));
        if let Some(c) = cam.as_object_mut() {
            c.insert("coil_width".into(), crate::job::num_value(rem.w));
            c.insert("max_nest_x".into(), crate::job::num_value(max_x));
            c.insert("coil_edge_margin".into(), crate::job::num_value(margin));
        }
    }
    s
}

fn nest_err_of(e: String) -> JobError {
    nest_err(e)
}

/// Each stock nested on its own, the sheets following one another in the order the
/// stocks first appear in the job.
/// The standards one (material, gauge) stock group nests with (a machine's sheet size
/// for that material and gauge); `std` itself without one.
pub fn nest_std(std: &Standards, key: Option<&(String, String)>) -> Standards {
    crate::machines::group_std(std, key.map(|k| k.0.as_str()), key.map(|k| k.1.as_str()))
}

/// The standards an item's pieces are checked against: the machine's stock for the
/// item's own material and gauge, the same its stock group nests with.
pub fn item_stock_std(item: &Item, job: &Map<String, Value>, built_gauge: &str, std: &Standards) -> Standards {
    let auto = |v: &Value| crate::specs::is_auto(Some(v));
    let g = item.get("gauge").filter(|v| truthy(Some(v)) && !auto(v)).or_else(|| given(job.get("gauge"))).map(py_str).unwrap_or_else(|| built_gauge.to_string());
    let mat = item.get("material").filter(|v| truthy(Some(v)) && !auto(v)).map(py_str).unwrap_or_else(|| "galvanized".into());
    nest_std(std, Some(&(mat, gauge_word(&g))))
}

/// Each stock nested on its own, the sheets following one another in the order the
/// stocks first appear; the coil width of the first group nested.
fn nest_by_stock(blanks: &[Blank], stocks: &[(String, String)], std: &Standards) -> Result<(Vec<NestSheet>, f64), JobError> {
    let mut sheets = Vec::new();
    let mut coil = None;
    for key in stocks {
        let grp: Vec<Blank> = blanks.iter().filter(|b| stock_key(b) == *key).cloned().collect();
        if grp.is_empty() {
            continue;
        }
        let gs = nest_std(std, Some(key));
        coil.get_or_insert(gs.cam_num("coil_width", 60.0));
        for mut sh in nest(&grp, &gs, true).map_err(nest_err_of)? {
            sh.stock = Some(key.clone());
            sheets.push(sh);
        }
    }
    Ok((sheets, coil.unwrap_or_else(|| std.cam_num("coil_width", 60.0))))
}

/// The sheets and the coil width the nest report reads.
fn nest_stocks(blanks: &[Blank], stocks: &[(String, String)], std: &Standards) -> Result<(Vec<NestSheet>, f64), JobError> {
    if stocks.len() <= 1 {
        let gs = nest_std(std, stocks.first());
        Ok((nest(blanks, &gs, true).map_err(nest_err_of)?, gs.cam_num("coil_width", 60.0)))
    } else {
        nest_by_stock(blanks, stocks, std)
    }
}

/// Use a remnant: the pieces of its stock that fit on it are nested there first (sheet
/// 1, its separation cut the remnant's width high); everything else on the coil.
fn nest_on_remnant(blanks: &[Blank], stocks: &[(String, String)], std: &Standards, rem: &Remnant) -> Result<(Vec<NestSheet>, f64, String), JobError> {
    let key = (
        if rem.material.is_empty() { stocks.first().map(|s| s.0.clone()).unwrap_or_else(|| "galvanized".into()) } else { rem.material.clone() },
        if rem.gauge.is_empty() { stocks.first().map(|s| s.1.clone()).unwrap_or_default() } else { rem.gauge.clone() },
    );
    let std_r = remnant_std(&nest_std(std, Some(&key)), rem);
    let cand: Vec<Blank> = blanks.iter().filter(|b| stock_key(b) == key && !truthy(b.meta.get("coil_edge")) && piece_fits_stock(b, &std_r)).cloned().collect();
    let words = format!("remnant {} x {} {} ga {}", shop_inches(rem.w), shop_inches(rem.len), key.1, key.0.replace('_', " "));
    let first = if cand.is_empty() { None } else { nest(&cand, &std_r, true).ok().and_then(|s| s.into_iter().next()) };
    let Some(mut first) = first.filter(|f| !f.placements.is_empty()) else {
        let (nested, coil) = nest_stocks(blanks, stocks, std)?;
        return Ok((nested, coil, format!("WARNING: nothing in this job fits the {words} - nested on the {}", crate::machines::stock_word(std))));
    };
    let on: Vec<&str> = first.placements.iter().filter_map(|p| p.blank.meta.get("pid").and_then(Value::as_str)).collect();
    let rest: Vec<Blank> = blanks.iter().filter(|b| !on.contains(&b.meta.get("pid").and_then(Value::as_str).unwrap_or(""))).cloned().collect();
    first.stock = Some(key.clone());
    first.remnant = Some(rem.clone());
    first.coil_height = Some(rem.w);
    let (n, used) = (first.placements.len(), first.separation_x);
    let mut sheets = vec![first];
    let mut coil = std.cam_num("coil_width", 60.0);
    if !rest.is_empty() {
        let rstocks: Vec<(String, String)> = stocks.iter().filter(|k| rest.iter().any(|b| stock_key(b) == **k)).cloned().collect();
        let (more, c) = nest_stocks(&rest, &rstocks, std)?;
        sheets.extend(more);
        coil = c;
    }
    let left = rem.len - used;
    Ok((sheets, coil, format!("sheet 1 is cut from the saved {words}: {n} piece(s), {} used, {} left", shop_inches(used), shop_inches(left.max(0.0)))))
}

/// A hand layout over a remnant job: sheet 1 is the remnant, and every piece on it must
/// lie inside it.
fn remnant_hand_layout(sheets: &mut [NestSheet], rem: &Remnant, std: &Standards) -> Result<(), JobError> {
    let Some(sh) = sheets.first_mut() else { return Ok(()) };
    let margin = std.cam_num("sheet_margin", 0.125);
    for pl in &sh.placements {
        let [_, y0, x1, y1] = pl.blank.outline.bbox();
        if y0 < margin - 1e-6 || y1 > rem.w - margin + 1e-6 || x1 > rem.len - margin + 1e-6 {
            return Err(nest_err(format!(
                "{} is off the remnant ({} x {}) - move it onto the remnant or start on the coil",
                pl.blank.name,
                shop_inches(rem.w),
                shop_inches(rem.len)
            )));
        }
    }
    sh.remnant = Some(rem.clone());
    sh.coil_height = Some(rem.w);
    Ok(())
}

fn check_one_stock_per_sheet(sheets: &[NestSheet]) -> Result<(), JobError> {
    for (i, sh) in sheets.iter().enumerate() {
        let mut keys: Vec<(String, String)> = Vec::new();
        for pl in &sh.placements {
            let k = stock_key(&pl.blank);
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        if keys.len() > 1 {
            let (a, b) = (&keys[0], &keys[1]);
            return Err(nest_err(format!(
                "sheet {} would mix {} ga {} and {} ga {} - a sheet is cut off one coil, so every piece on it must be one gauge and one material",
                i + 1,
                a.1,
                a.0,
                b.1,
                b.0
            )));
        }
    }
    Ok(())
}

/// "one gauge and one material per sheet ... - 22 ga galvanized: sheets 1-2; ..."
fn stock_note(sheets: &[NestSheet]) -> String {
    let mut runs: Vec<((String, String), Vec<usize>)> = Vec::new();
    for (i, sh) in sheets.iter().enumerate() {
        let k = sh.stock.clone().unwrap_or_else(|| ("?".into(), "?".into()));
        match runs.last_mut() {
            Some((rk, idx)) if *rk == k => idx.push(i + 1),
            _ => runs.push((k, vec![i + 1])),
        }
    }
    let parts: Vec<String> = runs
        .iter()
        .map(|((m, g), idx)| {
            let span = if idx.len() == 1 { format!("sheet {}", idx[0]) } else { format!("sheets {}-{}", idx[0], idx[idx.len() - 1]) };
            format!("{g} ga {m}: {span}")
        })
        .collect();
    format!("one gauge and one material per sheet, each program at its own feed - {}", parts.join("; "))
}

/// Has (material, gauge) no feed of its own (the post falls back to the default)?
pub fn feed_fallback(std: &Standards, material: &str, gauge: &str) -> bool {
    if !material.is_empty() && material != "galvanized" {
        let f = std.block("materials").get(material).and_then(|m| m.get("gauges")).and_then(|g| g.get(gauge)).and_then(|g| g.get("feed"));
        if f.is_some_and(|v| !v.is_null()) {
            return false;
        }
    }
    std.cam().get("feeds_by_gauge").and_then(|t| t.get(gauge)).is_none_or(Value::is_null)
}

/// A flat piece's net area in square inches: its outline with every hole cut out.
pub fn blank_net_area(b: &Blank) -> f64 {
    let a = b.outline.signed_area().abs() - b.holes.iter().map(|h| h.signed_area().abs()).sum::<f64>();
    a.max(0.0)
}

/// The job's filler list nested into the scrap of its sheets: (the filler pieces placed,
/// notes). Each part is built at its sheet's own gauge and material; one that cannot be
/// built is named in a note. A filler past the last piece of a sheet nobody shears moves
/// the sheet's used extent with it (its stock length never changes).
fn fill_scrap(job: &Map<String, Value>, std: &Standards, sheets: &mut [NestSheet]) -> (Vec<Blank>, Vec<String>) {
    let (on, parts) = crate::filler::job_fillers(job, std);
    if !on || parts.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut notes: Vec<String> = Vec::new();
    let templates = |stock: &(String, String)| {
        let mut out = Vec::new();
        for spec in &parts {
            let mut it: Map<String, Value> = match spec.get("item").filter(|v| truthy(Some(v))) {
                Some(Value::Object(o)) => o.clone(),
                _ => spec.iter().filter(|(k, _)| *k != "max" && *k != "item").map(|(k, v)| (k.clone(), v.clone())).collect(),
            };
            let nm = [spec.get("name"), it.get("name"), it.get("type")].into_iter().flatten().find(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "FILLER".into());
            it.insert("qty".into(), Value::from(1));
            it.insert("name".into(), Value::String(nm.clone()));
            it.insert("material".into(), Value::String(stock.0.clone()));
            if !stock.1.is_empty() {
                it.insert("gauge".into(), Value::String(stock.1.clone()));
            }
            let out_b = match blanks_for_item(&it, std) {
                Ok(o) => o,
                Err(e) => {
                    let msg = format!("filler {nm}: not built - {}", e.message);
                    if !notes.contains(&msg) {
                        notes.push(msg);
                    }
                    continue;
                }
            };
            let gs = nest_std(std, Some(stock));
            let bl: Vec<Blank> = out_b.blanks.into_iter().filter(|b| piece_fits_stock(b, &gs)).collect();
            if !bl.is_empty() {
                let mut sp = spec.clone();
                sp.insert("name".into(), Value::String(nm));
                out.push((sp, bl));
            }
        }
        out
    };
    let margin = std.cam_num("sheet_margin", 0.125);
    let sep_gap = std.cam_num("separation_gap", 0.125);
    let coil = std.cam_num("coil_width", 60.0);
    let edge = std.cam_num("coil_edge_margin", margin);
    let m = crate::machines::machine_of(std);
    let sheared = |sh: &NestSheet| crate::machines::sheet_is_sheared(m, sh.stock_mode.as_deref(), sh.stock_length, sh.separation_x);
    let bounds: Vec<(f64, f64, f64)> = sheets
        .iter()
        .map(|sh| {
            let top = sh.coil_height.filter(|v| *v != 0.0).or(sh.stock_width.filter(|v| *v != 0.0)).unwrap_or(coil);
            let e_m = if sh.coil_height.is_some_and(|v| v != 0.0) { margin } else { edge };
            match sh.stock_length.filter(|l| *l != 0.0) {
                Some(l) if !sheared(sh) => (l - margin, top, e_m),
                _ => (sh.separation_x - sep_gap, top, e_m),
            }
        })
        .collect();
    let unsheared: Vec<bool> = sheets.iter().map(|sh| sh.stock_length.is_some_and(|l| l != 0.0) && !sheared(sh)).collect();
    let pins: Vec<Value> = job.get("fillers").and_then(Value::as_object).and_then(|f| f.get("pins")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut fs: Vec<crate::filler::FillSheet> = sheets
        .iter_mut()
        .enumerate()
        .map(|(i, sh)| crate::filler::FillSheet { separation_x: sh.separation_x, stock: sh.stock.clone(), index: i, bounds: Some(bounds[i]), placements: &mut sh.placements })
        .collect();
    let (mut placed, fnotes) = crate::filler::fill_sheets(&mut fs, templates, std, &pins);
    drop(fs);
    // stable ids: a hand move keys on them
    for b in &mut placed {
        b.set("pid", format!("fl-{}", b.name));
    }
    for (sh, uns) in sheets.iter_mut().zip(unsheared) {
        for pl in &mut sh.placements {
            if truthy(pl.blank.meta.get("filler")) {
                pl.blank.set("pid", format!("fl-{}", pl.blank.name));
            }
        }
        if uns {
            let right = sh.placements.iter().filter(|p| truthy(p.blank.meta.get("filler"))).map(|p| p.blank.outline.bbox()[2]).fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.max(x))));
            if let Some(r) = right
                && r + sep_gap > sh.separation_x
            {
                sh.separation_x = crate::nest::py_round(r + sep_gap, 4);
            }
        }
    }
    notes.extend(fnotes);
    (placed, notes)
}

/// Run the job: build every item, nest the pieces one stock per sheet. With
/// `skip_failed`, an item the engine refuses or with a piece the table cannot place is
/// left out (listed in `item_errors`, named in the notes); without it the first one
/// refuses the run.
pub fn run_job(job: &Job, std: &Standards, skip_failed: bool) -> Result<JobRun, JobError> {
    run_job_with_errors(job, std, skip_failed).map_err(|e| e.0)
}

/// `run_job`, a refusal carrying the items that failed (every one, when no item can be
/// cut - the page lists them; empty for any other refusal).
pub fn run_job_with_errors(job: &Job, std: &Standards, skip_failed: bool) -> Result<JobRun, (JobError, Vec<ItemError>)> {
    let mut failed = Vec::new();
    run_job_inner(job, std, skip_failed, &mut failed).map_err(|e| (e, failed))
}

fn run_job_inner(job: &Job, std: &Standards, skip_failed: bool, failed: &mut Vec<ItemError>) -> Result<JobRun, JobError> {
    let doc = &job.doc;
    if job.items.is_empty() {
        return Err(JobError::new("job has no items"));
    }
    let items: Vec<Item> = job.items.iter().enumerate().map(|(k, it)| named_item(it, k)).collect();
    // the job's machine and stock laid over the standards (none = the standards as they are)
    let mstd = crate::machines::apply_machine(Some(doc), std).map_err(JobError::new)?;
    let std = &mstd;
    // a recut / reprint: None = the whole job
    let only = parse_only(doc.get("only"))?;
    let mut only_hit: Vec<usize> = Vec::new();
    let mut only_pieces: Vec<(String, Vec<String>)> = Vec::new();
    // the scope filter: cut only the items whose tags match
    let sflt = scope_filter(doc, &items)?;
    let job_gauge = given(doc.get("gauge")).map(py_str);
    let mut run = JobRun { coil_width: std.cam_num("coil_width", 60.0), gauge: job_gauge.clone(), ..Default::default() };
    if let Some(f) = &sflt {
        run.notes.push(scope_filter_note(f, &items));
    }
    let mut materials: Vec<String> = Vec::new();
    let mut stocks: Vec<(String, String)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let item_name = py_str(item.get("name").unwrap_or(&Value::Null));
        if only.as_ref().is_some_and(|o| only_match(o, &item_name, None).is_none()) {
            continue; // not part of this recut
        }
        if sflt.as_ref().is_some_and(|f| !crate::scopes::matches(item, Some(f))) {
            continue; // outside the scope filter
        }
        if is_buyout(item) {
            let name = item.get("name").map(py_str).unwrap_or_else(|| format!("item {}", idx + 1));
            run.notes.push(format!("{name}: BOUGHT OUT - not cut (on the bought-out list)"));
            continue;
        }
        // the spec engine settles the item with the job's defaults first
        let resolved = crate::specs::resolve_item(item, std, Some(doc)).map(|r| r.0).map_err(JobError::new);
        let item = resolved.as_ref().unwrap_or(item);
        let built = resolved.as_ref().map_err(Clone::clone).and_then(|_| segmenting_on(item, doc, std)).and_then(|seg_on| {
            // the builders' own stock checks step aside while segmenting is on
            let _defer = crate::segmenting::deferring(seg_on);
            blanks_for_item(item, std).map(|o| (o, seg_on))
        }).and_then(|(mut out, seg_on)| {
            // segmenting and the fit check read the machine's stock for this item's
            // material and gauge
            let std_item = item_stock_std(item, doc, &out.gauge, std);
            let mut seg_notes = Vec::new();
            if seg_on {
                let (bl, notes) = crate::segmenting::segment_item(std::mem::take(&mut out.blanks), item, Some(doc), &std_item, true).map_err(JobError::stock)?;
                out.blanks = bl;
                seg_notes = notes;
            }
            if skip_failed && !routed(item) {
                let bad: Vec<&Blank> = out.blanks.iter().filter(|b| !piece_fits_stock(b, &std_item)).collect();
                if !bad.is_empty() {
                    return Err(JobError::stock(stock_refusal(item, &bad, &std_item)));
                }
            }
            Ok((out, seg_notes))
        });
        let (mut out, seg_notes) = match built {
            Ok(o) => o,
            Err(e) if skip_failed => {
                run.item_errors.push(item_error(idx, item, &e));
                if let Some(o) = &only {
                    let nm = py_str(item.get("name").unwrap_or(&Value::Null));
                    only_hit.extend(o.iter().enumerate().filter(|(_, en)| en.item == nm).map(|(k, _)| k));
                }
                continue;
            }
            Err(e) => return Err(e),
        };
        if let Some(o) = &only {
            let nm = py_str(item.get("name").unwrap_or(&Value::Null));
            only_pieces.push((nm.clone(), out.blanks.iter().map(|b| b.name.clone()).collect()));
            let (kept, hit) = only_pick(o, &nm, std::mem::take(&mut out.blanks));
            out.blanks = kept;
            only_hit.extend(hit);
            if out.blanks.is_empty() && !routed(item) {
                continue;
            }
        }
        if routed(item)
            && let Err(e) = check_routed(item, &out.blanks, std)
        {
            if !skip_failed {
                return Err(e);
            }
            run.item_errors.push(item_error(idx, item, &e));
            continue;
        }
        if only.is_some() && out.blanks.is_empty() {
            continue;
        }
        let sg = gauge_word(&given(item.get("gauge")).map(py_str).or_else(|| job_gauge.clone()).unwrap_or_else(|| out.gauge.clone()));
        let sm = given(item.get("material")).map(py_str).unwrap_or_else(|| "galvanized".into());
        for b in &mut out.blanks {
            b.meta.insert("stock".into(), Value::Array(vec![Value::String(sm.clone()), Value::String(sg.clone())]));
        }
        if routed(item) {
            // sheared to length on the coil line: never nested or posted
            for b in &mut out.blanks {
                b.set("route", "coil_line");
            }
            let name = item.get("name").map(py_str).unwrap_or_default();
            run.notes.push(format!("{name}: {} piece(s) to the COIL LINE (sheared to length, not cut on the table)", out.blanks.len()));
            run.coil_line.append(&mut out.blanks);
            continue;
        }
        if !stocks.contains(&(sm.clone(), sg.clone())) {
            stocks.push((sm.clone(), sg.clone()));
        }
        if run.gauge.is_none() {
            run.gauge = Some(out.gauge.clone());
        }
        if !materials.contains(&sm) {
            materials.push(sm.clone());
        }
        let name = item.get("name").map(py_str).unwrap_or_default();
        run.notes.push(format!("{name}: {} blank(s), {}", out.blanks.len(), out.describe));
        run.notes.extend(out.warnings.iter().map(|w| format!("WARNING: {w}")));
        run.notes.extend(seg_notes);
        run.blanks.append(&mut out.blanks);
    }
    if let Some(o) = &only {
        only_hit.sort_unstable();
        only_hit.dedup();
        if only_hit.len() < o.len() {
            let names: Vec<String> = items.iter().map(|i| py_str(i.get("name").unwrap_or(&Value::Null))).collect();
            return Err(JobError::new(only_unmatched_message(o, &only_hit, &names, &only_pieces)));
        }
    }
    if !run.item_errors.is_empty() && run.blanks.is_empty() && run.coil_line.is_empty() {
        failed.clone_from(&run.item_errors);
        return Err(JobError { message: items_failed_message(&run.item_errors, items.len()), kind: ErrorKind::ItemsFailed });
    }
    for e in &run.item_errors {
        run.notes.push(format!("NOT CUT ({}): {}", e.kind, e.message));
    }
    if only.is_some() {
        let mut names: Vec<String> = Vec::new();
        for b in &run.blanks {
            let n = b.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        run.notes.push(format!("RECUT / REPRINT: only {} piece(s) of {} item(s) are in this run - the rest of the job is not nested, posted or labelled here", run.blanks.len(), names.len()));
    }
    for (i, b) in run.blanks.iter_mut().enumerate() {
        b.set("pid", format!("p{i}"));
    }
    coil_fit_errors(&run.blanks, std)?;
    // a recut is nested fresh: no hand layout, no remnant
    let layout = doc.get("layout").and_then(Value::as_object).filter(|l| !l.is_empty() && only.is_none());
    let rem = if only.is_none() { start_remnant(doc)? } else { None };
    if run.blanks.is_empty() {
        run.sheets = Vec::new();
    } else if let Some(layout) = layout.filter(|l| run.blanks.iter().all(|b| b.meta.get("pid").and_then(Value::as_str).is_some_and(|p| l.contains_key(p)))) {
        run.sheets = nest_manual(&run.blanks, layout, std).map_err(nest_err)?;
        run.notes.push("manual nest layout in effect".into());
        check_one_stock_per_sheet(&run.sheets)?;
        if let Some(rem) = &rem {
            remnant_hand_layout(&mut run.sheets, rem, std)?;
        }
    } else {
        if layout.is_some() {
            run.notes.push("WARNING: manual layout ignored - items changed; re-nested automatically".into());
        }
        if let Some(rem) = &rem {
            let (sheets, coil, note) = nest_on_remnant(&run.blanks, &stocks, std, rem)?;
            run.sheets = sheets;
            run.coil_width = coil;
            run.notes.push(note);
        } else {
            (run.sheets, run.coil_width) = nest_stocks(&run.blanks, &stocks, std)?;
        }
    }
    for sh in &mut run.sheets {
        if sh.stock.is_none()
            && let Some(p) = sh.placements.first()
        {
            sh.stock = Some(stock_key(&p.blank));
        }
    }
    // each sheet tagged with the machine stock it is cut from
    crate::machines::finish_sheet_stock(&mut run.sheets, |sh| nest_std(std, sh.stock.as_ref()));
    // filler parts into each sheet's scrap - never a longer sheet; off by default
    if only.is_none() && crate::filler::job_fillers(doc, std).0 {
        let (fillers, fnotes) = fill_scrap(doc, std, &mut run.sheets);
        run.blanks.extend(fillers);
        run.notes.extend(fnotes);
    }
    if stocks.len() > 1 {
        run.notes.push(stock_note(&run.sheets));
    }
    for (sm, sg) in &stocks {
        if feed_fallback(std, sm, sg) {
            run.notes.push(format!(
                "WARNING: {sg} ga {sm} has no feed in the standards - its sheets run at the default feed F{}; add its feed (Shop Standards) and VERIFY on a test cut",
                fmt_g(std.cam_num("default_feed", 225.0))
            ));
        }
    }
    let mats = std.block("materials");
    let mut total = 0.0;
    for b in &run.blanks {
        let mat = b.meta.get("material").map(py_str).unwrap_or_else(|| "galvanized".into());
        let gauge = b.meta.get("item").and_then(|i| i.get("gauge")).map(py_str).unwrap_or_default();
        let lb = mats.get(&mat).and_then(|m| m.get("gauges")).and_then(|g| g.get(&gauge)).and_then(|g| g.get("lb_sqft")).filter(|v| truthy(Some(v))).and_then(as_f64);
        if let Some(lb) = lb {
            total += blank_net_area(b) / 144.0 * lb;
        }
    }
    if total != 0.0 {
        run.notes.push(format!("metal weight: {total:.1} lb (blanks, w/ allowances)"));
    }
    for b in &run.blanks {
        if let Some(n) = b.meta.get("coil_edge_corner_note").filter(|v| truthy(Some(v))).map(py_str) {
            let w = format!("WARNING: {n}");
            if !run.notes.contains(&w) {
                run.notes.push(w);
            }
        }
    }
    run.material = materials.first().cloned().unwrap_or_else(|| "galvanized".into());
    run.std = Some(mstd.clone());
    Ok(run)
}
