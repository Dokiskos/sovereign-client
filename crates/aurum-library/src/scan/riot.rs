use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

pub struct RiotScanner {
    pub programdata: PathBuf,
}

fn display_name(product: &str) -> &str {
    match product {
        "valorant" => "VALORANT",
        "league_of_legends" => "League of Legends",
        other => other,
    }
}

/// Single-line match instead of a YAML parser; value may be quoted.
fn install_path(yaml: &str) -> Option<String> {
    let v = yaml.lines().find_map(|l| l.trim().strip_prefix("product_install_full_path:"))?;
    let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
    (!v.is_empty()).then(|| v.to_string())
}

impl Scanner for RiotScanner {
    fn source(&self) -> Source {
        Source::Riot
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        let root = self.programdata.join("Riot Games");
        let client = std::fs::read_to_string(root.join("RiotClientInstalls.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("rc_default")?.as_str().map(PathBuf::from));
        let (Some(client), Ok(dir)) = (client, std::fs::read_dir(root.join("Metadata"))) else {
            return Ok(vec![]);
        };
        let mut games = Vec::new();
        for entry in dir.flatten() {
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let Some(product) = dir_name.strip_suffix(".live") else { continue };
            let yaml = entry.path().join(format!("{product}.live.product_settings.yaml"));
            let Some(path) = std::fs::read_to_string(&yaml).ok().as_deref().and_then(install_path) else {
                log::warn!("skipping riot product {product}: no install path in {}", yaml.display());
                continue;
            };
            games.push(Game {
                id: GameId::new(Source::Riot, product),
                name: display_name(product).to_string(),
                source: Source::Riot,
                install_dir: PathBuf::from(path),
                launch: LaunchTarget::Exe {
                    path: client.clone(),
                    args: vec![format!("--launch-product={product}"), "--launch-patchline=live".into()],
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

    #[test]
    fn riot_reads_valorant() {
        let d = tempfile::tempdir().unwrap();
        let riot = d.path().join("Riot Games");
        let meta = riot.join("Metadata/valorant.live");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(riot.join("RiotClientInstalls.json"), r#"{"rc_default":"C:/Riot/RiotClientServices.exe"}"#).unwrap();
        std::fs::write(
            meta.join("valorant.live.product_settings.yaml"),
            "foo: 1\nproduct_install_full_path: \"D:/Riot Games/VALORANT\"\nbar: 2\n",
        )
        .unwrap();
        let games = RiotScanner { programdata: d.path().to_path_buf() }.scan().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.0, "riot:valorant");
        assert_eq!(games[0].name, "VALORANT");
        assert_eq!(games[0].install_dir, PathBuf::from("D:/Riot Games/VALORANT"));
        assert_eq!(
            games[0].launch,
            LaunchTarget::Exe {
                path: PathBuf::from("C:/Riot/RiotClientServices.exe"),
                args: vec!["--launch-product=valorant".into(), "--launch-patchline=live".into()],
            }
        );
    }

    #[test]
    fn riot_missing_installs_json_returns_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(RiotScanner { programdata: d.path().to_path_buf() }.scan().unwrap().is_empty());
    }
}
