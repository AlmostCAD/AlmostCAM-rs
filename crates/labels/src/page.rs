//! The page's own data: what the program's UI server answers the page, each as a
//! library function returning the same JSON (the command line's `almostcam api ...`
//! prints it).
//!
//! What belongs to the running program rather than to the standards - the licence state,
//! where the standards file lives, the version, whether a folder can be shown on this
//! machine, the first-run state - comes in [`PageEnv`].

use almostcam_engine::pipeline::SUPPORTED_TYPES;
use almostcam_engine::standards::{Standards, as_f64, truthy};
use serde_json::{Map, Value, json};

/// The running program's side of the page's data.
#[derive(Clone, Debug)]
pub struct PageEnv {
    pub version: String,
    /// The licence state ([`unrestricted_license`]: no licence check is ported).
    pub license: Value,
    /// The active standards file: {name, path, neutral}.
    pub profile: Value,
    pub can_open_folder: bool,
    /// The first-run state: {pending, done_at, neutral, checklist}.
    pub first_run: Value,
}

/// The licence block the page reads to start: this build has no licence check, so it is
/// the "off in this build" state with every key a checked state carries (the page shows
/// its card and words from them). Nothing is read, nothing is sent anywhere.
pub fn unrestricted_license() -> Value {
    json!({
        "status": "unrestricted", "enforced": false,
        "licensee": "", "tier": "", "seats": 0, "expires": "",
        "days_left": null, "machine_match": null, "grace_days_left": null,
        "reason": "licensing is off in this build - every feature and every cut program is available",
        "path": "", "machine": "",
        "card_title": "LICENSE \u{2014} OFF IN THIS BUILD",
        "help": "Licensing is switched off in this build, so every feature and every cut program is available. No license file is read or needed, no cut program or G-code text is withheld, and no subscription is checked. This build carries no license check to turn on.",
        "help_short": "licensing is off in this build",
        "turn_on": "this build carries no license check - nothing is read and nothing is sent",
    })
}

impl Default for PageEnv {
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            license: unrestricted_license(),
            profile: json!({"name": "", "path": "", "neutral": true}),
            can_open_folder: false,
            first_run: json!({"pending": false, "checklist": []}),
        }
    }
}

/// The posts a job can name (the port's own ids).
pub fn posts() -> Value {
    json!([
        {"id": "table", "label": "Plasma table G-code", "ext": ".cnc"},
        {"id": "dxf", "label": "Generic DXF (per-sheet)", "ext": ".dxf"},
    ])
}

/// "measured", "verify" or "" for a standards entry.
fn flag(v: &Value) -> &'static str {
    if truthy(v.get("measured")) {
        "measured"
    } else if truthy(v.get("verify")) {
        "verify"
    } else {
        ""
    }
}

fn entries<'a>(std: &'a Standards, block: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    std.block(block).iter().filter(|(k, _)| !k.starts_with('_'))
}

/// What the takeoff's spec picker lists: every spec, low pressures first (by size, the
/// positive before the negative), then those with none, by label.
pub fn spec_list(std: &Standards) -> Vec<Value> {
    let mut out: Vec<(Option<f64>, String, Value)> = almostcam_engine::specs::specs_of(std)
        .into_iter()
        .map(|(k, s)| {
            let label = s.get("label").map(almostcam_engine::pipeline::py_str).unwrap_or_else(|| k.clone());
            let p = s.get("pressure").cloned().unwrap_or(Value::Null);
            let v = json!({"key": k, "label": label.clone(), "pressure": p, "material": s.get("material").cloned().unwrap_or(json!("")), "verify": truthy(s.get("verify"))});
            (p.as_f64(), label, v)
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |x: &(Option<f64>, String, Value)| (x.0.is_none(), x.0.unwrap_or(0.0).abs(), -x.0.unwrap_or(0.0));
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(ka.2.total_cmp(&kb.2)).then(a.1.cmp(&b.1))
    });
    out.into_iter().map(|x| x.2).collect()
}

/// The connector library editor's fields: (key, label, unit).
pub const END_FIELDS: [(&str, &str, &str); 13] = [
    ("label", "Name", "text"),
    ("allow", "Metal allowance", "in"),
    ("liner_allow", "Liner allowance (lined duct)", "in"),
    ("notch_depth", "V-notch depth (0 = the allowance)", "in"),
    ("notch_splay_deg", "V-notch splay", "deg"),
    ("notch_chamfer_45", "45 deg entry chamfer", "in"),
    ("end_cutback", "End cutback", "in"),
    ("seam_setback", "Seam setback", "in"),
    ("rod_setback", "Rod hole setback (blank = allowance + standard)", "in"),
    ("max_gauge", "Max gauge (heaviest it forms)", "ga"),
    ("next", "Next connector (heavier metal)", "key"),
    ("cost", "Cost per end", "$"),
    ("labor_min", "Labor per end", "min"),
];

/// The seam library editor's fields: (key, label, unit).
pub const SEAM_FIELDS: [(&str, &str, &str); 12] = [
    ("label", "Name", "text"),
    ("allow_a", "Female (pocket) allowance", "in"),
    ("allow_b", "Male (tab) allowance", "in"),
    ("liner_allow_a", "Female liner allowance", "in"),
    ("liner_allow_b", "Male liner allowance", "in"),
    ("taper_deg", "Relief taper", "deg"),
    ("notch_splay_deg", "Break notch splay", "deg"),
    ("notch_chamfer_45", "Break notch chamfer", "in"),
    ("max_gauge", "Max gauge (heaviest it forms)", "ga"),
    ("next", "Next seam (heavier metal)", "key"),
    ("cost_per_ft", "Cost per foot", "$"),
    ("labor_min_per_ft", "Labor per foot", "min"),
];

/// Which DXF layer set the programs' DXFs are written with: "cad" when the standards
/// carry `dxf.layers`, else "classic"; and the layer names.
pub fn dxf_layers(std: &Standards) -> Value {
    let named = std.block("dxf").get("layers").and_then(Value::as_object).is_some_and(|o| !o.is_empty());
    let mut names: Vec<String> = Vec::new();
    for (n, _) in almostcam_dxf::layers(std) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    json!({"convention": if named { "cad" } else { "classic" }, "names": names})
}

/// `GET /api/options`: everything the page's pickers list - the types, seams, connectors,
/// gauge tables, feeds, weights, estimating rates, the coil, the machines, the DXF layer
/// set, the specs and the library editor's fields.
pub fn options(std: &Standards, env: &PageEnv) -> Value {
    let mut weights = Map::new();
    for (mk, mv) in entries(std, "materials") {
        let mut gz = Map::new();
        for (gk, gv) in mv.get("gauges").and_then(Value::as_object).into_iter().flatten() {
            if let Some(lb) = gv.get("lb_sqft").filter(|v| !v.is_null()).and_then(as_f64) {
                gz.insert(gk.clone(), json!(lb));
            }
        }
        if !gz.is_empty() {
            weights.insert(mk.clone(), Value::Object(gz));
        }
    }
    let seams: Vec<Value> = entries(std, "seams")
        .filter(|(_, v)| !truthy(v.get("hidden")) && v.get("joins").and_then(Value::as_str) != Some("face"))
        .map(|(k, v)| json!({"key": k, "label": v.get("label").cloned().unwrap_or(json!(k)), "flag": flag(v), "forms_corner": truthy(v.get("forms_corner"))}))
        .collect();
    let ends: Vec<Value> = entries(std, "ends")
        .filter(|(_, v)| !truthy(v.get("hidden")))
        .map(|(k, v)| json!({"key": k, "label": v.get("label").cloned().unwrap_or(json!(k)), "flag": flag(v), "allow": v.get("allow").cloned().unwrap_or(json!(0.0))}))
        .collect();
    let mut tables = Map::new();
    for (k, g) in entries(std, "gauge_tables") {
        let mut gs: Vec<&String> = g.as_object().into_iter().flatten().map(|(s, _)| s).filter(|s| !s.starts_with('_')).collect();
        gs.sort_by_key(|s| std::cmp::Reverse(s.trim().parse::<i64>().unwrap_or(0)));
        tables.insert(k.clone(), json!(gs));
    }
    let feeds: Map<String, Value> = std.cam().get("feeds_by_gauge").and_then(Value::as_object).into_iter().flatten().filter(|(k, _)| !k.starts_with('_')).map(|(k, v)| (k.clone(), v.clone())).collect();
    let estimating: Map<String, Value> = entries(std, "estimating")
        .filter(|(k, _)| *k != "note" && *k != "verify")
        .map(|(k, v)| {
            let v = match v.as_object() {
                Some(o) => Value::Object(o.iter().filter(|(kk, _)| !kk.starts_with('_')).map(|(a, b)| (a.clone(), b.clone())).collect()),
                None => v.clone(),
            };
            (k.clone(), v)
        })
        .collect();
    let machines = match almostcam_engine::machines::machine_list(std) {
        Ok(l) => json!({"list": l, "default": std.cam().get("machine").filter(|v| truthy(Some(v))).cloned().unwrap_or(Value::Null), "error": Value::Null}),
        Err(e) => json!({"list": [], "default": std.cam().get("machine").filter(|v| truthy(Some(v))).cloned().unwrap_or(Value::Null), "error": e}),
    };
    let mut o = Map::new();
    o.insert("supported_types".into(), json!(SUPPORTED_TYPES));
    o.insert("license".into(), env.license.clone());
    o.insert("seams".into(), Value::Array(seams));
    o.insert("ends".into(), Value::Array(ends));
    o.insert("gauge_tables".into(), Value::Object(tables));
    o.insert("default_table".into(), std.block("gauge_tables").get("_default").cloned().unwrap_or(Value::Null));
    o.insert("feeds_by_gauge".into(), Value::Object(feeds));
    o.insert("weights".into(), Value::Object(weights));
    o.insert("estimating".into(), Value::Object(estimating));
    o.insert("coil_width".into(), std.cam().get("coil_width").cloned().unwrap_or(json!(60.0)));
    o.insert("profile".into(), env.profile.clone());
    o.insert("posts".into(), posts());
    o.insert("machines".into(), machines);
    o.insert("dxf_layers".into(), dxf_layers(std));
    o.insert("version".into(), json!(env.version));
    o.insert("can_open_folder".into(), json!(env.can_open_folder));
    o.insert("first_run".into(), env.first_run.clone());
    o.insert("specs".into(), Value::Array(spec_list(std)));
    o.insert("default_spec".into(), almostcam_engine::specs::default_spec_key(std).map_or(Value::Null, Value::String));
    o.insert("end_fields".into(), json!(END_FIELDS.iter().map(|f| [f.0, f.1, f.2]).collect::<Vec<_>>()));
    o.insert("seam_fields".into(), json!(SEAM_FIELDS.iter().map(|f| [f.0, f.1, f.2]).collect::<Vec<_>>()));
    Value::Object(o)
}

/// A refusal the page gets back (HTTP 400): {error, kind, ask?} - the sentence, "job",
/// and a question's ask (what the person can pick) when the engine asks first.
pub fn refusal(e: &almostcam_engine::job::JobError) -> Value {
    let mut o = Map::new();
    o.insert("error".into(), json!(e.message));
    o.insert("kind".into(), json!("job"));
    if let almostcam_engine::job::ErrorKind::Question { ask } = &e.kind
        && truthy(Some(ask))
    {
        o.insert("ask".into(), ask.clone());
    }
    Value::Object(o)
}

fn r4(x: f64) -> Value {
    Value::from(almostcam_engine::nest::py_round(x, 4))
}

/// The job's machine and stock, which the page posts on every one-item call, taken off
/// the item: the standards on that machine's stock (`None` = the standards as they are),
/// or the refusal.
pub fn item_machine_std(item: &mut almostcam_engine::job::Item, std: &Standards) -> Result<Option<Standards>, Value> {
    let mut mjob = Map::new();
    for k in ["machine", "stock"] {
        if truthy(item.get(k)) {
            mjob.insert(k.into(), item[k].clone());
        }
    }
    for k in ["machine", "stock"] {
        item.shift_remove(k);
    }
    if mjob.is_empty() {
        return Ok(None);
    }
    almostcam_engine::machines::apply_machine(Some(&mjob), std).map(Some).map_err(|e| refusal(&almostcam_engine::job::JobError::new(e)))
}

/// `POST /api/blank`: one item's true notched pieces, as the pattern panes draw them.
/// The item is cut once (`qty` 1), on the machine and stock the page posts with it
/// (`machine` / `stock`, taken off the item), segmented when its method asks. Each
/// piece: its box (W, H), outline points, bend lines and holes in the box's frame (4
/// places), whether it fits the stock, its net area, coil edge, seam edges, connector
/// side and role, face split piece and segment; then the item's warnings, notes, the
/// construction cut, the face split as resolved, the spec engine's report and the seam
/// joints. A refusal is the page's 400 answer ([`refusal`]).
pub fn blank(item: &almostcam_engine::job::Item, std: &Standards) -> Result<Value, Value> {
    use almostcam_engine::job::JobError;
    use almostcam_engine::{pipeline, run, segmenting};
    let fail = |e: JobError| refusal(&e);
    let mut item = item.clone();
    item.insert("qty".into(), json!(1));
    let mstd = item_machine_std(&mut item, std)?;
    let std = mstd.as_ref().unwrap_or(std);
    let seg_on = segmenting::resolve_method(Some(&item), None, std).map_err(|e| fail(JobError::new(e)))? != "off";
    let out = {
        let _defer = segmenting::deferring(seg_on);
        pipeline::blanks_for_item(&item, std).map_err(fail)?
    };
    let none = Map::new();
    let stock = run::item_stock_std(&item, &none, &out.gauge, std);
    let (blanks, seg_notes) = segmenting::segment_item(out.blanks.clone(), &item, None, &stock, false).map_err(|e| fail(JobError::stock(e)))?;
    let meta = |b: &almostcam_engine::Blank, k: &str| b.meta.get(k).cloned().unwrap_or(Value::Null);
    let pieces: Vec<Value> = blanks
        .iter()
        .map(|b| {
            let [x0, y0, x1, y1] = b.outline.bbox();
            let pts = |ents: &[almostcam_engine::geometry::Entity]| {
                Value::Array(almostcam_engine::geometry::polyline_points(ents, 64).iter().map(|q| json!([r4(q.x - x0), r4(q.y - y0)])).collect())
            };
            let mut o = Map::new();
            o.insert("name".into(), json!(b.name));
            o.insert("W".into(), r4(x1 - x0));
            o.insert("H".into(), r4(y1 - y0));
            o.insert("pts".into(), pts(&b.outline.entities));
            o.insert("bends".into(), Value::Array(b.bend_lines.iter().map(|l| json!([r4(l.a.x - x0), r4(l.a.y - y0), r4(l.b.x - x0), r4(l.b.y - y0)])).collect()));
            o.insert("fits".into(), json!(pipeline::piece_fits_stock(b, &stock)));
            o.insert("holes".into(), Value::Array(b.holes.iter().map(|h| pts(&h.entities)).collect()));
            o.insert("area".into(), r4(crate::job_geometry::blank_net_area(b)));
            o.insert("coil_edge".into(), json!(truthy(b.meta.get("coil_edge"))));
            o.insert("seam_edges".into(), b.meta.get("seam_edges").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([])));
            for k in ["conn_side", "conn_role", "face", "face_pc", "face_pcs", "segment"] {
                o.insert(k.into(), meta(b, k));
            }
            Value::Object(o)
        })
        .collect();
    let mut o = Map::new();
    o.insert("blanks".into(), Value::Array(pieces));
    o.insert("warnings".into(), json!(out.warnings));
    o.insert("notes".into(), json!(out.notes.iter().chain(&seg_notes).collect::<Vec<_>>()));
    o.insert("construction".into(), json!(out.construction));
    o.insert("face_split".into(), Value::Object(out.face_split.clone()));
    o.insert("auto".into(), out.auto.clone().unwrap_or(Value::Null));
    o.insert("joints".into(), json!(out.joints));
    Ok(Value::Object(o))
}

/// Why a filler shop list was refused: the page's own refusal words (the 400 answer), or
/// the server's own failure (a 500).
#[derive(Debug, Clone, PartialEq)]
pub enum ShopListFail {
    Job(String),
    Server(String),
}

enum MaxErr {
    Bad,
    Infinite,
}

/// A filler part's MAX: `max(0, int(float(v or 0)))`.
fn whole_max(v: Option<&Value>) -> Result<i64, MaxErr> {
    let f = match v.filter(|v| truthy(Some(v))) {
        None => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => py_float(s).ok_or(MaxErr::Bad)?,
        Some(_) => return Err(MaxErr::Bad),
    };
    if f.is_nan() {
        return Err(MaxErr::Bad);
    }
    if f.is_infinite() {
        return Err(MaxErr::Infinite);
    }
    Ok((f.trunc() as i64).max(0))
}

/// Text read as Python's `float()` reads it (spaces around, inf / nan words).
fn py_float(s: &str) -> Option<f64> {
    let t = s.trim().replace('_', "");
    match t.to_ascii_lowercase().trim_start_matches(['+', '-']) {
        "inf" | "infinity" => return Some(if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }),
        "nan" => return Some(f64::NAN),
        _ => {}
    }
    t.parse().ok()
}

/// `POST /api/fillers/shop_list` {parts}: the job's filler parts cleaned for the shop's list.
/// Each part names an item, MAX is a whole number (0 for as many as fit), a name is 80
/// characters at most, and 200 parts at most are kept.
pub fn filler_parts_clean(body: &Map<String, Value>) -> Result<Vec<Value>, ShopListFail> {
    use almostcam_engine::pipeline::py_str;
    let job = |m: String| ShopListFail::Job(m);
    let Some(parts) = body.get("parts").and_then(Value::as_array) else {
        return Err(job("the filler list must be a list of parts".into()));
    };
    let mut clean = Vec::new();
    for (k, prt) in parts.iter().take(200).enumerate() {
        let k = k + 1;
        let item = prt.get("item").and_then(Value::as_object).filter(|i| truthy(i.get("type")));
        let Some(item) = item.filter(|_| prt.is_object()) else {
            return Err(job(format!("filler part {k} names no item - add it from the takeoff or as a plate")));
        };
        let mx = whole_max(prt.get("max")).map_err(|e| match e {
            MaxErr::Bad => job(format!("filler part {k}: MAX must be a whole number, 0 for as many as fit")),
            MaxErr::Infinite => ShopListFail::Server("OverflowError: cannot convert float infinity to integer".into()),
        })?;
        let name: String = prt.get("name").filter(|v| truthy(Some(v))).map(py_str).unwrap_or_else(|| py_str(&item["type"])).chars().take(80).collect();
        clean.push(json!({"name": name, "max": mx, "item": item}));
    }
    Ok(clean)
}

/// The cleaned parts become the shop's list in the standards `data` read from the file in use
/// (`fillers.parts`, and `fillers.on` when the request names it). `neutral_fillers` is the
/// neutral standards' own `fillers` block, the one a file without its own starts from. Returns
/// the `fillers` block now in `data`; the caller writes the file.
pub fn set_shop_fillers(data: &mut Value, clean: Vec<Value>, body: &Map<String, Value>, neutral_fillers: &Map<String, Value>) -> Result<Value, ShopListFail> {
    let mut blk = match data.get("fillers") {
        Some(Value::Object(o)) => o.clone(),
        _ => neutral_fillers.clone(),
    };
    blk.insert("parts".into(), Value::Array(clean));
    if body.contains_key("on") {
        blk.insert("on".into(), json!(truthy(body.get("on"))));
    }
    data.as_object_mut()
        .ok_or_else(|| ShopListFail::Server("AttributeError: the standards file is not a set of values".into()))?
        .insert("fillers".into(), Value::Object(blk.clone()));
    Ok(Value::Object(blk))
}

/// What a request body is, in the page's words ("a list", "text" ...).
pub fn json_kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "true/false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "dict",
    }
}

/// One fitting's request body (`/api/blank`, `/api/mesh`, `/api/split`): the item, or
/// the refusal of a body that is not a set of named fields.
pub fn item_body(payload: &Value, route: &str) -> Result<almostcam_engine::job::Item, Value> {
    match payload {
        Value::Object(o) => Ok(o.clone()),
        v => Err(refusal(&almostcam_engine::job::JobError::new(format!(
            "{route} needs one fitting - a set of named fields like {{\"type\": \"straight_rect\", \"width\": 20, ...}} - not {}",
            json_kind(v)
        )))),
    }
}

/// `POST /api/blank` as the server answers it: (HTTP status, body).
pub fn blank_answer(payload: &Value, std: &Standards) -> (u16, Value) {
    match item_body(payload, "/api/blank").and_then(|it| blank(&it, std)) {
        Ok(v) => (200, v),
        Err(e) => (400, e),
    }
}

/// `GET /api/fittings`: every fitting a takeoff can name (`fittings::catalog`) and the
/// program's version.
pub fn fittings(env: &PageEnv) -> Value {
    let mut c = almostcam_engine::fittings::catalog();
    c.as_object_mut().unwrap().insert("version".into(), json!(env.version));
    c
}

/// A set-of-named-values request body (`null` reads as an empty one), or the refusal.
pub fn named_body(payload: &Value, route: &str) -> Result<Map<String, Value>, Value> {
    match payload {
        Value::Null => Ok(Map::new()),
        Value::Object(o) => Ok(o.clone()),
        v => Err(refusal(&almostcam_engine::job::JobError::new(format!("{route} needs a set of named values, not {}", json_kind(v))))),
    }
}

/// `POST /api/spec_resolve` {item, job?}: the item with what the spec engine settled
/// (its report key left out), the report and one line per field it settled.
pub fn spec_resolve(payload: &Value, std: &Standards) -> (u16, Value) {
    let fail = |m: String| (400, json!({"error": m, "kind": "job"}));
    let body = match named_body(payload, "/api/spec_resolve") {
        Ok(b) => b,
        Err(e) => return (400, e),
    };
    let Some(item) = body.get("item").and_then(Value::as_object) else {
        return fail("/api/spec_resolve needs {item: {...}}".into());
    };
    let job = body.get("job").and_then(Value::as_object);
    match almostcam_engine::specs::resolve_item(item, std, job) {
        Ok((out, rep)) => {
            let clean: Map<String, Value> = out.into_iter().filter(|(k, _)| k != almostcam_engine::specs::REPORT_KEY).collect();
            let summary = almostcam_engine::specs::auto_summary(rep.as_ref());
            (200, json!({"item": clean, "auto": rep, "summary": summary}))
        }
        Err(e) => fail(e),
    }
}

/// `POST /api/notch_preview` {key, entry?, seam?}: what the corner designer draws for
/// one connector (`notch_designer::preview`), or the refusal.
pub fn notch_preview(payload: &Value, std: &Standards) -> (u16, Value) {
    let fail = |m: String| (400, json!({"error": m, "kind": "job"}));
    let body = match named_body(payload, "/api/notch_preview") {
        Ok(b) => b,
        Err(e) => return (400, e),
    };
    let Some(key) = body.get("key").and_then(Value::as_str) else {
        return fail("/api/notch_preview needs {key: <connector>}".into());
    };
    let entry = body.get("entry").and_then(Value::as_object);
    match almostcam_engine::notch_designer::preview(std, key, entry, body.get("seam").and_then(Value::as_str)) {
        Ok(v) => (200, v),
        Err(e) => fail(e),
    }
}

/// An error the Python server answers 500 with: its type and its words.
fn server_error(e: &str) -> (u16, Value) {
    let kind = if e.starts_with("unknown seam ") { "StandardsError" } else { "ValueError" };
    (500, json!({"error": format!("{kind}: {e}")}))
}

/// `POST /api/split` (one item, the same body as `/api/blank`): the split the takeoff
/// would put in the item's place (`split::propose_split` on the checked item) and
/// whether the item as posted needs one. Nothing is cut, nested or saved.
pub fn split(payload: &Value, std: &Standards) -> (u16, Value) {
    use almostcam_engine::split;
    let mut item = match item_body(payload, "/api/split") {
        Ok(it) => it,
        Err(e) => return (400, e),
    };
    let mstd = match item_machine_std(&mut item, std) {
        Ok(m) => m,
        Err(e) => return (400, e),
    };
    let std = mstd.as_ref().unwrap_or(std);
    let checked = match almostcam_engine::job::validate_item(&item, std) {
        Ok(it) => it,
        Err(e) => return (400, refusal(&e)),
    };
    let mut body = match split::propose_split(&checked, std) {
        Ok(v) => v,
        Err(e) => return server_error(&e),
    };
    match split::split_needed(&item, std) {
        Ok(n) => body.as_object_mut().unwrap().insert("split_needed".into(), json!(n)),
        Err(e) => return server_error(&e),
    };
    (200, body)
}

/// `POST /api/jobs/import_table` {text | xlsx_b64 | json, sheet?, header?, mapping?,
/// units?}: a takeoff table read, every row built into an item and checked
/// (`table_import`); nothing is cut or saved.
pub fn import_table(payload: &Value, std: &Standards) -> (u16, Value) {
    let body = match named_body(payload, "/api/jobs/import_table") {
        Ok(b) => b,
        Err(e) => return (400, e),
    };
    match crate::table_import::import_table(&body, std) {
        Ok(v) => (200, v),
        Err(crate::table_import::ImportError::Source(m)) => (400, json!({"error": m, "kind": "job"})),
        Err(crate::table_import::ImportError::Server(m)) => (500, json!({"error": m})),
    }
}

/// Base64 read as Python's `base64.b64decode` reads it (characters outside the alphabet
/// skipped), or its error's words.
fn b64decode_py(s: &str) -> Result<Vec<u8>, String> {
    if !s.is_ascii() {
        return Err("string argument should contain only ASCII characters".into());
    }
    let data: usize = s.bytes().take_while(|&c| c != b'=').filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').count();
    crate::png::b64decode(s).ok_or_else(|| {
        if data % 4 == 1 {
            format!("Invalid base64-encoded string: number of data characters ({data}) cannot be 1 more than a multiple of 4")
        } else {
            "Incorrect padding".into()
        }
    })
}

/// `POST /api/dxf/parse` {text | b64, units?, layers?}: a DXF file read into custom parts
/// (`dxf_import::parse_dxf`) with the standards' two tolerances. A file it refuses is
/// answered 200 with no parts and the reasons in `errors`.
pub fn dxf_parse(payload: &Value, std: &Standards) -> (u16, Value) {
    use almostcam_engine::dxf_import::{self as di, DxfFail, DxfOpts};
    let route = "/api/dxf/parse";
    let body = match named_body(payload, route) {
        Ok(b) => b,
        Err(e) => return (400, e),
    };
    let cam = std.data.get("cam").and_then(Value::as_object);
    let tol = |k: &str, d: f64| cam.and_then(|c| c.get(k)).cloned().unwrap_or(json!(d));
    let given = |k: &str| body.get(k).filter(|v| truthy(Some(v)));
    let opts = DxfOpts {
        units: given("units").cloned().unwrap_or(json!("auto")),
        flatten_tol: tol("dxf_flatten_tol", di::DEFAULT_FLATTEN_TOL),
        join_tol: tol("dxf_join_tol", di::DEFAULT_JOIN_TOL),
        layers: given("layers").cloned().unwrap_or(Value::Null),
    };
    let unreadable = |m: String| (400, json!({"error": format!("{route} could not read the request: {m}"), "kind": "job"}));
    let parsed = match (body.get("text"), body.get("b64")) {
        (Some(Value::String(t)), _) if !t.trim().is_empty() => di::parse_dxf(t, &opts),
        (_, Some(Value::String(b))) if !b.is_empty() => match b64decode_py(b) {
            Ok(data) => di::parse_dxf_bytes(&data, &opts),
            Err(m) => return unreadable(m),
        },
        _ => return (400, json!({"error": format!("{route} needs the DXF file's text (text) - nothing was sent"), "kind": "job"})),
    };
    let mut res = match parsed {
        Ok(r) => r,
        Err(DxfFail::Dxf(m)) => di::refused(m),
        Err(DxfFail::Request(m)) => return unreadable(m),
        Err(DxfFail::Server(m)) => return (500, json!({"error": m})),
    };
    res.insert("flatten_tol".into(), opts.flatten_tol);
    res.insert("join_tol".into(), opts.join_tol);
    (200, Value::Object(res))
}

/// `POST /api/mesh` (one item, the same body as `/api/blank`): the item checked by the
/// front door, then its 3D mesh (`mesh3d::mesh_for_item`).
pub fn mesh(payload: &Value, std: &Standards) -> (u16, Value) {
    let item = match item_body(payload, "/api/mesh") {
        Ok(it) => it,
        Err(e) => return (400, e),
    };
    let checked = match almostcam_engine::job::validate_item(&item, std) {
        Ok(it) => it,
        Err(e) => return (400, refusal(&e)),
    };
    match almostcam_engine::mesh3d::mesh_answer(&checked, std) {
        Ok(v) => (200, v),
        Err(e) => (500, json!({"error": e})),
    }
}

#[cfg(test)]
mod shop_list_tests {
    use super::*;

    #[test]
    fn max_is_read_as_the_classic_reads_it() {
        assert!(matches!(whole_max(Some(&json!("3.7"))), Ok(3)));
        assert!(matches!(whole_max(Some(&json!(-2))), Ok(0)));
        assert!(matches!(whole_max(Some(&json!("x"))), Err(MaxErr::Bad)));
        assert!(matches!(whole_max(Some(&json!("inf"))), Err(MaxErr::Infinite)));
    }
}
