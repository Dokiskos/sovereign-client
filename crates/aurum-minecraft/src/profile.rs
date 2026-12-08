use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProfileKind {
    DokiClient,
    Custom,
    Rust,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Loader {
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
}

/// Where a modpack profile came from (its background shows that site's logo).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackOrigin {
    Modrinth,
    Curseforge,
}

/// Times are unix seconds.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct McProfile {
    pub id: String,
    pub name: String,
    pub kind: ProfileKind,
    #[serde(default)]
    pub from_modpack: Option<String>,
    #[serde(default)]
    pub pack_origin: Option<PackOrigin>,
    pub mc_version: String,
    pub loader: Loader,
    #[serde(default)]
    pub loader_version: Option<String>,
    pub created: i64,
    #[serde(default)]
    pub last_played: Option<i64>,
    #[serde(default)]
    pub art: Option<PathBuf>,
    #[serde(default)]
    pub ram_mb: Option<u32>,
    #[serde(default)]
    pub jvm_args: Option<String>,
    #[serde(default)]
    pub resolution: Option<(u32, u32)>,
    #[serde(default)]
    pub launcher_version_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ProfileStore {
    pub profiles: Vec<McProfile>,
    /// The file exists but could not be read (or was corrupt and could not be backed up):
    /// saving would overwrite the real profiles, so `save` refuses until a later load succeeds.
    #[serde(skip)]
    pub load_failed: bool,
}

impl ProfileStore {
    /// Missing file -> empty. Corrupt file -> empty, original kept as `<file>.bak`.
    /// Any other failure -> empty with `load_failed` set.
    pub fn load(path: &Path) -> Self {
        let failed = || Self { load_failed: true, ..Self::default() };
        match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                log::warn!("profil dosyası okunamadı {}: {e}", path.display());
                failed()
            }
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("bozuk profil dosyası {}: {e}", path.display());
                let mut bak = path.as_os_str().to_owned();
                bak.push(".bak");
                match std::fs::copy(path, bak) {
                    Ok(_) => Self::default(),
                    Err(e) => {
                        log::warn!("bozuk profil dosyası yedeklenemedi: {e}");
                        failed()
                    }
                }
            }),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.load_failed {
            return Err(io::Error::other("Could not read profile file; restart Sovereign Client"));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        aurum_library::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn get(&self, id: &str) -> Option<&McProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn upsert(&mut self, p: McProfile) {
        match self.profiles.iter_mut().find(|x| x.id == p.id) {
            Some(slot) => *slot = p,
            None => self.profiles.push(p),
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<McProfile> {
        let i = self.profiles.iter().position(|p| p.id == id)?;
        Some(self.profiles.remove(i))
    }
}

/// `"p"` + base36 of the millisecond timestamp.
pub fn new_profile_id(now_ms: u128) -> String {
    const D: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut n = now_ms;
    let mut digits = Vec::new();
    loop {
        digits.push(D[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    digits.reverse();
    format!("p{}", String::from_utf8(digits).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prof(id: &str) -> McProfile {
        McProfile {
            id: id.into(),
            name: format!("Profil {id}"),
            kind: ProfileKind::Custom,
            from_modpack: Some("pack".into()),
            pack_origin: None,
            mc_version: "1.21.1".into(),
            loader: Loader::NeoForge,
            loader_version: Some("21.1.0".into()),
            created: 1_700_000_000,
            last_played: Some(1_700_000_100),
            art: Some("a.png".into()),
            ram_mb: Some(4096),
            jvm_args: Some("-Xss1M".into()),
            resolution: Some((1920, 1080)),
            launcher_version_id: None,
        }
    }

    #[test]
    fn store_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("profiles.json");
        let mut s = ProfileStore::default();
        s.upsert(prof("pa"));
        s.upsert(prof("pb"));
        s.save(&path).unwrap();
        assert_eq!(ProfileStore::load(&path), s);
        assert_eq!(s.get("pa").unwrap().name, "Profil pa");
        assert!(s.remove("pa").is_some() && s.get("pa").is_none());
    }

    #[test]
    fn corrupt_store_loads_empty_and_keeps_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        std::fs::write(&path, "{bozuk").unwrap();
        assert!(ProfileStore::load(&path).profiles.is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("profiles.json.bak")).unwrap(), "{bozuk");
    }

    #[test]
    fn unreadable_store_refuses_to_save() {
        let dir = tempfile::tempdir().unwrap();
        // A directory at the file's path: read fails with something other than NotFound.
        let path = dir.path().join("profiles.json");
        std::fs::create_dir(&path).unwrap();
        let mut s = ProfileStore::load(&path);
        assert!(s.load_failed && s.profiles.is_empty());
        s.upsert(prof("pa"));
        let e = s.save(&path).unwrap_err();
        assert_eq!(e.to_string(), "Could not read profile file; restart Sovereign Client");
        assert!(path.is_dir());
        // Missing and corrupt-with-backup files are fine to overwrite.
        assert!(!ProfileStore::load(&dir.path().join("yok.json")).load_failed);
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "{bozuk").unwrap();
        assert!(!ProfileStore::load(&bad).load_failed);
    }

    #[test]
    fn corrupt_store_without_backup_refuses_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        std::fs::write(&path, "{bozuk").unwrap();
        // The backup cannot be written: a directory is in its place.
        std::fs::create_dir(dir.path().join("profiles.json.bak")).unwrap();
        let s = ProfileStore::load(&path);
        assert!(s.load_failed);
        assert!(s.save(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{bozuk");
    }

    #[test]
    fn old_file_without_new_fields_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        std::fs::write(
            &path,
            r#"{"profiles":[{"id":"p1","name":"N","kind":"doki_client","mc_version":"1.20.1","loader":"fabric","created":5}]}"#,
        )
        .unwrap();
        let p = &ProfileStore::load(&path).profiles[0];
        assert_eq!((p.kind, p.loader, p.created), (ProfileKind::DokiClient, Loader::Fabric, 5));
        assert!(p.from_modpack.is_none() && p.loader_version.is_none() && p.last_played.is_none());
        assert!(p.art.is_none() && p.ram_mb.is_none() && p.jvm_args.is_none());
        assert!(p.resolution.is_none() && p.launcher_version_id.is_none());
    }

    #[test]
    fn id_is_prefixed_base36() {
        assert_eq!(new_profile_id(35), "pz");
        assert_eq!(new_profile_id(0), "p0");
        assert_eq!(new_profile_id(36), "p10");
    }
}
