//! The nest picture against the Python's: what its plotting draws, mark by mark.

use almostcam_engine::Standards;
use almostcam_engine::job::Job;
use almostcam_engine::nest_picture::picture;
use almostcam_engine::run::run_job;
use serde_json::Value;

/// The same: keys in order, words exactly, numbers to 1e-7.
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}: the keys");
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
        (Value::Number(x), Value::Number(y)) => {
            let (p, q) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((p - q).abs() <= 1e-7, "{at}: {x} vs {y}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn the_nest_picture_draws_what_the_python_engine_draws() {
    // three sheets of a made-up job: outlines, dashed bend lines, a plate's square hole
    // and a cap's round one, every piece's name at its middle, the separation cut and
    // the coil edges, each sheet's title and the job's
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join("tools/golden/jobs/nest_picture.json")).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join("crates/engine/tests/golden/nest_picture.json"))).unwrap()).unwrap();
    let job = Job::from_json(&text).unwrap();
    let std = Standards::neutral();
    let run = run_job(&job, &std, false).map_err(|e| e.message).unwrap();
    let name = job.doc.get("job").and_then(Value::as_str).unwrap_or("0000").to_string();
    let pic = picture(&run.sheets, run.coil_width, Some(&format!("job {name}")));
    same(&pic.to_json(), &gold["nest_picture"], "nest_picture");
    assert_eq!(pic.sheets.len(), 3);
    let svg = pic.to_svg();
    assert_eq!(svg.matches("<polyline").count(), pic.sheets.iter().flat_map(|s| &s.marks).filter(|m| matches!(m, almostcam_engine::nest_picture::Mark::Line { .. })).count());
}
