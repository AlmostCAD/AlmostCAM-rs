//! The parameter model every rectangular pattern shares: sizes (inside, inches), gauge,
//! seam, the two end connectors and the construction.

use crate::standards::{Standards, num, truthy};

#[derive(Clone, Debug, Default)]
pub struct DuctParams {
    pub width: f64,
    pub depth: f64,
    pub length: f64,
    pub gauge: String,
    pub gauge_table: Option<String>,
    pub seam: String,
    pub end_a: String,
    pub end_b: String,
    /// Per-item depth of a raw flange end (only `flange_out` / `flange_in` honour it).
    pub end_a_depth: Option<f64>,
    pub end_b_depth: Option<f64>,
    /// `one_piece` | `two_L` | `four_panel`.
    pub construction: String,
    /// Which face the closing seam lands on (one-piece wrapper).
    pub seam_side: String,
    /// `kfactor` | `none` (outside girth, no bend deduction).
    pub bend_model: String,
    /// `auto` | `reversed`: which girth end takes the seam's allow_a.
    pub seam_hand: String,
    /// Four panels: which face pair cuts the pocket on both long edges (auto = narrower).
    pub pocket_on: String,
    pub name: String,
    /// Four panels: the standing-seam positions of each split face (net inches from
    /// the face's left corner), `width` before `depth`; empty when no face is split.
    pub face_split_at: Vec<(String, Vec<f64>)>,
    /// Where a split face's standing seam stands: `outside` | `inside` (words only).
    pub standing_stands: String,
}

pub const FLANGE_KEYS: [&str; 2] = ["flange_out", "flange_in"];

impl DuctParams {
    /// The seam positions of one split face (empty when it is not split).
    pub fn face_split(&self, face: &str) -> &[f64] {
        self.face_split_at.iter().find(|(k, _)| k == face).map_or(&[], |(_, v)| v.as_slice())
    }

    pub fn t(&self, std: &Standards) -> Result<f64, String> {
        std.thickness(&self.gauge, self.gauge_table.as_deref())
    }
    pub fn r_inside(&self, std: &Standards) -> Result<f64, String> {
        Ok(std.inside_radius(self.t(std)?))
    }
    /// Neutral-fibre arc length through one brake bend.
    pub fn bend_allowance(&self, std: &Standards, angle_deg: f64) -> Result<f64, String> {
        if self.bend_model == "none" {
            return Ok(0.0);
        }
        Ok(angle_deg.to_radians() * (self.r_inside(std)? + std.k_brake() * self.t(std)?))
    }
    /// The straight length each 90 degree bend eats out of an adjacent side.
    pub fn radius_consumed(&self, std: &Standards) -> Result<f64, String> {
        if self.bend_model == "none" { Ok(0.0) } else { self.r_inside(std) }
    }
    fn end_allow(std: &Standards, key: &str, depth: Option<f64>) -> Result<f64, String> {
        let base = num(std.end(key)?, "allow", 0.0);
        Ok(match depth {
            Some(d) if FLANGE_KEYS.contains(&key) => d,
            _ => base,
        })
    }
    pub fn end_allowances(&self, std: &Standards) -> Result<(f64, f64), String> {
        Ok((Self::end_allow(std, &self.end_a, self.end_a_depth)?, Self::end_allow(std, &self.end_b, self.end_b_depth)?))
    }
    /// Four panels: the face pair ("width" | "depth") whose panels carry the pocket.
    pub fn pocket_pair(&self) -> &'static str {
        match self.pocket_on.as_str() {
            "width" => "width",
            "depth" => "depth",
            _ if self.width < self.depth => "width",
            _ => "depth",
        }
    }
    pub fn validate(&self, std: &Standards) -> Result<(), String> {
        if self.length <= 0.0 {
            return Err("length must be positive".into());
        }
        if self.width <= 0.0 || self.depth <= 0.0 {
            return Err("width and depth must be positive".into());
        }
        if !matches!(self.construction.as_str(), "one_piece" | "two_L" | "four_panel") {
            return Err(format!("construction '{}' not supported", self.construction));
        }
        if !matches!(self.pocket_on.as_str(), "auto" | "width" | "depth") {
            return Err(format!("pocket_on must be 'auto', 'width' or 'depth' (got '{}')", self.pocket_on));
        }
        if self.width.min(self.depth) < 4.0 * self.r_inside(std)? {
            return Err("side too small for the bend radius".into());
        }
        std.seam(&self.seam)?;
        std.end(&self.end_a)?;
        std.end(&self.end_b)?;
        if !matches!(self.seam_hand.as_str(), "auto" | "reversed") {
            return Err(format!("seam_hand '{}' not supported", self.seam_hand));
        }
        for (key, depth) in [(&self.end_a, self.end_a_depth), (&self.end_b, self.end_b_depth)] {
            if let Some(d) = depth
                && FLANGE_KEYS.contains(&key.as_str())
                && d <= 0.0
            {
                return Err(format!("{key} depth must be positive, got {d}"));
            }
        }
        Ok(())
    }
    /// Seams and ends this piece uses that still carry placeholder numbers.
    pub fn warnings(&self, std: &Standards) -> Vec<String> {
        std.unverified(&[&self.seam, &self.end_a, &self.end_b])
    }
}

/// Does the standards file flag this seam as forming a corner?
pub fn seam_forms_corner(std: &Standards, key: &str) -> Result<bool, String> {
    Ok(truthy(std.seam(key)?.get("forms_corner")))
}
