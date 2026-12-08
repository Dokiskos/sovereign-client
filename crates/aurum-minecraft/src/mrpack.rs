//! Modrinth `.mrpack` içe aktarma.
//!
//! Güvenlik: tüm yollar (indeks `path` alanları ve `overrides/` girdileri) yazmadan
//! önce doğrulanır; tek bir kural ihlali bile varsa hiçbir şey yazılmaz/indirilmez.
//! İndirme adresleri yalnızca [`ALLOWED_HOSTS`] önekleriyle başlayabilir.
//!
//! Notlar:
//! - Yol kuralı yalnızca güvenliktir (göreli, `..`/kök/sürücü/UNC/ters eğik çizgi yok, `.doki`
//!   ayrılmış); `overrides/` girdileri ve indeks yolları için aynıdır, klasör kısıtı yoktur.
//! - Var olan bir dosyanın üzerine hiçbir zaman yazılmaz (uyarı günlüğüyle atlanır).
//! - `mods/` altındaki indeks girdileri tam olarak `mods/<ad>` biçiminde olmalıdır.
//! - `config/` vb. dosyalar mod kaydına dahil değildir: `undo_last` bunları geri almaz.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::mods::{self, ModIndex};
use crate::modrinth::{check_file_name, temp_path, ModFile, Modrinth};
use crate::{Loader, McError};

/// İzin verilen indirme adresi önekleri (Modrinth paket şartnamesi).
pub const ALLOWED_HOSTS: &[&str] = &[
    "https://cdn.modrinth.com/",
    "https://github.com/",
    "https://raw.githubusercontent.com/",
    "https://gitlab.com/",
];

const MAX_OVERRIDE_ENTRIES: usize = 50_000;
const MAX_OVERRIDE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const CDN_DATA: &str = "https://cdn.modrinth.com/data/";

/// Paket içindeki bir dosya: indirme bilgisi + profile göre göreli hedef yol (`/` ayraçlı).
#[derive(Clone, Debug, PartialEq)]
pub struct PackFile {
    pub file: ModFile,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackInfo {
    pub name: String,
    pub mc: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    /// `env.client == "unsupported"` olanlar çıkarılmıştır.
    pub files: Vec<PackFile>,
}

#[derive(Deserialize)]
struct Index {
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<IFile>,
    #[serde(default)]
    dependencies: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
struct IFile {
    path: String,
    #[serde(default)]
    hashes: IHashes,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default, rename = "fileSize")]
    file_size: u64,
    #[serde(default)]
    env: Option<IEnv>,
}

#[derive(Deserialize, Default)]
struct IHashes {
    #[serde(default)]
    sha512: String,
}

#[derive(Deserialize)]
struct IEnv {
    #[serde(default)]
    client: Option<String>,
}

fn bad(msg: impl Into<String>) -> McError {
    McError::Invalid(msg.into())
}

/// Göreli, `/` ayraçlı, kök/`..`/sürücü/UNC/ters eğik çizgi içermeyen yol; bileşenleri döndürür.
pub(crate) fn safe_components(p: &str) -> Result<Vec<&str>, McError> {
    let err = || bad(format!("unsafe path: {p}"));
    if p.is_empty() || p.contains('\\') || p.contains(':') || p.contains('\0') || p.starts_with('/') {
        return Err(err());
    }
    if p.chars().any(|c| (c as u32) < 0x20 || "<>\"|?*".contains(c)) {
        return Err(err());
    }
    let parts: Vec<&str> = p.split('/').collect();
    if parts.iter().any(|c| c.is_empty() || *c == "." || *c == ".." || c.ends_with('.') || c.ends_with(' ') || reserved(c)) {
        return Err(err());
    }
    Ok(parts)
}

/// Windows aygıt adları (uzantılı ya da uzantısız, büyük/küçük harf fark etmez).
fn reserved(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// Yol kuralı yalnızca güvenlik: `safe_components` + launcher durum klasörü (`.doki`) hariç.
fn checked_path(p: &str) -> Result<Vec<&str>, McError> {
    let parts = safe_components(p)?;
    if parts[0].eq_ignore_ascii_case(".doki") {
        return Err(bad(format!("reserved folder: {p}")));
    }
    Ok(parts)
}

fn allowed_url(u: &str, hosts: &[&str]) -> bool {
    hosts.iter().any(|h| u.starts_with(h))
}

fn ids_from_url(u: &str) -> (String, String) {
    if let Some(rest) = u.strip_prefix(CDN_DATA) {
        let mut it = rest.split('/');
        if let (Some(p), Some("versions"), Some(v), Some(_)) = (it.next(), it.next(), it.next(), it.next()) {
            return (p.to_string(), v.to_string());
        }
    }
    (String::new(), String::new())
}

fn open(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, McError> {
    zip::ZipArchive::new(std::fs::File::open(path)?).map_err(|e| bad(format!("could not open package: {e}")))
}

/// `modrinth.index.json` dosyasını okur ve doğrular.
pub fn read_pack(path: &Path) -> Result<PackInfo, McError> {
    read_pack_with(path, ALLOWED_HOSTS)
}

fn read_pack_with(path: &Path, hosts: &[&str]) -> Result<PackInfo, McError> {
    let mut zip = open(path)?;
    let mut buf = Vec::new();
    zip.by_name("modrinth.index.json")
        .map_err(|_| bad("modrinth.index.json not found"))?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut buf)?;
    let idx: Index = serde_json::from_slice(&buf).map_err(|e| bad(format!("could not read modrinth.index.json: {e}")))?;

    if idx.dependencies.contains_key("quilt-loader") {
        return Err(bad("Quilt is not supported yet"));
    }
    let mc = idx
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| bad("package has no minecraft version"))?;
    let found: Vec<(Loader, &String)> = [
        ("fabric-loader", Loader::Fabric),
        ("forge", Loader::Forge),
        ("neoforge", Loader::NeoForge),
    ]
    .into_iter()
    .filter_map(|(k, l)| idx.dependencies.get(k).map(|v| (l, v)))
    .collect();
    if found.len() > 1 {
        return Err(bad("package has more than one loader"));
    }
    let (loader, loader_version) = match found.first() {
        Some((l, v)) => (*l, Some((*v).clone())),
        None => (Loader::Vanilla, None),
    };

    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for f in &idx.files {
        let parts = checked_path(&f.path)?;
        if parts[0].eq_ignore_ascii_case("mods") && parts.len() != 2 {
            return Err(bad(format!("mods/ cannot contain subfolders: {}", f.path)));
        }
        if !seen.insert(f.path.to_lowercase()) {
            return Err(bad(format!("path appears twice: {}", f.path)));
        }
        if f.env.as_ref().and_then(|e| e.client.as_deref()) == Some("unsupported") {
            continue;
        }
        if f.downloads.is_empty() {
            return Err(bad(format!("no download URL: {}", f.path)));
        }
        if let Some(u) = f.downloads.iter().find(|u| !allowed_url(u, hosts)) {
            return Err(bad(format!("izin verilmeyen indirme adresi: {u}")));
        }
        if f.hashes.sha512.is_empty() {
            return Err(bad(format!("no sha512: {}", f.path)));
        }
        check_file_name(parts[parts.len() - 1])?;
        let url = f.downloads[0].clone();
        let (project_id, version_id) = ids_from_url(&url);
        files.push(PackFile {
            file: ModFile {
                project_id,
                version_id,
                file_name: parts[parts.len() - 1].to_string(),
                url,
                sha512: f.hashes.sha512.to_lowercase(),
                size: f.file_size,
            },
            path: f.path.clone(),
        });
    }
    Ok(PackInfo { name: idx.name, mc, loader, loader_version, files })
}

/// Doğrulanmış override girdileri: (zip girdi sırası, göreli hedef yol, dizin mi, beyan edilen boyut).
/// Aynı yol iki yerde varsa `client-overrides/` kazanır. Girdi sayısı ve toplam boyut sınırlıdır.
type Planned = (usize, String, bool, u64);

fn plan_overrides(zip: &mut zip::ZipArchive<std::fs::File>) -> Result<Vec<Planned>, McError> {
    let mut plan: Vec<(Planned, bool)> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut count = 0usize;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(|e| bad(format!("could not read package: {e}")))?;
        let name = e.name().to_string();
        let (rest, client) = if let Some(r) = name.strip_prefix("client-overrides/") {
            (r, true)
        } else if let Some(r) = name.strip_prefix("overrides/") {
            (r, false)
        } else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        count += 1;
        total = total.saturating_add(e.size());
        if count > MAX_OVERRIDE_ENTRIES {
            return Err(bad("package has too many files (max 50,000)"));
        }
        if total > MAX_OVERRIDE_BYTES {
            return Err(bad("package contents too large (max 4 GiB)"));
        }
        if e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(bad(format!("symbolic link rejected: {name}")));
        }
        let is_dir = e.is_dir();
        let rel = rest.trim_end_matches('/');
        checked_path(rel)?;
        let item = ((i, rel.to_string(), is_dir, e.size()), client);
        match at.get(&rel.to_lowercase()) {
            Some(&k) => {
                if client && !plan[k].1 {
                    plan[k] = item;
                }
            }
            None => {
                at.insert(rel.to_lowercase(), plan.len());
                plan.push(item);
            }
        }
    }
    Ok(plan.into_iter().map(|(p, _)| p).collect())
}

/// `overrides/` ve `client-overrides/` içeriğini `instance` altına açar. Önce her girdi
/// doğrulanır; biri bile kurala uymuyorsa hiçbir şey yazılmaz. Var olan dosyaların üzerine
/// yazılmaz (atlanır ve uyarı yazılır).
pub fn extract_overrides(path: &Path, instance: &Path) -> Result<(), McError> {
    let mut zip = open(path)?;
    let plan = plan_overrides(&mut zip)?;
    for (i, rel, is_dir, size) in plan {
        let dest = instance.join(&rel);
        if is_dir {
            std::fs::create_dir_all(&dest)?;
            continue;
        }
        if dest.exists() {
            log::warn!("mevcut dosya korundu, paketteki atlandı: {rel}");
            continue;
        }
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut src = zip.by_index(i).map_err(|e| bad(format!("could not read package: {e}")))?;
        let part = temp_path(dest.parent().unwrap_or(instance), &dest.file_name().expect("ad").to_string_lossy());
        let res = (|| -> Result<(), McError> {
            let mut out = std::fs::File::create(&part)?;
            // Beyan edilen boyut yalan olabilir: fazlası gelirse dur.
            let n = std::io::copy(&mut src.by_ref().take(size + 1), &mut out)?;
            if n > size {
                return Err(bad(format!("{rel} is larger than its declared size")));
            }
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        std::fs::rename(&part, &dest)?;
    }
    Ok(())
}

/// Paketi profile kurar: doğrula, kayıt al, indir, modları indekse ekle, diğer dosyaları
/// taşı, override'ları aç. Kayıttan sonraki hatada bu çağrının bekleme dosyaları
/// temizlenir ve hata döner (çağıran `mods::undo_last` kullanabilir).
/// İndeksi olmayan (Modrinth CDN dışı) modlar için `project_id` = `dosya:<ad>` yazılır.
pub fn install_pack(path: &Path, instance: &Path, modrinth: &Modrinth) -> Result<PackInfo, McError> {
    install_pack_with(path, instance, modrinth, ALLOWED_HOSTS)
}

fn install_pack_with(path: &Path, instance: &Path, modrinth: &Modrinth, hosts: &[&str]) -> Result<PackInfo, McError> {
    let info = read_pack_with(path, hosts)?;
    // Override'lar da yazmadan önce doğrulanır.
    plan_overrides(&mut open(path)?)?;

    mods::snapshot(instance, "mrpack")?;
    let staging = mods::staging_dir(instance);
    let extra = staging.join(format!("pack-{}", std::process::id()));
    let mut staged: Vec<PathBuf> = Vec::new();
    let res = stage_and_apply(&info, path, instance, modrinth, &staging, &extra, &mut staged);
    if res.is_err() {
        for p in &staged {
            let _ = std::fs::remove_file(p);
        }
    }
    let _ = std::fs::remove_dir_all(&extra);
    res?;
    Ok(info)
}

fn stage_and_apply(
    info: &PackInfo,
    pack: &Path,
    instance: &Path,
    modrinth: &Modrinth,
    staging: &Path,
    extra: &Path,
    staged: &mut Vec<PathBuf>,
) -> Result<(), McError> {
    let mut mod_files = Vec::new();
    let mut others: Vec<(PathBuf, &str)> = Vec::new();
    for (n, pf) in info.files.iter().enumerate() {
        if pf.path.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("mods/")) {
            let mut f = pf.file.clone();
            if f.project_id.is_empty() {
                f.project_id = format!("dosya:{}", f.file_name);
            }
            staged.push(staging.join(&f.file_name));
            modrinth.download(&f, staging)?;
            mod_files.push(f);
        } else {
            let dir = extra.join(n.to_string());
            let got = modrinth.download(&pf.file, &dir)?;
            others.push((got, &pf.path));
        }
    }
    ModIndex::load(instance).add(mod_files, false)?;
    for (src, rel) in others {
        let dest = instance.join(rel);
        if dest.exists() {
            log::warn!("mevcut dosya korundu, paketteki atlandı: {rel}");
            continue;
        }
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::rename(src, dest)?;
    }
    extract_overrides(pack, instance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha512};
    use std::fs;
    use std::io::Write;

    fn hex512(b: &[u8]) -> String {
        Sha512::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// (geçici klasör, .mrpack yolu)
    fn pack(index: &str, extra: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("p.mrpack");
        let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("modrinth.index.json", o).unwrap();
        z.write_all(index.as_bytes()).unwrap();
        for (n, b) in extra {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        (d, p)
    }

    fn entry(path: &str, url: &str, extra: &str) -> String {
        format!(
            r#"{{"path":"{path}","hashes":{{"sha1":"x","sha512":"{}"}},"downloads":["{url}"],"fileSize":3{extra}}}"#,
            hex512(b"abc")
        )
    }

    fn index(deps: &str, files: &[String]) -> String {
        format!(r#"{{"formatVersion":1,"game":"minecraft","name":"Paket","dependencies":{deps},"files":[{}]}}"#, files.join(","))
    }

    const FABRIC: &str = r#"{"minecraft":"1.21.1","fabric-loader":"0.16.0"}"#;
    const CDN: &str = "https://cdn.modrinth.com/data/PROJ/versions/VER/a.jar";

    #[test]
    fn reads_fabric_pack() {
        let (_d, p) = pack(&index(FABRIC, &[entry("mods/a.jar", CDN, "")]), &[]);
        let i = read_pack(&p).unwrap();
        assert_eq!((i.name.as_str(), i.mc.as_str(), i.loader), ("Paket", "1.21.1", Loader::Fabric));
        assert_eq!(i.loader_version.as_deref(), Some("0.16.0"));
        assert_eq!(i.files.len(), 1);
        let f = &i.files[0];
        assert_eq!(f.path, "mods/a.jar");
        assert_eq!(f.file.file_name, "a.jar");
        assert_eq!((f.file.project_id.as_str(), f.file.version_id.as_str()), ("PROJ", "VER"));
        assert_eq!((f.file.url.as_str(), f.file.size), (CDN, 3));
        assert_eq!(f.file.sha512, hex512(b"abc"));
    }

    #[test]
    fn maps_forge_neoforge_vanilla_and_foreign_url_ids() {
        let u = "https://github.com/x/y/a.jar";
        let (_d, p) = pack(&index(r#"{"minecraft":"1.20.1","forge":"47.1.0"}"#, &[entry("mods/a.jar", u, "")]), &[]);
        let i = read_pack(&p).unwrap();
        assert_eq!((i.loader, i.files[0].file.project_id.as_str()), (Loader::Forge, ""));
        let (_d, p) = pack(&index(r#"{"minecraft":"1.21.1","neoforge":"21.1.1"}"#, &[]), &[]);
        assert_eq!(read_pack(&p).unwrap().loader, Loader::NeoForge);
        let (_d, p) = pack(&index(r#"{"minecraft":"1.21.1"}"#, &[]), &[]);
        let i = read_pack(&p).unwrap();
        assert_eq!((i.loader, i.loader_version), (Loader::Vanilla, None));
    }

    #[test]
    fn skips_server_only_files() {
        let (_d, p) = pack(
            &index(
                FABRIC,
                &[
                    entry("mods/a.jar", CDN, r#","env":{"client":"required","server":"required"}"#),
                    entry("mods/srv.jar", CDN, r#","env":{"client":"unsupported","server":"required"}"#),
                ],
            ),
            &[],
        );
        let i = read_pack(&p).unwrap();
        assert_eq!(i.files.len(), 1);
        assert_eq!(i.files[0].path, "mods/a.jar");
    }

    #[test]
    fn rejects_path_traversal() {
        for bad_path in [
            "mods/../../evil.jar",
            "C:/x.jar",
            "/mods/a.jar",
            "mods\\..\\a.jar",
            "\\\\srv\\share\\a.jar",
            "mods/a.jar/..",
            ".doki/mods.json",
            "mods//a.jar",
        ] {
            let (d, p) = pack(&index(FABRIC, &[entry(bad_path, CDN, "")]), &[]);
            let inst = d.path().join("inst");
            let r = read_pack(&p);
            assert!(matches!(r, Err(McError::Invalid(_))), "{bad_path}: {r:?}");
            fs::create_dir_all(&inst).unwrap();
            let r = install_pack(&p, &inst, &Modrinth::with_base("http://127.0.0.1:1"));
            assert!(matches!(r, Err(McError::Invalid(_))), "{bad_path}: {r:?}");
            assert!(fs::read_dir(&inst).unwrap().next().is_none(), "{bad_path}: yazıldı");
            assert!(!d.path().join("evil.jar").exists());
        }
    }

    #[test]
    fn rejects_unknown_download_host() {
        let (_d, p) = pack(&index(FABRIC, &[entry("mods/a.jar", "https://cdn.modrinth.com.evil.io/a.jar", "")]), &[]);
        assert!(matches!(read_pack(&p), Err(McError::Invalid(_))));
        let (_d, p) = pack(&index(FABRIC, &[entry("mods/a.jar", "http://cdn.modrinth.com/a.jar", "")]), &[]);
        assert!(matches!(read_pack(&p), Err(McError::Invalid(_))));
    }

    #[test]
    fn mods_rule_is_case_insensitive() {
        for p in ["Mods/x/y.jar", "MODS/x/y.jar"] {
            let (_d, k) = pack(&index(FABRIC, &[entry(p, CDN, "")]), &[]);
            assert!(matches!(read_pack(&k), Err(McError::Invalid(_))), "{p}");
        }
        let (_d, k) = pack(&index(FABRIC, &[entry("Mods/a.jar", CDN, "")]), &[]);
        assert_eq!(read_pack(&k).unwrap().files.len(), 1);
    }

    #[test]
    fn rejects_windows_reserved_names_and_chars() {
        for p in ["config/con", "config/NUL.txt", "config/aux.tar.gz", "config/Com1.cfg", "config/lpt9", "config/a<b", "config/a\"b", "config/a|b", "config/a?b", "config/a*b", "config/a\u{1}b", "config/a\tb"] {
            let (_d, k) = pack(&index(FABRIC, &[entry(p, CDN, "")]), &[]);
            assert!(matches!(read_pack(&k), Err(McError::Invalid(_))), "{p:?}");
        }
        let (d, k) = pack(&index(FABRIC, &[]), &[("overrides/config/prn.txt", b"x")]);
        let inst = d.path().join("inst");
        assert!(matches!(extract_overrides(&k, &inst), Err(McError::Invalid(_))));
        assert!(!inst.exists());
        // COM0, COM10, "console" geçerli
        let (_d, k) = pack(&index(FABRIC, &[entry("config/console", CDN, ""), entry("config/com10", CDN, ""), entry("config/com0", CDN, "")]), &[]);
        assert_eq!(read_pack(&k).unwrap().files.len(), 3);
    }

    #[test]
    fn rejects_bad_download_file_name() {
        let (_d, k) = pack(&index(FABRIC, &[entry("config/a..b", CDN, "")]), &[]);
        assert!(matches!(read_pack(&k), Err(McError::Invalid(_))));
    }

    #[test]
    fn client_overrides_win_and_existing_files_stay() {
        let (d, k) = pack(
            &index(FABRIC, &[]),
            &[("client-overrides/config/a.toml", b"CLIENT"), ("overrides/config/a.toml", b"COMMON"), ("overrides/config/b.toml", b"B")],
        );
        let inst = d.path().join("inst");
        fs::create_dir_all(inst.join("config")).unwrap();
        fs::write(inst.join("config/b.toml"), "MINE").unwrap();
        fs::write(inst.join("config/a.toml.part"), "KEEP").unwrap();
        extract_overrides(&k, &inst).unwrap();
        assert_eq!(fs::read(inst.join("config/a.toml")).unwrap(), b"CLIENT");
        assert_eq!(fs::read(inst.join("config/b.toml")).unwrap(), b"MINE");
        assert_eq!(fs::read(inst.join("config/a.toml.part")).unwrap(), b"KEEP");
        assert_eq!(fs::read_dir(inst.join("config")).unwrap().count(), 3);
    }

    #[test]
    fn too_many_override_entries_rejected() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("p.mrpack");
        let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for i in 0..=MAX_OVERRIDE_ENTRIES {
            z.start_file(format!("overrides/config/{i}"), o).unwrap();
        }
        z.finish().unwrap();
        let inst = d.path().join("inst");
        assert!(matches!(extract_overrides(&p, &inst), Err(McError::Invalid(_))));
        assert!(!inst.exists());
    }

    #[test]
    fn rejects_quilt() {
        let (_d, p) = pack(&index(r#"{"minecraft":"1.21.1","quilt-loader":"0.26.0"}"#, &[]), &[]);
        match read_pack(&p) {
            Err(McError::Invalid(m)) => assert!(m.contains("Quilt"), "{m}"),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn overrides_extracted() {
        let (d, p) = pack(
            &index(FABRIC, &[]),
            &[("overrides/config/a.toml", b"A"), ("client-overrides/resourcepacks/r.zip", b"R"), ("server-overrides/config/s.toml", b"S")],
        );
        let inst = d.path().join("inst");
        extract_overrides(&p, &inst).unwrap();
        assert_eq!(fs::read(inst.join("config/a.toml")).unwrap(), b"A");
        assert_eq!(fs::read(inst.join("resourcepacks/r.zip")).unwrap(), b"R");
        assert!(!inst.join("config/s.toml").exists());
    }

    #[test]
    fn overrides_bad_entry_writes_nothing() {
        for evil in ["overrides/../evil.txt", "overrides/config/../../evil.txt", "overrides/.doki/mods.json", "overrides/C:/x.txt", "overrides/config\\..\\x"] {
            let (d, p) = pack(&index(FABRIC, &[]), &[("overrides/config/ok.toml", b"A"), (evil, b"E")]);
            let inst = d.path().join("inst");
            let r = extract_overrides(&p, &inst);
            assert!(matches!(r, Err(McError::Invalid(_))), "{evil}: {r:?}");
            assert!(!inst.exists(), "{evil}: bir şey yazıldı");
            assert!(!d.path().join("evil.txt").exists());
        }
    }

    #[test]
    fn overrides_any_safe_folder_is_extracted() {
        let (d, p) = pack(&index(FABRIC, &[]), &[("overrides/options.txt", b"O"), ("overrides/kubejs/a.js", b"J")]);
        let inst = d.path().join("inst");
        extract_overrides(&p, &inst).unwrap();
        assert_eq!(fs::read(inst.join("options.txt")).unwrap(), b"O");
        assert_eq!(fs::read(inst.join("kubejs/a.js")).unwrap(), b"J");
    }

    #[test]
    fn index_paths_outside_old_whitelist_are_allowed() {
        let (_d, p) = pack(&index(FABRIC, &[entry("kubejs/a.js", CDN, "")]), &[]);
        assert_eq!(read_pack(&p).unwrap().files[0].path, "kubejs/a.js");
    }

    #[test]
    fn overrides_do_not_overwrite_existing() {
        let (d, p) = pack(&index(FABRIC, &[]), &[("overrides/config/a.toml", b"NEW")]);
        let inst = d.path().join("inst");
        fs::create_dir_all(inst.join("config")).unwrap();
        fs::write(inst.join("config/a.toml"), "OLD").unwrap();
        extract_overrides(&p, &inst).unwrap();
        assert_eq!(fs::read(inst.join("config/a.toml")).unwrap(), b"OLD");
    }

    fn mock_pack(s: &mockito::Server) -> (tempfile::TempDir, PathBuf) {
        let idx = index(
            FABRIC,
            &[
                entry("mods/a.jar", &format!("{}/f/a.jar", s.url()), ""),
                entry("config/sub/c.toml", &format!("{}/f/c.toml", s.url()), ""),
            ],
        );
        pack(&idx, &[("overrides/config/o.toml", b"O")])
    }

    #[test]
    fn install_pack_downloads_and_places_files() {
        let mut s = mockito::Server::new();
        let _a = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let _c = s.mock("GET", "/f/c.toml").with_body("abc").create();
        let (d, p) = mock_pack(&s);
        let inst = d.path().join("inst");
        let hosts = [format!("{}/", s.url())];
        let hosts: Vec<&str> = hosts.iter().map(|h| h.as_str()).collect();
        let info = install_pack_with(&p, &inst, &Modrinth::with_base(s.url()), &hosts).unwrap();
        assert_eq!(info.files.len(), 2);
        assert_eq!(fs::read(inst.join("mods/a.jar")).unwrap(), b"abc");
        assert_eq!(fs::read(inst.join("config/sub/c.toml")).unwrap(), b"abc");
        assert_eq!(fs::read(inst.join("config/o.toml")).unwrap(), b"O");
        let idx = ModIndex::load(&inst);
        assert_eq!(idx.mods.len(), 1);
        assert_eq!((idx.mods[0].file_name.as_str(), idx.mods[0].bundled), ("a.jar", false));
        assert!(!idx.mods[0].project_id.is_empty());
        let left: Vec<_> = fs::read_dir(mods::staging_dir(&inst)).map(|r| r.flatten().collect()).unwrap_or_default();
        assert!(left.is_empty(), "bekleme klasörü boş olmalı: {left:?}");
    }

    #[test]
    fn install_pack_failure_cleans_staging_and_can_undo() {
        let mut s = mockito::Server::new();
        let _a = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let _c = s.mock("GET", "/f/c.toml").with_body("WRONG").create(); // sha512 uyuşmaz
        let (d, p) = mock_pack(&s);
        let inst = d.path().join("inst");
        let hosts = [format!("{}/", s.url())];
        let hosts: Vec<&str> = hosts.iter().map(|h| h.as_str()).collect();
        let r = install_pack_with(&p, &inst, &Modrinth::with_base(s.url()), &hosts);
        assert!(matches!(r, Err(McError::Hash { .. })), "{r:?}");
        assert!(!inst.join("mods/a.jar").exists());
        let left: Vec<_> = fs::read_dir(mods::staging_dir(&inst)).map(|r| r.flatten().collect()).unwrap_or_default();
        assert!(left.is_empty(), "{left:?}");
        mods::undo_last(&inst).unwrap();
    }
}
