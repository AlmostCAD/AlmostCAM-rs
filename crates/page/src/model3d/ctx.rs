//! What the builders read besides the fitting's own sizes: the item's connector and seam words
//! and what the engine answered for it (the classic's `connEdgeText`, `seamEdgeText`,
//! `seamSideText`, `engineSeamEdges`, `engineSeamJoints`, `engineFaceSplit`, `drivePairFor`).

use crate::catalog::SPEC_AUTO;
use crate::item::Item;
use crate::units::{frac, parse_in};
use serde_json::Value;

/// One side of a seam as the engine cut it (an entry of a piece's `seam_edges`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeamEdge {
    pub face: String,
    pub piece: String,
    pub text: String,
    pub kind: String,
}

/// What the engine answered for the item (the cached blank): none while it has not answered.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eng {
    /// Every piece's seam edges, in the pieces' order.
    pub seam_edges: Option<Vec<SeamEdge>>,
    /// How many joints the engine cut.
    pub joints: Option<usize>,
    /// The face split it built: `{width|depth: {at: [..]}}`.
    pub face_split: Option<Value>,
    /// The connector an Auto side came out as, by its name (A, B).
    pub auto: [Option<String>; 2],
}

impl Eng {
    /// What the engine's blank answer holds of the seam map: the pieces' `seam_edges`, the
    /// `joints` and the `face_split` (an empty split is none, as in the classic).
    pub fn from_blank(doc: &Value, auto: [Option<String>; 2]) -> Eng {
        let mut edges = Vec::new();
        for b in doc["blanks"].as_array().into_iter().flatten() {
            for e in b["seam_edges"].as_array().into_iter().flatten() {
                let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
                edges.push(SeamEdge { face: s("face"), piece: s("piece"), text: s("text"), kind: s("kind") });
            }
        }
        Eng {
            seam_edges: doc["blanks"].is_array().then_some(edges),
            joints: doc["joints"].as_array().map(Vec::len),
            face_split: doc["face_split"].as_object().filter(|o| !o.is_empty()).map(|o| Value::Object(o.clone())),
            auto,
        }
    }
}

/// Which side of a seam corner to read: a face (where one piece spans several) or the pieces whose
/// names pass the test.
#[derive(Default)]
pub struct SideSel<'a> {
    pub face: Option<&'a str>,
    pub piece: Option<&'a dyn Fn(&str) -> bool>,
}

/// The item and the engine's answer for it.
pub struct Ctx<'a> {
    pub it: &'a Item,
    pub eng: &'a Eng,
}

impl Ctx<'_> {
    /// Which pair of sides drives (the classic `drivePairFor`): `W` the faces whose connector edge
    /// runs the width, `D` the depth; auto is the shorter side, a tie goes to depth.
    pub fn drive_pair(&self, w: f64, d: f64) -> &'static str {
        match self.it.get("driveOn") {
            "Width sides" => "W",
            "Depth sides" => "D",
            _ => {
                if w < d {
                    "W"
                } else {
                    "D"
                }
            }
        }
    }

    /// The name written on a connector's edge (the classic `connEdgeText`); `pair` is the
    /// dimension the edge runs along.
    pub fn conn_edge_text(&self, side: char, pair: &str, drive_pair: &str) -> String {
        let conn = self.it.get(if side == 'A' { "connIn" } else { "connOut" });
        let conn = if conn == SPEC_AUTO {
            self.eng.auto[usize::from(side != 'A')].clone().unwrap_or_else(|| "AUTO".into())
        } else {
            conn.to_string()
        };
        if conn == "Slip & Drive" {
            return if pair == drive_pair { "DRIVE" } else { "SLIP" }.into();
        }
        if conn == "Flange out" || conn == "Flange in" {
            let dep = self.it.get(if side == 'A' { "flangeA" } else { "flangeB" });
            let dep = if dep.is_empty() { "1" } else { dep };
            let v = parse_in(dep);
            let v = if v == 0.0 || v.is_nan() { 1.0 } else { v };
            return format!("{} FL. {}", frac(v), if conn == "Flange in" { "IN" } else { "OUT" });
        }
        if conn.is_empty() { "RAW".into() } else { conn.to_uppercase() }
    }

    /// The plain lock word written along a seam edge (the classic `seamEdgeText`), used until the
    /// engine's seam map has arrived.
    pub fn seam_edge_text(&self) -> String {
        let lock = self.it.get("lock");
        // the inch mark is the plain one in this page's words (the classic's is a double prime)
        match lock {
            "Pittsburgh" => "PITTS".into(),
            "Large Pittsburgh" => "BIG PITTS".into(),
            "Button punch snaplock" => "BUTTON PUNCH".into(),
            "Butt weld" => "BUTT WELD".into(),
            "Grooved" => "GROOVED".into(),
            "Lap weld" => "LAP WELD".into(),
            "1/2\" Lap (sq2r)" | "1/2\u{2033} Lap (sq2r)" => "1/2\" LAP".into(),
            "" => "SEAM".into(),
            o => o.to_uppercase(),
        }
    }

    /// What the engine writes along one side of a seam corner (the classic `seamSideText`): the
    /// words of the matching seam edges, each once, joined by ` / `; none when it has not
    /// answered or no edge matches.
    pub fn seam_side_text(&self, sel: &SideSel) -> Option<String> {
        let es = self.eng.seam_edges.as_ref()?;
        let mut t: Vec<&str> = Vec::new();
        for e in es {
            if sel.face.is_some_and(|f| e.face != f) || sel.piece.is_some_and(|f| !f(&e.piece)) {
                continue;
            }
            if !e.text.is_empty() && !t.contains(&e.text.as_str()) {
                t.push(&e.text);
            }
        }
        (!t.is_empty()).then(|| t.join(" / "))
    }

    /// The engine has answered with its seam map.
    pub fn gendered(&self) -> bool {
        self.eng.seam_edges.is_some()
    }

    /// The seam words of the standing seams the engine cut (kind `standing`), first only.
    pub fn standing_text(&self) -> Option<String> {
        self.eng.seam_edges.as_ref()?.iter().find(|e| e.kind == "standing").map(|e| e.text.clone()).filter(|t| !t.is_empty())
    }
}
