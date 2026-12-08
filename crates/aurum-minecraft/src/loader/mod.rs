mod fabric;
mod forge;
pub mod java;

use std::cmp::Ordering;
use std::path::Path;

pub use java::JavaFinder;

use crate::{cmp_mc, Loader, McError, Official};

/// Her ağ kaynağı enjekte edilebilir (testlerde mockito).
pub struct LoaderMeta {
    pub fabric_base: String,
    pub forge_maven: String,
    pub forge_promotions: String,
    pub neoforge_maven: String,
}

impl Default for LoaderMeta {
    fn default() -> Self {
        Self {
            fabric_base: "https://meta.fabricmc.net".into(),
            forge_maven: "https://maven.minecraftforge.net".into(),
            forge_promotions: "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json".into(),
            neoforge_maven: "https://maven.neoforged.net/releases".into(),
        }
    }
}

/// `21.1.222-beta` -> sayısal parçalar (`-`/`+` sonrası atılır).
pub(crate) fn cmp_loader_version(a: &str, b: &str) -> Ordering {
    let core = |s: &str| s.split(['-', '+']).next().unwrap_or("").to_string();
    cmp_mc(&core(a), &core(b))
}

impl LoaderMeta {
    pub fn new() -> Self {
        Self::default()
    }

    /// Önerilen sürüm başta. Vanilla için boş liste.
    pub fn loader_versions(&self, loader: Loader, mc: &str) -> Result<Vec<String>, McError> {
        match loader {
            Loader::Vanilla => Ok(vec![]),
            Loader::Fabric => self.fabric_versions(mc),
            Loader::Forge => self.forge_versions(mc),
            Loader::NeoForge => self.neoforge_versions(mc),
        }
    }

    /// Resmî launcher'ın kullanacağı `lastVersionId` değerini döner.
    pub fn install(
        &self,
        loader: Loader,
        mc: &str,
        lv: Option<&str>,
        official: &Official,
        java: &JavaFinder,
        cache: &Path,
    ) -> Result<String, McError> {
        match loader {
            Loader::Vanilla => Ok(mc.to_string()),
            Loader::Fabric => self.fabric_install(mc, lv, official),
            Loader::Forge | Loader::NeoForge => self.run_installer(loader, mc, lv, official, java, cache),
        }
    }
}

pub fn loader_versions(loader: Loader, mc: &str) -> Result<Vec<String>, McError> {
    LoaderMeta::new().loader_versions(loader, mc)
}

pub fn install(
    loader: Loader,
    mc: &str,
    lv: Option<&str>,
    official: &Official,
    java: &JavaFinder,
    cache: &Path,
) -> Result<String, McError> {
    LoaderMeta::new().install(loader, mc, lv, official, java, cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(url: &str) -> LoaderMeta {
        LoaderMeta {
            fabric_base: url.into(),
            forge_maven: url.into(),
            forge_promotions: format!("{url}/promotions_slim.json"),
            neoforge_maven: url.into(),
        }
    }

    fn xml(versions: &[&str]) -> String {
        let v: String = versions.iter().map(|v| format!("<version>{v}</version>")).collect();
        format!("<metadata><versioning><versions>{v}</versions></versioning></metadata>")
    }

    const FORGE_META: &str = "/net/minecraftforge/forge/maven-metadata.xml";
    const NEO_META: &str = "/net/neoforged/neoforge/maven-metadata.xml";

    #[test]
    fn fabric_lists_stable_first() {
        let mut s = mockito::Server::new();
        let _m = s
            .mock("GET", "/v2/versions/loader/1.21.1")
            .with_body(
                r#"[{"loader":{"version":"0.17.0-beta.1","stable":false}},
                    {"loader":{"version":"0.16.10","stable":true}},
                    {"loader":{"version":"0.16.9","stable":true}}]"#,
            )
            .create();
        let v = meta(&s.url()).loader_versions(Loader::Fabric, "1.21.1").unwrap();
        assert_eq!(v, vec!["0.16.10", "0.16.9", "0.17.0-beta.1"]);
    }

    #[test]
    fn fabric_install_writes_version_json() {
        let mut s = mockito::Server::new();
        let body = r#"{"id":"fabric-loader-0.16.10-1.21.1","inheritsFrom":"1.21.1"}"#;
        let _m = s
            .mock("GET", "/v2/versions/loader/1.21.1/0.16.10/profile/json")
            .with_body(body)
            .create();
        let d = tempfile::tempdir().unwrap();
        let o = Official { dot_minecraft: d.path().to_path_buf() };
        let id = meta(&s.url())
            .install(Loader::Fabric, "1.21.1", Some("0.16.10"), &o, &JavaFinder { candidates: vec![] }, d.path())
            .unwrap();
        assert_eq!(id, "fabric-loader-0.16.10-1.21.1");
        let f = d.path().join("versions/fabric-loader-0.16.10-1.21.1/fabric-loader-0.16.10-1.21.1.json");
        assert_eq!(std::fs::read_to_string(f).unwrap(), body);
    }

    #[test]
    fn forge_versions_filtered_by_mc() {
        let mut s = mockito::Server::new();
        let _m = s
            .mock("GET", FORGE_META)
            .with_body(xml(&["1.20.1-47.2.0", "1.19.2-43.1.1", "1.20.1-47.3.0", "1.20.1-47.10.0"]))
            .create();
        let _p = s.mock("GET", "/promotions_slim.json").with_status(500).create();
        let v = meta(&s.url()).loader_versions(Loader::Forge, "1.20.1").unwrap();
        assert_eq!(v, vec!["1.20.1-47.10.0", "1.20.1-47.3.0", "1.20.1-47.2.0"]);
    }

    #[test]
    fn forge_recommended_goes_first() {
        let mut s = mockito::Server::new();
        let _m = s
            .mock("GET", FORGE_META)
            .with_body(xml(&["1.20.1-47.2.0", "1.20.1-47.3.0", "1.20.1-47.4.0"]))
            .create();
        let _p = s
            .mock("GET", "/promotions_slim.json")
            .with_body(r#"{"promos":{"1.20.1-latest":"47.4.0","1.20.1-recommended":"47.3.0"}}"#)
            .create();
        let v = meta(&s.url()).loader_versions(Loader::Forge, "1.20.1").unwrap();
        assert_eq!(v, vec!["1.20.1-47.3.0", "1.20.1-47.4.0", "1.20.1-47.2.0"]);
    }

    #[test]
    fn neoforge_prefix_rule() {
        let mut s = mockito::Server::new();
        let _m = s
            .mock("GET", NEO_META)
            .with_body(xml(&[
                "21.0.144",
                "21.1.20",
                "21.1.222",
                "21.1.61-beta",
                "21.3.87",
                "20.4.224",
                "26.1.0.0-alpha.1+snapshot-1",
                "26.1.0.2-beta",
                "26.1.2.128",
                "26.1.2.130",
                "26.3.0.119",
            ]))
            .create();
        let m = meta(&s.url());
        let nf = |mc: &str| m.loader_versions(Loader::NeoForge, mc).unwrap();
        assert_eq!(nf("1.21.1"), vec!["21.1.222", "21.1.61-beta", "21.1.20"]);
        assert_eq!(nf("1.21"), vec!["21.0.144"]);
        assert_eq!(nf("1.20.4"), vec!["20.4.224"]);
        assert_eq!(nf("26.1.2"), vec!["26.1.2.130", "26.1.2.128"]);
        assert_eq!(nf("26.1"), vec!["26.1.0.2-beta"]);
        assert_eq!(nf("26.3"), vec!["26.3.0.119"]);
        // 1.20.2 öncesi desteklenmez
        assert!(nf("1.20.1").is_empty());
    }

    #[test]
    fn vanilla_returns_mc_id() {
        let d = tempfile::tempdir().unwrap();
        let o = Official { dot_minecraft: d.path().to_path_buf() };
        let m = meta("http://127.0.0.1:1");
        assert!(m.loader_versions(Loader::Vanilla, "1.21.1").unwrap().is_empty());
        let id = m.install(Loader::Vanilla, "1.21.1", None, &o, &JavaFinder { candidates: vec![] }, d.path()).unwrap();
        assert_eq!(id, "1.21.1");
    }

    #[test]
    fn forge_without_java_gives_hint() {
        let mut s = mockito::Server::new();
        let _m = s.mock("GET", FORGE_META).with_body(xml(&["1.20.1-47.3.0"])).create();
        let d = tempfile::tempdir().unwrap();
        let o = Official { dot_minecraft: d.path().to_path_buf() };
        for l in [Loader::Forge, Loader::NeoForge] {
            let e = meta(&s.url())
                .install(l, "1.20.1", Some("1.20.1-47.3.0"), &o, &JavaFinder { candidates: vec![] }, d.path())
                .unwrap_err();
            assert!(e.to_string().contains("once in the official launcher"), "{e}");
        }
    }
}

#[cfg(test)]
mod precondition_tests {
    use super::*;

    #[test]
    fn missing_launcher_profiles_gives_hint_and_creates_nothing() {
        let d = tempfile::tempdir().unwrap();
        let java = d.path().join("java.exe");
        std::fs::write(&java, b"").unwrap();
        let o = Official { dot_minecraft: d.path().join("mc") };
        let e = LoaderMeta::new()
            .install(Loader::Forge, "1.20.1", Some("1.20.1-47.3.0"), &o, &JavaFinder { candidates: vec![java] }, d.path())
            .unwrap_err();
        assert!(e.to_string().contains("launcher_profiles.json") && e.to_string().contains("once and close it"), "{e}");
        assert!(!o.dot_minecraft.join("launcher_profiles.json").exists());
    }
}
