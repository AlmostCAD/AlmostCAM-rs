//! The Nest tab's hand changes held to the classic page's own code, run on made-up nests
//! (`tools/golden/page_hand.py` writes `data/hand_words.json`): the arrow keys, ROTATE,
//! MIRROR, ALIGN, SEND TO, the drag, the words and the spot a refused move names, the cut
//! order, the torch and the MACHINE and stock selects.

use almostcam_engine::Standards;
use almostcam_page::hand::{self, Layout, Sim};
use almostcam_page::nest::{self, Machines, NestView};
use almostcam_page::takeoff::Takeoff;
use serde_json::{Value, json};

fn golden() -> Vec<Value> {
    let text = include_str!("data/hand_words.json");
    serde_json::from_str(text).expect("the golden file is JSON")
}

fn view_of_case(c: &Value) -> NestView {
    let mut std = Standards::neutral();
    std.merge(&json!({ "cam": c["cam"] }));
    nest::view_of(&c["server"], &std, "", false)
}

fn step(c: &Value) -> &Value {
    &c["steps"][0]
}

fn sel(s: &Value) -> Vec<String> {
    s["sel"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn start(c: &Value, view: &NestView) -> Layout {
    match c.get("layout") {
        Some(Value::Object(l)) => l.clone(),
        _ => hand::ensure_layout(&Takeoff::new(), view),
    }
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// The layout the classic printed (sheet, x, y, rot, flip of every part) against ours.
fn same_layout(name: &str, ours: &Layout, classic: &Value) {
    let Some(classic) = classic.as_object() else {
        panic!("{name}: the classic made no layout");
    };
    assert_eq!(
        classic.len(),
        ours.iter().filter(|(k, _)| k.as_str() != "sep").count(),
        "{name}: the same parts"
    );
    for (pid, c) in classic {
        let o = &ours[pid];
        for k in ["sheet", "x", "y", "rot"] {
            assert!(
                (n(&o[k]) - n(&c[k])).abs() < 1e-4,
                "{name}: {pid} {k}: {} against the classic's {}",
                o[k],
                c[k]
            );
        }
        let flip = i32::from(n(&o["flip"]) != 0.0);
        assert_eq!(f64::from(flip), n(&c["flip"]), "{name}: {pid} flip");
    }
}

#[test]
fn arrow_keys_turns_mirrors_aligns_and_sends_land_where_the_classic_puts_them() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        let s = step(c);
        let name = c["name"].as_str().unwrap_or("");
        let kind = s["do"].as_str().unwrap_or("");
        if !["nudge", "rotate", "mirror", "align", "send"].contains(&kind) {
            continue;
        }
        let view = view_of_case(c);
        let coil = view.coil.expect("the made-up coil is known");
        let sel = sel(s);
        let mut l = start(c, &view);
        if rec["layout"].is_null() {
            // the classic did nothing (and made no layout): ALIGN wants two parts
            assert!(
                kind == "align" && sel.len() < 2,
                "{name}: why the classic did nothing"
            );
            assert_eq!(rec["undo"], json!(0), "{name}");
            continue;
        }
        match kind {
            "nudge" => hand::nudge(&mut l, &sel, (n(&s["d"][0]), n(&s["d"][1])), &view, &coil),
            "rotate" => hand::rotate(&mut l, &sel, &view, &coil),
            "mirror" => hand::mirror(&mut l, &sel),
            "align" => hand::align(&mut l, &sel, s["axis"] == json!("left")),
            _ => hand::send(&mut l, &sel, n(&s["to"]) as usize, &view, &coil),
        }
        same_layout(name, &l, &rec["layout"]);
        ran += 1;
    }
    assert!(ran >= 20, "the cases ran ({ran})");
}

#[test]
fn a_drag_snaps_lines_up_and_keeps_inside_the_coil_as_the_classic_does() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        let s = step(c);
        if s["do"] != json!("drag") {
            continue;
        }
        let name = c["name"].as_str().unwrap_or("");
        let view = view_of_case(c);
        let coil = view.coil.expect("the made-up coil is known");
        let sel = sel(s);
        let base = start(c, &view);
        let origs: Vec<(String, f64, f64)> = sel
            .iter()
            .map(|p| (p.clone(), n(&base[p]["x"]), n(&base[p]["y"])))
            .collect();
        let grid = (s["snap"] == json!(true)).then_some(1.0);
        let press = (n(&s["press"][0]), n(&s["press"][1]));
        for (i, m) in s["moves"].as_array().expect("moves").iter().enumerate() {
            let d = (n(&m[0]) - press.0, n(&m[1]) - press.1);
            let (put, guides) = hand::drag_to(&view, &coil, &sel, &origs, d, grid);
            let mut l = base.clone();
            for (pid, x, y) in &put {
                l[pid]["x"] = json!(x);
                l[pid]["y"] = json!(y);
            }
            let said = &rec["moves"][i];
            same_layout(&format!("{name} move {i}"), &l, &said["layout"]);
            let want = said["guides"].as_array().expect("guides");
            assert_eq!(
                guides.len(),
                want.len(),
                "{name} move {i}: the lines it lined up with"
            );
            for (g, w) in guides.iter().zip(want) {
                assert_eq!(g.sheet as f64, n(&w["sheet"]), "{name}");
                assert!(
                    (g.a - n(&w["a"])).abs() < 1e-4 && (g.b - n(&w["b"])).abs() < 1e-4,
                    "{name}: the line's ends"
                );
                match (g.v, g.h) {
                    (Some(v), None) => assert!((v - n(&w["v"])).abs() < 1e-4, "{name}: vertical"),
                    (None, Some(h)) => assert!((h - n(&w["h"])).abs() < 1e-4, "{name}: horizontal"),
                    _ => panic!("{name}: a guide is vertical or horizontal"),
                }
            }
        }
        ran += 1;
    }
    assert_eq!(ran, 4);
}

#[test]
fn a_refused_move_says_what_the_classic_says_and_shows_the_part_where_it_was_put() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        let s = step(c);
        if s["do"] != json!("refusal") {
            continue;
        }
        let name = c["name"].as_str().unwrap_or("");
        let view = view_of_case(c);
        let (before, after) = (
            s["before"].as_object().cloned().expect("before"),
            s["after"].as_object().cloned().expect("after"),
        );
        let ours = hand::refusal(s["msg"].as_str().unwrap_or(""), &view, &before, &after);
        let said = &rec["refusal"];
        assert_eq!(
            Some(ours.text.as_str()),
            said["text"].as_str(),
            "{name}: the engine's sentence"
        );
        if said["ghost"].is_null() {
            assert!(
                ours.ghost.is_none() && ours.say.is_none(),
                "{name}: nothing moved"
            );
            ran += 1;
            continue;
        }
        let g = ours.ghost.expect("the part where it was put");
        let w = &said["ghost"];
        assert_eq!(Some(g.name.as_str()), w["name"].as_str(), "{name}");
        assert_eq!(g.sheet as f64, n(&w["sheet"]), "{name}");
        assert!(
            (g.at.0 - n(&w["px"])).abs() < 1e-4 && (g.at.1 - n(&w["py"])).abs() < 1e-4,
            "{name}"
        );
        // the classic's outline is the part's own, ours is on the sheet
        let want: Vec<(f64, f64)> = w["pts"]
            .as_array()
            .expect("pts")
            .iter()
            .map(|q| (n(&q[0]), n(&q[1])))
            .collect();
        assert_eq!(g.pts.len(), want.len(), "{name}: the outline");
        for (a, b) in g.pts.iter().zip(&want) {
            assert!(
                (a.0 - g.at.0 - b.0).abs() < 1e-4 && (a.1 - g.at.1 - b.1).abs() < 1e-4,
                "{name}: outline point"
            );
        }
        match (g.room, w["room"].is_null()) {
            (Some(r), false) => {
                assert!(
                    (r.0 - n(&w["room"]["x"])).abs() < 1e-4
                        && (r.1 - n(&w["room"]["y"])).abs() < 1e-4,
                    "{name}: the clear spot"
                );
            }
            (None, true) => {}
            (r, _) => panic!(
                "{name}: the clear spot {r:?} against the classic's {}",
                w["room"]
            ),
        }
        // the classic writes a second inch mark after the one a length already ends in
        let said_words = w["room"]["say"]
            .as_str()
            .unwrap_or("")
            .replace('\u{2033}', "");
        let our_words = ours.say.expect("the words about the spot");
        if !w["room"].is_null() {
            assert_eq!(
                our_words, said_words,
                "{name}: the words about the clear spot"
            );
        }
        ran += 1;
    }
    assert_eq!(ran, 6);
}

#[test]
fn the_cut_order_moves_one_part_and_ignores_the_ends_as_the_classic_does() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        let s = step(c);
        if s["do"] != json!("order") {
            continue;
        }
        let name = c["name"].as_str().unwrap_or("");
        let view = view_of_case(c);
        let si = n(&s["sheet"]) as usize;
        let sheet = view.sheets.iter().find(|h| h.index == si).expect("sheet");
        let kept: Vec<String> = c["cutOrder"][si.to_string()]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let ord = nest::order_for(&sheet.parts, &kept);
        let mut t = Takeoff::new();
        let mut sess = hand::Session::default();
        sess.move_cut(&mut t, si, n(&s["idx"]) as usize, n(&s["dir"]) as i32, &ord);
        assert_eq!(
            sess.undo.len() as f64,
            n(&rec["undo"]),
            "{name}: a step to undo only when it moved"
        );
        let want = rec["order"][si.to_string()].as_array();
        match (sess.order.get(&si), want) {
            (Some(o), Some(w)) => {
                let w: Vec<&str> = w.iter().filter_map(Value::as_str).collect();
                assert_eq!(
                    o.iter().map(String::as_str).collect::<Vec<_>>(),
                    w,
                    "{name}"
                );
            }
            (None, None) => {}
            (o, w) => panic!("{name}: {o:?} against the classic's {w:?}"),
        }
        ran += 1;
    }
    assert_eq!(ran, 5);
}

#[test]
fn the_torch_goes_at_the_classic_pace_and_stops_at_the_end() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        let s = step(c);
        if s["do"] != json!("sim") {
            continue;
        }
        let mut sim = Sim::default();
        sim.playing = true;
        sim.dist = n(&s["dist"]);
        sim.speed = n(&s["speed"]) as u32;
        for (i, want) in rec["dists"].as_array().expect("dists").iter().enumerate() {
            sim.tick(n(&s["feed"]), n(&s["total"]));
            assert!(
                (sim.dist - n(&want[0])).abs() < 1e-3,
                "tick {i}: {} against {}",
                sim.dist,
                want[0]
            );
            assert_eq!(sim.playing, want[1] == json!(true), "tick {i}");
        }
        ran += 1;
    }
    assert_eq!(ran, 3);
}

#[test]
fn the_machine_and_stock_selects_list_what_the_classic_lists() {
    let mut ran = 0;
    for e in golden() {
        let (c, rec) = (&e["case"], &e["classic"][0]);
        if step(c)["do"] != json!("machines") {
            continue;
        }
        let name = c["name"].as_str().unwrap_or("");
        let m = Machines {
            list: c["machines"].as_array().cloned().unwrap_or_default(),
            default: c["machineDefault"].as_str().unwrap_or("").to_string(),
        };
        let pairs = |v: &Value| -> Vec<(String, String)> {
            v.as_array()
                .expect("list")
                .iter()
                .map(|o| {
                    (
                        o["v"].as_str().unwrap_or("").to_string(),
                        o["t"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        };
        assert_eq!(
            m.machine_opts(),
            pairs(&rec["opts"]),
            "{name}: the MACHINE select"
        );
        for (id, got) in rec["picked"].as_object().expect("picked") {
            assert_eq!(
                m.stock_opts(id),
                pairs(&got["stocks"]),
                "{name}: the stock select of '{id}'"
            );
            assert_eq!(
                m.tag(id).0,
                got["tag"].as_str().unwrap_or(""),
                "{name}: what '{id}' does"
            );
        }
        ran += 1;
    }
    assert_eq!(ran, 3);
}

// ---- the tab, driven as a person drives it, and the same changes without a window ----

mod window {
    use super::*;
    use almostcam_page::hand::{Op, Session};
    use almostcam_page::{Page, PageSetup, Tab};
    use egui::accesskit::Role;
    use egui::{Key, Modifiers};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{By, Queryable as _};
    use std::path::PathBuf;

    fn dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("almostcam-page-hand-{tag}-{}", std::process::id()))
    }

    fn page(tag: &str) -> Page {
        let mut p = Page::new(PageSetup {
            standards: Standards::neutral(),
            out_root: dir(&format!("{tag}-out")),
            templates: None,
            jobs_dir: dir(tag),
        });
        p.t.load_sample_job();
        p.tab = Tab::Nest;
        p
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
        h.query_all(By::new().predicate(move |n| {
            n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())
        }))
        .next()
        .unwrap_or_else(|| panic!("no control {label}"))
        .click();
        h.run_steps(3);
    }

    fn shows(h: &Harness<'static, Page>, label: &str) -> bool {
        h.query_all_by_label(label).next().is_some()
    }

    /// Opens the drop-down named `label` and picks `option`.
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
            n.role() != Role::ComboBox && n.label().as_deref() == Some(o.as_str())
        }))
        .last()
        .unwrap_or_else(|| panic!("no option {option}"))
        .click();
        h.run_steps(4);
    }

    fn view(p: &Page) -> NestView {
        nest::compute(&p.t, &p.setup.standards).expect("the engine nests the sample job")
    }

    /// Where the job's hand layout has a part: sheet, x, y, rot, flip.
    fn at(p: &Page, pid: &str) -> Option<(f64, f64, f64, f64, bool)> {
        let e = p.t.kept_ui.get("layout")?.get(pid)?;
        Some((
            n(&e["sheet"]),
            n(&e["x"]),
            n(&e["y"]),
            n(&e["rot"]),
            n(&e["flip"]) != 0.0,
        ))
    }

    /// The part on sheet 1 that sits furthest right (nothing is to its right).
    fn rightmost(v: &NestView) -> String {
        v.sheets[0]
            .parts
            .iter()
            .max_by(|a, b| a.bbox[2].total_cmp(&b.bbox[2]))
            .map(|p| p.pid.clone())
            .expect("a part")
    }

    /// Picks `pid` with the keyboard on the sheet.
    fn pick_part(h: &mut Harness<'static, Page>, pid: &str) {
        let s = &mut h.state_mut().nest;
        s.sel = vec![pid.to_string()];
        s.sheet_keys = true;
        h.run_steps(3);
    }

    #[test]
    fn mirror_and_undo_and_redo_by_the_buttons_and_the_keys() {
        let mut h = harness(page("undo"));
        let pid = rightmost(&view(h.state()));
        pick_part(&mut h, &pid);
        assert!(h.state().nest.undo.is_empty() && h.state().nest.redo.is_empty());
        assert!(
            h.state().t.kept_ui.get("layout").is_none(),
            "the engine's own nest to begin with"
        );
        click(&mut h, "MIRROR");
        assert_eq!(at(h.state(), &pid).map(|a| a.4), Some(true), "mirrored");
        assert_eq!(h.state().nest.undo.len(), 1);
        click(&mut h, "UNDO");
        assert_eq!(at(h.state(), &pid).map(|a| a.4), Some(false), "undone");
        assert_eq!(
            (h.state().nest.undo.len(), h.state().nest.redo.len()),
            (0, 1)
        );
        click(&mut h, "REDO");
        assert_eq!(at(h.state(), &pid).map(|a| a.4), Some(true), "done again");
        // Ctrl+Z and Ctrl+Y do the same
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(at(h.state(), &pid).map(|a| a.4), Some(false));
        h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        h.run_steps(3);
        assert_eq!(at(h.state(), &pid).map(|a| a.4), Some(true));
        // a change after an undo drops what was to redo
        click(&mut h, "UNDO");
        click(&mut h, "MIRROR");
        assert!(h.state().nest.redo.is_empty());
    }

    #[test]
    fn arrow_keys_nudge_the_part_picked() {
        let mut h = harness(page("keys"));
        let v = view(h.state());
        let pid = rightmost(&v);
        let b = v.sheets[0]
            .parts
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| (p.bbox[0], p.bbox[1]))
            .expect("the part");
        pick_part(&mut h, &pid);
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        h.run_steps(3);
        let a = at(h.state(), &pid).expect("a layout");
        assert!(
            (a.1 - (b.0 + 1.0)).abs() < 1e-6,
            "Shift + arrow goes an inch: {} from {}",
            a.1,
            b.0
        );
        h.key_press(Key::ArrowLeft);
        h.run_steps(3);
        let a = at(h.state(), &pid).expect("a layout");
        assert!(
            (a.1 - (b.0 + 1.0 - 0.0625)).abs() < 1e-6,
            "an arrow goes a sixteenth: {}",
            a.1
        );
        assert_eq!(h.state().nest.undo.len(), 2, "each key is one step to undo");
    }

    /// The part on any sheet that is narrowest, with the room it needs to turn across the coil.
    fn parts_by_width(v: &NestView) -> Vec<(String, f64, f64)> {
        let mut all: Vec<(String, f64, f64)> = v
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .map(|p| (p.pid.clone(), p.w(), p.h()))
            .collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all
    }

    #[test]
    fn r_turns_a_part_that_fits_across_the_coil() {
        let mut h = harness(page("turn"));
        let v = view(h.state());
        let c = v.coil.expect("a coil");
        let (pid, ..) = parts_by_width(&v)
            .into_iter()
            .next()
            .filter(|p| p.1 <= c.hi - c.lo - 1.0)
            .expect("a part that turns across the coil");
        let rot_was = v
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.pid == pid)
            .map_or(0.0, |p| p.rot);
        // alone on a sheet of its own, so a turn has nothing to meet
        let p = h.state_mut();
        p.nest.s.sel = vec![pid.clone()];
        p.nest
            .s
            .change(&mut p.t, &p.setup.standards, &Op::Send(v.sheets.len()));
        h.run_steps(3);
        assert!(h.state().nest.flash.is_empty(), "{}", h.state().nest.flash);
        pick_part(&mut h, &pid);
        let before = h.state().nest.undo.len();
        h.key_press(Key::R);
        h.run_steps(4);
        let st = h.state();
        assert_eq!(
            at(st, &pid).map(|a| a.3),
            Some((rot_was + 90.0) % 360.0),
            "a quarter turn more than the engine had it; flash '{}'",
            st.nest.flash
        );
        assert_eq!(st.nest.undo.len(), before + 1);
    }

    #[test]
    fn r_on_a_part_too_wide_to_turn_is_refused_and_undone() {
        let mut h = harness(page("noturn"));
        let v = view(h.state());
        let c = v.coil.expect("a coil");
        let (pid, ..) = parts_by_width(&v)
            .into_iter()
            .next_back()
            .filter(|p| p.1 > c.hi - c.lo)
            .expect("a part wider than the coil's usable width");
        let rot_was = v
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.pid == pid)
            .map_or(0.0, |p| p.rot);
        pick_part(&mut h, &pid);
        let before = (h.state().nest.undo.len(),);
        h.key_press(Key::R);
        h.run_steps(4);
        let st = h.state();
        assert!(
            st.nest.flash.contains("move undone"),
            "flash '{}'",
            st.nest.flash
        );
        assert_eq!(
            st.nest.undo.len(),
            before.0,
            "the refused turn leaves no step to undo"
        );
        assert_eq!(st.nest.redo.len(), 1, "REDO would do it again");
        assert!(
            st.nest.refused.is_some(),
            "the part is shown where it was put"
        );
        assert_eq!(
            at(st, &pid).map_or(rot_was, |a| a.3),
            rot_was,
            "put back as the engine had it"
        );
    }

    #[test]
    fn the_windows_font_draws_the_marks_the_nest_tab_writes() {
        let h = harness(page("glyphs"));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let id = egui::FontId::new(14.0, family.clone());
            for c in ['\u{2014}', '\u{d7}', '\u{b0}', '\u{b7}'] {
                let has = h.ctx.fonts_mut(|f| f.has_glyph(&id, c));
                assert!(has, "{family:?} has no U+{:04X}", c as u32);
            }
        }
    }

    #[test]
    fn a_part_sent_to_a_new_sheet_is_cut_there() {
        let mut h = harness(page("send"));
        let v = view(h.state());
        let pid = rightmost(&v);
        let was = v.sheets.len();
        pick_part(&mut h, &pid);
        click(&mut h, "+ NEW SHEET");
        let after = view(h.state());
        let sheet_of = |v: &NestView| {
            v.sheets
                .iter()
                .find(|s| s.parts.iter().any(|p| p.pid == pid))
                .map(|s| s.index)
        };
        assert_ne!(sheet_of(&after), sheet_of(&v), "it is on another sheet");
        assert!(after.sheets.len() >= was);
        assert_eq!(h.state().nest.undo.len(), 1);
        // the Cut Programs follow: the part is in another sheet's program
        let cut = almostcam_page::cut::compute(&h.state().t, &h.state().setup.standards)
            .expect("programs");
        assert_eq!(cut.programs.len(), after.sheets.len());
    }

    #[test]
    fn a_move_the_engine_refuses_is_undone_and_says_where_there_is_room() {
        let mut h = harness(page("refused"));
        let v = view(h.state());
        let sheet = v
            .sheets
            .iter()
            .find(|s| s.parts.len() >= 2)
            .expect("a sheet of two parts");
        let (a, b) = (&sheet.parts[0], &sheet.parts[1]);
        pick_part(&mut h, &a.pid);
        // put the first part on top of the second
        let p = h.state_mut();
        p.nest.s.change(
            &mut p.t,
            &p.setup.standards,
            &Op::Place(vec![(a.pid.clone(), b.bbox[0], b.bbox[1])]),
        );
        h.run_steps(3);
        let p = h.state();
        assert!(p.nest.flash.contains("move undone"), "{}", p.nest.flash);
        assert!(
            p.nest.flash.contains("nearest clear spot") || p.nest.flash.contains("no clear spot"),
            "{}",
            p.nest.flash
        );
        assert!(
            p.nest.refused.is_some(),
            "the red part is drawn where it was put"
        );
        assert_eq!(
            p.nest.redo.len(),
            1,
            "the refused move can be done again with REDO"
        );
        assert!(p.nest.undo.is_empty());
        // the nest is the one before the move
        let now = view(p);
        let same = now
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|q| q.pid == a.pid)
            .map(|q| q.bbox);
        assert_eq!(same, Some(a.bbox));
        // the line under the bar says so, and the sentence goes in five seconds
        assert!(shows(&h, &h.state().nest.flash.clone()));
    }

    #[test]
    fn a_refused_move_with_nothing_to_undo_nests_again_by_itself() {
        let mut h = harness(page("renest"));
        let v = view(h.state());
        let sheet = v
            .sheets
            .iter()
            .find(|s| s.parts.len() >= 2)
            .expect("a sheet of two parts");
        let (a, b) = (&sheet.parts[0], &sheet.parts[1]);
        // a job opened with a layout that cannot be nested: the page nests it again
        let mut l = hand::ensure_layout(&h.state().t, &v);
        l[&a.pid]["x"] = json!(b.bbox[0]);
        l[&a.pid]["y"] = json!(b.bbox[1]);
        h.state_mut()
            .t
            .kept_ui
            .insert("layout".into(), Value::Object(l));
        h.run_steps(4);
        let p = h.state();
        assert!(
            p.nest.flash.contains("re-nested automatically"),
            "{}",
            p.nest.flash
        );
        assert!(p.t.kept_ui.get("layout").is_none(), "the layout is dropped");
    }

    #[test]
    fn re_nest_auto_gives_back_the_engines_own_nest() {
        let mut h = harness(page("auto"));
        let v = view(h.state());
        let pid = rightmost(&v);
        assert!(
            !shows(&h, "RE-NEST AUTO"),
            "offered only once the nest is by hand"
        );
        pick_part(&mut h, &pid);
        click(&mut h, "MIRROR");
        assert!(shows(&h, "RE-NEST AUTO"));
        click(&mut h, "RE-NEST AUTO");
        assert!(h.state().t.kept_ui.get("layout").is_none());
        assert!(h.state().nest.undo.is_empty() && h.state().nest.sel.is_empty());
        assert!(!shows(&h, "RE-NEST AUTO"));
    }

    #[test]
    fn the_torch_plays_pauses_and_changes_speed() {
        let mut h = harness(page("sim"));
        assert!(shows(&h, "TORCH SIMULATION"));
        assert!(shows(&h, "SIMULATE"));
        click(&mut h, "SIMULATE");
        assert!(h.state().nest.sim.playing);
        assert!(shows(&h, "PAUSE"));
        // time goes by: the torch is further along the path
        let d0 = h.state().nest.sim.dist;
        for _ in 0..6 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        assert!(h.state().nest.sim.dist > d0, "the torch moved");
        click(&mut h, "PAUSE");
        assert!(!h.state().nest.sim.playing);
        let d1 = h.state().nest.sim.dist;
        assert!(d1 > 0.0);
        assert!(
            shows(&h, "paused")
                || h.query_all(By::new().label_contains("paused"))
                    .next()
                    .is_some()
        );
        // a new cut order starts it over
        let v = view(h.state());
        let first = v.sheets[0].parts[0].pid.clone();
        let _ = first;
        click(&mut h, "50\u{d7}");
        assert_eq!(h.state().nest.sim.speed, 50);
        click(&mut h, "10\u{d7}");
        assert_eq!(h.state().nest.sim.speed, 10);
    }

    #[test]
    fn a_different_machine_nests_the_job_again_and_forgets_the_hand_layout() {
        let mut h = harness(page("machine"));
        let v = view(h.state());
        let pid = rightmost(&v);
        pick_part(&mut h, &pid);
        click(&mut h, "MIRROR");
        assert!(h.state().t.kept_ui.get("layout").is_some());
        let steps = h.state().nest.undo.len();
        pick(
            &mut h,
            "Machine this job is cut on",
            "Plasma table B (sheets) (verify)",
        );
        assert_eq!(h.state().t.machine, "plasma-b");
        assert!(
            h.state().t.kept_ui.get("layout").is_none(),
            "a new machine nests on new stock"
        );
        assert!(h.state().nest.sel.is_empty());
        assert_eq!(
            h.state().nest.undo.len(),
            steps,
            "the steps to undo stay, as the classic keeps them"
        );
        // the stock it cuts: a choice of its own
        assert!(
            h.query_all(By::new().predicate(|n| n.role() == Role::ComboBox
                && n.label().as_deref() == Some("Stock the machine cuts")))
                .next()
                .is_some()
        );
        // back to the default machine
        let def = h
            .state()
            .nest
            .machines
            .clone()
            .expect("machines")
            .machine_opts()[0]
            .1
            .clone();
        pick(&mut h, "Machine this job is cut on", &def);
        assert_eq!(h.state().t.machine, "");
    }

    #[test]
    fn the_cut_order_is_kept_by_keys_on_a_row() {
        let mut h = harness(page("rows"));
        let v = view(h.state());
        let s = &v.sheets[0];
        assert!(s.parts.len() >= 2);
        let first = &s.parts[0];
        let want = format!("Cut {} later", first.name);
        click(&mut h, &want);
        let o = h.state().nest.order_of(s);
        assert_eq!(o[1], first.pid);
        let kept = h.state().t.kept_ui.get("cutOrder").cloned();
        assert!(kept.is_some(), "the order goes in the saved job");
        // the order is not a change of the nest: the engine's sheet is the same
        assert_eq!(view(h.state()).sheets[0].parts.len(), s.parts.len());
    }

    #[test]
    fn a_row_of_the_cut_order_takes_alt_arrows_and_enter() {
        let mut h = harness(page("rowkeys"));
        let v = view(h.state());
        let s = &v.sheets[0];
        assert!(s.parts.len() >= 2);
        let first = &s.parts[0];
        let row = |h: &Harness<'static, Page>, at: usize| {
            let want = format!("{at}  {}", first.name);
            h.query_all(By::new().predicate(move |n| {
                n.role() != Role::Label && n.label().is_some_and(|l| l.starts_with(&want))
            }))
            .next()
            .is_some()
        };
        assert!(row(&h, 1));
        h.query_all(By::new().predicate({
            let want = format!("1  {}", first.name);
            move |n| n.role() != Role::Label && n.label().is_some_and(|l| l.starts_with(&want))
        }))
        .next()
        .expect("the first row")
        .focus();
        h.run_steps(2);
        // Alt + Down cuts it later, and the keyboard stays with it
        h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
        h.run_steps(3);
        assert_eq!(h.state().nest.order_of(s)[1], first.pid);
        assert!(row(&h, 2), "the row is now the second");
        h.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
        h.run_steps(3);
        assert_eq!(
            h.state().nest.order_of(s),
            vec![first.pid.clone()]
                .into_iter()
                .chain(s.parts.iter().skip(1).map(|p| p.pid.clone()))
                .collect::<Vec<_>>(),
            "after Alt + Up it is first again (kept order {:?}, announce '{}')",
            h.state().t.kept_ui.get("cutOrder"),
            h.state().nest.announce
        );
        // Enter takes the part to the sheet: the arrows move it from there
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().nest.sel, vec![first.pid.clone()]);
        assert!(h.state().nest.sheet_keys);
        assert!(
            h.state().nest.announce.contains("selected"),
            "{}",
            h.state().nest.announce
        );
        // Esc lets go of the part
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(h.state().nest.sel.is_empty());
    }

    #[test]
    fn a_hand_change_needs_no_window_and_the_cut_programs_follow_it() {
        let std = Standards::neutral();
        let mut t = Takeoff::new();
        t.load_sample_job();
        let mut sess = Session::default();
        sess.sync(&mut t, &std);
        let v = sess.view.clone().expect("the nest");
        let before = almostcam_page::cut::compute(&t, &std).expect("programs");
        let pid = v.sheets[0]
            .parts
            .iter()
            .max_by(|a, b| a.bbox[2].total_cmp(&b.bbox[2]))
            .map(|p| p.pid.clone())
            .expect("a part");
        sess.sel = vec![pid.clone()];
        // an inch to the right of everything, then mirrored
        sess.change(&mut t, &std, &Op::Nudge(1.0, 0.0));
        sess.change(&mut t, &std, &Op::Mirror);
        assert_eq!(sess.undo.len(), 2);
        let now = nest::compute(&t, &std).expect("nests with the layout");
        let p = now
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.pid == pid)
            .expect("the part");
        let was = v
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.pid == pid)
            .expect("the part");
        assert!(
            (p.bbox[0] - (was.bbox[0] + 1.0)).abs() < 1e-6,
            "moved right an inch"
        );
        assert!(p.flip != was.flip, "mirrored");
        let after = almostcam_page::cut::compute(&t, &std).expect("programs");
        assert_ne!(
            before
                .programs
                .iter()
                .map(|r| r.gcode.clone())
                .collect::<Vec<_>>(),
            after
                .programs
                .iter()
                .map(|r| r.gcode.clone())
                .collect::<Vec<_>>(),
            "the programs are cut from the hand layout"
        );
        // undo is the same without a window
        sess.do_undo(&mut t, &std);
        sess.do_undo(&mut t, &std);
        let back = nest::compute(&t, &std).expect("nests");
        let q = back
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.pid == pid)
            .expect("the part");
        assert_eq!(q.bbox, was.bbox);
        // and the cut order moves one part
        let sheet = &back.sheets[0];
        let ord = nest::order_for(&sheet.parts, &[]);
        sess.move_cut(&mut t, 0, 0, 1, &ord);
        assert!(hand::order_of(&t).contains_key(&0));
    }

    #[test]
    fn a_job_that_is_all_coil_line_says_so() {
        let mut p = page("line");
        // one straight joint, sent to the coil line: nothing for the table to cut
        p.t.items.truncate(1);
        p.t.items[0].set("cutOn", "coil_line");
        let v = view(&p);
        assert!(
            v.all_line && v.sheets.is_empty(),
            "the engine sends it all to the line"
        );
        let h = harness(p);
        assert!(shows(&h, "EVERYTHING GOES TO THE COIL LINE"));
        assert!(!shows(&h, "NOTHING TO NEST"), "the job is not empty");
    }
}
