//! The nest picture a person checks a nest by: each sheet's pieces as outlines, their
//! bend lines dashed, their holes, each piece's name at its middle, the separation cut and
//! the two coil edges, one panel per sheet under the job's title. The engine and the
//! programs never need it; the command line writes it beside a job's programs as SVG.
//!
//! [`picture`] lists what is drawn, in the order it is drawn (the golden compares that);
//! [`Picture::to_svg`] draws it.

use crate::geometry::polyline_points;
use crate::nest::NestSheet;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The segments an arc is drawn with.
const ARC_SEGMENTS: usize = 64;

/// One thing drawn on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// An outline or a hole (solid), or a bend line (dashed).
    Line { pts: Vec<(f64, f64)>, dashed: bool },
    /// A piece's name at its middle.
    Text { text: String, at: (f64, f64) },
    /// The separation cut across the coil.
    CutX(f64),
    /// A coil edge.
    EdgeY(f64),
}

/// One sheet's panel.
#[derive(Clone, Debug)]
pub struct SheetPicture {
    pub title: String,
    pub marks: Vec<Mark>,
}

/// The whole picture: the job's title over a panel per sheet.
#[derive(Clone, Debug)]
pub struct Picture {
    pub title: Option<String>,
    pub sheets: Vec<SheetPicture>,
}

/// The picture of a nest on a coil `coil_width` wide.
pub fn picture(sheets: &[NestSheet], coil_width: f64, title: Option<&str>) -> Picture {
    let sheets = sheets
        .iter()
        .enumerate()
        .map(|(i, sh)| {
            let mut marks = Vec::new();
            for pl in &sh.placements {
                let b = &pl.blank;
                marks.push(Mark::Line { pts: polyline_points(&b.outline.entities, ARC_SEGMENTS).iter().map(|p| (p.x, p.y)).collect(), dashed: false });
                for bl in &b.bend_lines {
                    marks.push(Mark::Line { pts: vec![(bl.a.x, bl.a.y), (bl.b.x, bl.b.y)], dashed: true });
                }
                for h in &b.holes {
                    marks.push(Mark::Line { pts: polyline_points(&h.entities, ARC_SEGMENTS).iter().map(|p| (p.x, p.y)).collect(), dashed: false });
                }
                let (w, h) = b.size();
                marks.push(Mark::Text { text: b.name.clone(), at: (pl.x + w / 2.0, pl.y + h / 2.0) });
            }
            marks.push(Mark::CutX(sh.separation_x));
            marks.push(Mark::EdgeY(0.0));
            marks.push(Mark::EdgeY(coil_width));
            SheetPicture { title: format!("sheet {}", i + 1), marks }
        })
        .collect();
    Picture { title: title.map(str::to_string), sheets }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Picture {
    /// What is drawn, as the golden holds it.
    pub fn to_json(&self) -> Value {
        let sheets: Vec<Value> = self
            .sheets
            .iter()
            .map(|s| {
                let marks: Vec<Value> = s
                    .marks
                    .iter()
                    .map(|m| match m {
                        Mark::Line { pts, dashed } => json!({"line": pts.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>(), "dashed": dashed}),
                        Mark::Text { text, at } => json!({"text": text, "at": [at.0, at.1]}),
                        Mark::CutX(x) => json!({"cut_x": x}),
                        Mark::EdgeY(y) => json!({"edge_y": y}),
                    })
                    .collect();
                json!({"title": s.title, "marks": marks})
            })
            .collect();
        json!({"title": self.title, "sheets": sheets})
    }

    /// The picture as an SVG file: a panel per sheet, 1400 px wide and at most 440 px
    /// tall, y up as on the table, every sheet on its own scale.
    pub fn to_svg(&self) -> String {
        const W: f64 = 1400.0;
        const PAD: f64 = 24.0;
        const HEAD: f64 = 28.0;
        const MAX_H: f64 = 440.0;
        let top = if self.title.is_some() { 40.0 } else { 8.0 };
        let mut panels = String::new();
        let mut y0 = top;
        for s in &self.sheets {
            // the sheet's extent: every point, the cut and the coil edges
            let (mut x_lo, mut x_hi, mut y_lo, mut y_hi) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            let mut take = |x: f64, y: f64| {
                x_lo = x_lo.min(x);
                x_hi = x_hi.max(x);
                y_lo = y_lo.min(y);
                y_hi = y_hi.max(y);
            };
            for m in &s.marks {
                match m {
                    Mark::Line { pts, .. } => pts.iter().for_each(|p| take(p.0, p.1)),
                    Mark::Text { at, .. } => take(at.0, at.1),
                    Mark::CutX(x) => take(*x, 0.0),
                    Mark::EdgeY(y) => take(0.0, *y),
                }
            }
            let (dx, dy) = ((x_hi - x_lo).max(1.0), (y_hi - y_lo).max(1.0));
            // the sheet fills the width, its panel no taller than MAX_H (a short sheet
            // across a wide coil is drawn smaller)
            let k = ((W - 2.0 * PAD) / dx).min(MAX_H / dy);
            let h = dy * k;
            let px = |x: f64| PAD + (x - x_lo) * k;
            let py = |y: f64| y0 + HEAD + (y_hi - y) * k;
            let _ = writeln!(panels, "<text x=\"{:.1}\" y=\"{:.1}\" class=\"sheet\">{}</text>", W / 2.0, y0 + 18.0, esc(&s.title));
            for m in &s.marks {
                match m {
                    Mark::Line { pts, dashed } => {
                        let p: Vec<String> = pts.iter().map(|q| format!("{:.2},{:.2}", px(q.0), py(q.1))).collect();
                        let _ = writeln!(panels, "<polyline points=\"{}\" class=\"{}\"/>", p.join(" "), if *dashed { "bend" } else { "cut" });
                    }
                    Mark::Text { text, at } => {
                        let _ = writeln!(panels, "<text x=\"{:.2}\" y=\"{:.2}\" class=\"name\">{}</text>", px(at.0), py(at.1), esc(text));
                    }
                    Mark::CutX(x) => {
                        let _ = writeln!(panels, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" class=\"sep\"/>", px(*x), py(y_hi), px(*x), py(y_lo));
                    }
                    Mark::EdgeY(y) => {
                        let _ = writeln!(panels, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" class=\"edge\"/>", px(x_lo), py(*y), px(x_hi), py(*y));
                    }
                }
            }
            y0 += HEAD + h + PAD;
        }
        let mut out = String::new();
        let _ = writeln!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{W:.0}\" height=\"{y0:.0}\" viewBox=\"0 0 {W:.0} {y0:.0}\">");
        out.push_str(
            "<style>\nsvg{background:#fff}\n.cut{fill:none;stroke:#1f4e8c;stroke-width:1}\n.bend{fill:none;stroke:#888;stroke-width:0.7;stroke-dasharray:6 4}\n.sep{stroke:#c00;stroke-width:1}\n.edge{stroke:#000;stroke-width:0.6}\ntext{font-family:sans-serif;fill:#222}\n.name{font-size:9px;text-anchor:middle;dominant-baseline:middle}\n.sheet{font-size:12px;text-anchor:middle}\n.title{font-size:15px;text-anchor:middle}\n</style>\n",
        );
        if let Some(t) = &self.title {
            let _ = writeln!(out, "<text x=\"{:.1}\" y=\"26\" class=\"title\">{}</text>", W / 2.0, esc(t));
        }
        out.push_str(&panels);
        out.push_str("</svg>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_svg_draws_every_mark_and_escapes_the_words() {
        let p = Picture {
            title: Some("job A&B".into()),
            sheets: vec![SheetPicture {
                title: "sheet 1".into(),
                marks: vec![
                    Mark::Line { pts: vec![(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 0.0)], dashed: false },
                    Mark::Line { pts: vec![(5.0, 0.0), (5.0, 5.0)], dashed: true },
                    Mark::Text { text: "P1 <1>".into(), at: (5.0, 2.5) },
                    Mark::CutX(12.0),
                    Mark::EdgeY(0.0),
                    Mark::EdgeY(48.0),
                ],
            }],
        };
        let svg = p.to_svg();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.ends_with("</svg>\n"));
        assert_eq!(svg.matches("<polyline").count(), 2);
        assert_eq!(svg.matches("class=\"bend\"").count(), 1);
        assert_eq!(svg.matches("class=\"sep\"").count(), 1);
        assert_eq!(svg.matches("class=\"edge\"").count(), 2);
        assert!(svg.contains(">job A&amp;B</text>") && svg.contains(">P1 &lt;1&gt;</text>"));
        // y runs up: the coil's far edge is drawn above its near edge
        let ys: Vec<f64> = svg.lines().filter(|l| l.contains("class=\"edge\"")).map(|l| l.split("y1=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap()).collect();
        assert!(ys[1] < ys[0]);
    }
}
