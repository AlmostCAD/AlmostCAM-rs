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
    let page = Page::new(PageSetup { standards: Standards::neutral(), out_root: out_dir(tag), templates: None });
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(3);
    h
}

fn is_control(r: Role) -> bool {
    !matches!(r, Role::Label | Role::GenericContainer | Role::Unknown | Role::Window)
}

/// Clicks the control (not a text label) named `label`.
fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str()))).next().unwrap_or_else(|| panic!("no control {label}")).click();
    h.run_steps(3);
}

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn shows_containing(h: &Harness<'static, Page>, part: &str) -> bool {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| n.label().is_some_and(|l| l.contains(p.as_str())) || n.value().is_some_and(|v| v.contains(p.as_str())))).next().is_some()
}

/// Replaces the text of the field named `label`.
fn set_text(h: &mut Harness<'static, Page>, label: &str, text: &str) {
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).type_text(text);
    h.run_steps(3);
}

/// Opens the drop-down named `label` (the first, when a tile's own choice row and a general
/// row share the name, as on the classic page) and picks `option`.
fn pick(h: &mut Harness<'static, Page>, label: &str, option: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() == Role::ComboBox && n.label().as_deref() == Some(l.as_str()))).next().unwrap_or_else(|| panic!("no drop-down {label}")).click();
    h.run_steps(3);
    let o = option.to_string();
    h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.role() != Role::ComboBox && n.label().as_deref() == Some(o.as_str()))).last().unwrap_or_else(|| panic!("no option {option}")).click();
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
    h.state().t.selected().map(|i| i.get(k).to_string()).unwrap_or_default()
}

#[test]
fn the_header_names_the_job_counts_it_and_generates_it() {
    let mut h = harness("head");
    set_text(&mut h, "PROJ", "Made-up tower");
    set_text(&mut h, "JOB #", "7007");
    assert_eq!((h.state().t.proj.as_str(), h.state().t.job_number.as_str()), ("Made-up tower", "7007"));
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
    for (label, tab) in [(nest.as_str(), Tab::Nest), ("CUT PROGRAMS", Tab::Cut), ("ESTIMATE", Tab::Estimate), ("SHOP STANDARDS", Tab::Standards), ("JOB FILES", Tab::Files), ("TAKEOFF", Tab::Takeoff)] {
        click(&mut h, label);
        assert_eq!(h.state().tab, tab, "{label}");
        if !matches!(tab, Tab::Takeoff | Tab::Files) {
            assert!(shows_containing(&h, "not built in the Rust page yet"), "{label}");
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
    assert!(shows(&h, "NOTHING WAS WRITTEN \u{2014} job number must be alphanumeric"));
    click(&mut h, "RETRY");
    assert!(shows(&h, "NOTHING WAS WRITTEN \u{2014} job number must be alphanumeric"));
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
    assert!(!shows(&h, "Transition"), "the search leaves the other tiles out");
    let n = h.query_all_by_label("Round duct").count();
    assert!(n >= 1);
    let l = "Round duct".to_string();
    h.query_all(By::new().predicate(move |x| is_control(x.role()) && x.label().as_deref() == Some(l.as_str()))).last().unwrap().click();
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
    assert_eq!(h.state().t.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["A-02"]);
    assert_eq!(h.state().t.sel.as_deref(), Some("A-02"));
}

#[test]
fn enter_moves_to_the_next_field() {
    let mut h = harness("enter");
    h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Width")).focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.get_by(|n| n.role() == Role::TextInput && n.label().as_deref() == Some("Depth")).is_focused());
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
        ("Drive on", "driveOn", "Width \u{2014} 24\" sides", "Width sides"),
        ("Lock", "lock", "Button punch snaplock", "Button punch snaplock"),
        ("Cut on", "cutOn", "Coil line (shear to length)", "coil_line"),
        ("Construction", "construction", "One-piece wrap", "One-piece wrap"),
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
    assert_eq!((a["width"].as_f64(), a["depth"].as_f64(), a["end_a_flange"].as_f64()), (Some(24.0), Some(14.5), Some(1.5)));
    assert_eq!(a["buyout"], serde_json::json!(true));
}

#[test]
fn presets_apply_and_save_under_a_name() {
    let mut h = harness("preset");
    pick(&mut h, "PRESET", "22ga TDC Pittsburgh");
    assert_eq!((sel_field(&h, "gauge"), sel_field(&h, "connIn"), sel_field(&h, "pressure")), ("22".into(), "TDC".into(), "3\" wg".into()));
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
    for (label, key, v) in [("Side B width", "w2", "10"), ("Side B depth", "d2", "8"), ("Offset X", "offx", "1"), ("Offset Y", "offy", "2")] {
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
    assert_eq!(a["wrap_lip_lead"], serde_json::json!({"depth": 0.5, "direction": "down"}));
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
    assert_eq!((it.get("offx"), it.get("offy"), it.get("seamOn")), ("6", "-1", "width"));
    assert!(shows_containing(&h, "First article: the standard construction splits the depth sides."));
    assert!(shows_containing(&h, "Round centre works out 6\" along W / 1\" along D"));
}

#[test]
fn every_fitting_field_of_the_round_tiles_is_typed() {
    let mut h = harness("round");
    pick_tile(&mut h, "Gored elbow 90\u{b0}");
    for (label, key, v) in [("Duct dia", "dia", "14"), ("Sweep", "angle", "60"), ("Gores", "gores", "4"), ("Throat radius", "throat", "8")] {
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
    assert_eq!((sel_field(&h, "w"), sel_field(&h, "d")), ("16".into(), "10".into()));
    set_text(&mut h, "Width to set", "30");
    set_text(&mut h, "Depth to set", "18");
    click(&mut h, "SET");
    assert_eq!((sel_field(&h, "w"), sel_field(&h, "d")), ("30".into(), "18".into()));
    click(&mut h, "SIZE");
    assert!(!h.state().t.carry_size);
    click(&mut h, "SPEC");
    click(&mut h, "LOCATION");
    assert!(!h.state().t.carry_spec && !h.state().t.carry_loc);
    pick(&mut h, "System of A-01", "RA");
    set_text(&mut h, "Phase of A-01", "2");
    set_text(&mut h, "Tag of A-01", "AHU-1");
    assert_eq!((sel_field(&h, "system"), sel_field(&h, "phase"), sel_field(&h, "tag")), ("RA".into(), "2".into(), "AHU-1".into()));
    let l = "+ RUN\u{2026}".to_string();
    h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str()))).next().unwrap().click();
    h.run_steps(3);
    assert!(shows(&h, "ADD A STRAIGHT RUN"));
    click(&mut h, "ADD RUN");
    assert!(shows(&h, "Enter width and depth."));
    set_text(&mut h, "WIDTH (IN)", "20");
    set_text(&mut h, "DEPTH (IN)", "12");
    set_text(&mut h, "TOTAL RUN (FT-IN, e.g. 32' 6)", "32' 6");
    set_text(&mut h, "JOINT LENGTH (IN)", "59");
    assert!(shows_containing(&h, "6 \u{d7} 59 joints + 1 \u{d7} 36 odd piece"));
    click(&mut h, "ADD RUN");
    assert!(!shows(&h, "ADD A STRAIGHT RUN"));
    assert_eq!(h.state().t.items.len(), 3);
    let l = "+ RUN\u{2026}".to_string();
    h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str()))).next().unwrap().click();
    h.run_steps(3);
    click(&mut h, "CANCEL");
    assert!(!h.state().run.open);
}

#[test]
fn a_refused_item_is_flagged_and_generate_asks_before_cutting_the_rest() {
    let mut h = harness("refused");
    click(&mut h, "+ ADD");
    click(&mut h, "Close window");
    click(&mut h, "Radius elbow");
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
    h.query_all(By::new().predicate(move |n| is_control(n.role()) && n.label().as_deref() == Some(l.as_str()))).last().unwrap().click();
    h.run_steps(3);
    assert_eq!(sel_field(&h, "fit"), "Round end cap");
    assert!(shows_containing(&h, "A-01 changed from Straight duct to Round end cap"));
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
    assert_eq!((fp["width_left"].as_f64(), fp["construction"].as_str(), fp["throat_radius"].as_f64()), (Some(9.0), Some("radius"), Some(4.0)));
    // a skip box's flanges are its connection: no connector rows
    pick_tile(&mut h, "Skip box");
    assert_eq!(sel_field(&h, "fit"), "Skip box");
    assert!(!shows(&h, "Side A conn."));
    assert!(sel_field(&h, "g_width_left").is_empty(), "the Y branch's own field went with it");
}
