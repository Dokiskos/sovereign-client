use std::time::Duration;

use serde::Deserialize;

use crate::{cmp_mc, McError};

const PROD_BASE: &str = "https://piston-meta.mojang.com";

pub(crate) fn http() -> Result<reqwest::blocking::Client, McError> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?)
}

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    url: String,
}

pub struct Mojang {
    base: String,
}

impl Default for Mojang {
    fn default() -> Self {
        Self::with_base(PROD_BASE)
    }
}

impl Mojang {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_base(base: impl Into<String>) -> Self {
        Self { base: base.into() }
    }

    fn manifest(&self) -> Result<Manifest, McError> {
        let url = format!("{}/mc/game/version_manifest_v2.json", self.base);
        http()?
            .get(url)
            .send()?
            .error_for_status()?
            .json()
            .map_err(|e| McError::Invalid(format!("could not read version list: {e}")))
    }

    /// The official dedicated server jar of `mc`: its download address.
    pub fn server_jar_url(&self, mc: &str) -> Result<String, McError> {
        let entry = self.manifest()?.versions.into_iter().find(|e| e.id == mc).ok_or_else(|| McError::NotFound(format!("Minecraft {mc}")))?;
        let v: serde_json::Value = http()?.get(&entry.url).send()?.error_for_status()?.json()?;
        v["downloads"]["server"]["url"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| McError::NotFound(format!("no server for Minecraft {mc}")))
    }

    /// `min`..=`max` aralığındaki release sürümleri, yeni sürüm başta.
    pub fn release_versions(&self, min: &str, max: &str) -> Result<Vec<String>, McError> {
        let mut v: Vec<String> = self
            .manifest()?
            .versions
            .into_iter()
            .filter(|e| e.kind == "release")
            .map(|e| e.id)
            .filter(|id| cmp_mc(id, min).is_ge() && cmp_mc(id, max).is_le())
            .collect();
        v.sort_by(|a, b| cmp_mc(b, a));
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_versions_filters_and_bounds() {
        let mut s = mockito::Server::new();
        let _m = s
            .mock("GET", "/mc/game/version_manifest_v2.json")
            .with_body(r#"{"versions":[
                {"id":"26.4","type":"release"},
                {"id":"26.4-snapshot-1","type":"snapshot"},
                {"id":"26.3","type":"release"},
                {"id":"1.16.5","type":"release"},
                {"id":"1.16.4","type":"release"}]}"#)
            .create();
        let m = Mojang::with_base(s.url());
        assert_eq!(m.release_versions("1.16.5", "26.3").unwrap(), vec!["26.3", "1.16.5"]);
    }

    #[test]
    fn network_failure_is_network_error() {
        let m = Mojang::with_base("http://127.0.0.1:1");
        assert!(matches!(m.release_versions("1.0", "9.0"), Err(crate::McError::Network(_))));
    }
}
