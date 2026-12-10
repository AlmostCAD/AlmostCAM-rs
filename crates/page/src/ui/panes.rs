//! The classic's panes (its `WIN` table, `winCols`, `winSplitDown`, `winSplitKey`, `winToggle`
//! and `winReset`): a tab's side panes have a width with limits, a splitter on their inner
//! edge (drag it, arrows move it 10 points and Shift 50, Home and End go to the limits, Enter
//! folds the pane, a double click puts it back to its default width) and a HIDE button that folds
//! the pane to a 28 point strip with a button that brings it back. The widths and folds are kept
//! in a file the program names (`Page::set_layout_file`), in the classic's own shape
//! (`{"v":1,"win":{"toLeft":{"size":300,"min":true}}}`), and RESET LAYOUT forgets them.
//!
//! Not built: the centre pane and the panes' own sections (library, items, computed, job table,
//! the Nest's sections) do not fold, and the windows' places are not kept between runs.

use super::Page;
use egui::{Id, Key, Modifiers, Rect, RichText, Role, Sense, Ui, WidgetInfo, vec2};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The width of a folded pane (the classic's `WIN_STRIP`).
pub const STRIP: f32 = 28.0;

/// Which side of the page a pane sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// One side pane (a row of the classic's `WIN` table).
#[derive(Debug, Clone, Copy)]
pub struct PaneDef {
    pub id: &'static str,
    pub title: &'static str,
    /// The words a reader hears after Minimize / Resize (the classic's `ar`).
    pub ar: &'static str,
    pub side: Side,
    pub def: f32,
    pub lo: f32,
    pub hi: f32,
}

pub const TO_LEFT: PaneDef = PaneDef { id: "toLeft", title: "FITTING LIBRARY \u{b7} JOB ITEMS", ar: "the fitting library and job items", side: Side::Left, def: 292.0, lo: 200.0, hi: 560.0 };
pub const TO_PROPS: PaneDef = PaneDef { id: "toProps", title: "SPECIFICATION", ar: "the specification panel", side: Side::Right, def: 340.0, lo: 280.0, hi: 720.0 };
pub const N_TOOLS: PaneDef = PaneDef { id: "nTools", title: "NEST TOOLS", ar: "the nest tools", side: Side::Left, def: 104.0, lo: 96.0, hi: 160.0 };
pub const N_INSP: PaneDef = PaneDef { id: "nInsp", title: "NEST INSPECTOR", ar: "the nest inspector", side: Side::Right, def: 330.0, lo: 240.0, hi: 640.0 };
pub const C_LIST: PaneDef = PaneDef { id: "cList", title: "PROGRAM LIST", ar: "the program list", side: Side::Left, def: 300.0, lo: 180.0, hi: 560.0 };

/// What the person set on a pane: its width, and whether it is folded.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PaneSt {
    pub size: Option<f32>,
    pub min: Option<bool>,
}

/// The panes' choices, the file they are kept in and what the last change asks of the keyboard.
#[derive(Debug, Default)]
pub struct Layout {
    win: BTreeMap<String, PaneSt>,
    file: Option<PathBuf>,
    /// Where the keyboard goes next: a pane (by id) and whether it is the strip's button.
    focus: Option<(&'static str, bool)>,
    /// The windows an opener asked for again (they come out of the tray).
    pub again: Vec<String>,
}

/// The widths a tab's side panes get on a screen `vw` wide, and the most each may be dragged to
/// (the classic's `winCols` and `winLim`).
#[derive(Debug, Clone, PartialEq)]
pub struct Cols {
    pub width: Vec<f32>,
    pub limit: Vec<f32>,
}

/// The classic's `winCols` for side panes: each width is its choice (else its default) held to its
/// limits; a folded pane is a strip; when the panes and the centre's own minimum do not fit, the
/// panes give way down to their minimum, in order.
pub fn cols(defs: &[PaneDef], st: &[PaneSt], vw: f32, centre_lo: f32) -> Cols {
    let mut sizes: Vec<f32> = defs.iter().zip(st).map(|(d, s)| s.size.unwrap_or(d.def).clamp(d.lo, d.hi)).collect();
    let folded: Vec<bool> = st.iter().map(|s| s.min == Some(true)).collect();
    let used = |sizes: &[f32]| -> f32 { sizes.iter().zip(&folded).map(|(s, f)| if *f { STRIP } else { *s }).sum() };
    let mut over = used(&sizes) - (vw - centre_lo);
    for (i, d) in defs.iter().enumerate() {
        if over <= 0.0 || folded[i] {
            continue;
        }
        let cut = over.min(sizes[i] - d.lo);
        sizes[i] -= cut;
        over -= cut;
    }
    // what each may grow to: what the others and the centre leave of the screen
    let limit = defs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let rest: f32 = defs.iter().enumerate().filter(|(j, _)| *j != i).map(|(j, _)| if folded[j] { STRIP } else { sizes[j] }).sum();
            d.lo.max(d.hi.min((vw - rest - centre_lo).floor()))
        })
        .collect();
    let width = sizes.iter().zip(&folded).map(|(s, f)| if *f { STRIP } else { *s }).collect();
    Cols { width, limit }
}

impl Layout {
    /// The layout kept in `file` (an unreadable or foreign file leaves the defaults).
    pub fn load(file: PathBuf) -> Self {
        let mut l = Layout { file: Some(file.clone()), ..Layout::default() };
        if let Some(v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            l.win = parse(&v);
        }
        l
    }

    pub fn st(&self, id: &str) -> PaneSt {
        self.win.get(id).copied().unwrap_or_default()
    }

    fn set(&mut self, id: &str, f: impl FnOnce(&mut PaneSt)) {
        f(self.win.entry(id.to_string()).or_default());
        self.save();
    }

    /// Whether a pane is folded to its strip.
    pub fn folded(&self, id: &str) -> bool {
        self.st(id).min == Some(true)
    }

    /// What is kept, in the classic's shape.
    pub fn to_json(&self) -> Value {
        let mut win = serde_json::Map::new();
        for (k, s) in &self.win {
            let mut o = serde_json::Map::new();
            if let Some(z) = s.size {
                o.insert("size".into(), json!(z.round()));
            }
            if let Some(m) = s.min {
                o.insert("min".into(), json!(m));
            }
            win.insert(k.clone(), Value::Object(o));
        }
        json!({"v": 1, "win": win})
    }

    fn save(&self) {
        if let Some(f) = &self.file {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            // the layout is a convenience: a file that cannot be written is not worth a message
            let _ = std::fs::write(f, self.to_json().to_string());
        }
    }

    /// RESET LAYOUT: every pane back to its default width and unfolded, the file forgotten.
    pub fn reset(&mut self) {
        self.win.clear();
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// The classic's `winLoad`: only numbers and booleans are taken, anything else is dropped.
pub fn parse(v: &Value) -> BTreeMap<String, PaneSt> {
    let mut out = BTreeMap::new();
    if v.get("v") != Some(&json!(1)) {
        return out;
    }
    let Some(w) = v.get("win").and_then(Value::as_object) else { return out };
    for (k, s) in w {
        let Some(o) = s.as_object() else { continue };
        let size = o.get("size").and_then(Value::as_f64).filter(|z| z.is_finite()).map(|z| z.round() as f32);
        let min = o.get("min").and_then(Value::as_bool);
        out.insert(k.clone(), PaneSt { size, min });
    }
    out
}

/// Title case of an all-capitals title, the way the classic words "Restore ...".
fn sentence(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| format!("{f}{}", c.as_str().to_lowercase())).unwrap_or_default()
}

impl Page {
    /// Where the panes' widths and folds are kept (and read from now).
    pub fn set_layout_file(&mut self, file: PathBuf) {
        self.lay = Layout::load(file);
    }

    /// The widths of a tab's side panes on the screen's width now.
    pub(super) fn pane_cols(&self, ui: &Ui, defs: &[PaneDef], centre_lo: f32) -> Cols {
        let st: Vec<PaneSt> = defs.iter().map(|d| self.lay.st(d.id)).collect();
        cols(defs, &st, ui.available_width(), centre_lo)
    }

    /// A side pane: its HIDE button and splitter around `add`, or its strip when it is folded.
    pub(super) fn pane(&mut self, ui: &mut Ui, def: &PaneDef, c: &Cols, i: usize, add: impl FnOnce(&mut Page, &mut Ui)) {
        let width = c.width[i];
        let salt = format!("jd-pane-{}", def.id);
        let panel = match def.side {
            Side::Left => egui::Panel::left(salt.clone()),
            Side::Right => egui::Panel::right(salt.clone()),
        };
        if self.lay.folded(def.id) {
            let (glyph, hint) = match def.side {
                Side::Left => (">", "Show"),
                Side::Right => ("<", "Show"),
            };
            panel.exact_size(STRIP).resizable(false).show(ui, |ui| {
                let aria = format!("Restore {}", sentence(def.title));
                let r = ui.button(glyph).on_hover_text(format!("{hint} {}", def.title.to_lowercase()));
                let a = aria.clone();
                r.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                if self.lay.focus == Some((def.id, true)) {
                    self.lay.focus = None;
                    r.request_focus();
                }
                if r.clicked() {
                    self.fold(def, false);
                }
            });
            return;
        }
        let out = panel.exact_size(width).resizable(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(def.title).small().strong());
                let r = ui.button(RichText::new("HIDE").small()).on_hover_text(format!("Fold {} to a strip", def.ar));
                let a = format!("Minimize {}", def.ar);
                r.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                if self.lay.focus == Some((def.id, false)) {
                    self.lay.focus = None;
                    r.request_focus();
                }
                if r.clicked() {
                    self.fold(def, true);
                }
            });
            add(self, ui);
        });
        self.splitter(ui, def, out.response.rect, c.limit[i], width);
    }

    /// Folds a pane to its strip or opens it again; the keyboard follows it and a reader is told.
    fn fold(&mut self, def: &PaneDef, min: bool) {
        self.lay.set(def.id, |s| s.min = Some(min));
        self.lay.focus = Some((def.id, min));
        let what = if min { "folded to a strip" } else { "shown again" };
        self.live.announce(&format!("{} {what}", sentence(def.ar)), false);
    }

    /// The splitter on a pane's inner edge.
    fn splitter(&mut self, ui: &mut Ui, def: &PaneDef, rect: Rect, limit: f32, now: f32) {
        let edge = match def.side {
            Side::Left => Rect::from_min_max(rect.right_top() - vec2(6.0, 0.0), rect.right_bottom()),
            Side::Right => Rect::from_min_max(rect.left_top(), rect.left_bottom() + vec2(6.0, 0.0)),
        };
        let id = Id::unique(("jd-split", def.id));
        let r = ui.interact(edge, id, Sense::click_and_drag());
        let aria = format!("Resize {}", def.ar);
        r.widget_info(move || WidgetInfo::slider(true, f64::from(now.round()), aria.clone()));
        if r.hovered() || r.dragged() {
            ui.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let grow = match def.side {
            Side::Left => 1.0,
            Side::Right => -1.0,
        };
        let mut want: Option<f32> = None;
        if r.dragged()
            && let Some(p) = r.interact_pointer_pos()
        {
            let w = match def.side {
                Side::Left => p.x - rect.left(),
                Side::Right => rect.right() - p.x,
            };
            want = Some(w.clamp(def.lo, limit));
        }
        if r.double_clicked() {
            self.lay.set(def.id, |s| s.size = None);
            return;
        }
        // the keys, while the splitter has the keyboard
        let ctx = ui.ctx().clone();
        if ctx.memory(|m| m.has_focus(id)) {
            ctx.memory_mut(|m| {
                m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..egui::EventFilter::default() });
            });
            let (left, right, shift, home, end, enter) = ui.input_mut(|i| {
                let shift = i.modifiers.shift;
                let any = Modifiers::NONE;
                let sh = Modifiers::SHIFT;
                (
                    i.consume_key(any, Key::ArrowLeft) | i.consume_key(sh, Key::ArrowLeft),
                    i.consume_key(any, Key::ArrowRight) | i.consume_key(sh, Key::ArrowRight),
                    shift,
                    i.consume_key(any, Key::Home),
                    i.consume_key(any, Key::End),
                    i.consume_key(any, Key::Enter),
                )
            });
            let step = if shift { 50.0 } else { 10.0 };
            if enter {
                self.fold(def, true);
                return;
            }
            if home {
                want = Some(def.lo);
            } else if end {
                want = Some(limit);
            } else if left || right {
                let dv = if right { step } else { -step } * grow;
                want = Some((now + dv).clamp(def.lo, limit));
            }
        }
        if let Some(w) = want
            && (w - now).abs() >= 1.0
        {
            // a drag writes the file once, when it is let go
            if r.dragged() {
                self.lay.win.entry(def.id.to_string()).or_default().size = Some(w);
            } else {
                self.lay.set(def.id, |s| s.size = Some(w));
            }
        }
        if r.drag_stopped() {
            self.lay.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> PaneSt {
        PaneSt::default()
    }

    #[test]
    fn panes_take_their_defaults_when_the_screen_is_wide() {
        let c = cols(&[TO_LEFT, TO_PROPS], &[none(), none()], 1600.0, 520.0);
        assert_eq!(c.width, vec![292.0, 340.0]);
    }

    #[test]
    fn a_narrow_screen_makes_the_panes_give_way_before_the_centre() {
        let c = cols(&[TO_LEFT, TO_PROPS], &[none(), none()], 1000.0, 520.0);
        assert!(c.width[0] + c.width[1] + 520.0 <= 1000.0 + 0.5, "{c:?}");
        assert!(c.width[0] >= TO_LEFT.lo && c.width[1] >= TO_PROPS.lo);
    }

    #[test]
    fn a_folded_pane_is_a_strip_and_its_room_goes_to_the_others() {
        let folded = PaneSt { size: None, min: Some(true) };
        let c = cols(&[TO_LEFT, TO_PROPS], &[folded, none()], 1000.0, 520.0);
        assert_eq!(c.width[0], STRIP);
        let open = cols(&[TO_LEFT, TO_PROPS], &[none(), none()], 1000.0, 520.0);
        assert!(c.limit[1] > open.limit[1]);
    }

    #[test]
    fn a_stored_width_is_held_to_the_panes_limits() {
        let wide = PaneSt { size: Some(5000.0), min: None };
        let c = cols(&[TO_LEFT], &[wide], 3000.0, 520.0);
        assert_eq!(c.width[0], TO_LEFT.hi);
        let thin = PaneSt { size: Some(3.0), min: None };
        assert_eq!(cols(&[TO_LEFT], &[thin], 3000.0, 520.0).width[0], TO_LEFT.lo);
    }

    #[test]
    fn the_file_keeps_only_numbers_and_booleans() {
        let v = json!({"v": 1, "win": {"toLeft": {"size": 310.4, "min": true}, "toProps": {"size": "wide", "min": 3}, "x": 7}});
        let m = parse(&v);
        assert_eq!(m["toLeft"], PaneSt { size: Some(310.0), min: Some(true) });
        assert_eq!(m["toProps"], PaneSt::default());
        assert!(!m.contains_key("x"));
        assert!(parse(&json!({"v": 2, "win": {"toLeft": {"size": 300}}})).is_empty());
    }
}
