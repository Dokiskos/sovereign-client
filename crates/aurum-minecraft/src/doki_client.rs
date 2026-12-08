//! Doki Client: Fabric + seçilmiş performans/HUD modları.
//!
//! Manifest (`data/doki-client.json`) `gen-doki-client` ile üretilir ve her
//! Minecraft sürümü için dosyaları `version_id` + `sha512` ile sabitler.
//! Kurulum "en yeniyi bul" yapmaz; yalnızca manifestteki dosyaları indirir.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::modrinth::{ModFile, Modrinth};
use crate::mods::{self, ModIndex};
use crate::{cmp_mc, McError};

/// Modrinth project id'leri (manifestte slug değil id tutulur).
pub const FABRIC_API_ID: &str = "P7dR8mSH";
pub const SODIUM_ID: &str = "AANobbMI";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DokiClientVersion {
    pub mc: String,
    pub fabric_loader: String,
    pub verified: bool,
    pub mods: Vec<ModFile>,
    /// Kullanıcının isteğe bağlı seçebileceği modlar (lisans nedeniyle pakette
    /// varsayılan değil). Her biri `mods` ile birlikte bağımlılık denetiminden geçmiştir.
    #[serde(default)]
    pub optional: Vec<OptionalMod>,
}

/// Bir sürüm için isteğe bağlı mod: kök proje ve `mods` içinde olmayan
/// bağımlılıkları (kök başta), `mods` gibi sabitlenmiş.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OptionalMod {
    pub project_id: String,
    pub files: Vec<ModFile>,
}

/// İsteğe bağlı modun arayüzde gösterilecek bilgisi (manifest düzeyinde, sürümden bağımsız).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OptionalInfo {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub desc_tr: String,
    pub license_note_tr: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Manifest {
    pub versions: Vec<DokiClientVersion>,
    #[serde(default)]
    pub optional_info: Vec<OptionalInfo>,
}

/// Aday listesindeki isteğe bağlı mod (`optional` bölümü).
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct OptionalCandidate {
    pub slug: String,
    pub title: String,
    pub desc_tr: String,
    pub license_note_tr: String,
}

/// Üretici aday listesindeki (`data/doki-client-candidates.json`) bir aday.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Candidate {
    pub slug: String,
    /// Bu Minecraft sürümlerinde aday hiç çözülmez.
    #[serde(default)]
    pub exclude_mc: Vec<String>,
}

impl Candidate {
    /// Aday bu Minecraft sürümünde çözülmeli mi.
    pub fn applies_to(&self, mc: &str) -> bool {
        !self.exclude_mc.iter().any(|x| x == mc)
    }
}

const EMBEDDED: &str = include_str!("../data/doki-client.json");

/// Manifesti okur; yeni sürüm başta.
pub fn parse_manifest(s: &str) -> Result<Vec<DokiClientVersion>, McError> {
    let mut m: Manifest =
        serde_json::from_str(s).map_err(|e| McError::Invalid(format!("could not read Doki Client manifest: {e}")))?;
    m.versions.sort_by(|a, b| cmp_mc(&b.mc, &a.mc));
    Ok(m.versions)
}

/// Manifestteki isteğe bağlı mod bilgileri.
pub fn parse_optional_info(s: &str) -> Result<Vec<OptionalInfo>, McError> {
    serde_json::from_str::<Manifest>(s)
        .map(|m| m.optional_info)
        .map_err(|e| McError::Invalid(format!("could not read Doki Client manifest: {e}")))
}

/// Gömülü manifestin isteğe bağlı mod bilgileri.
pub fn doki_client_optional_info() -> Vec<OptionalInfo> {
    parse_optional_info(EMBEDDED).expect("gömülü Doki Client manifesti bozuk")
}

/// Gömülü manifest. Yeni sürüm başta.
pub fn doki_client_versions() -> Vec<DokiClientVersion> {
    parse_manifest(EMBEDDED).expect("gömülü Doki Client manifesti bozuk")
}

/// Önceki manifestte doğrulanmış ve loader + mod listesi aynı kalan sürümler
/// `verified: true` kalır; diğer her şey `false`.
pub fn carry_verified(old: &[DokiClientVersion], new: &mut [DokiClientVersion]) {
    for n in new.iter_mut() {
        n.verified = old
            .iter()
            .any(|o| {
                o.verified
                    && o.mc == n.mc
                    && o.fabric_loader == n.fabric_loader
                    && o.mods == n.mods
                    && o.optional == n.optional
            });
    }
}

/// `files` içindekileri `mods`a project_id'ye göre tekil ekler. Aynı proje
/// farklı sürümle gelirse `is_newer(yeni, mevcut)` true ise yenisi yerine geçer.
/// Her çakışma için bir kayıt satırı döner.
pub fn merge_newer(
    mods: &mut Vec<ModFile>,
    files: Vec<ModFile>,
    mut is_newer: impl FnMut(&ModFile, &ModFile) -> Result<bool, McError>,
) -> Result<Vec<String>, McError> {
    let mut log = Vec::new();
    for f in files {
        match mods.iter_mut().find(|m| m.project_id == f.project_id) {
            None => mods.push(f),
            Some(have) if have.version_id == f.version_id => {}
            Some(have) => {
                let take = is_newer(&f, have)?;
                let (keep, drop) = if take { (&f, &*have) } else { (&*have, &f) };
                log.push(format!(
                    "conflict: {} {} and {}, kept newer {}",
                    f.project_id, drop.version_id, keep.version_id, keep.version_id
                ));
                if take {
                    *have = f;
                }
            }
        }
    }
    Ok(log)
}

/// Taze bir örneğe manifestteki sabitlenmiş dosyaları kurar (`bundled: true`).
/// İsteğe bağlı mod kurmaz; bkz. `install_doki_client_with`.
/// Hata olursa bu çağrının staging'de bıraktığı dosyalar silinir. İndirme ya da
/// snapshot hatasında `mods/` klasörüne hiç dokunulmamıştır. `ModIndex::add`
/// yarıda kalırsa bazı jar'lar `mods/` içine taşınmış olabilir: çağıran, kısmi
/// eklemeyi geri almak için `mods::undo_last` çağırmalıdır (snapshot alınmıştır).
pub fn install_doki_client(v: &DokiClientVersion, instance: &Path, modrinth: &Modrinth) -> Result<(), McError> {
    install_doki_client_with(v, &[], instance, modrinth)
}

/// `install_doki_client` + seçilen isteğe bağlı modlar (`chosen`: `v.optional`
/// içindeki `project_id` değerleri). İsteğe bağlı dosyalar `bundled: false` eklenir.
/// Bilinmeyen bir id hiçbir şey indirilmeden `Invalid` döner.
pub fn install_doki_client_with(
    v: &DokiClientVersion,
    chosen: &[String],
    instance: &Path,
    modrinth: &Modrinth,
) -> Result<(), McError> {
    let mut extra: Vec<ModFile> = Vec::new();
    for id in chosen {
        let o = v
            .optional
            .iter()
            .find(|o| &o.project_id == id)
            .ok_or_else(|| McError::Invalid(format!("no optional mod {id} for {}", v.mc)))?;
        for f in &o.files {
            let dup = v.mods.iter().chain(&extra).any(|m| m.project_id == f.project_id);
            if !dup {
                extra.push(f.clone());
            }
        }
    }
    let staging = mods::staging_dir(instance);
    let mut staged = Vec::new();
    let res = (|| {
        for f in v.mods.iter().chain(&extra) {
            staged.push(modrinth.download(f, &staging)?);
        }
        mods::snapshot(instance, "doki-client")?;
        let mut idx = ModIndex::load(instance);
        idx.add(v.mods.clone(), true)?;
        if !extra.is_empty() {
            idx.add(extra, false)?;
        }
        Ok(())
    })();
    if res.is_err() {
        // add başarıyla taşıdıklarını zaten staging'den çıkarmıştır; kalanlar silinir.
        for p in &staged {
            let _ = std::fs::remove_file(p);
        }
    }
    res
}

/// Lifts the game's 120 FPS cap (VSync stays as it is), once per instance and only where
/// options.txt still holds the game's default, so a choice the user made is never undone.
pub fn uncap_fps(instance: &Path) -> std::io::Result<()> {
    let marker = instance.join(".doki").join("fps-uncapped");
    if marker.exists() {
        return Ok(());
    }
    let path = instance.join("options.txt");
    let old = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    // (key, game default, ours); 260 is the slider's "Unlimited".
    let wanted = [("maxFps", "120", "260")];
    let mut lines: Vec<String> = old.lines().map(str::to_string).collect();
    for (key, default, ours) in wanted {
        match lines.iter_mut().find(|l| l.split_once(':').is_some_and(|(k, _)| k == key)) {
            Some(l) if l.split_once(':').is_some_and(|(_, v)| v == default) => *l = format!("{key}:{ours}"),
            Some(_) => {}
            None => lines.push(format!("{key}:{ours}")),
        }
    }
    let tmp = instance.join("options.txt.doki-tmp");
    std::fs::write(&tmp, lines.join("\n") + "\n")?;
    std::fs::rename(&tmp, &path)?;
    std::fs::create_dir_all(marker.parent().unwrap())?;
    std::fs::write(marker, "")
}

#[cfg(test)]
mod tests {
    #[test]
    fn fps_is_uncapped_once_and_user_choices_stay() {
        let t = tempfile::tempdir().unwrap();
        let opt = t.path().join("options.txt");
        std::fs::write(&opt, "version:4000\nmaxFps:120\nenableVsync:true\nfov:0.5\n").unwrap();
        super::uncap_fps(t.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&opt).unwrap(), "version:4000\nmaxFps:260\nenableVsync:true\nfov:0.5\n");
        // The user caps FPS again: a later launch leaves it.
        std::fs::write(&opt, "maxFps:120\n").unwrap();
        super::uncap_fps(t.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&opt).unwrap(), "maxFps:120\n");

        let u = tempfile::tempdir().unwrap();
        std::fs::write(u.path().join("options.txt"), "maxFps:144\n").unwrap();
        super::uncap_fps(u.path()).unwrap();
        assert_eq!(std::fs::read_to_string(u.path().join("options.txt")).unwrap(), "maxFps:144\n");

        let v = tempfile::tempdir().unwrap();
        super::uncap_fps(v.path()).unwrap();
        assert_eq!(std::fs::read_to_string(v.path().join("options.txt")).unwrap(), "maxFps:260\n");
    }

    use super::*;
    use sha2::{Digest, Sha512};

    fn hex512(b: &[u8]) -> String {
        Sha512::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    fn file(id: &str, url: String, sha: String) -> ModFile {
        ModFile {
            project_id: id.into(),
            version_id: format!("v-{id}"),
            file_name: format!("{id}.jar"),
            url,
            sha512: sha,
            size: 3,
        }
    }

    fn ver(mc: &str, verified: bool, mods: Vec<ModFile>) -> DokiClientVersion {
        DokiClientVersion { mc: mc.into(), fabric_loader: "0.16.10".into(), verified, mods, optional: vec![] }
    }

    #[test]
    fn optional_manifest_parses_and_defaults() {
        let s = r#"{"versions":[
            {"mc":"1.21.1","fabric_loader":"0.16.10","verified":false,"mods":[],
             "optional":[{"project_id":"NNAgCjsB","files":[
                {"project_id":"NNAgCjsB","version_id":"v1","file_name":"ec.jar","url":"u","sha512":"h","size":1}]}]},
            {"mc":"1.20.1","fabric_loader":"0.16.10","verified":false,"mods":[]}],
            "optional_info":[{"project_id":"NNAgCjsB","slug":"entityculling","title":"Entity Culling",
              "desc_tr":"Görünmeyen varlıkları çizmez.","license_note_tr":"Ticari kullanım yasak."}]}"#;
        let v = parse_manifest(s).unwrap();
        assert_eq!(v[0].optional.len(), 1);
        assert_eq!(v[0].optional[0].files[0].file_name, "ec.jar");
        assert!(v[1].optional.is_empty(), "eski biçim: optional yok -> boş");
        let info = parse_optional_info(s).unwrap();
        assert_eq!(info[0].slug, "entityculling");
        assert_eq!(info[0].license_note_tr, "Ticari kullanım yasak.");
        assert!(parse_optional_info(r#"{"versions":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn embedded_optional_entries_are_described_and_separate() {
        let info = doki_client_optional_info();
        for d in doki_client_versions() {
            for o in &d.optional {
                assert!(info.iter().any(|i| i.project_id == o.project_id), "{}: {} açıklamasız", d.mc, o.project_id);
                assert_eq!(o.files.first().map(|f| f.project_id.as_str()), Some(o.project_id.as_str()));
                for f in &o.files {
                    assert!(!d.mods.iter().any(|m| m.project_id == f.project_id), "{}: {} zaten mods içinde", d.mc, f.project_id);
                    assert_eq!(f.sha512.len(), 128);
                }
            }
        }
        for i in &info {
            assert!(!i.desc_tr.is_empty() && !i.license_note_tr.is_empty() && !i.title.is_empty(), "{}", i.slug);
        }
    }

    #[test]
    fn install_with_optional_installs_it_non_bundled() {
        let mut s = mockito::Server::new();
        let _a = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let _o = s.mock("GET", "/f/o.jar").with_body("ooo").create();
        let _l = s.mock("GET", "/f/l.jar").with_body("lll").create();
        let _x = s.mock("GET", "/f/x.jar").with_body("xxx").expect(0).create();
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        let mut v = ver("1.21.1", false, vec![file("a", format!("{}/f/a.jar", s.url()), hex512(b"abc"))]);
        v.optional = vec![
            OptionalMod {
                project_id: "o".into(),
                files: vec![
                    file("o", format!("{}/f/o.jar", s.url()), hex512(b"ooo")),
                    file("l", format!("{}/f/l.jar", s.url()), hex512(b"lll")),
                ],
            },
            OptionalMod { project_id: "x".into(), files: vec![file("x", format!("{}/f/x.jar", s.url()), hex512(b"xxx"))] },
        ];
        install_doki_client_with(&v, &["o".to_string()], &inst, &Modrinth::with_base(s.url())).unwrap();
        let idx = ModIndex::load(&inst);
        let got: Vec<_> = idx.mods.iter().map(|m| (m.project_id.as_str(), m.bundled)).collect();
        assert_eq!(got, vec![("a", true), ("o", false), ("l", false)]);
        assert!(inst.join("mods").join("o.jar").is_file());
        assert!(!inst.join("mods").join("x.jar").exists());
    }

    #[test]
    fn unknown_optional_is_invalid_and_downloads_nothing() {
        let mut s = mockito::Server::new();
        let a = s.mock("GET", "/f/a.jar").with_body("abc").expect(0).create();
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        let v = ver("1.21.1", false, vec![file("a", format!("{}/f/a.jar", s.url()), hex512(b"abc"))]);
        let r = install_doki_client_with(&v, &["nope".to_string()], &inst, &Modrinth::with_base(s.url()));
        assert!(matches!(r, Err(McError::Invalid(_))), "{r:?}");
        a.assert();
        assert!(ModIndex::load(&inst).mods.is_empty());
    }

    #[test]
    fn embedded_manifest_parses_and_is_sorted() {
        let v = doki_client_versions();
        assert!(!v.is_empty(), "manifest boş");
        for w in v.windows(2) {
            assert_eq!(cmp_mc(&w[0].mc, &w[1].mc), std::cmp::Ordering::Greater, "{} {}", w[0].mc, w[1].mc);
        }
        for d in &v {
            assert!(cmp_mc(&d.mc, "1.16.5").is_ge() && cmp_mc(&d.mc, "26.3").is_le(), "{}", d.mc);
            assert!(!d.fabric_loader.is_empty(), "{}", d.mc);
            let mut ids: Vec<_> = d.mods.iter().map(|m| m.project_id.as_str()).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), d.mods.len(), "{}: aynı mod iki kez", d.mc);
            for m in &d.mods {
                assert!(!m.version_id.is_empty(), "{} {}", d.mc, m.file_name);
                assert_eq!(m.sha512.len(), 128, "{} {}", d.mc, m.file_name);
                assert!(m.url.starts_with("https://cdn.modrinth.com/"), "{} {}", d.mc, m.url);
            }
        }
    }

    #[test]
    fn every_version_has_fabric_api_and_sodium() {
        for d in doki_client_versions() {
            let has = |id: &str| d.mods.iter().any(|m| m.project_id == id);
            assert!(has(FABRIC_API_ID), "{}: fabric-api yok", d.mc);
            assert!(has(SODIUM_ID), "{}: sodium yok", d.mc);
        }
    }

    #[test]
    fn only_really_launched_versions_are_verified() {
        // Yalnızca gerçek bir açılışla (Görev 10) denenen sürümler true olabilir; listeyi denemeyle birlikte güncelle.
        let v: Vec<_> = doki_client_versions().into_iter().filter(|d| d.verified).map(|d| d.mc).collect();
        // 26.3 with e4mc: launched into a world on 2026-12-06.
        assert_eq!(v, ["26.3"], "doğrulanmış görünen sürümler: {v:?}");
    }

    #[test]
    fn merge_keeps_newer_and_reports_conflicts() {
        let a1 = file("a", "u".into(), "h".into());
        let mut a2 = a1.clone();
        a2.version_id = "v-a2".into();
        let b = file("b", "u".into(), "h".into());
        let c = file("c", "u".into(), "h".into());
        let mut out = vec![a1.clone(), b.clone()];
        // a2, a1'den yeni: değiştirilir. b aynı sürüm: çakışma değil.
        let log = merge_newer(&mut out, vec![a2.clone(), b.clone(), c.clone()], |new, old| {
            Ok(new.version_id == "v-a2" && old.version_id == "v-a")
        })
        .unwrap();
        assert_eq!(out, vec![a2.clone(), b.clone(), c.clone()]);
        assert_eq!(log.len(), 1);
        assert!(log[0].contains("v-a2") && log[0].contains("v-a"), "{}", log[0]);
        // Eski sürüm gelirse mevcut (yeni) korunur ama yine kaydedilir.
        let log = merge_newer(&mut out, vec![a1.clone()], |_, _| Ok(false)).unwrap();
        assert_eq!(out[0], a2);
        assert_eq!(log.len(), 1);
        // Karşılaştırma hatası yayılır.
        let r = merge_newer(&mut out, vec![a1], |_, _| Err(McError::Invalid("x".into())));
        assert!(matches!(r, Err(McError::Invalid(_))));
    }

    #[test]
    fn failed_add_cleans_staging() {
        let mut s = mockito::Server::new();
        let _a = s.mock("GET", "/f/a.jar").with_body("abc").create();
        let _c = s.mock("GET", "/f/c.jar").with_body("ccc").create();
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        // İki proje aynı dosya adını kullanıyor: add ilk a.jar'ı taşır, ikincisinde
        // staging'de dosya kalmadığı için snapshot sonrasında yarıda kalır; c.jar staging'de kalır.
        let a = file("a", format!("{}/f/a.jar", s.url()), hex512(b"abc"));
        let mut a2 = a.clone();
        a2.project_id = "a2".into();
        let c = file("c", format!("{}/f/c.jar", s.url()), hex512(b"ccc"));
        let v = ver("1.21.1", false, vec![a, a2, c]);
        let r = install_doki_client(&v, &inst, &Modrinth::with_base(s.url()));
        assert!(matches!(r, Err(McError::Io(_))), "{r:?}");
        let staged = std::fs::read_dir(mods::staging_dir(&inst)).map(|r| r.count()).unwrap_or(0);
        assert_eq!(staged, 0, "staging temizlenmedi");
    }

    #[test]
    fn candidate_exclude_mc_skips_only_listed_versions() {
        let c: Candidate = serde_json::from_str(r#"{"slug":"iris","exclude_mc":["1.20.5","26.1"],"note":"x"}"#).unwrap();
        assert!(!c.applies_to("1.20.5"));
        assert!(!c.applies_to("26.1"));
        assert!(c.applies_to("1.20.4"));
        assert!(c.applies_to("26.1.1"), "önek değil, tam eşleşme");
        let plain: Candidate = serde_json::from_str(r#"{"slug":"sodium"}"#).unwrap();
        assert!(plain.exclude_mc.is_empty());
        assert!(plain.applies_to("1.20.5"));
    }

    #[test]
    fn candidates_file_parses_with_required_first() {
        #[derive(Deserialize)]
        struct F {
            candidates: Vec<Candidate>,
        }
        let f: F = serde_json::from_str(include_str!("../data/doki-client-candidates.json")).unwrap();
        let slugs: Vec<_> = f.candidates.iter().map(|c| c.slug.as_str()).collect();
        assert_eq!(&slugs[..2], &["fabric-api", "sodium"]);
    }

    #[test]
    fn parse_sorts_newest_first() {
        let s = r#"{"versions":[
            {"mc":"1.20.1","fabric_loader":"0.16.10","verified":false,"mods":[]},
            {"mc":"26.1","fabric_loader":"0.18.0","verified":true,"mods":[]},
            {"mc":"1.21.10","fabric_loader":"0.17.0","verified":false,"mods":[]},
            {"mc":"1.21.9","fabric_loader":"0.17.0","verified":false,"mods":[]}]}"#;
        let v = parse_manifest(s).unwrap();
        let mcs: Vec<_> = v.iter().map(|d| d.mc.as_str()).collect();
        assert_eq!(mcs, vec!["26.1", "1.21.10", "1.21.9", "1.20.1"]);
        assert!(v[0].verified);
    }

    #[test]
    fn bad_manifest_is_invalid() {
        assert!(matches!(parse_manifest("{"), Err(McError::Invalid(_))));
    }

    #[test]
    fn verified_kept_only_when_unchanged() {
        let a = file("a", "u".into(), "h".into());
        let b = file("b", "u".into(), "h".into());
        let mut b2 = b.clone();
        b2.version_id = "newer".into();
        let old = vec![
            ver("1.21.1", true, vec![a.clone(), b.clone()]),
            ver("1.20.1", true, vec![a.clone(), b.clone()]),
            ver("1.19.2", true, vec![a.clone()]),
            ver("1.18.2", false, vec![a.clone()]),
            ver("1.17.1", true, vec![a.clone()]),
        ];
        let mut opt_changed = ver("1.17.1", false, vec![a.clone()]);
        opt_changed.optional = vec![OptionalMod { project_id: "o".into(), files: vec![b.clone()] }];
        let mut loader_changed = ver("1.19.2", false, vec![a.clone()]);
        loader_changed.fabric_loader = "0.17.0".into();
        let mut new = vec![
            ver("26.1", false, vec![a.clone()]),
            ver("1.21.1", false, vec![a.clone(), b.clone()]),
            ver("1.20.1", false, vec![a.clone(), b2]),
            loader_changed,
            ver("1.18.2", true, vec![a.clone()]),
            opt_changed,
        ];
        carry_verified(&old, &mut new);
        let got: Vec<_> = new.iter().map(|d| (d.mc.as_str(), d.verified)).collect();
        assert_eq!(
            got,
            vec![
                ("26.1", false),
                ("1.21.1", true),
                ("1.20.1", false),
                ("1.19.2", false),
                ("1.18.2", false),
                ("1.17.1", false)
            ]
        );
    }

    #[test]
    fn install_uses_pinned_hash() {
        let mut s = mockito::Server::new();
        let _a = s.mock("GET", "/f/a.jar").with_body("abc").create();
        // Sunucu manifesttekinden farklı içerik döndürüyor.
        let _b = s.mock("GET", "/f/b.jar").with_body("evil").create();
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        let v = ver(
            "1.21.1",
            false,
            vec![
                file("a", format!("{}/f/a.jar", s.url()), hex512(b"abc")),
                file("b", format!("{}/f/b.jar", s.url()), hex512(b"xyz")),
            ],
        );
        let r = install_doki_client(&v, &inst, &Modrinth::with_base(s.url()));
        assert!(matches!(r, Err(McError::Hash { ref file }) if file == "b.jar"), "{r:?}");
        let staged = std::fs::read_dir(mods::staging_dir(&inst)).map(|r| r.count()).unwrap_or(0);
        assert_eq!(staged, 0, "staging temizlenmedi");
        assert!(!inst.join("mods").join("a.jar").exists());
        assert!(ModIndex::load(&inst).mods.is_empty());
    }

    #[test]
    fn install_adds_bundled_pinned_files() {
        let mut s = mockito::Server::new();
        let m = s.mock("GET", "/f/a.jar").with_body("abc").expect(1).create();
        let d = tempfile::tempdir().unwrap();
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        let v = ver("1.21.1", false, vec![file("a", format!("{}/f/a.jar", s.url()), hex512(b"abc"))]);
        install_doki_client(&v, &inst, &Modrinth::with_base(s.url())).unwrap();
        m.assert();
        assert_eq!(std::fs::read(inst.join("mods").join("a.jar")).unwrap(), b"abc");
        let idx = ModIndex::load(&inst);
        assert_eq!(idx.mods.len(), 1);
        assert_eq!(idx.mods[0].version_id, "v-a");
        assert!(idx.mods[0].bundled && idx.mods[0].enabled);
    }
}
