//! 启动器运行时状态：目录布局、设置、账户和事件。

use crate::error::{Error, Result};
use crate::paths::GamePaths;
use crate::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// 与 UI 桥、下载任务共享的启动器实例。
pub struct Launcher {
    /// 游戏目录（界面中的 .minecraft，所有相对路径的根）。
    pub(crate) root: PathBuf,
    /// 启动器自己的数据目录（设置、日志、启动请求）。
    pub(crate) config_dir: PathBuf,
    pub(crate) paths: GamePaths,
    pub(crate) settings_path: PathBuf,
    pub(crate) inner: Mutex<Inner>,
    /// 是否有版本安装任务正在运行。
    pub(crate) installing: AtomicBool,
    /// 指向自身的弱引用，后台任务需要 Arc 时使用。
    pub(crate) self_ref: OnceLock<Weak<Self>>,
}

pub(crate) struct Inner {
    pub settings: Settings,
    pub dev_unlocked: bool,
    /// 界面通过联机页输入的服务器地址，启动时写入启动请求。
    pub pending_server: Option<String>,
    /// 界面在地图管理里选中的本地存档目录名，启动时写入启动请求。
    pub pending_world: Option<String>,
}

impl Launcher {
    /// 打开（必要时创建）游戏目录与配置目录。
    pub fn open(root: impl Into<PathBuf>, config_dir: impl Into<PathBuf>) -> Result<Arc<Self>> {
        let root = absolutize(root.into())?;
        let config_dir = absolutize(config_dir.into())?;
        let paths = GamePaths::new(root.clone());
        paths.ensure()?;
        fs::create_dir_all(&config_dir)?;
        let settings_path = config_dir.join("settings.json");
        // 设置损坏时退回默认值，保证启动器仍能打开；坏文件保留为 .bad。
        let settings = match Settings::load(&settings_path) {
            Ok(s) => s,
            Err(_) => {
                let backup = settings_path.with_extension("json.bad");
                let _ = fs::rename(&settings_path, &backup);
                Settings::default()
            }
        };
        let launcher = Arc::new(Self {
            root,
            config_dir,
            paths,
            settings_path,
            inner: Mutex::new(Inner { settings, dev_unlocked: false, pending_server: None, pending_world: None }),
            installing: AtomicBool::new(false),
            self_ref: OnceLock::new(),
        });
        let _ = launcher.self_ref.set(Arc::downgrade(&launcher));
        Ok(launcher)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// 当前设置的副本。
    pub fn settings(&self) -> Settings {
        self.inner.lock().map(|g| g.settings.clone()).unwrap_or_default()
    }

    /// 修改并持久化设置；保存失败返回 false。
    pub fn update_settings<F: FnOnce(&mut Settings)>(&self, edit: F) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return false;
        };
        edit(&mut guard.settings);
        guard.settings.save(&self.settings_path).is_ok()
    }

    /// 把界面传入的相对路径解析到游戏目录内；非法或越界返回 None。
    pub(crate) fn relative(&self, rel: &str) -> Option<PathBuf> {
        crate::paths::safe_relative_path(rel).ok().map(|p| self.root.join(p))
    }

    /// 界面传入的绝对路径原样使用，相对路径落到游戏目录下。
    pub(crate) fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.relative(path).unwrap_or_else(|| self.root.join(path))
        }
    }

    /// 追加一行 UI 日志；超过 512 KB 时轮转一次。
    pub fn ui_log(&self, line: &str) {
        let path = self.config_dir.join("xy_ui.log");
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() > 512 * 1024 {
                let _ = fs::rename(&path, self.config_dir.join("xy_ui.log.1"));
            }
        }
        use std::io::Write;
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(file, "{}", line);
        }
    }

    /// 读取启动器数据目录下的文本文件，限制最大字节数。
    pub(crate) fn read_config_text(&self, name: &str, max_bytes: usize) -> Option<String> {
        let path = self.config_dir.join(name);
        let meta = fs::metadata(&path).ok()?;
        if !meta.is_file() {
            return None;
        }
        if meta.len() > max_bytes as u64 {
            return None;
        }
        fs::read_to_string(path).ok()
    }
}

/// 转成绝对路径但不解析符号链接，也不加 Windows 的 \\?\ 前缀。
fn absolutize(path: PathBuf) -> Result<PathBuf> {
    if path.is_absolute() {
        return Ok(clean(path));
    }
    let cwd = std::env::current_dir().map_err(|e| Error::Io { path: None, source: e })?;
    Ok(clean(cwd.join(path)))
}

/// 去掉 `.` 和 `..`（不访问文件系统）。
fn clean(path: PathBuf) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_creates_layout_and_persists_settings() {
        let base = std::env::temp_dir().join("xycl-launcher-open-test");
        let _ = fs::remove_dir_all(&base);
        let launcher = Launcher::open(base.join("game"), base.join("config")).unwrap();
        assert!(launcher.root.is_absolute());
        assert!(launcher.paths.versions.is_dir());
        assert!(launcher.paths.mods.is_dir());
        assert!(launcher.update_settings(|s| s.selected_version = Some("26.4".into())));
        let again = Launcher::open(&launcher.root, &launcher.config_dir).unwrap();
        assert_eq!(again.settings().selected_version.as_deref(), Some("26.4"));
        assert!(launcher.relative("../escape").is_none());
        assert!(launcher.relative("versions/a/a.json").is_some());
        assert_eq!(launcher.resolve("mods"), launcher.root.join("mods"));
        let _ = fs::remove_dir_all(&base);
    }
}
