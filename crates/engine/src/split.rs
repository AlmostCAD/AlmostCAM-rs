//! Splitting an oversize straight into flat face panels (opt-in: the item's `split` or
//! `fit_params.split`).
//!
//! A face (the width W or the depth D, never the two-L girth) needs a split when it plus
//! the longitudinal seam's two allowances (allow_a + allow_b) is wider than the usable
//! coil (`cam.coil_width - 2 * cam.coil_edge_margin`). When any face needs one the whole
//! straight is cut as four flat walls - no L pieces - and only the oversize face is cut
//! in n = ceil(F / (usable - joint)) equal panels, each with the item's own seam (pocket
//! one end, tab the other). The mid-face join has no reference part: VERIFY.

use crate::blank::PatternResult;
use crate::job::{Item, fmt_g};
use crate::params::DuctParams;
use crate::standards::{Standards, num, truthy};
use serde_json::{Map, Value, json};

/// The warning every split carries.
pub const VERIFY_MID_FACE: &str =
    "VERIFY: mid-face split has no reference cut part; join reuses the item's longitudinal seam pocket+tab (or lap), not a new splice/notch family";

/// The usable width across the coil (the nest's own keys).
pub fn usable_coil_width(std: &Standards) -> f64 {
    let margin = std.cam_num("sheet_margin", 0.125);
    std.cam_num("coil_width", 60.0) - 2.0 * std.cam_num("coil_edge_margin", margin)
}

/// The metal a face carries for the seam on both girth ends: allow_a + allow_b.
pub fn seam_joint_allowance(std: &Standards, seam: &str) -> Result<f64, String> {
    let s = std.seam(seam)?;
    Ok(num(s, "allow_a", 0.0) + num(s, "allow_b", 0.0))
}

/// Python's opt-in test: true, 1, or the words 1 / true / yes.
pub fn flag(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes"),
        _ => false,
    }
}

/// Does the item ask for a split?
pub fn split_requested(item: &Item) -> bool {
    flag(item.get("split")) || flag(item.get("fit_params").and_then(|f| f.get("split")))
}

fn item_word<'a>(item: &'a Item, key: &str, default: &'a str) -> &'a str {
    item.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(default)
}

fn is_v1_straight(item: &Item) -> bool {
    item_word(item, "type", "straight_rect") == "straight_rect" && item_word(item, "construction", "two_L") == "two_L"
}

/// Equal panels that sum to the face (the remainder on the last).
fn child_widths(face: f64, n: usize) -> Vec<f64> {
    if n == 1 {
        return vec![face];
    }
    let w = face / n as f64;
    let mut kids = vec![w; n - 1];
    kids.push(face - w * (n - 1) as f64);
    kids
}

/// How many panels a face is cut in (1 = it fits).
pub fn face_split_n(face: f64, usable: f64, joint: f64) -> Result<usize, String> {
    if joint < 0.0 {
        return Err("seam joint allowance must be >= 0".into());
    }
    if face + joint <= usable + 1e-9 {
        return Ok(1);
    }
    let net = usable - joint;
    if net <= 1e-9 {
        return Err(format!(
            "usable coil width minus seams.<seam>.allow_a+allow_b is {}\"; cannot split a face onto this coil (check cam.coil_width / cam.coil_edge_margin and the seam allowances — no shop number was invented)",
            fmt_g(net)
        ));
    }
    Ok(((face / net - 1e-12).ceil() as usize).max(2))
}

struct Plan {
    width: f64,
    depth: f64,
    seam: String,
    joint: f64,
    usable: f64,
    n_w: usize,
    n_d: usize,
    w_kids: Vec<f64>,
    d_kids: Vec<f64>,
}

fn faces(item: &Item) -> Result<(f64, f64), String> {
    let get = |k: &str| item.get(k).and_then(crate::standards::as_f64);
    let (Some(w), Some(d)) = (get("width"), get("depth")) else {
        return Err("straight_rect split needs numeric width and depth".into());
    };
    if w <= 0.0 || d <= 0.0 {
        return Err("width and depth must be positive".into());
    }
    Ok((w, d))
}

fn plan(item: &Item, std: &Standards) -> Result<Option<Plan>, String> {
    if !is_v1_straight(item) {
        return Ok(None);
    }
    let (w, d) = faces(item)?;
    let seam = item_word(item, "seam", "pittsburgh").to_string();
    let joint = seam_joint_allowance(std, &seam)?;
    let usable = usable_coil_width(std);
    let (n_w, n_d) = (face_split_n(w, usable, joint)?, face_split_n(d, usable, joint)?);
    Ok(Some(Plan { width: w, depth: d, seam, joint, usable, n_w, n_d, w_kids: child_widths(w, n_w), d_kids: child_widths(d, n_d) }))
}

/// Does this item (a two-L straight) have a face wider than the coil?
pub fn split_needed(item: &Item, std: &Standards) -> Result<bool, String> {
    Ok(plan(item, std)?.is_some_and(|p| p.n_w > 1 || p.n_d > 1))
}

fn reason(p: &Plan) -> String {
    let mut bits = Vec::new();
    for (word, face, n, kids) in [("width", p.width, p.n_w, &p.w_kids), ("depth", p.depth, p.n_d, &p.d_kids)] {
        if n > 1 {
            bits.push(format!(
                "{word} {}\" + {} {}\" exceeds {}\" usable coil; split into {n} equal {}\" children",
                fmt_g(face),
                p.seam,
                fmt_g(p.joint),
                fmt_g(p.usable),
                fmt_g(kids[0])
            ));
        }
    }
    if bits.is_empty() {
        return format!("both faces fit usable coil {}\" (joint {}\" {}); Two-L as today", fmt_g(p.usable), fmt_g(p.joint), p.seam);
    }
    bits.push("converts to 4-panel straight duct — flat face panels, no L remainders".into());
    bits.join("; ")
}

/// The fields a split's panels take from the straight they replace (never `split`).
const CHILD_FIELDS: [&str; 15] = [
    "gauge", "material", "gauge_table", "seam", "end_a", "end_b", "end_a_flange", "end_b_flange", "seam_hand", "bend_model", "drive_on", "pressure", "location",
    "liner", "special",
];

/// The panels that take an oversize straight's place in the job: per wall the width
/// panels then the depth panels, each a `panel` item with the straight's fields, qty 1,
/// `split` off (fed back through the job it does not split again), named
/// `<mark> W-FACE <wall>-<i>` / `D-FACE`, the item's length, its face width and the seam
/// pocket left, tab right.
fn child_items(item: &Item, p: &Plan) -> Result<Vec<Value>, String> {
    let mut base = Map::new();
    for k in CHILD_FIELDS {
        if let Some(v) = item.get(k).filter(|v| !v.is_null()) {
            base.insert(k.into(), v.clone());
        }
    }
    base.insert("qty".into(), json!(1));
    base.insert("split".into(), json!(false));
    let mark = item.get("name").filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_default();
    let length = item.get("length").and_then(crate::standards::as_f64).ok_or("the straight's length is not a number")?;
    let mut pieces = Vec::new();
    for wall in 1..=2 {
        for (letter, kids) in [("W", &p.w_kids), ("D", &p.d_kids)] {
            for (i, &fw) in kids.iter().enumerate() {
                let name = format!("{letter}-FACE {wall}-{}", i + 1);
                let mut ch = base.clone();
                ch.insert("name".into(), json!(if mark.is_empty() { name } else { format!("{mark} {name}").trim().to_string() }));
                ch.insert("length".into(), json!(length));
                ch.insert("type".into(), json!("panel"));
                ch.insert("width".into(), json!(fw));
                ch.insert("fit_params".into(), json!({"seam_left": "pocket", "seam_right": "tab"}));
                pieces.push(Value::Object(ch));
            }
        }
    }
    Ok(pieces)
}

/// The split the page proposes for one (checked) item, as the takeoff applies it on Yes:
/// {needed, pieces (the child items), seam, n {width, depth}, verify, reason,
/// keep_two_L, piece_count, usable, usable_net, warnings}. Nothing is cut or nested.
/// Only a two-L straight is split; any other item answers "not needed" and why. `Err`
/// is the Python's plain error (a face that is not a number, a coil too narrow).
pub fn propose_split(item: &Item, std: &Standards) -> Result<Value, String> {
    let Some(p) = plan(item, std)? else {
        let word = |k: &str, d: &str| crate::patterns::face_split::py_repr(&json!(item.get(k).filter(|v| crate::standards::truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| d.to_string())));
        return Ok(json!({
            "needed": false, "pieces": [], "seam": "", "n": {"width": 1, "depth": 1}, "verify": [],
            "reason": format!("v1 splits only straight_rect Two-L / four-piece path (got type={} construction={})", word("type", "straight_rect"), word("construction", "two_L")),
            "keep_two_L": true, "piece_count": 0, "usable": 0.0, "usable_net": 0.0, "warnings": [],
        }));
    };
    let needed = p.n_w > 1 || p.n_d > 1;
    let verify: Vec<&str> = if needed { vec![VERIFY_MID_FACE] } else { vec![] };
    let pieces = if needed { child_items(item, &p)? } else { vec![] };
    let count = if needed { 2 * p.n_w + 2 * p.n_d } else { 2 };
    Ok(json!({
        "needed": needed, "pieces": pieces, "seam": p.seam, "n": {"width": p.n_w, "depth": p.n_d}, "verify": verify,
        "reason": reason(&p), "keep_two_L": !needed, "piece_count": count, "usable": p.usable, "usable_net": p.usable - p.joint,
        "warnings": verify,
    }))
}

/// The flat face panels that replace a two-L straight whose face is wider than the coil
/// (`p` is the item's parameters; the split builds them with the seam hand as typed).
pub fn apply_split_result(item: &Item, p: &DuctParams, std: &Standards) -> Result<PatternResult, String> {
    let Some(plan) = plan(item, std)? else {
        return Err(format!(
            "apply_split v1 supports straight_rect Two-L only (got type='{}' construction='{}')",
            item_word(item, "type", "straight_rect"),
            item_word(item, "construction", "two_L")
        ));
    };
    let mut p = p.clone();
    p.seam_hand = item_word(item, "seam_hand", "auto").to_string();
    p.validate(std)?;
    if plan.n_w == 1 && plan.n_d == 1 {
        return crate::patterns::straight_rect::straight_rect(&p, std);
    }
    let seam = std.seam(&p.seam)?;
    let (mut a, mut b) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    if p.seam_hand == "reversed" {
        std::mem::swap(&mut a, &mut b);
    }
    let mut res = PatternResult::new("straight_rect");
    res.notes.push(reason(&plan));
    for wall in 1..=2 {
        for (letter, kids) in [("W", &plan.w_kids), ("D", &plan.d_kids)] {
            for (i, &fw) in kids.iter().enumerate() {
                let mut bl = crate::patterns::straight_rect::strip(&p, std, &[fw], a, b, &format!("{letter}-FACE {wall}-{}", i + 1))?;
                bl.set("split_join", true);
                bl.set("split_seam", p.seam.clone());
                res.blanks.push(bl);
            }
        }
    }
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    res.warnings.push(VERIFY_MID_FACE.into());
    if p.bend_model == "none" {
        res.warnings.push("bend_model='none': girth is outside dimensions, no bend deduction applied. Patterns will run long by ~4x(2r - BA).".into());
    }
    res.construction = Some("four_piece".into());
    Ok(res)
}

/// Whether a result came out of the split (its blanks carry `split_join`).
pub fn is_split(res: &PatternResult) -> bool {
    res.blanks.iter().any(|b| truthy(b.meta.get("split_join")))
}
