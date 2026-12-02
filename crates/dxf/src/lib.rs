//! A minimal DXF R12 writer for flat patterns.
//!
//! R12 with plain LINE, ARC and CIRCLE entities is what every nesting and plasma
//! package reads. Arcs stay true arcs (never chords). Cut geometry and fold lines go on
//! separate layers so a fold line is never handed to the torch as a cut. Units are
//! inches (`$INSUNITS` 1).

use almostcam_engine::Blank;
use almostcam_engine::geometry::{Arc, Entity, Line, Pt, bbox_of, oriented_entities};
use almostcam_engine::overkill::{dedupe_entities, tol_of};
use almostcam_engine::standards::Standards;

/// An arc sweeping this much or more is a whole circle, written as one CIRCLE.
pub const FULL_CIRCLE_DEG: f64 = 360.0 - 1e-9;

fn pair(out: &mut String, code: i32, value: &str) {
    out.push_str(&code.to_string());
    out.push('\n');
    out.push_str(value);
    out.push('\n');
}

/// Collects entities and writes the document.
#[derive(Clone, Debug)]
pub struct DxfWriter {
    decimals: usize,
    layers: Vec<(String, i32)>,
    entities: Vec<String>,
    all: Vec<Entity>,
}

impl Default for DxfWriter {
    fn default() -> Self {
        Self::new(6, &[("CUT", 7), ("BEND", 3), ("TEXT", 2)])
    }
}

impl DxfWriter {
    pub fn new(decimals: usize, layers: &[(&str, i32)]) -> Self {
        Self { decimals, layers: layers.iter().map(|(n, c)| (n.to_string(), *c)).collect(), entities: Vec::new(), all: Vec::new() }
    }

    fn f(&self, v: f64) -> String {
        format!("{:.*}", self.decimals, v)
    }

    pub fn add_line(&mut self, ln: &Line, layer: &str) {
        let mut s = String::new();
        pair(&mut s, 0, "LINE");
        pair(&mut s, 8, layer);
        pair(&mut s, 10, &self.f(ln.a.x));
        pair(&mut s, 20, &self.f(ln.a.y));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 11, &self.f(ln.b.x));
        pair(&mut s, 21, &self.f(ln.b.y));
        pair(&mut s, 31, "0.0");
        self.entities.push(s);
        self.all.push(Entity::Line(*ln));
    }

    /// DXF arcs run counter-clockwise from code 50 to 51; a clockwise (swapped-angle)
    /// arc is the same curve, so its angles are written low to high.
    pub fn add_arc(&mut self, ar: &Arc, layer: &str) {
        let (mut a0, mut a1) = (ar.start_deg, ar.end_deg);
        if a1 < a0 {
            std::mem::swap(&mut a0, &mut a1);
        }
        if a1 - a0 >= FULL_CIRCLE_DEG {
            self.add_circle(ar.center, ar.radius, layer);
            let last = self.all.len() - 1;
            self.all[last] = Entity::Arc(*ar);
            return;
        }
        let mut s = String::new();
        pair(&mut s, 0, "ARC");
        pair(&mut s, 8, layer);
        pair(&mut s, 10, &self.f(ar.center.x));
        pair(&mut s, 20, &self.f(ar.center.y));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 40, &self.f(ar.radius));
        pair(&mut s, 50, &self.f(a0.rem_euclid(360.0) + 0.0));
        pair(&mut s, 51, &self.f(a1.rem_euclid(360.0) + 0.0));
        self.entities.push(s);
        self.all.push(Entity::Arc(*ar));
    }

    pub fn add_circle(&mut self, center: Pt, radius: f64, layer: &str) {
        let mut s = String::new();
        pair(&mut s, 0, "CIRCLE");
        pair(&mut s, 8, layer);
        pair(&mut s, 10, &self.f(center.x));
        pair(&mut s, 20, &self.f(center.y));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 40, &self.f(radius));
        self.entities.push(s);
        self.all.push(Entity::Arc(Arc::new(center, radius, 0.0, 360.0)));
    }

    pub fn add_text(&mut self, text: &str, at: Pt, height: f64, layer: &str) {
        let mut s = String::new();
        pair(&mut s, 0, "TEXT");
        pair(&mut s, 8, layer);
        pair(&mut s, 10, &self.f(at.x));
        pair(&mut s, 20, &self.f(at.y));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 40, &self.f(height));
        pair(&mut s, 1, text);
        self.entities.push(s);
    }

    pub fn add_entities<'a>(&mut self, entities: impl IntoIterator<Item = &'a Entity>, layer: &str) {
        for e in entities {
            match e {
                Entity::Line(l) => self.add_line(l, layer),
                Entity::Arc(a) => self.add_arc(a, layer),
            }
        }
    }

    fn header(&self) -> String {
        let b = if self.all.is_empty() { [0.0; 4] } else { bbox_of(&self.all) };
        let mut s = String::new();
        pair(&mut s, 0, "SECTION");
        pair(&mut s, 2, "HEADER");
        pair(&mut s, 9, "$ACADVER");
        pair(&mut s, 1, "AC1009");
        pair(&mut s, 9, "$INSUNITS");
        pair(&mut s, 70, "1");
        pair(&mut s, 9, "$MEASUREMENT");
        pair(&mut s, 70, "0");
        pair(&mut s, 9, "$EXTMIN");
        pair(&mut s, 10, &self.f(b[0]));
        pair(&mut s, 20, &self.f(b[1]));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 9, "$EXTMAX");
        pair(&mut s, 10, &self.f(b[2]));
        pair(&mut s, 20, &self.f(b[3]));
        pair(&mut s, 30, "0.0");
        pair(&mut s, 0, "ENDSEC");
        s
    }

    fn tables(&self) -> String {
        let mut s = String::new();
        pair(&mut s, 0, "SECTION");
        pair(&mut s, 2, "TABLES");
        pair(&mut s, 0, "TABLE");
        pair(&mut s, 2, "LAYER");
        pair(&mut s, 70, &self.layers.len().to_string());
        for (name, color) in &self.layers {
            pair(&mut s, 0, "LAYER");
            pair(&mut s, 2, name);
            pair(&mut s, 70, "0");
            pair(&mut s, 62, &color.to_string());
            pair(&mut s, 6, "CONTINUOUS");
        }
        pair(&mut s, 0, "ENDTAB");
        pair(&mut s, 0, "ENDSEC");
        s
    }

    /// The document with `\n` line ends.
    pub fn dumps(&self) -> String {
        let mut s = self.header() + &self.tables();
        pair(&mut s, 0, "SECTION");
        pair(&mut s, 2, "ENTITIES");
        for e in &self.entities {
            s.push_str(e);
        }
        pair(&mut s, 0, "ENDSEC");
        pair(&mut s, 0, "EOF");
        s
    }

    /// The document as a file holds it (`\r\n` line ends, the DXF norm on the shop PC).
    pub fn to_file_text(&self) -> String {
        self.dumps().replace('\n', "\r\n")
    }
}

/// The layer names of the one convention (cut_outer, cut_inner, bend_up, bend_down,
/// etch, text), read from `dxf.layers` in the standards; a file without that block keeps
/// its `dxf.layer_cut` / `layer_bend` / `layer_text` names.
pub fn layers(std: &Standards) -> [(String, i32); 6] {
    let d = std.block("dxf");
    let conv = [
        ("cut_outer", "OUTER_PROFILES", 7),
        ("cut_inner", "INTERIOR_PROFILES", 1),
        ("bend_up", "BEND_UP", 3),
        ("bend_down", "BEND_DOWN", 5),
        ("etch", "ETCH", 6),
        ("text", "TEXT", 2),
    ];
    let blk = d.get("layers").and_then(|v| v.as_object()).filter(|o| !o.is_empty());
    let name = |k: &str, def: &str| -> String {
        match blk {
            Some(b) => b.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(def).to_string(),
            None => {
                let key = match k {
                    "cut_outer" | "cut_inner" => "layer_cut",
                    "bend_up" | "bend_down" => "layer_bend",
                    "etch" => "layer_etch",
                    _ => "layer_text",
                };
                let fallback = match key {
                    "layer_cut" => "CUT",
                    "layer_bend" => "BEND",
                    "layer_etch" => "ETCH",
                    _ => "TEXT",
                };
                d.get(key).and_then(|v| v.as_str()).unwrap_or(fallback).to_string()
            }
        }
    };
    conv.map(|(k, def, c)| (name(k, def), c))
}

/// A set of blanks as one DXF, laid side by side along x with `gap` between them, each
/// moved so it sits on y = 0; outlines on the cut layer, fold lines on the bend layer,
/// and (with `label`) each blank's name under it on the text layer.
pub fn pattern_dxf(blanks: &[Blank], decimals: usize, layer_cut: &str, layer_bend: &str, label: bool, gap: f64) -> DxfWriter {
    let mut w = DxfWriter::new(decimals, &[(layer_cut, 7), (layer_bend, 3), ("TEXT", 2)]);
    let mut x = 0.0;
    for b in blanks {
        let (bw, _bh) = b.size();
        let bb = b.outline.bbox();
        let moved = b.moved(x - bb[0], -bb[1]);
        w.add_entities(&moved.outline.entities, layer_cut);
        let bends: Vec<Entity> = moved.bend_lines.iter().map(|l| Entity::Line(*l)).collect();
        w.add_entities(&bends, layer_bend);
        if label {
            w.add_text(&b.name, Pt::new(x, -0.75), 0.25, "TEXT");
        }
        x += bw + gap;
    }
    w
}

/// [`pattern_dxf`] with the defaults: 6 decimals, CUT / BEND layers, names, 2" apart.
pub fn write_pattern(blanks: &[Blank]) -> String {
    pattern_dxf(blanks, 6, "CUT", "BEND", true, 2.0).to_file_text()
}

/// The DXF LAYER table: each distinct layer name once, in role order.
pub fn layer_table(std: &Standards) -> Vec<(String, i32)> {
    let mut out: Vec<(String, i32)> = Vec::new();
    for (n, c) in layers(std) {
        if !out.iter().any(|(m, _)| *m == n) {
            out.push((n, c));
        }
    }
    out
}

/// Does the DXF mark each piece's number on the etch layer (`dxf.mark_pieces`)?
pub fn mark_pieces(std: &Standards) -> bool {
    match std.block("dxf").get("mark_pieces") {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::String(s)) => !s.is_empty() && !matches!(s.to_lowercase().as_str(), "0" | "false" | "no"),
        Some(v) => almostcam_engine::standards::truthy(Some(v)) && !matches!(v.to_string().to_lowercase().as_str(), "0" | "false" | "no"),
    }
}

/// One sheet's (entity, layer) list on the one layer convention: per piece its holes
/// (inner cut, counter-clockwise), outline (outer cut, clockwise) and fold lines (bend up,
/// or bend down where `meta.bend_line_dirs` says so); then, with `separation`, the
/// separation cut on the outer layer, `height` high (the coil width when `None`).
pub fn sheet_entities(pieces: &[Blank], separation_x: f64, height: Option<f64>, std: &Standards, coil: f64, outer_dir: &str, hole_dir: &str, separation: bool) -> Vec<(Entity, String)> {
    let [(cut_outer, _), (cut_inner, _), (bend_up, _), (bend_down, _), _, _] = layers(std);
    let mut out = Vec::new();
    for b in pieces {
        for h in &b.holes {
            out.extend(oriented_entities(h, hole_dir).into_iter().map(|e| (e, cut_inner.clone())));
        }
        out.extend(oriented_entities(&b.outline, outer_dir).into_iter().map(|e| (e, cut_outer.clone())));
        let dirs = b.meta.get("bend_line_dirs").and_then(|v| v.as_array());
        for (k, bl) in b.bend_lines.iter().enumerate() {
            let down = dirs.and_then(|d| d.get(k)).and_then(|v| v.as_str()).is_some_and(|d| d.eq_ignore_ascii_case("down"));
            out.push((Entity::Line(*bl), if down { bend_down.clone() } else { bend_up.clone() }));
        }
    }
    if separation {
        out.push((Entity::Line(Line::new(Pt::new(separation_x, 0.0), Pt::new(separation_x, height.unwrap_or(coil)))), cut_outer));
    }
    out
}

/// One sheet as DXF (outlines wound `dirs.0`, holes `dirs.1`): the convention's layers, a cut drawn twice written once
/// (`overkill::dedupe_entities`), and with `dxf.mark_pieces` each piece's number on the
/// etch layer and its name on the text layer.
pub fn sheet_dxf(pieces: &[Blank], separation_x: f64, height: Option<f64>, std: &Standards, coil: f64, dirs: (&str, &str), separation: bool) -> DxfWriter {
    let d = std.block("dxf");
    let decimals = d.get("decimals").and_then(almostcam_engine::standards::as_f64).unwrap_or(6.0) as usize;
    let table = layer_table(std);
    let refs: Vec<(&str, i32)> = table.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    let mut w = DxfWriter::new(decimals, &refs);
    let ents = sheet_entities(pieces, separation_x, height, std, coil, dirs.0, dirs.1, separation);
    let (kept, _, _) = dedupe_entities(&ents, tol_of(std));
    for (e, layer) in &kept {
        w.add_entities([e], layer);
    }
    if mark_pieces(std) {
        let lay = layers(std);
        let h = d.get("mark_height").and_then(almostcam_engine::standards::as_f64).filter(|v| *v != 0.0).unwrap_or(0.5);
        for (n, b) in pieces.iter().enumerate() {
            let [x0, y0, x1, y1] = b.outline.bbox();
            let num = match b.name.split_once(" #") {
                Some((_, rest)) => rest.split(' ').next().unwrap_or("").to_string(),
                None => (n + 1).to_string(),
            };
            let cx = (x0 + x1) / 2.0 - h * 0.3 * num.chars().count() as f64;
            let cy = (y0 + y1) / 2.0 - h / 2.0;
            w.add_text(&num, Pt::new(cx, cy), h, &lay[4].0);
            w.add_text(&b.name, Pt::new(x0 + 0.25, y0 + 0.25), h.min(0.25), &lay[5].0);
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clockwise_arc_is_written_low_to_high_and_a_full_turn_is_a_circle() {
        let mut w = DxfWriter::default();
        w.add_arc(&Arc::new(Pt::new(0.0, 0.0), 5.0, 90.0, 0.0), "CUT");
        w.add_arc(&Arc::new(Pt::new(1.0, 1.0), 2.0, 0.0, 360.0), "CUT");
        let t = w.dumps();
        assert!(t.contains("50\n0.000000\n51\n90.000000\n"));
        assert!(t.contains("0\nCIRCLE\n"));
        assert!(t.contains("$EXTMAX\n10\n5.000000\n20\n5.000000\n"), "the extents take the arcs' true box");
    }
}
