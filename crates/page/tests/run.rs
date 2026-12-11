//! The ADD A STRAIGHT RUN window's summary line, held to the classic's own (`tests/data/run_summary.json`,
//! `tools/golden/page_run.py`). The classic's arrow is written `->` (the window's font has none).

use almostcam_page::Takeoff;
use almostcam_page::ui::run_summary;
use serde_json::Value;

#[test]
fn the_summary_is_what_the_classic_says_for_every_run() {
    let d: Value = serde_json::from_str(include_str!("data/run_summary.json")).unwrap();
    for (c, want) in d["cases"].as_array().unwrap().iter().zip(d["classic"].as_array().unwrap()) {
        let f = |k: &str| c[k].as_str().unwrap().to_string();
        let got = run_summary(&Takeoff::run_calc(&f("w"), &f("d"), &f("total"), &f("joint")));
        assert_eq!(got, want.as_str().unwrap().replace('\u{2192}', "->"), "{c}");
    }
}
