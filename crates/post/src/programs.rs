//! A job's programs: one file per sheet, each from its own stock's post, named the one
//! way the programs, reports and labels share - `<job>-001.cnc`, `<job>-002.cnc` ... and,
//! in a job cut from more than one stock, the gauge (and the material when the job mixes
//! materials) on the end: `<job>-003-20GA.cnc`, `<job>-004-18GA-SS.cnc`.
//!
//! The post is the job's `post` (else `cam.post`, else the table): `table` writes the
//! table's G-code, `dxf` a DXF R12 per sheet (geometry only, the separation cut on the
//! outer layer). Every sheet is cut after the duplicate-cut cleanup; the cleanup's notes
//! come back once each.

use crate::machine::MachinePost;
use crate::{Sheet, TablePost};
use almostcam_engine::job::{Job, fmt_g};
use almostcam_engine::pipeline::{gauge_word, py_str};
use almostcam_engine::run::JobRun;
use almostcam_engine::standards::{Standards, as_f64};
use serde_json::Value;

/// A sheet's post: the table's G-code, a DXF per sheet, or the job's machine file.
#[derive(Clone, Debug)]
pub enum Post {
    Table(TablePost),
    Dxf(TablePost),
    Machine(Box<MachinePost>),
}

impl Post {
    pub fn ext(&self) -> String {
        match self {
            Post::Table(_) => ".cnc".into(),
            Post::Dxf(_) => ".dxf".into(),
            Post::Machine(m) => m.file_ext.clone(),
        }
    }

    /// The feed the sheet's program runs at.
    pub fn feed(&self) -> f64 {
        match self {
            Post::Table(p) | Post::Dxf(p) => p.feed,
            Post::Machine(m) => m.feed(),
        }
    }

    /// Production numbering: `<job>-001<ext>`, `<job>-002<ext>` ...
    pub fn filename(&self, job: &str, index: usize) -> String {
        format!("{job}-{:03}{}", index + 1, self.ext())
    }

    /// The sheet's program (after the cleanup) and the cleanup's notes.
    pub fn sheet_program(&self, sheet: &Sheet) -> Result<(String, Vec<String>), String> {
        match self {
            Post::Table(p) => p.sheet_program_noted(sheet),
            Post::Dxf(p) => {
                let (clean, notes) = sheet.cleaned(&p.std, p.dec);
                let w = almostcam_dxf::sheet_dxf(&clean.pieces, clean.separation_x, clean.coil_height, &p.std, p.coil, (&p.outer_dir, &p.hole_dir), true);
                Ok((w.dumps(), notes))
            }
            Post::Machine(m) => m.sheet_program(sheet),
        }
    }
}

/// Python's `os.path.splitext`: (root, extension) of a file name.
pub fn splitext(name: &str) -> (&str, &str) {
    let base_at = name.rfind(['/', '\\']).map(|i| i + 1).unwrap_or(0);
    let base = &name[base_at..];
    let lead = base.len() - base.trim_start_matches('.').len();
    match base[lead..].rfind('.') {
        Some(i) => name.split_at(base_at + lead + i),
        None => (name, ""),
    }
}

/// The feed the job names (`feed`), checked: `None` when it names none.
fn job_feed(job: &Job) -> Result<Option<f64>, String> {
    let bad = |v: &str| format!("the job's feed: {v} is not a feed rate - type the inches a minute the table cuts at, like 180");
    match job.doc.get("feed") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(_)) => Err(bad("None")),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(Some).map_err(|_| bad(&format!("'{s}'"))),
        Some(v) => as_f64(v).map(Some).ok_or_else(|| bad(&v.to_string())),
    }
}

/// The post a job's sheets of (material, gauge) are cut with.
pub fn post_for(job: &Job, std: &Standards, gauge: &str, material: &str) -> Result<Post, String> {
    if let Some(m) = almostcam_engine::machines::machine_of(std) {
        return Ok(Post::Machine(Box::new(MachinePost::new(std, m, job_feed(job)?, Some(gauge), Some(material))?)));
    }
    let pid = [job.doc.get("post"), std.cam().get("post")]
        .into_iter()
        .flatten()
        .find(|v| almostcam_engine::standards::truthy(Some(v)))
        .map(py_str)
        .unwrap_or_else(|| "table".into());
    let p = TablePost::new(std, job_feed(job)?, Some(gauge), Some(material))?;
    match pid.as_str() {
        "table" => Ok(Post::Table(p)),
        "dxf" => Ok(Post::Dxf(p)),
        other => Err(format!("unknown post '{other}'; available: dxf, table")),
    }
}

/// The job number as a file-name stem that stays inside the job's folder: the characters
/// a file name may not hold (`\ / : * ? " < > |`, control characters) become "_", a run
/// of dots "_", leading and trailing dots and spaces go, a device name (CON, NUL, COM1
/// ...) gets a "_" in front, and nothing left is "0000".
pub fn safe_file_stem(job_no: &str) -> String {
    let s: String = job_no.trim().chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    let mut t = String::new();
    let mut dots = 0;
    for c in s.chars().chain(std::iter::once('\0')) {
        if c == '.' {
            dots += 1;
            continue;
        }
        match dots {
            0 => {}
            1 => t.push('.'),
            _ => t.push('_'),
        }
        dots = 0;
        if c != '\0' {
            t.push(c);
        }
    }
    let t = t.trim_matches(|c| c == ' ' || c == '.').to_string();
    if t.is_empty() {
        return "0000".into();
    }
    let head = t.split('.').next().unwrap_or("").to_uppercase();
    let reserved = matches!(head.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (head.len() == 4 && (head.starts_with("COM") || head.starts_with("LPT")) && matches!(head.as_bytes()[3], b'1'..=b'9'));
    if reserved { format!("_{t}") } else { t }
}

/// A material as a ticket column says it (GALV, SS, BLK IRON ...).
pub fn mat_short(m: &str) -> String {
    let src = if m.is_empty() { "galvanized" } else { m };
    match src.trim().to_lowercase().replace(' ', "_").as_str() {
        "galvanized" => "GALV".into(),
        "stainless" => "SS".into(),
        "black_iron" => "BLK IRON".into(),
        "aluminum" => "ALUM".into(),
        "steel_uncoated" => "STEEL".into(),
        _ => m.to_uppercase(),
    }
}

/// Per sheet, the stock words a mixed job's file names carry ("" for a job of one
/// stock).
pub fn stock_tags(stocks: &[Option<(String, String)>]) -> Vec<String> {
    let mut distinct: Vec<&(String, String)> = Vec::new();
    for k in stocks.iter().flatten() {
        if !distinct.contains(&k) {
            distinct.push(k);
        }
    }
    if distinct.len() < 2 {
        return vec![String::new(); stocks.len()];
    }
    let mut mats: Vec<&str> = distinct.iter().map(|k| k.0.as_str()).collect();
    mats.dedup();
    mats.sort();
    mats.dedup();
    stocks
        .iter()
        .map(|k| {
            let Some((m, g)) = k else { return String::new() };
            let g: String = gauge_word(g).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
            let mut tag = format!("{}GA", if g.is_empty() { "X".into() } else { g });
            if mats.len() > 1 {
                tag += "-";
                tag.extend(mat_short(m).chars().filter(char::is_ascii_alphanumeric));
            }
            tag
        })
        .collect()
}

/// The job number every file is named from (`job`, "0000" when it has none).
pub fn job_stem(job: &Job) -> String {
    safe_file_stem(&job.doc.get("job").map(|v| if v.is_null() { String::new() } else { py_str(v) }).unwrap_or_else(|| "0000".into()))
}

/// One file to write: (file name, text).
pub type Program = (String, String);
/// The programs, the posts' notes and each sheet's own post.
pub type ProgramsPosts = (Vec<Program>, Vec<String>, Vec<Post>);

/// The job's programs: [(file name, program text)] one per sheet in sheet order, and
/// the notes the posts made (the cleanup's), each once.
pub fn job_programs(job: &Job, std: &Standards, run: &JobRun) -> Result<(Vec<Program>, Vec<String>), String> {
    job_programs_posts(job, std, run).map(|(p, n, _)| (p, n))
}

/// `job_programs` with each sheet's own post (its feed, whether it shears the sheet),
/// in sheet order.
pub fn job_programs_posts(job: &Job, std: &Standards, run: &JobRun) -> Result<ProgramsPosts, String> {
    job_programs_named(job, std, run, None)
}

/// `job_programs_posts` with the file names started from `base` in place of the job
/// number (a recut's `<job>-RC<n>`; the program text never carries a name).
pub fn job_programs_named(job: &Job, std: &Standards, run: &JobRun, base: Option<&str>) -> Result<ProgramsPosts, String> {
    let std = run.std_or(std);
    let fallback = (run.material.clone(), gauge_word(run.gauge.as_deref().unwrap_or("")));
    let mut keys: Vec<(String, String)> = Vec::new();
    let mut posts: Vec<(Post, Vec<String>)> = Vec::new();
    let mut which = Vec::new();
    for sh in &run.sheets {
        let key = sh.stock.clone().unwrap_or_else(|| fallback.clone());
        let at = match keys.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                posts.push((post_for(job, std, &key.1, &key.0)?, Vec::new()));
                keys.push(key);
                keys.len() - 1
            }
        };
        which.push(at);
    }
    let stem = match base {
        Some(b) => safe_file_stem(b),
        None => job_stem(job),
    };
    let tags = stock_tags(&run.sheets.iter().map(|s| s.stock.clone()).collect::<Vec<_>>());
    let mut progs = Vec::new();
    for (i, (sh, &at)) in run.sheets.iter().zip(&which).enumerate() {
        let (post, notes) = &mut posts[at];
        let mut name = post.filename(&stem, i);
        if !tags[i].is_empty() {
            let (root, ext) = splitext(&name);
            name = format!("{root}-{}{ext}", tags[i]);
        }
        let (text, more) = post.sheet_program(&Sheet::of(sh, i))?;
        for n in more {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        progs.push((name, text));
    }
    let mut out_notes: Vec<String> = Vec::new();
    for &at in &which {
        for n in &posts[at].1 {
            if !out_notes.contains(n) {
                out_notes.push(n.clone());
            }
        }
    }
    let sheet_posts = which.iter().map(|&at| posts[at].0.clone()).collect();
    Ok((progs, out_notes, sheet_posts))
}

/// Each sheet's DXF as the program files carry it beside the table's G-code (named like
/// its program, `.dxf`): the cleaned sheet, no separation cut. `None` for a job posted as
/// DXF, whose programs already are its DXFs.
pub fn job_sheet_dxfs(job: &Job, std: &Standards, run: &JobRun, programs: &[Program]) -> Result<Option<Vec<Program>>, String> {
    let std = run.std_or(std);
    let post = post_for(job, std, "", &run.material)?;
    if post.ext() == ".dxf" {
        return Ok(None);
    }
    let dec = std.cam().get("coordinate_decimals").and_then(as_f64).unwrap_or(3.0) as usize;
    let mut out = Vec::new();
    for (i, (sh, (pname, _))) in run.sheets.iter().zip(programs).enumerate() {
        let (clean, _) = Sheet::of(sh, i).cleaned(std, dec);
        let w = almostcam_dxf::sheet_dxf(&clean.pieces, clean.separation_x, clean.coil_height, std, run.coil_width, ("cw", "ccw"), false);
        out.push((format!("{}.dxf", splitext(pname).0), w.dumps()));
    }
    Ok(Some(out))
}

/// "F225" - a feed as the program writes it.
pub fn feed_word(f: f64) -> String {
    format!("F{}", fmt_g(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_number_becomes_a_safe_file_stem() {
        assert_eq!(safe_file_stem("A/B:7"), "A_B_7");
        assert_eq!(safe_file_stem(" ..x.. "), "_x_");
        assert_eq!(safe_file_stem("con"), "_con");
        assert_eq!(safe_file_stem("COM1.x"), "_COM1.x");
        assert_eq!(safe_file_stem(""), "0000");
        assert_eq!(safe_file_stem("12.5"), "12.5");
    }

    #[test]
    fn a_mixed_job_tags_its_sheets_by_stock() {
        let k = |m: &str, g: &str| Some((m.to_string(), g.to_string()));
        assert_eq!(stock_tags(&[k("galvanized", "22"), k("galvanized", "22")]), ["", ""]);
        assert_eq!(stock_tags(&[k("galvanized", "22"), k("galvanized", "20")]), ["22GA", "20GA"]);
        assert_eq!(stock_tags(&[k("galvanized", "22"), k("stainless", "18")]), ["22GA-GALV", "18GA-SS"]);
    }
}
