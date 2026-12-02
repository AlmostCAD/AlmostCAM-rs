//! Rectangular "S" (ogee) offset: two cheeks + top and bottom wrappers.
//!
//! Each half of the S is a mini elbow: slant = hypot(L, H), the sweep of each arc is
//! twice the chord angle, and the centreline radius is slant^2 / (4 |H|); heel and
//! throat are that radius plus and minus half the in-plane size. The S is drawn from two
//! arc centres E and F, each hosting the heel arc of one end and the throat arc closing
//! the other, placed heel + throat apart so the arcs meet tangent at mid-span. The
//! cheeks carry the male tab on both arcs; both wrappers develop to the same length
//! (one heel arc + one throat arc) and carry the pocket on both long edges, cut as the
//! radius elbow's seamed wrapper. A vertical jog (offset_y) puts the S in the depth
//! plane; a horizontal one (offset_x) in the width plane.

use crate::blank::{Blank, PatternResult};
use crate::geometry::{Arc, Entity, Line, Path, Pt, cut_entities};
use crate::job::{Item, JobError, fmt_g, item_num, item_str};
use crate::patterns::radius_elbow::{end_allow, flange_depth, wrapper_outline_seamed};
use crate::pipeline::{ItemOutput, expand_qty};
use crate::standards::{Standards, num, text, truthy};
use serde_json::Value;

/// (sweep of each arc in degrees, net heel radius, net throat radius).
pub fn solve_offset_geometry(length: f64, offset: f64, width: f64) -> Result<(f64, f64, f64), String> {
    if length <= 0.0 {
        return Err("ogee offset needs a positive length".into());
    }
    if offset == 0.0 {
        return Err("ogee offset needs a nonzero offset (perpendicular jog)".into());
    }
    if width <= 0.0 {
        return Err("ogee offset needs a positive width".into());
    }
    let slant = length.hypot(offset);
    let theta = 2.0 * offset.abs().atan2(length).to_degrees();
    let cl = slant * slant / (4.0 * offset.abs());
    let (r_heel, r_throat) = (cl + width / 2.0, cl - width / 2.0);
    if r_throat <= 1e-6 {
        return Err(format!(
            "ogee offset: centerline radius {}\" is less than half the width ({}\") - throat radius would be zero or negative (increase length/offset or reduce width)",
            fmt_g(cl),
            fmt_g(width / 2.0)
        ));
    }
    Ok((theta, r_heel, r_throat))
}

fn at(center: Pt, ang_deg: f64, r: f64, q: f64) -> Pt {
    let a = ang_deg.to_radians();
    let (ux, uy) = (a.cos(), a.sin());
    let (nx, ny) = (-uy, ux);
    Pt::new(center.x + r * ux + q * nx, center.y + r * uy + q * ny)
}

/// The connector-plane run at one centre: incoming arc's cut touchdown, taper to net,
/// the allowance extension across the net opening, taper out to the outgoing arc.
fn conn_plane_pts(center: Pt, ref_angle: f64, r_in_net: f64, r_in_cut: f64, r_out_net: f64, r_out_cut: f64, allow: f64, clip: bool) -> Result<Vec<Pt>, String> {
    let mut pts = vec![at(center, ref_angle, r_in_cut, 0.0), at(center, ref_angle, r_in_net, 0.0)];
    if allow > 0.0 {
        if clip {
            let span = r_out_net - r_in_net;
            if span <= 2.0 * allow + 1e-9 {
                return Err(format!(
                    "ogee cheek opening {}\" too narrow for a {}\" flange corner clip on both sides (needs > {}\")",
                    fmt_g(span),
                    fmt_g(allow),
                    fmt_g(2.0 * allow)
                ));
            }
            pts.push(at(center, ref_angle, r_in_net + allow, allow));
            pts.push(at(center, ref_angle, r_out_net - allow, allow));
        } else {
            pts.push(at(center, ref_angle, r_in_net, allow));
            pts.push(at(center, ref_angle, r_out_net, allow));
        }
    }
    pts.push(at(center, ref_angle, r_out_net, 0.0));
    pts.push(at(center, ref_angle, r_out_cut, 0.0));
    Ok(pts)
}

fn cheek_outline(r_heel_net: f64, r_throat_net: f64, theta: f64, tab: f64, a_a: f64, a_b: f64, clip_a: bool, clip_b: bool) -> Result<Path, String> {
    let r_heel_cut = r_heel_net + tab;
    let r_throat_cut = r_throat_net - tab;
    if r_throat_cut <= 1e-6 {
        return Err(format!("ogee offset: throat radius {}\" too small for the {}\" seam tab", fmt_g(r_throat_net), fmt_g(tab)));
    }
    let e = Pt::new(0.0, 0.0);
    let mid_e = -theta;
    let f = at(e, mid_e, r_heel_net + r_throat_net, 0.0);
    let (conn_f, mid_f) = (180.0, 180.0 - theta);
    let mut ents: Vec<Entity> = Vec::new();
    let lines = |pts: &[Pt], ents: &mut Vec<Entity>| {
        for w in pts.windows(2) {
            ents.push(Line::new(w[0], w[1]).into());
        }
    };
    lines(&conn_plane_pts(e, 0.0, r_throat_net, r_throat_cut, r_heel_net, r_heel_cut, a_a, clip_a)?, &mut ents);
    ents.push(Arc::new(e, r_heel_cut, 0.0, mid_e).into());
    ents.push(Arc::new(f, r_throat_cut, mid_f, conn_f).into());
    lines(&conn_plane_pts(f, conn_f, r_throat_net, r_throat_cut, r_heel_net, r_heel_cut, a_b, clip_b)?, &mut ents);
    ents.push(Arc::new(f, r_heel_cut, conn_f, mid_f).into());
    ents.push(Arc::new(e, r_throat_cut, mid_e, 0.0).into());
    Ok(Path::new(cut_entities(ents), true).normalized())
}

/// The ogee offset's four pieces (final outlines, no notch pass).
pub fn ogee_offset(item: &Item, std: &Standards) -> Result<PatternResult, String> {
    let w = item_num(item, "width").ok_or("no width was given - this fitting needs its width (in inches)")?;
    let d = item_num(item, "depth").ok_or("no depth was given - this fitting needs its depth (in inches)")?;
    let length = item_num(item, "length").ok_or("no length was given - this fitting needs its length (in inches)")?;
    let mut hy = item_num(item, "offset_y").unwrap_or(0.0);
    let hx = item_num(item, "offset_x").unwrap_or(0.0);
    if hy == 0.0 && hx == 0.0 {
        hy = item_num(item, "offset").unwrap_or(0.0);
    }
    if hy != 0.0 && hx != 0.0 {
        return Err("ogee offset: give ONE jog (offset_y or offset_x), not both".into());
    }
    if w <= 0.0 || d <= 0.0 {
        return Err("ogee offset needs positive width and depth".into());
    }
    let (h, inplane, cross) = if hy != 0.0 { (hy, d, w) } else { (hx, w, d) };
    let (theta, r_heel, r_throat) = solve_offset_geometry(length, h, inplane)?;
    let (ka, kb) = (item_str(item, "end_a", "s_and_drive"), item_str(item, "end_b", "s_and_drive"));
    let (ea, eb) = (std.end(ka)?, std.end(kb)?);
    let a_a = end_allow(ea, ka, flange_depth(item, "end_a_flange")?);
    let a_b = end_allow(eb, kb, flange_depth(item, "end_b_flange")?);
    let seam_key = item_str(item, "seam", "pittsburgh");
    let seam = std.seam(seam_key)?;
    let pocket = num(seam, "allow_a", 0.0);
    let tab = num(seam, "allow_b", 0.0);
    let clip_a = truthy(ea.get("corner_clip_45")) && a_a > 0.0 && tab <= 0.0;
    let clip_b = truthy(eb.get("corner_clip_45")) && a_b > 0.0 && tab <= 0.0;
    let cheek = cheek_outline(r_heel, r_throat, theta, tab, a_a, a_b, clip_a, clip_b)?;
    let th = std.arc_radians(theta);
    let taper_t = std.cam_num("taper_deg", 10.0).to_radians().tan();
    let s_edge_len = th * (r_heel + r_throat);
    let mut res = PatternResult::new("ogee_offset");
    for name in ["CHK1", "CHK2"] {
        let mut b = Blank::new(name, cheek.clone());
        b.set("piece", name);
        b.set_f64("heel_r", r_heel);
        b.set_f64("throat_r", r_throat);
        b.set_f64("sweep_deg", theta);
        res.blanks.push(b);
    }
    for name in ["TOPW", "BOTW"] {
        let path = wrapper_outline_seamed(s_edge_len, cross, pocket, ea, eb, a_a, a_b, taper_t, None, None, None, false, false)?;
        let mut b = Blank::new(name, path);
        b.set("piece", name);
        b.set_f64("arc_len", s_edge_len);
        b.set_f64("pocket", pocket);
        res.blanks.push(b);
    }
    // the seam map: each cheek boundary is one heel arc and one throat arc (the S swaps
    // roles at the tangency); from end A the top edge runs heel-E then throat-F (TOPW:
    // heel first), the bottom edge throat-E then heel-F. The cheek's centre E sits at the
    // origin before the outline is moved: the shift is read off the first arc
    if let Some((sx, sy)) = cheek.entities.iter().find_map(|e| match e {
        crate::geometry::Entity::Arc(a) => Some((a.center.x, a.center.y)),
        _ => None,
    }) {
        use crate::seam_map::{EdgeOpts, arc_pts, pair, role_kind, seam_edge, set_edges};
        let trad = theta.to_radians();
        let fc = at(Pt::new(0.0, 0.0), -theta, r_heel + r_throat, 0.0);
        let mv = |a: Vec<(f64, f64)>, b: Vec<(f64, f64)>| a.into_iter().chain(b).map(|(x, y)| (x + sx, y + sy)).collect::<Vec<_>>();
        let top = mv(arc_pts(0.0, 0.0, r_heel, 0.0, -theta, 0.25), arc_pts(fc.x, fc.y, r_throat, 180.0 - theta, 180.0, 0.25));
        let bot = mv(arc_pts(0.0, 0.0, r_throat, 0.0, -theta, 0.25), arc_pts(fc.x, fc.y, r_heel, 180.0 - theta, 180.0, 0.25));
        let (a_top, a_bot) = ((-theta / 2.0).to_radians(), (180.0 - theta / 2.0).to_radians());
        let (ck, wr) = (role_kind(seam, 'b', seam_key), role_kind(seam, 'a', seam_key));
        let nl = (r_heel + r_throat) * trad;
        let base = vec![
            seam_edge("CHK1", "top", ck, seam_key, tab, None, &top, &EdgeOpts { out: Some((a_top.cos(), a_top.sin())), net_len: Some(nl), avoid: Some(vec![r_heel * trad]), ..Default::default() })?,
            seam_edge("CHK1", "bottom", ck, seam_key, tab, None, &bot, &EdgeOpts { out: Some((a_bot.cos(), a_bot.sin())), net_len: Some(nl), avoid: Some(vec![r_throat * trad]), ..Default::default() })?,
        ];
        for b in res.blanks.iter_mut() {
            let es = match b.name.as_str() {
                "CHK1" => base.clone(),
                "CHK2" => base.iter().map(|e| {
                    let mut e = e.clone();
                    e["piece"] = Value::String("CHK2".into());
                    e
                }).collect(),
                w => {
                    let o = |out| EdgeOpts { out: Some(out), ..Default::default() };
                    vec![
                        seam_edge(w, "left", wr, seam_key, pocket, None, &[(pocket, a_a), (pocket, a_a + s_edge_len)], &o((-1.0, 0.0)))?,
                        seam_edge(w, "right", wr, seam_key, pocket, None, &[(pocket + cross, a_a), (pocket + cross, a_a + s_edge_len)], &o((1.0, 0.0)))?,
                    ]
                }
            };
            set_edges(b, es);
        }
        res.joints = crate::seam_map::link(&mut res.blanks, &[pair(("CHK1", "top"), ("TOPW", "left")), pair(("CHK2", "top"), ("TOPW", "right")), pair(("CHK1", "bottom"), ("BOTW", "left")), pair(("CHK2", "bottom"), ("BOTW", "right"))], seam_key)?;
        if tab <= 0.0 && pocket <= 0.0 {
            for j in &mut res.joints {
                j["family"] = Value::String("weld".into());
            }
        }
    }
    let label = text(seam, "label", seam_key);
    res.notes.push(format!(
        "Ogee offset: {}x{}, length {}, offset {} - heel R{r_heel:.3} / throat R{r_throat:.3}, turn {theta:.3} deg per half (two-arc-center S, handbook Fig.41)",
        fmt_g(w),
        fmt_g(d),
        fmt_g(length),
        fmt_g(h)
    ));
    res.notes.push(format!(
        "seamed construction ({label}): male {}\" tab on both cheek arcs (heel R+tab, throat R-tab), female {}\" pocket on both wrapper edges - the SAME rule as radius_elbow.py",
        fmt_g(tab),
        fmt_g(pocket)
    ));
    res.warnings.push("ogee construction solves for EXACT mid-span tangency (the handbook's own recommendation); cut parts show a small ~1.1-1.3\" straight joggle at each mid-span meeting that this build does NOT reproduce - governing rule unresolved - first article before production".into());
    res.warnings.push("connector-plane end taper is a plain net<->cut line; cut parts show a finer two-segment witness+taper detail there that this build simplifies away - first article before production".into());
    res.warnings.push("wrapper construction (female pocket both edges, radius_elbow's seamed-wrapper rule) is INFERRED for the ogee - no cheek+wrapper pairing has been confirmed against a cut part - first article before production".into());
    for (tag, e, clip, allow) in [("end_a", ea, clip_a, a_a), ("end_b", eb, clip_b, a_b)] {
        if allow <= 0.0 || !truthy(e.get("corner_clip_45")) {
            continue;
        }
        let lab = text(e, "label", "");
        res.warnings.push(if clip {
            format!("{tag} '{lab}' flange ({}\"): the cheek connector-plane extension's FAR corner cuts the MEASURED 45-deg corner_clip_45 diagonal (leg == the flange depth, confirmed 0.5\"/1.0\" flat-panel corners at 0.000-0.001\" residual). The NEAR corner - where this extension meets the net arc touchdown - has no reference cut part on any curved fitting and keeps the existing square-extension touchdown unchanged (generic fallback). VERIFY first article before cutting a flanged ogee.", fmt_g(allow))
        } else {
            format!("{tag} '{lab}' flange ({}\"): the cheek's near touchdown is the seam-tab TAPER (tab > 0), not a plain net-arc point, so the corner_clip_45 rule does not apply here - a flange corner AT a seam strip is an open case, unresolved for any curved fitting. Existing square-extension touchdown kept unchanged (generic fallback). VERIFY first article before cutting a flanged, seamed ogee.", fmt_g(allow))
        });
        res.warnings.push(format!("{tag} wrapper end: the ogee wrapper always cuts through _wrapper_outline_seamed's square-end/pocket-strip topology (this module reuses radius_elbow's construction verbatim, see docstring), so the wrapper's end-allowance corner always meets that strip - an open flange-meets-seam-strip case (not corner_clip_45), same as radius_elbow's and transition_rect's identical open case. Square end extension used, no clip. VERIFY first article."));
    }
    Ok(res)
}

/// The ogee offset as a job item.
pub fn ogee_offset_blanks(item: &Item, std: &Standards) -> Result<ItemOutput, JobError> {
    let name = item_str(item, "name", "item");
    let res = ogee_offset(item, std).map_err(|e| JobError::new(format!("{name}: {e}")))?;
    let problems = res.check();
    if !problems.is_empty() {
        return Err(JobError::new(format!("engine self-check failed: {problems:?}")));
    }
    let mark = item.get("name").and_then(Value::as_str).unwrap_or("OGEE").to_string();
    Ok(ItemOutput { pattern: res.pattern.clone(), blanks: expand_qty(item, &res, &mark), notes: res.notes, warnings: res.warnings, kind: res.kind, construction: res.construction, face_split: res.face_split, joints: res.joints, ..Default::default() })
}
