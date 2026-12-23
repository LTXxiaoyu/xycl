//! XYCL 启动器核心。
//!
//! 这里只包含与平台无关的逻辑：版本清单解析、文件完整性校验、并行下载、
//! 账号流程和设置存取。UI 与游戏引擎不在此 crate 中。

pub mod assets;
pub mod auth;
pub mod commands;
pub mod download;
pub mod error;
pub mod event;
pub mod extras;
pub mod ffi;
pub mod http;
pub mod install;
pub mod launcher;
pub mod manifest;
pub mod paths;
pub mod platform;
pub mod rules;
pub mod settings;
pub mod tasks;
pub mod version;

// 让引擎 crate 随静态库一起导出 C 符号（xycl_game_*）。
pub use xycl_engine as engine;

pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
