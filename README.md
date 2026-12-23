# XYCL

XYCL 是自研的 Minecraft 启动器与原生引擎：干净的 Rust 核心 + iOS 宿主壳 + Rust 原生 Minecraft 26.4 客户端。

- 不包含 NCLR / Horizon / Amethyst / PojavLauncher 的代码、补丁或资源。
- 不随仓库分发 Minecraft 游戏资源；运行时由设备从 Mojang 官方服务器下载并校验。
- `crates/xycl-core`：与平台无关的启动器核心（版本清单、资源下载校验、账号、设置、日志、JS 桥命令）。
- `crates/xycl-cli`：核心的命令行入口，用来在桌面环境验证。
- `crates/xycl-game`：Minecraft 26.4（协议 778）网络协议客户端：登录、X25519 加密、压缩、配置阶段、区块/光照/调色板解析。
- `crates/xycl-render`：区块网格构建、模型/图集烘焙与 wgpu 渲染（Windows 离屏验证 / iOS Metal 表面）。
- `crates/xycl-engine`：游戏运行时（连接服务器、帧循环、触控视角、C ABI `xycl_game_*`）。
- `ios/`：Objective-C + WKWebView 宿主，加载 `ui/xyweb` 界面，通过 C FFI 调用核心与引擎。

## 当前状态

- 已完成：启动器核心、资源下载/校验、离线与微软设备码登录流程、UI 适配（26.4 / XYCL）、
  iOS 打包脚本与 CI（`.github/workflows/ios.yml`）、联机客户端连接 26.4 服务器并渲染世界、玩家物理与移动输入
  （`xycl-game/src/player.rs`；iOS 虚拟摇杆/跳跃键/拖动视角，`xycl_game_move`）。
- 进行中：交互（挖掘/放置/攻击/聊天）、单机世界生成、在线模式 session 认证、更多游戏包与实体渲染、iOS 真机验证。

## 构建与测试

```sh
cargo test --workspace
cargo run -p xycl-cli -- versions
cargo run -p xycl-cli -- install --version 26.4 --game-dir ./game
```

## iOS

在 macOS 上执行 `bash ios/build.sh`，CI 使用 GitHub Actions macOS runner 产出未签名 IPA（`dist-ios/XYCL-iOS-unsigned.ipa`）。
