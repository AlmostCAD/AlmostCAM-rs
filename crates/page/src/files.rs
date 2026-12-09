//! The Job Files tab's pieces that are not drawing: the file words, sizes and times the
//! classic page's table prints, the folder read, the report rows, showing a folder in the
//! desktop's file manager and copying a file to the Downloads folder.

use std::path::{Path, PathBuf};

/// One report row of the REPORTS section: the kind the engine knows it by, its title and
/// what it holds (the classic page's `JDPAPER.REPORTS`).
pub struct ReportRow {
    pub kind: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
}

/// The shop ticket and the cut list, which have their own rows.
pub const TICKET: ReportRow = ReportRow {
    kind: "shop_ticket",
    title: "SHOP TICKET",
    desc: "One page for the shop floor: every item with its size, gauge, connectors, seam and pieces, then the sheets and coil per gauge, the slip & drive cleat feet and the TDC / TDF corners to pull. Items the engine cannot cut are listed as NOT CUT.",
};
pub const CUT_LIST: ReportRow = ReportRow {
    kind: "cut_list",
    title: "CUT LIST",
    desc: "Every sheet in cut order: its program, gauge, feed and coil, and the pieces on it with their blank sizes and a box to tick as they come off the table.",
};

/// The report pack's rows, then the whole pack.
pub const PACK: [ReportRow; 9] = [
    ReportRow {
        kind: "sheet_cut_list",
        title: "SHEET CUT LIST",
        desc: "Every sheet in cut order with its pieces, and each piece's drawing and change order.",
    },
    ReportRow {
        kind: "fitting_count",
        title: "FITTING COUNT",
        desc: "How many of each fitting, size, gauge and connectors, with the items each line came from.",
    },
    ReportRow {
        kind: "fitting_weight",
        title: "FITTING WEIGHT",
        desc: "Each item's weight - each and in all - from its pieces' net area, with totals by system and floor.",
    },
    ReportRow {
        kind: "metal_by_gauge",
        title: "METAL BY GAUGE",
        desc: "Per material and gauge: the coil pulled off, the metal in the pieces, what ships, and the scrap.",
    },
    ReportRow {
        kind: "reinforcing",
        title: "REINFORCING",
        desc: "Angle and tie rods per item, from the spec or the item's own reinforcing.",
    },
    ReportRow {
        kind: "vanes",
        title: "TURNING VANES",
        desc: "Vanes per elbow: how many, the radius of each, blade and rail lengths.",
    },
    ReportRow {
        kind: "bought_out",
        title: "BOUGHT OUT",
        desc: "What is bought, not cut: items marked bought out, vane sets on rails, TDC / TDF corners.",
    },
    ReportRow {
        kind: "change_order",
        title: "CHANGE ORDERS",
        desc: "Every item with a change order, grouped by change order, with pieces, weight and what is not cut.",
    },
    ReportRow {
        kind: "pack",
        title: "THE WHOLE PACK",
        desc: "All eight lists in one PDF (and one CSV).",
    },
];

/// A report's title by kind ("SHOP TICKET", "CUT LIST", a pack row's, else the kind).
pub fn report_name(kind: &str) -> String {
    [&TICKET, &CUT_LIST]
        .into_iter()
        .chain(PACK.iter())
        .find(|r| r.kind == kind)
        .map_or_else(|| kind.to_uppercase(), |r| r.title.to_string())
}

/// The button text: "SHOP TICKET (PDF)", and "PACK (CSV)" for the whole pack.
pub fn report_label(kind: &str, fmt: &str) -> String {
    let name = if kind == "pack" {
        "PACK".to_string()
    } else {
        report_name(kind)
    };
    format!("{name} ({})", fmt.to_uppercase())
}

/// The sentence a written report says: "SHOP TICKET written - x.pdf (2 pages)".
pub fn written_line(kind: &str, file: &str, pages: Option<usize>) -> String {
    let tail = match pages {
        Some(1) => " (1 page)".to_string(),
        Some(n) if n > 0 => format!(" ({n} pages)"),
        _ => String::new(),
    };
    format!("{} written - {file}{tail}", report_name(kind))
}

/// The file type words of the Job Files table (the classic page's `fileType`).
pub fn file_type(name: &str) -> String {
    let n = name.to_lowercase();
    let rc = recut_part(&n);
    let ends = |s: &str| n.ends_with(s);
    if let Some(rest) = rc {
        if ends(".cnc") {
            return "Recut program".into();
        }
        if ends(".dxf") {
            return "Recut DXF".into();
        }
        if rest.ends_with("labels.pdf") {
            return "Recut labels - print sheet".into();
        }
        if rest.ends_with("labels.zpl") {
            return "Recut labels - thermal (ZPL)".into();
        }
        return "Recut file".into();
    }
    if reprint(&n, ".pdf") {
        return "Label reprint - print sheet".into();
    }
    if reprint(&n, ".zpl") {
        return "Label reprint - thermal (ZPL)".into();
    }
    let fixed: [(&str, &str); 17] = [
        ("-coil.csv", "Coil line list - CSV"),
        ("-coil.txt", "Coil line job"),
        ("-coil-labels.pdf", "Coil line sheet labels - print sheet"),
        ("-coil-labels.zpl", "Coil line sheet labels - thermal (ZPL)"),
        (".cnc", "Vulcan G-code"),
        (".nc", "Machine program"),
        (".tap", "Machine program"),
        (".gcode", "Machine program"),
        (".ngc", "Machine program"),
        (".mpf", "Machine program"),
        (".dxf", "DXF - nest"),
        ("labels.pdf", "Piece labels - print sheet"),
        (".zpl", "Piece labels - thermal (ZPL)"),
        ("-shop-ticket.pdf", "Shop ticket - PDF"),
        ("-shop-ticket.csv", "Shop ticket - CSV"),
        ("-cut-list.pdf", "Cut list - PDF"),
        ("-cut-list.csv", "Cut list - CSV"),
    ];
    for (suffix, words) in fixed {
        if ends(suffix) {
            return words.into();
        }
    }
    if n.ends_with("-skipped.txt") {
        return "Items not cut".into();
    }
    if ends("-job.json") {
        return "Job snapshot".into();
    }
    if ends(".zip") {
        return "Archive".into();
    }
    if ends("report.txt") {
        return "Job report".into();
    }
    // the report pack's lists: "<job>-fitting-count.pdf"
    if let Some(words) = pack_list(&n) {
        return words;
    }
    "File".into()
}

/// `-RC<n>-` in a name: what follows it, for a recut file.
fn recut_part(n: &str) -> Option<&str> {
    let mut at = 0;
    while let Some(i) = n[at..].find("-rc") {
        let s = at + i + 3;
        let digits = n[s..].chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && n[s + digits..].starts_with('-') {
            return Some(&n[s + digits + 1..]);
        }
        at = s;
    }
    None
}

/// `-labels-RP<n>.<ext>`.
fn reprint(n: &str, ext: &str) -> bool {
    let Some(stem) = n.strip_suffix(ext) else {
        return false;
    };
    let Some(i) = stem.rfind("-labels-rp") else {
        return false;
    };
    let digits = &stem[i + "-labels-rp".len()..];
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

/// `<job>-<words>.pdf|csv`: "Fitting count - PDF".
fn pack_list(n: &str) -> Option<String> {
    let (stem, ext) = n.rsplit_once('.')?;
    if ext != "pdf" && ext != "csv" {
        return None;
    }
    let (job, words) = stem.split_once('-')?;
    let ok = !job.is_empty()
        && words.starts_with(|c: char| c.is_ascii_lowercase())
        && words.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    if !ok {
        return None;
    }
    let w = words.replace('-', " ");
    let mut cs = w.chars();
    let first: String = cs.next()?.to_uppercase().collect();
    Some(format!("{first}{} - {}", cs.as_str(), ext.to_uppercase()))
}

/// A size as the table prints it: "812 B", "12 KB", "1.4 MB".
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{} KB", ((n as f64) / 1024.0).round().max(1.0))
    } else {
        format!("{:.1} MB", n as f64 / 1024.0 / 1024.0)
    }
}

/// The time of day "1:29 PM" at a moment (seconds since 1970), local.
pub fn time_of(secs: i64) -> String {
    almostcam_labels::local_time::clock_at(secs, almostcam_labels::local_time::offset_at(secs))
}

/// "10/09/2026 1:29 PM".
pub fn when(secs: i64) -> String {
    let off = almostcam_labels::local_time::offset_at(secs);
    format!(
        "{} {}",
        almostcam_labels::local_time::day_at(secs, off),
        almostcam_labels::local_time::clock_at(secs, off)
    )
}

/// A file of the job's folder.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRow {
    pub name: String,
    pub size: u64,
    /// Seconds since 1970 (0 when the system gives none).
    pub mtime: i64,
}

/// The files of a job's folder, newest first and then by name (the engine's own order);
/// folders and names that start with a dot are left out.
pub fn list(dir: &Path) -> Vec<FileRow> {
    let mut rows: Vec<FileRow> = std::fs::read_dir(dir)
        .map(|r| {
            r.filter_map(Result::ok)
                .filter(|e| e.path().is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let m = e.metadata().ok()?;
                    let mtime = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs_f64().round_ties_even() as i64);
                    Some(FileRow {
                        name,
                        size: m.len(),
                        mtime,
                    })
                })
                .filter(|f| !f.name.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| (-a.mtime, &a.name).cmp(&(-b.mtime, &b.name)));
    rows
}

/// What shows a folder: the program and its arguments for a system (`windows`, `macos`,
/// anything else is a desktop with `xdg-open`).
pub fn opener(os: &str, path: &Path) -> (&'static str, Vec<PathBuf>) {
    let program = match os {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    };
    (program, vec![path.to_path_buf()])
}

/// Whether this PC can show a folder: always on Windows and macOS, elsewhere with a
/// display and `xdg-open`.
pub fn can_open_folder() -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        return true;
    }
    let display = ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|v| std::env::var(v).is_ok_and(|s| !s.is_empty()));
    display && which("xdg-open")
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Show a folder (or the folder of a file) in the desktop's file manager. The error says
/// where the folder is, as the classic page's does.
pub fn open_folder(path: &Path) -> Result<(), String> {
    let dir = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    if !dir.is_dir() {
        return Err("that folder does not exist (yet)".into());
    }
    let shown = dir.display();
    if !can_open_folder() {
        return Err(format!(
            "this program cannot open a folder on this PC - the folder is {shown}"
        ));
    }
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let (prog, args) = opener(os, dir);
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("the folder could not be opened ({e}) - it is {shown}"))
}

/// Open a file with the program this PC has for it (the label preview's PDF).
pub fn open_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("that file does not exist".into());
    }
    let shown = path.display();
    if !can_open_folder() {
        return Err(format!("this program cannot open a file on this PC - the file is {shown}"));
    }
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let (prog, args) = opener(os, path);
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("the file could not be opened ({e}) - it is {shown}"))
}

/// The Downloads folder of this user, when there is one.
pub fn downloads_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    let d = home.join("Downloads");
    d.is_dir().then_some(d)
}

/// DOWNLOAD: a copy of a job file in a folder (the Downloads folder), under a name that
/// does not replace a file already there. Returns where the copy is.
pub fn download(from: &Path, to_dir: &Path) -> Result<PathBuf, String> {
    let name = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "no such file".to_string())?;
    if !from.is_file() {
        return Err("no such file".into());
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.clone(), String::new()),
    };
    let mut to = to_dir.join(&name);
    let mut n = 1;
    while to.exists() {
        n += 1;
        to = to_dir.join(format!("{stem} ({n}){ext}"));
    }
    std::fs::copy(from, &to).map_err(|e| format!("the file could not be copied: {e}"))?;
    Ok(to)
}

/// The DXF LAYERS line of the REPORTS section: the layer names the programs' DXFs are
/// written with and which set they are.
pub fn dxf_layer_text(std: &almostcam_engine::Standards) -> String {
    let l = almostcam_labels::page::dxf_layers(std);
    let names: Vec<&str> = l["names"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let tail = if l["convention"] == "cad" {
        " \u{2014} the shop's layer set (Shop Standards dxf.layers)"
    } else {
        " \u{2014} the classic layer set: this standards file has no dxf.layers block"
    };
    format!("{}{tail}", names.join(" \u{b7} "))
}

/// What the Job Files tab remembers: the folder read (None = read it again) and the last
/// report written for each kind and format.
#[derive(Default)]
pub struct FilesState {
    pub rows: Option<Vec<FileRow>>,
    /// "kind.format" to the report last written.
    pub last: std::collections::BTreeMap<String, Last>,
}

/// A report written: its file, pages and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Last {
    pub file: String,
    pub pages: Option<usize>,
    pub mtime: i64,
}

impl Last {
    /// "x-shop-ticket.pdf - 2 pages - 1:29 PM" (the classic page's line).
    pub fn line(&self) -> String {
        let pages = match self.pages {
            Some(1) => " \u{b7} 1 page".to_string(),
            Some(n) if n > 0 => format!(" \u{b7} {n} pages"),
            _ => String::new(),
        };
        format!("{}{pages} \u{b7} {}", self.file, time_of(self.mtime))
    }
}

/// How many copies COPIES asks for: a whole number from 1 to 99, else 1 (the classic's
/// `copiesOf`: `parseInt`, then `n >= 1 ? min(n, 99) : 1`).
pub fn copies_of(text: &str) -> usize {
    let t = text.trim_start();
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match digits.parse::<f64>() {
        Ok(n) if !neg && n >= 1.0 => n.min(99.0) as usize,
        _ => 1,
    }
}
