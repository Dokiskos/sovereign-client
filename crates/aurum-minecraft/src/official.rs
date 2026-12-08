use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Map, Value};

use crate::{McError, McProfile};

/// Bridge to the official Minecraft Launcher's `launcher_profiles.json`.
pub struct Official {
    pub dot_minecraft: PathBuf,
}

pub fn profile_key(id: &str) -> String {
    format!("doki-{id}")
}

/// Suggested `-Xmx` in MB for a machine with `total_mb` memory and `mod_count` mods.
pub fn auto_ram_mb(total_mb: u64, mod_count: usize) -> u32 {
    let base: u64 = match total_mb {
        0..=8191 => 2048,
        8192..=16383 => 4096,
        _ => 6144,
    };
    let bonus = if mod_count > 100 { 2048 } else { 0 };
    (base + bonus).min(total_mb / 2).max(1024) as u32
}

const FILE: &str = "launcher_profiles.json";

/// Held around every read-modify-write of the launcher file and around Forge/NeoForge installers
/// (which write it too), so neither can lose the other's change.
static LAUNCHER_FILE: Mutex<()> = Mutex::new(());

/// The official launcher's default GC flags, ahead of the memory flags.
pub const DEFAULT_JVM: &str = "-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 \
     -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M -XX:+ParallelRefProcEnabled \
     -XX:+DisableExplicitGC -XX:MaxTenuringThreshold=1";

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    LAUNCHER_FILE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Official {
    /// `%APPDATA%\.minecraft`; `None` when APPDATA is unset.
    pub fn default_windows() -> Option<Self> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(Self { dot_minecraft: PathBuf::from(appdata).join(".minecraft") })
    }

    fn file(&self) -> PathBuf {
        self.dot_minecraft.join(FILE)
    }

    /// Reads the launcher file. Missing -> `None`; unparsable -> `Invalid` (never written over).
    fn read(&self) -> Result<Option<Value>, McError> {
        match std::fs::read(self.file()) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| McError::Invalid(format!("could not read {FILE}: {e}"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// One-time backup of the original file; never overwrites an existing backup.
    pub(crate) fn backup_once(&self) -> Result<(), McError> {
        let src = self.file();
        let bak = self.dot_minecraft.join(format!("{FILE}.doki-bak"));
        if src.exists() && !bak.exists() {
            std::fs::copy(&src, &bak)?;
        }
        Ok(())
    }

    fn write(&self, v: &Value) -> Result<(), McError> {
        std::fs::create_dir_all(&self.dot_minecraft)?;
        let bytes = serde_json::to_vec_pretty(v).map_err(|e| McError::Invalid(e.to_string()))?;
        aurum_library::write_atomic(&self.file(), &bytes)?;
        Ok(())
    }

    pub fn upsert_profile(&self, p: &McProfile, game_dir: &Path, now_iso: &str) -> Result<(), McError> {
        let _lock = lock();
        let mut root = self.read()?.unwrap_or_else(|| json!({"profiles": {}, "version": 3}));
        let obj = root.as_object_mut().ok_or_else(|| McError::Invalid(format!("{FILE} is not an object")))?;
        let profiles = obj
            .entry("profiles")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(|| McError::Invalid("profiles is not an object".into()))?;

        let key = profile_key(&p.id);
        let created = profiles.get(&key).and_then(|e| e.get("created")).cloned().unwrap_or_else(|| json!(now_iso));
        let ram = p.ram_mb.filter(|&r| r > 0).unwrap_or(2048);
        let mut java_args = format!("{DEFAULT_JVM} -Xmx{ram}M -Xms{}M", ram / 2);
        if let Some(extra) = p.jvm_args.as_deref().filter(|s| !s.trim().is_empty()) {
            java_args.push(' ');
            java_args.push_str(extra.trim());
        }
        let mut e = Map::new();
        e.insert("name".into(), json!(format!("Sovereign · {}", p.name)));
        e.insert("type".into(), json!("custom"));
        if let Some(v) = &p.launcher_version_id {
            e.insert("lastVersionId".into(), json!(v));
        }
        e.insert("gameDir".into(), json!(game_dir.to_string_lossy()));
        e.insert("javaArgs".into(), json!(java_args));
        if let Some((w, h)) = p.resolution {
            e.insert("resolution".into(), json!({"width": w, "height": h}));
        }
        e.insert("icon".into(), json!("Furnace"));
        e.insert("created".into(), created);
        e.insert("lastUsed".into(), json!(now_iso));
        profiles.insert(key, Value::Object(e));

        self.backup_once()?;
        self.write(&root)
    }

    pub fn remove_profile(&self, id: &str) -> Result<(), McError> {
        let _lock = lock();
        let Some(mut root) = self.read()? else { return Ok(()) };
        let removed = root
            .get_mut("profiles")
            .and_then(Value::as_object_mut)
            .and_then(|m| m.remove(&profile_key(id)))
            .is_some();
        if !removed {
            return Ok(());
        }
        self.backup_once()?;
        self.write(&root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Loader, ProfileKind};

    fn prof(id: &str) -> McProfile {
        McProfile {
            id: id.into(),
            name: "Deneme".into(),
            kind: ProfileKind::Custom,
            from_modpack: None,
            pack_origin: None,
            mc_version: "1.21.1".into(),
            loader: Loader::Fabric,
            loader_version: None,
            created: 0,
            last_played: None,
            art: None,
            ram_mb: Some(4096),
            jvm_args: Some("-Xss1M".into()),
            resolution: Some((1280, 720)),
            launcher_version_id: Some("fabric-loader-0.16.0-1.21.1".into()),
        }
    }

    fn setup() -> (tempfile::TempDir, Official) {
        let dir = tempfile::tempdir().unwrap();
        let o = Official { dot_minecraft: dir.path().to_path_buf() };
        (dir, o)
    }

    fn read(o: &Official) -> Value {
        serde_json::from_slice(&std::fs::read(o.dot_minecraft.join("launcher_profiles.json")).unwrap()).unwrap()
    }

    #[test]
    fn upsert_keeps_unknown_fields() {
        let (_d, o) = setup();
        std::fs::write(
            o.dot_minecraft.join("launcher_profiles.json"),
            r#"{"settings":{"crashAssistance":true},"clientToken":"abc","profiles":{"other":{"name":"x"}},"version":3}"#,
        )
        .unwrap();
        o.upsert_profile(&prof("p1"), Path::new(r"C:\g"), "2026-01-01T00:00:00.000Z").unwrap();
        let v = read(&o);
        assert_eq!(v["settings"]["crashAssistance"], true);
        assert_eq!(v["clientToken"], "abc");
        assert_eq!(v["profiles"]["other"]["name"], "x");
        let e = &v["profiles"]["doki-p1"];
        assert_eq!(e["name"], "Sovereign · Deneme");
        assert_eq!(e["type"], "custom");
        assert_eq!(e["lastVersionId"], "fabric-loader-0.16.0-1.21.1");
        assert_eq!(
            e["javaArgs"],
            "-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 \
             -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M -XX:+ParallelRefProcEnabled -XX:+DisableExplicitGC \
             -XX:MaxTenuringThreshold=1 -Xmx4096M -Xms2048M -Xss1M"
        );
        assert_eq!(e["resolution"], json!({"width":1280,"height":720}));
        assert_eq!(e["icon"], "Furnace");
        assert!(o.dot_minecraft.join("launcher_profiles.json.doki-bak").exists());
    }

    #[test]
    fn upsert_is_idempotent_and_refreshes_last_used() {
        let (_d, o) = setup();
        o.upsert_profile(&prof("p1"), Path::new("g"), "T1").unwrap();
        o.upsert_profile(&prof("p1"), Path::new("g"), "T2").unwrap();
        let v = read(&o);
        assert_eq!(v["profiles"].as_object().unwrap().len(), 1);
        assert_eq!(v["profiles"]["doki-p1"]["created"], "T1");
        assert_eq!(v["profiles"]["doki-p1"]["lastUsed"], "T2");
        assert_eq!(v["version"], 3);
    }

    #[test]
    fn malformed_file_is_not_overwritten() {
        let (_d, o) = setup();
        let f = o.dot_minecraft.join("launcher_profiles.json");
        std::fs::write(&f, "{x").unwrap();
        let r = o.upsert_profile(&prof("p1"), Path::new("g"), "T");
        assert!(matches!(r, Err(McError::Invalid(_))));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{x");
    }

    #[test]
    fn unicode_game_dir_round_trips() {
        let (_d, o) = setup();
        let gd = r"C:\Users\Çağrı Ş\AppData\Roaming\Doki Launcher\minecraft\instances\p1";
        o.upsert_profile(&prof("p1"), Path::new(gd), "T").unwrap();
        assert_eq!(read(&o)["profiles"]["doki-p1"]["gameDir"], gd);
    }

    #[test]
    fn remove_deletes_only_ours() {
        let (_d, o) = setup();
        std::fs::write(
            o.dot_minecraft.join("launcher_profiles.json"),
            r#"{"profiles":{"other":{"name":"x"}},"version":3}"#,
        )
        .unwrap();
        o.upsert_profile(&prof("p1"), Path::new("g"), "T").unwrap();
        o.remove_profile("p1").unwrap();
        let v = read(&o);
        assert!(v["profiles"].get("doki-p1").is_none());
        assert_eq!(v["profiles"]["other"]["name"], "x");
        o.remove_profile("nope").unwrap();
    }

    #[test]
    fn auto_ram_rules() {
        assert_eq!(auto_ram_mb(8000, 10), 2048);
        assert_eq!(auto_ram_mb(16000, 10), 4096);
        assert_eq!(auto_ram_mb(32768, 150), 8192);
        assert_eq!(auto_ram_mb(6000, 150), 3000);
        // Never below 1 GB, even on a tiny or unknown (0) memory size.
        assert_eq!(auto_ram_mb(1500, 0), 1024);
        assert_eq!(auto_ram_mb(0, 0), 1024);
    }

    #[test]
    fn zero_ram_means_automatic_default() {
        let (_d, o) = setup();
        let mut p = prof("p1");
        (p.ram_mb, p.jvm_args) = (Some(0), None);
        o.upsert_profile(&p, Path::new("g"), "T").unwrap();
        assert!(read(&o)["profiles"]["doki-p1"]["javaArgs"].as_str().unwrap().ends_with("-Xmx2048M -Xms1024M"));
    }
}
