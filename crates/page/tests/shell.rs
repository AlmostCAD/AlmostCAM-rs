//! The header and the shell: the company line, the profile badge, the job totals (coil and
//! weight), the job colour, the tab keys, RESET LAYOUT, and the PIECE LABEL card of the Nest
//! tab's LABEL tool.

use almostcam_engine::Standards;
use almostcam_page::shell::{self, Profile};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable as _};
use serde_json::json;
use std::path::PathBuf;

fn page(tag: &str, std: Standards) -> Page {
    let d = std::env::temp_dir().join(format!("almostcam-page-shell-{tag}-{}", std::process::id()));
    Page::new(PageSetup {
        standards: std,
        out_root: PathBuf::from(&d).join("out"),
        templates: None,
        jobs_dir: d,
    })
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1000.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(
        By::new().predicate(move |n| n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())),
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
        n.label().is_some_and(|l| l.contains(p.as_str())) || n.value().is_some_and(|v| v.contains(p.as_str()))
    }))
    .next()
    .is_some()
}

#[test]
fn the_company_line_the_profile_badge_and_the_totals_are_worded_as_the_classic_does() {
    let mut std = Standards::neutral();
    std.merge(&json!({"company": {"name": "Acme Duct", "machine": "Plasma table"}}));
    assert_eq!(shell::company_line(&std), "Acme Duct \u{b7} Plasma table");
    // no machine named: the post's label without its note
    let mut bare = Standards::neutral();
    bare.merge(&json!({"company": {"name": "Acme Duct"}}));
    assert!(shell::company_line(&bare).starts_with("Acme Duct \u{b7} "));
    assert!(!shell::company_line(&bare).contains('('));
    assert!(!shell::company_line(&Standards::neutral()).contains("\u{b7}"));
    let neutral = Profile { name: "neutral".into(), neutral: true };
    let own = Profile { name: "acme".into(), neutral: false };
    assert_eq!(shell::profile_badge(Some(&neutral)), "NEUTRAL DEFAULTS \u{2014} VERIFY BEFORE CUTTING");
    assert_eq!(shell::profile_badge(Some(&own)), "PROFILE: acme");
    assert_eq!(shell::profile_badge(None), "");
    assert_eq!(shell::coil_kpi(Some(150.5), "coil"), ("12' 6-1/2\"".to_string(), "COIL"));
    assert_eq!(shell::coil_kpi(None, "sheet"), ("\u{2014}".to_string(), "USED"));
    assert_eq!(shell::weight_kpi(false, false, Some(52.4)), "52 lb");
    assert_eq!(shell::weight_kpi(false, false, Some(52.5)), "53 lb");
    assert_eq!(shell::weight_kpi(true, false, Some(52.4)), "\u{2014} lb");
    assert_eq!(shell::weight_kpi(false, true, Some(52.4)), "\u{2014} lb");
    assert_eq!(shell::weight_kpi(false, false, None), "\u{2014} lb");
}

#[test]
fn the_header_shows_the_shop_the_profile_and_what_the_nest_uses() {
    let mut std = Standards::neutral();
    std.merge(&json!({"company": {"name": "Acme Duct", "machine": "Plasma table"}}));
    let mut p = page("head", std);
    p.profile = Some(Profile { name: "neutral".into(), neutral: true });
    p.t.load_sample_job();
    p.refresh();
    let mut h = harness(p);
    assert!(shows(&h, "ACME DUCT \u{b7} PLASMA TABLE"));
    assert!(shows(&h, "NEUTRAL DEFAULTS \u{2014} VERIFY BEFORE CUTTING"));
    let (coil, weight) = (h.state().t.coil_used, h.state().t.weight_lb);
    assert!(coil.is_some_and(|c| c > 0.0), "the nest uses some coil: {coil:?}");
    assert!(weight.is_some_and(|w| w > 0.0), "the job weighs something: {weight:?}");
    let want = shell::coil_kpi(coil, "coil");
    assert!(shows(&h, &format!("{} COIL", want.0)));
    assert!(shows(&h, &shell::weight_kpi(false, false, weight)));
    // more metal in the job, more weight on the header
    let before = weight.unwrap();
    h.state_mut().t.set_field("qty", "6");
    h.state_mut().refresh();
    h.run_steps(3);
    assert!(h.state().t.weight_lb.unwrap() > before);
}

#[test]
fn the_job_colour_is_picked_kept_posted_and_cleared() {
    let mut p = page("colour", Standards::neutral());
    assert_eq!(p.t.job_color(), "");
    assert!(p.t.job_payload().get("color").is_none());
    p.t.set_job_color("#336699");
    assert_eq!(p.t.job_payload()["color"], "#336699");
    let mut h = harness(p);
    assert!(shows(&h, "Clear the job colour"));
    click(&mut h, "Clear the job colour");
    assert_eq!(h.state().t.job_color(), "");
    assert!(h.state().t.job_payload().get("color").is_none());
    assert!(!shows(&h, "Clear the job colour"));
}

#[test]
fn the_tab_keys_walk_the_tabs_and_reset_layout_puts_the_panes_back() {
    let mut h = harness(page("tabs", Standards::neutral()));
    h.get_by_label("TAKEOFF").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Nest);
    h.key_press(egui::Key::End);
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Files);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Takeoff, "the last tab wraps to the first");
    h.state_mut().nest.zoom = 2.5;
    click(&mut h, "RESET LAYOUT");
    assert!((h.state().nest.zoom - 1.0).abs() < 1e-9);
}

#[test]
fn the_label_tool_opens_the_piece_label_card_beside_the_part_picked() {
    let mut p = page("label", Standards::neutral());
    p.t.load_sample_job();
    p.t.set_field("location", "Roof, north");
    p.tab = Tab::Nest;
    let mut h = harness(p);
    let view = almostcam_page::nest::compute(&h.state().t, &h.state().setup.standards).unwrap();
    let s = &view.sheets[0];
    let part = s.parts.iter().find(|q| !q.filler).expect("a part");
    // the card the shop reads: piece, item, blank, place on the sheet, gauge, connectors, seam
    let bk = almostcam_page::jobtable::blank_info(
        h.state().t.items.iter().find(|i| i.id == part.item).unwrap(),
        &h.state().setup.standards,
    );
    let card = almostcam_page::nest::label_card(part, &h.state().t.items, &bk);
    let keys: Vec<&str> = card.iter().map(|r| r.0.as_str()).collect();
    for k in ["Piece", "Item", "Blank", "At", "Gauge", "Conn", "Seam", "Piece #"] {
        assert!(keys.contains(&k), "{k} in {keys:?}");
    }
    assert_eq!(card[0].1, part.name);
    assert!(card.iter().find(|r| r.0 == "Blank").unwrap().1.contains('\u{d7}'));
    assert!(card.iter().find(|r| r.0 == "Gauge").unwrap().1.ends_with(" ga"));
    // the tool: a click on the part opens the card and picks the part
    click(&mut h, "LABEL");
    assert!(h.state().nest.label_tool);
    let img = h
        .query_all(By::new().predicate(|n| {
            n.role() == Role::Image && n.label().is_some_and(|l| l.contains(" parts, "))
        }))
        .next()
        .expect("the sheet")
        .rect();
    let tri = almostcam_page::nest::triangulate(&part.pts)[0];
    let (x, y) = (
        (part.pts[tri[0]].0 + part.pts[tri[1]].0 + part.pts[tri[2]].0) / 3.0,
        (part.pts[tri[0]].1 + part.pts[tri[1]].1 + part.pts[tri[2]].1) / 3.0,
    );
    let k = img.width() / s.extent as f32;
    let at = egui::pos2(img.min.x + x as f32 * k, img.min.y + y as f32 * k);
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(2);
    }
    h.run_steps(3);
    assert!(h.state().nest.label_card.is_some(), "the card opened");
    assert!(shows(&h, "PIECE LABEL"));
    assert!(shows_containing(&h, &part.name));
    click(&mut h, "LABEL");
    assert!(h.state().nest.label_card.is_none(), "the tool off closes the card");
}
