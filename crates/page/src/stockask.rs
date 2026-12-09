//! FACE LARGER THAN STOCK: what the page asks when the engine says a straight's face (or a
//! piece of a fitting) will not fit the table, the classic `index.html` words and rules
//! (`maybeStockWarn`, `stockAskCheck`, `chooseSplit`, `splitDraw`, the amber notice and the
//! window `jdw-stock`). The engine asks (`ask.field` is `face_split` or `construction`) and never
//! changes the item by itself; nothing changes until a button is pressed.

use crate::item::{Item, eff_str_con};
use crate::jobtable::BlankInfo;
use crate::takeoff::ItemErr;
use crate::units::frac;
use serde_json::{Map, Value, json};

/// What the question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A four-panel face is longer than the table: join sheets with a standing seam.
    FaceSplit,
    /// A straight Two-L (or a piece of a straight) will not fit: cut as 4 panels.
    Panels,
    /// A piece of another fitting is larger than the stock; it will not nest.
    TooBig,
}

/// A button on the notice or the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// CENTERED.
    Centered,
    /// FULL SHEET + FILLER.
    FullSheet,
    /// AT... (every seam starts where CENTERED puts it).
    At,
    /// CUT AS 4 PANELS.
    FourPanels,
    /// KEEP AS IS.
    Keep,
    /// WHY... (opens the window).
    Why,
    /// OK.
    Ok,
}

impl Act {
    /// The button's words.
    pub fn label(self) -> &'static str {
        match self {
            Act::Centered => "CENTERED",
            Act::FullSheet => "FULL SHEET + FILLER",
            Act::At => "AT\u{2026}",
            Act::FourPanels => "CUT AS 4 PANELS",
            Act::Keep => "KEEP AS IS",
            Act::Why => "WHY\u{2026}",
            Act::Ok => "OK",
        }
    }
}

/// The tiny drawing in the question: a bar per face and choice, the sheets as bands.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    /// The sheets' widths, `12" + 12"`.
    pub txt: String,
    /// Where each seam is, as a share (0 to 1) of the face.
    pub seams: Vec<f64>,
}

/// The amber notice above the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    pub btns: Vec<Act>,
}

/// The question the selected item raises, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub kind: Kind,
    pub id: String,
    /// The key of this size and construction (what KEEP AS IS dismisses).
    pub key: String,
    /// One size and construction asks once (`maybeStockWarn`'s key); none once KEEP AS IS
    /// dismissed it.
    pub sig: Option<String>,
    /// The engine asked (rather than the pieces just not fitting) and nothing was dismissed:
    /// the window opens by itself.
    pub ask_open: bool,
    pub title: String,
    pub body1: String,
    pub body2: String,
    pub draw: Vec<Bar>,
    /// The window's buttons, in order (the last is the yes).
    pub window_btns: Vec<Act>,
    /// The notice (None once the engine's question was dismissed and the item row says so).
    pub notice: Notice,
    /// The engine's question as it came (`ask`), for the answers.
    pub ask: Option<Value>,
}

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn no_dots(s: &str) -> &str {
    s.trim_end_matches('.')
}

/// The key a question is asked once for: the item, its sizes and its construction.
pub fn sig_of(it: &Item) -> String {
    format!(
        "{}|{}|{}",
        it.id,
        ["w", "d", "len", "w2", "d2"].map(|k| it.get(k)).join("x"),
        it.get("construction")
    )
}

/// The largest piece the engine says will not fit, as the window names it:
/// `PANEL-TOP 96" x 62"` (the classic `_stockWarnPiece`).
fn big_piece(bk: &BlankInfo) -> String {
    let mut best: Option<&(String, f64, f64)> = None;
    for b in &bk.no_fit {
        if best.is_none_or(|m| b.1 * b.2 > m.1 * m.2) {
            best = Some(b);
        }
    }
    best.map_or(String::new(), |(name, w, h)| {
        let last = name.rsplit(" #1 ").next().unwrap_or(name);
        format!("{last} {} \u{d7} {}", frac(w.max(*h)), frac(w.min(*h)))
    })
}

fn bars(ask: &Value) -> Vec<Bar> {
    let mut out = Vec::new();
    for f in ask["faces"].as_array().into_iter().flatten() {
        let net = f["net"].as_f64().unwrap_or(0.0);
        for (m, word) in [("equal", "CENTERED"), ("max", "FULL SHEET + FILLER")] {
            let pos: Vec<f64> = ask["preview"][m][f["face"].as_str().unwrap_or("")]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            if pos.is_empty() || net <= 0.0 {
                continue;
            }
            let mut cuts = vec![0.0];
            cuts.extend(&pos);
            cuts.push(net);
            let txt = cuts
                .windows(2)
                .map(|w| frac(w[1] - w[0]))
                .collect::<Vec<_>>()
                .join(" + ");
            out.push(Bar {
                label: format!("{} FACE \u{b7} {word}", f["letter"].as_str().unwrap_or("")),
                txt,
                seams: pos.iter().map(|p| p / net).collect(),
            });
        }
    }
    out
}

/// What the selected item raises (the classic's `overStock`, `strAsk`, the notice and the
/// window's words). `err` is the engine's answer for the item from the job run, `bk` its blank
/// as cut, `coil_w` the stock's width and `stock_word` `coil` or `sheet`. `dismissed` is the key
/// KEEP AS IS was pressed on.
pub fn question(
    sel: &Item,
    err: Option<&ItemErr>,
    bk: &BlankInfo,
    coil_w: Option<f64>,
    stock_word: &str,
    dismissed: Option<&str>,
) -> Option<Question> {
    let con = eff_str_con(sel);
    let pinwheel = con == "Pinwheel (4 broke panels)";
    let str_sel = sel.tile().is_some_and(|t| t.api == "straight_rect") && !pinwheel;
    let four = str_sel && con == "4 panels (tab + pocket)";
    let ask = if str_sel { err.and_then(|e| e.ask.clone()) } else { None };
    let no_fit = !bk.no_fit.is_empty();
    let over = if str_sel {
        ask.is_some() || (no_fit && !four)
    } else {
        no_fit
    };
    if !over {
        return None;
    }
    let id = sel.id.clone();
    let split = ask
        .as_ref()
        .is_some_and(|a| a["field"].as_str() == Some("face_split"));
    let reason = ask
        .as_ref()
        .and_then(|a| a["reason"].as_str())
        .unwrap_or("")
        .to_string();
    let piece = if str_sel && no_fit { big_piece(bk) } else { String::new() };
    let sig_full = sig_of(sel);
    let sig = (dismissed != Some(sig_full.as_str())).then(|| sig_full.clone());
    let swd = stock_word.to_uppercase();
    let (kind, title) = if split {
        (Kind::FaceSplit, format!("JOIN {id} WITH A STANDING SEAM?"))
    } else if str_sel {
        (Kind::Panels, format!("CUT {id} AS 4 PANELS?"))
    } else {
        (Kind::TooBig, format!("TOO BIG FOR THE {swd}"))
    };
    let body1 = if split {
        let r = if reason.is_empty() {
            "a face does not fit the table"
        } else {
            &reason
        };
        let h = ask.as_ref().and_then(|a| a["height"].as_f64()).unwrap_or(0.0);
        format!(
            "{}. Join its sheets with a {} standing seam down the length of the duct?",
            cap_first(no_dots(r)),
            frac(h)
        )
    } else if str_sel {
        if !reason.is_empty() {
            format!("A Two-L will not fit: {}.", no_dots(&reason))
        } else if !piece.is_empty() {
            format!("A piece of this duct is larger than the table can cut: {piece}.")
        } else {
            "A piece of this duct is larger than the table can cut.".into()
        }
    } else {
        format!(
            "A piece of this fitting is larger than the {} coil.",
            coil_w.map(frac).unwrap_or_default()
        )
    };
    let body2 = if split {
        "CENTERED \u{2014} equal sheets, the seam in the middle. FULL SHEET + FILLER \u{2014} as many full-width sheets as the table takes, the rest on the last. AT\u{2026} \u{2014} you type where each seam goes (you can move it later in the seam rows). KEEP AS IS \u{2014} nothing is cut until you pick.".to_string()
    } else if str_sel {
        format!(
            "CUT AS 4 PANELS \u{2014} one face pair with the Pittsburgh POCKET on both long edges, the other pair with the TAB, so every corner is a pocket over a tab (the shop's 4-panel duct). {}",
            if reason.is_empty() {
                "KEEP AS IS \u{2014} leave it as it is; it will not nest until the size or the construction changes."
            } else {
                "KEEP AS IS \u{2014} it stays a Two-L and is not cut until the size or the construction changes."
            }
        )
    } else {
        "It will not nest until the size or the construction changes.".into()
    };
    let window_btns = if split {
        let mut v = Vec::new();
        if str_sel {
            v.push(Act::Keep);
        }
        v.extend([Act::At, Act::FullSheet, Act::Centered]);
        v
    } else if str_sel {
        vec![Act::Keep, Act::FourPanels]
    } else {
        vec![Act::Ok]
    };
    let ask_open = sig.is_some() && str_sel && ask.is_some();
    // the amber notice above the model
    let why3 = no_dots(&reason).to_string();
    let notice = if sig.is_none() && ask.is_some() {
        // KEEP AS IS was the answer: said plainly, the pick still offered
        if split {
            Notice {
                text: format!(
                    "{id} is not cut \u{2014} {}. Pick where the standing seam goes, or change the size.",
                    if why3.is_empty() { "a face does not fit the table" } else { &why3 }
                ),
                btns: vec![Act::Centered, Act::FullSheet, Act::At],
            }
        } else {
            Notice {
                text: format!(
                    "{id} is not cut \u{2014} a Two-L this size will not fit the table{}. Pick 4 panels, or shorten the joint.",
                    if why3.is_empty() { String::new() } else { format!(" ({why3})") }
                ),
                btns: vec![Act::FourPanels],
            }
        }
    } else if ask_open && split {
        Notice {
            text: format!(
                "{}. Join its sheets with a standing seam? Until you pick where it goes, {id} is not cut.",
                cap_first(if why3.is_empty() { "a face does not fit the table" } else { &why3 })
            ),
            btns: vec![Act::Centered, Act::FullSheet, Act::At, Act::Keep, Act::Why],
        }
    } else if ask_open {
        Notice {
            text: format!(
                "A Two-L this size will not fit the table{}. Cut {id} as 4 panels? Until you pick, {id} is not cut.",
                if why3.is_empty() { String::new() } else { format!(" \u{2014} {why3}") }
            ),
            btns: vec![Act::FourPanels, Act::Keep, Act::Why],
        }
    } else if str_sel {
        Notice {
            text: format!(
                "A piece of {id} is larger than the table can cut{}. Cut it as 4 panels, or change the size.",
                if piece.is_empty() { String::new() } else { format!(": {piece}") }
            ),
            btns: vec![Act::FourPanels, Act::Keep, Act::Why],
        }
    } else {
        Notice {
            text: format!(
                "A piece of {id} is larger than the {} {} \u{2014} it will not nest until the size or the construction changes.",
                coil_w.map(frac).unwrap_or_default(),
                stock_word
            ),
            btns: vec![Act::Ok],
        }
    };
    Some(Question {
        kind,
        id,
        key: sig_full,
        sig,
        ask_open,
        title,
        body1,
        body2,
        draw: if split { ask.as_ref().map(bars).unwrap_or_default() } else { Vec::new() },
        window_btns,
        notice,
        ask,
    })
}

/// The item's `fsplit` after the engine's face_split question was answered (the classic
/// `chooseSplit`): CENTERED and FULL SHEET + FILLER write the mode for every face the question
/// named; AT starts every seam where CENTERED puts it (the seam rows edit the numbers).
/// `current` is the item's `fsplit` text as it stands; the answer is the new text.
pub fn choose_split(current: &str, ask: &Value, act: Act) -> Option<String> {
    if ask["field"].as_str() != Some("face_split") {
        return None;
    }
    let mut next: Map<String, Value> = match serde_json::from_str(current) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    };
    for f in ask["faces"].as_array().into_iter().flatten() {
        let face = f["face"].as_str()?.to_string();
        let v = match act {
            Act::Centered => json!({"mode": "equal"}),
            Act::FullSheet => json!({"mode": "max"}),
            Act::At => {
                let eq = ask["preview"]["equal"][&face]
                    .as_array()
                    .filter(|a| !a.is_empty())
                    .cloned()
                    .unwrap_or_else(|| vec![json!(f["net"].as_f64().unwrap_or(0.0) / 2.0)]);
                json!({"mode": "at", "at": eq})
            }
            _ => return None,
        };
        next.insert(face, v);
    }
    Some(Value::Object(next).to_string())
}

/// The stock the job is cut from: the word (`coil` or `sheet`) and its width. A job on a
/// machine reads that machine's stock (the one picked, else its default, else its first); with
/// none it is the standards' coil.
pub fn stock_words(
    std: &almostcam_engine::Standards,
    machine: &str,
    stock: &str,
) -> (&'static str, Option<f64>) {
    let coil = std.cam().get("coil_width").and_then(Value::as_f64).filter(|w| *w > 0.0);
    let mid = if machine.is_empty() {
        std.cam().get("machine").and_then(Value::as_str).unwrap_or("").to_string()
    } else {
        machine.to_string()
    };
    if mid.is_empty() {
        return ("coil", coil);
    }
    let list = almostcam_engine::machines::machine_list(std).unwrap_or_default();
    let Some(m) = list.iter().find(|m| m["id"].as_str() == Some(mid.as_str())) else {
        return ("coil", coil);
    };
    let stocks = m["stocks"].as_array().cloned().unwrap_or_default();
    let sid = if stock.is_empty() { m["default_stock"].as_str().unwrap_or("") } else { stock };
    let picked = stocks
        .iter()
        .find(|s| s["id"].as_str() == Some(sid))
        .or_else(|| stocks.first());
    match picked {
        Some(s) => {
            let word = if matches!(s["mode"].as_str(), Some("sheet" | "coil_sheet")) { "sheet" } else { "coil" };
            (word, s["width"].as_f64().filter(|w| *w > 0.0).or(coil))
        }
        None => ("coil", coil),
    }
}

/// The coil the nester and the COMPUTED card measure against (the classic `nestCoil` and
/// `stockWord`): the word, the width, and the span between the two edge hold-offs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockCard {
    pub sheet: bool,
    pub width: f64,
    pub lo: f64,
    pub hi: f64,
}

/// The job's stock as its machine gives it: the machine's own numbers for the stock picked (its
/// width and margins), else the standards' coil; none until one of them names a width.
pub fn stock_card(std: &almostcam_engine::Standards, machine: &str, stock: &str) -> Option<StockCard> {
    let (word, _) = stock_words(std, machine, stock);
    let mut job = Map::new();
    if !machine.is_empty() {
        job.insert("machine".into(), Value::String(machine.to_string()));
    }
    if !stock.is_empty() {
        job.insert("stock".into(), Value::String(stock.to_string()));
    }
    let applied = almostcam_engine::machines::apply_machine(Some(&job), std).unwrap_or_else(|_| std.clone());
    // the machine's stock numbers lie over the standards' `cam` block (width and hold-offs)
    let cam = applied.cam();
    let num = |k: &str| cam.get(k).and_then(Value::as_f64);
    let width = num("coil_width").filter(|w| *w > 0.0)?;
    let edge = num("coil_edge_margin").or(num("sheet_margin")).unwrap_or(0.0);
    Some(StockCard { sheet: word == "sheet", width, lo: edge, hi: width - edge })
}

impl Question {
    /// The notice shows (an answered-with-KEEP question of a piece that just does not fit stays
    /// quiet, as in the classic).
    pub fn show_notice(&self) -> bool {
        self.sig.is_some() || self.ask.is_some()
    }
}
