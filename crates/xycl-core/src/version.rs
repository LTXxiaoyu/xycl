use crate::rules::{rules_allow, OsInfo, Rule};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type", default)]
    pub version_type: Option<String>,
    pub main_class: String,
    #[serde(default)]
    pub arguments: Arguments,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: BTreeMap<String, DownloadInfo>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub compliance_level: Option<u32>,
    #[serde(default)]
    pub release_time: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone)]
pub enum Argument {
    Literal(String),
    Conditional { rules: Vec<Rule>, value: Vec<String> },
}

impl<'de> Deserialize<'de> for Argument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            One(String),
            Many(Vec<String>),
        }
        #[derive(Deserialize)]
        struct Conditional {
            #[serde(default)]
            rules: Vec<Rule>,
            value: OneOrMany,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Literal(String),
            Conditional(Conditional),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Literal(s) => Argument::Literal(s),
            Raw::Conditional(c) => Argument::Conditional {
                rules: c.rules,
                value: match c.value {
                    OneOrMany::One(s) => vec![s],
                    OneOrMany::Many(v) => v,
                },
            },
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<DownloadInfo>,
    #[serde(default)]
    pub classifiers: BTreeMap<String, DownloadInfo>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: LibraryDownloads,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub natives: BTreeMap<String, String>,
    #[serde(default)]
    pub extract: Option<Extract>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadInfo {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

impl VersionJson {
    /// 当前平台允许的库，按 maven 相对路径去重。
    pub fn effective_libraries(
        &self,
        os: &OsInfo,
        features: &BTreeMap<String, bool>,
    ) -> Vec<(&DownloadInfo, String)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for lib in &self.libraries {
            if !rules_allow(&lib.rules, os, features) {
                continue;
            }
            if let Some(artifact) = &lib.downloads.artifact {
                let path = artifact.path.clone().unwrap_or_else(|| maven_path(&lib.name));
                if seen.insert(path.clone()) {
                    out.push((artifact, path));
                }
            }
        }
        out
    }

    /// 展开参数数组并替换 `${...}` 变量。
    pub fn build_arguments(
        &self,
        args: &[Argument],
        os: &OsInfo,
        features: &BTreeMap<String, bool>,
        vars: &BTreeMap<String, String>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for arg in args {
            match arg {
                Argument::Literal(s) => out.push(substitute(s, vars)),
                Argument::Conditional { rules, value } => {
                    if rules_allow(rules, os, features) {
                        out.extend(value.iter().map(|s| substitute(s, vars)));
                    }
                }
            }
        }
        out
    }
}

/// maven 坐标转相对路径：group:artifact:version[:classifier][@ext]。
pub fn maven_path(name: &str) -> String {
    let (coord, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 {
        return format!("{}.{}", coord, ext);
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let classifier = parts.get(3).copied();
    let file = match classifier {
        Some(c) => format!("{}-{}-{}.{}", artifact, version, c, ext),
        None => format!("{}-{}.{}", artifact, version, ext),
    };
    format!("{}/{}/{}/{}", group.replace('.', "/"), artifact, version, file)
}

pub fn substitute(arg: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = arg;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => {
                        out.push_str("${");
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("${");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.4.3"),
            "org/lwjgl/lwjgl/3.4.3/lwjgl-3.4.3.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.4.3:natives-macos-arm64"),
            "org/lwjgl/lwjgl/3.4.3/lwjgl-3.4.3-natives-macos-arm64.jar"
        );
        assert_eq!(maven_path("a:b:1@zip"), "a/b/1/b-1.zip");
    }

    #[test]
    fn substitutes_known_and_keeps_unknown() {
        let vars: BTreeMap<String, String> = [("a".to_string(), "X".to_string())].into_iter().collect();
        assert_eq!(substitute("--p=${a} --q=${b}", &vars), "--p=X --q=${b}");
    }

    fn sample() -> VersionJson {
        serde_json::from_str(r#"{
          "id": "test", "mainClass": "a.B",
          "arguments": {"game": ["--x", {"rules": [{"action":"allow","os":{"name":"windows"}}], "value": ["--win"]}], "jvm": []},
          "libraries": [
            {"name": "g:a:1", "downloads": {"artifact": {"path": "g/a/1/a-1.jar", "url": "https://e/x.jar", "sha1": "aa", "size": 1}}},
            {"name": "g:b:1", "rules": [{"action":"allow","os":{"name":"osx"}}], "downloads": {"artifact": {"url": "https://e/y.jar"}}}
          ]
        }"#).unwrap()
    }

    #[test]
    fn filters_libraries_by_os() {
        let v = sample();
        let libs = v.effective_libraries(&OsInfo::windows_x64(), &BTreeMap::new());
        assert_eq!(libs.len(), 1);
        assert_eq!(libs[0].1, "g/a/1/a-1.jar");
        let libs = v.effective_libraries(&OsInfo::macos_arm64(), &BTreeMap::new());
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[1].1, "g/b/1/b-1.jar");
    }

    #[test]
    fn expands_conditional_args() {
        let v = sample();
        let vars = BTreeMap::new();
        let win = v.build_arguments(&v.arguments.game, &OsInfo::windows_x64(), &BTreeMap::new(), &vars);
        assert_eq!(win, vec!["--x", "--win"]);
        let mac = v.build_arguments(&v.arguments.game, &OsInfo::macos_arm64(), &BTreeMap::new(), &vars);
        assert_eq!(mac, vec!["--x"]);
    }
}
