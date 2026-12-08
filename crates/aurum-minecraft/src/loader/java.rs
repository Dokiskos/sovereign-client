use std::path::{Path, PathBuf};

/// Resmî launcher'ın indirdiği Java çalışma zamanlarını bulur. Doki 1. aşamada Java indirmez.
pub struct JavaFinder {
    pub candidates: Vec<PathBuf>,
}

impl JavaFinder {
    /// İlk var olan `java.exe`.
    pub fn find(&self) -> Option<PathBuf> {
        self.candidates.iter().find(|p| p.is_file()).cloned()
    }

    /// Her `runtime` klasöründe `*/windows-x64/*/bin/java.exe` yollarını tarar (bileşen adı ters
    /// sırada: yeni Java önce).
    pub fn from_runtime_dirs(dirs: &[PathBuf]) -> Self {
        let mut ranked: Vec<(u32, PathBuf)> = Vec::new();
        for root in dirs {
            for comp in sorted_subdirs(root) {
                for inner in sorted_subdirs(&comp.join("windows-x64")) {
                    let java = inner.join("bin").join("java.exe");
                    if java.is_file() {
                        ranked.push((java_major(&inner), java));
                    }
                }
            }
        }
        // En yüksek Java önce; eşitlikte (veya `release` yoksa) ad sırası korunur.
        ranked.sort_by(|a, b| b.0.cmp(&a.0));
        Self { candidates: ranked.into_iter().map(|(_, p)| p).collect() }
    }

    /// Resmî launcher'ın Java klasörleri, sırayla: `.minecraft`, Store sürümü, eski MSI sürümü.
    pub fn default_windows() -> Self {
        let mut dirs = Vec::new();
        if let Some(a) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(a).join(".minecraft").join("runtime"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(l)
                    .join("Packages")
                    .join("Microsoft.4297127D64EC6_8wekyb3d8bbwe")
                    .join("LocalCache")
                    .join("Local")
                    .join("runtime"),
            );
        }
        dirs.push(PathBuf::from(r"C:\Program Files (x86)\Minecraft Launcher\runtime"));
        Self::from_runtime_dirs(&dirs)
    }
}

/// `release` dosyasındaki `JAVA_VERSION="21.0.x"` / `"1.8.0_x"` -> ana sürüm; yoksa 0.
fn java_major(home: &Path) -> u32 {
    let s = std::fs::read_to_string(home.join("release")).unwrap_or_default();
    let Some(line) = s.lines().find_map(|l| l.trim().strip_prefix("JAVA_VERSION=")) else { return 0 };
    let mut parts = line.trim_matches('"').split('.');
    let first: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    if first == 1 {
        parts.next().and_then(|p| p.parse().ok()).unwrap_or(0)
    } else {
        first
    }
}

fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_finder_picks_first_existing() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a").join("java.exe");
        let b = d.path().join("b").join("java.exe");
        let c = d.path().join("c").join("java.exe");
        for p in [&b, &c] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        let f = JavaFinder { candidates: vec![a, b.clone(), c] };
        assert_eq!(f.find(), Some(b));
        assert_eq!(JavaFinder { candidates: vec![] }.find(), None);
    }

    #[test]
    fn scan_finds_runtime_layout() {
        let d = tempfile::tempdir().unwrap();
        let j = d.path().join("runtime/java-runtime-delta/windows-x64/java-runtime-delta/bin/java.exe");
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        std::fs::write(&j, b"").unwrap();
        let f = JavaFinder::from_runtime_dirs(&[d.path().join("runtime")]);
        assert_eq!(f.find(), Some(j));
    }

    #[test]
    fn highest_java_ranked_first() {
        let d = tempfile::tempdir().unwrap();
        let mk = |comp: &str, ver: Option<&str>| {
            let home = d.path().join(format!("runtime/{comp}/windows-x64/{comp}"));
            std::fs::create_dir_all(home.join("bin")).unwrap();
            std::fs::write(home.join("bin/java.exe"), b"").unwrap();
            if let Some(v) = ver {
                std::fs::write(home.join("release"), format!("IMPLEMENTOR=\"x\"\nJAVA_VERSION=\"{v}\"\n")).unwrap();
            }
            home.join("bin/java.exe")
        };
        let gamma = mk("java-runtime-gamma", Some("17.0.8"));
        let delta = mk("java-runtime-delta", Some("21.0.3"));
        let alpha = mk("java-runtime-alpha", Some("1.8.0_202"));
        let none = mk("java-runtime-zeta", None);
        let f = JavaFinder::from_runtime_dirs(&[d.path().join("runtime")]);
        assert_eq!(f.candidates, vec![delta, gamma, alpha, none]);
    }
}
