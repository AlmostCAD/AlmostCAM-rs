//! The COMPUTED card of the selected item (the classic's COMPUTED - THIS ITEM): the numbers the
//! engine's own pieces give, in the classic's rows and words: how the item is built, the girth,
//! the blank sizes, how many blanks, and whether they fit the coil. The classic's row per named
//! piece of each construction (cheek, wrapper, panel, U, plate) is a name filter over the same
//! engine pieces; here a piece is listed by the name the engine gave it.

use crate::flat::Flat;
use crate::item::{Item, dxf_of, dxf_size_text};
use crate::units::{frac, parse_in};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Danger,
    Accent,
    /// The amber of a question the engine is asking (the classic's `--jd-warn-text`).
    Warn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub k: String,
    pub v: String,
    pub tone: Tone,
}

fn row(k: &str, v: impl Into<String>, tone: Tone) -> Row {
    Row { k: k.to_string(), v: v.into(), tone }
}

/// The stock the card checks against: the word ("coil" or "sheet"), its width, and the width
/// a piece may use (the width less the two edge hold-offs).
#[derive(Debug, Clone, Copy)]
pub struct Stock {
    pub sheet: bool,
    pub width: Option<f64>,
    pub usable: Option<f64>,
}

const GIRTH_APIS: [&str; 5] = ["straight_rect", "flex_section", "straight_round", "round_coupling", "gore_elbow"];

/// The engine's piece name without the item id and copy number ("A-01 #1 A-01 END GORE 2" is
/// "END GORE 2").
fn pc_label(id: &str, name: &str) -> String {
    let mut n = name.to_string();
    // a leading "<id> #<n> "
    if let Some((_, rest)) = n.split_once(' ')
        && let Some(tail) = rest.strip_prefix('#')
    {
        let digits = tail.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            n = tail[digits..].trim_start().to_string();
        }
    }
    if let Some(r) = n.strip_prefix(id) {
        n = r.trim().to_string();
    }
    let n = n.replace('_', "-");
    if n.is_empty() { "PC".into() } else { n }
}

/// "END GORE 2" is "END GORE" (a trailing copy number leaves the name), unless the name ends
/// "... OF n".
fn pc_base(n: &str) -> String {
    if let Some((head, tail)) = n.rsplit_once(' ')
        && !tail.is_empty()
        && tail.chars().all(|c| c.is_ascii_digit())
        && !head.ends_with(" OF")
    {
        return head.to_string();
    }
    n.to_string()
}

/// The Pieces row: once per name, with its count ("5 . END GORE x2, MID GORE x3").
fn pc_list(id: &str, all: &[Flat]) -> String {
    let mut keys: Vec<(String, usize)> = Vec::new();
    for b in all {
        let k = pc_base(&pc_label(id, &b.name));
        match keys.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 += 1,
            None => keys.push((k, 1)),
        }
    }
    let parts: Vec<String> = keys
        .iter()
        .map(|(k, n)| if *n > 1 { format!("{k} \u{d7}{n}") } else { k.clone() })
        .collect();
    format!("{} \u{b7} {}", all.len(), parts.join(", "))
}

fn size_of(b: &Flat) -> String {
    format!("{} \u{d7} {}", frac(b.h), frac(b.x))
}

/// Girth of a piece: its height less the allowances on its left and right seam edges (the
/// classic `engineGirth`; none for a piece with no height).
fn girth_of(b: &Flat) -> Option<f64> {
    (b.h > 0.0).then(|| b.h - b.seam_edges.iter().filter(|e| e.0 == "left" || e.0 == "right").map(|e| e.1).sum::<f64>())
}

/// The rows of a custom part: size, net area, weight, holes.
fn dxf_rows(it: &Item, lb_sf: Option<f64>) -> Vec<Row> {
    let d = dxf_of(it);
    let area = d.as_ref().and_then(|d| d["area"].as_f64());
    let holes = d.as_ref().and_then(|d| d["holes"].as_array().map(Vec::len));
    vec![
        row("Size", if d.is_some() { format!("{} in", dxf_size_text(it)) } else { "\u{2014}".into() }, Tone::Plain),
        row("Area (net)", area.map_or("\u{2014}".into(), |a| format!("{:.2} sq ft", a / 144.0)), Tone::Plain),
        row(
            "Weight (net)",
            match (area, lb_sf) {
                (Some(a), Some(w)) => format!("{:.1} lb", a / 144.0 * w),
                _ => "\u{2014}".into(),
            },
            Tone::Plain,
        ),
        row("Holes", holes.map_or("\u{2014}".into(), |n| n.to_string()), Tone::Plain),
    ]
}

/// The tiles whose pieces the page lists as the engine's own (the classic `tmesh`): the round,
/// oval and branch fittings and the fittings built from their parts.
const TMESH: [&str; 81] = [
    "Shoe tap 45\u{b0}", "Square tee", "Round reducer", "Round tee", "Round cross", "Round lateral 45\u{b0}", "Ecc round reducer",
    "Flat oval duct", "Flat oval elbow", "Flat oval cap", "Flat oval tee", "Tap on flat oval", "Oval to round", "Oval reducer",
    "Rect to oval", "Rect cross", "Y branch", "Three-way branch", "Junction twin bend", "Reducing elbow", "Radius throat tee",
    "Square elbow, angled back", "Radius elbow, angled front", "Radius elbow, adjustable back", "Octagonal elbow",
    "Offset-branch tee", "Radius transition", "Angled transition", "Twisted transition", "Taper, unequal straights",
    "Two-way offset", "Double offset", "Plenum box", "Grille box", "Filter box", "Slotted plenum", "Skip box", "Pyramid hood",
    "Canopy hood", "Weather skirt", "Rectangular cowl", "Twin roof hood", "Straight, access door", "Rect cap with hole",
    "Tap plate", "Rect damper sleeve", "Rect damper box", "Straight with splitter", "Rising branch straight", "Perforated tray",
    "Multi tap", "Rect multi tap", "Tangential saddle", "Helix outlet", "Oval cross", "Oval shoe tap", "Oval branch on round",
    "Branch on rect duct", "Round cap with hole", "Saddle access panel", "Branch plate", "Round Y branch", "Round three-way",
    "Oval Y branch", "Oval to round breeches", "Reducer + tap", "Conical tee", "Reducing gored elbow", "Gored offset",
    "Offset reducing bend", "Oval offset", "Reducing oval elbow", "Round to oval offset", "Oval reducer offset",
    "Angled square to round", "Right angled square to round", "Shoed square to round", "Twisted offset square to round",
    "Elliptical reducer", "Split cone with holes", "Oval damper",
];

const DASH: &str = "\u{2014}";
const WAIT: &str = "computing\u{2026}";
const SEE_NOTES: &str = "OVER STOCK \u{2014} SEE NOTES";

fn has(b: &Flat, word: &str) -> bool {
    b.name.contains(word)
}

/// The classic's `/PANEL 1\b/`: "PANEL 1" not followed by a word character.
fn panel_one(b: &Flat) -> bool {
    b.name.match_indices("PANEL 1").any(|(i, m)| {
        !b.name[i + m.len()..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// The last word of a piece's name, `_` read as `-` (the classic `blkName`).
fn blk_name(b: Option<&Flat>, dflt: &str) -> String {
    match b {
        Some(b) if !b.name.is_empty() => b.name.split(' ').rfind(|w| !w.is_empty()).unwrap_or("").replace('_', "-"),
        _ => dflt.to_string(),
    }
}

/// The square elbow's own rows: what its dialog numbers develop to.
fn sq_rows(it: &Item, tile: &crate::catalog::Tile) -> Vec<Row> {
    let Some(p) = crate::model3d::polyelbow::profile(it, tile) else { return Vec::new() };
    if p.arm.is_some() {
        vec![
            row(
                "Straight leg S",
                format!("{}{}", frac(p.leg_s), if p.leg_s <= 0.0 { " \u{b7} heel off the corner" } else { "" }),
                if p.leg_s < 0.0 { Tone::Danger } else { Tone::Plain },
            ),
            row("Heel stretchout", format!("{} \u{b7} 1.57 x Rh + S + S", frac(p.heel_len)), Tone::Plain),
            row(
                "Throat stretchout",
                if p.thrt_len > 0.01 { frac(p.thrt_len) } else { "none \u{2014} throat closes at the corner".into() },
                Tone::Plain,
            ),
        ]
    } else {
        vec![row("Heel piece AF + FE", frac(p.heel_len), Tone::Plain), row("Throat piece BC + CD", frac(p.thrt_len), Tone::Plain)]
    }
}

/// The card's first row when the engine has refused the selected item or is asking about it (the
/// classic's `selErr` row): a question about a face or a Two-L is amber and says what to pick.
pub fn engine_row(ask_field: Option<Option<&str>>) -> Row {
    match ask_field {
        Some(Some("face_split")) => row("Engine", "NOT CUT \u{2014} PICK WHERE THE STANDING SEAM GOES", Tone::Warn),
        Some(_) => row("Engine", "NOT CUT \u{2014} PICK 4 PANELS OR A SHORTER JOINT", Tone::Warn),
        None => row("Engine", "REFUSED \u{2014} NOT CUT", Tone::Danger),
    }
}

/// The card's rows for the selected item (the classic COMPUTED rows). `doc` is the engine's
/// blank answer, `refusal` its sentence when it refused ("" otherwise).
pub fn rows(it: &Item, doc: Option<&Value>, refusal: &str, stock: Stock, lb_sf: Option<f64>) -> Vec<Row> {
    rows_est(it, doc, refusal, stock, lb_sf, &[])
}

/// `rows` with the classic's own flat estimate of the item (its first piece) for a tile the
/// engine has not answered: a plate, a cap, the blank tile.
pub fn rows_est(it: &Item, doc: Option<&Value>, refusal: &str, stock: Stock, lb_sf: Option<f64>, est: &[Flat]) -> Vec<Row> {
    let Some(tile) = it.tile() else { return Vec::new() };
    if tile.dxf {
        return dxf_rows(it, lb_sf);
    }
    let mut out = body(it, tile, doc, refusal, stock, est);
    // no coil number until the standards or the machine have named the coil
    if stock.width.is_none() {
        for r in out.iter_mut().filter(|r| r.k.starts_with("Coil fit") || r.k.starts_with("Sheet fit")) {
            r.v = WAIT.into();
            r.tone = Tone::Plain;
        }
    }
    if !refusal.is_empty() {
        out.insert(0, row("Engine", "REFUSED \u{2014} NOT CUT", Tone::Danger));
    }
    out
}

fn body(it: &Item, tile: &crate::catalog::Tile, doc: Option<&Value>, refusal: &str, stock: Stock, est: &[Flat]) -> Vec<Row> {
    let word = if stock.sheet { "SHEET" } else { "COIL" };
    let fit_k = format!("{} fit ({})", if stock.sheet { "Sheet" } else { "Coil" }, stock.width.map_or("\u{2026}".to_string(), frac));
    let coil_w = stock.width.unwrap_or(f64::INFINITY);
    let coil_use = stock.usable.unwrap_or(f64::INFINITY);
    let qty = crate::units::js_parse_int(it.get("qty")).filter(|q| *q != 0).unwrap_or(1) as f64;
    let n = |c: usize| ((qty * c as f64) as i64).to_string();
    let pieces = doc.map(Flat::all).unwrap_or_default();
    let have = !pieces.is_empty();
    let id = it.id.as_str();
    let danger = |b: bool| if b { Tone::Danger } else { Tone::Plain };
    let over_word = format!("OVER {word} \u{2014} SPLIT");
    // the fit row of a block: the spare against the usable coil
    let spare = |max_h: f64, over: bool, waiting: bool| {
        if waiting {
            (WAIT.to_string(), Tone::Accent)
        } else if over {
            (over_word.clone(), Tone::Danger)
        } else {
            (format!("OK \u{b7} {} spare", frac(coil_use - max_h)), Tone::Accent)
        }
    };
    let size = |b: Option<&Flat>| b.map_or(WAIT.to_string(), size_of);
    let over_h = |b: Option<&Flat>| b.is_some_and(|b| b.h > coil_use);

    let api = tile.api;
    let supported = crate::item::cuttable(it, &crate::item::api_item(it));
    let is_t = tile.family == "trans4";
    let is_boot = tile.boot;
    let is_ogee = api == "ogee_offset";
    let str_fam = api == "straight_rect";
    let eff_str = if is_t { String::new() } else { crate::item::eff_str_con(it) };
    let trans_con = if it.has("transCon") { it.get("transCon").to_string() } else { crate::item::trans_con_default(it).to_string() };
    let plain_trans = is_t && !is_ogee && api == "transition_rect";
    let is_wrap = plain_trans && trans_con == "Wrap w/ breaks";
    let is_pc = plain_trans && trans_con == "Panels + cheeks";
    let is_four = str_fam && eff_str == "4 panels (tab + pocket)";
    let is_pin = str_fam && eff_str == "Pinwheel (4 broke panels)";
    let str_sel = str_fam && !is_pin;
    let is_tm = TMESH.contains(&tile.name);
    // the engine rows of a tile with no construction block of its own
    let eng_sel = supported && have;
    let has_own = is_tm || is_ogee || is_wrap || is_pc || is_four || is_pin || is_boot;
    let eng_generic = eng_sel && !str_sel && !has_own;
    let eng_idle = supported && !str_sel && !eng_sel && api != "blank" && !crate::item::postable(it, &crate::item::api_item(it));
    let eng_refused = supported && !str_sel && !eng_sel && !eng_idle && !refusal.is_empty();
    let str_refused = str_sel && !have && !refusal.is_empty();
    let row_refused = str_refused || eng_refused;
    let eng_wait = supported && !str_sel && !eng_sel && !eng_refused && !eng_idle && api != "blank";
    let tm_wait = if eng_refused || eng_idle { DASH } else { WAIT };
    let sq = || sq_rows(it, tile);

    if is_tm {
        let max_h = pieces.iter().map(|b| b.h.min(b.x)).fold(0.0_f64, f64::max);
        let over = max_h > coil_use;
        let big = pieces.iter().fold(None, |m: Option<&Flat>, q| if m.is_none_or(|m| q.h * q.x > m.h * m.x) { Some(q) } else { m });
        let fit = if !have {
            if eng_refused { "NOT BUILT \u{2014} SEE NOTES".to_string() } else { tm_wait.to_string() }
        } else if over {
            over_word.clone()
        } else {
            format!("OK \u{b7} {} spare", frac(coil_use - max_h))
        };
        let fit_tone = if over || eng_refused { Tone::Danger } else { Tone::Accent };
        return vec![
            row("Pieces", if have { pc_list(id, &pieces) } else { tm_wait.into() }, Tone::Plain),
            row("Largest blank", if have { big.map_or(String::new(), size_of) } else { tm_wait.into() }, danger(over)),
            row("Blanks this item", if have { n(pieces.len()) } else { tm_wait.into() }, Tone::Plain),
            row(&fit_k, fit, fit_tone),
        ];
    }
    if is_ogee {
        let cheek = pieces.iter().find(|b| has(b, "CHK"));
        let wrap = pieces.iter().find(|b| !b.name.is_empty() && !has(b, "CHK"));
        let max_h = match (cheek, wrap) {
            (Some(c), Some(w)) => c.h.max(w.h),
            _ => 0.0,
        };
        let f = spare(max_h, max_h > coil_use, cheek.is_none() || wrap.is_none());
        return vec![
            row("Construction", "2 cheeks + 2 wrappers", Tone::Plain),
            row("Cheek blank (\u{d7}2)", size(cheek), danger(over_h(cheek))),
            row("Wrapper blank (\u{d7}2)", size(wrap), danger(over_h(wrap))),
            row("Blanks this item", n(4), Tone::Plain),
            row(&fit_k, f.0, if max_h > coil_use { Tone::Danger } else { Tone::Accent }),
        ];
    }
    if is_wrap {
        let btm = pieces.iter().find(|b| has(b, "BTM-RGT"));
        let top = pieces.iter().find(|b| has(b, "TOP-LFT"));
        let max_h = match (btm.or(top), top.or(btm)) {
            (Some(a), Some(b)) => a.h.max(b.h),
            _ => 0.0,
        };
        let f = spare(max_h, max_h > coil_use, btm.is_none() && top.is_none());
        return vec![
            row("Construction", "2 wraps \u{b7} 1 break each", Tone::Plain),
            row("WRAP-BTM-RGT blank", size(btm), danger(over_h(btm))),
            row("WRAP-TOP-LFT blank", size(top), danger(over_h(top))),
            row("Blanks this item", n(2), Tone::Plain),
            row(&fit_k, f.0, if max_h > coil_use { Tone::Danger } else { Tone::Accent }),
        ];
    }
    if is_pc {
        let panel = pieces.iter().find(|b| has(b, "PANEL"));
        let cheek = pieces.iter().find(|b| has(b, "CHEEK"));
        let max_h = match (panel, cheek) {
            (Some(p), Some(c)) => p.h.max(c.h),
            _ => 0.0,
        };
        let f = spare(max_h, max_h > coil_use, panel.is_none() || cheek.is_none());
        return vec![
            row("Construction", "2 broke panels + 2 flat cheeks \u{b7} no corner seams", Tone::Plain),
            row("Panel blank (\u{d7}2)", size(panel), danger(over_h(panel))),
            row("Cheek blank (\u{d7}2)", size(cheek), danger(over_h(cheek))),
            row("Blanks this item", n(4), Tone::Plain),
            row(&fit_k, f.0, if max_h > coil_use { Tone::Danger } else { Tone::Accent }),
        ];
    }
    if is_four {
        let w_pc = pieces.iter().find(|b| has(b, "W-PANEL"));
        let d_pc = pieces.iter().find(|b| has(b, "D-PANEL"));
        let kind = |b: &&Flat| b.corner.as_ref().map(|c| c.0.clone()).unwrap_or_default();
        let tab = pieces.iter().find(|b| kind(b) == "tab");
        let pocket = pieces.iter().find(|b| kind(b) == "pocket");
        let face_of = |b: &Flat| if has(b, "W-PANEL") { parse_in(it.get("w")) } else { parse_in(it.get("d")) };
        let fs = doc.and_then(|d| d["face_split"].as_object()).filter(|o| !o.is_empty());
        let split_rows = |fk: &str, label: &str| -> Option<Vec<Row>> {
            let r = fs?.get(fk)?;
            let pcs: Vec<&Flat> = pieces.iter().filter(|b| b.face == fk && panel_one(b)).collect();
            let at: Vec<String> = r["at"].as_array().map(|a| a.iter().filter_map(Value::as_f64).map(frac).collect()).unwrap_or_default();
            let count = r["pieces"].as_u64().filter(|c| *c != 0).unwrap_or(pcs.len() as u64);
            Some(vec![
                row(
                    &format!("{label} sheets (\u{d7}2)"),
                    format!("{count} \u{b7} {}", pcs.iter().map(|b| size_of(b)).collect::<Vec<_>>().join(", ")),
                    danger(pcs.iter().any(|b| !b.fits)),
                ),
                row(
                    &format!("{label} standing seam"),
                    format!(
                        "at {} from the left corner \u{b7} {}, {} high",
                        at.join(", "),
                        r["stands"].as_str().filter(|s| !s.is_empty()).unwrap_or("outside"),
                        frac(r["height"].as_f64().unwrap_or(0.0))
                    ),
                    Tone::Plain,
                ),
            ])
        };
        let one_face = |label: &str, b: Option<&Flat>| {
            row(
                &format!("{label} blank (\u{d7}2)"),
                b.map_or(if str_refused { DASH.to_string() } else { WAIT.to_string() }, size_of),
                danger(b.is_some_and(|b| !b.fits)),
            )
        };
        let mut v = vec![row(
            "Construction",
            match (tab, pocket) {
                (Some(t), Some(p)) => format!("4 flat panels \u{b7} {} pair TAB \u{b7} {} pair POCKET", frac(face_of(t)), frac(face_of(p))),
                _ => "4 flat panels".into(),
            },
            Tone::Plain,
        )];
        v.extend(split_rows("width", "Width-face").unwrap_or_else(|| vec![one_face("Width-face", w_pc)]));
        v.extend(split_rows("depth", "Depth-face").unwrap_or_else(|| vec![one_face("Depth-face", d_pc)]));
        v.push(row("Blanks this item", n(if have { pieces.len() } else { 4 }), Tone::Plain));
        let over = pieces.iter().any(|b| !b.fits);
        let max_min = pieces.iter().map(|b| b.h.min(b.x)).fold(0.0_f64, f64::max);
        let fit = if !have {
            if str_refused { SEE_NOTES.to_string() } else { WAIT.to_string() }
        } else if over {
            SEE_NOTES.to_string()
        } else if max_min >= coil_w - 0.001 {
            "OK \u{b7} full coil width (mill edge)".to_string()
        } else {
            format!("OK \u{b7} {} spare", frac(coil_w - max_min))
        };
        v.push(row(&fit_k, fit, if over || str_refused { Tone::Danger } else { Tone::Accent }));
        return v;
    }
    if is_pin {
        let wf = pieces.iter().find(|b| has(b, "PANEL-W"));
        let df = pieces.iter().find(|b| has(b, "PANEL-D"));
        let max_h = match (wf, df) {
            (Some(a), Some(b)) => a.h.max(b.h),
            _ => 0.0,
        };
        let f = spare(max_h, max_h > coil_use, wf.is_none() || df.is_none());
        return vec![
            row("Construction", "4 broke panels \u{b7} no longitudinal seam", Tone::Plain),
            row("Width-face blank (\u{d7}2)", size(wf), danger(over_h(wf))),
            row("Depth-face blank (\u{d7}2)", size(df), danger(over_h(df))),
            row("Blanks this item", n(4), Tone::Plain),
            row(&fit_k, f.0, if max_h > coil_use { Tone::Danger } else { Tone::Accent }),
        ];
    }
    if is_boot {
        let st = crate::item::boot_str(it);
        let u = pieces.iter().find(|b| ["U-PIECE", "U_PIECE", "STRIP"].iter().any(|w| has(b, w))).or(pieces.first());
        let scoop = pieces.iter().find(|b| !u.is_some_and(|u| std::ptr::eq(*b, u))).or(pieces.get(1));
        let max_h = match (u, scoop) {
            (Some(a), Some(b)) => a.h.max(b.h),
            (Some(a), None) => a.h,
            _ => 0.0,
        };
        let f = spare(max_h, max_h > coil_use, u.is_none() || scoop.is_none());
        return vec![
            row(
                "Pieces",
                if st > 0.0 { format!("2 \u{b7} strip + plate \u{b7} STR {}", frac(st)) } else { "2 \u{b7} U + scoop".into() },
                Tone::Plain,
            ),
            row(&format!("{} blank", blk_name(u, "U-PIECE")), size(u), danger(over_h(u))),
            row(&format!("{} blank", blk_name(scoop, if st > 0.0 { "PLATE" } else { "SCOOP" })), size(scoop), danger(over_h(scoop))),
            row("Blanks this item", n(2), Tone::Plain),
            row(&fit_k, f.0, if max_h > coil_use { Tone::Danger } else { Tone::Accent }),
        ];
    }
    if eng_generic {
        let uniform = pieces.iter().all(|b| size_of(b) == size_of(&pieces[0]));
        let big = pieces.iter().fold(&pieces[0], |m, q| if q.h * q.x > m.h * m.x { q } else { m });
        let over = pieces.iter().any(|b| !b.fits);
        let max_h = pieces.iter().map(|b| b.h.min(b.x)).fold(0.0_f64, f64::max);
        let mut v = Vec::new();
        if is_t {
            v.push(row(
                "Panels",
                if api == "offset_pinwheel" { "4 \u{b7} 2 skew + 2 bend \u{b7} no corner seams" } else { "4 \u{b7} corner seams" },
                Tone::Plain,
            ));
        } else if GIRTH_APIS.contains(&api) {
            v.push(row("Girth per piece", girth_of(&pieces[0]).map_or(DASH.to_string(), frac), Tone::Plain));
        }
        if !(uniform || is_t) {
            v.push(row("Pieces", pc_list(id, &pieces), Tone::Plain));
        }
        v.push(row(if uniform { "Blank (each)" } else { "Largest blank" }, size_of(if uniform { &pieces[0] } else { big }), danger(over)));
        v.push(row("Blanks this item", n(pieces.len()), Tone::Plain));
        v.push(if over {
            row(&fit_k, over_word, Tone::Danger)
        } else if max_h >= coil_w - 0.001 {
            row(&fit_k, "OK \u{b7} full coil width (mill edge)", Tone::Accent)
        } else {
            row(&fit_k, format!("OK \u{b7} {} spare", frac((coil_use - max_h).max(0.0))), Tone::Accent)
        });
        v.extend(sq());
        return v;
    }
    // no engine answer for this one: the straight family's own rows, the blank tile, the
    // display-only tiles and the waiting flash
    let blank_est;
    let est = if est.is_empty() && api == "blank" {
        let (w, len) = (parse_in(it.get("w")), parse_in(it.get("len")));
        let (w, len) = (if w == 0.0 { 1.0 } else { w }, if len == 0.0 { 1.0 } else { len });
        blank_est = [Flat { x: len, h: w, fits: true, ..Flat::default() }];
        &blank_est[..]
    } else {
        est
    };
    let fl = pieces.first().or(est.first());
    let mut v = Vec::new();
    if is_t {
        v.push(row(
            "Panels",
            if api == "offset_pinwheel" { "4 \u{b7} 2 skew + 2 bend \u{b7} no corner seams" } else { "4 \u{b7} corner seams" },
            Tone::Plain,
        ));
    } else if str_sel {
        v.push(row("Girth per piece", if str_refused { DASH.to_string() } else { pieces.first().and_then(girth_of).map_or(DASH.to_string(), frac) }, Tone::Plain));
    } else if GIRTH_APIS.contains(&api) {
        v.push(row("Girth per piece", if eng_refused || eng_idle { DASH } else { WAIT }, Tone::Plain));
    }
    // a straight duct with no answer yet shows the classic's own estimate (`estflat`), as the
    // classic's `flat` draws it; a tile with neither waits like the engine tiles
    let pending = fl.is_none() && !row_refused && !eng_idle;
    let str_no_fit = str_sel && pieces.iter().any(|b| !b.fits);
    let over_coil = fl.is_some_and(|f| f.h > coil_use);
    let wait = eng_wait || pending;
    v.push(row(
        "Blank (each)",
        if row_refused || eng_idle {
            DASH.to_string()
        } else if wait {
            WAIT.to_string()
        } else {
            fl.map_or(WAIT.to_string(), size_of)
        },
        danger(row_refused || (!wait && !eng_idle && if str_sel && have { str_no_fit } else { over_coil })),
    ));
    v.push(row(
        "Blanks this item",
        if row_refused || eng_idle {
            DASH.to_string()
        } else if wait {
            WAIT.to_string()
        } else {
            // the estimate of a straight is one blank per piece of its construction (two L pieces: 2)
            n(if have {
                pieces.len()
            } else if str_sel {
                if it.get("construction") == "One-piece wrap" { 1 } else { 2 }
            } else {
                est.len().max(1)
            })
        },
        Tone::Plain,
    ));
    v.push(if row_refused {
        row(&fit_k, if str_refused { SEE_NOTES } else { "NOT BUILT \u{2014} SEE NOTES" }, Tone::Danger)
    } else if eng_idle {
        row(&fit_k, DASH, Tone::Plain)
    } else if wait {
        row(&fit_k, WAIT, Tone::Accent)
    } else if str_sel && have {
        let max_min = pieces.iter().map(|b| b.h.min(b.x)).fold(0.0_f64, f64::max);
        row(
            &fit_k,
            if str_no_fit {
                SEE_NOTES.to_string()
            } else if max_min >= coil_w - 0.001 {
                "OK \u{b7} full coil width (mill edge)".to_string()
            } else {
                format!("OK \u{b7} {} spare", frac(coil_w - max_min))
            },
            if str_no_fit { Tone::Danger } else { Tone::Accent },
        )
    } else {
        let h = fl.map_or(0.0, |f| f.h);
        // two L pieces: each face runs across the coil on its own, so the faces are what is held
        // to it (the classic's `twoLFaceOver`, with no split answer yet)
        let (over, left) = if str_sel && eff_str == "Two L pieces" {
            let (fw, fd) = (parse_in(it.get("w")), parse_in(it.get("d")));
            (fw > coil_w || fd > coil_w, coil_w - fw.max(fd))
        } else {
            (over_coil, coil_use - h)
        };
        row(&fit_k, if over { over_word } else { format!("OK \u{b7} {} spare", frac(left)) }, if over { Tone::Danger } else { Tone::Accent })
    });
    v.extend(sq());
    v
}

/// The folded card's one line: blanks, the largest blank, the coil fit.
pub fn summary(rows: &[Row]) -> (String, Tone) {
    let find = |p: &str| rows.iter().find(|r| r.k.starts_with(p));
    let bl = find("Blanks this item");
    let big = rows.iter().find(|r| r.k.starts_with("Blank (each)") || r.k.starts_with("Largest blank"));
    // the classic reads only the "Coil fit" row: a machine's "Sheet fit" row adds nothing
    let fit = find("Coil fit");
    let parts: Vec<String> = [
        bl.filter(|b| b.v != "\u{2014}").map(|b| format!("{} {}", b.v, if b.v == "1" { "blank" } else { "blanks" })),
        big.map(|b| b.v.clone()),
        fit.map(|f| f.v.clone()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let tone = if fit.is_some_and(|f| f.v.contains("OVER") || f.v.contains("NOT BUILT") || f.v.contains("SEE NOTES")) {
        Tone::Danger
    } else {
        Tone::Plain
    };
    (parts.join(" \u{b7} "), tone)
}
