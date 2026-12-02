//! Straight rectangular duct - parallel line development.
//!
//! The girth is a run of straight sides joined by 90 degree corners. Each corner is a
//! brake bend (eats the inside radius off both neighbours and adds a bend allowance,
//! BA = (pi/2)(r + k t), when the bend model is on) or the seam corner (adds the seam's
//! own allowance at the open edge). Constructions: a one-piece wrapper (three bends, one
//! seam), two identical L pieces (one bend each, pocket one end and tab the other), or
//! four flat panels (one face pair pocket/pocket, the other tab/tab).

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Line, Path, Pt};
use crate::job::{fmt_g, num_value};
use crate::params::{DuctParams, seam_forms_corner};
use crate::standards::{Standards, num, text};
use serde_json::{Value, json};
use crate::seam_map::{EdgeOpts, link, pair as edge_pair, role_kind, seam_edge, set_edges};

/// The girth of the finished tube if all four corners were brake bends.
pub fn closed_neutral_perimeter(p: &DuctParams, std: &Standards) -> Result<f64, String> {
    Ok(2.0 * (p.width + p.depth) - 8.0 * p.radius_consumed(std)? + 4.0 * p.bend_allowance(std, 90.0)?)
}

/// Lay a run of sides and bends out along +x as one blank; the two outer ends get the
/// `lead_in` / `lead_out` seam allowance.
pub(crate) fn strip(p: &DuctParams, std: &Standards, sides: &[f64], lead_in: f64, lead_out: f64, name: &str) -> Result<Blank, String> {
    let r = p.radius_consumed(std)?;
    let ba = p.bend_allowance(std, 90.0)?;
    let (a_start, a_end) = p.end_allowances(std)?;
    let height = p.length + a_start + a_end;
    let mut x = 0.0;
    let mut segments: Vec<Value> = Vec::new();
    if lead_in != 0.0 {
        segments.push(json!(["seam", x, x + lead_in, "seam allowance A"]));
        x += lead_in;
    }
    let n = sides.len();
    let mut bends = Vec::new();
    for (i, &dim) in sides.iter().enumerate() {
        let left_is_bend = i > 0;
        let right_is_bend = i + 1 < n;
        let flat = dim - if left_is_bend { r } else { 0.0 } - if right_is_bend { r } else { 0.0 };
        if flat <= 0.0 {
            return Err(format!("side {}\" is too small for radius {}\"", fmt_g(dim), fmt_g(r)));
        }
        segments.push(json!(["flat", x, x + flat, format!("side {}\"", fmt_g(dim))]));
        x += flat;
        if right_is_bend {
            segments.push(json!(["bend", x, x + ba, "90 deg bend"]));
            bends.push((x + x + ba) / 2.0);
            x += ba;
        }
    }
    if lead_out != 0.0 {
        segments.push(json!(["seam", x, x + lead_out, "seam allowance B"]));
        x += lead_out;
    }
    let girth = x;
    let mut b = Blank::new(name, Path::rect(0.0, 0.0, girth, height));
    b.bend_lines = bends.iter().map(|&m| Line::new(Pt::new(m, 0.0), Pt::new(m, height))).collect();
    b.set_f64("girth", girth);
    b.set_f64("height", height);
    b.set_f64("length", p.length);
    b.set_f64("end_allow_a", a_start);
    b.set_f64("end_allow_b", a_end);
    b.set_f64("bend_allowance", ba);
    b.set_f64("radius_consumed", r);
    b.set("segments", Value::Array(segments));
    Ok(b)
}

/// The seam edges of a strip laid out by `strip`: the left girth end (x = its strip) and
/// the right one (x = girth - its strip), net lines running the duct length between the
/// two connector net lines. `keys` = the seam of each edge (a split face's inner edges
/// are the standing seam), `faces` = the duct face the first and the last side are.
fn girth_seam_edges(bl: &Blank, piece: &str, kinds: (&str, &str), allows: (f64, f64), keys: (&str, &str), faces: (Option<&str>, Option<&str>)) -> Result<Vec<Value>, String> {
    let g = bl.meta_f64("girth").unwrap_or(0.0);
    let y0 = bl.meta_f64("end_allow_a").unwrap_or(0.0);
    let y1 = y0 + bl.meta_f64("length").unwrap_or(0.0);
    let (xl, xr) = (allows.0, g - allows.1);
    let o = |out: (f64, f64), face| EdgeOpts { out: Some(out), face, ..Default::default() };
    Ok(vec![
        seam_edge(piece, "left", kinds.0, keys.0, allows.0, None, &[(xl, y0), (xl, y1)], &o((-1.0, 0.0), faces.0))?,
        seam_edge(piece, "right", kinds.1, keys.1, allows.1, None, &[(xr, y0), (xr, y1)], &o((1.0, 0.0), faces.1))?,
    ])
}

/// The developed (not yet notched) blanks of a straight rectangular duct.
pub fn straight_rect(p: &DuctParams, std: &Standards) -> Result<PatternResult, String> {
    p.validate(std)?;
    if !seam_forms_corner(std, &p.seam)? {
        return Err(format!(
            "seam '{}' does not form a corner; pick a corner-forming seam for rectangular duct (pittsburgh, button_punch, butt_weld)",
            p.seam
        ));
    }
    let seam = std.seam(&p.seam)?;
    let label = text(seam, "label", &p.seam).to_string();
    let (mut a, mut b) = (num(seam, "allow_a", 0.0), num(seam, "allow_b", 0.0));
    let mut res = PatternResult::new("straight_rect");
    let mut roles = ('a', 'b');
    if p.seam_hand == "reversed" && p.construction != "four_panel" {
        std::mem::swap(&mut a, &mut b);
        roles = ('b', 'a');
        res.notes.push(format!("Seam handedness reversed (item override): {label} allow_b lands on the seam-A side, allow_a on seam-B."));
    }
    if !p.face_split_at.is_empty() && p.construction != "four_panel" {
        return Err("a standing-seam face split needs 4 panels".into());
    }
    let kinds = (role_kind(seam, roles.0, &p.seam), role_kind(seam, roles.1, &p.seam));
    match p.construction.as_str() {
        "four_panel" => {
            let pocket = num(seam, "allow_a", 0.0);
            let tab = num(seam, "allow_b", 0.0);
            let pair = p.pocket_pair();
            let split = !p.face_split_at.is_empty();
            let (standing, stand_h) = if split {
                let st = std.seam("standing_seam")?;
                (num(st, "allow_a", 0.0), num(st, "height", 0.0))
            } else {
                (0.0, 0.0)
            };
            let mut resolved = Vec::new();
            // panel -> [first piece, last piece]; standing joints, piece to piece
            let mut ends_of: Vec<(String, String, String)> = Vec::new();
            let mut stand_pairs = Vec::new();
            for (letter, face_key, face) in [("W", "width", p.width), ("D", "depth", p.depth)] {
                let is_pocket = face_key == pair;
                let g = if is_pocket { pocket } else { tab };
                let kind = role_kind(seam, if is_pocket { 'a' } else { 'b' }, &p.seam);
                let at = p.face_split(face_key);
                let segs = if at.is_empty() { vec![(face, g, g)] } else { super::face_split::segments(face, at, g, standing) };
                let n = segs.len();
                if !at.is_empty() {
                    resolved.push((face_key, n, at.iter().map(|a| crate::nest::py_round(*a, 4)).collect::<Vec<_>>()));
                    res.face_split.insert(
                        face_key.into(),
                        serde_json::json!({"pieces": n, "at": at.iter().map(|a| crate::nest::py_round(*a, 4)).collect::<Vec<_>>(),
                            "segments": segs.iter().map(|s| crate::nest::py_round(s.0, 4)).collect::<Vec<_>>(),
                            "standing": standing, "height": stand_h, "stands": p.standing_stands}),
                    );
                }
                for k in 1..=2 {
                    let mut prev: Option<String> = None;
                    for (j, &(w, lead_in, lead_out)) in segs.iter().enumerate() {
                        let j = j + 1;
                        let name = if n == 1 { format!("{letter}-PANEL {k}") } else { format!("{letter}-PANEL {k} PC {j}/{n}") };
                        let mut bl = strip(p, std, &[w], lead_in, lead_out, &name)?;
                        bl.set("face", face_key);
                        bl.set_f64("seam_allow_each_edge", crate::nest::py_round(g, 4));
                        if n > 1 {
                            bl.set("face_pc", j);
                            bl.set("face_pcs", n);
                            bl.set_f64("face_net", crate::nest::py_round(face, 4));
                            bl.set("panel", format!("{letter}-PANEL {k}"));
                            bl.set("standing_left", j > 1);
                            bl.set("standing_right", j < n);
                            bl.set("standing_stands", p.standing_stands.clone());
                        }
                        let (lk, rk) = (if j == 1 { kind } else { "standing" }, if j == n { kind } else { "standing" });
                        let keys = (if j == 1 { p.seam.as_str() } else { "standing_seam" }, if j == n { p.seam.as_str() } else { "standing_seam" });
                        let edges = girth_seam_edges(&bl, &name, (lk, rk), (lead_in, lead_out), keys, (Some(face_key), Some(face_key)))?;
                        set_edges(&mut bl, edges);
                        res.blanks.push(bl);
                        let panel = format!("{letter}-PANEL {k}");
                        match &prev {
                            None => ends_of.push((panel, name.clone(), name.clone())),
                            Some(pv) => {
                                stand_pairs.push(edge_pair((pv, "right"), (&name, "left")));
                                if let Some(e) = ends_of.iter_mut().find(|e| e.0 == panel) {
                                    e.2 = name.clone();
                                }
                            }
                        }
                        prev = Some(name);
                    }
                }
            }
            // round the duct W1 | D1 | W2 | D2: each panel's last piece locks into the
            // next panel's first
            let ring = ["W-PANEL 1", "D-PANEL 1", "W-PANEL 2", "D-PANEL 2"];
            let end = |nm: &str| ends_of.iter().find(|e| e.0 == nm).cloned().unwrap_or_default();
            let pairs: Vec<_> = (0..4).map(|i| edge_pair((&end(ring[i]).2, "right"), (&end(ring[(i + 1) % 4]).1, "left"))).collect();
            res.joints = link(&mut res.blanks, &pairs, &p.seam)?;
            if !stand_pairs.is_empty() {
                res.joints.extend(link(&mut res.blanks, &stand_pairs, "standing_seam")?);
            }
            let other = if pair == "depth" { "width" } else { "depth" };
            res.notes.push(format!(
                "Four flat panels, {label} at all four corners: the {pair} pair cut with the POCKET on both long edges, the {other} pair with the TAB on both - every corner is a pocket over a tab."
            ));
            for (fk, n, at) in resolved {
                res.notes.push(format!(
                    "The {fk} face is {n} sheets joined by {} STANDING SEAM{} ({}\" each side, {}\" tall, standing {} the duct) at {} from the left corner - the same cut on both seam edges (VERIFY).",
                    n - 1,
                    if n > 2 { "S" } else { "" },
                    fmt_g(standing),
                    fmt_g(stand_h),
                    p.standing_stands,
                    at.iter().map(|a| format!("{}\"", fmt_g(*a))).collect::<Vec<_>>().join(", ")
                ));
            }
        }
        "one_piece" => {
            let sides = if p.seam_side == "width" {
                [p.width, p.depth, p.width, p.depth]
            } else {
                [p.depth, p.width, p.depth, p.width]
            };
            let mut bl = strip(p, std, &sides, a, b, "WRAPPER")?;
            let first = if p.seam_side == "width" { "width" } else { "depth" };
            let edges = girth_seam_edges(&bl, "WRAPPER", kinds, (a, b), (&p.seam, &p.seam), (Some(first), Some(if first == "width" { "depth" } else { "width" })))?;
            set_edges(&mut bl, edges);
            res.blanks.push(bl);
            res.joints = link(&mut res.blanks, &[edge_pair(("WRAPPER", "right"), ("WRAPPER", "left"))], &p.seam)?;
            res.notes.push(format!("One-piece wrapper: 3 brake bends, seam closes the fourth corner on a {} face.", p.seam_side));
        }
        _ => {
            for name in ["L-PIECE 1", "L-PIECE 2"] {
                let mut bl = strip(p, std, &[p.width, p.depth], a, b, name)?;
                let edges = girth_seam_edges(&bl, name, kinds, (a, b), (&p.seam, &p.seam), (Some("width"), Some("depth")))?;
                set_edges(&mut bl, edges);
                res.blanks.push(bl);
            }
            res.joints = link(&mut res.blanks, &[edge_pair(("L-PIECE 1", "right"), ("L-PIECE 2", "left")), edge_pair(("L-PIECE 2", "right"), ("L-PIECE 1", "left"))], &p.seam)?;
            res.notes.push("Two identical L pieces, one brake bend each, seams on diagonally opposite corners (pocket meets tab at each).".into());
        }
    }
    res.warnings = p.warnings(std).into_iter().map(|w| format!("unverified shop standard: {w}")).collect();
    if p.bend_model == "none" {
        res.warnings.push(
            "bend_model='none': girth is outside dimensions, no bend deduction applied. Patterns will run long by ~4x(2r - BA).".into(),
        );
    }
    for bl in &mut res.blanks {
        bl.meta.insert("thickness".into(), num_value(p.t(std)?));
    }
    res.construction = Some(p.construction.clone());
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(construction: &str) -> DuctParams {
        DuctParams {
            width: 20.0,
            depth: 12.0,
            length: 48.0,
            gauge: "24".into(),
            gauge_table: None,
            seam: "pittsburgh".into(),
            end_a: "s_and_drive".into(),
            end_b: "s_and_drive".into(),
            end_a_depth: None,
            end_b_depth: None,
            construction: construction.into(),
            seam_side: "width".into(),
            bend_model: "none".into(),
            seam_hand: "auto".into(),
            pocket_on: "auto".into(),
            name: String::new(),
            ..Default::default()
        }
    }

    #[test]
    fn two_l_pieces_are_identical_and_carry_both_seam_strips() {
        let std = Standards::neutral();
        let r = straight_rect(&params("two_L"), &std).unwrap();
        assert_eq!(r.blanks.len(), 2);
        let seam = std.seam("pittsburgh").unwrap();
        let g = r.blanks[0].meta_f64("girth").unwrap();
        assert!((g - (20.0 + 12.0 + num(seam, "allow_a", 0.0) + num(seam, "allow_b", 0.0))).abs() < 1e-12);
        assert_eq!(r.blanks[0].outline, r.blanks[1].outline);
        assert_eq!(r.blanks[0].bend_lines.len(), 1);
    }

    #[test]
    fn the_bend_model_takes_the_radius_off_and_adds_the_allowance() {
        let std = Standards::neutral();
        let plain = straight_rect(&params("one_piece"), &std).unwrap();
        let mut p = params("one_piece");
        p.bend_model = "kfactor".into();
        let bent = straight_rect(&p, &std).unwrap();
        let (g0, g1) = (plain.blanks[0].meta_f64("girth").unwrap(), bent.blanks[0].meta_f64("girth").unwrap());
        let (r, ba) = (p.radius_consumed(&std).unwrap(), p.bend_allowance(&std, 90.0).unwrap());
        assert!(r > 0.0 && ba > 0.0);
        assert!((g1 - g0 - 3.0 * (ba - 2.0 * r)).abs() < 1e-12, "each of the three bends eats 2r and gives back BA");
        assert_eq!(bent.blanks[0].bend_lines.len(), 3);
    }

    #[test]
    fn four_panels_put_the_pocket_on_the_narrower_pair() {
        let std = Standards::neutral();
        let r = straight_rect(&params("four_panel"), &std).unwrap();
        let d = r.blanks.iter().find(|b| b.name == "D-PANEL 1").unwrap();
        let w = r.blanks.iter().find(|b| b.name == "W-PANEL 1").unwrap();
        assert!(d.meta_f64("girth").unwrap() - 12.0 > w.meta_f64("girth").unwrap() - 20.0);
    }
}
