use crate::error::Result;
use crate::http;
use crate::version::VersionJson;
use serde::Deserialize;
use std::collections::BTreeMap;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Deserialize)]
pub struct VersionManifest {
    #[serde(default)]
    pub latest: BTreeMap<String, String>,
    #[serde(default)]
    pub versions: Vec<ManifestVersion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub release_time: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
}

impl VersionManifest {
    pub fn find(&self, id: &str) -> Option<&ManifestVersion> {
        self.versions.iter().find(|v| v.id == id)
    }

    pub fn latest_release(&self) -> Option<&str> {
        self.latest.get("release").map(|s| s.as_str())
    }
}

pub fn fetch_manifest(agent: &ureq::Agent) -> Result<VersionManifest> {
    http::fetch_json(agent, VERSION_MANIFEST_URL)
}

pub fn fetch_manifest_with_source(agent: &ureq::Agent, source: &str) -> Result<VersionManifest> {
    http::fetch_json_with_source(agent, VERSION_MANIFEST_URL, source)
}

pub fn fetch_version_raw(agent: &ureq::Agent, url: &str) -> Result<String> {
    http::fetch_string(agent, url)
}

pub fn fetch_version_raw_with_source(agent: &ureq::Agent, url: &str, source: &str) -> Result<String> {
    http::fetch_string_with_source(agent, url, source)
}

pub fn parse_version(raw: &str) -> Result<VersionJson> {
    Ok(serde_json::from_str::<VersionJson>(raw)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_version() {
        let m: VersionManifest = serde_json::from_str(r#"{
          "latest": {"release": "26.4.1"},
          "versions": [
            {"id": "26.4.1", "type": "release", "url": "https://e/2641.json"},
            {"id": "26.4", "type": "release", "url": "https://e/264.json"}
          ]
        }"#).unwrap();
        assert_eq!(m.find("26.4").unwrap().url, "https://e/264.json");
        assert!(m.find("missing").is_none());
        assert_eq!(m.latest_release(), Some("26.4.1"));
    }
}
