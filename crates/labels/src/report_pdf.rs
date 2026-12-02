//! The shop ticket and the cut list as PDF: landscape Letter pages drawn by a small
//! writer of their own (Helvetica in the WinAnsi encoding), y measured from the TOP of
//! the page, text sized to be read at arm's length. Everything printed is the report
//! model's (`reports::build_model`).

use crate::pdf::{Obj, esc, fit_text, page_objects, text_width, wrap_text};
use crate::reports::{accessory_stick_text, fin, stick_groups};
use almostcam_engine::job::fmt_g;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::specs;
use serde_json::Value;

/// An sRGB colour, each part 0-1.
pub type Rgb = (f64, f64, f64);

pub const INK: Rgb = (0.08, 0.09, 0.10);
/// The header band.
pub const BAND: Rgb = (0.11, 0.18, 0.25);
/// A table's header.
pub const HEAD: Rgb = (0.22, 0.26, 0.30);
/// Every other row.
pub const STRIPE: Rgb = (0.945, 0.953, 0.961);
pub const RULE: Rgb = (0.62, 0.65, 0.68);
pub const RED: Rgb = (0.70, 0.10, 0.10);
pub const REDBG: Rgb = (0.99, 0.92, 0.92);
pub const AMBER: Rgb = (0.64, 0.36, 0.0);
pub const WHITE: Rgb = (1.0, 1.0, 1.0);
pub const GREY: Rgb = (0.40, 0.42, 0.44);
const PALE: Rgb = (0.78, 0.86, 0.93);

pub const PW: f64 = 792.0;
pub const PH: f64 = 612.0;
pub const MX: f64 = 30.0;
/// The lowest y a body row may reach.
pub const BOTTOM: f64 = PH - 34.0;

/// How a text sits on its x: left, right or centre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    L,
    R,
    C,
}

impl Anchor {
    pub fn of(a: &str) -> Anchor {
        match a {
            "r" => Anchor::R,
            "c" => Anchor::C,
            _ => Anchor::L,
        }
    }
}

/// A text as the WinAnsi page prints it: a character the encoding has not (or a
/// control character between 0x80 and 0x9f) becomes "?".
fn winansi(s: &str) -> String {
    s.chars().map(|c| if (c as u32) < 0x80 || (0xa0..0x100).contains(&(c as u32)) { c } else { '?' }).collect()
}

fn rgb(c: Rgb, stroke: bool) -> String {
    format!("{:.3} {:.3} {:.3} {}", c.0, c.1, c.2, if stroke { "RG" } else { "rg" })
}

/// Landscape Letter pages of drawing operators; y is measured from the TOP of the page.
pub struct Doc {
    pub w: f64,
    pub h: f64,
    pub pages: Vec<Vec<String>>,
}

impl Default for Doc {
    fn default() -> Self {
        Doc { w: PW, h: PH, pages: vec![Vec::new()] }
    }
}

impl Doc {
    fn cur(&mut self) -> &mut Vec<String> {
        self.pages.last_mut().expect("a page")
    }

    pub fn new_page(&mut self) {
        self.pages.push(Vec::new());
    }

    pub fn text(&mut self, x: f64, y: f64, s: &str, size: f64, bold: bool, color: Rgb, anchor: Anchor) {
        let wid = text_width(s, size, bold);
        let x = match anchor {
            Anchor::R => x - wid,
            Anchor::C => x - wid / 2.0,
            Anchor::L => x,
        };
        let op = format!("BT {} /{} {size:.2} Tf {x:.2} {:.2} Td ({}) Tj ET", rgb(color, false), if bold { "F2" } else { "F1" }, self.h - y, esc(&winansi(s)));
        self.cur().push(op);
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<Rgb>, lw: f64) {
        let mut ops = Vec::new();
        if let Some(f) = fill {
            ops.push(rgb(f, false));
        }
        if let Some(s) = stroke {
            ops.push(rgb(s, true));
            ops.push(format!("{lw:.2} w"));
        }
        ops.push(format!("{x:.2} {:.2} {w:.2} {h:.2} re", self.h - y - h));
        ops.push(match (fill, stroke) {
            (Some(_), Some(_)) => "B",
            (Some(_), None) => "f",
            _ => "S",
        }
        .into());
        let op = ops.join(" ");
        self.cur().push(op);
    }

    pub fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb) {
        self.rect(x, y, w, h, Some(c), None, 0.8);
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: Rgb, lw: f64) {
        let op = format!("{} {lw:.2} w {x1:.2} {:.2} m {x2:.2} {:.2} l S", rgb(color, true), self.h - y1, self.h - y2);
        self.cur().push(op);
    }

    fn footer_op(&self, footer: &str, i: usize, n: usize) -> String {
        let right = format!("page {i} of {n}");
        let mut ops = Vec::new();
        for (s, x, r) in [(footer, 30.0, false), (right.as_str(), self.w - 30.0, true)] {
            let xx = if r { x - text_width(s, 8.5, false) } else { x };
            ops.push(format!("BT {} /F1 8.5 Tf {xx:.2} {:.2} Td ({}) Tj ET", rgb((0.35, 0.35, 0.35), false), 18.0, esc(&winansi(s))));
        }
        ops.join("\n")
    }

    /// The pages (each with the footer, when one is given) as the document's objects:
    /// the two WinAnsi Helveticas, the contents, the pages, the page tree, the catalog.
    pub fn objects(&self, footer: Option<&str>) -> Vec<Obj> {
        let n = self.pages.len();
        let pages: Vec<String> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, pg)| {
                let mut pg = pg.clone();
                if let Some(f) = footer.filter(|f| !f.is_empty()) {
                    pg.push(self.footer_op(f, i + 1, n));
                }
                pg.join("\n")
            })
            .collect();
        let mut objs = page_objects(&pages, self.w, self.h);
        objs[0].dict = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into();
        objs[1].dict = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into();
        objs
    }
}

/// A model value as the page prints it (`str()`).
fn s(v: &Value) -> String {
    py_str(v)
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// A model value Python reads as true.
fn truthy(v: &Value) -> bool {
    almostcam_engine::standards::truthy(Some(v))
}

/// The band at the top of page 1; the y below it.
pub fn header(doc: &mut Doc, m: &Value, title: &str) -> f64 {
    doc.fill(0.0, 0.0, PW, 70.0, BAND);
    doc.text(MX, 24.0, title, 11.0, true, PALE, Anchor::L);
    doc.text(MX, 56.0, &format!("JOB {}", s(&m["job"])), 31.0, true, WHITE, Anchor::L);
    let right = PW - MX;
    let proj = if truthy(&m["proj"]) { s(&m["proj"]) } else { "(no project name)".into() };
    doc.text(right, 29.0, &fit_text(&proj, 330.0, 17.0, true), 17.0, true, WHITE, Anchor::R);
    let mut sub = format!("{}   {}", s(&m["date"]), s(&m["time"]));
    if truthy(&m["company"]) {
        sub = format!("{}   |   {sub}", s(&m["company"]));
    }
    doc.text(right, 52.0, &fit_text(&sub, 360.0, 11.0, false), 11.0, false, PALE, Anchor::R);
    84.0
}

/// The band at the top of every page after the first; the y below it.
pub fn cont_header(doc: &mut Doc, m: &Value, title: &str) -> f64 {
    doc.fill(0.0, 0.0, PW, 30.0, BAND);
    let t = format!("{title}   |   JOB {}   {}", s(&m["job"]), fit_text(&s(&m["proj"]), 300.0, 11.0, false));
    doc.text(MX, 21.0, &t, 12.0, true, WHITE, Anchor::L);
    doc.text(PW - MX, 21.0, &s(&m["date"]), 11.0, false, PALE, Anchor::R);
    42.0
}

/// The row of figure boxes under the header; the y below them.
pub fn kpis(doc: &mut Doc, y: f64, cells: &[(String, String)]) -> f64 {
    let n = cells.len() as f64;
    let gap = 8.0;
    let w = (PW - 2.0 * MX - gap * (n - 1.0)) / n;
    for (i, (cap, val)) in cells.iter().enumerate() {
        let x = MX + i as f64 * (w + gap);
        doc.rect(x, y, w, 50.0, Some(STRIPE), Some(RULE), 0.6);
        doc.text(x + 10.0, y + 16.0, cap, 9.0, true, GREY, Anchor::L);
        doc.text(x + 10.0, y + 42.0, val, 24.0, true, INK, Anchor::L);
    }
    y + 60.0
}

/// A table column: its heading, width (points) and alignment.
pub type Col = (String, f64, Anchor);

const TICKET_COLS: [(&str, f64, Anchor); 12] = [
    ("ITEM", 136.0, Anchor::L),
    ("FITTING", 86.0, Anchor::L),
    ("SIZE", 94.0, Anchor::L),
    ("GA", 24.0, Anchor::C),
    ("MAT", 42.0, Anchor::L),
    ("QTY", 32.0, Anchor::R),
    ("PCS", 32.0, Anchor::R),
    ("CONN A", 54.0, Anchor::L),
    ("CONN B", 54.0, Anchor::L),
    ("SEAM", 64.0, Anchor::L),
    ("LINER", 40.0, Anchor::L),
    ("SPECIAL", 74.0, Anchor::L),
];

fn ticket_cols() -> Vec<Col> {
    TICKET_COLS.iter().map(|(n, w, a)| (n.to_string(), *w, *a)).collect()
}

/// How many lines a ticket cell may take (the row drawing and the page-break height
/// both ask here).
fn max_lines(col: &str) -> usize {
    match col {
        "ITEM" | "SPECIAL" => 3,
        "FITTING" | "SIZE" | "SEAM" | "LINER" | "CONN A" | "CONN B" => 2,
        _ => 1,
    }
}

/// A table's heading row; the y below it.
pub fn table_head(doc: &mut Doc, y: f64, cols: &[Col], size: f64) -> f64 {
    let total: f64 = cols.iter().map(|c| c.1).sum();
    doc.fill(MX, y, total, 20.0, HEAD);
    let mut x = MX;
    for (name, w, al) in cols {
        match al {
            Anchor::R => doc.text(x + w - 4.0, y + 14.0, name, size, true, WHITE, Anchor::R),
            Anchor::C => doc.text(x + w / 2.0, y + 14.0, name, size, true, WHITE, Anchor::C),
            Anchor::L => doc.text(x + 4.0, y + 14.0, name, size, true, WHITE, Anchor::L),
        }
        x += w;
    }
    y + 20.0
}

fn ticket_cells(i: &Value) -> Vec<String> {
    let cut = i["status"] == "cut";
    let mat = if truthy(&i["material_short"]) { &i["material_short"] } else { &i["material"] };
    vec![
        s(&i["name"]),
        s(&i["fitting"]),
        s(&i["size"]),
        s(&i["gauge"]),
        s(mat),
        s(&i["qty"]),
        s(&i["pieces"]),
        s(&i["conn_a"]),
        s(&i["conn_b"]),
        s(&i["seam"]),
        s(&i["liner"]),
        if cut { s(&i["special"]) } else { "NOT CUT".into() },
    ]
}

fn ticket_lines(i: &Value) -> Vec<Vec<String>> {
    TICKET_COLS
        .iter()
        .zip(ticket_cells(i))
        .map(|((name, w, _), txt)| wrap_text(&txt, w - 8.0, 10.5, matches!(*name, "ITEM" | "SIZE"), max_lines(name)))
        .collect()
}

fn ticket_row(doc: &mut Doc, y: f64, i: &Value, striped: bool) -> f64 {
    let size = 10.5;
    let cut = i["status"] == "cut";
    let lines = ticket_lines(i);
    let nl = lines.iter().map(Vec::len).max().unwrap_or(0);
    let h = 6.0 + nl as f64 * 12.5;
    let total: f64 = TICKET_COLS.iter().map(|c| c.1).sum();
    if !cut {
        doc.fill(MX, y, total, h, REDBG);
    } else if striped {
        doc.fill(MX, y, total, h, STRIPE);
    }
    let mut x = MX;
    for ((name, w, al), ls) in TICKET_COLS.iter().zip(&lines) {
        let bad = !cut && matches!(*name, "ITEM" | "PCS" | "SPECIAL");
        let col = if bad { RED } else { INK };
        for (j, ln) in ls.iter().enumerate() {
            let yy = y + 14.0 + j as f64 * 12.5;
            let b = matches!(*name, "ITEM" | "SIZE") || bad;
            match al {
                Anchor::R => doc.text(x + w - 4.0, yy, ln, size, b, col, Anchor::R),
                Anchor::C => doc.text(x + w / 2.0, yy, ln, size, b, col, Anchor::C),
                Anchor::L => doc.text(x + 4.0, yy, ln, size, b, col, Anchor::L),
            }
        }
        x += w;
    }
    doc.line(MX, y + h, MX + total, y + h, RULE, 0.4);
    y + h
}

/// What `ticket_row` will take, so a page break never splits a row.
fn row_height(i: &Value) -> f64 {
    let nl = ticket_lines(i).iter().map(Vec::len).fold(1, usize::max);
    6.0 + nl as f64 * 12.5
}

/// A titled table block; the y below it.
pub fn small_table(doc: &mut Doc, x: f64, y: f64, title: &str, head: &[&str], rows: &[Vec<String>], widths: &[f64], aligns: &[Anchor], size: f64) -> f64 {
    let total: f64 = widths.iter().sum();
    doc.text(x, y + 11.0, title, 10.0, true, GREY, Anchor::L);
    let mut y = y + 16.0;
    doc.fill(x, y, total, 18.0, HEAD);
    let mut cx = x;
    for (k, (h, w)) in head.iter().zip(widths).enumerate() {
        if aligns[k] == Anchor::R {
            doc.text(cx + w - 4.0, y + 13.0, h, 8.5, true, WHITE, Anchor::R);
        } else {
            doc.text(cx + 4.0, y + 13.0, h, 8.5, true, WHITE, Anchor::L);
        }
        cx += w;
    }
    y += 18.0;
    for (r, row) in rows.iter().enumerate() {
        if r % 2 == 0 {
            doc.fill(x, y, total, 17.0, STRIPE);
        }
        let mut cx = x;
        for (k, (txt, w)) in row.iter().zip(widths).enumerate() {
            let t = fit_text(txt, w - 8.0, size, k == 0);
            if aligns[k] == Anchor::R {
                doc.text(cx + w - 4.0, y + 12.5, &t, size, k == 0, INK, Anchor::R);
            } else {
                doc.text(cx + 4.0, y + 12.5, &t, size, k == 0, INK, Anchor::L);
            }
            cx += w;
        }
        y += 17.0;
    }
    doc.line(x, y, x + total, y, RULE, 0.5);
    y
}

fn small_table_height(nrows: usize) -> f64 {
    16.0 + 18.0 + 17.0 * nrows as f64
}

/// The page footer: the version, the report's name and the job.
pub fn footer(m: &Value, what: &str) -> String {
    format!("version {}  |  {what}  |  job {}", s(&m["version"]), s(&m["job"]))
}

/// "%d" of a number (cut toward zero).
fn int_text(v: &Value) -> String {
    match v.as_i64() {
        Some(i) => i.to_string(),
        None => format!("{}", f(v).trunc() as i64),
    }
}

/// Python's `"%.Nf" % v`.
fn fx(v: f64, n: usize) -> String {
    format!("{v:.n$}")
}

/// The shop ticket's pages.
pub fn shop_ticket_doc(m: &Value) -> Doc {
    let mut doc = Doc::default();
    let title = "SHOP TICKET";
    let mut y = header(&mut doc, m, title);
    let t = &m["totals"];
    y = kpis(
        &mut doc,
        y,
        &[
            ("ITEMS".into(), s(&t["items"])),
            ("PIECES".into(), s(&t["pieces"])),
            ("SHEETS".into(), s(&t["sheets"])),
            ("COIL USED".into(), format!("{} ft", fx(f(&t["coil_in"]) / 12.0, 0))),
            ("WEIGHT".into(), format!("{} lb", fx(f(&t["weight_lb"]), 0))),
        ],
    );
    let cols = ticket_cols();
    y = table_head(&mut doc, y, &cols, 9.0);
    let ensure = |doc: &mut Doc, y: &mut f64, h: f64| {
        if *y + h > BOTTOM {
            doc.new_page();
            *y = cont_header(doc, m, title);
        }
    };
    for (k, it) in arr(&m["items"]).iter().enumerate() {
        if y + row_height(it) > BOTTOM {
            doc.new_page();
            y = cont_header(&mut doc, m, title);
            y = table_head(&mut doc, y, &cols, 9.0);
        }
        y = ticket_row(&mut doc, y, it, k % 2 == 1);
    }
    y += 14.0;
    // sheets by gauge | cleats and corners, side by side
    let short = |v: &Value| if truthy(&v["short"]) { s(&v["short"]) } else { s(&v["material"]) };
    let mut crow: Vec<Vec<String>> = arr(&m["cleats"])
        .iter()
        .map(|c| vec![format!("{} ga {}", s(&c["gauge"]), short(c)), s(&c["ends"]), fx(f(&c["drive_in"]) / 12.0, 1), fx(f(&c["slip_in"]) / 12.0, 1)])
        .collect();
    crow.push(vec!["TDC corners".into(), s(&m["corners"]["tdc"]), String::new(), String::new()]);
    crow.push(vec!["TDF corners".into(), s(&m["corners"]["tdf"]), String::new(), String::new()]);
    let mut grow: Vec<Vec<String>> = arr(&m["by_gauge"])
        .iter()
        .map(|g| vec![format!("{} ga {}", s(&g["gauge"]), short(g)), s(&g["sheets"]), fx(f(&g["coil_in"]) / 12.0, 0), fx(f(&g["weight_lb"]), 0)])
        .collect();
    if grow.is_empty() {
        grow.push(["-", "0", "0", "0"].iter().map(|x| x.to_string()).collect());
    }
    ensure(&mut doc, &mut y, small_table_height(grow.len()).max(small_table_height(crow.len())));
    let rrrr = [Anchor::L, Anchor::R, Anchor::R, Anchor::R];
    let left = small_table(&mut doc, MX, y, "SHEETS BY GAUGE", &["GAUGE", "SHEETS", "COIL FT", "LB"], &grow, &[112.0, 58.0, 56.0, 66.0], &rrrr, 10.5);
    let right = small_table(&mut doc, MX + 340.0, y, "S&D CLEATS (FEET) AND CORNERS", &["GAUGE", "S&D ENDS", "DRIVE FT", "SLIP FT"], &crow, &[120.0, 70.0, 76.0, 76.0], &rrrr, 10.5);
    y = left.max(right) + 12.0;
    let acc = arr(&m["accessories"]["lines"]);
    if !acc.is_empty() {
        let arow: Vec<Vec<String>> = acc
            .iter()
            .map(|a| {
                let from: Vec<String> = arr(&a["from"]).iter().map(s).collect();
                vec![s(&a["name"]), if a["unit"] == "ea" { int_text(&a["qty"]) } else { fx(f(&a["qty"]), 1) }, s(&a["unit"]), from.join(" / ")]
            })
            .collect();
        ensure(&mut doc, &mut y, small_table_height(arow.len()));
        y = small_table(&mut doc, MX, y, "ACCESSORIES (FROM THE CONNECTOR LIBRARY)", &["ACCESSORY", "QTY", "UNIT", "FOR"], &arow, &[180.0, 60.0, 50.0, 310.0], &[Anchor::L, Anchor::R, Anchor::L, Anchor::L], 10.5) + 12.0;
    }
    if truthy(&m["reinforcing"]) {
        let mut rrow: Vec<Vec<String>> = Vec::new();
        for r in arr(&m["reinforcing"]) {
            for (k, ln) in arr(&r["lines"]).iter().enumerate() {
                let first = k == 0;
                rrow.push(vec![
                    if first { s(&r["name"]) } else { String::new() },
                    if first { s(&r["qty"]) } else { String::new() },
                    s(ln),
                    if first && truthy(&r["rod_holes"]) { s(&r["rod_holes"]) } else { String::new() },
                ]);
            }
        }
        if rrow.len() > 18 {
            let more = rrow.len() - 18;
            rrow.truncate(18);
            rrow.push(vec![String::new(), String::new(), format!("... and {more} more line(s) - see the CSV"), String::new()]);
        }
        ensure(&mut doc, &mut y, small_table_height(rrow.len()));
        y = small_table(&mut doc, MX, y, "REINFORCING (FROM THE SPEC)", &["ITEM", "QTY", "REINFORCING", "ROD HOLES"], &rrow, &[90.0, 40.0, 532.0, 70.0], &[Anchor::L, Anchor::R, Anchor::L, Anchor::R], 9.0) + 12.0;
    }
    // one accessory section order: counts, reinforcing, then the cut list
    y = accessory_pdf(&mut doc, m, y, title);
    let ends = arr(&m["ends"]);
    if !ends.is_empty() {
        let txt: Vec<String> = ends.iter().take(8).map(|e| format!("{}  {}", s(&e["label"]), int_text(&e["count"]))).collect();
        ensure(&mut doc, &mut y, 20.0);
        doc.text(MX, y + 10.0, "CONNECTOR ENDS", 9.0, true, GREY, Anchor::L);
        doc.text(MX + 100.0, y + 10.0, &fit_text(&txt.join("     "), PW - 2.0 * MX - 100.0, 10.5, false), 10.5, false, (0.0, 0.0, 0.0), Anchor::L);
        y += 22.0;
    }
    // notes and warnings (wrapped, never cut off)
    let notes: Vec<String> = arr(&m["notes"]).iter().map(s).collect();
    let warns: Vec<String> = arr(&m["warnings"]).iter().map(s).collect();
    let wide = PW - 2.0 * MX;
    if !warns.is_empty() || !notes.is_empty() {
        // the heading never ends a page on its own: it needs room for its first note too
        let first = if notes.is_empty() { &warns[0] } else { &notes[0] };
        ensure(&mut doc, &mut y, 18.0 + 13.5 * wrap_text(&format!("- {first}"), wide, 10.0, false, 2).len() as f64);
        doc.text(MX, y + 11.0, "NOTES AND WARNINGS", 10.0, true, GREY, Anchor::L);
        y += 18.0;
        let mut shown = 0;
        for (warn, texts, col) in [(false, &notes, INK), (true, &warns, AMBER)] {
            for n in texts {
                if warn && shown >= 8 {
                    break;
                }
                let ls = wrap_text(&format!("- {n}"), wide, 10.0, false, 2);
                ensure(&mut doc, &mut y, 13.5 * ls.len() as f64);
                for ln in &ls {
                    doc.text(MX, y + 9.0, ln, 10.0, false, col, Anchor::L);
                    y += 13.5;
                }
                shown += usize::from(warn);
            }
        }
        if warns.len() > 8 {
            ensure(&mut doc, &mut y, 14.0);
            doc.text(MX, y + 9.0, &format!("- ... and {} more warning(s) (see the job report)", warns.len() - 8), 10.0, false, AMBER, Anchor::L);
            y += 13.5;
        }
        y += 8.0;
    }
    // what is NOT CUT
    let nc = arr(&m["not_cut"]);
    if !nc.is_empty() {
        ensure(&mut doc, &mut y, 22.0 + 13.5 * nc.len().min(3) as f64);
        doc.fill(MX, y, wide, 18.0, RED);
        doc.text(MX + 8.0, y + 13.0, &format!("NOT CUT - {} item(s) are NOT in any program and have NO labels", nc.len()), 10.5, true, WHITE, Anchor::L);
        y += 22.0;
        for e in nc.iter().take(12) {
            let name = s(&e["name"]);
            let msg = s(&e["message"]);
            let msg = msg.strip_prefix(&format!("{name}:")).map(str::trim_start).unwrap_or(&msg);
            let ls = wrap_text(&format!("{name} - {msg}"), wide, 10.0, false, 2);
            ensure(&mut doc, &mut y, 13.5 * ls.len() as f64);
            for ln in &ls {
                doc.text(MX, y + 9.0, ln, 10.0, false, RED, Anchor::L);
                y += 13.5;
            }
        }
        if nc.len() > 12 {
            ensure(&mut doc, &mut y, 14.0);
            doc.text(MX, y + 9.0, &format!("... and {} more (see the SKIPPED list)", nc.len() - 12), 10.0, false, RED, Anchor::L);
        }
    }
    doc
}

/// The ACCESSORY CUT LIST block: per kind a heading (sticks, stock, waste, method) and
/// one line per stick pattern (its cuts and the drop).
fn accessory_pdf(doc: &mut Doc, m: &Value, y: f64, title: &str) -> f64 {
    let acc = arr(&m["accessory_cuts"]);
    let mut y = y;
    if acc.is_empty() {
        return y;
    }
    let wide = PW - 2.0 * MX;
    if y + 42.0 > BOTTOM {
        doc.new_page();
        y = cont_header(doc, m, title);
    }
    y += 6.0;
    doc.text(MX, y + 11.0, "ACCESSORY CUT LIST (STICK STOCK)", 10.0, true, GREY, Anchor::L);
    y += 16.0;
    for a in acc {
        if y + 27.0 > BOTTOM {
            doc.new_page();
            y = cont_header(doc, m, title);
        }
        if truthy(&a["error"]) {
            for ln in wrap_text(&format!("{} - NOT PLANNED: {}", s(&a["label"]), s(&a["error"])), wide, 10.0, false, 2) {
                doc.text(MX, y + 9.0, &ln, 10.0, false, RED, Anchor::L);
                y += 13.5;
            }
            continue;
        }
        let p = &a["plan"];
        let by: Vec<String> = p["by_stock"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(st, n)| format!("{} x {}\"", int_text(n), fin(specs::py_float(&Value::String(st.clone())).unwrap_or(f64::NAN))))
            .collect();
        let head = format!(
            "{}  -  {} stick(s): {}  -  {}% waste  -  kerf {}, add {}  ({})",
            s(&a["label"]),
            int_text(&p["sticks_n"]),
            by.join(", "),
            fmt_g(f(&p["waste_pct"])),
            fin(f(&p["settings"]["kerf"])),
            fin(f(&p["settings"]["add"])),
            s(&p["method"])
        );
        doc.fill(MX, y, wide, 14.0, HEAD);
        doc.text(MX + 4.0, y + 10.5, &fit_text(&head, wide - 8.0, 8.5, true), 8.5, true, WHITE, Anchor::L);
        y += 15.0;
        for (k, (cnt, st)) in stick_groups(arr(&p["sticks"])).into_iter().enumerate() {
            let k = k + 1;
            let line = format!("{cnt} x  {}\" stick:  {}", fin(f(&st["stock"])), accessory_stick_text(&st));
            let ls = wrap_text(&line, wide - 8.0, 9.0, false, 3);
            if y + 11.5 * ls.len() as f64 > BOTTOM {
                doc.new_page();
                y = cont_header(doc, m, title);
            }
            if k % 2 == 0 {
                doc.fill(MX, y, wide, 11.5 * ls.len() as f64, STRIPE);
            }
            for ln in &ls {
                doc.text(MX + 4.0, y + 8.5, ln, 9.0, false, INK, Anchor::L);
                y += 11.5;
            }
        }
        y += 4.0;
    }
    y
}

/// A sheet's feed as the cut list prints it (`%g` of a number, else the text).
fn feed_text(v: &Value) -> String {
    match specs::py_float(v) {
        Some(x) => fmt_g(x),
        None => s(v),
    }
}

/// The cut list's pages.
pub fn cut_list_doc(m: &Value) -> Doc {
    let mut doc = Doc::default();
    let title = "CUT LIST";
    let mut y = header(&mut doc, m, title);
    let t = &m["totals"];
    y = kpis(
        &mut doc,
        y,
        &[
            ("SHEETS".into(), s(&t["sheets"])),
            ("PIECES".into(), s(&t["pieces"])),
            ("COIL USED".into(), format!("{} ft", fx(f(&t["coil_in"]) / 12.0, 0))),
            ("WEIGHT".into(), format!("{} lb", fx(f(&t["weight_lb"]), 0))),
        ],
    );
    let cols: [(&str, f64, Anchor); 5] = [("", 24.0, Anchor::C), ("PIECE", 196.0, Anchor::L), ("ITEM", 250.0, Anchor::L), ("BLANK  ACROSS x ALONG", 224.0, Anchor::L), ("#", 38.0, Anchor::R)];
    let total_w: f64 = cols.iter().map(|c| c.1).sum();
    const ROW: f64 = 16.5;
    let sheets = arr(&m["sheets"]);
    let nsheets = sheets.len();
    for sh in sheets {
        let rows = arr(&sh["pieces"]);
        let mut pos = 0usize;
        loop {
            let need = 28.0 + 20.0 + ROW * (rows.len() - pos).min(3) as f64;
            if y + need > BOTTOM {
                doc.new_page();
                y = cont_header(&mut doc, m, title);
            }
            doc.fill(MX, y, PW - 2.0 * MX, 26.0, HEAD);
            let mut head = format!("SHEET {} OF {nsheets}", s(&sh["n"]));
            if pos > 0 {
                head.push_str(" (cont.)");
            }
            doc.text(MX + 8.0, y + 19.0, &head, 14.0, true, WHITE, Anchor::L);
            let info = format!(
                "{}   |   {} ga {}   |   FEED {}   |   COIL {}\"   |   {}% UTIL",
                s(&sh["program"]),
                s(&sh["gauge"]),
                s(&sh["material"]).to_uppercase(),
                feed_text(&sh["feed"]),
                fin(f(&sh["coil_in"])),
                fx(f(&sh["util"]), 0)
            );
            doc.text(PW - MX - 8.0, y + 18.0, &fit_text(&info, 480.0, 11.0, true), 11.0, true, (0.90, 0.94, 0.98), Anchor::R);
            y += 26.0;
            if pos == 0 {
                let mut x = MX;
                for (name, w, al) in cols {
                    if !name.is_empty() {
                        let r = al == Anchor::R;
                        doc.text(x + if r { w - 4.0 } else { 4.0 }, y + 12.0, name, 8.5, true, GREY, if r { Anchor::R } else { Anchor::L });
                    }
                    x += w;
                }
                y += 16.0;
                doc.line(MX, y, MX + total_w, y, RULE, 0.6);
            }
            while pos < rows.len() {
                if y + ROW > BOTTOM {
                    break;
                }
                let p = &rows[pos];
                if pos % 2 == 1 {
                    doc.fill(MX, y, total_w, ROW, STRIPE);
                }
                doc.rect(MX + 6.0, y + 3.2, 9.0, 9.0, None, Some(INK), 0.9);
                doc.text(MX + 24.0 + 4.0, y + 12.0, &fit_text(&s(&p["piece"]), 188.0, 11.0, true), 11.0, true, (0.0, 0.0, 0.0), Anchor::L);
                doc.text(MX + 24.0 + 196.0 + 4.0, y + 12.0, &fit_text(&s(&p["item"]), 242.0, 11.0, false), 11.0, false, (0.0, 0.0, 0.0), Anchor::L);
                doc.text(MX + 24.0 + 196.0 + 250.0 + 4.0, y + 12.0, &format!("{} x {}", fin(f(&p["across"])), fin(f(&p["along"]))), 11.0, true, (0.0, 0.0, 0.0), Anchor::L);
                doc.text(MX + total_w - 4.0, y + 12.0, &(pos + 1).to_string(), 10.0, false, GREY, Anchor::R);
                y += ROW;
                pos += 1;
            }
            if pos >= rows.len() {
                break;
            }
        }
        y += 10.0;
    }
    if sheets.is_empty() {
        doc.text(MX, y + 16.0, "Nothing was nested - no sheets.", 12.0, true, RED, Anchor::L);
    }
    doc
}

/// The shop ticket's PDF objects (footer included).
pub fn shop_ticket_objects(m: &Value) -> Vec<Obj> {
    shop_ticket_doc(m).objects(Some(&footer(m, "shop ticket")))
}

/// The cut list's PDF objects (footer included).
pub fn cut_list_objects(m: &Value) -> Vec<Obj> {
    cut_list_doc(m).objects(Some(&footer(m, "cut list")))
}

// --- the one entry point ------------------------------------------------------------

/// Every report kind (the report pack's lists after the two pages).
pub const KINDS: [&str; 11] = ["shop_ticket", "cut_list", "sheet_cut_list", "fitting_count", "fitting_weight", "metal_by_gauge", "reinforcing", "vanes", "bought_out", "change_order", "pack"];
pub const FORMATS: [&str; 2] = ["pdf", "csv"];

/// A written report: its file name, its bytes and, for a PDF, its page count.
#[derive(Clone, Debug)]
pub struct ReportFile {
    pub file: String,
    pub bytes: Vec<u8>,
    pub kind: String,
    pub format: String,
    pub pages: Option<usize>,
}

/// Python's `repr()` of a text.
pub fn py_repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (0x7f..0xa0).contains(&(c as u32)) => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

/// The kind and format checked, word for word as the Python refuses them.
pub fn check_kind(kind: &str, fmt: &str) -> Result<(), String> {
    if !KINDS.contains(&kind) {
        return Err(format!("report kind must be one of {}, not {}", KINDS.join(", "), py_repr_str(kind)));
    }
    if !FORMATS.contains(&fmt) {
        return Err(format!("report format must be pdf or csv, not {}", py_repr_str(fmt)));
    }
    Ok(())
}

/// The shop ticket or the cut list of a report model as a file: `<job>-shop-ticket.pdf`
/// ..., a CSV with the UTF-8 byte-order mark. The report pack's kinds go to
/// `report_pack::write`.
pub fn write_report(m: &Value, kind: &str, fmt: &str) -> Result<ReportFile, String> {
    check_kind(kind, fmt)?;
    let stem = match kind {
        "shop_ticket" => "shop-ticket",
        "cut_list" => "cut-list",
        _ => return Err(format!("report kind {} is a list of the report pack", py_repr_str(kind))),
    };
    let file = format!("{}-{stem}.{fmt}", almostcam_post::programs::safe_file_stem(&s(&m["job"])));
    let (bytes, pages) = if fmt == "csv" {
        let text = if kind == "shop_ticket" { crate::reports::shop_ticket_csv(m) } else { crate::reports::cut_list_csv(m) };
        (crate::reports::csv_file(&text), None)
    } else {
        let doc = if kind == "shop_ticket" { shop_ticket_doc(m) } else { cut_list_doc(m) };
        let what = if kind == "shop_ticket" { "shop ticket" } else { "cut list" };
        (crate::pdf::assemble(&doc.objects(Some(&footer(m, what)))), Some(doc.pages.len()))
    };
    Ok(ReportFile { file, bytes, kind: kind.into(), format: fmt.into(), pages })
}

/// `write_report`, the file written into `out_dir` (made when missing) through a
/// temporary file; the file as written.
pub fn write_report_to(m: &Value, kind: &str, fmt: &str, out_dir: &std::path::Path) -> Result<ReportFile, String> {
    let r = write_report(m, kind, fmt)?;
    save(out_dir, &r)?;
    Ok(r)
}

/// A report file written into `out_dir` through a temporary file.
pub fn save(out_dir: &std::path::Path, r: &ReportFile) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let path = out_dir.join(&r.file);
    let tmp = out_dir.join(format!("{}.tmp", r.file));
    std::fs::write(&tmp, &r.bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}
