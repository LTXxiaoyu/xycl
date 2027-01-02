//! UI 桥的命令分发。所有方法都返回 JS 可直接使用的值，失败时返回空值而不是抛错。

use crate::auth::Account;
use crate::event;
use crate::launcher::Launcher;
use crate::platform;
use crate::CORE_VERSION;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

fn arg_str<'a>(args: &'a [Value], index: usize) -> &'a str {
    args.get(index).and_then(Value::as_str).unwrap_or("")
}

fn arg_i64(args: &[Value], index: usize) -> i64 {
    match args.get(index) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => *b as i64,
        _ => 0,
    }
}

fn arg_bool(args: &[Value], index: usize) -> bool {
    match args.get(index) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "1"),
        _ => false,
    }
}

impl Launcher {
    /// 执行一个 UI 桥方法。不 panic、不抛错。
    pub fn call(&self, method: &str, args: &[Value]) -> Value {
        if let Some(value) = self.dispatch(method, args) {
            return value;
        }
        self.ui_log(&format!("unhandled bridge method: {}", method));
        Value::Null
    }

    fn dispatch(&self, method: &str, args: &[Value]) -> Option<Value> {
        let value = match method {
            // ---------- 目录与基础信息 ----------
            "getDownloadPath" => json!(self.root.to_string_lossy()),
            "getAppVersion" => json!(CORE_VERSION),
            "getModsDir" => json!(self.paths.mods.to_string_lossy()),
            "getDownloadThreads" => json!(self.settings().workers.clamp(1, 16) as i64),
            "setDownloadThreads" => {
                let n = arg_i64(args, 0).clamp(1, 16) as usize;
                json!(self.update_settings(|s| s.workers = n))
            }
            "uiLog" => {
                self.ui_log(arg_str(args, 0));
                Value::Null
            }

            // ---------- 文件操作（相对 .minecraft） ----------
            "fileExists" => {
                let ok = self.relative(arg_str(args, 0)).map(|p| p.exists()).unwrap_or(false);
                json!(ok)
            }
            "fileSize" => {
                let size = self
                    .relative(arg_str(args, 0))
                    .and_then(|p| fs::metadata(p).ok())
                    .map(|m| m.len() as i64)
                    .unwrap_or(-1);
                json!(size)
            }
            "readFile" => {
                let text = self
                    .relative(arg_str(args, 0))
                    .and_then(|p| read_limited(&p, 64 * 1024 * 1024))
                    .unwrap_or_default();
                json!(text)
            }
            "saveFile" => {
                let ok = match self.relative(arg_str(args, 0)) {
                    Some(path) => {
                        let ok = path
                            .parent()
                            .map(fs::create_dir_all)
                            .transpose()
                            .map(|_| ())
                            .is_ok()
                            && fs::write(&path, arg_str(args, 1)).is_ok();
                        ok
                    }
                    None => false,
                };
                json!(ok)
            }
            "deleteFile" => {
                let ok = match self.relative(arg_str(args, 0)) {
                    Some(path) if path.is_dir() => fs::remove_dir_all(path).is_ok(),
                    Some(path) if path.exists() => fs::remove_file(path).is_ok(),
                    Some(_) => true,
                    None => false,
                };
                json!(ok)
            }
            "listVersionDir" => {
                let rel = arg_str(args, 0);
                json!(self.json_list_version_dir(rel))
            }
            "listDir" => json!(self.json_list_dir(arg_str(args, 0), None, true)),
            "listDirExt" => {
                let ext = arg_str(args, 1);
                let ext = if ext.is_empty() { None } else { Some(ext) };
                json!(self.json_list_dir(arg_str(args, 0), ext, false))
            }

            // ---------- 网络与异步任务 ----------
            "downloadFile" => {
                self.start_download(arg_str(args, 0), arg_str(args, 1));
                Value::Null
            }
            "fetchText" => json!(self.fetch_text(arg_str(args, 0))),
            "microsoftLogin" => {
                self.start_microsoft_login();
                Value::Null
            }
            "installLoader" => {
                self.start_install_loader(
                    arg_str(args, 0),
                    arg_str(args, 1),
                    arg_str(args, 2),
                    arg_str(args, 3),
                );
                Value::Null
            }
            "isLoaderInstalling" => json!(self.installing.load(Ordering::SeqCst)),
            "getLoaderVersions" => {
                self.start_loader_versions(arg_str(args, 0), arg_str(args, 1), arg_str(args, 2));
                Value::Null
            }

            // ---------- 版本 ----------
            "getInstalledVersions" => json!(self.json_installed_versions()),
            "deleteVersion" => {
                let id = arg_str(args, 0);
                let ok = self
                    .paths
                    .version_dir(id)
                    .ok()
                    .map(|dir| fs::remove_dir_all(dir).is_ok())
                    .unwrap_or(false);
                json!(ok)
            }
            "setCurrentVersion" => {
                let id = arg_str(args, 0).to_string();
                if !id.is_empty() {
                    self.update_settings(|s| s.selected_version = Some(id));
                }
                Value::Null
            }
            "getModGameVersion" => {
                let s = self.settings();
                json!(format!("{} / xycl", s.selected_version.unwrap_or_default()))
            }

            // ---------- 设置 ----------
            "getSettings" => json!(self.json_settings()),
            "setJvmArgs" => {
                let value = arg_str(args, 0).to_string();
                json!(self.update_settings(|s| s.jvm_args = value))
            }
            "setLang" => {
                let mode = arg_str(args, 0).to_ascii_lowercase();
                if !matches!(mode.as_str(), "auto" | "zh" | "en") {
                    json!(false)
                } else {
                    json!(self.update_settings(|s| s.ui_language = mode))
                }
            }
            "setDark" => {
                let mode = arg_str(args, 0).to_ascii_lowercase();
                if !matches!(mode.as_str(), "auto" | "on" | "off") {
                    json!(false)
                } else {
                    json!(self.update_settings(|s| s.dark_mode = mode))
                }
            }
            "setSource" => {
                let source = arg_str(args, 0).trim().to_ascii_lowercase();
                if source.is_empty() {
                    json!(false)
                } else {
                    json!(self.update_settings(|s| s.download_source = source))
                }
            }
            "setIsolate" => {
                let on = arg_bool(args, 0);
                json!(self.update_settings(|s| s.version_isolation = on))
            }
            "setGameLanguage" => {
                let lang = arg_str(args, 0).to_string();
                if !lang.is_empty() {
                    self.update_settings(|s| s.game_language = lang);
                }
                Value::Null
            }
            "getSystemLang" => json!("en"),
            "isSystemDark" => json!(false),
            "getMemoryInfo" => json!(self.json_memory_info()),
            "setMemory" => {
                let mb = arg_i64(args, 0);
                if mb <= 0 {
                    json!(self.update_settings(|s| {
                        s.memory_auto = true;
                        s.memory_mb = 0;
                    }))
                } else {
                    let mb = mb.clamp(512, 65536) as u32;
                    json!(self.update_settings(|s| {
                        s.memory_auto = false;
                        s.memory_mb = mb;
                    }))
                }
            }

            // ---------- 渲染 / 驱动 ----------
            "getRenderer" => json!(self.settings().renderer),
            "getRendererOptions" => json!("[{\"id\":\"metal\",\"name\":\"XYCL Metal\"}]"),
            "setRenderer" => {
                let id = arg_str(args, 0).to_ascii_lowercase();
                let ok = id == "metal";
                if ok {
                    self.update_settings(|s| s.renderer = id);
                }
                json!(ok)
            }
            "getGpuDriverOptions" => json!(self.json_gpu_driver_options()),
            "getGpuDriver" => json!(self.settings().gpu_driver),
            "setGpuDriver" => {
                let mode = arg_str(args, 0).to_ascii_lowercase();
                let ok = matches!(mode.as_str(), "system" | "auto");
                if ok {
                    self.update_settings(|s| s.gpu_driver = mode);
                }
                json!(ok)
            }

            // ---------- 背景 ----------
            "getBackground" => json!(self.json_background()),
            "clearBackground" => {
                self.update_settings(|s| {
                    s.background_path = None;
                    s.background_kind = None;
                });
                Value::Null
            }
            "useBuiltinBackground" => {
                let name = arg_str(args, 0);
                if is_plain_file_name(name) {
                    self.update_settings(|s| {
                        s.background_path = Some(format!("bg/{}", name));
                        s.background_kind = Some("image".to_string());
                    });
                }
                Value::Null
            }
            "setBackgroundPath" => {
                // 宿主选完文件后回调；相对或绝对路径都可以。
                let path = arg_str(args, 0).to_string();
                let kind = arg_str(args, 1).to_string();
                let accepted = !path.is_empty() && (Path::new(&path).is_absolute());
                if accepted {
                    self.update_settings(|s| {
                        s.background_path = Some(path);
                        s.background_kind = if kind.is_empty() { Some("image".into()) } else { Some(kind) };
                    });
                }
                json!(accepted)
            }

            // ---------- 账户 ----------
            "listAccounts" | "selectAccount" | "deleteAccount" | "createAccount" => {
                json!(self.account_command(method, args))
            }

            // ---------- 模组 / 资源 ----------
            "listMods" => json!(self.json_list_mods()),
            "deleteMod" => json!(self.delete_mod(arg_str(args, 0))),
            "setModEnabled" => {
                let name = arg_str(args, 0);
                let enabled = arg_bool(args, 1);
                json!(self.set_mod_enabled(name, enabled))
            }

            // ---------- 日志 / 缓存 ----------
            "listLogs" => json!(self.json_list_logs()),
            "readLog" => json!(self.read_log(arg_str(args, 0))),
            "shareLog" => {
                self.share_log(arg_str(args, 0));
                Value::Null
            }
            "clearCache" => json!(self.clear_cache()),

            // ---------- 存档（地图） ----------
            "listWorlds" => json!(self.json_list_worlds()),
            "importWorld" => json!(self.json_import_world(arg_str(args, 0))),
            "exportWorld" => json!(self.json_export_world(arg_str(args, 0))),
            "deleteWorld" => json!(self.json_delete_world(arg_str(args, 0))),

            // ---------- 皮肤 ----------
            "listSkins" => json!(self.json_list_skins()),
            "deleteSkin" => json!(self.delete_skin(arg_str(args, 0))),
            "importSkinPath" => json!(self.import_skin_path(arg_str(args, 0))),

            // ---------- 光影包 ----------
            "listShaderPacks" => json!(self.json_list_shaderpacks()),
            "setShaderPack" => json!(self.set_shaderpack(arg_str(args, 0))),
            "deleteShaderPack" => json!(self.delete_shaderpack(arg_str(args, 0))),
            "importShaderPackPath" => json!(self.import_shaderpack_path(arg_str(args, 0))),

            // ---------- 模组导入 ----------
            "importModPath" => {
                self.import_mod_path(arg_str(args, 0));
                Value::Null
            }
            "checkModConflicts" => json!(r#"{"ok":true,"conflicts":[],"missing":[],"cancelled":true,"total":0}"#),
            "cancelModCheck" => Value::Null,

            // ---------- 键位布局 ----------
            "getControlLayout" => json!(self.get_control_layout(arg_str(args, 0))),
            "saveControlLayout" => json!(self.save_control_layout(arg_str(args, 0))),
            "useControlLayout" => json!(self.use_control_layout(arg_str(args, 0))),
            "resetControlLayout" => json!(self.reset_control_layout()),
            "importControlPath" => json!(self.import_control_path(arg_str(args, 0))),

            // ---------- 设备 / 网络 ----------
            "joinRoom" => {
                let raw = arg_str(args, 0);
                let normalized = normalize_server_addr(raw);
                if let Ok(mut guard) = self.inner.lock() {
                    guard.pending_server = normalized.clone();
                    if normalized.is_some() { guard.pending_world = None; }
                }
                json!(normalized.unwrap_or_default())
            }
            "stopRoom" => {
                if let Ok(mut guard) = self.inner.lock() {
                    guard.pending_server = None;
                }
                Value::Null
            }
            "selectWorld" => {
                let raw = arg_str(args, 0);
                let chosen = self.resolve_world_name(&raw);
                if let Ok(mut guard) = self.inner.lock() {
                    guard.pending_world = chosen.clone();
                    if chosen.is_some() { guard.pending_server = None; }
                }
                json!(chosen.unwrap_or_default())
            }
            "roomStatus" => json!("{}"),
            "getLocalIp" => json!(self.local_ip()),
            "testPort" => {
                self.start_port_test(arg_str(args, 0), arg_i64(args, 1));
                Value::Null
            }
            "requestAllFiles" => json!(true),
            "xyOldDataInfo" => json!("{}"),
            "xyMigrateOldData" => Value::Null,

            // ---------- 退出痕迹 / 失败原因 ----------
            "readExitTrace" => json!(self.read_exit_trace()),
            "consumeAbnormalExit" => json!(self.consume_abnormal_exit()),
            "consumeStartupFailure" => json!(self.consume_startup_failure()),

            // ---------- 启动 ----------
            "launchGame" => {
                self.request_launch();
                Value::Null
            }

            // ---------- 开发者模式 ----------
            "isDevModeUnlocked" => json!(self.inner.lock().map(|g| g.dev_unlocked).unwrap_or(false)),
            "lockDevMode" => {
                if let Ok(mut guard) = self.inner.lock() {
                    guard.dev_unlocked = false;
                }
                Value::Null
            }
            "unlockDevMode" => json!(self.unlock_dev_mode(arg_str(args, 0))),

            _ => return None,
        };
        Some(value)
    }

    fn json_settings(&self) -> String {
        let s = self.settings();
        json!({
            "jvmArgs": s.jvm_args,
            "lang": s.ui_language,
            "dark": s.dark_mode,
            "source": s.download_source,
            "isolate": s.version_isolation,
        })
        .to_string()
    }

    fn json_memory_info(&self) -> String {
        let s = self.settings();
        let (total, free) = platform::memory_mb().unwrap_or((4096, 2048));
        let min = 512u64;
        let max = 1024u64.max((total.saturating_sub(1024)).min(8192));
        let recommended = 1024u64.max(total / 4).min(max);
        let auto = s.memory_auto || s.memory_mb == 0;
        let current = if auto { recommended } else { (s.memory_mb as u64).clamp(min, max) };
        json!({
            "min": min,
            "max": max,
            "recommended": recommended,
            "current": current,
            "total": total,
            "free": free,
            "auto": auto,
        })
        .to_string()
    }

    fn json_gpu_driver_options(&self) -> String {
        json!([{"id": "system", "name": "系统默认"}]).to_string()
    }

    fn json_background(&self) -> String {
        let s = self.settings();
        let Some(path) = s.background_path else {
            return "{}".to_string();
        };
        if path.is_empty() {
            return "{}".to_string();
        }
        let p = Path::new(&path);
        // 绝对路径必须真实存在；相对路径只允许内置的 bg/<文件名>。
        let valid = if p.is_absolute() {
            p.is_file()
        } else {
            path.starts_with("bg/") && is_plain_file_name(path.trim_start_matches("bg/"))
        };
        if !valid {
            return "{}".to_string();
        }
        json!({ "path": path, "kind": s.background_kind.unwrap_or_else(|| "image".into()) }).to_string()
    }

    fn json_installed_versions(&self) -> String {
        let mut names = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.paths.versions) {
            for entry in entries.flatten() {
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    if let Some(name) = entry.file_name().to_str() {
                        names.push(name.to_string());
                    }
                }
            }
        }
        json!(names).to_string()
    }

    fn json_list_version_dir(&self, rel: &str) -> String {
        let Some(dir) = self.relative(rel) else {
            return "[]".to_string();
        };
        let mut items = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten().take(40) {
                let name = entry.file_name().to_string_lossy().into_owned();
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() => items.push(format!("{}/", name)),
                    Ok(meta) => items.push(format!("{}:{}", name, meta.len())),
                    Err(_) => {}
                }
            }
        }
        json!(items).to_string()
    }

    fn json_list_dir(&self, raw_path: &str, ext: Option<&str>, archives_only: bool) -> String {
        let dir = if raw_path.is_empty() {
            self.root.clone()
        } else {
            let resolved = self.resolve(raw_path);
            if resolved.is_dir() { resolved } else { self.root.clone() }
        };
        let (dirs, files) = match fs::read_dir(&dir) {
            Ok(entries) => {
                let mut dirs = Vec::new();
                let mut files = Vec::new();
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let Ok(file_type) = entry.file_type() else { continue };
                    if file_type.is_dir() {
                        dirs.push(name);
                    } else if file_type.is_file() {
                        let lower = name.to_ascii_lowercase();
                        let keep = if archives_only {
                            lower.ends_with(".jar") || lower.ends_with(".zip") || lower.ends_with(".jar.disabled")
                        } else if let Some(ext) = ext {
                            lower.ends_with(&format!(".{}", ext.trim_start_matches('.').to_ascii_lowercase()))
                        } else {
                            true
                        };
                        if keep {
                            files.push(name);
                        }
                    }
                }
                dirs.sort_by_key(|a| a.to_lowercase());
                files.sort_by_key(|a| a.to_lowercase());
                (dirs, files)
            }
            Err(_) => return "{\"ok\":false}".to_string(),
        };
        let parent = dir.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        json!({
            "ok": true,
            "path": dir.to_string_lossy(),
            "parent": parent,
            "dirs": dirs,
            "files": files,
        })
        .to_string()
    }

    fn json_list_mods(&self) -> String {
        let mut out = Vec::new();
        for (dir, kind) in [
            (&self.paths.mods, "mod"),
            (&self.paths.shaderpacks, "shader"),
            (&self.paths.resourcepacks, "resourcepack"),
        ] {
            let Ok(entries) = fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let lower = name.to_ascii_lowercase();
                let is_archive = lower.ends_with(".jar")
                    || lower.ends_with(".zip")
                    || lower.ends_with(".jar.disabled")
                    || lower.ends_with(".zip.disabled");
                if !is_archive {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let disabled = lower.ends_with(".disabled");
                let bare = if disabled { name.trim_end_matches(".disabled") } else { name.as_str() };
                let title = bare
                    .trim_end_matches(".jar")
                    .trim_end_matches(".zip");
                let mut item = json!({
                    "name": name,
                    "enabled": !disabled,
                    "size": meta.len(),
                    "title": title,
                    "compatible": true,
                    "deps": [],
                    "type": kind,
                });
                if kind == "mod" {
                    item["loader"] = json!("xycl");
                    item["game"] = json!(self.settings().selected_version.unwrap_or_default());
                }
                out.push(item);
            }
        }
        json!(out).to_string()
    }

    fn delete_mod(&self, name: &str) -> bool {
        if !is_plain_file_name(name) {
            return false;
        }
        for dir in [&self.paths.mods, &self.paths.shaderpacks, &self.paths.resourcepacks] {
            let path = dir.join(name);
            if path.is_file() {
                return fs::remove_file(path).is_ok();
            }
        }
        false
    }

    fn set_mod_enabled(&self, name: &str, enabled: bool) -> bool {
        let base = name.trim_end_matches(".disabled");
        if !is_plain_file_name(base) {
            return false;
        }
        for dir in [&self.paths.mods, &self.paths.shaderpacks, &self.paths.resourcepacks] {
            let active = dir.join(base);
            let off = dir.join(format!("{}.disabled", base));
            if enabled {
                if active.is_file() {
                    return true;
                }
                if off.is_file() {
                    return fs::rename(off, active).is_ok();
                }
            } else {
                if off.is_file() {
                    return true;
                }
                if active.is_file() {
                    return fs::rename(active, off).is_ok();
                }
            }
        }
        false
    }
}

fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
        && !name.contains("..")
}

fn read_limited(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// 账户命令共用实现，返回账户 JSON 字符串。
impl Launcher {
    fn accounts_json(&self) -> String {
        let s = self.settings();
        let mut accounts: Vec<&Account> = s.accounts.iter().collect();
        accounts.sort_by(|a, b| a.name().cmp(b.name()));
        let list: Vec<Value> = accounts
            .iter()
            .map(|a| {
                json!({
                    "name": a.name(),
                    "type": match a { Account::Microsoft { .. } => "ms", Account::Offline { .. } => "offline" },
                })
            })
            .collect();
        let current = s.current_account().map(|a| a.name().to_string()).unwrap_or_default();
        json!({ "ok": true, "current": current, "accounts": list }).to_string()
    }

    fn account_command(&self, method: &str, args: &[Value]) -> String {
        let name = arg_str(args, 0);
        match method {
            "listAccounts" => {}
            "createAccount" => {
                let trimmed = name.trim();
                let truncated: String = trimmed.chars().take(16).collect();
                if truncated.is_empty() {
                    return json!({ "ok": false, "err": "名字不能为空" }).to_string();
                }
                let account = Account::offline(&truncated);
                self.update_settings(|s| s.add_account(account));
            }
            "selectAccount" => {
                let found = self.settings().accounts.iter().find(|a| a.name() == name).map(|a| a.uuid().to_string());
                if let Some(uuid) = found {
                    self.update_settings(|s| s.selected_account = Some(uuid));
                }
            }
            "deleteAccount" => {
                self.update_settings(|s| {
                    let removed: Vec<String> = s
                        .accounts
                        .iter()
                        .filter(|a| a.name() == name)
                        .map(|a| a.uuid().to_string())
                        .collect();
                    s.accounts.retain(|a| a.name() != name);
                    if let Some(selected) = s.selected_account.clone() {
                        if removed.contains(&selected) {
                            s.selected_account = s.accounts.first().map(|a| a.uuid().to_string());
                        }
                    }
                });
            }
            _ => {}
        }
        self.accounts_json()
    }
}

/// 启动与退出痕迹。
impl Launcher {
    fn read_exit_trace(&self) -> String {
        self.read_config_text("xy_exit_trace.txt", 4096)
            .map(|text| text.trim().chars().take(200).collect())
            .unwrap_or_default()
    }

    fn consume_abnormal_exit(&self) -> bool {
        let marker = self.config_dir.join(".xy_abnormal");
        if marker.exists() {
            let _ = fs::remove_file(&marker);
            true
        } else {
            false
        }
    }

    fn consume_startup_failure(&self) -> String {
        let path = self.config_dir.join("xy_startup_failure.txt");
        let text = fs::read_to_string(&path).unwrap_or_default();
        if path.exists() {
            let _ = fs::remove_file(&path);
        }
        text
    }

    /// 写出启动请求并通知宿主；完整请求（含令牌）只写文件，不进入 WebView。
    fn request_launch(&self) {
        let s = self.settings();
        let Some(version) = s.selected_version.clone() else {
            event::emit("xyclLaunchFailed", &[json!("尚未选择版本")]);
            return;
        };
        let Some(account) = s.current_account().cloned() else {
            event::emit("xyclLaunchFailed", &[json!("尚未创建账户")]);
            return;
        };
        let memory_mb = if s.memory_auto || s.memory_mb == 0 {
            let (total, _) = platform::memory_mb().unwrap_or((4096, 2048));
            1024u64.max(total / 4).min(8192)
        } else {
            s.memory_mb as u64
        };
        let account_value = match &account {
            Account::Offline { name, uuid } => json!({
                "name": name, "uuid": uuid, "type": "offline"
            }),
            Account::Microsoft { name, uuid, access_token, .. } => json!({
                "name": name, "uuid": uuid, "type": "microsoft", "accessToken": access_token
            }),
        };
        // 取走待连接地址与选中存档：一次启动后清空，后续启动不会误连上次的服务器/世界。
        let (server, world) = self
            .inner
            .lock()
            .ok()
            .map(|mut g| (g.pending_server.take(), g.pending_world.take()))
            .unwrap_or((None, None));
        let plan = json!({
            "version": version,
            "server": server,
            "world": world,
            "gameDirectory": self.root.to_string_lossy(),
            "assetsDirectory": self.paths.assets.to_string_lossy(),
            "account": account_value,
            "memoryMb": memory_mb,
            "fullscreen": s.fullscreen,
            "resolution": s.resolution,
            "language": s.game_language,
            "renderer": s.renderer,
        });
        let request_path = self.config_dir.join("launch_request.json");
        let written = serde_json::to_string_pretty(&plan)
            .map_err(|e| e.to_string())
            .and_then(|text| fs::write(&request_path, text).map_err(|e| e.to_string()));
        match written {
            Ok(()) => {
                restrict_permissions(&request_path);
                event::emit("xyclLaunch", &[json!({ "version": version, "requestPath": request_path.to_string_lossy() })]);
            }
            Err(e) => event::emit("xyclLaunchFailed", &[json!(format!("写入启动请求失败: {}", e))]),
        }
    }

    fn unlock_dev_mode(&self, password: &str) -> String {
        if password.is_empty() {
            return "bad".to_string();
        }
        if let Some(expected) = option_env!("XYCL_DEV_PASSWORD") {
            if password == expected {
                if let Ok(mut guard) = self.inner.lock() {
                    guard.dev_unlocked = true;
                }
                return "ok".to_string();
            }
        }
        "bad".to_string()
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

/// 规范化界面输入的服务器地址：去掉协议前缀与结尾斜杠，缺省端口补 25565。
fn normalize_server_addr(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("mc://") { s = rest; }
    s = s.trim_end_matches('/');
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c == '/') || s.contains('@') {
        return None;
    }
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !h.contains(':') && !p.is_empty() => {
            let port: u16 = p.parse().ok()?;
            if port == 0 { return None; }
            (h, port)
        }
        Some(_) => return None,
        None => (s, 25565u16),
    };
    if host.is_empty() || host.len() > 253 { return None; }
    Some(format!("{}:{}", host, port))
}

/// 给测试和宿主用的毫秒时间戳.
#[allow(dead_code)]
pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
