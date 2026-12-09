//! The drawings beside the Shop Standards rows, held to the classic's own `stdThumb`
//! (`tests/data/std_thumbs.json`, made by `tools/golden/page_thumbs.py`, which runs the
//! classic's function under `node` on every row label of its own standards tab and on a few
//! more that reach each branch).

use almostcam_page::thumbs::{ThumbPath, flatten, std_thumb};
use serde_json::Value;

#[test]
fn every_row_gets_the_drawing_the_classic_gives_it() {
    let doc: Vec<Value> = serde_json::from_str(include_str!("data/std_thumbs.json")).unwrap();
    assert!(doc.len() > 60);
    let mut drawn = 0;
    for c in &doc {
        let (label, group) = (c["label"].as_str().unwrap(), c["group"].as_str().unwrap());
        let want = &c["classic"];
        let got = std_thumb(label, group);
        assert_eq!(got.has, want["hasThumb"].as_bool().unwrap(), "{label} / {group}");
        let paths: Vec<ThumbPath> = want["tp"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| ThumbPath {
                d: p["d"].as_str().unwrap().into(),
                fill: p["f"].as_str().unwrap().into(),
                stroke: p["s"].as_str().unwrap().into(),
                w: p["w"].as_f64().unwrap(),
                dash: p["da"].as_str().unwrap().into(),
            })
            .collect();
        assert_eq!(got.paths, paths, "{label} / {group}");
        drawn += usize::from(got.has);
    }
    assert!(drawn > 30, "{drawn} rows have a drawing");
}

#[test]
fn every_drawing_path_reads_and_stays_in_its_box() {
    let doc: Vec<Value> = serde_json::from_str(include_str!("data/std_thumbs.json")).unwrap();
    for c in &doc {
        for p in c["classic"]["tp"].as_array().unwrap() {
            let d = p["d"].as_str().unwrap();
            let subs = flatten(d);
            assert!(!subs.is_empty(), "{d}");
            for s in &subs {
                for q in s {
                    assert!((-1.0..=77.0).contains(&q.0) && (-1.0..=43.0).contains(&q.1), "{d}: {q:?}");
                }
            }
        }
    }
}

#[test]
fn paths_end_where_the_classics_svg_ends_them() {
    // a hem: a half-round turns the line back up (relative arc, then a line back)
    let hem = flatten("M10,22 h40 a5,5 0 0,1 0,-10 h-8");
    let end = hem[0].last().unwrap();
    assert!((end.0 - 42.0).abs() < 1e-6 && (end.1 - 12.0).abs() < 1e-6, "{end:?}");
    // sweep 1 turns clockwise on the screen: the half-round bulges out to the left of the
    // straight line from (50,22) to (50,12), as far as its radius
    assert!(hem[0].iter().any(|p| p.0 < 47.0 && p.0 > 44.0 && p.1 > 12.0 && p.1 < 22.0));
    // implicit line pairs after a relative line, and two moves make two subpaths
    let s = flatten("M8,20 h24 l3,4 3,-4 h24");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0], vec![(8.0, 20.0), (32.0, 20.0), (35.0, 24.0), (38.0, 20.0), (62.0, 20.0)]);
    assert_eq!(flatten("M8,22 h44 M52,22 l10,-8").len(), 2);
    // a closed box ends where it began
    let b = flatten("M12,14 h6 v14 h-6 Z");
    assert_eq!(b[0].first(), b[0].last());
}

#[test]
fn the_corner_drawings_ruler_has_a_tick_word_at_every_whole_inch() {
    // the classic's loop: for (t = 0; t <= Math.floor(maxX); t++) ticks.push(t + '"')
    assert_eq!(almostcam_page::speclib::ruler(3.0), ["0\"", "1\"", "2\"", "3\""]);
    assert_eq!(almostcam_page::speclib::ruler(2.75), ["0\"", "1\"", "2\""]);
    assert_eq!(almostcam_page::speclib::ruler(0.4), ["0\""]);
}
