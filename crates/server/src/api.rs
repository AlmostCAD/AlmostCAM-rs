//! Every request the classic page (and the hub) sends, answered as the classic server
//! answers it: the same paths, methods, status codes, content types, download names and
//! bodies, on the ported engine. A request this program cannot answer yet is refused in
//! words, never answered with a made-up success.

use crate::http::{Request, Response, parse_qs, q_first, split_target};
use crate::places::{Places, realpath, relpath};
use almostcam_engine::job::{ErrorKind, Item, Job, JobError};
use almostcam_engine::pipeline::py_str;
use almostcam_engine::pyjson;
use almostcam_engine::run::ItemError;
use almostcam_engine::standards::{Standards, truthy};
use almostcam_labels::page::{self, PageEnv, json_kind};
use almostcam_labels::stores::{self, Clock, StoreError};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The program's version (what the page and the diagnostics show).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The longest job number: it names the program files and the job's folder.
pub const MAX_JOB_NUMBER: usize = 64;

/// What one API call answers: status, content type, body, a download's file name.
#[derive(Clone, Debug, PartialEq)]
pub struct ApiResult {
    pub status: u16,
    pub content_type: String,
    pub body: Body,
    pub filename: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Json(Value),
    Bytes(Vec<u8>),
}

impl ApiResult {
    pub fn json(v: Value) -> Self {
        Self::json_status(200, v)
    }
    pub fn json_status(status: u16, v: Value) -> Self {
        Self { status, content_type: "application/json".into(), body: Body::Json(v), filename: None }
    }
    pub fn bytes(status: u16, content_type: &str, b: Vec<u8>, filename: Option<String>) -> Self {
        Self { status, content_type: content_type.into(), body: Body::Bytes(b), filename }
    }
    /// The page's refusal: {error, kind?, ...extra}.
    pub fn error(msg: impl Into<String>, status: u16, kind: Option<&str>, extra: Map<String, Value>) -> Self {
        let mut o = Map::new();
        o.insert("error".into(), json!(msg.into()));
        if let Some(k) = kind {
            o.insert("kind".into(), json!(k));
        }
        o.extend(extra);
        Self::json_status(status, Value::Object(o))
    }
    /// The answer as HTTP: a JSON body written as the classic server writes it.
    pub fn into_response(self) -> Response {
        let body = match self.body {
            Body::Json(v) => pyjson::dumps(&v).into_bytes(),
            Body::Bytes(b) => b,
        };
        Response { status: self.status, content_type: self.content_type, body, filename: self.filename }
    }
}

/// A refusal on its way out of a handler.
#[derive(Debug)]
pub enum Fail {
    /// 400 {error, kind: "job", ask?}.
    Job(JobError),
    /// A store's refusal (its own status, kind and backup flag).
    Store(StoreError),
    /// 400 {error, kind: <kind>}.
    Kind(String, &'static str),
    /// 500 {error: "<Type>: <words>"}.
    Server(String),
}

impl From<JobError> for Fail {
    fn from(e: JobError) -> Self {
        Fail::Job(e)
    }
}

impl From<StoreError> for Fail {
    fn from(e: StoreError) -> Self {
        Fail::Store(e)
    }
}

fn job_err(m: impl Into<String>) -> Fail {
    Fail::Job(JobError::new(m))
}

fn io500(e: std::io::Error) -> Fail {
    Fail::Server(format!("OSError: {e}"))
}

type R = Result<ApiResult, Fail>;

/// The answer to a refusal, and the warning the log keeps of it.
fn fail_result(f: Fail, log: &crate::Log) -> ApiResult {
    match f {
        Fail::Job(e) => {
            log.warning(&format!("job: {}", e.message));
            let mut extra = Map::new();
            let kind = if e.kind == ErrorKind::Nest { "nest" } else { "job" };
            if let ErrorKind::Question { ask } = &e.kind
                && truthy(Some(ask))
            {
                extra.insert("ask".into(), ask.clone());
            }
            ApiResult::error(e.message, 400, Some(kind), extra)
        }
        Fail::Store(e) => {
            log.warning(&format!("{}: {}", e.kind, e.message));
            ApiResult::json_status(e.status, e.body())
        }
        Fail::Kind(m, k) => {
            log.warning(&format!("{k}: {m}"));
            ApiResult::error(m, 400, Some(k), Map::new())
        }
        Fail::Server(m) => {
            log.error(&m);
            ApiResult::error(m, 500, None, Map::new())
        }
    }
}

/// A page function's (status, body) answer.
fn page_answer((status, body): (u16, Value)) -> ApiResult {
    ApiResult::json_status(status, body)
}

/// The server's state: where things are, and the log.
pub struct Server {
    pub places: Places,
    pub log: crate::Log,
    /// May it show a folder on the desktop (OPEN FOLDER)? `server_for` says yes where the
    /// desktop can; a test server says no, so no window ever opens on the PC running it.
    pub desktop: bool,
}

impl Server {
    /// The standards file in use, read now (a SAVE & LOCK takes effect at once).
    fn std(&self) -> Result<Standards, Fail> {
        let p = self.places.standards_path();
        let text = std::fs::read_to_string(&p).map_err(|e| Fail::Server(format!("FileNotFoundError: {e}: '{}'", p.display())))?;
        Standards::from_json(&text).map_err(|e| Fail::Server(format!("JSONDecodeError: {e}")))
    }

    fn neutral(&self) -> bool {
        self.places.profile_info()["neutral"].as_bool().unwrap_or(true)
    }

    fn env(&self, std: &Standards) -> PageEnv {
        PageEnv {
            version: VERSION.into(),
            license: page::unrestricted_license(),
            profile: self.places.profile_info(),
            can_open_folder: self.desktop && can_open_folder(),
            first_run: almostcam_labels::first_run::first_run_payload(&std.data, &self.places.app_dir, self.neutral()),
        }
    }

    fn options(&self, std: &Standards) -> Value {
        page::options(std, &self.env(std))
    }

    /// One API call (the transport-neutral core): never panics, a refusal is an answer.
    pub fn api_call(&self, method: &str, target: &str, payload: &Value) -> ApiResult {
        let t0 = std::time::Instant::now();
        let res = self.dispatch(method, target, payload).unwrap_or_else(|f| fail_result(f, &self.log));
        self.log.request(method, target, res.status, t0.elapsed().as_secs_f64() * 1000.0);
        res
    }

    fn dispatch(&self, method: &str, target: &str, payload: &Value) -> R {
        let (path, query) = split_target(target);
        let q = parse_qs(query);
        let m = method.to_ascii_uppercase();
        let route = (m.as_str(), path);
        match route {
            ("GET", "/api/options") => Ok(ApiResult::json(self.options(&self.std()?))),
            ("GET", "/api/standards") => {
                let p = self.places.standards_path();
                let b = std::fs::read(&p).map_err(io500)?;
                Ok(ApiResult::bytes(200, "application/json", b, None))
            }
            ("GET", "/api/fittings") => Ok(ApiResult::json(page::fittings(&self.env(&self.std()?)))),
            ("GET", "/api/taxonomy") => {
                let p = self.places.root.join("ductlib").join("fittings").join("taxonomy.json");
                match std::fs::read(&p) {
                    Ok(b) => Ok(ApiResult::bytes(200, "application/json", b, None)),
                    Err(_) => Ok(ApiResult::error(
                        "the fitting names list (ductlib/fittings/taxonomy.json) is not in this program's folder - this program does not carry one of its own",
                        404,
                        Some("job"),
                        Map::new(),
                    )),
                }
            }
            ("GET", "/api/download") => self.download(&q),
            ("POST", "/api/preview") => self.preview(&job_body(payload, "/api/preview")?),
            ("POST", "/api/mesh") => Ok(page_answer(page::mesh(payload, &self.std()?))),
            ("POST", "/api/split") => Ok(page_answer(page::split(payload, &self.std()?))),
            ("POST", "/api/blank") => Ok(page_answer(page::blank_answer(payload, &self.std()?))),
            ("POST", "/api/generate") => self.generate(&job_body(payload, "/api/generate")?),
            ("GET", "/api/first_cut_checklist") => {
                let md = almostcam_labels::first_run::checklist_markdown(&self.std()?.data);
                Ok(ApiResult::bytes(200, "text/plain; charset=utf-8", md.into_bytes(), None))
            }
            ("POST", "/api/first_run") => {
                let std = self.std()?;
                let now = almostcam_labels::job_out::utc_now_iso().replace('Z', "+00:00");
                Ok(page_answer(almostcam_labels::first_run::post_first_run(payload, &std.data, &self.places.app_dir, self.neutral(), &now)))
            }
            ("POST", "/api/spec_resolve") => Ok(page_answer(page::spec_resolve(payload, &self.std()?))),
            ("POST", "/api/notch_preview") => Ok(page_answer(page::notch_preview(payload, &self.std()?))),
            ("POST", "/api/standards") => Ok(page_answer(almostcam_labels::standards_save::save_answer(payload, &self.places.standards_path()))),
            ("GET", "/api/jobs") => Ok(ApiResult::json(stores::list_jobs(&self.places.jobs_dir()))),
            ("POST", "/api/jobs/save") => {
                let b = named_body(payload, "/api/jobs/save")?;
                let get = |k: &str| b.get(k).cloned().unwrap_or(Value::Null);
                let over = yes_word(b.get("overwrite"));
                Ok(ApiResult::json(stores::save_job(&self.places.jobs_dir(), &get("name"), &get("doc"), over, &Clock::system(), VERSION)?))
            }
            ("GET", "/api/jobs/open") => {
                let name = q_first(&q, "name").unwrap_or("");
                let backup = matches!(q_first(&q, "backup").unwrap_or(""), "1" | "true" | "yes");
                Ok(ApiResult::json(stores::open_job(&self.places.jobs_dir(), &json!(name), backup)?))
            }
            ("POST", "/api/jobs/delete") => {
                let b = named_body(payload, "/api/jobs/delete")?;
                Ok(ApiResult::json(stores::delete_job(&self.places.jobs_dir(), b.get("name").unwrap_or(&Value::Null), &Clock::system())?))
            }
            ("POST", "/api/dxf/parse") => Ok(page_answer(page::dxf_parse(payload, &self.std()?))),
            ("POST", "/api/jobs/import") => Ok(ApiResult::json(almostcam_labels::job_import::import_doc(payload, &self.std()?)?)),
            ("POST", "/api/jobs/import_table") => Ok(page_answer(page::import_table(payload, &self.std()?))),
            ("POST", "/api/jobs/autosave") => {
                let b = named_body(payload, "/api/jobs/autosave")?;
                Ok(ApiResult::json(stores::autosave(&self.places.jobs_dir(), b.get("doc"), &Clock::system(), VERSION)?))
            }
            ("GET", "/api/jobs/autosave") => Ok(ApiResult::json(stores::read_autosave(&self.places.jobs_dir()))),
            ("POST", "/api/jobs/compare") => {
                let b = named_body(payload, "/api/jobs/compare")?;
                Ok(ApiResult::json(almostcam_labels::job_import::compare_items(b.get("pairs"), &self.std()?)?))
            }
            ("GET", "/api/job_files") => self.job_files(&q),
            ("POST", "/api/report") => self.report(&named_body(payload, "/api/report")?),
            ("POST", "/api/labels") => self.labels(&named_body(payload, "/api/labels")?),
            ("POST", "/api/fillers/shop_list") => self.filler_shop_list(&named_body(payload, "/api/fillers/shop_list")?),
            ("GET", "/api/remnants") => Ok(ApiResult::json(stores::remnant_listing(&self.places.jobs_dir()))),
            ("POST", "/api/remnants/save") => {
                let b = named_body(payload, "/api/remnants/save")?;
                Ok(ApiResult::json(stores::save_remnant(&self.places.jobs_dir(), &Value::Object(b), &mut Clock::system())?))
            }
            ("POST", "/api/remnants/delete") => {
                let b = named_body(payload, "/api/remnants/delete")?;
                Ok(ApiResult::json(stores::delete_remnant(&self.places.jobs_dir(), b.get("id").unwrap_or(&Value::Null))?))
            }
            ("POST", "/api/remnants/import") => {
                let b = named_body(payload, "/api/remnants/import")?;
                Ok(ApiResult::json(stores::import_remnants(&self.places.jobs_dir(), b.get("remnants").unwrap_or(&Value::Null), &mut Clock::system())?))
            }
            ("GET", "/api/ui_prefs") => Ok(ApiResult::json(stores::prefs_listing(&self.places.jobs_dir()))),
            ("POST", "/api/ui_prefs/set") => {
                let b = named_body(payload, "/api/ui_prefs/set")?;
                let key = b.get("key").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
                Ok(ApiResult::json(stores::save_pref(&self.places.jobs_dir(), &key, b.get("value").unwrap_or(&Value::Null))?))
            }
            ("POST", "/api/ui_prefs/import") => {
                let b = named_body(payload, "/api/ui_prefs/import")?;
                Ok(ApiResult::json(stores::import_prefs(&self.places.jobs_dir(), b.get("prefs").unwrap_or(&Value::Null))?))
            }
            _ if path.starts_with("/api/label_templates") || route == ("POST", "/api/label_preview") => self.label_templates(route, &q, payload),
            ("GET", "/api/diagnostics") => self.diagnostics(),
            ("POST", "/api/open_folder") => self.open_folder(&named_body(payload, "/api/open_folder")?),
            _ => Ok(ApiResult::error("not found", 404, None, Map::new())),
        }
    }

    // -----------------------------------------------------------------------------------
    // the job: preview, generate, reports, labels
    // -----------------------------------------------------------------------------------

    fn preview(&self, job: &Map<String, Value>) -> R {
        let std = self.std()?;
        let j = job_of(job);
        let mut out = match almostcam_labels::job_geometry::job_geometry_with_errors(&j, &std, true) {
            Ok(v) => v,
            Err((e, errs)) if e.kind == ErrorKind::ItemsFailed => return Ok(items_failed(&e.message, &errs, None, Map::new())),
            Err((e, _)) => return Err(Fail::Job(e)),
        };
        // the accessories of every item that was cut (the spec engine settles each first)
        let failed: Vec<String> = out["item_errors"].as_array().map(|a| a.iter().map(|e| py_str(&e["name"])).collect()).unwrap_or_default();
        let items: Vec<Item> = j
            .items
            .iter()
            .filter(|i| !i.get("name").and_then(Value::as_str).is_some_and(|n| failed.iter().any(|f| f == n)))
            .map(|i| almostcam_engine::specs::resolve_item(i, &std, Some(job)).map(|r| r.0).unwrap_or_else(|_| i.clone()))
            .collect();
        let acc = almostcam_engine::accessories::rollup(&items, &std);
        out.as_object_mut().unwrap().insert("accessories".into(), acc);
        Ok(ApiResult::json(out))
    }

    fn generate(&self, job: &Map<String, Value>) -> R {
        let name = job_number(job)?;
        let out_dir = self.places.out_root.join(&name);
        let skip = yes_word(job.get("skip_failed"));
        let std = self.std()?;
        let j = job_of(job);
        let n_items = j.items.len();
        let run = match almostcam_engine::run::run_job_with_errors(&j, &std, true) {
            Ok(r) => r,
            Err((e, errs)) if e.kind == ErrorKind::ItemsFailed => {
                let some = errs.len() < n_items;
                let mut extra = Map::new();
                extra.insert("can_skip".into(), json!(some));
                return Ok(items_failed(&e.message, &errs, some.then_some("items_failed"), extra));
            }
            Err((e, _)) => return Err(Fail::Job(e)),
        };
        if !run.item_errors.is_empty() && !skip {
            let msg = format!(
                "{} - nothing was written; fix them, or generate with skip_failed to cut the rest.",
                almostcam_engine::run::items_failed_message(&run.item_errors, n_items)
            );
            let some = run.item_errors.len() < n_items;
            let mut extra = Map::new();
            extra.insert("can_skip".into(), json!(some));
            return Ok(items_failed(&msg, &run.item_errors, some.then_some("items_failed"), extra));
        }
        std::fs::create_dir_all(&out_dir).map_err(io500)?;
        let existing = dir_names(&out_dir);
        let (today, now) = (almostcam_labels::local_time::today(), almostcam_labels::job_out::utc_now_iso());
        let templates = self.places.templates_path();
        let inp = almostcam_labels::job_out::OutInputs { skip_failed: true, date: &today, generated: &now, existing: &existing, templates: Some(&templates) };
        let files = almostcam_labels::job_out::job_files_of_run(&j, &std, &run, &inp).map_err(job_err)?;
        let mut paths = Vec::new();
        for f in &files {
            let p = out_dir.join(&f.name);
            std::fs::write(&p, &f.bytes).map_err(io500)?;
            paths.push(p);
        }
        // a job that started on a saved remnant has now used it
        if let Some(rem) = job.get("start_remnant").and_then(Value::as_object)
            && let Some(id) = rem.get("id").filter(|v| truthy(Some(v)))
            && let Err(e) = stores::mark_remnant_used(&self.places.jobs_dir(), &py_str(id), &name, &Clock::system())
        {
            self.log.warning(&format!("remnant: {}", e.message));
        }
        let rows: Vec<Value> = paths
            .iter()
            .map(|p| {
                let rel = relpath(p, &self.places.out_root).unwrap_or_default();
                json!({"rel": rel, "name": file_name(p), "size": file_size(p), "mtime": mtime(p)})
            })
            .collect();
        let skipped = paths
            .iter()
            .find(|p| file_name(p).ends_with("-job.json"))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("skipped").filter(|s| truthy(Some(s))).cloned())
            .unwrap_or(json!([]));
        let mut res = Map::new();
        res.insert("files".into(), Value::Array(rows));
        res.insert("out_dir".into(), json!(out_dir.to_string_lossy()));
        res.insert("skipped".into(), skipped);
        if let Some(o) = job.get("only").filter(|v| !v.is_null()) {
            res.insert("recut".into(), o.clone());
        }
        Ok(ApiResult::json(Value::Object(res)))
    }

    /// A file in the out folder, as `_file_row` lists it.
    fn file_row(&self, p: &Path) -> Value {
        let rel = relpath(p, &self.places.out_root).unwrap_or_default().replace(std::path::MAIN_SEPARATOR, "/");
        json!({"rel": rel, "name": file_name(p), "size": file_size(p), "mtime": mtime(p)})
    }

    fn job_files(&self, q: &[(String, String)]) -> R {
        let mut j = Map::new();
        j.insert("job".into(), json!(q_first(q, "job").unwrap_or("0000")));
        let name = job_number(&j)?;
        let out_dir = self.places.out_root.join(&name);
        let mut rows: Vec<Value> = Vec::new();
        if out_dir.is_dir() {
            for f in dir_names(&out_dir) {
                let p = out_dir.join(&f);
                if p.is_file() && !f.starts_with('.') {
                    rows.push(self.file_row(&p));
                }
            }
        }
        rows.sort_by(|a, b| {
            let k = |r: &Value| (-(r["mtime"].as_f64().unwrap_or(0.0).round_ties_even() as i64), py_str(&r["name"]));
            k(a).cmp(&k(b))
        });
        Ok(ApiResult::json(json!({"job": name, "out_dir": out_dir.to_string_lossy(), "files": rows})))
    }

    fn report(&self, body: &Map<String, Value>) -> R {
        let job = job_body(body.get("job").unwrap_or(&Value::Null), "/api/report")?;
        if !truthy(job.get("items")) {
            return Err(job_err("the job has no items - there is nothing to report"));
        }
        let name = job_number(&job)?;
        let out_dir = self.places.out_root.join(&name);
        let kind = body.get("kind").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "shop_ticket".into());
        let fmt = body.get("format").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| "pdf".into());
        almostcam_labels::report_pdf::check_kind(&kind, &fmt).map_err(|m| Fail::Kind(m, "job"))?;
        let std = self.std()?;
        let mut jdoc = job.clone();
        jdoc.shift_remove("only");
        let j = job_of(&jdoc);
        let run = almostcam_engine::run::run_job(&j, &std, true).map_err(Fail::Job)?;
        let (progs, _) = almostcam_post::programs::job_programs(&j, &std, &run).map_err(job_err)?;
        let names: Vec<String> = progs.iter().map(|p| p.0.clone()).collect();
        let mstd = run.std_or(&std);
        let feeds: Vec<f64> = run
            .sheets
            .iter()
            .map(|sh| {
                let (m, g) = sh.stock.clone().unwrap_or_default();
                almostcam_post::programs::post_for(&j, mstd, &g, &m).map(|p| p.feed()).unwrap_or(0.0)
            })
            .collect();
        let (date, time) = (almostcam_labels::local_time::today(), almostcam_labels::local_time::clock());
        let inp = almostcam_labels::reports::ReportInputs { programs: &names, feeds: &feeds, date: &date, time: &time, version: VERSION };
        let rf = almostcam_labels::report_pack::report(&job, &std, &run, &inp, &kind, &fmt).map_err(|m| Fail::Kind(m, "job"))?;
        almostcam_labels::report_pdf::save(&out_dir, &rf).map_err(|e| Fail::Server(format!("OSError: {e}")))?;
        let row = self.file_row(&out_dir.join(&rf.file));
        let mut o = Map::new();
        o.insert("file".into(), json!(rf.file));
        o.insert("out_dir".into(), json!(out_dir.to_string_lossy()));
        for k in ["rel", "size", "mtime"] {
            o.insert(k.into(), row[k].clone());
        }
        o.insert("kind".into(), json!(rf.kind));
        o.insert("format".into(), json!(rf.format));
        if let Some(p) = rf.pages {
            o.insert("pages".into(), json!(p));
        }
        Ok(ApiResult::json(Value::Object(o)))
    }

    fn labels(&self, body: &Map<String, Value>) -> R {
        let mut job = job_body(body.get("job").unwrap_or(&Value::Null), "/api/labels")?;
        job.insert("only".into(), body.get("only").cloned().unwrap_or(Value::Null));
        let name = job_number(&job)?;
        let out_dir = self.places.out_root.join(&name);
        let std = self.std()?;
        let j = job_of(&job);
        std::fs::create_dir_all(&out_dir).map_err(io500)?;
        let existing = dir_names(&out_dir);
        let today = almostcam_labels::local_time::today();
        let templates = self.places.templates_path();
        let inp = almostcam_labels::job_out::OutInputs { skip_failed: true, date: &today, generated: "", existing: &existing, templates: Some(&templates) };
        let files = almostcam_labels::job_out::reprint_files(&j, &std, &inp).map_err(job_err)?;
        let mut rows = Vec::new();
        for f in files {
            let p = out_dir.join(&f.name);
            std::fs::write(&p, &f.bytes).map_err(io500)?;
            rows.push(self.file_row(&p));
        }
        Ok(ApiResult::json(json!({"files": rows, "out_dir": out_dir.to_string_lossy()})))
    }

    // -----------------------------------------------------------------------------------
    // the shop's filler list, label templates, diagnostics, folders, downloads
    // -----------------------------------------------------------------------------------

    fn filler_shop_list(&self, body: &Map<String, Value>) -> R {
        let Some(parts) = body.get("parts").and_then(Value::as_array) else {
            return Err(job_err("the filler list must be a list of parts"));
        };
        let mut clean = Vec::new();
        for (k, prt) in parts.iter().take(200).enumerate() {
            let k = k + 1;
            let item = prt.get("item").and_then(Value::as_object).filter(|i| truthy(i.get("type")));
            let Some(item) = item.filter(|_| prt.is_object()) else {
                return Err(job_err(format!("filler part {k} names no item - add it from the takeoff or as a plate")));
            };
            let mx = whole_max(prt.get("max")).map_err(|e| match e {
                MaxErr::Bad => job_err(format!("filler part {k}: MAX must be a whole number, 0 for as many as fit")),
                MaxErr::Infinite => Fail::Server("OverflowError: cannot convert float infinity to integer".into()),
            })?;
            let name: String = prt.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| py_str(&item["type"])).chars().take(80).collect();
            clean.push(json!({"name": name, "max": mx, "item": item}));
        }
        let path = self.places.standards_path();
        let text = std::fs::read_to_string(&path).map_err(io500)?;
        let mut data: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Fail::Server(format!("JSONDecodeError: {e}")))?;
        let mut blk = match data.get("fillers") {
            Some(Value::Object(o)) => o.clone(),
            _ => self.neutral_block("fillers"),
        };
        blk.insert("parts".into(), Value::Array(clean));
        if body.contains_key("on") {
            blk.insert("on".into(), json!(truthy(body.get("on"))));
        }
        data.as_object_mut().ok_or_else(|| Fail::Server("AttributeError: the standards file is not a set of values".into()))?.insert("fillers".into(), Value::Object(blk.clone()));
        almostcam_labels::standards_save::write_standards(&data, &path).map_err(io500)?;
        Ok(ApiResult::json(json!({"ok": true, "fillers": blk})))
    }

    /// The neutral standards' top-level block (the program folder's, else the port's).
    fn neutral_block(&self, name: &str) -> Map<String, Value> {
        let text = std::fs::read_to_string(self.places.bundled_neutral()).unwrap_or_else(|_| almostcam_engine::standards::NEUTRAL.to_string());
        serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get(name).and_then(Value::as_object).cloned()).unwrap_or_default()
    }

    fn label_templates(&self, route: (&str, &str), q: &[(String, String)], payload: &Value) -> R {
        let dir = self.places.templates_dir();
        let label_fail = |m: String| Fail::Kind(m, "labels");
        match route {
            ("GET", "/api/label_templates") => {
                use almostcam_labels::designer;
                let fields: Vec<Value> = designer::FIELD_KEYS.iter().map(|(k, l, s)| json!({"key": k, "label": l, "sample": s})).collect();
                Ok(ApiResult::json(json!({
                    "templates": stores::list_templates(&dir),
                    "presets": series_presets(),
                    "series_default": series_default(),
                    "fields": fields,
                    "kinds": designer::KINDS,
                    "dir": dir.to_string_lossy(),
                })))
            }
            ("GET", "/api/label_templates/get") => {
                let id = q_first(q, "id").unwrap_or("");
                let t = almostcam_labels::job_out::load_template(id, Some(&dir)).map_err(label_fail)?;
                let mut v = t.to_value();
                if almostcam_labels::designer::builtin().iter().any(|b| b["id"] == id) {
                    v.as_object_mut().unwrap().insert("builtin".into(), json!(true));
                }
                Ok(ApiResult::json(v))
            }
            ("POST", "/api/label_templates/save") => {
                let b = named_body(payload, "/api/label_templates/save")?;
                let tpl = b.get("template").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!({}));
                // `overwrite not in (False, 0, "0", "false")`
                let over = !match b.get("overwrite") {
                    Some(Value::Bool(v)) => !v,
                    Some(Value::Number(n)) => n.as_f64() == Some(0.0),
                    Some(Value::String(s)) => s == "0" || s == "false",
                    _ => false,
                };
                Ok(ApiResult::json(stores::save_template(&tpl, &dir, over)?))
            }
            ("POST", "/api/label_templates/delete") => {
                let b = named_body(payload, "/api/label_templates/delete")?;
                let id = b.get("id").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
                Ok(ApiResult::json(stores::delete_template(&id, &dir)?))
            }
            ("POST", "/api/label_preview") => {
                use almostcam_labels::designer;
                let b = named_body(payload, "/api/label_preview")?;
                let tpl = match b.get("template") {
                    Some(t @ Value::Object(_)) => designer::validate(t).map_err(label_fail)?,
                    t => {
                        let id = t.filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
                        almostcam_labels::job_out::load_template(&id, Some(&dir)).map_err(label_fail)?
                    }
                };
                let job = b.get("job");
                let mut recs: Vec<almostcam_labels::records::Record> = Vec::new();
                let mut color: Option<Value> = None;
                if let Some(jv) = job.filter(|j| j.is_object() && truthy(j.get("items"))) {
                    let jm = job_body(jv, "/api/label_preview")?;
                    let std = self.std()?;
                    let today = almostcam_labels::local_time::today();
                    let (_k, r, _e) = almostcam_labels::job_out::full_label_records(&job_of(&jm), &std, &today).map_err(job_err)?;
                    color = jm.get("color").cloned();
                    let n = match b.get("max").filter(|v| truthy(Some(v))) {
                        None => 12,
                        Some(v) => py_int(v).ok_or_else(|| Fail::Server(format!("ValueError: invalid literal for int() with base 10: {}", almostcam_labels::standards_save::py_repr(v))))?,
                    };
                    recs = r.into_iter().take(n.max(1) as usize).collect();
                }
                if recs.is_empty() {
                    recs = vec![designer::sample_record()];
                    color = job.and_then(|j| j.as_object()).and_then(|j| j.get("color")).cloned();
                }
                let color = color.filter(|c| truthy(Some(c))).map(|c| py_str(&c));
                let pdf = designer::write_pdf(&recs, &tpl, color.as_deref()).map_err(label_fail)?;
                Ok(ApiResult::bytes(200, "application/pdf", pdf, Some("label-preview.pdf".into())))
            }
            _ => Ok(ApiResult::error("not found", 404, None, Map::new())),
        }
    }

    fn diagnostics(&self) -> R {
        use almostcam_labels::diagnostics;
        let std = self.std()?;
        let options = self.options(&std);
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let utc = almostcam_labels::job_out::iso_of_unix(secs);
        let stamp: String = utc.chars().filter(|c| c.is_ascii_digit() || *c == 'T').collect::<String>().replace('T', "-");
        let info = self.places.profile_info();
        let versions = diagnostics::versions_info(VERSION, &utc, Some((info["name"].as_str().unwrap_or(""), info["neutral"].as_bool().unwrap_or(true))));
        let path = diagnostics::build(&self.places.out_root, &options, &self.places.standards_path(), Some(&self.places.logs_dir()), &stamp, &versions).map_err(|e| Fail::Server(format!("OSError: {e}")))?;
        let row = self.file_row(&path);
        Ok(ApiResult::json(json!({"file": row["name"], "rel": row["rel"], "size": row["size"], "mtime": row["mtime"], "out_dir": self.places.out_root.to_string_lossy()})))
    }

    fn open_folder(&self, body: &Map<String, Value>) -> R {
        let target: PathBuf = if body.get("where").and_then(Value::as_str) == Some("jobs") {
            self.places.jobs_dir()
        } else {
            let root = realpath(&self.places.out_root);
            let rel = body.get("rel").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_default();
            let mut t = realpath(&self.places.out_root.join(&rel));
            if !(t == root || t.starts_with(&root) && t != root) {
                return Ok(ApiResult::error("bad path", 400, Some("job"), Map::new()));
            }
            if t.is_file() {
                t = t.parent().map(Path::to_path_buf).unwrap_or(t);
            }
            t
        };
        if !target.is_dir() {
            return Ok(ApiResult::error("that folder does not exist (yet)", 404, Some("job"), Map::new()));
        }
        let shown = target.to_string_lossy().into_owned();
        let mut extra = Map::new();
        extra.insert("path".into(), json!(shown));
        if !(self.desktop && can_open_folder()) {
            return Ok(ApiResult::error(format!("this program cannot open a folder on this PC - the folder is {shown}"), 409, Some("host"), extra));
        }
        if let Err(e) = open_on_desktop(&target) {
            return Ok(ApiResult::error(format!("the folder could not be opened ({e}) - it is {shown}"), 409, Some("host"), extra));
        }
        Ok(ApiResult::json(json!({"ok": true, "path": shown})))
    }

    fn download(&self, q: &[(String, String)]) -> R {
        let rel = q_first(q, "f").unwrap_or("");
        let path = realpath(&self.places.out_root.join(rel));
        let root = realpath(&self.places.out_root);
        if !(path.starts_with(&root) && path != root) {
            return Ok(ApiResult::error("bad path", 400, None, Map::new()));
        }
        if !path.is_file() {
            return Ok(ApiResult::error("no such file", 404, None, Map::new()));
        }
        let data = std::fs::read(&path).map_err(io500)?;
        Ok(ApiResult::bytes(200, "application/octet-stream", data, Some(file_name(&path))))
    }
}

// ---------------------------------------------------------------------------------------
// request bodies
// ---------------------------------------------------------------------------------------

/// "true", 1, "1", "true", "yes": what the page sends for a yes.
fn yes_word(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true" | "yes"),
        _ => false,
    }
}

/// A set-of-named-values body (`null` = an empty one).
fn named_body(payload: &Value, route: &str) -> Result<Map<String, Value>, Fail> {
    match payload {
        Value::Null => Ok(Map::new()),
        Value::Object(o) => Ok(o.clone()),
        v => Err(job_err(format!("{route} needs a set of named values, not {}", json_kind(v)))),
    }
}

/// A job body: {job, items: [...]}, checked as the classic server checks it.
pub fn job_body(payload: &Value, route: &str) -> Result<Map<String, Value>, Fail> {
    let job = match payload {
        Value::Null => Map::new(),
        Value::Object(o) => o.clone(),
        v => return Err(job_err(format!("{route} needs a job - {{\"job\": \"1001\", \"items\": [ ... ]}} - not {}", json_kind(v)))),
    };
    match job.get("items") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            for (k, it) in items.iter().enumerate() {
                if !it.is_object() {
                    return Err(job_err(format!(
                        "item {} of the job is not a fitting - it is {}; each item is a set of named fields like {{\"type\": \"straight_rect\", ...}}",
                        k + 1,
                        json_kind(it)
                    )));
                }
            }
        }
        Some(v) => return Err(job_err(format!("the job's items must be a list of fittings, not {}", json_kind(v)))),
    }
    if let Some(num) = job.get("job").filter(|v| !v.is_null()) {
        if !(num.is_string() || num.is_number()) {
            return Err(job_err(format!("the job number must be text or a number, not {}", json_kind(num))));
        }
        let n = py_str(num).chars().count();
        if n > MAX_JOB_NUMBER {
            return Err(job_err(format!("the job number is {n} characters long - it names the program files, keep it to {MAX_JOB_NUMBER} or fewer")));
        }
    }
    Ok(job)
}

/// The engine's job of a checked body (no items = an empty list).
fn job_of(job: &Map<String, Value>) -> Job {
    let items: Vec<Item> = job.get("items").and_then(Value::as_array).map(|a| a.iter().filter_map(|i| i.as_object().cloned()).collect()).unwrap_or_default();
    let text = |v: Option<&Value>| match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(o) => o.to_string(),
    };
    let gauge = job.get("gauge").filter(|v| !v.is_null()).map(|v| text(Some(v))).filter(|s| !s.trim().is_empty());
    Job { job: text(job.get("job")), proj: text(job.get("proj")), items, gauge, doc: job.clone() }
}

/// The job number as the out folder's name: letters and digits (- and _ allowed).
fn job_number(job: &Map<String, Value>) -> Result<String, Fail> {
    let raw = job.get("job").map(py_str).unwrap_or_else(|| "0000".into());
    let t = raw.trim();
    let name = if t.is_empty() { "0000".to_string() } else { t.to_string() };
    let core: String = name.chars().filter(|c| *c != '-' && *c != '_').collect();
    if core.is_empty() || !core.chars().all(char::is_alphanumeric) {
        return Err(job_err("job number must be alphanumeric"));
    }
    Ok(name)
}

/// 400 for a job whose items failed: the message, the kind (the first item's, or the
/// one given) and every failed item.
fn items_failed(msg: &str, errs: &[ItemError], kind: Option<&str>, extra: Map<String, Value>) -> ApiResult {
    let first = errs.first().map(|e| e.kind.clone()).filter(|k| !k.is_empty()).unwrap_or_else(|| "job".into());
    let mut x = Map::new();
    x.insert("item_errors".into(), Value::Array(errs.iter().map(almostcam_labels::job_out::item_error_value).collect()));
    x.extend(extra);
    ApiResult::error(msg, 400, Some(kind.unwrap_or(&first)), x)
}

enum MaxErr {
    Bad,
    Infinite,
}

/// A filler part's MAX: `max(0, int(float(v or 0)))`.
fn whole_max(v: Option<&Value>) -> Result<i64, MaxErr> {
    let f = match v.filter(|v| truthy(Some(v))) {
        None => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => py_float(s).ok_or(MaxErr::Bad)?,
        Some(_) => return Err(MaxErr::Bad),
    };
    if f.is_nan() {
        return Err(MaxErr::Bad);
    }
    if f.is_infinite() {
        return Err(MaxErr::Infinite);
    }
    Ok((f.trunc() as i64).max(0))
}

/// Text read as Python's `float()` reads it (spaces around, inf / nan words).
fn py_float(s: &str) -> Option<f64> {
    let t = s.trim().replace('_', "");
    match t.to_ascii_lowercase().trim_start_matches(['+', '-']) {
        "inf" | "infinity" => return Some(if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }),
        "nan" => return Some(f64::NAN),
        _ => {}
    }
    t.parse().ok()
}

/// `int(v)`: a whole number, a float cut down, or text of a whole number.
fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// label stock, the clock, files, the desktop
// ---------------------------------------------------------------------------------------

/// The label stock the designer offers as a starting point (sizes only; the page uses a
/// key only to pick one).
pub fn series_presets() -> Value {
    json!({
        "sheet5164": {"name": "5164 sheet - 4 x 3-1/3, 6 per sheet", "width": 4.0, "height": 10.0 / 3.0, "rows": 3, "columns": 2, "left": 0.25, "top": 0.5, "col_gap": 0.0, "row_gap": 0.0},
        "sheet5163": {"name": "5163 sheet - 4 x 2, 10 per sheet", "width": 4.0, "height": 2.0, "rows": 5, "columns": 2, "left": 0.15625, "top": 0.5, "col_gap": 0.1875, "row_gap": 0.0},
        "sheet5168": {"name": "5168 sheet - 3-1/2 x 5, 4 per sheet", "width": 3.5, "height": 5.0, "rows": 2, "columns": 2, "left": 0.5, "top": 0.5, "col_gap": 0.5, "row_gap": 0.0},
        "roll4x6": {"name": "Roll 4 x 6 (thermal)", "width": 4.0, "height": 6.0, "rows": 1, "columns": 1, "roll": true},
        "roll4x3": {"name": "Roll 4 x 3 (thermal)", "width": 4.0, "height": 3.0, "rows": 1, "columns": 1, "roll": true},
        "roll4x2": {"name": "Roll 4 x 2 (thermal)", "width": 4.0, "height": 2.0, "rows": 1, "columns": 1, "roll": true},
    })
}

/// A new template's label series.
pub fn series_default() -> Value {
    json!({
        "width": 4.0, "height": 10.0 / 3.0, "rows": 3, "columns": 2,
        "left": 0.25, "top": 0.5, "col_gap": 0.0, "row_gap": 0.0,
        "page_width": 8.5, "page_height": 11.0, "roll": false, "border": true,
        "landscape": false, "job_color": "band", "band_height": 0.18,
        "dpi": 203,
    })
}

fn dir_names(d: &Path) -> Vec<String> {
    std::fs::read_dir(d).map(|r| r.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// A file's time, seconds since 1970 with the fraction (as `os.path.getmtime`).
fn mtime(p: &Path) -> f64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Can this server show a folder on the desktop it runs on?
pub fn can_open_folder() -> bool {
    if cfg!(windows) || cfg!(target_os = "macos") {
        return true;
    }
    let display = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|v| std::env::var(v).is_ok_and(|s| !s.is_empty()));
    display && which("xdg-open")
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Show a folder in the desktop's file manager.
fn open_on_desktop(p: &Path) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        Command::new("explorer")
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        if !which("xdg-open") {
            return Err(std::io::Error::other("this PC has no 'xdg-open' to show a folder with"));
        }
        Command::new("xdg-open")
    };
    c.arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
}

// ---------------------------------------------------------------------------------------
// the page's files
// ---------------------------------------------------------------------------------------

/// The content type of each kind of file the page loads.
pub const STATIC_TYPES: [(&str, &str); 7] = [
    (".js", "text/javascript"),
    (".css", "text/css"),
    (".html", "text/html; charset=utf-8"),
    (".json", "application/json"),
    (".woff2", "font/woff2"),
    (".png", "image/png"),
    (".svg", "image/svg+xml"),
];

fn not_found() -> ApiResult {
    ApiResult::json_status(404, json!({"error": "not found"}))
}

impl Server {
    /// A GET of the page or one of its files (anything not under `/api/`).
    fn page_file(&self, path: &str) -> ApiResult {
        let ui = self.places.ui_root();
        let html = |f: PathBuf| match std::fs::read(f) {
            Ok(b) => ApiResult::bytes(200, "text/html; charset=utf-8", b, None),
            Err(_) => not_found(),
        };
        match path {
            "/" | "/index.html" => html(ui.join("index.html")),
            "/classic" => html(ui.join("classic.html")),
            "/favicon.ico" => ApiResult::bytes(204, "image/x-icon", Vec::new(), None),
            _ => {
                let p = realpath(&ui.join(path.trim_start_matches('/')));
                let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                let inside = p.starts_with(realpath(&ui)) && p != realpath(&ui);
                match STATIC_TYPES.iter().find(|(e, _)| *e == ext) {
                    Some((_, ctype)) if inside && p.is_file() => match std::fs::read(&p) {
                        Ok(b) => ApiResult::bytes(200, ctype, b, None),
                        Err(_) => not_found(),
                    },
                    _ => not_found(),
                }
            }
        }
    }

    /// Answer one HTTP request.
    pub fn handle(&self, req: &Request) -> Response {
        let (path, _) = split_target(&req.target);
        match req.method.as_str() {
            "GET" if !path.starts_with("/api/") => {
                let t0 = std::time::Instant::now();
                let r = self.page_file(path);
                self.log.request("GET", &req.target, r.status, t0.elapsed().as_secs_f64() * 1000.0);
                r.into_response()
            }
            "GET" => self.api_call("GET", &req.target, &Value::Null).into_response(),
            "POST" => {
                let text = String::from_utf8_lossy(&req.body);
                let payload = if text.trim().is_empty() {
                    Ok(json!({}))
                } else {
                    almostcam_labels::job_import::loads(&text)
                };
                match payload {
                    Ok(p) => self.api_call("POST", &req.target, &p).into_response(),
                    Err(e) => ApiResult::json_status(400, json!({"error": format!("bad request body: {e}")})).into_response(),
                }
            }
            m => crate::http::error_page(501, &format!("Unsupported method ('{m}')")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_bodies_are_checked_as_the_classic_server_checks_them() {
        let e = |v: Value| match job_body(&v, "/api/preview") {
            Err(Fail::Job(e)) => e.message,
            _ => "ok".into(),
        };
        assert_eq!(e(json!([1])), "/api/preview needs a job - {\"job\": \"1001\", \"items\": [ ... ]} - not a list");
        assert_eq!(e(json!({"items": "x"})), "the job's items must be a list of fittings, not text");
        assert_eq!(e(json!({"items": [{}, 3]})), "item 2 of the job is not a fitting - it is a number; each item is a set of named fields like {\"type\": \"straight_rect\", ...}");
        assert_eq!(e(json!({"job": true})), "the job number must be text or a number, not true/false");
        assert_eq!(e(json!({"job": "x".repeat(65)})), "the job number is 65 characters long - it names the program files, keep it to 64 or fewer");
        assert_eq!(e(json!(null)), "ok");
        assert!(matches!(job_number(&Map::new()), Ok(n) if n == "0000"));
        assert!(matches!(job_number(json!({"job": "A-1_b"}).as_object().unwrap()), Ok(n) if n == "A-1_b"));
        assert!(job_number(json!({"job": "a/b"}).as_object().unwrap()).is_err());
        assert!(job_number(json!({"job": "--"}).as_object().unwrap()).is_err());
    }

    #[test]
    fn yes_words_and_numbers_read_as_python_reads_them() {
        assert!(yes_word(Some(&json!(true))) && yes_word(Some(&json!(1))) && yes_word(Some(&json!(1.0))) && yes_word(Some(&json!("yes"))));
        assert!(!yes_word(Some(&json!("True"))) && !yes_word(Some(&json!(2))) && !yes_word(None));
        assert!(matches!(whole_max(Some(&json!("3.7"))), Ok(3)));
        assert!(matches!(whole_max(Some(&json!(-2))), Ok(0)));
        assert!(matches!(whole_max(Some(&json!("x"))), Err(MaxErr::Bad)));
        assert!(matches!(whole_max(Some(&json!("inf"))), Err(MaxErr::Infinite)));
        assert_eq!(py_int(&json!("5")), Some(5));
        assert_eq!(py_int(&json!(5.9)), Some(5));
    }
}
