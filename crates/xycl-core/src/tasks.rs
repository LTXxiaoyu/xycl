//! 运行在后台线程上的桥方法：文件下载、加载器/版本安装等。

use crate::download::DownloadEvent;
use crate::event;
use crate::install::{install_from_raw, InstallOptions};
use crate::launcher::Launcher;
use crate::manifest;
use crate::rules::OsInfo;
use serde_json::json;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

const MAX_TEXT_BYTES: u64 = 262_144;

impl Launcher {
    /// 取得自身的 Arc，后台任务用。
    fn own(&self) -> Option<Arc<Launcher>> {
        self.self_ref.get().and_then(|weak| weak.upgrade())
    }

    /// 同步读取一段网络文本，最多 256 KB。失败返回空串。
    pub(crate) fn fetch_text(&self, url: &str) -> String {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return String::new();
        }
        let agent = crate::http::agent();
        let source = self.settings().download_source;
        for candidate in crate::http::attempt_urls(url, &source) {
            let Ok(resp) = agent.get(&candidate).call() else {
                continue;
            };
            let mut body = String::new();
            let _ = resp
                .into_reader()
                .take(MAX_TEXT_BYTES)
                .read_to_string(&mut body);
            return body;
        }
        String::new()
    }

    /// downloadFile(url, filename)：异步下载到游戏目录内，完成后回调 onDownloadComplete。
    pub(crate) fn start_download(&self, url: &str, filename: &str) {
        let Some(own) = self.own() else {
            emit_complete(filename, false, "启动器未就绪");
            return;
        };
        let url = url.to_string();
        let filename = filename.to_string();
        std::thread::spawn(move || {
            match download_into(&own, &url, &filename) {
                Ok(()) => emit_complete(&filename, true, "ok"),
                Err(e) => emit_complete(&filename, false, &e),
            }
        });
    }

    /// getLoaderVersions(loader, mc, seq)：XYCL 是内置引擎而不是加载器，没有可选加载器版本。
    pub(crate) fn start_loader_versions(&self, loader: &str, _mc: &str, seq: &str) {
        let arr: Vec<&str> = Vec::new();
        event::emit("onLoaderVersions", &[json!(seq), json!(loader), json!(arr)]);
    }

    /// installLoader(loader, mc, ver, seq)：下载 26.4 版本 JSON、client jar、库与资源。
    pub(crate) fn start_install_loader(&self, loader: &str, mc: &str, _ver: &str, seq: &str) {
        if loader != "xycl" && loader != "vanilla" {
            event::emit(
                "onLoaderInstalled",
                &[json!(seq), json!(false), json!(format!("不支持的加载器: {}", loader))],
            );
            return;
        }
        let Some(own) = self.own() else {
            event::emit("onLoaderInstalled", &[json!(seq), json!(false), json!("启动器未就绪")]);
            return;
        };
        if own.installing.swap(true, Ordering::SeqCst) {
            event::emit("onLoaderInstalled", &[json!(seq), json!(false), json!("已有安装任务正在进行")]);
            return;
        }
        let mc = mc.to_string();
        let seq = seq.to_string();
        std::thread::spawn(move || {
            let result = install_game_version(&own, &mc, &seq);
            own.installing.store(false, Ordering::SeqCst);
            match result {
                Ok(version) => {
                    own.update_settings(|s| s.selected_version = Some(version.clone()));
                    event::emit("onLoaderInstalled", &[json!(seq), json!(true), json!("ok")]);
                }
                Err(e) => {
                    event::emit("onLoaderInstalled", &[json!(seq), json!(false), json!(e)]);
                }
            }
        });
    }
}

fn emit_complete(filename: &str, ok: bool, message: &str) {
    event::emit(
        "onDownloadComplete",
        &[json!(filename), json!(ok), json!(message)],
    );
}

fn download_into(launcher: &Launcher, url: &str, filename: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("不支持的下载地址".to_string());
    }
    let path = launcher
        .relative(filename)
        .ok_or_else(|| "非法文件名".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {}", e))?;
    }
    let tmp = temp_sibling(&path);
    let agent = crate::http::agent();
    let source = launcher.settings().download_source;
    let result = (|| -> Result<(), String> {
        let mut last = String::new();
        let mut response = None;
        for candidate in crate::http::attempt_urls(url, &source) {
            match agent.get(&candidate).call() {
                Ok(resp) => {
                    response = Some(resp);
                    break;
                }
                Err(e) => last = crate::http::friendly_error(url, &e.to_string()),
            }
        }
        let resp = response.ok_or_else(|| last.clone())?;
        let mut reader = resp.into_reader();
        let mut file = fs::File::create(&tmp).map_err(|e| format!("写文件失败: {}", e))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("读取失败: {}", e))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| format!("写文件失败: {}", e))?;
        }
        file.flush().map_err(|e| format!("写文件失败: {}", e))?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            fs::rename(&tmp, &path).map_err(|e| format!("保存文件失败: {}", e))?;
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn temp_sibling(path: &Path) -> std::path::PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    path.with_file_name(format!("{}.part", name))
}

fn install_game_version(launcher: &Launcher, version_id: &str, seq: &str) -> Result<String, String> {
    event::emit("onLoaderProgress", &[json!(seq), json!(0), json!("download")]);
    let agent = crate::http::agent();
    let source = launcher.settings().download_source;
    let manifest = manifest::fetch_manifest_with_source(&agent, &source)
        .map_err(|e| format!("获取版本清单失败: {}", e))?;
    let entry = manifest
        .find(version_id)
        .ok_or_else(|| format!("版本清单中没有 {}", version_id))?;
    let raw = manifest::fetch_version_raw_with_source(&agent, &entry.url, &source)
        .map_err(|e| format!("获取版本 JSON 失败: {}", e))?;
    let settings = launcher.settings();
    let opts = InstallOptions {
        workers: settings.workers.clamp(1, 16),
        include_assets: settings.include_assets,
        include_libraries: true,
        os: OsInfo::host(),
        features: Default::default(),
        source: settings.download_source.clone(),
    };
    let report = install_from_raw(&launcher.root, &raw, &opts, Some(&|phase: &str, ev: &DownloadEvent| {
        let frac = if ev.total > 0 { ev.done as f64 / ev.total as f64 } else { 1.0 };
        // 第一阶段是客户端与库，第二阶段是资源文件。
        let pct = if phase.contains("资源") {
            55.0 + frac * 44.0
        } else {
            5.0 + frac * 50.0
        } as i64;
        let label = if phase.contains("资源") { "download-assets" } else { "download" };
        event::emit("onLoaderProgress", &[json!(seq), json!(pct), json!(label)]);
    }))
    .map_err(|e| format!("安装失败: {}", e))?;
    if !report.failed.is_empty() {
        return Err(format!(
            "有 {} 个文件下载失败: {}",
            report.failed.len(),
            report.failed.first().cloned().unwrap_or_default()
        ));
    }
    event::emit("onLoaderProgress", &[json!(seq), json!(100), json!("done")]);
    Ok(report.version)
}

impl Launcher {
    /// 微软设备码登录：向 WebView 推送验证码，后台轮询并保存账户。
    pub(crate) fn start_microsoft_login(&self) {
        let Some(own) = self.own() else {
            event::emit("xyclMicrosoftError", &[json!("启动器未就绪")]);
            return;
        };
        std::thread::spawn(move || {
            let agent = crate::http::agent();
            let code = match crate::auth::start_device_code(&agent) {
                Ok(code) => code,
                Err(e) => {
                    event::emit("xyclMicrosoftError", &[json!(format!("获取登录验证码失败: {}", e))]);
                    return;
                }
            };
            event::emit(
                "xyclMicrosoftCode",
                &[json!(code.user_code), json!(code.verification_uri), json!(code.message)],
            );
            let token = match crate::auth::wait_for_token(&agent, &code) {
                Ok(token) => token,
                Err(e) => {
                    event::emit("xyclMicrosoftError", &[json!(format!("登录未完成: {}", e))]);
                    event::emit("loadAccount", &[]);
                    return;
                }
            };
            let (profile, access_token) = match crate::auth::finish_microsoft_login(&agent, &token) {
                Ok(pair) => pair,
                Err(e) => {
                    event::emit("xyclMicrosoftError", &[json!(format!("登录失败: {}", e))]);
                    event::emit("loadAccount", &[]);
                    return;
                }
            };
            let uuid = format_uuid(&profile.id);
            let expires_at = token.expires_in.map(|secs| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() + secs)
                    .unwrap_or(0)
            });
            let account = crate::auth::Account::Microsoft {
                name: profile.name,
                uuid: uuid.clone(),
                access_token,
                refresh_token: token.refresh_token,
                expires_at,
            };
            own.update_settings(|s| {
                s.accounts.retain(|a| a.uuid() != uuid && a.name() != account.name());
                s.add_account(account);
                s.selected_account = Some(uuid);
            });
            event::emit("loadAccount", &[]);
        });
    }
}

fn format_uuid(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8], &clean[8..12], &clean[12..16], &clean[16..20], &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}
