//! Where a golden test reads its golden file.
//!
//! The goldens were dumped from the Python engine on Linux. Windows' C maths library
//! differs from glibc in the last bit for some arguments, and the curve sampling and the
//! nest decide on that bit, so a few families are dumped again with the Python on a
//! Windows PC (`tools/golden/dump-windows.ps1`) into a `windows` folder beside the
//! golden. On Windows a test reads `<dir>/windows/<name>.json` when it is there, else
//! `<dir>/<name>.json`; everywhere else it reads `<dir>/<name>.json`.

use std::path::{Path, PathBuf};

/// The folder of a platform's own goldens, beside the shared ones: `windows` on Windows,
/// none elsewhere.
pub const PLATFORM_DIR: Option<&str> = if cfg!(windows) { Some("windows") } else { None };

/// The golden file to read for `file` (a shared golden's path): the platform's own copy
/// when it has one, else `file` itself.
pub fn path(file: impl AsRef<Path>) -> PathBuf {
    path_for(file.as_ref(), PLATFORM_DIR)
}

/// [`path`] for a named platform folder (`None`: the shared golden).
pub fn path_for(file: &Path, platform: Option<&str>) -> PathBuf {
    if let (Some(dir), Some(parent), Some(name)) = (platform, file.parent(), file.file_name()) {
        let own = parent.join(dir).join(name);
        if own.is_file() {
            return own;
        }
    }
    file.to_path_buf()
}

/// The text of the golden file for `file` (see [`path`]).
pub fn read(file: impl AsRef<Path>) -> String {
    let p = path(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("golden {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_platform_golden_is_read_only_when_it_is_there() {
        let dir = std::env::temp_dir().join(format!("almostcam-golden-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("windows")).unwrap();
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        std::fs::write(&a, "{}").unwrap();
        std::fs::write(&b, "{}").unwrap();
        std::fs::write(dir.join("windows").join("b.json"), "{}").unwrap();
        assert_eq!(path_for(&a, Some("windows")), a);
        assert_eq!(path_for(&b, Some("windows")), dir.join("windows").join("b.json"));
        assert_eq!(path_for(&b, None), b);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
