//! What the Nest tab's inspector says and does about the job's cutting options, filler
//! suggestions, oversize pieces, filler parts and remnants, as the classic page's `renderVals`
//! and its methods do (`insOpts`, `fillerRows`, `remnantNow`, `segOpts`, `segSub`, `segRows`,
//! `fillSub`, `setJobOpt`, `addFillerItem`, `addSelectedAsFiller`, `addFillerPlate`,
//! `setFillerMax`, `useRemnant` ...). The numbers are the sheet's own (`nest::Sheet`); the job's
//! options ride in the job (`kept_ui` `jobOpts`, `startRem`) and the engine reads them.

use crate::cut::js_round;
use crate::item::{Item, api_item, dims_for, js_number_text, postable, seed_item};
use crate::nest::{Coil, Machines, Part, Sheet};
use crate::takeoff::Takeoff;
use crate::units::{frac, parse_in};
use almostcam_engine::Standards;
use serde_json::{Map, Value, json};

// -------------------------------------------------------------------------------------------
// CUTTING OPTIONS
// -------------------------------------------------------------------------------------------

/// The shared-edge length, the full-height blanks' saved cut, and the lines to show for each
/// (the classic `sheetCalc`'s `common`, `coilEdge`, `hintD`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hints {
    pub common: f64,
    pub coil_edge: f64,
    /// Where two parts share an edge: x, y0, y1.
    pub common_lines: Vec<[f64; 3]>,
    /// The top and bottom of a full-height blank: x0, x1, y.
    pub edge_lines: Vec<[f64; 3]>,
}

pub fn hints_of(s: &Sheet, c: &Coil) -> Hints {
    let mut h = Hints::default();
    let ps = &s.parts;
    for (ai, a) in ps.iter().enumerate() {
        for b in ps.iter().skip(ai + 1) {
            let (aw, bw) = (a.w(), b.w());
            let pair = if ((a.bbox[0] + aw) + c.gap - b.bbox[0]).abs() < 0.03 {
                Some((a, b, aw))
            } else if ((b.bbox[0] + bw) + c.gap - a.bbox[0]).abs() < 0.03 {
                Some((b, a, bw))
            } else {
                None
            };
            let Some((p0, p1, w0)) = pair else {
                continue;
            };
            let y0 = p0.bbox[1].max(p1.bbox[1]);
            let y1 = (p0.bbox[1] + p0.h()).min(p1.bbox[1] + p1.h());
            if y1 - y0 > 2.0 {
                h.common += y1 - y0;
                h.common_lines
                    .push([((p0.bbox[0] + w0) + p1.bbox[0]) / 2.0, y0, y1]);
            }
        }
    }
    for p in ps {
        if p.h() >= c.w - 0.3 {
            h.coil_edge += 2.0 * p.w();
            h.edge_lines.push([p.bbox[0], p.bbox[0] + p.w(), c.lo]);
            h.edge_lines.push([p.bbox[0], p.bbox[0] + p.w(), c.hi]);
        }
    }
    h
}

/// One switch of CUTTING OPTIONS: its key, words, the line under them and whether it is good news.
#[derive(Debug, Clone, PartialEq)]
pub struct OptRow {
    pub key: &'static str,
    pub label: &'static str,
    pub sub: String,
    pub good: bool,
}

pub fn cutting_options(s: &Sheet, c: &Coil) -> Vec<OptRow> {
    let h = hints_of(s, c);
    vec![
        OptRow {
            key: "kerf",
            label: "Kerf display",
            sub: if c.kerf > 0.0 {
                format!(
                    "Shows the {}\" torch kerf on outlines (Shop Standards)",
                    js_number_text(c.kerf)
                )
            } else {
                "No kerf set in Shop Standards".into()
            },
            good: false,
        },
        OptRow {
            key: "common",
            label: "Common-line cutting",
            sub: if h.common > 0.0 {
                format!(
                    "Shared-edge candidates: ~{}\" of cut saved",
                    js_round(h.common)
                )
            } else {
                "No shared-edge candidates on this sheet".into()
            },
            good: h.common > 0.0,
        },
        OptRow {
            key: "coil_edge",
            label: "Coil-edge (mill edge)",
            sub: if h.coil_edge > 0.0 {
                format!(
                    "Full-height blanks: ~{}\" of cut saved",
                    js_round(h.coil_edge)
                )
            } else {
                "No full-coil-height blanks here".into()
            },
            good: h.coil_edge > 0.0,
        },
    ]
}

// -------------------------------------------------------------------------------------------
// FILLER SUGGESTIONS and REMNANTS: the metal left on a sheet
// -------------------------------------------------------------------------------------------

/// A gap on the sheet a blank would fill: the words, and the blank's width and length.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub text: String,
    pub w: f64,
    pub l: f64,
}

fn rem_of(s: &Sheet) -> Option<(f64, f64)> {
    s.remnant
}

pub fn filler_suggestions(s: &Sheet, c: &Coil) -> Vec<Suggestion> {
    let mut out = Vec::new();
    // on a sheet cut from a remnant the metal ends at the remnant's width
    let hi_y = match rem_of(s) {
        Some((w, _)) => c.hi.min(w - c.lo),
        None => c.hi,
    };
    // a FIXED SHEET the machine does not shear: the end drop runs to the sheet's own end
    let on_sheet = s.stock_len > 0.0 && !s.shear;
    let drop = if on_sheet {
        s.stock_len - s.max_x - c.gap - c.sep
    } else {
        s.sep_x - s.max_x - c.sep - c.gap
    };
    if drop >= 4.0 && rem_of(s).is_none() {
        out.push(Suggestion {
            text: format!(
                "{} \u{d7} {}{}",
                frac(c.hi - c.lo),
                frac(drop),
                if on_sheet {
                    " \u{2014} end of the sheet past the last part"
                } else {
                    " \u{2014} end drop before sep cut"
                }
            ),
            w: c.hi - c.lo,
            l: drop,
        });
    }
    let mut seen: Vec<i64> = Vec::new();
    for p in &s.parts {
        if p.pid.starts_with("fl-") {
            continue;
        }
        let gap = hi_y - (p.bbox[1] + p.h()) - c.gap;
        let key = js_round(p.bbox[0] * 4.0) as i64;
        if gap >= 4.0 && p.w() >= 4.0 && !seen.contains(&key) {
            seen.push(key);
            out.push(Suggestion {
                text: format!(
                    "{} \u{d7} {} \u{2014} above {}",
                    frac(gap),
                    frac(p.w()),
                    p.name
                ),
                w: gap,
                l: p.w(),
            });
        }
    }
    out
}

/// The metal left past the last part (or the separation cut): its length, and the width across.
pub fn drop_of(s: &Sheet, c: &Coil) -> (f64, f64) {
    let sht_l = s.stock_len;
    let sht_cut = s.shear;
    let sht_left = if sht_l > 0.0 {
        sht_l - if sht_cut { s.sep_x } else { s.max_x + c.gap }
    } else {
        0.0
    };
    let rem_left = rem_of(s).map_or(0.0, |r| {
        r.1 - if sht_l > 0.0 && !sht_cut {
            s.max_x + c.gap
        } else {
            s.sep_x
        }
    });
    let drop_w = if rem_of(s).is_some() {
        rem_left
    } else if sht_l > 0.0 {
        sht_left
    } else {
        s.sep_x - s.max_x - c.gap
    };
    let across = rem_of(s).map_or(c.hi - c.lo, |r| r.0);
    (drop_w, across)
}

/// The line over the REMNANTS list: what is left of this sheet's metal (`remnantNow`).
pub fn remnant_now(s: Option<&Sheet>, c: &Coil) -> String {
    let Some(s) = s else {
        return "No sheet yet".into();
    };
    let sht_l = s.stock_len;
    let sht_cut = s.shear;
    let (drop_w, across) = drop_of(s, c);
    let rem_past = if sht_l > 0.0 && !sht_cut {
        " past the last part"
    } else {
        " past the sep cut"
    };
    if rem_of(s).is_some() {
        return if drop_w >= 2.0 {
            format!(
                "{} \u{d7} {} left of the remnant{rem_past}",
                frac(across),
                frac(drop_w)
            )
        } else {
            "The remnant is used up".into()
        };
    }
    if sht_l > 0.0 {
        return if drop_w >= 2.0 {
            format!(
                "{} \u{d7} {} left of the {} sheet{}",
                frac(across),
                frac(drop_w),
                frac(sht_l),
                if sht_cut {
                    " past the shear cut"
                } else {
                    " past the last part (no shear cut)"
                }
            )
        } else {
            "No drop \u{2014} the parts use the whole sheet".into()
        };
    }
    if drop_w >= 2.0 {
        return format!(
            "{} \u{d7} {} drop ahead of the sep cut",
            frac(c.hi - c.lo),
            frac(drop_w)
        );
    }
    if s.sep_lead == 0.0 {
        "No drop \u{2014} sep cut sits on the last part (mill-edge piece)".into()
    } else {
        format!(
            "No drop \u{2014} sep cut sits at last part + {}",
            frac(s.sep_lead)
        )
    }
}

/// SAVE: the remnant this sheet leaves, as the page saves it, when there is one to save.
pub fn remnant_to_save(s: &Sheet, c: &Coil, job: &str, date: &str) -> Option<Value> {
    let (drop_w, across) = drop_of(s, c);
    (drop_w >= 2.0).then(|| {
        json!({"w": across, "len": crate::hand::snap16(drop_w), "gauge": s.gauge,
               "material": s.material.to_lowercase().replace(' ', "_"),
               "job": job, "date": date})
    })
}

/// A saved remnant's row: "20 x 40 . 24 ga . 12/9/2026".
pub fn remnant_row(r: &Map<String, Value>) -> String {
    let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let word = |k: &str| match r.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(x)) => x.as_f64().map(js_number_text).unwrap_or_default(),
        _ => String::new(),
    };
    format!(
        "{} \u{d7} {} \u{b7} {} ga \u{b7} {}",
        frac(n("w")),
        frac(n("len")),
        word("gauge"),
        word("date")
    )
}

/// The line under the REMNANTS list (`remFootText`).
pub fn remnant_foot(used: usize) -> String {
    format!(
        "Saved in the job folder, on this PC{}",
        if used > 0 {
            format!(" \u{b7} {used} used")
        } else {
            String::new()
        }
    )
}

// -------------------------------------------------------------------------------------------
// the job's options: oversize pieces and filler parts
// -------------------------------------------------------------------------------------------

/// The words for each oversize method (`segWords`).
pub fn seg_words(k: &str) -> &'static str {
    match k {
        "half" => "Cut in half",
        "multi" => "Multiple sheets",
        "auto" => "Half, else multiple sheets",
        _ => "Do not segment",
    }
}

fn std_block(std: &Standards, name: &str) -> Map<String, Value> {
    std.data
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The job's own options (`jobOpts`).
pub fn job_opts(t: &Takeoff) -> Map<String, Value> {
    t.kept_ui
        .get("jobOpts")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// What the oversize select shows: the value it holds and its choices (the first is the shop's).
pub fn seg_choices(std: &Standards) -> Vec<(String, String)> {
    let blk = std_block(std, "segmenting");
    let def = seg_words(blk.get("method").and_then(Value::as_str).unwrap_or(""));
    let mut out = vec![(
        String::new(),
        format!("Shop default ({})", def.to_lowercase()),
    )];
    for k in ["off", "half", "multi", "auto"] {
        out.push((k.to_string(), seg_words(k).to_string()));
    }
    out
}

pub fn seg_value(t: &Takeoff) -> String {
    job_opts(t)
        .get("seg")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// What this job cuts from, in shop words: "coil" or "sheet" (`stockWord`).
pub fn stock_word(m: &Machines, t: &Takeoff) -> &'static str {
    let Some(mach) = m.picked(&t.machine) else {
        return "coil";
    };
    let sid = if t.stock.is_empty() {
        mach["default_stock"].as_str().unwrap_or("")
    } else {
        t.stock.as_str()
    };
    let stocks = mach["stocks"].as_array().cloned().unwrap_or_default();
    let st = stocks
        .iter()
        .find(|x| x["id"].as_str() == Some(sid))
        .or_else(|| stocks.first());
    match st.and_then(|s| s["mode"].as_str()) {
        Some("sheet") | Some("coil_sheet") => "sheet",
        _ => "coil",
    }
}

/// The line under the oversize select (`segSub`).
pub fn seg_sub(t: &Takeoff, std: &Standards, m: &Machines) -> String {
    let blk = std_block(std, "segmenting");
    let eff = {
        let own = seg_value(t);
        if own.is_empty() {
            blk.get("method")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("off")
                .to_string()
        } else {
            own
        }
    };
    if eff == "off" {
        return format!(
            "A piece wider than the {} both ways or longer than the table is not cut; it is listed with its size.",
            stock_word(m, t)
        );
    }
    let seam = blk
        .get("seams")
        .and_then(Value::as_object)
        .and_then(|s| s.get(blk.get("seam").and_then(Value::as_str).unwrap_or("")))
        .and_then(Value::as_object);
    let seam_words = match seam {
        Some(sm) => format!(
            "{} seam ({} male / {} female)",
            sm.get("label").and_then(Value::as_str).unwrap_or(""),
            frac(sm.get("male").and_then(Value::as_f64).unwrap_or(0.0)),
            frac(sm.get("female").and_then(Value::as_f64).unwrap_or(0.0))
        ),
        None => "segmenting seam".into(),
    };
    format!(
        "A piece the table cannot place is cut straight across into pieces that fit, joined by the {seam_words} from Shop Standards, and labelled SEG 1 OF n. First article before production."
    )
}

/// An item row under OVERSIZE PIECES: the item, its words and the aria label of CUT BY HAND.
#[derive(Debug, Clone, PartialEq)]
pub struct SegRow {
    pub id: String,
    pub text: String,
    pub aria: String,
}

/// The cut lines drawn on an item, `{role: [{axis, at}]}` (`it.segCuts`).
pub fn seg_cuts_of(it: &Item) -> Map<String, Value> {
    serde_json::from_str::<Value>(it.get("segCuts"))
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn seg_rows(t: &Takeoff) -> Vec<SegRow> {
    t.items
        .iter()
        .filter_map(|it| {
            let cuts = seg_cuts_of(it);
            let refused = t.item_errs.iter().find(|e| e.name == it.id).is_some_and(|e| {
                e.ask.is_none() && {
                    let m = e.message.to_lowercase();
                    ["coil", "table", "stock", "develops"].iter().any(|w| m.contains(w))
                }
            });
            if cuts.is_empty() && !refused {
                return None;
            }
            let keys: Vec<&str> = cuts.keys().map(String::as_str).collect();
            Some(SegRow {
                id: it.id.clone(),
                text: format!(
                    "{} \u{b7} {}{}",
                    it.id,
                    it.fit(),
                    if cuts.is_empty() {
                        " \u{b7} too big for the table".to_string()
                    } else {
                        format!(" \u{b7} cut lines on {}", keys.join(", "))
                    }
                ),
                aria: format!("Draw the cut lines for {}", it.id),
            })
        })
        .collect()
}

/// Filler parts on or off: the job's own switch, else the shop's (`fillOn`).
pub fn fill_on(t: &Takeoff, std: &Standards) -> bool {
    match job_opts(t).get("fillOn") {
        Some(Value::Bool(b)) => *b,
        _ => std_block(std, "fillers")
            .get("on")
            .is_some_and(|v| v.as_bool().unwrap_or(false)),
    }
}

/// The filler list: the job's own, else the shop's (`fillParts`).
pub fn fill_parts(t: &Takeoff, std: &Standards) -> Vec<Value> {
    if let Some(Value::Array(a)) = job_opts(t).get("fillParts") {
        return a.clone();
    }
    std_block(std, "fillers")
        .get("parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The words under the filler switch (`fillSub`); `placed` is how many filler parts the engine
/// put in the scrap.
pub fn fill_sub(on: bool, parts: usize, placed: usize) -> String {
    if !on {
        "Off \u{2014} the parts below are not cut in this job".into()
    } else if parts == 0 {
        "On \u{2014} add a part below".into()
    } else {
        format!(
            "{placed} filler part{} fit in the scrap \u{2014} no sheet made longer",
            if placed == 1 { "" } else { "s" }
        )
    }
}

/// A filler's name is cut into piece names, labels and program comments: the plain inch mark and X
/// (`addFillerPart`).
pub fn plain_filler_name(name: &str) -> String {
    let s = if name.is_empty() { "FILLER" } else { name };
    let s = s.replace(['\u{2033}', '\u{201d}'], "\"");
    // `\s*×\s*` as " X "
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{d7}' {
            while out.ends_with(char::is_whitespace) {
                out.pop();
            }
            out.push_str(" X ");
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out.replace(" X  X ", " X ")
}

impl Takeoff {
    /// Set a job option (`setJobOpt`): a change nests the job again, so the hand layout and the
    /// cut order go.
    pub fn set_job_opt(&mut self, key: &str, val: Value) {
        let mut o = job_opts(self);
        for (k, d) in [("seg", json!("")), ("fillOn", Value::Null), ("fillParts", Value::Null)] {
            o.entry(k).or_insert(d);
        }
        o.insert(key.to_string(), val);
        self.kept_ui.insert("jobOpts".into(), Value::Object(o));
        self.kept_ui.remove("layout");
        self.kept_ui.remove("cutOrder");
    }

    /// Add a part to the filler list (`addFillerPart`).
    pub fn add_filler_part(&mut self, std: &Standards, mut part: Map<String, Value>) {
        let name = part
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        part.insert("name".into(), json!(plain_filler_name(&name)));
        let mut cur = fill_parts(self, std);
        cur.push(Value::Object(part));
        self.set_job_opt("fillParts", Value::Array(cur));
    }

    /// MAX of a filler part (`setFillerMax`): a whole number, 0 for as many as fit.
    pub fn set_filler_max(&mut self, std: &Standards, i: usize, text: &str) {
        let mut cur = fill_parts(self, std);
        let Some(p) = cur.get_mut(i).and_then(Value::as_object_mut) else {
            return;
        };
        // `Math.max(0, Math.floor(+v || 0))`
        let n = text.trim().parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or(0.0);
        let n = n.floor().max(0.0);
        p.insert("max".into(), json!(n as i64));
        self.set_job_opt("fillParts", Value::Array(cur));
    }

    pub fn drop_filler_part(&mut self, std: &Standards, i: usize) {
        let mut cur = fill_parts(self, std);
        if i < cur.len() {
            cur.remove(i);
        }
        self.set_job_opt("fillParts", Value::Array(cur));
    }

    /// ADD SELECTED ITEM (`addSelectedAsFiller`): the item picked on the Takeoff becomes a filler
    /// part. `Err` is the words the page says when it cannot.
    pub fn add_selected_as_filler(&mut self, std: &Standards) -> Result<(), String> {
        let Some(it) = self.sel.as_ref().and_then(|id| self.items.iter().find(|i| &i.id == id)) else {
            return Ok(());
        };
        let a = api_item(it);
        if !postable(it, &a) {
            return Err("That item is not cut by the engine \u{2014} it cannot be a filler part".into());
        }
        let mut item = a;
        item.remove("name");
        item.remove("qty");
        // the fitting's name once: a size line that repeats it loses the repeat
        let fit_w = it.fit().to_string();
        let fit_w = if fit_w.is_empty() { "PART".to_string() } else { fit_w };
        let mut dims = dims_for(it);
        for wd in fit_w.split_whitespace() {
            let w: String = wd.chars().filter(char::is_ascii_alphanumeric).collect();
            dims = drop_word(&dims, &w);
        }
        let name = format!("{} {}", fit_w.to_uppercase(), dims.trim())
            .trim()
            .to_string();
        let mut part = Map::new();
        part.insert("name".into(), json!(name));
        part.insert("max".into(), json!(0));
        part.insert("item".into(), Value::Object(item));
        self.add_filler_part(std, part);
        Ok(())
    }

    /// ADD A FILLER PLATE (`addFillerPlate`): typed "6 x 8". `Err` is what the page says.
    pub fn add_filler_plate(&mut self, std: &Standards, text: &str) -> Result<(), String> {
        let parts: Vec<&str> = text
            .split(['x', 'X', '*', '\u{d7}'])
            .map(str::trim)
            .collect();
        let first = parts.first().copied().unwrap_or("");
        let w = parse_in(first);
        let l = parse_in(parts.get(1).copied().unwrap_or(first));
        match (w, l) {
            (w, l) if w > 0.0 && l > 0.0 => {
                let mut part = Map::new();
                part.insert(
                    "name".into(),
                    json!(format!("PLATE {} X {}", frac(w), frac(l))),
                );
                part.insert("max".into(), json!(0));
                part.insert("item".into(), json!({"type": "blank", "width": w, "length": l}));
                self.add_filler_part(std, part);
                Ok(())
            }
            _ => Err("Not added \u{2014} type the plate as width x length, e.g. 6 x 8".into()),
        }
    }

    /// A blank job item the size of a gap on the sheet (`addFillerItem`): it is nested with the
    /// rest, and the hand layout, cut order and steps to undo go.
    pub fn add_filler_item(&mut self, w_in: f64, l_in: f64, gauge: &str) {
        let id = format!("A-{:02}", self.next_id);
        let last = self.items.last().cloned();
        let mut it = seed_item(&id);
        it.f.clear();
        let pick = |k: &str, d: &str| {
            last.as_ref()
                .map(|l| l.get(k).to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d.to_string())
        };
        for (k, v) in [
            ("fit", "Blank".to_string()),
            ("w", js_number_text(crate::hand::snap16(w_in))),
            ("d", "0".into()),
            ("len", js_number_text(crate::hand::snap16(l_in))),
            ("qty", "1".into()),
            (
                "gauge",
                if gauge.is_empty() {
                    pick("gauge", "24")
                } else {
                    gauge.to_string()
                },
            ),
            ("mat", pick("mat", "Galvanized")),
            ("connIn", "Raw".into()),
            ("connOut", "Raw".into()),
            ("driveOn", "Auto (smaller side)".into()),
            ("lock", "Butt weld".into()),
            ("construction", "One-piece wrap".into()),
            ("pressure", pick("pressure", "2\" wg")),
            ("piece", String::new()),
            ("location", String::new()),
            ("liner", "No Liner".into()),
            ("special", "FILLER BLANK".into()),
        ] {
            it.set(k, &v);
        }
        self.items.push(it);
        self.next_id += 1;
        self.kept_ui.remove("layout");
        self.kept_ui.remove("cutOrder");
    }

    /// USE a remnant (`useRemnant`): the next nest starts on it (sheet 1 is the remnant); a second
    /// click goes back to the coil. The hand layout and cut order go.
    pub fn use_remnant(&mut self, r: &Map<String, Value>) -> bool {
        let id = r.get("id").cloned().unwrap_or(Value::Null);
        let on = self.kept_ui.get("startRem").and_then(|s| s.get("id")) != Some(&id);
        if on {
            let mut o = Map::new();
            for k in ["id", "w", "len", "gauge", "material"] {
                o.insert(k.into(), r.get(k).cloned().unwrap_or(Value::Null));
            }
            self.kept_ui.insert("startRem".into(), Value::Object(o));
        } else {
            self.kept_ui.insert("startRem".into(), Value::Null);
        }
        self.kept_ui.remove("layout");
        self.kept_ui.remove("cutOrder");
        on
    }

    /// The words under the remnants (`remStartText`).
    pub fn start_remnant_words(&self) -> String {
        match self.kept_ui.get("startRem").filter(|v| v.is_object()) {
            Some(r) => {
                let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                format!(
                    "The nest starts on the {} \u{d7} {} remnant (sheet 1); GENERATE marks it used.",
                    frac(n("w")),
                    frac(n("len"))
                )
            }
            None => String::new(),
        }
    }
}

/// `dims.replace(new RegExp('\\s*\\b' + word + '\\b', 'ig'), '')`: a word of the fitting's name
/// removed (with the space before it) from the size line, whatever its case.
fn drop_word(dims: &str, word: &str) -> String {
    if word.is_empty() {
        return dims.to_string();
    }
    let lw = word.to_lowercase();
    let chars: Vec<char> = dims.chars().collect();
    let lower: Vec<char> = dims.to_lowercase().chars().collect();
    if lower.len() != chars.len() {
        return dims.to_string();
    }
    let wl: Vec<char> = lw.chars().collect();
    let is_w = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // a run of spaces followed by the word at a word boundary
        let mut j = i;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        let at_start = j == 0 || !is_w(chars[j - 1]);
        if j + wl.len() <= chars.len()
            && lower[j..j + wl.len()] == wl[..]
            && (j + wl.len() == chars.len() || !is_w(chars[j + wl.len()]))
            && at_start
            && (j > i || j == 0 || !is_w(chars[j - 1]))
        {
            i = j + wl.len();
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A part's name shown in a row.
pub fn part_name(p: &Part) -> &str {
    &p.name
}
