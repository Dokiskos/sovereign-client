use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UbisoftEntry {
    pub id: String,
    pub dir: PathBuf,
}

/// Reads `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>\InstallDir`.
pub fn ubisoft_entries_from_registry() -> Vec<UbisoftEntry> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs") else {
        return vec![];
    };
    root.enum_keys()
        .flatten()
        .filter_map(|id| {
            let dir = root.open_subkey(&id).ok()?.get_value::<String, _>("InstallDir").ok()?;
            Some(UbisoftEntry { id, dir: dir.into() })
        })
        .collect()
}

pub struct UbisoftScanner {
    pub entries: Vec<UbisoftEntry>,
}

impl Scanner for UbisoftScanner {
    fn source(&self) -> Source {
        Source::Ubisoft
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        Ok(self
            .entries
            .iter()
            .filter(|e| e.dir.is_dir())
            .filter_map(|e| {
                // file_name() handles a trailing slash; a drive root has none, so it is skipped.
                let name = e.dir.file_name()?.to_string_lossy().into_owned();
                Some(Game {
                    id: GameId::new(Source::Ubisoft, &e.id),
                    name,
                    source: Source::Ubisoft,
                    install_dir: e.dir.clone(),
                    launch: LaunchTarget::Uri { uri: format!("uplay://launch/{}/0", e.id) },
                    art: Art::default(),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_entry() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Far Cry 6");
        std::fs::create_dir(&dir).unwrap();
        let games = UbisoftScanner { entries: vec![UbisoftEntry { id: "5266".into(), dir }] }.scan().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.0, "ubisoft:5266");
        assert_eq!(games[0].name, "Far Cry 6");
        assert_eq!(games[0].launch, LaunchTarget::Uri { uri: "uplay://launch/5266/0".into() });
    }

    #[test]
    fn missing_dir_skipped_and_empty() {
        let d = tempfile::tempdir().unwrap();
        let e = UbisoftEntry { id: "1".into(), dir: d.path().join("gone") };
        assert!(UbisoftScanner { entries: vec![e] }.scan().unwrap().is_empty());
        assert!(UbisoftScanner { entries: vec![] }.scan().unwrap().is_empty());
    }
}
