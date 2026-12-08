//! Resource packs and shader packs from Modrinth: one file each, no dependencies, kept in
//! `resourcepacks/` and `shaderpacks/`. Only files we put there are listed or removed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::modrinth::{check_file_name, ModFile};
use crate::McError;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PackKind {
    ResourcePack,
    Shader,
}

impl PackKind {
    /// The Modrinth project type: "resourcepack" or "shader".
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "resourcepack" => Some(Self::ResourcePack),
            "shader" => Some(Self::Shader),
            _ => None,
        }
    }

    pub fn dir(self, instance: &Path) -> PathBuf {
        instance.join(match self {
            Self::ResourcePack => "resourcepacks",
            Self::Shader => "shaderpacks",
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PackEntry {
    pub project_id: String,
    pub kind: PackKind,
    pub title: String,
    pub file_name: String,
}

fn index_path(instance: &Path) -> PathBuf {
    instance.join(".doki").join("packs.json")
}

/// Packs we installed whose file is still there (a pack the user deleted by hand drops out).
pub fn list(instance: &Path) -> Vec<PackEntry> {
    let all: Vec<PackEntry> =
        std::fs::read(index_path(instance)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.into_iter().filter(|p| p.kind.dir(instance).join(&p.file_name).is_file()).collect()
}

fn save(instance: &Path, packs: &[PackEntry]) -> Result<(), McError> {
    let p = index_path(instance);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let json = serde_json::to_vec_pretty(packs).map_err(|e| McError::Invalid(e.to_string()))?;
    aurum_library::write_atomic(&p, &json)?;
    Ok(())
}

/// Downloads `file` with `fetch` into the pack folder and records it. Refuses a name that is
/// already taken by a file we did not install, so a user's own pack is never overwritten.
pub fn install(
    instance: &Path,
    kind: PackKind,
    title: &str,
    file: &ModFile,
    fetch: impl FnOnce(&ModFile, &Path) -> Result<PathBuf, McError>,
) -> Result<Vec<PackEntry>, McError> {
    check_file_name(&file.file_name)?;
    let dir = kind.dir(instance);
    let mut packs = list(instance);
    let ours = packs.iter().any(|p| p.kind == kind && p.file_name == file.file_name);
    if !ours && dir.join(&file.file_name).exists() {
        return Err(McError::Invalid(format!("{} is already in the {} folder", file.file_name, kind_label(kind))));
    }
    fetch(file, &dir)?;
    // Another version of the same project: drop its old file once the new one is in place.
    if let Some(old) = packs.iter().position(|p| p.project_id == file.project_id) {
        let old = packs.remove(old);
        if old.file_name != file.file_name {
            let _ = std::fs::remove_file(old.kind.dir(instance).join(&old.file_name));
        }
    }
    packs.retain(|p| !(p.kind == kind && p.file_name == file.file_name));
    packs.push(PackEntry { project_id: file.project_id.clone(), kind, title: title.to_string(), file_name: file.file_name.clone() });
    save(instance, &packs)?;
    Ok(packs)
}

/// Deletes a pack we installed; unknown ids change nothing.
pub fn remove(instance: &Path, project_id: &str) -> Result<Vec<PackEntry>, McError> {
    let mut packs = list(instance);
    if let Some(i) = packs.iter().position(|p| p.project_id == project_id) {
        let p = packs.remove(i);
        let path = p.kind.dir(instance).join(&p.file_name);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        save(instance, &packs)?;
    }
    Ok(packs)
}

fn kind_label(k: PackKind) -> &'static str {
    match k {
        PackKind::ResourcePack => "resource packs",
        PackKind::Shader => "shaders",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(pid: &str, name: &str) -> ModFile {
        ModFile { project_id: pid.into(), version_id: "v".into(), file_name: name.into(), url: "u".into(), sha512: "h".into(), size: 1 }
    }

    fn fake(f: &ModFile, dir: &Path) -> Result<PathBuf, McError> {
        std::fs::create_dir_all(dir)?;
        let p = dir.join(&f.file_name);
        std::fs::write(&p, b"zip")?;
        Ok(p)
    }

    #[test]
    fn install_list_update_and_remove() {
        let t = tempfile::tempdir().unwrap();
        let i = t.path();
        install(i, PackKind::Shader, "Complementary", &file("C", "comp-1.zip"), fake).unwrap();
        install(i, PackKind::ResourcePack, "Faithful", &file("F", "faithful.zip"), fake).unwrap();
        assert!(i.join("shaderpacks/comp-1.zip").is_file() && i.join("resourcepacks/faithful.zip").is_file());
        // A newer version replaces the old file.
        let l = install(i, PackKind::Shader, "Complementary", &file("C", "comp-2.zip"), fake).unwrap();
        assert!(!i.join("shaderpacks/comp-1.zip").exists());
        assert_eq!(l.iter().filter(|p| p.project_id == "C").count(), 1);
        let l = remove(i, "F").unwrap();
        assert!(!i.join("resourcepacks/faithful.zip").exists());
        assert_eq!(l.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>(), ["comp-2.zip"]);
        assert_eq!(list(i), l);
    }

    #[test]
    fn a_users_own_file_is_never_overwritten() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("resourcepacks");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mine.zip"), b"user").unwrap();
        let e = install(t.path(), PackKind::ResourcePack, "X", &file("X", "mine.zip"), fake).unwrap_err();
        assert!(e.to_string().contains("already in the resource packs folder"), "{e}");
        assert_eq!(std::fs::read(dir.join("mine.zip")).unwrap(), b"user");
        assert!(list(t.path()).is_empty());
    }

    #[test]
    fn bad_names_and_kinds_are_refused() {
        let t = tempfile::tempdir().unwrap();
        assert!(install(t.path(), PackKind::Shader, "X", &file("X", "../evil.zip"), fake).is_err());
        assert_eq!(PackKind::parse("mod"), None);
        assert_eq!(PackKind::parse("shader"), Some(PackKind::Shader));
    }
}
