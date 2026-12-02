//! Whole job runs against the Python engine's `run_job`: the notes, the items left out,
//! every sheet's stock, pieces, places, turns and separation cut, and the nest report.
//! A refused run must be refused with the same kind.

use almostcam_engine::job::ErrorKind;
use almostcam_engine::{Job, Standards, run_job};
use almostcam_post::programs::{job_programs, job_sheet_dxfs};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()).max(1.0)
}

/// The job, its standards and the Python engine's run of it.
pub fn load(name: &str) -> (Job, Standards, bool, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let skip = job["run"].get("skip_failed").and_then(Value::as_bool).unwrap_or(false);
    let mut eng = job.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "run", "dxf", "nest"] {
        eng.remove(k);
    }
    (Job::from_value(&Value::Object(eng)).unwrap(), std, skip, gold["run"].clone())
}


/// Run the job and compare; the number of sheets.
pub fn check_run(name: &str) -> usize {
    let (job, std, skip, gold) = load(name);
    let got = run_job(&job, &std, skip);
    if let Some(kind) = gold.get("error").and_then(Value::as_str) {
        let e = got.err().unwrap_or_else(|| panic!("{name}: the Python engine refused the run ({kind}); Rust ran it"));
        let want = match kind {
            "NestError" => ErrorKind::Nest,
            "JobItemsFailed" => ErrorKind::ItemsFailed,
            "StockError" => ErrorKind::Stock,
            _ => ErrorKind::Job,
        };
        assert_eq!(e.kind, want, "{name}: refusal kind {kind}: {}", e.message);
        if let Some(m) = gold.get("message").and_then(Value::as_str) {
            assert_eq!(e.message, m, "{name}: the refusal");
        }
        return 0;
    }
    let run = got.unwrap_or_else(|e| panic!("{name}: Rust refused the run: {}", e.message));
    // every note word for word: refusals, an item's own warnings, the run's own lines
    let want_notes: Vec<String> = gold["notes"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    let notes = &run.notes;
    for (k, (a, b)) in notes.iter().zip(&want_notes).enumerate() {
        assert_eq!(a, b, "{name}: note {k}");
    }
    assert_eq!(notes.len(), want_notes.len(), "{name}: note count {notes:#?}");
    let errs: Vec<(String, usize, String, String)> = run.item_errors.iter().map(|e| (e.name.clone(), e.index, e.typ.clone(), e.kind.clone())).collect();
    let want_errs: Vec<(String, usize, String, String)> = gold["item_errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["name"].as_str().unwrap().into(), e["index"].as_u64().unwrap() as usize, e["type"].as_str().unwrap().into(), e["kind"].as_str().unwrap().into()))
        .collect();
    assert_eq!(errs, want_errs, "{name}: items left out");
    assert_eq!(run.gauge.as_deref(), gold["gauge"].as_str(), "{name}: gauge");
    assert_eq!(run.material, gold["material"].as_str().unwrap(), "{name}: material");
    let pieces: Vec<&str> = run.blanks.iter().map(|b| b.name.as_str()).collect();
    let want_pieces: Vec<&str> = gold["pieces"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(pieces, want_pieces, "{name}: pieces");
    let routed: Vec<(String, f64)> = run.coil_line.iter().map(|b| (b.name.clone(), almostcam_engine::run::piece_length(b, &std).unwrap())).collect();
    let want_routed: Vec<(String, f64)> = gold.get("coil_line").and_then(Value::as_array).into_iter().flatten().map(|r| (r[0].as_str().unwrap().to_string(), r[1].as_f64().unwrap())).collect();
    assert_eq!(routed, want_routed, "{name}: the coil line's pieces and lengths");
    let want = gold["sheets"].as_array().unwrap();
    assert_eq!(run.sheets.len(), want.len(), "{name}: sheet count");
    for (k, (s, w)) in run.sheets.iter().zip(want).enumerate() {
        let stock = s.stock.as_ref().map(|(m, g)| Value::from(vec![m.clone(), g.clone()])).unwrap_or(Value::Null);
        assert_eq!(stock, w["stock"], "{name} sheet {k}: stock");
        assert!(close(s.separation_x, w["separation_x"].as_f64().unwrap()), "{name} sheet {k}: separation {} vs {}", s.separation_x, w["separation_x"]);
        let seps: Vec<f64> = w["coil_edge_seps"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(s.coil_edge_seps.len() == seps.len() && s.coil_edge_seps.iter().zip(&seps).all(|(a, b)| close(*a, *b)), "{name} sheet {k}: slits {:?} vs {seps:?}", s.coil_edge_seps);
        assert_eq!(s.coil_height, w["coil_height"].as_f64(), "{name} sheet {k}: height");
        assert_eq!(s.remnant.as_ref().map(|r| r.id.as_str()), w["remnant"].as_str(), "{name} sheet {k}: remnant");
        assert_eq!(s.stock_mode.as_deref(), w.get("stock_mode").and_then(Value::as_str), "{name} sheet {k}: stock mode");
        assert_eq!(s.stock_width, w.get("stock_width").and_then(Value::as_f64), "{name} sheet {k}: stock width");
        assert_eq!(s.stock_length, w.get("stock_length").and_then(Value::as_f64), "{name} sheet {k}: stock length");
        let wp = w["placements"].as_array().unwrap();
        let got: Vec<&str> = s.placements.iter().map(|p| p.blank.name.as_str()).collect();
        let names: Vec<&str> = wp.iter().map(|p| p[0].as_str().unwrap()).collect();
        assert_eq!(got, names, "{name} sheet {k}: pieces");
        for (p, q) in s.placements.iter().zip(wp) {
            let rot = p.blank.meta.get("rot_deg").and_then(Value::as_f64).unwrap_or(0.0);
            let flip = p.blank.meta.get("flip").and_then(Value::as_f64).unwrap_or(0.0);
            assert!(close(p.x, q[1].as_f64().unwrap()) && close(p.y, q[2].as_f64().unwrap()), "{name} sheet {k} {}: at ({}, {}) vs {q}", p.blank.name, p.x, p.y);
            assert!(close(rot, q[3].as_f64().unwrap()) && close(flip, q[4].as_f64().unwrap()), "{name} sheet {k} {}: turn {rot} flip {flip} vs {q}", p.blank.name);
        }
    }
    assert_eq!(run.report(), gold["report"].as_str().unwrap(), "{name}: nest report");
    if gold.get("programs").is_none() && gold.get("programs_error").is_none() {
        return run.sheets.len(); // a run dumped without its programs
    }
    if gold.get("programs_error").is_some() {
        assert!(job_programs(&job, &std, &run).is_err(), "{name}: the Python engine refused the programs");
        return run.sheets.len();
    }
    let (progs, post_notes) = job_programs(&job, &std, &run).unwrap_or_else(|e| panic!("{name}: programs refused: {e}"));
    let want = gold["programs"].as_array().unwrap();
    assert_eq!(progs.len(), want.len(), "{name}: program count");
    for (k, ((file, text), w)) in progs.iter().zip(want).enumerate() {
        assert_eq!(file, w[0].as_str().unwrap(), "{name}: program {k} file name");
        let wt = w[1].as_str().unwrap();
        for (n, (g, wl)) in text.lines().zip(wt.lines()).enumerate() {
            assert_eq!(g, wl, "{name} {file}, line {}", n + 1);
        }
        assert_eq!(text, wt, "{name} {file}: program text");
    }
    let want_notes: Vec<&str> = gold["post_notes"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(post_notes, want_notes, "{name}: the posts' notes");
    // a job posted as DXF writes no second DXF beside its programs
    let Some(dxfs) = job_sheet_dxfs(&job, &std, &run, &progs).unwrap() else { return run.sheets.len() };
    let want = gold["dxfs"].as_array().unwrap();
    assert_eq!(dxfs.len(), want.len(), "{name}: sheet DXF count");
    for (k, ((file, text), w)) in dxfs.iter().zip(want).enumerate() {
        let wt = w.as_str().unwrap();
        for (n, (g, wl)) in text.lines().zip(wt.lines()).enumerate() {
            assert_eq!(g, wl, "{name} sheet {k} DXF {file}, line {}", n + 1);
        }
        assert_eq!(text, wt, "{name} sheet {k} DXF {file}");
    }
    run.sheets.len()
}

#[test]
fn a_job_of_mixed_stock_nests_one_gauge_and_material_per_sheet() {
    assert_eq!(check_run("run_stock"), 6);
}

#[test]
fn a_job_of_one_stock_nests_as_one_and_names_its_unnamed_items() {
    assert_eq!(check_run("run_single"), 3);
}

#[test]
fn without_skipping_the_first_refused_item_refuses_the_run() {
    assert_eq!(check_run("run_refused"), 0);
}

#[test]
fn when_no_item_can_be_cut_the_run_says_so() {
    assert_eq!(check_run("run_allfail"), 0);
}

#[test]
fn a_piece_wider_than_the_coil_both_ways_stops_the_nest() {
    assert_eq!(check_run("run_toowide"), 0);
}

#[test]
fn a_saved_remnant_is_nested_first_with_the_pieces_of_its_stock() {
    assert_eq!(check_run("run_remnant"), 3);
}

#[test]
fn a_remnant_nothing_fits_on_is_named_and_the_coil_takes_the_job() {
    assert_eq!(check_run("run_remnant_none"), 2);
}

#[test]
fn a_remnant_with_no_width_refuses_the_run() {
    assert_eq!(check_run("run_remnant_bad"), 0);
}

#[test]
fn a_hand_layout_places_every_piece_turned_and_mirrored_as_laid() {
    assert_eq!(check_run("run_manual1"), 2);
}

#[test]
fn a_hand_layout_under_true_shape_nesting_checks_the_outlines() {
    assert_eq!(check_run("run_manual2"), 2);
}

#[test]
fn a_hand_layout_with_two_pieces_too_close_is_refused() {
    assert_eq!(check_run("run_manual3"), 0);
}

#[test]
fn a_hand_layout_with_a_piece_past_the_coil_edge_is_refused() {
    assert_eq!(check_run("run_manual4"), 0);
}

#[test]
fn a_hand_layout_mixing_two_gauges_on_one_sheet_is_refused() {
    assert_eq!(check_run("run_manual5"), 0);
}

#[test]
fn a_hand_layout_missing_a_piece_is_set_aside_and_the_job_nested() {
    assert_eq!(check_run("run_manual6"), 1);
}

#[test]
fn a_hand_layout_over_a_remnant_cuts_sheet_one_from_it() {
    assert_eq!(check_run("run_manual7"), 2);
}

#[test]
fn a_hand_layout_with_a_piece_off_the_remnant_is_refused() {
    assert_eq!(check_run("run_manual8"), 0);
}

#[test]
fn a_job_posted_as_dxf_writes_a_dxf_per_sheet_named_by_its_stock() {
    assert_eq!(check_run("run_dxf"), 2);
}

#[test]
fn the_job_feed_runs_every_sheet_and_the_sheet_dxfs_mark_their_pieces() {
    assert_eq!(check_run("run_feed"), 2);
}

#[test]
fn an_unknown_post_refuses_the_programs() {
    assert_eq!(check_run("run_badpost"), 1);
}

#[test]
fn round_pipe_and_gored_elbows_run_and_post_like_the_python_engine() {
    assert_eq!(check_run("run_round"), 3);
}

#[test]
fn flat_ovals_and_a_square_to_round_run_and_post_like_the_python_engine() {
    assert_eq!(check_run("run_oval"), 2);
}

#[test]
fn collars_caps_reducers_tees_and_shoe_taps_run_and_post_like_the_python_engine() {
    assert_eq!(check_run("run_round2"), 1);
}

#[test]
fn a_job_on_its_spec_settles_each_auto_field_before_it_nests_by_stock() {
    assert_eq!(check_run("run_specs"), 5);
}

/// Numbers to 1e-7, everything else exactly.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn the_accessory_counts_and_stick_cut_lists_match_the_python_engine() {
    use almostcam_engine::accessories::{cut_lists, rollup};
    use almostcam_engine::job::{default_item_name, validate_item};
    use almostcam_engine::pipeline::py_str;
    assert_eq!(check_run("accessories"), 12);
    let (job, std, skip, gold) = load("accessories");
    let run = run_job(&job, &std, skip).unwrap();
    let names: Vec<String> = run.blanks.iter().map(|b| b.meta.get("item").and_then(|i| i.get("name")).map(py_str).unwrap_or_default()).collect();
    let mut resolved = Vec::new();
    for (idx, raw) in job.doc["items"].as_array().unwrap().iter().enumerate() {
        let Ok((it, _)) = almostcam_engine::specs::resolve_item(raw.as_object().unwrap(), &std, Some(&job.doc)) else { continue };
        let Ok(it) = validate_item(&it, &std) else { continue };
        let name = it.get("name").map(py_str).unwrap_or_else(|| default_item_name(idx));
        if names.contains(&name) {
            resolved.push(it);
        }
    }
    let got = rollup(&resolved, &std);
    assert!(same(&got, &gold["accessories"]), "accessory counts\n{got}\nvs\n{}", gold["accessories"]);
    let cuts = Value::Array(cut_lists(&job.doc, &run, &std));
    let want = gold["accessory_cuts"].as_array().unwrap();
    for (i, (g, w)) in cuts.as_array().unwrap().iter().zip(want).enumerate() {
        assert!(same(g, w), "cut list {}\n{g}\nvs\n{w}", i + 1);
    }
    assert_eq!(cuts.as_array().unwrap().len(), want.len(), "cut list count");
}

#[test]
fn a_scope_filter_cuts_only_the_items_whose_tags_match() {
    assert_eq!(check_run("run_scope"), 1);
}

#[test]
fn a_scope_filter_no_item_passes_is_refused_by_name() {
    assert_eq!(check_run("run_scope_none"), 0);
    assert_eq!(check_run("run_scope_bad"), 0);
    assert_eq!(check_run("run_scope_list"), 0);
}

#[test]
fn a_recut_nests_only_the_pieces_it_names_with_their_copies() {
    assert_eq!(check_run("run_recut"), 1);
}

#[test]
fn a_recut_that_names_nothing_the_job_makes_is_refused_word_for_word() {
    for k in 1..=7 {
        assert_eq!(check_run(&format!("run_recut_bad{k}")), 0);
    }
}

#[test]
fn a_coil_line_item_is_sheared_to_length_and_never_nested() {
    assert_eq!(check_run("run_coil"), 1);
    assert_eq!(check_run("run_coil_only"), 0);
    assert_eq!(check_run("run_coil_bad"), 0);
}

#[test]
fn a_job_on_a_sheet_machine_nests_each_stock_on_its_own_sheet_size() {
    assert_eq!(check_run("run_machine_sheet"), 8);
    assert_eq!(check_run("run_machine_coil"), 3);
}

#[test]
fn a_coil_line_sheet_is_cut_to_the_nest_rounded_up_with_its_trim() {
    assert_eq!(check_run("run_machine_line"), 2);
}

#[test]
fn a_remnant_on_a_sheet_machine_is_a_sheet_of_its_own_size() {
    assert_eq!(check_run("run_machine_remnant"), 2);
    assert_eq!(check_run("run_machine_remnant_none"), 1);
}

#[test]
fn a_stock_the_machine_does_not_offer_is_refused_word_for_word() {
    assert_eq!(check_run("run_machine_bad"), 0);
}

#[test]
fn the_stand_in_coil_table_writes_the_table_posts_program_byte_for_byte() {
    assert_eq!(check_run("run_post_a"), 2);
    let (job, std, skip, _) = load("run_post_a");
    let run = run_job(&job, &std, skip).unwrap();
    let (on_machine, _) = job_programs(&job, &std, &run).unwrap();
    let mut doc = job.doc.clone();
    doc.remove("machine");
    let plain = almostcam_engine::Job::from_value(&Value::Object(doc)).unwrap();
    let run = run_job(&plain, &std, skip).unwrap();
    let (table, _) = job_programs(&plain, &std, &run).unwrap();
    assert_eq!(on_machine, table);
}

#[test]
fn a_sheet_machine_writes_its_own_words_leads_kerf_codes_and_speeds() {
    assert_eq!(check_run("run_post_b"), 3);
}

#[test]
fn a_machine_in_millimetres_with_moves_and_software_kerf_posts_like_the_python_engine() {
    assert_eq!(check_run("run_post_c"), 1);
}

#[test]
fn a_coil_line_machine_that_never_shears_posts_kerf_right_and_short_leads() {
    assert_eq!(check_run("run_post_d"), 1);
}

#[test]
fn a_dxf_machine_writes_each_sheet_as_dxf_with_its_own_shear_rule() {
    assert_eq!(check_run("run_post_dxf"), 1);
    assert_eq!(check_run("run_post_dxf_coil"), 2);
}

#[test]
fn filler_parts_go_into_the_scrap_and_the_holes_without_a_longer_sheet() {
    assert_eq!(check_run("run_fill"), 2);
}

#[test]
fn a_filler_moved_by_hand_stays_where_it_was_put_while_it_fits() {
    assert_eq!(check_run("run_fill_pins"), 1);
}

#[test]
fn on_a_sheet_nobody_shears_fillers_use_the_whole_sheet() {
    assert_eq!(check_run("run_fill_sheet"), 1);
}

#[test]
fn an_oversize_piece_is_cut_in_half_with_a_segmenting_seam() {
    assert_eq!(check_run("run_seg_half"), 6);
    assert_eq!(check_run("run_seg_refuse"), 0);
    assert_eq!(check_run("run_seg_bad"), 0);
}

#[test]
fn a_box_too_big_for_the_table_is_segmented_when_segmenting_is_on() {
    assert_eq!(check_run("run_seg_box"), 1);
}

#[test]
fn an_oversize_piece_is_cut_into_full_segments_both_ways() {
    assert_eq!(check_run("run_seg_multi"), 6);
    assert_eq!(check_run("run_seg_auto"), 4);
}

#[test]
fn cut_lines_drawn_by_hand_segment_each_piece_they_name() {
    assert_eq!(check_run("run_seg_manual"), 8);
    assert_eq!(check_run("run_seg_manual_bad"), 0);
    assert_eq!(check_run("run_seg_manual_bad2"), 0);
}

#[test]
fn the_coil_lines_jobs_run_route_and_post_like_the_python_engine() {
    assert_eq!(check_run("run_coil_files"), 1);
    assert_eq!(check_run("run_coil_sheets"), 2);
}
