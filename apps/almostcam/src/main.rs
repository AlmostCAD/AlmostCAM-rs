//! AlmostCAM's desktop window: the page in Rust (`almostcam-page`) over the engine, in a
//! native window.
//!
//! `almostcam-desktop [--root <program folder>] [--data <data folder>] [--out <out folder>]
//! [--profile <shop profile name>]` - the same folders as `almostcam serve`
//! (`almostcam_server::places`): the standards in use (the profile, else the neutral file),
//! the jobs written into `<out>/<job number>/`, the label templates of the data folder.

use almostcam_engine::Standards;
use almostcam_page::pick::{PickFor, Picked};
use almostcam_page::{Page, PageSetup};
use almostcam_server::places::Places;
use std::path::PathBuf;

const USAGE: &str = "almostcam-desktop [--root <program folder>] [--data <data folder>] [--out <out folder>] [--profile <shop profile name>]";

#[derive(Debug)]
struct Args {
    root: PathBuf,
    data: Option<PathBuf>,
    out: Option<PathBuf>,
    profile: Option<String>,
}

fn args(v: &[String]) -> Result<Args, String> {
    let mut a = Args { root: PathBuf::from("."), data: almostcam_server::places::data_env(), out: almostcam_server::places::out_env(), profile: None };
    let mut it = v.iter();
    while let Some(k) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| format!("{k} needs a value\nusage: {USAGE}"));
        match k.as_str() {
            "--root" => a.root = PathBuf::from(val()?),
            "--data" => a.data = Some(PathBuf::from(val()?)),
            "--out" => a.out = Some(PathBuf::from(val()?)),
            "--profile" => a.profile = Some(val()?),
            "-h" | "--help" => return Err(format!("usage: {USAGE}")),
            _ => return Err(format!("unknown option {k}\nusage: {USAGE}")),
        }
    }
    Ok(a)
}

/// The page's setup from the program's folders: the standards in use (the neutral ones
/// when the folder has none), the out folder and the label templates.
fn setup(a: &Args) -> PageSetup {
    let places = Places::new(&a.root, a.data.as_deref(), a.out.as_deref(), a.profile.as_deref());
    let standards = std::fs::read_to_string(places.standards_path()).ok().and_then(|t| Standards::from_json(&t).ok()).unwrap_or_else(Standards::neutral);
    PageSetup { standards, out_root: places.out_root.clone(), templates: Some(places.templates_path()), jobs_dir: places.jobs_dir() }
}

struct App {
    page: Page,
    /// The system's file dialogs (CHOOSE FILE...): asked at the end of a frame, answered on a later one.
    dialogs: Option<craft_dialogs::Dialogs<PickFor>>,
}

impl App {
    fn dialogs(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let d = self.dialogs.get_or_insert_with(|| {
            let c = ctx.clone();
            craft_dialogs::Dialogs::new(craft_dialogs::Wake::new(move || c.request_repaint()))
        });
        for r in self.page.take_picks() {
            let mut fd = craft_dialogs::FileDialog::open().title(r.title.clone());
            for (name, ext) in &r.filters {
                let e: Vec<&str> = ext.iter().map(String::as_str).collect();
                fd = fd.filter(name.clone(), &e);
            }
            d.ask(fd, r.what);
        }
        d.show_pending(Some(frame));
        for (what, answer) in d.take_answers() {
            let got = match answer {
                craft_dialogs::Answer::Paths(v) => v.into_iter().next().map_or(Picked::Cancelled, Picked::File),
                craft_dialogs::Answer::Unavailable(why) => Picked::Unavailable(format!("The file dialog could not be shown ({why}) - type where the file is instead.")),
                craft_dialogs::Answer::Cancelled | craft_dialogs::Answer::Message(_) => Picked::Cancelled,
            };
            self.page.picked(what, got);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.page.ui(ui);
        let ctx = ui.ctx().clone();
        self.dialogs(&ctx, frame);
    }
}

fn main() -> eframe::Result {
    let v: Vec<String> = std::env::args().skip(1).collect();
    let a = match args(&v) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let mut page = Page::new(setup(&a));
    // this window can show the system's file dialog
    page.native_pick = true;
    // which standards drive the numbers: the badge in the header
    let places = Places::new(&a.root, a.data.as_deref(), a.out.as_deref(), a.profile.as_deref());
    let info = places.profile_info();
    page.set_diag_paths(Some(places.logs_dir()), Some(places.standards_path()));
    // SAVE & LOCK on the Shop Standards tab writes the file the server would write
    page.set_standards_path(places.standards_path());
    // the panes keep their widths and folds between runs
    page.set_layout_file(places.jobs_dir().join("_ui_layout.json"));
    page.profile = Some(almostcam_page::shell::Profile {
        name: info["name"].as_str().unwrap_or("").to_string(),
        neutral: info["neutral"].as_bool().unwrap_or(true),
    });
    // the first run: the setup guide opens on the Shop Standards tab while it is pending
    page.set_first_run(places.app_dir.clone());
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("AlmostCAM").with_inner_size([1400.0, 900.0]), ..Default::default() };
    eframe::run_native("AlmostCAM", options, Box::new(|_cc| Ok(Box::new(App { page, dialogs: None }))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_follow_the_options() {
        let a = args(&["--root".into(), "/x".into(), "--out".into(), "/y".into()]).unwrap();
        assert_eq!(a.root, PathBuf::from("/x"));
        assert_eq!(a.out, Some(PathBuf::from("/y")));
        assert!(args(&["--bad".into()]).unwrap_err().starts_with("unknown option --bad"));
        assert!(args(&["--out".into()]).unwrap_err().starts_with("--out needs a value"));
        let s = setup(&args(&["--root".into(), "/nowhere".into(), "--out".into(), "/tmp/o".into()]).unwrap());
        // the out folder made absolute the way the server's places make it (a drive on Windows)
        assert_eq!(s.out_root, almostcam_server::places::absolute(std::path::Path::new("/tmp/o")));
    }
}
