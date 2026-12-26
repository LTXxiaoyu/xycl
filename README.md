# XYCL

XYCL 是自研的 Minecraft 启动器与原生引擎：干净的 Rust 核心 + iOS 宿主壳 + Rust 原生 Minecraft 26.4 客户端。

- 不包含 NCLR / Horizon / Amethyst / PojavLauncher 的代码、补丁或资源。
- 不随仓库分发 Minecraft 游戏资源；运行时由设备从 Mojang 官方服务器下载并校验。
- `crates/xycl-core`：与平台无关的启动器核心（版本清单、资源下载校验、账号、设置、日志、JS 桥命令）。
- `crates/xycl-cli`：核心的命令行入口，用来在桌面环境验证。
 - `crates/xycl-game`：Minecraft 26.4（协议 778）网络协议客户端：登录、X25519 加密、压缩、配置阶段、区块/光照/调色板解析、日夜时间（`SetTime`）。
- `crates/xycl-render`：区块网格构建、模型/图集烘焙与 wgpu 渲染（Windows 离屏验证 / iOS Metal 表面）。
- `crates/xycl-engine`：游戏运行时（连接服务器、帧循环、触控视角、C ABI `xycl_game_*`）。
- `ios/`：Objective-C + WKWebView 宿主，加载 `ui/xyweb` 界面，通过 C FFI 调用核心与引擎；除 `window.prompt('__xycl__...')` 同步桥外，界面的普通 `prompt` / `confirm` / `alert` 由宿主用原生 `UIAlertController` 弹窗实现（`prompt` 带文本框会拉起键盘并把输入返回网页，修复界面文本输入与确认框无法使用的问题）。

## 当前状态

- 已完成：启动器核心、资源下载/校验、离线与微软设备码登录流程、UI 适配（26.4 / XYCL）、
  iOS 打包脚本与 CI（`.github/workflows/ios.yml`）、联机客户端连接 26.4 服务器并渲染世界、玩家物理与移动输入
  （`xycl-game/src/player.rs`；iOS 虚拟摇杆/跳跃键/拖动视角，`xycl_game_move`）、
  射线拾取与挖掘/放置/使用方块（已在本机 26.4 离线服务器验证）、在线模式 joinServer 会话认证
  （`xycl-engine` 的 `online` feature，由 `xycl-core` 的 `tls`/`tls-native` 启用；尚未用正版账号实测）、
  iOS 挖/放/聊天触控按钮、聊天与命令收发（已在 26.4 离线服务器验证 /help 与玩家聊天）、
  HUD 数据链路（生命/饥饿/经验/快捷栏选中格/聊天，组件文本按 26.4 NBT 解码）与 iOS HUD 绘制。
 单机模式：噪声地形生成（`xycl-game/src/worldgen.rs`：大陆度/侵蚀/山脊/温度/湿度五路 Perlin 噪声 → 海洋、海滩、平原、森林、沙漠、针叶林、雪原、山地八种生物群系，海平面 63，雪块/沙/砂砾表层，橡树与针叶树形；按群系密度分布树木），随玩家移动流式生成/回收区块、玩家物理、挖掘/放置与本地网格重建（`xycl-game/src/local.rs`），
  低洼地带（低于海平面 63）填水形成海洋/湖泊，同种流体相邻面不再生成（减少半透明内部面）。
  未指定服务器时由引擎自动使用），桌面示例 `cargo run -p xycl-render --example local_world` 可离屏渲染验证；
  单机进度（玩家位置/视角、方块修改、物品栏、箱子、饥饿与生命、世界时间）保存到 `<gameDirectory>/saves/xycl_local.json`，每 30 秒自动存档一次（光标拿着物品时跳过该次快照以免丢失），退出时再保存一次，下次启动自动恢复；旧存档缺少世界时间时从 6000 游戏刻开始。
  单机背包：46 槽本地物品栏（快捷栏 9 格初始为泥土/石头/沙子/橡木原木/橡树树叶/草方块/橡木木板/圆石/玻璃），
  “包”按钮打开背包并支持拿放/合并/快速移动（与联机容器同一套 `screen`/`cursor` 状态与 C ABI），放置时使用当前选中的快捷栏物品并消耗 1 个。
 挖掘掉落的方块会直接进入背包（按方块名映射到物品并保留原方块状态），可再次放置。
  背包内容随玩家位置/方块修改一起保存到单机存档并在下次启动恢复。
  单机生物：出生点附近生成 14 只被动生物（猪/牛/羊/鸡，`xycl-game/src/mobs.rs` 的 `LocalMobs`），
  随机转向在地形上漫步、遇水/陡坡/区块边界折返，按实体模型与行走动画渲染（`mobs.rs` 单测验证范围与落点）。
  单机洞穴：用两路 3D 值噪声的零交叉雕刻蜿蜒隧道（`xycl-game/src/local.rs::is_cave`），只替换表层以下 6 格以外的石头、保留地表/水/树不变，洞穴空气带 4 级天光便于辨识（`local.rs` 单测 `generated_chunks_contain_caves_below_the_surface`，`examples/local_world` 额外输出洞内视角 `tmp_cave.png`）。 单机矿脉：`OreIds` 配置煤/铁/铜/金/青金石/钻石/红石矿，按区块 hash 生成填充式矿簇，只替换表层 5 格以下的石头，`LocalWorld::new_with_ores`/`ensure_around_ores` 与引擎单机循环接入（`local.rs` 单测 `ore_veins_replace_stone_below_the_surface`）。 挖掘掉落映射：石头/草方块/各类矿石分别掉落圆石/泥土/对应矿物（煤、粗铁、粗铜、粗金、青金石、钻石、红石），树叶掉树苗，其余方块掉自身（引擎单测 `local_block_drops_map_vanilla_items`）。
  单机碎屑粒子：破坏/放置方块时在目标方块处爆出 `particle/poof` 粒子（`ParticleSystem::spawn_burst`，重力、阻力与淡出沿用联机粒子模拟和 `build_particle_mesh` 叠加绘制，单测 `spawn_burst_emits_particles_that_tick_away`）。
  单机攻击生物：按住挖掘键时先用相机射线（`local_entity_target` 的 AABB 命中测试，触及距离 4 格）判定准星内最近的本地生物，命中后移除该生物并播放对应生物死亡音效（如 `entity.pig.death`）、爆出粒子、把掉落物加入背包（猪→猪排、牛→牛肉、羊→白色羊毛、鸡→鸡肉）。
  单机夜怪与玩家生命：夜晚（世界时间 13000..23000）在玩家 8..16 格内生成 4 只僵尸（`LocalMobs::spawn_hostile`），`tick_with_target` 让敌对生物以 1.9 格/秒追向玩家、每 1 秒近身（<1.5 格）攻击一次（每次 3 点伤害，遇障碍侧滑绕行），白天自动消失；玩家生命值写入状态 `health`，归零后 `dead/deathMessage` 置位、禁用输入 1.5 秒并在出生点满血重生，受伤播放 `entity.player.hurt` 音效。
  联机“放置/使用”按钮优先对射线命中的方块面发送 `UseItemOn`（正确放置方块与使用物品），未命中时才发送 `UseItem`。
   光照：解码服务端区块天空光/方块光 nibble 数据（光照 section 比区块多 2 层，按位掩码顺序读取），
  区块网格生成逐顶点平滑光照（`sky`/`block` 两路写入顶点属性），wgpu 着色器按天空/方块光计算亮度；
  `SetTime` 驱动昼夜（单机时间自动推进），天空清屏色与天光随 `sky_darken_for_time` 变化。
  天空：渲染器新增太阳/月亮加法混合管线（`build_sky_mesh` 生成相机相对的两面片，UV 采样 128x64 天体纹理，`upload_sky` 上传），引擎每 20 tick 按 `day_time` 更新一次（`examples/sky_test` 离屏验证）。
  方块破坏进度：解析 26.4 `ClientboundBlockDestructionPacket`（其他玩家）与自身挖掘计时，用 `destroy_stage_*` 纹理生成外扩裂纹叠加层并在渲染末尾混合绘制（`build_crack_mesh` / `upload_overlay`）。
  区块脏标记：新增区块、方块修改、光照更新只标记相关区块（含相邻区块），引擎按批增量重建网格（`build_chunks_mesh` + 复用状态几何缓存，`examples/incremental_test` 验证增量结果与全量一致）。
  方块选择框：渲染器新增线框管线（`upload_outline`），联机/单机按准心射线命中方块绘制 12 条边线框。
  死亡与重生：解析 `ClientboundPlayerAbilitiesPacket` / `ClientboundPlayerCombatKillPacket` / `ClientboundGameEventPacket` / `ClientboundRespawnPacket`，
  死亡时引擎自动发送 `ClientCommand` 重生请求（1.5 秒后）并重置世界与实体数据，iOS HUD 绘制死亡覆盖层（`examples/death_test` 在本机离线服验证）。
  物品与背包：解析 `SetPlayerInventory` / `ContainerSetSlot` / `ContainerSetContent` / `SetCursorItem` 等包，`ItemStack` 解码（`items.rs`）覆盖计数、物品注册表 id 与常见数据组件（`custom_name`/`item_name`/`lore`/`enchantments`/`attribute_modifiers`/`custom_model_data`/`tooltip_display`/`use_remainder`/`dyed_color`/`charged_projectiles`/`bundle_contents`/`potion_contents`/`written_book_content`/`container`/`block_state` 等），内置 `builtin.rs` 物品/实体类型名表；容器槽位映射到 0..45 背包槽并可读取 9 格快捷栏（`examples/inventory_test` + RCON 在离线服实测）。
- 物品图标与快捷栏：`xycl-render/src/icons.rs` 从 client.jar 的 `item/`、`block/` 纹理或 26.4 `items/<name>.json` 物品模型定义解析每个内置物品的 16x16 图标，
  打包成 2048x864 的 32px 图标图集，引擎启动时写出 `<gameDirectory>/xycl_item_icons.png` 与 `xycl_item_icons.json`；
  状态 JSON 新增 `hotbar`（各格物品 id/名称/数量），iOS HUD 在快捷栏格内绘制图标与堆叠数字（`examples/item_icons` 生成并检查图集，1594/1686 物品有图标）。
 - 粒子：解析 26.4 `ClientboundLevelParticlesPacket`（含 `RandomizationType` 三种散布模式与 block/dust/item/trail 等带负载类型），
   `xycl-game/src/particles.rs` 本地模拟粒子寿命/重力/阻力；`build_particle_mesh` 生成相机朝向 billboard，优先从 atlas 取 `textures/particle/` 真实精灵（`Particle::texture`，flame/smoke/explosion/heart 等 50 余种），无精灵时回退纯色方块；引擎与裂纹共用叠加层上传（`examples/particle_test` + RCON `/particle` 离线服验证）。
  - 容器交互：解析 26.4 `OpenScreen` / `ContainerSetContent` / `ContainerSetSlot` / `ContainerClose`，发送 `ContainerClick`（点击/快速移动）与 `ContainerClose`；
  点击包的 carried 哈希故意与真实光标不匹配，使服务端在每次点击后回发权威光标（修复光标残留）；
  引擎状态 JSON 增加 `screen`（容器或玩家背包的原始菜单槽位）与 `cursor`，C ABI `xycl_game_click` / `xycl_game_close_screen`；
  iOS HUD 绘制容器/背包网格、物品图标、数量、光标与模式切换，“包”按钮打开玩家背包（`examples/container_test` 在离线服实测箱子拿取/放置/快速移动）。
  声音：解析 26.4 `Sound` / `SoundEntity` / `StopSound` 包，`sounds.rs` + 引擎 `sound.rs` 从 asset index 对象读取 `minecraft/sounds.json`，按权重与 `type=event` 解析音效条目，`lewton` 纯 Rust 解码 Ogg Vorbis 并写出 16-bit WAV 缓存（`<gameDirectory>/sounds_cache`），按距离/衰减计算音量与音高；状态 JSON 的 `sounds` 由 iOS `AVAudioPlayer` 播放（`examples/sound_test` 验证 2042 个事件解析与 WAV 生成）；单机模式挖掘/放置方块时由 `block_sound_kind` 按方块名映射到 vanilla `block.<stone|grass|gravel|sand|snow|glass|wool|wood|metal|deepslate|copper>` 音效族，经同一 `SoundRegistry` 播放；地面行走每累计约 1.9 格触发一次 `block.<kind>.step` 脚步声（音量 0.35，音高随机波动）。
   - 标题/副标题/动作栏：解析 26.4 `SetTitleText` / `SetSubtitleText` / `ClearTitles` / `SetActionBarText` 组件，状态 JSON 的 `title`/`subtitle`/`actionBar` 由 iOS HUD 绘制（`examples/title_test` 在离线服实测）。
    - Boss 血条：解析 26.4 `BossEvent` 的 ADD/REMOVE/UPDATE 操作，状态 JSON 的 `bossBars` 由 iOS HUD 顶部居中绘制（`examples/boss_test` 在离线服实测，需先 `bossbar set <id> players <name>`）。
    - 天气：解析 26.4 `GameEvent` 的雨/雷等级事件（服务端只持续下发 `RAIN_LEVEL_CHANGE` / `THUNDER_LEVEL_CHANGE`，无 START/STOP_RAINING，客户端按雨量阈值判定下雨），引擎按雨量/雷量压暗天空色，状态 JSON 顶层 `weather: {raining, rain, thunder}`（`examples/weather_test` 在离线服实测下雨、停雨）。
- iOS 游戏界面左上角有“退”按钮，点击停止引擎并返回启动器页面。
 - iOS 触控新增“潜”与“跑”两个切换按钮（发 `xycl_game_move` 的潜行/冲刺标志位），与左摇杆、跳跃、挖/放、快捷栏点击、容器/背包面板并存。
- 引擎线程用 `catch_unwind` 包裹，panic 会转成状态 JSON 的 `error` 由宿主展示而不终止宿主进程（release 配置取消 `panic = "abort"`）。
 - 渲染性能：每个区块单独持有 GPU 顶点缓冲（`WorldRenderer::upload_chunk` / `remove_chunk`），引擎只上传被重新网格化的脏区块；绘制时按相机视锥剔除整块 AABB（`math::frustum_planes` / `aabb_in_frustum`），不再每帧拼接全世界上传。
- 第一人称手持方块：`xycl-render/src/mesh.rs::build_hand_mesh` 把当前快捷栏方块的模型放到视图右下角（独立透视 uniform、`WorldRenderer::upload_hand`，深度始终通过不写深度），单机与联机分别按本地背包/服务器快捷栏的 `held_item` 更新（`examples/local_world` 离屏验证）。
- 实体手臂摆动：解析 CB Animate（play id 3，main/offhand）写入 `Entity::swing_ticks`，人形/骷髅模型主手或副手在 6 tick 内前摆 1.1 rad（`entity.rs` 的 `Part::arm`），`examples/entity_test` 展示受击+摆动僵尸。
- 第一人称手持物品精灵：非方块物品（剑/工具/食物等）用物品图标图集按 NDC 四边形画在右下角（`mesh.rs::build_hand_item_mesh` + `gpu.rs` 无 uniform 的 hand-item 管线 + `WorldRenderer::set_icon_atlas`/`upload_hand_item`）；引擎在快捷栏物品不是方块模型时上传精灵，否则显示手持方块（`examples/local_world` 展示钻石剑）。
- 掉落物品实体：`Entity` 解析 `ClientboundSetEntityData` 中 index 8 / serializer 7 的 ItemStack 写入 `Entity::item`；`mesh.rs::build_item_sprite_mesh` 用物品图标图集生成世界空间 billboard（轻微上下浮动），`gpu.rs` 新增 `ITEM_WORLD_SHADER` 与 `WorldRenderer::upload_item_sprites`（联机循环每帧上传）；`examples/item_sprite_test` 离屏渲染 6 种掉落物验证。
- 实体装备：解析 `ClientboundSetEquipment`（play id 105，slot 字节高位置 1 表示继续，随后一个 ItemStack）写入 `Entity::equipment`（0 主手/1 副手/2 靴/3 腿/4 胸/5 头）；人形生物主手/副手物品用物品图标精灵画在手部附近（依实体 yaw 旋转），`examples/equipment_test` 在离线服验证（骷髅弓 `equipment[0]=Some((1031,1))`）。
 - 距离雾：世界着色器把片元按到相机的距离（顶点输出世界坐标，uniform 中 eye/fog/fog_color）混合到与天空一致的雾色，清屏色与雾色共用 `sky_color_for_darken`（午夜深蓝到白天天蓝）；`WorldRenderer::set_fog(start, end)` 由引擎按服务器视距（chunk radius × 16，0.75 起雾）或单机流式半径设置，手持物品管线用 1000/1001 的雾范围避免受影响（`examples/render_world` 用 40/200 验证远景融入天空）。
 - 重生后的移动抑制：`GameClient` 收到 `Respawn` 后设 `respawn_pending`，在服务端随后的 `PlayerPosition` 到达前不再发送旧坐标的移动包，避免死亡重生后服务端报 moved too quickly 与位置回弹。
- 游泳与实体运动：`BlockModels::fluid_table` 按方块状态给出流体种类（水/海草/海带=1、岩浆=2），玩家在水中减速下沉、按住跳跃上浮（`Player::tick_with_fluid`）；解析 26.4 `SetEntityMotion` / `AddEntityMotion`（LpVec3）与 `EntityPositionSync`（Linear / Stepped 路径）更新远端实体速度与位置。
- 方块实体：区块包与 `BlockEntityData` 包里的方块实体 NBT 现在会保存在 `World` 中；箱子、陷阱箱、末影箱与铜箱子按方块状态朝向用 `entity.rs::build_block_entity_mesh` 自建 14×14 模型渲染（`examples/chest_test` 离屏验证），同时修复了空模型方块（箱子/流体）被错误渲染成 missingno 方块，以及调色板容器从 0 位扩展到 4 位时写入原始状态 id 而不是调色板索引的问题（导致新放置方块不显示的根因）。
- 箱子开盖动画：解析 26.4 `BlockEvent`（play id 8，action 1 携带开箱玩家数），客户端按 0.1/tick 平滑开合度，`build_block_entity_mesh` 让箱盖与锁扣绕背部铰链旋转（`examples/chest_test` 离屏对比闭合/打开箱子）。
- 双手箱：按 26.4 原版 `ChestModel` 几何渲染 left/right 半箱（15 像素宽、隐藏相邻内侧面、锁扣位于外侧边缘），使用对应的 `*_left`/`*_right` 贴图，开盖平滑为 `1-(1-open)^3` 并按原版角度绕背部铰链旋转。
- 潜影盒：17 色潜影盒按 `ShulkerBoxModel` 几何（底座 16×8、盖子 16×12）与 `facing` 六向旋转渲染，使用 `textures/entity/shulker/shulker*.png`；开合沿用 `BlockEvent` 进度，盖子上升并绕 Y 轴旋转 270°×progress（`examples/shulker_test` 离屏验证）。
- 头颅：骷髅、凋灵骷髅、僵尸、苦力怕、玩家、龙首、猪灵头按原版模型几何渲染（龙首 7 个组件含下颌、猪灵含耳朵与獠牙），地面 `rotation` 16 段与墙面 `facing` 四向按 `SkullBlockRenderer` 变换定位，玩家头颅叠加帽子层与默认 Steve 皮肤（`examples/skull_test` 离屏验证）。
- 装饰陶罐：按 `DecoratedPotRenderer` 几何与朝向变换渲染陶罐（颈部两盒、上下 14×14 平面、四侧 16 像素平面），从方块实体 NBT `sherds` 的 front/back/left/right 读取 `*_pottery_sherd` 切换 23 种原版纹饰贴图，缺省用素面侧贴图（`examples/pot_test` 离屏验证）。
- 潮涌核心（conduit）：按 `ConduitRenderer` 几何绘制（未激活时 6×6×6 外壳 `conduit:base`；周围 5×5 范围内有足够海晶石/海晶灯方块时显示 8×8×8 笼子 `cage`、16×16×16 双层风旋立方体 `wind/wind_vertical` 与面向的 8×8 眼睛平面，眼睛贴图 `open_eye/closed_eye`；风旋类动画贴图只取首帧；`examples/conduit_test` 离屏验证）。
- 云层：读取原版 `textures/environment/clouds.png`（灰度遮罩转为白色+透明度）用重复采样绘于 y=192 的 6144×6144 跟随相机的四边形，随时间缓慢漂移并受天空明暗/雾影响（`examples/cloud_test` 离屏验证）。
- 旗帜：地面与墙面旗帜按原版 `BannerModel`/`BannerFlagModel` 自建旗杆、横杆与 20×40 旗面模型，朝向由方块状态 rotation/facing 决定；从 `BannerBlockEntity` NBT `patterns` 逐层读取图案与颜色，用 `base.png` 与 `entity/banner/*.png` 图案贴图在实体图集里合成每面旗帜的 64×64 贴图（最多 256 种），支持边框、十字、骷髅、苦力怕、渐变、砖块、花朵、条纹等原版纹饰（`examples/banner_test` 离屏验证）。
- 水下/岩浆雾：引擎每帧按相机眼睛所在方块的流体类型切换雾（水：0–18 格蓝色雾；岩浆：0–4 格橙色雾，`WorldRenderer::set_fog_color_override`），视线离开即恢复距离雾与天空色（`examples/underwater_test` 离屏验证）。
- 服务器资源包握手：解析 26.4 `ResourcePackPush`（UUID/URL/hash/required/可选提示组件）与 `ResourcePackPop`，在配置和游戏阶段都回复 `ResourcePack` 包（ACCEPTED + SUCCESSFULLY_LOADED），避免服务端等待响应；握手的同时把资源包记录到客户端待处理列表，引擎（启用 `online` TLS 特性时）下载并缓存到 `<gameDirectory>/resourcepacks/server_<uuid>.zip`，通过 `Assets::add_pack` 叠加到客户端 jar 之上重建方块图集、实体图集、物品图标与旗帜图案（`xycl-render/src/assets.rs` 单测 `resource_pack_overrides_client_jar_entries`）；随后用叠加后的资源重建方块模型（blockstates/model JSON 覆盖生效）并把所有已加载区块标记为需要重建网格（`examples/pack_model_test` 验证 dirt→gold_block 模型覆盖）；同时用各资源包自带的 `assets/minecraft/sounds.json` 叠加音效事件定义并优先读取包内 `sounds/**/*.ogg`（`sound::SoundRegistry::open_with_packs`，缓存键按包内内容哈希），单测 `resource_pack_sounds_json_and_objects_are_layered`。
- 商人交易：解析 26.4 `ClientboundMerchantOffersPacket`（`trading.rs`：ItemCost 含组件谓词、出售结果、可选的第二收购、耗尽/使用数/最大次数/经验/特殊价格/价格倍率/需求），发送 `Interact`（LpVec3 交互位置）右键实体打开村民交易菜单，`select_trade` 选择交易，`container_click` 拿取结果；打开/关闭非 0 容器菜单时把玩家背包槽位同步回本地缓存（含 `CrafterMenu` 槽位偏移，`examples/trading_test` 在本机离线服实测村民交易、拿取、背包同步与关闭清理）。
- 交易引擎与 iOS 面板：引擎 `xycl_game_status` 输出 `trades` 摘要（available/container/count/revision），通过 `xycl_game_trades()` 按需拉取报价 JSON、`xycl_game_trade_select()` 发送 `SelectTrade`；iOS `XYCLGameView` 收到商人报价自动弹出交易面板（收购/出售图标与数量、缺货标记、分页、关闭），点选报价后回到容器界面用既有槽位点击拿取结果，“易”按钮可重新打开面板，“放”键在准星 3 格内有实体时优先发送 `Interact`。
- 进度（成就）引擎与 iOS 面板：`ClientboundUpdateAdvancementsPacket` 已解码（标题/描述/图标/框架/隐藏/坐标/前置/需求组/进度），引擎 `xycl_game_status` 输出 `advancements` 摘要（count/completed/revision/toasts/tab；toasts 是 26.4 服务器控制完成提示的开关，不表示打开界面），通过 `xycl_game_advancements()` 按需拉取条目 JSON、`xycl_game_advancement_tab()` 打开或关闭进度界面（`SeenAdvancements`）；iOS `XYCLGameView` 左上新增“成”按钮弹出进度面板（6×4 分页格子、完成勾选、隐藏未完成显示为 ???），点格子查看详情（图标/标题/类型/完成状态的进度计数/描述/ID），详情内“返回”回列表。
- 手持地图：引擎 `xycl_game_status` 输出 `map` 摘要（地图 id 与修订号），`xycl_game_held_map()` 按需返回手持地图 JSON（缩放/锁定/修订号/16384 字节打包颜色 base64 与装饰标记）；iOS `XYCLGameView` 左上新增“图”按钮，打开手持地图面板，按 26.4 地图调色板与亮度档解码为 128×128 图像并按协议装饰坐标绘制标记（白三角为玩家、橙三角为其他标记，按 rotation×22.5° 旋转），无手持地图时显示提示（`examples/map_test` 在本机离线服实测空地图生成、`MapItemData` 解码与手持地图同步）。
- 服务器对话框：完整解码 26.4 `ShowDialog` / `ClearDialog`（`dialog.rs`，支持 notice / server_links / dialog_list / multi_action / confirmation 五种类型、正文文本与物品段落、文本/数字区间/布尔/单选输入控件，以及 run_command、suggest_command、open_url、copy_to_clipboard、change_page、show_dialog、custom 与 dynamic 模板动作），发出的 `CustomClickAction` 携带可选 NBT 载荷；引擎 `xycl_game_status` 输出 `dialog` 摘要（visible/revision），通过 `xycl_game_dialog()` 按需拉取完整对话框 JSON、`xycl_game_dialog_click()` / `xycl_game_dialog_cancel()` / `xycl_game_dialog_input()` 驱动按钮与输入；iOS `XYCLGameView` 在服务器弹窗时自动显示原生面板（标题、正文、输入行、按列数排布的按钮与分页），点输入行弹出编辑框，点按钮执行原版动作（`examples/dialog_test` 在本机离线服实测多动作对话框、子对话框、动态命令模板与输入回传）。
- 聊天与命令补全：客户端统计 `CommandSuggestions` 修订号；引擎 `xycl_game_status` 输出 `commands` 摘要（revision/id/start/length/count），`xycl_game_command_request()` 以 120ms 节流发送 `CommandSuggestion`（自动去掉命令前的 `/`），`xycl_game_command_suggestions()` 返回带 tooltip 的建议列表；iOS `XYCLGameView` 的“聊”按钮改为内置原生聊天输入栏（顶部输入框、发送/取消、横向补全按钮），输入 `/` 命令时按服务端返回的 start/length 替换文本并继续请求建议（`examples/actions_test` 在本机离线服验证 `hel` → `help` 与建议 start/length）。
- 协议压力自检：`examples/stress_test.rs` 连接本地离线服持续轮询并打印位置/区块/实体/生命/对话框/背包计数，任何解码错误会直接中止，便于回归时快速扫过服务器实际下发的全部游戏包。
- 站台容器界面（铁砧/附魔台/讲台/信标）：`ContainerSetData` 解析为 `OpenContainer.properties`，引擎 `xycl_game_status` 的 `screen` 增加 `menu` 与 `properties`；新增 `xycl_game_container_button()`、`xycl_game_rename_item()`、`xycl_game_beacon_effects()` 与 `xycl_game_beacon_choices()`（主效果 5 项、次要仅再生）。iOS `XYCLGameView` 按菜单类型显示站台按钮（铁砧改名、附魔台 1/2/3 档、讲台上一页/下一页/取书、信标选效果）与页脚（页码/等级/附魔花费）；`examples/station_test` 在本机离线服实测铁砧改名并取回、附魔台扣青金石与等级、讲台放书/翻页/取书、信标 4 层金字塔支付与主/次效果。
- 单机合成（2x2 背包合成格与 3x3 工作台）：引擎从 26.4 client.jar 读取配方与物品标签 JSON（`craft.rs`，shaped 支持平移/镜像、shapeless 回溯匹配、标签展开），本地背包加入 2x2 合成格（槽 1..=4、结果槽 0）：点击/Shift 快速合成消耗材料、关闭界面时合成格物品退回背包，并在本地世界存档中保留；`xycl_game_status` 的 `screen` 增加 `local` 与 `craft`（本地合成格宽度 2/3）标志，iOS `XYCLGameView` 在本地屏幕顶部显示 2x2 合成格与结果格；对准工作台按“放”键打开 3x3 合成台（槽 0 结果、1..=9 输入格、背包映射到屏幕槽 10..=45），iOS 按 `craft`=3 显示 3×3 布局。
- 单机熔炉、高炉与烟熏炉：引擎从 26.4 client.jar 读取 smelting/blasting/smoking 配方与物品燃料组件解析后的时长表（`craft.rs` 的 `cooking_fuel_ticks`，345 项含木板/原木/煤/岩浆桶/船/羊毛与旗帜等颜色变体），按烹饪站种类匹配配方（高炉与烟熏炉只接受各自配方，JSON 烹饪时长已体现 2 倍速度），本地炉子按原版 tick 逻辑燃烧燃料（岩浆桶留空桶）、累计烹饪进度并在完成时产出结果与经验计数（湿海绵+桶换水桶），输入/燃料/结果槽在关闭时退回背包；对准熔炉、高炉或烟熏炉按“放”键打开菜单（屏幕 `menu`=15/11/23、`title` 为 `container.furnace`/`container.blast_furnace`/`container.smoker`、槽 0/1/2 与 3..=38 背包映射、`properties` 输出燃烧值与燃料总值/烹饪值与烹饪总时长），iOS `XYCLGameView` 对这三种 `menu` 使用输入/燃料/结果与背包布局，并在面板底部显示燃烧/烹饪百分比（`local_furnace_smelts_with_fuel_and_maps_screen_slots`、`local_blast_furnace_and_smoker_use_their_own_recipes` 单测验证）。
- 单机箱子：对准箱子/陷阱箱/木桶按“放”键打开 27 格容器（屏幕 `menu`=2、槽 0..=26 为容器、27..=62 映射背包 9..=44，`title` 为 `container.chest`），物品可拿放、合并、Shift 快速移入背包；关闭界面时内容按方块坐标写回，破坏箱体时掉落内容物，并随世界存档持久化（`LocalSave.chests`）；iOS 按 9×3 容器/主背包/快捷栏三段布局自动打开面板（`local_chest_stores_items_and_maps_screen_slots` 单测验证）。
- 配置阶段公共包：补齐 26.4 配置阶段缺失的 11 个包（CustomPayload、ResetChat、PostEffects、StoreCookie、Transfer、UpdateEnabledFeatures、CustomReportDetails、ServerLinks、ClearDialog、ShowDialog、Commands）。StoreCookie 写入会话 cookie 表（上限 5120 字节），CookieRequest 在登录/配置/游戏阶段按表回 CookieResponse（无值显式回复 absent）；Transfer 记录 host/port/properties 并输出日志（不自动重连）；CustomReportDetails 与 CustomPayload 记录并在配置阶段整表/队列更新；ServerLinks 解析 10 种已知类型与组件标签；配置阶段的 ShowDialog 直接解码内联 NBT 对话框，ClearDialog 关闭当前对话框，Commands 复用游戏阶段的命令树解码器；游戏阶段的同名包改为复用同一批 helper。
- 切石机配方选择：客户端 `UPDATE_RECIPES` 记录修订号；引擎仅对菜单类型 25（切石机）按输入槽 0 的物品过滤 `SelectableRecipe`（`ItemHolderSet` 的标签/直列 id 两种形式、保持线序并把过滤后下标作为按钮 id），引擎在状态快照中按容器 id、菜单、输入物品、选中下标与配方修订号重建切石机配方缓存，`xycl_game_stonecutter_recipes()` 按需返回 `{container,menu,input,inputName,selected,revision,recipes:[{button,result:{id,name,count}}]}`，`xycl_game_container_button()` 发送选中的 `ContainerButtonClick`；iOS `XYCLGameView` 在切石机菜单底部显示“配方”按钮并弹出配方动作表（当前选中项带 ✓）；`examples/stonecutter_test` 在本机离线服实测放入石头、选配方后结果槽切换（石砖/圆石）、取走结果到背包。
- 织布机配方选择：织布机菜单（menu=19）由旗帜槽 0、染料槽 1、图案槽 2、结果槽 3 与玩家背包组成，按钮 id 为可选图案列表下标。客户端 `loom_patterns()` 按 26.4 规则生成列表：无图案物品时用同步的 `minecraft:banner_pattern` 的 `minecraft:no_item_required` 标签（32 项），放入图案物品时用其 `provides_banner_patterns` 组件（线格式 HolderSet；26.4 该组件为客户端延迟默认值且不随物品栈下发，客户端按物品名回退解析 `minecraft:pattern_item/<base>` 标签）；引擎按容器、选中属性和列表重建缓存，`xycl_game_loom_patterns()` 按需返回 `{container,menu,selected,hasBanner,hasDye,hasPattern,patterns:[{button,id,name}]}`；iOS `XYCLGameView` 在织布机菜单底部显示“图案”按钮并弹出图案动作表（当前选中带 ✓、页脚显示已选下标）；`examples/loom_test` 在本机离线服实测放入白旗与红染料得到 32 项通用图案并织出带图案旗帜，再放入苦力怕旗帜图案物品后列表缩为 1 项（`minecraft:creeper`）并成功取走结果。
- 玩家动作同步：客户端新增 `player_command()` / `stop_sleeping()` 发送 26.4 `ServerboundPlayerCommand`（动作 0..6：停止睡觉、开始/停止疾跑、开始/停止骑乘跳跃、打开背包、开始鞘翅滑翔），输入疾跑标志切换时自动同步；`examples/input_test` 用实体谓词在本机离线服实测服务端看到 `is_sprinting`/`is_sneaking` 状态随输入切换。
- 容器进度显示：iOS 容器面板复用 `ContainerSetData` 同步属性，为高炉（menu 11）、烟熏炉（menu 23）显示与熔炉相同的燃烧/烹饪百分比，为酿造台（menu 12）显示酿造/燃料百分比；在线工作台（menu 13）在屏幕快照中标记 `craft`=3，iOS 按结果槽 0、输入格 1..=9、背包 10..=45 的三段布局显示 3×3 合成界面。
- 服务端动作包补全：新增 `serverbound.rs` 纯编码器并在 `GameClient` 暴露方法，覆盖 19 个 26.4 服务端游戏包：SelectBundleItem、ChangeDifficulty、ChangeGameMode、ChatAck、ClientInformation、CustomPayload、DebugSubscriptionRequest、EditBook、BlockEntityTagQuery、EntityTagQuery、JigsawGenerate、LockDifficulty、MoveVehicle、PaddleBoat、PlayerAbilities、SetCreativeModeSlot、SetGameRule、SpectatorAction、TeleportToEntity；`examples/serverbound_test` 在本机离线服实测客户端信息/聊天确认/锁定难度/切换难度与模式/船桨/能力/旁观/捆绑选择/自定义载荷/载具移动/方块实体 NBT 查询，以及 `edit_book` 把书与笔写成带标题与页内容的成书（服务端 `SelectedItem` 数据确认）。
- 单机切石机：引擎从 26.4 client.jar 解析 `stonecutting` 配方（`craft.rs` 的 `StonecuttingRecipe`/`Recipes::stonecut`，按装入顺序过滤），本地切石机菜单（`menu`=25，槽 0 输入、1 结果、屏幕槽 2..=37 映射背包 9..=44，`properties[0]` 为选中下标）在输入物品变化时重建可选列表（单条配方自动选中），点击/Shift 快速移动/取走结果消耗输入，关闭界面时输入退回并恢复 2x2 合成；状态快照期间把同一 JSON 写入 `xycl_game_stonecutter_recipes()` 缓存（`container`=0），iOS `XYCLGameView` 复用切石机“配方”动作表并显示“已选配方”页脚；对准切石机按“放”键打开（`local_stonecutter_selects_and_takes_recipe` 单测验证）。
- 单机锻造台：引擎解析 26.4 `smithing_transform` 配方（`craft.rs` 的 `SmithingRecipe` / `Recipes::smith`，trim 配方不参与变换），本地锻造台菜单（`menu`=22，槽 0 模板、1 基底、2 附加材料、3 结果，屏幕槽 4..=39 映射背包 9..=44，`title` 为 `container.smithing`）在三件原料齐全且匹配配方时产出结果，取走/快速移动结果消耗三件原料各 1 个，关闭界面时原料退回并恢复 2x2 合成；iOS `XYCLGameView` 按 `menu`=22 显示站台布局；对准锻造台按“放”键打开（`local_smithing_table_transforms_with_template_and_addition` 单测验证）。
- 单机特殊合成配方：引擎解析 26.4 的 `crafting_transmute`（染色变换：1 输入 + 1 材料，材料/输入同物品时不合成，跳过带 `add_material_count_to_result` 与 `material_count` 的地图复制）、`crafting_dye`（皮革护甲染色：1 目标 + 任意染料）与 `crafting_imbue`（3×3 满格、中心滞留药水 + 8 个材料 → 药水箭 ×8），并在 2×2/3×3 合成格匹配链中位于有序/无序配方之后；依赖物品组件或耐久的特殊配方（成书复制、修复物品、烟花、地图扩展、盾牌装饰、旗帜复制）暂不参与；`craft.rs` 单测 `special_recipes_transmute_dye_and_imbue` 与真实 jar 断言、引擎单测 `local_crafting_applies_transmute_and_imbue_recipes` 验证。
- 在线合成器（crafter）界面：菜单类型 7 使用独立 iOS 槽位布局（槽 0..=8 为 3×3 输入格、45 为结果槽、9..=44 为玩家背包），复用 `ContainerSetData` 同步的属性 0..=8（合成格禁用状态）与 9（是否被红石激活）：禁用格绘制为暗色“×”且触摸时忽略，不再发送 `ContainerClick`；`examples/station_test` 在本地离线服实测打开合成器（`menu=7`、46 槽、属性 0..=9）并在 2×1 木板的合成格中产出木棍 ×4（结果槽 45 同步）；新增 C ABI `xycl_game_container_slot_state(slot, enabled)` 与 iOS 底部“开关格”站台按钮，点按钮后点一个合成格发送 `ServerboundContainerSlotStateChanged` 切换启用状态（仅空槽可禁用），`station_test` 实测空槽禁用（属性 1）→ 重新启用（属性 0）→ 放入木板仍产出木棍 ×4。
- 在线坐骑界面：`ClientboundMountScreenOpen` 按实体类型打开对应菜单（马/驴/骡/骆驼/羊驼族 `menu`=1000，鞍槽 0、护甲槽 1、`columns*3` 个坐骑储物槽；鹦鹉螺 `menu`=1001，仅鞍/护甲两槽），未知实体忽略且不覆盖当前界面；`OpenContainer.columns` 经引擎 `screen.columns` 输出到 iOS，`XYCLSlotLayout` 根据 `menu`/`columns` 排布坐骑储物与玩家背包（列数限制 0..=5）；`examples/mount_test` 在本机离线服实测驯服并带箱子的驴（`menu=1000`、columns=5、53 槽）与鹦鹉螺（`menu=1001`、38 槽）打开界面、放入/取回鞍与储物物品。
- 服务端游戏包补全（第二批）：`serverbound.rs` 新增 MovePlayer Pos/Rot/StatusOnly、PingRequest、ChatSessionUpdate、ChatCommandSigned、SetCommandBlock、SetCommandMinecart、SetJigsawBlock、SetStructureBlock、SetTestBlock 与 TestInstanceBlockAction 编码器（`Writer::varlong`），`GameClient` 对应暴露 `send_move_player_*`、`ping_request`（记录 `pong_time`）、`chat_session_update`、`send_signed_chat_command`、`set_command_block`、`set_command_minecart`、`set_jigsaw_block`、`set_structure_block`、`set_test_block`、`test_instance_block_action`；单测校验线格式与非法参数，`examples/serverbound_test` 在本机离线服实测 Ping 回显、三个移动包、命令方块命令/模式/输出标志、结构方块偏移/尺寸/镜像/旋转/完整性/种子/标志、拼图方块名称/目标/池/最终方块/接头/优先级、测试方块消息与模式、测试实例方块动作、命令方块矿车命令，均以 RCON `data get` 确认服务端落盘。
- 在线站台槽位布局：iOS `XYCLSlotLayout` 为在线熔炉/高炉/烟熏炉（menu 11/15/23，槽 0 输入、1 燃料、2 结果）、铁砧/砂轮/商人/制图台（menu 9/16/20/24，槽 0/1 输入、2 结果）、锻造台（22，槽 0 模板、1 基底、2 附加、3 结果）、酿造台（12，槽 3 原料、槽 0..=2 三瓶药水、槽 4 燃料）、附魔台（14，槽 0 物品、1 青金石）、信标（10，槽 0 支付材料）、讲台（18，仅槽 0 一本书）、漏斗（17，槽 0..=4）、织布机（19，槽 0 旗帜、1 染料、2 图案、3 结果）与切石机（25，槽 0 输入、1 结果）提供各自的原版槽位排布，玩家背包按各菜单的槽位偏移排列（讲台没有玩家背包槽）。
- 单机饥饿与进食：`craft.rs` 的 `food_nutrition()` 收录常见食物饥饿值；单机循环通过 `local_food_tick()` 每 30 秒消耗 1 点饥饿值（`Status.food` 实时写入），饥饿值不低于 18 时每 4 秒回复 1 点生命，为 0 时每 4 秒流失 1 点生命（最低 1 点不致死）；`local_eat()` 在对着空气按“放”键时吃一个手持食物并恢复饥饿值（数量 -1、饥饿值上限 20）；重生时恢复满饥饿值。饥饿值与生命值写入 JSON 存档的 `food`/`health` 字段（旧存档缺省 20）；单测 `local_hunger_drains_regens_starves_and_eats_food` 与 `local_save_roundtrip_json` 验证这些规则。
- 单机重力方块：破坏方块后 `settle_falling_blocks()` 让同一列上方的沙子、红沙、沙砾与可疑沙/沙砾下落填入空位（每次移动都写入存档修改列表）；放置这些方块时 `settle_placed_falling_block()` 也会让悬空的方块落到下方第一个实心方块上，其余方块不受影响；单测 `falling_blocks_drop_into_broken_column` 与 `placed_sand_falls_to_the_first_solid_block` 验证下落与实心阻挡。
- 单机挖掘时间与工具：`local_block_hardness()` 为常见方块提供近似原版硬度（水/熔岩/基岩/命令方块等不可破坏），`local_tool_kind()` 区分镐/斧/锹与木/石/铜/铁/金/钻石/下界合金速度，挖掘时间按原版公式（硬度 × 可掉落 1.5 或不可掉落 5 / 工具速度）计算并替换固定的 0.25 秒；石质/金属类方块没有镐时挖掘变慢且不掉落；每帧按准星目标重置挖掘进度；单测 `local_mining_times_follow_hardness_and_tools` 验证石头/泥土/橡木/钻石矿/黑曜石/基岩与掉落条件。
- 单机合成器与本地界面切换：单机循环可打开/关闭 crafter（menu 7，槽 0..=8 输入格、槽 45 结果、背包 9..=44），空槽可通过 ContainerAction::SlotState 禁用/启用（禁用格不参与配方匹配），结果支持取一组与连续合成进背包；iOS XYCLSlotLayout 同时支持本地合成器 3x3 布局，并修正单机界面（id 恒为 0）切换检测，所有本地站台菜单（含高炉/烟熏炉/切石机/锻造台/合成器）打开时自动弹出背包界面、切换时重置面板状态；单测 local_crafter_crafts_and_only_disables_empty_cells。
- 配方书“仅可合成”筛选：引擎 `recipe_list_json` 在 crafting 配方书过滤开关打开时按 `crafting_requirements` 过滤（用缓存的玩家背包 36 格 + 副手统计物品并逐个消耗，标签用物品标签解析），status `recipeBook` 新增 `listRevision`，背包/过滤变化触发缓存重建；iOS 配方书面板新增“全部配方/仅可合成”切换按钮并在 `listRevision` 变化时重新拉取列表，底栏还有搜索框（按结果名称、物品标识符或配方类型即时过滤当前列表，清空后恢复全量）；单测 `recipe_filter_matches_requirements_and_consumes_counts`。
- 单机配方书：`craft.rs` 的 `Recipes::book_recipes(grid_size)` 从 26.4 client.jar 的 shaped/shapeless 配方生成有序/无序配方书条目（跳过 transmute/dye/imbue 与特殊配方；2×2 只列适配 2×2 的条目，3×3 列表随打开的合成台切换）；单机循环复用 `RECIPE_CACHE` 并按 `recipe_book[0]` 筛选开关用背包 9..=44 做“仅可合成”过滤、`local_recipe_revision` 写入 `recipeListRevision`，`xycl_game_recipe_book_set()` 只更新本地开关（不发给服务器）；点击配方经 `RECIPE_QUEUE` 调用 `LocalInventory::place_book_recipe()` 在空合成格（2×2 或已打开的 3×3 工作台）按 shaped 平移/镜像或 shapeless 顺序扣减背包原料放入 1 个，结果槽立即重算，失败不改状态；iOS 既有配方书面板、搜索与“仅可合成”按钮在单机模式直接可用（`local_recipe_book_lists_and_places_craftable_recipes` 与真实 jar 测试 `real_jar_recipe_book_places_common_recipes` 验证，引擎 46 项单测通过）。
- 单机命令与聊天：单机循环现在消费聊天输入队列，普通文本回显为 `Player: ...` 并写入状态 `chat`（最多保留 50 行、同步最近 6 行）；`/` 开头在本地解析执行，不发送网络包：`/give <物品> [数量]`（接受无命名空间前缀，校验内置 26.4 物品表，数量 1..=2304，直接放入背包）、`/tp <x> <y> <z>`（支持 `~`/`~偏移`，限制在 ±29,999,984 与 -64..320，清零速度）、`/time set day|noon|night|midnight|<刻>` 与 `/time add <刻>`（取模 24000 并影响昼夜/敌对生成，世界时间写入存档 `day_time` 并跨重启保留）、`/help`；未知命令给出提示；单测 `local_commands_give_tp_and_time` 验证给予、错误物品/数量、传送坐标解析与时间设置。
- 单机摔落伤害：本地玩家不在地面时记录下坠期间的最高 y，落地后按 26.4 公式扣血（下落超过 3 格才受伤，伤害为 ceil(下落距离 - 3)，在水中/死亡时重置记录）；致死同样进入 1.5 秒重生流程并发出受伤音效；单测 `local_fall_damage_requires_three_block_drop` 校验临界距离与 NaN/无穷输入。
- 单机睡觉：对着任意床按“放”键时不再尝试在其上放方块，而是进入简化睡觉流程——世界时间（取模 24000）处于夜晚 12542..=23460 刻时把时间推进到下一个清晨（24000 的倍数；如 13000→24000、18000→24000），聊天栏提示“已睡到天亮”；白天/清晨点击提示“只能在夜晚睡觉”并保持时间不变；跨天后的时间随 `day_time` 存档持久化；单测 `local_sleep_skips_night_to_dawn` 验证时间窗口与跳转。
- 单机创造模式：聊天栏输入 `/gamemode creative`（别名 `/gm`，也接受 `c`/`1`）或 `/gamemode survival`（`s`/`0`）切换游戏模式；模式写入 `xycl_local.json` 的 `creative` 字段（旧存档默认生存）并跨重启保留。创造模式下不再累计摔落伤害、僵尸近身不扣血、饥饿值不再消耗/回血，放置方块不消耗手持物品，挖掘可破坏方块瞬间完成且不掉落物品（基岩等无硬度上限方块仍不可破坏）。创造模式下 300ms 内连续两次按下跳跃键切换飞行：飞行时按住跳跃上升、潜行下降、松开悬停，水平速度 10.92（疾跑飞行 21.84）；切回生存或死亡时自动退出飞行，飞行状态不写入存档。联机时若服务器通过 `PlayerAbilities` 允许飞行（创造/旁观），同样双击跳跃发送 `ServerboundPlayerAbilities` 切换飞行。发送后客户端立即在本地预测飞行状态（服务器不回显该包），`cargo run -p xycl-game --example abilities_test` 可在本地服实测（检查服务端 `abilities.flying` 为 1b 并上升后落地）。单测 `creative_mining_is_instant_but_keeps_bedrock_unbreakable`、`creative_flight_toggles_on_double_tap_within_300ms`、`creative_flight_ignores_gravity_and_uses_jump_sneak` 与本地命令测试覆盖模式解析、飞行、瞬间挖掘与存档字段。
- 进行中：iOS 真机验证与更多游戏包.
  实体渲染：`xycl-render/src/entity.rs` 从 client.jar 构建 64x64 格实体皮肤图集（`EntityAtlas`），
  `model_for` 提供通用盒模型（人形含细臂骷髅、苦力怕、猪/牛/哞菇/羊/鸡四足、蜘蛛/洞穴蜘蛛、村民、史莱姆/岩浆怪、恶魂 9 触手），`Part::scale` 支持原版模型整体缩放（史莱姆 2x、恶魂 4.5x）；铁傀儡、雪傀儡、鱿鱼同样按原版几何加入；末影人（-14 抬高的人形，长肢 30px）、蜜蜂（身体/尾刺/触角/翅膀/足条纹）、狼、狐狸、末影螨、蠹虫（7 节身体+3 层绒毛）、蝙蝠（两段翅膀）、恼鬼（小体型+薄翅）、猪灵（宽头/鼻/獠牙/双耳）、掠夺者/卫道士/唤魔者/幻术师（长袍/大帽/鼻子/抱臂）按原版几何加入（`examples/bee_test`、`illager_test`、`new_mobs_test` 离屏验证）；烈焰人（头部+12 根环绕棒）、僵尸猪灵/猪灵蛮兵（猪灵几何换贴图）、女巫（村民几何换女巫贴图）同样加入（`examples/illager_test` 渲染）；守护者/远古守卫者（躯干、侧板、顶底板、12 根尖刺、眼睛与三段尾巴，远古守卫者 2.35 倍缩放）也已加入（`examples/guardian_test` 渲染）；潜影贝实体、悦灵、美西螈、山羊、熊猫、北极熊按原版几何加入（`examples/mobs5_test` 渲染）；骆驼、盔甲架、炽足兽、监守者、旋风人、劫掠兽同样加入（`examples/mobs6_test` 渲染）；兔子、海豚、疣猪兽、僵尸疣猪兽、幻翼按原版父子部件偏移与旋转链（`Mat3` 矩阵工具）加入（`examples/mobs7_test` 渲染）；鳕鱼、鲑鱼、海龟按原版几何加入（`examples/mobs8_test` 渲染）；青蛙、蝌蚪、河豚、热带鱼（`examples/mobs9_test` 渲染）、猫（`examples/mobs10_test` 渲染）、羊驼、嗅探兽（`examples/mobs11_test` 渲染）、马/驴/骡（`examples/mobs12_test` 渲染）、鹦鹉、犰狳（`examples/mobs13_test` 渲染）、发光鱿鱼、骷髅马、僵尸马、行商羊驼、流浪商人、豹猫（`examples/mobs14_test` 渲染），
  行走肢体摆动与头部转向/俯仰动画由实体速度与视角驱动；未知类型保留 uuid 色调盒；渲染器新增实体图集绑定
  （`set_entity_atlas`），引擎每帧上传实体网格（`examples/entity_test` 与 `examples/mob_lineup` 离屏验证）。
  其他玩家皮肤：`tablist.rs` 保存 `PlayerInfoUpdate` ADD_PLAYER 里的 `textures` 属性，引擎 `skins.rs` 用自带 base64 解码与 JSON 解析取出皮肤 URL，在线特性下由后台线程下载并解码 PNG，写入 `EntityAtlas` 的新格子（`add_player_skin`，支持 64x64 与原版 64x32 旧皮肤转换，同一 UUID 只请求一次；`textures.SKIN.metadata.model == "slim"` 的皮肤使用 3px 手臂的 slim 人形模型），渲染时按实体 UUID 替换人形默认 Steve 贴图。
  `ClientboundEntityEvent`（id 35）驱动受击红闪（event 2，10 tick）与倒地死亡动画（event 3，20 tick），由 `Entities::tick` 每 tick 递减。
  实体移动/转向包写入目标值，客户端每帧按时间常数指数插值（`Entities::smooth`，大幅传送直接吸附），并用位移/步数估算速度驱动行走动画。
  `ClientboundSetEntityData`（id 102）解析实体共享标志位（index 0）：隐身（0x10）不渲染、着火（0x01）偏橙色、受击（`EntityEvent` 2）红闪；其余数据项在标志位之后忽略，其中 index 8 / serializer 7 解析为掉落物 ItemStack（`Entity::item`）。
- 计分板与玩家列表：解析 26.4 `PlayerInfoUpdate` / `PlayerInfoRemove` / `TabList` / `SetObjective` / `SetDisplayObjective` / `SetScore` / `ResetScore`（`scoreboard.rs`、`tablist.rs`；`PlayerInfoUpdate` 的 action 集合是固定位集，不是 VarInt），状态 JSON 输出 `sidebar` / `tabHeader` / `tabFooter` / `tabPlayers`，iOS HUD 在右侧绘制计分板侧栏、`表` 按钮展开玩家列表（`examples/scoreboard_test` 在本机离线服验证）。

## 构建与测试

```sh
cargo test --workspace
cargo run -p xycl-cli -- versions
cargo run -p xycl-cli -- install --version 26.4 --game-dir ./game
```

## iOS

在 macOS 上执行 `bash ios/build.sh`，CI 使用 GitHub Actions macOS runner 产出未签名 IPA（`dist-ios/XYCL-iOS-unsigned.ipa`）。
