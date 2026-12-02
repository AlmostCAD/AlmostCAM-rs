//! The QR symbols against the Python engine's (golden `qr`): every module of each
//! full symbol; a text short enough for a micro symbol is refused.

use almostcam_labels::qr::matrix;
use serde_json::Value;

#[test]
fn qr_symbols_match_the_python_engine() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/qr.json");
    let g: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let mut n = 0;
    for rec in g["qr"].as_array().unwrap() {
        let text = rec["text"].as_str().unwrap();
        if rec["micro"].as_bool().unwrap() {
            assert!(matrix(text).is_err(), "{text:?}: a micro symbol is refused");
            n += 1;
            continue;
        }
        let got: Vec<String> = matrix(text).unwrap().iter().map(|r| r.iter().map(|d| if *d { '1' } else { '0' }).collect()).collect();
        let want: Vec<&str> = rec["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
        assert_eq!(got.len(), want.len(), "{text:?}: size (version {})", rec["version"]);
        for (i, (a, b)) in got.iter().zip(&want).enumerate() {
            assert_eq!(a, b, "{text:?}: row {i} (version {}, mask {})", rec["version"], rec["mask"]);
        }
        n += 1;
    }
    assert_eq!(n, 12);
}
