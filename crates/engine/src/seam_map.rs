//! The seam words of a piece: which kinds of seam edge it carries (pocket, tab, lap,
//! plain, groove, standing) and its gender word - what the labels print ("PITTS F" on a
//! piece that carries only pockets, "PITTS M" on one that carries only tabs).
//!
//! A seam entry's family is read off its two allowances, never its name: two strips =
//! a lock (allow_a cuts the pocket, allow_b the tab), one strip = a lap, none = a weld,
//! two equal strips that form no corner = a groove; a face joint is a standing seam.
//!
//! Every blank that carries a seam strip also publishes the seam edges themselves
//! (`meta.seam_edges`, built by [`seam_edge`]): which piece and edge, the kind, the seam,
//! the strip cut, the edge it locks to (`mates`), the net (fold) line in the blank's
//! frame, its length, its middle, the unit normal toward the strip there and the words
//! written along it; every fitting lists its joints ([`link`]). The page's seam words and
//! its 3D seam lines read them.

use crate::blank::Blank;
use crate::job::{Item, fit_params, item_str};
use crate::pipeline::py_str;
use crate::standards::{Obj, Standards, as_f64, truthy};
use serde_json::{Map, Value, json};

/// A point in the blank's frame.
pub type Pt = (f64, f64);

/// `lock` | `lap` | `weld` | `groove` | `standing` for a `seams.<key>` entry.
pub fn seam_family(seam: &Obj, key: &str) -> &'static str {
    let a = seam.get("allow_a").and_then(as_f64).unwrap_or(0.0);
    let b = seam.get("allow_b").and_then(as_f64).unwrap_or(0.0);
    if key == "standing_seam" || seam.get("joins").and_then(Value::as_str) == Some("face") {
        return "standing";
    }
    let forms_corner = seam.get("forms_corner").map(|v| truthy(Some(v))).unwrap_or(true);
    if key == "grooved" || (a > 0.0 && (a - b).abs() < 1e-12 && !forms_corner) {
        return "groove";
    }
    if a > 0.0 && b > 0.0 {
        "lock"
    } else if a > 0.0 || b > 0.0 {
        "lap"
    } else {
        "weld"
    }
}

/// The kind of the strip a pattern cuts from `allow_a` (role `a`) or `allow_b` (`b`).
pub fn role_kind(seam: &Obj, role: char, key: &str) -> &'static str {
    match seam_family(seam, key) {
        "groove" => "groove",
        "standing" => "standing",
        "lock" => {
            if role == 'a' {
                "pocket"
            } else {
                "tab"
            }
        }
        "lap" => {
            let big = seam.get(if role == 'a' { "allow_a" } else { "allow_b" }).and_then(as_f64).unwrap_or(0.0);
            if big > 0.0 { "lap" } else { "plain" }
        }
        _ => "plain",
    }
}

/// `female` (pockets only), `male` (tabs only), `female+male`, `lap` or `""`.
pub fn piece_gender(kinds: &[String]) -> &'static str {
    let has = |k: &str| kinds.iter().any(|x| x == k);
    match (has("pocket"), has("tab")) {
        (true, false) => "female",
        (false, true) => "male",
        (true, true) => "female+male",
        _ if has("lap") => "lap",
        _ => "",
    }
}

/// The shop's word for a seam: PITTS, BIG PITTS ... else its label (or key) in caps.
pub fn seam_word(key: &str, label: &str) -> String {
    let w = match key {
        "pittsburgh" => "PITTS",
        "lg_pittsburgh" => "BIG PITTS",
        "button_punch" => "SNAP LOCK",
        "grooved" => "GROOVED",
        "butt_weld" => "BUTT WELD",
        "open" => "OPEN",
        "lap_weld" | "sq2r_half_lap" => "LAP",
        "standing_seam" => "STANDING SEAM",
        _ => return if label.is_empty() { key } else { label }.to_uppercase(),
    };
    w.to_string()
}

/// The seam callout of a whole piece: PITTS F / PITTS M on a one-gender piece, the
/// plain word on a piece that carries both (a two-L) or neither.
pub fn piece_text(key: &str, kinds: &[String], label: &str) -> String {
    let w = seam_word(key, label);
    match piece_gender(kinds) {
        "" if kinds.iter().any(|k| k == "standing") => seam_word("standing_seam", ""),
        "female" => format!("{w} F"),
        "male" => format!("{w} M"),
        _ => w,
    }
}

/// The seam kinds of a piece as its meta carries them (`seam_kinds`), empty when it
/// publishes none.
pub fn kinds_of(b: &Blank) -> Vec<String> {
    b.meta.get("seam_kinds").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn set_kinds(b: &mut Blank, kinds: &[&str], gender: bool) {
    let mut k: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
    k.sort();
    k.dedup();
    if gender && !b.meta.contains_key("seam_gender") {
        b.set("seam_gender", piece_gender(&k));
    }
    if !k.is_empty() {
        b.set("seam_kinds", Value::Array(k.into_iter().map(Value::String).collect()));
    }
}

/// The piece's name after `<mark> #<copy> `.
fn piece_name(b: &Blank) -> &str {
    match b.name.split_once(" #") {
        Some((_, rest)) => rest.split_once(' ').map(|(_, p)| p).unwrap_or(rest),
        None => &b.name,
    }
}

/// Stamp every seamed piece of an item with its seam kinds (`seam_kinds`) and gender
/// (`seam_gender`), family by family as the builders publish their seam maps.
pub fn stamp(blanks: &mut [Blank], item: &Item, std: &Standards) {
    let typ = item_str(item, "type", "straight_rect");
    let key = item_str(item, "seam", if matches!(typ, "square_to_round" | "ecc_square_to_round") { "sq2r_half_lap" } else { "pittsburgh" });
    let Ok(seam) = std.seam(key) else { return };
    let (ka, kb, fam) = (role_kind(seam, 'a', key), role_kind(seam, 'b', key), seam_family(seam, key));
    let lock = fam == "lock";
    // the radius elbow builds its seamed wrappers whenever the seam cuts any strip (a
    // lap seam too: both wrapper edges then take the seam's own `a` kind)
    let seamed = ["allow_a", "allow_b"].iter().any(|k| seam.get(*k).and_then(as_f64).unwrap_or(0.0) > 0.0);
    let blanks_have_rect_tap = blanks.iter().any(|b| piece_name(b).starts_with("BRANCH") && b.meta.get("shape").and_then(Value::as_str) == Some("rect"));
    for b in blanks.iter_mut() {
        // a family that publishes its seam edges: the kinds are theirs
        if b.meta.contains_key("seam_edges") {
            let k: Vec<String> = edges_of(b).iter().filter_map(|e| e["kind"].as_str().map(str::to_string)).collect();
            let k: Vec<&str> = k.iter().map(String::as_str).collect();
            set_kinds(b, &k, true);
            continue;
        }
        let name = piece_name(b).to_string();
        let gender = b.meta.get("seam_gender").and_then(Value::as_str).map(str::to_string);
        match typ {
            "straight_rect" => {
                let con = b.meta.get("item").and_then(|i| i.get("construction")).and_then(Value::as_str).unwrap_or("").to_string();
                if con.is_empty() {
                    continue; // the pinwheel: no seam strips
                }
                if con == "four_panel" {
                    let sl = b.meta.get("standing_left").and_then(Value::as_bool).unwrap_or(false);
                    let sr = b.meta.get("standing_right").and_then(Value::as_bool).unwrap_or(false);
                    let mut k = Vec::new();
                    match gender.as_deref() {
                        Some("female") => k.push(ka),
                        Some("male") => k.push(kb),
                        _ => {}
                    }
                    if sl || sr {
                        k.push("standing");
                    }
                    set_kinds(b, &k, true);
                } else if !name.contains("-FACE") {
                    set_kinds(b, &[ka, kb], true);
                }
            }
            "panel" => {
                let fp = fit_params(item);
                let side = |k: &str| fp.get(k).filter(|v| truthy(Some(v))).map(py_str).map(|w| w.to_lowercase());
                let mut k = Vec::new();
                for s in [side("seam_left"), side("seam_right")].into_iter().flatten() {
                    match s.as_str() {
                        "pocket" => k.push(ka),
                        "tab" => k.push(kb),
                        _ => {}
                    }
                }
                set_kinds(b, &k, true);
            }
            "radius_elbow" | "elbow_sq_throat_heel" | "tee_rect" | "cross_rect" | "ogee_offset" => {
                let cheek = name.starts_with("CHK");
                let wrapper = ["THRT", "HEEL", "TOPW", "BOTW"].iter().any(|p| name.starts_with(p));
                if name == "BODY" {
                    set_kinds(b, &["plain", ka, kb], true);
                } else if name.starts_with("BRANCH") {
                    set_kinds(b, &[ka, kb], true);
                } else if cheek || wrapper {
                    let lock = if typ == "radius_elbow" { seamed } else { lock };
                    let k: &[&str] = match (lock, cheek, typ == "ogee_offset") {
                        (true, true, _) => &[kb],
                        (true, false, _) => &[ka],
                        (false, _, true) | (false, true, false) => &["plain"],
                        (false, false, false) => &["lap", "plain"],
                    };
                    set_kinds(b, k, true);
                }
            }
            "rect_multi_tap" | "oval_tap_rect" => {
                // the wrap's own lock; a rect tap's hole carries a plain edge, its
                // branch the male attach tab
                let rect_taps = blanks_have_rect_tap;
                if name == "BODY" {
                    let k: &[&str] = if rect_taps { &["plain", ka, kb] } else { &[ka, kb] };
                    set_kinds(b, k, true);
                } else if name.starts_with("BRANCH") && b.meta.get("shape").and_then(Value::as_str) == Some("rect") {
                    set_kinds(b, &[ka, kb], true);
                }
            }
            "transition_rect" | "boot_rect" => match gender.as_deref() {
                Some("female") => set_kinds(b, &[ka], false),
                Some("male") => set_kinds(b, &[kb], false),
                Some("pocket_lead_tab_trail") if b.meta.get("construction_path").and_then(Value::as_str) != Some("tapered_lip_wrap") => set_kinds(b, &[ka, kb], false),
                _ => {}
            },
            "square_to_round" | "ecc_square_to_round" => {
                let shop = b.meta.get("piece_construction").and_then(Value::as_str) == Some("shop_u");
                if name.contains(" PC ") && shop {
                    let k: &[&str] = if fam == "weld" { &["plain"] } else { &["lap", "plain"] };
                    set_kinds(b, k, true);
                }
            }
            _ => {}
        }
    }
}


// --- the seam edges -----------------------------------------------------------------

/// "F" for a pocket, "M" for a tab.
fn gender_letter(kind: &str) -> Option<&'static str> {
    match kind {
        "pocket" => Some("F"),
        "tab" => Some("M"),
        _ => None,
    }
}

/// What is written along one seam edge: PITTS F / PITTS M, BIG PITTS F, LAP / PLAIN ...
pub fn edge_text(key: &str, kind: &str, label: &str) -> String {
    let w = seam_word(key, label);
    match gender_letter(kind) {
        Some(g) => format!("{w} {g}"),
        None if kind == "plain" && w == "LAP" => "PLAIN".into(),
        None => w,
    }
}

/// Points along an arc from `a0` to `a1` degrees (either way), at least every `step`
/// degrees - a sampling for drawing; the exact length rides in `net_len`.
pub fn arc_pts(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, step: f64) -> Vec<Pt> {
    let n = (((a1 - a0).abs() / step).ceil() as usize + 1).max(2);
    (0..n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f64 / (n - 1) as f64).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// A polyline's length (summed the Python way).
pub fn poly_len(pts: &[Pt]) -> f64 {
    crate::patterns::gap2::loft::py_sum(pts.windows(2).map(|w| crate::geometry::py_hypot(w[1].0 - w[0].0, w[1].1 - w[0].1)))
}

/// The point `station` along the polyline (half way when `None`) and the unit tangent.
fn mid_and_tangent(pts: &[Pt], station: Option<f64>) -> (Pt, Pt) {
    let half = station.unwrap_or_else(|| poly_len(pts) / 2.0);
    let mut run = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = crate::geometry::py_hypot(b.0 - a.0, b.1 - a.1);
        if seg <= 1e-12 {
            continue;
        }
        if run + seg >= half - 1e-12 {
            let t = (half - run) / seg;
            return ((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), ((b.0 - a.0) / seg, (b.1 - a.1) / seg));
        }
        run += seg;
    }
    let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
    let seg = crate::geometry::py_hypot(b.0 - a.0, b.1 - a.1);
    let seg = if seg == 0.0 { 1.0 } else { seg };
    (b, ((b.0 - a.0) / seg, (b.1 - a.1) / seg))
}

fn r6(x: f64) -> Value {
    json!(crate::nest::py_round(x, 6))
}

fn r9(x: f64) -> Value {
    json!(crate::nest::py_round(x, 9))
}

/// How a seam edge's normal and middle are found.
#[derive(Clone, Debug, Default)]
pub struct EdgeOpts<'a> {
    /// A point in the net body on this edge's inner side (the normal points away).
    pub inside: Option<Pt>,
    /// A hint the normal points along.
    pub out: Option<Pt>,
    /// The edge's true length, when the net line is a sampling.
    pub net_len: Option<f64>,
    /// Stations along the net line (inches from its start) where it turns a corner or
    /// carries a notch: the middle sits half way along the longest clean run.
    pub avoid: Option<Vec<f64>>,
    /// The duct face the strip borders ("width" / "depth") where a piece spans several.
    pub face: Option<&'a str>,
}

/// One `seam_edges` entry: piece, edge, kind, seam, strip cut (`allow`), the edge it
/// locks to (`mates`), the net line, its length, its middle, the unit normal toward the
/// strip there and the words along it.
pub fn seam_edge(piece: &str, edge: &str, kind: &str, key: &str, allow: f64, mates: Option<&str>, net: &[Pt], o: &EdgeOpts) -> Result<Value, String> {
    if net.len() < 2 {
        return Err(format!("{piece}:{edge}: a seam edge needs a net line"));
    }
    let station = o.avoid.as_ref().filter(|a| !a.is_empty()).map(|avoid| {
        let total = poly_len(net);
        let mut cuts: Vec<f64> = avoid.iter().map(|a| a.max(0.0).min(total)).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.insert(0, 0.0);
        cuts.push(total);
        let mut best = (cuts[0], cuts[1]);
        for w in cuts.windows(2) {
            if w[1] - w[0] > best.1 - best.0 {
                best = (w[0], w[1]);
            }
        }
        (best.0 + best.1) / 2.0
    });
    let (mid, (tx, ty)) = mid_and_tangent(net, station);
    let mut n = (-ty, tx);
    if let Some(q) = o.out {
        if n.0 * q.0 + n.1 * q.1 < 0.0 {
            n = (-n.0, -n.1);
        }
    } else if let Some(q) = o.inside
        && n.0 * (q.0 - mid.0) + n.1 * (q.1 - mid.1) > 0.0
    {
        n = (-n.0, -n.1);
    }
    let mut d = Map::new();
    d.insert("piece".into(), json!(piece));
    d.insert("edge".into(), json!(edge));
    d.insert("kind".into(), json!(kind));
    d.insert("seam".into(), json!(key));
    d.insert("allow".into(), r6(allow));
    d.insert("mates".into(), mates.map_or(Value::Null, |m| json!(m)));
    d.insert("net".into(), Value::Array(net.iter().map(|p| json!([r6(p.0), r6(p.1)])).collect()));
    d.insert("net_len".into(), r6(o.net_len.unwrap_or_else(|| poly_len(net))));
    d.insert("mid".into(), json!([r6(mid.0), r6(mid.1)]));
    d.insert("out".into(), json!([r9(n.0), r9(n.1)]));
    d.insert("text".into(), json!(edge_text(key, kind, "")));
    if let Some(f) = o.face {
        d.insert("face".into(), json!(f));
    }
    Ok(Value::Object(d))
}

fn pts_of(v: &Value) -> Vec<Pt> {
    v.as_array().into_iter().flatten().map(|p| (p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0))).collect()
}

/// Copies of `edges` with their geometry moved by (dx, dy) - for a pattern that moves
/// its outline after building the seam map.
pub fn shifted(edges: &[Value], dx: f64, dy: f64) -> Vec<Value> {
    edges
        .iter()
        .map(|e| {
            let mut c = e.clone();
            c["net"] = Value::Array(pts_of(&e["net"]).into_iter().map(|(x, y)| json!([r6(x + dx), r6(y + dy)])).collect());
            let m = pts_of(&json!([e["mid"].clone()]))[0];
            c["mid"] = json!([r6(m.0 + dx), r6(m.1 + dy)]);
            c
        })
        .collect()
}

/// Copies of `edges` mirrored x -> -x (a right cheek built by mirroring the left), named
/// `piece` when given; the caller shifts them into the mirrored blank's frame.
pub fn mirrored_x(edges: &[Value], piece: Option<&str>) -> Vec<Value> {
    edges
        .iter()
        .map(|e| {
            let mut c = e.clone();
            if let Some(p) = piece {
                c["piece"] = json!(p);
            }
            c["net"] = Value::Array(pts_of(&e["net"]).into_iter().map(|(x, y)| json!([r6(0.0 - x), r6(y)])).collect());
            let m = pts_of(&json!([e["mid"].clone()]))[0];
            c["mid"] = json!([r6(0.0 - m.0), r6(m.1)]);
            let o = pts_of(&json!([e["out"].clone()]))[0];
            c["out"] = json!([r9(0.0 - o.0), r9(o.1)]);
            c
        })
        .collect()
}

/// One joint: the two [piece, edge] pairs, their kinds and the seam.
pub fn joint(a: (&str, &str), b: (&str, &str), kinds: (&str, &str), key: &str) -> Value {
    json!({"a": [a.0, a.1], "b": [b.0, b.1], "kinds": [kinds.0, kinds.1], "seam": key})
}

/// The seam edges of a piece as its meta carries them.
pub fn edges_of(b: &Blank) -> Vec<Value> {
    b.meta.get("seam_edges").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Put a piece's seam edges on it, with the gender word they make.
pub fn set_edges(b: &mut Blank, edges: Vec<Value>) {
    let kinds: Vec<String> = edges.iter().filter_map(|e| e["kind"].as_str().map(str::to_string)).collect();
    b.set("seam_gender", piece_gender(&kinds));
    b.set("seam_edges", Value::Array(edges));
}

/// Fill every listed edge's `mates` (on the blanks' `seam_edges`) and give the joints.
/// The last blank holding an edge of that name wins, as the Python's index does.
pub fn link(blanks: &mut [Blank], pairs: &[EdgePair], key: &str) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    for (a, b) in pairs {
        let find = |blanks: &[Blank], k: &(String, String)| -> Option<(usize, usize)> {
            let mut hit = None;
            for (i, bl) in blanks.iter().enumerate() {
                for (j, e) in bl.meta.get("seam_edges").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    if e["piece"].as_str() == Some(&k.0) && e["edge"].as_str() == Some(&k.1) {
                        hit = Some((i, j));
                    }
                }
            }
            hit
        };
        let (ia, ib) = (find(blanks, a).ok_or_else(|| format!("no seam edge {}:{}", a.0, a.1))?, find(blanks, b).ok_or_else(|| format!("no seam edge {}:{}", b.0, b.1))?);
        let kind = |blanks: &[Blank], (i, j): (usize, usize)| blanks[i].meta["seam_edges"][j]["kind"].as_str().unwrap_or("").to_string();
        let (ka, kb) = (kind(blanks, ia), kind(blanks, ib));
        blanks[ia.0].meta.get_mut("seam_edges").unwrap()[ia.1]["mates"] = json!(format!("{}:{}", b.0, b.1));
        blanks[ib.0].meta.get_mut("seam_edges").unwrap()[ib.1]["mates"] = json!(format!("{}:{}", a.0, a.1));
        out.push(joint((&a.0, &a.1), (&b.0, &b.1), (&ka, &kb), key));
    }
    Ok(out)
}

/// Two (piece, edge) names that lock together.
pub type EdgePair = ((String, String), (String, String));

/// A pair of edges as `link` takes them.
pub fn pair(a: (&str, &str), b: (&str, &str)) -> EdgePair {
    ((a.0.into(), a.1.into()), (b.0.into(), b.1.into()))
}

/// The four corners of a rect-to-rect fitting, panel by panel: every panel's right
/// slant is the next panel's left slant.
pub const RING: [&str; 4] = ["BTM", "RGT", "TOP", "LFT"];

/// Which duct face each ring panel is.
pub fn ring_face(name: &str) -> Option<&'static str> {
    match name {
        "BTM" | "TOP" => Some("width"),
        "RGT" | "LFT" => Some("depth"),
        _ => None,
    }
}

/// The seam edges of one trapezoid face (P1 at the origin, end A along +x; its bottom
/// width `wb`, top width `wt`, the top's skew and the slant height `hs`): the left
/// slant P1 -> Q1 and the right slant P2 -> Q2, moved by (dx, dy) into the blank's
/// frame. `right` = the right slant's own (kind, strip) when it differs.
pub fn slant_seam_edges(face: (&str, f64, f64, f64, f64), kind: &str, key: &str, strip: f64, d: (f64, f64), piece: Option<&str>, right: Option<(&str, f64)>) -> Result<Vec<Value>, String> {
    let (name, wb, wt, skew, hs) = face;
    let (dx, dy) = d;
    let (p1, p2) = ((dx, dy), (wb + dx, dy));
    let (q1, q2) = ((skew + dx, hs + dy), (skew + wt + dx, hs + dy));
    let cen = ((p1.0 + p2.0 + q1.0 + q2.0) / 4.0, (p1.1 + p2.1 + q1.1 + q2.1) / 4.0);
    let nm = piece.unwrap_or(name);
    let (kr, sr) = right.unwrap_or((kind, strip));
    let o = EdgeOpts { inside: Some(cen), face: ring_face(name), ..Default::default() };
    Ok(vec![seam_edge(nm, "left", kind, key, strip, None, &[p1, q1], &o)?, seam_edge(nm, "right", kr, key, sr, None, &[p2, q2], &o)?])
}

/// The four corner joints of a 4-panel ring.
pub fn ring_joints(blanks: &mut [Blank], key: &str) -> Result<Vec<Value>, String> {
    let pairs: Vec<_> = (0..4).map(|i| pair((RING[i], "right"), (RING[(i + 1) % 4], "left"))).collect();
    link(blanks, &pairs, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piece_words() {
        let k = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(piece_text("pittsburgh", &k(&["pocket"]), "Pittsburgh lock"), "PITTS F");
        assert_eq!(piece_text("lg_pittsburgh", &k(&["tab"]), ""), "BIG PITTS M");
        assert_eq!(piece_text("pittsburgh", &k(&["pocket", "tab"]), ""), "PITTS");
        assert_eq!(piece_text("pittsburgh", &k(&["standing"]), ""), "STANDING SEAM");
        assert_eq!(piece_text("hem", &k(&["lap", "plain"]), "Hem seam"), "HEM SEAM");
    }
}
