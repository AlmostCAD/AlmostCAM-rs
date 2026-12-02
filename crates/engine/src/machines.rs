//! Machine files: a cutting machine described by data, not by code.
//!
//! A machine is one JSON object: how its programs are written (header, footer, beam on
//! and off, rapid / line / arc words, absolute or incremental, arc centres, decimals,
//! units, line numbers, comments, kerf codes, park, G-code or DXF), what stock it cuts
//! (the coil, fixed sheets per material and gauge, or sheets blanked to length on a coil
//! line), its margins and part gap, how a sheet is sheared off, and its cut options
//! (leads, holes first, directions, hole and segment speeds, kerf).
//!
//! The engine ships neutral stand-in machines (`data/machines/*.json`); a shop's own live
//! in the standards' `machines` block, keyed by id, where `{"extends": "<id>", ...}`
//! copies a machine and overrides only what it names (objects merge, anything else
//! replaces). A value a machine leaves out is read from the standards' `cam` block.
//!
//! [`apply_machine`] gives the standards a job runs with: the machine's stock numbers laid
//! over `cam` (coil width = sheet width, nest limit = sheet length less the margin,
//! margins, part gap, park), the old `cam` kept as `_cam_base`, the machine itself under
//! `_machine`. Everything downstream already reads those `cam` keys. No machine = the
//! standards untouched.

use crate::job::{fmt_g, num_value};
use crate::nest::{NestSheet, py_round};
use crate::patterns::face_split::py_repr;
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards, as_f64, truthy};
use serde_json::{Map, Value};

/// The stock modes a machine may offer.
pub const STOCK_MODES: [&str; 3] = ["coil", "sheet", "coil_sheet"];

/// The shipped stand-in machines, in file-name order.
const BUILTIN: [&str; 3] = [include_str!("../data/machines/dxf-a.json"), include_str!("../data/machines/plasma-a.json"), include_str!("../data/machines/plasma-b.json")];

/// `base` with `over` laid on it (objects merge key by key, anything else replaces).
pub fn deep_merge(base: &Value, over: &Obj) -> Value {
    let mut out = base.as_object().cloned().unwrap_or_default();
    for (k, v) in over {
        match (out.get(k), v) {
            (Some(Value::Object(b)), Value::Object(o)) => {
                let merged = deep_merge(&Value::Object(b.clone()), o);
                out.insert(k.clone(), merged);
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// The machines as an ordered list of (id, machine).
pub type Machines = Vec<(String, Value)>;

fn put(ms: &mut Machines, id: &str, m: Value) {
    match ms.iter_mut().find(|(k, _)| k == id) {
        Some(slot) => slot.1 = m,
        None => ms.push((id.to_string(), m)),
    }
}

fn get<'a>(ms: &'a Machines, id: &str) -> Option<&'a Value> {
    ms.iter().find(|(k, _)| k == id).map(|(_, m)| m)
}

/// The shipped machines, by id.
pub fn builtin_machines() -> Machines {
    BUILTIN
        .iter()
        .map(|t| {
            let mut d: Value = serde_json::from_str(t).expect("a shipped machine file is valid JSON");
            let id = py_str(&d["id"]);
            let o = d.as_object_mut().expect("a machine file is an object");
            o.insert("id".into(), Value::String(id.clone()));
            o.entry("_source").or_insert_with(|| Value::String("builtin".into()));
            (id, d)
        })
        .collect()
}

/// The shipped machines, then the standards' own `machines` block over them: an entry
/// with "extends" starts from that machine, one with a shipped machine's id replaces it
/// field by field. An "extends" naming no machine is refused.
pub fn all_machines(std: &Standards) -> Result<Machines, String> {
    let mut ms = builtin_machines();
    let mut pending: Vec<(String, Obj)> = std
        .block("machines")
        .iter()
        .filter(|(k, v)| !k.starts_with('_') && v.is_object())
        .map(|(k, v)| (k.clone(), v.as_object().cloned().unwrap_or_default()))
        .collect();
    for _ in 0..=pending.len() {
        let mut left = Vec::new();
        for (mid, d) in &pending {
            let parent = match d.get("extends").filter(|v| truthy(Some(v))) {
                Some(p) => Some(py_str(p)),
                None => get(&ms, mid).map(|_| mid.clone()),
            };
            if let Some(p) = &parent
                && get(&ms, p).is_none()
            {
                left.push((mid.clone(), d.clone()));
                continue;
            }
            let base = parent.as_ref().and_then(|p| get(&ms, p)).cloned().unwrap_or_else(|| Value::Object(Map::new()));
            let own: Obj = d.iter().filter(|(k, _)| *k != "extends").map(|(k, v)| (k.clone(), v.clone())).collect();
            let mut m = deep_merge(&base, &own);
            let o = m.as_object_mut().expect("merged machine");
            o.insert("id".into(), Value::String(mid.clone()));
            o.insert("_source".into(), Value::String("standards".into()));
            if let Some(p) = parent.filter(|p| p != mid) {
                o.insert("_extends".into(), Value::String(p));
            }
            put(&mut ms, mid, m);
        }
        if left.is_empty() {
            break;
        }
        if left.len() == pending.len() {
            let names: Vec<String> = left.iter().map(|(m, d)| format!("{m} (extends {})", py_repr(d.get("extends").unwrap_or(&Value::Null)))).collect();
            return Err(format!("machine file: {} - that machine does not exist; fix the \"extends\" name", names.join(", ")));
        }
        pending = left;
    }
    Ok(ms)
}

fn obj<'a>(v: &'a Value, key: &str) -> &'a Obj {
    static EMPTY: std::sync::LazyLock<Obj> = std::sync::LazyLock::new(Obj::new);
    v.get(key).and_then(Value::as_object).unwrap_or(&EMPTY)
}

/// `m.get(key)` when it is truthy.
fn word<'a>(m: &'a Value, key: &str) -> Option<&'a Value> {
    m.get(key).filter(|v| truthy(Some(v)))
}

fn label_of(m: &Value) -> String {
    word(m, "label").or_else(|| m.get("id")).map(py_str).unwrap_or_default()
}

/// A machine's stock choices.
fn options(m: &Value) -> Vec<Value> {
    obj(m, "stock").get("options").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// One summary of a machine for the person picking it: id, label, process, output,
/// extension, its stock choices with their sizes, leads, order, kerf, hole speed, shear.
pub fn machine_summary(m: &Value, std: &Standards) -> Result<Value, String> {
    let mut stocks = Vec::new();
    for s in options(m) {
        let r = stock_numbers(m, &s, std, None, None)?;
        stocks.push(serde_json::json!({"id": s.get("id").cloned().unwrap_or(Value::Null), "label": stock_label(&s, &r), "mode": r.mode, "width": r.width, "length": r.length}));
    }
    let cut = obj(m, "cut");
    let lead = |k: &str| cut.get(k).and_then(|l| l.get("type")).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "none".into());
    let output = m.get("output").map(py_str).unwrap_or_else(|| "gcode".into());
    let ext = word(m, "file_ext").map(py_str).unwrap_or_else(|| if m.get("output").and_then(Value::as_str) == Some("dxf") { ".dxf".into() } else { ".nc".into() });
    let default = obj(m, "stock").get("default").filter(|v| truthy(Some(v))).cloned().or_else(|| stocks.first().map(|s| s["id"].clone())).unwrap_or(Value::Null);
    let hsf = cut.get("hole_speed_factor").filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(1.0);
    Ok(serde_json::json!({
        "id": m["id"],
        "label": label_of(m),
        "process": m.get("process").cloned().unwrap_or(Value::String(String::new())),
        "output": if m.get("output").is_some() { m["output"].clone() } else { Value::String(output) },
        "file_ext": ext,
        "default_stock": default,
        "stocks": stocks,
        "lead_in": lead("lead_in"),
        "lead_out": lead("lead_out"),
        "order": cut.get("order").cloned().unwrap_or(Value::String("part".into())),
        "kerf": obj(m, "kerf").get("mode").cloned().unwrap_or(Value::String("off".into())),
        "hole_speed_factor": hsf,
        "shear": obj(m, "shear").get("mode").cloned().unwrap_or(Value::String("always".into())),
        "verify": truthy(m.get("_verify")),
        "note": m.get("_note").cloned().unwrap_or(Value::String(String::new())),
    }))
}

/// Every machine's summary, in order.
pub fn machine_list(std: &Standards) -> Result<Vec<Value>, String> {
    all_machines(std)?.iter().map(|(_, m)| machine_summary(m, std)).collect()
}

/// A stock choice as a person reads it: its own label, else its size.
pub fn stock_label(s: &Value, r: &StockNums) -> String {
    if let Some(l) = word(s, "label") {
        return py_str(l);
    }
    match r.mode.as_str() {
        "coil" => format!("{}\" coil", fmt_g(r.width)),
        "coil_sheet" => format!("{}\" coil, sheets cut to length (max {}\")", fmt_g(r.width), fmt_g(r.length)),
        _ => format!("{} x {} sheet", fmt_g(r.width), fmt_g(r.length)),
    }
}

/// The machine a job names (`machine`, else `cam.machine`), or `None`.
pub fn resolve_machine(job: Option<&Obj>, std: &Standards) -> Result<Option<Value>, String> {
    let mut mid = job.and_then(|j| j.get("machine")).cloned().unwrap_or(Value::Null);
    if mid.is_null() || mid.as_str() == Some("") {
        mid = std.cam().get("machine").cloned().unwrap_or(Value::Null);
    }
    if !truthy(Some(&mid)) {
        return Ok(None);
    }
    let ms = all_machines(std)?;
    match get(&ms, &py_str(&mid)) {
        Some(m) => Ok(Some(m.clone())),
        None => {
            let mut ids: Vec<&str> = ms.iter().map(|(k, _)| k.as_str()).collect();
            ids.sort_unstable();
            Err(format!("machine {} is not set up - pick one of: {}", py_repr(&mid), ids.join(", ")))
        }
    }
}

/// The stock a job picked (`choice`), else the machine's default, else its first; a
/// choice the machine does not offer is refused.
pub fn pick_stock(m: &Value, choice: Option<&Value>) -> Result<Value, String> {
    let opts = options(m);
    if opts.is_empty() {
        return Ok(serde_json::json!({"id": "coil", "mode": "coil"}));
    }
    let choice = choice.filter(|v| truthy(Some(v)));
    let want = choice.or_else(|| obj(m, "stock").get("default").filter(|v| truthy(Some(v))));
    if let Some(w) = want
        && let Some(s) = opts.iter().find(|s| s.get("id") == Some(w))
    {
        return Ok(s.clone());
    }
    if let Some(c) = choice {
        let ids: Vec<String> = opts.iter().map(|s| py_str(s.get("id").unwrap_or(&Value::Null))).collect();
        return Err(format!("{} has no stock {} - pick one of: {}", label_of(m), py_repr(c), ids.join(", ")));
    }
    Ok(opts[0].clone())
}

/// The first of `vals` that is given (not null, not ""), as a number.
fn first_num(vals: &[Option<&Value>]) -> Option<f64> {
    vals.iter().flatten().find(|v| !v.is_null() && v.as_str() != Some("")).and_then(|v| as_f64(v))
}

/// A stock's size for one material + gauge: the first `sizes` entry whose lists take
/// them (an entry without a list takes every one), else nothing.
fn size_for(s: &Value, material: Option<&str>, gauge: Option<&str>) -> Obj {
    for z in s.get("sizes").and_then(Value::as_array).into_iter().flatten() {
        let list = |k: &str| z.get(k).and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| a.iter().map(py_str).collect::<Vec<_>>());
        let (mats, gas) = (list("materials"), list("gauges"));
        if let (Some(ms), Some(m)) = (&mats, material)
            && !ms.iter().any(|x| x == m)
        {
            continue;
        }
        if let (Some(gs), Some(g)) = (&gas, gauge)
            && !gs.iter().any(|x| x == g)
        {
            continue;
        }
        if (mats.is_some() && material.is_none()) || (gas.is_some() && gauge.is_none()) {
            continue;
        }
        return z.as_object().cloned().unwrap_or_default();
    }
    Obj::new()
}

/// Every number the nest needs for one stock, in inches.
#[derive(Clone, Debug, PartialEq)]
pub struct StockNums {
    pub mode: String,
    pub width: f64,
    pub length: f64,
    pub margin: f64,
    pub edge_margin: f64,
    pub part_gap: f64,
    pub max_nest_x: f64,
    pub round_up: f64,
    pub trim: f64,
}

impl StockNums {
    pub fn to_value(&self) -> Value {
        serde_json::json!({"mode": self.mode, "width": self.width, "length": self.length, "margin": self.margin,
            "edge_margin": self.edge_margin, "part_gap": self.part_gap, "max_nest_x": self.max_nest_x,
            "round_up": self.round_up, "trim": self.trim})
    }

    pub fn of(v: &Value) -> Option<Self> {
        let n = |k: &str| v.get(k).and_then(as_f64);
        Some(Self {
            mode: v.get("mode")?.as_str()?.to_string(),
            width: n("width")?,
            length: n("length")?,
            margin: n("margin")?,
            edge_margin: n("edge_margin")?,
            part_gap: n("part_gap")?,
            max_nest_x: n("max_nest_x")?,
            round_up: n("round_up")?,
            trim: n("trim")?,
        })
    }
}

/// The numbers of stock `s` on machine `m` (for one material + gauge when the stock lists
/// sizes): the size entry, the stock, the machine's stock block, then `cam`.
pub fn stock_numbers(m: &Value, s: &Value, std: &Standards, material: Option<&str>, gauge: Option<&str>) -> Result<StockNums, String> {
    let cam = std.cam();
    let st = obj(m, "stock");
    let z = size_for(s, material, gauge);
    let mode = s.get("mode").map(py_str).unwrap_or_else(|| "coil".into());
    if !STOCK_MODES.contains(&mode.as_str()) {
        return Err(format!("{}: stock mode {} - use one of {}", py_str(&m["id"]), py_repr(&Value::String(mode)), STOCK_MODES.join(", ")));
    }
    let margin = first_num(&[z.get("margin"), s.get("margin"), st.get("margin"), cam.get("sheet_margin")]).unwrap_or(0.125);
    let edge = match first_num(&[z.get("edge_margin"), s.get("edge_margin"), st.get("edge_margin")]) {
        Some(e) => e,
        None => {
            let unset = |v: Option<&Value>| v.is_none_or(Value::is_null);
            if mode == "coil" && unset(s.get("margin")) && unset(st.get("margin")) { first_num(&[cam.get("coil_edge_margin")]).unwrap_or(margin) } else { margin }
        }
    };
    let gap = first_num(&[z.get("part_gap"), s.get("part_gap"), st.get("part_gap"), cam.get("part_gap")]).unwrap_or(0.25);
    let width = first_num(&[z.get("width"), s.get("width"), cam.get("coil_width")]).unwrap_or(60.0);
    let (length, max_x) = match mode.as_str() {
        "coil" => {
            let l = first_num(&[z.get("max_nest_x"), s.get("max_nest_x"), cam.get("max_nest_x")]).unwrap_or(118.0);
            (l, l)
        }
        "sheet" => {
            let l = first_num(&[z.get("length"), s.get("length")]).unwrap_or(120.0);
            (l, l - margin)
        }
        _ => {
            // the coil line blanks each sheet to the nest's length
            let l = first_num(&[z.get("max_length"), s.get("max_length")]).unwrap_or(120.0);
            (l, l - margin)
        }
    };
    Ok(StockNums {
        mode,
        width,
        length,
        margin,
        edge_margin: edge,
        part_gap: gap,
        max_nest_x: max_x,
        round_up: first_num(&[s.get("round_up"), st.get("round_up")]).unwrap_or(0.0625),
        trim: first_num(&[s.get("trim"), st.get("trim")]).unwrap_or(0.0),
    })
}

fn cam_overlay(m: &Value, nums: &StockNums, cam: &Obj) -> Obj {
    let mut c = cam.clone();
    c.insert("coil_width".into(), num_value(nums.width));
    c.insert("sheet_margin".into(), num_value(nums.margin));
    c.insert("coil_edge_margin".into(), num_value(nums.edge_margin));
    c.insert("part_gap".into(), num_value(nums.part_gap));
    c.insert("max_nest_x".into(), num_value(nums.max_nest_x));
    let park = obj(m, "park");
    for (k, ck) in [("x", "park_x"), ("y", "park_y")] {
        if let Some(v) = park.get(k).filter(|v| !v.is_null()).and_then(as_f64) {
            c.insert(ck.into(), num_value(v));
        }
    }
    c
}

/// The machine a standards file carries (`_machine`), if any.
pub fn machine_of(std: &Standards) -> Option<&Value> {
    std.data.get("_machine").filter(|v| truthy(Some(v)))
}

/// The `cam` block before a machine was laid over it.
pub fn cam_base(std: &Standards) -> &Obj {
    std.data.get("_cam_base").and_then(Value::as_object).filter(|o| !o.is_empty()).unwrap_or_else(|| std.cam())
}

/// The standards a job runs with on its machine (see the module doc). Idempotent: a
/// standards file that already carries this job's machine and stock comes back as it
/// is. No machine = `std` itself.
pub fn apply_machine(job: Option<&Obj>, std: &Standards) -> Result<Standards, String> {
    let Some(m) = resolve_machine(job, std)? else { return Ok(std.clone()) };
    let choice = job.and_then(|j| j.get("stock"));
    let s = pick_stock(&m, choice)?;
    if let Some(cur) = machine_of(std)
        && cur.get("id") == m.get("id")
        && cur.get("_stock") == s.get("id")
    {
        return Ok(std.clone());
    }
    let nums = stock_numbers(&m, &s, std, None, None)?;
    let base = std.cam().clone();
    let mut data = std.data.as_object().cloned().unwrap_or_default();
    data.insert("cam".into(), Value::Object(cam_overlay(&m, &nums, &base)));
    data.insert("_cam_base".into(), Value::Object(base));
    let mut mm = m.as_object().cloned().unwrap_or_default();
    mm.insert("_stock".into(), s.get("id").cloned().unwrap_or(Value::Null));
    mm.insert("_stock_def".into(), s);
    mm.insert("_stock_nums".into(), nums.to_value());
    data.insert("_machine".into(), Value::Object(mm));
    Ok(Standards { data: Value::Object(data) })
}

/// The standards one (material, gauge) stock group nests with: a stock whose `sizes` name
/// this material / gauge gets that size; otherwise `std`.
pub fn group_std(std: &Standards, material: Option<&str>, gauge: Option<&str>) -> Standards {
    let Some(m) = machine_of(std) else { return std.clone() };
    let s = m.get("_stock_def").cloned().unwrap_or(Value::Null);
    if !truthy(s.get("sizes")) {
        return std.clone();
    }
    let base = cam_base(std).clone();
    let mut bdata = std.data.as_object().cloned().unwrap_or_default();
    bdata.insert("cam".into(), Value::Object(base.clone()));
    let Ok(nums) = stock_numbers(m, &s, &Standards { data: Value::Object(bdata) }, material, gauge) else { return std.clone() };
    if m.get("_stock_nums").and_then(StockNums::of).as_ref() == Some(&nums) {
        return std.clone();
    }
    let mut data = std.data.as_object().cloned().unwrap_or_default();
    data.insert("cam".into(), Value::Object(cam_overlay(m, &nums, &base)));
    let mut mm = m.as_object().cloned().unwrap_or_default();
    mm.insert("_stock_nums".into(), nums.to_value());
    data.insert("_machine".into(), Value::Object(mm));
    Standards { data: Value::Object(data) }
}

/// Each sheet tagged with the stock it is cut from: mode, width and length (a fixed
/// sheet's own length; a coil-line sheet's length = the nest rounded up to the line's
/// step plus its trim, never past the most it cuts). `std_for(sheet)` gives the
/// standards that nested it. Coil sheets keep no length (the separation cut is it); a
/// sheet cut from a saved remnant is the remnant's width, and on a sheet machine its
/// length.
pub fn finish_sheet_stock(sheets: &mut [NestSheet], std_for: impl Fn(&NestSheet) -> Standards) {
    for sh in sheets.iter_mut() {
        let st = std_for(sh);
        let Some(nums) = machine_of(&st).and_then(|m| m.get("_stock_nums")).and_then(StockNums::of) else { continue };
        if let Some(rem) = sh.remnant.clone() {
            sh.stock_width = Some(rem.w);
            if matches!(nums.mode.as_str(), "sheet" | "coil_sheet") {
                sh.stock_mode = Some("sheet".into());
                sh.stock_length = Some(rem.len);
            } else {
                sh.stock_mode = Some(nums.mode.clone());
            }
            continue;
        }
        sh.stock_mode = Some(nums.mode.clone());
        sh.stock_width = Some(nums.width);
        if nums.mode == "sheet" {
            sh.stock_length = Some(nums.length);
        } else if nums.mode == "coil_sheet" {
            let mut need = sh.separation_x + nums.trim;
            if nums.round_up > 0.0 {
                need = (need / nums.round_up - 1e-9).ceil() * nums.round_up;
            }
            sh.stock_length = Some(nums.length.min(py_round(need, 4)));
        }
    }
}

/// Does this machine cut the sheet free with a separation / shear cut? `shear.mode`
/// always | never | conditional (`min_remaining` left on the sheet); no mode = the coil
/// always, fixed sheets never. No machine = the coil, always.
pub fn sheet_is_sheared(m: Option<&Value>, stock_mode: Option<&str>, stock_length: Option<f64>, separation_x: f64) -> bool {
    let Some(m) = m else { return true };
    let sh = obj(m, "shear");
    let mode = match sh.get("mode").filter(|v| truthy(Some(v))) {
        Some(v) => py_str(v),
        None => {
            if stock_mode.is_none_or(|s| s.is_empty() || s == "coil") {
                "always".into()
            } else {
                "never".into()
            }
        }
    };
    if mode == "never" {
        return false;
    }
    if mode == "conditional"
        && let Some(len) = stock_length.filter(|l| *l != 0.0)
    {
        let left = len - separation_x;
        return left >= sh.get("min_remaining").filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(0.0);
    }
    true
}

/// What the job's machine cuts from, in shop words: "coil" (no machine), "48" x 96"
/// sheets" on a fixed-sheet machine, or "coil-line sheets".
pub fn stock_word(std: &Standards) -> String {
    let nums = machine_of(std).and_then(|m| m.get("_stock_nums")).and_then(StockNums::of);
    match nums {
        Some(n) if n.mode == "sheet" && n.length != 0.0 => format!("{} x {} sheets", crate::blank::shop_inches(n.width), crate::blank::shop_inches(n.length)),
        Some(n) if n.mode == "coil_sheet" => "coil-line sheets".into(),
        _ => "coil".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_machines_name_no_maker() {
        let ms = builtin_machines();
        let ids: Vec<&str> = ms.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(ids, ["dxf-a", "plasma-a", "plasma-b"]);
    }

    #[test]
    fn no_machine_leaves_the_standards_untouched() {
        let std = Standards::neutral();
        let out = apply_machine(None, &std).unwrap();
        assert_eq!(out.data, std.data);
    }
}
