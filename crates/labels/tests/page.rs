//! The page's own data against the Python engine's UI server (goldens `page_*`): each
//! endpoint's answer on made-up standards, minus what belongs to the running program.

use almostcam_engine::Standards;
use almostcam_labels::page::{PageEnv, blank_answer, dxf_parse, import_table, mesh, notch_preview, options, spec_resolve, split};
use serde_json::Value;

/// The golden's job and its standards (the port's neutral file under the job's own).
fn load(name: &str) -> (Value, Standards, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    for k in job.get("standards_replace").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        std.data[k] = job["standards"].get(k).cloned().unwrap_or(serde_json::json!({}));
    }
    (job, std, gold["page"].clone())
}

/// Two answers the same: every key in the same order, numbers to 1e-9.
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let (kx, ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            assert_eq!(kx, ky, "{at}: the keys");
            for (k, v) in x {
                same(v, &y[k], &format!("{at}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: the length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Number(x), Value::Number(y)) => assert!((x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-9, "{at}: {x} vs {y}"),
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// The options minus what the running program owns (the dump leaves those out).
fn options_of(std: &Standards) -> Value {
    let mut o = options(std, &PageEnv::default());
    for k in ["license", "profile", "version", "can_open_folder", "first_run", "posts"] {
        o.as_object_mut().unwrap().shift_remove(k);
    }
    o
}

#[test]
fn the_pages_options_match_the_python_engine() {
    for name in ["page_options", "page_options_shop"] {
        let (_, std, gold) = load(name);
        same(&options_of(&std), &gold["options"], name);
    }
}

/// Two answers the same as json.dumps writes them: every key in the same order, the same
/// words, a whole number where the Python wrote one, every other number to 1e-7.
fn same_dumped(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}: the keys");
            for (k, v) in x {
                same_dumped(v, &y[k], &format!("{at}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: the length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same_dumped(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (p, q) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            // a whole number where the Python wrote one; the Python keeps a coordinate it
            // was typed as a whole number (a flat blank's corner) as one, which the port
            // writes as 0.0 - the page reads the two the same
            assert!(x.is_f64() == y.is_f64() || (x.is_f64() && p == q && q.fract() == 0.0), "{at}: {x} vs {y} (a whole number or not)");
            assert!((p - q).abs() <= 1e-7, "{at}: {x} vs {y}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// Each request of a page golden against the Python server's answer: the status and the
/// body (as json.dumps wrote it); how many bodies matched byte for byte.
fn check_answers(name: &str, endpoint: &str, ask: impl Fn(&Value, &Standards) -> (u16, Value)) -> (usize, usize) {
    let (job, std, gold) = load(name);
    let reqs = job["page"][endpoint].as_array().unwrap();
    let want = gold[endpoint].as_array().unwrap();
    assert_eq!(reqs.len(), want.len());
    let mut exact = 0;
    for (req, w) in reqs.iter().zip(want) {
        let at = format!("{name}/{}", w["name"].as_str().unwrap());
        let (status, got) = ask(req, &std);
        assert_eq!(status as u64, w["status"].as_u64().unwrap(), "{at}: the status - {got}");
        let text = w["answer"].as_str().unwrap();
        let wv: Value = serde_json::from_str(text).unwrap();
        same_dumped(&got, &wv, &at);
        if almostcam_engine::pyjson::dumps(&got) == text {
            exact += 1;
        }
    }
    (reqs.len(), exact)
}

#[test]
fn the_pages_blank_answers_match_the_python_engine() {
    // every answer as json.dumps writes it but one: a flat blank's corner the Python keeps
    // as the whole number it was typed (0 for 0.0)
    let (n, exact) = check_answers("page_blank", "blank", blank_answer);
    assert_eq!((n, exact), (23, 22));
    // the spec engine's report and its tie-rod holes
    assert_eq!(check_answers("page_blank_spec", "blank", blank_answer), (5, 5));
}

fn set_path(o: &mut Value, path: &[Value], v: &Value) {
    let mut cur = o;
    for k in &path[..path.len() - 1] {
        cur = match k {
            Value::String(s) => cur.as_object_mut().unwrap().entry(s.clone()).or_insert_with(|| serde_json::json!({})),
            k => &mut cur[k.as_u64().unwrap() as usize],
        };
    }
    match &path[path.len() - 1] {
        Value::String(s) => {
            cur.as_object_mut().unwrap().insert(s.clone(), v.clone());
        }
        k => cur[k.as_u64().unwrap() as usize] = v.clone(),
    }
}

fn drop_path(o: &mut Value, path: &[Value]) {
    let mut cur = o;
    for k in &path[..path.len() - 1] {
        cur = &mut cur[k.as_str().unwrap()];
    }
    cur.as_object_mut().unwrap().shift_remove(path[path.len() - 1].as_str().unwrap());
}

/// SAVE & LOCK against the Python server: each case's standards file in use (the port's
/// neutral file, the case's `current_set` laid over it) in a scratch folder, the request
/// (that file with `set` / `drop`, or `body`), the answer as json.dumps wrote it, and on a
/// save the file written byte for byte and the old one kept as `.bak`.
#[test]
fn the_standards_save_checks_match_the_python_engine_word_for_word() {
    let (job, _, gold) = load("page_standards_save");
    let cases = job["page"]["standards_save"].as_array().unwrap();
    let want = gold["standards_save"].as_array().unwrap();
    assert_eq!(cases.len(), want.len());
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("standards-save");
    let base: Value = serde_json::from_str(almostcam_engine::standards::NEUTRAL).unwrap();
    let mut saved = 0;
    for (case, w) in cases.iter().zip(want) {
        let at = case["name"].as_str().unwrap();
        let mut cur = base.clone();
        for sv in case.get("current_set").and_then(Value::as_array).into_iter().flatten() {
            set_path(&mut cur, sv[0].as_array().unwrap(), &sv[1]);
        }
        let body = match case.get("body") {
            Some(b) => b.clone(),
            None => {
                let mut b = base.clone();
                for sv in case.get("set").and_then(Value::as_array).into_iter().flatten() {
                    set_path(&mut b, sv[0].as_array().unwrap(), &sv[1]);
                }
                for p in case.get("drop").and_then(Value::as_array).into_iter().flatten() {
                    drop_path(&mut b, p.as_array().unwrap());
                }
                b
            }
        };
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sp = dir.join("standards.json");
        let cur_text = almostcam_engine::pyjson::dumps_indent(&cur, 2);
        std::fs::write(&sp, &cur_text).unwrap();
        let (status, answer) = almostcam_labels::standards_save::save_answer(&body, &sp);
        assert_eq!(almostcam_engine::pyjson::dumps(&answer), w["answer"].as_str().unwrap(), "{at}: the answer");
        assert_eq!(status as u64, w["status"].as_u64().unwrap(), "{at}: the status");
        let written = std::fs::read_to_string(&sp).unwrap();
        let mut bak = sp.clone().into_os_string();
        bak.push(".bak");
        if status == 200 {
            assert_eq!(written, w["written"].as_str().unwrap(), "{at}: the file written");
            assert_eq!(std::fs::read_to_string(&bak).unwrap(), cur_text, "{at}: the old file kept");
            saved += 1;
        } else {
            assert_eq!(written, cur_text, "{at}: nothing written");
            assert!(!std::path::Path::new(&bak).exists(), "{at}: no .bak");
        }
    }
    assert_eq!(saved, 3);
}

#[test]
fn the_fittings_catalogue_matches_the_python_engine_byte_for_byte() {
    let (_, _, gold) = load("page_fittings");
    let mut got = almostcam_labels::page::fittings(&PageEnv::default());
    got.as_object_mut().unwrap().shift_remove("version");
    assert_eq!(gold["fittings"]["status"], 200);
    let want = gold["fittings"]["answer"].as_str().unwrap();
    let text = almostcam_engine::pyjson::dumps(&got);
    if text != want {
        same_dumped(&got, &serde_json::from_str(want).unwrap(), "fittings");
    }
    assert_eq!(text, want);
}

#[test]
fn the_spec_resolve_answers_match_the_python_engine_byte_for_byte() {
    assert_eq!(check_answers("page_spec_resolve", "spec_resolve", spec_resolve), (12, 12));
}

#[test]
fn the_corner_designer_previews_match_the_python_engine() {
    // every connector of the port's standards, other seams, drawn corners, refusals;
    // points to 1e-7 (the design readings' angles are worked out the same way)
    let (n, exact) = check_answers("page_notch_preview", "notch_preview", notch_preview);
    assert_eq!((n, exact), (42, 42));
}

#[test]
fn the_split_proposals_match_the_python_engine_byte_for_byte() {
    // splits of one face and of both, the fields the panels carry, items not split,
    // the server's plain errors (500) and the refusals
    assert_eq!(check_answers("page_split", "split", split), (18, 18));
}

#[test]
fn the_table_imports_match_the_python_engine_byte_for_byte() {
    // pasted tab / semicolon tables, JSON rows, .xlsx workbooks, the units, the
    // person's own column roles, every row's item, status, message and decisions, and
    // the refusals of a source that cannot be read
    assert_eq!(check_answers("page_import_table", "import_table", import_table), (37, 37));
}

#[test]
fn the_first_run_matches_the_python_engine_byte_for_byte() {
    use almostcam_labels::first_run::{checklist_markdown, first_run_payload, marker_path, post_first_run};
    let (job, std, gold) = load("page_first_run");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("first-run");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ops = job["page"]["first_run"].as_array().unwrap();
    let want = gold["first_run"].as_array().unwrap();
    assert_eq!(ops.len(), want.len());
    for (k, (op, w)) in ops.iter().zip(want).enumerate() {
        let at = format!("first_run[{k}] {}", op["op"]);
        let neutral = op["neutral"].as_bool().unwrap_or(false);
        match op["op"].as_str().unwrap() {
            "checklist" => assert_eq!(checklist_markdown(&std.data), w["text"].as_str().unwrap(), "{at}"),
            "payload" => assert_eq!(almostcam_engine::pyjson::dumps(&first_run_payload(&std.data, &dir, neutral)), w["answer"].as_str().unwrap(), "{at}"),
            "write" => std::fs::write(marker_path(&dir), op["text"].as_str().unwrap()).unwrap(),
            _ => {
                let (status, answer) = post_first_run(&op["body"], &std.data, &dir, neutral, "2026-11-30T12:34:56+00:00");
                assert_eq!(status as u64, w["status"].as_u64().unwrap(), "{at}");
                assert_eq!(almostcam_engine::pyjson::dumps(&answer), w["answer"].as_str().unwrap(), "{at}");
            }
        }
        assert_eq!(std::fs::read_to_string(marker_path(&dir)).ok().as_deref(), w["marker"].as_str(), "{at}: the marker file");
    }
}

#[test]
fn the_diagnostics_rules_match_the_python_engine() {
    use almostcam_labels::diagnostics::{LOG_FILE, check_member, log_files, strip_license};
    let (job, _std, gold) = load("page_diagnostics");
    let (dg, want) = (&job["page"]["diagnostics"], &gold["diagnostics"]);
    assert_eq!(almostcam_engine::pyjson::dumps(&strip_license(&dg["options"])), want["options"].as_str().unwrap());
    for (c, w) in dg["checks"].as_array().unwrap().iter().zip(want["checks"].as_array().unwrap()) {
        let said = check_member(c[0].as_str().unwrap(), c[1].as_str().unwrap().as_bytes()).err().unwrap_or_default();
        assert_eq!(said, w.as_str().unwrap(), "{c}");
    }
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("diag-logs");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in dg["logs"].as_array().unwrap() {
        std::fs::write(dir.join(f.as_str().unwrap().replace("{log}", LOG_FILE)), "x").unwrap();
    }
    let got: Vec<String> = log_files(&dir).iter().map(|f| f.replace(LOG_FILE, "{log}")).collect();
    assert_eq!(serde_json::json!(got), want["logs"]);
}

#[test]
fn the_diagnostics_package_holds_the_parts_and_no_key() {
    use almostcam_labels::diagnostics::{LOG_FILE, build, versions_info};
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("diag-build");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("logs")).unwrap();
    std::fs::write(dir.join("logs").join(LOG_FILE), "made-up log line\n").unwrap();
    std::fs::write(dir.join("logs").join(format!("{LOG_FILE}.1")), "older line\n").unwrap();
    let sp = dir.join("standards.json");
    std::fs::write(&sp, almostcam_engine::standards::NEUTRAL).unwrap();
    let options = serde_json::json!({"version": "0.1.0", "license": {"state": "unrestricted"}, "specs": []});
    let versions = versions_info("0.1.0", "2026-11-30T12:34:56Z", Some(("neutral", true)));
    let out = dir.join("out");
    let p = build(&out, &options, &sp, Some(&dir.join("logs")), "20261130-123456", &versions).unwrap();
    assert_eq!(p.file_name().unwrap(), "almostcam-diagnostics-20261130-123456.zip");
    let parts = almostcam_labels::xlsx::zip_members(&std::fs::read(&p).unwrap()).unwrap();
    let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
    let logs = [format!("logs/{LOG_FILE}"), format!("logs/{LOG_FILE}.1")];
    assert_eq!(names, [logs[0].as_str(), logs[1].as_str(), "versions.json", "platform.json", "standards/standards.json", "options.json", "README.txt"]);
    assert_eq!(parts[4].1, almostcam_engine::standards::NEUTRAL.as_bytes());
    assert_eq!(String::from_utf8_lossy(&parts[5].1), "{\n \"version\": \"0.1.0\",\n \"specs\": []\n}");
    // a second package beside the first is numbered; a key in the log refuses the package
    let p2 = build(&out, &options, &sp, Some(&dir.join("logs")), "20261130-123456", &versions).unwrap();
    assert_eq!(p2.file_name().unwrap(), "almostcam-diagnostics-20261130-123456-2.zip");
    std::fs::write(dir.join("logs").join(LOG_FILE), "-----BEGIN PRIVATE KEY-----\n").unwrap();
    let said = build(&out, &options, &sp, Some(&dir.join("logs")), "20261130-123457", &versions).unwrap_err();
    assert_eq!(said, format!("diagnostics refuses to include logs/{LOG_FILE}: it holds a key"));
    assert!(!out.join("almostcam-diagnostics-20261130-123457.zip").exists());
}

#[test]
fn dxf_files_are_read_into_parts_as_the_python_engine_reads_them() {
    // R12 and 2000+ files of every entity the reader takes (lines, arcs, circles,
    // polylines with bulges, splines, ellipses, blocks one level deep), units from the
    // file or chosen, mark layers set aside or layers picked, the drawing's refusals,
    // files that are not ASCII DXF and requests that cannot be read
    assert_eq!(check_answers("page_dxf_parse", "dxf_parse", dxf_parse), (58, 58));
    // the shop's own tolerances (a wider join, a coarser flatten given as text) and a
    // flatten tolerance that is not a positive number
    assert_eq!(check_answers("page_dxf_parse_tol", "dxf_parse", dxf_parse), (2, 2));
    assert_eq!(check_answers("page_dxf_parse_badtol", "dxf_parse", dxf_parse), (3, 3));
}

/// Two meshes the same: every key in the same order, the same words, whole numbers where
/// the Python wrote them, every float to 1e-7 (the golden holds them to 8 places).
fn same_mesh(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}: the keys");
            for (k, v) in x {
                same_mesh(v, &y[k], &format!("{at}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: the length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same_mesh(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            assert_eq!(x.is_f64(), y.is_f64(), "{at}: {x} vs {y} (a whole number or not)");
            let (p, q) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((p - q).abs() <= 1e-7, "{at}: {x} vs {y}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// Each made-up item's mesh against the Python server's: the status and the body.
fn check_meshes(name: &str) -> usize {
    let (job, std, gold) = load(name);
    let reqs = job["page"]["mesh"].as_array().unwrap();
    let want = gold["mesh"].as_array().unwrap();
    assert_eq!(reqs.len(), want.len());
    for (req, w) in reqs.iter().zip(want) {
        let at = format!("{name}/{}", w["name"].as_str().unwrap());
        let (status, got) = mesh(req, &std);
        assert_eq!(status as u64, w["status"].as_u64().unwrap(), "{at}: the status - {got}");
        let want: Value = serde_json::from_str(w["answer"].as_str().unwrap()).unwrap();
        same_mesh(&got, &want, &at);
    }
    reqs.len()
}

#[test]
fn the_first_batch_meshes_match_the_python_engine() {
    // every first-batch family with a solid, its construction branches (scoop, straight
    // collar, U boot, square throat, bullhead, standing seams, the shoe on a round main),
    // a builder that fails (a sized box with the reason) and the front door's refusals
    assert_eq!(check_meshes("page_mesh"), 56);
}

#[test]
fn the_second_batch_branch_meshes_match_the_python_engine() {
    // multi taps on round and rect mains, tangential saddles, oval crosses and shoes,
    // oval branches, caps and plates with holes, access panels, helix outlets (four
    // made-up items each, the Python's refusals answered 500 in its words)
    assert_eq!(check_meshes("page_mesh_branches"), 44);
}

#[test]
fn the_second_batch_breeches_cone_and_gore_meshes_match_the_python_engine() {
    // round and oval breeches and three-ways (legs, trunk straight, gusset web), reducer
    // taps and conical tees (cone main, round / mitred / shoe branches), reducing and
    // offset gores (cone, loft and prism gores) and the offset ruled transitions
    assert_eq!(check_meshes("page_mesh_breeches"), 8);
    assert_eq!(check_meshes("page_mesh_cones"), 8);
    assert_eq!(check_meshes("page_mesh_gores"), 14);
}

#[test]
fn the_second_batch_rect_transition_and_box_meshes_match_the_python_engine() {
    // angled, twisted, extended, two-way and double offsets (mitred and radius), plenum,
    // grille (flat and sloped), filter, slotted and skip boxes with their collars
    assert_eq!(check_meshes("page_mesh_rect"), 40);
}

#[test]
fn the_second_batch_hood_meshes_match_the_python_engine() {
    // pyramid and canopy hoods, weather skirts, cowls and twin-roof hoods, refusals included
    assert_eq!(check_meshes("page_mesh_hoods"), 20);
}

#[test]
fn the_second_batch_misc_meshes_match_the_python_engine() {
    // access doors, caps and tap plates, dampers, splitters, rising branches and trays
    assert_eq!(check_meshes("page_mesh_misc"), 32);
}

#[test]
fn the_second_batch_cheek_meshes_match_the_python_engine() {
    // Y, three-way and pants branches, reducing elbows (radius and square), radius and
    // offset tees, the four cheek elbows and radius transitions, drawn at design size
    assert_eq!(check_meshes("page_mesh_cheek"), 66);
}

#[test]
fn the_second_batch_round_special_and_angled_square_to_round_meshes_match_the_python_engine() {
    // elliptical reducers, split cones, oval dampers (either shaft axis) and the four
    // angled square-to-rounds with and without their collar, refusals included
    assert_eq!(check_meshes("page_mesh_round"), 45);
}

#[test]
fn the_page_starts_from_the_python_engines_licence_block() {
    // the options carry the "off in this build" state: every key in the Python's order,
    // every value but the two help texts as it writes them (those name no source file
    // or switch here), and the help says no check is made
    let (_, std, gold) = load("page_license");
    let got = options(&std, &PageEnv::default())["license"].clone();
    let keys: Vec<&str> = got.as_object().unwrap().keys().map(String::as_str).collect();
    let want: Vec<&str> = gold["license"]["keys"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect();
    assert_eq!(keys, want);
    for (k, v) in gold["license"]["values"].as_object().unwrap() {
        assert_eq!(&got[k], v, "license.{k}");
    }
    assert!(got["help"].as_str().unwrap().starts_with("Licensing is switched off in this build"));
}
