//! The classic's flat estimates for the tiles it does not cut, held to its own code run on made-up
//! items (`tests/data/est_flats.json`, from `tools/golden/page_estflats.py`).

use almostcam_page::estflat::estimate;
use almostcam_page::item::Item;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn every_estimate_is_what_the_classic_draws() {
    let d: Value = serde_json::from_str(include_str!("data/est_flats.json")).unwrap();
    let seams = d["seams"].clone();
    let seam = move |key: &str| {
        let s = &seams[key];
        (s["allow_a"].as_f64().unwrap_or(0.0), s["allow_b"].as_f64().unwrap_or(0.0))
    };
    let cases = d["cases"].as_array().unwrap();
    let want = d["classic"].as_array().unwrap();
    assert_eq!(cases.len(), want.len());
    for (n, (c, w)) in cases.iter().zip(want).enumerate() {
        let mut it = Item::default();
        // the tile named by the case's fitting
        it.set("fit", c["it"]["fit"].as_str().unwrap());
        for (k, v) in c["it"].as_object().unwrap() {
            it.set(k, v.as_str().unwrap());
        }
        let got = estimate(&it, &seam).unwrap_or_else(|| panic!("case {n}: no estimate for {}", it.get("fit")));
        let w = w.as_array().unwrap();
        assert_eq!(got.len(), w.len(), "case {n}: pieces");
        for (i, (g, p)) in got.iter().zip(w).enumerate() {
            assert!(close(g.x, p["X"].as_f64().unwrap()), "case {n} piece {i}: X");
            assert!(close(g.h, p["H"].as_f64().unwrap()), "case {n} piece {i}: H");
            assert_eq!(g.name, p["name"].as_str().unwrap(), "case {n} piece {i}: name");
            let pts = p["pts"].as_array().unwrap();
            assert_eq!(g.pts.len(), pts.len(), "case {n} piece {i}: points");
            for (a, b) in g.pts.iter().zip(pts) {
                assert!(close(a[0], b[0].as_f64().unwrap()) && close(a[1], b[1].as_f64().unwrap()), "case {n} piece {i}: a point");
            }
            let bends = p["bends"].as_array().unwrap();
            assert_eq!(g.bends.len(), bends.len(), "case {n} piece {i}: bends");
            for (a, b) in g.bends.iter().zip(bends) {
                assert!((0..4).all(|k| close(a[k], b[k].as_f64().unwrap())), "case {n} piece {i}: a bend");
            }
        }
    }
}

#[test]
fn every_display_only_tile_has_an_estimate() {
    let none = |_: &str| (0.0, 0.0);
    for tile in almostcam_page::catalog::TILES.iter().filter(|t| t.est) {
        let mut it = Item::default();
        it.set("fit", tile.name);
        // a picked tile holds the seed's size and what the pick sets
        it.set("w", "20");
        it.set("d", "12");
        for (k, v) in tile.preset {
            it.set(k, v);
        }
        let got = estimate(&it, &none);
        assert!(got.is_some_and(|p| !p.is_empty() && p[0].x > 0.0 && p[0].h > 0.0), "{}", tile.name);
    }
}
