//! Flat oval: the straight, the gored elbow and the end cap.
//!
//! A flat oval section is two flats joined by two half rounds (the minor axis their
//! diameter), walked counter-clockwise from its seam ([`Section`]): the developed girth
//! is 2 x the flat plus the minor x pi (each round end stretched by the standards' arc
//! constant). The straight is that girth (with the seam's flaps) by the length, the
//! tangent lines witness-nicked on raw ends. The elbow is the gore law on the oval: each
//! element of the section cut by the miter planes, end gores from the flat connector
//! edge, middle gores two end gores back to back; hard way (major axis in the turn
//! plane) or easy way. The cap is the plate (two flats, two true arcs) and an optional
//! collar band. Past the table each is split round its girth with the seams on the
//! flats, symmetric (`patterns::girth`). Every result is first article.

use crate::blank::{Blank, PatternResult, shop_inches};
use crate::geometry::{Arc, Line, Path, Pt};
use crate::job::{Item, JobError, fit_params, fmt_g, item_str};
use crate::outline_check::first_defect;
use crate::patterns::girth::{cut_periodic, girth_mark, piece_meta, piece_widths, requested_pieces, split_warning};
use crate::pipeline::{ItemOutput, a_an, clean_edge, expand_qty, fmt_typed};
use crate::standards::{Obj, Standards, as_f64, num, text, truthy};
use serde_json::{Map, Value};
use std::f64::consts::PI;
pub use crate::patterns::ruled::closed_path;
pub use crate::patterns::sections::{OVAL_SEAM_DEFAULT, Piece, Section, tangent_s};
use crate::patterns::sections::TWO_PI;

type P2 = (f64, f64);

/// (centre girth, length) of each flat, the two halves the seam splits merged.
fn oval_flats(s: &Section) -> Vec<(f64, f64)> {
    let p = s.perimeter;
    let lines: Vec<&Piece> = s.pieces.iter().filter(|q| q.line && q.s1 - q.s0 > 1e-12).collect();
    let mut flats = Vec::new();
    let mut merged = (usize::MAX, usize::MAX);
    if lines.len() >= 2 {
        let (head, tail) = (lines[0], lines[lines.len() - 1]);
        let same = ((head.psi0 - tail.psi0 + PI).rem_euclid(TWO_PI) - PI).abs() < 1e-9;
        if head.s0 <= 1e-9 && tail.s1 >= p - 1e-9 && same {
            let ln = (head.s1 - head.s0) + (tail.s1 - tail.s0);
            flats.push((((tail.s0 + head.s1 + p) / 2.0).rem_euclid(p), ln));
            merged = (0, lines.len() - 1);
        }
    }
    for (i, q) in lines.iter().enumerate() {
        if i == merged.0 || i == merged.1 {
            continue;
        }
        flats.push(((q.s0 + q.s1) / 2.0, q.s1 - q.s0));
    }
    flats.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    flats
}

/// A flat oval's `n` (even) seams: n/2 on each flat, symmetric about its middle, P/n
/// apart when the flat holds them `clearance` inside its tangent lines.
pub fn oval_positions(s: &Section, n: usize, clearance: f64) -> Result<Vec<f64>, String> {
    oval_positions_clear(s, n, clearance, &[], clearance)
}

/// [`oval_positions`], refused when a seam would come within `keep_clear` of a
/// `keepout` arc (a branch hole).
pub fn oval_positions_clear(s: &Section, n: usize, clearance: f64, keepout: &[(f64, f64)], keep_clear: f64) -> Result<Vec<f64>, String> {
    if n % 2 == 1 {
        return Err(format!("a flat oval splits into an even number of pieces (seams on the flats, symmetric) - {n} is odd"));
    }
    let flats = oval_flats(s);
    if flats.len() != 2 {
        return Err("the section has no two flats to put seams on".into());
    }
    let p = s.perimeter;
    let m = n / 2;
    let mut out = Vec::new();
    for (ctr, ln) in flats {
        let usable = (ln - 2.0 * clearance).max(0.0);
        let g = if m == 1 { p / n as f64 } else { (p / n as f64).min(usable / (m - 1) as f64) };
        for j in 0..m {
            out.push((ctr + (j as f64 - (m as f64 - 1.0) / 2.0) * g).rem_euclid(p));
        }
    }
    out.sort_by(f64::total_cmp);
    for &sv in &out {
        for &(lo, hi) in keepout {
            if crate::patterns::girth::dist_to_interval(sv, lo, hi, p) < keep_clear - 1e-9 {
                return Err(format!("a seam on the flat would cross the branch hole (girth {sv:.3}\") - {n} pieces cannot keep their seams on the flats clear of it"));
            }
        }
    }
    Ok(out)
}

pub(crate) fn nicked_edge(x0: f64, x1: f64, y: f64, xs: &[f64], depth: f64, inward: f64) -> Vec<P2> {
    let mut pts = vec![(x0, y)];
    let hw = depth * 0.5;
    let mut seq = xs.to_vec();
    seq.sort_by(f64::total_cmp);
    if x1 < x0 {
        seq.reverse();
    }
    for x in seq {
        if x0.min(x1) + 2.0 * depth < x && x < x0.max(x1) - 2.0 * depth {
            let sgn = if x1 > x0 { 1.0 } else { -1.0 };
            pts.extend([(x - sgn * hw, y), (x, y + inward * depth), (x + sgn * hw, y)]);
        }
    }
    pts.push((x1, y));
    pts
}

fn fnum(m: &Map<String, Value>, k: &str) -> Result<Option<f64>, String> {
    match m.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(v) => as_f64(v).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).map(Some).ok_or_else(|| format!("{v} is not a number")),
    }
}

fn dims(item: &Item) -> Result<(f64, f64), String> {
    let (Some(w), Some(d)) = (item.get("width").and_then(as_f64), item.get("depth").and_then(as_f64)) else {
        return Err("flat oval needs width and depth".into());
    };
    if w <= 0.0 || d <= 0.0 {
        return Err("flat oval width and depth must be positive".into());
    }
    if (w - d).abs() < 1e-9 {
        return Err("width == depth is a round - use the round fitting".into());
    }
    Ok((w, d))
}

fn seam_of<'a>(std: &'a Standards, item: &'a Item) -> Result<(&'a str, &'a Obj, f64, f64), String> {
    let k = item.get("seam").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(OVAL_SEAM_DEFAULT);
    let s = std.seam(k)?;
    Ok((k, s, num(s, "allow_a", 0.0), num(s, "allow_b", 0.0)))
}

fn end_of<'a>(std: &'a Standards, item: &'a Item, key: &str) -> Result<(&'a Obj, f64), String> {
    let k = item.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("raw");
    let e = std.end(k)?;
    Ok((e, num(e, "allow", 0.0)))
}

/// The flat oval straight: the girth by the length, split round the girth on ask.
pub fn oval_straight(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let (w, d) = dims(item)?;
    let l = match fnum(item, "length")? {
        Some(l) if l > 0.0 => l,
        _ => return Err("flat oval straight needs a positive length".into()),
    };
    let s = Section::flat_oval(w, d, None, std)?;
    let (sk, seam, sa, sb) = seam_of(std, item)?;
    let (ea, aa) = end_of(std, item, "end_a")?;
    let (eb, ab) = end_of(std, item, "end_b")?;
    let p = s.perimeter;
    let tans = tangent_s(&s);
    let nick = std.cam_num("witness_nick_depth", 0.0);
    let nick_a = truthy(ea.get("nick")) && aa <= 0.0 && nick > 0.0;
    let nick_b = truthy(eb.get("nick")) && ab <= 0.0 && nick > 0.0;
    let n = requested_pieces(fit_params(item).get("girth_pieces"), "BODY")?;
    if n < 1 {
        return Err("girth pieces must be 1 or more".into());
    }
    let body = |x0: f64, x1: f64, xs: &[f64]| -> Result<Path, String> {
        let bottom = if nick_a { nicked_edge(x0, x1, -aa, xs, nick, 1.0) } else { vec![(x0, -aa), (x1, -aa)] };
        let top = if nick_b { nicked_edge(x1, x0, l + ab, xs, nick, -1.0) } else { vec![(x1, l + ab), (x0, l + ab)] };
        let mut pts = Vec::new();
        if sa > 0.0 {
            pts.push((x0 - sa, -aa));
        }
        pts.extend(bottom);
        if sb > 0.0 {
            pts.extend([(x1 + sb, -aa), (x1 + sb, l + ab)]);
        }
        pts.extend(top);
        if sa > 0.0 {
            pts.push((x0 - sa, l + ab));
        }
        closed_path(&pts)
    };
    let meta0 = |b: &mut Blank| {
        b.set("piece", "OVAL");
        b.set_f64("girth", p);
        b.set_f64("length", l);
        b.set_f64("major", w.max(d));
        b.set_f64("minor", w.min(d));
        b.set_f64("flat_span", (w - d).abs());
        b.set("girth_class", "BODY");
        b.set("girth_even", true);
        b.set("girth_axis", "x");
    };
    let label = text(seam, "label", sk).to_string();
    let mut res = PatternResult::new("oval_straight");
    res.kind = "Flat oval straight".into();
    res.notes.push(format!(
        "Flat oval {}x{} x {}\": girth {p:.4}\" (2 x {} flat + {} x pi), seam {label} on a flat; tangent lines at {}\" from the seam edge (witness-nicked on raw ends) - roll the round ends between them.",
        fmt_g(w),
        fmt_g(d),
        fmt_g(l),
        fmt_g((w - d).abs()),
        fmt_g(w.min(d)),
        tans.iter().map(|t| format!("{t:.3}")).collect::<Vec<_>>().join(", ")
    ));
    res.warnings.push("FIRST ARTICLE: no reference cut part exists for a fabricated flat-oval straight.".into());
    if n == 1 {
        let mut b = Blank::new("OVAL BLANK", body(0.0, p, &tans)?);
        meta0(&mut b);
        res.blanks.push(b);
    } else {
        let seams = oval_positions(&s, n, sa.max(sb))?;
        let widths = piece_widths(p, &seams);
        for (k, &wk) in widths.iter().enumerate() {
            let t0 = seams[k];
            let mut xs: Vec<f64> = tans.iter().map(|t| (t - t0).rem_euclid(p)).filter(|x| 0.0 < *x && *x < wk).collect();
            xs.sort_by(f64::total_cmp);
            let mut b = Blank::new(format!("OVAL BLANK {}", girth_mark(k + 1, n)), body(0.0, wk, &xs)?);
            meta0(&mut b);
            piece_meta(&mut b, k + 1, n, t0, t0 + wk, p, &seams, sa, sb);
            res.blanks.push(b);
        }
        res.notes.push(format!(
            "{n}-PIECE WRAP: seams on the flats at {}\" of the girth (symmetric, mid-flat = 0 and {:.3}\"), pieces {}\" net - {n} {label} joints.",
            seams.iter().map(|s| format!("{s:.3}")).collect::<Vec<_>>().join(", "),
            p / 2.0,
            widths.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(" / ")
        ));
        res.warnings.push(split_warning(n, &label));
    }
    Ok(res)
}

/// (girth, element height) samples of one half gore round the section: flats at their
/// ends, rolled ends fine enough for `tol`.
fn gore_samples(s: &Section, heel: P2, rc: f64, u: f64, tol: f64) -> Vec<P2> {
    let hl = heel.0.hypot(heel.1);
    let (hx, hy) = (heel.0 / hl, heel.1 / hl);
    let tu = u.tan();
    let h = |g: f64| {
        let (x, y) = s.point(g);
        (rc + x * hx + y * hy) * tu
    };
    let p = s.perimeter;
    let mut out: Vec<P2> = Vec::new();
    for q in &s.pieces {
        let seg: Vec<f64> = if q.line || q.r <= 0.0 {
            vec![q.s0, q.s1]
        } else {
            let amp = q.r * tu.abs() * s.k;
            let span = q.s1 - q.s0;
            let mut n = 2usize;
            if amp > 0.0 {
                let step = 2.0 * (1.0 - tol / amp).max(-1.0).acos() * q.r * s.k;
                n = 2usize.max((span / step.max(1e-6)).ceil() as usize);
            }
            n = n.max((span / 0.5).ceil() as usize);
            (0..=n).map(|i| q.s0 + span * i as f64 / n as f64).collect()
        };
        for g in seg {
            if out.last().is_none_or(|l| g > l.0 + 1e-9) {
                out.push((g, h(g)));
            }
        }
    }
    if out[out.len() - 1].0 < p - 1e-9 {
        out.push((p, h(p)));
    }
    out
}

/// The elbow's pieces count when the item names none.
fn default_pieces(angle: f64) -> i64 {
    if angle >= 75.0 {
        5
    } else if angle >= 52.5 {
        4
    } else {
        3
    }
}

/// The flat oval elbow's gores.
pub fn oval_elbow(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let (w, d) = dims(item)?;
    let fp = fit_params(item);
    let angle = fnum(&fp, "angle")?.filter(|v| *v != 0.0).unwrap_or(90.0);
    let pieces = fnum(&fp, "pieces")?.map(|v| v.trunc() as i64).filter(|v| *v != 0).unwrap_or_else(|| default_pieces(angle));
    let rc = match fnum(&fp, "radius")?.filter(|v| *v != 0.0) {
        Some(r) => r,
        None => match fnum(&fp, "throat")? {
            Some(th) if th > 0.0 => th + w / 2.0,
            _ => 1.5 * w,
        },
    };
    let hard = w > d;
    let seam_at = fp.get("seam_at").filter(|v| truthy(Some(v))).map(crate::pipeline::py_str).unwrap_or_else(|| if hard { "cheek" } else { "throat" }.into()).to_lowercase();
    let psi = match seam_at.as_str() {
        "cheek" => 3.0 * PI / 2.0,
        "throat" => PI,
        "heel" => 0.0,
        _ => return Err("seam_at must be cheek, throat or heel".into()),
    };
    let s = Section::flat_oval(w, d, Some(psi), std)?;
    let (sk, seam, sa, sb) = seam_of(std, item)?;
    let (ea, aa) = end_of(std, item, "end_a")?;
    let (eb, ab) = end_of(std, item, "end_b")?;
    let nick = std.cam_num("witness_nick_depth", 0.0);
    let straight = fnum(&fp, "straight")?.unwrap_or(0.0);
    let lap = fnum(&fp, "lap")?.unwrap_or(0.0);
    let n_split = requested_pieces(fp.get("girth_pieces"), "GORE")?;
    if pieces < 2 {
        return Err("an elbow needs at least 2 pieces (2 = one miter)".into());
    }
    let pieces = pieces as usize;
    let div = 2 * pieces - 2;
    if !(angle > 0.0 && angle <= 180.0) {
        return Err(format!("turn angle {} out of range (0, 180]", fmt_g(angle)));
    }
    let u = angle.to_radians() / div as f64;
    let p = s.perimeter;
    let probes: Vec<f64> = s.pieces.iter().map(|q| q.s0).chain((0..72).map(|i| p * i as f64 / 72.0)).collect();
    let lo_w = probes.iter().map(|&g| s.point(g).0).fold(f64::INFINITY, f64::min);
    if rc + lo_w < -1e-9 {
        return Err(format!("centreline radius {}\" puts the throat {:.3}\" past the bend axis - use a larger radius", fmt_g(rc), -(rc + lo_w)));
    }
    let smp = gore_samples(&s, (1.0, 0.0), rc, u, 0.002);
    let h_max = smp.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    let h_min = smp.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let tans = tangent_s(&s);
    let n_split = if n_split < 1 { return Err("girth pieces must be 1 or more".into()) } else { n_split };
    let seams = if n_split > 1 { oval_positions(&s, n_split, sa.max(sb))? } else { vec![] };
    let widths = if seams.is_empty() { vec![] } else { piece_widths(p, &seams) };
    let flat_edge = |y: f64, nk: bool, x1: f64, xs: &[f64]| if nk && nick > 0.0 { nicked_edge(0.0, x1, y, xs, nick, 1.0) } else { vec![(0.0, y), (x1, y)] };
    let piece_outline = |bottom: &[P2], top: &[P2], wd: f64| -> Result<Path, String> {
        let mut pts = Vec::new();
        if sa > 0.0 {
            pts.push((-sa, bottom[0].1));
        }
        pts.extend_from_slice(bottom);
        if sb > 0.0 {
            pts.extend([(wd + sb, bottom[bottom.len() - 1].1), (wd + sb, top[top.len() - 1].1)]);
        }
        pts.extend(top.iter().rev().copied());
        if sa > 0.0 {
            pts.push((-sa, top[0].1));
        }
        closed_path(&pts)
    };
    let (nick_a, nick_b) = (truthy(ea.get("nick")) && aa <= 0.0, truthy(eb.get("nick")) && ab <= 0.0);
    let mut blanks = Vec::new();
    for i in 0..pieces {
        let last = i == pieces - 1;
        let lp = if last { 0.0 } else { lap };
        let is_end = i == 0 || last;
        let (ext, nk) = if i == 0 { (aa + straight, nick_a) } else { (ab + straight, nick_b) };
        let (bot_src, top_src): (Vec<P2>, Vec<P2>) = if is_end {
            (vec![], smp.iter().map(|&(g, h)| (g, h + lp)).collect())
        } else {
            (smp.iter().map(|&(g, h)| (g, h_max - h)).collect(), smp.iter().map(|&(g, h)| (g, h_max + h + lp)).collect())
        };
        let meta = |b: &mut Blank| {
            if is_end {
                b.set("piece", "END_GORE");
                b.set("end", if i == 0 { "A" } else { "B" });
                b.set_f64("straight", straight);
            } else {
                b.set("piece", "MID_GORE");
            }
            b.set("gore_index", i);
            b.set_f64("girth", p);
            b.set_f64("unit_angle_deg", u.to_degrees());
            b.set_f64("lap", lp);
            b.set("girth_class", "GORE");
            b.set("girth_axis", "x");
            b.set("girth_even", true);
        };
        let nm = format!("FO {} {}", if is_end { "END" } else { "MID" }, i + 1);
        if seams.is_empty() {
            let bottom = if is_end { flat_edge(-ext, nk, p, &tans) } else { bot_src.clone() };
            let mut b = Blank::new(nm, piece_outline(&bottom, &top_src, p)?);
            meta(&mut b);
            blanks.push(b);
            continue;
        }
        for (k, (&t0, &wk)) in seams.iter().zip(&widths).enumerate() {
            let pb = if is_end {
                let mut xs: Vec<f64> = tans.iter().map(|t| (t - t0).rem_euclid(p)).filter(|x| 0.0 < *x && *x < wk).collect();
                xs.sort_by(f64::total_cmp);
                flat_edge(-ext, nk, wk, &xs)
            } else {
                cut_periodic(&bot_src, t0, t0 + wk, p)?
            };
            let pt = cut_periodic(&top_src, t0, t0 + wk, p)?;
            let mut b = Blank::new(format!("{nm} {}", girth_mark(k + 1, n_split)), piece_outline(&pb, &pt, wk)?);
            meta(&mut b);
            piece_meta(&mut b, k + 1, n_split, t0, t0 + wk, p, &seams, sa, sb);
            blanks.push(b);
        }
    }
    let way = if hard { "HARD way (major axis in the turn plane: round throat and heel, flat cheeks)" } else { "EASY way (minor axis in the turn plane: flat throat and heel)" };
    let label = text(seam, "label", sk).to_string();
    let mut res = PatternResult::new("oval_elbow");
    res.kind = "Flat oval elbow".into();
    res.blanks = blanks;
    res.notes = vec![
        format!(
            "Flat oval {}x{} elbow, {} deg, {pieces} pieces ({}), centreline radius {}\" - {way}.",
            fmt_g(w),
            fmt_g(d),
            fmt_g(angle),
            if pieces == 2 { "single miter" } else { "gored" },
            fmt_g(rc)
        ),
        format!(
            "divisions {div}, unit angle {:.4} deg; element swing {h_min:.4}\" (throat) .. {h_max:.4}\" (heel) per half gore; middle gores are two end gores back to back.",
            u.to_degrees()
        ),
        format!("girth {p:.4}\"; seam {label} on the {seam_at}; stagger the seams by flipping alternate blanks."),
    ];
    res.warnings.push("FIRST ARTICLE: no reference cut part exists for a flat-oval elbow. Gore geometry is exact; joint lap and seam placement are shop choices - verify.".into());
    if n_split > 1 {
        res.notes.push(format!(
            "{n_split}-PIECE GORES: every gore cut into {n_split} pieces with the seams on the flats, symmetric, at {}\" of the girth - pieces {}\" net, {n_split} {label} joints per gore.",
            seams.iter().map(|s| format!("{s:.3}")).collect::<Vec<_>>().join(", "),
            widths.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(" / ")
        ));
        res.warnings.push(split_warning(n_split, &label));
    }
    Ok(res)
}

/// What `gore_set` is asked for: the bend, the seams, both ends and the girth split.
#[derive(Clone, Debug)]
pub struct GoreSpec {
    pub rc: f64,
    pub angle_deg: f64,
    pub pieces: usize,
    pub seam_a: f64,
    pub seam_b: f64,
    pub end_a: f64,
    pub end_b: f64,
    pub straight_a: f64,
    pub straight_b: f64,
    pub lap: f64,
    pub nick_a: bool,
    pub nick_b: bool,
    pub nick_depth: f64,
    pub name: String,
    pub tol: f64,
    pub girth_pieces: usize,
}

/// All the blanks of a gored elbow of section `s` (heel toward `heel` in the section
/// plane): end gore A carries `end_a` + `straight_a` below its flat end, end gore B the
/// same for end B, `lap` on the mitre edge of every piece but the last; with
/// `girth_pieces` > 1 every gore cut round its girth (on the flats of an oval, clear of
/// the throat and the heel on a round). Returns the blanks and the divisions.
pub fn gore_set(s: &Section, heel: P2, g: &GoreSpec) -> Result<(Vec<Blank>, usize), String> {
    use crate::geometry::py_hypot;
    use crate::patterns::girth::gore_positions;
    if g.pieces < 2 {
        return Err("an elbow needs at least 2 pieces (2 = one miter)".into());
    }
    let div = 2 * g.pieces - 2;
    if !(g.angle_deg > 0.0 && g.angle_deg <= 180.0) {
        return Err(format!("turn angle {} out of range (0, 180]", fmt_g(g.angle_deg)));
    }
    let u = g.angle_deg.to_radians() / div as f64;
    let p = s.perimeter;
    let hl = py_hypot(heel.0, heel.1);
    let probes: Vec<f64> = s.pieces.iter().map(|q| q.s0).chain((0..72).map(|i| p * i as f64 / 72.0)).collect();
    let lo_w = probes
        .iter()
        .map(|&t| {
            let (x, y) = s.point(t);
            (x * heel.0 + y * heel.1) / hl
        })
        .fold(f64::INFINITY, f64::min);
    if g.rc + lo_w < -1e-9 {
        return Err(format!("centreline radius {}\" puts the throat {:.3}\" past the bend axis - use a larger radius", fmt_g(g.rc), -(g.rc + lo_w)));
    }
    let smp = gore_samples(s, heel, g.rc, u, g.tol);
    let h_max = smp.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    let tans = tangent_s(s);
    let (sa, sb, nick) = (g.seam_a, g.seam_b, g.nick_depth);
    let flat_edge = |y: f64, nk: bool, x1: f64, xs: &[f64]| if nk && nick > 0.0 { nicked_edge(0.0, x1, y, xs, nick, 1.0) } else { vec![(0.0, y), (x1, y)] };
    let piece_outline = |bottom: &[P2], top: &[P2], wd: f64| -> Result<Path, String> {
        let mut pts = Vec::new();
        if sa > 0.0 {
            pts.push((-sa, bottom[0].1));
        }
        pts.extend_from_slice(bottom);
        if sb > 0.0 {
            pts.extend([(wd + sb, bottom[bottom.len() - 1].1), (wd + sb, top[top.len() - 1].1)]);
        }
        pts.extend(top.iter().rev().copied());
        if sa > 0.0 {
            pts.push((-sa, top[0].1));
        }
        closed_path(&pts)
    };
    if g.girth_pieces < 1 {
        return Err("girth pieces must be 1 or more".into());
    }
    let oval = matches!(s.kind, crate::patterns::sections::Kind::FlatOval);
    let seams: Vec<f64> = if g.girth_pieces > 1 {
        if oval {
            oval_positions(s, g.girth_pieces, sa.max(sb))?
        } else {
            let hpsi = (heel.1 / hl).atan2(heel.0 / hl);
            let s_at = |psi: f64| -> Result<f64, String> {
                let pt = match s.support(psi)? {
                    crate::patterns::sections::Support::Side(a, b) => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    crate::patterns::sections::Support::Point(q) => q,
                };
                s.s_of_point(pt.0, pt.1, 1e-7)
            };
            gore_positions(p, g.girth_pieces, s_at(hpsi)?, s_at(hpsi + PI)?)
        }
    } else {
        vec![]
    };
    let widths = if seams.is_empty() { vec![] } else { piece_widths(p, &seams) };
    let mut blanks = Vec::new();
    for i in 0..g.pieces {
        let last = i == g.pieces - 1;
        let lp = if last { 0.0 } else { g.lap };
        let is_end = i == 0 || last;
        let (ext, nk) = if i == 0 { (g.end_a + g.straight_a, g.nick_a) } else { (g.end_b + g.straight_b, g.nick_b) };
        let (bot_src, top_src): (Vec<P2>, Vec<P2>) = if is_end {
            (vec![], smp.iter().map(|&(t, h)| (t, h + lp)).collect())
        } else {
            (smp.iter().map(|&(t, h)| (t, h_max - h)).collect(), smp.iter().map(|&(t, h)| (t, h_max + h + lp)).collect())
        };
        let meta = |b: &mut Blank| {
            if is_end {
                b.set("piece", "END_GORE");
                b.set("end", if i == 0 { "A" } else { "B" });
                b.set_f64("straight", if i == 0 { g.straight_a } else { g.straight_b });
            } else {
                b.set("piece", "MID_GORE");
            }
            b.set("gore_index", i);
            b.set_f64("girth", p);
            b.set_f64("unit_angle_deg", u.to_degrees());
            b.set_f64("lap", lp);
            b.set("girth_class", "GORE");
            b.set("girth_axis", "x");
            b.set("girth_even", oval);
        };
        let nm = format!("{} {} {}", g.name, if is_end { "END" } else { "MID" }, i + 1);
        if seams.is_empty() {
            let bottom = if is_end { flat_edge(-ext, nk, p, &tans) } else { bot_src.clone() };
            let mut b = Blank::new(nm, piece_outline(&bottom, &top_src, p)?);
            meta(&mut b);
            blanks.push(b);
            continue;
        }
        for (k, (&t0, &wk)) in seams.iter().zip(&widths).enumerate() {
            let pb = if is_end {
                let mut xs: Vec<f64> = tans.iter().map(|t| (t - t0).rem_euclid(p)).filter(|x| 0.0 < *x && *x < wk).collect();
                xs.sort_by(f64::total_cmp);
                flat_edge(-ext, nk, wk, &xs)
            } else {
                cut_periodic(&bot_src, t0, t0 + wk, p)?
            };
            let pt = cut_periodic(&top_src, t0, t0 + wk, p)?;
            let mut b = Blank::new(format!("{nm} {}", girth_mark(k + 1, g.girth_pieces)), piece_outline(&pb, &pt, wk)?);
            meta(&mut b);
            piece_meta(&mut b, k + 1, g.girth_pieces, t0, t0 + wk, p, &seams, sa, sb);
            blanks.push(b);
        }
    }
    Ok((blanks, div))
}

/// The oval plate: two flats and two true arcs, `grow` out all round.
pub fn oval_plate_path(w: f64, d: f64, grow: f64) -> Path {
    if w >= d {
        let (c, r) = ((w - d) / 2.0, d / 2.0 + grow);
        return Path::new(
            vec![
                Line::new(Pt::new(-c, -r), Pt::new(c, -r)).into(),
                Arc::new(Pt::new(c, 0.0), r, -90.0, 90.0).into(),
                Line::new(Pt::new(c, r), Pt::new(-c, r)).into(),
                Arc::new(Pt::new(-c, 0.0), r, 90.0, 270.0).into(),
            ],
            true,
        );
    }
    let (c, r) = ((d - w) / 2.0, w / 2.0 + grow);
    Path::new(
        vec![
            Line::new(Pt::new(r, -c), Pt::new(r, c)).into(),
            Arc::new(Pt::new(0.0, c), r, 0.0, 180.0).into(),
            Line::new(Pt::new(-r, c), Pt::new(-r, -c)).into(),
            Arc::new(Pt::new(0.0, -c), r, 180.0, 360.0).into(),
        ],
        true,
    )
}

/// The flat oval end cap: the plate and an optional collar band.
pub fn oval_cap(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let (w, d) = dims(item)?;
    let fp = fit_params(item);
    let mut plate = Blank::new("CAP PLATE", oval_plate_path(w, d, 0.0));
    plate.set("piece", "PLATE");
    plate.set_f64("major", w.max(d));
    plate.set_f64("minor", w.min(d));
    let mut res = PatternResult::new("oval_cap");
    res.kind = "Flat oval end cap".into();
    res.blanks.push(plate);
    res.notes.push(format!("Flat oval end cap {}x{}: plate cut to the duct size (two straight sides, two true arcs).", fmt_g(w), fmt_g(d)));
    res.warnings.push("FIRST ARTICLE: no reference cut part exists for a flat-oval end cap.".into());
    let collar = fnum(&fp, "collar")?.unwrap_or(0.0);
    let n_split = requested_pieces(fp.get("girth_pieces"), "COLLAR")?;
    if collar > 0.0 {
        let mut sub = item.clone();
        sub.insert("length".into(), crate::job::num_value(collar));
        sub.entry("end_a").or_insert_with(|| Value::String("raw".into()));
        sub.entry("end_b").or_insert_with(|| Value::String("raw".into()));
        let mut sfp = Map::new();
        sfp.insert("girth_pieces".into(), Value::from(n_split));
        sub.insert("fit_params".into(), Value::Object(sfp));
        let sres = oval_straight(&sub, std)?;
        for mut cb in sres.blanks {
            cb.name = match (cb.meta.get("girth_pieces").and_then(Value::as_u64), cb.meta.get("girth_piece").and_then(Value::as_u64)) {
                (Some(gp), Some(k)) => format!("CAP COLLAR {}", girth_mark(k as usize, gp as usize)),
                _ => "CAP COLLAR".into(),
            };
            cb.set("piece", "COLLAR");
            cb.set("girth_class", "COLLAR");
            res.blanks.push(cb);
        }
        res.notes.push(format!("Collar band {}\" tall, same girth as the duct.", fmt_g(collar)));
        if n_split > 1 {
            res.notes.extend(sres.notes.into_iter().filter(|n| n.contains("PIECE WRAP")));
            res.warnings.push(split_warning(n_split, "collar-band"));
        }
    }
    Ok(res)
}

fn cuts_clean(build: &dyn Fn() -> Result<PatternResult, String>) -> bool {
    build().is_ok_and(|r| r.blanks.iter().all(|b| first_defect(&b.outline).is_none()))
}

/// A flat oval elbow whose end gores are too thin at the throat for the seam's corner:
/// the most pieces that cut, and the least throat radius at these pieces.
fn oval_elbow_refusal(item: &Item, std: &Standards) -> Option<String> {
    let fp = fit_params(item);
    let w = item.get("width").and_then(as_f64)?;
    let angle = fp.get("angle").and_then(as_f64).filter(|v| *v != 0.0).unwrap_or(90.0);
    let pieces = fp.get("pieces").and_then(as_f64).map(|v| v.trunc() as i64).unwrap_or(0);
    let th = fp.get("throat").and_then(as_f64).unwrap_or(0.0);
    let build = |k: &str, v: Value| {
        let mut it = item.clone();
        let mut f = fp.clone();
        f.insert(k.into(), v);
        it.insert("fit_params".into(), Value::Object(f));
        oval_elbow(&it, std)
    };
    let mut ways = Vec::new();
    if pieces > 2 && cuts_clean(&|| build("pieces", Value::from(2))) {
        let (mut lo, mut hi) = (2, pieces);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if cuts_clean(&|| build("pieces", Value::from(mid))) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ways.push(format!("use at most {lo} pieces"));
    }
    if th > 0.0 {
        let big = th + 4.0 * w;
        let lim = clean_edge(&|r| cuts_clean(&|| build("throat", crate::job::num_value(r))), big, th);
        if let Some(lim) = lim.filter(|l| *l > th) {
            ways.push(format!("a throat radius of at least {}", shop_inches(lim)));
        }
    }
    if ways.is_empty() {
        return None;
    }
    let name = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("FO");
    let where_ = if th > 0.0 { format!(" on {} {} throat radius", a_an(&fmt_typed(th)), fmt_typed(th)) } else { String::new() };
    let said = fmt_g(angle);
    Some(format!(
        "{name}: {} {said} deg flat-oval elbow in {pieces} pieces{where_} has end gores too thin at the throat for the seam's corner - the cut crosses itself; {}",
        a_an(&said),
        ways.join(" or ")
    ))
}

/// A flat oval straight, elbow or cap as a job item (one build; the girth dispatch
/// picks the pieces).
pub fn oval_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let typ = item_str(item, "type", "");
    let (res, mark0) = match typ {
        "oval_straight" => (oval_straight(item, std), "FO"),
        "oval_elbow" => (oval_elbow(item, std), "FOE"),
        _ => (oval_cap(item, std), "FOC"),
    };
    let res = res.map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    if typ == "oval_elbow"
        && res.blanks.iter().any(|b| first_defect(&b.outline).is_some())
        && let Some(msg) = oval_elbow_refusal(item, std)
    {
        return Err(JobError::new(msg));
    }
    let mark = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(mark0).to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, ..Default::default() })
}
