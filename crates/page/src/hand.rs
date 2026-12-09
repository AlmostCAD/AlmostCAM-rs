//! The Nest tab's hand changes: a part moved, turned, mirrored, aligned or sent to another
//! sheet, with UNDO and REDO and the engine's refusals, the way the classic page does them
//! (`index.html`: `mutateLayout`, `nudgeSel`, `rotateSel`, `mirrorSel`, `alignSel`,
//! `sendSelTo`, `pushUndo`, `undo`, `redo`, `moveOrder`, `nestRefusal`, `startPartDrag`,
//! `simTick`).
//!
//! The hand layout is the job's own `layout` (what the classic posts to the engine with
//! the job): the engine lays every piece where the layout says and refuses a layout it
//! cannot cut. Nothing here draws: a person at the window, a script and a test all change
//! the nest through `Session`, and the Cut Programs follow because they are made from the
//! same job.

use crate::cut::{js_round, num};
use crate::nest::{self, Coil, NestView, Part, compute_ex};
use crate::takeoff::Takeoff;
use crate::units::frac;
use almostcam_engine::Standards;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The classic's layout: `{ <pid>: {sheet, x, y, rot, base, flip, fbase}, sep: {...} }`.
pub type Layout = Map<String, Value>;
/// The order the parts of each sheet are cut in, by sheet.
pub type Order = BTreeMap<usize, Vec<String>>;

/// The most steps UNDO keeps (the classic keeps 40).
const STACK: usize = 40;
/// How long a refusal stays in the line under the bar and on the sheet, in seconds.
pub const FLASH_SECS: f64 = 9.0;

/// The nearest sixteenth (the classic `snap16`).
pub fn snap16(v: f64) -> f64 {
    js_round(v * 16.0) / 16.0
}

/// One step UNDO can go back to: the layout (none while the nest is the engine's own) and the
/// cut order.
#[derive(Debug, Clone, PartialEq)]
pub struct Snap {
    pub layout: Option<Layout>,
    pub order: Order,
    /// The sketch drawn on the sheets (`cadEnts`), which UNDO takes back with the rest.
    pub cad: Option<Value>,
}

/// Where a refused move put a part, and the nearest clear spot for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub sheet: usize,
    pub name: String,
    /// The part's outline where it was put, in sheet inches.
    pub pts: Vec<(f64, f64)>,
    /// Where it was put (the box's corner) and its size there.
    pub at: (f64, f64),
    pub size: (f64, f64),
    /// The nearest clear spot (the box's corner), when there is one.
    pub room: Option<(f64, f64)>,
}

/// What a refusal says: the sentence with the parts named as the sheet names them, the part's
/// ghost and the line about the nearest clear spot.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub text: String,
    pub ghost: Option<Refused>,
    pub say: Option<String>,
}

/// The torch simulation: playing, how far it has gone along the cut path, and how fast.
#[derive(Debug, Clone, PartialEq)]
pub struct Sim {
    pub playing: bool,
    pub dist: f64,
    /// 1, 10 or 50 times.
    pub speed: u32,
    acc: f64,
}

impl Default for Sim {
    fn default() -> Self {
        Self {
            playing: false,
            dist: 0.0,
            speed: 10,
            acc: 0.0,
        }
    }
}

/// The classic's timer ticks every 50 ms.
const TICK: f64 = 0.05;

impl Sim {
    /// Inches the torch goes in one tick at `feed` (inches a minute).
    pub fn rate(&self, feed: f64) -> f64 {
        feed / 60.0 * TICK * f64::from(self.speed)
    }

    /// One tick (the classic `simTick`): on to the end of the path, then it stops there.
    pub fn tick(&mut self, feed: f64, total: f64) {
        let rate = self.rate(feed);
        if !self.playing || rate <= 0.0 {
            return;
        }
        let nd = self.dist + rate;
        if nd >= total {
            self.dist = total;
            self.playing = false;
        } else {
            self.dist = nd;
        }
    }

    /// `secs` of time gone by: a tick for each 50 ms.
    pub fn advance(&mut self, secs: f64, feed: f64, total: f64) {
        if !self.playing {
            self.acc = 0.0;
            return;
        }
        self.acc += secs;
        while self.acc >= TICK && self.playing {
            self.acc -= TICK;
            self.tick(feed, total);
        }
    }

    /// SIMULATE / PAUSE: a cut path that has been run to its end starts over.
    pub fn toggle(&mut self, total: f64) {
        let done = self.dist >= total - 0.01;
        self.playing = !self.playing;
        if done {
            self.dist = 0.0;
        }
    }

    /// Back to the start, stopped (a new order, a new nest).
    pub fn reset(&mut self) {
        self.dist = 0.0;
        self.playing = false;
        self.acc = 0.0;
    }

    /// The speed buttons.
    pub const SPEEDS: [u32; 3] = [1, 10, 50];
}

/// The line under SIMULATE (the classic `simText`).
pub fn sim_text(sim: &Sim, total: f64, feed: f64) -> String {
    let dist = sim.dist.min(total);
    let mut s = format!(
        "{}\" of {}\" cut path \u{b7} ",
        js_round(dist),
        js_round(total)
    );
    if feed > 0.0 {
        let left = (total - dist) / feed;
        s += &if sim.playing {
            format!("{left:.1} min of torch time left")
        } else if dist > 0.0 {
            "paused".to_string()
        } else {
            format!("F{} \u{b7} ready", js_round(feed))
        };
    } else {
        s += "no feed set for this gauge";
    }
    s
}

/// A line the sheet draws to show what a part lined up with while it was dragged.
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub sheet: usize,
    /// A vertical line at this x (`v`) or a horizontal one at this y (`h`), between `a` and `b`.
    pub v: Option<f64>,
    pub h: Option<f64>,
    pub a: f64,
    pub b: f64,
}

/// A hand change.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// An arrow key: sixteenths (or an inch with Shift), as dx and dy.
    Nudge(f64, f64),
    /// ROTATE 90 (R).
    Rotate,
    Mirror,
    AlignLeft,
    AlignTop,
    /// SEND TO sheet n (a sheet one past the last is a new one).
    Send(usize),
    /// Parts put down where they were dragged to: pid, x, y.
    Place(Vec<(String, f64, f64)>),
}

/// The Nest tab's state apart from the window: the nest as the engine made it, the parts
/// picked, the cut order, UNDO and REDO, the engine's last refusal, the torch simulation.
#[derive(Debug, Clone, Default)]
pub struct Session {
    pub view: Option<NestView>,
    pub(crate) key: String,
    base_key: String,
    pub(crate) last_good: Option<NestView>,
    /// The engine's refusal of the current job.
    pub err: String,
    /// The sheet the inspector speaks of.
    pub act: usize,
    /// The parts picked (their ids).
    pub sel: Vec<String>,
    /// The order the parts are cut in, by sheet, when the person moved one.
    pub order: Order,
    pub undo: Vec<Snap>,
    pub redo: Vec<Snap>,
    /// The words under the bar after a refused move (the classic `nestFlash`), the part where it
    /// was put and how many seconds are left to show them.
    pub flash: String,
    pub refused: Option<Refused>,
    flash_left: f64,
    pub sim: Sim,
}

/// The parts of a view, each with its sheet, in the order the sheets list them.
fn part_list(view: &NestView) -> Vec<(usize, &Part)> {
    view.sheets
        .iter()
        .flat_map(|s| s.parts.iter().map(move |p| (s.index, p)))
        .collect()
}

fn entry(sheet: usize, x: f64, y: f64, rot: f64, flip: bool) -> Value {
    json!({"sheet": sheet, "x": x, "y": y, "rot": rot, "base": rot, "flip": i32::from(flip), "fbase": i32::from(flip)})
}

/// The job's layout, or one made of where the engine put every part (the classic `ensureLayout`).
pub fn ensure_layout(t: &Takeoff, view: &NestView) -> Layout {
    if let Some(Value::Object(l)) = t.kept_ui.get("layout") {
        return l.clone();
    }
    let mut lay = Layout::new();
    lay.insert("sep".into(), json!({}));
    for (sheet, p) in part_list(view) {
        if !p.pid.is_empty() {
            lay.insert(
                p.pid.clone(),
                entry(sheet, p.bbox[0], p.bbox[1], p.rot, p.flip),
            );
        }
    }
    lay
}

fn get(l: &Layout, pid: &str, k: &str) -> f64 {
    l.get(pid).and_then(|e| e.get(k)).map_or(0.0, |v| match v {
        Value::Bool(b) => f64::from(u8::from(*b)),
        other => num(other),
    })
}

fn set(l: &mut Layout, pid: &str, k: &str, v: f64) {
    if let Some(Value::Object(e)) = l.get_mut(pid) {
        e.insert(k.into(), json!(v));
    }
}

/// An arrow key (the classic `nudgeSel`): the part moves a sixteenth or an inch, and stays inside
/// the sheet's margin and the coil.
pub fn nudge(l: &mut Layout, sel: &[String], d: (f64, f64), view: &NestView, c: &Coil) {
    let pm = part_list(view);
    for pid in sel {
        let Some((_, p)) = pm.iter().find(|(_, p)| &p.pid == pid) else {
            continue;
        };
        if !l.contains_key(pid) {
            continue;
        }
        let (x, y) = (get(l, pid, "x"), get(l, pid, "y"));
        set(l, pid, "x", c.side.max(snap16(x + d.0)));
        set(l, pid, "y", c.lo.max((c.hi - p.h()).min(snap16(y + d.1))));
    }
}

/// ROTATE 90 (the classic `rotateSel`): a quarter turn more, kept across the coil.
pub fn rotate(l: &mut Layout, sel: &[String], view: &NestView, c: &Coil) {
    let pm = part_list(view);
    for pid in sel {
        if !l.contains_key(pid) {
            continue;
        }
        set(l, pid, "rot", (get(l, pid, "rot") + 90.0) % 360.0);
        if let Some((_, p)) = pm.iter().find(|(_, p)| &p.pid == pid) {
            let y = get(l, pid, "y");
            set(l, pid, "y", c.lo.max((c.hi - p.w()).min(y)));
        }
    }
}

/// MIRROR (the classic `mirrorSel`).
pub fn mirror(l: &mut Layout, sel: &[String]) {
    for pid in sel {
        if l.contains_key(pid) {
            let on = get(l, pid, "flip") != 0.0;
            set(l, pid, "flip", if on { 0.0 } else { 1.0 });
        }
    }
}

/// ALIGN LEFT / TOP (the classic `alignSel`): every part picked goes to the smallest x (or y).
pub fn align(l: &mut Layout, sel: &[String], left: bool) {
    let k = if left { "x" } else { "y" };
    let vals: Vec<f64> = sel
        .iter()
        .filter(|p| l.contains_key(*p))
        .map(|p| get(l, p, k))
        .collect();
    let Some(m) = vals.into_iter().reduce(f64::min) else {
        return;
    };
    for pid in sel {
        set(l, pid, k, m);
    }
}

/// SEND TO a sheet (the classic `sendSelTo`): the parts picked go in a row after what is on that
/// sheet, against the coil's edge.
pub fn send(l: &mut Layout, sel: &[String], si: usize, view: &NestView, c: &Coil) {
    let pm = part_list(view);
    let mut x = pm
        .iter()
        .filter(|(sh, p)| *sh == si && !sel.contains(&p.pid))
        .map(|(_, p)| p.bbox[2] + c.gap)
        .reduce(f64::max)
        .unwrap_or(c.side);
    for pid in sel {
        if !l.contains_key(pid) {
            continue;
        }
        set(l, pid, "sheet", si as f64);
        set(l, pid, "x", snap16(c.side.max(x)));
        set(l, pid, "y", c.lo);
        x += pm
            .iter()
            .find(|(_, p)| &p.pid == pid)
            .map_or(10.0, |(_, p)| p.w())
            + c.gap;
    }
}

/// The part's outline and size once it is turned `delta` degrees and (maybe) mirrored, as the
/// classic draws it before the engine has answered (`effParts`, `rotLocal`): outline relative to
/// the part's own corner.
fn turned(p: &Part, delta: f64, flip: bool) -> (Vec<(f64, f64)>, f64, f64) {
    let (w, h) = (p.w(), p.h());
    let d = ((delta % 360.0) + 360.0) % 360.0;
    let rot = |x: f64, y: f64| -> (f64, f64) {
        if d == 90.0 {
            (h - y, x)
        } else if d == 180.0 {
            (w - x, h - y)
        } else if d == 270.0 {
            (y, w - x)
        } else {
            (x, y)
        }
    };
    let mut pts: Vec<(f64, f64)> = p
        .pts
        .iter()
        .map(|q| rot(q.0 - p.bbox[0], q.1 - p.bbox[1]))
        .collect();
    let (mut nw, mut nh) = (w, h);
    if d == 90.0 || d == 270.0 {
        (nw, nh) = (h, w);
    }
    if flip {
        pts = pts.into_iter().map(|q| (nw - q.0, q.1)).collect();
    }
    (pts, nw, nh)
}

/// What the engine's refusal says, and where the refused part was put (the classic `nestRefusal`):
/// the parts the sentence names are named as the sheet names them, and the nearest clear spot is
/// found against the other parts' boxes and the part gap.
pub fn refusal(msg: &str, prev: &NestView, before: &Layout, after: &Layout) -> Refusal {
    let mut text = msg.to_string();
    let pm = part_list(prev);
    let mut names: Vec<&(usize, &Part)> = pm
        .iter()
        .filter(|(_, p)| !p.engine_name.is_empty())
        .collect();
    names.sort_by_key(|(_, p)| std::cmp::Reverse(p.engine_name.len()));
    for (_, p) in names {
        text = text.replace(&p.engine_name, &p.name);
    }
    let moved: Vec<&(usize, &Part)> = pm
        .iter()
        .filter(|(_, p)| {
            let (a, b) = (after.get(&p.pid), before.get(&p.pid));
            a.is_some()
                && b.is_some()
                && (["x", "y", "rot", "flip", "sheet"])
                    .iter()
                    .any(|k| (get(after, &p.pid, k) - get(before, &p.pid, k)).abs() > 0.0)
        })
        .collect();
    if moved.is_empty() {
        return Refusal {
            text,
            ghost: None,
            say: None,
        };
    }
    let named = moved
        .iter()
        .filter_map(|m| text.find(&m.1.name).map(|at| (at, m)))
        .min_by_key(|(at, _)| *at)
        .map(|(_, m)| m);
    let lead = named.unwrap_or(&moved[0]);
    let p = lead.1;
    let (delta, flip_now) = (
        get(after, &p.pid, "rot") - p.rot,
        get(after, &p.pid, "flip") != 0.0,
    );
    let (pts, w, h) = turned(p, delta, flip_now != p.flip);
    let at = (get(after, &p.pid, "x"), get(after, &p.pid, "y"));
    let sheet = get(after, &p.pid, "sheet") as usize;
    let pts: Vec<(f64, f64)> = pts.iter().map(|q| (q.0 + at.0, q.1 + at.1)).collect();
    let mut ghost = Refused {
        sheet,
        name: p.name.clone(),
        pts,
        at,
        size: (w, h),
        room: None,
    };
    let Some(c) = prev.coil else {
        return Refusal {
            text,
            ghost: Some(ghost),
            say: None,
        };
    };
    let others: Vec<&Part> = pm
        .iter()
        .filter(|(sh, o)| *sh == sheet && !moved.iter().any(|m| m.1.pid == o.pid))
        .map(|(_, o)| *o)
        .collect();
    let g = c.gap;
    let up = |v: f64| (v * 16.0 - 1e-6).ceil() / 16.0;
    let dn = |v: f64| (v * 16.0 + 1e-6).floor() / 16.0;
    let e = 1e-6;
    let legal = |x: f64, y: f64| {
        x >= c.side - e
            && x + w <= c.cap + e
            && y >= c.lo - e
            && y + h <= c.hi + e
            && others.iter().all(|o| {
                x >= o.bbox[2] + g - e
                    || x + w <= o.bbox[0] - g + e
                    || y >= o.bbox[3] + g - e
                    || y + h <= o.bbox[1] - g + e
            })
    };
    let mut xs = vec![c.side, at.0];
    let mut ys = vec![c.lo, at.1];
    for o in &others {
        xs.push(up(o.bbox[2] + g));
        xs.push(dn(o.bbox[0] - g - w));
        ys.push(up(o.bbox[3] + g));
        ys.push(dn(o.bbox[1] - g - h));
    }
    let mut best: Option<(f64, f64, f64)> = None;
    for &x in &xs {
        for &y in &ys {
            if !legal(x, y) {
                continue;
            }
            let d = (x - at.0).hypot(y - at.1);
            if best.is_none_or(|b| d < b.2) {
                best = Some((x, y, d));
            }
        }
    }
    let say = if let Some((x, y, _)) = best {
        let (dx, dy) = (x - at.0, y - at.1);
        let mut part = Vec::new();
        if dx.abs() > 1e-6 {
            part.push(format!(
                "{} {}",
                frac(dx.abs()),
                if dx > 0.0 { "right" } else { "left" }
            ));
        }
        if dy.abs() > 1e-6 {
            part.push(format!(
                "{} {}",
                frac(dy.abs()),
                if dy > 0.0 { "down" } else { "up" }
            ));
        }
        ghost.room = Some((x, y));
        format!(
            "The nearest clear spot for {} is {} from where you put it (green dashes).",
            ghost.name,
            if part.is_empty() {
                "where it was".to_string()
            } else {
                part.join(" and ")
            }
        )
    } else {
        format!(
            "There is no clear spot for {} on sheet {} \u{2014} SEND TO another sheet, or turn it.",
            ghost.name,
            sheet + 1
        )
    };
    Refusal {
        text,
        ghost: Some(ghost),
        say: Some(say),
    }
}

/// Where parts dragged by (dx, dy) land (the classic `startPartDrag`): a part alone is snapped to
/// the grid (or the sixteenth) and pulled to line up with another part's edge or middle when
/// within 3/32"; several move together. The lines it lined up with are returned too.
pub fn drag_to(
    view: &NestView,
    c: &Coil,
    sel: &[String],
    origs: &[(String, f64, f64)],
    d: (f64, f64),
    grid: Option<f64>,
) -> (Vec<(String, f64, f64)>, Vec<Guide>) {
    let snap_g = |v: f64| match grid {
        Some(g) if g > 0.0 => js_round(v / g) * g,
        _ => snap16(v),
    };
    let pm = part_list(view);
    let find = |pid: &str| pm.iter().find(|(_, p)| p.pid == pid);
    let mut out = Vec::new();
    let mut guides = Vec::new();
    if let [pid] = sel
        && let Some((o, sheet, pp)) = origs
            .iter()
            .find(|o| &o.0 == pid)
            .and_then(|o| find(pid).map(|(s, p)| (o, *s, *p)))
    {
        let mut nx = c.side.max(snap_g(o.1 + d.0));
        let mut ny = c.lo.max((c.hi - pp.h()).min(snap_g(o.2 + d.1)));
        let tol = 0.09;
        let mut best_x: Option<(f64, f64, f64, &Part)> = None;
        let mut best_y: Option<(f64, f64, f64, &Part)> = None;
        for (_, q) in pm.iter().filter(|(s, q)| *s == sheet && &q.pid != pid) {
            for qx in [q.bbox[0], q.bbox[2], q.bbox[0] + q.w() / 2.0] {
                for xx in [nx, nx + pp.w(), nx + pp.w() / 2.0] {
                    let dd = (xx - qx).abs();
                    if dd < tol && best_x.is_none_or(|b| dd < b.0) {
                        best_x = Some((dd, qx - xx, qx, q));
                    }
                }
            }
            for qy in [q.bbox[1], q.bbox[3], q.bbox[1] + q.h() / 2.0] {
                for yy in [ny, ny + pp.h(), ny + pp.h() / 2.0] {
                    let dd = (yy - qy).abs();
                    if dd < tol && best_y.is_none_or(|b| dd < b.0) {
                        best_y = Some((dd, qy - yy, qy, q));
                    }
                }
            }
        }
        if let Some((_, shift, v, q)) = best_x {
            nx = c.side.max(nx + shift);
            guides.push(Guide {
                sheet,
                v: Some(v),
                h: None,
                a: ny.min(q.bbox[1]) - 1.5,
                b: (ny + pp.h()).max(q.bbox[3]) + 1.5,
            });
        }
        if let Some((_, shift, h, q)) = best_y {
            ny = c.lo.max((c.hi - pp.h()).min(ny + shift));
            guides.push(Guide {
                sheet,
                v: None,
                h: Some(h),
                a: nx.min(q.bbox[0]) - 1.5,
                b: (nx + pp.w()).max(q.bbox[2]) + 1.5,
            });
        }
        out.push((pid.clone(), nx, ny));
    } else {
        for pid in sel {
            let Some(o) = origs.iter().find(|o| &o.0 == pid) else {
                continue;
            };
            let h = find(pid).map_or(1.0, |(_, p)| p.h());
            out.push((
                pid.clone(),
                c.side.max(snap_g(o.1 + d.0)),
                c.lo.max((c.hi - h).min(snap_g(o.2 + d.1))),
            ));
        }
    }
    (out, guides)
}

/// The cut order kept in the job (the classic keeps `cutOrder` in the job file).
fn order_json(o: &Order) -> Value {
    Value::Object(
        o.iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect::<Map<_, _>>(),
    )
}

/// The cut order a job was saved with.
pub fn order_of(t: &Takeoff) -> Order {
    let mut out = Order::new();
    if let Some(Value::Object(o)) = t.kept_ui.get("cutOrder") {
        for (k, v) in o {
            if let (Ok(si), Some(a)) = (k.parse::<usize>(), v.as_array()) {
                out.insert(
                    si,
                    a.iter()
                        .filter_map(|p| p.as_str().map(str::to_string))
                        .collect(),
                );
            }
        }
    }
    out
}

fn store_order(t: &mut Takeoff, o: &Order) {
    if o.is_empty() {
        t.kept_ui.remove("cutOrder");
    } else {
        t.kept_ui.insert("cutOrder".into(), order_json(o));
    }
}

fn layout_in(t: &Takeoff) -> Option<Layout> {
    match t.kept_ui.get("layout") {
        Some(Value::Object(l)) => Some(l.clone()),
        _ => None,
    }
}

fn store_layout(t: &mut Takeoff, l: Option<&Layout>) {
    match l {
        Some(l) => {
            t.kept_ui.insert("layout".into(), Value::Object(l.clone()));
        }
        None => {
            t.kept_ui.remove("layout");
        }
    }
}

impl Session {
    /// A flash of words for FLASH_SECS seconds.
    fn flash_words(&mut self, text: String, ghost: Option<Refused>) {
        self.flash = text;
        self.refused = ghost;
        self.flash_left = FLASH_SECS;
    }

    /// `secs` gone by: the refusal fades after nine seconds.
    pub fn age(&mut self, secs: f64) {
        if self.flash.is_empty() {
            return;
        }
        self.flash_left -= secs;
        if self.flash_left <= 0.0 {
            self.flash.clear();
            self.refused = None;
        }
    }

    /// The job has a layout made by hand (RE-NEST AUTO is offered).
    pub fn has_layout(t: &Takeoff) -> bool {
        t.kept_ui.get("layout").is_some_and(|v| !v.is_null())
    }

    /// The nest of the job made again when the job changed, as the classic page asks the engine
    /// after every change. True when the job itself changed (the parts picked and the steps to
    /// undo are gone).
    pub fn sync(&mut self, t: &mut Takeoff, std: &Standards) -> bool {
        t.sync_hand();
        let base = t.hand_base_key();
        let mut reset = false;
        if self.view.is_some() && self.base_key != base {
            self.sel.clear();
            self.undo.clear();
            self.redo.clear();
            self.refused = None;
            self.flash.clear();
            self.sim.reset();
            reset = true;
        }
        self.base_key = base;
        if reset || self.view.is_none() {
            self.order = order_of(t);
        }
        let key = serde_json::to_string(&t.job_payload()).unwrap_or_default();
        if self.view.is_some() && self.key == key {
            return reset;
        }
        self.key = key;
        self.recompute(t, std);
        reset
    }

    fn accept(&mut self, t: &mut Takeoff, v: NestView) {
        // the sheets the engine answered with are the ones the layout names, from the first
        if let Some(mut l) = layout_in(t) {
            let mut changed = false;
            for (sheet, p) in part_list(&v) {
                if let Some(Value::Object(e)) = l.get_mut(&p.pid) {
                    for (k, want) in [
                        ("base", p.rot),
                        ("fbase", f64::from(u8::from(p.flip))),
                        ("sheet", sheet as f64),
                    ] {
                        if e.get(k).map(num) != Some(want) {
                            e.insert(k.into(), json!(want));
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                store_layout(t, Some(&l));
                self.key = serde_json::to_string(&t.job_payload()).unwrap_or_default();
            }
        }
        self.err.clear();
        self.last_good = Some(v.clone()).filter(|v| !v.sheets.is_empty());
        self.view = Some(v);
    }

    fn recompute(&mut self, t: &mut Takeoff, std: &Standards) {
        for _ in 0..4 {
            match compute_ex(t, std) {
                Ok(v) => return self.accept(t, v),
                Err(r) if r.nest && layout_in(t).is_some() => {
                    let prev = self.view.clone().unwrap_or_default();
                    if let Some(snap) = self.undo.last().cloned() {
                        // a move the machine cannot cut: say where, and take it back
                        let after = layout_in(t).unwrap_or_default();
                        let before = snap.layout.clone().unwrap_or_default();
                        let rf = refusal(&r.message, &prev, &before, &after);
                        self.undo_step(t);
                        let mut text = format!("{} \u{2014} move undone.", rf.text);
                        if let Some(say) = &rf.say {
                            text += &format!(" {say}");
                        }
                        self.flash_words(
                            text,
                            rf.ghost.map(|mut g| {
                                if g.room.is_none() {
                                    g.room = None;
                                }
                                g
                            }),
                        );
                    } else {
                        let rf = refusal(&r.message, &prev, &Layout::new(), &Layout::new());
                        store_layout(t, None);
                        self.flash_words(
                            format!("{} \u{2014} re-nested automatically", rf.text),
                            None,
                        );
                    }
                    self.key = serde_json::to_string(&t.job_payload()).unwrap_or_default();
                }
                Err(r) => {
                    self.err = r.message;
                    let mut v = self.last_good.clone().unwrap_or_default();
                    v.stale = !v.sheets.is_empty();
                    self.view = Some(v);
                    return;
                }
            }
        }
    }

    fn snap_of(&self, t: &Takeoff, layout: Option<Layout>) -> Snap {
        Snap {
            layout,
            order: self.order.clone(),
            cad: t.kept_ui.get("cadEnts").cloned(),
        }
    }

    /// Remember where things are before a change (the classic `pushUndo`).
    fn push_undo(&mut self, t: &Takeoff, layout: Option<Layout>) {
        let s = self.snap_of(t, layout);
        let keep = self.undo.len().saturating_sub(STACK - 1);
        self.undo.drain(..keep);
        self.undo.push(s);
        self.redo.clear();
    }

    fn restore(&mut self, t: &mut Takeoff, s: Snap) {
        store_layout(t, s.layout.as_ref());
        store_order(t, &s.order);
        self.order = s.order;
        match s.cad {
            Some(c) => {
                t.kept_ui.insert("cadEnts".into(), c);
            }
            None => {
                t.kept_ui.remove("cadEnts");
            }
        }
    }

    /// One step back, the state it left going to REDO (the classic `undo`, before it asks the
    /// engine again).
    fn undo_step(&mut self, t: &mut Takeoff) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        let cur = Snap {
            layout: layout_in(t),
            order: self.order.clone(),
            cad: t.kept_ui.get("cadEnts").cloned(),
        };
        self.restore(t, prev);
        let keep = self.redo.len().saturating_sub(STACK - 1);
        self.redo.drain(..keep);
        self.redo.push(cur);
        true
    }

    /// UNDO (Ctrl+Z).
    pub fn do_undo(&mut self, t: &mut Takeoff, std: &Standards) {
        if self.undo_step(t) {
            self.sync(t, std);
        }
    }

    /// REDO (Ctrl+Y).
    pub fn do_redo(&mut self, t: &mut Takeoff, std: &Standards) {
        let Some(nxt) = self.redo.pop() else {
            return;
        };
        let cur = Snap {
            layout: layout_in(t),
            order: self.order.clone(),
            cad: t.kept_ui.get("cadEnts").cloned(),
        };
        self.restore(t, nxt);
        let keep = self.undo.len().saturating_sub(STACK - 1);
        self.undo.drain(..keep);
        self.undo.push(cur);
        self.sync(t, std);
    }

    /// A hand change to the parts picked (the classic `mutateLayout`): the layout is made from
    /// the engine's own nest when the job has none, the change is remembered for UNDO, and the
    /// engine is asked again. Does nothing when nothing is picked or the coil is not known yet.
    pub fn change(&mut self, t: &mut Takeoff, std: &Standards, op: &Op) {
        let Some(view) = self.view.clone() else {
            return;
        };
        let Some(c) = view.coil else {
            return;
        };
        let sel = self.sel.clone();
        let needs = match op {
            Op::AlignLeft | Op::AlignTop => sel.len() >= 2,
            Op::Place(p) => !p.is_empty(),
            _ => !sel.is_empty(),
        };
        if !needs {
            return;
        }
        let lay = ensure_layout(t, &view);
        self.push_undo(t, Some(lay.clone()));
        let mut l = lay;
        match op {
            Op::Nudge(dx, dy) => nudge(&mut l, &sel, (*dx, *dy), &view, &c),
            Op::Rotate => rotate(&mut l, &sel, &view, &c),
            Op::Mirror => mirror(&mut l, &sel),
            Op::AlignLeft => align(&mut l, &sel, true),
            Op::AlignTop => align(&mut l, &sel, false),
            Op::Send(si) => {
                send(&mut l, &sel, *si, &view, &c);
                self.act = *si;
            }
            Op::Place(ps) => {
                for (pid, x, y) in ps {
                    if l.contains_key(pid) {
                        set(&mut l, pid, "x", *x);
                        set(&mut l, pid, "y", *y);
                    }
                }
            }
        }
        store_layout(t, Some(&l));
        self.refused = None;
        self.sync(t, std);
    }

    /// Cut part `idx` of a sheet earlier (-1) or later (1) (the classic `moveOrder`): the torch
    /// simulation starts over.
    pub fn move_cut(
        &mut self,
        t: &mut Takeoff,
        sheet: usize,
        idx: usize,
        dir: i32,
        ord: &[String],
    ) {
        let j = idx as i64 + i64::from(dir);
        if j < 0 || j as usize >= ord.len() || idx >= ord.len() {
            return;
        }
        let lay = layout_in(t);
        self.push_undo(t, lay);
        self.order.insert(sheet, nest::move_order(ord, idx, dir));
        store_order(t, &self.order.clone());
        self.sim.reset();
    }

    /// The separation cut of a sheet dragged to `x` (`startSepDrag`): the layout is made from the
    /// engine's own nest when the job has none, the change is remembered for UNDO, and the engine
    /// is asked again.
    pub fn set_sep(&mut self, t: &mut Takeoff, std: &Standards, sheet: usize, x: f64) {
        let Some(view) = self.view.clone() else {
            return;
        };
        let lay = ensure_layout(t, &view);
        self.push_undo(t, Some(lay.clone()));
        let mut l = lay;
        let mut sep = match l.get("sep") {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        sep.insert(sheet.to_string(), json!(x));
        l.insert("sep".into(), Value::Object(sep));
        store_layout(t, Some(&l));
        self.refused = None;
        self.sync(t, std);
    }

    /// A change to the sketch on the sheets (the classic pushes the layout, the cut order and
    /// the sketch before it adds or takes one away): the new sketch is kept in the job and UNDO
    /// takes it back.
    pub fn cad_change(&mut self, t: &mut Takeoff, cad: &[crate::nestdraw::Cad]) {
        let lay = layout_in(t);
        self.push_undo(t, lay);
        crate::nestdraw::store_cad(&mut t.kept_ui, cad);
        self.sim.reset();
    }

    /// RE-NEST AUTO: the engine's own nest again; the hand layout, the cut order, the steps to
    /// undo and the torch are gone.
    pub fn auto_nest(&mut self, t: &mut Takeoff, std: &Standards) {
        store_layout(t, None);
        self.order.clear();
        store_order(t, &Order::new());
        self.sel.clear();
        self.undo.clear();
        self.redo.clear();
        self.refused = None;
        self.sim.reset();
        self.sync(t, std);
    }

    /// The machine the job is cut on, '' for the default (the classic `setMachine`): the stock
    /// goes back to the machine's default and the hand layout and cut order are dropped, the
    /// steps to undo are not.
    pub fn set_machine(&mut self, t: &mut Takeoff, std: &Standards, id: &str) {
        t.machine = id.to_string();
        t.stock.clear();
        self.restock(t, std);
    }

    /// The stock the machine cuts (the classic `setStock`).
    pub fn set_stock(&mut self, t: &mut Takeoff, std: &Standards, id: &str) {
        t.stock = id.to_string();
        self.restock(t, std);
    }

    fn restock(&mut self, t: &mut Takeoff, std: &Standards) {
        store_layout(t, None);
        self.order.clear();
        store_order(t, &Order::new());
        self.sel.clear();
        self.refused = None;
        // a new stock is not an edit of the pieces: the steps to undo stay
        t.nest_base = t.hand_base_key();
        self.base_key = t.nest_base.clone();
        self.sync(t, std);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_torch_runs_to_the_end_and_stops() {
        let mut s = Sim {
            playing: true,
            ..Sim::default()
        };
        // 120 in/min at 10x is 1 inch a tick
        assert!((s.rate(120.0) - 1.0).abs() < 1e-9);
        s.advance(0.5, 120.0, 4.5);
        assert!((s.dist - 4.0).abs() < 1e-9 || s.dist >= 4.0);
        s.advance(1.0, 120.0, 4.5);
        assert!(!s.playing);
        assert!((s.dist - 4.5).abs() < 1e-9);
        s.toggle(4.5);
        assert!(s.playing && s.dist == 0.0, "a finished path starts over");
    }
}
