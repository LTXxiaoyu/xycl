use crate::error::{Error, Result};
use crate::http;
use sha1::{Digest, Sha1};
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// 一个待下载文件。`sha1`/`size` 至少提供一个才会做完整性校验。
#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Default, Clone)]
pub struct DownloadSummary {
    pub downloaded: usize,
    pub skipped: usize,
    pub failed: Vec<(PathBuf, String)>,
}

#[derive(Debug, Clone)]
pub struct DownloadEvent {
    pub done: usize,
    pub total: usize,
    pub downloaded: bool,
    pub path: PathBuf,
    pub error: Option<String>,
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

pub fn sha1_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

/// 本地文件是否已经满足期望的大小和 SHA-1。
pub fn file_matches(path: &Path, sha1: Option<&str>, size: Option<u64>) -> bool {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if !meta.is_file() {
        return false;
    }
    if let Some(size) = size {
        if meta.len() != size {
            return false;
        }
    }
    match sha1 {
        Some(want) => sha1_file(path).map(|got| got == want).unwrap_or(false),
        None => size.is_some(),
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".to_string());
    path.with_file_name(format!("{}.part", name))
}

fn fetch_once(agent: &ureq::Agent, task: &DownloadTask, url: &str, tmp: &Path) -> Result<()> {
    if let Some(parent) = task.path.parent() {
        fs::create_dir_all(parent)?;
    }
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| Error::Download(http::friendly_error(url, &e.to_string())))?;
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(tmp)?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| Error::Download(http::friendly_error(url, &e.to_string())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        total += n as u64;
    }
    file.flush()?;
    drop(file);
    if let Some(size) = task.size {
        if total != size {
            return Err(Error::Download(format!(
                "{}: size mismatch, expected {} got {}",
                url, size, total
            )));
        }
    }
    if let Some(want) = &task.sha1 {
        let got = hex(&hasher.finalize());
        if &got != want {
            return Err(Error::Download(format!(
                "{}: sha1 mismatch, expected {} got {}",
                url, want, got
            )));
        }
    }
    Ok(())
}

fn download_one(agent: &ureq::Agent, task: &DownloadTask, source: &str) -> Result<()> {
    let tmp = temp_path(&task.path);
    let mut last: Option<Error> = None;
    for (attempt, url) in http::attempt_urls(&task.url, source).into_iter().enumerate() {
        if let Err(e) = fetch_once(agent, task, &url, &tmp) {
            last = Some(e);
            let _ = fs::remove_file(&tmp);
            std::thread::sleep(Duration::from_millis(300 * (attempt + 1) as u64));
            continue;
        }
        if let Some(parent) = task.path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&tmp, &task.path)?;
        return Ok(());
    }
    Err(last.unwrap_or_else(|| Error::Download(format!("{}: failed", task.url))))
}

/// 并行下载一组任务；已存在且校验通过的文件直接跳过。
pub fn download_all(
    tasks: &[DownloadTask],
    workers: usize,
    progress: Option<&(dyn Fn(&DownloadEvent) + Sync)>,
) -> DownloadSummary {
    download_all_with_source(tasks, workers, "official", progress)
}

/// 同 `download_all`，但按下载源设置自动切换加速地址并回退直连。
pub fn download_all_with_source(
    tasks: &[DownloadTask],
    workers: usize,
    source: &str,
    progress: Option<&(dyn Fn(&DownloadEvent) + Sync)>,
) -> DownloadSummary {
    let total = tasks.len();
    if total == 0 {
        return DownloadSummary::default();
    }
    let source = source.to_string();
    let queue: Mutex<VecDeque<usize>> = Mutex::new((0..total).collect());
    let summary: Mutex<DownloadSummary> = Mutex::new(DownloadSummary::default());
    let done = AtomicUsize::new(0);
    let worker_count = workers.clamp(1, 32).min(total);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                let agent = http::agent();
                loop {
                    let idx = match queue.lock() {
                        Ok(mut q) => q.pop_front(),
                        Err(_) => None,
                    };
                    let Some(idx) = idx else {
                        break;
                    };
                    let task = &tasks[idx];
                    let existed =
                        file_matches(&task.path, task.sha1.as_deref(), task.size);
                    let result = if existed { Ok(()) } else { download_one(&agent, task, &source) };
                    let (ok, error) = match result {
                        Ok(()) => (true, None),
                        Err(e) => (false, Some(e.to_string())),
                    };
                    if let Ok(mut guard) = summary.lock() {
                        if ok && existed {
                            guard.skipped += 1;
                        } else if ok {
                            guard.downloaded += 1;
                        } else {
                            guard.failed.push((
                                task.path.clone(),
                                error.clone().unwrap_or_default(),
                            ));
                        }
                    }
                    let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                    if let Some(cb) = progress {
                        cb(&DownloadEvent {
                            done: d,
                            total,
                            downloaded: !existed,
                            path: task.path.clone(),
                            error,
                        });
                    }
                }
            });
        }
    });
    summary.into_inner().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_value() {
        assert_eq!(sha1_file(Path::new(".")).is_err(), true);
        let dir = std::env::temp_dir().join("xycl-download-test");
        let _ = fs::create_dir_all(&dir);
        let f = dir.join("a.bin");
        fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha1_file(&f).unwrap(),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert!(file_matches(&f, Some("a9993e364706816aba3e25717850c26c9cd0d89d"), Some(3)));
        assert!(!file_matches(&f, Some("bad"), Some(3)));
        assert!(!file_matches(&f, None, Some(4)));
        let _ = fs::remove_file(&f);
    }

    #[test]
    fn empty_download_is_noop() {
        let s = download_all(&[], 4, None);
        assert_eq!(s.downloaded, 0);
        assert_eq!(s.failed.len(), 0);
    }
}
