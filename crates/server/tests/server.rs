//! The server golden: the port's server answers the made-up requests of
//! `tools/golden/server/requests.json` over HTTP on 127.0.0.1, and every answer must be
//! the Python engine's server's (`golden/server.json`, written by
//! `tools/golden/dump_server.py`): status, content type, download name, caching, and the
//! body - JSON by value and key order (numbers to 1e-7), text byte for byte, a PDF object
//! by object, a zip by its members' names. Both sides first write the session's folders,
//! times, days, file times, PDF and zip sizes, the version and remnant ids by the same
//! rules (the dump's own words say which).

use almostcam_server::places::Places;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// One answer as compared.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn send(port: u16, method: &str, path: &str, body: Option<&[u8]>) -> Answer {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    if let Some(b) = body {
        head += &format!("Content-Type: application/json\r\nContent-Length: {}\r\n", b.len());
    }
    head += "Connection: close\r\n\r\n";
    s.write_all(head.as_bytes()).unwrap();
    if let Some(b) = body {
        s.write_all(b).unwrap();
    }
    let mut data = Vec::new();
    s.read_to_end(&mut data).unwrap();
    let split = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    let headers = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))).collect();
    Answer { status, headers, body: data[split + 4..].to_vec() }
}

fn header<'a>(a: &'a Answer, k: &str) -> Option<&'a str> {
    a.headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

/// A PDF's objects: each one's dictionary text, or its stream inflated (an image's
/// dictionary with its length written *).
fn pdf_objects(data: &[u8]) -> Vec<Value> {
    let re = regex::bytes::Regex::new(r"(?s-u)(\d+) 0 obj\n(.*?)\nendobj\n").unwrap();
    let len = regex::bytes::Regex::new(r"(?-u)/Length \d+").unwrap();
    let mut out = Vec::new();
    for c in re.captures_iter(data) {
        let body = &c[2];
        let latin = |b: &[u8]| b.iter().map(|&x| x as char).collect::<String>();
        match body.windows(8).position(|w| w == b"\nstream\n") {
            Some(i) => {
                let head = &body[..i];
                let rest = &body[i + 8..];
                let end = rest.windows(10).rposition(|w| w == b"\nendstream").unwrap_or(rest.len());
                let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&rest[..end]).unwrap();
                let mut o = Map::new();
                o.insert("stream".into(), json!(latin(&raw)));
                if head.windows(15).any(|w| w == b"/Subtype /Image") {
                    o.insert("dict".into(), json!(latin(&len.replace_all(head, &b"/Length *"[..]))));
                }
                out.push(Value::Object(o));
            }
            None => out.push(json!({"dict": latin(body)})),
        }
    }
    out
}

/// The member names of a zip (its central directory).
fn zip_names(data: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 46 <= data.len() {
        if data[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            let n = u16::from_le_bytes([data[i + 28], data[i + 29]]) as usize;
            let x = u16::from_le_bytes([data[i + 30], data[i + 31]]) as usize;
            let c = u16::from_le_bytes([data[i + 32], data[i + 33]]) as usize;
            out.push(json!(String::from_utf8_lossy(&data[i + 46..i + 46 + n])));
            i += 46 + n + x + c;
        } else {
            i += 1;
        }
    }
    out
}

/// What an answer is compared by, before the folder / time rules (as the dump writes it).
fn record(a: &Answer) -> Map<String, Value> {
    let ctype = header(a, "content-type").unwrap_or("").to_string();
    let disp = header(a, "content-disposition").map(str::to_string);
    let mut r = Map::new();
    r.insert("status".into(), json!(a.status));
    r.insert("type".into(), json!(ctype));
    r.insert("disposition".into(), json!(disp));
    r.insert("cache".into(), json!(header(a, "cache-control")));
    let name = disp.as_deref().and_then(|d| d.split("filename=\"").nth(1)).map(|n| n.trim_end_matches('"').to_string());
    let ext = name.as_deref().and_then(|n| n.rfind('.').map(|i| n[i..].to_lowercase())).unwrap_or_default();
    if ctype == "application/json"
        && let Ok(v) = serde_json::from_slice::<Value>(&a.body)
    {
        r.insert("json".into(), v);
        return r;
    }
    if ctype == "application/pdf" || ext == ".pdf" {
        r.insert("pdf".into(), Value::Array(pdf_objects(&a.body)));
    } else if ext == ".zip" {
        r.insert("zip".into(), Value::Array(zip_names(&a.body)));
    } else if ctype.starts_with("text/") || ctype == "image/svg+xml" || (ctype == "application/octet-stream" && ext != ".png") {
        r.insert("text".into(), json!(String::from_utf8(a.body.clone()).unwrap()));
    } else {
        r.insert("b64".into(), json!(almostcam_labels::png::b64encode(&a.body)));
    }
    r
}

/// The rules both sides apply before comparing.
struct Rules {
    folders: Vec<(String, &'static str)>,
    ids: Vec<String>,
    time: Regex,
    date: Regex,
    stamp: Regex,
    clock: Regex,
    dated_at: Regex,
    reason: Regex,
    hex12: Regex,
    sized: Regex,
    coil: Regex,
    version: Regex,
}

impl Rules {
    fn new(root: &Path, data: &Path, out: &Path) -> Self {
        let mut f: Vec<(String, &'static str)> = vec![(out.display().to_string(), "<out>"), (data.display().to_string(), "<data>"), (root.display().to_string(), "<root>")];
        f.sort_by_key(|x| std::cmp::Reverse(x.0.len()));
        let mut folders: Vec<(String, &'static str)> = Vec::new();
        for x in f {
            if !folders.iter().any(|g| g.0 == x.0) {
                folders.push(x);
            }
        }
        Self {
            folders,
            ids: Vec::new(),
            time: Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)?").unwrap(),
            // a day anywhere, the labels' ^FD11/30/2026 too (the dump's (?<![\d/]) ... (?![\d/]))
            date: Regex::new(r"(^|[^\d/])\d\d/\d\d/\d{4}([^\d/]|$)").unwrap(),
            stamp: Regex::new(r"\b\d{8}-\d{6}\b").unwrap(),
            clock: Regex::new(r"\b\d{1,2}:\d\d [AP]M\b").unwrap(),
            // a report's day and time are set right-aligned: where they start rests on the time's width
            dated_at: Regex::new(r"[\d.]+ ([\d.]+ Td \(<date>   <clock>\))").unwrap(),
            reason: Regex::new(r"(?s)(bad request body: |not valid JSON - ).*$").unwrap(),
            hex12: Regex::new(r"^[0-9a-f]{12}$").unwrap(),
            sized: Regex::new(r"\.(pdf|zip)$|-report\.txt$").unwrap(),
            version: Regex::new(r"\bversion \d+(?:\.\d+)+\b").unwrap(),
            coil: Regex::new(r"(sheet \d+: \d+ piece\(s\), )[^,\r\n]* of coil").unwrap(),
        }
    }

    fn collect_ids(&mut self, v: &Value) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    if k == "id"
                        && let Some(s) = x.as_str()
                        && self.hex12.is_match(s)
                        && !self.ids.iter().any(|i| i == s)
                    {
                        self.ids.push(s.to_string());
                    }
                    self.collect_ids(x);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| self.collect_ids(x)),
            _ => {}
        }
    }

    fn text(&self, s: &str) -> String {
        let mut s = s.to_string();
        for (f, w) in &self.folders {
            s = s.replace(f.as_str(), w);
        }
        for (k, i) in self.ids.iter().enumerate() {
            s = s.replace(i.as_str(), &format!("<id{}>", k + 1));
        }
        let s = self.time.replace_all(&s, "<time>");
        let s = self.stamp.replace_all(&s, "<stamp>");
        let mut s = s.into_owned();
        while self.date.is_match(&s) {
            s = self.date.replace_all(&s, "${1}<date>${2}").into_owned();
        }
        let s = self.clock.replace_all(&s, "<clock>");
        let s = self.dated_at.replace_all(&s, "<x> ${1}");
        let s = self.coil.replace_all(&s, "${1}<coil> of coil");
        let s = self.version.replace_all(&s, "version <version>");
        self.reason.replace_all(&s, "${1}<reason>").into_owned()
    }

    fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => json!(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::Object(o) => {
                let mut out = Map::new();
                let named = o.get("name").filter(|n| n.as_str().is_some_and(|s| !s.is_empty())).or(o.get("file")).and_then(Value::as_str).unwrap_or("");
                for (k, x) in o {
                    let nv = if k == "mtime" && x.is_number() {
                        json!("<mtime>")
                    } else if k == "size" && x.is_u64() && self.sized.is_match(named) {
                        json!("<size>")
                    } else if ["version", "app_version", "almostcam"].contains(&k.as_str()) && x.as_str() == Some(almostcam_server::api::VERSION) {
                        json!("<version>")
                    } else {
                        self.json(x)
                    };
                    out.insert(self.text(k), nv);
                }
                Value::Object(out)
            }
            v => v.clone(),
        }
    }
}

/// Every difference between two JSON values (numbers to 1e-7, keys in order).
fn diff(got: &Value, want: &Value, path: &str, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (x - y).abs() > 1e-7 {
                out.push(format!("{path}: {a} vs {b}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let (ka, kb): (Vec<&String>, Vec<&String>) = (a.keys().collect(), b.keys().collect());
            if ka != kb {
                out.push(format!("{path}: keys {ka:?} vs {kb:?}"));
            }
            for (k, x) in a {
                if let Some(y) = b.get(k) {
                    diff(x, y, &format!("{path}.{k}"), out);
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: {} items vs {}", a.len(), b.len()));
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(x, y, &format!("{path}[{i}]"), out);
            }
        }
        (a, b) if a == b => {}
        (Value::String(a), Value::String(b)) if a.contains('\n') || b.contains('\n') => {
            let (la, lb): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
            let k = la.iter().zip(&lb).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
            out.push(format!("{path}: line {}: {:?} vs {:?} ({} lines vs {})", k + 1, la.get(k).unwrap_or(&""), lb.get(k).unwrap_or(&""), la.len(), lb.len()));
        }
        (a, b) => {
            let s = |v: &Value| {
                let t = v.to_string();
                if t.len() > 300 { format!("{}...", &t[..t.char_indices().nth(300).map_or(t.len(), |c| c.0)]) } else { t }
            };
            out.push(format!("{path}: {} vs {}", s(a), s(b)));
        }
    }
}

fn get_path<'a>(v: &'a Value, path: &str) -> &'a Value {
    let mut v = v;
    for k in path.split('.').filter(|k| !k.is_empty()) {
        v = match v {
            Value::Array(a) => &a[k.parse::<usize>().unwrap()],
            o => &o[k],
        };
    }
    v
}

fn resolve(v: &Value, refs: &Map<String, Value>, answers: &[Option<Value>]) -> Value {
    let re = Regex::new(r"\{\{(\w+)\}\}").unwrap();
    let lookup = |name: &str| {
        let r = &refs[name];
        get_path(answers[r[0].as_u64().unwrap() as usize].as_ref().unwrap(), r[1].as_str().unwrap()).clone()
    };
    match v {
        Value::String(s) => {
            if let Some(c) = re.captures(s)
                && c.get(0).unwrap().as_str() == s
            {
                return lookup(&c[1]);
            }
            json!(re.replace_all(s, |c: &regex::Captures| almostcam_engine::pipeline::py_str(&lookup(&c[1]))).into_owned())
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve(x, refs, answers)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), resolve(x, refs, answers))).collect()),
        v => v.clone(),
    }
}

fn request_bytes(req: &Value, refs: &Map<String, Value>, answers: &[Option<Value>]) -> Option<Vec<u8>> {
    if let Some(r) = req.get("raw") {
        return Some(r.as_str().unwrap().as_bytes().to_vec());
    }
    if let Some(bf) = req.get("body_from") {
        let r = &refs[bf["answer"].as_str().unwrap()];
        let mut body = get_path(answers[r[0].as_u64().unwrap() as usize].as_ref().unwrap(), r[1].as_str().unwrap()).clone();
        for s in bf["set"].as_array().unwrap() {
            let path: Vec<&str> = s[0].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect();
            let mut o = &mut body;
            for k in &path[..path.len() - 1] {
                o = &mut o[*k];
            }
            o[path[path.len() - 1]] = s[1].clone();
        }
        return Some(almostcam_engine::pyjson::dumps(&body).into_bytes());
    }
    (req["method"] == "POST").then(|| almostcam_engine::pyjson::dumps(&resolve(req.get("body").unwrap_or(&Value::Null), refs, answers)).into_bytes())
}

/// A session's program folder, made up as the dump makes the Python's.
fn seed(spec: &Value, session: &Value, td: &Path) -> (PathBuf, PathBuf, Option<&'static str>) {
    let _ = std::fs::remove_dir_all(td);
    std::fs::create_dir_all(td.join("ductlib").join("fittings")).unwrap();
    std::fs::write(td.join("ductlib").join("shop_standards.json"), almostcam_engine::standards::NEUTRAL).unwrap();
    std::fs::write(td.join("ductlib").join("fittings").join("taxonomy.json"), almostcam_engine::pyjson::dumps_indent(&spec["taxonomy"], 1)).unwrap();
    for (rel, text) in spec["ui"].as_object().unwrap() {
        let p = td.join("ui").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text.as_str().unwrap()).unwrap();
    }
    for (rel, b64) in spec["ui_b64"].as_object().unwrap() {
        let p = td.join("ui").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, almostcam_labels::png::b64decode(b64.as_str().unwrap()).unwrap()).unwrap();
    }
    let hosted = session["hosted"].as_bool().unwrap();
    let data = if hosted { td.join("data") } else { td.to_path_buf() };
    let out = if hosted { td.join("outx") } else { data.join("out") };
    std::fs::create_dir_all(&data).unwrap();
    let mut profile = None;
    if session["profile"].as_bool().unwrap() {
        let mut std = almostcam_engine::Standards::neutral();
        std.merge(&spec["profile_overlay"]);
        std::fs::create_dir_all(data.join("profiles")).unwrap();
        std::fs::write(data.join("profiles").join("made-up-shop.json"), almostcam_engine::pyjson::dumps_indent(&std.data, 2)).unwrap();
        profile = Some("made-up-shop");
    }
    (data, out, profile)
}

fn run_session(spec: &Value, session: &Value, want: &Value) -> Vec<String> {
    let name = session["name"].as_str().unwrap();
    let td = std::env::temp_dir().join(format!("acs-server-golden-{}-{name}", std::process::id()));
    let (data, out, profile) = seed(spec, session, &td);
    let hosted = session["hosted"].as_bool().unwrap();
    let places = Places::new(&td, hosted.then_some(data.as_path()), hosted.then_some(out.as_path()), profile);
    // no desktop: the golden's OPEN FOLDER answers are a PC's that cannot show a folder, and
    // no window may open on the PC running the tests
    let server = Arc::new(almostcam_server::api::Server { desktop: false, ..almostcam_server::server_for(places) });
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || almostcam_server::answer(&listener, &server));
    let mut rules = Rules::new(&td, &data, &out);
    let refs = session["refs"].as_object().unwrap();
    let mut answers: Vec<Option<Value>> = Vec::new();
    let mut fails = Vec::new();
    let wants = want["answers"].as_array().unwrap();
    let reqs = session["requests"].as_array().unwrap();
    assert_eq!(reqs.len(), wants.len(), "{name}: request count");
    for (i, (req, w)) in reqs.iter().zip(wants).enumerate() {
        let path = resolve(&req["path"], refs, &answers);
        let body = request_bytes(req, refs, &answers);
        let a = send(port, req["method"].as_str().unwrap(), path.as_str().unwrap(), body.as_deref());
        let mut rec = record(&a);
        answers.push(rec.get("json").cloned());
        // a listing whose order rests on the files' times (to the second) is compared by name
        if req.get("sort").is_some()
            && let Some(Value::Array(rows)) = rec.get_mut("json").and_then(|j| j.get_mut("files"))
        {
            rows.sort_by_key(|r| r["name"].as_str().unwrap_or("").to_string());
        }
        for k in req.get("ignore").and_then(Value::as_array).into_iter().flatten() {
            if let Some(Value::Object(o)) = rec.get_mut("json") {
                o.shift_remove(k.as_str().unwrap());
            }
        }
        if let Some(j) = rec.get("json").cloned() {
            rules.collect_ids(&j);
            rec.insert("json".into(), rules.json(&j));
        }
        if let Some(t) = rec.get("text").and_then(Value::as_str).map(str::to_string) {
            rec.insert("text".into(), json!(rules.text(&t)));
        }
        if let Some(Value::Array(objs)) = rec.get("pdf").cloned() {
            let objs: Vec<Value> = objs.iter().map(|o| Value::Object(o.as_object().unwrap().iter().map(|(k, v)| (k.clone(), json!(rules.text(v.as_str().unwrap())))).collect())).collect();
            rec.insert("pdf".into(), Value::Array(objs));
        }
        if let Some(Value::Array(n)) = rec.get("zip").cloned() {
            rec.insert("zip".into(), Value::Array(n.iter().map(|x| json!(rules.text(x.as_str().unwrap()))).collect()));
        }
        if let Some(d) = rec.get("disposition").and_then(Value::as_str).map(str::to_string) {
            rec.insert("disposition".into(), json!(rules.text(&d)));
        }
        let what = format!("{name} #{i} {} {}", req["method"].as_str().unwrap(), path.as_str().unwrap());
        let (rec, w) = on_this_platform(Value::Object(rec), w);
        let mut d = Vec::new();
        diff(&rec, &w, "", &mut d);
        fails.extend(d.into_iter().map(|x| format!("{what}: {x}")));
    }
    let _ = std::fs::remove_dir_all(&td);
    fails
}

/// The golden is the Python server's on Linux. On Windows the Python joins folders with `\`
/// (`os.path.join`, `os.path.relpath`): a folder of the answer (one that starts with a
/// session folder, every `rel` and `moved_to`) is read with `/` for `\`. Nothing else is touched (a
/// text's own `\"` or a PDF's `\(` stay as they are).
fn on_this_platform(rec: Value, want: &Value) -> (Value, Value) {
    if !cfg!(windows) {
        return (rec, want.clone());
    }
    fn slashes(v: Value, key: &str) -> Value {
        match v {
            // relative paths the Python joins: `rel` (os.path.relpath), a deleted job's `moved_to`
            Value::String(s) if key == "rel" || key == "moved_to" => Value::String(s.replace('\\', "/")),
            Value::String(s) => Value::String(folders_with_slashes(&s)),
            Value::Array(a) => Value::Array(a.into_iter().map(|x| slashes(x, key)).collect()),
            Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| { let w = slashes(v, &k); (k, w) }).collect()),
            v => v,
        }
    }
    let mut rec = rec;
    if let Some(j) = rec.get_mut("json") {
        *j = slashes(j.take(), "");
    }
    (rec, want.clone())
}

/// `<out>\1001\x` -> `<out>/1001/x`: the `\` of a path that starts with a session folder,
/// up to the first space, quote or comma.
fn folders_with_slashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = ["<out>", "<data>", "<root>"].iter().filter_map(|m| rest.find(m)).min() {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find([' ', '"', '\'', ',']).unwrap_or(tail.len());
        out.push_str(&tail[..end].replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// The zone the server tests run in (6 hours west of UTC): a day or a time never rests
/// on where the tests run, and a local time is never the UTC one.
const PINNED_ZONE: i32 = -6 * 3600;

#[test]
fn the_server_answers_as_the_python_server() {
    almostcam_labels::local_time::pin_offset(Some(PINNED_ZONE));
    let spec = load(&repo().join("tools/golden/server/requests.json"));
    let gold = load(&almostcam_golden::path(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/server.json")));
    let mut fails = Vec::new();
    for (s, w) in spec["sessions"].as_array().unwrap().iter().zip(gold["sessions"].as_array().unwrap()) {
        fails.extend(run_session(&spec, s, w));
    }
    if !fails.is_empty() {
        let shown: Vec<String> = fails.iter().take(60).map(|f| if f.len() > 600 { format!("{}...", &f[..f.char_indices().nth(600).map_or(f.len(), |c| c.0)]) } else { f.clone() }).collect();
        panic!("{} difference(s):\n{}", fails.len(), shown.join("\n"));
    }
}

/// A day and a time the server prints are the PC's local ones, as the classic program's
/// (the log's lines, a remnant's day); the stores' stamps stay UTC.
#[test]
fn days_and_times_are_local_and_stamps_utc() {
    use almostcam_labels::local_time::{day_at, log_stamp_at, pin_offset};
    pin_offset(Some(PINNED_ZONE));
    let td = std::env::temp_dir().join(format!("acs-server-local-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(td.join("ui")).unwrap();
    std::fs::write(td.join("ui").join("index.html"), "<!doctype html><title>made-up</title>").unwrap();
    let server = Arc::new(almostcam_server::api::Server { desktop: false, ..almostcam_server::server_for(Places::new(&td, None, None, None)) });
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || almostcam_server::answer(&listener, &server));
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let t0 = now();
    let a = send(port, "POST", "/api/remnants/save", Some(br#"{"w": 30, "len": 48, "gauge": "24", "note": "made-up"}"#));
    let t1 = now();
    assert_eq!(a.status, 200);
    let rows = load(&td.join("jobs").join("_remnants.json"));
    let day = rows["remnants"][0]["date"].as_str().unwrap().to_string();
    assert!(day == day_at(t0, PINNED_ZONE) || day == day_at(t1, PINNED_ZONE), "a remnant's day is local: {day}");
    // the log's line: local to the minute (its hour is never UTC's in this zone)
    let log = std::fs::read_to_string(td.join("logs").join("almostcam.log")).unwrap();
    let line = log.lines().find(|l| l.contains("/api/remnants/save")).unwrap();
    let minute = |t: i64| log_stamp_at(t, 0, PINNED_ZONE)[..16].to_string();
    assert!(line.starts_with(&minute(t0)) || line.starts_with(&minute(t1)), "the log is local: {line}");
    assert!(!line.starts_with(&log_stamp_at(t0, 0, 0)[..13]), "not UTC: {line}");
    // a saved job's stamp stays UTC ("...Z")
    let a = send(port, "POST", "/api/jobs/save", Some(br#"{"name": "Made-up local", "doc": {"job": "Made-up local", "items": []}}"#));
    assert_eq!(a.status, 200, "{}", String::from_utf8_lossy(&a.body));
    let v: Value = serde_json::from_slice(&a.body).unwrap();
    assert!(v["saved_utc"].as_str().unwrap().ends_with('Z'), "{v}");
    let _ = std::fs::remove_dir_all(&td);
}

#[test]
fn a_windows_folder_is_read_with_slashes_and_nothing_else_is() {
    assert_eq!(folders_with_slashes(r#"written to <out>\1001\a.txt, a \(text\) \"kept\""#), r#"written to <out>/1001/a.txt, a \(text\) \"kept\""#);
    assert_eq!(folders_with_slashes(r"<data>\jobs"), "<data>/jobs");
    assert_eq!(folders_with_slashes(r"no folder — here"), r"no folder — here");
}
