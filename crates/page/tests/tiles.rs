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
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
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
            g => bad.push(format!(
                "payload {k}: {}, the classic {v}",
                g.map_or("none".to_string(), Value::to_string)
            )),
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
        let want = picks
            .get(t.name)
            .unwrap_or_else(|| panic!("{} is not in the classic's picks", t.name));
        let bad = check(t.name, want);
        if !bad.is_empty() {
            failed.push(format!("{}:\n  {}", t.name, bad.join("\n  ")));
        }
    }
    assert_eq!(catalog::G2_TILES.len(), 65);
    assert!(
        failed.is_empty(),
        "{} tiles differ:\n{}",
        failed.len(),
        failed.join("\n")
    );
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
    assert!(
        failed.is_empty(),
        "{} tiles differ:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// The classic library's rows of the tiles outside the gap2 batch: their group, family,
/// engine type, dimension rows and own labels, what a pick sets, and the flags that change
/// what the tile shows or posts (`tests/data/tile_defs.json`, from the classic page's own
/// registry: `tools/golden/page_tile_defs.py`).
#[test]
fn every_built_library_tile_holds_the_classic_row() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tile_defs.json");
    let defs: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let mut failed = Vec::new();
    let mut built = 0;
    for t in catalog::TILES.iter().chain(catalog::CUSTOM_TILES) {
        built += 1;
        let Some(d) = defs.iter().find(|d| d["name"] == t.name) else {
            failed.push(format!("{}: not in the classic's registry", t.name));
            continue;
        };
        let mut bad = Vec::new();
        let mut chk = |what: &str, ok: bool| {
            if !ok {
                bad.push(what.to_string());
            }
        };
        chk("group", d["cat"] == t.cat);
        chk("family", d["gen"] == t.family);
        chk("engine type", d["api"] == t.api);
        let fields: Vec<(String, Option<String>)> = d["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f[0].as_str().unwrap().to_string(),
                    f[1].as_str().map(str::to_string),
                )
            })
            .collect();
        let ours: Vec<(String, Option<String>)> = t
            .fields
            .iter()
            .map(|f| (f.0.to_string(), f.1.map(str::to_string)))
            .collect();
        chk("dimension rows and labels", fields == ours);
        let preset = d["preset"].as_object().unwrap();
        // the double prime is written with a plain inch mark (docs/page-parity.md)
        let plain = |s: &str| s.replace('\u{2033}', "\"");
        chk(
            "what a pick sets",
            preset.len() == t.preset.len()
                && t.preset.iter().all(|(k, v)| {
                    preset.get(*k).and_then(Value::as_str).map(plain) == Some(plain(v))
                }),
        );
        chk("chip", d["chip"].as_str().map(plain) == t.chip.map(plain));
        chk("EST", d["est"] == t.est);
        chk("boot", d["boot"] == t.boot);
        chk("same-size offset", d["same_size"] == t.same_size);
        chk("curb corner", d["corner"].as_str() == t.corner);
        chk("shoe style row", d["shoe_style"] == t.shoe_style);
        chk("connector rows", d["conns"] == t.conns);
        chk("Side B connector", d["conn_b"] == t.conn_b);
        chk("custom part", d["dxf"] == t.dxf);
        if !bad.is_empty() {
            failed.push(format!("{}: {}", t.name, bad.join(", ")));
        }
    }
    assert!(built >= 31);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Tiles picked fresh and then typed into post and say what the classic page's own
/// `apiItem` and `dimsFor` give for the same item (`tests/data/tile_fits.json`, from
/// `tools/golden/page_tile_fits.py`: it runs the classic page's code on each case).
#[test]
fn typed_tiles_post_and_say_what_the_classic_page_does() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tile_fits.json");
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert!(!cases.is_empty());
    let mut failed = Vec::new();
    for c in &cases {
        let fit = c["fit"].as_str().unwrap();
        let mut t = Takeoff::new();
        t.set_fit(fit);
        for (k, v) in c["set"].as_object().unwrap() {
            t.set_field(k, v.as_str().unwrap());
        }
        let it = t.selected().unwrap().clone();
        let got = Value::Object(api_item(&it));
        let mut bad = Vec::new();
        for (k, want) in c["payload"].as_object().unwrap() {
            match got.get(k) {
                Some(g) if same(g, want) => {}
                g => bad.push(format!(
                    "payload {k}: {}, the classic {want}",
                    g.map_or("none".to_string(), Value::to_string)
                )),
            }
        }
        for k in got.as_object().unwrap().keys() {
            if !c["payload"].as_object().unwrap().contains_key(k) {
                bad.push(format!("payload {k}: posted, the classic does not"));
            }
        }
        let dims = almostcam_page::item::dims_for(&it);
        let want = c["dims"]
            .as_str()
            .unwrap()
            .replace('\u{2192}', "->")
            .replace('\u{2033}', "\"");
        if dims != want {
            bad.push(format!("size words {dims:?}, the classic {want:?}"));
        }
        if !bad.is_empty() {
            failed.push(format!("{fit} {}:\n  {}", c["set"], bad.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The custom part: its sample plate and the payload it posts are the classic's.
#[test]
fn the_custom_part_picks_and_posts_the_sample_plate_as_the_classic_page() {
    let picks = picks();
    let want = &picks["Custom part (DXF)"];
    let bad = check("Custom part (DXF)", want);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    let mut t = Takeoff::new();
    t.set_fit("Custom part (DXF)");
    let it = t.selected().unwrap();
    let got: Value = serde_json::from_str(it.get("dxf")).unwrap();
    assert!(same(&got, &want["item"]["dxf"]), "{got}");
    assert_eq!(want["item"]["dxfSample"], Value::Bool(true));
    assert!(!it.get("dxfSample").is_empty());
}
