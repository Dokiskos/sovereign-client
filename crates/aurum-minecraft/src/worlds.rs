//! A profile's single-player worlds (`saves/`) and their zip backups (`.doki/backups/`).
//! Nothing here deletes a world: restoring moves the current one to `.doki/trash/` after backing it up.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::McError;

/// Backups kept per world; older ones are removed when a new one is made.
pub const KEEP: usize = 5;

#[derive(Serialize, Debug, PartialEq)]
pub struct World {
    pub folder: String,
    /// unix seconds, from `level.dat`
    pub last_played: Option<u64>,
    pub size: u64,
    pub backups: Vec<Backup>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Backup {
    pub file: String,
    /// unix seconds
    pub time: u64,
    pub size: u64,
}

fn saves(instance: &Path) -> PathBuf {
    instance.join("saves")
}

fn backups_dir(instance: &Path) -> PathBuf {
    instance.join(".doki").join("backups")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A world folder or backup file name: one plain path component.
fn check_name(name: &str) -> Result<(), McError> {
    let bad = name.is_empty() || name.contains(['/', '\\', ':']) || name == "." || name == ".." || name.starts_with('.');
    if bad {
        return Err(McError::Invalid("Invalid world name".into()));
    }
    Ok(())
}

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            _ => e.metadata().map(|m| m.len()).unwrap_or(0),
        })
        .sum()
}

fn modified(p: &Path) -> Option<u64> {
    p.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Backups of `folder`, newest first. Name: `<folder>-<unix>.zip`.
fn backups_of(instance: &Path, folder: &str) -> Vec<Backup> {
    let prefix = format!("{folder}-");
    let mut v: Vec<Backup> = std::fs::read_dir(backups_dir(instance))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let time = file.strip_prefix(&prefix)?.strip_suffix(".zip")?.parse().ok()?;
            Some(Backup { size: e.metadata().map(|m| m.len()).unwrap_or(0), file, time })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.time));
    v
}

/// Every world (a `saves` folder with `level.dat`), most recently played first.
pub fn list(instance: &Path) -> Vec<World> {
    let mut v: Vec<World> = std::fs::read_dir(saves(instance))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("level.dat").is_file())
        .map(|e| {
            let folder = e.file_name().to_string_lossy().into_owned();
            World {
                last_played: modified(&e.path().join("level.dat")),
                size: dir_size(&e.path()),
                backups: backups_of(instance, &folder),
                folder,
            }
        })
        .collect();
    v.sort_by_key(|w| std::cmp::Reverse(w.last_played));
    v
}

fn add_dir(z: &mut zip::ZipWriter<std::fs::File>, root: &Path, dir: &Path) -> Result<(), McError> {
    for e in std::fs::read_dir(dir)?.flatten() {
        let p = e.path();
        let rel = p.strip_prefix(root).map_err(|e| McError::Invalid(e.to_string()))?.to_string_lossy().replace('\\', "/");
        if e.file_type()?.is_dir() {
            add_dir(z, root, &p)?;
        } else if rel != "session.lock" {
            // session.lock is held open by a running game and means nothing in a copy.
            z.start_file(rel, zip::write::SimpleFileOptions::default()).map_err(|e| McError::Invalid(e.to_string()))?;
            let mut f = std::fs::File::open(&p)?;
            std::io::copy(&mut f, z)?;
        }
    }
    Ok(())
}

/// Zips the world into `.doki/backups`, then keeps only the newest `KEEP`.
pub fn backup(instance: &Path, folder: &str) -> Result<Backup, McError> {
    check_name(folder)?;
    let world = saves(instance).join(folder);
    if !world.join("level.dat").is_file() {
        return Err(McError::NotFound("World not found".into()));
    }
    let dir = backups_dir(instance);
    std::fs::create_dir_all(&dir)?;
    // Two backups in the same second would share a name: the later one waits for the next free second.
    let mut time = now();
    while dir.join(format!("{folder}-{time}.zip")).exists() {
        time += 1;
    }
    let file = format!("{folder}-{time}.zip");
    let part = dir.join(format!("{file}.part"));
    let mut z = zip::ZipWriter::new(std::fs::File::create(&part)?);
    let res = add_dir(&mut z, &world, &world).and_then(|_| z.finish().map(drop).map_err(|e| McError::Invalid(e.to_string())));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dir.join(&file))?;
    for old in backups_of(instance, folder).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(dir.join(old.file));
    }
    let size = dir.join(&file).metadata().map(|m| m.len()).unwrap_or(0);
    Ok(Backup { file, time, size })
}

/// Puts a backup back. The current world is backed up first and then moved to `.doki/trash`,
/// so restoring can itself be undone.
pub fn restore(instance: &Path, folder: &str, file: &str) -> Result<(), McError> {
    check_name(folder)?;
    check_name(file)?;
    if !backups_of(instance, folder).iter().any(|b| b.file == file) {
        return Err(McError::NotFound("Backup not found".into()));
    }
    let world = saves(instance).join(folder);
    // Unpacked beside the world first: a broken zip never touches the world.
    let fresh = saves(instance).join(format!(".restore-{folder}-{}", now()));
    let res = unzip(&backups_dir(instance).join(file), &fresh);
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(e);
    }
    if world.exists() {
        if world.join("level.dat").is_file() {
            backup(instance, folder)?;
        }
        let trash = instance.join(".doki").join("trash");
        std::fs::create_dir_all(&trash)?;
        std::fs::rename(&world, trash.join(format!("{folder}-{}", now())))?;
    }
    std::fs::rename(&fresh, &world)?;
    Ok(())
}

fn unzip(zip_path: &Path, to: &Path) -> Result<(), McError> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip_path)?).map_err(|e| McError::Invalid(e.to_string()))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| McError::Invalid(e.to_string()))?;
        // enclosed_name refuses `..` and absolute paths.
        let Some(rel) = f.enclosed_name() else { return Err(McError::Invalid("Unsafe path in backup".into())) };
        let out = to.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        std::fs::File::create(&out)?.write_all(&data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(inst: &Path, name: &str, body: &[u8]) {
        let w = inst.join("saves").join(name);
        std::fs::create_dir_all(w.join("region")).unwrap();
        std::fs::write(w.join("level.dat"), body).unwrap();
        std::fs::write(w.join("region/r.0.0.mca"), body).unwrap();
        std::fs::write(w.join("session.lock"), b"lock").unwrap();
    }

    #[test]
    fn backup_restore_round_trip_keeps_the_replaced_world() {
        let t = tempfile::tempdir().unwrap();
        let inst = t.path();
        world(inst, "Home", b"v1");
        let b = backup(inst, "Home").unwrap();
        // Play on: the world changes.
        std::fs::write(inst.join("saves/Home/level.dat"), b"v2").unwrap();
        restore(inst, "Home", &b.file).unwrap();
        assert_eq!(std::fs::read(inst.join("saves/Home/level.dat")).unwrap(), b"v1");
        assert_eq!(std::fs::read(inst.join("saves/Home/region/r.0.0.mca")).unwrap(), b"v1");
        assert!(!inst.join("saves/Home/session.lock").exists());
        // The v2 world is in the trash and also got a backup of its own.
        let trashed = std::fs::read_dir(inst.join(".doki/trash")).unwrap().count();
        assert_eq!(trashed, 1);
        assert_eq!(list(inst)[0].backups.len(), 2);
    }

    #[test]
    fn only_the_newest_backups_are_kept() {
        let t = tempfile::tempdir().unwrap();
        world(t.path(), "W", b"x");
        for _ in 0..KEEP + 2 {
            backup(t.path(), "W").unwrap();
        }
        assert_eq!(list(t.path())[0].backups.len(), KEEP);
    }

    #[test]
    fn names_that_leave_the_folder_are_refused() {
        let t = tempfile::tempdir().unwrap();
        for bad in ["..", "../x", "a\\b", ".doki", ""] {
            assert!(backup(t.path(), bad).is_err(), "{bad}");
        }
        world(t.path(), "W", b"x");
        assert!(restore(t.path(), "W", "../../evil.zip").is_err());
        assert!(restore(t.path(), "W", "W-1.zip").is_err()); // not an existing backup
    }
}
