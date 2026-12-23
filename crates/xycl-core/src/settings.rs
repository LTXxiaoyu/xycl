use crate::auth::Account;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// 启动器与引擎共用的持久化设置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 当前选中的游戏版本 id。
    pub selected_version: Option<String>,
    /// 当前选中账户的 UUID（不是显示名）。
    pub selected_account: Option<String>,
    pub accounts: Vec<Account>,
    /// 并行下载线程数，界面限制在 1..=16。
    pub workers: usize,
    pub include_assets: bool,
    /// 内存分配（MB）；0 表示自动。
    pub memory_mb: u32,
    pub memory_auto: bool,
    pub fullscreen: bool,
    pub resolution: Option<Resolution>,
    /// 界面语言：auto / zh / en。
    pub ui_language: String,
    /// 游戏内语言：zh / en。
    pub game_language: String,
    /// 深色模式：auto / on / off。
    pub dark_mode: String,
    pub download_source: String,
    /// 界面遗留的 JVM 参数栏；原生引擎不执行 JVM，仅原样保存。
    pub jvm_args: String,
    pub version_isolation: bool,
    pub renderer: String,
    pub gpu_driver: String,
    pub background_path: Option<String>,
    pub background_kind: Option<String>,
    /// 当前启用的光影包名称；None 表示关闭。
    pub shader_pack: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            selected_version: Some("26.4".to_string()),
            selected_account: None,
            accounts: Vec::new(),
            workers: 4,
            include_assets: true,
            memory_mb: 0,
            memory_auto: true,
            fullscreen: true,
            resolution: None,
            ui_language: "auto".to_string(),
            game_language: "zh".to_string(),
            dark_mode: "auto".to_string(),
            download_source: "bmclapi".to_string(),
            jvm_args: String::new(),
            version_isolation: false,
            renderer: "metal".to_string(),
            gpu_driver: "system".to_string(),
            background_path: None,
            background_kind: None,
            shader_pack: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| Error::Json(format!("settings {}: {}", path.display(), e))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::Io { path: Some(path.to_path_buf()), source: e }),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| Error::Json(e.to_string()))?;
        // 先写临时文件再改名，避免写到一半掉电损坏设置。
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn add_account(&mut self, account: Account) {
        let uuid = account.uuid().to_string();
        self.accounts.retain(|a| a.uuid() != uuid);
        self.accounts.push(account);
        self.selected_account = Some(uuid);
    }

    pub fn account(&self, uuid: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.uuid() == uuid)
    }

    /// 当前账户；selected_account 失效时回退到第一个账户。
    pub fn current_account(&self) -> Option<&Account> {
        if let Some(account) = self.selected_account.as_deref().and_then(|u| self.account(u)) {
            return Some(account);
        }
        self.accounts.first()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        let dir = std::env::temp_dir().join("xycl-settings-test");
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("settings.json");
        let mut s = Settings::load(&file).unwrap();
        assert_eq!(s.selected_version.as_deref(), Some("26.4"));
        assert_eq!(s.workers, 4);
        assert!(s.memory_auto);
        let acc = Account::offline("Steve");
        s.add_account(acc.clone());
        s.save(&file).unwrap();
        let loaded = Settings::load(&file).unwrap();
        assert_eq!(loaded.accounts.len(), 1);
        assert_eq!(loaded.accounts[0].name(), "Steve");
        assert_eq!(loaded.selected_account.as_deref(), Some(acc.uuid()));
        assert_eq!(loaded.current_account().map(|a| a.name()), Some("Steve"));
        let _ = fs::remove_dir_all(&dir);
    }
}
