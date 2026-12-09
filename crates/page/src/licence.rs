//! The licence's words: the header badge, the Shop Standards license card, the GENERATE
//! button's label and the cut gate, built from the licence state the way the classic page
//! builds them from `S.license` (`index.html`, the block that makes `licBadge`, `licRows`,
//! `canCut` and `genLabel`). This build's engine answers "off in this build"
//! (`almostcam_labels::page::unrestricted_license`), so the page shows no badge and the
//! button always reads GENERATE JOB; the other states are carried over from the classic so a
//! licence check added later has its words ready.
//!
//! On purpose, these differ from the classic: its PRIVACY line also names the other
//! program's subscription check while licensing is on, which this program does not have; the
//! card's "Turn it on" fallback names the classic's own files, so this one says the build
//! carries no licence check.

use serde_json::Value;

/// A licence object's text the way a script prints it (`String(x)`, `'' + x`).
fn js_str(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

/// `x || ''`: a text, or nothing when it is empty, null or missing.
fn text(l: &Value, k: &str) -> String {
    match l.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(v) if truthy(v) => js_str(v),
        _ => String::new(),
    }
}

/// A script's truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// What the page shows for a licence state.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// The header's badge (empty: none).
    pub badge: String,
    /// The badge's hover words (the licence's reason).
    pub title: String,
    /// The license card's footnote.
    pub help: String,
    pub card: String,
    /// The card's rows (key, value).
    pub rows: Vec<(String, String)>,
    pub can_cut: bool,
    pub gen_label: String,
    pub gen_title: String,
    /// Whether the badge is drawn in warning colours (a grace seat), in error ones (expired,
    /// invalid, unlicensed) or quietly (licensed).
    pub tone: Tone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Quiet,
    Warn,
    Error,
}

/// The words of a licence state (`None`: the engine has not answered).
pub fn view(l: Option<&Value>) -> View {
    let off = l.is_some_and(|l| l.get("enforced") == Some(&Value::Bool(false)) || l.get("status").and_then(Value::as_str) == Some("unrestricted"));
    let status = l.map(|l| text(l, "status")).unwrap_or_default();
    let badge = match l {
        None => String::new(),
        Some(_) if off => String::new(),
        Some(l) if status == "licensed" => {
            let who = text(l, "licensee");
            format!("LICENSED \u{b7} {}{}", text(l, "tier").to_uppercase(), if who.is_empty() { String::new() } else { format!(" \u{b7} {who}") })
        }
        Some(l) if status == "grace" => format!("LICENSE GRACE \u{b7} {} DAYS", js_str(l.get("grace_days_left").unwrap_or(&Value::Null))),
        Some(_) if status == "expired" => "LICENSE EXPIRED".into(),
        Some(_) if status == "invalid" => "LICENSE INVALID".into(),
        Some(_) => "UNLICENSED".into(),
    };
    let tone = match l {
        None => Tone::Quiet,
        Some(_) if status == "licensed" => Tone::Quiet,
        Some(_) if status == "grace" => Tone::Warn,
        Some(_) => Tone::Error,
    };
    let title = l.map(|l| text(l, "reason")).unwrap_or_default();
    let help = if off {
        "Nothing in this build is locked by a license, and nothing is sent anywhere to check one.".to_string()
    } else {
        l.map(|l| text(l, "help")).filter(|h| !h.is_empty()).unwrap_or_else(|| {
            "A license is a signed license.json placed beside the app. Without one the takeoff, nest, estimate and label preview all work, but NO cut programs are written and the G-code text is withheld. To move a machine-locked seat, send the \"This PC\" code above to your vendor for a re-issue; a moved seat keeps running for 14 days meanwhile. Nothing here talks to the internet.".to_string()
        })
    };
    let card = l
        .map(|l| text(l, "card_title"))
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| if off { "LICENSE \u{2014} OFF IN THIS BUILD".into() } else { "LICENSE \u{2014} SIGNED OFFLINE SEAT FILE".into() });
    let rows: Vec<(String, String)> = match l {
        None => Vec::new(),
        Some(l) if off => {
            let turn = text(l, "turn_on");
            vec![
                ("Status".into(), "UNRESTRICTED \u{2014} licensing is off in this build".into()),
                ("Features".into(), "every feature is available \u{2014} nothing is locked by a license".into()),
                ("Cut programs".into(), "written for every job \u{2014} nothing is withheld".into()),
                ("License file".into(), "not needed \u{2014} none is read".into()),
                ("Turn it on".into(), if turn.is_empty() { "this build carries no license check - nothing is read and nothing is sent".into() } else { turn }),
            ]
        }
        Some(l) => {
            let dash = |s: String| if s.is_empty() { "\u{2014}".to_string() } else { s };
            let reason = text(l, "reason");
            let expires = text(l, "expires");
            let days = l.get("days_left").filter(|v| !v.is_null());
            let seats = l.get("seats").filter(|v| truthy(v)).map(js_str).unwrap_or_else(|| "0".into());
            let machine = format!("{}{}", js_str(l.get("machine").unwrap_or(&Value::Null)), if l.get("machine_match") == Some(&Value::Bool(false)) { "  (license bound elsewhere)" } else { "" });
            let path = text(l, "path");
            vec![
                ("Status".into(), format!("{}{}", status.to_uppercase(), if reason.is_empty() { String::new() } else { format!(" \u{2014} {reason}") })),
                ("Licensee".into(), dash(text(l, "licensee"))),
                ("Tier".into(), dash(text(l, "tier")).to_uppercase()),
                ("Seats".into(), seats),
                (
                    "Expires".into(),
                    if !expires.is_empty() {
                        format!("{expires}{}", days.map(|d| format!(" ({} days)", js_str(d))).unwrap_or_default())
                    } else if status == "unlicensed" {
                        "\u{2014}".into()
                    } else {
                        "perpetual".into()
                    },
                ),
                ("This PC".into(), machine),
                ("License file".into(), if path.is_empty() { "license.json beside the app".into() } else { path }),
            ]
        }
    };
    let can_cut = l.is_none() || off || status == "licensed" || status == "grace";
    let gen_label = if can_cut { "GENERATE JOB" } else { "LICENSE REQUIRED TO CUT" }.to_string();
    let gen_title = if can_cut {
        "Write cut programs, DXF, labels and the job report".to_string()
    } else {
        let l = l.unwrap_or(&Value::Null);
        let reason = text(l, "reason");
        let short = text(l, "help_short");
        format!(
            "{} - {}",
            if reason.is_empty() { "no license".to_string() } else { reason },
            if short.is_empty() { "place a signed license.json beside the app (see Shop Standards)".to_string() } else { short }
        )
    };
    View { badge, title, help, card, rows, can_cut, gen_label, gen_title, tone }
}

/// The PRIVACY line under the license card.
pub const PRIVACY: &str = "PRIVACY \u{2014} AlmostCAM runs on this computer: your jobs, standards and cut programs stay in your own folders and nothing is sent anywhere. No analytics, no tracking.";

/// The refusal a cut gets while the licence does not allow cutting (the classic server's own
/// sentence for `/api/generate`).
pub fn refusal(l: &Value) -> String {
    let reason = {
        let r = text(l, "reason");
        if r.is_empty() { let s = text(l, "status"); if s.is_empty() { "unlicensed".to_string() } else { s } } else { r }
    };
    let how = {
        let h = text(l, "help");
        if h.is_empty() { "Place your signed license.json beside the app (Shop Standards tab shows this PC's code to send for a seat).".to_string() } else { h }
    };
    format!("No cut programs without a license: {reason}. {how}")
}
