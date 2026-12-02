//! What every pattern routine returns: flat pieces to cut.

use crate::geometry::{Line, Path, bbox_of};
use serde_json::{Map, Value};

/// One flat piece to be cut: its outline (closed), fold lines, and what the label,
/// the nest and the 3D view read about it (`meta`).
#[derive(Clone, Debug)]
pub struct Blank {
    pub name: String,
    pub outline: Path,
    pub bend_lines: Vec<Line>,
    /// Closed cut-outs inside the outline (a tee body's branch hole), in the same frame.
    pub holes: Vec<Path>,
    /// A coil-edge piece's cuts against the mill edges (its edge notches, then its
    /// girth-end corner reliefs), open paths in the same frame; empty on any other piece.
    pub edge_cuts: Vec<Path>,
    pub meta: Map<String, Value>,
}

impl Blank {
    pub fn new(name: impl Into<String>, outline: Path) -> Self {
        Self { name: name.into(), outline, bend_lines: Vec::new(), holes: Vec::new(), edge_cuts: Vec::new(), meta: Map::new() }
    }
    /// (width, height) of the outline's box.
    pub fn size(&self) -> (f64, f64) {
        let b = self.outline.bbox();
        (b[2] - b[0], b[3] - b[1])
    }
    pub fn area(&self) -> f64 {
        self.outline.signed_area().abs()
    }
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        Self {
            name: self.name.clone(),
            outline: self.outline.moved(dx, dy),
            bend_lines: self.bend_lines.iter().map(|l| l.moved(dx, dy)).collect(),
            holes: self.holes.iter().map(|h| h.moved(dx, dy)).collect(),
            edge_cuts: self.edge_cuts.iter().map(|h| h.moved(dx, dy)).collect(),
            meta: self.meta.clone(),
        }
    }
    pub fn meta_f64(&self, key: &str) -> Option<f64> {
        self.meta.get(key).and_then(Value::as_f64)
    }
    pub fn set(&mut self, key: &str, v: impl Into<Value>) {
        self.meta.insert(key.into(), v.into());
    }
    pub fn set_f64(&mut self, key: &str, v: f64) {
        self.meta.insert(key.into(), crate::job::num_value(v));
    }
}

/// A pattern routine's answer: the pieces, notes and warnings for the person.
#[derive(Clone, Debug, Default)]
pub struct PatternResult {
    pub pattern: String,
    pub blanks: Vec<Blank>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    /// What the fitting is called in the job notes ("Transition", "Offset" ...; empty
    /// when the family names itself).
    pub kind: String,
    /// Which seam edge locks to which (`seam_map::link`), for a family that publishes them.
    pub joints: Vec<serde_json::Value>,
    /// The construction the family cut, in its own word (`four_piece`, `tap`,
    /// `ring_panels` ...), for a family that names it; the page shows it.
    pub construction: Option<String>,
    /// A straight's standing-seam face split as it was resolved: {face: {pieces, at,
    /// segments, standing, height, stands}} (empty when no face is split).
    pub face_split: serde_json::Map<String, serde_json::Value>,
    /// What a family tells its 3D picture (the round branches' main length, angle and
    /// junctions).
    pub meta: serde_json::Map<String, serde_json::Value>,
}

impl PatternResult {
    pub fn new(pattern: &str) -> Self {
        Self { pattern: pattern.into(), ..Default::default() }
    }
    pub fn bbox(&self) -> [f64; 4] {
        let ents: Vec<_> = self.blanks.iter().flat_map(|b| b.outline.entities.iter().copied()).collect();
        bbox_of(&ents)
    }
    /// Self-check every blank: closed, continuous, some area. Empty = clean.
    pub fn check(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for b in &self.blanks {
            let gap = b.outline.continuity_error();
            if gap > 1e-7 {
                problems.push(format!("{}: outline gap {gap:.3e} in", b.name));
            }
            if !b.outline.closed {
                problems.push(format!("{}: outline is not closed", b.name));
            }
            if b.area() <= 0.0 {
                problems.push(format!("{}: non-positive area", b.name));
            }
            let (w, h) = b.size();
            if w.min(h) <= 0.0 {
                problems.push(format!("{}: degenerate bounding box", b.name));
            }
        }
        problems
    }
}

/// A size the way the shop reads it in a sentence: 16ths of an inch (131.5625 ->
/// 131-9/16"). Only for words a person reads - never geometry.
pub fn shop_inches(v: f64) -> String {
    if !v.is_finite() {
        return format!("{v}\"");
    }
    let neg = v < 0.0;
    let n = (v.abs() * 16.0).round() as i64;
    let (w, mut r) = (n / 16, n % 16);
    let txt = if r == 0 {
        format!("{w}")
    } else {
        let mut d = 16;
        while r % 2 == 0 {
            r /= 2;
            d /= 2;
        }
        if w != 0 { format!("{w}-{r}/{d}") } else { format!("{r}/{d}") }
    };
    format!("{}{txt}\"", if neg && n != 0 { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_inches_reads_sixteenths() {
        assert_eq!(shop_inches(131.5625), "131-9/16\"");
        assert_eq!(shop_inches(0.5), "1/2\"");
        assert_eq!(shop_inches(12.0), "12\"");
        assert_eq!(shop_inches(-0.25), "-1/4\"");
    }
}
