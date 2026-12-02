//! The diagnostics package (`GET /api/diagnostics`): one zip in the out folder that a
//! shop can send when something goes wrong - the program's logs, what is installed and
//! where it runs, the standards file in use and the page's options without the licence
//! block. Never a licence file, licence state or key: a part whose name or text looks
//! like one is refused.

use regex::Regex;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The program's log and its rotated copies (`almostcam.log.1` ...).
pub const LOG_FILE: &str = "almostcam.log";

fn forbidden_name() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)licen[cs]e|\.key$|\.pem$|seed|secret|private|passw|token").unwrap())
}

fn forbidden_text() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)-----BEGIN [A-Z ]*PRIVATE KEY-----").unwrap())
}

/// The log files in `dir`, newest first (the log, then .1, .2 ...).
pub fn log_files(dir: &Path) -> Vec<String> {
    let mut out: Vec<(u64, String)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter_map(|f| {
                    if f == LOG_FILE {
                        return Some((0, f));
                    }
                    let n = f.strip_prefix(LOG_FILE)?.strip_prefix('.')?;
                    (!n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then(|| (n.parse().unwrap_or(u64::MAX), f.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out.into_iter().map(|(_, f)| f).collect()
}

/// The page's options without the licence block (nor any key that looks like a key).
pub fn strip_license(options: &Value) -> Value {
    let o: Map<String, Value> = options.as_object().into_iter().flatten().filter(|(k, _)| !forbidden_name().is_match(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    Value::Object(o)
}

/// A part the package refuses: a name that looks like a licence or key file, or text
/// that holds a private key.
pub fn check_member(name: &str, data: &[u8]) -> Result<(), String> {
    let base = name.rsplit('/').next().unwrap_or(name);
    if forbidden_name().is_match(base) && base != "README.txt" {
        return Err(format!("diagnostics refuses to include {name}"));
    }
    if forbidden_text().is_match(&String::from_utf8_lossy(&data[..data.len().min(2_000_000)])) {
        return Err(format!("diagnostics refuses to include {name}: it holds a key"));
    }
    Ok(())
}

/// What is installed: the program's version, when the package was made (UTC), whether
/// licensing is enforced (it is not ported: never), and the standards profile.
pub fn versions_info(version: &str, generated_utc: &str, profile: Option<(&str, bool)>) -> Value {
    let mut v = json!({"almostcam": version, "generated_utc": generated_utc, "licensing_enforced": false});
    if let Some((name, neutral)) = profile {
        v["profile"] = json!({"name": name, "neutral": neutral});
    }
    v
}

/// Where it runs: the system, the processor and how many threads it has.
pub fn platform_info() -> Value {
    json!({
        "system": std::env::consts::OS, "machine": std::env::consts::ARCH, "family": std::env::consts::FAMILY,
        "cpu_count": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    })
}

const README: &str = "AlmostCAM diagnostics\n=====================\nlogs/        the program's log (requests, errors)\nversions.json, platform.json   what is installed and where it runs\nstandards/   the standards file in use (your own shop numbers: with\n             it a cut can be reproduced)\noptions.json what the program offers (the licence block is left out)\n\nNo licence file, licence state or key is ever included.\n";

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// A zip package of the parts given (deflated), as bytes.
pub fn zip_bytes(members: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in members {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let (crc, off) = (crc32(data), out.len() as u32);
        let head = |sig: u32, central: bool| {
            let mut h = sig.to_le_bytes().to_vec();
            if central {
                h.extend_from_slice(&20u16.to_le_bytes());
            }
            for v in [20u16, 0, 8, 0, 0x21] {
                h.extend_from_slice(&v.to_le_bytes());
            }
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            if central {
                for v in [0u16, 0, 0] {
                    h.extend_from_slice(&v.to_le_bytes());
                }
                h.extend_from_slice(&0u32.to_le_bytes());
                h.extend_from_slice(&off.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(head(0x0403_4b50, false));
        out.extend_from_slice(&packed);
        central.extend(head(0x0201_4b50, true));
    }
    let (cd_off, cd_len, n) = (out.len() as u32, central.len() as u32, members.len() as u16);
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    for v in [0u16, 0, n, n] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Write `almostcam-diagnostics-<stamp>.zip` (or `-2`, `-3` ... beside one already
/// there) into `out_dir`: the logs found in `logs`, versions.json, platform.json, the
/// standards file, options.json (no licence block) and README.txt. `stamp` is the UTC
/// time as `20261130-123456`. The path written, or why not.
pub fn build(out_dir: &Path, options: &Value, standards_path: &Path, logs: Option<&Path>, stamp: &str, versions: &Value) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut path = out_dir.join(format!("almostcam-diagnostics-{stamp}.zip"));
    let mut k = 1;
    while path.exists() {
        k += 1;
        path = out_dir.join(format!("almostcam-diagnostics-{stamp}-{k}.zip"));
    }
    let mut members: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(d) = logs {
        for f in log_files(d) {
            if let Ok(b) = std::fs::read(d.join(&f)) {
                members.push((format!("logs/{f}"), b));
            }
        }
    }
    members.push(("versions.json".into(), almostcam_engine::pyjson::dumps_indent(versions, 1).into_bytes()));
    members.push(("platform.json".into(), almostcam_engine::pyjson::dumps_indent(&platform_info(), 1).into_bytes()));
    if let Ok(b) = std::fs::read(standards_path) {
        let base = standards_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        members.push((format!("standards/{base}"), b));
    }
    members.push(("options.json".into(), almostcam_engine::pyjson::dumps_indent(&strip_license(options), 1).into_bytes()));
    members.push(("README.txt".into(), README.as_bytes().to_vec()));
    for (name, data) in &members {
        check_member(name, data)?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, zip_bytes(&members)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
