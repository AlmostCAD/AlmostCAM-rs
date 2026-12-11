//! The hover words of the item editor's rows are the classic's own (`tests/data/prop_tips.json`,
//! `tools/golden/page_tips.py`), but for the two plain changes the page makes on purpose: the
//! curly apostrophe is a plain one (the window's font has none) and the shoe tap's row names no maker.

use almostcam_page::tips::property_tip;
use serde_json::Value;

#[test]
fn every_row_says_what_the_classic_says() {
    let d: Value = serde_json::from_str(include_str!("data/prop_tips.json")).unwrap();
    let rows = d.as_object().unwrap();
    assert!(rows.len() >= 15);
    for (label, want) in rows {
        let want = want.as_str().unwrap().replace('\u{2019}', "'").replace("SMC ", "");
        assert_eq!(property_tip(label), Some(want.as_str()), "{label}");
    }
}
