//! The intermediate values of the round reducing bends, for finding where the port and a
//! Python first part (plan section 26).
//!
//! `cargo test -p almostcam-engine --test trace -- --ignored` writes
//! `trace/rs/<family>.json` in the repository's folder (git-ignored): for every item of
//! the made-up job `tools/golden/jobs/<family>.json`, the steps of
//! `gores2::trace_reducing` (the bend's solve, the chain, every gore's cone, clipped
//! rulings and flat strip, every gore's sampled chords) or the refusal. The Python's side
//! is `tools/golden/dump_python.py ... --trace <file>` (`dump-windows.ps1 -Trace`), and
//! `python3 tools/golden/trace_diff.py <python trace> <rust trace>` names the first value
//! where they part.

use almostcam_engine::patterns::gap2::gores2::trace_reducing;
use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn trace(family: &str, flush: bool) -> Value {
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root().join(format!("tools/golden/jobs/{family}.json"))).unwrap()).unwrap();
    let items = job["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| {
            let name = it.get("name").and_then(Value::as_str).unwrap_or("");
            match trace_reducing(it.as_object().unwrap(), flush) {
                Ok(steps) => json!({"name": name, "steps": steps}),
                Err(e) => json!({"name": name, "error": e}),
            }
        })
        .collect::<Vec<_>>();
    json!({"family": family, "items": items})
}

fn write(family: &str, flush: bool) {
    let dir = root().join("trace").join("rs");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{family}.json"));
    std::fs::write(&path, serde_json::to_string(&trace(family, flush)).unwrap()).unwrap();
    println!("wrote {}", path.display());
}

#[test]
#[ignore = "writes trace/rs/*.json for tools/golden/trace_diff.py"]
fn trace_the_round_reducing_bends() {
    write("g2_offset_reducing_bend", true);
    write("g2_reducing_gore_elbow", false);
}

/// The trace walks the same steps the builder does: OB1's gores are the five the golden
/// cuts, and their strips are the ones the builder lays flat.
#[test]
fn the_trace_follows_the_builder() {
    let t = trace("g2_offset_reducing_bend", true);
    let ob1 = &t["items"][0];
    assert_eq!(ob1["name"], "OB1");
    let steps = ob1["steps"].as_array().unwrap();
    let whats: Vec<&str> = steps.iter().map(|s| s["what"].as_str().unwrap()).collect();
    assert_eq!(whats[..2], ["flush_nodes", "chain"]);
    assert_eq!(whats.iter().filter(|w| **w == "gore_strip").count(), 5);
    assert_eq!(whats.iter().filter(|w| **w == "_decimate").count(), 5);
    let solve = &steps[0];
    let p = solve["P"].as_array().unwrap();
    assert_eq!(p.len(), 6);
    assert_eq!(steps[1]["P"], solve["P"], "the chain stands on the solve's nodes");
}
