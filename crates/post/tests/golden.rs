//! The table's post against the Python post: the same pieces laid on the same sheets
//! must write the same programs, line for line, and the duplicate-cut cleanup must find
//! (and remove, or only report) the same things.

use almostcam_engine::{Standards, blanks_for_item};
use almostcam_post::{Sheet, TablePost};
use serde_json::Value;

fn check_post(name: &str) -> usize {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("crates/post/tests/{name}.json")))).unwrap()).unwrap();
    let mut std = Standards::neutral();
    if let Some(over) = job.get("standards") {
        std.merge(over);
    }
    let cut: Vec<_> = job["items"].as_array().unwrap().iter().map(|it| blanks_for_item(it.as_object().unwrap(), &std).unwrap().blanks).collect();
    let sheets = job["post"]["sheets"].as_array().unwrap();
    let progs = gold["programs"].as_array().unwrap();
    assert_eq!(sheets.len(), progs.len());
    for (k, (sh, want)) in sheets.iter().zip(progs).enumerate() {
        let pieces = sh["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let (i, b) = (p[0].as_u64().unwrap() as usize, p[1].as_u64().unwrap() as usize);
                cut[i][b].moved(p[2].as_f64().unwrap(), p[3].as_f64().unwrap())
            })
            .collect();
        let seps = sh.get("coil_edge_seps").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_f64().unwrap()).collect()).unwrap_or_default();
        let sheet = Sheet { pieces, separation_x: sh["separation_x"].as_f64().unwrap(), coil_edge_seps: seps, ..Default::default() };
        let post = TablePost::new(&std, None, sh["gauge"].as_str(), sh["material"].as_str()).unwrap();
        let (got, notes) = post.sheet_program_noted(&sheet).unwrap();
        let want = want.as_str().unwrap();
        for (n, (g, w)) in got.lines().zip(want.lines()).enumerate() {
            assert_eq!(g, w, "{name} sheet {k}, line {}", n + 1);
        }
        assert_eq!(got.lines().count(), want.lines().count(), "{name} sheet {k}: line count");
        if let Some(wn) = gold.get("post_notes").and_then(|n| n.get(k)) {
            let wn: Vec<&str> = wn.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(notes, wn, "{name} sheet {k}: the cleanup's notes");
        }
    }
    sheets.len()
}

#[test]
fn sheets_post_the_same_program_as_the_python_post() {
    assert_eq!(check_post("post"), 3);
}

#[test]
fn the_cleanup_reports_shared_edges_and_stacked_pieces_and_drops_repeated_slits() {
    assert_eq!(check_post("post_overkill"), 3);
}

#[test]
fn with_the_cleanup_off_it_only_reports() {
    assert_eq!(check_post("post_overkill_off"), 3);
}
