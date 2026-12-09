//! An engine job's items put back on the takeoff hold what the classic page's own
//! `fromApiItem` and `mapEngineJob` make of them (`tests/data/import_items.json`, run by
//! `tools/golden/page_import_items.py` on made-up engine items: every tile picked fresh, the
//! tiles with rows typed, items written by hand, two jobs).

use almostcam_page::catalog;
use almostcam_page::import::{FromApi, from_api_item, map_engine_job};
use almostcam_page::item::Item;
use almostcam_page::jobfile::item_json;
use serde_json::{Map, Value};

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (
                x.as_f64().unwrap_or(f64::NAN),
                y.as_f64().unwrap_or(f64::NAN),
            );
            (x - y).abs() <= 1e-9 * 1f64.max(x.abs()).max(y.abs())
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn golden() -> Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/import_items.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// An item's fields as the file holds them, less the empty ones (a field that is empty and
/// one that is not there say the same on the page); the seam's double prime is the plain mark
/// here (docs/page-parity.md).
fn fields(it: &Value) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in it.as_object().unwrap() {
        if v.is_null() || v.as_str() == Some("") {
            continue;
        }
        let v = match (k.as_str(), v.as_str()) {
            ("lock", Some(s)) => Value::String(catalog::map_lock(s).to_string()),
            _ => v.clone(),
        };
        m.insert(k.clone(), v);
    }
    m
}

fn item_diff(got: &Item, want: &Value) -> Vec<String> {
    let (g, w) = (fields(&item_json(got)), fields(want));
    let mut bad = Vec::new();
    for (k, v) in &w {
        match g.get(k) {
            Some(x) if same(x, v) => {}
            x => bad.push(format!(
                "item {k}: {}, the classic {v}",
                x.map_or("none".into(), Value::to_string)
            )),
        }
    }
    for (k, v) in &g {
        if !w.contains_key(k) {
            bad.push(format!("item {k}: {v}, the classic has none"));
        }
    }
    bad
}

fn engine_name(e: &Value) -> String {
    e.get("name")
        .and_then(Value::as_str)
        .unwrap_or("A-01")
        .to_string()
}

#[test]
fn every_engine_item_is_put_on_the_takeoff_as_the_classic_page_does() {
    let g = golden();
    let std = &g["std"];
    let mut bad: Vec<String> = Vec::new();
    for case in g["items"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let e = &case["engine"];
        let name = if e.is_object() {
            engine_name(e)
        } else {
            "A-01".into()
        };
        let got = from_api_item(e, &name, Some(std));
        let mut here: Vec<String> = Vec::new();
        match (&got, case["item"].is_null()) {
            (FromApi::No { why, tile }, true) => {
                if Some(why.as_str()) != case["why"].as_str() {
                    here.push(format!("why: {why:?}, the classic {}", case["why"]));
                }
                if tile.as_deref() != case["tile"].as_str() {
                    here.push(format!("tile: {tile:?}, the classic {}", case["tile"]));
                }
            }
            (FromApi::Item(m), false) => {
                if Some(m.tile) != case["tile"].as_str() {
                    here.push(format!("tile: {}, the classic {}", m.tile, case["tile"]));
                }
                here.extend(item_diff(&m.built.item, &case["item"]));
                let lost: Vec<(String, Value)> = m
                    .built
                    .lost
                    .iter()
                    .map(|l| (l.key.clone(), l.was.clone()))
                    .collect();
                let want: Vec<(String, Value)> = case["lost"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| (l["key"].as_str().unwrap().to_string(), l["was"].clone()))
                    .collect();
                if lost.len() != want.len()
                    || !lost
                        .iter()
                        .zip(&want)
                        .all(|(a, b)| a.0 == b.0 && same(&a.1, &b.1))
                {
                    here.push(format!(
                        "lost: {:?}, the classic {:?}",
                        lost.iter().map(|l| &l.0).collect::<Vec<_>>(),
                        want.iter().map(|l| &l.0).collect::<Vec<_>>()
                    ));
                } else {
                    for (l, w) in m.built.lost.iter().zip(case["lost"].as_array().unwrap()) {
                        let now = w.get("now").filter(|v| !v.is_null());
                        if l.now.is_some() != now.is_some()
                            || l.now.as_ref().zip(now).is_some_and(|(a, b)| !same(a, b))
                        {
                            here.push(format!(
                                "lost {}: now {:?}, the classic {:?}",
                                l.key, l.now, now
                            ));
                        }
                    }
                }
                let added: Vec<(String, String)> = m
                    .built
                    .added
                    .iter()
                    .map(|a| (a.key.clone(), a.field.clone()))
                    .collect();
                let want_added: Vec<(String, String)> = case["added"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| {
                        (
                            a["key"].as_str().unwrap().to_string(),
                            a["field"].as_str().unwrap().to_string(),
                        )
                    })
                    .collect();
                if added != want_added {
                    here.push(format!("added: {added:?}, the classic {want_added:?}"));
                }
                let pass: Vec<&str> = m.built.pass.iter().map(String::as_str).collect();
                let want_pass: Vec<&str> = case["pass"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                if pass != want_pass {
                    here.push(format!("pass: {pass:?}, the classic {want_pass:?}"));
                }
                let notes: Vec<&str> = m.built.notes.iter().map(String::as_str).collect();
                let want_notes: Vec<&str> = case["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                if notes != want_notes {
                    here.push(format!("notes: {notes:?}, the classic {want_notes:?}"));
                }
                if !same(&Value::Object(m.built.api.clone()), &case["api"]) {
                    here.push("api: the payload differs from the classic's".into());
                }
            }
            (FromApi::No { why, .. }, false) => here.push(format!(
                "not mapped ({why}), the classic maps it to {}",
                case["tile"]
            )),
            (FromApi::Item(m), true) => here.push(format!(
                "mapped to {}, the classic says {}",
                m.tile, case["why"]
            )),
        }
        if !here.is_empty() {
            bad.push(format!("{id}:\n    {}", here.join("\n    ")));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        g["items"].as_array().unwrap().len(),
        bad.join("\n")
    );
}

#[test]
fn an_engine_job_is_put_on_the_takeoff_as_the_classic_page_does() {
    let g = golden();
    let std = &g["std"];
    let mut bad: Vec<String> = Vec::new();
    for case in g["jobs"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let m = map_engine_job(&case["source"], Some(std));
        let mut here: Vec<String> = Vec::new();
        let items = case["items"].as_array().unwrap();
        if m.items.len() != items.len() {
            here.push(format!(
                "{} items, the classic {}",
                m.items.len(),
                items.len()
            ));
        }
        for (got, want) in m.items.iter().zip(items) {
            for d in item_diff(got, want) {
                here.push(format!("{}: {d}", got.id));
            }
        }
        if u64::from(m.next_id) != case["nextId"].as_u64().unwrap() {
            here.push(format!(
                "next id {}, the classic {}",
                m.next_id, case["nextId"]
            ));
        }
        let un: Vec<(String, String, String)> = m
            .unmapped
            .iter()
            .map(|u| (u.name.clone(), u.typ.clone(), u.reason.clone()))
            .collect();
        let want_un: Vec<(String, String, String)> = case["unmapped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| {
                (
                    u["name"].as_str().unwrap().into(),
                    u["type"].as_str().unwrap().into(),
                    u["reason"].as_str().unwrap().into(),
                )
            })
            .collect();
        if un != want_un {
            here.push(format!("unmapped: {un:?}, the classic {want_un:?}"));
        }
        let idof: Vec<(String, String)> = m
            .id_of
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut want_id: Vec<(String, String)> = case["idOf"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
            .collect();
        want_id.sort();
        if idof != want_id {
            here.push(format!("ids: {idof:?}, the classic {want_id:?}"));
        }
        let tiles: Vec<(String, u64)> = m
            .tiles
            .iter()
            .map(|(k, v)| (k.clone(), *v as u64))
            .collect();
        let mut want_tiles: Vec<(String, u64)> = case["tiles"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_u64().unwrap()))
            .collect();
        want_tiles.sort();
        if tiles != want_tiles {
            here.push(format!("tiles: {tiles:?}, the classic {want_tiles:?}"));
        }
        if m.job_spec != case["jobSpec"].as_str().unwrap() {
            here.push(format!(
                "job spec {:?}, the classic {}",
                m.job_spec, case["jobSpec"]
            ));
        }
        let keyed: Vec<(String, String, Vec<String>)> = m
            .keyed
            .iter()
            .map(|k| {
                (
                    k.name.clone(),
                    k.tile.clone(),
                    k.lost.iter().map(|l| l.key.clone()).collect(),
                )
            })
            .collect();
        let want_keyed: Vec<(String, String, Vec<String>)> = case["keyed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                (
                    k["name"].as_str().unwrap().into(),
                    k["tile"].as_str().unwrap().into(),
                    k["lost"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|l| l["key"].as_str().unwrap().to_string())
                        .collect(),
                )
            })
            .collect();
        if keyed != want_keyed {
            here.push(format!("keyed: {keyed:?}, the classic {want_keyed:?}"));
        }
        if !here.is_empty() {
            bad.push(format!("{id}:\n    {}", here.join("\n    ")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
