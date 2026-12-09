//! The Nest tab's data: the engine's nested sheets read the way the classic page reads them
//! (`index.html` `renderVals`: `sheetCalc`, `insStats`, `orderRows`, `nestCoilText`, the
//! navigator's chips). The sheets, the parts on them and the program names are the engine's
//! own (`job_geometry`); the page adds the numbers it shows: the cut path, the pierces, the
//! time, the utilization, and the order the parts are cut in.

use crate::cut::{area_and_len, coil_of, feed_for, js_round, num, opt_pos, pts_of};
use crate::takeoff::Takeoff;
use crate::units::frac;
use almostcam_engine::Standards;
use almostcam_engine::job::Job;
use serde_json::Value;

/// One nested part, in sheet inches.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub pid: String,
    /// The name the page shows (the classic `pname`): the engine's, with `L-PIECE` as `L`.
    pub name: String,
    /// The item the part belongs to.
    pub item: String,
    pub pts: Vec<(f64, f64)>,
    pub holes: Vec<Vec<(f64, f64)>>,
    pub bends: Vec<[f64; 4]>,
    /// x0, y0, x1, y1.
    pub bbox: [f64; 4],
    pub filler: bool,
    /// The name the engine gives the part in its sentences (its refusals name parts by it).
    pub engine_name: String,
    /// The turn (degrees, from the part as developed) and the mirror the engine put it in.
    pub rot: f64,
    pub flip: bool,
}

impl Part {
    pub fn w(&self) -> f64 {
        self.bbox[2] - self.bbox[0]
    }
    pub fn h(&self) -> f64 {
        self.bbox[3] - self.bbox[1]
    }
}

/// One sheet with everything the tab says of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub index: usize,
    /// "SHEET 1 - 1001-001.CNC", with "- STALE" while the engine refuses the job.
    pub label: String,
    /// "24 ga GALVANIZED - feed 120 in/min".
    pub stock: String,
    /// "96 of coil - 6 parts - 7 pierces - ~1.2 min".
    pub meta: String,
    pub util: i64,
    pub util_title: String,
    pub parts: Vec<Part>,
    /// The separation cut's x, and whether the sheet has one.
    pub sep_x: f64,
    pub shear: bool,
    /// The sheet's own length when it is a fixed sheet, a coil-line sheet or a remnant.
    pub stock_len: f64,
    pub remnant: Option<(f64, f64)>,
    /// The width the sheet is cut across (the coil, the sheet or the remnant).
    pub width: f64,
    /// The sheet as drawn: its length in inches.
    pub extent: f64,
    pub leads: Vec<Vec<(f64, f64)>>,
    pub feed: f64,
    /// The cut path: its length, its pierces and the minutes it takes (None with no feed).
    pub cut_len: f64,
    pub pierces: usize,
    pub time_min: Option<f64>,
    /// The sheet's line up to " - n parts", for the meta line made again with sketch lines.
    pub meta_head: String,
    /// The right-most edge of a part (the left margin on an empty sheet) and the gap the
    /// separation cut keeps past it (none past a part that spans the coil).
    pub max_x: f64,
    pub sep_lead: f64,
    /// The gauge and the material the sheet is cut from (the material as the engine keys it).
    pub gauge: String,
    pub material: String,
    /// The sketch lines, rectangles and circles drawn on this sheet (they are cut with it).
    pub cad: Vec<crate::nestdraw::Cad>,
}

/// The coil's numbers the sheet is drawn against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coil {
    pub w: f64,
    pub lo: f64,
    pub hi: f64,
    pub side: f64,
    /// The part gap and the table's end (the classic `nestCoil`: gap, cap).
    pub gap: f64,
    pub cap: f64,
    /// The separation cut's gap past the last part (the classic `nestCoil` `sep`).
    pub sep: f64,
    /// The torch kerf the sheet can draw (the post cuts nominal); 0 when none is set.
    pub kerf: f64,
}

/// What the Nest tab shows for the job as it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NestView {
    pub sheets: Vec<Sheet>,
    pub coil: Option<Coil>,
    /// "96" COIL", "48" x 96" SHEET" (the classic `nestCoilText`).
    pub coil_text: String,
    pub empty_job: bool,
    /// Every piece goes to the coil line: no sheet is nested.
    pub all_line: bool,
    /// The coil line's list ("Coil line: 2 sheets to shear ...").
    pub coil_line: String,
    /// The engine refused the current job: these sheets are from the last good run.
    pub stale: bool,
    /// What the separation cut is on this machine: "coil" (the coil's), "shear" (a sheet
    /// sheared off when enough is left) or "none" (a fixed sheet with no cut to drag).
    pub sep_kind: &'static str,
    /// The machine the job is cut on, in its own words (empty when the engine names none).
    pub machine_label: String,
}

/// A utilization's colour class: below 50 is bad, below 70 is fair.
pub fn util_class(u: i64) -> &'static str {
    if u < 50 {
        "low"
    } else if u < 70 {
        "fair"
    } else {
        "good"
    }
}

/// The job's sheet-chip average ("avg 62%").
pub fn avg_util(sheets: &[Sheet]) -> i64 {
    if sheets.is_empty() {
        return 0;
    }
    js_round(sheets.iter().map(|s| s.util as f64).sum::<f64>() / sheets.len() as f64) as i64
}

/// The parts' order on a sheet: the order kept, then the parts it does not name.
pub fn order_for(parts: &[Part], kept: &[String]) -> Vec<String> {
    let pids: Vec<&str> = parts.iter().map(|p| p.pid.as_str()).collect();
    let mut out: Vec<String> = kept
        .iter()
        .filter(|k| pids.contains(&k.as_str()))
        .cloned()
        .collect();
    for p in &pids {
        if !out.iter().any(|o| o == p) {
            out.push((*p).to_string());
        }
    }
    out
}

/// Cut part `idx` earlier (-1) or later (1): the list with two parts swapped.
pub fn move_order(order: &[String], idx: usize, dir: i32) -> Vec<String> {
    let j = idx as i64 + i64::from(dir);
    let mut o = order.to_vec();
    if j >= 0 && (j as usize) < o.len() && idx < o.len() {
        o.swap(idx, j as usize);
    }
    o
}

/// One stretch of the torch's travel on a sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub len: f64,
    /// The torch pierces here: the first stretch of an outline, and the separation cut.
    pub pierce: bool,
}

/// A sheet's cut path (the classic `buildCutPath`): every part's outline in the order given,
/// one pierce each, then the separation cut across the coil at `sep_x` (one more).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutPath {
    pub segs: Vec<Seg>,
    pub total: f64,
    pub pierces: usize,
}

pub fn cut_segs(parts: &[Part], order: &[String], sep_x: f64, coil: &Coil) -> CutPath {
    let mut out = CutPath::default();
    for pid in order {
        let Some(p) = parts.iter().find(|p| &p.pid == pid) else {
            continue;
        };
        out.pierces += 1;
        for (i, &a) in p.pts.iter().enumerate() {
            let b = p.pts[(i + 1) % p.pts.len()];
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            out.segs.push(Seg {
                a,
                b,
                len,
                pierce: i == 0,
            });
            out.total += len;
        }
    }
    out.pierces += 1;
    let len = coil.hi - coil.lo;
    out.segs.push(Seg {
        a: (sep_x, coil.lo),
        b: (sep_x, coil.hi),
        len,
        pierce: true,
    });
    out.total += len;
    out
}

/// The stats of a sheet's cut path: its length and its pierces.
pub fn cut_path(parts: &[Part], order: &[String], coil: &Coil) -> (f64, usize) {
    let c = cut_segs(parts, order, 0.0, coil);
    (c.total, c.pierces)
}

/// Where the torch is `dist` inches along the path, and the line it has drawn so far, as
/// polylines (one for each pierce). The torch is `None` past the start of nothing.
pub type Polylines = Vec<Vec<(f64, f64)>>;

pub fn torch_at(path: &CutPath, dist: f64) -> (Polylines, Option<(f64, f64)>) {
    let mut lines: Polylines = Vec::new();
    let dist = dist.min(path.total);
    let mut acc = 0.0;
    for sg in &path.segs {
        if sg.pierce || lines.is_empty() {
            lines.push(vec![sg.a]);
        }
        if acc + sg.len >= dist {
            let f = (dist - acc) / if sg.len == 0.0 { 1.0 } else { sg.len };
            let t = (
                sg.a.0 + (sg.b.0 - sg.a.0) * f,
                sg.a.1 + (sg.b.1 - sg.a.1) * f,
            );
            if let Some(l) = lines.last_mut() {
                l.push(t);
            }
            return (lines, Some(t));
        }
        if let Some(l) = lines.last_mut() {
            l.push(sg.b);
        }
        acc += sg.len;
    }
    (lines, None)
}

/// The numbers the inspector's STATS grid prints: (name, value, flagged).
pub fn stats(s: &Sheet) -> Vec<(&'static str, String, bool)> {
    let scrap = (100 - s.util).max(0);
    vec![
        ("UTILIZATION", format!("{}%", s.util), false),
        ("SCRAP", format!("{scrap}%"), scrap > 50),
        ("PARTS", s.parts.len().to_string(), false),
        ("PIERCES", s.pierces.to_string(), false),
        ("CUT LENGTH", format!("{}\"", js_round(s.cut_len)), false),
        (
            "EST TIME",
            s.time_min
                .map_or_else(|| "\u{2014}".into(), |t| format!("{t:.1} min")),
            false,
        ),
    ]
}

/// "24 ga GALVANIZED - feed 120 in/min (estimate)" (the classic sheet card's stock line).
fn stock_line(rem: Option<(f64, f64)>, g: &str, mat: &str, feed: f64, from_engine: bool) -> String {
    let mut s = String::new();
    if let Some((w, l)) = rem {
        s += &format!("REMNANT {} \u{d7} {} \u{b7} ", frac(w), frac(l));
    }
    s += &format!("{g} ga");
    if !mat.is_empty() {
        s += &format!(" {mat}");
    }
    s += " \u{b7} ";
    if feed > 0.0 {
        s += &format!(
            "feed {} in/min{}",
            js_round(feed),
            if from_engine { "" } else { " (estimate)" }
        );
    } else {
        s += "no feed set for this gauge";
    }
    s
}

/// The coil's description in the header (the classic `stockDesc`).
fn coil_text(geo: &Value, w: f64) -> String {
    let m = &geo["machine"];
    let stocks = m["stocks"].as_array().cloned().unwrap_or_default();
    let sid = if m["stock"].is_null() || m["stock"].as_str() == Some("") {
        &m["default_stock"]
    } else {
        &m["stock"]
    };
    let picked = stocks
        .iter()
        .find(|s| s["id"] == *sid)
        .or_else(|| stocks.first());
    if let Some(st) = picked {
        let width = opt_pos(st.get("width")).unwrap_or(w);
        match st["mode"].as_str() {
            Some("sheet") if opt_pos(st.get("length")).is_some() => {
                return format!("{} \u{d7} {} SHEET", frac(width), frac(num(&st["length"])));
            }
            Some("coil_sheet") => return format!("{} COIL-LINE SHEETS", frac(width)),
            _ => {}
        }
    }
    format!("{} COIL", frac(w))
}

/// The turn the engine reports for a part: degrees, `true` for a quarter turn.
fn rot_deg(v: &Value) -> f64 {
    match v {
        Value::Bool(true) => 90.0,
        other => num(other),
    }
}

/// The numbers a part is laid against (the classic `nestCoil`): the coil or sheet width, the
/// hold-off at its edges and at the start of the run, the part gap and the table's end. A job on
/// a machine nests with that machine's stock numbers, which the engine sends.
fn coil_numbers(std: &Standards, geo: &Value, lo: f64, hi: f64, w: f64, sep: f64) -> Coil {
    let cam = std.cam();
    let n = |k: &str| {
        cam.get(k)
            .filter(|v| !v.is_null() && v.as_str() != Some(""))
            .map(num)
    };
    let side = n("sheet_margin").unwrap_or(0.0);
    let gap = n("part_gap").unwrap_or(0.0);
    // the kerf is drawn only (the post cuts nominal): none until the standards say
    let kerf = n("kerf").filter(|k| *k > 0.0).unwrap_or(0.0);
    let cap = n("max_nest_x")
        .filter(|c| *c > 0.0)
        .unwrap_or(f64::INFINITY);
    let mn = geo
        .get("machine")
        .and_then(|m| m.get("stock_nums"))
        .filter(|m| opt_pos(m.get("width")).is_some());
    match mn {
        Some(mn) => {
            let given = |k: &str| mn.get(k).filter(|v| !v.is_null()).map(num);
            Coil {
                w,
                lo,
                hi,
                side: given("margin").unwrap_or(side),
                gap: given("part_gap").unwrap_or(gap),
                cap: opt_pos(mn.get("max_nest_x")).unwrap_or(cap),
                sep,
                kerf,
            }
        }
        None => Coil {
            w,
            lo,
            hi,
            side,
            gap,
            cap,
            sep,
            kerf,
        },
    }
}

/// The nest of a job's geometry (`job_geometry`'s answer).
pub fn view_of(geo: &Value, std: &Standards, job_number: &str, stale: bool) -> NestView {
    let sheets_j = geo["sheets"].as_array().cloned().unwrap_or_default();
    let progs = geo["programs"].as_array().cloned().unwrap_or_default();
    let all_line = sheets_j.is_empty() && geo["coil_line"]["sheets"].as_f64().unwrap_or(0.0) > 0.0;
    let Some((lo, hi, cw, sepgap)) = coil_of(std, geo) else {
        return NestView {
            stale,
            ..NestView::default()
        };
    };
    let coil = coil_numbers(std, geo, lo, hi, cw, sepgap);
    let mut sheets = Vec::new();
    for (i, sh) in sheets_j.iter().enumerate() {
        let parts: Vec<Part> = sh["placements"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|pl| {
                        let b = &pl["bbox"];
                        let pid = pl["pid"].as_str().unwrap_or("").to_string();
                        Part {
                            filler: pl["filler"].as_bool().unwrap_or(false)
                                || pid.starts_with("fl-"),
                            engine_name: pl["name"].as_str().unwrap_or("").to_string(),
                            rot: rot_deg(&pl["rot"]),
                            flip: num(&pl["flip"]) != 0.0 || pl["flip"].as_bool() == Some(true),
                            name: pl["name"].as_str().unwrap_or("").replace(" L-PIECE ", " L"),
                            item: pl["item"].as_str().unwrap_or("").to_string(),
                            pts: pts_of(&pl["pts"]),
                            holes: pl["holes"]
                                .as_array()
                                .map(|h| h.iter().map(pts_of).collect())
                                .unwrap_or_default(),
                            bends: pl["bends"]
                                .as_array()
                                .map(|bs| {
                                    bs.iter()
                                        .map(|b| [num(&b[0]), num(&b[1]), num(&b[2]), num(&b[3])])
                                        .collect()
                                })
                                .unwrap_or_default(),
                            bbox: [num(&b[0]), num(&b[1]), num(&b[2]), num(&b[3])],
                            pid,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let max_x = if parts.is_empty() {
            coil.side
        } else {
            parts
                .iter()
                .map(|p| p.bbox[2])
                .fold(f64::NEG_INFINITY, f64::max)
        };
        // the trailing slit sits on the last piece when it spans the coil, a separation
        // gap past it otherwise
        let last = parts.iter().fold(None::<&Part>, |m, p| match m {
            Some(m) if p.bbox[2] <= m.bbox[2] => Some(m),
            _ => Some(p),
        });
        let sep_lead = if last.is_some_and(|p| p.h() >= cw - 0.3) {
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
        let order: Vec<String> = parts.iter().map(|p| p.pid.clone()).collect();
        let (cut_len, pierces) = cut_path(&parts, &order, &coil);
        let time_min = (feed > 0.0).then(|| cut_len / feed + pierces as f64 * 1.5 / 60.0);
        // the parts' true area (the outline's, not the box's)
        let area: f64 = parts
            .iter()
            .map(|p| {
                if p.pts.len() > 2 {
                    area_and_len(&p.pts).0
                } else {
                    p.w() * p.h()
                }
            })
            .sum();
        let stock_len = opt_pos(sh.get("stock_length")).unwrap_or(0.0);
        let remnant = sh
            .get("remnant")
            .filter(|r| r.is_object())
            .map(|r| (num(&r["w"]), num(&r["len"])));
        let rem_l = remnant.map_or(0.0, |r| r.1);
        let used_l = if rem_l != 0.0 {
            rem_l
        } else if stock_len != 0.0 {
            stock_len
        } else {
            sep_x
        };
        let width = opt_pos(sh.get("coil_height"))
            .or(opt_pos(sh.get("stock_width")))
            .unwrap_or(cw);
        let util = if used_l > 0.5 {
            js_round(100.0 * area / (width * used_l)) as i64
        } else {
            0
        };
        let util_title = format!(
            "Utilization = the parts' area divided by {}",
            if rem_l != 0.0 {
                format!("the whole {} \u{d7} {} remnant", frac(width), frac(rem_l))
            } else if stock_len != 0.0 {
                format!("the whole {} \u{d7} {} sheet", frac(width), frac(stock_len))
            } else {
                format!(
                    "{} of coil \u{d7} the length to the separation cut",
                    frac(width)
                )
            }
        );
        let shear = sh["shear"].as_bool() != Some(false);
        let stock_mode = sh["stock_mode"].as_str().unwrap_or("");
        let mut meta = if stock_len != 0.0 {
            format!(
                "{}{}{}",
                frac(stock_len),
                if remnant.is_some() {
                    " remnant"
                } else if stock_mode == "coil_sheet" {
                    " coil-line sheet"
                } else {
                    " sheet"
                },
                if shear { "" } else { ", no shear cut" }
            )
        } else {
            format!(
                "{}{}",
                frac(sep_x),
                if remnant.is_some() {
                    " of remnant"
                } else {
                    " of coil"
                }
            )
        };
        let meta_head = meta.clone();
        meta += &format!(" \u{b7} {} parts \u{b7} {pierces} pierces", parts.len());
        if let Some(t) = time_min {
            meta += &format!(" \u{b7} ~{t:.1} min");
        }
        let pname = progs
            .get(i)
            .and_then(|p| p["name"].as_str())
            .map(str::to_uppercase)
            .unwrap_or_else(|| format!("{job_number}-{:03}.CNC", i + 1));
        let label = format!(
            "SHEET {} \u{2014} {pname}{}",
            i + 1,
            if stale { " \u{b7} STALE" } else { "" }
        );
        let leads = sh["leads"]
            .as_array()
            .map(|a| a.iter().map(pts_of).collect())
            .unwrap_or_default();
        sheets.push(Sheet {
            index: i,
            label,
            stock: stock_line(remnant, &g, &mat, feed, from_engine),
            meta,
            util,
            util_title,
            sep_x,
            shear,
            stock_len,
            remnant,
            width: cw,
            extent: (sep_x.max(stock_len) + 4.0)
                .max(30.0)
                .max(remnant.map_or(0.0, |r| r.1 + 1.0)),
            leads,
            feed,
            cut_len,
            pierces,
            time_min,
            meta_head,
            max_x,
            sep_lead,
            gauge: g,
            material: mat_key,
            cad: Vec::new(),
            parts,
        });
    }
    // a sheet is drawn across the coil's width, whatever stock it was cut from
    for s in &mut sheets {
        s.width = cw;
    }
    let m = &geo["machine"];
    let mode = m["stock_nums"]["mode"].as_str().unwrap_or("coil");
    let sep_kind = if !m.is_object() || mode == "coil" {
        "coil"
    } else if sheets_j.iter().any(|sh| sh["shear"].as_bool() == Some(true)) {
        "shear"
    } else {
        "none"
    };
    NestView {
        sep_kind,
        machine_label: m["label"].as_str().unwrap_or("").to_string(),
        sheets: if all_line { Vec::new() } else { sheets },
        coil: Some(coil),
        coil_text: coil_text(geo, cw),
        empty_job: false,
        all_line,
        coil_line: crate::cut::coil_line_text(geo),
        stale,
    }
}

/// The engine's refusal of the job as it stands: its sentence, and whether it is the engine
/// refusing a nest (a hand layout it cannot cut; the classic's `kind: "nest"`) as against the
/// job itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub message: String,
    pub nest: bool,
}

/// The nest of the job on the page: the engine's run as the classic page asks it
/// (`skip_failed`). `Err` is the engine's refusal.
pub fn compute(t: &Takeoff, std: &Standards) -> Result<NestView, String> {
    compute_ex(t, std).map_err(|r| r.message)
}

/// `compute`, the refusal saying what kind it is.
pub fn compute_ex(t: &Takeoff, std: &Standards) -> Result<NestView, Refusal> {
    let p = t.job_payload();
    if p["items"].as_array().is_none_or(Vec::is_empty) {
        return Ok(NestView {
            empty_job: t.items.is_empty(),
            ..NestView::default()
        });
    }
    let refused = |e: almostcam_engine::job::JobError| Refusal {
        nest: e.kind == almostcam_engine::job::ErrorKind::Nest,
        message: e.message,
    };
    let job = Job::from_value(&Value::Object(p)).map_err(refused)?;
    let geo = almostcam_labels::job_geometry::job_geometry(&job, std, true).map_err(refused)?;
    Ok(view_of(&geo, std, &t.job_number, false))
}

/// The machines a job can be cut on and the one the shop standards name (the classic's
/// `/api/options` `machines`: `list`, `default`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machines {
    pub list: Vec<Value>,
    pub default: String,
}

/// The machines of the standards in use (the shipped ones, then the standards' own).
pub fn machines_of(std: &Standards) -> Machines {
    Machines {
        list: almostcam_engine::machines::machine_list(std).unwrap_or_default(),
        default: std
            .cam()
            .get("machine")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

impl Machines {
    /// The machine a job on `id` is cut on: that one, else the shop's own (`machinePicked`).
    pub fn picked(&self, id: &str) -> Option<&Value> {
        let id = if id.is_empty() {
            self.default.as_str()
        } else {
            id
        };
        self.list.iter().find(|m| m["id"].as_str() == Some(id))
    }

    /// The MACHINE select's choices: (value, words) (the classic `machineOptList`).
    pub fn machine_opts(&self) -> Vec<(String, String)> {
        let def = self
            .list
            .iter()
            .find(|m| !self.default.is_empty() && m["id"].as_str() == Some(self.default.as_str()));
        let mut out = vec![(
            String::new(),
            match def {
                Some(m) => format!("Default \u{2014} {}", m["label"].as_str().unwrap_or("")),
                None => "Default \u{2014} the Shop Standards post".to_string(),
            },
        )];
        for m in &self.list {
            let verify = if m["verify"].as_bool() == Some(true) {
                " (verify)"
            } else {
                ""
            };
            out.push((
                m["id"].as_str().unwrap_or("").to_string(),
                format!("{}{verify}", m["label"].as_str().unwrap_or("")),
            ));
        }
        out
    }

    /// The stock select's choices for the machine picked; none without a machine (the classic
    /// `stockOptList`).
    pub fn stock_opts(&self, machine: &str) -> Vec<(String, String)> {
        let Some(m) = self.picked(machine) else {
            return Vec::new();
        };
        let stocks = m["stocks"].as_array().cloned().unwrap_or_default();
        let def = stocks
            .iter()
            .find(|s| !m["default_stock"].is_null() && s["id"] == m["default_stock"]);
        let mut out = vec![(
            String::new(),
            match def {
                Some(s) => format!("Default \u{2014} {}", s["label"].as_str().unwrap_or("")),
                None => "Default stock".to_string(),
            },
        )];
        for s in &stocks {
            out.push((
                s["id"].as_str().unwrap_or("").to_string(),
                s["label"].as_str().unwrap_or("").to_string(),
            ));
        }
        out
    }

    /// What the machine does differently from a plain nominal cut, and the note it carries (the
    /// classic `machineSummary` and its title); empty for no machine.
    pub fn tag(&self, machine: &str) -> (String, String) {
        let Some(m) = self.picked(machine) else {
            return (String::new(), String::new());
        };
        let mut bits = Vec::new();
        let word = |k: &str| {
            m[k].as_str()
                .filter(|v| !v.is_empty() && *v != "none")
                .map(str::to_uppercase)
        };
        if let Some(w) = word("lead_in") {
            bits.push(format!("{w} LEAD-IN"));
        }
        if let Some(w) = word("lead_out") {
            bits.push(format!("{w} LEAD-OUT"));
        }
        if m["order"].as_str() == Some("holes_first") {
            bits.push("HOLES FIRST".to_string());
        }
        if let Some(k) = m["kerf"].as_str().filter(|k| !k.is_empty() && *k != "off") {
            bits.push(format!("KERF {}", k.to_uppercase()));
        }
        if let Some(f) = m["hole_speed_factor"]
            .as_f64()
            .filter(|f| *f != 0.0 && *f != 1.0)
        {
            bits.push(format!("HOLES \u{d7}{}", crate::item::js_number_text(f)));
        }
        if m["output"].as_str() == Some("dxf") {
            bits.push("DXF".to_string());
        }
        (
            bits.join(" \u{b7} "),
            m["note"].as_str().unwrap_or("").to_string(),
        )
    }
}

/// A closed outline cut into triangles (ear clipping): the indexes of each. A polygon of
/// fewer than three points has none. Used to fill a concave part.
pub fn triangulate(pts: &[(f64, f64)]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let area2: f64 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let cross = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        sign * ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0))
    };
    let inside = |p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        cross(a, b, p) >= -1e-12 && cross(b, c, p) >= -1e-12 && cross(c, a, p) >= -1e-12
    };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            if cross(a, b, c) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                j != i0 && j != i1 && j != i2 && {
                    let p = pts[j];
                    p != a && p != b && p != c && inside(p, a, b, c)
                }
            });
            if !blocked {
                out.push([i0, i1, i2]);
                idx.remove(k);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // a degenerate outline: drop a point that adds nothing and go on
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The PIECE LABEL card of a nested part (the classic page's LABEL tool): what the shop reads off
/// a piece before it is cut. Rows with nothing to say are left out. `bk` is the part's item's
/// blank (its gauge when Auto).
pub fn label_card(
    p: &Part,
    items: &[crate::item::Item],
    bk: &crate::jobtable::BlankInfo,
) -> Vec<(String, String)> {
    let it = items.iter().find(|i| i.id == p.item);
    let conn = it
        .map(|i| {
            [i.get("connIn"), i.get("connOut")]
                .into_iter()
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .unwrap_or_default();
    let rows = [
        ("Piece", p.name.clone()),
        (
            "Item",
            it.map(|i| format!("{} \u{b7} {}", i.id, crate::item::dims_for(i)))
                .unwrap_or_default(),
        ),
        ("Blank", format!("{} \u{d7} {}", frac(p.w()), frac(p.h()))),
        (
            "At",
            format!("X {}, Y {}", frac(p.bbox[0]), frac(p.bbox[1])),
        ),
        (
            "Gauge",
            it.filter(|i| !i.get("gauge").is_empty())
                .map(|i| format!("{} ga", crate::jobtable::gauge_word(i, bk)))
                .unwrap_or_default(),
        ),
        ("Conn", conn),
        (
            "Seam",
            it.map(|i| i.get("lock").to_string()).unwrap_or_default(),
        ),
        (
            "Piece #",
            it.map(|i| i.get("piece").to_string()).unwrap_or_default(),
        ),
        (
            "Location",
            it.map(|i| i.get("location").to_string())
                .unwrap_or_default(),
        ),
    ];
    rows.into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}
