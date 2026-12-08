//! Imports an instance of the CurseForge app from disk: version, loader, mods and the user's
//! folders. The CurseForge folder is only read. Mods Modrinth knows by exact hash are recorded as
//! their Modrinth project; the rest as local files. No CurseForge API is used.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::modrinth::{check_file_name, ModFile, Modrinth};
use crate::mods::{self, ModIndex};
use crate::{Loader, McError};

/// Folders and files copied next to the mods; anything already in the new profile is kept.
const COPY: &[&str] = &["config", "resourcepacks", "shaderpacks", "saves", "options.txt", "servers.dat"];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CfInstance {
    pub name: String,
    pub dir: PathBuf,
    pub mc: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    pub mods: usize,
    /// The modpack's picture on CurseForge's CDN, when the instance came from a modpack.
    pub thumb: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    name: String,
    #[serde(rename = "gameVersion")]
    game_version: String,
    #[serde(rename = "baseModLoader")]
    base: Option<Base>,
    #[serde(rename = "installedModpack", default)]
    pack: Option<Pack>,
}

#[derive(Deserialize)]
struct Pack {
    #[serde(rename = "thumbnailUrl", default)]
    thumbnail: Option<String>,
}

#[derive(Deserialize)]
struct Base {
    name: String,
}

/// `%USERPROFILE%\curseforge\minecraft\Instances`, the CurseForge app's default.
pub fn default_root() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("curseforge").join("minecraft").join("Instances"))
}

/// Every readable instance under `root`, by name.
pub fn list(root: &Path) -> Vec<CfInstance> {
    let mut v: Vec<CfInstance> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| read_instance(&e.path()).ok())
        .collect();
    v.sort_by_key(|i| i.name.to_lowercase());
    v
}

pub fn read_instance(dir: &Path) -> Result<CfInstance, McError> {
    let bytes = std::fs::read(dir.join("minecraftinstance.json"))?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|e| McError::Invalid(format!("not a CurseForge instance: {e}")))?;
    let (loader, loader_version) = m.base.map(|b| parse_loader(&b.name)).unwrap_or((Loader::Vanilla, None));
    // Only CurseForge's own image host (the page's image policy allows just that one).
    let thumb = m.pack.and_then(|p| p.thumbnail).filter(|u| u.starts_with("https://media.forgecdn.net/"));
    Ok(CfInstance { name: m.name, dir: dir.to_path_buf(), mc: m.game_version, loader, loader_version, mods: jars(dir).len(), thumb })
}

/// "fabric-0.20.1-26.3" -> (Fabric, "0.20.1"); "forge-47.2.0", "neoforge-21.1.77" likewise.
fn parse_loader(name: &str) -> (Loader, Option<String>) {
    let mut parts = name.splitn(3, '-');
    let kind = parts.next().unwrap_or_default().to_ascii_lowercase();
    let version = parts.next().filter(|v| !v.is_empty()).map(String::from);
    match kind.as_str() {
        "fabric" => (Loader::Fabric, version),
        "forge" => (Loader::Forge, version),
        "neoforge" => (Loader::NeoForge, version),
        _ => (Loader::Vanilla, None),
    }
}

/// Enabled mod jars of the instance (CurseForge disables a mod by renaming it `.jar.disabled`).
fn jars(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar")))
        .collect();
    v.sort();
    v
}

fn sha512_of(path: &Path) -> Result<String, McError> {
    let mut h = Sha512::new();
    let mut f = std::fs::File::open(path)?;
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Copies the mods of `cf_dir` into `instance` (recorded in its mod index) and then its folders.
/// `lookup` maps sha512 -> (project_id, version_id) for files Modrinth has; a failed lookup only
/// means every mod is recorded as a local file.
pub fn import_with(
    cf_dir: &Path,
    instance: &Path,
    lookup: impl FnOnce(&[String]) -> Result<HashMap<String, (String, String)>, McError>,
) -> Result<(), McError> {
    mods::snapshot(instance, "curseforge")?;
    let staging = mods::staging_dir(instance);
    std::fs::create_dir_all(&staging)?;
    let mut staged = Vec::new();
    let res = (|| {
        let mut found = Vec::new();
        for jar in jars(cf_dir) {
            let name = jar.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            check_file_name(&name)?;
            let dest = staging.join(&name);
            staged.push(dest.clone());
            std::fs::copy(&jar, &dest)?;
            let size = std::fs::metadata(&dest)?.len();
            found.push((name, sha512_of(&dest)?, size));
        }
        let hashes: Vec<String> = found.iter().map(|(_, h, _)| h.clone()).collect();
        let known = lookup(&hashes).unwrap_or_else(|e| {
            log::warn!("Modrinth lookup failed, mods kept as local files: {e}");
            HashMap::new()
        });
        let files = found
            .into_iter()
            .map(|(name, sha512, size)| {
                let (project_id, version_id) =
                    known.get(&sha512).cloned().unwrap_or_else(|| (format!("dosya:{name}"), String::new()));
                ModFile { project_id, version_id, file_name: name, url: String::new(), sha512, size }
            })
            .collect();
        ModIndex::load(instance).add(files, false)
    })();
    if res.is_err() {
        for p in &staged {
            let _ = std::fs::remove_file(p);
        }
    }
    res?;
    for item in COPY {
        copy_new(&cf_dir.join(item), &instance.join(item))?;
    }
    Ok(())
}

pub fn import(cf_dir: &Path, instance: &Path, modrinth: &Modrinth) -> Result<(), McError> {
    import_with(cf_dir, instance, |h| modrinth.by_sha512(h))
}

/// Copies `src` (file or folder) to `dst`, never replacing anything that already exists there.
fn copy_new(src: &Path, dst: &Path) -> Result<(), McError> {
    let meta = match std::fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(_) => return Ok(()), // the instance simply has no such folder
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)?.flatten() {
            copy_new(&e.path(), &dst.join(e.file_name()))?;
        }
    } else if !dst.exists() {
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cf_instance(root: &Path) -> PathBuf {
        let d = root.join("Vulkan Optimization");
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::create_dir_all(d.join("saves/World/region")).unwrap();
        std::fs::write(
            d.join("minecraftinstance.json"),
            r#"{"name":"Vulkan Optimization","gameVersion":"26.3","baseModLoader":{"name":"fabric-0.20.1-26.3"},"installedModpack":{"thumbnailUrl":"https://media.forgecdn.net/avatars/1/2.png"}}"#,
        )
        .unwrap();
        std::fs::write(d.join("mods/sodium.jar"), b"SODIUM").unwrap();
        std::fs::write(d.join("mods/private.jar"), b"PRIVATE").unwrap();
        std::fs::write(d.join("mods/old.jar.disabled"), b"OLD").unwrap();
        std::fs::write(d.join("saves/World/level.dat"), b"LEVEL").unwrap();
        std::fs::write(d.join("options.txt"), b"fov:90").unwrap();
        d
    }

    #[test]
    fn reads_version_loader_and_enabled_mods() {
        let t = tempfile::tempdir().unwrap();
        cf_instance(t.path());
        std::fs::create_dir_all(t.path().join("not-an-instance")).unwrap();
        let l = list(t.path());
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].mc.as_str(), l[0].loader, l[0].loader_version.as_deref(), l[0].mods), ("26.3", Loader::Fabric, Some("0.20.1"), 2));
        assert_eq!(l[0].thumb.as_deref(), Some("https://media.forgecdn.net/avatars/1/2.png"));
        assert_eq!(parse_loader("neoforge-21.1.77"), (Loader::NeoForge, Some("21.1.77".into())));
        assert_eq!(parse_loader("forge-47.2.0"), (Loader::Forge, Some("47.2.0".into())));
        assert_eq!(parse_loader(""), (Loader::Vanilla, None));
    }

    #[test]
    fn import_records_known_and_local_mods_and_copies_folders_without_touching_the_source() {
        let t = tempfile::tempdir().unwrap();
        let cf = cf_instance(t.path());
        let inst = t.path().join("profile");
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::write(inst.join("options.txt"), b"mine").unwrap();
        let sodium = sha512_of(&cf.join("mods/sodium.jar")).unwrap();
        import_with(&cf, &inst, |h| {
            assert_eq!(h.len(), 2);
            Ok(HashMap::from([(sodium.clone(), ("AANobbMI".to_string(), "v1".to_string()))]))
        })
        .unwrap();
        let idx = ModIndex::load(&inst);
        let mut ids: Vec<_> = idx.mods.iter().map(|m| m.project_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["AANobbMI", "dosya:private.jar"]);
        assert_eq!(std::fs::read(inst.join("mods/sodium.jar")).unwrap(), b"SODIUM");
        assert_eq!(std::fs::read(inst.join("saves/World/level.dat")).unwrap(), b"LEVEL");
        assert_eq!(std::fs::read(inst.join("options.txt")).unwrap(), b"mine"); // existing file kept
        assert!(cf.join("mods/sodium.jar").is_file() && cf.join("mods/old.jar.disabled").is_file());
    }

    #[test]
    fn a_failed_lookup_keeps_every_mod_as_a_local_file() {
        let t = tempfile::tempdir().unwrap();
        let cf = cf_instance(t.path());
        let inst = t.path().join("profile");
        std::fs::create_dir_all(&inst).unwrap();
        import_with(&cf, &inst, |_| Err(McError::Network("offline".into()))).unwrap();
        assert!(ModIndex::load(&inst).mods.iter().all(|m| m.project_id.starts_with("dosya:")));
    }
}
