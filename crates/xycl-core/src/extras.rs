//! 日志、皮肤、光影包、键位布局与设备信息等桥方法。

use crate::event;
use crate::launcher::Launcher;
use serde_json::{json, Value};
use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

impl Launcher {
    // ---------- 日志 ----------
    pub(crate) fn json_list_logs(&self) -> String {
        let now = now_ms();
        let mut items = vec![json!({
            "name": "启动器日志",
            "path": "LOGCAT",
            "kind": "logcat",
            "size": 0,
            "sizeText": "实时",
            "time": now as i64,
            "timeText": format_time(now),
        })];
        let candidates: Vec<(PathBuf, &str)> = vec![
            (self.root.join("latestlog.txt"), "jvm"),
            (self.root.join("boot_trace.txt"), "boot"),
            (self.root.join("xy_sdl.log"), "native"),
        ];
        for (path, kind) in candidates {
            if let Some(item) = log_entry(&self.root, &path, kind) {
                items.push(item);
            }
        }
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("hs_err") && name.ends_with(".log") {
                    if let Some(item) = log_entry(&self.root, &entry.path(), "hs_err") {
                        items.push(item);
                    }
                }
            }
        }
        if let Ok(entries) = fs::read_dir(self.root.join("crash-reports")) {
            let mut crashes: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|e| e == "txt").unwrap_or(false))
                .collect();
            crashes.sort();
            crashes.reverse();
            for path in crashes.into_iter().take(20) {
                if let Some(item) = log_entry(&self.root, &path, "crash") {
                    items.push(item);
                }
            }
        }
        json!(items).to_string()
    }

    pub(crate) fn read_log(&self, rel: &str) -> String {
        let path = if rel == "LOGCAT" {
            self.config_dir.join("xy_ui.log")
        } else {
            match self.relative(rel) {
                Some(path) => path,
                None => return String::new(),
            }
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return format!("读取失败: {}", e),
        };
        text.chars().take(600_000).collect()
    }

    pub(crate) fn share_log(&self, rel: &str) {
        let dir = self.config_dir.join("xy-logs");
        if let Err(e) = fs::create_dir_all(&dir) {
            event::emit("onLogShared", &[json!(false), json!(format!("创建日志目录失败: {}", e))]);
            return;
        }
        let file_name = format!("XY_log_{}.txt", compact_timestamp(now_ms()));
        let dst = dir.join(file_name);
        let mut body = String::new();
        if rel == "ALL" {
            for item in [
                (self.config_dir.join("xy_ui.log"), "UI 日志"),
                (self.root.join("latestlog.txt"), "游戏日志"),
                (self.root.join("boot_trace.txt"), "启动轨迹"),
                (self.root.join("xy_sdl.log"), "渲染日志"),
            ] {
                if let Ok(text) = fs::read_to_string(&item.0) {
                    body.push_str(&format!("===== {} =====\n{}\n", item.1, text));
                }
            }
        } else if rel == "GAME" {
            body = fs::read_to_string(self.root.join("latestlog.txt")).unwrap_or_default();
            if body.is_empty() {
                body = fs::read_to_string(self.root.join("logs/latest.log")).unwrap_or_default();
            }
        } else {
            body = match self.read_log(rel) {
                text if text.starts_with("读取失败") => String::new(),
                text => text,
            };
            if let Some(path) = self.relative(rel) {
                let _ = path;
            }
        }
        match fs::write(&dst, body) {
            Ok(()) => {
                event::emit("onLogShared", &[json!(true), json!(dst.to_string_lossy())]);
            }
            Err(e) => {
                event::emit("onLogShared", &[json!(false), json!(format!("写入日志失败: {}", e))]);
            }
        }
    }

    /// 删除日志和缓存，保留存档、模组、账户与设置。
    pub(crate) fn clear_cache(&self) -> String {
        let mut removed = 0usize;
        let logs = self.config_dir.join("xy-logs");
        removed += remove_dir_contents(&logs);
        for name in ["latestlog.txt", "boot_trace.txt", "xy_sdl.log", "xy_install.log", "xy_java.log"] {
            if fs::remove_file(self.root.join(name)).is_ok() {
                removed += 1;
            }
        }
        removed += remove_dir_contents(&self.root.join("logs"));
        removed += remove_dir_contents(&self.root.join("crash-reports"));
        removed += remove_dir_contents(&self.config_dir.join("cache"));
        format!("{} 个文件", removed)
    }

    // ---------- 皮肤 ----------
    fn skins_dir(&self) -> PathBuf {
        let dir = self.config_dir.join("skins");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub(crate) fn json_list_skins(&self) -> String {
        let dir = self.skins_dir();
        let mut files = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.to_ascii_lowercase().ends_with(".png") {
                    if let Ok(meta) = entry.metadata() {
                        files.push(json!({
                            "name": name,
                            "size": meta.len(),
                            "time": meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0),
                        }));
                    }
                }
            }
        }
        files.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
        json!({ "ok": true, "path": dir.to_string_lossy(), "files": files }).to_string()
    }

    pub(crate) fn import_skin_path(&self, source: &str) -> String {
        let source = source.trim();
        if source.is_empty() {
            return "失败：路径为空".to_string();
        }
        let src = Path::new(source);
        if !src.is_file() {
            return "失败：找不到文件".to_string();
        }
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.is_empty() || !name.to_ascii_lowercase().ends_with(".png") {
            return "失败：只支持 PNG 皮肤".to_string();
        }
        let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' }).collect();
        let dst = self.skins_dir().join(&safe);
        match fs::copy(src, &dst) {
            Ok(_) => safe,
            Err(e) => format!("失败：{}", e),
        }
    }

    pub(crate) fn delete_skin(&self, name: &str) -> bool {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            return false;
        }
        fs::remove_file(self.skins_dir().join(name)).is_ok()
    }

    // ---------- 光影包 ----------
    pub(crate) fn json_list_shaderpacks(&self) -> String {
        let dir = &self.paths.shaderpacks;
        let _ = fs::create_dir_all(dir);
        let mut items = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let is_zip = name.to_ascii_lowercase().ends_with(".zip");
                if !meta.is_dir() && !is_zip {
                    continue;
                }
                let size = if meta.is_dir() { dir_size(&entry.path()) } else { meta.len() };
                items.push(json!({ "name": name, "size": size, "type": "optifine" }));
            }
        }
        items.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
        let selected = self.settings().shader_pack.unwrap_or_default();
        json!({ "ok": true, "items": items, "selected": selected }).to_string()
    }

    pub(crate) fn set_shaderpack(&self, name: &str) -> String {
        if name.is_empty() {
            self.update_settings(|s| s.shader_pack = None);
            return json!({ "ok": true }).to_string();
        }
        let path = self.paths.shaderpacks.join(name);
        if name.contains('/') || name.contains('\\') || name.contains("..") || !path.exists() {
            return json!({ "ok": false, "err": "光影包不存在" }).to_string();
        }
        self.update_settings(|s| s.shader_pack = Some(name.to_string()));
        json!({ "ok": true }).to_string()
    }

    pub(crate) fn delete_shaderpack(&self, name: &str) -> String {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            return json!({ "ok": false, "err": "非法名称" }).to_string();
        }
        let path = self.paths.shaderpacks.join(name);
        let result = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match result {
            Ok(()) => {
                if self.settings().shader_pack.as_deref() == Some(name) {
                    self.update_settings(|s| s.shader_pack = None);
                }
                json!({ "ok": true }).to_string()
            }
            Err(e) => json!({ "ok": false, "err": format!("删除失败: {}", e) }).to_string(),
        }
    }

    pub(crate) fn import_shaderpack_path(&self, source: &str) -> String {
        let src = Path::new(source);
        if !src.is_file() {
            return "失败：找不到文件".to_string();
        }
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".zip") || lower.ends_with(".mcpack")) {
            return "失败：请选择 .zip 光影包".to_string();
        }
        let _ = fs::create_dir_all(&self.paths.shaderpacks);
        let dst = self.paths.shaderpacks.join(&name);
        match fs::copy(src, &dst) {
            Ok(_) => name,
            Err(e) => format!("失败：{}", e),
        }
    }

    // ---------- 模组导入 ----------
    pub(crate) fn import_mod_path(&self, source: &str) {
        let src = Path::new(source);
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.to_ascii_lowercase().ends_with(".jar") || !src.is_file() {
            return;
        }
        let _ = fs::create_dir_all(&self.paths.mods);
        if fs::copy(src, self.paths.mods.join(&name)).is_ok() {
            event::emit("loadMods", &[]);
        }
    }

    // ---------- 键位布局 ----------
    fn control_dir(&self) -> PathBuf {
        let dir = self.config_dir.join("controlmap");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn control_current(&self) -> String {
        let path = self.control_dir().join("state.json");
        fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("current").and_then(Value::as_str).map(|s| s.to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "default.json".to_string())
    }

    fn control_layouts(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.control_dir())
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.to_ascii_lowercase().ends_with(".json") && name != "state.json" { Some(name) } else { None }
            })
            .collect();
        names.sort();
        names
    }

    fn control_state(&self, name: &str) -> Value {
        let dir = self.control_dir();
        let path = dir.join(name);
        let body = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or_else(|| default_control_body());
        let mut state = body;
        if let Some(obj) = state.as_object_mut() {
            obj.insert("ok".into(), json!(true));
            obj.insert("name".into(), json!(name));
            obj.insert("current".into(), json!(self.control_current()));
            obj.insert("layouts".into(), json!(self.control_layouts()));
        }
        state
    }

    pub(crate) fn get_control_layout(&self, name: &str) -> String {
        let clean = name.trim();
        let file = if clean.is_empty() { self.control_current() } else { sanitize_layout_name(clean) };
        let file = if file.is_empty() { "default.json".to_string() } else { file };
        self.control_state(&file).to_string()
    }

    pub(crate) fn save_control_layout(&self, payload: &str) -> String {
        let Ok(value) = serde_json::from_str::<Value>(payload) else {
            return json!({ "ok": false, "err": "键位布局解析失败" }).to_string();
        };
        let name = sanitize_layout_name(value.get("name").and_then(Value::as_str).unwrap_or(""));
        if name.is_empty() {
            return json!({ "ok": false, "err": "布局名称无效" }).to_string();
        }
        let body = convert_layout_payload(&value);
        if fs::write(self.control_dir().join(&name), body.to_string()).is_err() {
            return json!({ "ok": false, "err": "保存失败" }).to_string();
        }
        self.control_state(&name).to_string()
    }

    pub(crate) fn use_control_layout(&self, name: &str) -> String {
        let name = sanitize_layout_name(name);
        if name.is_empty() || !self.control_dir().join(&name).is_file() {
            return json!({ "ok": false, "err": "布局不存在" }).to_string();
        }
        let state = json!({ "current": name });
        let _ = fs::write(self.control_dir().join("state.json"), state.to_string());
        self.control_state(&name).to_string()
    }

    pub(crate) fn reset_control_layout(&self) -> String {
        let body = default_control_body();
        if fs::write(self.control_dir().join("default.json"), body.to_string()).is_err() {
            return json!({ "ok": false, "err": "写入默认键位失败" }).to_string();
        }
        let _ = fs::write(self.control_dir().join("state.json"), json!({ "current": "default.json" }).to_string());
        self.control_state("default.json").to_string()
    }

    pub(crate) fn import_control_path(&self, source: &str) -> String {
        let Ok(text) = fs::read_to_string(source) else {
            return json!({ "ok": false, "err": "找不到文件" }).to_string();
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return json!({ "ok": false, "err": "键位文件格式错误" }).to_string();
        };
        let name = sanitize_layout_name(value.get("name").and_then(Value::as_str).unwrap_or("imported.json"));
        let name = if name.is_empty() { "imported.json".to_string() } else { name };
        let body = convert_layout_payload(&value);
        if fs::write(self.control_dir().join(&name), body.to_string()).is_err() {
            return json!({ "ok": false, "err": "保存失败" }).to_string();
        }
        let res = json!({ "ok": true, "name": name });
        event::emit("xyOnControlLayoutPicked", &[json!(true), json!(name)]);
        res.to_string()
    }

    // ---------- 设备信息 / 端口测试 ----------
    pub(crate) fn local_ip(&self) -> String {
        let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else { return String::new() };
        if socket.connect("8.8.8.8:80").is_err() {
            return String::new();
        }
        socket.local_addr().map(|a| a.ip().to_string()).unwrap_or_default()
    }

    pub(crate) fn start_port_test(&self, host: &str, port: i64) {
        let host = host.to_string();
        let port = port.clamp(1, 65535) as u16;
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let addr = format!("{}:{}", host, port);
            let result = std::net::TcpStream::connect_timeout(
                &match addr.parse() {
                    Ok(a) => a,
                    Err(_) => {
                        // 主机名需要先解析。
                        if let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&addr) {
                            if let Some(a) = addrs.into_iter().next() { a } else {
                                event::emit("onPortTest", &[json!(host), json!(port), json!(false), json!("unknown host")]);
                                return;
                            }
                        } else {
                            event::emit("onPortTest", &[json!(host), json!(port), json!(false), json!("unknown host")]);
                            return;
                        }
                    }
                },
                Duration::from_secs(4),
            );
            match result {
                Ok(_) => {
                    let ms = start.elapsed().as_millis();
                    event::emit("onPortTest", &[json!(host), json!(port), json!(true), json!(format!("{}ms", ms))]);
                }
                Err(e) => {
                    let msg = match e.kind() {
                        std::io::ErrorKind::TimedOut => "timeout".to_string(),
                        std::io::ErrorKind::ConnectionRefused => "refused".to_string(),
                        _ => e.to_string(),
                    };
                    event::emit("onPortTest", &[json!(host), json!(port), json!(false), json!(msg)]);
                }
            }
        });
    }

    // ---------- 存档（地图）管理 ----------
    fn saves_dir(&self) -> PathBuf {
        self.root.join("saves")
    }

    pub(crate) fn json_list_worlds(&self) -> String {
        let saves = self.saves_dir();
        let mut items: Vec<Value> = Vec::new();
        if let Ok(entries) = fs::read_dir(&saves) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() { continue; }
                let name = entry.file_name().to_string_lossy().into_owned();
                let level = path.join("level.dat");
                let has_level = level.is_file();
                let modified = fs::metadata(&level).or_else(|_| fs::metadata(&path)).ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64).unwrap_or(0);
                items.push(json!({
                    "name": name,
                    "hasLevel": has_level,
                    "size": dir_size(&path),
                    "sizeText": format_size(dir_size(&path)),
                    "time": modified as i64,
                    "timeText": format_time(modified),
                }));
            }
        }
        items.sort_by(|a, b| b["time"].as_i64().unwrap_or(0).cmp(&a["time"].as_i64().unwrap_or(0)));
        json!(items).to_string()
    }

    /// 导入 zip 地图：支持压缩包根目录直接是 level.dat，或外面包一层文件夹。
    /// 返回 JSON `{ok, name}` 或 `{ok:false, err}`。
    pub(crate) fn json_import_world(&self, zip_path: &str) -> String {
        let fail = |msg: &str| json!({"ok": false, "err": msg}).to_string();
        if zip_path.trim().is_empty() { return fail("未选择地图文件"); }
        let file = match fs::File::open(zip_path) { Ok(f) => f, Err(e) => return fail(&format!("无法打开文件: {e}")) };
        let mut archive = match zip::ZipArchive::new(file) { Ok(a) => a, Err(e) => return fail(&format!("不是有效的 zip 文件: {e}")) };
        let mut names: Vec<String> = Vec::new();
        for i in 0..archive.len() {
            if let Ok(f) = archive.by_index(i) {
                if !f.is_dir() { names.push(f.name().replace('\\', "/")); }
            }
        }
        // 找到 xxx/level.dat 的最近根前缀（优先根目录 level.dat）。
        let mut prefix: Option<String> = None;
        for n in &names {
            if n == "level.dat" { prefix = Some(String::new()); break; }
            if let Some(pos) = n.find("level.dat") {
                if pos == 0 || n[..pos].ends_with('/') {
                    let p = n[..pos].to_string();
                    if prefix.as_ref().map(|cur| p.len() < cur.len()).unwrap_or(true) { prefix = Some(p); }
                }
            }
        }
        let prefix = match prefix { Some(p) => p, None => return fail("压缩包里没有找到 level.dat（不是 Minecraft 地图）") };
        let zip_name = Path::new(zip_path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "world.zip".into());
        let base = zip_name.trim_end_matches(".zip").trim_end_matches(".ZIP").trim().to_string();
        let mut world_name = sanitize_world_name(if base.is_empty() { "Imported" } else { &base });
        let saves = self.saves_dir();
        if let Err(e) = fs::create_dir_all(&saves) { return fail(&format!("无法创建 saves 目录: {e}")); }
        if world_name.is_empty() { world_name = "Imported".to_string(); }
        let mut target = saves.join(&world_name);
        let mut n = 2;
        while target.exists() {
            world_name = format!("{}-{}", sanitize_world_name(if base.is_empty() { "Imported" } else { &base }), n);
            target = saves.join(&world_name);
            n += 1;
        }
        if let Err(e) = fs::create_dir_all(&target) { return fail(&format!("无法创建存档目录: {e}")); }
        let mut extracted = 0usize;
        for i in 0..archive.len() {
            let mut f = match archive.by_index(i) { Ok(f) => f, Err(_) => continue };
            let name = f.name().replace('\\', "/");
            if name.starts_with('/') || name.contains("..") { continue; }
            if !name.starts_with(&prefix) { continue; }
            let rel = name[prefix.len()..].trim_start_matches('/');
            if rel.is_empty() { continue; }
            let out = target.join(rel);
            if f.is_dir() { let _ = fs::create_dir_all(&out); continue; }
            if let Some(parent) = out.parent() { let _ = fs::create_dir_all(parent); }
            if let Ok(mut dst) = fs::File::create(&out) {
                if std::io::copy(&mut f, &mut dst).is_ok() { extracted += 1; }
            }
        }
        if extracted == 0 {
            let _ = fs::remove_dir_all(&target);
            return fail("压缩包里没有可解压的存档文件");
        }
        if !target.join("level.dat").is_file() {
            let _ = fs::remove_dir_all(&target);
            return fail("解压后缺少 level.dat");
        }
        json!({"ok": true, "name": world_name, "files": extracted}).to_string()
    }

    /// 导出 saves/<name> 到 config_dir/exports/<name>.zip；返回 `{ok, path}`。
    pub(crate) fn json_export_world(&self, name: &str) -> String {
        let fail = |msg: &str| json!({"ok": false, "err": msg}).to_string();
        let clean = sanitize_world_name(name);
        if clean.is_empty() { return fail("存档名无效"); }
        let src = self.saves_dir().join(&clean);
        if !src.is_dir() { return fail("存档不存在"); }
        let dir = self.config_dir.join("exports");
        if let Err(e) = fs::create_dir_all(&dir) { return fail(&format!("无法创建导出目录: {e}")); }
        let out_path = dir.join(format!("{}.zip", clean));
        let _ = fs::remove_file(&out_path);
        let file = match fs::File::create(&out_path) { Ok(f) => f, Err(e) => return fail(&format!("无法写入导出文件: {e}")) };
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut files: Vec<PathBuf> = Vec::new();
        collect_files(&src, &mut files);
        for path in files {
            let rel = match path.strip_prefix(&src) { Ok(r) => r.to_string_lossy().replace('\\', "/"), Err(_) => continue };
            if zw.start_file(rel, opts).is_err() { continue; }
            if let Ok(data) = fs::read(&path) { let _ = std::io::Write::write_all(&mut zw, &data); }
        }
        if let Err(e) = zw.finish() { return fail(&format!("写入 zip 失败: {e}")); }
        json!({"ok": true, "path": out_path.to_string_lossy().to_string()}).to_string()
    }

    pub(crate) fn json_delete_world(&self, name: &str) -> String {
        let clean = sanitize_world_name(name);
        if clean.is_empty() { return json!({"ok": false, "err": "存档名无效"}).to_string(); }
        let target = self.saves_dir().join(&clean);
        if !target.is_dir() { return json!({"ok": false, "err": "存档不存在"}).to_string(); }
        match fs::remove_dir_all(&target) {
            Ok(_) => json!({"ok": true}).to_string(),
            Err(e) => json!({"ok": false, "err": format!("删除失败: {e}")}).to_string(),
        }
    }
    /// 校验并规范化地图管理里选择的存档名；只有包含 level.dat 的存档才会被接受。
    pub(crate) fn resolve_world_name(&self, name: &str) -> Option<String> {
        let clean = sanitize_world_name(name);
        if clean.is_empty() { return None; }
        if self.saves_dir().join(&clean).join("level.dat").is_file() { Some(clean) } else { None }
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() { collect_files(&path, out); } else { out.push(path); }
        }
    }
}

fn log_entry(root: &Path, path: &Path, kind: &str) -> Option<Value> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let rel = path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
    Some(json!({
        "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "path": rel,
        "kind": kind,
        "size": meta.len(),
        "sizeText": format_size(meta.len()),
        "time": mtime as i64,
        "timeText": format_time(mtime),
    }))
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{} B", bytes)
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// 以 UTC 显示 yyyy-MM-dd HH:mm（设备本地时区由宿主展示时覆盖）。
fn format_time(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn compact_timestamp(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn remove_dir_contents(dir: &Path) -> usize {
    let mut count = 0;
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    for entry in entries.flatten() {
        let path = entry.path();
        let result = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        if result.is_ok() {
            count += 1;
        }
    }
    count
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                total += if meta.is_dir() { dir_size(&entry.path()) } else { meta.len() };
            }
        }
    }
    total
}

fn sanitize_world_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.contains('/') || name.contains('\\') || name.contains("..") {
        return String::new();
    }
    let out: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '(' | ')'))
        .collect();
    out.trim().trim_matches('.').to_string()
}

fn sanitize_layout_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return String::new();
    }
    let mut out: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ')).collect();
    if out.is_empty() {
        return String::new();
    }
    if !out.to_ascii_lowercase().ends_with(".json") {
        out.push_str(".json");
    }
    out
}

fn convert_control(item: &Value) -> Value {
    let num = |key: &str, alt: &str| -> f64 {
        item.get(key).and_then(Value::as_f64).or_else(|| item.get(alt).and_then(Value::as_f64)).unwrap_or(0.0)
    };
    let mut out = item.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.insert("x".into(), json!(num("x", "x")));
        obj.insert("y".into(), json!(num("y", "y")));
        obj.insert("width".into(), json!(num("w", "width")));
        obj.insert("height".into(), json!(num("h", "height")));
        obj.remove("w");
        obj.remove("h");
    }
    out
}

fn convert_layout_payload(payload: &Value) -> Value {
    let controls: Vec<Value> = payload.get("controls").and_then(Value::as_array).map(|a| a.iter().map(convert_control).collect()).unwrap_or_default();
    let joysticks: Vec<Value> = payload.get("joysticks").and_then(Value::as_array).map(|a| a.iter().map(convert_control).collect()).unwrap_or_default();
    json!({ "controls": controls, "joysticks": joysticks })
}

fn default_control_body() -> Value {
    json!({
        "display": { "width": 1280, "height": 720 },
        "controls": [
            { "i": -1, "x": 0.89, "y": 0.03, "width": 0.085, "height": 0.075, "name": "ESC", "keys": [256, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.6 },
            { "i": -1, "x": 0.78, "y": 0.03, "width": 0.085, "height": 0.075, "name": "Tab", "keys": [258, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.6 },
            { "i": -1, "x": 0.67, "y": 0.03, "width": 0.085, "height": 0.075, "name": "聊天", "keys": [84, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.6 },
            { "i": -1, "x": 0.89, "y": 0.14, "width": 0.085, "height": 0.075, "name": "背包", "keys": [69, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.6 },
            { "i": -1, "x": 0.80, "y": 0.72, "width": 0.10, "height": 0.18, "name": "跳跃", "keys": [32, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.5 },
            { "i": -1, "x": 0.69, "y": 0.80, "width": 0.09, "height": 0.15, "name": "下蹲", "keys": [340, 0, 0, 0], "toggle": true, "swipe": false, "opacity": 0.5 },
            { "i": -1, "x": 0.03, "y": 0.80, "width": 0.09, "height": 0.15, "name": "疾跑", "keys": [341, 0, 0, 0], "toggle": true, "swipe": false, "opacity": 0.5 },
            { "i": -1, "x": 0.80, "y": 0.55, "width": 0.10, "height": 0.15, "name": "攻击", "keys": [-3, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.5 },
            { "i": -1, "x": 0.90, "y": 0.55, "width": 0.10, "height": 0.15, "name": "使用", "keys": [-4, 0, 0, 0], "toggle": false, "swipe": false, "opacity": 0.5 },
        ],
        "joysticks": [
            { "i": 0, "x": 0.03, "y": 0.45, "width": 0.22, "height": 0.35, "name": "移动" },
            { "i": 1, "x": 0.55, "y": 0.03, "width": 0.22, "height": 0.35, "name": "视角" },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn world_import_export_list_and_delete() {
        let base = std::env::temp_dir().join("xycl-worlds-test");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let launcher = Launcher::open(base.join("game"), base.join("config")).unwrap();
        let src = base.join("MyWorld.zip");
        make_zip(&src, &[("MyWorld/level.dat", b"level"), ("MyWorld/region/r.0.0.mca", b"region")]);
        let imported: Value = serde_json::from_str(&launcher.json_import_world(src.to_str().unwrap())).unwrap();
        assert_eq!(imported["ok"], json!(true));
        assert_eq!(imported["name"], json!("MyWorld"));
        let saves = base.join("game").join("saves");
        assert!(saves.join("MyWorld").join("level.dat").is_file());
        assert!(saves.join("MyWorld").join("region").join("r.0.0.mca").is_file());
        let again: Value = serde_json::from_str(&launcher.json_import_world(src.to_str().unwrap())).unwrap();
        assert_eq!(again["name"], json!("MyWorld-2"));
        let listed: Value = serde_json::from_str(&launcher.json_list_worlds()).unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 2);
        let exported: Value = serde_json::from_str(&launcher.json_export_world("MyWorld")).unwrap();
        assert_eq!(exported["ok"], json!(true));
        let out_zip = PathBuf::from(exported["path"].as_str().unwrap());
        let mut za = zip::ZipArchive::new(fs::File::open(&out_zip).unwrap()).unwrap();
        assert!(za.by_name("level.dat").is_ok());
        assert!(za.by_name("region/r.0.0.mca").is_ok());
        let deleted: Value = serde_json::from_str(&launcher.json_delete_world("MyWorld")).unwrap();
        assert_eq!(deleted["ok"], json!(true));
        assert!(!saves.join("MyWorld").exists());
        let bad = base.join("bad.zip");
        make_zip(&bad, &[("readme.txt", b"x")]);
        let failed: Value = serde_json::from_str(&launcher.json_import_world(bad.to_str().unwrap())).unwrap();
        assert_eq!(failed["ok"], json!(false));
        let _ = fs::remove_dir_all(&base);
    }
}
