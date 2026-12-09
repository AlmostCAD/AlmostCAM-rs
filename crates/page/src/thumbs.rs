//! The small drawing beside a Shop Standards row (the classic page's `stdThumb`): a 76 by 42
//! box with a few strokes that show what the number is (a seam's pocket, a corner's setback,
//! the coil's width ...). The drawing only: its captions were left out of the classic because
//! they printed shop numbers a shop's own value can contradict.

/// One stroked or filled path of a drawing, as the classic gives it (an SVG path in the
/// 76 by 42 box, its fill and stroke colours or `none`, the stroke's width and dash).
#[derive(Debug, Clone, PartialEq)]
pub struct ThumbPath {
    pub d: String,
    pub fill: String,
    pub stroke: String,
    pub w: f64,
    pub dash: String,
}

/// A row's drawing: none, or its paths.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thumb {
    pub has: bool,
    pub paths: Vec<ThumbPath>,
}

struct B(Vec<ThumbPath>);

impl B {
    fn ln(&mut self, d: &str, s: &str, w: f64, da: &str) {
        self.0.push(ThumbPath { d: d.into(), fill: "none".into(), stroke: s.into(), w, dash: da.into() });
    }
    fn ink(&mut self, d: &str, w: f64) {
        self.ln(d, "#1d1f20", w, "");
    }
    fn fill(&mut self, d: &str, f: &str) {
        self.0.push(ThumbPath { d: d.into(), fill: f.into(), stroke: "none".into(), w: 0.0, dash: String::new() });
    }
    /// A dimension line with its end ticks.
    fn dim(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.ln(&format!("M{x1},{y1}L{x2},{y2}"), "#1d5c2f", 0.9, "");
        if y1 == y2 {
            self.ln(&format!("M{x1},{}V{}M{x2},{}V{}", y1 - 3, y1 + 3, y1 - 3, y1 + 3), "#1d5c2f", 0.9, "");
        } else {
            self.ln(&format!("M{},{y1}H{}M{},{y2}H{}", x1 - 3, x1 + 3, x1 - 3, x1 + 3), "#1d5c2f", 0.9, "");
        }
    }
}

/// The drawing for a row of a group, by the words of its label (the classic's order of
/// tests: the first that matches draws).
pub fn std_thumb(label: &str, group: &str) -> Thumb {
    // the classic lowercases with a script's `toLowerCase`
    let l = label.to_lowercase();
    let has = |s: &str| l.contains(s);
    let mut b = B(Vec::new());
    if group.contains("COMPANY") {
        return Thumb::default();
    }
    if group.contains("FEED") {
        b.ink("M14,30 h48", 2.0);
        b.ln("M14,30 L58,12", "#d9822b", 1.6, "");
        b.ln("M54,10 L58,12 L56,16", "#d9822b", 1.6, "");
    } else if has("pittsburgh pocket") || l == "2\u{2033} pocket" || l == "2\" pocket" || has("pocket lock") {
        b.ink("M8,14 h34 M42,14 v12 h-30 v-6 h24", 1.8);
        b.dim(8, 34, 42, 34);
    } else if has("pittsburgh tab") || has("snaplock tab") || has(" tab") {
        b.ink("M8,22 h44 M52,22 l10,-8", 1.8);
        b.dim(52, 32, 68, 32);
    } else if has("snaplock") {
        b.ink("M8,20 h24 v-7 h8 v10 h-8 M40,23 h24", 1.8);
    } else if has("slip & drive") || has("s&d edge") || has("drive") {
        b.ln("M12,10 v22 M64,10 v22", "#9aa1a8", 1.2, "");
        b.ink("M12,14 h52 M12,28 h52", 1.8);
        b.fill("M12,14 h6 v14 h-6 Z", "#d9822b");
        b.fill("M58,14 h6 v14 h-6 Z", "#d9822b");
        b.dim(12, 8, 18, 8);
    } else if has("tdc flange") || has("tdf flange") || has("ductmate") {
        b.ink("M10,28 h40", 1.8);
        b.ink("M50,28 v-16 h8", 1.8);
        b.dim(62, 12, 62, 28);
    } else if has("setback") {
        b.ink("M8,26 h60", 1.8);
        b.fill("M8,12 h14 v14 h-14 Z", "#8ba7c4");
        b.ln("M40,12 v14", "#c23b2c", 1.6, "");
        b.dim(22, 8, 40, 8);
    } else if has("splay") {
        b.ink("M8,14 h22 l8,14 4,-14 h26", 1.8);
        b.ln("M38,28 v-16", "#1d5c2f", 0.8, "3 2");
    } else if has("chamfer") {
        b.ink("M10,30 h30 l14,-14 v-6", 1.8);
        b.ln("M40,30 h14 v-14", "#9aa1a8", 0.8, "3 2");
    } else if has("taper") {
        b.ink("M8,14 h34 l20,8 M8,22 h54", 1.8);
    } else if has("nick") {
        b.ink("M8,20 h24 l3,4 3,-4 h24", 1.8);
        b.ln("M35,24 v8", "#1d5c2f", 0.8, "");
    } else if has("coil width") {
        b.fill("M14,10 h48 v22 h-48 Z", "#e2e8ee");
        b.ink("M14,10 h48 v22 h-48 Z", 1.4);
        b.dim(8, 10, 8, 32);
    } else if has("margin") {
        b.ink("M10,8 h56 v26 h-56 Z", 1.4);
        b.ln("M16,13 h44 v16 h-44 Z", "#0e9594", 1.0, "3 2");
    } else if has("part gap") {
        b.fill("M10,12 h20 v18 h-20 Z", "#cfd9e2");
        b.fill("M46,12 h20 v18 h-20 Z", "#cfd9e2");
        b.dim(30, 21, 46, 21);
    } else if has("rotation") {
        b.ink("M22,28 h16 v-12", 1.6);
        b.ln("M46,10 a12,12 0 0,1 10,14", "#d9822b", 1.6, "");
        b.ln("M54,28 l2,-5 M54,28 l-5,-2", "#d9822b", 1.6, "");
    } else if has("kerf") {
        b.ln("M10,21 h56", "#d9822b", 4.0, "");
        b.ln("M10,21 h56", "#fff", 1.4, "");
        b.dim(30, 32, 30, 10);
    } else if has("hem") {
        b.ink("M10,22 h40 a5,5 0 0,1 0,-10 h-8", 1.8);
    } else if has("bar slip") || has("hammer") || has("clinch") || has("edge") {
        b.ink("M10,26 h36 v-10 h10", 1.8);
        b.dim(46, 32, 62, 32);
    } else {
        return Thumb::default();
    }
    Thumb { has: true, paths: b.0 }
}

/// An SVG path flattened to polylines (the subpaths), in the path's own units: `M m L l H h
/// V v A a Z z`, as the classic's drawings use (arcs in 16 steps).
pub fn flatten(d: &str) -> Vec<Vec<(f64, f64)>> {
    let mut toks: Vec<Tok> = Vec::new();
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_alphabetic() {
            toks.push(Tok::Cmd(c));
            i += 1;
        } else if c == '-' || c == '+' || c == '.' || c.is_ascii_digit() {
            let s = i;
            i += 1;
            while i < b.len() && ((b[i] as char).is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            if let Ok(v) = d[s..i].parse::<f64>() {
                toks.push(Tok::Num(v));
            }
        } else {
            i += 1;
        }
    }
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let (mut cur, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut k = 0;
    let mut cmd = ' ';
    let num = |k: &mut usize, toks: &[Tok]| -> Option<f64> {
        if let Some(Tok::Num(v)) = toks.get(*k) {
            *k += 1;
            Some(*v)
        } else {
            None
        }
    };
    while k < toks.len() {
        if let Tok::Cmd(c) = toks[k] {
            cmd = c;
            k += 1;
            if c == 'Z' || c == 'z' {
                if let Some(p) = out.last_mut() {
                    p.push(start);
                }
                cur = start;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (Some(x), Some(y)) = (num(&mut k, &toks), num(&mut k, &toks)) else { break };
                cur = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                start = cur;
                out.push(vec![cur]);
                // more pairs after a move are lines
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let (Some(x), Some(y)) = (num(&mut k, &toks), num(&mut k, &toks)) else { break };
                cur = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                push(&mut out, cur);
            }
            'H' => {
                let Some(x) = num(&mut k, &toks) else { break };
                cur.0 = if rel { cur.0 + x } else { x };
                push(&mut out, cur);
            }
            'V' => {
                let Some(y) = num(&mut k, &toks) else { break };
                cur.1 = if rel { cur.1 + y } else { y };
                push(&mut out, cur);
            }
            'A' => {
                let mut a = [0.0; 7];
                let mut ok = true;
                for v in &mut a {
                    match num(&mut k, &toks) {
                        Some(n) => *v = n,
                        None => ok = false,
                    }
                }
                if !ok {
                    break;
                }
                let to = if rel { (cur.0 + a[5], cur.1 + a[6]) } else { (a[5], a[6]) };
                for p in arc(cur, a[0], a[1], a[2], a[3] != 0.0, a[4] != 0.0, to) {
                    push(&mut out, p);
                }
                cur = to;
            }
            _ => {
                k += 1;
            }
        }
    }
    out
}

enum Tok {
    Cmd(char),
    Num(f64),
}

fn push(out: &mut [Vec<(f64, f64)>], p: (f64, f64)) {
    if let Some(l) = out.last_mut() {
        l.push(p);
    }
}

/// The points of an elliptical arc from `p0` to `p1` (the SVG endpoint form), after `p0`.
fn arc(p0: (f64, f64), rx: f64, ry: f64, rot_deg: f64, large: bool, sweep: bool, p1: (f64, f64)) -> Vec<(f64, f64)> {
    if p0 == p1 {
        return Vec::new();
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        return vec![p1];
    }
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let (dx, dy) = ((p0.0 - p1.0) / 2.0, (p0.1 - p1.1) / 2.0);
    let (x1, y1) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (cp * cxp - sp * cyp + (p0.0 + p1.0) / 2.0, sp * cxp + cp * cyp + (p0.1 + p1.1) / 2.0);
    let ang = |ux: f64, uy: f64, vx: f64, vy: f64| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let t1 = ang(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = ang((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !sweep && dt > 0.0 {
        dt -= std::f64::consts::TAU;
    } else if sweep && dt < 0.0 {
        dt += std::f64::consts::TAU;
    }
    let n = 16;
    let mut pts: Vec<(f64, f64)> = (1..n)
        .map(|i| {
            let t = t1 + dt * f64::from(i) / f64::from(n);
            (cx + rx * t.cos() * cp - ry * t.sin() * sp, cy + rx * t.cos() * sp + ry * t.sin() * cp)
        })
        .collect();
    pts.push(p1);
    pts
}
