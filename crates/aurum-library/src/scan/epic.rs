use std::path::PathBuf;

use serde::Deserialize;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

pub struct EpicScanner {
    pub manifests_dir: PathBuf,
}

impl Default for EpicScanner {
    fn default() -> Self {
        Self { manifests_dir: PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests") }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    display_name: String,
    install_location: String,
    catalog_namespace: String,
    catalog_item_id: String,
    app_name: String,
    #[serde(default, rename = "bIsIncompleteInstall")]
    is_incomplete_install: bool,
    #[serde(default)]
    main_game_app_name: Option<String>,
    #[serde(default)]
    app_categories: Option<Vec<String>>,
}

impl Item {
    /// DLC points at its base game (an empty name points nowhere); engines/tools lack the "games" category.
    fn is_game(&self) -> bool {
        self.main_game_app_name.as_ref().is_none_or(|m| m.is_empty() || *m == self.app_name)
            && self.app_categories.as_ref().is_none_or(|c| c.iter().any(|c| c == "games"))
    }
}

impl Scanner for EpicScanner {
    fn source(&self) -> Source {
        Source::Epic
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        let Ok(dir) = std::fs::read_dir(&self.manifests_dir) else {
            return Ok(vec![]);
        };
        let mut games = Vec::new();
        for path in dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "item")) {
            let item: Item = match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            {
                Ok(i) => i,
                Err(e) => {
                    log::warn!("skipping epic manifest {}: {e}", path.display());
                    continue;
                }
            };
            if item.is_incomplete_install || !item.is_game() {
                continue;
            }
            games.push(Game {
                id: GameId::new(Source::Epic, &item.app_name),
                name: item.display_name,
                source: Source::Epic,
                install_dir: PathBuf::from(item.install_location),
                launch: LaunchTarget::Uri {
                    uri: format!(
                        "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
                        item.catalog_namespace, item.catalog_item_id, item.app_name
                    ),
                },
                art: Art::default(),
            });
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(dir: &std::path::Path, file: &str, incomplete: bool) {
        let json = format!(
            r#"{{"DisplayName":"Fortnite","InstallLocation":"D:\\Games\\Fortnite","CatalogNamespace":"fn","CatalogItemId":"abc123","AppName":"Fortnite","bIsIncompleteInstall":{incomplete}}}"#
        );
        std::fs::write(dir.join(file), json).unwrap();
    }

    fn scan(dir: &std::path::Path) -> Vec<Game> {
        EpicScanner { manifests_dir: dir.to_path_buf() }.scan().unwrap()
    }

    #[test]
    fn reads_item_manifest() {
        let d = tempfile::tempdir().unwrap();
        item(d.path(), "a.item", false);
        let g = &scan(d.path())[0];
        assert_eq!(g.name, "Fortnite");
        assert_eq!(g.install_dir, PathBuf::from(r"D:\Games\Fortnite"));
        assert_eq!(g.id.0, "epic:Fortnite");
    }

    #[test]
    fn builds_launch_uri() {
        let d = tempfile::tempdir().unwrap();
        item(d.path(), "a.item", false);
        assert_eq!(
            scan(d.path())[0].launch,
            LaunchTarget::Uri {
                uri: "com.epicgames.launcher://apps/fn%3Aabc123%3AFortnite?action=launch&silent=true".into()
            }
        );
    }

    #[test]
    fn skips_incomplete_install() {
        let d = tempfile::tempdir().unwrap();
        item(d.path(), "a.item", true);
        assert!(scan(d.path()).is_empty());
    }

    #[test]
    fn skips_invalid_json() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bad.item"), "{nope").unwrap();
        item(d.path(), "a.item", false);
        assert_eq!(scan(d.path()).len(), 1);
    }

    fn scan_with(extra: &str) -> Vec<Game> {
        let d = tempfile::tempdir().unwrap();
        item(d.path(), "a.item", false);
        std::fs::write(d.path().join("b.item"), extra).unwrap();
        scan(d.path())
    }

    #[test]
    fn skips_dlc_items() {
        let g = scan_with(
            r#"{"DisplayName":"Pack","InstallLocation":"D:\\Games\\Fortnite","CatalogNamespace":"fn","CatalogItemId":"d1","AppName":"FortniteDlc","MainGameAppName":"Fortnite"}"#,
        );
        assert_eq!(g.iter().map(|g| g.id.0.as_str()).collect::<Vec<_>>(), ["epic:Fortnite"]);
    }

    #[test]
    fn skips_non_game_categories() {
        let g = scan_with(
            r#"{"DisplayName":"Unreal Engine","InstallLocation":"D:\\UE_5.4","CatalogNamespace":"ue","CatalogItemId":"u1","AppName":"UE_5.4","AppCategories":["engines","applications"]}"#,
        );
        assert_eq!(g.iter().map(|g| g.id.0.as_str()).collect::<Vec<_>>(), ["epic:Fortnite"]);
    }

    #[test]
    fn empty_main_game_app_name_is_a_game() {
        // Shape of the real Among Us manifest.
        let g = scan_with(
            r#"{"DisplayName":"Among Us","InstallLocation":"C:\\Program Files\\Epic Games\\AmongUs","CatalogNamespace":"33956bcb55d4452d8c47e16b94e294bd","CatalogItemId":"729a86a5146640a2ace9e8c595414c56","AppName":"963137e4c29d4c79a81323b8fab03a40","MainGameAppName":"","AppCategories":["public","games","applications"],"bIsIncompleteInstall":false}"#,
        );
        assert!(g.iter().any(|g| g.name == "Among Us"));
    }

    #[test]
    fn missing_dir_returns_empty() {
        assert!(scan(std::path::Path::new(r"C:\definitely\missing\dir")).is_empty());
    }
}
