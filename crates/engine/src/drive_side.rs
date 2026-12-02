//! Which pair of sides takes the drives - one rule for every rectangular fitting.
//!
//! Slip & Drive is the same fold and notching on all four sides; which pair is folded
//! as the drive is a labelling choice. The longer side of the opening is the slip side
//! by default, so the shorter side takes the drives; on a square opening the drives go
//! on the throat and heel (the depth sides). The item's `drive_on` (auto | width |
//! depth) overrides it per fitting.

use crate::blank::Blank;
use crate::job::{Item, item_num};
use serde_json::Value;

/// `item.drive_on` -> "width" | "depth".
pub fn resolve_drive_on(item: &Item, width: f64, depth: f64) -> Result<&'static str, String> {
    let choice = item.get("drive_on").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
    match choice.as_str() {
        "width" => Ok("width"),
        "depth" => Ok("depth"),
        "" | "auto" => Ok(if width < depth { "width" } else { "depth" }),
        other => Err(format!("drive_on must be one of auto, width, depth - got '{other}'")),
    }
}

/// Which pair of sides a piece's connector bands sit on, from its name.
pub fn piece_side(name: &str) -> &'static str {
    let n = name.to_uppercase();
    if n.contains("W-PANEL") {
        return "width";
    }
    if n.contains("D-PANEL") {
        return "depth";
    }
    if ["CHK", "CHEEK"].iter().any(|k| n.contains(k)) {
        return "width";
    }
    if ["HEEL", "THRT", "THROAT", "TOPW", "BOTW"].iter().any(|k| n.contains(k)) {
        return "depth";
    }
    "both"
}

pub fn piece_role(name: &str, drive_on: &str) -> &'static str {
    match piece_side(name) {
        "both" => "both",
        s if s == drive_on => "drive",
        _ => "slip",
    }
}

/// Stamp `drive_on` / `conn_side` / `conn_role` on every blank.
pub fn tag_blanks(blanks: &mut [Blank], drive_on: &str) {
    for b in blanks {
        let (side, role) = (piece_side(&b.name), piece_role(&b.name, drive_on));
        b.set("drive_on", drive_on);
        b.set("conn_side", side);
        b.set("conn_role", role);
    }
}

/// (width, depth) of a rectangular fitting with both sizes, else `None`.
pub fn rect_dims(item: &Item) -> Option<(f64, f64)> {
    let w = item_num(item, "width").unwrap_or(0.0);
    let d = item_num(item, "depth").unwrap_or(0.0);
    (w > 0.0 && d > 0.0).then_some((w, d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_shorter_side_drives_and_a_square_drives_on_the_depth() {
        let it: Item = json!({}).as_object().unwrap().clone();
        assert_eq!(resolve_drive_on(&it, 20.0, 12.0).unwrap(), "depth");
        assert_eq!(resolve_drive_on(&it, 10.0, 16.0).unwrap(), "width");
        assert_eq!(resolve_drive_on(&it, 8.0, 8.0).unwrap(), "depth");
        let forced: Item = json!({"drive_on": "Width"}).as_object().unwrap().clone();
        assert_eq!(resolve_drive_on(&forced, 20.0, 12.0).unwrap(), "width");
        assert_eq!(piece_role("E1 #1 CHK1", "width"), "drive");
        assert_eq!(piece_role("E1 #1 HEEL", "width"), "slip");
        assert_eq!(piece_role("S1 #1 L-PIECE 1", "width"), "both");
    }
}
