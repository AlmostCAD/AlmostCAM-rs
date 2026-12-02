//! The program's stores, each a file (or files) in a folder the caller gives: saved jobs
//! (`<name>.job.json`, the version before kept as `.bak`, a delete MOVED to `_deleted/`,
//! one rolling `_autosave.job.json`), the saved remnants (`_remnants.json`) and the page's
//! own choices (`_ui_prefs.json`). Every write is atomic (a temporary file beside it, then
//! a rename) and keeps the file it replaces as `<file>.bak`. Every refusal is one sentence
//! for the person, with the kind and HTTP status the page answers with.
//!
//! The clock and new ids come from the caller ([`Clock`]), so a store written twice
//! writes the same bytes.

use almostcam_engine::nest::py_round;
use almostcam_engine::pipeline::py_str;
use almostcam_engine::pyjson;
use almostcam_engine::standards::truthy;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What a store's refusal carries: the sentence, its kind ("name", "job", "exists",
/// "version") and the HTTP status (400 / 404 / 409); `backup` when the file has a
/// readable backup the page can offer.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreError {
    pub message: String,
    pub kind: &'static str,
    pub status: u16,
    pub backup: Option<bool>,
}

impl StoreError {
    fn new(m: impl Into<String>, kind: &'static str) -> Self {
        Self { message: m.into(), kind, status: 400, backup: None }
    }
    fn status(mut self, s: u16) -> Self {
        self.status = s;
        self
    }
    /// The page's body: {error, kind, backup?}.
    pub fn body(&self) -> Value {
        let mut o = Map::new();
        o.insert("error".into(), json!(self.message));
        o.insert("kind".into(), json!(self.kind));
        if let Some(b) = self.backup {
            o.insert("backup".into(), json!(b));
        }
        Value::Object(o)
    }
}

type Res<T> = Result<T, StoreError>;

/// The time a store stamps and the ids it gives new records.
pub struct Clock {
    /// Now, UTC, to the second: "2026-11-30T12:34:56Z".
    pub utc: String,
    /// Today as the shop writes it, local: "11/30/2026".
    pub today: String,
    next_id: Box<dyn FnMut() -> String>,
}

impl Clock {
    /// A clock at the given time, new ids from `ids`.
    pub fn new(utc: &str, today: &str, ids: impl FnMut() -> String + 'static) -> Self {
        Self { utc: utc.into(), today: today.into(), next_id: Box::new(ids) }
    }
    /// The machine's clock; ids from the time and a counter (12 hex digits).
    pub fn system() -> Self {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let utc = crate::job_out::iso_of_unix(secs);
        let today = crate::local_time::today();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let mut n: u64 = 0;
        Self::new(&utc, &today, move || {
            n += 1;
            let mut h = (seed as u64) ^ n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            h ^= h >> 29;
            h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
            format!("{:012x}", h & 0xffff_ffff_ffff)
        })
    }
    fn id(&mut self) -> String {
        (self.next_id)()
    }
    /// Now as a file-name stamp: "20261130-123456".
    fn stamp(&self) -> String {
        self.utc.chars().filter(|c| c.is_ascii_digit() || *c == 'T').collect::<String>().replace('T', "-")
    }
}

/// Write a file atomically, the version before kept as `<file>.bak`.
pub fn atomic_write(path: &Path, data: &[u8], keep_bak: bool) -> std::io::Result<()> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let tmp = temp_name(folder, "store");
    let res = (|| {
        write_synced(&tmp, data)?;
        if keep_bak && path.is_file() {
            std::fs::copy(path, bak_of(path))?;
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// A temporary file's name in `folder`, never the same twice in this process (the server
/// answers requests on threads of their own: two saves at once must not share one).
pub fn temp_name(folder: &Path, stem: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    folder.join(format!(".{stem}-{}-{n}.tmp", std::process::id()))
}

/// Write a file and flush it to the disk through the handle that wrote it (Windows refuses
/// to flush a file opened only for reading: "Access is denied").
pub fn write_synced(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all()
}

fn bak_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

fn io(e: std::io::Error) -> StoreError {
    StoreError::new(format!("the file could not be written - {e}"), "job")
}

/// What a value is, in the page's words.
pub fn kind_word(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "true/false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "dict",
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => py_str(v),
    }
}

// ---------------------------------------------------------------------------------------
// saved jobs
// ---------------------------------------------------------------------------------------

/// A saved job's format word (the port's own).
pub const JOB_FORMAT: &str = "almostcam-job";
pub const SCHEMA_VERSION: i64 = 1;
/// A saved job's file name ends so (the port's own).
pub const EXT: &str = ".job.json";

/// The words a jobs folder's saved jobs carry: the format word inside and the file name
/// ending. The port's own by default; a program serving a folder the older program
/// keeps its jobs in takes that folder's words ([`set_job_words`]), so the two programs
/// read each other's saved jobs.
#[derive(Clone, Debug, PartialEq)]
pub struct JobWords {
    pub format: String,
    pub ext: String,
}

impl JobWords {
    /// The port's own words.
    pub fn port() -> Self {
        Self { format: JOB_FORMAT.into(), ext: EXT.into() }
    }
}

static JOB_WORDS: std::sync::OnceLock<JobWords> = std::sync::OnceLock::new();

/// The words saved jobs are written with (the port's own unless set).
pub fn job_words() -> &'static JobWords {
    JOB_WORDS.get_or_init(JobWords::port)
}

/// Set the words saved jobs are written with, once, before any store call; false when
/// they were set (or read) already.
pub fn set_job_words(w: JobWords) -> bool {
    JOB_WORDS.set(w).is_ok()
}

/// A saved job's format word this program reads: its own and the words in use.
fn is_job_format(f: &str) -> bool {
    f == JOB_FORMAT || f == job_words().format
}
pub const AUTOSAVE_STEM: &str = "_autosave";
pub const DELETED_DIR: &str = "_deleted";
/// A job file is megabytes at the very most; anything past this is a fault upstream.
pub const MAX_BYTES: usize = 48 * 1024 * 1024;

const RESERVED: [&str; 23] = [
    "con", "prn", "aux", "nul", "clock$", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// The job name as it is stored, or why it cannot be one: letters, digits, space, dash,
/// underscore, dot, 1 to 80 characters, never a path, never one the program keeps (a
/// leading _ or .), never a device name.
pub fn clean_name(name: &Value) -> Res<String> {
    let Some(name) = name.as_str() else {
        return Err(StoreError::new("the job needs a name - type letters, digits, spaces, - _ or . (1 to 80 characters)", "name"));
    };
    let mut n = name.trim().to_string();
    let low = n.to_lowercase();
    let ext = job_words().ext.to_lowercase();
    let bare = ext.strip_suffix(".json").unwrap_or(&ext).to_string();
    if low.ends_with(&ext) {
        n.truncate(n.len() - ext.len());
    } else if low.ends_with(&bare) {
        n.truncate(n.len() - bare.len());
    }
    let n = n.trim().to_string();
    if n.is_empty() {
        return Err(StoreError::new("the job name is empty - type letters, digits, spaces, - _ or . (1 to 80 characters)", "name"));
    }
    let ok = n.chars().count() <= 80 && n.chars().all(|c| c.is_ascii_alphanumeric() || " _.-".contains(c));
    if !ok {
        let shown: String = if n.chars().count() <= 40 { n.clone() } else { n.chars().take(37).collect::<String>() + "..." };
        return Err(StoreError::new(
            format!("'{shown}' cannot be a job name - use letters, digits, spaces, - _ and . only, 1 to 80 characters (no slashes, colons or quotes)"),
            "name",
        ));
    }
    if n.starts_with(['_', '.']) || n.ends_with(['.', ' ']) {
        return Err(StoreError::new(format!("'{n}' cannot be a job name - it may not start with _ or . (the program keeps those) or end with a dot"), "name"));
    }
    if RESERVED.contains(&n.split('.').next().unwrap_or("").trim().to_lowercase().as_str()) {
        return Err(StoreError::new(format!("'{n}' is a name the PC keeps for devices - choose another"), "name"));
    }
    Ok(n)
}

fn entries(root: &Path) -> Vec<String> {
    std::fs::read_dir(root).map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default()
}

/// The file that already holds this job (names are case-blind on the shop's PC).
fn find_existing(root: &Path, stem: &str) -> Option<String> {
    let want = format!("{stem}{}", job_words().ext).to_lowercase();
    entries(root).into_iter().find(|e| e.to_lowercase() == want && root.join(e).is_file())
}

/// "saved" | "engine" | "takeoff" | "unknown", by the document's shape.
pub fn detect_kind(doc: &Value) -> &'static str {
    let Some(d) = doc.as_object() else { return "unknown" };
    if d.get("format").and_then(Value::as_str).is_some_and(is_job_format) {
        return "saved";
    }
    if d.get("job").is_some_and(Value::is_object) && ["duct_runs", "equipment", "rooms", "terminals", "sheets"].iter().any(|k| d.contains_key(*k)) {
        return "takeoff";
    }
    if d.get("items").is_some_and(Value::is_array) {
        return "engine";
    }
    if d.get("engine").is_some_and(Value::is_object) || d.get("ui").is_some_and(Value::is_object) {
        return "saved";
    }
    "unknown"
}

fn check_shape(doc: &Map<String, Value>) -> Res<()> {
    let (ui, eng) = (doc.get("ui").filter(|v| !v.is_null()), doc.get("engine").filter(|v| !v.is_null()));
    if ui.is_none() && eng.is_none() {
        return Err(StoreError::new("that job file has neither a takeoff (ui) nor an engine job (engine) - there is nothing to open", "job"));
    }
    if let Some(ui) = ui {
        let Some(items) = ui.get("items").and_then(Value::as_array).filter(|_| ui.is_object()) else {
            return Err(StoreError::new("the takeoff in this job file (ui) must be a set of values with an items list", "job"));
        };
        for (k, it) in items.iter().enumerate() {
            if !it.is_object() {
                return Err(StoreError::new(format!("takeoff item {} is not an item - it is {}", k + 1, kind_word(it)), "job"));
            }
        }
    }
    if let Some(eng) = eng
        && !(eng.is_object() && eng.get("items").is_some_and(Value::is_array))
    {
        return Err(StoreError::new("the engine job in this job file (engine) must be a set of values with an items list", "job"));
    }
    Ok(())
}

fn wrap_engine(engine: &Map<String, Value>) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("format".into(), json!(job_words().format));
    o.insert("schema_version".into(), json!(SCHEMA_VERSION));
    o.insert("app_version".into(), json!(""));
    o.insert("saved_utc".into(), json!(""));
    o.insert("name".into(), json!(""));
    o.insert("job".into(), json!(text(engine.get("job"))));
    o.insert("proj".into(), json!(text(engine.get("proj"))));
    o.insert("engine".into(), Value::Object(engine.clone()));
    o
}

/// Any document this program reads -> a schema-1 saved job (a new set of values): a
/// saved job as it is (a newer schema refused by name), a bare engine job `{job, items}`
/// wrapped as its `engine`, the drawing-set reader's job file converted (on the neutral
/// standards).
pub fn migrate(doc: &Value) -> Res<Map<String, Value>> {
    match detect_kind(doc) {
        "unknown" => {
            if !doc.is_object() {
                return Err(StoreError::new(format!("that is not a job of this program - a job file is a set of named values, not {}", kind_word(doc)), "job"));
            }
            Err(StoreError::new(
                "that file is not a job of this program - it has no items list and no engine / ui section (a job looks like {\"job\": \"1001\", \"items\": [ ... ]})",
                "job",
            ))
        }
        // read on the port's neutral standards (an import reads it on the standards in
        // use: `job_import::migrate_with`)
        "takeoff" => crate::job_import::convert_takeoff(doc.as_object().unwrap(), &almostcam_engine::Standards::neutral()).map(|r| r.0),
        "engine" => {
            let out = wrap_engine(doc.as_object().unwrap());
            check_shape(&out)?;
            Ok(out)
        }
        _ => {
            let d = doc.as_object().unwrap();
            let fmt = d.get("format").filter(|v| !v.is_null());
            if let Some(f) = fmt
                && !f.as_str().is_some_and(is_job_format)
            {
                return Err(StoreError::new(format!("this file says it is a '{}' file, not a job of this program", py_str(f)), "job"));
            }
            let v = match d.get("schema_version") {
                None if fmt.is_none() => Some(1),
                Some(Value::Number(n)) if !n.is_f64() => n.as_i64(),
                _ => None,
            };
            let Some(v) = v else {
                let shown = d.get("schema_version").map(crate::standards_save::py_repr).unwrap_or_else(|| "None".into());
                return Err(StoreError::new(format!("this job file has no usable schema_version ({shown}) - it cannot be opened safely"), "version"));
            };
            if v > SCHEMA_VERSION {
                return Err(StoreError::new(format!("saved by a newer version of this program (schema {v}) - update this program"), "version"));
            }
            let mut out = d.clone();
            if v < 1 && !out.get("engine").is_some_and(Value::is_object) && out.get("items").is_some_and(Value::is_array) {
                out = wrap_engine(&out);
            }
            out.insert("format".into(), json!(job_words().format));
            out.insert("schema_version".into(), json!(SCHEMA_VERSION));
            check_shape(&out)?;
            Ok(out)
        }
    }
}

/// {job, proj, items}: what the job list shows of a document.
fn summary(doc: &Map<String, Value>) -> (String, String, usize) {
    let (ui, eng) = (doc.get("ui"), doc.get("engine").and_then(Value::as_object));
    let n = ui.and_then(|u| u.get("items")).and_then(Value::as_array).or_else(|| eng.and_then(|e| e.get("items")).and_then(Value::as_array)).map_or(0, Vec::len);
    let pick = |k: &str| {
        let own = doc.get(k).filter(|v| truthy(Some(v)));
        text(own.or_else(|| eng.and_then(|e| e.get(k))))
    };
    (pick("job"), pick("proj"), n)
}

/// The document as it is written: stamped, in a stable key order.
fn stamp(doc: &Map<String, Value>, name: &str, clock: &Clock, version: &str) -> Map<String, Value> {
    let (job, proj, _) = summary(doc);
    let mut out = Map::new();
    out.insert("format".into(), json!(job_words().format));
    out.insert("schema_version".into(), json!(SCHEMA_VERSION));
    out.insert("app_version".into(), json!(version));
    out.insert("saved_utc".into(), json!(clock.utc));
    out.insert("name".into(), json!(name));
    out.insert("job".into(), json!(job));
    out.insert("proj".into(), json!(proj));
    for (k, v) in doc {
        if !out.contains_key(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn has_nan(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().any(has_nan),
        Value::Object(o) => o.values().any(has_nan),
        Value::Number(n) => n.as_f64().is_some_and(|f| !f.is_finite()),
        _ => false,
    }
}

fn dumps_doc(doc: &Map<String, Value>, pretty: bool) -> Res<Vec<u8>> {
    let v = Value::Object(doc.clone());
    if has_nan(&v) {
        return Err(StoreError::new("the job holds a value that is not a number (NaN or infinity) - nothing was saved; clear the field that shows it", "job"));
    }
    let text = if pretty { pyjson::dumps_indent_utf8(&v, 1) } else { pyjson::dumps_compact_utf8(&v) };
    if text.len() > MAX_BYTES {
        return Err(StoreError::new(
            format!("the job is {} MB - more than a job file can hold ({} MB); nothing was saved", text.len() / (1024 * 1024), MAX_BYTES / (1024 * 1024)),
            "job",
        ));
    }
    Ok(text.into_bytes())
}

/// Read a job document off disk (a byte-order mark allowed) and migrate it.
fn read_doc(path: &Path, label: &str) -> Res<Map<String, Value>> {
    let raw = std::fs::read(path).map_err(|e| StoreError::new(format!("'{label}' could not be read - {e}"), "job"))?;
    if raw.len() > MAX_BYTES {
        return Err(StoreError::new(format!("'{label}' is too large to be a job file"), "job"));
    }
    let text = String::from_utf8_lossy(&raw);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let data: Value = serde_json::from_str(text).map_err(|e| {
        let has_bak = bak_of(path).is_file();
        StoreError {
            message: format!("'{label}' could not be read - it is not valid JSON ({e}){}", if has_bak { "; its backup copy can be opened instead" } else { "" }),
            kind: "job",
            status: 400,
            backup: Some(has_bak),
        }
    })?;
    migrate(&data)
}

/// `POST /api/jobs/save`: write the job under its name (atomic, the version before kept
/// as `.bak`); a name already saved is refused (409) unless `overwrite`.
pub fn save_job(root: &Path, name: &Value, doc: &Value, overwrite: bool, clock: &Clock, version: &str) -> Res<Value> {
    let n = clean_name(name)?;
    if !doc.is_object() {
        return Err(StoreError::new(format!("nothing to save - the job must be a set of values, not {}", kind_word(doc)), "job"));
    }
    let migrated = migrate(doc)?;
    std::fs::create_dir_all(root).map_err(io)?;
    let existing = find_existing(root, &n);
    if existing.is_some() && !overwrite {
        return Err(StoreError::new(format!("a job named '{n}' is already saved - choose another name, or save over it"), "exists").status(409));
    }
    let fname = existing.unwrap_or_else(|| format!("{n}{}", job_words().ext));
    let stamped = stamp(&migrated, &n, clock, version);
    atomic_write(&root.join(&fname), &dumps_doc(&stamped, true)?, true).map_err(io)?;
    Ok(json!({"ok": true, "name": n, "file": fname, "saved_utc": clock.utc}))
}

/// `GET /api/jobs/open`: the migrated document of a saved job (or its backup copy).
pub fn open_job(root: &Path, name: &Value, backup: bool) -> Res<Value> {
    let n = clean_name(name)?;
    let Some(existing) = find_existing(root, &n) else {
        return Err(StoreError::new(format!("no saved job is named '{n}'"), "job").status(404));
    };
    let mut path = root.join(existing);
    if backup {
        path = bak_of(&path);
        if !path.is_file() {
            return Err(StoreError::new(format!("'{n}' has no backup copy"), "job").status(404));
        }
    }
    let mut doc = read_doc(&path, &format!("{n}{}", if backup { " (backup)" } else { "" }))?;
    doc.insert("name".into(), json!(n));
    Ok(json!({"doc": doc}))
}

fn mtime_iso(path: &Path) -> String {
    let Ok(t) = std::fs::metadata(path).and_then(|m| m.modified()) else { return String::new() };
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    crate::job_out::iso_of_unix(secs)
}

/// `GET /api/jobs`: the saved jobs, newest first; one that cannot be read is listed with
/// why.
pub fn list_jobs(root: &Path) -> Value {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for e in entries(root) {
        let ext = &job_words().ext;
        if !e.to_lowercase().ends_with(&ext.to_lowercase()) || e.starts_with(['_', '.']) {
            continue;
        }
        let path = root.join(&e);
        if !path.is_file() {
            continue;
        }
        let stem = e[..e.len() - ext.len()].to_string();
        let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let mut row = Map::new();
        for (k, v) in [("name", json!(stem)), ("file", json!(e)), ("saved_utc", json!("")), ("job", json!("")), ("proj", json!("")), ("items", json!(0)), ("bytes", json!(bytes))] {
            row.insert(k.into(), v);
        }
        match read_doc(&path, &stem) {
            Ok(doc) => {
                let (job, proj, n) = summary(&doc);
                let saved = text(doc.get("saved_utc"));
                row.insert("job".into(), json!(job));
                row.insert("proj".into(), json!(proj));
                row.insert("items".into(), json!(n));
                row.insert("saved_utc".into(), json!(if saved.is_empty() { mtime_iso(&path) } else { saved }));
                if doc.get("name").is_some_and(|v| truthy(Some(v))) {
                    row.insert("name".into(), json!(text(doc.get("name"))));
                }
            }
            Err(ex) => {
                row.insert("saved_utc".into(), json!(mtime_iso(&path)));
                row.insert("error".into(), json!(ex.message));
            }
        }
        out.push(row);
    }
    let key = |r: &Map<String, Value>| (text(r.get("saved_utc")), text(r.get("name")).to_lowercase());
    out.sort_by_key(|r| std::cmp::Reverse(key(r)));
    json!({"jobs": out, "dir": root.to_string_lossy()})
}

/// Move a file (and its `.bak`) into `_deleted/` under a stamped name - nothing is ever
/// removed.
fn move_to_deleted(root: &Path, path: &Path, stem: &str, clock: &Clock) -> Res<PathBuf> {
    let dest_dir = root.join(DELETED_DIR);
    std::fs::create_dir_all(&dest_dir).map_err(io)?;
    let base = format!("{stem}-{}", clock.stamp());
    let ext = &job_words().ext;
    let mut dest = dest_dir.join(format!("{base}{ext}"));
    let mut k = 1;
    while dest.exists() {
        k += 1;
        dest = dest_dir.join(format!("{base}-{k}{ext}"));
    }
    std::fs::rename(path, &dest).map_err(io)?;
    if bak_of(path).is_file() {
        std::fs::rename(bak_of(path), bak_of(&dest)).map_err(io)?;
    }
    Ok(dest)
}

/// `POST /api/jobs/delete`: the job moved to `_deleted/`.
pub fn delete_job(root: &Path, name: &Value, clock: &Clock) -> Res<Value> {
    let n = clean_name(name)?;
    let Some(existing) = find_existing(root, &n) else {
        return Err(StoreError::new(format!("no saved job is named '{n}'"), "job").status(404));
    };
    let dest = move_to_deleted(root, &root.join(existing), &n, clock)?;
    let file = dest.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    Ok(json!({"ok": true, "moved_to": Path::new(DELETED_DIR).join(file).to_string_lossy()}))
}

/// The one rolling crash-recovery copy.
pub fn autosave_path(root: &Path) -> PathBuf {
    root.join(format!("{AUTOSAVE_STEM}{}", job_words().ext))
}

/// `POST /api/jobs/autosave`: the rolling copy written (one line); `None` discards it
/// (moved to `_deleted/`).
pub fn autosave(root: &Path, doc: Option<&Value>, clock: &Clock, version: &str) -> Res<Value> {
    let path = autosave_path(root);
    let Some(doc) = doc.filter(|d| !d.is_null()) else {
        if path.is_file() {
            move_to_deleted(root, &path, AUTOSAVE_STEM, clock)?;
        }
        return Ok(json!({"ok": true, "discarded": true}));
    };
    if !doc.is_object() {
        return Err(StoreError::new(format!("nothing to autosave - the job must be a set of values, not {}", kind_word(doc)), "job"));
    }
    let migrated = migrate(doc)?;
    std::fs::create_dir_all(root).map_err(io)?;
    let stamped = stamp(&migrated, &text(doc.get("name")), clock, version);
    atomic_write(&path, &dumps_doc(&stamped, false)?, true).map_err(io)?;
    Ok(json!({"ok": true, "saved_utc": clock.utc}))
}

/// `GET /api/jobs/autosave`: {doc} or {doc: null}, with why when it cannot be read.
pub fn read_autosave(root: &Path) -> Value {
    let path = autosave_path(root);
    if !path.is_file() {
        return json!({"doc": null});
    }
    match read_doc(&path, "the autosave") {
        Ok(d) => json!({"doc": d}),
        Err(e) => json!({"doc": null, "error": e.message, "backup": e.backup.unwrap_or(false)}),
    }
}

// ---------------------------------------------------------------------------------------
// saved remnants
// ---------------------------------------------------------------------------------------

pub const REMNANTS_FILE: &str = "_remnants.json";
pub const REMNANTS_FORMAT: &str = "almostcam-remnants";
pub const MAX_REMNANTS: usize = 2000;

pub fn remnants_path(root: &Path) -> PathBuf {
    root.join(REMNANTS_FILE)
}

fn rem_err(m: impl Into<String>) -> StoreError {
    StoreError::new(m, "job")
}

fn rem_num(v: Option<&Value>, what: &str) -> Res<f64> {
    let x = v.and_then(almostcam_engine::specs::py_float).ok_or_else(|| rem_err(format!("{what} is needed - type the remnant's {what} in inches")))?;
    if x.is_nan() || x <= 0.0 || x.is_infinite() {
        return Err(rem_err(format!("{what} must be more than 0 - type the remnant's {what} in inches")));
    }
    Ok(x)
}

fn read_json(p: &Path) -> Option<Value> {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok())
}

/// The remnants in the file (its `.bak` when it cannot be read).
pub fn remnants(root: &Path) -> Vec<Map<String, Value>> {
    let p = remnants_path(root);
    if !p.is_file() {
        return Vec::new();
    }
    let Some(doc) = read_json(&p).or_else(|| read_json(&bak_of(&p))) else { return Vec::new() };
    let rows = if doc.is_object() { doc.get("remnants").cloned().unwrap_or(Value::Null) } else { doc };
    rows.as_array().into_iter().flatten().filter_map(Value::as_object).filter(|r| truthy(r.get("id"))).cloned().collect()
}

fn write_remnants(root: &Path, rows: &[Map<String, Value>]) -> Res<()> {
    let doc = json!({"format": REMNANTS_FORMAT, "version": 1, "remnants": rows});
    atomic_write(&remnants_path(root), (pyjson::dumps_indent(&doc, 1) + "\n").as_bytes(), true).map_err(io)
}

fn chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn clean_remnant(rec: &Map<String, Value>, clock: &mut Clock) -> Res<Map<String, Value>> {
    let w = rem_num(rec.get("w"), "width")?;
    let ln = rem_num(rec.get("len").or_else(|| rec.get("length")), "length")?;
    let word = |k: &str| rec.get(k).filter(|v| truthy(Some(v))).map(py_str);
    let mut o = Map::new();
    o.insert("id".into(), json!(word("id").unwrap_or_else(|| clock.id())));
    o.insert("w".into(), json!(py_round(w, 4)));
    o.insert("len".into(), json!(py_round(ln, 4)));
    o.insert("gauge".into(), json!(word("gauge").unwrap_or_default().trim()));
    o.insert("material".into(), json!(word("material").unwrap_or_else(|| "galvanized".into()).trim().to_lowercase().replace(' ', "_")));
    o.insert("note".into(), json!(chars(&word("note").unwrap_or_default(), 120)));
    o.insert("date".into(), json!(word("date").unwrap_or_else(|| clock.today.clone())));
    o.insert("job".into(), json!(chars(&word("job").unwrap_or_default(), 64)));
    o.insert("used".into(), rec.get("used").filter(|v| v.is_object()).cloned().unwrap_or(Value::Null));
    Ok(o)
}

/// `GET /api/remnants`: the remnants (open ones first, the largest first), the file and
/// how many are open.
pub fn remnant_listing(root: &Path) -> Value {
    let mut rows = remnants(root);
    let area = |r: &Map<String, Value>| r.get("w").and_then(almostcam_engine::specs::py_float).unwrap_or(0.0) * r.get("len").and_then(almostcam_engine::specs::py_float).unwrap_or(0.0);
    rows.sort_by(|a, b| {
        let ua = a.get("used").is_some_and(|v| !v.is_null());
        let ub = b.get("used").is_some_and(|v| !v.is_null());
        ua.cmp(&ub).then((-area(a)).total_cmp(&-area(b)))
    });
    let open = rows.iter().filter(|r| !truthy(r.get("used"))).count();
    json!({"remnants": rows, "path": remnants_path(root).to_string_lossy(), "open": open})
}

fn with_listing(root: &Path, first: (&str, Value)) -> Value {
    let mut o = Map::new();
    o.insert(first.0.into(), first.1);
    if let Value::Object(l) = remnant_listing(root) {
        o.extend(l);
    }
    Value::Object(o)
}

/// `POST /api/remnants/save`: a new remnant (its own id, not used).
pub fn save_remnant(root: &Path, rec: &Value, clock: &mut Clock) -> Res<Value> {
    let mut rows = remnants(root);
    let mut r = rec.as_object().cloned().unwrap_or_default();
    r.insert("id".into(), Value::Null);
    r.insert("used".into(), Value::Null);
    let r = clean_remnant(&r, clock)?;
    if rows.len() >= MAX_REMNANTS {
        return Err(rem_err(format!("the remnant list holds {MAX_REMNANTS} - remove some used ones first")));
    }
    rows.push(r.clone());
    write_remnants(root, &rows)?;
    Ok(with_listing(root, ("remnant", Value::Object(r))))
}

/// `POST /api/remnants/delete`.
pub fn delete_remnant(root: &Path, rid: &Value) -> Res<Value> {
    let rows = remnants(root);
    let id = text(Some(rid));
    let keep: Vec<_> = rows.iter().filter(|r| r.get("id").map(py_str) != Some(id.clone())).cloned().collect();
    if keep.len() == rows.len() {
        return Err(rem_err(format!("no remnant {} - the list may have changed; reopen the Nest", crate::standards_save::py_repr(&json!(id)))));
    }
    write_remnants(root, &keep)?;
    Ok(remnant_listing(root))
}

/// A remnant marked used by a job (after its programs are written).
pub fn mark_remnant_used(root: &Path, rid: &str, job: &str, clock: &Clock) -> Res<Option<Value>> {
    let mut rows = remnants(root);
    let mut hit = None;
    for r in &mut rows {
        if r.get("id").map(py_str).as_deref() == Some(rid) {
            r.insert("used".into(), json!({"date": clock.today, "job": job}));
            hit = Some(Value::Object(r.clone()));
        }
    }
    if hit.is_some() {
        write_remnants(root, &rows)?;
    }
    Ok(hit)
}

/// `POST /api/remnants/import`: the rows the file does not hold yet (same width, length,
/// gauge and date) come in.
pub fn import_remnants(root: &Path, rows_in: &Value, clock: &mut Clock) -> Res<Value> {
    let Some(given) = rows_in.as_array() else { return Err(rem_err("remnants to import must be a list")) };
    let mut rows = remnants(root);
    let key = |r: &Map<String, Value>| ["w", "len", "gauge", "date"].map(|k| r.get(k).cloned().unwrap_or(Value::Null).to_string()).join("|");
    let mut seen: Vec<String> = rows.iter().map(key).collect();
    let mut added = 0;
    for raw in given.iter().take(500) {
        let Some(raw) = raw.as_object() else { continue };
        let mut r = raw.clone();
        r.insert("id".into(), Value::Null);
        r.insert("used".into(), Value::Null);
        let Ok(r) = clean_remnant(&r, clock) else { continue };
        let k = key(&r);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        rows.push(r);
        added += 1;
    }
    if added > 0 {
        write_remnants(root, &rows)?;
    }
    Ok(with_listing(root, ("added", json!(added))))
}

/// One remnant by id.
pub fn find_remnant(root: &Path, rid: &str) -> Option<Map<String, Value>> {
    remnants(root).into_iter().find(|r| r.get("id").map(py_str).as_deref() == Some(rid))
}

// ---------------------------------------------------------------------------------------
// the page's own choices
// ---------------------------------------------------------------------------------------

pub const PREFS_FILE: &str = "_ui_prefs.json";
pub const PREFS_FORMAT: &str = "almostcam-ui-prefs";
pub const PREFS_MAX_BYTES: usize = 200_000;
pub const DENSITIES: [&str; 3] = ["S", "M", "L"];
/// The choices the page keeps, in the order a refusal lists them.
pub const PREF_KEYS: [&str; 4] = ["favs", "fit_density", "setup_checks", "import_map"];

pub fn prefs_path(root: &Path) -> PathBuf {
    root.join(PREFS_FILE)
}

/// The choices in the file (its `.bak` when the file cannot be read).
pub fn prefs(root: &Path) -> Map<String, Value> {
    let p = prefs_path(root);
    for f in [p.clone(), bak_of(&p)] {
        if !f.is_file() {
            continue;
        }
        let Some(doc) = read_json(&f) else { continue };
        if let Some(pr) = doc.get("prefs").and_then(Value::as_object) {
            return pr.iter().filter(|(k, _)| PREF_KEYS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        }
    }
    Map::new()
}

fn write_prefs(root: &Path, p: &Map<String, Value>) -> Res<()> {
    let data = pyjson::dumps_indent(&json!({"format": PREFS_FORMAT, "version": 1, "prefs": p}), 1) + "\n";
    if data.len() > PREFS_MAX_BYTES {
        return Err(rem_err(format!(
            "the page's choices would take {} KB - more than the {} KB kept; clear some favourites or import columns",
            data.len() / 1000,
            PREFS_MAX_BYTES / 1000
        )));
    }
    atomic_write(&prefs_path(root), data.as_bytes(), true).map_err(io)
}

fn check_pref(key: &str, v: &Value) -> Res<Value> {
    let take = |s: String, n: usize| chars(&s, n);
    match key {
        "favs" => {
            let Some(a) = v.as_array() else { return Err(rem_err("favourites must be a list of fitting names")) };
            let mut out: Vec<String> = Vec::new();
            for n in a {
                let n = take(py_str(n).trim().to_string(), 120);
                if !n.is_empty() && !out.contains(&n) {
                    out.push(n);
                }
            }
            out.truncate(500);
            Ok(json!(out))
        }
        "fit_density" => {
            let t = if truthy(Some(v)) { py_str(v) } else { String::new() }.trim().to_uppercase();
            if !DENSITIES.contains(&t.as_str()) {
                return Err(rem_err(format!("the tile size must be one of {} (got {})", DENSITIES.join(", "), if t.is_empty() { "nothing" } else { &t })));
            }
            Ok(json!(t))
        }
        "setup_checks" => {
            let Some(o) = v.as_object() else { return Err(rem_err("the checklist ticks must be an object of block names")) };
            Ok(Value::Object(o.iter().take(2000).map(|(k, t)| (take(k.clone(), 120), json!(truthy(Some(t))))).collect()))
        }
        _ => {
            let Some(o) = v.as_object() else { return Err(rem_err("the import columns must be an object")) };
            let by = o.get("byHeader").and_then(Value::as_object).cloned().unwrap_or_default();
            let units = take(o.get("units").filter(|u| truthy(Some(u))).map(py_str).unwrap_or_else(|| "in".into()), 8);
            let by: Map<String, Value> = by.iter().take(400).map(|(k, f)| (take(k.clone(), 120), json!(take(py_str(f), 60)))).collect();
            Ok(json!({"units": units, "byHeader": by}))
        }
    }
}

/// `GET /api/ui_prefs`.
pub fn prefs_listing(root: &Path) -> Value {
    json!({"prefs": prefs(root), "path": prefs_path(root).to_string_lossy()})
}

/// `POST /api/ui_prefs/set`: one choice set (its key one of the four, its value checked).
pub fn save_pref(root: &Path, key: &str, value: &Value) -> Res<Value> {
    if !PREF_KEYS.contains(&key) {
        let mut ks = PREF_KEYS.to_vec();
        ks.sort();
        return Err(rem_err(format!("no page choice {} - the page keeps {}", crate::standards_save::py_repr(&json!(key)), ks.join(", "))));
    }
    let mut p = prefs(root);
    p.insert(key.into(), check_pref(key, value)?);
    write_prefs(root, &p)?;
    Ok(prefs_listing(root))
}

/// `POST /api/ui_prefs/import`: what a browser kept, joined with what the file holds -
/// the file's favourites first then the browser's new ones, ticks joined (a tick wins),
/// import headers joined (the browser's word wins), the tile size the browser's.
pub fn import_prefs(root: &Path, given: &Value) -> Res<Value> {
    let Some(given) = given.as_object() else { return Err(rem_err("the choices to move must be an object")) };
    let mut p = prefs(root);
    let mut moved = Vec::new();
    for (key, raw) in given {
        if !PREF_KEYS.contains(&key.as_str()) {
            continue;
        }
        let Ok(mut v) = check_pref(key, raw) else { continue };
        match (key.as_str(), p.get(key)) {
            ("favs", Some(Value::Array(have))) => {
                let mut all = have.clone();
                all.extend(v.as_array().unwrap().iter().filter(|n| !have.contains(n)).cloned());
                v = Value::Array(all);
            }
            ("setup_checks", Some(Value::Object(have))) => {
                let mut all = have.clone();
                for (k, t) in v.as_object().unwrap() {
                    if truthy(Some(t)) {
                        all.insert(k.clone(), json!(true));
                    }
                }
                v = Value::Object(all);
            }
            ("import_map", Some(Value::Object(have))) => {
                let mut by = have.get("byHeader").and_then(Value::as_object).cloned().unwrap_or_default();
                by.extend(v["byHeader"].as_object().cloned().unwrap_or_default());
                v = json!({"units": v["units"], "byHeader": by});
            }
            _ => {}
        }
        p.insert(key.clone(), v);
        moved.push(key.clone());
    }
    if !moved.is_empty() {
        write_prefs(root, &p)?;
    }
    let mut o = Map::new();
    o.insert("moved".into(), json!(moved));
    if let Value::Object(l) = prefs_listing(root) {
        o.extend(l);
    }
    Ok(Value::Object(o))
}

// ---------------------------------------------------------------------------------------
// label templates (files `<id>.label.json` in the shop's templates folder)
// ---------------------------------------------------------------------------------------

fn label_err(m: impl Into<String>) -> StoreError {
    StoreError::new(m, "labels")
}

fn is_builtin(id: &str) -> bool {
    crate::designer::builtin().iter().any(|b| b.get("id").and_then(Value::as_str) == Some(id))
}

fn template_path(root: &Path, tid: &str) -> Res<PathBuf> {
    let id = crate::designer::clean_id(tid);
    if id.is_empty() {
        return Err(label_err("no template id"));
    }
    Ok(root.join(format!("{id}{}", crate::designer::TEMPLATE_EXT)))
}

/// `GET /api/label_templates`: the built-in templates, then the shop's own (sorted by
/// file), each {id, name, builtin, series, fields (count)}; one that cannot be read is
/// listed with why.
pub fn list_templates(root: &Path) -> Value {
    let mut out: Vec<Value> = crate::designer::builtin()
        .iter()
        .map(|t| json!({"id": t["id"], "name": t["name"], "builtin": true, "series": t["series"], "fields": t["fields"].as_array().map_or(0, Vec::len)}))
        .collect();
    let mut names: Vec<String> = if root.is_dir() { entries(root) } else { Vec::new() };
    names.sort();
    for fn_ in names.into_iter().filter(|f| f.ends_with(crate::designer::TEMPLATE_EXT)) {
        let id = fn_[..fn_.len() - crate::designer::TEMPLATE_EXT.len()].to_string();
        let got = std::fs::read_to_string(root.join(&fn_)).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())).and_then(|v| crate::designer::validate(&v));
        match got {
            Ok(t) => {
                let v = t.to_value();
                out.push(json!({"id": t.id, "name": t.name, "builtin": false, "series": v["series"], "fields": t.fields.len(), "logo": t.logo_png.is_some()}));
            }
            Err(e) => out.push(json!({"id": id, "name": fn_, "builtin": false, "error": e})),
        }
    }
    Value::Array(out)
}

/// `POST /api/label_templates/save`: the template checked and written as
/// `<id>.label.json` (a built-in one is saved under a new name only).
pub fn save_template(tpl: &Value, root: &Path, overwrite: bool) -> Res<Value> {
    let t = crate::designer::validate(tpl).map_err(label_err)?;
    let quoted = crate::standards_save::py_repr(&json!(t.name));
    if is_builtin(&t.id) {
        return Err(label_err(format!("{quoted} is a built-in template - save it under a new name")));
    }
    let p = template_path(root, &t.id)?;
    if p.exists() && !overwrite {
        return Err(label_err(format!("a template named {quoted} exists")));
    }
    std::fs::create_dir_all(root).map_err(io)?;
    // the file's keys in the order the program writes them
    let v = t.to_value();
    let mut doc = Map::new();
    for k in ["format", "id", "name", "series", "fields"] {
        if let Some(x) = v.get(k) {
            doc.insert(k.into(), x.clone());
        }
    }
    for (k, x) in v.as_object().into_iter().flatten() {
        if !doc.contains_key(k) {
            doc.insert(k.clone(), x.clone());
        }
    }
    atomic_write(&p, pyjson::dumps_indent(&Value::Object(doc), 1).as_bytes(), false).map_err(io)?;
    Ok(json!({"id": t.id, "name": t.name, "path": p.to_string_lossy()}))
}

/// `POST /api/label_templates/delete`: the file MOVED into `_deleted/` (a built-in one
/// cannot be deleted).
pub fn delete_template(tid: &str, root: &Path) -> Res<Value> {
    if is_builtin(tid) {
        return Err(label_err("a built-in template cannot be deleted"));
    }
    let p = template_path(root, tid)?;
    if !p.is_file() {
        return Err(label_err(format!("there is no label template {}", crate::standards_save::py_repr(&json!(tid)))));
    }
    let dd = root.join("_deleted");
    std::fs::create_dir_all(&dd).map_err(io)?;
    let mut k = 1;
    let dst = loop {
        let d = dd.join(format!("{}-{k}{}", crate::designer::clean_id(tid), crate::designer::TEMPLATE_EXT));
        if !d.exists() {
            break d;
        }
        k += 1;
    };
    std::fs::rename(&p, &dst).map_err(io)?;
    Ok(json!({"id": tid, "moved_to": dst.to_string_lossy()}))
}
