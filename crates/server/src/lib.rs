//! AlmostCAM's local page server, the Rust replacement of the classic program's Python
//! server: on 127.0.0.1 only, it serves the classic page's files from the program folder
//! as they are and answers every endpoint the page calls on the ported engine
//! ([`api::Server`]). The hub starts it, waits for `GET /api/options` to answer, shows
//! the page and stops the process when its tab closes.

pub mod api;
pub mod http;
pub mod places;

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The server's log: `<data>/logs/almostcam.log`, one line per request (method, path
/// without its query, status, milliseconds - never item data), one per refusal, one
/// per server error; 1 MB a file, five kept (`.1` ... `.5`). Writing it never fails a
/// request.
pub struct Log {
    file: Mutex<Option<PathBuf>>,
}

/// Bytes a log file grows to before it is rolled.
pub const LOG_BYTES: u64 = 1_000_000;
pub const LOG_BACKUPS: usize = 5;

impl Log {
    /// A log in `dir` (none: nothing is written).
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { file: Mutex::new(dir.map(|d| d.join(almostcam_labels::diagnostics::LOG_FILE))) }
    }

    fn write(&self, level: &str, msg: &str) {
        let Ok(guard) = self.file.lock() else { return };
        let Some(path) = guard.as_ref() else { return };
        if std::fs::metadata(path).is_ok_and(|m| m.len() >= LOG_BYTES) {
            let name = |k: usize| PathBuf::from(format!("{}.{k}", path.display()));
            let _ = std::fs::remove_file(name(LOG_BACKUPS));
            for k in (1..LOG_BACKUPS).rev() {
                let _ = std::fs::rename(name(k), name(k + 1));
            }
            let _ = std::fs::rename(path, name(1));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{} {level} {msg}", almostcam_labels::local_time::log_stamp());
        }
    }

    pub fn info(&self, msg: &str) {
        self.write("INFO", msg);
    }

    pub fn warning(&self, msg: &str) {
        self.write("WARNING", msg);
    }

    pub fn error(&self, msg: &str) {
        self.write("ERROR", msg);
    }

    /// One request: method, path (no query string), status, milliseconds.
    pub fn request(&self, method: &str, target: &str, status: u16, ms: f64) {
        let path = target.split('?').next().unwrap_or("");
        self.info(&format!("{} {path} {status} {}ms", method.to_ascii_uppercase(), ms.round() as i64));
    }
}

/// How `serve` runs.
#[derive(Clone, Debug)]
pub struct ServeOptions {
    pub port: u16,
    /// The program folder (`ui/`, `ductlib/`).
    pub root: PathBuf,
    /// The data folder a host names (none: the program folder).
    pub data: Option<PathBuf>,
    /// The out folder (none: `<data>/out`).
    pub out: Option<PathBuf>,
    /// The shop profile's name (none: the one the program folder names, else the only
    /// one there).
    pub profile: Option<String>,
    pub open_browser: bool,
}

/// The line the server prints when it is answering (the hub's log keeps it).
pub fn ready_line(port: u16) -> String {
    format!("AlmostCAM {} running at http://127.0.0.1:{port}   (Ctrl+C to stop)", api::VERSION)
}

/// The server for a set of places, the saved jobs' words taken from them.
pub fn server_for(places: places::Places) -> api::Server {
    // the saved jobs carry the words of the place they are kept in
    almostcam_labels::stores::set_job_words(places.learn_job_words());
    let log = Log::new(Some(places.logs_dir()));
    api::Server { places, log, desktop: true }
}

/// Bind 127.0.0.1:`port` and answer until the process is stopped. Prints the ready
/// line once the port is taken; a port in use is an error (nothing printed as ready).
pub fn serve(opts: &ServeOptions) -> Result<(), String> {
    let data = opts.data.clone().or_else(places::data_env);
    let out = opts.out.clone().or_else(places::out_env);
    let places = places::Places::new(&opts.root, data.as_deref(), out.as_deref(), opts.profile.as_deref());
    let listener = TcpListener::bind(("127.0.0.1", opts.port)).map_err(|e| format!("AlmostCAM could not take port {} on 127.0.0.1 - {e}", opts.port))?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(opts.port);
    let server = Arc::new(server_for(places));
    let info = server.places.profile_info();
    server.log.info(&format!("start AlmostCAM {} profile={} port={port}", api::VERSION, info["name"].as_str().unwrap_or("?")));
    println!("{}", ready_line(port));
    println!("standards: {} ({})", info["name"].as_str().unwrap_or(""), server.places.standards_path().display());
    let _ = std::io::stdout().flush();
    if opts.open_browser {
        let url = format!("http://127.0.0.1:{port}");
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            open_browser(&url);
        });
    }
    answer(&listener, &server);
    Ok(())
}

/// Answer every connection the listener takes, each on its own thread, until the process
/// is stopped.
pub fn answer(listener: &TcpListener, server: &Arc<api::Server>) {
    let name = format!("AlmostCAM/{}", api::VERSION);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let server = Arc::clone(server);
        let name = name.clone();
        std::thread::spawn(move || http::serve_connection(stream, &name, &|r| server.handle(r)));
    }
}

/// Open the page in the desktop's web browser (failures are ignored: the address is
/// printed).
fn open_browser(url: &str) {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let _ = c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}
