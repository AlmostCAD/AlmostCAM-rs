//! The machine post: one writer, any dialect, driven by a machine file.
//!
//! [`MachinePost`] writes a sheet's program from the words its machine file gives
//! (`engine::machines`, `data/machines/*.json`):
//!
//! ```text
//! codes.header / footer         lines; tokens {feed} {park} {sheet} {stock}
//! codes.sheet_start / end       lines before / after the cuts
//! codes.rapid / line            "G00X{x}Y{y}" ...
//! codes.arc_cw / arc_ccw        "G02X{x}Y{y}I{i}J{j}" ...
//! codes.circle_cw / circle_ccw  a full circle in one block; none -> full_circle
//!                               two_halves, else one arc block ending at its start
//! codes.beam_on / beam_off      "M03" / "M05"
//! codes.kerf_left / right / off "G41" / "G42" / "G40"
//! codes.feed                    "F{feed}" - written when the feed changes
//! codes.dwell                   "G04P{sec}" - after the pierce (cut.pierce_dwell_s)
//! codes.comment                 "({text})" - only with comments.on
//! positioning                   absolute | incremental (X / Y as moves)
//! arc_centers                   incremental (I / J from the arc start) | absolute
//! units                         inch | mm (every length and feed x 25.4)
//! decimals                      digits after the point
//! line_numbers                  {on, prefix, start, step, sep}
//! output                        gcode | dxf (geometry only, nominal)
//! shear.mode                    always | never | conditional (+ min_remaining)
//! ```
//!
//! The stand-in coil table (`plasma-a`) through this writer is the table post's program
//! byte for byte.

use crate::toolpath::{CutOp, cut_options, separation_ops, sheet_toolpath};
use crate::{Sheet, TablePost};
use almostcam_engine::geometry::{Arc, Entity, Line, Pt, oriented_entities};
use almostcam_engine::job::fmt_g;
use almostcam_engine::machines::sheet_is_sheared;
use almostcam_engine::nest::py_round;
use almostcam_engine::notch::coil_edge_walk_paths;
use almostcam_engine::overkill::{dedupe_entities, tol_of};
use almostcam_engine::patterns::face_split::py_repr;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::standards::{Obj, Standards, as_f64, truthy};
use serde_json::Value;

/// A post built from a machine definition.
#[derive(Clone, Debug)]
pub struct MachinePost {
    /// The standards' numbers (feed, park, coil, decimals) the machine runs at.
    pub base: TablePost,
    pub machine: Value,
    pub label: String,
    pub output: String,
    pub file_ext: String,
    codes: Obj,
    incremental: bool,
    abs_centers: bool,
    scale: f64,
    ln: Option<(String, i64, i64, String)>,
    comments: bool,
    eol: String,
}

/// A feed value as a program can take it, or the sentence naming where it came from.
pub fn check_feed(value: &Value, where_: &str) -> Result<f64, String> {
    let f = match value {
        Value::Bool(_) | Value::Null => None,
        Value::String(s) => py_float(s),
        v => as_f64(v),
    };
    let shown = if matches!(value, Value::Bool(_)) { "None".to_string() } else { py_repr(value) };
    let Some(f) = f else {
        return Err(format!("{where_}: {shown} is not a feed rate - type the inches a minute the table cuts at, like 180"));
    };
    if !f.is_finite() || f <= 0.0 {
        return Err(format!("{where_}: {shown} is not a feed rate - it must be more than 0 inches a minute, like 180"));
    }
    Ok(f)
}

/// Python's `float(text)`.
fn py_float(s: &str) -> Option<f64> {
    let t = s.trim().replace('_', "");
    match t.to_lowercase().trim_start_matches(['+', '-']) {
        "inf" | "infinity" => return Some(if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }),
        "nan" => return Some(f64::NAN),
        _ => {}
    }
    t.parse().ok()
}

/// The machine's own feed for this material and gauge, if its file has one: `feeds`
/// {material: {gauge: f}} or {gauge: f}, then `feeds.default`.
pub fn machine_feed(m: &Value, material: Option<&str>, gauge: Option<&str>) -> Option<Value> {
    let feeds = m.get("feeds").and_then(Value::as_object).filter(|f| !f.is_empty())?;
    let mat = feeds.get(material.filter(|m| !m.is_empty()).unwrap_or("galvanized"));
    if let (Some(Value::Object(mt)), Some(g)) = (mat, gauge)
        && let Some(v) = mt.get(g).filter(|v| !v.is_null())
    {
        return Some(v.clone());
    }
    if let Some(g) = gauge
        && let Some(v) = feeds.get(g).filter(|v| !v.is_null() && !v.is_object())
    {
        return Some(v.clone());
    }
    feeds.get("default").filter(|v| !v.is_null()).cloned()
}

/// Python's `f"{v:.{dec}f}"` with a negative zero ("-0.000") written as zero.
fn clean(v: f64, dec: usize) -> String {
    let s = format!("{v:.dec$}");
    if dec > 0 && s.strip_prefix("-0.").is_some_and(|r| r.len() == dec && r.chars().all(|c| c == '0')) { s[1..].to_string() } else { s }
}

fn tok(tpl: &str, kw: &[(&str, &str)]) -> String {
    let mut out = tpl.to_string();
    for (k, v) in kw {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// What a post is drawing as it goes: where the beam is, the feed in force, the piece
/// last named.
struct State {
    pos: Pt,
    feed: Option<f64>,
    last_part: Option<String>,
}

impl MachinePost {
    /// The post for a sheet of `gauge` / `material` on `machine`: the job's feed, else the
    /// machine's own, else the standards' (as the table post reads them).
    pub fn new(std: &Standards, machine: &Value, feed: Option<f64>, gauge: Option<&str>, material: Option<&str>) -> Result<Self, String> {
        let m = machine;
        let id = py_str(m.get("id").unwrap_or(&Value::Null));
        let own = if feed.is_none() { machine_feed(m, material, gauge) } else { None };
        let feed = match &own {
            Some(v) => Some(check_feed(v, &format!("machine {id} feeds"))?),
            None => feed,
        };
        let mut base = TablePost::new(std, feed, gauge, material)?;
        if let Some(d) = m.get("decimals").filter(|v| !v.is_null()).and_then(as_f64) {
            base.dec = d as usize;
        }
        let text = |k: &str, d: &str| m.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| d.to_string());
        let output = text("output", "gcode");
        let ln = m.get("line_numbers").and_then(Value::as_object).cloned().unwrap_or_default();
        let lnum = |k: &str, d: i64| ln.get(k).and_then(as_f64).map(|f| f as i64).unwrap_or(d);
        let lword = |k: &str, d: &str| ln.get(k).map(py_str).unwrap_or_else(|| d.to_string());
        Ok(Self {
            label: m.get("label").filter(|v| truthy(Some(v))).or_else(|| m.get("id")).map(py_str).unwrap_or_default(),
            file_ext: text("file_ext", if output == "dxf" { ".dxf" } else { ".nc" }),
            output,
            codes: m.get("codes").and_then(Value::as_object).cloned().unwrap_or_default(),
            incremental: text("positioning", "absolute") == "incremental",
            abs_centers: text("arc_centers", "incremental") == "absolute",
            scale: if text("units", "inch") == "mm" { 25.4 } else { 1.0 },
            ln: truthy(ln.get("on")).then(|| (lword("prefix", "N"), lnum("start", 10), lnum("step", 10), lword("sep", " "))),
            comments: truthy(m.get("comments").and_then(|c| c.get("on"))),
            eol: text("eol", "\n"),
            base,
            machine: m.clone(),
        })
    }

    pub fn feed(&self) -> f64 {
        self.base.feed
    }

    fn code(&self, key: &str) -> Option<String> {
        self.codes.get(key).filter(|v| truthy(Some(v))).map(py_str)
    }

    fn code_or(&self, key: &str, default: &str) -> String {
        match self.codes.get(key) {
            None => default.to_string(),
            Some(v) => py_str(v),
        }
    }

    fn n(&self, v: f64) -> String {
        clean(v * self.scale, self.base.dec)
    }

    fn feed_word(&self, f: f64) -> String {
        if self.scale == 1.0 { fmt_g(f) } else { fmt_g(py_round(f * self.scale, 3)) }
    }

    fn xy(&self, st: &State, p: Pt) -> (String, String) {
        if !self.incremental {
            return (self.n(p.x), self.n(p.y));
        }
        // the moves between rounded absolute positions: no drift
        let r = 10f64.powi(self.base.dec as i32);
        let q = |v: f64| (v * self.scale * r).round_ties_even();
        let dx = (q(p.x) - q(st.pos.x)) / r;
        let dy = (q(p.y) - q(st.pos.y)) / r;
        (clean(dx, self.base.dec), clean(dy, self.base.dec))
    }

    fn ij(&self, st: &State, c: Pt) -> (String, String) {
        if self.abs_centers { (self.n(c.x), self.n(c.y)) } else { (self.n(c.x - st.pos.x), self.n(c.y - st.pos.y)) }
    }

    fn rapid(&self, lines: &mut Vec<String>, st: &mut State, p: Pt) {
        let (x, y) = self.xy(st, p);
        lines.push(tok(&self.code_or("rapid", "G00X{x}Y{y}"), &[("x", &x), ("y", &y)]));
        st.pos = p;
    }

    fn feed_to(&self, lines: &mut Vec<String>, st: &mut State, f: f64) {
        if st.feed.is_none_or(|c| (f - c).abs() > 1e-9) {
            if let Some(code) = self.code("feed") {
                lines.push(tok(&code, &[("feed", &self.feed_word(f))]));
            }
            st.feed = Some(f);
        }
    }

    fn mv(&self, lines: &mut Vec<String>, st: &mut State, e: &Entity, f: f64) {
        self.feed_to(lines, st, f);
        let a = match e {
            Entity::Line(l) => {
                let (x, y) = self.xy(st, l.b);
                lines.push(tok(&self.code_or("line", "G01X{x}Y{y}"), &[("x", &x), ("y", &y)]));
                st.pos = l.b;
                return;
            }
            Entity::Arc(a) => a,
        };
        let ccw = a.sweep_deg() > 0.0;
        if (a.sweep_deg().abs() - 360.0).abs() < 1e-6 {
            if let Some(code) = self.code(if ccw { "circle_ccw" } else { "circle_cw" }) {
                let (i, j) = self.ij(st, a.center);
                lines.push(tok(&code, &[("i", &i), ("j", &j)]));
                return;
            }
            if self.machine.get("full_circle").filter(|v| truthy(Some(v))).map(py_str).as_deref() == Some("two_halves") {
                let h = a.start_deg + a.sweep_deg() / 2.0;
                self.mv(lines, st, &Arc::new(a.center, a.radius, a.start_deg, h).into(), f);
                self.mv(lines, st, &Arc::new(a.center, a.radius, h, a.end_deg).into(), f);
                return;
            }
            // else one ordinary arc block whose end is its start
        }
        let (i, j) = self.ij(st, a.center);
        let p1 = a.end();
        let (x, y) = self.xy(st, p1);
        let code = self.code_or(if ccw { "arc_ccw" } else { "arc_cw" }, if ccw { "G03X{x}Y{y}I{i}J{j}" } else { "G02X{x}Y{y}I{i}J{j}" });
        lines.push(tok(&code, &[("x", &x), ("y", &y), ("i", &i), ("j", &j)]));
        st.pos = p1;
    }

    fn comment(&self, lines: &mut Vec<String>, text: &str) {
        if self.comments
            && let Some(code) = self.code("comment")
        {
            let t = text.replace('(', "[").replace(')', "]");
            lines.push(tok(&code, &[("text", &t)]));
        }
    }

    fn op(&self, lines: &mut Vec<String>, st: &mut State, op: &CutOp) {
        if !op.part.is_empty() && st.last_part.as_deref() != Some(op.part.as_str()) {
            self.comment(lines, &op.part);
            st.last_part = Some(op.part.clone());
        }
        self.rapid(lines, st, op.pierce());
        lines.push(self.code_or("beam_on", "M03"));
        let dwell = self.machine.get("cut").and_then(|c| c.get("pierce_dwell_s")).filter(|v| truthy(Some(v))).and_then(as_f64).unwrap_or(0.0);
        if dwell > 0.0
            && let Some(code) = self.code("dwell")
        {
            lines.push(tok(&code, &[("sec", &fmt_g(dwell))]));
        }
        if let Some(side) = &op.kerf_side {
            lines.push(if side == "left" { self.code_or("kerf_left", "G41") } else { self.code_or("kerf_right", "G42") });
        }
        let base = self.base.feed * op.factor;
        for e in &op.lead_in {
            self.mv(lines, st, e, base);
        }
        for (k, e) in op.ents.iter().enumerate() {
            self.mv(lines, st, e, base * op.seg_factors.get(k).copied().unwrap_or(1.0));
        }
        for e in &op.lead_out {
            self.mv(lines, st, e, base);
        }
        if op.kerf_side.is_some() {
            lines.push(self.code_or("kerf_off", "G40"));
        }
        lines.push(self.code_or("beam_off", "M05"));
    }

    /// Does this machine cut the sheet free with a separation / shear cut?
    pub fn shear_on(&self, sheet: &Sheet) -> bool {
        sheet_is_sheared(Some(&self.machine), sheet.stock_mode.as_deref(), sheet.stock_length, sheet.separation_x)
    }

    fn stock_text(&self, sheet: &Sheet) -> String {
        let w = sheet.stock_width.filter(|w| *w != 0.0).unwrap_or(self.base.coil);
        match sheet.stock_length.filter(|l| *l != 0.0) {
            Some(l) => format!("{} x {}", fmt_g(w), fmt_g(l)),
            None => format!("{} coil", fmt_g(w)),
        }
    }

    fn block(&self, lines: &mut Vec<String>, st: &mut State, key: &str, sheet: &Sheet, default: &[&str]) {
        let tpls: Vec<String> = match self.codes.get(key) {
            None => default.iter().map(|s| s.to_string()).collect(),
            Some(Value::Array(a)) => a.iter().map(py_str).collect(),
            Some(_) => Vec::new(),
        };
        for t in tpls {
            if t == "{park}" {
                self.rapid(lines, st, Pt::new(self.base.park.0, self.base.park.1));
                continue;
            }
            lines.push(tok(&t, &[("feed", &self.feed_word(self.base.feed)), ("sheet", &(sheet.index + 1).to_string()), ("stock", &self.stock_text(sheet))]));
        }
    }

    /// The sheet's program (after the duplicate-cut cleanup) and the notes the cleanup and
    /// the leads made.
    pub fn sheet_program(&self, sheet: &Sheet) -> Result<(String, Vec<String>), String> {
        let (clean, mut notes) = sheet.cleaned(&self.base.std, self.base.dec);
        if self.output == "dxf" {
            return Ok((self.dxf(&clean), notes));
        }
        let mut st = State { pos: Pt::new(0.0, 0.0), feed: None, last_part: None };
        let mut lines = Vec::new();
        const HEADER: [&str; 3] = ["G90", "G70", "F{feed}"];
        self.block(&mut lines, &mut st, "header", &clean, &HEADER);
        let has_feed = match self.codes.get("header") {
            None => true,
            Some(Value::Array(a)) => a.iter().any(|h| py_str(h).contains("{feed}")),
            Some(_) => false,
        };
        st.feed = has_feed.then_some(self.base.feed);
        if self.comments {
            self.comment(&mut lines, &format!("SHEET {} - {} - {}", clean.index + 1, self.stock_text(&clean), self.label));
        }
        self.block(&mut lines, &mut st, "sheet_start", &clean, &[]);
        let mut tnotes = Vec::new();
        for op in sheet_toolpath(&clean, Some(&self.machine), &self.base.std, &mut tnotes) {
            self.op(&mut lines, &mut st, &op);
        }
        for n in tnotes {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        let h = clean.stock_width.filter(|w| *w != 0.0).unwrap_or(self.base.coil);
        let mut seps = separation_ops(&clean, h);
        let mut trailing = seps.pop().expect("the separation cut");
        if let Some(ch) = clean.coil_height.filter(|c| *c != 0.0) {
            // a sheet cut from a saved remnant: the cut runs its own width
            trailing = separation_ops(&clean, ch).pop().expect("the separation cut");
        }
        for op in &seps {
            self.op(&mut lines, &mut st, op);
        }
        if self.shear_on(&clean) {
            self.op(&mut lines, &mut st, &trailing);
        }
        self.block(&mut lines, &mut st, "sheet_end", &clean, &[]);
        self.block(&mut lines, &mut st, "footer", &clean, &["{park}", "M30"]);
        if let Some((prefix, start, step, sep)) = &self.ln {
            let mut n = *start;
            for l in lines.iter_mut() {
                if l.starts_with('%') || l.starts_with('(') || l.is_empty() {
                    continue;
                }
                *l = format!("{prefix}{n}{sep}{l}");
                n += step;
            }
        }
        Ok((lines.join(&self.eol) + &self.eol, notes))
    }

    /// A machine whose output is DXF: the one layer convention, duplicate lines written
    /// once, the machine's own cut directions, a coil-edge piece as its mill-edge cuts, and
    /// the separation line only when the machine shears the sheet.
    fn dxf(&self, sheet: &Sheet) -> String {
        let std = &self.base.std;
        let o = cut_options(Some(&self.machine), std);
        let h = sheet.stock_width.filter(|w| *w != 0.0).unwrap_or(self.base.coil);
        let top = sheet.coil_height.filter(|c| *c != 0.0).unwrap_or(h);
        let coil_edge = |b: &almostcam_engine::Blank| truthy(b.meta.get("coil_edge"));
        if !sheet.pieces.iter().any(coil_edge) && sheet.coil_edge_seps.is_empty() {
            // nothing machine-specific on this sheet: the shared writer with this
            // machine's directions
            let sep = self.shear_on(sheet);
            return almostcam_dxf::sheet_dxf(&sheet.pieces, sheet.separation_x, Some(top), std, top, (&o.outer_dir, &o.hole_dir), sep).dumps();
        }
        let rest: Vec<almostcam_engine::Blank> = sheet.pieces.iter().filter(|b| !coil_edge(b)).cloned().collect();
        let [(cut_outer, _), (cut_inner, _), (bend_up, _), ..] = almostcam_dxf::layers(std);
        let mut ents = almostcam_dxf::sheet_entities(&rest, sheet.separation_x, Some(top), std, top, &o.outer_dir, &o.hole_dir, false);
        for b in sheet.pieces.iter().filter(|b| coil_edge(b)) {
            // the holes of a coil-edge piece are on its sheet's DXF too
            for hole in &b.holes {
                ents.extend(oriented_entities(hole, &o.hole_dir).into_iter().map(|e| (e, cut_inner.clone())));
            }
            for p in coil_edge_walk_paths(b) {
                ents.extend(p.entities.iter().map(|e| (*e, cut_outer.clone())));
            }
            ents.extend(b.bend_lines.iter().map(|l| (Entity::Line(*l), bend_up.clone())));
        }
        for &sx in &sheet.coil_edge_seps {
            ents.push((Line::new(Pt::new(sx, 0.0), Pt::new(sx, h)).into(), cut_outer.clone()));
        }
        if self.shear_on(sheet) {
            ents.push((Line::new(Pt::new(sheet.separation_x, 0.0), Pt::new(sheet.separation_x, top)).into(), cut_outer.clone()));
        }
        let decimals = std.block("dxf").get("decimals").and_then(as_f64).unwrap_or(6.0) as usize;
        let table = almostcam_dxf::layer_table(std);
        let refs: Vec<(&str, i32)> = table.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        let mut w = almostcam_dxf::DxfWriter::new(decimals, &refs);
        let (kept, _, _) = dedupe_entities(&ents, tol_of(std));
        for (e, layer) in &kept {
            w.add_entities([e], layer);
        }
        w.dumps()
    }
}
