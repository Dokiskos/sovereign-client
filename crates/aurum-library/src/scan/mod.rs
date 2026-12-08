use crate::model::{Game, Source};

pub trait Scanner {
    fn source(&self) -> Source;
    fn scan(&self) -> Result<Vec<Game>, ScanError>;
}

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("parse: {0}")]
    Parse(String),
}

pub mod steam;
pub mod epic;
pub mod gog;
pub mod riot;
pub mod minecraft;
pub mod roblox;
pub mod ubisoft;
pub mod ea;
pub mod battlenet;
pub mod xbox;

/// One `...\CurrentVersion\Uninstall\*` entry (only the fields scanners need).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    pub display_name: String,
    pub publisher: String,
    pub install_location: std::path::PathBuf,
}

/// Reads the 32-bit Uninstall hive; entries missing a name or location are skipped.
pub fn uninstall_entries_from_registry() -> Vec<UninstallEntry> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall")
    else {
        return vec![];
    };
    root.enum_keys()
        .flatten()
        .filter_map(|k| {
            let k = root.open_subkey(k).ok()?;
            Some(UninstallEntry {
                display_name: k.get_value("DisplayName").ok()?,
                publisher: k.get_value("Publisher").unwrap_or_default(),
                install_location: k.get_value::<String, _>("InstallLocation").ok().filter(|s| !s.is_empty())?.into(),
            })
        })
        .collect()
}

/// Largest `.exe` directly under `dir`, skipping uninstallers, crash handlers and redistributables.
pub(crate) fn largest_exe(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.path().is_file() && n.ends_with(".exe") && !["unins", "crash", "setup", "redist"].iter().any(|b| n.contains(b))
        })
        .filter_map(|e| Some((e.metadata().ok()?.len(), e.path())))
        .max_by_key(|(len, _)| *len)
        .map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largest_exe_skips_excluded() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("game.exe"), "12").unwrap();
        std::fs::write(d.path().join("Big_Crash_Reporter.exe"), "123456").unwrap();
        std::fs::write(d.path().join("unins000.exe"), "1234567").unwrap();
        assert_eq!(largest_exe(d.path()), Some(d.path().join("game.exe")));
    }
}
