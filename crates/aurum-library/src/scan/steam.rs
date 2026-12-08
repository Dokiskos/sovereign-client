use std::path::{Path, PathBuf};

use keyvalues_parser::Vdf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

/// Tools and redistributables that show up as manifests but are not games.
const SKIP_APPIDS: &[&str] = &["228980"];

pub struct SteamScanner {
    pub steam_root: PathBuf,
}

impl SteamScanner {
    /// Reads `HKCU\Software\Valve\Steam\SteamPath`; None when Steam is not installed.
    pub fn detect() -> Option<SteamScanner> {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .ok()?;
        let path: String = key.get_value("SteamPath").ok()?;
        Some(SteamScanner { steam_root: PathBuf::from(path) })
    }

    fn library_paths(&self) -> Result<Vec<PathBuf>, ScanError> {
        let text = std::fs::read_to_string(self.steam_root.join("steamapps/libraryfolders.vdf"))?;
        let vdf = keyvalues_parser::parse(&text).map(Vdf::from).map_err(|e| ScanError::Parse(e.to_string()))?;
        let obj = vdf
            .value
            .get_obj()
            .ok_or_else(|| ScanError::Parse("libraryfolders is not an object".into()))?;
        Ok(obj
            .values()
            .flatten()
            .filter_map(|v| v.get_obj()?.get("path")?.first()?.get_str())
            .map(PathBuf::from)
            .collect())
    }

    fn read_manifest(&self, library: &Path, acf: &Path) -> Result<Option<Game>, ScanError> {
        let text = std::fs::read_to_string(acf)?;
        let vdf = keyvalues_parser::parse(&text).map(Vdf::from).map_err(|e| ScanError::Parse(e.to_string()))?;
        let obj = vdf
            .value
            .get_obj()
            .ok_or_else(|| ScanError::Parse("manifest is not an object".into()))?;
        let field = |k: &str| {
            obj.get(k)
                .and_then(|v| v.first())
                .and_then(|v| v.get_str())
                .ok_or_else(|| ScanError::Parse(format!("missing {k}")))
        };
        let (appid, name, installdir) = (field("appid")?, field("name")?, field("installdir")?);
        if SKIP_APPIDS.contains(&appid) {
            return Ok(None);
        }
        Ok(Some(Game {
            id: GameId::new(Source::Steam, appid),
            name: name.to_string(),
            source: Source::Steam,
            install_dir: library.join("steamapps/common").join(installdir),
            launch: LaunchTarget::Uri { uri: format!("steam://rungameid/{appid}") },
            art: self.art(appid),
        }))
    }

    fn art(&self, appid: &str) -> Art {
        let cache = self.steam_root.join("appcache/librarycache");
        let find = |flat: String, nested: &str| {
            let flat = cache.join(flat);
            if flat.is_file() {
                return Some(flat);
            }
            find_file(&cache.join(appid), nested)
        };
        Art {
            hero: find(format!("{appid}_library_hero.jpg"), "library_hero.jpg"),
            logo: find(format!("{appid}_logo.png"), "logo.png"),
            ..Default::default()
        }
    }
}

/// First file called `name` under `dir`, searching recursively.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if entry.file_name() == name {
            return Some(p);
        }
    }
    None
}

impl Scanner for SteamScanner {
    fn source(&self) -> Source {
        Source::Steam
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        let mut games = Vec::new();
        for lib in self.library_paths()? {
            let Ok(entries) = std::fs::read_dir(lib.join("steamapps")) else {
                continue; // library folder missing (e.g. unplugged drive)
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let n = entry.file_name().to_string_lossy().into_owned();
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                    continue;
                }
                match self.read_manifest(&lib, &path) {
                    Ok(Some(g)) => games.push(g),
                    Ok(None) => {}
                    Err(e) => log::warn!("skipping {}: {e}", path.display()),
                }
            }
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    struct Fx {
        _tmp: TempDir,
        root: PathBuf,
    }

    fn vdf_path(p: &Path) -> String {
        p.to_string_lossy().replace('\\', "\\\\")
    }

    fn manifest(id: &str, name: &str, dir: &str) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}\n")
    }

    /// Fake Steam root at <tmp>/Çağrı/Steam; extra libraries at <tmp>/Çağrı/LibN.
    /// `libs[i]` = manifests (file name, content) for library i; library 0 is the root itself.
    fn fixture(libs: &[Vec<(&str, String)>], missing_lib: bool) -> Fx {
        let tmp = TempDir::new().unwrap();
        let base = tmp.path().join("Çağrı");
        let root = base.join("Steam");
        let mut entries = String::new();
        for (i, manifests) in libs.iter().enumerate() {
            let lib = if i == 0 { root.clone() } else { base.join(format!("Lib{i}")) };
            fs::create_dir_all(lib.join("steamapps")).unwrap();
            for (f, c) in manifests {
                fs::write(lib.join("steamapps").join(f), c).unwrap();
            }
            entries += &format!("\"{i}\" {{ \"path\" \"{}\" }}\n", vdf_path(&lib));
        }
        if missing_lib {
            entries += "\"9\" { \"path\" \"E:\\\\SteamLibrary_doesnotexist\" }\n";
        }
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n{entries}}}\n"),
        )
        .unwrap();
        Fx { _tmp: tmp, root }
    }

    fn one(manifests: Vec<(&str, String)>) -> Fx {
        fixture(&[manifests], false)
    }

    fn scan(fx: &Fx) -> Vec<Game> {
        SteamScanner { steam_root: fx.root.clone() }.scan().unwrap()
    }

    #[test]
    fn finds_games_in_all_library_folders() {
        let fx = fixture(
            &[
                vec![("appmanifest_1091500.acf", manifest("1091500", "Cyberpunk 2077", "Cyberpunk 2077"))],
                vec![("appmanifest_620.acf", manifest("620", "Portal 2", "Portal 2"))],
            ],
            false,
        );
        let mut games = scan(&fx);
        games.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        assert_eq!(games.len(), 2);
        assert_eq!((games[0].id.0.as_str(), games[0].name.as_str()), ("steam:1091500", "Cyberpunk 2077"));
        assert_eq!((games[1].id.0.as_str(), games[1].name.as_str()), ("steam:620", "Portal 2"));
        assert!(games[0].install_dir.ends_with("steamapps/common/Cyberpunk 2077"));
    }

    #[test]
    fn skips_missing_library_folder() {
        let fx = fixture(&[vec![("appmanifest_620.acf", manifest("620", "Portal 2", "Portal 2"))]], true);
        assert_eq!(scan(&fx).len(), 1);
    }

    #[test]
    fn skips_corrupt_manifest() {
        let fx = one(vec![
            ("appmanifest_1.acf", "{{ garbage \"".to_string()),
            ("appmanifest_620.acf", manifest("620", "Portal 2", "Portal 2")),
        ]);
        assert_eq!(scan(&fx).len(), 1);
    }

    #[test]
    fn skips_redistributables() {
        let fx = one(vec![(
            "appmanifest_228980.acf",
            manifest("228980", "Steamworks Common Redistributables", "Steamworks Shared"),
        )]);
        assert!(scan(&fx).is_empty());
    }

    fn cyberpunk() -> Fx {
        one(vec![("appmanifest_1091500.acf", manifest("1091500", "Cyberpunk 2077", "Cyberpunk 2077"))])
    }

    #[test]
    fn launch_uri_uses_rungameid() {
        let g = &scan(&cyberpunk())[0];
        assert_eq!(g.launch, LaunchTarget::Uri { uri: "steam://rungameid/1091500".into() });
    }

    #[test]
    fn art_flat_layout() {
        let fx = cyberpunk();
        let cache = fx.root.join("appcache/librarycache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("1091500_library_hero.jpg"), "x").unwrap();
        fs::write(cache.join("1091500_logo.png"), "x").unwrap();
        let art = scan(&fx).remove(0).art;
        assert_eq!(art.hero, Some(cache.join("1091500_library_hero.jpg")));
        assert_eq!(art.logo, Some(cache.join("1091500_logo.png")));
    }

    #[test]
    fn art_nested_layout() {
        let fx = cyberpunk();
        let dir = fx.root.join("appcache/librarycache/1091500/abc123");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("logo.png"), "x").unwrap();
        let art = scan(&fx).remove(0).art;
        assert_eq!(art.logo, Some(dir.join("logo.png")));
        assert_eq!(art.hero, None);
    }

    #[test]
    fn art_missing_is_none() {
        assert_eq!(scan(&cyberpunk())[0].art, Art::default());
    }
}
