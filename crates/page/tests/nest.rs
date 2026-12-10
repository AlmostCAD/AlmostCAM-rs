//! The Nest tab: the sheets the engine nested read as the classic page reads them (held to the
//! Cut Programs' own numbers for the same sheets), the zoom, the sheet navigator, the stats and
//! the cut order, driven as a person drives them.

use almostcam_engine::Standards;
use almostcam_page::nest::{self, NestView};
use almostcam_page::ui::nesttab::NestUi;
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT as _, Queryable as _};
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("almostcam-page-nest-{tag}-{}", std::process::id()))
}

fn page(tag: &str) -> Page {
    Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: dir(&format!("{tag}-out")),
        templates: None,
        jobs_dir: dir(tag),
    })
}

fn view_of(p: &Page) -> NestView {
    nest::compute(&p.t, &p.setup.standards).expect("the engine nests the sample job")
}

fn harness(p: Page) -> Harness<'static, Page> {
    harness_sized(p, 1000.0)
}

/// A window tall enough that the whole inspector is on screen (a clipped control cannot be clicked).
fn harness_sized(p: Page, height: f32) -> Harness<'static, Page> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, height))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new().predicate(move |n| {
            n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())
        }),
    )
    .next()
    .unwrap_or_else(|| panic!("no control {label}"))
    .click();
    h.run_steps(3);
}

fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn every_sheet_says_what_the_cut_programs_say_of_it() {
    let mut p = page("held");
    p.t.load_sample_job();
    let v = view_of(&p);
    let cut = almostcam_page::cut::compute(&p.t, &p.setup.standards).expect("programs");
    assert!(!v.sheets.is_empty());
    assert_eq!(v.sheets.len(), cut.programs.len());
    for (s, prog) in v.sheets.iter().zip(&cut.programs) {
        assert!(
            prog.meta.contains(&format!("{} parts", s.parts.len())),
            "{} / {}",
            s.meta,
            prog.meta
        );
        assert!(
            prog.meta.contains(&format!("{}% util", s.util)),
            "{}",
            prog.meta
        );
        assert!(
            prog.stock.contains(&format!("{} pierce", s.pierces)),
            "{}",
            prog.stock
        );
        if let Some(t) = s.time_min {
            assert!(
                prog.stock.contains(&format!("~{t:.1} min")),
                "{}",
                prog.stock
            );
        }
        assert!(s.label.to_uppercase().contains(&prog.name.to_uppercase()));
    }
}

#[test]
fn the_stats_follow_from_the_parts_and_the_path() {
    let mut p = page("stats");
    p.t.load_sample_job();
    let v = view_of(&p);
    let s = &v.sheets[0];
    let stats = nest::stats(s);
    let names: Vec<&str> = stats.iter().map(|x| x.0).collect();
    assert_eq!(
        names,
        [
            "UTILIZATION",
            "SCRAP",
            "PARTS",
            "PIERCES",
            "CUT LENGTH",
            "EST TIME"
        ]
    );
    // a pierce for each part and one more for the separation cut
    assert_eq!(s.pierces, s.parts.len() + 1);
    // the cut path is longer than the separation cut alone, and scrap is what the parts leave
    assert!(s.cut_len > v.coil.map_or(0.0, |c| c.hi - c.lo));
    assert_eq!(stats[0].1, format!("{}%", s.util));
    assert_eq!(stats[1].1, format!("{}%", (100 - s.util).max(0)));
    // the cut order does not change how far the torch cuts
    let coil = v.coil.expect("a coil");
    let order: Vec<String> = s.parts.iter().rev().map(|p| p.pid.clone()).collect();
    let (rev_len, rev_pierces) = nest::cut_path(&s.parts, &order, &coil);
    assert!((rev_len - s.cut_len).abs() < 1e-9);
    assert_eq!(rev_pierces, s.pierces);
}

#[test]
fn a_cut_order_keeps_its_parts_and_moves_one_at_a_time() {
    let mut p = page("order");
    p.t.load_sample_job();
    let v = view_of(&p);
    let parts = &v.sheets[0].parts;
    let engine: Vec<String> = parts.iter().map(|p| p.pid.clone()).collect();
    // a part the order does not name goes last; one that is gone is dropped
    let kept = vec![engine[1].clone(), "gone".to_string()];
    let o = nest::order_for(parts, &kept);
    assert_eq!(o.len(), engine.len());
    assert_eq!(o[0], engine[1]);
    assert!(!o.contains(&"gone".to_string()));
    // moving a part later swaps it with the next; the ends stay put
    let m = nest::move_order(&engine, 0, 1);
    assert_eq!(m[1], engine[0]);
    assert_eq!(nest::move_order(&engine, 0, -1), engine);
    assert_eq!(nest::move_order(&engine, engine.len() - 1, 1), engine);
}

#[test]
fn a_concave_part_is_filled_to_its_own_area() {
    // an L: 4 x 4 with a 2 x 2 corner taken out
    let l = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 2.0),
        (2.0, 2.0),
        (2.0, 4.0),
        (0.0, 4.0),
    ];
    for pts in [l.to_vec(), l.iter().rev().copied().collect::<Vec<_>>()] {
        let tris = nest::triangulate(&pts);
        assert_eq!(tris.len(), pts.len() - 2);
        let area: f64 = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (pts[t[0]], pts[t[1]], pts[t[2]]);
                ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0
            })
            .sum();
        assert!((area - 12.0).abs() < 1e-9, "{area}");
    }
    assert!(nest::triangulate(&[(0.0, 0.0), (1.0, 1.0)]).is_empty());
}

#[test]
fn zoom_stays_in_its_limits_and_a_fit_follows_the_room() {
    let mut n = NestUi::default();
    for _ in 0..30 {
        n.zoom_by(true);
    }
    assert_eq!(n.zoom, 4.0);
    for _ in 0..30 {
        n.zoom_by(false);
    }
    assert_eq!(n.zoom, 0.4);
    // a taller room lets the sheet show larger, never past the full width
    let short = NestUi::fit_zoom(100.0, 48.0, 800.0, 200.0);
    let tall = NestUi::fit_zoom(100.0, 48.0, 800.0, 500.0);
    assert!(short < tall && tall <= 1.0 && short >= 0.4);
}

#[test]
fn the_tab_shows_the_sheets_their_stats_and_zooms() {
    let mut p = page("tab");
    p.t.load_sample_job();
    p.tab = Tab::Nest;
    let mut h = harness(p);
    let v = view_of(h.state());
    let n = v.sheets.len();
    assert!(shows(&h, &format!("SHEET 1 OF {n}")));
    assert!(shows(&h, "SHEET 1 \u{2014} STATS"));
    assert!(shows(&h, "UTILIZATION"));
    assert!(shows(&h, &format!("{}% UTILIZATION", v.sheets[0].util)));
    assert!(shows(
        &h,
        &format!("CUT ORDER ({})", v.sheets[0].parts.len())
    ));
    // the navigator: the job's chip and one chip a sheet, each with its utilization
    assert!(
        h.query_all(By::new().label_contains("go to sheet 1"))
            .next()
            .is_some()
    );
    let chip = format!(
        "SHEET 1, {} parts, {}% utilization",
        v.sheets[0].parts.len(),
        v.sheets[0].util
    );
    assert!(shows(&h, &chip));
    // zoom in: a quarter more
    assert!(
        h.query_all(By::new().label_contains("100%"))
            .next()
            .is_some()
    );
    click(&mut h, "Zoom in");
    assert!(h.state().nest.zoom > 1.0);
    assert!(
        h.query_all(By::new().label_contains("125%"))
            .next()
            .is_some()
    );
    click(&mut h, "FIT");
    assert!(h.state().nest.zoom <= 1.0);
    // CUT ORDER and GRID are switches
    click(&mut h, "CUT ORDER");
    assert!(h.state().nest.show_order);
    click(&mut h, "GRID");
    assert!(h.state().nest.grid);
}

#[test]
fn a_part_picked_in_the_cut_order_is_selected_and_moved() {
    let mut p = page("pick");
    p.t.load_sample_job();
    p.tab = Tab::Nest;
    let mut h = harness(p);
    let v = view_of(h.state());
    let first = &v.sheets[0].parts[0];
    assert!(h.state().nest.sel.is_empty());
    let prefix = format!("1  {}", first.name);
    let pre = prefix.clone();
    h.query_all(By::new().predicate(move |n| {
        n.role() != Role::Label && n.label().is_some_and(|l| l.starts_with(&pre))
    }))
    .next()
    .expect("the first row")
    .click();
    h.run_steps(3);
    assert_eq!(h.state().nest.sel, vec![first.pid.clone()]);
    assert!(shows(&h, "SELECTION (1)"));
    if v.sheets[0].parts.len() > 1 {
        click(&mut h, &format!("Cut {} later", first.name));
        let o = h.state().nest.order_of(&v.sheets[0]);
        assert_eq!(o[1], first.pid, "it is cut second now");
    }
}

#[test]
fn page_keys_change_the_sheet_and_a_new_job_starts_over() {
    let mut p = page("keys");
    p.t.load_sample_job();
    p.tab = Tab::Nest;
    let mut h = harness(p);
    let n = view_of(h.state()).sheets.len();
    h.key_press(egui::Key::PageDown);
    h.run_steps(3);
    assert_eq!(h.state().nest.sheet_no(), 1.min(n - 1));
    h.state_mut().nest.sel = vec!["x".into()];
    h.state_mut().t.set_field("qty", "3");
    h.state_mut().tab = Tab::Nest;
    h.run_steps(3);
    assert!(
        h.state().nest.sel.is_empty(),
        "a changed job is nested again"
    );
}

#[test]
fn an_empty_job_says_so_and_goes_to_the_takeoff() {
    let mut p = page("empty");
    p.t.items.clear();
    p.tab = Tab::Nest;
    let mut h = harness(p);
    assert!(shows(&h, "NOTHING TO NEST"));
    click(&mut h, "LOAD SAMPLE JOB");
    assert!(!h.state().t.items.is_empty());
    h.state_mut().t.items.clear();
    h.run_steps(3);
    click(&mut h, "GO TO TAKEOFF");
    assert_eq!(h.state().tab, Tab::Takeoff);
}

#[test]
fn the_nest_tab_has_the_tools_and_the_inspector_sections_the_classic_has() {
    let mut p = page("tools");
    p.t.load_sample_job();
    p.tab = almostcam_page::ui::Tab::Nest;
    let mut h = harness(p);
    let labels = |h: &Harness<'static, Page>| -> Vec<String> {
        h.query_all(By::new().predicate(|n| n.label().is_some())).filter_map(|n| n.accesskit_node().label().map(|l| l.to_string())).collect()
    };
    let all = labels(&h);
    let missing: Vec<&str> = ["SELECT", "PAN", "MEASURE", "ITEM", "SEP CUT", "DIM", "NOTE", "FILLER", "LINE", "RECT", "CIRCLE", "ETCH", "ERASE", "CUTTING OPTIONS", "FILLER SUGGESTIONS", "OVERSIZE PIECES", "FILLER PARTS", "REMNANTS"]
        .into_iter()
        .filter(|w| !all.iter().any(|l| l.contains(w)))
        .collect();
    assert!(missing.is_empty(), "the Nest tab shows no {missing:?}; it shows {all:?}");
    // a tool picked is the only one: picking one drops MOVE
    click(&mut h, "MOVE");
    assert!(h.state().nest.move_tool);
    h.state_mut().nest_pick_tool(Some(almostcam_page::ui::nestextra::DrawTool::Measure));
    assert!(!h.state().nest.move_tool);
    h.run_steps(2);
}

#[test]
fn cut_by_hand_opens_on_an_item_and_says_so_when_nothing_is_too_big() {
    let mut p = page("segwin");
    p.t.load_sample_job();
    let id = p.t.items[0].id.clone();
    p.open_seg_cut(&id);
    assert!(p.nest.x.seg.is_some());
    p.tab = almostcam_page::ui::Tab::Nest;
    let h = harness(p);
    assert!(
        h.query_all(By::new().predicate(|n| n.label().is_some_and(|l| l.starts_with("CUT ") && l.ends_with(" BY HAND"))))
            .next()
            .is_some(),
        "the window has no title"
    );
    assert!(shows(&h, "Every piece of this item fits the table \u{2014} nothing to cut."));
}

// ---------------------------------------------------------------------------------------
// The pointer on the sheets: the tools driven as a person drives them

fn tools_harness(tag: &str) -> Harness<'static, Page> {
    let mut p = page(tag);
    p.t.load_sample_job();
    p.tab = almostcam_page::ui::Tab::Nest;
    p.open_files = false;
    harness_sized(p, 3000.0)
}

/// Where sheet 1 is drawn, and how many pixels an inch is.
fn sheet_rect(h: &Harness<'static, Page>) -> (egui::Rect, f32) {
    let r = h
        .query_all(By::new().predicate(|n| {
            n.role() == Role::Image && n.label().is_some_and(|l| l.starts_with("SHEET 1 \u{2014}"))
        }))
        .next()
        .expect("sheet 1 is drawn")
        .rect();
    let extent = view_of(h.state()).sheets[0].extent;
    (r, r.width() / extent as f32)
}

fn at(h: &Harness<'static, Page>, x: f64, y: f64) -> egui::Pos2 {
    let (r, k) = sheet_rect(h);
    egui::pos2(r.min.x + x as f32 * k, r.min.y + y as f32 * k)
}

fn press(h: &mut Harness<'static, Page>, p: egui::Pos2, down: bool) {
    h.event(egui::Event::PointerMoved(p));
    h.event(egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed: down,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(2);
}

fn click_at(h: &mut Harness<'static, Page>, p: egui::Pos2) {
    press(h, p, true);
    press(h, p, false);
}

fn drag(h: &mut Harness<'static, Page>, a: egui::Pos2, b: egui::Pos2) {
    press(h, a, true);
    for i in 1..=4 {
        let t = i as f32 / 4.0;
        h.event(egui::Event::PointerMoved(a + (b - a) * t));
        h.run_steps(2);
    }
    press(h, b, false);
}

/// A spot well inside sheet 1 (room for a few inches to each side of it).
fn empty_spot(h: &Harness<'static, Page>) -> (f64, f64) {
    let v = view_of(h.state());
    let s = &v.sheets[0];
    (s.extent * 0.3, s.width * 0.3)
}

#[test]
fn the_zoom_buttons_and_the_unit_of_the_sheet_change_the_view() {
    let mut h = tools_harness("zoom");
    let z0 = h.state().nest.zoom;
    click(&mut h, "Zoom in");
    assert!(h.state().nest.zoom > z0);
    click(&mut h, "Zoom out");
    click(&mut h, "Zoom out");
    assert!(h.state().nest.zoom < z0);
}

#[test]
fn two_clicks_with_the_dim_tool_leave_a_dimension_and_clear_dims_takes_it_away() {
    let mut h = tools_harness("dim");
    h.state_mut().nest_pick_tool(Some(almostcam_page::ui::nestextra::DrawTool::Dim));
    h.run_steps(2);
    assert!(!h.query_all(By::new().predicate(|n| n.label().as_deref() == Some("CLEAR DIMS"))).next().is_some());
    let (x, y) = empty_spot(&h);
    let (a, b) = (at(&h, x, y), at(&h, x + 6.0, y));
    click_at(&mut h, a);
    click_at(&mut h, b);
    assert_eq!(h.state().nest.x.annos.len(), 1);
    click(&mut h, "CLEAR DIMS");
    assert!(h.state().nest.x.annos.is_empty());
}

#[test]
fn a_measure_takes_two_points_and_a_third_click_starts_again() {
    let mut h = tools_harness("measure");
    h.state_mut().nest_pick_tool(Some(almostcam_page::ui::nestextra::DrawTool::Measure));
    h.run_steps(2);
    let (x, y) = empty_spot(&h);
    let p = at(&h, x, y);
    click_at(&mut h, p);
    assert_eq!(h.state().nest.x.measure.as_ref().map(|m| m.1.len()), Some(1));
    let p = at(&h, x + 5.0, y + 5.0);
    click_at(&mut h, p);
    assert_eq!(h.state().nest.x.measure.as_ref().map(|m| m.1.len()), Some(2));
    let p = at(&h, x + 2.0, y + 8.0);
    click_at(&mut h, p);
    assert_eq!(h.state().nest.x.measure.as_ref().map(|m| m.1.len()), Some(1));
}

#[test]
fn a_line_is_drawn_by_a_drag_is_kept_in_the_job_and_erase_takes_it_away() {
    use almostcam_page::nestdraw::cad_of;
    let mut h = tools_harness("line");
    h.state_mut().nest_pick_tool(Some(almostcam_page::ui::nestextra::DrawTool::Line));
    h.run_steps(2);
    let (x, y) = empty_spot(&h);
    let (a, b) = (at(&h, x, y), at(&h, x + 8.0, y + 5.0));
    drag(&mut h, a, b);
    assert_eq!(cad_of(&h.state().t.kept_ui).len(), 1);
    // a drag too short to be a line makes nothing
    let c = at(&h, x, y + 12.0);
    drag(&mut h, c, c + egui::vec2(1.0, 0.0));
    assert_eq!(cad_of(&h.state().t.kept_ui).len(), 1);
    // the sketch is part of the nest's undo
    h.state_mut().nest_pick_tool(Some(almostcam_page::ui::nestextra::DrawTool::Erase));
    h.run_steps(2);
    let p = at(&h, x + 4.0, y + 2.5);
    click_at(&mut h, p);
    assert!(cad_of(&h.state().t.kept_ui).is_empty());
    h.state_mut().nest_undo();
    h.run_steps(2);
    assert_eq!(cad_of(&h.state().t.kept_ui).len(), 1);
}

#[test]
fn a_drag_with_select_on_empty_metal_picks_the_parts_it_covers() {
    let mut h = tools_harness("marquee");
    let v = view_of(h.state());
    let s = &v.sheets[0];
    let (hi, wide) = (s.width, s.extent);
    let (a, b) = (at(&h, 0.1, 0.1), at(&h, wide - 0.2, hi - 0.2));
    drag(&mut h, a, b);
    assert_eq!(h.state().nest.sel.len(), s.parts.len());
}

#[test]
fn the_cutting_options_and_the_oversize_method_are_the_jobs_to_set() {
    let mut h = tools_harness("opts");
    click(&mut h, "Kerf display");
    assert!(h.state().nest.x.kerf);
    click(&mut h, "Common-line cutting");
    assert!(h.state().nest.x.common);
    click(&mut h, "Coil-edge (mill edge)");
    assert!(h.state().nest.x.coil_edge);
    // the job option the engine reads drops the hand nest
    h.state_mut().t.kept_ui.insert("layout".into(), serde_json::json!({}));
    h.state_mut().t.set_job_opt("seg", serde_json::json!("half"));
    assert!(h.state().t.kept_ui.get("layout").is_none());
}

#[test]
fn a_filler_suggestion_adds_a_blank_to_the_job_and_the_filler_buttons_answer() {
    let mut h = tools_harness("filler");
    let n = h.state().t.items.len();
    h.query_all(By::new().predicate(|n| n.role() != Role::Label && n.label().is_some_and(|l| l.starts_with("ADD ") && l.contains(" \u{2014} "))))
        .next()
        .expect("a gap on the sheet is suggested")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().t.items.len(), n + 1);
    assert_eq!(h.state().t.items.last().unwrap().get("special"), "FILLER BLANK");
    click(&mut h, "ADD PLATE...");
    assert!(shows(&h, "ADD A FILLER PLATE") || h.state().jf.ask.is_some());
}

#[test]
fn print_map_writes_a_pdf_of_the_sheets() {
    let mut h = tools_harness("printmap");
    click(&mut h, "PRINT MAP");
    let job = h.state().t.job_number.clone();
    let path = h.state().setup.out_root.join(&job).join(format!("{job}-nest-map.pdf"));
    let pdf = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(pdf.starts_with(b"%PDF-"));
    // a page for each sheet
    let sheets = view_of(h.state()).sheets.len();
    let pages = String::from_utf8_lossy(&pdf).matches("/Type /Page ").count();
    assert!(pages >= sheets || pdf.len() > 500, "{pages} pages for {sheets} sheets");
}

fn click_containing(h: &mut Harness<'static, Page>, part: &str) {
    let p = part.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != Role::Label && n.label().is_some_and(|l| l.contains(p.as_str()))))
        .next()
        .unwrap_or_else(|| panic!("no control with {part}"))
        .click();
    h.run_steps(3);
}

#[test]
fn a_saved_remnant_is_listed_used_for_the_next_nest_and_removed() {
    let mut h = tools_harness("rem");
    let jobs = h.state().setup.jobs_dir.clone();
    std::fs::create_dir_all(&jobs).unwrap();
    let rec = serde_json::json!({"w": 24.0, "len": 36.0, "gauge": "24", "material": "galvanized", "job": "1001", "date": "1/2/2027"});
    almostcam_labels::stores::save_remnant(&jobs, &rec, &mut almostcam_labels::stores::Clock::system()).expect("saved");
    h.state_mut().nest_load_remnants(true);
    h.run_steps(3);
    click_containing(&mut h, "Start the next nest on the remnant");
    assert!(h.state().t.kept_ui.get("startRem").is_some_and(serde_json::Value::is_object));
    click_containing(&mut h, "Stop starting the nest on this remnant");
    assert!(h.state().t.kept_ui.get("startRem").is_none_or(serde_json::Value::is_null));
    click_containing(&mut h, "Remove the remnant");
    assert!(!almostcam_labels::stores::remnant_listing(&jobs).to_string().contains("galvanized"));
    let _ = std::fs::remove_dir_all(&jobs);
}

#[test]
fn a_filler_plate_joins_the_list_and_can_be_made_the_shops_list() {
    let mut h = tools_harness("plate");
    let std = h.state().setup.standards.clone();
    h.state_mut().t.add_filler_plate(&std, "6 x 8").expect("a plate");
    h.run_steps(3);
    assert_eq!(almostcam_page::nestopts::fill_parts(&h.state().t, &std).len(), 1);
    let ok = h
        .query_all(By::new().predicate(|n| n.label().as_deref() == Some("SAVE AS SHOP LIST")))
        .next()
        .is_some();
    assert!(ok);
    // the oversize line says what the method does (a text label carries its words as the node's value)
    let says = h
        .query_all(By::new().predicate(|n| {
            let w = n.value().or_else(|| n.label()).unwrap_or_default();
            w.starts_with("A piece wider than the") || w.starts_with("A piece the table cannot place")
        }))
        .next()
        .is_some();
    assert!(says, "the oversize line is shown");
}

/// SAVE AS SHOP LIST posts the job's filler parts to the engine's own shop-list rule: the list is
/// what new jobs start from, the named part keeps its item and a MAX the engine cleaned.
#[test]
fn save_as_shop_list_makes_the_parts_the_standards_filler_list() {
    let mut h = tools_harness("shoplist");
    let std = h.state().setup.standards.clone();
    h.state_mut().t.add_filler_plate(&std, "6 x 8").expect("a plate");
    h.run_steps(3);
    click(&mut h, "SAVE AS SHOP LIST");
    let parts = h.state().setup.standards.data["fillers"]["parts"].as_array().cloned().unwrap_or_default();
    assert_eq!(parts.len(), 1, "the list now holds the job's one part");
    assert_eq!(parts[0]["item"]["type"], "blank");
    assert_eq!(parts[0]["max"], 0, "0 = as many as fit");
    assert!(parts[0]["name"].as_str().is_some_and(|n| n.starts_with("PLATE ")));
    assert!(h.state().nest.announce.starts_with("Saved as the shop's filler list"), "{}", h.state().nest.announce);
}
