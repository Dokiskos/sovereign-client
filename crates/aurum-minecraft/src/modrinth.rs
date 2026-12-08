//! Modrinth v2 istemcisi: arama, bağımlılık çözümleme, doğrulamalı indirme.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::{Loader, McError};

const PROD_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ModHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    #[serde(default)]
    pub author: String,
    /// The project's banner image, when it has one.
    #[serde(default)]
    pub featured_gallery: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ModFile {
    pub project_id: String,
    pub version_id: String,
    pub file_name: String,
    pub url: String,
    pub sha512: String,
    pub size: u64,
}

/// Bir Modrinth sürümünün özet bilgisi (`version_type`: release / beta / alpha).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct VersionInfo {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default = "release")]
    pub version_type: String,
    #[serde(default)]
    pub date_published: String,
}

fn release() -> String {
    "release".into()
}

#[derive(Deserialize)]
struct SearchResp {
    hits: Vec<ModHit>,
}

#[derive(Deserialize)]
struct Version {
    id: String,
    project_id: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    dependencies: Vec<Dep>,
    #[serde(default)]
    files: Vec<VFile>,
    #[serde(default = "release")]
    version_type: String,
    #[serde(default)]
    date_published: String,
}

/// release < beta < alpha; bilinmeyen tür en sona.
fn stability(kind: &str) -> u8 {
    match kind {
        "release" => 0,
        "beta" => 1,
        "alpha" => 2,
        _ => 3,
    }
}

#[derive(Deserialize)]
struct Dep {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

#[derive(Deserialize)]
struct VFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    hashes: Hashes,
}

#[derive(Deserialize, Default)]
struct Hashes {
    #[serde(default)]
    sha512: String,
}

#[derive(Deserialize)]
struct Project {
    title: String,
}

const MAX_UNSIZED: u64 = 1024 * 1024 * 1024;

/// `download` ile aynı dosya adı kuralı (ağa çıkmadan önce denetlenebilsin diye ayrı).
pub(crate) fn check_file_name(name: &str) -> Result<(), McError> {
    if name.contains(['/', '\\']) || name.contains("..") || crate::mrpack::safe_components(name).is_err() {
        return Err(McError::Invalid(format!("invalid file name: {name}")));
    }
    Ok(())
}

/// `<dir>/<ad>.<pid>-<sayaç>.doki-part`: kullanıcı dosyalarıyla çakışmayan geçici ad.
pub(crate) fn temp_path(dir: &Path, name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    dir.join(format!("{name}.{}-{n}.doki-part", std::process::id()))
}

fn loader_name(l: Loader) -> Result<&'static str, McError> {
    match l {
        Loader::Fabric => Ok("fabric"),
        Loader::Forge => Ok("forge"),
        Loader::NeoForge => Ok("neoforge"),
        Loader::Vanilla => Err(McError::Invalid("Mods cannot be installed on a Vanilla profile".into())),
    }
}

fn to_file(v: &Version) -> Result<ModFile, McError> {
    let f = v
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| v.files.first())
        .ok_or_else(|| McError::Invalid(format!("version {} has no files", v.id)))?;
    Ok(ModFile {
        project_id: v.project_id.clone(),
        version_id: v.id.clone(),
        file_name: f.filename.clone(),
        url: f.url.clone(),
        sha512: f.hashes.sha512.clone(),
        size: f.size,
    })
}

pub struct Modrinth {
    base: String,
    meta: reqwest::blocking::Client,
    dl: reqwest::blocking::Client,
}

impl Default for Modrinth {
    fn default() -> Self {
        Self::with_base(PROD_BASE)
    }
}

impl Modrinth {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_base(base: impl Into<String>) -> Self {
        let ua = concat!("SovereignClient/", env!("CARGO_PKG_VERSION"));
        let build = |total: u64| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(total))
                .user_agent(ua)
                .build()
                .expect("http istemcisi kurulamadı")
        };
        // Üstveri istekleri 10 sn; indirmeler büyük jar için 10 dk.
        Self { base: base.into(), meta: build(10), dl: build(600) }
    }

    fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, McError> {
        self.meta
            .get(format!("{}{}", self.base, path))
            .query(query)
            .send()?
            .error_for_status()?
            .json()
            .map_err(|e| McError::Invalid(format!("could not read Modrinth response: {e}")))
    }

    fn title(&self, project_id: &str) -> String {
        self.get_json::<Project>(&format!("/project/{project_id}"), &[])
            .map(|p| p.title)
            .unwrap_or_else(|_| project_id.to_string())
    }

    pub fn search(
        &self,
        query: &str,
        mc: &str,
        loader: Loader,
        project_type: &str,
        offset: u32,
    ) -> Result<Vec<ModHit>, McError> {
        let mut facets = vec![vec![format!("versions:{mc}")], vec![format!("project_type:{project_type}")]];
        match project_type {
            "mod" => facets.insert(0, vec![format!("categories:{}", loader_name(loader)?)]),
            // Iris runs OptiFine-format shaders too.
            "shader" => facets.insert(0, vec!["categories:iris".into(), "categories:optifine".into()]),
            "resourcepack" | "datapack" => {}
            "plugin" => facets.insert(0, vec!["categories:paper".into(), "categories:spigot".into(), "categories:bukkit".into()]),
            _ => return Err(McError::Invalid(format!("unknown content type: {project_type}"))),
        }
        let facets = serde_json::json!(facets).to_string();
        let r: SearchResp = self.get_json(
            "/search",
            &[
                ("query", query.to_string()),
                ("facets", facets),
                ("limit", "20".into()),
                ("offset", offset.to_string()),
            ],
        )?;
        Ok(r.hits)
    }

    /// Modpack araması (sürüm/yükleyici süzgeci yok; paket kendi sürümünü getirir).
    pub fn search_packs(&self, query: &str, offset: u32) -> Result<Vec<ModHit>, McError> {
        let r: SearchResp = self.get_json(
            "/search",
            &[
                ("query", query.to_string()),
                ("facets", r#"[["project_type:modpack"]]"#.to_string()),
                ("limit", "20".into()),
                ("offset", offset.to_string()),
            ],
        )?;
        Ok(r.hits)
    }

    fn versions(&self, project_id: &str, mc: &str, l: &str) -> Result<Vec<Version>, McError> {
        self.get_json(
            &format!("/project/{project_id}/version"),
            &[
                ("loaders", format!(r#"["{l}"]"#)),
                ("game_versions", format!(r#"["{mc}"]"#)),
            ],
        )
    }

    /// Mod ve zorunlu bağımlılıkları (kök başta). Kısmi sonuç dönmez.
    /// `installed`: profilde kurulu project_id'ler (uyumsuzluk kontrolü için).
    /// Sabitlenmemiş her proje için sürüm önceliği: en yeni release, yoksa en
    /// yeni beta, yoksa en yeni alfa. Sabitlenmiş `version_id` olduğu gibi kalır.
    /// Bu mc/loader için uyumlu dosya yoksa (sabitlenmiş bağımlılık dahil) `NotFound`.
    pub fn resolve(
        &self,
        project_id: &str,
        mc: &str,
        loader: Loader,
        installed: &[String],
    ) -> Result<Vec<ModFile>, McError> {
        let l = loader_name(loader)?;
        let mut seen: HashMap<String, String> = HashMap::new();
        let mut out = Vec::new();
        // (project_id, sabitlenmiş sürüm seçenekleri; boşsa sabitlenmemiş)
        let mut queue = std::collections::VecDeque::new();
        queue.push_back((Some(project_id.to_string()), Vec::<String>::new()));
        let conflict = |p: &str| {
            McError::Invalid(format!("different versions requested for {}, could not resolve", self.title(p)))
        };
        while let Some((pid, vids)) = queue.pop_front() {
            if let Some(p) = &pid {
                if let Some(have) = seen.get(p) {
                    if vids.is_empty() || vids.contains(have) {
                        continue;
                    }
                    return Err(conflict(p));
                }
            }
            let ver = if !vids.is_empty() {
                // Birden çok sabitleme = seçenekler: bu mc/loader'ı destekleyenlerden en yeni yayımlanan.
                let mut ok = Vec::new();
                let mut owner = pid.clone();
                for v in &vids {
                    let ver = self.get_json::<Version>(&format!("/version/{v}"), &[])?;
                    owner.get_or_insert_with(|| ver.project_id.clone());
                    let fits = (ver.game_versions.is_empty() || ver.game_versions.iter().any(|g| g == mc))
                        && (ver.loaders.is_empty() || ver.loaders.iter().any(|x| x == l));
                    if fits {
                        ok.push(ver);
                    }
                }
                let Some(i) = (0..ok.len()).max_by(|&a, &b| ok[a].date_published.cmp(&ok[b].date_published)) else {
                    // Bu mc/loader için uyumlu dosya yok sınıfı: NotFound.
                    return Err(McError::NotFound(format!(
                        "the pinned version of {} does not support {mc} {l}",
                        self.title(owner.as_deref().unwrap_or_default())
                    )));
                };
                let ver = ok.swap_remove(i);
                if let Some(have) = seen.get(&ver.project_id) {
                    if !vids.contains(have) {
                        return Err(conflict(&ver.project_id));
                    }
                    continue;
                }
                ver
            } else if let Some(p) = &pid {
                let mut vs = self.versions(p, mc, l)?;
                // API yeniden eskiye sıralar: en kararlı türün en yenisi.
                let Some(i) = (0..vs.len()).min_by_key(|&i| (stability(&vs[i].version_type), i)) else {
                    return Err(McError::NotFound(format!(
                        "no {mc} {l} version of {}",
                        self.title(p)
                    )));
                };
                vs.swap_remove(i)
            } else {
                continue;
            };
            seen.insert(ver.project_id.clone(), ver.id.clone());
            let queued_from = queue.len();
            for d in &ver.dependencies {
                match d.dependency_type.as_str() {
                    "incompatible" => {
                        if let Some(p) = &d.project_id {
                            if installed.contains(p) {
                                return Err(McError::Invalid(format!(
                                    "{} is incompatible with {}",
                                    self.title(&ver.project_id),
                                    self.title(p)
                                )));
                            }
                        }
                    }
                    "required" => {
                        let already = d.project_id.as_ref().is_some_and(|p| installed.contains(p));
                        if already {
                            continue;
                        }
                        // Aynı projeye birden çok giriş tek kuyruk öğesinde birleşir;
                        // herhangi biri sabitlenmemişse proje sabitlenmemiş sayılır.
                        let pin = d.version_id.clone();
                        let slot = d.project_id.as_ref().and_then(|p| {
                            queue.iter_mut().skip(queued_from).find(|(q, _)| q.as_ref() == Some(p))
                        });
                        match (slot, pin) {
                            (Some((_, vids)), Some(v)) if !vids.is_empty() => vids.push(v),
                            (Some((_, vids)), _) => vids.clear(),
                            (None, pin) => queue.push_back((d.project_id.clone(), pin.into_iter().collect())),
                        }
                    }
                    _ => {}
                }
            }
            out.push(to_file(&ver)?);
        }
        Ok(out)
    }

    /// The newest, most stable file of a resource pack or shader for `mc` (they have no dependencies).
    pub fn pack_file(&self, project_id: &str, mc: &str, project_type: &str) -> Result<ModFile, McError> {
        let loaders = match project_type {
            "resourcepack" => r#"["minecraft"]"#,
            "shader" => r#"["iris","optifine"]"#,
            "plugin" => r#"["paper","spigot","bukkit"]"#,
            "datapack" => r#"["datapack"]"#,
            _ => return Err(McError::Invalid(format!("unknown content type: {project_type}"))),
        };
        let mut vs: Vec<Version> = self.get_json(
            &format!("/project/{project_id}/version"),
            &[("loaders", loaders.to_string()), ("game_versions", format!(r#"["{mc}"]"#))],
        )?;
        let Some(i) = (0..vs.len()).min_by_key(|&i| (stability(&vs[i].version_type), i)) else {
            return Err(McError::NotFound(format!("no {mc} version of {}", self.title(project_id))));
        };
        to_file(&vs.swap_remove(i))
    }

    /// Files Modrinth has, by exact sha512: hash -> (project_id, version_id). Unknown hashes are absent.
    pub fn by_sha512(&self, hashes: &[String]) -> Result<HashMap<String, (String, String)>, McError> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let r: HashMap<String, Version> = self
            .meta
            .post(format!("{}/version_files", self.base))
            .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha512" }))
            .send()?
            .error_for_status()?
            .json()
            .map_err(|e| McError::Invalid(format!("could not read Modrinth response: {e}")))?;
        Ok(r.into_iter().map(|(h, v)| (h, (v.project_id, v.id))).collect())
    }

    /// Sürüm özetleri (tek istek, `/versions?ids=[...]`).
    pub fn version_infos(&self, ids: &[String]) -> Result<Vec<VersionInfo>, McError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids = serde_json::to_string(ids).map_err(|e| McError::Invalid(e.to_string()))?;
        self.get_json("/versions", &[("ids", ids)])
    }

    /// Modpack projesinin en yeni sürümündeki birincil `.mrpack`.
    pub fn latest_pack_file(&self, project_id: &str) -> Result<ModFile, McError> {
        let vs: Vec<Version> = self.get_json(&format!("/project/{project_id}/version"), &[])?;
        let v = vs
            .first()
            .ok_or_else(|| McError::NotFound(format!("no version of {}", self.title(project_id))))?;
        let mut f = to_file(v)?;
        if let Some(p) = v.files.iter().find(|f| f.primary && f.filename.ends_with(".mrpack")).or_else(|| v.files.iter().find(|f| f.filename.ends_with(".mrpack"))) {
            f.file_name = p.filename.clone();
            f.url = p.url.clone();
            f.sha512 = p.hashes.sha512.clone();
            f.size = p.size;
        }
        Ok(f)
    }

    /// Benzersiz geçici dosya -> boyut sınırı + sha512 doğrula -> yeniden adlandır.
    /// `f.size > 0` ise gövde tam bu boyutta olmalı; 0 ise en çok 1 GiB.
/// For each project: does it run on a dedicated server (Modrinth's `server_side` is not "unsupported").
    pub fn runs_on_server(&self, ids: &[String]) -> Result<HashMap<String, bool>, McError> {
        #[derive(Deserialize)]
        struct Sides {
            id: String,
            server_side: String,
        }
        let mut out = HashMap::new();
        for chunk in ids.chunks(100) {
            let list: Vec<Sides> = self.get_json("/projects", &[("ids", serde_json::to_string(chunk).unwrap_or_default())])?;
            out.extend(list.into_iter().map(|p| (p.id, p.server_side != "unsupported")));
        }
        Ok(out)
    }

    pub fn download(&self, f: &ModFile, dest_dir: &Path) -> Result<PathBuf, McError> {
        check_file_name(&f.file_name)?;
        std::fs::create_dir_all(dest_dir)?;
        let final_path = dest_dir.join(&f.file_name);
        let part = temp_path(dest_dir, &f.file_name);
        let limit = if f.size > 0 { f.size } else { MAX_UNSIZED };
        let res = (|| -> Result<(), McError> {
            let mut resp = self.dl.get(&f.url).send()?.error_for_status()?;
            let mut out = std::fs::File::create(&part)?;
            let mut h = Sha512::new();
            let mut total = 0u64;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = resp.read(&mut buf).map_err(|e| McError::Network(e.to_string()))?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > limit {
                    return Err(McError::Hash { file: f.file_name.clone() });
                }
                h.update(&buf[..n]);
                out.write_all(&buf[..n])?;
            }
            if f.size > 0 && total != f.size {
                return Err(McError::Hash { file: f.file_name.clone() });
            }
            out.flush()?;
            drop(out);
            let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if got != f.sha512.to_lowercase() {
                return Err(McError::Hash { file: f.file_name.clone() });
            }
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        std::fs::rename(&part, &final_path)?;
        Ok(final_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::Matcher;
    use sha2::{Digest, Sha512};

    fn hex512(b: &[u8]) -> String {
        Sha512::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    fn ver(project: &str, deps: &str, url: &str, hash: &str) -> String {
        format!(
            r#"[{{"id":"v-{project}","project_id":"{project}","dependencies":{deps},
            "files":[{{"url":"{url}","filename":"{project}.jar","primary":true,"size":3,"hashes":{{"sha512":"{hash}","sha1":"x"}}}}]}}]"#
        )
    }

    fn title(s: &mut mockito::Server, id: &str, t: &str) -> mockito::Mock {
        s.mock("GET", format!("/project/{id}").as_str())
            .with_body(format!(r#"{{"title":"{t}","slug":"{id}"}}"#))
            .create()
    }

    #[test]
    fn file_name_rule_matches_pack_paths() {
        for bad in ["", "a/b.jar", "a\\b.jar", "..", "a..b.jar", "C:x.jar", "con.jar", "a<b.jar", "a?.jar", "a\u{1}.jar", "a.jar.", "a.jar "] {
            assert!(check_file_name(bad).is_err(), "{bad:?}");
        }
        for ok in ["sodium-fabric-0.6.0+mc1.21.1.jar", "console.jar", "Mod Name.jar"] {
            assert!(check_file_name(ok).is_ok(), "{ok:?}");
        }
    }

    #[test]
    fn search_builds_facets() {
        let mut s = mockito::Server::new();
        let m = s
            .mock("GET", "/search")
            .match_query(Matcher::AllOf(vec![
                Matcher::UrlEncoded(
                    "facets".into(),
                    r#"[["categories:fabric"],["versions:1.21.1"],["project_type:mod"]]"#.into(),
                ),
                Matcher::UrlEncoded("limit".into(), "20".into()),
            ]))
            .with_body(r#"{"hits":[{"project_id":"P","slug":"sodium","title":"Sodium","description":"d","icon_url":null,"downloads":5}]}"#)
            .create();
        let hits = Modrinth::with_base(s.url())
            .search("sod", "1.21.1", Loader::Fabric, "mod", 0)
            .unwrap();
        m.assert();
        assert_eq!(hits[0].title, "Sodium");
        assert_eq!(hits[0].downloads, 5);
    }

    #[test]
    fn shader_search_asks_for_iris_or_optifine_and_works_without_a_loader() {
        let mut s = mockito::Server::new();
        let m = s
            .mock("GET", "/search")
            .match_query(Matcher::UrlEncoded(
                "facets".into(),
                r#"[["categories:iris","categories:optifine"],["versions:1.21.1"],["project_type:shader"]]"#.into(),
            ))
            .with_body(r#"{"hits":[{"project_id":"S","slug":"c","title":"Complementary","description":"d","icon_url":null,"downloads":5,"author":"EminGT","featured_gallery":"https://cdn/x.png"}]}"#)
            .create();
        let hits = Modrinth::with_base(s.url()).search("", "1.21.1", Loader::Vanilla, "shader", 0).unwrap();
        m.assert();
        assert_eq!((hits[0].author.as_str(), hits[0].featured_gallery.as_deref()), ("EminGT", Some("https://cdn/x.png")));
        assert!(Modrinth::with_base(s.url()).search("", "1.21.1", Loader::Vanilla, "world", 0).is_err());
    }

    #[test]
    fn search_packs_uses_modpack_facet_only() {
        let mut s = mockito::Server::new();
        let m = s
            .mock("GET", "/search")
            .match_query(Matcher::AllOf(vec![
                Matcher::UrlEncoded("query".into(), "fabulously".into()),
                Matcher::UrlEncoded("facets".into(), r#"[["project_type:modpack"]]"#.into()),
                Matcher::UrlEncoded("limit".into(), "20".into()),
                Matcher::UrlEncoded("offset".into(), "40".into()),
            ]))
            .with_body(r#"{"hits":[{"project_id":"1KVo5zza","slug":"fabulously-optimized","title":"Fabulously Optimized","description":"d","icon_url":null,"downloads":9}]}"#)
            .create();
        let hits = Modrinth::with_base(s.url()).search_packs("fabulously", 40).unwrap();
        m.assert();
        assert_eq!(hits[0].project_id, "1KVo5zza");
    }

    #[test]
    fn vanilla_search_is_invalid() {
        let m = Modrinth::with_base("http://127.0.0.1:1");
        assert!(matches!(m.search("x", "1.21.1", Loader::Vanilla, "mod", 0), Err(McError::Invalid(_))));
    }

    #[test]
    fn resolve_includes_required_deps() {
        let mut s = mockito::Server::new();
        let _a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(ver("sodium", r#"[{"project_id":"fabric-api","version_id":null,"dependency_type":"required"},{"project_id":"opt","version_id":null,"dependency_type":"optional"}]"#, "http://x/s.jar", "aa"))
            .create();
        let _b = s
            .mock("GET", "/project/fabric-api/version")
            .match_query(Matcher::Any)
            .with_body(ver("fabric-api", "[]", "http://x/f.jar", "bb"))
            .create();
        let files = Modrinth::with_base(s.url())
            .resolve("sodium", "1.21.1", Loader::Fabric, &[])
            .unwrap();
        let ids: Vec<_> = files.iter().map(|f| f.project_id.as_str()).collect();
        assert_eq!(ids, vec!["sodium", "fabric-api"]);
        assert_eq!(files[1].file_name, "fabric-api.jar");
    }

    #[test]
    fn missing_required_dependency_installs_nothing() {
        let mut s = mockito::Server::new();
        let _a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(ver("sodium", r#"[{"project_id":"fabric-api","version_id":null,"dependency_type":"required"}]"#, "http://x/s.jar", "aa"))
            .create();
        let _b = s.mock("GET", "/project/fabric-api/version")
            .match_query(Matcher::Any).with_body("[]").create();
        let _t = title(&mut s, "fabric-api", "Fabric API");
        let err = Modrinth::with_base(s.url())
            .resolve("sodium", "1.21.1", Loader::Fabric, &[])
            .unwrap_err();
        match err {
            McError::NotFound(m) => assert!(m.contains("Fabric API"), "{m}"),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn incompatible_with_installed_is_rejected() {
        let mut s = mockito::Server::new();
        let _a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(ver("sodium", r#"[{"project_id":"optifabric","version_id":null,"dependency_type":"incompatible"}]"#, "http://x/s.jar", "aa"))
            .create();
        let _t = title(&mut s, "sodium", "Sodium");
        let _o = title(&mut s, "optifabric", "OptiFabric");
        let err = Modrinth::with_base(s.url())
            .resolve("sodium", "1.21.1", Loader::Fabric, &["optifabric".to_string()])
            .unwrap_err();
        match err {
            McError::Invalid(m) => assert_eq!(m, "Sodium is incompatible with OptiFabric"),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn bad_hash_leaves_no_file() {
        let mut s = mockito::Server::new();
        let _d = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let dir = tempfile::tempdir().unwrap();
        let f = ModFile {
            project_id: "a".into(),
            version_id: "v".into(),
            file_name: "a.jar".into(),
            url: format!("{}/f/a.jar", s.url()),
            sha512: "00".into(),
            size: 3,
        };
        let r = Modrinth::with_base(s.url()).download(&f, dir.path());
        assert!(matches!(r, Err(McError::Hash { .. })));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn body_larger_or_smaller_than_declared_size_fails_and_leaves_nothing() {
        let mut s = mockito::Server::new();
        let _d = s.mock("GET", "/f/a.jar").with_body("abcdef").create();
        for size in [3u64, 9] {
            let dir = tempfile::tempdir().unwrap();
            let f = ModFile {
                project_id: "a".into(),
                version_id: "v".into(),
                file_name: "a.jar".into(),
                url: format!("{}/f/a.jar", s.url()),
                sha512: hex512(b"abcdef"),
                size,
            };
            let r = Modrinth::with_base(s.url()).download(&f, dir.path());
            assert!(matches!(r, Err(McError::Hash { .. })), "{size}: {r:?}");
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn good_hash_downloads() {
        let mut s = mockito::Server::new();
        let _d = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let dir = tempfile::tempdir().unwrap();
        let f = ModFile {
            project_id: "a".into(),
            version_id: "v".into(),
            file_name: "a.jar".into(),
            url: format!("{}/f/a.jar", s.url()),
            sha512: hex512(b"abc").to_uppercase(),
            size: 3,
        };
        let p = Modrinth::with_base(s.url()).download(&f, dir.path()).unwrap();
        assert_eq!(std::fs::read(p).unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    fn pinned_root(s: &mut mockito::Server, pin_json: &str) -> (mockito::Mock, mockito::Mock) {
        let a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(ver("sodium", r#"[{"project_id":"lib","version_id":"vlib","dependency_type":"required"}]"#, "http://x/s.jar", "aa"))
            .create();
        let b = s.mock("GET", "/version/vlib").with_body(pin_json).create();
        (a, b)
    }

    #[test]
    fn pinned_dependency_must_support_mc_and_loader() {
        let mut s = mockito::Server::new();
        let _m = pinned_root(&mut s, r#"{"id":"vlib","project_id":"lib","game_versions":["1.20.1"],"loaders":["fabric"],"files":[{"url":"u","filename":"l.jar","primary":true,"size":1,"hashes":{"sha512":"x"}}]}"#);
        let _t = title(&mut s, "lib", "Lib");
        let r = Modrinth::with_base(s.url()).resolve("sodium", "1.21.1", Loader::Fabric, &[]);
        // "Bu sürüm için uyumlu dosya yok" ile aynı sınıf: NotFound.
        assert!(matches!(r, Err(McError::NotFound(_))), "{r:?}");
    }

    #[test]
    fn pinned_dependency_ok_when_supported() {
        let mut s = mockito::Server::new();
        let _m = pinned_root(&mut s, r#"{"id":"vlib","project_id":"lib","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"u","filename":"l.jar","primary":true,"size":1,"hashes":{"sha512":"x"}}]}"#);
        let r = Modrinth::with_base(s.url()).resolve("sodium", "1.21.1", Loader::Fabric, &[]).unwrap();
        assert_eq!(r[1].version_id, "vlib");
    }

    #[test]
    fn conflicting_pin_is_an_error() {
        let mut s = mockito::Server::new();
        // sodium'un çözülen sürümü "v-sodium"; bir bağımlılık sodium'u başka sürüme sabitliyor.
        let _a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(ver("sodium", r#"[{"project_id":"sodium","version_id":"other","dependency_type":"required"}]"#, "http://x/s.jar", "aa"))
            .create();
        let _t = title(&mut s, "sodium", "Sodium");
        let r = Modrinth::with_base(s.url()).resolve("sodium", "1.21.1", Loader::Fabric, &[]);
        assert!(matches!(r, Err(McError::Invalid(_))), "{r:?}");
    }

    fn typed(id: &str, project: &str, kind: &str, deps: &str) -> String {
        format!(
            r#"{{"id":"{id}","project_id":"{project}","version_type":"{kind}","version_number":"{id}",
            "date_published":"2026-01-01T00:00:00Z","dependencies":{deps},
            "files":[{{"url":"http://x/{id}.jar","filename":"{id}.jar","primary":true,"size":1,"hashes":{{"sha512":"aa"}}}}]}}"#
        )
    }

    #[test]
    fn resolve_prefers_release_over_newer_beta() {
        let mut s = mockito::Server::new();
        let dep = r#"[{"project_id":"fabric-api","version_id":null,"dependency_type":"required"}]"#;
        // API yeniden eskiye sıralar: en yeni beta, sonra release, sonra alfa.
        let _a = s
            .mock("GET", "/project/sodium/version")
            .match_query(Matcher::Any)
            .with_body(format!(
                "[{},{},{}]",
                typed("s-beta", "sodium", "beta", dep),
                typed("s-rel", "sodium", "release", dep),
                typed("s-alpha", "sodium", "alpha", dep)
            ))
            .create();
        // Bağımlılıkta release yok: alfadan önce beta seçilir.
        let _b = s
            .mock("GET", "/project/fabric-api/version")
            .match_query(Matcher::Any)
            .with_body(format!(
                "[{},{},{}]",
                typed("f-alpha", "fabric-api", "alpha", "[]"),
                typed("f-beta", "fabric-api", "beta", "[]"),
                typed("f-beta-old", "fabric-api", "beta", "[]")
            ))
            .create();
        let r = Modrinth::with_base(s.url()).resolve("sodium", "1.21.1", Loader::Fabric, &[]).unwrap();
        let ids: Vec<_> = r.iter().map(|f| f.version_id.as_str()).collect();
        assert_eq!(ids, vec!["s-rel", "f-beta"]);
    }

    #[test]
    fn resolve_uses_beta_when_no_release_then_alpha() {
        let mut s = mockito::Server::new();
        let _a = s
            .mock("GET", "/project/a/version")
            .match_query(Matcher::Any)
            .with_body(format!("[{},{}]", typed("a-alpha", "a", "alpha", "[]"), typed("a-beta", "a", "beta", "[]")))
            .create();
        let _b = s
            .mock("GET", "/project/b/version")
            .match_query(Matcher::Any)
            .with_body(format!("[{}]", typed("b-alpha", "b", "alpha", "[]")))
            .create();
        let m = Modrinth::with_base(s.url());
        assert_eq!(m.resolve("a", "1.21.1", Loader::Fabric, &[]).unwrap()[0].version_id, "a-beta");
        assert_eq!(m.resolve("b", "1.21.1", Loader::Fabric, &[]).unwrap()[0].version_id, "b-alpha");
    }

    fn pinned(id: &str, project: &str, mc: &str, date: &str) -> String {
        format!(
            r#"{{"id":"{id}","project_id":"{project}","version_type":"release","game_versions":["{mc}"],"loaders":["fabric"],
            "date_published":"{date}","dependencies":[],
            "files":[{{"url":"http://x/{id}.jar","filename":"{id}.jar","primary":true,"size":1,"hashes":{{"sha512":"aa"}}}}]}}"#
        )
    }

    fn alt_root(s: &mut mockito::Server) -> mockito::Mock {
        // Modrinth'te aynı projeye birden çok sabitlenmiş sürüm = "bunlardan herhangi biri".
        let deps = r#"[{"project_id":"lib","version_id":"v1","dependency_type":"required"},
                       {"project_id":"lib","version_id":"v2","dependency_type":"required"},
                       {"project_id":"lib","version_id":"v3","dependency_type":"required"}]"#;
        s.mock("GET", "/project/bbe/version")
            .match_query(Matcher::Any)
            .with_body(format!("[{}]", typed("b1", "bbe", "release", deps)))
            .create()
    }

    #[test]
    fn multiple_pins_for_same_project_are_alternatives() {
        let mut s = mockito::Server::new();
        let _r = alt_root(&mut s);
        let _1 = s.mock("GET", "/version/v1").with_body(pinned("v1", "lib", "1.20.1", "2026-03-01T00:00:00Z")).create();
        let _2 = s.mock("GET", "/version/v2").with_body(pinned("v2", "lib", "1.21.1", "2026-01-01T00:00:00Z")).create();
        let _3 = s.mock("GET", "/version/v3").with_body(pinned("v3", "lib", "1.21.1", "2026-02-01T00:00:00Z")).create();
        let r = Modrinth::with_base(s.url()).resolve("bbe", "1.21.1", Loader::Fabric, &[]).unwrap();
        let ids: Vec<_> = r.iter().map(|f| f.version_id.as_str()).collect();
        // v1 bu mc'yi desteklemiyor; uyumlulardan en yeni yayımlanan (v3).
        assert_eq!(ids, vec!["b1", "v3"]);
    }

    #[test]
    fn alternatives_none_compatible_is_not_found() {
        let mut s = mockito::Server::new();
        let _r = alt_root(&mut s);
        for v in ["v1", "v2", "v3"] {
            let _ = s.mock("GET", format!("/version/{v}").as_str())
                .with_body(pinned(v, "lib", "1.20.1", "2026-01-01T00:00:00Z"))
                .create();
        }
        let _t = title(&mut s, "lib", "Lib");
        let r = Modrinth::with_base(s.url()).resolve("bbe", "1.21.1", Loader::Fabric, &[]);
        assert!(matches!(r, Err(McError::NotFound(_))), "{r:?}");
    }

    #[test]
    fn version_infos_reads_type_and_date() {
        let mut s = mockito::Server::new();
        let _v = s
            .mock("GET", "/versions")
            .match_query(Matcher::UrlEncoded("ids".into(), r#"["a1","b1"]"#.into()))
            .with_body(format!("[{},{}]", typed("a1", "a", "beta", "[]"), typed("b1", "b", "release", "[]")))
            .create();
        let v = Modrinth::with_base(s.url()).version_infos(&["a1".to_string(), "b1".to_string()]).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].version_type.as_str(), v[0].version_number.as_str()), ("a1", "beta", "a1"));
        assert_eq!(v[1].date_published, "2026-01-01T00:00:00Z");
    }
}
