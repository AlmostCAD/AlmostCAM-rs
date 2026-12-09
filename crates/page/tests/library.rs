//! The fitting library held to the classic page's own search and filter code
//! (`tests/data/tile_find.json`, made by `tools/golden/page_tile_find.py`, which runs the classic's
//! `matchesFitQ`, `passes` and group building under `node`), and driven as a person drives it.

use almostcam_engine::Standards;
use almostcam_page::catalog;
use almostcam_page::library::{self, Density, Lib, Show};
use almostcam_page::{Page, PageSetup};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::Value;
use std::path::PathBuf;

fn data() -> Value {
    serde_json::from_str(include_str!("data/tile_find.json")).unwrap()
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-lib-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn every_tile_has_its_classic_words_and_icon() {
    let d = data();
    let tiles = d["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 136);
    for t in tiles {
        let name = t["name"].as_str().unwrap();
        let tile = catalog::tile_of(name).unwrap_or_else(|| panic!("no tile {name}"));
        assert_eq!(tile.cat, t["cat"].as_str().unwrap(), "{name}: group");
        assert_eq!(tile.est, t["est"].as_bool().unwrap(), "{name}: EST");
        let f = library::find_of(name).unwrap();
        assert_eq!(f.tip, t["tip"].as_str().unwrap(), "{name}: tip");
        assert_eq!(f.aka.len(), t["aka"].as_array().unwrap().len(), "{name}: aliases");
        let icon = library::icon_of(name).unwrap_or_else(|| panic!("{name}: no icon"));
        assert!(
            icon.iter().all(|(_, polys)| polys.iter().all(|p| p.len() >= 3)),
            "{name}: icon polygons"
        );
    }
    assert_eq!(library::in_order().count(), 136);
}

#[test]
fn search_family_and_show_give_the_classic_groups() {
    let d = data();
    let favs: Vec<String> = d["favs"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    let fams = library::FAMILIES;
    let mut n = 0;
    for c in d["cases"].as_array().unwrap() {
        let mut lib = Lib::default();
        lib.favs = favs.clone();
        lib.fam = fams.iter().find(|f| f.0 == c["fam"].as_str().unwrap()).unwrap().0;
        lib.show = match c["filter"].as_str().unwrap() {
            "CUT" => Show::Cut,
            "EST" => Show::Est,
            "FAV" => Show::Fav,
            _ => Show::All,
        };
        let q = c["q"].as_str().unwrap().to_lowercase();
        let got: Vec<(String, Vec<String>)> = lib
            .rows(&q)
            .into_iter()
            .map(|(cat, ts)| (cat, ts.iter().map(|t| t.name.to_string()).collect()))
            .collect();
        let want: Vec<(String, Vec<String>)> = c["cats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                (
                    g[0].as_str().unwrap().to_string(),
                    g[1].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect(),
                )
            })
            .collect();
        assert_eq!(got, want, "q {:?} family {} show {}", c["q"], c["fam"], c["filter"]);
        n += 1;
    }
    assert_eq!(n, 224);
}

#[test]
fn favourites_and_tile_size_are_kept_beside_the_jobs() {
    let root = dir("prefs");
    std::fs::create_dir_all(&root).unwrap();
    let mut a = Lib::load(&root);
    assert_eq!(a.density, Density::M);
    assert!(a.favs.is_empty());
    assert!(a.toggle_fav("Offset"));
    assert!(a.toggle_fav("Blank"));
    assert!(!a.toggle_fav("Offset"));
    a.set_density(Density::L);
    let b = Lib::load(&root);
    assert_eq!(b.favs, vec!["Blank".to_string()]);
    assert_eq!(b.density, Density::L);
    // the classic's columns and icon widths for each size
    assert_eq!(
        Density::EACH.map(|d| (d.cols(), d.icon_w() as u32)),
        [(4, 34), (3, 44), (2, 58)]
    );
}

fn harness(tag: &str, size: egui::Vec2) -> Harness<'static, Page> {
    let page = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir(tag),
        templates: None,
        jobs_dir: dir(&format!("{tag}-jobs")),
    });
    let mut h = Harness::builder()
        .with_size(size)
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| {
        !matches!(n.role(), Role::Label | Role::GenericContainer | Role::Unknown | Role::Window)
            && n.label().as_deref() == Some(l.as_str())
    }))
    .next()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(3);
}

fn search(h: &mut Harness<'static, Page>, text: &str) {
    h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Find a fitting"))
        .focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Find a fitting"))
        .type_text(text);
    h.run_steps(3);
}

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn stars_show_and_families_narrow_the_library() {
    let mut h = harness("ui", egui::vec2(1500.0, 1000.0));
    // a tile out of the library's view has no node: find it by an alias, as a person does
    search(&mut h, "double offset");
    assert!(shows(&h, "Add Offset to favorites"));
    click(&mut h, "Add Offset to favorites");
    assert!(h.state().lib.is_fav("Offset"));
    assert!(shows(&h, "Remove Offset from favorites"));
    search(&mut h, "");
    // FAVS keeps only the starred tile
    click(&mut h, "FAVS");
    assert_eq!(h.state().lib.show, Show::Fav);
    assert!(shows(&h, "Offset"));
    assert!(!shows(&h, "Transition"));
    click(&mut h, "ALL");
    assert_eq!(h.state().lib.show, Show::All);
    // a family keeps only its group
    click(&mut h, "Rect elbows");
    assert_eq!(h.state().lib.fam, "RECT ELBOWS");
    assert!(!shows(&h, "Transition"));
    search(&mut h, "radius elbow");
    assert!(shows(&h, "Radius elbow"));
    search(&mut h, "");
    click(&mut h, "All families");
    search(&mut h, "transition");
    assert!(shows(&h, "Transition"));
    search(&mut h, "");
    // the search finds a tile by one of its aliases (no tile is named "swan neck")
    search(&mut h, "swan neck");
    assert!(shows(&h, "Ogee offset"));
    assert!(!shows(&h, "Transition"));
}

#[test]
fn tile_size_buttons_change_the_columns_and_are_kept() {
    let mut h = harness("size", egui::vec2(1500.0, 1000.0));
    assert_eq!(h.state().lib.density, Density::M);
    click(&mut h, "Small tiles");
    assert_eq!(h.state().lib.density, Density::S);
    click(&mut h, "Large tiles");
    assert_eq!(h.state().lib.density, Density::L);
}

#[test]
fn a_narrow_window_gives_the_library_a_fittings_button() {
    let mut h = harness("narrow", egui::vec2(800.0, 900.0));
    assert!(shows(&h, "FITTINGS"));
    assert!(!shows(&h, "FITTING LIBRARY"));
    assert!(!h.state().picker);
    click(&mut h, "FITTINGS");
    assert!(h.state().picker);
    assert!(shows(&h, "CHOOSE A FITTING"));
    let mut wide = harness("wide", egui::vec2(1500.0, 900.0));
    assert!(!shows(&wide, "FITTINGS"));
    assert!(shows(&wide, "FITTING LIBRARY"));
    wide.run_steps(1);
}

#[test]
fn arrows_rove_the_size_chips_and_f_stars_a_tile() {
    let mut h = harness("keys", egui::vec2(1500.0, 1000.0));
    // the chips: Right and End, Left and Home move the focus along the row
    h.get_by_label("10\u{d7}8").focus();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(3);
    assert!(h.get_by_label("12\u{d7}8").is_focused());
    h.key_press(Key::End);
    h.run_steps(3);
    assert!(h.get_by_label("24\u{d7}12").is_focused());
    h.key_press(Key::Home);
    h.run_steps(3);
    assert!(h.get_by_label("8\u{d7}8").is_focused());
    h.key_press(Key::ArrowLeft);
    h.run_steps(3);
    assert!(h.get_by_label("8\u{d7}8").is_focused());
    // on a tile: Right goes to the next tile, F stars it
    let first = library::in_order().next().unwrap().name;
    let second = library::in_order().nth(1).unwrap().name;
    let tile = |h: &Harness<'static, Page>, name: &'static str| {
        h.query_all(By::new().predicate(move |n| {
            n.label().as_deref() == Some(name)
                && !matches!(n.role(), Role::Label | Role::GenericContainer | Role::Unknown | Role::Window)
        }))
        .next()
        .is_some_and(|n| n.is_focused())
    };
    h.query_all(By::new().predicate(move |n| {
        n.label().as_deref() == Some(first) && !matches!(n.role(), Role::Label | Role::GenericContainer | Role::Unknown | Role::Window)
    }))
    .next()
    .unwrap()
    .focus();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(3);
    assert!(tile(&h, second));
    h.key_press_modifiers(Modifiers::NONE, Key::F);
    h.run_steps(3);
    assert!(h.state().lib.is_fav(second));
}

#[test]
fn a_change_lights_the_items_row_for_a_second() {
    let mut h = harness("flash", egui::vec2(1500.0, 1000.0));
    h.run_steps(3);
    assert_eq!(h.state().flashed(), None);
    // a size chip changes the item: its row lights, then goes out when its second is up
    click(&mut h, "10\u{d7}8");
    assert_eq!(h.state().flashed(), Some("A-01"));
    let until = h.state().flash.as_ref().unwrap().1;
    assert!(until > h.state().now && until <= h.state().now + 1.0 + 1e-9);
    h.state_mut().flash = Some(("A-01".into(), 0.0));
    h.run_steps(2);
    assert_eq!(h.state().flashed(), None);
    // + ADD and DUPLICATE light the new row
    click(&mut h, "DUPLICATE A-01");
    assert_eq!(h.state().flashed(), Some("A-02"));
}

/// The icons are filled the way the classic's SVG fills them: a ring inside a ring is a hole the
/// parts beneath show through, so a part never fills more than its rings' outer area.
#[test]
fn an_icon_part_with_a_ring_inside_it_has_a_hole() {
    use almostcam_page::flat::fill_triangles;
    let area = |r: &[[f64; 2]]| (0..r.len()).map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1]).sum::<f64>().abs() / 2.0;
    let (mut holed, mut parts) = (0, 0);
    for t in data()["tiles"].as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        for (_, polys) in library::icon_of(name).unwrap() {
            let rings: Vec<Vec<[f64; 2]>> = polys.iter().map(|r| r.iter().map(|q| [f64::from(q[0]), f64::from(q[1])]).collect()).collect();
            let filled: f64 = fill_triangles(&rings).iter().map(|t| area(t)).sum();
            let biggest = rings.iter().map(|r| area(r)).fold(0.0, f64::max);
            parts += 1;
            assert!(filled > 0.0, "{name}: a part with nothing filled");
            // a ring that crosses itself has less shoelace area than it covers, so the bound is
            // each ring's bounding box
            let boxes: f64 = rings
                .iter()
                .map(|r| {
                    let (lo, hi) = r.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), q| ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])]));
                    (hi[0] - lo[0]) * (hi[1] - lo[1])
                })
                .sum();
            assert!(filled <= boxes + 1e-6, "{name}: filled more than it has");
            if rings.len() > 1 && filled < biggest - 1e-6 {
                holed += 1;
            }
        }
    }
    assert!(parts > 100 && holed > 0, "{parts} parts, {holed} with a hole");
}
