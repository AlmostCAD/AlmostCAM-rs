//! The Shop Standards tab: the rows, the refusals and SAVE & LOCK held to what the classic
//! page's own code says on made-up standards (`tools/golden/page_standards.py` made
//! `data/standards_words.json`), and the tab driven as a person drives it.

use almostcam_engine::Standards;
use almostcam_page::standards::{self, Flag, StdUi};
use almostcam_page::{Page, PageSetup, Tab};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT as _, Queryable as _};
use serde_json::{Value, json};
use std::path::PathBuf;

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/standards_words.json")).unwrap()
}

/// The classic's words with the two marks this window's font lacks written the way the
/// page writes them.
fn plain(s: &str) -> String {
    s.replace('\u{2192}', "->").replace('\u{2033}', "\"")
}

fn word(f: Flag) -> &'static str {
    match f {
        Flag::Measured => "M",
        Flag::Verify => "V",
        Flag::Info => "I",
    }
}

/// The file the page would hold: the engine's neutral standards with the case's blocks laid
/// over (so the engine's own checks have what they need to cut a test joint).
fn file_of(case: &Value) -> Value {
    let mut s = Standards::neutral();
    s.merge(&case["data"]);
    s.data
}

/// The leaf values that differ between two files, by path.
fn diff(a: &Value, b: &Value, at: &str, out: &mut Vec<(String, String)>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in y {
                diff(x.get(k).unwrap_or(&Value::Null), v, &format!("{at}.{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            for (i, v) in y.iter().enumerate() {
                diff(x.get(i).unwrap_or(&Value::Null), v, &format!("{at}[{i}]"), out);
            }
        }
        (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => {}
        (_, Value::Number(y)) => out.push((at.to_string(), standards::js_num(y.as_f64().unwrap_or(0.0)))),
        _ if a == b => {}
        _ => out.push((at.to_string(), b.to_string())),
    }
}

fn changed(a: &Value, b: &Value) -> Vec<(String, String)> {
    let mut v = Vec::new();
    diff(a, b, "", &mut v);
    v.sort();
    v
}

fn type_in(ui: &mut StdUi, label: &str, text: &str) {
    for g in &mut ui.groups {
        if let Some(r) = g.rows.iter_mut().find(|r| r.label == plain(label)) {
            r.val = text.to_string();
            return;
        }
    }
    panic!("no row {label}");
}

/// Every row the classic has holds the value it holds (the page's file is the engine's neutral
/// standards with the case's values over, so it has rows the classic's case file does not).
fn same_values(ui: &StdUi, loaded: &Value, vals: &Value, name: &str) {
    for (lg, vg) in loaded.as_array().unwrap().iter().zip(vals.as_array().unwrap()) {
        let title = plain(lg["title"].as_str().unwrap());
        let Some(g) = ui.groups.iter().find(|g| plain(&g.title) == title) else { panic!("{name}: no card {title}") };
        for (r, v) in lg["rows"].as_array().unwrap().iter().zip(vg.as_array().unwrap()) {
            let label = plain(r["label"].as_str().unwrap());
            let row = g.rows.iter().find(|x| plain(&x.label) == label).unwrap_or_else(|| panic!("{name}: no row {label}"));
            assert_eq!(row.val, v.as_str().unwrap(), "{name}: {label}");
        }
    }
}

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("almostcam-page-std-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_rows_the_file_gives_are_the_classic_pages() {
    for g in gold() {
        let (case, want) = (&g["case"], &g["classic"]);
        let ui = StdUi::load(&case["data"]);
        let got = &ui.groups;
        let loaded = want["loaded"].as_array().unwrap();
        assert_eq!(got.len(), loaded.len(), "{}", case["name"]);
        for (gg, w) in got.iter().zip(loaded) {
            assert_eq!(plain(&gg.title), plain(w["title"].as_str().unwrap()), "{}", case["name"]);
            let rows = w["rows"].as_array().unwrap();
            assert_eq!(gg.rows.len(), rows.len(), "{} / {}", case["name"], gg.title);
            for (r, c) in gg.rows.iter().zip(rows) {
                assert_eq!(plain(&r.label), plain(c["label"].as_str().unwrap()));
                assert_eq!(r.val, c["val"].as_str().unwrap(), "{}", r.label);
                assert_eq!(r.unit, c["unit"].as_str().unwrap(), "{}", r.label);
                assert_eq!(word(r.flag), c["st"].as_str().unwrap(), "{}", r.label);
                assert_eq!(r.text, c["text"].as_bool().unwrap(), "{}", r.label);
                let path: Vec<String> = c["path"].as_array().unwrap().iter().map(|p| p.as_str().map_or_else(|| p.to_string(), String::from)).collect();
                assert_eq!(r.path, path, "{}", r.label);
            }
        }
    }
}

#[test]
fn the_cards_come_in_the_order_the_classic_shows_them() {
    let ui = StdUi::load(&gold()[0]["case"]["data"]);
    let titles: Vec<String> = standards::order(&ui.groups).iter().map(|&i| ui.groups[i].title.split(' ').next().unwrap().to_string()).collect();
    assert_eq!(titles, ["SEAM", "END", "NOTCHING", "NESTING", "NEST", "FEED", "MATERIAL", "ESTIMATING", "COMPANY"]);
}

#[test]
fn a_typed_value_is_refused_in_the_classics_words_and_with_its_limits() {
    for g in gold() {
        let (case, want) = (&g["case"], &g["classic"]);
        let mut ui = StdUi::load(&case["data"]);
        for t in case["typed"].as_array().unwrap() {
            type_in(&mut ui, t[0].as_str().unwrap(), t[1].as_str().unwrap());
        }
        for (label, classic) in want["errors"].as_array().map(|a| a.iter().map(|e| (e[0].as_str().unwrap(), e[1].as_str().unwrap()))).unwrap() {
            let row = ui.groups.iter().flat_map(|g| g.rows.iter()).find(|r| r.label == plain(label)).unwrap().clone();
            let got = ui.error(&row);
            if classic.starts_with("Blank") && !ui.in_file(&row) {
                // a key the file does not have, left blank, is left out of the save
                assert_eq!(got, "", "{label}");
            } else {
                assert_eq!(got, plain(classic), "{} / {label}", case["name"]);
            }
        }
        let dirty: Vec<String> = ui.dirty_rows().into_iter().map(|r| r.label).collect();
        let want_dirty: Vec<&str> = want["dirty"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).collect();
        assert_eq!(dirty, want_dirty, "{}", case["name"]);
    }
}

#[test]
fn a_typed_number_reads_the_way_a_shop_writes_it() {
    for (typed, want) in [
        ("5/16", Some(0.3125)),
        ("1 1/4", Some(1.25)),
        ("1-1/4", Some(1.25)),
        (".5", Some(0.5)),
        ("12\"", Some(12.0)),
        ("0.3125 in", Some(0.3125)),
        ("$1.25", Some(1.25)),
        ("300 ipm", Some(300.0)),
        ("12 deg", Some(12.0)),
        ("5 min", Some(5.0)),
        ("-1/2", Some(-0.5)),
        ("1/0", None),
        ("1.2.3", None),
        ("", None),
        ("abc", None),
        ("1 / 2", None),
    ] {
        assert_eq!(standards::inch_strict(typed), want, "{typed}");
    }
}

#[test]
fn save_and_lock_writes_what_the_classic_posts_and_says_what_changed() {
    for g in gold() {
        let (case, want) = (&g["case"], &g["classic"]);
        let steps = want["steps"].as_array().unwrap();
        if steps.is_empty() || case["name"] == "a file with only a few blocks" {
            continue;
        }
        let before = file_of(case);
        let dir = temp("save");
        let path = dir.join("shop_standards.json");
        almostcam_labels::standards_save::write_standards(&before, &path).unwrap();
        let mut ui = StdUi::load(&before);
        ui.path = Some(path.clone());
        ui.unlock();
        for t in case["typed"].as_array().unwrap() {
            type_in(&mut ui, t[0].as_str().unwrap(), t[1].as_str().unwrap());
        }
        for s in steps {
            match s["step"].as_str().unwrap() {
                "save" => {
                    let ans = case.get("saveAnswer").filter(|a| !a.is_null());
                    if ans.is_some() {
                        // the file cannot be written: the refusal is shown, the page stays unlocked
                        ui.path = Some(dir.clone());
                    }
                    let saved = ui.save();
                    let w = &s["msg"];
                    let m = ui.msg.clone().unwrap();
                    assert_eq!(m.error, w["kind"] == "error", "{}", case["name"]);
                    if ans.is_some() {
                        assert!(saved.is_none());
                        assert!(m.text.starts_with("Not saved \u{2014} the standards were not saved - "));
                        assert!(!ui.locked);
                        ui.path = Some(path.clone());
                        continue;
                    }
                    assert_eq!(plain(&m.text), plain(w["text"].as_str().unwrap()), "{}", case["name"]);
                    assert_eq!(s["returned"], json!(saved.is_some()), "{}", case["name"]);
                    assert_eq!(s["locked"], json!(ui.locked), "{}", case["name"]);
                    assert_eq!(s["tried"], json!(ui.tried), "{}", case["name"]);
                    if let Some(d) = saved {
                        // the same values changed as the classic posted
                        let posted = &s["posted"][0]["body"];
                        assert_eq!(changed(&Standards::neutral().data, &d), changed(&Standards::neutral().data, &file_of(&json!({"data": posted}))), "{}", case["name"]);
                    }
                    assert_eq!(m.undo, w["undo"].as_bool().unwrap_or(false));
                    same_values(&ui, &want["loaded"], &s["vals"], case["name"].as_str().unwrap());
                }
                "cancel" => {
                    ui.cancel();
                    let got = ui.msg.as_ref().map(|m| (m.error, plain(&m.text), m.undo, m.discard));
                    let said = s["msg"].as_object().map(|m| (m["kind"] == "error", plain(m["text"].as_str().unwrap()), true, true));
                    assert_eq!(got, said, "{}", case["name"]);
                    assert_eq!(s["locked"], json!(ui.locked));
                    same_values(&ui, &want["loaded"], &s["vals"], case["name"].as_str().unwrap());
                }
                "undo-discard" => {
                    assert!(ui.undo_ready());
                    assert!(ui.undo().is_none());
                    assert_eq!(ui.msg.as_ref().map(|m| m.text.clone()), s["msg"]["text"].as_str().map(String::from));
                    assert_eq!(s["locked"], json!(ui.locked));
                    same_values(&ui, &want["loaded"], &s["vals"], case["name"].as_str().unwrap());
                }
                "undo" => {
                    assert!(ui.undo_ready(), "{}", case["name"]);
                    let back = ui.undo().expect("the file before the save is written back");
                    assert!(standards::get(&back, &["cam".into(), "coil_width".into()]).is_some());
                    assert_eq!(changed(&before, &back), Vec::<(String, String)>::new());
                    assert_eq!(ui.msg.as_ref().map(|m| m.text.clone()), s["msg"]["text"].as_str().map(String::from));
                    assert!(!ui.undo_ready());
                    // what the file holds is what it held before
                    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                    assert!(changed(&before, &on_disk).is_empty());
                }
                other => panic!("{other}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn page(tag: &str) -> Page {
    let d = temp(tag);
    let mut s = Standards::neutral();
    s.merge(&json!({"company": {"name": "Test Shop", "machine": ""}}));
    let path = d.join("shop_standards.json");
    almostcam_labels::standards_save::write_standards(&s.data, &path).unwrap();
    let mut p = Page::new(PageSetup { standards: s, out_root: d.join("out"), templates: None, jobs_dir: d });
    p.set_standards_path(path);
    p.tab = Tab::Standards;
    p
}

fn harness(p: Page) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 7000.0)).build_ui_state(|ui, p: &mut Page| p.ui(ui), p);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'static, Page>, label: &str) {
    let l = label.to_string();
    h.query_all(By::new().predicate(move |n| n.role() != Role::Label && n.label().as_deref() == Some(l.as_str())))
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
    h.query_all(By::new().predicate(move |n| n.label().is_some_and(|l| l.contains(p.as_str())) || n.value().is_some_and(|v| v.contains(p.as_str())))).next().is_some()
}

fn field_text(h: &Harness<'static, Page>, label: &str) -> String {
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).value().unwrap_or_default()
}

fn type_text(h: &mut Harness<'static, Page>, label: &str, text: &str) {
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    let l = label.to_string();
    h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).type_text(text);
    h.run_steps(3);
}

fn unlock(h: &mut Harness<'static, Page>) {
    click(h, "UNLOCK EDITING...");
    assert!(shows(h, "UNLOCK SHOP STANDARDS?") || shows_containing(h, "drive the plasma table directly"));
    click(h, "UNLOCK EDITING");
}

#[test]
fn the_tab_is_locked_until_a_person_unlocks_it_and_says_so() {
    let mut h = harness(page("lock"));
    assert!(shows(&h, "SHOP STANDARDS") && shows(&h, "LOCKED"));
    assert!(shows(&h, "UNLOCK EDITING..."));
    assert!(!shows(&h, "SAVE & LOCK"));
    // a locked field cannot be typed in
    let l = "Coil width".to_string();
    assert!(h.get_by(move |n| n.role() == Role::TextInput && n.label().as_deref() == Some(l.as_str())).accesskit_node().is_disabled());
    unlock(&mut h);
    assert!(shows(&h, "EDITING") && shows(&h, "SAVE & LOCK") && shows(&h, "CANCEL"));
    assert!(!shows(&h, "UNLOCK EDITING..."));
    // CANCEL with nothing typed locks again, with no message
    click(&mut h, "CANCEL");
    assert!(shows(&h, "LOCKED"));
    assert!(h.state().shop.msg.is_none());
}

#[test]
fn a_typed_value_says_what_the_file_holds_and_a_refused_one_blocks_the_save() {
    let mut h = harness(page("edit"));
    unlock(&mut h);
    let was = field_text(&h, "Coil width");
    type_text(&mut h, "Coil width", "70");
    assert!(shows(&h, "1 UNSAVED CHANGE"));
    assert!(shows_containing(&h, &format!("Was {was} in")));
    type_text(&mut h, "Part gap", "abc");
    assert!(shows(&h, "2 UNSAVED CHANGES"));
    click(&mut h, "SAVE & LOCK");
    // nothing is written while a value is refused; the message names it
    assert!(shows_containing(&h, "Not saved \u{2014} 1 value needs fixing first: Part gap. Nothing was written."));
    assert!(shows(&h, "EDITING"));
    type_text(&mut h, "Part gap", "5/16");
    assert!(shows_containing(&h, "5/16 = 0.3125 in"));
    click(&mut h, "SAVE & LOCK");
    assert!(shows(&h, "LOCKED"));
    assert!(shows_containing(&h, "Saved 2 changes: "));
    assert!(shows_containing(&h, "(typed 5/16)"));
    assert_eq!(field_text(&h, "Part gap"), "0.3125");
    // the file the page cuts with now has the numbers
    assert_eq!(h.state().setup.standards.cam_num("part_gap", 0.0), 0.3125);
    assert_eq!(h.state().setup.standards.cam_num("coil_width", 0.0), 70.0);
    // UNDO puts the old file back
    click(&mut h, "UNDO");
    assert!(shows_containing(&h, "Put back the values from before the save."));
    assert_eq!(h.state().setup.standards.cam_num("coil_width", 0.0), was.parse::<f64>().unwrap());
    assert_eq!(field_text(&h, "Coil width"), was);
    // the message can be dismissed
    click(&mut h, "Dismiss this message");
    assert!(!shows_containing(&h, "Put back the values"));
}

#[test]
fn cancel_discards_typing_and_undo_brings_it_back() {
    let mut h = harness(page("cancel"));
    unlock(&mut h);
    type_text(&mut h, "Part gap", "0.4");
    click(&mut h, "CANCEL");
    assert!(shows(&h, "LOCKED"));
    assert!(shows_containing(&h, "Discarded 1 unsaved change \u{2014} the values are as saved."));
    assert_ne!(field_text(&h, "Part gap"), "0.4");
    click(&mut h, "UNDO");
    assert!(shows(&h, "EDITING"));
    assert_eq!(field_text(&h, "Part gap"), "0.4");
    assert!(shows_containing(&h, "Your typed values are back \u{2014} not saved yet."));
}

#[test]
fn leaving_with_typed_numbers_asks_first() {
    let mut h = harness(page("leave"));
    unlock(&mut h);
    type_text(&mut h, "Part gap", "0.4");
    click(&mut h, "TAKEOFF");
    assert_eq!(h.state().tab, Tab::Standards);
    assert!(shows(&h, "SAVE 1 CHANGED SHOP NUMBER?"));
    assert!(shows_containing(&h, "Then you go to the Takeoff."));
    click(&mut h, "STAY HERE");
    assert_eq!(h.state().tab, Tab::Standards);
    click(&mut h, "TAKEOFF");
    click(&mut h, "Discard the changes and go on");
    assert_eq!(h.state().tab, Tab::Takeoff);
    // nothing typed: no question
    click(&mut h, "SHOP STANDARDS");
    assert_eq!(h.state().tab, Tab::Standards);
    click(&mut h, "TAKEOFF");
    assert_eq!(h.state().tab, Tab::Takeoff);
}

#[test]
fn edit_shop_rates_lands_on_the_rates() {
    let mut p = page("rates");
    p.tab = Tab::Estimate;
    let mut h = harness(p);
    click(&mut h, "EDIT SHOP RATES (footer)");
    assert_eq!(h.state().tab, Tab::Standards);
    // the ESTIMATING card was scrolled to and its title has the keyboard; the request is spent
    assert!(h.state().shop.goto.is_none());
}

fn file_has(h: &Harness<'static, Page>, grp: &str, key: &str) -> bool {
    let p = h.state().shop.path.clone().unwrap();
    let d: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    d[grp].get(key).is_some()
}

#[test]
fn a_connector_is_cloned_asked_for_by_name_and_written_by_save_and_lock() {
    let mut h = harness(page("libclone"));
    // locked: the card's buttons do nothing
    let b = "Clone this library entry".to_string();
    assert!(h.get_by(move |n| n.role() == Role::Button && n.label().as_deref() == Some(b.as_str())).accesskit_node().is_disabled());
    unlock(&mut h);
    click(&mut h, "Clone this library entry");
    assert!(shows_containing(&h, "The copy keeps every number and its corner design"));
    type_text(&mut h, "NAME", "Test hanger");
    click(&mut h, "CLONE");
    assert!(!shows_containing(&h, "The copy keeps every number and its corner design"));
    assert!(shows(&h, "1 UNSAVED CHANGE"));
    assert!(h.state().shop.lib.entry().is_some_and(|e| e["label"] == "Test hanger" && e["user"] == true));
    click(&mut h, "SAVE & LOCK");
    assert!(shows_containing(&h, "Saved 1 change"), "{:?}", h.state().shop.msg);
    assert!(file_has(&h, "ends", "user_test_hanger"));
    assert!(shows(&h, "LOCKED"));
}

#[test]
fn a_built_in_connector_cannot_be_deleted_only_hidden() {
    let mut h = harness(page("libdel"));
    unlock(&mut h);
    click(&mut h, "Delete this library entry");
    assert!(shows_containing(&h, "is built into the engine and cannot be deleted - HIDE it to take it off the lists."));
    assert!(!shows(&h, "KEEP IT"));
    click(&mut h, "Hide this library entry");
    assert!(shows(&h, "1 UNSAVED CHANGE"));
    click(&mut h, "CANCEL");
    assert!(shows(&h, "LOCKED"));
}

#[test]
fn the_corner_designer_starts_from_the_coded_corner_and_goes_back_to_it() {
    let mut h = harness(page("designer"));
    unlock(&mut h);
    assert!(shows(&h, "CORNER NOTCH DESIGNER"));
    click(&mut h, "Start a drawn corner from the current one");
    assert!(shows(&h, "Go back to the coded corner"), "{:?}", h.state().shop.msg);
    assert!(h.state().shop.lib.entry().is_some_and(|e| e["corner_designer"]["female"].is_object()));
    click(&mut h, "Add a line");
    assert!(shows(&h, "Delete line 1") || shows(&h, "Delete line 2"));
    click(&mut h, "Go back to the coded corner");
    assert!(h.state().shop.lib.entry().is_some_and(|e| e.get("corner_designer").is_none()));
}

#[test]
fn a_spec_is_added_by_name_and_a_default_spec_cannot_be_deleted() {
    let mut h = harness(page("spec"));
    unlock(&mut h);
    click(&mut h, "Add a spec");
    assert!(shows_containing(&h, "A new spec starts with this spec"));
    type_text(&mut h, "NAME", "Test spec");
    click(&mut h, "ADD");
    assert!(h.state().shop.lib.spec_key.starts_with("user_test_spec"));
    assert!(shows(&h, "1 UNSAVED CHANGE"));
    click(&mut h, "+ ROW");
    click(&mut h, "Delete this spec");
    assert!(shows_containing(&h, "will be refused until they pick another spec"));
    click(&mut h, "KEEP IT");
    assert!(h.state().shop.lib.spec_view().has);
    click(&mut h, "CANCEL");
    assert!(shows(&h, "LOCKED"));
}
