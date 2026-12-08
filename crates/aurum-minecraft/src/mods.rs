//! Mod indeksi (`<instance>/.doki/mods.json`) ve geri alma.
//!
//! Geri alma düzeni: `<instance>/.doki/history/<unix>-<etiket>/` altında
//! - `mods.json`: o andaki indeksin kopyası (yoksa dosya da yok),
//! - `listing.json`: o anda `mods/` içindeki dosya adları (`.disabled` dahil),
//! - `jars/`: sonradan kaldırılan ya da değiştirilen jar dosyaları (silinmez,
//!   en yeni kayda taşınır; kayıt yoksa `kaldir` etiketli bir kayıt açılır).
//!
//! `undo_last`: eksik dosyaları (önce `.disabled` karşılığı yeniden adlandırılarak,
//! yoksa `jars/` içinden) geri koyar, listede olmayanları `.doki/trash/` içine taşır, `mods.json`
//! dosyasını yükler ve kullanılan kaydı siler. En yeni 10 kayıt tutulur.
//!
//! Başarısız değişiklikten sonra `undo_last` çağrılmalıdır (jar'ları geri koyar);
//! `discard_last` yalnızca hiçbir şey taşınmadıysa kullanılabilir, `jars/` doluysa
//! hata verir. Aynı adlı ikinci jar `jars/` yerine çöpe gider (ilk kopya, kayıt
//! anındaki durumdur).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::modrinth::ModFile;
use crate::McError;

const KEEP: usize = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ModEntry {
    pub project_id: String,
    pub version_id: String,
    pub file_name: String,
    pub sha512: String,
    pub enabled: bool,
    pub bundled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ModIndex {
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    #[serde(skip)]
    instance: PathBuf,
}

fn index_path(instance: &Path) -> PathBuf {
    instance.join(".doki").join("mods.json")
}

fn mods_dir(instance: &Path) -> PathBuf {
    instance.join("mods")
}

fn history_dir(instance: &Path) -> PathBuf {
    instance.join(".doki").join("history")
}

fn disk_name(e: &ModEntry) -> String {
    if e.enabled {
        e.file_name.clone()
    } else {
        format!("{}.disabled", e.file_name)
    }
}

/// (unix, yol) çiftleri, eskiden yeniye.
fn snapshots(instance: &Path) -> Vec<(u64, PathBuf)> {
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(history_dir(instance))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let t = n.split('-').next()?.parse().ok()?;
            Some((t, e.path()))
        })
        .collect();
    v.sort();
    v
}

/// İndirilen jar'ların bekleme klasörü (`mods/` dışında).
pub fn staging_dir(instance: &Path) -> PathBuf {
    instance.join(".doki").join("staging")
}

fn trash_dir(instance: &Path) -> PathBuf {
    instance.join(".doki").join("trash")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn ts_dirs(root: &Path) -> Vec<(u64, PathBuf)> {
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let t = n.split('-').next()?.parse().ok()?;
            Some((t, e.path()))
        })
        .collect();
    v.sort();
    v
}

fn prune(root: &Path) -> Result<(), McError> {
    let all = ts_dirs(root);
    for (_, p) in all.iter().take(all.len().saturating_sub(KEEP)) {
        std::fs::remove_dir_all(p)?;
    }
    Ok(())
}

pub fn snapshot(instance: &Path, label: &str) -> Result<(), McError> {
    let label: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let mut ts = now();
    // Aynı saniyede birden çok kayıt olursa sıra bozulmasın.
    if let Some((last, _)) = snapshots(instance).last() {
        if ts <= *last {
            ts = last + 1;
        }
    }
    let dir = history_dir(instance).join(format!("{ts}-{label}"));
    std::fs::create_dir_all(dir.join("jars"))?;
    let ip = index_path(instance);
    if ip.exists() {
        std::fs::copy(&ip, dir.join("mods.json"))?;
    }
    let mut names: Vec<String> = Vec::new();
    if mods_dir(instance).exists() {
        for e in std::fs::read_dir(mods_dir(instance))? {
            let e = e?;
            if e.path().is_file() {
                names.push(e.file_name().to_string_lossy().to_string());
            }
        }
    }
    names.sort();
    aurum_library::write_atomic(&dir.join("listing.json"), &to_json(&names)?)?;
    prune(&history_dir(instance))
}

fn to_json<T: Serialize>(v: &T) -> Result<Vec<u8>, McError> {
    serde_json::to_vec_pretty(v).map_err(|e| McError::Invalid(e.to_string()))
}

/// En yeni kaydı atar (hiçbir şey geri yüklemez). Bkz. modül yorumu.
pub fn discard_last(instance: &Path) -> Result<(), McError> {
    match snapshots(instance).pop() {
        Some((_, dir)) => {
            if std::fs::read_dir(dir.join("jars"))
                .map(|mut r| r.next().is_some())
                .unwrap_or(false)
            {
                return Err(McError::Invalid(
                    "the record contains moved jar files and cannot be discarded; use undo".into(),
                ));
            }
            Ok(std::fs::remove_dir_all(dir)?)
        }
        None => Ok(()),
    }
}

/// Bir mod dosyasını en yeni kaydın `jars/` klasörüne taşır (silmez).
fn stash(instance: &Path, file: &Path) -> Result<(), McError> {
    if !file.exists() {
        return Ok(());
    }
    let (_, dir) = snapshots(instance)
        .pop()
        .ok_or_else(|| McError::Invalid("no record was taken before the mod change".into()))?;
    let jars = dir.join("jars");
    std::fs::create_dir_all(&jars)?;
    let name = file.file_name().expect("dosya adı").to_string_lossy().to_string();
    let target = jars.join(&name);
    // İlk kopya kayıt anındaki durumdur; sonrakiler çöpe gider.
    if target.exists() {
        return to_trash(instance, file);
    }
    std::fs::rename(file, target)?;
    Ok(())
}

fn to_trash(instance: &Path, p: &Path) -> Result<(), McError> {
    let trash = trash_dir(instance).join(now().to_string());
    std::fs::create_dir_all(&trash)?;
    let name = p.file_name().expect("dosya adı").to_string_lossy().to_string();
    let mut t = trash.join(&name);
    let mut n = 1;
    while t.exists() {
        t = trash.join(format!("{n}.{name}"));
        n += 1;
    }
    std::fs::rename(p, t)?;
    Ok(())
}

pub fn undo_last(instance: &Path) -> Result<(), McError> {
    let (_, dir) = snapshots(instance)
        .pop()
        .ok_or_else(|| McError::NotFound("no record to undo".into()))?;
    let listing: Vec<String> = serde_json::from_slice(&std::fs::read(dir.join("listing.json"))?)
        .map_err(|e| McError::Invalid(format!("could not read record: {e}")))?;
    let mods = mods_dir(instance);
    let alt_of = |name: &str| match name.strip_suffix(".disabled") {
        Some(base) => mods.join(base),
        None => mods.join(format!("{name}.disabled")),
    };
    // 1) Doğrula: hiçbir şeye dokunmadan.
    for name in &listing {
        let ok = dir.join("jars").join(name).exists()
            || mods.join(name).exists()
            || alt_of(name).exists();
        if !ok {
            return Err(McError::Invalid(format!(
                "could not undo, file {name} not found; record kept"
            )));
        }
    }
    std::fs::create_dir_all(&mods)?;
    let to_trash = |p: &Path| to_trash(instance, p);
    // 2) Geri koy.
    for name in &listing {
        let target = mods.join(name);
        let saved = dir.join("jars").join(name);
        if saved.exists() {
            if target.exists() {
                to_trash(&target)?;
            }
            std::fs::rename(saved, target)?;
        } else if !target.exists() {
            std::fs::rename(alt_of(name), target)?;
        }
    }
    // 3) Kayıttan sonra gelenleri çöpe taşı.
    for e in std::fs::read_dir(&mods)? {
        let e = e?;
        let n = e.file_name().to_string_lossy().to_string();
        if e.path().is_file() && !listing.contains(&n) {
            to_trash(&e.path())?;
        }
    }
    // Kullanılmayan kalan jar'lar da çöpe gider, kayıtla birlikte silinmez.
    for e in std::fs::read_dir(dir.join("jars"))? {
        to_trash(&e?.path())?;
    }
    prune(&trash_dir(instance))?;
    let ip = index_path(instance);
    let saved = dir.join("mods.json");
    if saved.exists() {
        if let Some(p) = ip.parent() {
            std::fs::create_dir_all(p)?;
        }
        aurum_library::write_atomic(&ip, &std::fs::read(saved)?)?;
    } else if ip.exists() {
        std::fs::remove_file(&ip)?;
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

impl ModIndex {
    /// Eksik ya da bozuk dosya -> boş indeks.
    pub fn load(instance: &Path) -> Self {
        let mut idx: ModIndex = std::fs::read(index_path(instance))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        idx.instance = instance.to_path_buf();
        idx
    }

    pub fn save(&self, instance: &Path) -> Result<(), McError> {
        let p = index_path(instance);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        aurum_library::write_atomic(&p, &to_json(self)?)?;
        Ok(())
    }

    /// `staging_dir` içindeki jar'ları `mods/` içine yerleştirir. Çakışan eski
    /// jar'lar (aynı ad, `.disabled` hâli, eski sürüm) önce kayda taşınır;
    /// `mods/` içindeki hiçbir jar'ın üzerine yazılmaz. Önce `snapshot` gerekir.
    /// Aynı `project_id` varsa girdi değiştirilir. İndeksi diske yazar.
    pub fn add(&mut self, files: Vec<ModFile>, bundled: bool) -> Result<(), McError> {
        let staging = staging_dir(&self.instance);
        for f in &files {
            if !staging.join(&f.file_name).is_file() {
                return Err(McError::Invalid(format!("{} has not been downloaded", f.file_name)));
            }
        }
        let mods = mods_dir(&self.instance);
        std::fs::create_dir_all(&mods)?;
        for f in files {
            if let Some(i) = self.mods.iter().position(|m| m.project_id == f.project_id) {
                let old = self.mods.remove(i);
                stash(&self.instance, &mods.join(disk_name(&old)))?;
            }
            stash(&self.instance, &mods.join(&f.file_name))?;
            stash(&self.instance, &mods.join(format!("{}.disabled", f.file_name)))?;
            std::fs::rename(staging.join(&f.file_name), mods.join(&f.file_name))?;
            self.mods.push(ModEntry {
                project_id: f.project_id,
                version_id: f.version_id,
                file_name: f.file_name,
                sha512: f.sha512,
                enabled: true,
                bundled,
            });
        }
        self.save(&self.instance)
    }

    pub fn set_enabled(&mut self, instance: &Path, project_id: &str, on: bool) -> Result<(), McError> {
        let e = self
            .mods
            .iter_mut()
            .find(|m| m.project_id == project_id)
            .ok_or_else(|| McError::NotFound(format!("{project_id} is not installed")))?;
        if e.enabled != on {
            let from = mods_dir(instance).join(disk_name(e));
            e.enabled = on;
            let to = mods_dir(instance).join(disk_name(e));
            if from.exists() {
                std::fs::rename(from, to)?;
            }
        }
        self.save(instance)
    }

    pub fn remove(&mut self, instance: &Path, project_id: &str) -> Result<(), McError> {
        let i = self
            .mods
            .iter()
            .position(|m| m.project_id == project_id)
            .ok_or_else(|| McError::NotFound(format!("{project_id} is not installed")))?;
        if self.mods[i].bundled {
            return Err(McError::Invalid(
                "A mod that came with the modpack cannot be removed, only disabled".into(),
            ));
        }
        let e = self.mods.remove(i);
        stash(instance, &mods_dir(instance).join(disk_name(&e)))?;
        self.save(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modrinth::ModFile;
    use std::fs;

    fn mf(id: &str, name: &str) -> ModFile {
        ModFile { project_id: id.into(), version_id: "v".into(), file_name: name.into(), url: String::new(), sha512: "h".into(), size: 1 }
    }

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().to_path_buf();
        fs::create_dir_all(inst.join("mods")).unwrap();
        (d, inst)
    }

    fn install(idx: &mut ModIndex, inst: &Path, id: &str, name: &str, content: &str, bundled: bool) {
        fs::create_dir_all(staging_dir(inst)).unwrap();
        fs::write(staging_dir(inst).join(name), content).unwrap();
        idx.add(vec![mf(id, name)], bundled).unwrap();
    }

    fn read(inst: &Path, n: &str) -> Vec<u8> {
        fs::read(inst.join("mods").join(n)).unwrap()
    }

    #[test]
    fn toggle_renames_file() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        idx.set_enabled(&inst, "a", false).unwrap();
        assert!(inst.join("mods/a.jar.disabled").exists() && !inst.join("mods/a.jar").exists());
        assert!(!ModIndex::load(&inst).mods[0].enabled);
        idx.set_enabled(&inst, "a", true).unwrap();
        assert!(inst.join("mods/a.jar").exists());
    }

    #[test]
    fn bundled_cannot_be_removed() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", true);
        assert!(matches!(idx.remove(&inst, "a"), Err(crate::McError::Invalid(_))));
        assert!(inst.join("mods/a.jar").exists());
    }

    #[test]
    fn add_without_staged_file_fails_and_changes_nothing() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        assert!(matches!(idx.add(vec![mf("a", "a.jar")], false), Err(McError::Invalid(_))));
        assert!(idx.mods.is_empty());
    }

    #[test]
    fn stash_without_snapshot_is_error() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        assert!(matches!(idx.remove(&inst, "a"), Err(McError::Invalid(_))));
        assert!(inst.join("mods/a.jar").exists());
    }

    #[test]
    fn undo_restores_previous_mods() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        snapshot(&inst, "kur").unwrap();
        install(&mut idx, &inst, "b", "b.jar", "B", false);
        idx.remove(&inst, "a").unwrap();
        assert!(!inst.join("mods/a.jar").exists());
        undo_last(&inst).unwrap();
        assert_eq!(read(&inst, "a.jar"), b"A");
        assert!(!inst.join("mods/b.jar").exists());
        let l = ModIndex::load(&inst);
        assert_eq!(l.mods.len(), 1);
        assert_eq!(l.mods[0].project_id, "a");
    }

    #[test]
    fn undo_after_renamed_replacement() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a-1.jar", "OLD", false);
        snapshot(&inst, "up").unwrap();
        install(&mut idx, &inst, "a", "a-2.jar", "NEW", false);
        assert!(!inst.join("mods/a-1.jar").exists());
        undo_last(&inst).unwrap();
        assert_eq!(read(&inst, "a-1.jar"), b"OLD");
        assert!(!inst.join("mods/a-2.jar").exists());
        assert_eq!(ModIndex::load(&inst).mods[0].file_name, "a-1.jar");
    }

    #[test]
    fn undo_after_same_name_replacement_restores_bytes() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "OLD", false);
        snapshot(&inst, "up").unwrap();
        install(&mut idx, &inst, "a", "a.jar", "NEW", false);
        assert_eq!(read(&inst, "a.jar"), b"NEW");
        undo_last(&inst).unwrap();
        assert_eq!(read(&inst, "a.jar"), b"OLD");
        // yeni jar çöpe taşındı, silinmedi
        let t = ts_dirs(&trash_dir(&inst).parent().unwrap().join("trash"));
        assert_eq!(fs::read(t[0].1.join("a.jar")).unwrap(), b"NEW");
    }

    #[test]
    fn undo_after_removing_disabled_mod() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        idx.set_enabled(&inst, "a", false).unwrap();
        snapshot(&inst, "rm").unwrap();
        idx.remove(&inst, "a").unwrap();
        undo_last(&inst).unwrap();
        assert_eq!(read(&inst, "a.jar.disabled"), b"A");
        assert!(!ModIndex::load(&inst).mods[0].enabled);
    }

    #[test]
    fn undo_reverts_toggle_and_prunes_to_ten() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        snapshot(&inst, "t").unwrap();
        idx.set_enabled(&inst, "a", false).unwrap();
        undo_last(&inst).unwrap();
        assert!(inst.join("mods/a.jar").exists());
        assert!(ModIndex::load(&inst).mods[0].enabled);
        for _ in 0..13 {
            snapshot(&inst, "x").unwrap();
        }
        assert_eq!(fs::read_dir(inst.join(".doki/history")).unwrap().count(), 10);
    }

    #[test]
    fn undo_with_missing_listed_file_errors_and_keeps_snapshot() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        snapshot(&inst, "t").unwrap();
        fs::remove_file(inst.join("mods/a.jar")).unwrap();
        fs::write(inst.join("mods/z.jar"), "Z").unwrap();
        assert!(matches!(undo_last(&inst), Err(McError::Invalid(_))));
        assert_eq!(snapshots(&inst).len(), 1);
        assert!(inst.join("mods/z.jar").exists());
    }

    #[test]
    fn undo_moves_post_snapshot_jars_to_trash() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        snapshot(&inst, "t").unwrap();
        install(&mut idx, &inst, "b", "b.jar", "B", false);
        undo_last(&inst).unwrap();
        assert!(!inst.join("mods/b.jar").exists());
        let t = ts_dirs(&trash_dir(&inst));
        assert_eq!(fs::read(t[0].1.join("b.jar")).unwrap(), b"B");
    }

    #[test]
    fn discard_last_drops_newest_snapshot_only() {
        let (_d, inst) = setup();
        snapshot(&inst, "one").unwrap();
        snapshot(&inst, "two").unwrap();
        discard_last(&inst).unwrap();
        let s = snapshots(&inst);
        assert_eq!(s.len(), 1);
        assert!(s[0].1.to_string_lossy().ends_with("-one"));
    }

    #[test]
    fn discard_last_refuses_when_jars_were_stashed() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "A", false);
        snapshot(&inst, "t").unwrap();
        idx.remove(&inst, "a").unwrap();
        assert!(matches!(discard_last(&inst), Err(McError::Invalid(_))));
        let (_, d) = snapshots(&inst).pop().unwrap();
        assert_eq!(fs::read(d.join("jars/a.jar")).unwrap(), b"A");
    }

    #[test]
    fn two_same_name_replacements_undo_to_original() {
        let (_d, inst) = setup();
        let mut idx = ModIndex::load(&inst);
        install(&mut idx, &inst, "a", "a.jar", "ORIG", false);
        snapshot(&inst, "t").unwrap();
        install(&mut idx, &inst, "a", "a.jar", "MID", false);
        install(&mut idx, &inst, "a", "a.jar", "LAST", false);
        undo_last(&inst).unwrap();
        assert_eq!(read(&inst, "a.jar"), b"ORIG");
        let mut seen: Vec<Vec<u8>> = Vec::new();
        for (_, d) in ts_dirs(&trash_dir(&inst)) {
            for e in fs::read_dir(d).unwrap() {
                seen.push(fs::read(e.unwrap().path()).unwrap());
            }
        }
        assert!(seen.contains(&b"MID".to_vec()) && seen.contains(&b"LAST".to_vec()));
    }
}
