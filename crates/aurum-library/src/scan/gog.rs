use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GogEntry {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub exe: PathBuf,
}

/// Reads `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\*`; entries missing a value are skipped.
pub fn gog_entries_from_registry() -> Vec<GogEntry> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let Ok(games) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games") else {
        return vec![];
    };
    games
        .enum_keys()
        .flatten()
        .filter_map(|id| {
            let k = games.open_subkey(&id).ok()?;
            Some(GogEntry {
                name: k.get_value("gameName").ok()?,
                path: PathBuf::from(k.get_value::<String, _>("path").ok()?),
                exe: PathBuf::from(k.get_value::<String, _>("exe").ok()?),
                id,
            })
        })
        .collect()
}

pub struct GogScanner {
    pub entries: Vec<GogEntry>,
}

impl Scanner for GogScanner {
    fn source(&self) -> Source {
        Source::Gog
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        Ok(self
            .entries
            .iter()
            .filter(|e| e.exe.is_file())
            .map(|e| Game {
                id: GameId::new(Source::Gog, &e.id),
                name: e.name.clone(),
                source: Source::Gog,
                install_dir: e.path.clone(),
                launch: LaunchTarget::Exe { path: e.exe.clone(), args: vec![] },
                art: Art::default(),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(dir: &std::path::Path) -> GogEntry {
        GogEntry {
            id: "1207658924".into(),
            name: "Witcher".into(),
            path: dir.to_path_buf(),
            exe: dir.join("witcher.exe"),
        }
    }

    #[test]
    fn gog_maps_entry() {
        let d = tempfile::tempdir().unwrap();
        let e = entry(d.path());
        std::fs::write(&e.exe, "").unwrap();
        let games = GogScanner { entries: vec![e.clone()] }.scan().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.0, "gog:1207658924");
        assert_eq!(games[0].name, "Witcher");
        assert_eq!(games[0].install_dir, e.path);
        assert_eq!(games[0].launch, LaunchTarget::Exe { path: e.exe, args: vec![] });
    }

    #[test]
    fn gog_skips_missing_exe() {
        let d = tempfile::tempdir().unwrap();
        assert!(GogScanner { entries: vec![entry(d.path())] }.scan().unwrap().is_empty());
    }
}
