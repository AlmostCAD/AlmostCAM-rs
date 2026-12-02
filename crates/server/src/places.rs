//! Where the server reads and writes, the same places the classic program uses so a
//! person moving between the two loses nothing:
//!
//! - the program folder (`--root`): the page's files under `ui/`, the neutral standards
//!   at `ductlib/shop_standards.json` (written in place by SAVE & LOCK when no shop
//!   profile is there), the fitting names at `ductlib/fittings/taxonomy.json`;
//! - the data folder: the program folder itself, or the folder a host names (`--data`,
//!   or `ALMOSTCAM_DATA_DIR`) - `profiles/<name>.json` (a shop's standards,
//!   used instead of the neutral file), `shop_standards.json` (the neutral file's
//!   writable copy when hosted), `jobs/` (saved jobs, the autosave, `_remnants.json`,
//!   `_ui_prefs.json`, `_deleted/`), `label_templates/`, `logs/`, `first-run.json`;
//! - the out folder (`--out`, or `ALMOSTCAM_OUT_DIR`, else `<data>/out`):
//!   each job's programs, labels and reports in `out/<job>/`, the diagnostics packages.

use almostcam_labels::stores::JobWords;
use std::path::{Component, Path, PathBuf};

/// The data folder a host names in the environment (`--data` wins).
pub fn data_env() -> Option<PathBuf> {
    env_dir(&["ALMOSTCAM_DATA_DIR"])
}

/// The out folder a host names in the environment (`--out` wins).
pub fn out_env() -> Option<PathBuf> {
    env_dir(&["ALMOSTCAM_OUT_DIR"])
}

fn env_dir(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|n| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).map(PathBuf::from))
}

/// Every place the server uses.
#[derive(Clone, Debug)]
pub struct Places {
    /// The program folder: `ui/` and `ductlib/`.
    pub root: PathBuf,
    /// The writable data folder.
    pub app_dir: PathBuf,
    /// True when a host named the data folder (the neutral standards then get a writable
    /// copy there).
    pub hosted: bool,
    pub out_root: PathBuf,
    /// The shop profile's name (`profiles/<name>.json`), when one is known.
    pub profile_name: Option<String>,
}

impl Places {
    /// The places for a program folder, a data folder a host names (`None` = the program
    /// folder), an out folder (`None` = `<data>/out`) and a profile name (`None` = the one
    /// the program folder's engine names, else the only profile in `profiles/`).
    pub fn new(root: &Path, data: Option<&Path>, out: Option<&Path>, profile: Option<&str>) -> Self {
        let root = absolute(root);
        let (app_dir, hosted) = match data {
            Some(d) => (absolute(d), true),
            None => (root.clone(), false),
        };
        let out_root = out.map(absolute).unwrap_or_else(|| app_dir.join("out"));
        let mut p = Self { root, app_dir, hosted, out_root, profile_name: None };
        p.profile_name = profile.map(str::to_string).or_else(|| p.learn_profile_name());
        p
    }

    pub fn ui_root(&self) -> PathBuf {
        self.root.join("ui")
    }

    fn made(d: PathBuf) -> PathBuf {
        let _ = std::fs::create_dir_all(&d);
        d
    }

    /// Saved jobs, remnants and the page's choices.
    pub fn jobs_dir(&self) -> PathBuf {
        Self::made(self.app_dir.join("jobs"))
    }

    pub fn logs_dir(&self) -> PathBuf {
        Self::made(self.app_dir.join("logs"))
    }

    pub fn templates_dir(&self) -> PathBuf {
        Self::made(self.templates_path())
    }

    /// The label templates' folder, not made (a job that names no template never needs it).
    pub fn templates_path(&self) -> PathBuf {
        self.app_dir.join("label_templates")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.app_dir.join("profiles")
    }

    /// The neutral standards shipped in the program folder.
    pub fn bundled_neutral(&self) -> PathBuf {
        self.root.join("ductlib").join("shop_standards.json")
    }

    fn profile_path(&self) -> Option<PathBuf> {
        let n = self.profile_name.as_ref()?;
        Some(self.profiles_dir().join(format!("{n}.json"))).filter(|p| p.is_file())
    }

    /// The standards file in use: the shop profile when there is one, else the neutral
    /// file - in place in the program folder, or a writable copy in the data folder when
    /// hosted (or when the program folder carries none: the port's own neutral file).
    pub fn standards_path(&self) -> PathBuf {
        if let Some(p) = self.profile_path() {
            return p;
        }
        let bundled = self.bundled_neutral();
        if !self.hosted && bundled.is_file() {
            return bundled;
        }
        let target = self.app_dir.join("shop_standards.json");
        if !target.is_file() {
            let _ = std::fs::create_dir_all(&self.app_dir);
            let _ = match std::fs::read(&bundled) {
                Ok(b) => std::fs::write(&target, b),
                Err(_) => std::fs::write(&target, almostcam_engine::standards::NEUTRAL),
            };
        }
        target
    }

    /// {name, path (from the program folder, `/` between folders), neutral}: what the
    /// page shows of the standards in use.
    pub fn profile_info(&self) -> serde_json::Value {
        let path = self.standards_path();
        let neutral = self.profile_path().is_none();
        let name = if neutral { "neutral".to_string() } else { self.profile_name.clone().unwrap_or_default() };
        let rel = relpath(&path, &self.root).map(|r| r.replace('\\', "/")).unwrap_or_else(|| path.to_string_lossy().into_owned());
        serde_json::json!({"name": name, "path": rel, "neutral": neutral})
    }

    /// The profile name the program folder's engine names (its profile module's default
    /// name), else the only `<name>.json` in `profiles/`.
    fn learn_profile_name(&self) -> Option<String> {
        if let Some(n) = py_constant(&self.root.join("ductlib").join("profiles.py"), "DEFAULT_PROFILE_NAME") {
            return Some(n);
        }
        let mut found: Vec<String> = std::fs::read_dir(self.profiles_dir())
            .ok()?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
            .collect();
        found.sort();
        if found.len() == 1 { found.pop() } else { None }
    }

    /// The words the saved jobs in this place carry: the program folder engine's own
    /// (its job file module's format word and file ending), else those of a saved job
    /// already in the jobs folder, else the port's.
    pub fn learn_job_words(&self) -> JobWords {
        let jf = self.root.join("ductlib").join("jobfile.py");
        if let (Some(format), Some(ext)) = (py_constant(&jf, "FORMAT"), py_constant(&jf, "EXT")) {
            return JobWords { format, ext };
        }
        let dir = self.app_dir.join("jobs");
        let mut names: Vec<String> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default();
        names.sort();
        for n in names {
            let Some(head) = n.strip_suffix("job.json") else { continue };
            let Some(dot) = head.rfind('.') else { continue };
            let ext = n[dot..].to_string();
            if ext == ".job.json" {
                continue;
            }
            let fmt = std::fs::read_to_string(dir.join(&n))
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
                .and_then(|v| v.get("format").and_then(serde_json::Value::as_str).map(str::to_string))
                .filter(|f| f.ends_with("-job"));
            if let Some(format) = fmt {
                return JobWords { format, ext };
            }
        }
        JobWords::port()
    }
}

/// `NAME = "value"` at the start of a line of a Python file, or none.
pub fn py_constant(file: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().find_map(|l| {
        let rest = l.strip_prefix(name)?.trim_start().strip_prefix('=')?.trim();
        let q = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let body = &rest[1..];
        let end = body.find(q)?;
        Some(body[..end].to_string())
    })
}

/// A path made absolute against the current folder (not resolved).
pub fn absolute(p: &Path) -> PathBuf {
    let p = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    normalize(&p)
}

/// `.` and `..` taken out of a path, by its words.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// The path with every link resolved, as far as it exists (the rest by its words): what
/// the Python's `os.path.realpath` gives.
pub fn realpath(p: &Path) -> PathBuf {
    let p = absolute(p);
    if let Ok(c) = std::fs::canonicalize(&p) {
        return strip_verbatim(c);
    }
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut head = p.clone();
    loop {
        if let Ok(c) = std::fs::canonicalize(&head) {
            let mut out = strip_verbatim(c);
            for r in rest.iter().rev() {
                out.push(r);
            }
            return normalize(&out);
        }
        match (head.file_name().map(|f| f.to_os_string()), head.parent().map(Path::to_path_buf)) {
            (Some(f), Some(parent)) => {
                rest.push(f);
                head = parent;
            }
            _ => return p,
        }
    }
}

/// Windows' `\\?\C:\...` written as `C:\...`.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC") => PathBuf::from(r),
        _ => p,
    }
}

/// `path` from `base` (`..` where it climbs), or none when they share no root (another
/// drive).
pub fn relpath(path: &Path, base: &Path) -> Option<String> {
    let (p, b) = (absolute(path), absolute(base));
    let pc: Vec<Component> = p.components().collect();
    let bc: Vec<Component> = b.components().collect();
    if pc.first() != bc.first() {
        return None;
    }
    let common = pc.iter().zip(&bc).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..bc.len() {
        out.push("..");
    }
    for c in &pc[common..] {
        out.push(c.as_os_str());
    }
    let s = out.to_string_lossy().into_owned();
    Some(if s.is_empty() { ".".into() } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_relate_as_the_python_relates_them() {
        assert_eq!(relpath(Path::new("/a/b/c.json"), Path::new("/a")).unwrap(), format!("b{}c.json", std::path::MAIN_SEPARATOR));
        assert_eq!(relpath(Path::new("/a"), Path::new("/a")).unwrap(), ".");
        assert_eq!(relpath(Path::new("/x/y"), Path::new("/a/b")).unwrap(), ["..", "..", "x", "y"].join(std::path::MAIN_SEPARATOR_STR));
        assert_eq!(normalize(Path::new("/a/./b/../c")), PathBuf::from("/a/c"));
    }

    #[test]
    fn constants_are_read_off_a_python_file() {
        let d = std::env::temp_dir().join(format!("acs-const-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("m.py");
        std::fs::write(&f, "X = 1\nFORMAT = \"older-job\"\nEXT = '.oljob.json'\n  FORMAT = \"no\"\n").unwrap();
        assert_eq!(py_constant(&f, "FORMAT").as_deref(), Some("older-job"));
        assert_eq!(py_constant(&f, "EXT").as_deref(), Some(".oljob.json"));
        assert_eq!(py_constant(&f, "MISSING"), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folders_job_words_are_learned() {
        let d = std::env::temp_dir().join(format!("acs-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("jobs")).unwrap();
        let p = Places::new(&d, None, None, None);
        assert_eq!(p.learn_job_words(), JobWords::port(), "nothing there: the port's words");
        std::fs::write(d.join("jobs").join("A.oljob.json"), r#"{"format": "older-job", "schema_version": 1}"#).unwrap();
        assert_eq!(p.learn_job_words(), JobWords { format: "older-job".into(), ext: ".oljob.json".into() }, "a saved job's words");
        std::fs::create_dir_all(d.join("ductlib")).unwrap();
        std::fs::write(d.join("ductlib").join("jobfile.py"), "FORMAT = \"src-job\"\nEXT = \".srjob.json\"\n").unwrap();
        assert_eq!(p.learn_job_words(), JobWords { format: "src-job".into(), ext: ".srjob.json".into() }, "the engine's own words first");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_standards_in_use_are_found_where_the_python_finds_them() {
        let d = std::env::temp_dir().join(format!("acs-std-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("ductlib")).unwrap();
        std::fs::write(d.join("ductlib").join("shop_standards.json"), "{}").unwrap();
        let p = Places::new(&d, None, None, Some("shop"));
        assert_eq!(p.standards_path(), d.join("ductlib").join("shop_standards.json"), "the neutral file in place");
        assert_eq!(p.profile_info()["path"], "ductlib/shop_standards.json");
        assert_eq!(p.profile_info()["neutral"], true);
        std::fs::create_dir_all(d.join("profiles")).unwrap();
        std::fs::write(d.join("profiles").join("shop.json"), "{}").unwrap();
        assert_eq!(p.standards_path(), d.join("profiles").join("shop.json"), "a shop profile wins");
        assert_eq!(p.profile_info()["name"], "shop");
        let data = d.join("data");
        let h = Places::new(&d, Some(&data), None, Some("none"));
        assert_eq!(h.standards_path(), data.join("shop_standards.json"), "hosted: a writable copy");
        assert_eq!(std::fs::read_to_string(data.join("shop_standards.json")).unwrap(), "{}");
        assert_eq!(h.out_root, data.join("out"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
