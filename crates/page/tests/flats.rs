//! The flat pieces the page draws (the item row's thumbnail, BLANK OUTLINES under a boot) held to
//! the classic's own `fetchBlank` transpose, `pathFrom`, `bendPath` and `frac`
//! (`tests/data/flat_words.json`, made by `tools/golden/page_flats.py`), and the strip driven as a
//! person sees it.

use almostcam_engine::Standards;
use almostcam_page::flat::{Flat, triangles_area, triangulate};
use almostcam_page::jobtable::BlankCache;
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/flat_words.json")).unwrap()
}

#[test]
fn thumbnails_and_outlines_are_what_the_classic_draws() {
    let d = data();
    let blanks = d["blanks"].as_array().unwrap();
    assert_eq!(blanks.len(), 5);
    for (b, c) in blanks.iter().zip(d["classic"].as_array().unwrap()) {
        let f = Flat::from_blank(b).unwrap();
        let name = b["name"].as_str().unwrap();
        assert_eq!(f.x, c["X"].as_f64().unwrap(), "{name}: length along the page");
        assert_eq!(f.h, c["H"].as_f64().unwrap(), "{name}: girth down it");
        assert_eq!(f.fits, c["fits"].as_bool().unwrap(), "{name}: fits");
        let (t, tb) = f.thumb();
        assert_eq!(t, c["thumb"].as_str().unwrap(), "{name}: thumbnail outline");
        assert_eq!(tb, c["thumbBend"].as_str().unwrap(), "{name}: thumbnail bends");
        let (k, w, h) = f.outline_fit();
        assert_eq!(format!("0 0 {w} {h}"), c["vb"].as_str().unwrap(), "{name}: strip box");
        assert_eq!(f.path(k, 6.0, 6.0), c["outD"].as_str().unwrap().to_string() + &holes_of(&f, k), "{name}: strip outline");
        assert_eq!(f.bend_path(k, 6.0, 6.0), c["bendD"].as_str().unwrap(), "{name}: strip bends");
        assert_eq!(f.size_words(), c["size"].as_str().unwrap(), "{name}: size words");
    }
}

/// The classic's strip outline has no holes; the thumbnail's does: the page's `path` carries both.
fn holes_of(f: &Flat, k: f64) -> String {
    let only = Flat { holes: Vec::new(), ..f.clone() };
    let full = f.path(k, 6.0, 6.0);
    full[only.path(k, 6.0, 6.0).len()..].to_string()
}

fn shoelace(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

#[test]
fn a_piece_is_filled_with_triangles_that_cover_exactly_its_area() {
    let d = data();
    for b in d["blanks"].as_array().unwrap() {
        let f = Flat::from_blank(b).unwrap();
        let tris = triangulate(&f.pts);
        assert_eq!(tris.len(), f.pts.len() - 2, "{}: a simple polygon of n points has n - 2 triangles", f.name);
        let (got, want) = (triangles_area(&f.pts, &tris), shoelace(&f.pts));
        assert!((got - want).abs() < 1e-9 * want.max(1.0), "{}: {got} against {want}", f.name);
    }
    // a corner turned inward (an L) is not filled across its notch
    let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
    assert!((triangles_area(&l, &triangulate(&l)) - 7.0).abs() < 1e-9);
    // the same shape wound the other way fills the same
    let r: Vec<[f64; 2]> = l.iter().rev().copied().collect();
    assert!((triangles_area(&r, &triangulate(&r)) - 7.0).abs() < 1e-9);
}

fn page() -> Page {
    Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: std::env::temp_dir().join(format!("almostcam-flats-{}", std::process::id())),
        templates: None,
        jobs_dir: std::env::temp_dir().join(format!("almostcam-flats-jobs-{}", std::process::id())),
    })
}

#[test]
fn the_engine_answers_each_cut_item_with_pieces_of_its_own_size() {
    let mut p = page();
    p.t.add_seed_item();
    let it = p.t.selected().unwrap().clone();
    let std = Standards::neutral();
    let mut cache = BlankCache::default();
    let doc = cache.doc(&it, &std).expect("a straight duct is cut");
    let pieces = Flat::all(&doc);
    assert!(!pieces.is_empty());
    for f in &pieces {
        assert!(f.x > 0.0 && f.h > 0.0 && f.pts.len() >= 3, "{}", f.name);
        // every point sits in the piece's box (the relation the thumbnail's scale relies on)
        assert!(f.pts.iter().all(|q| q[0] >= -1e-6 && q[0] <= f.x + 1e-6 && q[1] >= -1e-6 && q[1] <= f.h + 1e-6));
        let (k, ox, oy) = f.thumb_fit();
        assert!(f.x * k <= 58.0 + 1e-9 && f.h * k <= 32.0 + 1e-9 && ox >= 2.0 - 1e-9 && oy >= 2.0 - 1e-9);
    }
}

#[test]
fn blank_outlines_show_under_a_boot_and_not_under_a_straight_duct() {
    let page = page();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    assert!(h.query_all_by_label("BLANK OUTLINES \u{2014} THIS ITEM").next().is_none());
    h.state_mut().t.set_fit("Boot / U-body");
    for (k, v) in [("d", "24"), ("w", "20"), ("d2", "12"), ("w2", "20"), ("len", "18"), ("str", "2")] {
        h.state_mut().t.set_field(k, v);
    }
    h.run_steps(4);
    assert!(h.query_all_by_label("BLANK OUTLINES \u{2014} THIS ITEM").next().is_some());
    // the boot's pieces are named with their sizes (the strip's words: name, a dot, `H x X blank`)
    let words: Vec<String> = h
        .query_all(egui_kittest::kittest::By::new().predicate(|n| {
            n.label().or_else(|| n.value()).is_some_and(|l| l.contains(" \u{b7} ") || l.contains("blank"))
        }))
        .filter_map(|n| {
            let a = egui_kittest::kittest::NodeT::accesskit_node(&n);
            a.label().or_else(|| a.value())
        })
        .map(|l| l.to_string())
        .collect();
    assert!(words.iter().any(|l| l.ends_with(" blank")), "strip words: {words:?}");
    assert!(!words.iter().any(|l| l.contains("computing")), "strip words: {words:?}");
}
