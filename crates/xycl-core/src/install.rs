use crate::assets::AssetIndex;
use crate::download::{download_all_with_source, file_matches, DownloadEvent, DownloadSummary, DownloadTask};
use crate::error::{Error, Result};
use crate::http;
use crate::paths::{safe_relative_path, valid_component, GamePaths};
use crate::rules::OsInfo;
use crate::version::VersionJson;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub workers: usize,
    pub include_assets: bool,
    pub include_libraries: bool,
    pub os: OsInfo,
    pub features: BTreeMap<String, bool>,
    /// 下载源：official 直连 / bmclapi 国内镜像 / auto 自动切换。
    pub source: String,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            workers: 16,
            include_assets: true,
            include_libraries: true,
            os: OsInfo::host(),
            features: BTreeMap::new(),
            source: "auto".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InstallReport {
    pub version: String,
    pub libraries: usize,
    pub assets: usize,
    pub downloaded: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

pub type InstallProgress<'a> = &'a (dyn Fn(&str, &DownloadEvent) + Sync);

fn run_tasks(
    tasks: &[DownloadTask],
    workers: usize,
    phase: &str,
    source: &str,
    progress: Option<InstallProgress<'_>>,
) -> DownloadSummary {
    match progress {
        Some(cb) => {
            let wrapped = |event: &DownloadEvent| cb(phase, event);
            download_all_with_source(tasks, workers, source, Some(&wrapped))
        }
        None => download_all_with_source(tasks, workers, source, None),
    }
}

/// 根据 Mojang 版本 JSON 安装 26.4：版本文件、client jar、库与资源对象。
/// 每个文件写入前都会校验大小与 SHA-1；已存在且正确的文件会被跳过。
pub fn install_from_raw(
    game_dir: &Path,
    raw_json: &str,
    opts: &InstallOptions,
    progress: Option<InstallProgress<'_>>,
) -> Result<InstallReport> {
    let version: VersionJson = serde_json::from_str(raw_json)
        .map_err(|e| Error::Json(format!("version json: {}", e)))?;
    let paths = GamePaths::new(game_dir);
    paths.ensure()?;
    let version_dir = paths.version_dir(&version.id)?;
    fs::create_dir_all(&version_dir)?;
    fs::write(version_dir.join(format!("{}.json", version.id)), raw_json)?;

    let mut report = InstallReport { version: version.id.clone(), ..Default::default() };
    let mut tasks: Vec<DownloadTask> = Vec::new();
    let mut seen: HashSet<std::path::PathBuf> = HashSet::new();

    if let Some(client) = version.downloads.get("client") {
        let path = version_dir.join(format!("{}.jar", version.id));
        seen.insert(path.clone());
        tasks.push(DownloadTask {
            url: client.url.clone(),
            path,
            sha1: client.sha1.clone(),
            size: client.size,
        });
    }

    if opts.include_libraries {
        for (info, rel) in version.effective_libraries(&opts.os, &opts.features) {
            let rel = safe_relative_path(&rel)?;
            let path = paths.libraries.join(rel);
            if seen.insert(path.clone()) {
                report.libraries += 1;
                tasks.push(DownloadTask {
                    url: info.url.clone(),
                    path,
                    sha1: info.sha1.clone(),
                    size: info.size,
                });
            }
        }
    }

    let mut asset_tasks: Vec<DownloadTask> = Vec::new();
    if opts.include_assets {
        if let Some(asset_index) = &version.asset_index {
            if !valid_component(&asset_index.id) {
                return Err(Error::InvalidInput(format!(
                    "invalid asset index id: {}",
                    asset_index.id
                )));
            }
            let index_path = paths.assets_indexes.join(format!("{}.json", asset_index.id));
            if !file_matches(&index_path, asset_index.sha1.as_deref(), asset_index.size) {
                let index_task = DownloadTask {
                    url: asset_index.url.clone(),
                    path: index_path.clone(),
                    sha1: asset_index.sha1.clone(),
                    size: asset_index.size,
                };
                let summary = download_all_with_source(&[index_task], 1, &opts.source, None);
                if let Some((_, err)) = summary.failed.first() {
                    return Err(Error::Download(format!(
                        "asset index {}: {}",
                        asset_index.id, err
                    )));
                }
            }
            let raw_index = fs::read_to_string(&index_path)?;
            let index: AssetIndex = serde_json::from_str(&raw_index)
                .map_err(|e| Error::Json(format!("asset index {}: {}", asset_index.id, e)))?;
            asset_tasks = index.tasks(&paths.assets_objects);
            report.assets = asset_tasks.len();
        }
    }

    let mut first = run_tasks(&tasks, opts.workers, "客户端与库", &opts.source, progress);
    report.downloaded += first.downloaded;
    report.skipped += first.skipped;
    report.failed.extend(
        first
            .failed
            .drain(..)
            .map(|(p, e)| format!("{}: {}", p.display(), e)),
    );

    if !asset_tasks.is_empty() {
        let mut second = run_tasks(&asset_tasks, opts.workers, "资源文件", &opts.source, progress);
        report.downloaded += second.downloaded;
        report.skipped += second.skipped;
        report.failed.extend(
            second
                .failed
                .drain(..)
                .map(|(p, e)| format!("{}: {}", p.display(), e)),
        );
    }
    let _ = http::agent(); // 保留统一 Agent 构建入口，便于后续改用持久连接池
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_library_path() {
        let raw = r#"{
          "id": "x", "mainClass": "a.B",
          "libraries": [{"name": "g:a:1", "downloads": {"artifact": {"url": "https://e/a.jar", "path": "../../evil.jar"}}}]
        }"#;
        let dir = std::env::temp_dir().join("xycl-install-test-traversal");
        let err = install_from_raw(&dir, raw, &InstallOptions { include_assets: false, ..Default::default() }, None);
        assert!(err.is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
