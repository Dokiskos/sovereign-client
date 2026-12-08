//! Çökme raporu özeti: `<instance>/crash-reports/crash-*.txt`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct CrashSummary {
    pub description: String,
    pub suspects: Vec<String>,
    pub report: PathBuf,
}

/// `since_unix` anından (dahil) sonra değişen en yeni çökme raporunun özeti.
pub fn latest_crash(instance: &Path, since_unix: i64) -> Option<CrashSummary> {
    let report = std::fs::read_dir(instance.join("crash-reports"))
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("crash-") && n.ends_with(".txt")
        })
        .filter_map(|e| Some((mtime_unix(&e.metadata().ok()?)?, e.path())))
        .filter(|(t, _)| *t >= since_unix)
        .max_by_key(|(t, _)| *t)?
        .1;
    let bytes = std::fs::read(&report).ok()?;
    let (description, suspects) = parse(&String::from_utf8_lossy(&bytes));
    Some(CrashSummary { description, suspects, report })
}

fn mtime_unix(m: &std::fs::Metadata) -> Option<i64> {
    let d = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_secs()).ok()
}

/// `Suspected Mods: Ad (id), Ad2 (id2)` ya da başlığın altındaki ilk girinti düzeyindeki
/// `Ad (id), Version: …` satırları -> `Ad`. Daha derin girintiler (URL, `at …`) atlanır.
fn parse(text: &str) -> (String, Vec<String>) {
    let mut description = String::new();
    let mut suspects: Vec<String> = Vec::new();
    let mut push = |entry: &str| {
        let name = entry.split(" (").next().unwrap_or("").split(", Version:").next().unwrap_or("").trim();
        let id = entry.split(" (").nth(1).and_then(|r| r.split(')').next()).unwrap_or("").trim();
        // Not mods: the game, Java or the loader itself, and "no suspects" placeholders.
        let not_a_mod = ["none", "unknown", "minecraft", "java", "fabric loader"].contains(&name.to_lowercase().as_str())
            || ["minecraft", "java", "fabricloader"].contains(&id.to_lowercase().as_str());
        if !name.is_empty() && !not_a_mod && !suspects.iter().any(|s| s == name) {
            suspects.push(name.to_string());
        }
    };
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r')).peekable();
    while let Some(line) = lines.next() {
        if description.is_empty() {
            if let Some(v) = line.strip_prefix("Description:") {
                description = v.trim().to_string();
                continue;
            }
        }
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("Suspected Mods:").or_else(|| t.strip_prefix("Suspected Mod:")) else {
            continue;
        };
        for entry in rest.split("), ") {
            push(entry);
        }
        let base = line.len() - t.len();
        let mut level = None;
        while let Some(next) = lines.peek() {
            let body = next.trim_start();
            let indent = next.len() - body.len();
            if body.is_empty() || indent <= base {
                break;
            }
            let level = *level.get_or_insert(indent);
            if indent == level && !body.starts_with("at ") {
                push(body);
            }
            lines.next();
        }
    }
    if description.is_empty() {
        description = "Unknown crash".into();
    }
    (description, suspects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const FABRIC: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/crash-fabric.txt"));

    fn write_report(instance: &Path, name: &str, text: &str, mtime_unix: u64) -> PathBuf {
        let dir = instance.join("crash-reports");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime_unix)).unwrap();
        p
    }

    fn now() -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
    }

    #[test]
    fn parses_description_and_suspects() {
        let d = tempfile::tempdir().unwrap();
        let t = now();
        let p = write_report(d.path(), "crash-2026-12-05_14.03.11-client.txt", FABRIC, t as u64);
        let c = latest_crash(d.path(), t - 5).unwrap();
        assert_eq!(c.description, "Rendering overlay");
        // Satır içi ve girintili biçim; tekrarlar bir kez, derin girintiler (URL, "at") atlanır.
        assert_eq!(c.suspects, vec!["Sodium", "Fabric API"]);
        assert_eq!(c.report, p);
    }

    #[test]
    fn crlf_and_single_suspect_heading() {
        let d = tempfile::tempdir().unwrap();
        let t = now();
        let text = "Description: Ticking entity\r\n\r\nSuspected Mod: \r\n\tLithium (lithium), Version: 0.15\r\n\r\n";
        write_report(d.path(), "crash-a-server.txt", text, t as u64);
        let c = latest_crash(d.path(), t).unwrap();
        assert_eq!(c.description, "Ticking entity");
        assert_eq!(c.suspects, vec!["Lithium"]);
    }

    #[test]
    fn ignores_reports_older_than_launch() {
        let d = tempfile::tempdir().unwrap();
        let t = now();
        write_report(d.path(), "crash-old-client.txt", FABRIC, (t - 3600) as u64);
        assert_eq!(latest_crash(d.path(), t - 10), None);
        // Yeni olan seçilir; rapor olmayan dosyalar yok sayılır.
        let newer = write_report(d.path(), "crash-new-client.txt", "Description: Yeni\n", t as u64);
        write_report(d.path(), "notes.txt", "Description: değil\n", t as u64);
        let c = latest_crash(d.path(), t - 10).unwrap();
        assert_eq!((c.description.as_str(), c.report), ("Yeni", newer));
        assert!(c.suspects.is_empty());
    }

    #[test]
    fn drops_non_mod_suspects() {
        let text = "Suspected Mods: NONE\n\
                    Suspected Mods: unknown\n\
                    Suspected Mods: Minecraft (minecraft), Java (java), Fabric Loader (fabricloader), x (MINECRAFT)\n\
                    Suspected Mods:\n\tIris (iris), Version: 1\n\tLoader (fabricloader), Version: 2\n";
        assert_eq!(parse(text).1, vec!["Iris"]);
    }

    #[test]
    fn missing_folder_is_none() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(latest_crash(d.path(), 0), None);
    }
}
