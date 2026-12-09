//! The native file chooser's seam. The page asks for a file (CHOOSE FILE...) and the desktop app,
//! which owns the window, shows the system's own dialog and hands the answer back. A page without
//! that (the typed path is the fallback: tests, automation, a build without a window handle)
//! keeps the FILE line and shows no CHOOSE FILE... button.

use std::path::PathBuf;

/// Which window asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickFor {
    /// LOAD DXF.
    Dxf,
    /// IMPORT JOB FILE.
    JobFile,
    /// IMPORT A TAKEOFF TABLE.
    Table,
}

/// One request for the system's file dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickReq {
    pub what: PickFor,
    pub title: String,
    /// File types to offer: the name the dialog lists and the extensions without the dot.
    pub filters: Vec<(String, Vec<String>)>,
}

impl PickReq {
    pub fn new(what: PickFor) -> Self {
        let (title, name, ext): (&str, &str, &[&str]) = match what {
            PickFor::Dxf => ("Choose a DXF drawing", "DXF drawings", &["dxf"]),
            PickFor::JobFile => ("Choose a job file", "Job files", &["json", "jductcam", "almostcam", "txt"]),
            PickFor::Table => ("Choose a takeoff table", "Tables", &["csv", "tsv", "txt", "json", "xlsx"]),
        };
        Self { what, title: title.into(), filters: vec![(name.into(), ext.iter().map(|e| (*e).into()).collect())] }
    }
}

/// How a dialog ended, as the page takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// A file was chosen.
    File(PathBuf),
    /// The dialog was closed without choosing: nothing changes.
    Cancelled,
    /// No dialog could be shown; the text says why and is shown in the window.
    Unavailable(String),
}
