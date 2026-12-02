//! A small PDF writer (US Letter, the two core Helvetica fonts, vector QR) and the text
//! measuring the labels and reports fit their words with.

use crate::qr;

// --- Helvetica widths (thousandths of the size) ------------------------------------

fn width_of(c: char, bold: bool) -> u32 {
    let up = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let lo = "abcdefghijklmnopqrstuvwxyz";
    const REG_UP: [u32; 26] = [667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611];
    const BLD_UP: [u32; 26] = [722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611];
    const REG_LO: [u32; 26] = [556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500];
    const BLD_LO: [u32; 26] = [556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500];
    if let Some(i) = up.find(c) {
        return if bold { BLD_UP[i] } else { REG_UP[i] };
    }
    if let Some(i) = lo.find(c) {
        return if bold { BLD_LO[i] } else { REG_LO[i] };
    }
    if c.is_ascii_digit() {
        return 556;
    }
    let (r, b) = match c {
        ' ' => (278, 278),
        '!' => (278, 333),
        '"' => (355, 474),
        '#' | '$' => (556, 556),
        '%' => (889, 889),
        '&' => (667, 722),
        '\'' => (191, 238),
        '(' | ')' => (333, 333),
        '*' => (389, 389),
        '+' | '<' | '=' | '>' | '~' => (584, 584),
        ',' | '.' | '/' => (278, 278),
        '-' | '`' => (333, 333),
        ':' | ';' => (278, 333),
        '?' => (556, 611),
        '@' => (1015, 975),
        '[' | ']' => (278, 333),
        '\\' => (278, 278),
        '^' => (469, 584),
        '_' => (556, 556),
        '{' | '}' => (334, 389),
        '|' => (260, 280),
        '\u{b0}' => (400, 400),
        '\u{d7}' => (584, 584),
        '\u{d8}' => (778, 778),
        '\u{b7}' => (278, 333),
        '\u{2013}' => (556, 556),
        '\u{2014}' => (1000, 1000),
        '\u{2019}' => (222, 278),
        '\u{2022}' => (350, 350),
        _ => (556, 556),
    };
    if bold { b } else { r }
}

/// Width of a text in points at `size`.
pub fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    s.chars().map(|c| width_of(c, bold)).sum::<u32>() as f64 * size / 1000.0
}

/// The text, cut with "..." to fit `width` points.
pub fn fit_text(s: &str, width: f64, size: f64, bold: bool) -> String {
    if text_width(s, size, bold) <= width {
        return s.to_string();
    }
    let mut t: Vec<char> = s.chars().collect();
    while !t.is_empty() && text_width(&(t.iter().collect::<String>() + "..."), size, bold) > width {
        t.pop();
    }
    if t.is_empty() { String::new() } else { t.iter().collect::<String>() + "..." }
}

/// Word-wrapped into at most `max_lines` lines (the last ends in "..." when the text
/// did not fit); a word wider than the column is cut, after a - / _ . , ; : when one sits
/// in the second half of what fits.
pub fn wrap_text(s: &str, width: f64, size: f64, bold: bool, max_lines: usize) -> Vec<String> {
    let tw = |t: &str| text_width(t, size, bold);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let trial = format!("{cur} {word}").trim().to_string();
        if tw(&trial) <= width {
            cur = trial;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        let mut w: Vec<char> = word.chars().collect();
        while tw(&w.iter().collect::<String>()) > width && w.len() > 1 {
            let mut k = w.len();
            while k > 1 && tw(&w[..k].iter().collect::<String>()) > width {
                k -= 1;
            }
            let nat: Vec<usize> = (1..=k).filter(|&i| "-/_.,;:".contains(w[i - 1]) && (w.len() - i >= 3 || i == w.len())).collect();
            if let Some(&last) = nat.last()
                && last as f64 >= 2f64.max(k as f64 * 0.5)
            {
                k = last;
            }
            lines.push(w[..k].iter().collect());
            w = w[k..].to_vec();
        }
        cur = w.iter().collect();
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        let last = lines.pop().unwrap();
        lines.push(fit_text(&format!("{last} ..."), width, size, bold));
    }
    lines
}

/// A text escaped for a PDF string: `\`, `(` and `)`.
pub fn esc(t: &str) -> String {
    t.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}

/// A float as Python's `str()` writes it (0.6 -> "0.6", 1.0 -> "1.0").
pub fn py_float(v: f64) -> String {
    if v.is_finite() && v == v.trunc() && v.abs() < 1e16 { format!("{v:.1}") } else { format!("{v}") }
}

// --- zlib (stored blocks) -----------------------------------------------------------

/// The bytes as a zlib stream of stored (uncompressed) deflate blocks - what a
/// `/FlateDecode` filter reads.
pub fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(65535).collect() };
    let n = chunks.len();
    for (i, c) in chunks.into_iter().enumerate() {
        out.push(u8::from(i + 1 == n));
        let len = c.len() as u16;
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend(((b << 16) | a).to_be_bytes());
    out
}

/// A text as Latin-1 bytes, "?" for a character outside it.
pub fn latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| if (c as u32) < 0x100 { c as u8 } else { b'?' }).collect()
}

/// A stream object's dictionary: a page's contents carry only the length and the
/// filter; an image's own keys (`dict`) come first.
pub fn stream_head(dict: &str, len: &str) -> String {
    if dict.is_empty() { format!("<< /Length {len} /Filter /FlateDecode >>") } else { format!("<< {dict} /Filter /FlateDecode /Length {len} >>") }
}

/// One PDF object: its dictionary text, and its stream's text when it has one (each
/// character one byte; a stream's `dict` holds its own keys, if any).
#[derive(Clone, Debug, PartialEq)]
pub struct Obj {
    pub dict: String,
    pub stream: Option<String>,
}

/// The file: header, objects (streams Flate-encoded), the cross-reference table and
/// trailer, the catalog last.
pub fn assemble(objs: &[Obj]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        match &o.stream {
            Some(s) => {
                let z = zlib_stored(&latin1(s));
                out.extend(stream_head(&o.dict, &z.len().to_string()).bytes());
                out.extend(b"\nstream\n");
                out.extend(z);
                out.extend(b"\nendstream");
            }
            None => out.extend(o.dict.bytes()),
        }
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
    for off in offsets {
        out.extend(format!("{off:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root {} 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1, objs.len()).bytes());
    out
}

/// The objects of a document of `pages` content streams on pages `w` x `h` points with
/// the regular and bold Helvetica as /F1 and /F2: fonts, contents, pages, the page
/// tree, the catalog.
pub fn page_objects(pages: &[String], w: f64, h: f64) -> Vec<Obj> {
    let mut objs = vec![
        Obj { dict: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(), stream: None },
        Obj { dict: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(), stream: None },
    ];
    let mut content = Vec::new();
    for pg in pages {
        objs.push(Obj { dict: String::new(), stream: Some(pg.clone()) });
        content.push(objs.len());
    }
    let pages_id = objs.len() + pages.len() + 1;
    let g = |v: f64| if v == v.trunc() { format!("{}", v as i64) } else { format!("{v}") };
    let mut kids = Vec::new();
    for cid in content {
        objs.push(Obj {
            dict: format!("<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 1 0 R /F2 2 0 R >> >> /Contents {cid} 0 R >>", g(w), g(h)),
            stream: None,
        });
        kids.push(format!("{} 0 R", objs.len()));
    }
    objs.push(Obj { dict: format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len()), stream: None });
    objs.push(Obj { dict: format!("<< /Type /Catalog /Pages {pages_id} 0 R >>"), stream: None });
    objs
}

// --- the label page writer ----------------------------------------------------------

pub const PAGE_W: f64 = 612.0;
pub const PAGE_H: f64 = 792.0;

/// Pages of drawing operators, as the labels write them.
#[derive(Default)]
pub struct Pdf {
    pub pages: Vec<String>,
    pub cur: Vec<String>,
}

impl Pdf {
    pub fn text(&mut self, x: f64, y: f64, size: f64, txt: &str, bold: bool, grey: f64) {
        let f = if bold { "/F2" } else { "/F1" };
        let g = if grey != 0.0 { format!("{grey:.2} g ") } else { "0 g ".into() };
        self.cur.push(format!("BT {g}{f} {size:.1} Tf {x:.2} {y:.2} Td ({}) Tj ET", esc(txt)));
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: bool, lw: f64, grey: f64) {
        self.cur.push(format!(
            "{grey:.2} {} {} w {x:.2} {y:.2} {w:.2} {h:.2} re {}",
            if fill { "g" } else { "G" },
            py_float(lw),
            if fill { "f" } else { "S" }
        ));
    }
    /// A filled band in a "#rrggbb" colour.
    pub fn band(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) {
        let c = color.trim_start_matches('#');
        let v = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        self.cur.push(format!("{:.3} {:.3} {:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f 0 g", v(0), v(2), v(4)));
    }
    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, lw: f64, grey: f64) {
        self.cur.push(format!("{grey:.2} G {} w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S", py_float(lw)));
    }
    /// The QR symbol of `data`, `size` points square, lower-left at (x, y).
    pub fn qr(&mut self, data: &str, x: f64, y: f64, size: f64) -> Result<(), String> {
        let m = qr::matrix(data)?;
        let n = m.len() as f64;
        let cell = size / n;
        let mut ops = vec!["0 g".to_string()];
        for (r, row) in m.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                if *v {
                    ops.push(format!("{:.2} {:.2} {cell:.2} {cell:.2} re", x + c as f64 * cell, y + size - (r as f64 + 1.0) * cell));
                }
            }
        }
        ops.push("f".into());
        self.cur.push(ops.join(" "));
        Ok(())
    }
    pub fn end_page(&mut self) {
        self.pages.push(self.cur.join("\n"));
        self.cur.clear();
    }
    /// Every page's content (the open one closed) as the document's objects.
    pub fn objects(&mut self) -> Vec<Obj> {
        if !self.cur.is_empty() {
            self.end_page();
        }
        page_objects(&self.pages, PAGE_W, PAGE_H)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measuring_and_fitting() {
        assert_eq!(text_width("Ab 1", 10.0, false), (667 + 556 + 278 + 556) as f64 / 100.0);
        assert_eq!(fit_text("ABCDEFGHIJ", 30.0, 10.0, false), "ABC...");
        assert_eq!(py_float(0.6), "0.6");
        assert_eq!(py_float(1.0), "1.0");
        let z = zlib_stored(b"abc");
        assert_eq!(z[..2], [0x78, 0x01]);
        assert_eq!(z[z.len() - 4..], [0x02, 0x4d, 0x01, 0x27]);
    }
}
