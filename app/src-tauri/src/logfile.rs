//! The app's own log: `%APPDATA%\Doki Launcher\logs\sovereign.log`, appended to (a second launch
//! that only hands over to the running one must not wipe it), moved to `.old.log` past 2 MB.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;

const MAX: u64 = 2 * 1024 * 1024;

pub fn dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Doki Launcher").join("logs"))
}

/// The log file to write to, or None when it cannot be opened (logging then goes nowhere).
pub fn open() -> Option<File> {
    let dir = dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("sovereign.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = std::fs::rename(&path, dir.join("sovereign.old.log"));
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}
