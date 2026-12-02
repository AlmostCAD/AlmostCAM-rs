//! The job geometry the page draws (`jobrun.job_geometry`) against the Python engine's,
//! on made-up jobs: every number to 1e-7 (they are rounded alike), every word, program
//! and note exactly, every key both ways.

use almostcam_engine::{Job, Standards};
use almostcam_labels::job_geometry::job_geometry;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()).max(1.0)
}

/// Where the two differ first, as a path; `None` when they agree.
fn diff(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (!close(x.as_f64().unwrap(), y.as_f64().unwrap())).then(|| format!("{at}: {a} vs {b}")),
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{at}: {} entries vs {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(k, (p, q))| diff(p, q, &format!("{at}[{k}]")))
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            keys.into_iter().find_map(|k| match (x.get(k), y.get(k)) {
                (Some(p), Some(q)) => diff(p, q, &format!("{at}.{k}")),
                (p, q) => Some(format!("{at}.{k}: {p:?} vs {q:?}")),
            })
        }
        _ => (a != b).then(|| format!("{at}: {a} vs {b}")),
    }
}

fn check(name: &str) -> usize {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/engine/tests/golden/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = raw.get("standards") {
        std.merge(over);
    }
    let skip = raw["geometry"]["skip_failed"].as_bool().unwrap_or(false);
    let mut eng = raw.as_object().unwrap().clone();
    for k in ["standards", "standards_replace", "geometry", "dxf", "nest"] {
        eng.remove(k);
    }
    let job = Job::from_value(&Value::Object(eng)).unwrap();
    let want = &gold["geometry"];
    let got = match job_geometry(&job, &std, skip) {
        Ok(g) => g,
        Err(e) => {
            assert_eq!(Some(e.message.as_str()), want["message"].as_str(), "{name}: the Python engine did not refuse it");
            return 0;
        }
    };
    if let Some(d) = diff(&got, want, name) {
        panic!("{d}");
    }
    got["sheets"].as_array().unwrap().len()
}

#[test]
fn a_coil_jobs_geometry_matches_the_python_engine() {
    assert_eq!(check("geometry_coil"), 2);
}

#[test]
fn a_sheet_machines_geometry_matches_the_python_engine() {
    assert_eq!(check("geometry_machine"), 2);
}

#[test]
fn a_remnant_segment_and_coil_line_geometry_matches_the_python_engine() {
    assert_eq!(check("geometry_line"), 2);
}

#[test]
fn a_coil_sheet_machines_geometry_matches_the_python_engine() {
    assert_eq!(check("geometry_sheetline"), 1);
}
