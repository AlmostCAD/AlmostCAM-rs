//! Every tile this page builds, picked on the seed item, holds and posts what the classic
//! page holds and posts for it (`tests/data/tile_picks.json`, from the classic program's own
//! capture of its page: `tools/golden/page_tiles.py`).

use almostcam_page::Takeoff;
use almostcam_page::catalog;
use almostcam_page::item::api_item;
use serde_json::Value;

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

fn picks() -> serde_json::Map<String, Value> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tile_picks.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// What failed for one tile, or nothing.
fn check(name: &str, want: &Value) -> Vec<String> {
    let mut bad = Vec::new();
    let mut t = Takeoff::new();
    t.set_fit(name);
    let it = t.selected().unwrap().clone();
    let wi = want["item"].as_object().unwrap();
    for (k, v) in wi {
        let Some(v) = v.as_str() else { continue };
        if k == "id" || k == "dxf" {
            continue;
        }
        // the seam's double prime is written with a plain inch mark (the window's font has
        // none; docs/page-parity.md): both map to one standards key
        if k == "lock" && catalog::map_lock(it.get(k)) == catalog::map_lock(v) {
            continue;
        }
        if it.get(k) != v {
            bad.push(format!("item {k}: {:?}, the classic {v:?}", it.get(k)));
        }
    }
    for (k, v) in &it.f {
        if !v.is_empty() && !wi.contains_key(k) {
            bad.push(format!("item {k}: {v:?}, the classic has none"));
        }
    }
    let got = Value::Object(api_item(&it));
    let wp = want["payload"].as_object().unwrap();
    let go = got.as_object().unwrap();
    for (k, v) in wp {
        // an undefined key of the classic's item was captured as null: not posted
        if v.is_null() && !go.contains_key(k) {
            continue;
        }
        match go.get(k) {
            Some(g) if same(g, v) => {}
            g => bad.push(format!("payload {k}: {}, the classic {v}", g.map_or("none".to_string(), Value::to_string))),
        }
    }
    for k in go.keys() {
        if !wp.contains_key(k) {
            bad.push(format!("payload {k}: posted, the classic does not"));
        }
    }
    bad
}

#[test]
fn every_gap2_tile_picks_and_posts_as_the_classic_page() {
    let picks = picks();
    let mut failed = Vec::new();
    for t in catalog::G2_TILES {
        let want = picks.get(t.name).unwrap_or_else(|| panic!("{} is not in the classic's picks", t.name));
        let bad = check(t.name, want);
        if !bad.is_empty() {
            failed.push(format!("{}:\n  {}", t.name, bad.join("\n  ")));
        }
    }
    assert_eq!(catalog::G2_TILES.len(), 65);
    assert!(failed.is_empty(), "{} tiles differ:\n{}", failed.len(), failed.join("\n"));
}

/// The first 27 tiles too (built in round 20).
#[test]
fn every_first_batch_tile_picks_and_posts_as_the_classic_page() {
    let picks = picks();
    let mut failed = Vec::new();
    for t in catalog::TILES {
        let bad = check(t.name, &picks[t.name]);
        if !bad.is_empty() {
            failed.push(format!("{}:\n  {}", t.name, bad.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{} tiles differ:\n{}", failed.len(), failed.join("\n"));
}
