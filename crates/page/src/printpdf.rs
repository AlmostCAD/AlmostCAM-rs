//! PRINT MAP and a program's PRINT: the classic hands the page to the browser's print window.
//! Here the same content is written as a PDF (a page per sheet of the nest map; the program's
//! title, summary and text) and handed to the system's own viewer to print from.

use crate::nest::NestView;
use almostcam_labels::pdf::assemble;
use almostcam_labels::report_pdf::{Anchor, Doc, GREY, HEAD, RULE};

const INK: (f64, f64, f64) = (0.11, 0.12, 0.13);
const RED: (f64, f64, f64) = (0.70, 0.10, 0.10);

/// The nest map: one landscape page per sheet with its heading (name, stock, numbers,
/// utilization) and its parts to scale, the separation cut and the sheet's sketch.
pub fn map_pdf(view: &NestView, job: &str) -> Vec<u8> {
    let mut doc = Doc::default();
    let mut first = true;
    for s in &view.sheets {
        if !first {
            doc.new_page();
        }
        first = false;
        let w = doc.w;
        doc.text(30.0, 34.0, &format!("{}  {}", job, s.label), 14.0, true, INK, Anchor::L);
        doc.text(w - 30.0, 34.0, &format!("{}% UTILIZATION", s.util), 12.0, true, INK, Anchor::R);
        doc.text(30.0, 50.0, &s.stock, 9.5, false, GREY, Anchor::L);
        doc.text(30.0, 63.0, &s.meta, 9.0, false, GREY, Anchor::L);
        let (x0, y0) = (30.0, 76.0);
        let avail_w = w - 60.0;
        let avail_h = doc.h - y0 - 36.0;
        let k = (avail_w / s.extent.max(1.0)).min(avail_h / s.width.max(1.0));
        doc.rect(x0, y0, s.extent * k, s.width * k, None, Some(RULE), 0.8);
        let at = |x: f64, y: f64| (x0 + x * k, y0 + y * k);
        for p in &s.parts {
            let n = p.pts.len();
            for i in 0..n {
                let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
                let (ax, ay) = at(a.0, a.1);
                let (bx, by) = at(b.0, b.1);
                doc.line(ax, ay, bx, by, INK, 0.6);
            }
            for h in &p.holes {
                let n = h.len();
                for i in 0..n {
                    let (a, b) = (h[i], h[(i + 1) % n]);
                    let (ax, ay) = at(a.0, a.1);
                    let (bx, by) = at(b.0, b.1);
                    doc.line(ax, ay, bx, by, INK, 0.4);
                }
            }
            let (cx, cy) = at((p.bbox[0] + p.bbox[2]) / 2.0, (p.bbox[1] + p.bbox[3]) / 2.0);
            doc.text(cx, cy + 3.0, &p.name, 6.5, false, HEAD, Anchor::C);
        }
        let (sx, sy0) = at(s.sep_x, 0.0);
        let (_, sy1) = at(s.sep_x, s.width);
        doc.line(sx, sy0, sx, sy1, RED, 0.8);
    }
    let objs = doc.objects(Some(&format!("{job} - nest map")));
    assemble(&objs)
}

/// A program on paper: its title, the summary and the text, as many pages as it takes.
pub fn program_pdf(name: &str, summary: &str, text: &str) -> Vec<u8> {
    text_pdf(&format!("G-CODE - {name}"), name, summary, text)
}

/// Text on paper: a title, a few lines under it and the text, as many pages as it takes.
pub fn text_pdf(title: &str, footer: &str, summary: &str, text: &str) -> Vec<u8> {
    let mut doc = Doc { w: 612.0, h: 792.0, pages: vec![Vec::new()] };
    doc.text(36.0, 40.0, title, 13.0, true, INK, Anchor::L);
    let mut y = 58.0;
    for l in summary.lines() {
        doc.text(36.0, y, l, 9.0, false, GREY, Anchor::L);
        y += 12.0;
    }
    y += 8.0;
    let bottom = doc.h - 44.0;
    for l in text.lines() {
        if y > bottom {
            doc.new_page();
            y = 40.0;
        }
        doc.text(36.0, y, l, 8.5, false, INK, Anchor::L);
        y += 10.5;
    }
    let objs = doc.objects(Some(footer));
    assemble(&objs)
}
