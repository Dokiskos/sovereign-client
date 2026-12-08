use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// One system change, recorded before it is made so it can be undone even after a crash.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    PowerPlan { previous: String },
    /// Windows' power mode slider (used where only the Balanced plan exists).
    PowerOverlay { previous: String },
    Layer { exe: PathBuf, previous: Option<String> },
    /// `start` (process creation time) guards against resuming a different process that reused the pid.
    Suspended { pid: u32, start: u64, name: String },
    /// An HKCU value (GPU preference, Game DVR); `previous` None = it did not exist.
    Reg { key: String, name: String, previous: Option<RegData> },
    /// The display was switched to its highest refresh rate for the session; undo = its saved mode.
    Display { device: String },
    /// Mouse thresholds and acceleration before "enhance pointer precision" was turned off.
    Mouse { previous: [i32; 3] },
    /// A power-plan setting (Wi-Fi power saving) before it was changed.
    PowerSetting { sub: String, setting: String, ac: u32, dc: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RegData {
    Sz(String),
    Dword(u32),
}

pub struct Journal {
    path: PathBuf,
}

impl Journal {
    pub fn new(path: impl Into<PathBuf>) -> Journal {
        Journal { path: path.into() }
    }

    /// Missing file -> empty. Unreadable or corrupt -> error (so `append` never overwrites it).
    pub fn load(&self) -> io::Result<Vec<Change>> {
        match std::fs::read(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(e),
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        }
    }

    pub fn append(&self, change: Change) -> io::Result<()> {
        let mut all = self.load()?;
        all.push(change);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::write_atomic(&self.path, &serde_json::to_vec_pretty(&all)?)
    }

    pub fn clear(&self) -> io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_appends_and_clears() {
        let dir = tempfile::tempdir().unwrap();
        let j = Journal::new(dir.path().join("sub").join("tune-journal.json"));
        assert!(j.load().unwrap().is_empty());
        j.append(Change::PowerPlan { previous: "a".into() }).unwrap();
        j.append(Change::Suspended { pid: 8, start: 1, name: "x.exe".into() }).unwrap();
        assert_eq!(j.load().unwrap().len(), 2);
        j.clear().unwrap();
        j.clear().unwrap();
        assert!(j.load().unwrap().is_empty());
        // Only the journal is left behind, no temp files.
        assert_eq!(std::fs::read_dir(dir.path().join("sub")).unwrap().count(), 0);
    }

    #[test]
    fn corrupt_journal_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tune-journal.json");
        std::fs::write(&path, "{ broken").unwrap();
        let j = Journal::new(&path);
        assert!(j.load().is_err());
        assert!(j.append(Change::PowerPlan { previous: "a".into() }).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
    }
}
