use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{cmp_loader_version, JavaFinder, LoaderMeta};
use crate::mojang::http;
use crate::{Loader, McError, Official};

const TIMEOUT: Duration = Duration::from_secs(600);

const NO_JAVA: &str = "Java not found. Open this version once in the official launcher, then try again.";

const NO_PROFILES: &str = "launcher_profiles.json not found. Open the official Minecraft Launcher once and close it, then try again.";

/// Forge: sürüm `<mc>-<forge>` biçiminde. NeoForge: `<X>.<Y>.<build>` (1.X.Y için) veya
/// `26.<minor>.<patch>.<build>`.
///
/// NeoForge önek kuralı gerçek metadata (maven.neoforged.net, 2026-12) ile doğrulandı:
/// - 1.21.1 -> `21.1.`, 1.21 -> `21.0.` (patch yoksa 0).
/// - 26.x: sürüm `26.<minor>.<patch>.<build>`; MC `26.1.2` -> `26.1.2.`, MC `26.1` -> `26.1.0.`
///   (patch yoksa 0; yoksa `26.1.` önceki yama sürümlerini de yakalardı).
/// - `26.1.0.0-alpha.N+snapshot-N` gibi ön sürümler listeden çıkarılır.
fn neoforge_prefix(mc: &str) -> Option<String> {
    let p: Vec<&str> = mc.split('.').collect();
    match p.as_slice() {
        ["1", x, rest @ ..] if rest.len() <= 1 => {
            let x: u32 = x.parse().ok()?;
            let y: u32 = rest.first().map_or(Some(0), |s| s.parse().ok())?;
            // NeoForge 1.20.2 ve sonrası.
            if (x, y) < (20, 2) {
                return None;
            }
            Some(format!("{x}.{y}."))
        }
        [major, minor, rest @ ..] if rest.len() <= 1 && major.parse::<u32>().ok()? >= 26 => {
            let patch = rest.first().copied().unwrap_or("0");
            minor.parse::<u32>().ok()?;
            patch.parse::<u32>().ok()?;
            Some(format!("{major}.{minor}.{patch}."))
        }
        _ => None,
    }
}

fn maven_versions(url: &str) -> Result<Vec<String>, McError> {
    let body = http()?.get(url).send()?.error_for_status()?.text()?;
    let doc = roxmltree::Document::parse(&body).map_err(|e| McError::Invalid(format!("could not read maven-metadata: {e}")))?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("version"))
        .filter_map(|n| n.text())
        .map(|t| t.trim().to_string())
        .collect())
}

impl LoaderMeta {
    pub(super) fn forge_versions(&self, mc: &str) -> Result<Vec<String>, McError> {
        let all = maven_versions(&format!("{}/net/minecraftforge/forge/maven-metadata.xml", self.forge_maven))?;
        let prefix = format!("{mc}-");
        let mut v: Vec<String> = all.into_iter().filter(|s| s.starts_with(&prefix)).collect();
        v.sort_by(|a, b| cmp_loader_version(&b[prefix.len()..], &a[prefix.len()..]));
        // Önerilen sürüm başa; promotions alınamazsa sadece yeniden eskiye.
        if let Some(rec) = self.forge_recommended(mc) {
            let full = format!("{prefix}{rec}");
            if let Some(i) = v.iter().position(|s| *s == full) {
                let r = v.remove(i);
                v.insert(0, r);
            }
        }
        Ok(v)
    }

    fn forge_recommended(&self, mc: &str) -> Option<String> {
        let j: serde_json::Value = http().ok()?.get(&self.forge_promotions).send().ok()?.error_for_status().ok()?.json().ok()?;
        j.get("promos")?.get(format!("{mc}-recommended"))?.as_str().map(str::to_string)
    }

    pub(super) fn neoforge_versions(&self, mc: &str) -> Result<Vec<String>, McError> {
        let Some(prefix) = neoforge_prefix(mc) else { return Ok(vec![]) };
        let all = maven_versions(&format!("{}/net/neoforged/neoforge/maven-metadata.xml", self.neoforge_maven))?;
        let mut v: Vec<String> = all
            .into_iter()
            .filter(|s| s.starts_with(&prefix) && !s.contains("alpha"))
            .collect();
        v.sort_by(|a, b| cmp_loader_version(b, a));
        Ok(v)
    }

    pub(super) fn run_installer(
        &self,
        loader: Loader,
        mc: &str,
        lv: Option<&str>,
        official: &Official,
        java: &JavaFinder,
        cache: &Path,
    ) -> Result<String, McError> {
        let java_exe = java.find().ok_or_else(|| McError::NotFound(NO_JAVA.into()))?;
        if !official.dot_minecraft.join("launcher_profiles.json").is_file() {
            return Err(McError::NotFound(NO_PROFILES.into()));
        }
        let lv = match lv {
            Some(v) => v.to_string(),
            None => self
                .loader_versions(loader, mc)?
                .into_iter()
                .next()
                .ok_or_else(|| McError::NotFound(format!("no {loader:?} version for {mc}")))?,
        };
        let lv = if loader == Loader::Forge { forge_maven_version(mc, &lv) } else { lv };
        // Sürüm dizin/URL parçası olarak kullanılıyor.
        if lv.is_empty() || lv.contains(['/', '\\', ' ']) || lv.contains("..") {
            return Err(McError::Invalid("Invalid loader version".into()));
        }
        // Bayraklar kurucu jar'ının SimpleInstaller sınıfındaki seçenek adlarından alındı
        // (Forge 1.21.1-52.1.0: `installClient`; NeoForge 21.1.222: `install-client`).
        // `--help` ile çalıştırılarak DOĞRULANMADI (bu makinede Java yok) -> Görev 10'da denenecek.
        let (url, flag) = match loader {
            Loader::Forge => (
                format!("{0}/net/minecraftforge/forge/{lv}/forge-{lv}-installer.jar", self.forge_maven),
                "--installClient",
            ),
            _ => (
                format!("{0}/net/neoforged/neoforge/{lv}/neoforge-{lv}-installer.jar", self.neoforge_maven),
                "--install-client",
            ),
        };
        let dir = cache.join("installers");
        std::fs::create_dir_all(&dir)?;
        let stem = format!("{}-{lv}-installer", if loader == Loader::Forge { "forge" } else { "neoforge" });
        let jar = dir.join(format!("{stem}.jar"));
        // Daha önce indirilmiş jar varsa yeniden indirilmez.
        if !jar.is_file() {
            let dl = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).build()?;
            let bytes = dl.get(url).send()?.error_for_status()?.bytes()?;
            aurum_library::write_atomic(&jar, &bytes)?;
        }

        let log = dir.join(format!("{stem}.log"));
        run_locked(official, &jar, || run_with_timeout(&java_exe, &jar, flag, &official.dot_minecraft, &log, TIMEOUT))?;
        installed_version_id(&official.dot_minecraft.join("versions"), loader, mc, &lv).ok_or_else(|| {
            McError::Invalid(format!(
                "Expected version folder not found after installation. Log: {}\n{}",
                log.display(),
                log_tail(&log)
            ))
        })
    }
}

impl LoaderMeta {
    /// A Forge or NeoForge server in `dir`, set up by the installer's own `--installServer` the
    /// first time (and when the version changes). Returns what goes after the memory flags.
    pub fn install_server(&self, loader: Loader, mc: &str, lv: Option<&str>, java: &Path, dir: &Path) -> Result<Vec<String>, McError> {
        let lv = match lv {
            Some(v) => v.to_string(),
            None => self
                .loader_versions(loader, mc)?
                .into_iter()
                .next()
                .ok_or_else(|| McError::NotFound(format!("No {loader:?} for Minecraft {mc}")))?,
        };
        let lv = if loader == Loader::Forge { forge_maven_version(mc, &lv) } else { lv };
        if lv.is_empty() || lv.contains(['/', '\\', ' ']) || lv.contains("..") {
            return Err(McError::Invalid("Invalid loader version".into()));
        }
        let marker = dir.join(".sovereign-loader");
        if std::fs::read_to_string(&marker).is_ok_and(|s| s == lv) {
            if let Some(args) = server_launch_args(dir, &lv) {
                return Ok(args);
            }
        }
        let (url, flag) = match loader {
            Loader::Forge => (format!("{0}/net/minecraftforge/forge/{lv}/forge-{lv}-installer.jar", self.forge_maven), "--installServer"),
            Loader::NeoForge => (
                format!("{0}/net/neoforged/neoforge/{lv}/neoforge-{lv}-installer.jar", self.neoforge_maven),
                "--install-server",
            ),
            _ => return Err(McError::Invalid("Not a Forge or NeoForge server".into())),
        };
        std::fs::create_dir_all(dir)?;
        let jar = dir.join("sovereign-installer.jar");
        let dl = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).build()?;
        aurum_library::write_atomic(&jar, &dl.get(url).send()?.error_for_status()?.bytes()?)?;
        let log = dir.join("installer.log");
        let r = run_with_timeout(java, &jar, flag, dir, &log, TIMEOUT);
        let _ = std::fs::remove_file(&jar);
        r?;
        let args = server_launch_args(dir, &lv).ok_or_else(|| {
            McError::Invalid(format!("The server was installed, but how to start it was not found. Log: {}", log.display()))
        })?;
        aurum_library::write_atomic(&marker, lv.as_bytes())?;
        Ok(args)
    }
}

/// How the installer says to start the server: the java line of its `run.bat` (1.17 and later),
/// else the `forge-<v>.jar` older Forge leaves.
fn server_launch_args(dir: &Path, lv: &str) -> Option<Vec<String>> {
    let bat = std::fs::read_to_string(dir.join("run.bat")).unwrap_or_default();
    if let Some(line) = bat.lines().map(str::trim).find(|l| l.starts_with("java ")) {
        let args: Vec<String> = line
            .split_whitespace()
            .skip(1)
            .filter(|a| !matches!(*a, "@user_jvm_args.txt" | "%*" | "nogui"))
            .map(str::to_string)
            .collect();
        // Only file arguments inside the server folder: run.bat is a file anyone could edit.
        let safe = |a: &str| !a.contains("..") && !a.contains(':') && (a == "-jar" || a.starts_with("@libraries/") || a.ends_with(".jar"));
        return (!args.is_empty() && args.iter().all(|a| safe(a))).then_some(args);
    }
    let jar = [format!("forge-{lv}.jar"), format!("forge-{lv}-universal.jar")].into_iter().find(|j| dir.join(j).is_file())?;
    Some(vec!["-jar".into(), jar])
}

/// Kurucu `launcher_profiles.json` dosyasına yazar: dosya kilidi altında, önce tek seferlik yedek
/// alınarak çalıştırılır. Başarısız çalışmada önbellekteki jar silinir (bozuksa sonsuza dek
/// yeniden kullanılmasın).
fn run_locked(official: &Official, jar: &Path, run: impl FnOnce() -> Result<(), McError>) -> Result<(), McError> {
    let _lock = crate::official::lock();
    official.backup_once()?;
    let r = run();
    if r.is_err() {
        let _ = std::fs::remove_file(jar);
    }
    r
}

/// Forge's maven names versions `<mc>-<v>`; modpacks (mrpack, CurseForge) give only `<v>`.
pub(super) fn forge_maven_version(mc: &str, lv: &str) -> String {
    if lv.starts_with(&format!("{mc}-")) {
        lv.to_string()
    } else {
        format!("{mc}-{lv}")
    }
}

/// Kurulumdan sonra resmî launcher'ın kullanacağı sürüm kimliği. Forge `<mc>-forge-<v>`,
/// NeoForge `neoforge-<v>`; `<id>/<id>.json` mevcut olmalı. Vanilla `<mc>` klasörü kabul edilmez.
pub(super) fn installed_version_id(versions: &Path, loader: Loader, mc: &str, lv: &str) -> Option<String> {
    let id = match loader {
        Loader::Forge => {
            let v = lv.strip_prefix(&format!("{mc}-")).unwrap_or(lv);
            format!("{mc}-forge-{v}")
        }
        Loader::NeoForge => format!("neoforge-{lv}"),
        _ => return None,
    };
    versions.join(&id).join(format!("{id}.json")).is_file().then_some(id)
}

fn log_tail(log: &Path) -> String {
    let s = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

/// `java -jar <jar> <flag> <dir>`; çıktı `log` dosyasına yazılır; süre dolarsa süreç öldürülür.
fn run_with_timeout(java: &Path, jar: &Path, flag: &str, dir: &Path, log: &Path, limit: Duration) -> Result<(), McError> {
    let out = std::fs::File::create(log)?;
    let err = out.try_clone()?;
    let mut cmd = Command::new(java);
    cmd.arg("-jar").arg(jar).arg(flag).arg(dir).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(McError::Invalid(format!("Installer failed ({status}). Log: {}
{}", log.display(), log_tail(log))))
            };
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(McError::Invalid("Installer did not finish within 10 minutes and was stopped".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(versions: &Path, id: &str, json: bool) {
        std::fs::create_dir_all(versions.join(id)).unwrap();
        if json {
            std::fs::write(versions.join(id).join(format!("{id}.json")), "{}").unwrap();
        }
    }

    #[test]
    fn installer_runs_after_backup_and_failed_jar_is_dropped() {
        let d = tempfile::tempdir().unwrap();
        let o = Official { dot_minecraft: d.path().to_path_buf() };
        std::fs::write(d.path().join("launcher_profiles.json"), "{}").unwrap();
        let jar = d.path().join("forge-x-installer.jar");
        std::fs::write(&jar, b"jar").unwrap();
        let bak = d.path().join("launcher_profiles.json.doki-bak");
        let r = run_locked(&o, &jar, || {
            assert!(bak.exists(), "yedek kurucudan önce alınmalı");
            Err(McError::Invalid("bozuk".into()))
        });
        assert!(r.is_err() && !jar.exists());
        // A successful run keeps the cached jar.
        std::fs::write(&jar, b"jar").unwrap();
        run_locked(&o, &jar, || Ok(())).unwrap();
        assert!(jar.exists());
    }

    #[test]
    fn server_starts_the_way_the_installer_says() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        assert_eq!(server_launch_args(dir, "1.16.5-36.2.39"), None);
        std::fs::write(dir.join("forge-1.16.5-36.2.39.jar"), "").unwrap();
        assert_eq!(server_launch_args(dir, "1.16.5-36.2.39").unwrap(), ["-jar", "forge-1.16.5-36.2.39.jar"]);
        std::fs::write(
            dir.join("run.bat"),
            "REM Add custom JVM arguments to the user_jvm_args.txt\r\njava @user_jvm_args.txt @libraries/net/neoforged/neoforge/21.1.77/win_args.txt %*\r\npause\r\n",
        )
        .unwrap();
        assert_eq!(server_launch_args(dir, "21.1.77").unwrap(), ["@libraries/net/neoforged/neoforge/21.1.77/win_args.txt"]);
        std::fs::write(dir.join("run.bat"), "java -jar C:/evil.jar %*\r\n").unwrap();
        assert_eq!(server_launch_args(dir, "x"), None);
    }

    #[test]
    fn modpack_forge_version_gets_the_mc_prefix() {
        assert_eq!(forge_maven_version("1.20.1", "47.4.29"), "1.20.1-47.4.29");
        assert_eq!(forge_maven_version("1.20.1", "1.20.1-47.4.29"), "1.20.1-47.4.29");
    }

    #[test]
    fn forge_id_ignores_vanilla_and_neoforge() {
        let d = tempfile::tempdir().unwrap();
        let v = d.path();
        mk(v, "1.21.1", true);
        mk(v, "neoforge-52.1.0", true);
        assert_eq!(installed_version_id(v, Loader::Forge, "1.21.1", "1.21.1-52.1.0"), None);
        mk(v, "1.21.1-forge-52.1.0", true);
        assert_eq!(
            installed_version_id(v, Loader::Forge, "1.21.1", "1.21.1-52.1.0").as_deref(),
            Some("1.21.1-forge-52.1.0")
        );
    }

    #[test]
    fn neoforge_beta_and_json_required() {
        let d = tempfile::tempdir().unwrap();
        let v = d.path();
        mk(v, "1.21.1", true);
        mk(v, "neoforge-21.1.61-beta", false);
        assert_eq!(installed_version_id(v, Loader::NeoForge, "1.21.1", "21.1.61-beta"), None);
        mk(v, "neoforge-21.1.61-beta", true);
        assert_eq!(
            installed_version_id(v, Loader::NeoForge, "1.21.1", "21.1.61-beta").as_deref(),
            Some("neoforge-21.1.61-beta")
        );
        assert_eq!(installed_version_id(v, Loader::NeoForge, "1.21.1", "21.1.222"), None);
    }
}
