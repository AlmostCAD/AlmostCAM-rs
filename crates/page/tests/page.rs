//! The page's controls driven as a person drives them (egui_kittest, no GPU): every built
//! control is clicked, typed into or picked from, and the job it leaves is checked.

use almostcam_engine::Standards;
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use std::path::PathBuf;

fn out_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn harness(tag: &str) -> Harness<'static, Page> {
    let page = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: out_dir(tag),
        templates: None,
        jobs_dir: out_dir(&format!("{tag}-jobs")),
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    h
}

fn is_control(r: Role) -> bool {
    !matches!(
        r,
        Role::Label | Role::GenericContainer | Role::Unknown | Role::Window
    )
}

/// Clicks the control (not a text label) named `label`.
fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new()
            .predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str())),
    )
    .next()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(3);
}

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn shows_containing(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| {
        n.label().is_some_and(|l| l.contains(p.as_str()))
            || n.value().is_some_and(|v| v.contains(p.as_str()))
    }))
    .next()
    .is_some()
}

/// Replaces the text of the field named `label`.
fn set_text(h: &mut Harness<'static, Page>, label: &str, text: &str) {
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str()))
        .focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str()))
        .type_text(text);
    h.run_steps(3);
}

/// Opens the drop-down named `label` (the first, when a tile's own choice row and a general
/// row share the name, as on the classic page) and picks `option`.
fn pick(h: &mut Harness<'static, Page>, label: &str, option: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| {
        n.role() == Role::ComboBox && n.label().as_deref() == Some(l.as_str())
    }))
    .next()
    .unwrap_or_else(|| panic!("no drop-down {label}"))
    .click();
    h.run_steps(3);
    let o = option.to_string();
    h.query_all(By::new().predicate(move |n| {
        is_control(n.role())
            && n.role() != Role::ComboBox
            && n.label().as_deref() == Some(o.as_str())
    }))
    .last()
    .unwrap_or_else(|| panic!("no option {option}"))
    .click();
    h.run_steps(3);
}

/// Finds a tile with the library's search and clicks it (the library scrolls on its own;
/// a tile out of its view is found the way a person finds it).
fn pick_tile(h: &mut Harness<'static, Page>, name: &str) {
    set_text(h, "Find a fitting", name);
    click(h, name);
    set_text(h, "Find a fitting", "");
}

fn sel_field(h: &Harness<'static, Page>, k: &str) -> String {
    h.state()
        .t
        .selected()
        .map(|i| i.get(k).to_string())
        .unwrap_or_default()
}

#[test]
fn the_header_names_the_job_counts_it_and_generates_it() {
    let mut h = harness("head");
    set_text(&mut h, "PROJ", "Made-up tower");
    set_text(&mut h, "JOB #", "7007");
    assert_eq!(
        (h.state().t.proj.as_str(), h.state().t.job_number.as_str()),
        ("Made-up tower", "7007")
    );
    assert!(shows(&h, "1 ITEM"));
    let pieces = h.state().t.pieces.unwrap();
    assert!(shows(&h, &format!("{pieces} PIECES")));
    click(&mut h, "GENERATE JOB");
    assert_eq!(h.state().tab, Tab::Files);
    assert!(shows(&h, "JOB FILES \u{2014} 7007"));
    assert!(shows_containing(&h, "-job.json"));
    let n = h.state().last_gen.files.len();
    assert!(shows(&h, &format!("FILES ({n})")));
    let _ = std::fs::remove_dir_all(&h.state().setup.out_root);
}

#[test]
fn every_tab_opens_and_the_ones_not_built_say_so() {
    let mut h = harness("tabs");
    let nest = format!("NEST ({})", h.state().t.sheets.unwrap_or(0));
    for (label, tab) in [
        (nest.as_str(), Tab::Nest),
        ("CUT PROGRAMS", Tab::Cut),
        ("ESTIMATE", Tab::Estimate),
        ("SHOP STANDARDS", Tab::Standards),
        ("JOB FILES", Tab::Files),
        ("TAKEOFF", Tab::Takeoff),
    ] {
        click(&mut h, label);
        assert_eq!(h.state().tab, tab, "{label}");
        if !matches!(tab, Tab::Takeoff | Tab::Files | Tab::Cut | Tab::Nest | Tab::Estimate | Tab::Standards) {
            assert!(
                shows_containing(&h, "not built in the Rust page yet"),
                "{label}"
            );
        }
    }
    click(&mut h, "JOB FILES");
    assert!(shows(&h, "NO FILES FOR THIS JOB YET"));
    click(&mut h, "GENERATE JOB");
    assert!(shows_containing(&h, "Written to"));
    let _ = std::fs::remove_dir_all(&h.state().setup.out_root);
}

#[test]
fn a_job_number_that_is_no_folder_name_writes_nothing_and_says_why() {
    let mut h = harness("badjob");
    set_text(&mut h, "JOB #", "12/4");
    click(&mut h, "GENERATE JOB");
    assert!(shows(
        &h,
        "NOTHING WAS WRITTEN \u{2014} job number must be alphanumeric"
    ));
    click(&mut h, "RETRY");
    assert!(shows(
        &h,
        "NOTHING WAS WRITTEN \u{2014} job number must be alphanumeric"
    ));
    click(&mut h, "Dismiss");
    assert!(!shows_containing(&h, "NOTHING WAS WRITTEN"));
}

#[test]
fn add_picks_a_fitting_and_rows_copy_select_and_delete() {
    let mut h = harness("rows");
    click(&mut h, "+ ADD");
    assert!(shows(&h, "CHOOSE A FITTING"));
    assert_eq!(h.state().t.sel.as_deref(), Some("A-02"));
    assert!(shows(&h, "Added A-02 \u{2014} choose its fitting"));
    set_text(&mut h, "Find a fitting in the picker", "round d");
    assert!(
        !shows(&h, "Transition"),
        "the search leaves the other tiles out"
    );
    let n = h.query_all_by_label("Round duct").count();
    assert!(n >= 1);
    let l = "Round duct".to_string();
    h.query_all(
        By::new()
            .predicate(move |x| is_control(x.role()) && x.label().as_deref() == Some(l.as_str())),
    )
    .last()
    .unwrap()
    .click();
    h.run_steps(3);
    assert!(!shows(&h, "CHOOSE A FITTING"));
    assert_eq!(sel_field(&h, "fit"), "Round duct");
    assert_eq!(sel_field(&h, "dia"), "12");
    set_text(&mut h, "Find a fitting", "");
    click(&mut h, "DUPLICATE A-02");
    assert_eq!(h.state().t.items.len(), 3);
    assert!(shows(&h, "Added A-03 \u{2014} a copy of A-02"));
    click(&mut h, "A-01");
    assert_eq!(h.state().t.sel.as_deref(), Some("A-01"));
    click(&mut h, "Remove A-03");
    assert_eq!(h.state().t.items.len(), 2);
    click(&mut h, "UNDO");
    assert_eq!(h.state().t.items.len(), 3);
    assert!(h.state().t.toast.is_none(), "UNDO takes the toast away");
    click(&mut h, "DUPLICATE A-01");
    click(&mut h, "Dismiss");
    assert!(h.state().t.toast.is_none());
}

#[test]
fn the_keys_copy_undo_walk_and_delete() {
    let mut h = harness("keys");
    h.key_press_modifiers(Modifiers::COMMAND, Key::D);
    h.run_steps(3);
    assert_eq!(h.state().t.items.len(), 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().t.items.len(), 1);
    click(&mut h, "+ ADD");
    click(&mut h, "Close window");
    click(&mut h, "A-01");
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().t.sel.as_deref(), Some("A-02"));
    h.key_press(Key::ArrowUp);
    h.run_steps(3);
    assert_eq!(h.state().t.sel.as_deref(), Some("A-01"));
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(
        h.state()
            .t
            .items
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>(),
        ["A-02"]
    );
    assert_eq!(h.state().t.sel.as_deref(), Some("A-02"));
}

#[test]
fn enter_moves_to_the_next_field() {
    let mut h = harness("enter");
    h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Width"))
        .focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(
        h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Depth"))
            .is_focused()
    );
}

#[test]
fn every_property_field_sets_the_selected_item() {
    let mut h = harness("props");
    for (label, key, v) in [
        ("Width", "w", "24"),
        ("Depth", "d", "14 1/2"),
        ("Length", "len", "48"),
        ("Quantity", "qty", "3"),
        ("Piece #", "piece", "120"),
        ("Location / Zone", "location", "2 / SA-1"),
        ("Special instr.", "special", "SEE ME"),
        ("Drawing", "drawing", "M-201"),
        ("Floor", "floor", "2"),
        ("System", "system", "SA-1"),
        ("Change order", "change_order", "CO-3"),
        ("User 1", "user1", "a"),
        ("User 2", "user2", "b"),
    ] {
        set_text(&mut h, label, v);
        assert_eq!(sel_field(&h, key), v, "{label}");
    }
    for (label, key, opt, v) in [
        ("Gauge", "gauge", "22 ga", "22"),
        ("Material", "mat", "Stainless", "Stainless"),
        ("Side B conn.", "connOut", "TDC", "TDC"),
        (
            "Drive on",
            "driveOn",
            "Width \u{2014} 24\" sides",
            "Width sides",
        ),
        (
            "Lock",
            "lock",
            "Button punch snaplock",
            "Button punch snaplock",
        ),
        (
            "Cut on",
            "cutOn",
            "Coil line (shear to length)",
            "coil_line",
        ),
        (
            "Construction",
            "construction",
            "One-piece wrap",
            "One-piece wrap",
        ),
        ("Pressure class", "pressure", "4\" wg", "4\" wg"),
        ("Liner", "liner", "1\" Liner", "1\" Liner"),
    ] {
        pick(&mut h, label, opt);
        assert_eq!(sel_field(&h, key), v, "{label}");
    }
    pick(&mut h, "Side A conn.", "Flange out");
    assert_eq!(sel_field(&h, "connIn"), "Flange out");
    set_text(&mut h, "Side A flange depth", "1 1/2");
    assert_eq!(sel_field(&h, "flangeA"), "1 1/2");
    pick(&mut h, "Side B conn.", "Flange in");
    set_text(&mut h, "Side B flange depth", "2");
    assert_eq!(sel_field(&h, "flangeB"), "2");
    click(&mut h, "not cut - on the bought-out list");
    assert_eq!(sel_field(&h, "buyout"), "1");
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(
        (
            a["width"].as_f64(),
            a["depth"].as_f64(),
            a["end_a_flange"].as_f64()
        ),
        (Some(24.0), Some(14.5), Some(1.5))
    );
    assert_eq!(a["buyout"], serde_json::json!(true));
}

#[test]
fn presets_apply_and_save_under_a_name() {
    let mut h = harness("preset");
    pick(&mut h, "PRESET", "22ga TDC Pittsburgh");
    assert_eq!(
        (
            sel_field(&h, "gauge"),
            sel_field(&h, "connIn"),
            sel_field(&h, "pressure")
        ),
        ("22".into(), "TDC".into(), "3\" wg".into())
    );
    click(&mut h, "SAVE AS\u{2026}");
    assert!(shows(&h, "SAVE THIS SPECIFICATION"));
    set_text(&mut h, "NAME", "Made-up spec");
    click(&mut h, "SAVE");
    assert_eq!(h.state().t.preset_name, "Made-up spec");
    assert!(h.state().t.presets.iter().any(|p| p.name == "Made-up spec"));
    click(&mut h, "SAVE AS\u{2026}");
    click(&mut h, "CANCEL");
    assert!(h.state().save_preset.is_none());
}

#[test]
fn a_transition_offers_its_wrap_and_lips() {
    let mut h = harness("trans");
    click(&mut h, "Transition");
    assert_eq!(sel_field(&h, "fit"), "Transition");
    for (label, key, v) in [
        ("Side B width", "w2", "10"),
        ("Side B depth", "d2", "8"),
        ("Offset X", "offx", "1"),
        ("Offset Y", "offy", "2"),
    ] {
        set_text(&mut h, label, v);
        assert_eq!(sel_field(&h, key), v, "{label}");
    }
    pick(&mut h, "Wrap construction", "Wrap w/ breaks");
    set_text(&mut h, "Lip, start (depth)", "1/2");
    pick(&mut h, "Lip, start (dir)", "Down");
    set_text(&mut h, "Lip, end (depth)", "1/2");
    pick(&mut h, "Lip, end (dir)", "Down");
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["piece_construction"], serde_json::json!("wrap_breaks"));
    assert_eq!(
        a["wrap_lip_lead"],
        serde_json::json!({"depth": 0.5, "direction": "down"})
    );
    assert!(shows_containing(&h, "Transition: wrap w/ breaks"));
}

#[test]
fn an_eccentric_square_to_round_places_its_round() {
    let mut h = harness("s2r");
    pick_tile(&mut h, "Ecc sq-to-round");
    set_text(&mut h, "Round dia", "10");
    pick(&mut h, "Along width", "Past right by");
    set_text(&mut h, "Along width - inches past the side", "1");
    pick(&mut h, "Along depth", "Flat front");
    pick(&mut h, "Seam on", "Width sides");
    let it = h.state().t.selected().unwrap().clone();
    assert_eq!(
        (it.get("offx"), it.get("offy"), it.get("seamOn")),
        ("6", "-1", "width")
    );
    assert!(shows_containing(
        &h,
        "First article: the standard construction splits the depth sides."
    ));
    assert!(shows_containing(
        &h,
        "Round centre works out 6\" along W / 1\" along D"
    ));
}

#[test]
fn every_fitting_field_of_the_round_tiles_is_typed() {
    let mut h = harness("round");
    pick_tile(&mut h, "Gored elbow 90\u{b0}");
    for (label, key, v) in [
        ("Duct dia", "dia", "14"),
        ("Sweep", "angle", "60"),
        ("Gores", "gores", "4"),
        ("Throat radius", "throat", "8"),
    ] {
        set_text(&mut h, label, v);
        assert_eq!(sel_field(&h, key), v, "{label}");
    }
    pick_tile(&mut h, "Radius elbow");
    set_text(&mut h, "Turn angle", "45");
    assert_eq!(sel_field(&h, "angle"), "45");
    assert!(shows(&h, "2 CHEEKS \u{b7} HEEL + THROAT WRAPS"));
}

#[test]
fn the_quick_bar_sizes_copies_tags_and_adds_a_run() {
    let mut h = harness("rap");
    click(&mut h, "16\u{d7}10");
    assert_eq!(
        (sel_field(&h, "w"), sel_field(&h, "d")),
        ("16".into(), "10".into())
    );
    set_text(&mut h, "Width to set", "30");
    set_text(&mut h, "Depth to set", "18");
    click(&mut h, "SET");
    assert_eq!(
        (sel_field(&h, "w"), sel_field(&h, "d")),
        ("30".into(), "18".into())
    );
    click(&mut h, "SIZE");
    assert!(!h.state().t.carry_size);
    click(&mut h, "SPEC");
    click(&mut h, "LOCATION");
    assert!(!h.state().t.carry_spec && !h.state().t.carry_loc);
    pick(&mut h, "System of A-01", "RA");
    set_text(&mut h, "Phase of A-01", "2");
    set_text(&mut h, "Tag of A-01", "AHU-1");
    assert_eq!(
        (
            sel_field(&h, "system"),
            sel_field(&h, "phase"),
            sel_field(&h, "tag")
        ),
        ("RA".into(), "2".into(), "AHU-1".into())
    );
    let l = "+ RUN\u{2026}".to_string();
    h.query_all(
        By::new()
            .predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str())),
    )
    .next()
    .unwrap()
    .click();
    h.run_steps(3);
    assert!(shows(&h, "ADD A STRAIGHT RUN"));
    click(&mut h, "ADD RUN");
    assert!(shows(&h, "Enter width and depth."));
    set_text(&mut h, "WIDTH (IN)", "20");
    set_text(&mut h, "DEPTH (IN)", "12");
    set_text(&mut h, "TOTAL RUN (FT-IN, e.g. 32' 6)", "32' 6");
    set_text(&mut h, "JOINT LENGTH (IN)", "59");
    assert!(shows_containing(
        &h,
        "-> 6 joints @ 59\"  +  1 odd piece @ 36\"   =   32' 6\" of 20\u{d7}12"
    ));
    click(&mut h, "ADD RUN");
    assert!(!shows(&h, "ADD A STRAIGHT RUN"));
    assert_eq!(h.state().t.items.len(), 3);
    let l = "+ RUN\u{2026}".to_string();
    h.query_all(
        By::new()
            .predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str())),
    )
    .next()
    .unwrap()
    .click();
    h.run_steps(3);
    click(&mut h, "CANCEL");
    assert!(!h.state().run.open);
}

#[test]
fn a_refused_item_is_flagged_and_generate_asks_before_cutting_the_rest() {
    let mut h = harness("refused");
    click(&mut h, "+ ADD");
    click(&mut h, "Close window");
    pick_tile(&mut h, "Radius elbow");
    set_text(&mut h, "Throat radius", "-3");
    let line = h.state().t.item_err("A-02").expect("refused").line();
    assert!(shows(&h, &format!("(!) {line}")));
    click(&mut h, "GENERATE JOB");
    assert!(shows(&h, "GENERATE THE REST?"));
    click(&mut h, "CANCEL");
    assert_eq!(h.state().tab, Tab::Takeoff);
    click(&mut h, "GENERATE JOB");
    click(&mut h, "GENERATE THE REST");
    assert_eq!(h.state().tab, Tab::Files);
    assert!(!h.state().last_gen.files.is_empty());
    let _ = std::fs::remove_dir_all(&h.state().setup.out_root);
}

#[test]
fn an_empty_job_offers_the_sample_and_a_straight() {
    let mut h = harness("empty");
    click(&mut h, "Remove A-01");
    assert!(shows(&h, "NO ITEMS"));
    click(&mut h, "GENERATE JOB");
    assert!(shows(&h, "Add at least one item first."));
    click(&mut h, "LOAD SAMPLE JOB");
    assert_eq!(h.state().t.items.len(), 3);
    for id in ["A-01", "A-02", "A-03"] {
        click(&mut h, &format!("Remove {id}"));
    }
    click(&mut h, "+ STRAIGHT DUCT");
    assert_eq!(h.state().t.items.len(), 1);
    assert_eq!(h.state().t.items[0].id, "A-01");
}

#[test]
fn the_full_picker_opens_from_the_library() {
    let mut h = harness("picker");
    click(&mut h, "Open the full fitting picker");
    assert!(shows(&h, "CHOOSE A FITTING"));
    set_text(&mut h, "Find a fitting in the picker", "round end");
    let l = "Round end cap".to_string();
    h.query_all(
        By::new()
            .predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str())),
    )
    .last()
    .unwrap()
    .click();
    h.run_steps(3);
    assert_eq!(sel_field(&h, "fit"), "Round end cap");
    assert!(shows_containing(
        &h,
        "A-01 changed from Straight duct to Round end cap"
    ));
}

#[test]
fn a_gap2_tile_takes_its_fields_its_choices_and_the_rows_they_gate() {
    let mut h = harness("gap2");
    pick_tile(&mut h, "Y branch");
    assert_eq!(sel_field(&h, "fit"), "Y branch");
    assert!(shows(&h, "2 CHEEKS \u{b7} LEG WRAPS \u{b7} TRUNK + 2 LEGS"));
    assert!(shows_containing(&h, "16\u{d7}12"), "the row's size words");
    set_text(&mut h, "Left leg width", "9");
    assert_eq!(sel_field(&h, "g_width_left"), "9");
    // the radius row belongs to the radius construction
    assert!(!shows(&h, "Throat radius (radius)"));
    pick(&mut h, "Construction", "Radius");
    assert_eq!(sel_field(&h, "g_construction"), "radius");
    set_text(&mut h, "Throat radius (radius)", "4");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(
        (
            fp["width_left"].as_f64(),
            fp["construction"].as_str(),
            fp["throat_radius"].as_f64()
        ),
        (Some(9.0), Some("radius"), Some(4.0))
    );
    // a skip box's flanges are its connection: no connector rows
    pick_tile(&mut h, "Skip box");
    assert_eq!(sel_field(&h, "fit"), "Skip box");
    assert!(!shows(&h, "Side A conn."));
    assert!(
        sel_field(&h, "g_width_left").is_empty(),
        "the Y branch's own field went with it"
    );
}

#[test]
fn the_square_elbow_family_takes_its_arms_its_legs_and_its_turn() {
    let mut h = harness("sqelbow");
    pick_tile(&mut h, "Square throat elbow");
    assert_eq!(sel_field(&h, "fit"), "Square throat elbow");
    assert!(shows(&h, "2 CHEEKS \u{b7} HEEL WRAP \u{b7} SQUARE THROAT"));
    assert!(shows(&h, "Heel radius") && shows(&h, "Arm A (face to face)"));
    assert!(
        !shows(&h, "Throat radius"),
        "a square throat has no throat radius row"
    );
    set_text(&mut h, "Heel radius", "10");
    set_text(&mut h, "Arm A (face to face)", "24");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(
        (
            fp["heel_radius"].as_f64(),
            fp["throat_leg"].as_f64(),
            fp["throat"].as_f64()
        ),
        (Some(10.0), Some(14.0), Some(0.0))
    );
    assert!(shows_containing(&h, "arms 24"), "the row's size words");
    // the heel and throat elbow reads its own openings and legs, and its turn
    pick_tile(&mut h, "Sq throat & heel elbow");
    assert!(shows(&h, "W2 (opening B)") && shows(&h, "Throat leg A"));
    set_text(&mut h, "Angle", "45");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(
        (fp["angle_deg"].as_f64(), fp["throat_vertical"].as_f64()),
        (Some(45.0), Some(6.0))
    );
    // a vaned elbow with its vane count cleared still posts the three its row shows
    pick_tile(&mut h, "Hard 90\u{b0} vaned");
    set_text(&mut h, "Vane count", "");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(fp["vane_count"].as_i64(), Some(3));
}

#[test]
fn a_shoe_tap_has_its_style_row_and_an_est_tile_is_shown_but_never_cut() {
    let mut h = harness("taps");
    pick_tile(&mut h, "Shoe tap 45\u{b0}");
    assert!(shows(&h, "Shoe style") && shows(&h, "Main dia (0 = flat wall)"));
    assert!(shows_containing(&h, "\u{f8}8 shoe on \u{f8}14 main"));
    pick(&mut h, "Shoe style", "Tilted branch");
    assert_eq!(sel_field(&h, "shoeStyle"), "tilted");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(fp["style"].as_str(), Some("tilted"));
    // a dovetail tap is an EST tile: its chip says so, and the job leaves it out
    pick_tile(&mut h, "Dovetail tap");
    assert!(shows(&h, "EST \u{2014} DISPLAY ONLY"));
    assert!(shows_containing(&h, "EST pattern"));
    assert_eq!(
        h.state().t.job_payload()["items"].as_array().map(Vec::len),
        Some(0)
    );
    // a rect tap collar is cut: its insertion depth is the length row
    pick_tile(&mut h, "Rect tap collar");
    set_text(&mut h, "Insertion depth", "3");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(fp["insertion_depth"].as_f64(), Some(3.0));
    assert_eq!(
        h.state().t.job_payload()["items"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn a_square_tee_reads_its_branch_off_the_depth_face() {
    let mut h = harness("sqtee");
    pick_tile(&mut h, "Square tee");
    assert!(shows(&h, "Branch width") && shows(&h, "Branch height") && shows(&h, "Trunk length"));
    // a full-height branch is a bullhead until its height says otherwise
    assert!(shows_containing(&h, "bullhead"));
    set_text(&mut h, "Branch height", "8");
    assert!(!shows_containing(&h, "bullhead"));
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(
        (
            fp["branch_width"].as_f64(),
            fp["branch_depth"].as_f64(),
            fp["branch_face"].as_str()
        ),
        (Some(8.0), Some(10.0), Some("depth1"))
    );
}

#[test]
fn a_boot_forces_its_own_sizes_and_follows_its_straight_collar() {
    let mut h = harness("boot");
    pick_tile(&mut h, "Boot / U-body");
    assert!(shows(&h, "W1 (base wide)") && shows(&h, "STR (straight)"));
    assert!(
        !shows(&h, "Offset Y"),
        "the engine's flat-back lock owns the offset"
    );
    assert_eq!(
        (
            sel_field(&h, "d").as_str(),
            sel_field(&h, "w").as_str(),
            sel_field(&h, "len").as_str()
        ),
        ("13", "6", "12"),
        "the classic forces the boot's sizes on a pick"
    );
    assert!(shows_containing(&h, "STRIP (LEG|BACK|LEG) + PLATE"));
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["piece_construction"].as_str(), Some("two_piece_u_str"));
    assert!(!a.contains_key("offset_y"));
    set_text(&mut h, "STR (straight)", "0");
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["piece_construction"].as_str(), Some("two_piece_u_scoop"));
    assert!(shows_containing(&h, "U + SCOOP (STR 0)"));
    // the boot's sizes go back to a straight's own on the next pick
    pick_tile(&mut h, "Offset \u{b7} pinwheel TDC");
    assert!(sel_field(&h, "str").is_empty() && sel_field(&h, "offy") == "8");
    let fp = almostcam_page::item::api_item(h.state().t.selected().unwrap())["fit_params"].clone();
    assert_eq!(
        (fp["offset"].as_f64(), fp["offset_axis"].as_str()),
        (Some(8.0), Some("y"))
    );
}

#[test]
fn a_custom_part_loads_a_dxf_file_follows_its_units_and_has_no_connectors() {
    let mut h = harness("dxf");
    pick_tile(&mut h, "Custom part (DXF)");
    // the pick opens LOAD DXF; the sample plate is what the item holds until a file is read
    assert!(shows(&h, "LOAD DXF"));
    assert!(shows_containing(&h, "Sample plate shown"));
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["part_name"].as_str(), Some("SAMPLE"));
    assert_eq!(a["outline"].as_array().map(Vec::len), Some(4));
    // a custom part is cut as drawn: no dimension, connector, drive or seam rows
    for gone in ["Side A conn.", "Drive on", "Lock", "Construction", "Length"] {
        assert!(!shows(&h, gone), "{gone}");
    }
    for here in ["Units", "Mirror", "Name"] {
        assert!(shows(&h, here), "{here}");
    }
    // a 254 x 127 mm plate with a hole, its units said in the file
    let dir = out_dir("dxf-file");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plate.dxf");
    let mut t = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for (x1, y1, x2, y2) in [
        (0, 0, 254, 0),
        (254, 0, 254, 127),
        (254, 127, 0, 127),
        (0, 127, 0, 0),
    ] {
        t += &format!("0\nLINE\n8\n0\n10\n{x1}\n20\n{y1}\n11\n{x2}\n21\n{y2}\n");
    }
    t += "0\nCIRCLE\n8\n0\n10\n127\n20\n63\n40\n10\n0\nENDSEC\n0\nEOF\n";
    std::fs::write(&file, t).unwrap();
    set_text(&mut h, "FILE", &file.to_string_lossy());
    click(&mut h, "LOAD");
    assert!(shows_containing(&h, "Loaded 1 part from \"plate.dxf\""));
    let fnum = |h: &Harness<'static, Page>, k: &str| sel_field(h, k).parse::<f64>().unwrap();
    assert!((fnum(&h, "w") - 10.0).abs() < 1e-6 && (fnum(&h, "d") - 5.0).abs() < 1e-6);
    // the sample's name gives way to the file's, and the sample mark is gone
    assert_eq!(sel_field(&h, "partName"), "plate");
    assert!(sel_field(&h, "dxfSample").is_empty());
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["holes"].as_array().map(Vec::len), Some(1));
    assert!((a["width"].as_f64().unwrap() - 10.0).abs() < 1e-6);
    assert_eq!(
        h.state().t.job_payload()["items"].as_array().map(Vec::len),
        Some(1)
    );
    // the Units row rescales the stored drawing: read as inches it is 25.4 times larger,
    // and back on auto it is the file's own size again
    pick(&mut h, "Units", "Inches");
    assert!(fnum(&h, "w") > 100.0);
    pick(&mut h, "Units", "Auto (from file)");
    assert!((fnum(&h, "w") - 10.0).abs() < 1e-6);
    // turned over is posted, and the size bar is off for a part cut as drawn
    pick(&mut h, "Mirror", "Turned over");
    let a = almostcam_page::item::api_item(h.state().t.selected().unwrap());
    assert_eq!(a["mirror"].as_bool(), Some(true));
    assert!(shows_containing(&h, "cut as drawn"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_four_panel_face_is_split_by_the_rows_the_classic_shows() {
    let mut h = harness("fsplit");
    // a plain straight duct has no split rows
    assert!(!shows(&h, "W face seam"));
    pick(&mut h, "Construction", "4 panels (tab + pocket)");
    assert!(shows(&h, "W face seam") && shows(&h, "D face seam"));
    assert!(!shows(&h, "Seam stands"), "no seam stands row before a face is split");
    pick(&mut h, "W face seam", "Centered");
    let f: serde_json::Value = serde_json::from_str(&sel_field(&h, "fsplit")).unwrap();
    assert_eq!(f["width"]["mode"], "equal");
    assert!(shows(&h, "Seam stands"));
    // At... starts the seam at the middle of the face (the engine's centred seam), and the
    // typed distances replace it
    pick(&mut h, "D face seam", "At\u{2026}");
    assert!(shows(&h, "Seam at"));
    set_text(&mut h, "Seam at", "10, 20");
    let f: serde_json::Value = serde_json::from_str(&sel_field(&h, "fsplit")).unwrap();
    assert_eq!(f["depth"]["mode"], "at");
    assert_eq!(f["depth"]["at"], serde_json::json!([10.0, 20.0]));
    pick(&mut h, "Seam stands", "Inside the duct");
    let f: serde_json::Value = serde_json::from_str(&sel_field(&h, "fsplit")).unwrap();
    assert_eq!(f["stands"], "inside");
    // clearing both faces clears the whole split and the stands row with it
    pick(&mut h, "W face seam", "Not split");
    pick(&mut h, "D face seam", "Not split");
    assert!(sel_field(&h, "fsplit").is_empty());
    assert!(!shows(&h, "Seam stands"));
    // another construction hides the rows
    pick(&mut h, "Construction", "Two L pieces");
    assert!(!shows(&h, "W face seam"));
}

#[test]
fn the_preview_offers_the_constructions_the_classic_offers() {
    let mut h = harness("constr");
    // a straight duct: four choices, the one in use pressed
    for w in ["TWO L PIECES", "ONE-PIECE WRAP", "4 PANELS", "PINWHEEL"] {
        assert!(shows(&h, w), "{w}");
    }
    click(&mut h, "ONE-PIECE WRAP");
    assert_eq!(sel_field(&h, "construction"), "One-piece wrap");
    // a plain transition: its own four, written to the wrap construction
    pick_tile(&mut h, "Transition");
    for w in ["WRAP W/ BREAKS", "PANELS + CHEEKS", "4 PANELS \u{b7} BOOK"] {
        assert!(shows(&h, w), "{w}");
    }
    assert!(!shows(&h, "ONE-PIECE WRAP"));
    click(&mut h, "WRAP W/ BREAKS");
    assert_eq!(sel_field(&h, "transCon"), "Wrap w/ breaks");
}

#[test]
fn a_click_anywhere_on_a_job_table_row_selects_its_item() {
    let mut h = harness("rowclick");
    click(&mut h, "10\u{d7}8");
    click(&mut h, "+ ADD");
    click(&mut h, "Close window");
    click(&mut h, "16\u{d7}12");
    assert_eq!(h.state().t.sel.as_deref(), Some("A-02"));
    let first = h.state().t.items.iter().find(|i| i.id == "A-01").map(almostcam_page::item::dims_for).unwrap();
    // the size words of A-01's row appear in the item list and in the table: each is tried,
    // and the table's cell selects the item
    let count = |h: &Harness<'static, Page>, first: &str| {
        let f = first.to_string();
        h.query_all(By::new().predicate(move |n| {
            n.value().or_else(|| n.label()).is_some_and(|v| v == f.as_str()) && n.role() == Role::Label
        }))
        .count()
    };
    let n = count(&h, &first);
    assert!(n >= 1);
    for i in 0..n {
        let f = first.clone();
        h.query_all(By::new().predicate(move |nd| {
            nd.value().or_else(|| nd.label()).is_some_and(|v| v == f.as_str()) && nd.role() == Role::Label
        }))
        .nth(i)
        .unwrap()
        .click();
        h.run_steps(3);
        if h.state().t.sel.as_deref() == Some("A-01") {
            break;
        }
    }
    assert_eq!(h.state().t.sel.as_deref(), Some("A-01"));
}

#[test]
fn the_properties_count_the_fields_below_the_panes_edge() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 420.0))
        .build_ui_state(
            |ui, p: &mut Page| p.ui(ui),
            Page::new(PageSetup {
                standards: Standards::neutral(),
                out_root: out_dir("more"),
                templates: None,
                jobs_dir: out_dir("more-jobs"),
            }),
        );
    h.run_steps(4);
    assert!(h.state().fields_more > 0, "a short window hides property rows");
    let short = h.state().fields_more;
    let mut tall = harness("more-tall");
    tall.run_steps(2);
    assert!(tall.state().fields_more < short, "a tall window hides fewer");
}

#[test]
fn a_fitting_with_one_construction_says_it_on_a_fixed_button() {
    let mut h = harness("fixedcon");
    pick_tile(&mut h, "Ogee offset");
    assert!(shows(&h, "2 CHEEKS \u{b7} 2 WRAPPERS"));
    assert!(!shows(&h, "TWO L PIECES"));
    pick_tile(&mut h, "Curb");
    assert!(shows(&h, "4 WALLS \u{b7} MITRED + WELDED"));
    pick_tile(&mut h, "Curb \u{2014} end flange corner");
    assert!(shows(&h, "4 WALLS \u{b7} END FLANGES LAP + WELDED"));
    pick_tile(&mut h, "Boot / U-body");
    assert!(shows_containing(&h, "STRIP + PLATE \u{b7} STR "));
    set_text(&mut h, "STR (straight)", "0");
    assert!(shows(&h, "U + SCOOP \u{b7} FLAT BACK"));
    pick_tile(&mut h, "Offset \u{b7} pinwheel TDC");
    assert!(shows(&h, "2 SKEW + 2 BEND PANELS \u{b7} NO CORNER SEAMS"));
}

#[test]
fn picking_the_custom_part_turns_the_preview_flat() {
    let mut h = harness("dxf-view");
    assert_ne!((h.state().view.turn, h.state().view.tilt), (0.0, 90.0));
    pick_tile(&mut h, "Custom part (DXF)");
    // the classic turns 0 and tilts 90 (not the TOP button's pair), and a later pick of another
    // fitting leaves the view where it is
    assert_eq!((h.state().view.turn, h.state().view.tilt), (0.0, 90.0));
    pick_tile(&mut h, "Straight duct");
    assert_eq!((h.state().view.turn, h.state().view.tilt), (0.0, 90.0));
}

#[test]
fn the_boxes_on_the_model_edit_the_item_as_the_grid_does() {
    let mut h = harness("model-boxes");
    pick_tile(&mut h, "Straight duct");
    // a connector picker for each side, the seam picker and a size box on each size line
    for chip in ["SIDE A", "SIDE B", "SEAM"] {
        assert!(h.query_all(By::new().predicate(move |n| n.role() == Role::ComboBox && n.label().as_deref() == Some(chip))).next().is_some(), "{chip}");
    }
    let was = sel_field(&h, "w");
    set_text(&mut h, "W", "31");
    assert_ne!(sel_field(&h, "w"), was);
    assert_eq!(sel_field(&h, "w"), "31");
    pick(&mut h, "SIDE A", "Raw");
    assert_eq!(sel_field(&h, "connIn"), "Raw");
}

/// The nodes of the fields drawn on the model: a control named `label` that sits in the middle
/// pane, below the preview's title (the quick bar and the properties grid have fields of the same
/// names; the model's boxes are the ones between the library and the properties).
fn model_box<'a>(h: &'a Harness<'static, Page>, label: &str, role: Role) -> Option<egui_kittest::Node<'a>> {
    let title = h.query_all(By::new().predicate(|n| n.label().or_else(|| n.value()).is_some_and(|l| l.starts_with("PREVIEW \u{2014} ITEM")))).next()?.rect();
    // the model's boxes start at the preview's left edge and lie below its title
    let (left, top) = (title.min.x - 1.0, title.max.y);
    let l = label.to_string();
    // the properties grid has fields of the same names, to the right of the model
    h.query_all(By::new().predicate(move |n| n.role() == role && n.label().as_deref() == Some(l.as_str())))
        .filter(|n| n.rect().min.x >= left && n.rect().min.y >= top)
        .min_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
}

#[test]
fn the_boxes_on_the_model_edit_the_item_on_every_tile_that_has_them() {
    use almostcam_page::model3d::overlay::short_label;
    // a missing glyph names its place: the stack is printed with the panic
    std::panic::set_hook(Box::new(|i| eprintln!("{i}\n{}", std::backtrace::Backtrace::force_capture())));
    let mut h = harness("model-boxes-all");
    {
        // the model's box for a key is not the grid's field for it
        h.state_mut().t.set_fit("Straight duct");
        h.state_mut().refresh();
        h.run_steps(3);
        let seen: Vec<String> = h.query_all(By::new().predicate(|n| matches!(n.role(), Role::TextInput | Role::ComboBox) || n.value().is_some_and(|v| v.starts_with("PREVIEW")))).map(|n| format!("{n:?} {:?}", n.rect())).collect();
        let model = model_box(&h, "W", Role::TextInput).unwrap_or_else(|| panic!("a W box on the model; on screen: {seen:?}")).rect();
        // the box is on the model (the middle pane), left of the properties pane, whose own field for the
        // same key (named by the catalog's word) is right of it: an edit to the grid cannot satisfy this lookup
        let props = h.query_all(By::new().predicate(|n| n.role() == Role::ComboBox && n.label().as_deref() == Some("PRESET"))).next().expect("the properties pane").rect();
        assert!(model.max.x <= props.min.x, "the W box is on the model, left of the properties pane: {model:?} vs {props:?}; on screen: {seen:?}");
        let grid_label = almostcam_page::catalog::field_def("w").0;
        let grid = h.query_all(By::new().predicate(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(grid_label))).next().unwrap_or_else(|| panic!("the grid's own field {grid_label}; on screen: {seen:?}")).rect();
        assert!(grid.min.x >= props.min.x - 1.0 && grid.min.x > model.max.x, "the grid's {grid_label} field is in the properties pane: {grid:?}");
    }
    let (mut with, mut without) = (Vec::new(), Vec::new());
    for tile in almostcam_page::catalog::all_tiles() {
        if tile.dxf {
            continue;
        }
        // the selected item takes the tile (the library's own click is held in tests/library.rs)
        println!("tile {}", tile.name);
        h.state_mut().t.set_fit(tile.name);
        h.state_mut().refresh();
        h.run_steps(3);
        let mut found = 0;
        // each size row's box types into the item's own key
        for (key, own) in tile.fields {
            let label = own.unwrap_or(almostcam_page::catalog::field_def(key).0);
            let chip = short_label(key, label);
            if model_box(&h, &chip, Role::TextInput).is_none() {
                continue;
            }
            found += 1;
            let was = sel_field(&h, key);
            let want = if was == "7" { "8" } else { "7" };
            let l = chip.clone();
            let node = model_box(&h, &l, Role::TextInput).unwrap();
            node.focus();
            h.run_steps(2);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.run_steps(1);
            model_box(&h, &l, Role::TextInput).unwrap().type_text(want);
            h.run_steps(3);
            assert_eq!(sel_field(&h, key).trim_end_matches(".0"), want, "{}: the box {chip} writes {key}", tile.name);
        }
        // the connector pickers write the item's own ends
        for (chip, key) in [("SIDE A", "connIn"), ("SIDE B", "connOut"), ("SEAM", "lock")] {
            if model_box(&h, chip, Role::ComboBox).is_none() {
                continue;
            }
            found += 1;
            let opts = if key == "lock" { almostcam_page::catalog::lock_options(Some(tile)) } else { almostcam_page::catalog::conn_options(Some(tile)) };
            let was = sel_field(&h, key);
            let Some(next) = opts.iter().find(|o| **o != was) else { continue };
            model_box(&h, chip, Role::ComboBox).unwrap().click();
            h.run_steps(3);
            // the option is read as the window shows it (its double prime is a plain quote)
            let o = next.replace('\u{2033}', "\"");
            h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.role() != Role::ComboBox && n.label().as_deref() == Some(o.as_str())))
                .last()
                .unwrap_or_else(|| {
                    // the click may have landed on a neighbouring box: name every box that overlaps the picker
                    let me = model_box(&h, chip, Role::ComboBox).map(|n| n.rect());
                    let near: Vec<String> = h
                        .query_all(By::new().predicate(|n| matches!(n.role(), Role::TextInput | Role::ComboBox)))
                        .filter(|n| me.is_some_and(|m| n.rect().intersects(m) && n.rect() != m))
                        .map(|n| format!("{:?} {n:?}", n.rect()).chars().take(200).collect::<String>())
                        .collect();
                    let autos: Vec<String> = h.query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.contains("Slip") || l.contains("Raw") || l == chip))).map(|n| format!("{n:?} {:?}", n.rect())).collect();
                    panic!("{}: {chip} {me:?} (was {was:?}): no option {next}; boxes over it: {near:?}; nodes named Auto: {autos:?}", tile.name)
                })
                .click();
            h.run_steps(3);
            assert_eq!(sel_field(&h, key), *next, "{}: {chip} writes {key}", tile.name);
        }
        if found > 0 { with.push(tile.name) } else { without.push(tile.name) }
    }
    // a tile with no box is one the engine draws (its mesh answers later) or a plain list
    assert!(with.len() > 40, "boxes on {} tiles; none on {without:?}", with.len());
    // engine-drawn = the preview shows the engine's own mesh, as the page decides it once the engine
    // has answered: the engine-mesh tiles, and the round tiles whose mesh the engine answers as true
    let mut engine_drawn: Vec<&str> = Vec::new();
    for name in &without {
        let p = h.state_mut();
        p.t.set_fit(name);
        p.refresh();
        let Some(sel) = p.t.selected().cloned() else { continue };
        let kind = p.mesh_of(&sel).map(|m| m.kind);
        if almostcam_page::model3d::pick(&sel, kind.as_deref()) == almostcam_page::model3d::Pick::EngineMesh {
            engine_drawn.push(name);
        }
    }
    let stray: Vec<&&str> = without.iter().filter(|n| !engine_drawn.contains(*n)).collect();
    assert!(stray.is_empty(), "tiles with no box on the model: {stray:?}");
}

#[test]
fn the_verify_flash_says_its_words_and_is_dismissed() {
    use almostcam_page::ui::verify_words;
    // the classic's words: the engine's first warning, else its own, then the piece count
    assert_eq!(verify_words("", 3), "mid-face split: VERIFY first article  \u{b7}  3 pieces");
    assert_eq!(verify_words("the seam is not on a rib", 0), "the seam is not on a rib");
    let mut h = harness("verify-flash");
    h.state_mut().raise_verify_flash("", 2);
    h.run_steps(3);
    assert!(shows_containing(&h, "mid-face split: VERIFY first article  \u{b7}  2 pieces"));
    click(&mut h, "Dismiss this message");
    assert!(!shows_containing(&h, "mid-face split: VERIFY first article"));
    // and it goes out by itself when its time is up
    h.state_mut().verify_flash = Some(("a split to check".into(), 0.0));
    h.run_steps(3);
    assert!(!shows_containing(&h, "a split to check"));
}
