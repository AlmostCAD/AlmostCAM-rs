//! The Code 39 symbols against the Python engine's (golden `code39`).

use almostcam_labels::code39::{RATIO, bars, charset, decode_widths, modules, total_units};
use serde_json::Value;

fn golden() -> Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/code39.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn runs(v: &Value) -> Vec<(bool, f64)> {
    v.as_array().unwrap().iter().map(|r| (r[0].as_bool().unwrap(), r[1].as_f64().unwrap())).collect()
}

#[test]
fn code39_symbols_match_the_python_engine() {
    let g = golden();
    assert_eq!(charset(), g["charset"].as_str().unwrap());
    let mut n = 0;
    for rec in g["code39"].as_array().unwrap() {
        let text = rec["text"].as_str().unwrap();
        if let Some(want) = rec.get("error").and_then(Value::as_str) {
            assert_eq!(modules(text, RATIO).unwrap_err(), want, "{text:?}: refusal");
            n += 1;
            continue;
        }
        assert_eq!(modules(text, RATIO).unwrap(), runs(&rec["modules"]), "{text:?}: modules");
        assert_eq!(modules(text, 2.0).unwrap(), runs(&rec["modules_r2"]), "{text:?}: modules at 2:1");
        assert_eq!(total_units(text, RATIO).unwrap(), rec["total"].as_f64().unwrap(), "{text:?}: units");
        let want: Vec<(f64, f64)> = rec["bars"].as_array().unwrap().iter().map(|b| (b[0].as_f64().unwrap(), b[1].as_f64().unwrap())).collect();
        let got = bars(text, 0.25, 3.5, RATIO, 10.0).unwrap();
        assert_eq!(got.len(), want.len(), "{text:?}: bar count");
        for (a, b) in got.iter().zip(&want) {
            assert!((a.0 - b.0).abs() <= 1e-12 && (a.1 - b.1).abs() <= 1e-12, "{text:?}: bar {a:?} vs {b:?}");
        }
        let widths: Vec<f64> = modules(text, RATIO).unwrap().iter().map(|m| m.1).collect();
        assert_eq!(decode_widths(&widths).unwrap(), rec["decoded"].as_str().unwrap(), "{text:?}: read back");
        n += 1;
    }
    assert_eq!(n, 8);
}
