//! Importing a takeoff table (`POST /api/jobs/import_table`): a sheet of fittings pasted
//! as text (tab, comma, semicolon or bar separated), a JSON array of row objects or an
//! .xlsx file, read into a table; its columns given roles (guessed from the header words
//! or set by the person); each row built into one engine item and checked exactly as the
//! job checks an item. A row is OK (the engine can cut it), ASK (the engine asks first:
//! listed with its question, never switched) or ERROR (a sentence naming the row and the
//! cell). Nothing is guessed: a fitting word that is two fittings names both, a cell that
//! cannot be read is an error, never a zero. Every mapping decision is kept on the row.
//! Nothing is cut or saved here.

use almostcam_engine::fittings;
use almostcam_engine::job::{ErrorKind, Item, validate_item};
use almostcam_engine::pipeline::{blanks_for_item, py_str};
use almostcam_engine::standards::{Standards, truthy};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The most rows and columns a table may carry.
pub const MAX_ROWS: usize = 20000;
pub const MAX_COLS: usize = 200;
/// The size units a table may be written in: inches, millimetres, feet-inches.
pub const UNITS: [&str; 3] = ["in", "mm", "ftin"];

macro_rules! re {
    ($p:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($p).unwrap())
    }};
}

const NUM: &str = r"\d+(?:\.\d+)?|\.\d+";
const FRAC: &str = r"\d+\s*/\s*\d+";
const DIA_MARK: &str = r"(?:ø|Ø|⌀|dia\.?|diameter|round|rd|rnd|phi)";

/// Why a whole import is refused: the source cannot be read (the page's 400, "job"), or
/// the Python server's plain error (its 500).
#[derive(Debug, Clone, PartialEq)]
pub enum ImportError {
    Source(String),
    Server(String),
}

fn src_err<T>(m: impl Into<String>) -> Result<T, ImportError> {
    Err(ImportError::Source(m.into()))
}

/// One cell that cannot be read.
#[derive(Debug, Clone, PartialEq)]
pub struct CellError(pub String);

/// One row that cannot be built, and the column role it points at.
#[derive(Debug, Clone, PartialEq)]
struct RowError {
    msg: String,
    role: Option<&'static str>,
}

/// A table read from the source: one name per column, the cell rows, the file row
/// number of the first one.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub first_row: usize,
    pub has_header: bool,
    pub source: String,
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
}

/// Python's `str.isspace` for one character.
fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

fn py_split(s: &str) -> Vec<&str> {
    s.split(py_isspace).filter(|t| !t.is_empty()).collect()
}

/// Python's `str.splitlines()` (the line ends left off).
fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r'
                && let Some(&(_, '\n')) = it.peek()
            {
                it.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// The spreadsheet letter of column `i` (0 = A, 26 = AA).
pub fn col_letter(i: usize) -> String {
    let mut s = Vec::new();
    let mut i = i + 1;
    while i > 0 {
        let r = (i - 1) % 26;
        i = (i - 1) / 26;
        s.push(char::from(b'A' + r as u8));
    }
    s.iter().rev().collect()
}

/// One cell's text as the import reads it.
pub fn cell_str(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.is_finite() && f == f.trunc() && f.abs() < 1e15 {
                format!("{}", f as i64)
            } else {
                almostcam_engine::pyjson::float_repr(f)
            }
        }
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_strip(&s.replace('\u{a0}', " ")).to_string(),
        other => py_str(other),
    }
}

fn pad(rows: Vec<Vec<String>>) -> Result<Vec<Vec<String>>, ImportError> {
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    if n > MAX_COLS {
        return src_err(format!("the table has {n} columns - more than the {MAX_COLS} this import reads"));
    }
    Ok(rows
        .into_iter()
        .map(|mut r| {
            r.resize(n, String::new());
            r
        })
        .collect())
}

fn blank_row(r: &[String]) -> bool {
    !r.iter().any(|c| !py_strip(c).is_empty())
}

/// The separator of a pasted table: a tab when the first lines carry one, else the one
/// of `,` `;` `|` that gives the most, and the steadiest, count outside quotes.
fn sniff_delimiter(text: &str) -> char {
    let lines: Vec<&str> = py_splitlines(text).into_iter().take(25).filter(|l| !py_strip(l).is_empty()).collect();
    if lines.is_empty() {
        return ',';
    }
    if lines.iter().any(|l| l.contains('\t')) {
        return '\t';
    }
    let (mut best, mut best_score) = (',', -1i64);
    for d in [',', ';', '|'] {
        let counts: Vec<i64> = lines
            .iter()
            .map(|l| {
                let (mut q, mut n) = (false, 0);
                for ch in l.chars() {
                    if ch == '"' {
                        q = !q;
                    } else if ch == d && !q {
                        n += 1;
                    }
                }
                n
            })
            .collect();
        let max = counts.iter().copied().max().unwrap_or(0);
        if max == 0 {
            continue;
        }
        let steady = counts.iter().map(|c| counts.iter().filter(|x| *x == c).count()).max().unwrap_or(0) as i64;
        let score = steady * 1000 + max;
        if score > best_score {
            (best, best_score) = (d, score);
        }
    }
    best
}

/// Python's csv reader (quote `"`, doubled quotes, not strict), fed the text line by
/// line as `newline=""` splits it.
fn csv_records(text: &str, delim: char, skip_space: bool) -> Result<Vec<Vec<String>>, String> {
    #[derive(PartialEq, Clone, Copy)]
    enum St {
        StartRecord,
        StartField,
        InField,
        InQuoted,
        QuoteInQuoted,
        EatCrnl,
    }
    const LIMIT: usize = 131072;
    // the lines, each with its own line end (\r\n, \r or \n)
    let mut lines = Vec::new();
    let b = text.as_bytes();
    let (mut start, mut i) = (0, 0);
    while i < b.len() {
        if b[i] == b'\n' || b[i] == b'\r' {
            let end = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') { i + 2 } else { i + 1 };
            lines.push(&text[start..end]);
            start = end;
            i = end;
        } else {
            i += 1;
        }
    }
    if start < b.len() {
        lines.push(&text[start..]);
    }
    let mut out = Vec::new();
    let mut li = lines.into_iter();
    loop {
        let mut fields: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut flen = 0usize;
        let mut st = St::StartRecord;
        loop {
            let Some(line) = li.next() else {
                if flen != 0 || st == St::InQuoted {
                    fields.push(std::mem::take(&mut field));
                    out.push(fields);
                }
                return Ok(out);
            };
            // None = the end of the line
            for c in line.chars().map(Some).chain(std::iter::once(None)) {
                let nl = matches!(c, Some('\n' | '\r'));
                let save = |fields: &mut Vec<String>, field: &mut String, flen: &mut usize| {
                    fields.push(std::mem::take(field));
                    *flen = 0;
                };
                let add = |field: &mut String, flen: &mut usize, ch: char| -> Result<(), String> {
                    if *flen >= LIMIT {
                        return Err(format!("field larger than field limit ({LIMIT})"));
                    }
                    field.push(ch);
                    *flen += 1;
                    Ok(())
                };
                if st == St::StartRecord {
                    if c.is_none() {
                        continue;
                    } else if nl {
                        st = St::EatCrnl;
                        continue;
                    }
                    st = St::StartField;
                }
                match st {
                    St::StartField => {
                        if nl || c.is_none() {
                            save(&mut fields, &mut field, &mut flen);
                            st = if c.is_none() { St::StartRecord } else { St::EatCrnl };
                        } else if c == Some('"') {
                            st = St::InQuoted;
                        } else if c == Some(' ') && skip_space {
                        } else if c == Some(delim) {
                            save(&mut fields, &mut field, &mut flen);
                        } else {
                            add(&mut field, &mut flen, c.unwrap_or_default())?;
                            st = St::InField;
                        }
                    }
                    St::InField => {
                        if nl || c.is_none() {
                            save(&mut fields, &mut field, &mut flen);
                            st = if c.is_none() { St::StartRecord } else { St::EatCrnl };
                        } else if c == Some(delim) {
                            save(&mut fields, &mut field, &mut flen);
                            st = St::StartField;
                        } else {
                            add(&mut field, &mut flen, c.unwrap_or_default())?;
                        }
                    }
                    St::InQuoted => {
                        if let Some(ch) = c {
                            if ch == '"' {
                                st = St::QuoteInQuoted;
                            } else {
                                add(&mut field, &mut flen, ch)?;
                            }
                        }
                    }
                    St::QuoteInQuoted => {
                        if c == Some('"') {
                            add(&mut field, &mut flen, '"')?;
                            st = St::InQuoted;
                        } else if c == Some(delim) {
                            save(&mut fields, &mut field, &mut flen);
                            st = St::StartField;
                        } else if nl || c.is_none() {
                            save(&mut fields, &mut field, &mut flen);
                            st = if c.is_none() { St::StartRecord } else { St::EatCrnl };
                        } else {
                            add(&mut field, &mut flen, c.unwrap_or_default())?;
                            st = St::InField;
                        }
                    }
                    St::EatCrnl => {
                        if c.is_none() {
                            st = St::StartRecord;
                        } else if !nl {
                            return Err("new-line character seen in unquoted field - do you need to open the file with newline=''?".into());
                        }
                    }
                    St::StartRecord => {}
                }
            }
            if st == St::StartRecord {
                break;
            }
        }
        out.push(fields);
    }
}

/// The cell rows of a pasted table (every cell trimmed), or why it cannot be read.
pub fn read_records(text: &str) -> Result<Vec<Vec<String>>, ImportError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if py_strip(text).is_empty() {
        return src_err("there is nothing to import - the text is empty");
    }
    if text.chars().take(4096).any(|c| c == '\0') {
        return src_err("that file is binary, not a text table - save the sheet as CSV or as .xlsx and import that");
    }
    let delim = sniff_delimiter(text);
    let rows = csv_records(text, delim, delim != '\t').map_err(|e| ImportError::Source(format!("the table text could not be split into cells - {e}")))?;
    Ok(rows.into_iter().map(|r| r.iter().map(|c| cell_str(&Value::String(c.clone()))).collect()).collect())
}

/// Whether the first row is the header: `None` = decide by its words ("auto").
fn header_mode(v: Option<&Value>) -> Option<bool> {
    match v {
        None => None,
        Some(Value::String(s)) if s == "auto" => None,
        Some(v) => Some(truthy(Some(v))),
    }
}

/// A pasted table.
pub fn parse_text(text: &str, header: Option<bool>) -> Result<Table, ImportError> {
    let mut rows = read_records(text)?;
    while rows.last().is_some_and(|r| blank_row(r)) {
        rows.pop();
    }
    if rows.is_empty() {
        return src_err("there is nothing to import - no rows");
    }
    table_from_rows(rows, header, "text", Vec::new(), None)
}

fn table_from_rows(rows: Vec<Vec<String>>, header: Option<bool>, source: &str, sheets: Vec<String>, sheet: Option<String>) -> Result<Table, ImportError> {
    // leading blank rows are skipped, the file row numbers stay true
    let lead = rows.iter().take_while(|r| blank_row(r)).count();
    let rows: Vec<Vec<String>> = rows.into_iter().skip(lead).collect();
    if rows.is_empty() {
        return src_err("there is nothing to import - no rows");
    }
    let rows = pad(rows)?;
    if rows.len() > MAX_ROWS + 1 {
        return src_err(format!("the table has {} rows - this import reads at most {MAX_ROWS}; split the sheet", rows.len()));
    }
    let has = header.unwrap_or_else(|| rows[0].iter().any(|c| guess_role(c).is_some()));
    let (names, body, first) = if has {
        let names = rows[0].iter().enumerate().map(|(i, c)| if c.is_empty() { format!("Column {}", col_letter(i)) } else { c.clone() }).collect();
        (names, rows[1..].to_vec(), lead + 2)
    } else {
        ((0..rows[0].len()).map(|i| format!("Column {}", col_letter(i))).collect(), rows, lead + 1)
    };
    Ok(Table { header: names, rows: body, first_row: first, has_header: has, source: source.into(), sheets, sheet })
}

/// A JSON takeoff: an array of row objects (or an object holding one under `rows`,
/// `items`, `data` or `takeoff`); the columns are the keys in the order first met.
pub fn parse_json(data: &Value) -> Result<Table, ImportError> {
    let parsed;
    let mut data = match data {
        Value::String(t) => {
            let t = t.strip_prefix('\u{feff}').unwrap_or(t);
            parsed = serde_json::from_str::<Value>(t).map_err(|e| ImportError::Source(format!("that is not valid JSON - {e}")))?;
            &parsed
        }
        v => v,
    };
    if let Value::Object(o) = data
        && let Some(v) = ["rows", "items", "data", "takeoff"].iter().find_map(|k| o.get(*k).filter(|v| v.is_array()))
    {
        data = v;
    }
    let Some(list) = data.as_array() else {
        return src_err("a JSON takeoff must be an array of row objects [{\"Fitting\": \"Straight\", \"W\": 20, ...}, ...]");
    };
    if list.is_empty() {
        return src_err("there is nothing to import - the JSON array is empty");
    }
    let mut keys: Vec<String> = Vec::new();
    for (i, r) in list.iter().enumerate() {
        let Some(o) = r.as_object() else {
            let kind = match r {
                Value::Null => "NoneType",
                Value::Bool(_) => "bool",
                Value::Number(n) if n.is_f64() => "float",
                Value::Number(_) => "int",
                Value::String(_) => "str",
                _ => "list",
            };
            return src_err(format!("JSON element {} is not a row object (a set of named cells), it is {kind}", i + 1));
        };
        for k in o.keys() {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    if list.len() > MAX_ROWS {
        return src_err(format!("the JSON has {} rows - this import reads at most {MAX_ROWS}", list.len()));
    }
    let rows = list
        .iter()
        .map(|r| {
            keys.iter()
                .map(|k| match r.get(k) {
                    Some(v @ (Value::Object(_) | Value::Array(_))) => almostcam_engine::pyjson::dumps(v),
                    v => cell_str(v.unwrap_or(&Value::Null)),
                })
                .collect()
        })
        .collect();
    Ok(Table { header: keys, rows, first_row: 1, has_header: true, source: "json".into(), sheets: Vec::new(), sheet: None })
}

/// The request body read into a table: one of `text`, `xlsx_b64` or `json`.
pub fn parse_source(payload: &Map<String, Value>) -> Result<Table, ImportError> {
    let hdr = header_mode(payload.get("header"));
    if truthy(payload.get("xlsx_b64")) {
        let raw = crate::xlsx::b64decode_lenient(&py_str(&payload["xlsx_b64"]))?;
        let sheet = payload.get("sheet").filter(|v| !v.is_null());
        let (rows, sheets, name) = crate::xlsx::read_sheet(&raw, sheet)?;
        return table_from_rows(rows, hdr, "xlsx", sheets, Some(name));
    }
    if let Some(j) = payload.get("json").filter(|v| !v.is_null()) {
        return parse_json(j);
    }
    if let Some(Value::String(text)) = payload.get("text") {
        let s = text.trim_start_matches('\u{feff}').trim_start_matches(py_isspace);
        if (s.starts_with('[') || s.starts_with('{')) && payload.get("kind").and_then(Value::as_str) != Some("csv") && serde_json::from_str::<Value>(s).is_ok() {
            return parse_json(&Value::String(s.into()));
        }
        return parse_text(text, hdr);
    }
    src_err("nothing to import - give the table as text, an .xlsx file or a JSON array")
}

// ---------------------------------------------------------------------------
// column roles
// ---------------------------------------------------------------------------

/// Each column role and the name the window gives it.
pub const ROLE_LABEL: [(&str, &str); 29] = [
    ("fitting", "Fitting"),
    ("size", "Size"),
    ("w", "Width"),
    ("d", "Depth"),
    ("l", "Length"),
    ("dia", "Diameter"),
    ("w2", "Width 2"),
    ("d2", "Depth 2"),
    ("dia2", "Diameter 2"),
    ("qty", "Qty"),
    ("gauge", "Gauge"),
    ("material", "Material"),
    ("end_a", "End A"),
    ("end_b", "End B"),
    ("conn", "Connector"),
    ("seam", "Seam"),
    ("name", "Tag"),
    ("notes", "Notes"),
    ("throat", "Throat radius"),
    ("angle", "Angle"),
    ("offset", "Offset"),
    ("str", "STR"),
    ("bl", "Branch length"),
    ("drawing", "Drawing"),
    ("floor", "Floor"),
    ("system", "System"),
    ("change_order", "Change order"),
    ("user1", "User 1"),
    ("user2", "User 2"),
];

fn role_label(r: &str) -> &'static str {
    ROLE_LABEL.iter().find(|(k, _)| *k == r).map(|(_, l)| *l).unwrap_or("")
}

fn role_of(r: &str) -> Option<&'static str> {
    ROLE_LABEL.iter().find(|(k, _)| *k == r).map(|(k, _)| *k)
}

/// The header words of each role.
const SYN: [(&str, &[&str]); 29] = [
    ("fitting", &["fitting", "fittings", "type", "item", "description", "desc", "fitting type", "item type", "component", "part", "product", "item description"]),
    ("size", &["size", "sizes", "dimensions", "dimension", "dims", "dim", "duct size", "size in", "size wxd", "wxd", "w x d", "size w x d"]),
    ("w", &["w", "width", "wide", "size w", "w1", "width1", "width a", "a width", "duct width", "w in"]),
    ("d", &["d", "depth", "height", "h", "ht", "hgt", "size d", "size h", "d1", "depth1", "duct depth", "duct height", "d in", "deep"]),
    ("l", &["l", "length", "len", "joint", "joint length", "lg", "long", "length in", "run length", "overall length"]),
    ("dia", &["dia", "diameter", "dia in", "round", "round size", "diam", "dia1", "diameter1", "dia a", "o d", "od", "phi"]),
    ("w2", &["w2", "width2", "width 2", "end b width", "b width", "w b", "small w", "outlet w", "branch w", "branch width", "w out"]),
    ("d2", &["d2", "depth2", "depth 2", "h2", "height2", "height 2", "end b depth", "b depth", "d b", "small d", "outlet d", "branch d", "branch depth", "branch height", "d out"]),
    ("dia2", &["dia2", "diameter2", "diameter 2", "dia 2", "dia b", "small dia", "outlet dia", "branch dia", "branch diameter", "dia out", "diam2"]),
    ("qty", &["qty", "quantity", "count", "no", "number", "pcs", "pieces", "ea", "each", "qnty", "q ty", "req", "required"]),
    ("gauge", &["gauge", "ga", "gage", "gauge ga", "metal gauge", "thickness"]),
    ("material", &["material", "mat", "metal", "matl", "material type"]),
    ("end_a", &["end a", "end 1", "a end", "side a", "conn a", "connector a", "end a connector", "connection a", "enda"]),
    ("end_b", &["end b", "end 2", "b end", "side b", "conn b", "connector b", "end b connector", "connection b", "endb"]),
    ("conn", &["connector", "conn", "connection", "connections", "joint type", "end", "ends", "end type", "end connector", "connector type"]),
    ("seam", &["seam", "lock", "seam type", "lock type", "longitudinal seam", "long seam", "seam lock"]),
    ("name", &["tag", "mark", "name", "piece", "piece mark", "mark no", "id", "tag no", "tag number", "piece no", "ref", "reference", "item no", "item number", "label"]),
    ("notes", &["notes", "note", "special", "remarks", "remark", "comments", "comment", "special instructions", "instructions"]),
    ("throat", &["throat", "throat radius", "throat r", "radius", "rad", "r", "inside radius", "inner radius", "centerline radius"]),
    ("angle", &["angle", "ang", "deg", "degrees", "turn", "bend", "bend angle"]),
    ("offset", &["offset", "off", "jog", "rise", "drop", "offset in"]),
    ("str", &["str", "straight collar", "straight col", "collar straight"]),
    ("bl", &["bl", "branch length", "branch len", "branch l", "tap length"]),
    ("drawing", &["drawing", "dwg", "drawing no", "dwg no", "sheet", "sheet no", "drawing number", "sheet number"]),
    ("floor", &["floor", "level", "lvl", "flr", "floor level"]),
    ("system", &["system", "sys", "service", "system name"]),
    ("change_order", &["change order", "co", "co no", "change order no", "change order number", "c o"]),
    ("user1", &["user 1", "user1", "user field 1"]),
    ("user2", &["user 2", "user2", "user field 2"]),
];

/// A header or word as the import compares it: lower case, bracketed parts and
/// punctuation out, `&` read "and", single spaces.
pub fn norm_header(s: &str) -> String {
    let s = re!(r"\([^)]*\)|\[[^\]]*\]").replace_all(&s.to_lowercase(), " ").replace('&', " and ");
    let s = re!(r"[^a-z0-9]+").replace_all(&s, " ");
    py_split(&s).join(" ")
}

fn header_index() -> &'static HashMap<String, &'static str> {
    static IDX: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    IDX.get_or_init(|| {
        let mut m = HashMap::new();
        for (role, words) in SYN {
            for w in words {
                m.entry(norm_header(w)).or_insert(role);
            }
        }
        m
    })
}

/// The role a header word names.
pub fn guess_role(header: &str) -> Option<&'static str> {
    header_index().get(&norm_header(header)).copied()
}

type Mapping = HashMap<&'static str, Option<usize>>;

fn guess_mapping(t: &Table) -> Mapping {
    let mut out: Mapping = ROLE_LABEL.iter().map(|(r, _)| (*r, None)).collect();
    if !t.has_header {
        return out;
    }
    for (i, h) in t.header.iter().enumerate() {
        if let Some(r) = guess_role(h)
            && out[r].is_none()
        {
            out.insert(r, Some(i));
        }
    }
    out
}

/// Python's `int()` of a column number.
fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::String(s) => {
            let t = py_strip(s).replace('_', "");
            if t.is_empty() || py_strip(s).starts_with('_') || py_strip(s).ends_with('_') || py_strip(s).contains("__") {
                return None;
            }
            t.parse().ok()
        }
        _ => None,
    }
}

/// (the mapping used, who set each role - "guess", "user" or "none" - and the guess).
fn resolve_mapping(t: &Table, user: Option<&Value>) -> Result<(Mapping, HashMap<&'static str, &'static str>, Mapping), ImportError> {
    let guess = guess_mapping(t);
    let mut used = guess.clone();
    let mut who: HashMap<&'static str, &'static str> = ROLE_LABEL.iter().map(|(r, _)| (*r, if guess[r].is_some() { "guess" } else { "none" })).collect();
    let ncol = t.header.len();
    if let Some(user) = user.filter(|u| truthy(Some(u))) {
        let Some(user) = user.as_object() else {
            return src_err("the mapping must be a set of role -> column number");
        };
        for (r, v) in user {
            let Some(r) = role_of(r) else {
                return src_err(format!("'{r}' is not a column role - the roles are: {}", ROLE_LABEL.iter().map(|(r, _)| *r).collect::<Vec<_>>().join(", ")));
            };
            if v.is_null() || v == &json!("") || v == &json!(false) {
                used.insert(r, None);
                who.insert(r, "user");
                continue;
            }
            let Some(i) = py_int(v) else {
                return src_err(format!("the column for {} must be a column number, not {}", role_label(r), crate::designer::py_repr(v)));
            };
            if i < 0 || i as usize >= ncol {
                return src_err(format!("the column for {} is {i} but the table has columns 0..{}", role_label(r), ncol as i64 - 1));
            }
            used.insert(r, Some(i as usize));
            who.insert(r, "user");
        }
    }
    Ok((used, who, guess))
}

// ---------------------------------------------------------------------------
// numbers and size cells
// ---------------------------------------------------------------------------

fn clean_marks(s: &str) -> String {
    s.replace(['\u{2033}', '\u{201d}', '\u{201c}'], "\"")
        .replace(['\u{2032}', '\u{2019}', '\u{2018}'], "'")
        .replace('\u{d7}', "x")
        .replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-")
        .replace('\u{bd}', " 1/2")
        .replace('\u{bc}', " 1/4")
        .replace('\u{be}', " 3/4")
        .replace('\u{215b}', " 1/8")
        .replace('\u{215c}', " 3/8")
        .replace('\u{215d}', " 5/8")
        .replace('\u{215e}', " 7/8")
        .replace('\u{a0}', " ")
        .replace("inches", "\"")
        .replace("inch", "\"")
}

/// Python's `float()` of a number the patterns above matched (the digits of any script read as
/// their values).
fn fnum(s: &str) -> f64 {
    let t: String = s.chars().filter(|c| !py_isspace(*c)).map(|c| c.to_digit(10).and_then(|d| char::from_digit(d, 10)).unwrap_or(c)).collect();
    t.parse().unwrap_or(f64::NAN)
}

fn frac(s: &str) -> Result<f64, CellError> {
    let parts: Vec<&str> = re!(r"\s*/\s*").split(s).collect();
    let (a, b) = (fnum(parts[0]), fnum(parts[1]));
    if b == 0.0 {
        return Err(CellError(format!("'{s}' divides by zero")));
    }
    Ok(a / b)
}

fn full<'a>(re: &Regex, s: &'a str) -> Option<regex::Captures<'a>> {
    re.captures(s).filter(|c| c.get(0).is_some_and(|m| m.start() == 0 && m.end() == s.len()))
}

fn inches_part(s: &str, text: &str) -> Result<f64, CellError> {
    let s = py_strip(py_strip(s).trim_matches('"'));
    if s.is_empty() {
        return Ok(0.0);
    }
    if let Some(m) = full(re!(&format!(r"^(?:(?:({NUM})(?:\s*-\s*|\s+))?({FRAC}))$")), s) {
        return Ok(m.get(1).map(|g| fnum(g.as_str())).unwrap_or(0.0) + frac(&m[2])?);
    }
    if full(re!(&format!(r"^(?:{NUM})$")), s).is_some() {
        return Ok(fnum(s));
    }
    Err(CellError(format!("'{text}' is not a measurement")))
}

/// One measurement in inches: 20, 20.5, 20-1/2, 20 1/2, 1/2, 20", 4' 11, 4'-11",
/// 4' 11-1/2", 4'; in feet-inches mode "4 11" is feet then inches; in millimetres a
/// bare number is millimetres (a number with the feet mark is always feet-inches).
pub fn parse_dim(text: &str, units: &str) -> Result<f64, CellError> {
    if !UNITS.contains(&units) {
        return Err(CellError(format!("units '{units}' are not inches, mm or feet-inches")));
    }
    let cleaned = clean_marks(text);
    let raw = py_strip(&cleaned);
    if raw.is_empty() {
        return Err(CellError("the cell is empty".into()));
    }
    let mut s = if full(re!(r"^\d+,\d+$"), raw).is_some() { raw.replace(',', ".") } else { raw.to_string() };
    if s.starts_with('-') {
        return Err(CellError(format!("'{raw}' is negative")));
    }
    if units == "mm" {
        s = py_strip(&s.replace("mm", "").replace("MM", "")).to_string();
    }
    if let Some((feet, inch)) = s.split_once('\'') {
        let feet = py_strip(feet);
        if full(re!(&format!(r"^(?:{NUM})$")), feet).is_none() {
            return Err(CellError(format!("'{raw}' is not a feet-inches measurement")));
        }
        let inch = py_strip(py_strip(inch).trim_start_matches('-'));
        return Ok(fnum(feet) * 12.0 + inches_part(inch, raw)?);
    }
    if units == "mm" {
        if full(re!(&format!(r"^(?:{NUM})$")), &s).is_some() {
            return Ok(almostcam_engine::nest::py_round(fnum(&s) / 25.4, 4));
        }
        return Err(CellError(format!("'{raw}' is not a number in millimetres")));
    }
    if units == "ftin"
        && let Some(m) = full(re!(&format!(r#"^(?:({NUM})\s+(\d+(?:\.\d+)?)(?:\s*-?\s*({FRAC}))?"?)$"#)), &s)
        && fnum(&m[1]) == fnum(&m[1]).trunc()
    {
        let inches = fnum(&m[2]) + if let Some(f) = m.get(3) { frac(f.as_str())? } else { 0.0 };
        return Ok(fnum(&m[1]) * 12.0 + inches);
    }
    inches_part(s.trim_end_matches('"'), raw)
}

/// A size read off a size cell: the dimensions it names, in the order it names them.
pub type Size = Vec<(&'static str, f64)>;

fn size_err(raw: &str) -> CellError {
    CellError(format!("size '{raw}' is not a size I can read - use WxD (20x12), WxDxL (20x12x59), WxD-WxD (20x12-16x10) or a diameter (12 dia)"))
}

fn split_x(s: &str) -> Vec<&str> {
    re!(r"\s*[xX*]\s*").split(s).collect()
}

/// A whole size cell in inches: 20x12, 20 x 12 x 59, 20"x12", 20x12-16x10, 12 dia, ø12,
/// 12"ø, 20-1/2 x 12, 4' 11 x 12, a square-to-round 20x12 to 12 dia; a lone number is
/// `single`.
pub fn parse_size(text: &str, units: &str) -> Result<Size, CellError> {
    let cleaned = clean_marks(text);
    let raw = py_strip(&cleaned);
    if raw.is_empty() {
        return Err(CellError("the size cell is empty".into()));
    }
    let s = raw;
    let has_x = |t: &str| t.contains(['x', 'X']);
    // a diameter mark before or after the number
    let m = full(re!(&format!(r"^(?i:{DIA_MARK}\s*(.+?))$")), s).or_else(|| full(re!(&format!(r#"^(?i:(.+?)\s*"?\s*{DIA_MARK})$"#)), s));
    if let Some(m) = m
        && !has_x(&m[1])
    {
        return match parse_dim(&m[1], units) {
            Ok(v) => Ok(vec![("dia", v)]),
            Err(e) => split_reducing(s, units).ok_or(e),
        };
    }
    // a diameter with a length: 12 dia x 48
    let m = full(re!(&format!(r"^(?i:{DIA_MARK}\s*(.+?)\s*[xX*]\s*(.+))$")), s).or_else(|| full(re!(&format!(r#"^(?i:(.+?)\s*"?\s*{DIA_MARK}\s*[xX*]\s*(.+))$"#)), s));
    if let Some(m) = m
        && !has_x(&m[1])
    {
        let both = parse_dim(&m[1], units).and_then(|d| Ok(vec![("dia", d), ("l", parse_dim(&m[2], units)?)]));
        return match both {
            Ok(v) => Ok(v),
            Err(e) => split_reducing(s, units).ok_or(e),
        };
    }
    // square to round: 20x12 to 12 dia, 20x12-12 dia, 20x12>ø12 x 30
    if let Some(m) = full(re!(&format!(r#"^(?i:(.+?[xX*].+?)\s*(?:-|to|>>|>|->|→)\s*(?:{DIA_MARK}\s*({NUM})|({NUM})\s*"?\s*{DIA_MARK})(?:\s*[xX*]\s*(.+))?)$"#)), s) {
        let wd = split_x(&m[1]);
        if wd.len() == 2 {
            let mut out = vec![("w", parse_dim(wd[0], units)?), ("d", parse_dim(wd[1], units)?), ("dia", parse_dim(m.get(2).or(m.get(3)).map(|g| g.as_str()).unwrap_or(""), units)?)];
            if let Some(l) = m.get(4) {
                out.push(("l", parse_dim(l.as_str(), units)?));
            }
            return Ok(out);
        }
    }
    let parts = split_x(s);
    if parts.len() == 1 {
        if s.contains('-')
            && let Some(alt) = split_reducing(s, units)
        {
            return Ok(alt);
        }
        return parse_dim(s, units).map(|v| vec![("single", v)]).map_err(|_| size_err(raw));
    }
    let vals: Result<Vec<f64>, CellError> = parts.iter().map(|p| parse_dim(p, units)).collect();
    let Ok(vals) = vals else {
        return split_reducing(s, units).ok_or_else(|| size_err(raw));
    };
    match vals.len() {
        2 => Ok(vec![("w", vals[0]), ("d", vals[1])]),
        3 => Ok(vec![("w", vals[0]), ("d", vals[1]), ("l", vals[2])]),
        n => split_reducing(s, units).ok_or_else(|| CellError(format!("size '{raw}' has {n} numbers - a size is WxD, WxDxL or WxD-WxD"))),
    }
}

/// 20x12-16x10 (or "to", ">", ">>") read as the two ends; every hyphen is tried and
/// exactly one split must read. A round reducer: 14-10 dia.
fn split_reducing(s: &str, units: &str) -> Option<Size> {
    let s2 = re!(r"(?i:\s*(?:to|>>|>|->|→)\s*)").replace_all(s, " - ").into_owned();
    let mut cands = Vec::new();
    for (i, _) in s2.match_indices('-') {
        let (left, right) = (&s2[..i], &s2[i + 1..]);
        let (lp, rp) = (split_x(py_strip(left)), split_x(py_strip(right)));
        if lp.len() != 2 || !(rp.len() == 2 || rp.len() == 3) {
            continue;
        }
        let (Ok(lv), Ok(rv)) = (lp.iter().map(|p| parse_dim(p, units)).collect::<Result<Vec<_>, _>>(), rp.iter().map(|p| parse_dim(p, units)).collect::<Result<Vec<_>, _>>()) else {
            continue;
        };
        let mut r = vec![("w", lv[0]), ("d", lv[1]), ("w2", rv[0]), ("d2", rv[1])];
        if rv.len() == 3 {
            r.push(("l", rv[2]));
        }
        cands.push(r);
    }
    if cands.is_empty()
        && let Some(m) = full(re!(&format!(r"^(?i:(.+?)\s*-\s*(.+?)\s*{DIA_MARK}(?:\s*[xX*]\s*(.+))?)$")), py_strip(&s2))
    {
        let mut out = vec![("dia", parse_dim(&m[1], units).ok()?), ("dia2", parse_dim(&m[2], units).ok()?)];
        if let Some(l) = m.get(3) {
            out.push(("l", parse_dim(l.as_str(), units).ok()?));
        }
        return Some(out);
    }
    if cands.len() == 1 { cands.pop() } else { None }
}

// ---------------------------------------------------------------------------
// gauge, material, connector and seam words
// ---------------------------------------------------------------------------

/// A gauge cell: 26, "24 ga", "ga 22", "no 20".
pub fn parse_gauge(text: &str) -> Result<String, CellError> {
    let s = norm_header(&re!(r"(\d)([A-Za-z])").replace_all(text, "$1 $2"));
    match full(re!(r"^(?:(?:ga |gauge |no )?(\d{1,2})(?: ga| gauge| gage)?)$"), &s) {
        Some(m) => Ok((fnum(&m[1]) as i64).to_string()),
        None => Err(CellError(format!("gauge '{text}' is not a gauge number (like 26 or '24 ga')"))),
    }
}

const MAT_SYN: &[(&str, &str)] = &[
    ("galvanized", "galvanized"),
    ("galv", "galvanized"),
    ("gal", "galvanized"),
    ("gi", "galvanized"),
    ("g90", "galvanized"),
    ("g60", "galvanized"),
    ("galvanised", "galvanized"),
    ("galv steel", "galvanized"),
    ("galvanized steel", "galvanized"),
    ("stainless", "stainless"),
    ("ss", "stainless"),
    ("stainless steel", "stainless"),
    ("304", "stainless"),
    ("316", "stainless"),
    ("304 ss", "stainless"),
    ("316 ss", "stainless"),
    ("s s", "stainless"),
    ("black iron", "black_iron"),
    ("bi", "black_iron"),
    ("black", "black_iron"),
    ("carbon steel", "black_iron"),
    ("black steel", "black_iron"),
    ("aluminum", "aluminum"),
    ("aluminium", "aluminum"),
    ("alum", "aluminum"),
    ("al", "aluminum"),
];

/// The connector words a table may use (the port leaves out a word that names a
/// product: its connector is not in the port's standards).
const END_SYN: &[(&str, &str)] = &[
    ("s and d", "s_and_drive"),
    ("sd", "s_and_drive"),
    ("s d", "s_and_drive"),
    ("slip and drive", "s_and_drive"),
    ("slip drive", "s_and_drive"),
    ("s and d cleat", "s_and_drive"),
    ("slip and drive cleat", "s_and_drive"),
    ("drive", "drive"),
    ("drive cleat", "drive"),
    ("slip", "s_slip"),
    ("s slip", "s_slip"),
    ("bar slip", "bar_slip"),
    ("tdc", "tdc"),
    ("tdf", "tdf"),
    ("tdc flange", "tdc"),
    ("tdf flange", "tdf"),
    ("raw", "raw"),
    ("none", "raw"),
    ("plain", "raw"),
    ("bare", "raw"),
    ("flange out", "flange_out"),
    ("flange", "flange_out"),
    ("flange in", "flange_in"),
    ("crimp", "crimp"),
    ("crimped", "crimp"),
    ("pocket", "pocket_lock"),
    ("hammer lock", "hammer_lock"),
    ("hem", "hem_half"),
    ("angle flange", "flange_angle"),
    ("lap weld", "lap_weld"),
];

const SEAM_SYN: [(&str, &str); 22] = [
    ("pittsburgh", "pittsburgh"),
    ("pitts", "pittsburgh"),
    ("pgh", "pittsburgh"),
    ("pitt", "pittsburgh"),
    ("pittsburg", "pittsburgh"),
    ("big pitts", "lg_pittsburgh"),
    ("large pittsburgh", "lg_pittsburgh"),
    ("lg pittsburgh", "lg_pittsburgh"),
    ("lg pitts", "lg_pittsburgh"),
    ("button punch", "button_punch"),
    ("bp", "button_punch"),
    ("button", "button_punch"),
    ("snap button", "button_punch"),
    ("grooved", "grooved"),
    ("groove", "grooved"),
    ("grooved seam", "grooved"),
    ("butt weld", "butt_weld"),
    ("butt", "butt_weld"),
    ("welded", "butt_weld"),
    ("lap weld", "lap_weld"),
    ("open", "open"),
    ("none", "open"),
];

const SEAM_SYN_MORE: [(&str, &str); 2] = [("sq2r half lap", "sq2r_half_lap"), ("half lap", "sq2r_half_lap")];

fn syn<'a>(table: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    if key.is_empty() {
        return None;
    }
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn std_keys(std: &Standards, table: &str) -> Vec<String> {
    std.data.get(table).and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// The entries of a standards table a row may name (not `_` notes, not hidden), sorted.
fn known_keys(std: &Standards, table: &str) -> Vec<String> {
    let mut k: Vec<String> = std
        .data
        .get(table)
        .and_then(Value::as_object)
        .map(|o| o.iter().filter(|(k, v)| !k.starts_with('_') && !(v.is_object() && truthy(v.get("hidden")))).map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();
    k.sort();
    k
}

fn word_lookup(text: &str, table_syn: &[(&str, &str)], std: &Standards, table: &str, what: &str) -> Result<String, CellError> {
    let key = norm_header(text);
    if key.is_empty() {
        return Err(CellError(format!("the {what} cell is empty")));
    }
    let under = key.replace(' ', "_");
    if std_keys(std, table).contains(&under) && !under.starts_with('_') {
        return Ok(under);
    }
    if let Some(v) = syn(table_syn, &key) {
        return Ok(v.into());
    }
    Err(CellError(format!("{what} '{text}' is not one I know - the known {what}s are: {}", known_keys(std, table).join(", "))))
}

/// A material cell: a key of the standards' materials, or a shop word for one.
pub fn parse_material(text: &str, std: &Standards) -> Result<String, CellError> {
    let key = norm_header(text);
    let mut known: Vec<String> = std_keys(std, "materials").into_iter().filter(|k| !k.starts_with('_')).collect();
    known.sort();
    if known.is_empty() {
        known = ["aluminum", "black_iron", "galvanized", "stainless"].map(String::from).to_vec();
    }
    let under = key.replace(' ', "_");
    if known.contains(&under) {
        return Ok(under);
    }
    if let Some(v) = syn(MAT_SYN, &key) {
        return Ok(v.into());
    }
    Err(CellError(format!("material '{text}' is not one I know - the known materials are: {}", known.join(", "))))
}

/// A connector cell.
pub fn parse_end(text: &str, std: &Standards) -> Result<String, CellError> {
    word_lookup(text, END_SYN, std, "ends", "connector")
}

/// A seam cell.
pub fn parse_seam(text: &str, std: &Standards) -> Result<String, CellError> {
    let all: Vec<(&str, &str)> = SEAM_SYN.iter().chain(&SEAM_SYN_MORE).copied().collect();
    word_lookup(text, &all, std, "seams", "seam")
}

// ---------------------------------------------------------------------------
// the fitting words
// ---------------------------------------------------------------------------

type WordIndex = Vec<(String, Vec<String>)>;

fn word_index() -> &'static (WordIndex, WordIndex) {
    static IDX: OnceLock<(WordIndex, WordIndex)> = OnceLock::new();
    IDX.get_or_init(|| {
        let (mut exact, mut generic): (WordIndex, WordIndex) = (Vec::new(), Vec::new());
        let add = |idx: &mut WordIndex, w: &str, t: &str| {
            let k = norm_header(w);
            match idx.iter_mut().find(|(x, _)| *x == k) {
                Some((_, v)) => v.push(t.into()),
                None => idx.push((k, vec![t.into()])),
            }
        };
        for f in fittings::table() {
            let t = f["type"].as_str().unwrap_or("");
            for w in f["words"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                add(&mut exact, w, t);
            }
            for w in f["generic"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                add(&mut generic, w, t);
            }
        }
        (exact, generic)
    })
}

fn lookup<'a>(idx: &'a WordIndex, k: &str) -> Option<&'a Vec<String>> {
    idx.iter().find(|(x, _)| x == k).map(|(_, v)| v)
}

fn dedupe(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

fn spec(t: &str) -> &'static Map<String, Value> {
    fittings::by_type(t).expect("a fitting of the table")
}

fn words0(f: &Map<String, Value>) -> String {
    ["words", "generic"]
        .iter()
        .find_map(|k| f.get(*k).and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str))
        .or_else(|| f.get("label").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

/// The fitting names the window lists, one per fitting.
pub fn known_names() -> Vec<String> {
    fittings::table().iter().map(|f| f["label"].as_str().unwrap_or("").to_string()).collect()
}

fn known_sentence() -> String {
    format!(
        "the fittings I know are: {}.",
        fittings::table().iter().filter_map(Value::as_object).map(|f| format!("{} ('{}')", f["label"].as_str().unwrap_or(""), words0(f))).collect::<Vec<_>>().join("; ")
    )
}

/// The angle written into a fitting cell ("90 elbow", "45°", "30 deg"): its place in
/// the (lower-case) text and its value.
fn angle_in(s: &str) -> Option<(usize, usize, f64)> {
    let re = re!(r"^(\d{1,3}(?:\.\d+)?)\s*(?:°|deg\w*|d\b)");
    let digit = re!(r"^\d$");
    let mut prev: Option<char> = None;
    for (i, c) in s.char_indices() {
        if !prev.is_some_and(|p| p == '.' || digit.is_match(p.encode_utf8(&mut [0; 4])))
            && let Some(m) = re.captures(&s[i..])
        {
            return Some((i, i + m[0].len(), fnum(&m[1])));
        }
        prev = Some(c);
    }
    None
}

/// A fitting cell read as (the engine type, an angle the cell carries, how it was
/// read); a word that is no fitting or two fittings is a [`CellError`]. `shape` (round
/// or rect, from the row's sizes) narrows a short word several fittings share.
pub fn resolve_fitting(cell: &str, shape: Option<&str>) -> Result<(String, Option<f64>, String), CellError> {
    let raw = py_strip(cell);
    if raw.is_empty() {
        return Err(CellError("the fitting cell is empty - write what the piece is (straight, elbow, transition ...)".into()));
    }
    let mut s = clean_marks(raw);
    let mut angle = None;
    let low = s.to_lowercase();
    if let Some((a, b, v)) = angle_in(&low) {
        angle = Some(v);
        // the place in the lower-case text, taken off the text as written
        let (ca, cb) = (low[..a].chars().count(), low[..b].chars().count());
        let chars: Vec<char> = s.chars().collect();
        s = format!("{} {}", chars[..ca.min(chars.len())].iter().collect::<String>(), chars[cb.min(chars.len())..].iter().collect::<String>());
    }
    let mut key = norm_header(&s);
    if angle.is_none() {
        let low = s.to_lowercase();
        let toks = py_split(&low);
        let is_num = |t: &str| full(re!(r"^\d{1,2}(?:\.\d{1,2})?$"), t).is_some();
        let nums: Vec<&str> = toks.iter().copied().filter(|t| is_num(t)).collect();
        let words: Vec<&str> = toks.iter().copied().filter(|t| !nums.contains(t)).collect();
        if nums.len() == 1 && !words.is_empty() && [5.0, 10.0, 11.25, 15.0, 22.5, 30.0, 45.0, 60.0, 75.0, 90.0].contains(&fnum(nums[0])) {
            angle = Some(fnum(nums[0]));
            key = norm_header(&words.join(" "));
        }
    }
    // a size written into the fitting cell is not read from there
    key = py_split(&key).into_iter().filter(|t| full(re!(r"^\d+(?:\.\d+)?(?:x\d+(?:\.\d+)?)*$"), t).is_none()).collect::<Vec<_>>().join(" ");
    if key.is_empty() {
        return Err(CellError(format!("'{raw}' names no fitting - write what the piece is (straight, elbow, transition ...)")));
    }
    let (exact, generic) = word_index();
    let mut cands = dedupe(lookup(exact, &key).cloned().unwrap_or_default());
    let mut how = "name".to_string();
    if cands.is_empty()
        && let Some(g) = lookup(generic, &key)
    {
        cands = dedupe(g.clone());
        how = "short word".into();
    }
    if cands.is_empty() {
        // the longest known phrase inside the cell, on word boundaries
        let (mut best, mut best_len, mut found): (Option<&str>, usize, Vec<String>) = (None, 0, Vec::new());
        let padded = format!(" {key} ");
        for src in [exact, generic] {
            for (w, types) in src {
                if padded.contains(&format!(" {w} ")) {
                    let n = py_split(w).len();
                    if n > best_len {
                        (best, best_len, found) = (Some(w.as_str()), n, types.clone());
                    } else if n == best_len && best != Some(w.as_str()) {
                        found.extend(types.iter().cloned());
                    }
                }
            }
        }
        if !found.is_empty() {
            cands = dedupe(found);
            how = "name in the text".into();
        }
    }
    if cands.is_empty() {
        let toks = py_split(&key);
        for nb in fittings::not_built() {
            if toks.contains(&nb) {
                return Err(CellError(format!("fitting '{raw}' is not one a table row can build yet ({nb}) - {}", known_sentence())));
            }
        }
        return Err(CellError(format!("fitting '{raw}' is not a name I know - {}", known_sentence())));
    }
    if cands.len() > 1
        && let Some(shape) = shape
    {
        let narrowed: Vec<String> = cands.iter().filter(|t| spec(t).get("shape").and_then(Value::as_str) == Some(shape)).cloned().collect();
        if !narrowed.is_empty() {
            cands = narrowed;
            how = format!("{how} + {shape} sizes");
        }
    }
    if cands.len() > 1 {
        let labs = cands.iter().take(3).map(|t| format!("'{}'", spec(t)["label"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(" and ");
        let f0 = spec(&cands[0]);
        let eg = f0.get("words").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).or_else(|| f0["label"].as_str()).unwrap_or("");
        return Err(CellError(format!("fitting '{raw}' could be {labs} - write which one (for example '{eg}')")));
    }
    Ok((cands.remove(0), angle, how))
}

// ---------------------------------------------------------------------------
// building the rows
// ---------------------------------------------------------------------------

struct Ctx<'a> {
    table: &'a Table,
    mapping: &'a Mapping,
    who: &'a HashMap<&'static str, &'static str>,
}

impl Ctx<'_> {
    fn col(&self, role: &str) -> Option<usize> {
        self.mapping.get(role).copied().flatten()
    }

    fn cell<'r>(&self, row: &'r [String], role: &str) -> Option<&'r str> {
        let i = self.col(role)?;
        row.get(i).map(String::as_str).filter(|v| !py_strip(v).is_empty())
    }

    fn decision(&self, role: &str, label: Option<&str>) -> String {
        let lab = label.unwrap_or_else(|| role_label(role));
        let Some(i) = self.col(role) else {
            return format!("{lab}: no column");
        };
        let hdr = if self.table.has_header { self.table.header[i].as_str() } else { "" };
        let mut base = format!("{lab} from column {}", col_letter(i));
        if !hdr.is_empty() && !hdr.starts_with("Column ") {
            base += &format!(" '{hdr}'");
        }
        if self.who.get(role) == Some(&"user") {
            base += " (set by you)";
        }
        base
    }
}

fn row_shape(vals: &[(&str, f64)]) -> Option<&'static str> {
    let has = |k: &str| vals.iter().any(|(x, _)| *x == k);
    if has("dia") && !has("w") && !has("d") {
        Some("round")
    } else if has("w") && has("d") && !has("dia") {
        Some("rect")
    } else {
        None
    }
}

fn set_nested(item: &mut Item, target: &str, value: Value) {
    match target.strip_prefix("fit.") {
        Some(k) => {
            let fp = item.entry("fit_params").or_insert_with(|| json!({}));
            if let Some(o) = fp.as_object_mut() {
                o.insert(k.into(), value);
            }
        }
        None => {
            item.insert(target.into(), value);
        }
    }
}

fn read_qty(text: Option<&str>) -> Result<i64, CellError> {
    let Some(text) = text else { return Ok(1) };
    let s = norm_header(text);
    let n = match full(re!(r"^(\d+)(?: ea| pcs| pc| each)?$"), &s) {
        Some(m) => fnum(&m[1]) as i64,
        None => {
            let f: f64 = py_strip(&text.replace(',', "")).parse().map_err(|_| CellError(format!("quantity '{text}' is not a whole number")))?;
            if f != f.trunc() {
                return Err(CellError(format!("quantity '{text}' is not a whole number")));
            }
            f as i64
        }
    };
    if n < 1 {
        return Err(CellError(format!("quantity '{text}' must be 1 or more")));
    }
    if n > 9999 {
        return Err(CellError(format!("quantity {n} is more than 9999 - check the cell")));
    }
    Ok(n)
}

fn arr<'a>(f: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    f.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

const DIMS: [&str; 7] = ["w", "d", "l", "dia", "w2", "d2", "dia2"];
const ELBOWS: [&str; 5] = ["radius_elbow", "elbow_sq_throat_heel", "gore_elbow", "oval_elbow", "drop_cheek_elbow"];

fn g(x: f64) -> String {
    crate::designer::py_g(x)
}

/// One row as an engine item: {item, fitting {type, label}, decisions}. No engine call.
fn build_item(cx: &Ctx, row: &[String], std: &Standards, units: &str, n: usize) -> Result<Value, RowError> {
    let fail = |msg: String, role: &'static str| RowError { msg, role: Some(role) };
    let mut decisions: Vec<String> = Vec::new();
    let mut vals: Vec<(&'static str, f64)> = Vec::new();
    let mut srcs: Vec<(&'static str, &'static str)> = Vec::new();
    let get = |v: &[(&'static str, f64)], k: &str| v.iter().find(|(x, _)| *x == k).map(|(_, y)| *y);
    let src_of = |s: &[(&'static str, &'static str)], k: &str| s.iter().find(|(x, _)| *x == k).map(|(_, y)| *y);
    let fcell = cx.cell(row, "fitting");
    if cx.col("fitting").is_none() {
        return Err(fail("no column is the Fitting - choose which column says what each piece is".into(), "fitting"));
    }
    // numbers from their own columns first
    for role in ["w", "d", "l", "dia", "w2", "d2", "dia2", "throat", "offset", "str", "bl"] {
        let Some(c) = cx.cell(row, role) else { continue };
        let v = parse_dim(c, units).map_err(|e| fail(format!("{} {}", role_label(role), e.0), role))?;
        vals.push((role, v));
        srcs.push((role, "col"));
    }
    // the size cell fills what the columns did not give
    let szcell = cx.cell(row, "size");
    let mut size_form: Option<Size> = None;
    if let Some(sc) = szcell {
        let sz = parse_size(sc, units).map_err(|e| fail(e.0, "size"))?;
        for &(k, v) in &sz {
            if k == "single" {
                continue;
            }
            if let Some(have) = get(&vals, k) {
                if src_of(&srcs, k) == Some("col") && (have - v).abs() > 1e-6 {
                    return Err(fail(
                        format!("the size cell '{sc}' gives {} {}\" but its own column gives {}\" - clear one of them", role_label(k), crate::designer::py_g_prec(v, 4), crate::designer::py_g_prec(have, 4)),
                        "size",
                    ));
                }
            } else {
                vals.push((k, v));
                srcs.push((k, "size"));
            }
        }
        size_form = Some(sz);
    }
    let shape = row_shape(&vals);
    let Some(fcell) = fcell else {
        return Err(fail("the fitting cell is empty - write what the piece is (straight, elbow, transition ...)".into(), "fitting"));
    };
    let (fit_type, cell_angle, how) = resolve_fitting(fcell, shape).map_err(|e| fail(e.0, "fitting"))?;
    let f = spec(&fit_type);
    let label = f["label"].as_str().unwrap_or("");
    let fields = arr(f, "fields");
    let field_roles: Vec<&str> = fields.iter().filter_map(|x| x.get(0).and_then(Value::as_str)).collect();
    let fshape = f.get("shape").and_then(Value::as_str).unwrap_or("");
    // a lone number in the size cell: a diameter for a round fitting
    if let Some(single) = size_form.as_ref().and_then(|s| get(s, "single"))
        && get(&vals, "dia").is_none()
    {
        if field_roles.contains(&"dia") && !field_roles.contains(&"w") {
            vals.push(("dia", single));
            srcs.push(("dia", "size"));
        } else {
            return Err(fail(format!("size '{}' is one number - for {label} write WxD (20x12)", szcell.unwrap_or("")), "size"));
        }
    }
    decisions.push(format!("Fitting '{fcell}' = {label} ({how})"));
    if fshape == "flat" && get(&vals, "l").is_none() && get(&vals, "d").is_some() {
        // a flat piece is Width x Length: the second number is the length
        let d = get(&vals, "d").unwrap_or(0.0);
        vals.retain(|(k, _)| *k != "d");
        vals.push(("l", d));
        let s = src_of(&srcs, "d").unwrap_or("size");
        srcs.retain(|(k, _)| *k != "d");
        srcs.retain(|(k, _)| *k != "l");
        srcs.push(("l", s));
        decisions.push("Flat piece: the second number of the size is its Length".into());
    }
    let mut item = Item::new();
    item.insert("type".into(), json!(fit_type));
    let mut used_roles: Vec<&str> = Vec::new();
    let zero_ok: Vec<&str> = arr(f, "zero_ok").iter().filter_map(Value::as_str).collect();
    let zero_auto = truthy(f.get("zero_auto"));
    for fd in fields {
        let role = role_of(fd[0].as_str().unwrap_or("")).unwrap_or("fitting");
        let target = fd[1].as_str().unwrap_or("");
        let flabel = fd[2].as_str().unwrap_or("");
        let required = truthy(fd.get(3));
        let mut v = get(&vals, role);
        if role == "angle" {
            if let Some(ac) = cx.cell(row, "angle") {
                let t = clean_marks(ac).replace('°', "").replace("deg", "");
                v = Some(py_strip(&t).parse::<f64>().map_err(|_| fail(format!("Angle '{ac}' is not a number of degrees"), "angle"))?);
                decisions.push(cx.decision("angle", None));
                used_roles.push("angle");
            } else if let Some(a) = cell_angle {
                v = Some(a);
                decisions.push(format!("Angle {} from the fitting cell '{fcell}'", g(a)));
            } else if ELBOWS.contains(&fit_type.as_str()) {
                return Err(fail("no angle - an elbow needs its turn (90, 45 ...): add an Angle column or write it in the fitting cell (\"90 elbow\")".into(), "angle"));
            }
        } else if role == "bl" && v.is_none() && f.get("bl_default").is_none_or(|b| !b.is_null()) {
            let b = f.get("bl_default").and_then(Value::as_f64).unwrap_or(12.0);
            v = Some(b);
            decisions.push(format!("Branch length: no column - {}{} (the takeoff's default)", g(b), if b == 0.0 { " (auto)" } else { "" }));
        } else if role == "d2" && v.is_none() && (fit_type == "tee_rect" || fit_type == "cross_rect") {
            v = get(&vals, "d");
            if v.is_some() {
                decisions.push("Branch height: no D2 - the trunk Depth (the takeoff's default)".into());
            }
        } else if role == "d2" && v.is_none() && fit_type == "boot_rect" {
            v = get(&vals, "d");
            if v.is_some() {
                decisions.push("D2 (collar back): no D2 - the flat back D1 (the boot's back is always flat)".into());
            }
        }
        let Some(v) = v else {
            if required {
                let mut col = String::new();
                if cx.col(role).is_none() && !(DIMS.contains(&role) && cx.col("size").is_some()) {
                    let l = if role_label(role).is_empty() { flabel } else { role_label(role) };
                    col = format!(" - no column is {l}; map one or put it in the size cell");
                }
                return Err(fail(format!("{label} needs its {flabel}, and this row has none{col}"), role));
            }
            continue;
        };
        if role != "angle" && (v < 0.0 || (v == 0.0 && role != "offset" && !zero_ok.contains(&role) && !((role == "l" || role == "bl") && zero_auto))) {
            return Err(fail(format!("{flabel} must be more than zero"), role));
        }
        if role == "angle" && !(0.0 < v && v <= 180.0) {
            return Err(fail(format!("Angle {} is not between 0 and 180 degrees", g(v)), "angle"));
        }
        set_nested(&mut item, target, json!(v));
        if role != "angle" {
            used_roles.push(role);
            if src_of(&srcs, role) == Some("size") {
                decisions.push(format!("{flabel} from the size cell '{}'", szcell.unwrap_or("")));
            } else if cx.col(role).is_some() {
                decisions.push(cx.decision(role, Some(flabel)));
            }
        }
    }
    // what the takeoff's own tile starts with where the table says nothing
    for dv in arr(f, "defaults") {
        let target = dv[0].as_str().unwrap_or("");
        let why = dv[2].as_str().unwrap_or("");
        let key = target.strip_prefix("fit.").unwrap_or(target);
        let present = if target.starts_with("fit.") { item.get("fit_params").and_then(|p| p.get(key)).is_some() } else { item.contains_key(key) };
        if present {
            continue;
        }
        if ["material", "gauge", "seam"].contains(&key) && cx.cell(row, key).is_some() {
            continue;
        }
        if (key == "end_a" || key == "end_b") && (cx.cell(row, key).is_some() || cx.cell(row, "conn").is_some()) {
            continue;
        }
        let mut value = dv[1].clone();
        let shown = match &value {
            Value::String(s) if s.starts_with('=') => {
                let name = &s[1..];
                let r = match name {
                    "offset" => item.get("fit_params").and_then(|p| p.get("offset")).cloned(),
                    n => item.get(n).cloned(),
                };
                let shown = format!("the {name}");
                value = r.unwrap_or(Value::Null);
                shown
            }
            Value::String(s) => s.replace('_', " "),
            v => g(v.as_f64().unwrap_or(0.0)),
        };
        if value.is_null() {
            continue;
        }
        let value = match value {
            Value::String(s) => Value::String(s),
            v => json!(v.as_f64().unwrap_or(0.0)),
        };
        set_nested(&mut item, target, value);
        decisions.push(format!("{why}: no column - {shown} (the takeoff's default)"));
    }
    for cp in arr(f, "copy") {
        let (sk_t, dk_t) = (cp[0].as_str().unwrap_or(""), cp[1].as_str().unwrap_or(""));
        let sk = sk_t.strip_prefix("fit.").unwrap_or(sk_t);
        let dk = dk_t.strip_prefix("fit.").unwrap_or(dk_t);
        if dk_t.starts_with("fit.") && !item.contains_key("fit_params") {
            item.insert("fit_params".into(), json!({}));
        }
        let sv = if sk_t.starts_with("fit.") { item.get("fit_params").and_then(|p| p.get(sk)).cloned() } else { item.get(sk).cloned() };
        if let Some(sv) = sv {
            if dk_t.starts_with("fit.") {
                if let Some(o) = item.get_mut("fit_params").and_then(Value::as_object_mut) {
                    o.insert(dk.into(), sv.clone());
                }
            } else {
                item.insert(dk.into(), sv.clone());
            }
            if let Some(lab) = cp.get(2).and_then(Value::as_str) {
                decisions.push(format!("{lab}: the same as the first ({})", g(sv.as_f64().unwrap_or(0.0))));
            }
        }
    }
    // a collar diameter on the tile's collar faces ("left+right" = both)
    if let Some(fp) = item.get_mut("fit_params").and_then(Value::as_object_mut)
        && let Some(cd) = fp.shift_remove("collar_dia")
    {
        let faces = fp.shift_remove("collar_face").map(|v| py_str(&v)).unwrap_or_else(|| "top".into());
        let collars: Vec<Value> = faces.split('+').map(|fc| json!({"dia": cd, "face": fc, "shape": "round"})).collect();
        fp.insert("collars".into(), Value::Array(collars));
    }
    // a column that carries a dimension this fitting does not use
    let unused: Vec<&str> = DIMS.iter().copied().filter(|r| get(&vals, r).is_some() && !used_roles.contains(r) && !field_roles.contains(r)).collect();
    if !unused.is_empty() {
        decisions.push(format!("Not used by this fitting: {}", unused.iter().map(|r| role_label(r)).collect::<Vec<_>>().join(", ")));
    }
    item.insert("qty".into(), json!(read_qty(cx.cell(row, "qty")).map_err(|e| fail(e.0, "qty"))?));
    decisions.push(if cx.col("qty").is_some() { cx.decision("qty", None) } else { "Qty: no column - 1".into() });
    for role in ["gauge", "material", "seam"] {
        let Some(c) = cx.cell(row, role) else { continue };
        let v = match role {
            "gauge" => parse_gauge(c),
            "material" => parse_material(c, std),
            _ => parse_seam(c, std),
        }
        .map_err(|e| fail(e.0, role_of(role).unwrap_or("fitting")))?;
        item.insert(role.into(), json!(v));
        decisions.push(cx.decision(role, None));
    }
    let conn = cx.cell(row, "conn");
    for role in ["end_a", "end_b"] {
        let (c, src) = match cx.cell(row, role) {
            Some(c) => (c, role),
            None => match conn {
                Some(c) => (c, "conn"),
                None => continue,
            },
        };
        let v = parse_end(c, std).map_err(|e| fail(e.0, role_of(src).unwrap_or("conn")))?;
        item.insert(role.into(), json!(v));
        decisions.push(cx.decision(src, Some(if role == "end_a" { "End A" } else { "End B" })));
    }
    if let Some(notes) = cx.cell(row, "notes") {
        item.insert("notes".into(), json!(notes));
        decisions.push(cx.decision("notes", None));
    }
    for (role, _) in almostcam_engine::scopes::SCOPE_FIELDS {
        if let Some(c) = cx.cell(row, role) {
            let words = py_split(c).join(" ");
            item.insert(role.into(), json!(words.chars().take(almostcam_engine::scopes::MAX_LEN).collect::<String>()));
            decisions.push(cx.decision(role, None));
        }
    }
    match cx.cell(row, "name") {
        Some(tag) => {
            item.insert("name".into(), json!(tag));
            decisions.push(cx.decision("name", None));
        }
        None => {
            item.insert("name".into(), json!(format!("Row {n}")));
            decisions.push(format!("Tag: no tag - named 'Row {n}'"));
        }
    }
    match fit_type.as_str() {
        "straight_rect" => {
            // the takeoff starts every straight as two L pieces
            item.insert("construction".into(), json!("two_L"));
            decisions.push("Construction: Two L pieces (the takeoff's default)".into());
        }
        "transition_rect" => {
            item.insert("piece_construction".into(), json!("four_panel_pitts"));
            item.entry("offset_x").or_insert(json!(0.0));
            item.entry("offset_y").or_insert(json!(0.0));
            decisions.push("Construction: 4 panels, tab + pocket (the takeoff's default for a transition)".into());
        }
        "boot_rect" => {
            // the boot's construction follows STR
            let strv = item.get("fit_params").and_then(|p| p.get("straight")).and_then(almostcam_engine::standards::as_f64).unwrap_or(0.0);
            item.insert("piece_construction".into(), json!(if strv > 0.0 { "two_piece_u_str" } else { "two_piece_u_scoop" }));
            item.entry("offset_x").or_insert(json!(0.0));
            decisions.push(format!("Construction: {} (the takeoff's rule)", if strv > 0.0 { "strip + plate (STR above zero)" } else { "U + scoop (STR is zero)" }));
        }
        _ => {}
    }
    item.insert("location".into(), json!(format!("Table row {n}")));
    Ok(json!({"item": item, "fitting": {"type": fit_type, "label": label}, "decisions": decisions}))
}

const ENGINE_ROLE_WORDS: &[(&str, &str)] = &[
    ("diameter", "dia"),
    ("width at side b", "w2"),
    ("depth at side b", "d2"),
    ("width", "w"),
    ("depth", "d"),
    ("length", "l"),
    ("gauge", "gauge"),
    ("material", "material"),
    ("seam", "seam"),
    ("side a", "end_a"),
    ("side b", "end_b"),
    ("end treatment", "conn"),
    ("quantity", "qty"),
    ("qty", "qty"),
    ("angle", "angle"),
    ("throat", "throat"),
    ("offset", "offset"),
];

/// The column an engine refusal points at, read off its words.
fn engine_role(msg: &str, cx: &Ctx) -> Option<&'static str> {
    let low = msg.to_lowercase();
    for (w, r) in ENGINE_ROLE_WORDS {
        if low.contains(w) && (cx.col(r).is_some() || (DIMS.contains(r) && cx.col("size").is_some())) {
            return role_of(r);
        }
    }
    ["size", "w", "dia", "l"].into_iter().find(|r| cx.col(r).is_some()).or(Some("fitting"))
}

fn cell_ref(cx: &Ctx, role: Option<&str>, n: usize) -> String {
    let mut cands: Vec<&str> = role.into_iter().collect();
    if role.is_some_and(|r| DIMS.contains(&r)) {
        cands.push("size");
    }
    if role == Some("conn") {
        cands = vec!["conn", "end_a", "end_b"];
    }
    if matches!(role, Some("end_a" | "end_b")) {
        cands.push("conn");
    }
    cands.push("fitting");
    for r in cands {
        if let Some(i) = cx.col(r) {
            return format!("cell {}{n}", col_letter(i));
        }
    }
    format!("row {n}")
}

/// The whole answer for a table: its columns, the guess, the mapping used, each row
/// with its item, status, message and decisions, the counts, the known fittings.
pub fn build_rows(table: &Table, std: &Standards, mapping: Option<&Value>, units: &str) -> Result<Value, ImportError> {
    if !UNITS.contains(&units) {
        return src_err(format!("units '{units}' are not inches (in), millimetres (mm) or feet-inches (ftin)"));
    }
    let (used, who, guess) = resolve_mapping(table, mapping)?;
    let cx = Ctx { table, mapping: &used, who: &who };
    let cols: Vec<Value> = (0..table.header.len())
        .map(|i| {
            json!({
                "index": i, "letter": col_letter(i),
                "header": if table.has_header { table.header[i].as_str() } else { "" },
                "role": ROLE_LABEL.iter().map(|(r, _)| *r).find(|r| used[r] == Some(i)),
            })
        })
        .collect();
    let mut rows = Vec::new();
    let (mut ok, mut ask, mut err, mut blank) = (0, 0, 0, 0);
    for (k, row) in table.rows.iter().enumerate() {
        let n = table.first_row + k;
        if blank_row(row) {
            blank += 1;
            continue;
        }
        let mut rec = Map::new();
        rec.insert("n".into(), json!(n));
        rec.insert("cells".into(), json!(row));
        rec.insert("item".into(), Value::Null);
        rec.insert("status".into(), json!("ERROR"));
        rec.insert("message".into(), json!(""));
        rec.insert("decisions".into(), json!([]));
        rec.insert("fitting".into(), Value::Null);
        match build_item(&cx, row, std, units, n) {
            Ok(b) => {
                rec.insert("decisions".into(), b["decisions"].clone());
                rec.insert("fitting".into(), b["fitting"].clone());
                let item = b["item"].as_object().cloned().unwrap_or_default();
                let checked = validate_item(&item, std).and_then(|_| blanks_for_item(&item, std));
                match checked {
                    Ok(_) => {
                        rec.insert("status".into(), json!("OK"));
                    }
                    Err(e) => match e.kind {
                        ErrorKind::Question { ask } => {
                            rec.insert("status".into(), json!("ASK"));
                            rec.insert("message".into(), json!(e.message));
                            rec.insert("ask".into(), if ask.is_object() { ask } else { json!({}) });
                        }
                        _ => {
                            let role = engine_role(&e.message, &cx);
                            rec.insert("message".into(), json!(format!("row {n}, {}: {}", cell_ref(&cx, role, n), e.message)));
                        }
                    },
                }
                rec.insert("item".into(), Value::Object(item));
            }
            Err(e) => {
                rec.insert("message".into(), json!(format!("row {n}, {}: {}", cell_ref(&cx, e.role, n), e.msg)));
            }
        }
        match rec["status"].as_str() {
            Some("OK") => ok += 1,
            Some("ASK") => ask += 1,
            _ => err += 1,
        }
        rows.push(Value::Object(rec));
    }
    if rows.is_empty() {
        return src_err("there are no rows to import - every row is blank");
    }
    let by_role = |m: &Mapping| -> Map<String, Value> { ROLE_LABEL.iter().map(|(r, _)| (r.to_string(), json!(m[r]))).collect() };
    Ok(json!({
        "source": table.source, "sheets": table.sheets, "sheet": table.sheet,
        "has_header": table.has_header, "units": units,
        "columns": cols,
        "roles": ROLE_LABEL.iter().map(|(r, l)| json!({"role": r, "label": l})).collect::<Vec<_>>(),
        "guess": by_role(&guess),
        "mapping": by_role(&used),
        "mapped_by": ROLE_LABEL.iter().map(|(r, _)| (r.to_string(), json!(who[r]))).collect::<Map<String, Value>>(),
        "rows": rows, "counts": {"OK": ok, "ASK": ask, "ERROR": err}, "blank_rows": blank,
        "known_fittings": known_names(),
    }))
}

/// `POST /api/jobs/import_table` {text | xlsx_b64 | json, sheet?, header?, mapping?,
/// units?}: the table read and every row built and checked.
pub fn import_table(payload: &Map<String, Value>, std: &Standards) -> Result<Value, ImportError> {
    let table = parse_source(payload)?;
    let units = payload.get("units").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "in".into());
    build_rows(&table, std, payload.get("mapping"), &units)
}
