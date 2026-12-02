//! Scope tags - the words a shop sorts its work by: drawing, floor, system, change
//! order and two of the shop's own. They label the work and are never part of the cut:
//! no pattern, nest or post reads them. Older jobs wrote floor and system only inside
//! `location` as "FLOOR / SYS"; `scope_of` keeps reading that.

use crate::pipeline::py_str;
use serde_json::{Map, Value};
use std::cmp::Ordering;

/// (key, the shop's word) in the order every screen and report shows them.
pub const SCOPE_FIELDS: [(&str, &str); 6] = [("drawing", "Drawing"), ("floor", "Floor"), ("system", "System"), ("change_order", "Change order"), ("user1", "User 1"), ("user2", "User 2")];
/// The longest tag kept.
pub const MAX_LEN: usize = 60;

fn label(k: &str) -> Option<&'static str> {
    SCOPE_FIELDS.iter().find(|f| f.0 == k).map(|f| f.1)
}

fn keys() -> String {
    SCOPE_FIELDS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")
}

/// A value as a tag: none -> "", a whole float -> its integer, white space collapsed.
pub fn text(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) => return String::new(),
        Some(Value::Number(n)) if n.is_f64() && n.as_f64().is_some_and(|f| f.is_finite() && f == f.trunc()) => format!("{}", n.as_f64().unwrap() as i64),
        Some(v) => py_str(v),
    };
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "2 / SA-1" -> ("2", "SA-1"); "Level 3" -> ("Level 3", "").
pub fn location_parts(location: Option<&Value>) -> (String, String) {
    let loc = text(location);
    match loc.split_once('/') {
        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
        None => (loc.trim().to_string(), String::new()),
    }
}

/// The six tags of an item (or of a blank's `meta.item`), each "" when not tagged;
/// floor / system fall back to the location's "FLOOR / SYS" halves.
pub fn scope_of(it: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, _) in SCOPE_FIELDS {
        out.insert(k.into(), Value::String(text(it.get(k))));
    }
    let (lf, ls) = location_parts(it.get("location"));
    if out["floor"].as_str() == Some("") {
        out.insert("floor".into(), Value::String(lf));
    }
    if out["system"].as_str() == Some("") {
        out.insert("system".into(), Value::String(ls));
    }
    out
}

fn tag<'a>(sc: &'a Map<String, Value>, k: &str) -> &'a str {
    sc.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The scope words of an item checked in place (the front door): each a word or a
/// number, at most `MAX_LEN` characters; a missing tag stays missing, a null one goes.
pub fn clean_scope(item: &mut Map<String, Value>, name: &str) -> Result<(), String> {
    for (k, lab) in SCOPE_FIELDS {
        let Some(v) = item.get(k) else { continue };
        let t = match v {
            Value::Null => {
                item.remove(k);
                continue;
            }
            Value::String(_) | Value::Number(_) => text(Some(v)),
            other => {
                let ty = match other {
                    Value::Bool(_) => "bool",
                    Value::Array(_) => "list",
                    _ => "dict",
                };
                return Err(format!("{name}: {} must be a word or a number, not {ty}", lab.to_lowercase()));
            }
        };
        let n = t.chars().count();
        if n > MAX_LEN {
            return Err(format!("{name}: {} is {n} characters - keep it to {MAX_LEN}", lab.to_lowercase()));
        }
        item.insert(k.into(), Value::String(t));
    }
    Ok(())
}

/// Does the item pass a filter {key: value}? A value matches the tag case-blind; "" or
/// null = any; "-" = the tag is empty (untagged items). Keys that are not scope tags
/// are passed over.
pub fn matches(item: &Map<String, Value>, flt: Option<&Map<String, Value>>) -> bool {
    let Some(flt) = flt.filter(|f| !f.is_empty()) else { return true };
    let sc = scope_of(item);
    for (k, want) in flt {
        if label(k).is_none() || want.is_null() || want.as_str() == Some("") {
            continue;
        }
        let w = text(Some(want));
        let have = tag(&sc, k);
        if w == "-" {
            if !have.is_empty() {
                return false;
            }
        } else if have.to_lowercase() != w.to_lowercase() {
            return false;
        }
    }
    true
}

/// A natural sort key: "M-10" after "M-9", blanks last.
#[derive(Clone, Debug)]
pub struct Nat(Option<Vec<Tok>>);

#[derive(Clone, Debug)]
enum Tok {
    Num(String),
    Txt(String),
}

impl Ord for Tok {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self, o) {
            (Tok::Num(a), Tok::Num(b)) => {
                let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                a.len().cmp(&b.len()).then_with(|| a.cmp(b))
            }
            (Tok::Num(_), Tok::Txt(_)) => Ordering::Less,
            (Tok::Txt(_), Tok::Num(_)) => Ordering::Greater,
            (Tok::Txt(a), Tok::Txt(b)) => a.cmp(b),
        }
    }
}

impl PartialEq for Tok {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Tok {}

impl PartialOrd for Tok {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Nat {
    fn cmp(&self, o: &Self) -> Ordering {
        match (&self.0, &o.0) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        }
    }
}

impl PartialEq for Nat {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Nat {}

impl PartialOrd for Nat {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// The natural sort key of a tag.
pub fn nat(s: &str) -> Nat {
    if s.is_empty() {
        return Nat(None);
    }
    let mut toks: Vec<Tok> = Vec::new();
    for c in s.chars() {
        let d = c.is_ascii_digit();
        match toks.last_mut() {
            Some(Tok::Num(t)) if d => t.push(c),
            Some(Tok::Txt(t)) if !d => t.extend(c.to_lowercase()),
            _ => toks.push(if d { Tok::Num(c.to_string()) } else { Tok::Txt(c.to_lowercase().collect()) }),
        }
    }
    Nat(Some(toks))
}

/// Every distinct value of each tag among the scopes given (the filter pick lists), in
/// natural order.
pub fn values_in<'a>(scopes: impl IntoIterator<Item = &'a Map<String, Value>>) -> Map<String, Value> {
    let mut seen: Vec<Vec<String>> = vec![Vec::new(); SCOPE_FIELDS.len()];
    for sc in scopes {
        let sc = scope_of(sc);
        for (k, (key, _)) in SCOPE_FIELDS.iter().enumerate() {
            let v = tag(&sc, key);
            if !v.is_empty() && !seen[k].iter().any(|s| s == v) {
                seen[k].push(v.to_string());
            }
        }
    }
    let mut out = Map::new();
    for ((key, _), mut vs) in SCOPE_FIELDS.iter().zip(seen) {
        vs.sort_by(|a, b| nat(a).cmp(&nat(b)).then_with(|| a.cmp(b)));
        out.insert(key.to_string(), Value::from(vs));
    }
    out
}

/// The items that pass the filter.
pub fn filter_items<'a>(items: &'a [Map<String, Value>], flt: Option<&Map<String, Value>>) -> Vec<&'a Map<String, Value>> {
    items.iter().filter(|it| matches(it, flt)).collect()
}

/// Sorted (stably) by the scope keys given: natural order, untagged last.
pub fn sort_items(items: &[Map<String, Value>], by: &[&str]) -> Result<Vec<Map<String, Value>>, String> {
    if let Some(k) = by.iter().find(|k| label(k).is_none()) {
        return Err(format!("cannot sort by '{k}' - the scope tags are {}", keys()));
    }
    let mut out: Vec<(Vec<Nat>, Map<String, Value>)> = items
        .iter()
        .map(|it| {
            let sc = scope_of(it);
            (by.iter().map(|k| nat(tag(&sc, k))).collect(), it.clone())
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out.into_iter().map(|x| x.1).collect())
}

/// [(tag, items)] in natural order of the tag; untagged items last under "".
pub fn group_items<T: Clone>(items: &[(Map<String, Value>, T)], key: &str) -> Result<Vec<(String, Vec<T>)>, String> {
    if label(key).is_none() {
        return Err(format!("cannot group by '{key}' - the scope tags are {}", keys()));
    }
    let mut groups: Vec<(String, Vec<T>)> = Vec::new();
    for (it, t) in items {
        let g = tag(&scope_of(it), key).to_string();
        match groups.iter_mut().find(|x| x.0 == g) {
            Some(x) => x.1.push(t.clone()),
            None => groups.push((g, vec![t.clone()])),
        }
    }
    groups.sort_by_key(|a| nat(&a.0));
    Ok(groups)
}

/// "DWG M-201 · FL 2 · SYS SA-1 · CO 3" - the tags that are set, of the keys given.
pub fn scope_line(sc: &Map<String, Value>, keys: &[&str]) -> String {
    let short = |k: &str| match k {
        "drawing" => "DWG",
        "floor" => "FL",
        "system" => "SYS",
        "change_order" => "CO",
        "user1" => "U1",
        "user2" => "U2",
        _ => "",
    };
    keys.iter().filter(|k| !tag(sc, k).is_empty()).map(|k| format!("{} {}", short(k), tag(sc, k))).collect::<Vec<_>>().join(" \u{b7} ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tags_filters_and_natural_order() {
        let it = json!({"location": "2 / SA-1", "drawing": " M-201 ", "change_order": 3.0}).as_object().unwrap().clone();
        let sc = scope_of(&it);
        assert_eq!((tag(&sc, "floor"), tag(&sc, "system"), tag(&sc, "drawing"), tag(&sc, "change_order")), ("2", "SA-1", "M-201", "3"));
        let f = |v: Value| v.as_object().unwrap().clone();
        assert!(matches(&it, Some(&f(json!({"system": "sa-1", "user1": "", "bogus": "x"})))));
        assert!(!matches(&it, Some(&f(json!({"drawing": "-"})))));
        assert!(matches(&it, Some(&f(json!({"user2": "-"})))));
        let mut v = vec!["M-10", "", "M-9", "m-9a", "A"];
        v.sort_by_key(|s| nat(s));
        assert_eq!(v, ["A", "M-9", "m-9a", "M-10", ""]);
        assert!(nat("7") == nat("007") && nat("M-9") < nat("M-10"));
        assert_eq!(scope_line(&sc, &["drawing", "user1", "floor"]), "DWG M-201 \u{b7} FL 2");
        let mut bad = f(json!({"floor": true}));
        assert_eq!(clean_scope(&mut bad, "A-1").unwrap_err(), "A-1: floor must be a word or a number, not bool");
    }
}
