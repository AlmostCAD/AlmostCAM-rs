//! One item in, its cut-ready blanks out: the shared path every front end takes.
//!
//! `blanks_for_item` reads the item through the front door, takes each connector's
//! design inset off the dims measured between connector planes (DESIGN = NET + inset),
//! builds the fitting, checks every outline, stamps the slip / drive side, and expands
//! the quantity (`<mark> #<copy> <piece>`).

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::drive_side::{rect_dims, resolve_drive_on, tag_blanks};
use crate::job::{Item, JobError, fit_params, fmt_g, item_num, item_str, num_value, validate_item};
use crate::notch::{notched_outline, spec_from_blank};
use crate::outline_check::{Defect, first_defect, is_finite};
use crate::params::DuctParams;
use crate::patterns;
use crate::standards::{Standards, as_f64, num, truthy};
use serde_json::{Map, Value, json};

/// What one item cut: the blanks (quantity expanded) and the words that go with them.
#[derive(Clone, Debug, Default)]
pub struct ItemOutput {
    pub pattern: String,
    pub blanks: Vec<Blank>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    /// What the family calls this fitting in the job notes (a transition's "Offset").
    pub kind: String,
    /// The item in the job notes' words: "20\" x 12\" x 48\" long, 24 ga",
    /// "Radius elbow 16x10 R6 90 deg" ... (the sizes the person typed).
    pub describe: String,
    /// The gauge the item was built at, as typed ("24" when none).
    pub gauge: String,
    /// Which seam edge locks to which, for a family that publishes its seam edges.
    pub joints: Vec<Value>,
    /// The construction the family cut, in its own word, for a family that names it.
    pub construction: Option<String>,
    /// A straight's standing-seam face split as it was resolved (empty when none).
    pub face_split: Map<String, Value>,
    /// What the spec engine settled and why (`specs::resolve_item`'s report), when it
    /// settled anything.
    pub auto: Option<Value>,
}

/// The fitting types this build cuts, in the order the page lists them.
pub const SUPPORTED_TYPES: &[&str] = &["straight_rect", "transition_rect", "radius_elbow", "square_to_round", "elbow_sq_throat_heel", "blank", "panel", "screen_frame", "ogee_offset", "straight_round", "round_collar", "round_coupling", "round_cap", "gore_elbow", "box_on_round", "rect_tap", "shoe_tap", "tee_rect", "cross_rect", "end_cap", "round_damper", "flex_section", "drop_cheek_elbow", "boot_rect", "offset_pinwheel", "curb_adapter", "curb", "ecc_square_to_round", "round_tee", "round_lateral", "round_cross", "cone_reducer", "ecc_cone_reducer", "oval_straight", "oval_elbow", "oval_cap", "oval_tee", "oval_tap", "oval_to_round", "oval_reducer", "rect_to_oval", "dxf_part", "branch_plate", "canopy_hood", "cap_with_hole", "conical_tee", "cowl_rect", "damper_box_rect", "damper_sleeve_rect", "double_offset", "elliptical_reducer", "filter_box", "gored_offset", "grille_box", "helix_outlet", "octagonal_elbow", "offset_reducing_bend", "offset_tee_rect", "offset_two_way", "oval_branch_on_round", "oval_cross", "oval_damper", "oval_offset", "oval_reducer_offset", "oval_shoe", "oval_tap_rect", "oval_to_round_breeches", "oval_y_branch", "plenum_box", "pyramid_hood", "radius_elbow_adj_back", "radius_elbow_angled_front", "radius_tee", "radius_transition", "rect_multi_tap", "rect_pants", "rect_three_way", "rect_y_branch", "reducer_tap", "reducing_elbow", "reducing_gore_elbow", "reducing_oval_elbow", "round_cap_hole", "round_multi_tap", "round_three_way", "round_to_oval_offset", "round_y_branch", "s2r_angled", "s2r_shoed", "s2r_side_outlet", "s2r_twisted_offset", "saddle_access_panel", "skip_box", "slotted_plenum", "split_cone_holes", "sq_elbow_angled_back", "straight_access_door", "straight_splitter", "tangential_saddle", "tap_plate", "taper_unequal_ext", "transition_angled", "transition_twisted", "tray_holes", "trunking_rising_branch", "twin_roof_hood", "weather_skirt"];

/// Which dims are measured between connector planes, per type: (path, end).
fn inset_dims(typ: &str) -> &'static [(&'static str, char)] {
    match typ {
        "straight_rect" | "panel" | "transition_rect" | "ogee_offset" | "offset_pinwheel" | "tee_rect" | "cross_rect" => {
            &[("length", 'a'), ("length", 'b')]
        }
        "boot_rect" => &[("length", 'a'), ("length", 'b'), ("fit_params.straight", 'b')],
        "elbow_sq_throat_heel" => &[("fit_params.throat_vertical", 'a'), ("fit_params.throat_horizontal", 'b')],
        "radius_elbow" => &[("fit_params.throat_leg", 'a')],
        "square_to_round" | "ecc_square_to_round" | "rect_to_oval" => &[("length", 'a')],
        t => patterns::gap2::lookup(t).map_or(&[], |g| g.inset),
    }
}

pub fn end_inset(std: &Standards, key: &str) -> f64 {
    std.end(key).map(|e| num(e, "design_inset", 0.0)).unwrap_or(0.0)
}

/// The design inset the item's connectors take off its `length` (0 for a type whose
/// length is not measured between connector planes).
pub fn length_inset(item: &Item, std: &Standards) -> f64 {
    let typ = item_str(item, "type", "straight_rect");
    inset_dims(typ).iter().filter(|(p, _)| *p == "length").map(|&(_, e)| end_inset(std, &end_key(item, e, std))).sum()
}

/// A number the person typed, as they would read it back: shop 16ths when it is one
/// (1-1/4"), else as typed (0.01").
pub fn fmt_typed(v: f64) -> String {
    if (v * 16.0 - (v * 16.0).round()).abs() < 1e-6 { shop_inches(v) } else { format!("{}\"", fmt_g(v)) }
}

/// "a" or "an" before a size as it is said aloud (an 8", an 11", an 18", a 6").
pub fn a_an(said: &str) -> &'static str {
    let digits: String = said.trim_start().chars().take_while(char::is_ascii_digit).collect();
    if digits.starts_with('8') || digits == "11" || digits == "18" || (digits.len() == 5 && (digits.starts_with("11") || digits.starts_with("18"))) {
        "an"
    } else {
        "a"
    }
}

/// The limit a refusal quotes: walking from `good` (clean) toward `bad` (the typed
/// value, not clean), the last value on the `grid` where the cut is clean and stays
/// clean for 4 more steps back toward `good`. `None` when `good` is not clean.
pub fn clean_edge(clean: &dyn Fn(f64) -> bool, good: f64, bad: f64) -> Option<f64> {
    let grid = 1.0 / 16.0;
    let confirm = 4;
    if !clean(good) {
        return None;
    }
    let (mut lo, mut hi) = (good, bad);
    for _ in 0..60 {
        if (hi - lo).abs() <= grid / 4.0 {
            break;
        }
        let mid = (lo + hi) / 2.0;
        if clean(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let sgn = if bad > good { 1.0 } else { -1.0 };
    let mut v = if sgn > 0.0 { (lo / grid + 1e-9).floor() } else { (lo / grid - 1e-9).ceil() } * grid;
    for _ in 0..4096 {
        if (v - good) * sgn <= 0.0 {
            return Some(good);
        }
        if (0..=confirm).all(|k| clean(v - sgn * k as f64 * grid)) {
            return Some(v);
        }
        v -= sgn * grid;
    }
    None
}

/// The end a builder cuts at side `e` when the item names none.
pub fn default_end(item: &Item, e: char, std: &Standards) -> String {
    let typ = item_str(item, "type", "straight_rect");
    if matches!(typ, "panel" | "square_to_round" | "ecc_square_to_round") || (typ == "rect_to_oval" && e == 'b') {
        return "raw".into();
    }
    if patterns::gap2::lookup(typ).is_some_and(|g| g.raw_default.contains(&e)) {
        return "raw".into();
    }
    if let Some(k) = patterns::gap2::default_end(typ, e, std) {
        return k;
    }
    if typ == "offset_pinwheel" || (typ == "straight_rect" && item.get("construction").and_then(Value::as_str) == Some("pinwheel")) {
        return "tdf".into();
    }
    "s_and_drive".into()
}

fn end_key(item: &Item, e: char, std: &Standards) -> String {
    let k = if e == 'a' { "end_a" } else { "end_b" };
    item.get(k).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| default_end(item, e, std))
}

fn get_path(item: &Item, path: &str) -> Option<f64> {
    match path.strip_prefix("fit_params.") {
        Some(k) => item.get("fit_params").and_then(Value::as_object).and_then(|fp| fp.get(k)).and_then(as_f64),
        None => item_num(item, path),
    }
}

fn set_path(item: &mut Item, path: &str, v: f64) {
    match path.strip_prefix("fit_params.") {
        Some(k) => {
            let fp = item.entry("fit_params").or_insert_with(|| Value::Object(Default::default()));
            if !fp.is_object() {
                *fp = Value::Object(Default::default());
            }
            fp.as_object_mut().expect("object").insert(k.into(), num_value(v));
        }
        None => {
            item.insert(path.into(), num_value(v));
        }
    }
}

/// The item with each connector-direction design dim reduced by its end's design inset.
fn apply_design_insets(item: &Item, std: &Standards) -> Result<Item, JobError> {
    let typ = item_str(item, "type", "straight_rect");
    let spec = inset_dims(typ);
    let ins = |e: char| end_inset(std, &end_key(item, e, std));
    let (ia, ib) = (ins('a'), ins('b'));
    if spec.is_empty() || (ia <= 0.0 && ib <= 0.0) {
        return Ok(item.clone());
    }
    let mut net = item.clone();
    for &(path, e) in spec {
        let d = if e == 'a' { ia } else { ib };
        if d <= 0.0 {
            continue;
        }
        let v = get_path(&net, path).unwrap_or(0.0);
        if v <= 0.0 {
            continue;
        }
        set_path(&mut net, path, v - d);
        if v - d <= 0.0 {
            let typed = get_path(item, path).unwrap_or(0.0);
            let parts: Vec<(char, f64)> =
                spec.iter().filter(|(p2, _)| *p2 == path).map(|&(_, e)| (e, if e == 'a' { ia } else { ib })).filter(|(_, x)| *x > 0.0).collect();
            let total: f64 = parts.iter().map(|(_, x)| x).sum();
            let each: Vec<String> = parts.iter().map(|(e, x)| format!("{} at side {}", shop_inches(*x), e.to_ascii_uppercase())).collect();
            let label = match path {
                "length" => "length",
                "fit_params.straight" => "straight collar (STR)",
                "fit_params.throat_vertical" => "throat leg A",
                "fit_params.throat_horizontal" => "throat leg B",
                "fit_params.throat_leg" => "throat leg",
                p => p,
            };
            return Err(JobError::new(format!(
                "{}: {label} {} is too short for its connectors - the connector design inset takes {} off it, so it must be more than {}",
                item_str(item, "name", "item"),
                shop_inches(typed),
                each.join(" + "),
                shop_inches(total)
            )));
        }
    }
    Ok(net)
}

/// One job item -> its cut-ready blanks, quantity expanded.
pub fn blanks_for_item(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    // the spec engine settles a named spec and the fields left on Auto first (run_job has
    // done it with the job's defaults already: then this hands back the same item)
    let (item, auto) = crate::specs::resolve_item(item, std, None).map_err(JobError::new)?;
    let item = validate_item(&item, std)?;
    // a lined item cuts its connectors / seam with their liner allowance
    let lined = crate::specs::lined_standards(&item, std);
    let std = lined.as_ref().unwrap_or(std);
    let net = apply_design_insets(&item, std)?;
    let mut out = dispatch(&net, std)?;
    let net = &net;
    patterns::cutouts::apply_cutouts(&mut out, &item)?;
    let name = item_str(&item, "name", "item").to_string();
    check_outlines(&mut out, &name)?;
    let typ = item_str(&item, "type", "straight_rect");
    if let Some((w, d)) = rect_dims(&item)
        && !matches!(typ, "blank" | "dxf_part")
    {
        let drive = resolve_drive_on(&item, w, d).map_err(|e| JobError::new(format!("{name}: {e}")))?;
        tag_blanks(&mut out.blanks, drive);
    }
    fill_item_meta(&mut out.blanks, &item);
    fill_builder_fields(&mut out, &item, net, std);
    crate::seam_map::stamp(&mut out.blanks, net, std);
    out.gauge = item_gauge(&item);
    out.describe = design_words(&describe(net, &out), &item, net);
    if let Some(auto) = auto.filter(|a| truthy(Some(a))) {
        apply_auto_report(&mut out, &item, &auto, std);
        out.auto = Some(auto);
    }
    Ok(out)
}

/// What the spec engine decided: its warnings join the item's, the spec's tie-rod holes
/// are cut (their notes join the warnings), each piece's item meta names the spec, each
/// piece carries the reinforcing in words.
fn apply_auto_report(out: &mut ItemOutput, item: &Item, auto: &Value, std: &Standards) {
    for w in auto["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if !out.warnings.iter().any(|x| x == w) {
            out.warnings.push(w.to_string());
        }
    }
    for n in crate::rod_holes::add_rod_holes(&mut out.blanks, item, auto, std) {
        if !out.warnings.contains(&n) {
            out.warnings.push(n);
        }
    }
    let label = auto.get("spec").and_then(|s| s.get("label")).filter(|_| truthy(auto.get("spec")));
    let words = auto["reinforcing_words"].as_array().filter(|a| !a.is_empty());
    for b in &mut out.blanks {
        if let (Some(l), Some(Value::Object(it))) = (label, b.meta.get_mut("item")) {
            it.entry("spec").or_insert_with(|| l.clone());
        }
        if let Some(w) = words {
            b.meta.insert("reinforcing".into(), Value::Array(w.clone()));
        }
    }
}

/// The gauge an item is built at, as typed ("24" when it names none).
pub fn item_gauge(item: &Item) -> String {
    item.get("gauge").map(py_str).unwrap_or_else(|| "24".into())
}

/// The item in the job notes' words, from the item the pattern was cut from.
fn describe(item: &Item, out: &ItemOutput) -> String {
    let typ = item_str(item, "type", "straight_rect");
    let n = |k: &str| item_num(item, k).unwrap_or(0.0);
    let g = |k: &str| fmt_g(n(k));
    let fp = fit_params(item);
    let f = |k: &str| fp.get(k).and_then(as_f64).filter(|v| *v != 0.0);
    let or = |v: Option<f64>, d: f64| fmt_g(v.unwrap_or(d));
    let pos = |k: &str| item_num(item, k).filter(|v| *v != 0.0);
    match typ {
        "straight_rect" => {
            let con = item.get("construction").and_then(Value::as_str).filter(|s| !s.is_empty());
            let flanged = |k: &str| matches!(item_str(item, k, "s_and_drive"), "tdf" | "tdc");
            if con == Some("pinwheel") || (con.is_none() && flanged("end_a") && flanged("end_b")) {
                format!("Straight pinwheel {}x{} x {}", g("width"), g("depth"), g("length"))
            } else {
                format!("{}\" x {}\" x {}\" long, {} ga", g("width"), g("depth"), g("length"), item_gauge(item))
            }
        }
        "radius_elbow" => format!("Radius elbow {}x{} R{} {} deg", g("width"), g("depth"), or(f("throat"), 0.0), or(f("angle"), 90.0)),
        "ogee_offset" => format!("Ogee offset {}x{} L{} off{}", g("width"), g("depth"), or(pos("length"), 0.0), or(pos("offset_y"), 0.0)),
        "elbow_sq_throat_heel" => format!(
            "Square throat & heel elbow {}x{} throat {}x{}",
            g("width"),
            g("depth"),
            or(f("throat_vertical"), 0.0),
            or(f("throat_horizontal"), 0.0)
        ),
        "transition_rect" | "boot_rect" => format!(
            "{} {}x{} -> {}x{} x {}",
            if out.kind.is_empty() { "Transition" } else { &out.kind },
            g("width"),
            g("depth"),
            or(pos("width2"), n("width")),
            or(pos("depth2"), n("depth")),
            g("length")
        ),
        "rect_tap" => "Rect tap".into(),
        "shoe_tap" => if out.kind.is_empty() { "Shoe tap".into() } else { out.kind.clone() },
        "tee_rect" => format!("Rect tee {}x{} x {}, branch {}x{}", g("width"), g("depth"), g("length"), or(f("branch_width"), 0.0), or(f("branch_depth"), 0.0)),
        "cross_rect" => format!("Rect cross {}x{} x {}", g("width"), g("depth"), g("length")),
        "box_on_round" => out.kind.clone(),
        "curb" => {
            let bm = |k: &str| out.blanks.iter().filter_map(|b| b.meta.get(k).and_then(as_f64)).fold(0.0, f64::max);
            if out.blanks.first().and_then(|b| b.meta.get("corner")).and_then(Value::as_str) == Some("end_flange") {
                format!("Curb {}x{}, wall {}, hem {} / {} in, {} end flanges (end-flange corner)", g("width"), g("depth"), fmt_g(bm("wall")), fmt_g(bm("hem")), fmt_g(bm("top_flange")), fmt_g(bm("end_flange")))
            } else {
                format!("Curb {}x{}, wall {}, {} out / {} in / {} return", g("width"), g("depth"), fmt_g(bm("wall")), fmt_g(bm("base_flange")), fmt_g(bm("top_flange")), fmt_g(bm("return")))
            }
        }
        "curb_adapter" => {
            let b = out.blanks.first();
            let bm = |k: &str| b.and_then(|b| b.meta.get(k)).and_then(as_f64).unwrap_or(0.0);
            let dir = b.and_then(|b| b.meta.get("direction")).and_then(Value::as_str).unwrap_or("z").to_uppercase();
            let fz = |k: &str| fmt_g(fp.get(k).filter(|v| crate::standards::truthy(Some(v))).and_then(as_f64).unwrap_or(0.0));
            format!("Curb adapter {}x{} -> {}x{}, {}\" legs, {dir}", g("width"), g("depth"), fz("w2"), fz("d2"), fmt_g(bm("band_outer")))
        }
        "flex_section" => format!("Flex connector {}x{}, band {}\"", g("width"), g("depth"), fmt_g(fp.get("band_width").filter(|v| !v.is_null()).and_then(as_f64).unwrap_or(patterns::flex_section::BAND_WIDTH_DEFAULT))),
        "screen_frame" => format!("Screen frame {}x{} opening, {}\" band", g("width"), g("depth"), fmt_g(out.blanks.first().and_then(|b| b.meta.get("band")).and_then(as_f64).unwrap_or(0.0))),
        "round_damper" => format!("Round damper blade dia {}\"", fmt_g(out.blanks.first().and_then(|b| b.meta.get("diameter")).and_then(as_f64).unwrap_or(0.0))),
        "drop_cheek_elbow" => format!("Drop-cheek elbow {}->{} x {}, R{} {} deg", g("width_a"), g("width_b"), g("depth"), or(f("throat"), 0.0), or(f("angle"), 90.0)),
        "straight_round" => format!("Round duct dia {}\" x {}\"", fmt_g(patterns::straight_round::item_diameter(item)), g("length")),
        "gore_elbow" => "Round gored elbow".into(),
        "round_collar" => format!("Round collar dia {}\"", fmt_g(patterns::straight_round::item_diameter(item))),
        "round_coupling" => format!("Round coupling dia {}\" x {}\"", fmt_g(patterns::straight_round::item_diameter(item)), g("length")),
        "round_cap" => format!("Round end cap dia {}\"", fmt_g(patterns::straight_round::item_diameter(item))),
        "blank" => format!("blank {} x {}", g("width"), g("length")),
        "oval_straight" | "oval_elbow" | "oval_cap" | "cone_reducer" | "ecc_cone_reducer" | "oval_to_round" | "oval_reducer" | "rect_to_oval" | "round_tee" | "round_lateral" | "round_cross" | "oval_tee" | "oval_tap" => out.notes.first().cloned().unwrap_or_else(|| out.kind.clone()),
        "square_to_round" | "ecc_square_to_round" => {
            format!("Square-to-round {}x{} -> dia {} x {}", g("width"), g("depth"), or(f("dia"), 0.0), g("length"))
        }
        "offset_pinwheel" => format!("Offset pinwheel {}x{} x {} offset {}", g("width"), g("depth"), g("length"), fmt_g(fp.get("offset").and_then(as_f64).unwrap_or(0.0))),
        t if patterns::gap2::lookup(t).is_some() => out.notes.first().cloned().unwrap_or_else(|| out.kind.clone()),
        t => t.to_string(),
    }
}

/// The words with each connector-direction size the pattern was cut at (NET) put back
/// as the person typed it (DESIGN), wherever it stands as a whole number.
fn design_words(words: &str, item: &Item, net: &Item) -> String {
    let typ = item_str(item, "type", "straight_rect");
    let mut out = words.to_string();
    let mut seen: Vec<&str> = Vec::new();
    for &(path, _) in inset_dims(typ) {
        if seen.contains(&path) {
            continue;
        }
        seen.push(path);
        let (Some(nv), Some(dv)) = (get_path(net, path), get_path(item, path)) else { continue };
        if nv == dv {
            continue;
        }
        out = replace_number(&out, &fmt_g(nv), &fmt_g(dv));
    }
    out
}

/// Every `from` in `text` that is a whole number (no digit or point either side)
/// replaced by `to`.
fn replace_number(text: &str, from: &str, to: &str) -> String {
    let num = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit() || c == '.');
    let mut out = String::new();
    let mut rest = text;
    let mut prev: Option<char> = None;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().next_back().or(prev);
        let after = rest[i + from.len()..].chars().next();
        out.push_str(&rest[..i]);
        if !num(before) && !num(after) {
            out.push_str(to);
        } else {
            out.push_str(from);
        }
        prev = from.chars().next_back();
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// A value as Python's `str()` writes it (text as it is, 24 -> "24", 24.5 -> "24.5").
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) if !n.is_f64() => i.to_string(),
            (_, Some(f)) if f.is_finite() && f == f.trunc() && f.abs() < 1e16 => format!("{f:.1}"),
            (_, Some(f)) => format!("{f}"),
            _ => n.to_string(),
        },
        o => o.to_string(),
    }
}

/// The gauge as the feed and weight tables key it: 24 / 24.0 / "24" / " 24 " -> "24";
/// anything else as typed.
pub fn gauge_word(g: &str) -> String {
    let t = g.trim();
    match t.parse::<f64>() {
        Ok(f) if f.is_finite() && f == f.trunc() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')) => {
            format!("{}", f as i64)
        }
        _ => t.to_string(),
    }
}

/// What every blank carries in `meta.item`: the item's name, gauge (as typed, "24" when
/// none), material ("galvanized" when none), thickness table and quantity - the stock
/// grouping reads the gauge and material - and the label fields the item gives
/// ([`ITEM_LABEL_FIELDS`]).
fn fill_item_meta(blanks: &mut [Blank], item: &Item) {
    let mut gauge = item.get("gauge").map(py_str).unwrap_or_else(|| "24".into());
    if matches!(item_str(item, "type", "straight_rect"), "gore_elbow" | "round_collar" | "round_coupling" | "round_cap") {
        // its builder leaves the gauge to the pipeline, which keys it as the tables do
        gauge = gauge_word(&gauge);
    }
    let material = match item.get("material") {
        None | Some(Value::Null) => "galvanized".to_string(),
        Some(Value::String(s)) if s.is_empty() => "galvanized".to_string(),
        Some(v) => py_str(v),
    };
    let gauge_table = match item.get("gauge_table") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => material.replace('_', " ").to_uppercase(),
    };
    let qty = item.get("qty").and_then(Value::as_i64).unwrap_or(1);
    for b in blanks {
        // a girth-split piece already carries its label mark (piece, special)
        let mut it = b.meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default();
        it.insert("name".into(), item.get("name").cloned().unwrap_or_else(|| Value::String(String::new())));
        it.insert("gauge".into(), Value::String(gauge.clone()));
        it.insert("gauge_table".into(), Value::String(gauge_table.clone()));
        it.insert("material".into(), Value::String(material.clone()));
        it.insert("qty".into(), qty.into());
        for k in ITEM_LABEL_FIELDS {
            if !it.contains_key(*k)
                && let Some(v) = item.get(*k).filter(|v| !(v.is_null() || v.as_str() == Some("")))
            {
                it.insert((*k).into(), v.clone());
            }
        }
        b.meta.insert("item".into(), Value::Object(it));
    }
}

/// Each family's own fields of `meta.item` that the labels print - sizes (the DESIGN
/// numbers the person typed), diameter, seam, connectors, construction and the fitting's
/// name - as the family's builder writes them (a key a builder leaves out stays out;
/// a key already on a piece is kept).
fn fill_builder_fields(out: &mut ItemOutput, item: &Item, net: &Item, std: &Standards) {
    let typ = item_str(item, "type", "straight_rect");
    let fp = fit_params(net);
    let s = |v: &str| Value::String(v.to_string());
    let f = num_value;
    let n = |k: &str| item_num(net, k).unwrap_or(0.0);
    let txt = |k: &str, d: &str| s(item_str(net, k, d));
    let ends = |d: &str| [("end_a", txt("end_a", d)), ("end_b", txt("end_b", d))];
    let kind = |d: &str| s(if out.kind.is_empty() { d } else { &out.kind });
    let mut v: Vec<(&'static str, Value)> = Vec::new();
    let sizes = |v: &mut Vec<(&'static str, Value)>, keys: &[&'static str]| {
        for k in keys {
            v.push((k, f(n(k))));
        }
    };
    match typ {
        "straight_rect" => {
            let con = net.get("construction").and_then(Value::as_str).filter(|s| !s.is_empty());
            let flanged = |k: &str| matches!(item_str(net, k, "s_and_drive"), "tdf" | "tdc");
            sizes(&mut v, &["width", "depth", "length"]);
            if con == Some("pinwheel") || (con.is_none() && flanged("end_a") && flanged("end_b")) {
                v.push(("seam", txt("seam", "")));
                v.extend(ends("tdf"));
                v.push(("fitting", s("Straight (pinwheel)")));
            } else if let Ok(p) = straight_params(net, std) {
                v.push(("seam", s(&p.seam)));
                v.push(("construction", s(&p.construction)));
                v.push(("end_a", s(&p.end_a)));
                v.push(("end_b", s(&p.end_b)));
            }
        }
        "offset_pinwheel" => {
            sizes(&mut v, &["width", "depth", "length"]);
            v.push(("seam", txt("seam", "")));
            v.extend(ends("tdf"));
            v.push(("fitting", s("Offset (pinwheel)")));
        }
        "blank" | "panel" => {
            sizes(&mut v, &["width"]);
            v.push(("depth", f(0.0)));
            sizes(&mut v, &["length"]);
            if typ == "blank" {
                v.push(("seam", s("none")));
                v.extend([("end_a", s("raw")), ("end_b", s("raw"))]);
                v.push(("fitting", s("Blank")));
            } else {
                let strip = |k: &str| fp.get(k).filter(|v| crate::standards::truthy(Some(v))).map(py_str).is_some_and(|w| matches!(w.to_lowercase().as_str(), "pocket" | "tab"));
                let seam = if strip("seam_left") || strip("seam_right") { item_str(net, "seam", "pittsburgh") } else { "none" };
                v.push(("seam", s(seam)));
                v.extend(ends("raw"));
                v.push(("fitting", s("Flat panel")));
            }
        }
        "dxf_part" => {
            if let Some(b) = out.blanks.first() {
                let bb = b.outline.bbox();
                let r6 = |x: f64| crate::nest::py_round(x, 6);
                v.push(("width", f(r6(bb[2] - bb[0]))));
                v.push(("depth", f(r6(bb[3] - bb[1]))));
            }
            v.push(("length", f(0.0)));
            v.push(("seam", s("none")));
            v.extend([("end_a", s("raw")), ("end_b", s("raw"))]);
            v.push(("fitting", s("CUSTOM PART")));
        }
        "radius_elbow" | "ogee_offset" | "elbow_sq_throat_heel" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(if typ == "elbow_sq_throat_heel" { 0.0 } else { n("length") })));
            v.push(("seam", txt("seam", "pittsburgh")));
            v.extend(ends("s_and_drive"));
            let word = match typ {
                "radius_elbow" => "Radius elbow",
                "ogee_offset" => "Ogee offset",
                _ => "Square throat & heel elbow",
            };
            v.push(("fitting", s(word)));
        }
        "transition_rect" | "boot_rect" | "tee_rect" | "cross_rect" => {
            sizes(&mut v, &["width", "depth", "length"]);
            v.push(("seam", txt("seam", "pittsburgh")));
            v.extend(ends("s_and_drive"));
            let boot = typ == "boot_rect" && out.pattern == "boot_u";
            v.push(("fitting", if boot { s("Boot (U-body)") } else { kind(match typ {
                "tee_rect" => "Rect tee",
                "cross_rect" => "Rect cross",
                _ => "Transition",
            }) }));
        }
        "curb" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(0.0)));
            v.push(("seam", txt("seam", "butt_weld")));
            v.extend(ends("raw"));
            v.push(("fitting", s("Curb")));
        }
        "curb_adapter" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(0.0)));
            v.push(("seam", txt("seam", "butt_weld")));
            v.extend(ends("raw"));
            v.push(("fitting", s("Curb adapter")));
        }
        "box_on_round" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("diameter", f(fp.get("dia").filter(|x| crate::standards::truthy(Some(x))).and_then(as_f64).unwrap_or(0.0))));
            v.push(("fitting", s("Box on round")));
        }
        "flex_section" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(0.0)));
            let word = |k: &str, d: &str| s(&net.get(k).filter(|x| crate::standards::truthy(Some(x))).map(py_str).unwrap_or_else(|| d.to_string()));
            v.push(("seam", word("seam", "lap_weld")));
            v.push(("end_a", word("end", "s_and_drive")));
            v.push(("end_b", s("raw")));
            v.push(("fitting", s("Flex connector section")));
        }
        "screen_frame" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(0.0)));
            if let Some(b) = out.blanks.first() {
                v.push(("band", f(b.meta.get("band").and_then(as_f64).unwrap_or(0.0))));
            }
            v.push(("seam", txt("seam", "butt_weld")));
            v.extend(ends("raw"));
            v.push(("fitting", s("Wire-mesh screen frame")));
        }
        "round_damper" => {
            if let Some(b) = out.blanks.first() {
                v.push(("diameter", f(b.meta.get("diameter").and_then(as_f64).unwrap_or(0.0))));
            }
            v.push(("fitting", s("Round damper")));
        }
        "drop_cheek_elbow" => {
            for k in ["width_a", "width_b", "depth"] {
                v.push((k, f(n(k))));
            }
            let fpn = |k: &str, d: f64| fp.get(k).filter(|x| crate::standards::truthy(Some(x))).and_then(as_f64).unwrap_or(d);
            v.push(("throat", f(fpn("throat", 0.0))));
            v.push(("angle", f(fpn("angle", 90.0))));
            v.push(("seam", txt("seam", "lg_pittsburgh")));
            v.extend(ends("s_and_drive"));
            v.push(("fitting", s("Drop-cheek (transitional) elbow")));
        }
        "end_cap" => {
            sizes(&mut v, &["width", "depth"]);
            v.push(("length", f(0.0)));
            v.extend([("end_a", s("raw")), ("end_b", s("raw"))]);
            v.push(("fitting", s("End cap")));
        }
        "square_to_round" | "ecc_square_to_round" => {
            sizes(&mut v, &["width", "depth", "length"]);
            v.push(("diameter", f(fp.get("dia").and_then(as_f64).unwrap_or(0.0))));
            v.push(("seam", txt("seam", "sq2r_half_lap")));
            v.push(("end_a", txt("end_a", "raw")));
            v.push(("end_b", s("raw")));
            v.push(("fitting", s("Square-to-round")));
        }
        "straight_round" => {
            v.push(("diameter", f(patterns::straight_round::item_diameter(net))));
            sizes(&mut v, &["length"]);
            v.push(("seam", txt("seam", "butt_weld")));
            v.extend(ends("raw"));
            v.push(("fitting", s("Round duct")));
        }
        "round_collar" | "round_cap" => {
            v.push(("diameter", f(patterns::straight_round::item_diameter(net))));
            v.push(("fitting", s(if typ == "round_collar" { "Round collar" } else { "Round end cap" })));
        }
        "round_coupling" => {
            v.push(("diameter", f(patterns::straight_round::item_diameter(net))));
            sizes(&mut v, &["length"]);
            v.push(("seam", txt("seam", "lap_weld")));
            v.push(("fitting", s("Round coupling")));
        }
        "gore_elbow" => v.push(("fitting", s("Round gored elbow"))),
        "rect_tap" => v.push(("fitting", s("Rect tap"))),
        "shoe_tap" => {
            v.push(("diameter", f(fp.get("dia").and_then(as_f64).unwrap_or(0.0))));
            v.push(("fitting", s("Shoe tap")));
        }
        _ => {
            // the round / flat-oval families (branches, reducers, oval bodies)
            sizes(&mut v, &["width", "depth", "length"]);
            let dia = fp.get("dia").and_then(as_f64).filter(|d| *d != 0.0).or_else(|| item_num(net, "diameter"));
            v.push(("diameter", f(dia.unwrap_or(0.0))));
            let seam = net.get("seam").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("grooved");
            v.push(("seam", s(seam)));
            v.extend(ends(""));
            v.push(("fitting", kind(typ)));
        }
    }
    // the sizes back as typed (DESIGN = NET + inset)
    for (k, val) in v.iter_mut() {
        if matches!(*k, "width" | "depth" | "length")
            && let Some(d) = item_num(item, k)
        {
            *val = f(d);
        }
    }
    for b in &mut out.blanks {
        if let Some(Value::Object(it)) = b.meta.get_mut("item") {
            for (k, val) in &v {
                it.entry(*k).or_insert_with(|| val.clone());
            }
        }
    }
}

/// Each family's own fields of `meta.item` the labels print ([`fill_builder_fields`]).
pub const ITEM_BUILDER_FIELDS: &[&str] = &["width", "depth", "length", "diameter", "seam", "end_a", "end_b", "construction", "fitting"];

/// The item fields every piece's label reads from `meta.item` when the item gives them:
/// its piece word, the label words and the scope tags.
pub const ITEM_LABEL_FIELDS: &[&str] = &["piece", "pressure", "location", "liner", "special", "system", "phase", "tag", "drawing", "floor", "change_order", "user1", "user2"];

/// Refuse an outline that is not a number; flag (VERIFY) one that crosses or touches
/// itself.
fn check_outlines(out: &mut ItemOutput, name: &str) -> Result<(), JobError> {
    let mut seen = std::collections::HashSet::new();
    for b in &out.blanks {
        let piece = match b.name.split_once(" #") {
            Some((_, rest)) => rest.split_once(' ').map(|(_, p)| p).unwrap_or(rest).to_string(),
            None => b.name.clone(),
        };
        if !seen.insert(piece.clone()) {
            continue;
        }
        if !is_finite(&b.outline) {
            return Err(JobError::new(format!(
                "{name}: at these sizes the {piece} cannot be drawn - a point of its outline is not a number; check the sizes (one is too big or not a size)"
            )));
        }
        match first_defect(&b.outline) {
            Some(Defect::Crosses(x, y)) => out.warnings.push(format!(
                "VERIFY: at these sizes the {piece} cut crosses itself (near x {x:.2}, y {y:.2} on the flat) - the torch will cut through the crossing; check the part before cutting, or change the sizes or the connectors and seams"
            )),
            Some(Defect::Touches(x, y)) => out.warnings.push(format!(
                "VERIFY: at these sizes the {piece} cut touches itself (near x {x:.2}, y {y:.2} on the flat) - two of its edges meet there and the part can come apart; check the part before cutting, or change the sizes or the connectors and seams"
            )),
            None => {}
        }
    }
    Ok(())
}

fn dispatch(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let typ = item_str(item, "type", "straight_rect");
    let name = item_str(item, "name", "item");
    match typ {
        "straight_rect" => straight_blanks(item, std),
        "radius_elbow" => patterns::radius_elbow::radius_elbow_blanks(item, std),
        "transition_rect" => patterns::transition_rect::transition_blanks(item, std),
        "elbow_sq_throat_heel" => patterns::square_elbow::sq_throat_heel_blanks(item, std),
        "boot_rect" => patterns::transition_rect::transition_blanks(&patterns::boots::boot_item(item), std),
        "rect_tap" => patterns::taps::rect_tap_blanks(item, std),
        "shoe_tap" => patterns::girth::girth_dispatch(item, std, &patterns::taps::shoe_tap_blanks),
        "tee_rect" => patterns::tees::tee_rect_blanks(item, std),
        "cross_rect" => patterns::tees::cross_rect_blanks(item, std),
        "ogee_offset" => patterns::ogee_offset::ogee_offset_blanks(item, std),
        "offset_pinwheel" => patterns::pinwheel_offset::pinwheel_offset_blanks(item, std),
        "straight_round" => patterns::girth::girth_dispatch(item, std, &patterns::straight_round::straight_round_blanks),
        "gore_elbow" => patterns::girth::girth_dispatch(item, std, &patterns::gored_elbow::gored_elbow_blanks),
        "round_collar" => patterns::girth::girth_dispatch(item, std, &patterns::round_hardware::round_collar_blanks),
        "round_coupling" => patterns::girth::girth_dispatch(item, std, &patterns::round_hardware::round_coupling_blanks),
        "round_cap" => patterns::girth::girth_dispatch(item, std, &patterns::round_hardware::round_cap_blanks),
        "square_to_round" | "ecc_square_to_round" => patterns::square_to_round::square_to_round_blanks(item, std),
        "oval_straight" | "oval_elbow" | "oval_cap" => patterns::girth::girth_dispatch(item, std, &patterns::flat_oval::oval_blanks),
        "cone_reducer" | "ecc_cone_reducer" | "oval_to_round" | "oval_reducer" | "rect_to_oval" => {
            patterns::girth::girth_dispatch(item, std, &patterns::reducers::reducer_blanks)
        }
        "round_tee" | "round_lateral" | "round_cross" | "oval_tee" | "oval_tap" => patterns::girth::girth_dispatch(item, std, &patterns::round_branch::branch_blanks),
        "blank" => patterns::cutouts::blank_blanks(item),
        "panel" => patterns::panel::panel_blanks(item, std),
        "dxf_part" => patterns::dxf_part::dxf_part_blanks(item),
        "end_cap" => patterns::end_cap::end_cap_blanks(item, std),
        "drop_cheek_elbow" => patterns::drop_cheek::drop_cheek_blanks(item, std),
        "round_damper" => patterns::round_damper::round_damper_blanks(item, std),
        "screen_frame" => patterns::screen_frame::screen_frame_blanks(item, std),
        "flex_section" => patterns::flex_section::flex_section_blanks(item, std),
        "box_on_round" => patterns::box_on_round::box_on_round_blanks(item, std),
        "curb_adapter" => patterns::curb_adapter::curb_adapter_blanks(item, std),
        "curb" => patterns::curb::curb_blanks(item, std),
        t if patterns::gap2::lookup(t).is_some() => patterns::gap2::gap_blanks(item, std),
        t => Err(JobError::new(format!(
            "{name}: fitting type '{t}' is not built yet - it shows in the takeoff but no cut program can be made for it"
        ))),
    }
}

/// Copies of a pattern's blanks: `<mark> #<n> <piece>`, `meta.copy` = n.
pub fn expand_qty(item: &Item, res: &PatternResult, mark: &str) -> Vec<Blank> {
    let qty = item.get("qty").and_then(Value::as_i64).unwrap_or(1).max(1);
    let material = item.get("material").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("galvanized").to_string();
    let mut out = Vec::new();
    for n in 1..=qty {
        for b in &res.blanks {
            let mut c = b.clone();
            c.name = format!("{mark} #{n} {}", b.name);
            c.set("copy", n);
            c.set("material", material.clone());
            out.push(c);
        }
    }
    out
}

fn job_err(name: &str, e: String) -> JobError {
    JobError::new(format!("{name}: {e}"))
}

/// The shop's stock: (usable coil width across, longest part along) - the nester's
/// own numbers.
pub fn stock_limits(std: &Standards) -> (f64, f64) {
    let coil = std.cam_num("coil_width", 60.0);
    let margin = std.cam_num("sheet_margin", 0.125);
    let edge = std.cam_num("coil_edge_margin", margin);
    let max_x = std.cam_num("max_nest_x", 118.0);
    (coil - 2.0 * edge, max_x - margin)
}

pub fn stock_limit_text(std: &Standards) -> String {
    let (across, along) = stock_limits(std);
    format!("the table cuts parts up to {} long and {} across the coil", shop_inches(along), shop_inches(across))
}

/// Can the nester place this piece in some allowed orientation?
pub fn piece_fits_stock(b: &Blank, std: &Standards) -> bool {
    let (across, along) = stock_limits(std);
    let rot = truthy(std.cam().get("allow_rotation").or(Some(&Value::Bool(true))));
    let (w, h) = b.size();
    let opts: &[(f64, f64)] = if rot { &[(w, h), (h, w)] } else { &[(w, h)] };
    opts.iter().any(|&(cw, ch)| cw <= along + 1e-6 && ch <= across + 1e-6)
}

/// The thickness table the item names (`gauge_table`, else `material`, display forms
/// such as "BLACK IRON" accepted); `None` is the default table.
pub fn gauge_table_key(item: &Item, std: &Standards) -> Option<String> {
    ["gauge_table", "material"].iter().find_map(|k| {
        let c = item.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty())?;
        let key = c.trim().to_lowercase().replace(' ', "_");
        std.block("gauge_tables").contains_key(&key).then_some(key)
    })
}

fn straight_params(item: &Item, std: &Standards) -> Result<DuctParams, JobError> {
    let name = item_str(item, "name", "item");
    let need = |k: &str, label: &str| {
        item_num(item, k).ok_or_else(|| JobError::new(format!("{name}: no {label} was given - this fitting needs its {label} (in inches)")))
    };
    let (width, depth, length) = (need("width", "width")?, need("depth", "depth")?, need("length", "length")?);
    let fp = fit_params(item);
    let pocket_on = fp
        .get("pocket_on")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| item.get("pocket_on").and_then(Value::as_str).filter(|s| !s.is_empty()))
        .unwrap_or("auto");
    let gauge_table = gauge_table_key(item, std);
    let end_a = item_str(item, "end_a", "s_and_drive").to_string();
    let end_b = item_str(item, "end_b", "s_and_drive").to_string();
    // a coil-edge blank (cut height on the coil width) cuts its seam reversed by default
    let coil_edge = || {
        let allow = |k: &str| std.end(k).map(|e| num(e, "allow", 0.0)).unwrap_or(0.0);
        let h = length + allow(&end_a) + allow(&end_b);
        (h - std.cam_num("coil_width", 60.0)).abs() <= std.cam_num("coil_edge_tol", 0.05)
    };
    let seam_hand = match item.get("seam_hand").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(h) => h.to_string(),
        None if coil_edge() => "reversed".into(),
        None => "auto".into(),
    };
    Ok(DuctParams {
        width,
        depth,
        length,
        gauge: item_str(item, "gauge", "24").to_string(),
        gauge_table,
        seam: item_str(item, "seam", "pittsburgh").to_string(),
        end_a_depth: item_num(item, "end_a_flange"),
        end_b_depth: item_num(item, "end_b_flange"),
        end_a,
        end_b,
        construction: item.get("construction").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("two_L").to_string(),
        seam_side: item_str(item, "seam_side", "width").to_string(),
        bend_model: item_str(item, "bend_model", "none").to_string(),
        seam_hand,
        pocket_on: pocket_on.to_string(),
        name: name.to_string(),
        ..Default::default()
    })
}

/// Develop + notch a straight; also flag a coil-edge blank (its cut height lands on the
/// coil width).
fn notched_straight(p: &DuctParams, std: &Standards) -> Result<(PatternResult, Vec<Blank>), String> {
    notch_straight(patterns::straight_rect::straight_rect(p, std)?, p, std)
}

/// Self-check and notch a straight's developed pieces with the item's two ends.
fn notch_straight(res: PatternResult, p: &DuctParams, std: &Standards) -> Result<(PatternResult, Vec<Blank>), String> {
    let problems = res.check();
    if !problems.is_empty() {
        return Err(format!("engine self-check failed: {problems:?}"));
    }
    let mut out = Vec::new();
    for b in &res.blanks {
        let spec = spec_from_blank(b, std, &p.end_a, &p.end_b, p.end_a_depth, p.end_b_depth)?;
        let nb = crate::notch::mark_coil_edge(notched_outline(&spec), &spec, std);
        out.push(nb);
    }
    Ok((res, out))
}

fn is_simple(p: &DuctParams, std: &Standards) -> bool {
    notched_straight(p, std).is_ok_and(|(_, n)| n.iter().all(|b| first_defect(&b.outline).is_none()))
}

/// The first value above `v0`, in 1/16" steps within `span`, that starts a run of
/// `run_needed` clean steps.
pub(crate) fn first_clean(is_clean: impl Fn(f64) -> bool, v0: f64, span: f64, run_needed: usize) -> Option<f64> {
    let step = 1.0 / 16.0;
    let (mut start, mut run) = (None, 0);
    for k in 1..=((span * 16.0) as i64) {
        let v = v0 + k as f64 * step;
        if is_clean(v) {
            run += 1;
            start.get_or_insert(v);
            if run >= run_needed {
                return start;
            }
        } else {
            run = 0;
            start = None;
        }
    }
    None
}

pub(crate) fn end_label(std: &Standards, key: &str) -> String {
    std.end(key).ok().and_then(|e| e.get("label")).and_then(Value::as_str).unwrap_or(key).to_string()
}

fn straight_cut_refusal(item: &Item, p: &DuctParams, std: &Standards) -> String {
    let name = item.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("{}x{}", fmt_g(p.width), fmt_g(p.depth)));
    let ins = end_inset(std, &p.end_a) + end_inset(std, &p.end_b);
    let at_len = |l: f64| {
        let mut q = p.clone();
        q.length = l;
        is_simple(&q, std)
    };
    let short = first_clean(at_len, p.length, 24.0, 8);
    let ends = format!("{} / {}", end_label(std, &p.end_a), end_label(std, &p.end_b));
    if short.is_none() {
        let face = first_clean(
            |v| {
                let mut q = p.clone();
                q.width = p.width.max(v);
                q.depth = p.depth.max(v);
                is_simple(&q, std)
            },
            p.width.min(p.depth),
            24.0,
            8,
        );
        if let Some(face) = face {
            return format!(
                "{name}: the face is too narrow for its {ends} ends - the corner cut-outs of one end meet across the face, so the cut would not be one part; the narrowest face these ends cut cleanly is {} - make the face that wide or choose other ends",
                shop_inches((face * 16.0 - 1e-9).ceil() / 16.0)
            );
        }
    }
    let mut msg = format!(
        "{name}: a {} joint is too short for its {ends} connectors - the corner cut-outs of the two ends run into each other and the cut would cross itself",
        shop_inches(p.length + ins)
    );
    if let Some(s) = short {
        msg += &format!("; the shortest joint these connectors cut cleanly is {}", shop_inches(((s + ins) * 16.0 - 1e-9).ceil() / 16.0));
    }
    msg
}

fn straight_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item").to_string();
    let con = item.get("construction").and_then(Value::as_str).filter(|s| !s.is_empty());
    let (ea, eb) = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let flanged = |k: &str| matches!(k, "tdf" | "tdc");
    if con == Some("pinwheel") || (con.is_none() && flanged(ea) && flanged(eb)) {
        let res = patterns::pinwheel_rect::pinwheel_rect(item, std).map_err(|e| job_err(&name, e))?;
        let problems = res.check();
        if !problems.is_empty() {
            return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
        }
        let mark = item.get("name").and_then(Value::as_str).unwrap_or("DUCT").to_string();
        return Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() });
    }
    let fp = fit_params(item);
    let mut p = straight_params(item, std)?;
    let mut fs_notes = Vec::new();
    p = apply_face_split(item, p, std, &mut fs_notes)?;
    let developed = if crate::split::flag(item.get("split")) || crate::split::flag(fp.get("split")) {
        if crate::split::split_needed(item, std).map_err(|e| job_err(&name, e))? {
            crate::split::apply_split_result(item, &p, std)
        } else {
            patterns::straight_rect::straight_rect(&p, std)
        }
    } else {
        patterns::straight_rect::straight_rect(&p, std)
    };
    let (mut res, notched) = developed.and_then(|r| notch_straight(r, &p, std)).map_err(|e| job_err(&name, e))?;
    let was_split = crate::split::is_split(&res);
    res.notes.extend(fs_notes);
    if !p.face_split_at.is_empty() {
        res.warnings.push(standing_seam_warning(&p, std));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{}x{}", fmt_g(p.width), fmt_g(p.depth)));
    if p.construction == "two_L" && !was_split {
        let too_big: Vec<&Blank> = notched.iter().filter(|b| !piece_fits_stock(b, std)).collect();
        if !too_big.is_empty() {
            let mut p4 = p.clone();
            p4.construction = "four_panel".into();
            let n4 = notched_straight(&p4, std).map_err(|e| job_err(&name, e))?.1;
            let bad4_all: Vec<Blank> = n4.iter().filter(|b| !piece_fits_stock(b, std)).cloned().collect();
            let (sf, other) = split_faces(&p4, &bad4_all, std);
            let bad4 = if !sf.is_empty() && !other { Vec::new() } else { bad4_all.clone() };
            if !bad4.is_empty() {
                let msg = four_panel_refusal(item, &p4, &bad4, std).replacen(": 4 panels - ", ": two-L does not fit the table and neither do 4 panels - ", 1);
                return Err(JobError::new(msg));
            }
            let big = too_big.iter().map(|b| b.size()).fold((0.0f64, 0.0f64), |acc, s| if s.0.max(s.1) > acc.0.max(acc.1) { s } else { acc });
            let why = format!("each L piece is {} x {} - {}", shop_inches(big.0.max(big.1)), shop_inches(big.0.min(big.1)), stock_limit_text(std));
            let then = if sf.is_empty() { "" } else { " A 4-panel face wider than the table is then joined with a standing seam, and you are asked that too." };
            return Err(JobError {
                message: format!(
                    "{mark}: a Two-L this size does not fit the table - {why}. It cuts as 4 PANELS (one face pair with the Pittsburgh pocket on both long edges, the other pair with the tab): pick 4 panels for this item, or shorten the joint - the program asks before it changes how a piece is built.{then}"
                ),
                kind: crate::job::ErrorKind::Question { ask: json!({"field": "construction", "value": "four_panel", "label": "4 panels", "reason": why}) },
            });
        }
    }
    if notched.iter().any(|b| first_defect(&b.outline).is_some()) {
        return Err(JobError::new(straight_cut_refusal(item, &p, std)));
    }
    if p.construction == "four_panel" {
        let bad: Vec<Blank> = notched.iter().filter(|b| !piece_fits_stock(b, std)).cloned().collect();
        if !bad.is_empty() {
            if let Some(q) = face_split_question(item, &p, &bad, std) {
                return Err(q);
            }
            return Err(JobError::new(four_panel_refusal(item, &p, &bad, std)));
        }
    }
    let pr = PatternResult { pattern: res.pattern.clone(), blanks: notched, ..Default::default() };
    Ok(ItemOutput { pattern: res.pattern, blanks: expand_qty(item, &pr, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}

// ---------------------------------------------------------------------------
// Standing-seam face split. A four-panel face longer than the table is two (or more)
// sheets joined by a standing seam (`seams.standing_seam`). The engine never splits a
// face by itself: an unsplit face that does not fit comes back as a question whose ask
// is {field "face_split", value {<face>: {"mode": "equal"}}, ...}; the pick rides on
// the item as `fit_params.face_split` and is resolved here to seam positions.
// ---------------------------------------------------------------------------

const CON_LABELS: [(&str, &str); 3] = [("one_piece", "one-piece wrap"), ("two_L", "two-L"), ("four_panel", "4 panels (Pittsburgh)")];

fn standing_seam(std: &Standards) -> Option<&crate::standards::Obj> {
    std.block("seams").get("standing_seam").and_then(Value::as_object)
}

fn table_limits(std: &Standards) -> (f64, f64, bool) {
    let (across, along) = stock_limits(std);
    (across, along, truthy(std.cam().get("allow_rotation").or(Some(&Value::Bool(true)))))
}

/// The corner-seam strip a four-panel face panel carries on both long edges: the
/// pocket on the pocket pair, the tab on the other.
fn face_corner(p: &DuctParams, face: &str, std: &Standards) -> f64 {
    let seam = std.seam(&p.seam).ok();
    let key = if face == p.pocket_pair() { "allow_a" } else { "allow_b" };
    seam.map_or(0.0, |s| num(s, key, 0.0))
}

fn item_mark(item: &Item, p: &DuctParams) -> String {
    item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{}x{}", fmt_g(p.width), fmt_g(p.depth)))
}

/// The longest design length a straight joint with this item's two connectors can
/// have and still be cut across the coil.
pub fn max_joint_length(item: &Item, std: &Standards) -> f64 {
    let (across, _) = stock_limits(std);
    let mut total = across;
    for (key, depth_key) in [("end_a", "end_a_flange"), ("end_b", "end_b_flange")] {
        let k = item_str(item, key, "s_and_drive");
        let mut allow = std.end(k).map(|e| num(e, "allow", 0.0)).unwrap_or(0.0);
        if crate::params::FLANGE_KEYS.contains(&k)
            && let Some(d) = item_num(item, depth_key)
        {
            allow = d;
        }
        total += end_inset(std, k) - allow;
    }
    total
}

/// The first piece with the longest side (Python's `max` keeps the first).
fn biggest(bad: &[Blank]) -> Option<&Blank> {
    let mut best: Option<&Blank> = None;
    for b in bad {
        let s = b.size();
        if best.is_none_or(|q| s.0.max(s.1) > q.size().0.max(q.size().1)) {
            best = Some(b);
        }
    }
    best
}

fn four_panel_refusal(item: &Item, p: &DuctParams, bad: &[Blank], std: &Standards) -> String {
    let (across, along) = stock_limits(std);
    let name = item_mark(item, p);
    let b = biggest(bad).expect("a piece that does not fit");
    let (w, h) = b.size();
    let (long_side, short_side) = (w.max(h), w.min(h));
    let piece = match b.name.split_once(" #") {
        Some((_, rest)) => rest.split_once(' ').map_or(rest, |(_, t)| t).to_string(),
        None => b.name.clone(),
    };
    let mut msg = format!("{name}: 4 panels - {piece} is {} x {}; {}.", shop_inches(long_side), shop_inches(short_side), stock_limit_text(std));
    if b.meta_f64("height").unwrap_or(0.0) > across + 1e-6 {
        msg += &format!(
            " The joint is too long for the coil: max joint with these connectors is {} - shorten the joint or split the run into joints.",
            shop_inches(max_joint_length(item, std))
        );
    }
    let face = b.meta.get("face").and_then(Value::as_str).filter(|s| !s.is_empty());
    if let Some(face) = face.filter(|_| truthy(b.meta.get("face_pcs"))) {
        msg += &format!(
            " The {face} face is already split at {} - move a seam or add one (a face split AT lets you type each position).",
            p.face_split(face).iter().map(|a| format!("{}in", fmt_g(*a))).collect::<Vec<_>>().join(", ")
        );
    } else if long_side > along + 1e-6 {
        if standing_seam(std).is_none() {
            msg += " A face this wide needs a standing seam, and these shop standards have no seams.standing_seam entry - add it (Shop Standards) or split the duct into two runs.";
        } else {
            msg += " A face this wide takes a standing seam, but the joint is too long for the table either way - shorten the joint or split the run into joints.";
        }
    }
    msg
}

/// The faces a standing seam would help, and whether anything else is wrong (the joint
/// itself too long, a face already split, no standing seam in the standards).
fn split_faces(p: &DuctParams, bad: &[Blank], std: &Standards) -> (Vec<String>, bool) {
    let (mut faces, mut other) = (Vec::<String>::new(), false);
    let st = standing_seam(std);
    let (across, along, rot) = table_limits(std);
    for b in bad {
        let fk = b.meta.get("face").and_then(Value::as_str).filter(|s| !s.is_empty());
        let h = b.meta_f64("height").unwrap_or(0.0);
        let mg = patterns::face_split::max_girth(h, along, across, rot);
        match fk {
            Some(fk) if st.is_some() && mg.is_some() && h <= across + 1e-6 && p.face_split(fk).is_empty() => {
                if !faces.iter().any(|f| f == fk) {
                    faces.push(fk.to_string());
                }
            }
            _ => other = true,
        }
    }
    (faces, other)
}

fn face_letter(face: &str) -> &'static str {
    if face == "width" { "W" } else { "D" }
}

/// The question for a four-panel face that does not fit and carries no face split, or
/// `None` when a standing seam would not help.
fn face_split_question(item: &Item, p: &DuctParams, bad: &[Blank], std: &Standards) -> Option<JobError> {
    let (faces, other) = split_faces(p, bad, std);
    if faces.is_empty() || other {
        return None;
    }
    let st = standing_seam(std)?;
    let (across, along, rot) = table_limits(std);
    let name = item_mark(item, p);
    let stand_allow = num(st, "allow_a", 0.0);
    let stand_h = num(st, "height", 0.0);
    let stand_text = format!("{} standing seam", shop_inches(if stand_h != 0.0 { stand_h } else { stand_allow }));
    let (mut info, mut letters, mut reasons) = (Vec::new(), Vec::new(), Vec::new());
    let mut preview = serde_json::Map::new();
    for fk in &faces {
        let net = if fk == "width" { p.width } else { p.depth };
        let mine: Vec<Blank> = bad.iter().filter(|b| b.meta.get("face").and_then(Value::as_str) == Some(fk)).cloned().collect();
        let worst = biggest(&mine)?;
        let (w, h) = worst.size();
        let (cut_long, cut_short) = (w.max(h), w.min(h));
        let letter = face_letter(fk);
        letters.push(letter);
        let corner = face_corner(p, fk, std);
        info.push(json!({"face": fk, "letter": letter, "net": crate::nest::py_round(net, 4),
                         "cut": [crate::nest::py_round(cut_long, 4), crate::nest::py_round(cut_short, 4)],
                         "corner": corner}));
        reasons.push(format!("the {letter} face is {} x {}", shop_inches(cut_long), shop_inches(cut_short)));
        let mg = patterns::face_split::max_girth(worst.meta_f64("height").unwrap_or(0.0), along, across, rot);
        for mode in ["equal", "max"] {
            let spec = patterns::face_split::FaceSpec { mode: mode.into(), pieces: None, at: Vec::new() };
            let pos = patterns::face_split::resolve(letter, net, corner, stand_allow, mg, &spec).ok();
            let slot = preview.entry(mode).or_insert_with(|| json!({}));
            slot[fk.as_str()] = pos.map_or(Value::Null, |v| json!(v));
        }
    }
    let face_words = letters.join(" and ");
    let why = format!("{} - {}", reasons.join("; "), stock_limit_text(std));
    let value: serde_json::Map<String, Value> = faces.iter().map(|f| (f.clone(), json!({"mode": "equal"}))).collect();
    let (word, verb) = if faces.len() > 1 { ("faces", "do") } else { ("face", "does") };
    let message = format!(
        "{name}: the {face_words} {word} of this 4-panel straight {verb} not fit the table - {why}. Join two sheets with a {stand_text}? Pick where it goes (centered, full sheet + filler, or at a distance you type) - the program asks before it changes how a piece is built."
    );
    let ask = json!({"field": "face_split", "value": value,
                     "label": format!("split the {face_words} {word} with a {stand_text}"),
                     "reason": why, "faces": info, "modes": ["equal", "max", "at"],
                     "preview": preview, "standing": stand_allow, "height": stand_h,
                     "limit": {"along": crate::nest::py_round(along, 4), "across": crate::nest::py_round(across, 4)}});
    Some(JobError { message, kind: crate::job::ErrorKind::Question { ask } })
}

/// Resolve the item's `fit_params.face_split` (equal | max | at) to seam positions on
/// the parameters (`face_split_at`).
fn apply_face_split(item: &Item, mut p: DuctParams, std: &Standards, notes: &mut Vec<String>) -> Result<DuctParams, JobError> {
    let fp = item.get("fit_params").and_then(Value::as_object);
    let raw = match fp.filter(|f| f.contains_key("face_split")) {
        Some(f) => f.get("face_split"),
        None => item.get("face_split"),
    };
    let name = item_mark(item, &p);
    let req = patterns::face_split::normalize(raw).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    if req.faces.is_empty() {
        return Ok(p);
    }
    if p.construction != "four_panel" {
        let con = CON_LABELS.iter().find(|(k, _)| *k == p.construction).map_or(p.construction.as_str(), |(_, l)| l);
        return Err(JobError::new(format!(
            "{name}: a standing-seam face split joins the faces of a 4-PANEL straight - this item is cut as {con}; pick 4 panels or clear the split"
        )));
    }
    let Some(st) = standing_seam(std) else {
        return Err(JobError::new(format!(
            "{name}: the shop standards have no standing seam (seams.standing_seam) - add it in Shop Standards before splitting a face"
        )));
    };
    let (a_s, a_e) = p.end_allowances(std).map_err(|e| job_err(&name, e))?;
    let height = p.length + a_s + a_e;
    let (across, along, rot) = table_limits(std);
    let mg = patterns::face_split::max_girth(height, along, across, rot);
    let mut at = Vec::new();
    for (fk, spec) in &req.faces {
        let net = if fk == "width" { p.width } else { p.depth };
        let letter = face_letter(fk);
        let pos = patterns::face_split::resolve(letter, net, face_corner(&p, fk, std), num(st, "allow_a", 0.0), mg, spec)
            .map_err(|e| JobError::new(format!("{name}: {e}")))?;
        if pos.is_empty() {
            notes.push(format!("The {letter} face fits the table in one sheet - no standing seam was needed."));
        } else {
            at.push((fk.clone(), pos));
        }
    }
    if at.is_empty() {
        return Ok(p);
    }
    for (fk, _) in &at {
        let net = if fk == "width" { p.width } else { p.depth };
        let g = face_corner(&p, fk, std);
        if mg.is_some_and(|m| net + 2.0 * g <= m + 1e-6) {
            notes.push(format!("The {} face would fit in one sheet - it is split because you asked for it.", face_letter(fk)));
        }
    }
    p.face_split_at = at;
    p.standing_stands = req.stands.unwrap_or_else(|| "outside".into());
    Ok(p)
}

fn standing_seam_warning(p: &DuctParams, std: &Standards) -> String {
    let (h, a) = standing_seam(std).map_or((0.0, 0.0), |st| (num(st, "height", 0.0), num(st, "allow_a", 0.0)));
    format!(
        "FIRST ARTICLE: standing seam on a split face - each sheet's seam edge is cut {} (the same on both edges) and the two legs stand {} tall {} the duct. No production file cuts one: VERIFY the allowance and the height before production.",
        shop_inches(a),
        shop_inches(h),
        p.standing_stands
    )
}
