use crate::download::DownloadTask;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AssetIndex {
    #[serde(default)]
    pub objects: BTreeMap<String, AssetObject>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

pub const RESOURCE_BASE: &str = "https://resources.download.minecraft.net";

impl AssetIndex {
    /// 生成按哈希去重后的资源对象下载任务。
    pub fn tasks(&self, objects_dir: &Path) -> Vec<DownloadTask> {
        let mut seen = HashSet::new();
        let mut tasks = Vec::new();
        for object in self.objects.values() {
            if object.hash.len() < 2 || !seen.insert(object.hash.clone()) {
                continue;
            }
            let prefix = &object.hash[..2];
            tasks.push(DownloadTask {
                url: format!("{}/{}/{}", RESOURCE_BASE, prefix, object.hash),
                path: objects_dir.join(prefix).join(&object.hash),
                sha1: Some(object.hash.clone()),
                size: Some(object.size),
            });
        }
        tasks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupes_by_hash() {
        let idx: AssetIndex = serde_json::from_str(r#"{"objects":{
          "a":{"hash":"abcdef0123456789abcdef0123456789abcdef01","size":3},
          "b":{"hash":"abcdef0123456789abcdef0123456789abcdef01","size":3}
        }}"#).unwrap();
        let tasks = idx.tasks(Path::new("assets/objects"));
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].size, Some(3));
        assert!(tasks[0].url.ends_with("/ab/abcdef0123456789abcdef0123456789abcdef01"));
    }
}
