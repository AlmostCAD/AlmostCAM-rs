//! The plasma table's program for one laid-out coil sheet.
//!
//! The dialect, from the table's documented rules:
//!
//! ```text
//! G90                     absolute
//! G70                     inch
//! F250                    one modal feed for the whole program
//! G00X..Y..               rapid to the pierce point (both words, 3 decimals)
//! M03 / M05               torch on / off, pierce ON the contour (no lead-ins)
//! G01X..Y..               X and Y on every cut move
//! G02/G03X..Y..I..J..     arcs, centre given incrementally from the arc's start
//! G03I..J..               a full circle, no end point
//! (separation cut)        vertical, full coil height, last
//! G00X120.000Y0.000       park
//! M30
//! ```
//!
//! No kerf compensation (nominal geometry). A piece's holes are cut first, while the
//! coil still holds it; outer contours run clockwise, holes counter-clockwise. A move
//! that would post to the same point is dropped.

pub mod kerf;
pub mod machine;
pub mod programs;
pub mod toolpath;

use almostcam_engine::geometry::{Entity, Path, Pt};
pub use almostcam_engine::geometry::oriented_entities;
use almostcam_engine::job::fmt_g;
use almostcam_engine::standards::{Standards, as_f64, num, text};
use almostcam_engine::Blank;
use almostcam_engine::nest::NestSheet;
use almostcam_engine::notch::coil_edge_walk_paths;
use almostcam_engine::overkill::{clean_sheet, report_lines};

/// One coil sheet: its pieces already moved to their places, and where the separation
/// cut frees the sheet from the coil.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub pieces: Vec<Blank>,
    pub separation_x: f64,
    /// Separation slits shared between touching coil-edge pieces (cut first).
    pub coil_edge_seps: Vec<f64>,
    /// The sheet's height when it is cut from a remnant (else the coil width).
    pub coil_height: Option<f64>,
    /// Its place in the job, from 0 (the cleanup's notes name sheet `index + 1`).
    pub index: usize,
    /// The machine stock it is cut from (`engine::machines`): mode, width across and a
    /// fixed or coil-line sheet's own length.
    pub stock_mode: Option<String>,
    pub stock_width: Option<f64>,
    pub stock_length: Option<f64>,
}

impl Sheet {
    /// A nested sheet as the post cuts it.
    pub fn of(sh: &NestSheet, index: usize) -> Self {
        Self {
            pieces: sh.placements.iter().map(|p| p.blank.clone()).collect(),
            separation_x: sh.separation_x,
            coil_edge_seps: sh.coil_edge_seps.clone(),
            coil_height: sh.coil_height,
            index,
            stock_mode: sh.stock_mode.clone(),
            stock_width: sh.stock_width,
            stock_length: sh.stock_length,
        }
    }

    /// The sheet the post cuts after the duplicate-cut cleanup, and the cleanup's notes.
    pub fn cleaned(&self, std: &Standards, dec: usize) -> (Sheet, Vec<String>) {
        let (pieces, seps, report) = clean_sheet(&self.pieces, &self.coil_edge_seps, self.separation_x, self.index + 1, std, dec);
        (Sheet { pieces, coil_edge_seps: seps, ..self.clone() }, report_lines(&report))
    }
}

/// The table's post: machine numbers from the standards' `cam` block.
#[derive(Clone, Debug)]
pub struct TablePost {
    pub std: Standards,
    pub dec: usize,
    pub park: (f64, f64),
    pub coil: f64,
    pub feed: f64,
    pub outer_dir: String,
    pub hole_dir: String,
}

/// `v` at `dec` decimals; a negative zero is written as zero.
pub fn fmt_num(v: f64, dec: usize) -> String {
    let s = format!("{v:.dec$}");
    if s.strip_prefix('-').is_some_and(|r| r.chars().all(|c| c == '0' || c == '.')) { s[1..].to_string() } else { s }
}

impl TablePost {
    /// The post for a sheet of `gauge` / `material`; the feed is the material's own for
    /// that gauge, else `cam.feeds_by_gauge`, else `cam.default_feed`.
    pub fn new(std: &Standards, feed: Option<f64>, gauge: Option<&str>, material: Option<&str>) -> Result<Self, String> {
        let cam = std.cam();
        let mut where_ = "the job's feed".to_string();
        let mut f = feed;
        if f.is_none() {
            if let Some(m) = material.filter(|m| *m != "galvanized") {
                f = std
                    .block("materials")
                    .get(m)
                    .and_then(|v| v.get("gauges"))
                    .and_then(|g| g.get(gauge.unwrap_or("")))
                    .and_then(|g| g.get("feed"))
                    .and_then(as_f64);
                where_ = format!("materials.{m}.gauges.{}.feed", gauge.unwrap_or(""));
            }
            if f.is_none() {
                f = gauge.and_then(|g| cam.get("feeds_by_gauge").and_then(|t| t.get(g))).and_then(as_f64);
                where_ = format!("cam.feeds_by_gauge.{}", gauge.unwrap_or(""));
            }
            if f.is_none() {
                f = Some(num(cam, "default_feed", 225.0));
                where_ = "cam.default_feed".into();
            }
        }
        let feed = f.unwrap_or(225.0);
        if !feed.is_finite() || feed <= 0.0 {
            return Err(format!("{where_}: {} is not a feed rate - it must be more than 0 inches a minute, like 180", fmt_g(feed)));
        }
        Ok(Self {
            std: std.clone(),
            dec: num(cam, "coordinate_decimals", 3.0) as usize,
            park: (num(cam, "park_x", 120.0), num(cam, "park_y", 0.0)),
            coil: num(cam, "coil_width", 60.0),
            feed,
            outer_dir: text(cam, "outer_direction", "cw").to_string(),
            hole_dir: text(cam, "hole_direction", "ccw").to_string(),
        })
    }

    fn xy(&self, p: Pt) -> String {
        format!("X{}Y{}", fmt_num(p.x, self.dec), fmt_num(p.y, self.dec))
    }

    /// One torch cycle (M03 .. M05) for a contour wound `dir` ("cw" / "ccw" / "" as is).
    fn cut_path(&self, lines: &mut Vec<String>, path: &Path, dir: &str) {
        let ents = oriented_entities(path, dir);
        if let [Entity::Arc(a)] = ents.as_slice()
            && (a.sweep_deg() - 360.0).abs() < 1e-6
        {
            let s = a.start();
            lines.push(format!("G00{}", self.xy(s)));
            lines.push("M03".into());
            lines.push(format!("G03I{}J{}", fmt_num(a.center.x - s.x, self.dec), fmt_num(a.center.y - s.y, self.dec)));
            lines.push("M05".into());
            return;
        }
        let Some(first) = ents.first() else { return };
        let start = first.endpoints().0;
        lines.push(format!("G00{}", self.xy(start)));
        lines.push("M03".into());
        let mut pos = start;
        for e in &ents {
            match e {
                Entity::Line(l) => {
                    lines.push(format!("G01{}", self.xy(l.b)));
                    pos = l.b;
                }
                Entity::Arc(a) => {
                    let p1 = a.end();
                    let code = if a.sweep_deg() > 0.0 { "G03" } else { "G02" };
                    lines.push(format!(
                        "{code}{}I{}J{}",
                        self.xy(p1),
                        fmt_num(a.center.x - pos.x, self.dec),
                        fmt_num(a.center.y - pos.y, self.dec)
                    ));
                    pos = p1;
                }
            }
        }
        lines.push("M05".into());
    }

    fn separation_cut(&self, lines: &mut Vec<String>, sx: f64, height: Option<f64>) {
        let top = height.unwrap_or(self.coil);
        lines.push(format!("G00X{}Y{}", fmt_num(sx, self.dec), fmt_num(0.0, self.dec)));
        lines.push("M03".into());
        lines.push(format!("G01X{}Y{}", fmt_num(sx, self.dec), fmt_num(top, self.dec)));
        lines.push("M05".into());
    }

    /// The sheet's program text (`\n` line ends), cut after the duplicate-cut cleanup
    /// (`engine::overkill`). A coil-edge piece is cut against the mill edges: only its
    /// holes, edge notches and corner reliefs.
    pub fn sheet_program(&self, sheet: &Sheet) -> Result<String, String> {
        self.sheet_program_noted(sheet).map(|(p, _)| p)
    }

    /// [`Self::sheet_program`] and the cleanup's notes ("CLEANUP REMOVED: ...").
    pub fn sheet_program_noted(&self, sheet: &Sheet) -> Result<(String, Vec<String>), String> {
        let (clean, notes) = sheet.cleaned(&self.std, self.dec);
        Ok((self.raw_program(&clean), notes))
    }

    fn raw_program(&self, sheet: &Sheet) -> String {
        let mut lines = vec!["G90".to_string(), "G70".to_string(), format!("F{}", fmt_g(self.feed))];
        for b in &sheet.pieces {
            if b.meta.get("coil_edge").and_then(|v| v.as_bool()) == Some(true) {
                // cut against the mill edges: its holes, then the edge notches and corner
                // reliefs in walk order, never the outline
                for h in &b.holes {
                    self.cut_path(&mut lines, h, &self.hole_dir);
                }
                for p in coil_edge_walk_paths(b) {
                    self.cut_path(&mut lines, &p, "");
                }
                continue;
            }
            for h in &b.holes {
                self.cut_path(&mut lines, h, &self.hole_dir);
            }
            self.cut_path(&mut lines, &b.outline, &self.outer_dir);
        }
        for &sx in &sheet.coil_edge_seps {
            self.separation_cut(&mut lines, sx, None);
        }
        self.separation_cut(&mut lines, sheet.separation_x, sheet.coil_height);
        lines.push(format!("G00X{}Y{}", fmt_num(self.park.0, self.dec), fmt_num(self.park.1, self.dec)));
        lines.push("M30".into());
        lines.join("\n") + "\n"
    }
}

/// Production numbering: `<job>-001.cnc`, `<job>-002.cnc` ...
pub fn filename(job: &str, index: usize) -> String {
    format!("{job}-{:03}.cnc", index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use almostcam_engine::geometry::{Arc, Line};

    #[test]
    fn the_dialect_holds() {
        let std = Standards::neutral();
        let post = TablePost::new(&std, None, Some("24"), None).unwrap();
        let sq = Path::polygon(&[Pt::new(1.0, 1.0), Pt::new(5.0, 1.0), Pt::new(5.0, 4.0), Pt::new(1.0, 4.0)]);
        let mut b = Blank::new("P", sq);
        b.bend_lines.push(Line::new(Pt::new(3.0, 1.0), Pt::new(3.0, 4.0)));
        let prog = post.sheet_program(&Sheet { pieces: vec![b], separation_x: 5.125, ..Default::default() }).unwrap();
        let lines: Vec<&str> = prog.lines().collect();
        assert_eq!(&lines[..3], &["G90", "G70", &format!("F{}", fmt_g(post.feed))]);
        assert_eq!(lines[3], "G00X1.000Y1.000", "pierce on a vertex, no lead-in");
        assert_eq!(lines[5], "G01X1.000Y4.000", "the outer contour runs clockwise");
        assert!(!prog.contains("G41") && !prog.contains("G42"), "no kerf compensation");
        assert_eq!(&lines[lines.len() - 6..], &["G00X5.125Y0.000", "M03", "G01X5.125Y60.000", "M05", "G00X120.000Y0.000", "M30"]);
        assert_eq!(prog.matches("M03").count(), 2, "the bend line is not cut");
    }

    #[test]
    fn a_hole_is_cut_first_and_counter_clockwise() {
        let std = Standards::neutral();
        let post = TablePost::new(&std, None, Some("24"), None).unwrap();
        let mut b = Blank::new("P", Path::rect(0.0, 0.0, 10.0, 10.0));
        b.holes.push(Path::polygon(&[Pt::new(2.0, 2.0), Pt::new(2.0, 4.0), Pt::new(4.0, 4.0), Pt::new(4.0, 2.0)]));
        let prog = post.sheet_program(&Sheet { pieces: vec![b], separation_x: 10.125, ..Default::default() }).unwrap();
        let lines: Vec<&str> = prog.lines().collect();
        assert_eq!(&lines[3..6], &["G00X2.000Y2.000", "M03", "G01X4.000Y2.000"], "the hole first, wound counter-clockwise");
        assert_eq!(lines[10], "G00X0.000Y0.000", "then the outline");
    }

    #[test]
    fn a_full_circle_is_one_block_and_arcs_take_incremental_centres() {
        let std = Standards::neutral();
        let post = TablePost::new(&std, Some(180.0), None, None).unwrap();
        let mut l = Vec::new();
        post.cut_path(&mut l, &Path::new(vec![Arc::new(Pt::new(10.0, 10.0), 2.0, 0.0, 360.0).into()], true), "ccw");
        assert_eq!(l, ["G00X12.000Y10.000", "M03", "G03I-2.000J0.000", "M05"]);
        assert_eq!(fmt_num(-0.0001, 3), "0.000");
        assert_eq!(filename("7", 0), "7-001.cnc");
    }
}
