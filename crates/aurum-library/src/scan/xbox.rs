use std::path::PathBuf;

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::{ScanError, Scanner};

/// Key names under HKCU\...\AppModel\Repository\Packages (PackageFullNames).
pub fn package_full_names_from_registry() -> Vec<String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages")
        .map(|k| k.enum_keys().flatten().collect())
        .unwrap_or_default()
}

/// `\XboxGames` folders of fixed drives only (never touches network/removable drives).
pub fn xbox_roots() -> Vec<PathBuf> {
    const DRIVE_FIXED: u32 = 3;
    (b'C'..=b'Z')
        .map(|d| format!(r"{}:\", d as char))
        .filter(|root| {
            let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(w.as_ptr()) == DRIVE_FIXED }
        })
        .map(|r| PathBuf::from(r).join("XboxGames"))
        .filter(|p| p.is_dir())
        .collect()
}

/// Identities that dedicated scanners already cover (Minecraft Launcher).
const COVERED: [&str; 1] = ["Microsoft.4297127D64EC6"];

pub struct XboxScanner {
    pub roots: Vec<PathBuf>,
    pub package_full_names: Vec<String>,
}

impl XboxScanner {
    /// `Name_Version_Arch_ResourceId_PublisherId` -> `Name_PublisherId`.
    fn family_name(&self, identity: &str) -> Option<String> {
        self.package_full_names.iter().find_map(|f| {
            let mut p = f.split('_');
            (p.next()? == identity).then(|| format!("{identity}_{}", f.rsplit('_').next().unwrap_or_default()))
        })
    }

    fn read_game(&self, dir: &std::path::Path) -> Option<Game> {
        let xml = std::fs::read_to_string(dir.join("Content/MicrosoftGame.config")).ok()?;
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let find = |tag: &str| doc.descendants().find(|n| n.has_tag_name(tag));
        let identity = find("Identity")?.attribute("Name")?.to_string();
        if COVERED.contains(&identity.as_str()) {
            return None;
        }
        let folder = dir.file_name()?.to_string_lossy().into_owned();
        let name = find("ShellVisuals")
            .and_then(|n| n.attribute("DefaultDisplayName"))
            .filter(|n| !n.starts_with("ms-resource:"))
            .map_or(folder, str::to_string);
        let exe = find("Executable")?;
        let launch = match self.family_name(&identity) {
            Some(pfn) => {
                let id = exe.attribute("Id").unwrap_or("App");
                LaunchTarget::Uri { uri: format!(r"shell:AppsFolder\{pfn}!{id}") }
            }
            None => {
                let path = dir.join("Content").join(exe.attribute("Name")?);
                if !path.is_file() {
                    return None;
                }
                LaunchTarget::Exe { path, args: vec![] }
            }
        };
        Some(Game {
            id: GameId::new(Source::Xbox, &identity),
            name,
            source: Source::Xbox,
            install_dir: dir.to_path_buf(),
            launch,
            art: Art::default(),
        })
    }
}

impl Scanner for XboxScanner {
    fn source(&self) -> Source {
        Source::Xbox
    }

    fn scan(&self) -> Result<Vec<Game>, ScanError> {
        Ok(self
            .roots
            .iter()
            .filter_map(|r| std::fs::read_dir(r).ok())
            .flatten()
            .flatten()
            .filter_map(|e| {
                let g = self.read_game(&e.path());
                if g.is_none() {
                    log::warn!("xbox: skipped {}", e.path().display());
                }
                g
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"<Game configVersion="1"><Identity Name="Contoso.Halo" Publisher="CN=X" Version="1.0.0.0"/>
<ShellVisuals DefaultDisplayName="Halo Infinite"/>
<ExecutableList><Executable Name="halo.exe" Id="Game"/></ExecutableList></Game>"#;

    fn setup(root: &std::path::Path) {
        let c = root.join("Halo/Content");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("MicrosoftGame.config"), CONFIG).unwrap();
    }

    #[test]
    fn reads_microsoftgame_config() {
        let d = tempfile::tempdir().unwrap();
        setup(d.path());
        let s = XboxScanner {
            roots: vec![d.path().into()],
            package_full_names: vec!["Other_1_x64__abc".into(), "Contoso.Halo_1.0.0.0_x64__8wekyb3d8bbwe".into()],
        };
        let g = s.scan().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id.0, "xbox:Contoso.Halo");
        assert_eq!(g[0].name, "Halo Infinite");
        assert_eq!(g[0].launch, LaunchTarget::Uri { uri: r"shell:AppsFolder\Contoso.Halo_8wekyb3d8bbwe!Game".into() });
    }

    #[test]
    fn falls_back_to_exe_only_if_present() {
        let d = tempfile::tempdir().unwrap();
        setup(d.path());
        let s = XboxScanner { roots: vec![d.path().into()], package_full_names: vec![] };
        assert!(s.scan().unwrap().is_empty());
        let exe = d.path().join("Halo/Content/halo.exe");
        std::fs::write(&exe, "").unwrap();
        assert_eq!(s.scan().unwrap()[0].launch, LaunchTarget::Exe { path: exe, args: vec![] });
    }

    #[test]
    fn skips_minecraft_launcher_identity() {
        let d = tempfile::tempdir().unwrap();
        setup(d.path());
        let p = d.path().join("Halo/Content/MicrosoftGame.config");
        std::fs::write(&p, CONFIG.replace("Contoso.Halo", "Microsoft.4297127D64EC6")).unwrap();
        assert!(XboxScanner { roots: vec![d.path().into()], package_full_names: vec![] }.scan().unwrap().is_empty());
    }

    #[test]
    fn default_app_id_when_no_executable_id() {
        let d = tempfile::tempdir().unwrap();
        setup(d.path());
        let p = d.path().join("Halo/Content/MicrosoftGame.config");
        std::fs::write(&p, CONFIG.replace(r#" Id="Game""#, "")).unwrap();
        let s = XboxScanner { roots: vec![d.path().into()], package_full_names: vec!["Contoso.Halo_1_x64__pub".into()] };
        assert_eq!(s.scan().unwrap()[0].launch, LaunchTarget::Uri { uri: r"shell:AppsFolder\Contoso.Halo_pub!App".into() });
    }

    #[test]
    fn no_xboxgames_returns_empty() {
        let d = tempfile::tempdir().unwrap();
        let s = XboxScanner { roots: vec![d.path().join("nope")], package_full_names: vec![] };
        assert!(s.scan().unwrap().is_empty());
        assert!(XboxScanner { roots: vec![], package_full_names: vec![] }.scan().unwrap().is_empty());
    }
}
