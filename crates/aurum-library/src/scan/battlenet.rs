use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{largest_exe, ScanError, Scanner, UninstallEntry};

pub struct BattlenetScanner {
    pub entries: Vec<UninstallEntry>,
}

// (normalized name, code, exact). Prefix match unless exact, so "Call of Duty: Black Ops" is not Modern Warfare.
const CODES: [(&str, &str, bool); 6] = [
    ("overwatch", "Pro", false),
    ("diabloiv", "Fen", false),
    ("worldofwarcraft", "WoW", false),
    ("hearthstone", "WTCG", false),
    ("callofduty", "Odin", true),
    ("callofdutymodernwarfare", "Odin", true),
];

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Scanner for BattlenetScanner {
    fn source(&self) -> Source {
        Source::Battlenet
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        let client = self
            .entries
            .iter()
            .find(|e| e.display_name == "Battle.net")
            .map(|e| e.install_location.join("Battle.net Launcher.exe"))
            .filter(|p| p.is_file());
        Ok(self
            .entries
            .iter()
            .filter(|e| e.publisher.contains("Blizzard Entertainment") && e.display_name != "Battle.net")
            .filter(|e| e.install_location.is_dir())
            .filter_map(|e| {
                let loc = &e.install_location;
                let name = norm(&e.display_name);
                let code = CODES.iter().find(|(n, _, exact)| if *exact { name == *n } else { name.starts_with(n) }).map(|(_, c, _)| *c);
                let launch = match (code, &client) {
                    (Some(c), Some(p)) => LaunchTarget::Exe { path: p.clone(), args: vec![format!("--exec=launch {c}")] },
                    (Some(c), None) => LaunchTarget::Uri { uri: format!("battlenet://{c}") },
                    (None, _) => LaunchTarget::Exe { path: largest_exe(loc)?, args: vec![] },
                };
                let folder = loc.components().next_back()?.as_os_str().to_string_lossy().into_owned();
                Some(Game {
                    id: GameId::new(Source::Battlenet, &folder),
                    name: e.display_name.clone(),
                    source: Source::Battlenet,
                    install_dir: loc.clone(),
                    launch,
                    art: Art::default(),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn entry(name: &str, publisher: &str, loc: &Path) -> UninstallEntry {
        std::fs::create_dir_all(loc).unwrap();
        UninstallEntry { display_name: name.into(), publisher: publisher.into(), install_location: loc.into() }
    }

    #[test]
    fn mapped_game_uses_client_then_uri() {
        let d = tempfile::tempdir().unwrap();
        let client = entry("Battle.net", "Blizzard Entertainment", &d.path().join("BN"));
        let ow = entry("Overwatch 2", "Blizzard Entertainment", &d.path().join("Overwatch"));
        let none = BattlenetScanner { entries: vec![client.clone(), ow.clone()] }.scan().unwrap();
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].launch, LaunchTarget::Uri { uri: "battlenet://Pro".into() });
        let exe = client.install_location.join("Battle.net Launcher.exe");
        std::fs::write(&exe, "").unwrap();
        let g = BattlenetScanner { entries: vec![client, ow] }.scan().unwrap();
        assert_eq!(g[0].id.0, "battlenet:Overwatch");
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: exe, args: vec!["--exec=launch Pro".into()] });
    }

    #[test]
    fn diablo_registered_trademark_maps() {
        let d = tempfile::tempdir().unwrap();
        let e = entry("Diablo® IV", "Blizzard Entertainment", &d.path().join("D4"));
        let g = BattlenetScanner { entries: vec![e] }.scan().unwrap();
        assert_eq!(g[0].launch, LaunchTarget::Uri { uri: "battlenet://Fen".into() });
    }

    #[test]
    fn cod_black_ops_not_odin() {
        let d = tempfile::tempdir().unwrap();
        let e = entry("Call of Duty: Black Ops 6", "Blizzard Entertainment", &d.path().join("BO6"));
        assert!(BattlenetScanner { entries: vec![e.clone()] }.scan().unwrap().is_empty());
        std::fs::write(e.install_location.join("bo6.exe"), "x").unwrap();
        let g = BattlenetScanner { entries: vec![e.clone()] }.scan().unwrap();
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: e.install_location.join("bo6.exe"), args: vec![] });
    }

    #[test]
    fn unmapped_uses_largest_exe_or_skips() {
        let d = tempfile::tempdir().unwrap();
        let e = entry("StarCraft II", "Blizzard Entertainment", &d.path().join("SC2"));
        assert!(BattlenetScanner { entries: vec![e.clone()] }.scan().unwrap().is_empty());
        std::fs::write(e.install_location.join("SC2.exe"), "x").unwrap();
        let g = BattlenetScanner { entries: vec![e.clone()] }.scan().unwrap();
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: e.install_location.join("SC2.exe"), args: vec![] });
    }

    #[test]
    fn empty_and_other_publishers() {
        let d = tempfile::tempdir().unwrap();
        let e = entry("Overwatch", "Other", &d.path().join("x"));
        assert!(BattlenetScanner { entries: vec![e] }.scan().unwrap().is_empty());
        assert!(BattlenetScanner { entries: vec![] }.scan().unwrap().is_empty());
    }
}
