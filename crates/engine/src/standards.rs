//! The shop standards: gauges, bend model, seams, end connectors, nest and cut numbers.
//!
//! Every allowance, notch and nesting number lives here, never in a pattern. The
//! neutral file shipped with the engine holds placeholder numbers marked `verify`; a
//! shop's own file with the same keys replaces it. The data stays a JSON tree (keys
//! absent from a file fall back where each reader says), read through the helpers below.

use serde_json::{Map, Value};

/// The neutral starting standards shipped with the engine.
pub const NEUTRAL: &str = include_str!("../data/standards.json");

pub type Obj = Map<String, Value>;

static EMPTY: std::sync::LazyLock<Obj> = std::sync::LazyLock::new(Obj::new);

/// A loaded standards file.
#[derive(Clone, Debug)]
pub struct Standards {
    pub data: Value,
}

impl Default for Standards {
    fn default() -> Self {
        Self::neutral()
    }
}

impl Standards {
    /// The neutral standards shipped with the engine.
    pub fn neutral() -> Self {
        Self::from_json(NEUTRAL).expect("the shipped standards file is valid JSON")
    }

    /// A standards file's text (a UTF-8 byte-order mark is allowed).
    pub fn from_json(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let data: Value = serde_json::from_str(text).map_err(|e| format!("the standards file is not valid JSON: {e}"))?;
        if !data.is_object() {
            return Err("the standards file must be a set of named values".into());
        }
        Ok(Self { data })
    }

    /// Lay `over` on top (objects merge key by key, anything else replaces).
    pub fn merge(&mut self, over: &Value) {
        merge_value(&mut self.data, over);
    }

    /// A top-level block (`cam`, `elbow`, ...), empty when the file has none.
    pub fn block(&self, name: &str) -> &Obj {
        self.data.get(name).and_then(Value::as_object).unwrap_or(&EMPTY)
    }

    pub fn cam(&self) -> &Obj {
        self.block("cam")
    }

    /// A `cam` number, `default` when absent.
    pub fn cam_num(&self, key: &str, default: f64) -> f64 {
        num(self.cam(), key, default)
    }

    // --- material ---------------------------------------------------------
    pub fn thickness(&self, gauge: &str, table: Option<&str>) -> Result<f64, String> {
        let tables = self.block("gauge_tables");
        let name = match table {
            Some(t) => t.to_string(),
            None => tables.get("_default").and_then(Value::as_str).unwrap_or("galvanized").to_string(),
        };
        let t = tables.get(&name).and_then(Value::as_object).ok_or_else(|| format!("unknown gauge table '{name}'"))?;
        let v = t.get(gauge).ok_or_else(|| format!("gauge '{gauge}' not in table '{name}'"))?;
        as_f64(v).ok_or_else(|| format!("gauge '{gauge}' in table '{name}' is not a number"))
    }

    pub fn inside_radius(&self, thickness: f64) -> f64 {
        let b = self.block("bend");
        if b.get("inside_radius_mode").and_then(Value::as_str) == Some("equal_thickness") {
            thickness
        } else {
            num(b, "inside_radius_fixed", 0.0)
        }
    }

    pub fn k_brake(&self) -> f64 {
        num(self.block("bend"), "k_factor_brake", 0.5)
    }

    // --- seams and ends ---------------------------------------------------
    pub fn seam(&self, key: &str) -> Result<&Obj, String> {
        self.block("seams")
            .get(key)
            .and_then(Value::as_object)
            .filter(|_| !key.starts_with('_'))
            .ok_or_else(|| format!("unknown seam '{key}' - {}", self.known("seams")))
    }

    pub fn end(&self, key: &str) -> Result<&Obj, String> {
        self.block("ends")
            .get(key)
            .and_then(Value::as_object)
            .filter(|_| !key.starts_with('_'))
            .ok_or_else(|| format!("unknown end treatment '{key}' - {}", self.known("ends")))
    }

    /// 'use one of: a, b, c' - the entries of a table a user can pick (not hidden, not a
    /// face joint).
    pub fn known(&self, table: &str) -> String {
        format!("use one of: {}", self.pickable(table).join(", "))
    }

    pub fn pickable(&self, table: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .block(table)
            .iter()
            .filter(|(k, v)| {
                !k.starts_with('_')
                    && !(v.is_object() && (truthy(v.get("hidden")) || v.get("joins").and_then(Value::as_str) == Some("face")))
            })
            .map(|(k, _)| k.clone())
            .collect();
        names.sort();
        names
    }

    // --- geometry constants -----------------------------------------------
    /// The multiplier turning a radius into a quarter-arc stretchout (the key
    /// `geometry.arc_constant`; pi/2 when absent).
    pub fn arc_constant(&self) -> f64 {
        self.block("geometry").get("arc_constant").and_then(as_f64).unwrap_or(std::f64::consts::FRAC_PI_2)
    }

    /// The flat length of an arc of `sweep_deg` is `radius * arc_radians(sweep_deg)`.
    pub fn arc_radians(&self, sweep_deg: f64) -> f64 {
        sweep_deg / 90.0 * self.arc_constant()
    }

    /// Which of these seams / ends still carry placeholder numbers.
    pub fn unverified(&self, keys: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for k in keys {
            for group in ["seams", "ends"] {
                if let Some(item) = self.block(group).get(*k).and_then(Value::as_object)
                    && truthy(item.get("verify"))
                {
                    let label = item.get("label").and_then(Value::as_str).unwrap_or(k);
                    out.push(format!("{group}.{k} ({label})"));
                }
            }
        }
        out
    }
}

fn merge_value(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(slot) if slot.is_object() && v.is_object() => merge_value(slot, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

/// A JSON value as a number (a number, or text that reads as one).
pub fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// `map[key]` as a number; `default` when absent, null or not a number.
pub fn num(map: &Obj, key: &str, default: f64) -> f64 {
    map.get(key).and_then(as_f64).unwrap_or(default)
}

/// `map[key]` as a number, `None` when absent or null.
pub fn opt_num(map: &Obj, key: &str) -> Option<f64> {
    map.get(key).and_then(as_f64)
}

/// Truthiness the way the standards files mean it: true, a non-zero number, non-empty
/// text, a non-empty list or object.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `map[key]` as an object when it is a non-empty one.
pub fn sub<'a>(map: &'a Obj, key: &str) -> Option<&'a Obj> {
    map.get(key).and_then(Value::as_object).filter(|o| !o.is_empty())
}

pub fn text<'a>(map: &'a Obj, key: &str, default: &'a str) -> &'a str {
    map.get(key).and_then(Value::as_str).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neutral_file_reads_its_gauges_and_ends() {
        let s = Standards::neutral();
        let t24 = s.thickness("24", None).unwrap();
        let t20 = s.thickness("20", None).unwrap();
        assert!(t20 > t24, "a lower gauge number is thicker metal");
        assert!(s.end("s_and_drive").is_ok());
        assert!(s.end("nope").unwrap_err().contains("use one of"));
        assert!(!s.pickable("ends").iter().any(|k| k == "drive"), "hidden ends are not offered");
    }

    #[test]
    fn a_merge_replaces_one_number_and_keeps_the_rest() {
        let mut s = Standards::neutral();
        let before = num(s.end("tdc").unwrap(), "allow", 0.0);
        s.merge(&serde_json::json!({"ends": {"tdc": {"seam_setback_pocket": 9.0}}}));
        let e = s.end("tdc").unwrap();
        assert_eq!(num(e, "seam_setback_pocket", 0.0), 9.0);
        assert_eq!(num(e, "allow", 0.0), before);
    }
}
