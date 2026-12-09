//! The SPECIFICATIONS and CONNECTOR & SEAM LIBRARY cards held to what the classic page's own
//! `speclib.js` does on made-up standards (`tools/golden/page_speclib.py` made
//! `data/speclib_words.json`): what each card shows after every step a person takes, the
//! questions it asks, the words it refuses with and the entries a save would write.

use almostcam_page::speclib::{Draft, FKind, FieldView, LibGroup, RowView, Tbl, same};
use serde_json::{Value, json};

fn gold() -> Vec<Value> {
    serde_json::from_str(include_str!("data/speclib_words.json")).unwrap()
}

fn cell(f: &FieldView) -> Value {
    json!({"v": f.shown, "bad": f.bad})
}

fn cells(r: &RowView) -> Vec<Value> {
    r.cells.iter().map(cell).collect()
}

fn pairs(o: &[(String, String)]) -> Value {
    json!(o.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>())
}

/// Every field the cards show now.
fn fields(d: &Draft) -> Vec<FieldView> {
    let s = d.spec_view();
    let l = d.lib_view();
    let mut out: Vec<FieldView> = s.head.clone();
    out.extend(s.sels.clone());
    out.extend(s.rows.iter().flat_map(|r| r.cells.clone()));
    out.extend(s.fstd.iter().map(|r| r.val.clone()));
    out.extend(l.fields.clone());
    out.extend(l.acc.iter().flat_map(|r| r.cells.clone()));
    out
}

/// What the cards show, in the shape the classic harness writes.
fn proj(d: &Draft, msg: Option<String>) -> Value {
    let s = d.spec_view();
    let l = d.lib_view();
    let rows = |t: Tbl| -> Value {
        if d.tbl != t {
            return Value::Null;
        }
        json!(s.rows.iter().map(|r| if t == Tbl::Styles { json!({"cells": cells(r)}) } else { json!({"cells": cells(r), "basis": r.basis}) }).collect::<Vec<_>>())
    };
    json!({
        "specKey": d.spec_key, "libKey": d.lib_key, "libGroup": if d.lib_group == LibGroup::Ends { "ends" } else { "seams" },
        "tbl": match d.tbl { Tbl::Rect => "rect", Tbl::Round => "round", Tbl::Oval => "oval", Tbl::Styles => "styles", Tbl::Fstd => "fstd" },
        "msg": msg,
        "changes": d.changes().iter().map(|c| json!({"grp": c.grp, "key": c.key, "label": c.label, "kind": c.kind})).collect::<Vec<_>>(),
        "dirty": d.dirty_rows(), "invalid": d.invalid(),
        "sp": {
            "opts": pairs(&s.opts), "has": s.has, "flag": s.flag, "isDefault": s.is_default, "defaultText": s.default_text,
            "head": s.head.iter().map(cell).collect::<Vec<_>>(), "sels": s.sels.iter().map(cell).collect::<Vec<_>>(),
            "source": s.source, "note": s.note, "counts": s.counts, "rowAddText": s.row_add_text,
            "rect": rows(Tbl::Rect), "round": rows(Tbl::Round), "oval": rows(Tbl::Oval), "styles": rows(Tbl::Styles),
            "fstd": s.fstd.iter().map(|r| json!({"type": r.ftype, "field": r.field, "val": cell(&r.val)})).collect::<Vec<_>>(),
        },
        "lib": {"opts": pairs(&l.opts), "key": l.key, "has": l.has, "flag": l.flag, "kindText": l.kind_text, "hideText": l.hide_text,
                "acc": l.acc.iter().map(cells).collect::<Vec<_>>()},
    })
}

/// The classic's projection with the tables it computes for every table, not the one shown,
/// cut to the one shown; `null` where the page shows none.
fn classic(v: &Value, tbl: &str) -> Value {
    let mut v = v.clone();
    for t in ["rect", "round", "oval", "styles"] {
        if t != tbl {
            v["sp"][t] = Value::Null;
        }
    }
    if let Some(o) = v["sp"].as_object_mut() {
        for t in ["round", "oval"] {
            if let Some(Value::Array(a)) = o.get_mut(t) {
                for r in a {
                    if let Some(m) = r.as_object_mut() {
                        m.entry("basis").or_insert(json!(""));
                    }
                }
            }
        }
    }
    v
}

fn matches(a: &Value, b: &Value) -> bool {
    same(a, b)
}

#[test]
fn the_cards_do_what_the_classic_does() {
    for g in gold() {
        let name = g["case"]["name"].as_str().unwrap().to_string();
        let data = g["case"]["data"].clone();
        let mut d = Draft::load(&data);
        let mut locked = true;
        let start = &g["classic"]["start"];
        assert!(matches(&proj(&d, None), &classic(start, "rect")), "{name}: at the start\n{}\n{}", proj(&d, None), start);
        for st in g["classic"]["steps"].as_array().unwrap() {
            let op = &st["op"];
            let o = op["op"].as_str().unwrap();
            let mut err: Result<(), String> = Ok(());
            let had_ask_before = d.ask.is_some();
            let _ = had_ask_before;
            match o {
                "unlock" => locked = false,
                "lock" => locked = true,
                "type" => {
                    let id = op["id"].as_str().unwrap();
                    let f = fields(&d).into_iter().find(|f| Draft::fid(&f.path) == id).unwrap_or_else(|| panic!("{name}: no field {id}"));
                    d.edit(&f.path, f.kind, &f.label, op["raw"].as_str().unwrap());
                }
                "blur" => {
                    let id = op["id"].as_str().unwrap();
                    let f = fields(&d).into_iter().find(|f| Draft::fid(&f.path) == id).unwrap();
                    d.blur(&f.path);
                }
                "specPick" => d.pick_spec(op["key"].as_str().unwrap()),
                "specAdd" => err = d.spec_add(locked, false),
                "specClone" => err = d.spec_add(locked, true),
                "specRename" => err = d.spec_rename(locked),
                "specDelete" => err = d.spec_delete(locked),
                "specDefault" => err = d.spec_default(locked),
                "rowAdd" => err = d.row_add(locked),
                "rowDel" => d.row_del(locked, op["i"].as_u64().unwrap() as usize),
                "tbl" => d.tbl = Tbl::ALL.iter().find(|t| t.1 == op["name"].as_str().unwrap()).unwrap().0,
                "libAdd" => err = d.lib_add(locked, false),
                "libClone" => err = d.lib_add(locked, true),
                "libRename" => err = d.lib_rename(locked),
                "libDelete" => err = d.lib_delete(locked),
                "libHide" => err = d.lib_hide(locked),
                "accAdd" => d.acc_add(locked),
                "accDel" => d.acc_del(locked, op["i"].as_u64().unwrap() as usize),
                "group" => d.lib_group_pick(LibGroup::ALL.iter().find(|t| t.1 == op["name"].as_str().unwrap()).unwrap().0),
                "libPick" => d.lib_pick(op["key"].as_str().unwrap()),
                "fstdType" | "fstdField" | "fstdDel" => {
                    let r = d.spec_view().fstd[op["i"].as_u64().unwrap() as usize].clone();
                    match o {
                        "fstdType" => d.fstd_type(&r.ftype, &r.field, op["to"].as_str().unwrap()),
                        "fstdField" => d.fstd_field(&r.ftype, &r.field, op["to"].as_str().unwrap()),
                        _ => d.fstd_del(locked, &r.ftype, &r.field),
                    }
                }
                "answer" => err = d.answer(op["id"].as_str().unwrap(), op["text"].as_str().unwrap()),
                "reset" => d.reset(),
                "undoReset" => d.undo_reset(),
                x => panic!("op {x}"),
            }
            if o != "answer" {
                let want = &st["ask"];
                match (&d.ask, want.is_null()) {
                    (None, true) => {}
                    (Some(a), false) => {
                        assert_eq!(a.title, want["title"].as_str().unwrap(), "{name}: {o} title");
                        assert_eq!(json!(a.body), want["body"], "{name}: {o} body");
                        assert_eq!(a.input.as_ref().map(|i| json!({"label": i.0, "value": i.1})).unwrap_or(Value::Null), want["input"], "{name}: {o} input");
                        assert_eq!(json!(a.buttons.iter().map(|b| json!([b.0, b.1])).collect::<Vec<_>>()), want["buttons"], "{name}: {o} buttons");
                    }
                    (a, w) => panic!("{name}: {o}: asked {} but the classic {}", a.is_some(), if w { "did not" } else { "did" }),
                }
            }
            let tbl = proj(&d, None)["tbl"].as_str().unwrap().to_string();
            let mut mine = proj(&d, err.err());
            if o == "answer" {
                assert!(d.ask.is_none());
            }
            // the classic clears the message before each step
            let mut want = classic(&st["after"], &tbl);
            if mine["msg"].is_null() {
                want["msg"] = Value::Null;
            }
            mine["tbl"] = json!(tbl);
            assert!(matches(&mine, &want), "{name}: after {op}\nmine   {mine}\nclassic {want}");
        }
        let mut file = data.clone();
        let words = d.merge(&mut file);
        assert_eq!(json!(words), g["classic"]["merged"]["words"], "{name}: what a save says");
        assert!(matches(&file, &g["classic"]["merged"]["data"]), "{name}: what a save writes");
    }
}

#[test]
fn a_typed_value_that_is_not_a_number_stays_typed_and_blocks_the_save() {
    let data = gold()[0]["case"]["data"].clone();
    let mut d = Draft::load(&data);
    let f = d.spec_view().head[1].clone();
    assert_eq!(f.kind, FKind::Num);
    d.edit(&f.path, f.kind, &f.label, "abc");
    assert_eq!(d.invalid().len(), 1);
    assert!(d.spec_view().head[1].bad);
    d.edit(&f.path, f.kind, &f.label, "3/4");
    d.blur(&f.path);
    assert!(d.invalid().is_empty());
    assert!(!d.changes().is_empty());
}
