//! The coil line's own files: the cut-to-length list for a decoil and shear line.
//!
//! Two things go to the line: the pieces of an item routed there (`"route": "coil_line"`,
//! each a sheet sheared to length straight off the coil - the fold notches and seam
//! corners are done at the bench) and, on a machine whose stock is "coil_sheet", one sheet
//! per program blanked to the nest's length.
//!
//! Files: `<job>-coil.csv` (one row per length, grouped, with qty; the UTF-8 BOM),
//! `<job>-coil.txt` (the line's job file, one record per line), and one SHEET LENGTH
//! label per sheet sheared (`<job>-coil-labels.pdf` / `.zpl`, the piece-label stock).

use crate::pdf::{Obj, PAGE_H, PAGE_W, Pdf, py_float};
use crate::records::{Record, py_json_str};
use crate::zpl::zpl_field;
use almostcam_engine::job::{Job, fmt_g};
use almostcam_engine::pipeline::py_str;
use almostcam_engine::run::{JobRun, line_cfg, piece_length};
use almostcam_engine::scopes::{SCOPE_FIELDS, nat, scope_line, scope_of};
use almostcam_engine::standards::{Standards, as_f64, truthy};
use serde_json::{Map, Value};

pub const FORMAT_VERSION: u32 = 1;

/// The scope columns the list carries.
pub const SCOPE_COLS: [&str; 4] = ["drawing", "floor", "system", "change_order"];

/// One sheet the line shears.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// "piece" (a routed piece) or "sheet" (a table program's coil-line sheet).
    pub kind: String,
    pub material: String,
    pub gauge: String,
    pub width: f64,
    pub length: f64,
    /// What it is for: the piece, or the program's file name.
    pub reference: String,
    pub item: String,
    pub piece: String,
    pub size: String,
    pub scope: Map<String, Value>,
    pub note: String,
    pub seq: usize,
}

/// Inches in sixteenths with the inch mark: 59.5 -> `59-1/2"`.
pub fn frac(v: f64) -> String {
    format!("{}\"", crate::records::frac(v))
}

fn fnum(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => Some(0.0),
        Some(Value::String(s)) if s.is_empty() => Some(0.0),
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(v) if !truthy(Some(v)) => Some(0.0),
        Some(v) => as_f64(v),
    }
}

fn size_text(it: &Map<String, Value>) -> String {
    let (Some(w), Some(d), Some(l)) = (fnum(it.get("width")), fnum(it.get("depth")), fnum(it.get("length"))) else { return String::new() };
    if w == 0.0 || d == 0.0 {
        return String::new();
    }
    format!("{} x {}{}", fmt_g(w), fmt_g(d), if l != 0.0 { format!(" x {}", fmt_g(l)) } else { String::new() })
}

/// "COILST #1": the piece name, with the item's name in front only when the piece name
/// does not carry it already.
fn piece_ref(item: &str, piece: &str) -> String {
    if item.is_empty() || piece == item || piece.starts_with(&format!("{item} ")) {
        return if piece.is_empty() { item.to_string() } else { piece.to_string() };
    }
    format!("{item} {piece}").trim().to_string()
}

/// A table sheet's tags: each tag's values on the sheet (natural order), joined.
fn sheet_scope(sh: &almostcam_engine::nest::NestSheet) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, _) in SCOPE_FIELDS {
        let mut vals: Vec<String> = Vec::new();
        for pl in &sh.placements {
            let it = pl.blank.meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default();
            let v = scope_of(&it).get(k).map(py_str).unwrap_or_default();
            if !v.is_empty() && !vals.contains(&v) {
                vals.push(v);
            }
        }
        vals.sort_by_key(|v| nat(v));
        out.insert(k.into(), Value::String(vals.join(", ")));
    }
    out
}

/// One row per sheet the line shears, in run order: the routed pieces (item order), then
/// the table's coil-line sheets (program order).
pub fn coil_line_rows(run: &JobRun, programs: &[String], std: &Standards) -> Result<Vec<Row>, String> {
    let std = run.std_or(std);
    let c = line_cfg(std);
    let mut rows = Vec::new();
    for b in &run.coil_line {
        let it = b.meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default();
        let st: Vec<String> = match b.meta.get("stock").and_then(Value::as_array).filter(|a| !a.is_empty()) {
            Some(a) => a.iter().map(py_str).collect(),
            None => vec![it.get("material").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "galvanized".into()), it.get("gauge").map(py_str).unwrap_or_default()],
        };
        let item = it.get("name").map(py_str).unwrap_or_default();
        rows.push(Row {
            kind: "piece".into(),
            material: st[0].clone(),
            gauge: st.get(1).cloned().unwrap_or_default(),
            width: c.coil_width,
            length: piece_length(b, std)?,
            reference: piece_ref(&item, &b.name),
            item,
            piece: b.name.clone(),
            size: size_text(&it),
            scope: scope_of(&it),
            note: "NOTCH + SEAM CORNERS AT THE BENCH".into(),
            seq: 0,
        });
    }
    for (i, sh) in run.sheets.iter().enumerate() {
        if sh.stock_mode.as_deref() != Some("coil_sheet") {
            continue;
        }
        let (m, g) = sh.stock.clone().unwrap_or_else(|| ("galvanized".into(), String::new()));
        let prog = programs.get(i).cloned();
        rows.push(Row {
            kind: "sheet".into(),
            material: m,
            gauge: g,
            width: sh.stock_width.filter(|w| *w != 0.0).unwrap_or(c.coil_width),
            length: sh.stock_length.unwrap_or(0.0),
            reference: prog.clone().unwrap_or_else(|| format!("sheet {}", i + 1)),
            item: String::new(),
            piece: String::new(),
            size: String::new(),
            scope: sheet_scope(sh),
            note: format!("FOR TABLE PROGRAM {}", prog.unwrap_or_else(|| (i + 1).to_string())),
            seq: 0,
        });
    }
    for (i, r) in rows.iter_mut().enumerate() {
        r.seq = i + 1;
    }
    Ok(rows)
}

/// One length the line cuts, with how many and what for.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub length: f64,
    pub qty: usize,
    pub refs: Vec<String>,
    /// Each scope column's values, in first-seen order.
    pub scope: Vec<(String, Vec<String>)>,
}

/// One coil (material, gauge, width) and its cuts, longest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub material: String,
    pub gauge: String,
    pub width: f64,
    pub cuts: Vec<Cut>,
}

fn r4(v: f64) -> f64 {
    almostcam_engine::nest::py_round(v, 4)
}

/// The rows grouped the way the line runs them: one batch per coil in first-seen order;
/// in it one cut per length, longest first.
pub fn batches(rows: &[Row]) -> Vec<Batch> {
    let mut out: Vec<Batch> = Vec::new();
    for r in rows {
        let at = match out.iter().position(|b| b.material == r.material && b.gauge == r.gauge && r4(b.width) == r4(r.width)) {
            Some(i) => i,
            None => {
                out.push(Batch { material: r.material.clone(), gauge: r.gauge.clone(), width: r.width, cuts: Vec::new() });
                out.len() - 1
            }
        };
        let b = &mut out[at];
        let l = r4(r.length);
        let ci = match b.cuts.iter().position(|c| c.length == l) {
            Some(i) => i,
            None => {
                b.cuts.push(Cut { length: l, qty: 0, refs: Vec::new(), scope: SCOPE_COLS.iter().map(|k| (k.to_string(), Vec::new())).collect() });
                b.cuts.len() - 1
            }
        };
        let cut = &mut b.cuts[ci];
        cut.qty += 1;
        cut.refs.push(r.reference.clone());
        for (k, vals) in cut.scope.iter_mut() {
            let s = r.scope.get(k).filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
            for v in s.split(", ") {
                if !v.is_empty() && !vals.iter().any(|x| x == v) {
                    vals.push(v.to_string());
                }
            }
        }
    }
    for b in &mut out {
        b.cuts.sort_by(|a, c| c.length.total_cmp(&a.length));
    }
    out
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// The list as CSV text (each line ended "\n"; the file adds the BOM).
pub fn csv_text(rows: &[Row]) -> String {
    let mut lines = vec![["batch", "material", "gauge", "coil_width_in", "length_in", "length_ftin", "qty", "for"].iter().map(|s| s.to_string()).chain(SCOPE_COLS.iter().map(|s| s.to_string())).collect::<Vec<_>>()];
    for (n, b) in batches(rows).iter().enumerate() {
        for c in &b.cuts {
            let mut row = vec![(n + 1).to_string(), b.material.clone(), b.gauge.clone(), format!("{:.3}", b.width), format!("{:.4}", c.length), frac(c.length), c.qty.to_string(), c.refs.join("; ")];
            row.extend(c.scope.iter().map(|(_, v)| v.join("; ")));
            lines.push(row);
        }
    }
    lines.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",") + "\n").collect()
}

/// The line's job file: COILJOB, JOB, UNITS, then each batch and its cuts.
pub fn job_text(job: &Job, rows: &[Row]) -> String {
    let jn = job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let mut lines = vec![format!("COILJOB {FORMAT_VERSION}"), format!("JOB {jn}"), "UNITS IN".to_string()];
    let mut total = 0;
    for (n, b) in batches(rows).iter().enumerate() {
        lines.push(format!("BATCH {} MATERIAL={} GAUGE={} WIDTH={:.3}", n + 1, b.material.to_uppercase(), b.gauge, b.width));
        for c in &b.cuts {
            lines.push(format!("CUT LENGTH={:.4} QTY={}", c.length, c.qty));
            total += c.qty;
        }
        lines.push("ENDBATCH".into());
    }
    lines.push(format!("END SHEETS={total}"));
    lines.join("\n") + "\n"
}

fn s(v: impl Into<String>) -> Value {
    Value::String(v.into())
}

/// One SHEET LENGTH label per sheet sheared.
pub fn label_records(job: &Job, rows: &[Row], std: &Standards) -> Vec<Record> {
    let company = std.block("company").get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let jn = job.doc.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let proj = job.doc.get("proj").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
    let total = rows.len();
    let keys: Vec<&str> = SCOPE_FIELDS.iter().map(|f| f.0).collect();
    rows.iter()
        .map(|r| {
            let mut qr = vec![
                format!("\"job\":{}", py_json_str(&jn)),
                format!("\"sheet\":{}", r.seq),
                format!("\"len\":{}", py_float(r4(r.length))),
                format!("\"w\":{}", py_float(r.width)),
                format!("\"ga\":{}", py_json_str(&r.gauge)),
                format!("\"mat\":{}", py_json_str(&r.material)),
                format!("\"for\":{}", py_json_str(&r.reference)),
            ];
            for (k, q) in [("drawing", "dwg"), ("change_order", "chg")] {
                if let Some(v) = r.scope.get(k).filter(|v| truthy(Some(v))) {
                    qr.push(format!("\"{q}\":{}", py_json_str(&py_str(v))));
                }
            }
            let mut rec = Record::new();
            rec.insert("num".into(), s(r.seq.to_string()));
            rec.insert("dl".into(), s(jn.clone()));
            rec.insert("proj".into(), s(proj.clone()));
            rec.insert("length".into(), s(frac(r.length)));
            rec.insert("length_in".into(), s(format!("{:.4}", r.length)));
            rec.insert("width".into(), s(frac(r.width)));
            rec.insert("stock".into(), s(format!("{} ga {}", r.gauge, r.material.to_uppercase())));
            rec.insert("for".into(), s(if r.kind == "piece" { format!("FOR {}", r.reference) } else { format!("FOR PROGRAM {}", r.reference) }));
            rec.insert("size".into(), s(r.size.clone()));
            rec.insert("note".into(), s(r.note.clone()));
            rec.insert("scope".into(), s(scope_line(&r.scope, &keys)));
            rec.insert("seq".into(), s(format!("SHEET {} OF {total}", r.seq)));
            rec.insert("company".into(), s(company.clone()));
            rec.insert("qr".into(), s(format!("{{{}}}", qr.join(","))));
            rec
        })
        .collect()
}

fn f(r: &Record, k: &str) -> String {
    crate::zpl::field(r, k)
}

const LBL_W: f64 = crate::label_pdf::LBL_W;
const LBL_H: f64 = crate::label_pdf::LBL_H;
const COLS: usize = 2;
const ROWS: usize = 3;

/// The SHEET LENGTH labels, six to a page, as the document's objects. The foot prints the
/// shop's name, or nothing.
pub fn label_objects(recs: &[Record]) -> Result<Vec<Obj>, String> {
    let mut p = Pdf::default();
    let per = COLS * ROWS;
    let (mx, my) = ((PAGE_W - COLS as f64 * LBL_W) / 2.0, (PAGE_H - ROWS as f64 * LBL_H) / 2.0);
    for (i, r) in recs.iter().enumerate() {
        if i > 0 && i % per == 0 {
            p.end_page();
        }
        let k = i % per;
        let x = mx + (k % COLS) as f64 * LBL_W;
        let y = PAGE_H - my - ((k / COLS) as f64 + 1.0) * LBL_H;
        let pad = 12.0;
        let top = y + LBL_H - pad;
        p.rect(x + 2.0, y + 2.0, LBL_W - 4.0, LBL_H - 4.0, false, 0.8, 0.6);
        p.text(x + pad, top - 14.0, 9.0, "SHEET LENGTH", true, 0.35);
        p.text(x + 160.0, top - 14.0, 10.0, &format!("DL # {}", f(r, "dl")), true, 0.0);
        p.text(x + pad, top - 62.0, 40.0, &f(r, "length"), true, 0.0);
        p.text(x + pad, top - 80.0, 9.0, &format!("{} in  x  {} coil", f(r, "length_in"), f(r, "width")), false, 0.0);
        p.text(x + pad, top - 100.0, 12.0, &f(r, "stock"), true, 0.0);
        p.text(x + pad, top - 120.0, 10.0, &f(r, "for"), true, 0.0);
        if !f(r, "size").is_empty() {
            p.text(x + pad, top - 134.0, 9.0, &f(r, "size"), false, 0.0);
        }
        if !f(r, "note").is_empty() {
            p.text(x + pad, top - 150.0, 8.0, &f(r, "note"), true, 0.0);
        }
        if !f(r, "proj").is_empty() {
            p.text(x + pad, top - 164.0, 8.0, &format!("Proj: {}", f(r, "proj")), false, 0.0);
        }
        if !f(r, "scope").is_empty() {
            p.text(x + pad, top - 176.0, 8.0, &f(r, "scope"), true, 0.0);
        }
        p.text(x + pad, y + pad, 9.0, &f(r, "seq"), false, 0.3);
        p.text(x + pad + 90.0, y + pad, 7.0, &f(r, "company"), false, 0.45);
        p.qr(&f(r, "qr"), x + LBL_W - 58.0, y + 10.0, 48.0)?;
    }
    Ok(p.objects())
}

/// The SHEET LENGTH labels as PDF bytes.
pub fn write_label_pdf(recs: &[Record]) -> Result<Vec<u8>, String> {
    Ok(crate::pdf::assemble(&label_objects(recs)?))
}

/// The SHEET LENGTH labels in the label printer's language.
pub fn write_label_zpl(recs: &[Record]) -> String {
    let mut blocks = Vec::new();
    for r in recs {
        let mut z: Vec<String> = vec![
            "^XA".into(),
            "^PW812".into(),
            "^LL676".into(),
            "^CI28".into(),
            "^FO30,24^A0N,26,26^FDSHEET LENGTH^FS".into(),
            format!("^FO480,24^A0N,30,30{}^FS", zpl_field(&format!("DL # {}", f(r, "dl")))),
            format!("^FO30,80^A0N,120,120{}^FS", zpl_field(&f(r, "length"))),
            format!("^FO30,214^A0N,26,26{}^FS", zpl_field(&format!("{} in x {} coil", f(r, "length_in"), f(r, "width")))),
            format!("^FO30,256^A0N,36,36{}^FS", zpl_field(&f(r, "stock"))),
            format!("^FO30,306^A0N,30,30{}^FS", zpl_field(&f(r, "for"))),
        ];
        if !f(r, "size").is_empty() {
            z.push(format!("^FO30,346^A0N,26,26{}^FS", zpl_field(&f(r, "size"))));
        }
        if !f(r, "note").is_empty() {
            z.push(format!("^FO30,386^A0N,24,24{}^FS", zpl_field(&f(r, "note"))));
        }
        if !f(r, "scope").is_empty() {
            z.push(format!("^FO30,424^A0N,24,24{}^FS", zpl_field(&f(r, "scope"))));
        }
        z.push(format!("^FO30,616^A0N,26,26{}^FS", zpl_field(&format!("{}   {}", f(r, "seq"), f(r, "company")))));
        z.push(format!("^FO600,420^BQN,2,4{}^FS", zpl_field(&format!("LA,{}", f(r, "qr")))));
        z.push("^XZ".into());
        blocks.push(z.join("\n"));
    }
    blocks.join("\n") + "\n"
}

/// The list in short: sheets, batches with their cuts, the total length.
pub fn summary(rows: &[Row]) -> Value {
    let bs: Vec<Value> = batches(rows)
        .iter()
        .map(|b| {
            serde_json::json!({"material": b.material, "gauge": b.gauge, "width": b.width,
                "cuts": b.cuts.iter().map(|c| serde_json::json!({"length": c.length, "qty": c.qty, "text": frac(c.length), "refs": c.refs})).collect::<Vec<_>>()})
        })
        .collect();
    let total: f64 = rows.iter().map(|r| r.length).sum();
    serde_json::json!({"sheets": rows.len(), "batches": bs, "total_length_in": almostcam_engine::nest::py_round(total, 3)})
}

/// The coil line's files for a run, when anything goes to the line: (file name, bytes)
/// for `<stem>-coil.csv` (BOM), `<stem>-coil.txt`, and the labels' PDF and printer file.
pub fn files(job: &Job, run: &JobRun, programs: &[String], std: &Standards, stem: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    if run.coil_line.is_empty() && !run.sheets.iter().any(|s| s.stock_mode.as_deref() == Some("coil_sheet")) {
        return Ok(Vec::new());
    }
    let rows = coil_line_rows(run, programs, std)?;
    let mut out = vec![(format!("{stem}-coil.csv"), crate::reports::csv_file(&csv_text(&rows))), (format!("{stem}-coil.txt"), job_text(job, &rows).into_bytes())];
    let recs = label_records(job, &rows, run.std_or(std));
    if !recs.is_empty() {
        out.push((format!("{stem}-coil-labels.pdf"), write_label_pdf(&recs)?));
        out.push((format!("{stem}-coil-labels.zpl"), write_label_zpl(&recs).into_bytes()));
    }
    Ok(out)
}
