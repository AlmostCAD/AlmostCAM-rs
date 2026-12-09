//! The header's words: the company line, the profile badge and the job totals, as the classic
//! page writes them (`index.html` `machineName`, `companyLine`, `profileBadge`, the KPIs).

use crate::units::feet_in;
use almostcam_engine::Standards;
use serde_json::Value;

/// The standards profile in use: its name and whether it is the neutral shipped file.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub neutral: bool,
}

/// The machine named in the header: the standards' `company.machine`, else the label of the
/// post the standards cut with (`cam.post`, else the first post) without its trailing
/// `(...)`.
pub fn machine_name(std: &Standards) -> String {
    if let Some(m) = std
        .block("company")
        .get("machine")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
    {
        return m.to_string();
    }
    let posts = almostcam_labels::page::posts();
    let posts = posts.as_array().cloned().unwrap_or_default();
    let want = std.cam().get("post").and_then(Value::as_str).unwrap_or("");
    let p = posts
        .iter()
        .find(|p| p["id"].as_str() == Some(want))
        .or_else(|| posts.first());
    let label = p.and_then(|p| p["label"].as_str()).unwrap_or("");
    strip_paren(label)
}

/// `Name (note)` without the trailing `(note)` and the space before it (`replace(/\s*\(.*\)\s*$/, '')`).
fn strip_paren(s: &str) -> String {
    if let Some(open) = s.find('(')
        && s.trim_end().ends_with(')')
    {
        return s[..open].trim_end().to_string();
    }
    s.to_string()
}

/// The company line: the shop's name and its machine, joined by a middle dot.
pub fn company_line(std: &Standards) -> String {
    let name = std
        .block("company")
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    [name, machine_name(std)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// The badge that says which standards drive the numbers.
pub fn profile_badge(p: Option<&Profile>) -> String {
    match p {
        None => String::new(),
        Some(p) if p.neutral => "NEUTRAL DEFAULTS \u{2014} VERIFY BEFORE CUTTING".into(),
        Some(p) => format!("PROFILE: {}", p.name),
    }
}

/// The header's COIL / USED figure and its word: the length the nest uses, `USED` on a sheet
/// machine.
pub fn coil_kpi(used: Option<f64>, word: &str) -> (String, &'static str) {
    (
        used.map_or_else(|| "\u{2014}".into(), feet_in),
        if word == "sheet" { "USED" } else { "COIL" },
    )
}

/// The job weight: whole pounds, `-- lb` while the engine has none (or refused the job).
pub fn weight_kpi(empty: bool, refused: bool, lb: Option<f64>) -> String {
    match lb.filter(|w| *w != 0.0) {
        Some(w) if !empty && !refused => format!("{} lb", (w + 0.5).floor() as i64),
        _ => "\u{2014} lb".into(),
    }
}
