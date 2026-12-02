//! Reading one sheet of an .xlsx workbook for the takeoff table import: the zip
//! package (stored or deflated parts), the workbook's sheet list, the shared strings,
//! the date styles and the sheet's cells, each cell as the text the import reads (a
//! date as `YYYY-MM-DD`, a whole number without its `.0`).

use crate::table_import::{ImportError, MAX_COLS, MAX_ROWS, cell_str};
use serde_json::Value;
use std::collections::BTreeMap;

const MAX_UNPACKED: u64 = 200 * 1024 * 1024;
const NS_M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn fail<T>(m: impl Into<String>) -> Result<T, ImportError> {
    Err(ImportError::Source(m.into()))
}

/// Base64 read the lenient way: characters outside the alphabet skipped, the data
/// ending at a pad that completes a group; a group cut short is refused.
pub fn b64decode_lenient(s: &str) -> Result<Vec<u8>, ImportError> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut left, mut quad, mut pads) = (Vec::new(), 0u8, 0usize, 0usize);
    for &c in s.as_bytes() {
        if c == b'=' {
            if quad >= 2 {
                pads += 1;
                if quad + pads >= 4 {
                    return Ok(out);
                }
            }
            continue;
        }
        let Some(v) = val(c) else { continue };
        match quad {
            0 => {
                left = v;
                quad = 1;
            }
            1 => {
                out.push((left << 2) | (v >> 4));
                left = v & 0x0f;
                quad = 2;
            }
            2 => {
                out.push((left << 4) | (v >> 2));
                left = v & 0x03;
                quad = 3;
            }
            _ => {
                out.push((left << 6) | v);
                left = 0;
                quad = 0;
            }
        }
    }
    if quad != 0 {
        return fail("the .xlsx data is not valid base64");
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// the zip package
// ---------------------------------------------------------------------------

struct Entry {
    name: String,
    method: u16,
    csize: u64,
    usize_: u64,
    offset: u64,
}

struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn u16le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

impl<'a> Zip<'a> {
    fn open(data: &'a [u8]) -> Option<Self> {
        // the end of central directory record, searched from the end
        let lo = data.len().saturating_sub(22 + 65535);
        let at = (lo..=data.len().checked_sub(22)?).rev().find(|&i| data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])?;
        let count = u16le(data, at + 10)? as usize;
        let mut pos = u32le(data, at + 16)? as usize;
        let mut entries = Vec::new();
        for _ in 0..count {
            if u32le(data, pos)? != 0x0201_4b50 {
                return None;
            }
            let method = u16le(data, pos + 10)?;
            let csize = u32le(data, pos + 20)? as u64;
            let usize_ = u32le(data, pos + 24)? as u64;
            let (nlen, xlen, clen) = (u16le(data, pos + 28)? as usize, u16le(data, pos + 30)? as usize, u16le(data, pos + 32)? as usize);
            let offset = u32le(data, pos + 42)? as u64;
            let name = String::from_utf8_lossy(data.get(pos + 46..pos + 46 + nlen)?).into_owned();
            entries.push(Entry { name, method, csize, usize_, offset });
            pos += 46 + nlen + xlen + clen;
        }
        Some(Self { data, entries })
    }

    fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|e| e.name == name)
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, ImportError> {
        let bad = || ImportError::Source(format!("the workbook part '{name}' could not be unpacked"));
        let e = self.entries.iter().rev().find(|e| e.name == name).ok_or_else(bad)?;
        let p = e.offset as usize;
        if u32le(self.data, p) != Some(0x0403_4b50) {
            return Err(bad());
        }
        let (nlen, xlen) = (u16le(self.data, p + 26).ok_or_else(bad)? as usize, u16le(self.data, p + 28).ok_or_else(bad)? as usize);
        let start = p + 30 + nlen + xlen;
        let raw = self.data.get(start..start + e.csize as usize).ok_or_else(bad)?;
        match e.method {
            0 => Ok(raw.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, MAX_UNPACKED as usize).map_err(|_| bad()),
            _ => Err(ImportError::Source(format!("the workbook part '{name}' is packed in a way this import does not read"))),
        }
    }
}

// ---------------------------------------------------------------------------
// a small XML reader: elements with their namespace, attributes and text
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Node {
    ns: String,
    tag: String,
    attrs: Vec<(String, String, String)>,
    /// the text before the first child
    text: Option<String>,
    children: Vec<Node>,
}

impl Node {
    fn is(&self, tag: &str) -> bool {
        self.ns == NS_M && self.tag == tag
    }
    fn find(&self, tag: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.is(tag))
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(ns, n, _)| ns.is_empty() && n == name).map(|(_, _, v)| v.as_str())
    }
    fn get_ns(&self, ns: &str, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, n, _)| a == ns && n == name).map(|(_, _, v)| v.as_str())
    }
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find(';').ok_or("an entity is not closed")? + i;
        let ent = &rest[i + 1..j];
        let ch = match ent {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            e if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32).ok_or("a character reference is not valid")?,
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32).ok_or("a character reference is not valid")?,
            _ => return Err(format!("undefined entity &{ent};")),
        };
        out.push(ch);
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn parse_xml(bytes: &[u8]) -> Result<Node, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "the part is not UTF-8 text".to_string())?;
    let s = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let b = s.as_bytes();
    // (node, its namespace scope) for each open element
    let mut stack: Vec<(Node, Vec<(String, String)>)> = Vec::new();
    let mut root: Option<Node> = None;
    let mut i = 0;
    let push_text = |stack: &mut Vec<(Node, Vec<(String, String)>)>, t: &str| {
        if let Some((n, _)) = stack.last_mut()
            && n.children.is_empty()
        {
            n.text.get_or_insert_with(String::new).push_str(t);
        }
    };
    while i < b.len() {
        if b[i] != b'<' {
            let j = s[i..].find('<').map(|k| k + i).unwrap_or(b.len());
            let t = unescape(&s[i..j])?;
            if stack.is_empty() {
                if !t.trim().is_empty() {
                    return Err("text outside the document element".into());
                }
            } else {
                push_text(&mut stack, &t);
            }
            i = j;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("<?") {
            i += rest.find("?>").ok_or("a processing instruction is not closed")? + 2;
        } else if rest.starts_with("<!--") {
            i += rest.find("-->").ok_or("a comment is not closed")? + 3;
        } else if rest.starts_with("<![CDATA[") {
            let j = rest.find("]]>").ok_or("a CDATA section is not closed")?;
            push_text(&mut stack, &rest[9..j]);
            i += j + 3;
        } else if rest.starts_with("<!") {
            i += rest.find('>').ok_or("a declaration is not closed")? + 1;
        } else if let Some(r) = rest.strip_prefix("</") {
            let j = r.find('>').ok_or("an end tag is not closed")?;
            let (node, _) = stack.pop().ok_or("an end tag without a start tag")?;
            match stack.last_mut() {
                Some((parent, _)) => parent.children.push(node),
                None => root = Some(node),
            }
            i += 2 + j + 1;
        } else {
            // a start tag: name, attributes, maybe self-closed
            let bytes = rest.as_bytes();
            let name_end = rest[1..].find(|c: char| c.is_whitespace() || c == '>' || c == '/').ok_or("a tag is not closed")? + 1;
            let name = &rest[1..name_end];
            let mut j = name_end;
            let mut raw_attrs: Vec<(String, String)> = Vec::new();
            let self_close;
            loop {
                while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                    j += 1;
                }
                match bytes.get(j) {
                    Some(b'>') => {
                        self_close = false;
                        j += 1;
                        break;
                    }
                    Some(b'/') if bytes.get(j + 1) == Some(&b'>') => {
                        self_close = true;
                        j += 2;
                        break;
                    }
                    Some(_) => {
                        let eq = rest[j..].find('=').ok_or("an attribute has no value")? + j;
                        let an = rest[j..eq].trim().to_string();
                        let mut k = eq + 1;
                        while k < bytes.len() && (bytes[k] as char).is_whitespace() {
                            k += 1;
                        }
                        let q = *bytes.get(k).ok_or("an attribute is not closed")?;
                        if q != b'"' && q != b'\'' {
                            return Err("an attribute value is not quoted".into());
                        }
                        let end = rest[k + 1..].find(q as char).ok_or("an attribute is not closed")? + k + 1;
                        let v = unescape(&rest[k + 1..end])?.replace(['\t', '\n', '\r'], " ");
                        raw_attrs.push((an, v));
                        j = end + 1;
                    }
                    None => return Err("a tag is not closed".into()),
                }
            }
            // the namespaces this element declares, over its parent's
            let mut scope = stack.last().map(|(_, sc)| sc.clone()).unwrap_or_default();
            for (an, v) in &raw_attrs {
                if an == "xmlns" {
                    scope.push((String::new(), v.clone()));
                } else if let Some(p) = an.strip_prefix("xmlns:") {
                    scope.push((p.to_string(), v.clone()));
                }
            }
            let resolve = |prefix: &str| scope.iter().rev().find(|(p, _)| p == prefix).map(|(_, u)| u.clone()).unwrap_or_default();
            let (ns, tag) = match name.split_once(':') {
                Some((p, l)) => (resolve(p), l.to_string()),
                None => (resolve(""), name.to_string()),
            };
            let attrs = raw_attrs
                .iter()
                .filter(|(an, _)| an != "xmlns" && !an.starts_with("xmlns:"))
                .map(|(an, v)| match an.split_once(':') {
                    Some((p, l)) => (resolve(p), l.to_string(), v.clone()),
                    None => (String::new(), an.clone(), v.clone()),
                })
                .collect();
            let node = Node { ns, tag, attrs, text: None, children: Vec::new() };
            if self_close {
                match stack.last_mut() {
                    Some((parent, _)) => parent.children.push(node),
                    None => root = Some(node),
                }
            } else {
                stack.push((node, scope));
            }
            i += j;
        }
    }
    if !stack.is_empty() {
        return Err("the document ends inside an element".into());
    }
    root.ok_or_else(|| "no element found".into())
}

// ---------------------------------------------------------------------------
// the workbook
// ---------------------------------------------------------------------------

/// A shared or inline string: its `<t>`, or the `<t>` of its runs.
fn text_of_si(si: &Node) -> String {
    let mut out = String::new();
    for ch in &si.children {
        if ch.is("t") {
            out.push_str(ch.text.as_deref().unwrap_or(""));
        } else if ch.is("r") {
            for t in ch.children.iter().filter(|t| t.is("t")) {
                out.push_str(t.text.as_deref().unwrap_or(""));
            }
        }
    }
    out
}

fn ref_to_col(r: &str) -> i64 {
    let letters: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return -1;
    }
    letters.to_ascii_uppercase().bytes().fold(0i64, |n, c| n * 26 + (c as i64 - 64)) - 1
}

const DATE_BUILTIN: [i64; 31] = [14, 15, 16, 17, 18, 19, 20, 21, 22, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 45, 46, 47, 50, 51, 52, 53, 54, 55, 56, 57, 58];

fn is_date_format(code: &str) -> bool {
    let re1 = regex::Regex::new(r#""[^"]*"|\\.|\[[^\]]*\]"#).unwrap();
    let c = re1.replace_all(code, "");
    c.chars().any(|ch| "ymdhsYMDHS".contains(ch)) && !c.chars().any(|ch| "#0?".contains(ch))
}

/// Days from 0001-01-01 to the civil date (proleptic Gregorian).
fn civil(days: i64) -> (i64, i64, i64) {
    // days since 1970-01-01
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A date serial as the import writes it: the day, or the day and the time.
fn serial_to_text(v: f64, dt1904: bool) -> String {
    // the base day counted from 1970-01-01
    let base = if dt1904 { -24_107 } else { -25_569 };
    let us = (v * 86_400e6).round_ties_even();
    if !us.is_finite() || us.abs() > 1e18 {
        return cell_str(&serde_json::json!(v));
    }
    let us = us as i64;
    let (days, rem) = (us.div_euclid(86_400_000_000), us.rem_euclid(86_400_000_000));
    let (y, m, d) = civil(base + days);
    if !(1..=9999).contains(&y) {
        return cell_str(&serde_json::json!(v));
    }
    if v == v.trunc() {
        return format!("{y:04}-{m:02}-{d:02}");
    }
    let secs = rem / 1_000_000;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

fn xml_of(zip: &Zip, part: &str, what: impl Fn(String) -> String) -> Result<Node, ImportError> {
    parse_xml(&zip.read(part)?).map_err(|e| ImportError::Source(what(e)))
}

/// A sheet read: its rows (every cell as text), the workbook's sheet names, its name.
pub type Sheet = (Vec<Vec<String>>, Vec<String>, String);

/// One sheet's rows (every cell as text) with the workbook's sheet names and the name
/// of the sheet read. `sheet` is a sheet name or a 1-based number (default the first).
pub fn read_sheet(data: &[u8], sheet: Option<&Value>) -> Result<Sheet, ImportError> {
    if data.is_empty() {
        return fail("the .xlsx file is empty");
    }
    if data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        return fail("that is an old binary spreadsheet file (.xls) or a password-protected workbook - open it in your spreadsheet program and save it as .xlsx (or CSV), then import that");
    }
    let Some(zip) = Zip::open(data) else {
        return fail("that file is not an .xlsx workbook (it is not a zip package) - save the sheet as .xlsx or CSV");
    };
    if zip.entries.iter().map(|e| e.usize_).sum::<u64>() > MAX_UNPACKED {
        return fail("that workbook unpacks to more than 200 MB - it is refused");
    }
    if !zip.has("xl/workbook.xml") {
        return fail("that zip is not a spreadsheet workbook (no xl/workbook.xml)");
    }
    let wb = xml_of(&zip, "xl/workbook.xml", |e| format!("the workbook could not be read - {e}"))?;
    let mut rels: Vec<(String, String)> = Vec::new();
    if zip.has("xl/_rels/workbook.xml.rels") {
        let rr = xml_of(&zip, "xl/_rels/workbook.xml.rels", |e| format!("the workbook could not be read - {e}"))?;
        for r in &rr.children {
            rels.push((r.get("Id").unwrap_or("").into(), r.get("Target").unwrap_or("").into()));
        }
    }
    let rel = |id: &str| rels.iter().rev().find(|(i, _)| i == id).map(|(_, t)| t.clone()).filter(|t| !t.is_empty());
    let mut sheets: Vec<(String, String)> = Vec::new();
    if let Some(shs) = wb.find("sheets") {
        for (i, s) in shs.children.iter().enumerate() {
            let tgt = s.get_ns(NS_R, "id").and_then(rel).unwrap_or_else(|| format!("worksheets/sheet{}.xml", i + 1));
            let path = match tgt.strip_prefix('/') {
                Some(p) => p.to_string(),
                None => format!("xl/{tgt}"),
            };
            let name = s.get("name").filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| format!("Sheet{}", i + 1));
            sheets.push((name, path));
        }
    }
    if sheets.is_empty() {
        return fail("that workbook has no sheets");
    }
    let names: Vec<String> = sheets.iter().map(|s| s.0.clone()).collect();
    let mut pick = 0usize;
    let given = sheet.filter(|s| !s.is_null() && *s != &Value::String(String::new()));
    if let Some(sh) = given {
        let text = almostcam_engine::pipeline::py_str(sh);
        let as_number = match sh {
            Value::Bool(b) => Some(*b as i64),
            Value::Number(n) => n.as_i64(),
            Value::String(s) => {
                let t = s.trim();
                (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) && !names.contains(s)).then(|| t.parse().unwrap_or(i64::MAX))
            }
            _ => None,
        };
        if let Some(k) = as_number {
            if k < 1 || k as usize > sheets.len() {
                return fail(format!("sheet {text} does not exist - the workbook has {}: {}", sheets.len(), names.join(", ")));
            }
            pick = k as usize - 1;
        } else if let Some(i) = names.iter().position(|n| Value::String(n.clone()) == *sh) {
            pick = i;
        } else {
            return fail(format!("there is no sheet named '{text}' - the sheets are: {}", names.join(", ")));
        }
    }
    let (nm, path) = sheets[pick].clone();
    if !zip.has(&path) {
        return fail(format!("sheet '{nm}' is missing from the package"));
    }
    let mut sst: Vec<String> = Vec::new();
    if zip.has("xl/sharedStrings.xml") {
        let root = xml_of(&zip, "xl/sharedStrings.xml", |e| format!("the shared strings could not be read - {e}"))?;
        sst = root.children.iter().filter(|c| c.is("si")).map(text_of_si).collect();
    }
    let mut date_xf: Vec<usize> = Vec::new();
    if zip.has("xl/styles.xml")
        && let Ok(st) = parse_xml(&zip.read("xl/styles.xml")?)
    {
        let num = |v: Option<&str>| v.unwrap_or("0").trim().parse::<i64>();
        let mut custom: Vec<(i64, String)> = Vec::new();
        let mut ok = true;
        for f in st.find("numFmts").map(|n| n.children.as_slice()).unwrap_or(&[]) {
            match num(f.get("numFmtId")) {
                Ok(id) => custom.push((id, f.get("formatCode").unwrap_or("").into())),
                Err(_) => ok = false,
            }
        }
        for (i, xf) in st.find("cellXfs").map(|n| n.children.as_slice()).unwrap_or(&[]).iter().enumerate() {
            match num(xf.get("numFmtId")) {
                Ok(fid) => {
                    if let Some((_, code)) = custom.iter().rev().find(|(id, _)| *id == fid) {
                        if is_date_format(code) {
                            date_xf.push(i);
                        }
                    } else if DATE_BUILTIN.contains(&fid) {
                        date_xf.push(i);
                    }
                }
                Err(_) => ok = false,
            }
        }
        if !ok {
            date_xf.clear();
        }
    }
    let dt1904 = wb.find("workbookPr").and_then(|p| p.get("date1904")).is_some_and(|v| v == "1" || v == "true");
    let root = xml_of(&zip, &path, |e| format!("sheet '{nm}' could not be read - {e}"))?;
    let mut grid: BTreeMap<i64, BTreeMap<i64, String>> = BTreeMap::new();
    let mut maxr = 0i64;
    for row in root.find("sheetData").map(|n| n.children.as_slice()).unwrap_or(&[]) {
        let rn = row.get("r").and_then(|r| r.trim().parse::<i64>().ok()).filter(|r| *r != 0).unwrap_or(maxr + 1);
        maxr = maxr.max(rn);
        let mut ci = 0i64;
        for c in row.children.iter().filter(|c| c.is("c")) {
            let mut col = match c.get("r").filter(|r| !r.is_empty()) {
                Some(r) => ref_to_col(r),
                None => ci,
            };
            if col < 0 {
                col = ci;
            }
            ci = col + 1;
            let t = c.get("t").filter(|t| !t.is_empty()).unwrap_or("n");
            let v = c.find("v").and_then(|v| v.text.clone());
            let val = if t == "inlineStr" {
                c.find("is").map(text_of_si).unwrap_or_default()
            } else if let Some(v) = v {
                match t {
                    "s" => v.trim().parse::<usize>().ok().and_then(|k| sst.get(k).cloned()).unwrap_or_default(),
                    "str" | "e" | "d" => v,
                    "b" => if matches!(v.trim(), "1" | "true") { "TRUE" } else { "FALSE" }.into(),
                    _ => match v.trim().parse::<f64>() {
                        Ok(f) if !f.is_nan() => {
                            let style = c.get("s").and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(0);
                            if date_xf.contains(&style) { serial_to_text(f, dt1904) } else { cell_str(&serde_json::json!(f)) }
                        }
                        _ => v,
                    },
                }
            } else {
                String::new()
            };
            if col >= MAX_COLS as i64 {
                continue;
            }
            grid.entry(rn).or_default().insert(col, cell_str(&Value::String(val)));
        }
    }
    let Some(&last) = grid.keys().next_back() else {
        return fail(format!("sheet '{nm}' is empty"));
    };
    if last > (MAX_ROWS + 1000) as i64 {
        return fail(format!("sheet '{nm}' has {last} rows - this import reads at most {MAX_ROWS}"));
    }
    let ncol = grid.values().filter_map(|r| r.keys().next_back()).max().map(|m| m + 1).unwrap_or(0);
    let mut rows: Vec<Vec<String>> = (1..=last).map(|r| (0..ncol).map(|c| grid.get(&r).and_then(|g| g.get(&c)).cloned().unwrap_or_default()).collect()).collect();
    while rows.last().is_some_and(|r| r.iter().all(|c| c.trim().is_empty())) {
        rows.pop();
    }
    Ok((rows, names, nm))
}

/// Every part of a zip package (stored or deflated) as (name, bytes), in the package's
/// order; `None` when it is not a zip package or a part cannot be unpacked.
pub fn zip_members(data: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let zip = Zip::open(data)?;
    zip.entries.iter().map(|e| Some((e.name.clone(), zip.read(&e.name).ok()?))).collect()
}
