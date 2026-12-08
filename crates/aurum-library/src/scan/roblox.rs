use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

pub struct RobloxScanner {
    pub localappdata: PathBuf,
}

impl Scanner for RobloxScanner {
    fn source(&self) -> Source {
        Source::Roblox
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        let bloxstrap = self.localappdata.join("Bloxstrap/Bloxstrap.exe");
        let launch = if bloxstrap.is_file() {
            LaunchTarget::Exe { path: bloxstrap, args: vec!["-player".into()] }
        } else {
            // Newest by exe mtime, not folder name: old version folders linger after updates.
            let Ok(dir) = std::fs::read_dir(self.localappdata.join("Roblox/Versions")) else { return Ok(vec![]) };
            let newest = dir
                .flatten()
                .map(|e| e.path().join("RobloxPlayerBeta.exe"))
                .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
                .max_by_key(|(t, _)| *t);
            let Some((_, path)) = newest else { return Ok(vec![]) };
            LaunchTarget::Exe { path, args: vec![] }
        };
        Ok(vec![Game {
            id: GameId::new(Source::Roblox, "player"),
            name: "Roblox".into(),
            source: Source::Roblox,
            install_dir: self.localappdata.join("Roblox"),
            launch,
            art: Art::default(),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn touch(path: &std::path::Path, age_secs: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let f = std::fs::File::create(path).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age_secs)).unwrap();
    }

    #[test]
    fn picks_newest_version() {
        let d = tempfile::tempdir().unwrap();
        let v = d.path().join("Roblox/Versions");
        touch(&v.join("version-b/RobloxPlayerBeta.exe"), 1000);
        touch(&v.join("version-a/RobloxPlayerBeta.exe"), 10);
        let games = RobloxScanner { localappdata: d.path().into() }.scan().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.0, "roblox:player");
        assert_eq!(games[0].name, "Roblox");
        assert_eq!(games[0].install_dir, d.path().join("Roblox"));
        assert_eq!(
            games[0].launch,
            LaunchTarget::Exe { path: v.join("version-a/RobloxPlayerBeta.exe"), args: vec![] }
        );
    }

    #[test]
    fn prefers_bloxstrap() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("Roblox/Versions/version-a/RobloxPlayerBeta.exe"), 10);
        let b = d.path().join("Bloxstrap/Bloxstrap.exe");
        touch(&b, 10);
        let games = RobloxScanner { localappdata: d.path().into() }.scan().unwrap();
        assert_eq!(games[0].launch, LaunchTarget::Exe { path: b, args: vec!["-player".into()] });
    }

    #[test]
    fn absent_returns_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(RobloxScanner { localappdata: d.path().into() }.scan().unwrap().is_empty());
    }
}
