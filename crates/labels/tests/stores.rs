//! The stores against the Python engine's (golden `stores`): saved jobs, remnants and the
//! page's choices run through the same made-up calls in a scratch folder, the clock
//! stopped and new ids counted. Each call's answer as json.dumps writes it (or its
//! refusal: sentence, kind, status) and every file of the folder after it, byte for byte.

use almostcam_labels::stores::{self, Clock, StoreError};
use serde_json::Value;
use std::path::Path;

fn files(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_stores_match_the_python_engine_call_for_call() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(base.join("tools/golden/jobs/stores.json")).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(base.join("crates/engine/tests/golden/stores.json"))).unwrap()).unwrap();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("stores");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let rs = root.to_string_lossy().to_string();
    // the folder as a JSON answer writes it (a Windows path's `\` doubled); on Windows the Python
    // joins with `\` where the golden (taken on Linux) has `/`: read both with `/`
    let rs_json = serde_json::to_string(&rs).unwrap().trim_matches('"').to_string();
    // (and a deleted job's `moved_to`, os.path.join("_deleted", ...) in the Python)
    // Windows' file names are case-blind: a deleted "bare" job meets the "Bare" one deleted the
    // same second and goes in as "...-2" (as the Python's os.path.exists finds it there): read
    // that second number away on Windows only
    let case_blind = regex::Regex::new(r"(-\d{8}-\d{6})-2(\.job\.json)").unwrap();
    let plat = |t: String| {
        if cfg!(windows) { case_blind.replace_all(&root_with_slashes(&t).replace("\"_deleted\\\\", "\"_deleted/"), "$1$2").into_owned() } else { t }
    };
    let mut n = 0u64;
    let mut clock = Clock::new("2026-11-30T12:34:56Z", "11/30/2026", move || {
        n += 1;
        format!("{n:012x}")
    });
    let ops = job["stores"].as_array().unwrap();
    let want = gold["stores"].as_array().unwrap();
    assert_eq!(ops.len(), want.len());
    let null = Value::Null;
    for (i, (op, w)) in ops.iter().zip(want).enumerate() {
        let at = format!("{i}: {} {}", op["store"], op["op"]);
        let g = |k: &str| op.get(k).unwrap_or(&null);
        let got: Result<Value, StoreError> = match (op["store"].as_str().unwrap(), op["op"].as_str().unwrap()) {
            ("fs", _) => {
                std::fs::write(root.join(g("name").as_str().unwrap()), g("text").as_str().unwrap()).unwrap();
                Ok(Value::Null)
            }
            ("jobs", "save") => stores::save_job(&root, g("name"), g("doc"), g("overwrite").as_bool().unwrap_or(false), &clock, "9.9.9"),
            ("jobs", "open") => stores::open_job(&root, g("name"), g("backup").as_bool().unwrap_or(false)),
            ("jobs", "list") => Ok(stores::list_jobs(&root)),
            ("jobs", "delete") => stores::delete_job(&root, g("name"), &clock),
            ("jobs", "autosave") => stores::autosave(&root, op.get("doc"), &clock, "9.9.9"),
            ("jobs", "read_autosave") => Ok(stores::read_autosave(&root)),
            ("remnants", "save") => stores::save_remnant(&root, g("rec"), &mut clock),
            ("remnants", "delete") => stores::delete_remnant(&root, g("id")),
            ("remnants", "list") => Ok(stores::remnant_listing(&root)),
            ("remnants", "import") => stores::import_remnants(&root, g("rows"), &mut clock),
            ("remnants", "mark_used") => stores::mark_remnant_used(&root, g("id").as_str().unwrap(), g("job").as_str().unwrap(), &clock).map(|v| v.unwrap_or(Value::Null)),
            ("remnants", "find") => Ok(stores::find_remnant(&root, g("id").as_str().unwrap()).map_or(Value::Null, Value::Object)),
            ("labels", call) => {
                let lroot = root.join("label_templates");
                std::fs::create_dir_all(&lroot).unwrap();
                match call {
                    "list" => Ok(stores::list_templates(&lroot)),
                    "save" => stores::save_template(g("tpl"), &lroot, g("overwrite").as_bool().unwrap_or(true)),
                    _ => stores::delete_template(g("id").as_str().unwrap(), &lroot),
                }
            }
            ("prefs", "set") => stores::save_pref(&root, g("key").as_str().unwrap(), g("value")),
            ("prefs", "import") => stores::import_prefs(&root, g("prefs")),
            ("prefs", "list") => Ok(stores::prefs_listing(&root)),
            o => panic!("{o:?}"),
        };
        match (got, w.get("answer")) {
            (Ok(v), Some(a)) => assert_eq!(plat(almostcam_engine::pyjson::dumps(&v).replace(&rs_json, "<root>")), a.as_str().unwrap(), "{at}: the answer"),
            (Err(e), None) => {
                assert_eq!(plat(e.message.replace(&rs, "<root>")), w["error"].as_str().unwrap(), "{at}: the refusal");
                assert_eq!(e.kind, w["kind"].as_str().unwrap(), "{at}: the kind");
                assert_eq!(u64::from(e.status), w["status"].as_u64().unwrap(), "{at}: the status");
                assert_eq!(e.backup, w.get("backup").and_then(Value::as_bool), "{at}: the backup");
            }
            (got, _) => panic!("{at}: {got:?} vs {w}"),
        }
        let have = files(&root);
        let wf = w["files"].as_object().unwrap();
        let have: Vec<(String, String)> = have.into_iter().map(|(n, t)| (if cfg!(windows) { case_blind.replace_all(&n.replace('\\', "/"), "$1$2").into_owned() } else { n }, t)).collect();
        assert_eq!(have.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), wf.keys().map(String::as_str).collect::<Vec<_>>(), "{at}: the files");
        for (name, text) in &have {
            assert_eq!(plat(text.replace(&rs_json, "<root>").replace(&rs, "<root>")), wf[name].as_str().unwrap(), "{at}: {name}");
        }
    }
}

/// `<root>\\jobs\\x` (a JSON answer) or `<root>\jobs\x` (a message) -> `<root>/jobs/x`: only
/// a path that starts with the store's folder, up to the first space, quote or comma (a
/// text's own `\\u2014` stays as it is).
fn root_with_slashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<root>") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find([' ', '"', '\'', ',']).unwrap_or(tail.len());
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn a_windows_folder_is_read_with_slashes_and_nothing_else_is() {
    assert_eq!(root_with_slashes(r#"{"dir": "<root>\\label_templates", "proj": "Annex — east"}"#), r#"{"dir": "<root>/label_templates", "proj": "Annex — east"}"#);
    assert_eq!(root_with_slashes(r"there is no <root>\jobs\x.json here"), "there is no <root>/jobs/x.json here");
}
