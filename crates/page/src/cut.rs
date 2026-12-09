//! The Cut Programs tab's data: a program per nested sheet, the way the classic page reads
//! the engine's job geometry (`index.html` `renderVals`: `programs`, `progStock`, `progSum`,
//! `progWhy`, `cutNote`). The program text is the engine's own (`job_geometry`'s
//! `programs`, the same text GENERATE JOB writes); the page adds only the words around it.

use crate::takeoff::Takeoff;
use crate::units::frac;
use almostcam_engine::Standards;
use almostcam_engine::job::Job;
use serde_json::Value;

/// One program in the list: its file name, its text and the two lines the list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramRow {
    pub name: String,
    pub gcode: String,
    /// `<n> parts - <separation cut> - <n>% util`.
    pub meta: String,
    /// `<gauge> ga <material> - F<feed> - <n> pierces - ~<t> min`.
    pub stock: String,
    /// The line under the program's head (the classic `progSum`).
    pub sum: String,
}

/// What the Cut Programs tab shows for the job as it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutView {
    pub programs: Vec<ProgramRow>,
    /// The job has no items.
    pub empty_job: bool,
    /// Every piece goes to the coil line: no table program.
    pub all_line: bool,
    /// The engine refused the current job: these programs are from the last good run.
    pub stale: bool,
    /// The note in the list when there is no program (the classic `cutNote`).
    pub note: String,
}

impl CutView {
    /// Why COPY, SAVE .CNC and PRINT are off for program `i`, empty when they are on
    /// (the classic `progWhy`).
    pub fn why_off(&self, i: usize) -> String {
        if self.empty_job {
            "The job has no items.".into()
        } else if self.programs.is_empty() && !self.all_line {
            "The engine has not answered for this job yet - nothing here is a cut program to copy, save or print.".into()
        } else if self.stale {
            "The engine refused the current job - this program is from the last good run, so it is not offered to copy, save or print.".into()
        } else if self.all_line {
            "No table program \u{2014} every piece of this job is sheared on the coil line (see the coil-line list at GENERATE).".into()
        } else if self.programs.get(i).is_none_or(|p| p.gcode.is_empty()) {
            "No program for this sheet.".into()
        } else {
            String::new()
        }
    }

    /// The text of the program shown (an empty line's reason when there is none).
    pub fn text(&self, i: usize) -> String {
        match self.programs.get(i) {
            Some(p) => p.gcode.clone(),
            None if self.all_line => {
                "No table program \u{2014} everything goes to the coil line.".into()
            }
            None if !self.note.is_empty() => "No cut program yet.".into(),
            None => String::new(),
        }
    }
}

pub(crate) fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub(crate) fn opt_pos(v: Option<&Value>) -> Option<f64> {
    v.map(num).filter(|x| *x > 0.0)
}

pub(crate) fn pts_of(v: &Value) -> Vec<(f64, f64)> {
    v.as_array()
        .map(|a| a.iter().map(|p| (num(&p[0]), num(&p[1]))).collect())
        .unwrap_or_default()
}

/// A closed outline's shoelace area and its perimeter.
pub(crate) fn area_and_len(p: &[(f64, f64)]) -> (f64, f64) {
    let (mut a2, mut len) = (0.0, 0.0);
    for q in 0..p.len() {
        let (u, v) = (p[q], p[(q + 1) % p.len()]);
        a2 += u.0 * v.1 - v.0 * u.1;
        len += (v.0 - u.0).hypot(v.1 - u.1);
    }
    (a2.abs() / 2.0, len)
}

/// The feed the active standards give a stock, read the way the post reads it: another
/// material's own table, then the table by gauge, then `cam.default_feed` (the classic `feedFor`).
pub(crate) fn feed_for(std: &Standards, gauge: &str, material: &str) -> Option<f64> {
    let mut f = None;
    if !material.is_empty() && material != "galvanized" {
        f = std
            .block("materials")
            .get(material)
            .and_then(|m| m.get("gauges"))
            .and_then(|g| g.get(gauge))
            .and_then(|g| g.get("feed"))
            .map(num);
    }
    if f.is_none() {
        f = std
            .cam()
            .get("feeds_by_gauge")
            .and_then(|t| t.get(gauge))
            .map(num);
    }
    if f.is_none() {
        f = std.cam().get("default_feed").map(num);
    }
    f.filter(|x| *x > 0.0)
}

/// The coil's usable span across: the machine's stock when it names a width, else the
/// coil, less the mill-edge hold-off each side (the classic `nestCoil`: lo, hi, width, separation gap).
pub(crate) fn coil_of(std: &Standards, geo: &Value) -> Option<(f64, f64, f64, f64)> {
    let cam = std.cam();
    let n = |k: &str| {
        cam.get(k)
            .filter(|v| !v.is_null() && v.as_str() != Some(""))
            .map(num)
    };
    let sw = opt_pos(geo.get("coil_width"));
    let w = sw.or(n("coil_width").filter(|x| *x > 0.0))?;
    let side = n("sheet_margin").unwrap_or(0.0);
    let edge = n("coil_edge_margin").unwrap_or(side);
    let sep = n("separation_gap").unwrap_or(side);
    if let Some(mn) = geo.get("machine").and_then(|m| m.get("stock_nums"))
        && let Some(mw) = opt_pos(mn.get("width"))
    {
        let mside = mn
            .get("margin")
            .filter(|v| !v.is_null())
            .map(num)
            .unwrap_or(side);
        let medge = mn
            .get("edge_margin")
            .filter(|v| !v.is_null())
            .map(num)
            .unwrap_or(mside);
        return Some((medge, mw - medge, mw, sep));
    }
    Some((edge, w - edge, w, sep))
}

pub(crate) fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn mins(x: f64) -> String {
    format!("{x:.1}")
}

/// The Cut Programs of a job's geometry (`job_geometry`'s answer), as the classic page
/// builds them.
pub fn view_of(geo: &Value, std: &Standards) -> CutView {
    let sheets = geo["sheets"].as_array().cloned().unwrap_or_default();
    let progs = geo["programs"].as_array().cloned().unwrap_or_default();
    let all_line = sheets.is_empty() && geo["coil_line"]["sheets"].as_f64().unwrap_or(0.0) > 0.0;
    let coil = coil_of(std, geo);
    let machine = geo["machine"]["label"].as_str().unwrap_or("").to_string();
    let mut programs = Vec::new();
    for (i, p) in progs.iter().enumerate() {
        let name = p["name"].as_str().unwrap_or("").to_string();
        let gcode = p["gcode"].as_str().unwrap_or("").to_string();
        let sh = sheets.get(i);
        let parts: Vec<Vec<(f64, f64)>> = sh
            .and_then(|s| s["placements"].as_array())
            .map(|a| a.iter().map(|pl| pts_of(&pl["pts"])).collect())
            .unwrap_or_default();
        let boxes: Vec<[f64; 4]> = sh
            .and_then(|s| s["placements"].as_array())
            .map(|a| {
                a.iter()
                    .map(|pl| {
                        let b = &pl["bbox"];
                        [num(&b[0]), num(&b[1]), num(&b[2]), num(&b[3])]
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (mut meta, mut stock, mut sum) = (String::new(), String::new(), String::new());
        if let (Some(sh), Some((lo, hi, cw, sepgap))) = (sh, coil) {
            let side = std.cam().get("sheet_margin").map(num).unwrap_or(0.0);
            // the trailing slit sits on the last piece when that piece spans the coil
            // (cut against the mill edges), a separation gap past it otherwise
            let max_x = boxes.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
            let max_x = if boxes.is_empty() { side } else { max_x };
            let last = boxes.iter().fold(None::<&[f64; 4]>, |m, b| match m {
                Some(m) if b[2] <= m[2] => Some(m),
                _ => Some(b),
            });
            let sep_lead = if last.is_some_and(|b| b[3] - b[1] >= cw - 0.3) {
                0.0
            } else {
                sepgap
            };
            let sep_x = num(&sh["separation_x"]).max(max_x + sep_lead);
            let g = sh["gauge"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| num(&sh["gauge"]).to_string());
            let mat_key = sh["material"].as_str().unwrap_or("").to_string();
            let mat = mat_key.replace('_', " ").to_uppercase();
            let (feed, from_engine) = match opt_pos(sh.get("feed")) {
                Some(f) => (f, true),
                None => (feed_for(std, &g, &mat_key).unwrap_or(0.0), false),
            };
            let (mut area, mut total) = (0.0, 0.0);
            for pt in &parts {
                let (a, l) = area_and_len(pt);
                area += a;
                total += l;
            }
            // the separation cut: one more pierce, the coil's usable height
            let pierces = parts.len() + 1;
            total += hi - lo;
            let time_min = (feed > 0.0).then(|| total / feed + pierces as f64 * 1.5 / 60.0);
            let stock_l = opt_pos(sh.get("stock_length")).unwrap_or(0.0);
            let rem_l = sh
                .get("remnant")
                .and_then(|r| r.get("len"))
                .map(num)
                .unwrap_or(0.0);
            let used_l = if rem_l != 0.0 {
                rem_l
            } else if stock_l != 0.0 {
                stock_l
            } else {
                sep_x
            };
            let sh_w = opt_pos(sh.get("coil_height"))
                .or(opt_pos(sh.get("stock_width")))
                .unwrap_or(cw);
            let util = if used_l > 0.5 {
                js_round(100.0 * area / (sh_w * used_l))
            } else {
                0.0
            };
            meta = format!(
                "{} parts \u{b7} {} \u{b7} {util}% util",
                parts.len(),
                frac(sep_x)
            );
            let plural = if pierces == 1 { "" } else { "s" };
            let mat_part = if mat.is_empty() {
                String::new()
            } else {
                format!(" {mat}")
            };
            let feed_part = if feed > 0.0 {
                format!(
                    " \u{b7} F{}{}",
                    js_round(feed),
                    if from_engine { "" } else { " (estimate)" }
                )
            } else {
                String::new()
            };
            let time_part = time_min
                .map(|t| format!(" \u{b7} ~{} min", mins(t)))
                .unwrap_or_default();
            stock =
                format!("{g} ga{mat_part}{feed_part} \u{b7} {pierces} pierce{plural}{time_part}");
            let feed_sum = if feed > 0.0 {
                format!(
                    "feed {} in/min{}",
                    js_round(feed),
                    if from_engine { "" } else { " (estimate)" }
                )
            } else {
                "no feed set for this gauge".into()
            };
            let torch = time_min
                .map(|t| format!("~{} min of torch time", mins(t)))
                .unwrap_or_default();
            sum = [
                format!("{g} ga{mat_part}"),
                feed_sum,
                format!("{pierces} pierce{plural}"),
                torch,
                machine.clone(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        } else if let Some(sh) = sh {
            meta = format!(
                "{} parts \u{b7} {} \u{b7} {}% util",
                parts.len(),
                frac(num(&sh["separation_x"])),
                num(&sh["utilisation"]).round()
            );
        }
        programs.push(ProgramRow {
            name,
            gcode,
            meta,
            stock,
            sum,
        });
    }
    CutView {
        programs,
        empty_job: false,
        all_line,
        stale: false,
        note: String::new(),
    }
}

/// The note the list shows when there is no program (the classic `cutNote`).
pub fn note_for(v: &CutView, coil_line: &str, server_err: &str) -> String {
    if !v.programs.is_empty() {
        String::new()
    } else if !server_err.is_empty() {
        format!("The engine did not make a cut program: {server_err}")
    } else if v.empty_job {
        String::new()
    } else if v.all_line {
        format!(
            "Everything in this job goes to the coil line \u{2014} no table programs. {coil_line}."
        )
    } else {
        "Waiting for the engine to make the cut programs ...".into()
    }
}

/// The coil line's list, from the geometry (the classic `coilLineText`), without its
/// trailing separator.
pub fn coil_line_text(geo: &Value) -> String {
    let c = &geo["coil_line"];
    let Some(n) = c["sheets"].as_f64().filter(|n| *n != 0.0) else {
        return String::new();
    };
    let mut cuts = Vec::new();
    for b in c["batches"].as_array().into_iter().flatten() {
        for cut in b["cuts"].as_array().into_iter().flatten() {
            let q = &cut["qty"];
            let qty = q
                .as_i64()
                .map(|i| i.to_string())
                .unwrap_or_else(|| q.to_string());
            cuts.push(format!(
                "{} \u{d7} {qty} ({} ga {})",
                cut["text"].as_str().unwrap_or(""),
                b["gauge"].as_str().unwrap_or(""),
                b["material"].as_str().unwrap_or("").replace('_', " ")
            ));
        }
    }
    format!(
        "Coil line: {} {} to shear \u{2014} {}",
        n as i64,
        if n == 1.0 { "sheet" } else { "sheets" },
        cuts.join(", ")
    )
}

/// The Cut Programs for the job on the page: the engine's run, as the classic page asks it
/// (`skip_failed`, so an item it cannot cut is left out). `Err` is the engine's refusal.
pub fn compute(t: &Takeoff, std: &Standards) -> Result<CutView, String> {
    let p = t.job_payload();
    if p["items"].as_array().is_none_or(Vec::is_empty) {
        return Ok(CutView {
            empty_job: t.items.is_empty(),
            ..CutView::default()
        });
    }
    let job = Job::from_value(&Value::Object(p)).map_err(|e| e.message)?;
    let geo =
        almostcam_labels::job_geometry::job_geometry(&job, std, true).map_err(|e| e.message)?;
    let mut v = view_of(&geo, std);
    v.note = note_for(&v, &coil_line_text(&geo), "");
    Ok(v)
}
