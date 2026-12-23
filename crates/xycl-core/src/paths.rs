use crate::error::{Error, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// 一次游戏目录（root）下的固定布局。
#[derive(Debug, Clone)]
pub struct GamePaths {
    pub root: PathBuf,
    pub versions: PathBuf,
    pub libraries: PathBuf,
    pub assets: PathBuf,
    pub assets_indexes: PathBuf,
    pub assets_objects: PathBuf,
    pub config: PathBuf,
    pub logs: PathBuf,
    pub saves: PathBuf,
    pub resourcepacks: PathBuf,
    pub shaderpacks: PathBuf,
    pub mods: PathBuf,
}

impl GamePaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            versions: root.join("versions"),
            libraries: root.join("libraries"),
            assets: root.join("assets"),
            assets_indexes: root.join("assets").join("indexes"),
            assets_objects: root.join("assets").join("objects"),
            config: root.join("config"),
            logs: root.join("logs"),
            saves: root.join("saves"),
            resourcepacks: root.join("resourcepacks"),
            shaderpacks: root.join("shaderpacks"),
            mods: root.join("mods"),
            root,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [
            &self.root,
            &self.versions,
            &self.libraries,
            &self.assets,
            &self.assets_indexes,
            &self.assets_objects,
            &self.config,
            &self.logs,
            &self.saves,
            &self.resourcepacks,
            &self.shaderpacks,
            &self.mods,
        ] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn version_dir(&self, id: &str) -> Result<PathBuf> {
        if !valid_component(id) {
            return Err(Error::InvalidInput(format!("invalid version id: {}", id)));
        }
        Ok(self.versions.join(id))
    }
}

/// 版本号只允许字母、数字、点、下划线、横线，避免路径穿越。
pub fn valid_component(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// 把 maven 相对路径变成安全的根目录相对路径。
pub fn safe_relative_path(relative: &str) -> Result<PathBuf> {
    if relative.is_empty() {
        return Err(Error::InvalidInput("empty relative path".into()));
    }
    let path = Path::new(relative);
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            _ => {
                return Err(Error::InvalidInput(format!(
                    "unsafe relative path: {}",
                    relative
                )))
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal() {
        assert!(safe_relative_path("../x").is_err());
        assert!(safe_relative_path("/abs").is_err());
        assert!(safe_relative_path("a/b/c.jar").is_ok());
        assert!(!valid_component("../x"));
        assert!(!valid_component(""));
        assert!(valid_component("26.4"));
    }
}
