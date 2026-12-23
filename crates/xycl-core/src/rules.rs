use serde::Deserialize;
use std::collections::BTreeMap;

/// 运行平台描述。`name` 取 Mojang 的命名：windows / osx / linux。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsInfo {
    pub name: String,
    pub arch: String,
    pub version: String,
}

impl OsInfo {
    pub fn new(name: &str, arch: &str, version: &str) -> Self {
        Self { name: name.to_string(), arch: arch.to_string(), version: version.to_string() }
    }

    /// 当前编译/运行主机；用于桌面验证与测试。
    pub fn host() -> Self {
        let name = match std::env::consts::OS {
            "windows" => "windows",
            "macos" | "ios" => "osx",
            "linux" => "linux",
            other => other,
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x86_64",
            "aarch64" => "arm64",
            "x86" => "x86",
            other => other,
        };
        Self::new(name, arch, "")
    }

    pub fn windows_x64() -> Self { Self::new("windows", "x86_64", "") }
    pub fn macos_arm64() -> Self { Self::new("osx", "arm64", "") }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuleOs {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<RuleOs>,
    #[serde(default)]
    pub features: Option<BTreeMap<String, bool>>,
}

fn rule_matches(rule: &Rule, os: &OsInfo, features: &BTreeMap<String, bool>) -> bool {
    if let Some(ro) = &rule.os {
        if let Some(name) = &ro.name {
            if name != &os.name {
                return false;
            }
        }
        if let Some(arch) = &ro.arch {
            if arch != &os.arch {
                return false;
            }
        }
        // 规则里的 version 是正则表达式；当前不解释，按不匹配处理。
        if ro.version.is_some() {
            return false;
        }
    }
    if let Some(wanted) = &rule.features {
        for (key, expected) in wanted {
            let actual = features.get(key).copied().unwrap_or(false);
            if actual != *expected {
                return false;
            }
        }
    }
    true
}

/// 按顺序计算规则集合：空规则视为允许，否则以后匹配的最后一条规则为准。
pub fn rules_allow(rules: &[Rule], os: &OsInfo, features: &BTreeMap<String, bool>) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule, os, features) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn btree(items: &[(&str, bool)]) -> BTreeMap<String, bool> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn empty_rules_allow() {
        assert!(rules_allow(&[], &OsInfo::host(), &BTreeMap::new()));
    }

    #[test]
    fn last_match_wins() {
        let rules: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#).unwrap();
        assert!(rules_allow(&rules, &OsInfo::windows_x64(), &BTreeMap::new()));
        assert!(!rules_allow(&rules, &OsInfo::macos_arm64(), &BTreeMap::new()));
    }

    #[test]
    fn feature_rule() {
        let rules: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#).unwrap();
        assert!(!rules_allow(&rules, &OsInfo::host(), &BTreeMap::new()));
        assert!(rules_allow(&rules, &OsInfo::host(), &btree(&[("is_demo_user", true)])));
    }
}
