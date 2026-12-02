//! What the page draws and reports of a whole job (`jobrun.job_geometry`): the job run,
//! every sheet's pieces as polylines with their holes, bend lines, box, net area, scope
//! tags, filler and segment marks, the sheet's stock, feed, shear and the machine's
//! lead-ins and lead-outs; the programs, the notes, the items left out, the machine and
//! the coil line's summary. Every coordinate is rounded to 4 places as the page gets it.

use almostcam_engine::blank::Blank;
use almostcam_engine::geometry::{Entity, polyline_points};
use almostcam_engine::job::{Job, JobError};
use almostcam_engine::nest::py_round;
use almostcam_engine::pipeline::gauge_word;
use almostcam_engine::run::JobRun;
use almostcam_engine::scopes::{scope_of, values_in};
use almostcam_engine::standards::{Standards, truthy};
use almostcam_post::Sheet;
use almostcam_post::programs::{Post, job_programs_posts, post_for};
use almostcam_post::toolpath::{cut_options, leads_on, sheet_toolpath};
use serde_json::{Map, Value, json};

fn r4(x: f64) -> Value {
    Value::from(py_round(x, 4))
}

/// A walk as [[x, y] ...], arcs at `seg` chords a turn, each rounded to 4 places.
fn points(ents: &[Entity], seg: usize) -> Value {
    Value::from(polyline_points(ents, seg).iter().map(|p| json!([r4(p.x), r4(p.y)])).collect::<Vec<_>>())
}

/// A flat piece's net area in square inches: its outline with every hole cut out.
pub fn blank_net_area(b: &Blank) -> f64 {
    let a = b.outline.signed_area().abs() - b.holes.iter().map(|h| h.signed_area().abs()).sum::<f64>();
    a.max(0.0)
}

/// Degrees as the page reads them: a whole number for the axis turns, else 4 places.
fn rot_value(r: f64) -> Value {
    if r == r.trunc() { Value::from(r as i64) } else { r4(r) }
}

fn placement(b: &Blank) -> Value {
    let meta = &b.meta;
    let item = meta.get("item").and_then(Value::as_object).cloned().unwrap_or_default();
    let rot = meta.get("rot_deg").filter(|v| truthy(Some(v))).and_then(Value::as_f64).unwrap_or(0.0);
    let flip = meta.get("flip").filter(|v| truthy(Some(v))).and_then(Value::as_f64).unwrap_or(0.0) as i64;
    let bb = b.outline.bbox();
    let mut p = json!({
        "name": b.name,
        "pid": meta.get("pid").cloned().unwrap_or(Value::String(String::new())),
        "item": item.get("name").cloned().unwrap_or(Value::String(String::new())),
        "rot": rot_value(rot),
        "flip": flip,
        "pts": points(&b.outline.entities, 64),
        "bends": b.bend_lines.iter().map(|l| json!([r4(l.a.x), r4(l.a.y), r4(l.b.x), r4(l.b.y)])).collect::<Vec<_>>(),
        "bbox": bb.iter().map(|v| r4(*v)).collect::<Vec<_>>(),
        "holes": b.holes.iter().map(|h| points(&h.entities, 64)).collect::<Vec<_>>(),
        "area": r4(blank_net_area(b)),
        "scope": scope_of(&item),
    });
    if truthy(meta.get("filler")) {
        p["filler"] = Value::Bool(true);
    }
    if let Some(seg) = meta.get("segment").filter(|v| truthy(Some(v))) {
        p["segment"] = seg.clone();
    }
    p
}

/// Every lead-in and lead-out the machine adds on the sheet, as polylines (none
/// without a machine, or on a machine with no leads).
fn sheet_leads(sheet: &Sheet, std: &Standards) -> Value {
    let Some(m) = almostcam_engine::machines::machine_of(std) else { return json!([]) };
    if !leads_on(&cut_options(Some(m), std)) {
        return json!([]);
    }
    let mut out = Vec::new();
    for op in sheet_toolpath(sheet, Some(m), std, &mut Vec::new()) {
        for seg in [&op.lead_in, &op.lead_out] {
            if !seg.is_empty() {
                out.push(points(seg, 16));
            }
        }
    }
    Value::from(out)
}

/// The job's machine for the page: its summary, the stock picked and its numbers.
pub fn machine_payload(std: &Standards) -> Result<Value, String> {
    let Some(m) = almostcam_engine::machines::machine_of(std) else { return Ok(Value::Null) };
    let mut d = almostcam_engine::machines::machine_summary(m, std)?;
    d["stock"] = m.get("_stock").cloned().unwrap_or(Value::Null);
    d["stock_nums"] = m.get("_stock_nums").cloned().unwrap_or_else(|| json!({}));
    Ok(d)
}

/// The coil line's summary, when anything goes to it (routed pieces or coil-line sheets).
fn coil_line_payload(run: &JobRun, programs: &[String], std: &Standards) -> Result<Value, String> {
    if run.coil_line.is_empty() && !run.sheets.iter().any(|s| s.stock_mode.as_deref() == Some("coil_sheet")) {
        return Ok(Value::Null);
    }
    Ok(crate::coil_line::summary(&crate::coil_line::coil_line_rows(run, programs, std)?))
}

/// Everything the page needs to draw and report a job. `skip_failed`: items that fail
/// are left out and listed in `item_errors`; otherwise the first bad item refuses the job.
pub fn job_geometry(job: &Job, std: &Standards, skip_failed: bool) -> Result<Value, JobError> {
    job_geometry_with_errors(job, std, skip_failed).map_err(|e| e.0)
}

/// `job_geometry`, a refusal carrying the items that failed when no item can be cut
/// (`run::run_job_with_errors`).
pub fn job_geometry_with_errors(job: &Job, std: &Standards, skip_failed: bool) -> Result<Value, (JobError, Vec<almostcam_engine::run::ItemError>)> {
    let run = almostcam_engine::run::run_job_with_errors(job, std, skip_failed)?;
    geometry_of_run(job, std, &run).map_err(|e| (e, Vec::new()))
}

/// What the page draws of a run already made.
pub fn geometry_of_run(job: &Job, std: &Standards, run: &JobRun) -> Result<Value, JobError> {
    let std = run.std_or(std);
    let material = run.material.clone();
    let (progs, post_notes, sheet_posts) = job_programs_posts(job, std, run).map_err(JobError::new)?;
    let feed = match sheet_posts.first() {
        Some(p) => p.feed(),
        None => post_for(job, std, run.gauge.as_deref().unwrap_or(""), &material).map_err(JobError::new)?.feed(),
    };
    let mut notes = run.notes.clone();
    notes.extend(post_notes);
    let mut sheets = Vec::new();
    for (i, (s, post)) in run.sheets.iter().zip(&sheet_posts).enumerate() {
        let sheet = Sheet::of(s, i);
        let placements: Vec<Value> = s.placements.iter().map(|pl| placement(&pl.blank)).collect();
        // utilisation: the parts over the stock the sheet is cut from - a remnant or a
        // fixed sheet whole, the coil to the separation cut
        let util_len = s.remnant.as_ref().map_or_else(|| s.used_length(), |r| r.len);
        let across = [s.coil_height, s.stock_width].into_iter().flatten().find(|v| *v != 0.0).unwrap_or(run.coil_width);
        let util = s.part_area() / (util_len * across) * 100.0;
        let shear = match post {
            Post::Machine(m) => m.shear_on(&sheet),
            _ => true,
        };
        let scopes: Vec<Map<String, Value>> = placements.iter().map(|p| p["scope"].as_object().cloned().unwrap_or_default()).collect();
        let (smat, sgauge) = s.stock.clone().unwrap_or_else(|| (material.clone(), gauge_word(run.gauge.as_deref().unwrap_or(""))));
        let mut d = json!({
            "index": i,
            "placements": placements,
            "separation_x": r4(s.separation_x),
            "used_length": py_round(s.used_length(), 3),
            "utilisation": py_round(util, 1),
            "utilisation_base": if s.remnant.is_some() { "remnant" } else if s.stock_length.is_some_and(|l| l != 0.0) { "sheet" } else { "coil" },
            "material": smat,
            "gauge": sgauge,
            "feed": post.feed(),
            "stock_mode": s.stock_mode,
            "stock_width": s.stock_width,
            "stock_length": s.stock_length,
            "shear": shear,
            "leads": sheet_leads(&sheet, std),
            "scopes": values_in(scopes.iter()),
        });
        if let Some(r) = &s.remnant {
            d["remnant"] = json!({"id": r.id, "w": r.w, "len": r.len, "gauge": r.gauge, "material": r.material});
            d["coil_height"] = json!(s.coil_height);
        }
        sheets.push(d);
    }
    let names: Vec<String> = progs.iter().map(|(n, _)| n.clone()).collect();
    let weight = notes
        .iter()
        .find_map(|n| n.strip_prefix("metal weight:"))
        .and_then(|w| w.split("lb").next())
        .and_then(|w| w.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    let gauge = match job.doc.get("gauge").filter(|v| truthy(Some(v))) {
        Some(g) => g.clone(),
        None => run.gauge.clone().map_or(Value::Null, Value::String),
    };
    let item_errors: Vec<Value> = run
        .item_errors
        .iter()
        .map(|e| {
            let mut v = json!({"id": e.id, "name": e.name, "index": e.index, "type": e.typ, "message": e.message, "kind": e.kind});
            if let Some(a) = &e.ask {
                v["ask"] = a.clone();
            }
            v
        })
        .collect();
    Ok(json!({
        "coil_width": run.coil_width,
        "feed": feed,
        "gauge": gauge,
        "weight_lb": py_round(weight, 1),
        "material": material,
        "sheets": sheets,
        "programs": progs.iter().map(|(n, g)| json!({"name": n, "gcode": g})).collect::<Vec<_>>(),
        "notes": notes,
        "report": run.report(),
        "item_errors": item_errors,
        "items_total": job.items.len(),
        "machine": machine_payload(std).map_err(JobError::new)?,
        "coil_line": coil_line_payload(run, &names, std).map_err(JobError::new)?,
    }))
}
