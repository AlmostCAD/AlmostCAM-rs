//! Machine files against the Python engine: every machine resolved (the stand-ins and a
//! shop's own, `extends` chains), their summaries, the standards a job runs with on its
//! machine and stock, each stock group's numbers, and the refusals word for word.

use almostcam_engine::Standards;
use almostcam_engine::machines::{all_machines, apply_machine, group_std, machine_list, machine_of, stock_word};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * a.abs().max(b.abs()).max(1.0)
}

/// Numbers to 1e-7, everything else exactly.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

fn load(name: &str) -> (Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let job: Value = serde_json::from_str(&std::fs::read_to_string(root.join(format!("../../tools/golden/jobs/{name}.json"))).unwrap()).unwrap();
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(almostcam_golden::path(root.join(format!("tests/golden/{name}.json")))).unwrap()).unwrap();
    (job, gold)
}

#[test]
fn machine_files_resolve_and_lay_their_stock_over_the_standards_like_the_python_engine() {
    let (job, gold) = load("machines");
    let cases = job["machines"].as_array().unwrap();
    let want = gold["machines"].as_array().unwrap();
    assert_eq!(cases.len(), want.len());
    for (k, (case, w)) in cases.iter().zip(want).enumerate() {
        let mut std = Standards::neutral();
        if let Some(over) = job.get("standards") {
            std.merge(over);
        }
        if let Some(ms) = case.get("machines") {
            std.data.as_object_mut().unwrap().insert("machines".into(), ms.clone());
        }
        if let Some(c) = case.get("cam") {
            std.merge(&serde_json::json!({ "cam": c }));
        }
        let got = (|| -> Result<Value, String> {
            let mut rec = serde_json::Map::new();
            let ms = all_machines(&std)?;
            rec.insert("machines".into(), Value::Array(ms.iter().map(|(id, m)| Value::from(vec![Value::String(id.clone()), m.clone()])).collect()));
            rec.insert("list".into(), Value::Array(machine_list(&std)?));
            let jobj = case["job"].as_object().cloned().unwrap_or_default();
            let st = apply_machine(Some(&jobj), &std)?;
            match machine_of(&st) {
                None => {
                    rec.insert("applied".into(), Value::Null);
                }
                Some(m) => {
                    let cam: serde_json::Map<String, Value> =
                        ["coil_width", "sheet_margin", "coil_edge_margin", "part_gap", "max_nest_x", "park_x", "park_y"].iter().map(|k| (k.to_string(), st.cam().get(*k).cloned().unwrap_or(Value::Null))).collect();
                    rec.insert("applied".into(), serde_json::json!({"cam": cam, "stock": m["_stock"], "nums": m["_stock_nums"], "word": stock_word(&st)}));
                    let groups: Vec<Value> = case
                        .get("groups")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|g| group_std(&st, g[0].as_str(), g[1].as_str()).data["_machine"]["_stock_nums"].clone())
                        .collect();
                    rec.insert("groups".into(), Value::Array(groups));
                }
            }
            Ok(Value::Object(rec))
        })();
        match (got, w.get("error")) {
            (Err(e), Some(we)) => assert_eq!(e, we.as_str().unwrap(), "case {k}: the refusal"),
            (Err(e), None) => panic!("case {k}: Rust refused: {e}"),
            (Ok(g), Some(we)) => panic!("case {k}: the Python engine refused ({we}); Rust gave {g}"),
            (Ok(g), None) => {
                for key in ["machines", "list", "applied", "groups"] {
                    let (a, b) = (g.get(key).unwrap_or(&Value::Null), w.get(key).unwrap_or(&Value::Null));
                    assert!(same(a, b), "case {k} {key}:\n{a:#}\nvs\n{b:#}");
                }
            }
        }
    }
}
