//! The COMPUTED card's rows from the engine's own pieces, and the card on the page.

use almostcam_engine::Standards;
use almostcam_page::computed::{Stock, Tone, rows, rows_est, summary};
use almostcam_page::estflat::estimate;
use almostcam_page::flat::Flat;
use almostcam_page::item::Item;
use almostcam_page::jobtable::BlankCache;
use almostcam_page::stockask;
use almostcam_page::{Page, PageSetup};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use serde_json::{Value, json};

fn item(fit: &str, fields: &[(&str, &str)]) -> Item {
    let mut p = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: std::env::temp_dir().join(format!("almostcam-comp-{}", std::process::id())),
        templates: None,
        jobs_dir: std::env::temp_dir().join(format!("almostcam-comp-jobs-{}", std::process::id())),
    });
    p.t.set_fit(fit);
    for (k, v) in fields {
        p.t.set_field(k, v);
    }
    p.t.selected().cloned().unwrap()
}

const COIL: Stock = Stock { sheet: false, width: Some(60.0), usable: Some(58.0) };

#[test]
fn a_straight_ducts_card_counts_its_blanks_and_checks_the_coil() {
    let it = item("Straight duct", &[("qty", "3")]);
    let std = Standards::neutral();
    let doc = BlankCache::default().doc(&it, &std).expect("a straight duct is cut");
    let pieces = Flat::all(&doc);
    let r = rows(&it, Some(&doc), "", COIL, None);
    let get = |k: &str| r.iter().find(|x| x.k.starts_with(k)).map(|x| x.v.clone());
    assert!(get("Girth per piece").is_some());
    // blanks = copies x pieces, a relation of the engine's own answer
    assert_eq!(get("Blanks this item").unwrap(), (3 * pieces.len()).to_string());
    assert!(get("Coil fit (60").is_some_and(|v| v.starts_with("OK")));
    // a straight duct that is not on a mill edge shows how much coil is spare
    let fit = r.iter().find(|x| x.k.starts_with("Coil fit")).unwrap();
    assert_eq!(fit.tone, Tone::Accent);
    let (line, tone) = summary(&r);
    assert!(line.contains("blanks") || line.contains("blank"));
    assert_eq!(tone, Tone::Plain);
}

#[test]
fn a_refused_or_waiting_item_says_a_dash_or_computing() {
    let it = item("Straight duct", &[]);
    let r = rows(&it, None, "A size is missing.", COIL, None);
    assert_eq!(r[0].k, "Engine");
    assert_eq!(r[0].tone, Tone::Danger);
    // a refused straight duct reads OVER STOCK (the classic's `strRefused`), any other tile NOT BUILT
    assert!(r.iter().any(|x| x.k.starts_with("Coil fit") && x.v.starts_with("OVER STOCK")));
    let tap = item("Round reducer", &[]);
    let r = rows(&tap, None, "A size is missing.", COIL, None);
    assert!(r.iter().any(|x| x.k.starts_with("Coil fit") && x.v.starts_with("NOT BUILT")));
    let waiting = rows(&it, None, "", COIL, None);
    assert!(waiting.iter().any(|x| x.v == "computing\u{2026}"));
}

#[test]
fn the_card_is_on_the_page_for_the_selected_item() {
    let page = Page::new(PageSetup {
        standards: Standards::neutral(),
        out_root: std::env::temp_dir().join(format!("almostcam-comp-ui-{}", std::process::id())),
        templates: None,
        jobs_dir: std::env::temp_dir().join(format!("almostcam-comp-ui-jobs-{}", std::process::id())),
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1500.0, 1400.0))
        .build_ui_state(|ui, p: &mut Page| p.ui(ui), page);
    h.run_steps(4);
    assert!(h.query_all_by_label("COMPUTED \u{2014} THIS ITEM").next().is_some());
    assert!(h.query_all_by_label("Blanks this item").next().is_some());
}

fn golden() -> Value {
    serde_json::from_str(include_str!("data/computed_rows.json")).expect("computed_rows.json")
}

fn blank_doc(eng: &Value) -> Option<Value> {
    let blanks = eng["blanks"].as_array().filter(|b| !b.is_empty())?;
    let mut doc = json!({"blanks": blanks});
    if !eng["faceSplit"].is_null() {
        doc["face_split"] = eng["faceSplit"].clone();
    }
    Some(doc)
}

fn tone_of(col: &str) -> Tone {
    match col {
        "var(--jd-danger)" => Tone::Danger,
        "var(--color-accent-700)" => Tone::Accent,
        _ => Tone::Plain,
    }
}

/// The rows the classic's own COMPUTED code gives made-up items and made-up answers of the engine
/// (`tools/golden/page_computed.py`): every construction's rows, the waiting and refused words,
/// the square elbows' stretchouts, a machine's stock.
#[test]
fn the_card_says_what_the_classic_says_for_every_construction() {
    let g = golden();
    let (cases, classic) = (g["cases"].as_array().unwrap(), g["classic"].as_array().unwrap());
    let mut bad = Vec::new();
    for (i, (c, want)) in cases.iter().zip(classic).enumerate() {
        let fields: Vec<(&str, &str)> = c["set"].as_object().unwrap().iter().filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))).collect();
        let it = item(c["fit"].as_str().unwrap(), &fields);
        let doc = blank_doc(&c["eng"]);
        let refusal = c["eng"]["refused"].as_str().unwrap_or("");
        let stock = match want["coil"].as_object() {
            Some(k) => Stock { sheet: want["word"] == "SHEET", width: k["w"].as_f64(), usable: Some(k["hi"].as_f64().unwrap() - k["lo"].as_f64().unwrap()) },
            None => Stock { sheet: false, width: None, usable: None },
        };
        // a straight duct the engine has not answered shows the classic's own estimate of it
        let seams = c["seams"].clone();
        let seam = move |key: &str| (seams[key]["allow_a"].as_f64().unwrap_or(0.0), seams[key]["allow_b"].as_f64().unwrap_or(0.0));
        let est = if doc.is_none() && refusal.is_empty() && it.tile().is_some_and(|t| t.family == "straight") { estimate(&it, &seam).unwrap_or_default() } else { Vec::new() };
        let got: Vec<(String, String, Tone)> =
            rows_est(&it, doc.as_ref(), refusal, stock, None, &est).into_iter().filter(|r| r.k != "Engine").map(|r| (r.k, r.v, r.tone)).collect();
        let exp: Vec<(String, String, Tone)> = want["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["k"].as_str().unwrap().to_string(), r["v"].as_str().unwrap().to_string(), tone_of(r["col"].as_str().unwrap())))
            .collect();
        if got != exp {
            bad.push(format!("case {i} ({} {}):\n  got  {got:?}\n  want {exp:?}", c["fit"], c["set"]));
        }
        if c["folded"] == true {
            let (line, tone) = summary(&rows(&it, doc.as_ref(), refusal, stock, None));
            let danger = want["sumCol"] == "var(--jd-danger)";
            if line != want["summary"].as_str().unwrap() || (tone == Tone::Danger) != danger {
                bad.push(format!("case {i}: summary {line:?} {tone:?} want {:?} {}", want["summary"], want["sumCol"]));
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
}

/// A job on a machine is measured against that machine's stock: its width and hold-offs, the
/// word its stock gives. The classic's `nestCoil` numbers for the same machines.
#[test]
fn the_stock_is_the_jobs_machine_stock() {
    let g = golden();
    let (cases, classic) = (g["cases"].as_array().unwrap(), g["classic"].as_array().unwrap());
    let mut ran = 0;
    for (c, want) in cases.iter().zip(classic) {
        let mut std = Standards::neutral();
        let mut m = serde_json::Map::new();
        if let Some(n) = c["server"]["machine"]["stock_nums"].as_object() {
            let mut st = n.clone();
            st.insert("id".into(), json!("s1"));
            m.insert("m1".into(), json!({"label": "Machine", "stock": {"default": "s1", "options": [st]}}));
        }
        let mut cam = c["cam"].clone();
        if !cam.is_object() {
            cam = json!({});
        }
        std.merge(&json!({"cam": cam, "machines": m}));
        let machine = if c["machine"].is_string() { "m1" } else { "" };
        let card = stockask::stock_card(&std, machine, "");
        if let Some(k) = want["coil"].as_object() {
            {
                let card = card.expect("a coil");
                assert!((card.width - k["w"].as_f64().unwrap()).abs() < 1e-9, "width");
                assert!((card.lo - k["lo"].as_f64().unwrap()).abs() < 1e-9, "the edge hold-off");
                assert!((card.hi - k["hi"].as_f64().unwrap()).abs() < 1e-9, "the far edge");
                assert_eq!(card.sheet, want["word"] == "SHEET");
                ran += usize::from(!machine.is_empty());
            }
        }
    }
    assert!(ran >= 3, "the machine cases ran");
}

#[test]
fn the_blank_tile_is_its_own_estimate() {
    let it = item("Blank", &[("w", "10"), ("len", "20")]);
    let r = rows(&it, None, "", COIL, None);
    let get = |k: &str| r.iter().find(|x| x.k.starts_with(k)).map(|x| x.v.clone());
    assert_eq!(get("Blank (each)").unwrap(), "10\" \u{d7} 20\"");
    assert_eq!(get("Blanks this item").unwrap(), "1");
}

#[test]
fn the_engine_row_says_a_question_from_a_refusal() {
    use almostcam_page::computed::engine_row;
    let split = engine_row(Some(Some("face_split")));
    let two_l = engine_row(Some(Some("construction")));
    let refused = engine_row(None);
    assert_eq!((split.tone, refused.tone), (Tone::Warn, Tone::Danger));
    assert_eq!(two_l.tone, Tone::Warn);
    // the classic's words for each
    assert_eq!(split.v, "NOT CUT \u{2014} PICK WHERE THE STANDING SEAM GOES");
    assert_eq!(two_l.v, "NOT CUT \u{2014} PICK 4 PANELS OR A SHORTER JOINT");
    assert_eq!(refused.v, "REFUSED \u{2014} NOT CUT");
}
