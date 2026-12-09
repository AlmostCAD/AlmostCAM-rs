//! The FIRST RUN setup card of the Shop Standards tab and the first-cut checklist window: what
//! the classic page's `setupRows`, `setupProgress`, `setupIntro`, `docLines` and `finishSetup`
//! say, over the engine's own `first_run` payload. The ticks are the page's own choice (the
//! `setup_checks` preference beside the jobs, never the standards file); "done" is the marker
//! the engine writes in the program's folder.

use almostcam_labels::{first_run, job_out, stores};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// One line of the checklist as the window draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    H1,
    H2,
    Li,
    P,
}

/// One block still flagged VERIFY: its key, words and the numbers in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub vals: String,
    pub on: bool,
}

/// The first run as the page holds it.
#[derive(Debug, Default)]
pub struct FirstRun {
    /// The program's folder (the marker lives there).
    pub dir: Option<PathBuf>,
    /// The folder the page's own choices live in.
    pub prefs: Option<PathBuf>,
    /// What the engine said about the first run (none: the page has no setup guide).
    pub payload: Option<Value>,
    pub open: bool,
    pub checks: Map<String, Value>,
    /// The checklist window: its text, or why it could not be read.
    pub check: Option<Result<String, String>>,
    pub note: String,
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Null) | None => false,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// The checklist's text as the lines the window draws: headings, tick lines, text.
pub fn doc_lines(text: &str) -> Vec<(Kind, String)> {
    fn plain(x: &str) -> String {
        // `**bold**` and `code` marks come off, the way the classic's two replaces do
        let mut out = String::new();
        let mut rest = x;
        while let Some(i) = rest.find("**") {
            match rest[i + 2..].find("**") {
                Some(j) if j > 0 => {
                    out.push_str(&rest[..i]);
                    out.push_str(&rest[i + 2..i + 2 + j]);
                    rest = &rest[i + 2 + j + 2..];
                }
                _ => {
                    out.push_str(&rest[..i + 2]);
                    rest = &rest[i + 2..];
                }
            }
        }
        out.push_str(rest);
        let mut res = String::new();
        let mut rest = out.as_str();
        while let Some(i) = rest.find('`') {
            match rest[i + 1..].find('`') {
                Some(j) => {
                    res.push_str(&rest[..i]);
                    res.push_str(&rest[i + 1..i + 1 + j]);
                    rest = &rest[i + 1 + j + 1..];
                }
                None => break,
            }
        }
        res.push_str(rest);
        res
    }
    let tick = |l: &str| -> Option<String> {
        let t = l.trim_start();
        let t = t.strip_prefix("- [")?;
        let mut it = t.chars();
        let c = it.next()?;
        if !matches!(c, ' ' | 'x' | 'X') {
            return None;
        }
        let r = it.as_str().strip_prefix("] ")?;
        Some(r.trim().to_string())
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let l = l.trim_end_matches('\r');
            if let Some(r) = l.strip_prefix("# ") {
                (Kind::H1, plain(r.trim()))
            } else if l.starts_with("##") && l.trim_start_matches('#').starts_with(' ') {
                (Kind::H2, plain(l.trim_start_matches('#').trim_start_matches(' ').trim()))
            } else if let Some(r) = tick(l) {
                (Kind::Li, plain(&r))
            } else if let Some(r) = l.trim_start().strip_prefix("- ").or_else(|| l.trim_start().strip_prefix("* ")) {
                (Kind::Li, plain(r.trim()))
            } else {
                (Kind::P, plain(l.trim()))
            }
        })
        .collect()
}

impl FirstRun {
    /// The first run read from the engine: the setup guide opens on it when it is pending.
    pub fn start(&mut self, data: &Value, neutral: bool) -> bool {
        let Some(dir) = self.dir.clone() else { return false };
        let p = first_run::first_run_payload(data, &dir, neutral);
        let pending = truthy(p.get("pending"));
        self.payload = Some(p);
        if let Some(root) = &self.prefs {
            self.checks = stores::prefs(root).get("setup_checks").and_then(Value::as_object).cloned().unwrap_or_default();
        }
        self.open = pending;
        pending
    }

    pub fn available(&self) -> bool {
        self.payload.is_some()
    }

    pub fn pending(&self) -> bool {
        self.payload.as_ref().is_some_and(|p| truthy(p.get("pending")))
    }

    pub fn neutral(&self) -> bool {
        self.payload.as_ref().is_some_and(|p| truthy(p.get("neutral")))
    }

    pub fn items(&self) -> Vec<Item> {
        self.payload
            .as_ref()
            .and_then(|p| p["checklist"].as_array())
            .into_iter()
            .flatten()
            .map(|it| {
                let key = it["key"].as_str().unwrap_or("").to_string();
                let vals: Vec<String> = it["values"].as_array().into_iter().flatten().map(|v| format!("{} = {}", v["key"].as_str().unwrap_or(""), crate::standards::js_num(v["value"].as_f64().unwrap_or(0.0)))).collect();
                Item { on: truthy(self.checks.get(&key)), label: it["label"].as_str().unwrap_or("").to_string(), vals: if vals.is_empty() { "(confirm the construction)".into() } else { vals.join("  \u{b7}  ") }, key }
            })
            .collect()
    }

    pub fn progress(&self) -> String {
        let it = self.items();
        if it.is_empty() { "NO VERIFY FLAGS".into() } else { format!("{} / {} FIRST ARTICLES TICKED", it.iter().filter(|i| i.on).count(), it.len()) }
    }

    pub fn intro(&self) -> &'static str {
        if self.neutral() {
            "This app is running on the NEUTRAL shipped standards - industry-typical placeholder numbers, not yours. Three steps make it your shop\u{2019}s: name it, tell it about the machine, then replace every VERIFY number with a measured first article."
        } else {
            "This shop has its own standards profile. The list below is what is still flagged VERIFY in it - the first articles left to measure."
        }
    }

    pub fn done_label(&self) -> &'static str {
        if self.pending() { "DONE \u{2014} HIDE SETUP" } else { "CLOSE" }
    }

    /// A tick box was clicked: kept in the page's own choices.
    pub fn toggle(&mut self, key: &str) {
        let on = truthy(self.checks.get(key));
        self.checks.insert(key.to_string(), Value::Bool(!on));
        if let Some(root) = &self.prefs {
            let _ = stores::save_pref(root, "setup_checks", &Value::Object(self.checks.clone()));
        }
    }

    /// DONE - HIDE SETUP: the engine records that the shop has said done.
    pub fn finish(&mut self, data: &Value, neutral: bool) {
        if self.pending()
            && let Some(dir) = &self.dir
        {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            let (st, ans) = first_run::post_first_run(&json!({"done": true}), data, dir, neutral, &job_out::iso_of_unix(secs));
            if st == 200
                && let Some(p) = ans.get("first_run")
            {
                self.payload = Some(p.clone());
            }
        }
        self.open = false;
    }

    /// PRINT CHECKLIST...: the text read from the standards in use.
    pub fn open_checklist(&mut self, data: &Value) {
        self.check = Some(Ok(first_run::checklist_markdown(data)));
        self.note.clear();
    }

    pub fn close_checklist(&mut self) {
        self.check = None;
        self.note.clear();
    }

    pub fn lines(&self) -> Vec<(Kind, String)> {
        match &self.check {
            Some(Ok(t)) => doc_lines(t),
            _ => Vec::new(),
        }
    }
}
