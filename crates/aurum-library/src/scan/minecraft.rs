use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

pub struct MinecraftScanner {
    pub appdata: PathBuf,
    pub program_files_x86: PathBuf,
    /// Registered per-user packages (`xbox::package_full_names_from_registry`); the package data
    /// folder is not used since it can outlive an uninstall.
    pub package_full_names: Vec<String>,
}

impl Scanner for MinecraftScanner {
    fn source(&self) -> Source {
        Source::Minecraft
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        // Only an installed launcher makes the game launchable; `.minecraft` alone (data left behind) is not enough,
        // and is not required either: the launcher creates it on first run.
        let legacy = self.program_files_x86.join("Minecraft Launcher/MinecraftLauncher.exe");
        let launch = if legacy.is_file() {
            LaunchTarget::Exe { path: legacy, args: vec![] }
        } else if self.package_full_names.iter().any(|n| n.starts_with("Microsoft.4297127D64EC6_")) {
            LaunchTarget::Uri { uri: r"shell:AppsFolder\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft".into() }
        } else {
            return Ok(vec![]);
        };
        let install_dir = self.appdata.join(".minecraft");
        Ok(vec![Game {
            id: GameId::new(Source::Minecraft, "java"),
            name: "Minecraft".into(),
            source: Source::Minecraft,
            install_dir,
            launch,
            art: Art::default(),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORE_URI: &str = r"shell:AppsFolder\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft";

    fn scan_with(d: &std::path::Path, packages: &[&str]) -> Vec<Game> {
        let package_full_names = packages.iter().map(|p| p.to_string()).collect();
        MinecraftScanner { appdata: d.join("appdata"), program_files_x86: d.join("pf86"), package_full_names }.scan().unwrap()
    }

    fn scan(d: &std::path::Path) -> Vec<Game> {
        scan_with(d, &[])
    }

    fn legacy_exe(d: &std::path::Path) -> std::path::PathBuf {
        let exe = d.join("pf86/Minecraft Launcher/MinecraftLauncher.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        exe
    }

    #[test]
    fn minecraft_present_with_legacy_launcher() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("appdata/.minecraft")).unwrap();
        let exe = legacy_exe(d.path());
        let g = &scan(d.path())[0];
        assert_eq!(g.id.0, "minecraft:java");
        assert_eq!(g.name, "Minecraft");
        assert_eq!(g.install_dir, d.path().join("appdata/.minecraft"));
        assert_eq!(g.launch, LaunchTarget::Exe { path: exe, args: vec![] });
    }

    #[test]
    fn legacy_launcher_without_dot_minecraft_still_counts() {
        let d = tempfile::tempdir().unwrap();
        let exe = legacy_exe(d.path());
        assert_eq!(scan(d.path())[0].launch, LaunchTarget::Exe { path: exe, args: vec![] });
    }

    const STORE_PACKAGE: &str = "Microsoft.4297127D64EC6_1.1.28.0_x64__8wekyb3d8bbwe";

    #[test]
    fn registered_store_package_gives_uri() {
        let d = tempfile::tempdir().unwrap();
        let games = scan_with(d.path(), &["Microsoft.WindowsCalculator_11.0_x64__8wekyb3d8bbwe", STORE_PACKAGE]);
        assert_eq!(games[0].launch, LaunchTarget::Uri { uri: STORE_URI.into() });
    }

    #[test]
    fn leftover_package_data_without_registration_is_empty() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("local/Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe")).unwrap();
        assert!(scan_with(d.path(), &["Microsoft.4297127D64EC6Other_1.0_x64__x"]).is_empty());
    }

    #[test]
    fn legacy_launcher_wins_over_store_package() {
        let d = tempfile::tempdir().unwrap();
        let exe = legacy_exe(d.path());
        assert_eq!(scan_with(d.path(), &[STORE_PACKAGE])[0].launch, LaunchTarget::Exe { path: exe, args: vec![] });
    }

    #[test]
    fn dot_minecraft_without_any_launcher_is_empty() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("appdata/.minecraft")).unwrap();
        assert!(scan(d.path()).is_empty());
    }

    #[test]
    fn minecraft_absent_returns_empty() {
        assert!(scan(tempfile::tempdir().unwrap().path()).is_empty());
    }
}
