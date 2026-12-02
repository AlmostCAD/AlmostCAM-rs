//! The default piece label as a PDF: 4" x 3-1/3" labels, six to a US Letter page.

use crate::pdf::{Obj, PAGE_H, PAGE_W, Pdf, fit_text};
use crate::records::Record;
use crate::zpl::field;

pub const LBL_W: f64 = 288.0;
pub const LBL_H: f64 = 240.0;
const COLS: usize = 2;
const ROWS: usize = 3;

/// A small iso duct-box wireframe, the label's thumbnail.
fn wireframe(p: &mut Pdf, x: f64, y: f64, w: f64, h: f64) {
    let (ox, oy) = (w * 0.30, h * 0.38);
    let (fw, fh) = (w - ox, h - oy);
    p.rect(x, y, fw, fh, false, 0.7, 0.35);
    p.rect(x + ox, y + oy, fw, fh, false, 0.7, 0.55);
    for (cx, cy) in [(0.0, 0.0), (fw, 0.0), (0.0, fh), (fw, fh)] {
        p.line(x + cx, y + cy, x + cx + ox, y + cy + oy, 0.7, 0.45);
    }
}

/// One label with its lower-left corner at (x, y), in points.
fn draw_label(p: &mut Pdf, x: f64, y: f64, r: &Record) -> Result<(), String> {
    let f = |k: &str| field(r, k);
    let pad = 12.0;
    p.rect(x + 2.0, y + 2.0, LBL_W - 4.0, LBL_H - 4.0, false, 0.8, 0.6);
    let jc = f("job_color");
    if !jc.is_empty() {
        p.band(x + 3.0, y + LBL_H - 9.0, LBL_W - 6.0, 6.0, &jc);
    }
    let top = y + LBL_H - pad;
    let tx = x + pad;
    let rx = x + 158.0;
    p.text(tx, top - 20.0, 26.0, &f("num"), true, 0.0);
    let lp = f("lpiece");
    if !lp.is_empty() {
        p.text(tx + 20.0, top - 20.0, 9.0, &format!("L{}", lp.split(" OF").next().unwrap_or("")), true, 0.3);
    }
    let ay = top - 12.0;
    p.line(rx - 26.0, ay, rx - 6.0, ay, 2.2, 0.0);
    p.cur.push(format!("0 g {:.1} {:.1} m {rx:.1} {ay:.1} l {:.1} {:.1} l f", rx - 8.0, ay + 4.0, rx - 8.0, ay - 4.0));
    p.text(rx + 4.0, ay - 3.0, 10.0, &format!("DL # {}", f("dl")), true, 0.0);
    p.rect(rx + 4.0, top - 34.0, 118.0, 15.0, false, 0.7, 0.0);
    let qty = f("qty");
    p.text(rx + 9.0, top - 30.0, 9.0, if qty.is_empty() { "1" } else { &qty }, false, 0.0);
    p.text(rx + 30.0, top - 30.0, 9.0, &f("fitting"), true, 0.0);

    p.text(tx + 60.0, top - 34.0, 8.0, &f("date"), false, 0.0);
    p.rect(tx, top - 74.0, 138.0, 34.0, false, 0.8, 0.0);
    let proj = f("proj");
    p.text(tx + 4.0, top - 50.0, 9.5, &format!("Proj: {}", if proj.is_empty() { "-" } else { &proj }), false, 0.0);
    p.text(tx + 4.0, top - 64.0, 9.5, &format!("Job: {}", f("jobname")), false, 0.0);
    p.text(tx, top - 88.0, 9.5, &format!("PC #  {}", f("piece")), false, 0.0);
    p.text(tx, top - 108.0, 12.0, &f("gauge_line"), true, 0.0);
    p.rect(tx, top - 132.0, 110.0, 16.0, false, 0.8, 0.0);
    p.text(tx + 22.0, top - 127.0, 9.5, &f("liner"), false, 0.0);
    p.text(tx, top - 152.0, 15.0, &f("seam_big"), true, 0.0);
    let bd = f("breakdown");
    let bd_line = if !bd.is_empty() && bd != "FLAT" { bd } else { String::new() };
    let drives = f("drives");
    if !drives.is_empty() && !bd_line.is_empty() {
        p.text(tx, top - 164.0, 7.0, &format!("{drives}   {bd_line}"), false, 0.0);
    } else if !drives.is_empty() {
        p.text(tx, top - 164.0, 7.0, &drives, false, 0.0);
    } else if !bd_line.is_empty() {
        p.text(tx, top - 164.0, 7.0, &bd_line, true, 0.0);
    }

    let dwg = f("drawing");
    p.text(rx + 4.0, top - 48.0, 8.5, &format!("Drawing{}", if dwg.is_empty() { String::new() } else { format!(": {}", fit_text(&dwg, 74.0, 8.5, false)) }), false, 0.0);
    p.text(rx + 4.0, top - 60.0, 8.5, &format!("Floor: {}", f("floor")), false, 0.0);
    p.text(rx + 4.0, top - 72.0, 8.5, &format!("Sys: {}", f("sys")), false, 0.0);
    let co = f("change_order");
    if !co.is_empty() {
        p.text(rx + 4.0, top - 84.0, 8.0, &format!("CO {}", fit_text(&co, 26.0, 8.0, false)), true, 0.0);
    }
    wireframe(p, rx + 44.0, top - 118.0, 70.0, 40.0);

    let by = y + 56.0;
    p.rect(rx + 2.0, by, 124.0, 44.0, true, 0.6, 0.88);
    p.text(rx + 58.0, by + 35.0, 8.0, "A", true, 0.0);
    p.text(rx + 7.0, by + 24.0, 7.5, &f("conn_a"), true, 0.0);
    p.text(rx + 82.0, by + 24.0, 7.5, &f("conn_b"), true, 0.0);
    p.text(rx + 7.0, by + 13.0, 7.5, &format!("{} x {}", f("A16"), f("B16")), false, 0.0);
    p.text(rx + 82.0, by + 13.0, 7.5, &format!("LG {}", f("L16")), false, 0.0);
    p.text(rx + 58.0, by + 3.0, 8.0, "B", true, 0.0);
    let pressure = r.get("pressure").filter(|v| almostcam_engine::standards::truthy(Some(v))).map(almostcam_engine::pipeline::py_str);
    if let Some(pr) = pressure {
        p.text(rx + 4.0, by - 10.0, 7.0, &pr, false, 0.3);
    }

    p.text(tx, y + 54.0, 10.0, &f("blank_line"), false, 0.0);
    let special = f("special");
    if !special.is_empty() {
        p.text(tx, y + 36.0, 11.0, &special, true, 0.0);
    }
    let face = f("face_line");
    if !face.is_empty() {
        p.text(tx, y + 25.0, 6.5, &face, true, 0.0);
    }
    p.text(tx, y + pad, 12.0, &f("seq5"), false, 0.25);
    // the shop's name, or nothing (the label names no program)
    p.text(tx + 58.0, y + pad, 7.0, &format!("{}   {}   {}", f("prog"), f("seq"), f("company")), false, 0.45);
    p.qr(&f("qr"), x + LBL_W - 54.0, y + 8.0, 44.0)
}

/// The labels, six to a page, as the document's objects (page contents uncompressed).
pub fn label_objects(recs: &[Record]) -> Result<Vec<Obj>, String> {
    let mut p = Pdf::default();
    let per_page = COLS * ROWS;
    let mx = (PAGE_W - COLS as f64 * LBL_W) / 2.0;
    let my = (PAGE_H - ROWS as f64 * LBL_H) / 2.0;
    for (i, r) in recs.iter().enumerate() {
        if i > 0 && i % per_page == 0 {
            p.end_page();
        }
        let k = i % per_page;
        let (col, row) = (k % COLS, k / COLS);
        let x = mx + col as f64 * LBL_W;
        let y = PAGE_H - my - (row as f64 + 1.0) * LBL_H;
        draw_label(&mut p, x, y, r)?;
    }
    Ok(p.objects())
}

/// The labels as PDF bytes.
pub fn write_pdf(recs: &[Record]) -> Result<Vec<u8>, String> {
    Ok(crate::pdf::assemble(&label_objects(recs)?))
}
