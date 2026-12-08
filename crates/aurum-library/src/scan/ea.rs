use std::path::{Path, PathBuf};

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{largest_exe, ScanError, Scanner, UninstallEntry};

pub struct EaScanner {
    pub entries: Vec<UninstallEntry>,
}

/// `<filePath>` in installerdata.xml often starts with a registry token like `[HKEY_...\Install Dir]\game.exe`.
fn exe_from_installerdata(loc: &Path) -> Option<PathBuf> {
    let xml = std::fs::read_to_string(loc.join("__Installer/installerdata.xml")).ok()?;
    let doc = roxmltree::Document::parse(&xml).inspect_err(|e| log::warn!("ea: bad installerdata.xml in {}: {e}", loc.display())).ok()?;
    let raw = doc.descendants().find(|n| n.has_tag_name("filePath"))?.text()?.trim().to_string();
    let rest = match raw.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((_, rest)) => rest.trim_start_matches(['\\', '/']),
        None => raw.as_str(), // absolute paths survive join, relative ones get the install dir
    };
    Some(loc.join(rest))
}

impl Scanner for EaScanner {
    fn source(&self) -> Source {
        Source::Ea
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        Ok(self
            .entries
            .iter()
            .filter(|e| e.publisher.contains("Electronic Arts"))
            .filter(|e| e.install_location.join("__Installer/installerdata.xml").is_file())
            .filter_map(|e| {
                let loc = &e.install_location;
                let exe = exe_from_installerdata(loc).filter(|p| p.is_file()).or_else(|| largest_exe(loc));
                let Some(path) = exe else {
                    log::warn!("ea: no exe for {}", e.display_name);
                    return None;
                };
                let folder = loc.components().next_back()?.as_os_str().to_string_lossy().into_owned();
                Some(Game {
                    id: GameId::new(Source::Ea, &folder),
                    name: e.display_name.clone(),
                    source: Source::Ea,
                    install_dir: loc.clone(),
                    launch: LaunchTarget::Exe { path, args: vec![] },
                    art: Art::default(),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(root: &Path, xml_path: &str) -> UninstallEntry {
        let loc = root.join("Apex");
        std::fs::create_dir_all(loc.join("__Installer")).unwrap();
        std::fs::write(
            loc.join("__Installer/installerdata.xml"),
            format!("<DiPManifest><runtime><launcher><filePath>{xml_path}</filePath></launcher></runtime></DiPManifest>"),
        )
        .unwrap();
        UninstallEntry { display_name: "Apex Legends".into(), publisher: "Electronic Arts".into(), install_location: loc }
    }

    #[test]
    fn resolves_registry_token() {
        let d = tempfile::tempdir().unwrap();
        let e = install(d.path(), r"[HKEY_LOCAL_MACHINE\SOFTWARE\X\Install Dir]\r5apex.exe");
        std::fs::write(e.install_location.join("r5apex.exe"), "").unwrap();
        let g = EaScanner { entries: vec![e.clone()] }.scan().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id.0, "ea:Apex");
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: e.install_location.join("r5apex.exe"), args: vec![] });
    }

    #[test]
    fn falls_back_to_largest_exe_or_skips() {
        let d = tempfile::tempdir().unwrap();
        let e = install(d.path(), r"[HKEY_X\y]\missing.exe");
        assert!(EaScanner { entries: vec![e.clone()] }.scan().unwrap().is_empty());
        std::fs::write(e.install_location.join("real.exe"), "abc").unwrap();
        let g = EaScanner { entries: vec![e.clone()] }.scan().unwrap();
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: e.install_location.join("real.exe"), args: vec![] });
    }

    #[test]
    fn ignores_other_publishers_and_empty() {
        let d = tempfile::tempdir().unwrap();
        let mut e = install(d.path(), "x.exe");
        e.publisher = "Someone".into();
        assert!(EaScanner { entries: vec![e] }.scan().unwrap().is_empty());
        assert!(EaScanner { entries: vec![] }.scan().unwrap().is_empty());
    }
}
