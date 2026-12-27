//! 原生 26.4 客户端运行时：连接服务器、维护世界、上传网格并在 iOS CAMetalLayer 上渲染。
#![recursion_limit = "256"]
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use xycl_game::{GameClient, PlayerInput};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::models::BlockModels;

pub mod sound;
pub mod skins;
mod craft;
mod enchant;
mod loom;
mod food;
mod potion;
mod fishing;
mod redstone;
mod piston;
mod fluid;
mod maps;
mod doors;
mod nature;
mod crops;
mod saplings;
mod fire;
mod composter;
mod campfire;
mod cauldron;
mod jukebox;
mod lectern;
mod note;
mod plates;
mod daylight;
mod tripwire;
mod bookshelf;
mod signs;
mod pot;

static RUNNING: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Status {
    error: Option<String>,
    connected: bool,
    chunks: u64,
    meshed: u64,
    frames: u64,
    blocks: u64,
    uses: u64,
    destroyed: u64,
    health: f32,
    food: i32,
    held_slot: i32,
    exp_level: i32,
    exp_progress: f32,
    chat: Vec<String>,
    title: String,
    subtitle: String,
    action_bar: String,
    /// Active boss bars: (name, progress 0..1, color 0..6).
    boss_bars: Vec<(String, f32, i32)>,
    dead: bool,
    death_message: String,
    raining: bool,
    rain_level: f32,
    thunder_level: f32,
    /// Local remaining air ticks (300 = full) and whether the player is burning.
    air_supply: f32,
    burning: bool,
    /// Whether a raised shield is currently blocking (single-player).
    blocking: bool,
    /// Local absorption shield points from the absorption effect.
    absorption: f32,
    /// Use-key charge progress 0..1 while drawing a bow or charging a crossbow.
    use_charge: f32,
    /// Hotbar slots 0..8: (slot, item id, display name, count) for non-empty slots.
    hotbar: Vec<(i32, String, String, i32)>,
    /// Currently open screen (server container, or the player inventory with container id 0).
    screen: Option<ContainerScreen>,
    /// Item held on the cursor: (item id, display name, count).
    cursor: Option<(String, String, i32)>,
    /// Sound playbacks queued for the host audio player (drained by status polls).
    sounds: Vec<sound::Playback>,
    tab_header: String,
    tab_footer: String,
    /// Listed tab-list players: (display name or name, latency ms, team color id or -1).
    tab_players: Vec<(String, i32, i32)>,
    /// Sidebar objective: (display title, rows of (owner, score) high to low).
    sidebar: Option<(String, Vec<(String, i32)>)>,
    /// Local player mob effects: (name, amplifier, duration ticks).
    effects: Vec<(String, i32, i32)>,
    /// Item cooldown groups: (group id, remaining ticks).
    cooldowns: Vec<(String, i32)>,
    /// Sign editor requested by the server: (position, front side).
    sign_editor: Option<([i32; 3], bool)>,
    /// Existing text of the sign side being edited locally (empty while online).
    sign_lines: [String; 4],
    /// Interaction hand of an opened book editor.
    open_book: Option<i32>,
    difficulty: i32,
    difficulty_locked: bool,
    in_combat: bool,
    simulation_distance: i32,
    title_times: [i32; 3],
    camera_entity: Option<i32>,
    server_motd: String,
    spawn_position: Option<([i32; 3], f32, f32)>,
    /// Recipe book open/filter state for crafting, furnace, blast furnace and smoker.
    recipe_book: [(bool, bool); 4],
    /// Number of unlocked recipe entries and a revision counter for on-demand recipe list fetches.
    recipe_count: usize,
    recipe_revision: u64,
    /// Revision of the filtered recipe list cache (changes when the player's inventory
    /// or the "only craftable" filter changes the on-demand recipe list).
    recipe_list_revision: u64,
    /// Villager trade list summary: available, container id, offer count, revision.
    trades_available: bool,
    trade_container: i32,
    trade_count: usize,
    trade_revision: u64,
    /// Advancement summary: visible entry count, completed count, revision, toast flag and selected tab.
    advancement_count: usize,
    advancement_completed: usize,
    advancement_revision: u64,
    advancement_toasts: bool,
    advancement_tab: Option<String>,
    /// Held map id (-1 when not holding a tracked filled map) and map data revision.
    held_map: i32,
    map_revision: u64,
    /// Whether a server dialog is on screen and a revision counter for on-demand dialog fetches.
    dialog_visible: bool,
    dialog_revision: u64,
    /// Latest command suggestion response: revision counter plus replaced range and entry count.
    command_suggestions_revision: u64,
    command_suggestion_id: i32,
    command_suggestion_start: i32,
    command_suggestion_length: i32,
    command_suggestion_count: usize,
}

#[derive(Clone, PartialEq, Default)]
struct ContainerScreen {
    id: i32,
    title: String,
    /// Total number of menu slots (including empty ones).
    count: usize,
    /// Menu slot index, item id, display name, count for non-empty slots.
    slots: Vec<(i32, String, String, i32)>,
    /// Menu type id from ClientboundOpenScreen (-1 for the local inventory).
    menu: i32,
    /// Container property values (ClientboundContainerSetData), sorted by property id.
    properties: Vec<(i16, i16)>,
    /// True for the single-player inventory screen (which also hosts the 2x2 crafting grid).
    local: bool,
    /// Width of the local crafting grid (3 while a crafting table is open, 2 for the inventory, 0 for server screens).
    craft_width: i32,
    /// Storage column count of a mount screen (0 for all other screens).
    columns: i32,
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    error: None,
    connected: false,
    chunks: 0,
    meshed: 0,
    frames: 0,
    blocks: 0,
    uses: 0,
    destroyed: 0,
    health: 20.0,
    food: 20,
    held_slot: 0,
    exp_level: 0,
    exp_progress: 0.0,
    chat: Vec::new(),
    title: String::new(),
    subtitle: String::new(),
    action_bar: String::new(),
    boss_bars: Vec::new(),
    dead: false,
    death_message: String::new(),
    raining: false,
    rain_level: 0.0,
    thunder_level: 0.0,
    air_supply: 300.0,
    burning: false,
    blocking: false,
    absorption: 0.0,
    use_charge: 0.0,
    hotbar: Vec::new(),
    screen: None,
    cursor: None,
    sounds: Vec::new(),
    tab_header: String::new(),
    tab_footer: String::new(),
    tab_players: Vec::new(),
    sidebar: None,
    effects: Vec::new(),
    cooldowns: Vec::new(),
    sign_editor: None,
    sign_lines: [String::new(), String::new(), String::new(), String::new()],
    open_book: None,
    difficulty: 2,
    difficulty_locked: false,
    in_combat: false,
    simulation_distance: 10,
    title_times: [20, 60, 20],
    camera_entity: None,
    server_motd: String::new(),
    spawn_position: None,
    recipe_book: [(false, false); 4],
    recipe_count: 0,
    recipe_revision: 0,
    recipe_list_revision: 0,
    trades_available: false,
    trade_container: -1,
    trade_count: 0,
    trade_revision: 0,
    advancement_count: 0,
    advancement_completed: 0,
    advancement_revision: 0,
            advancement_toasts: false,
    advancement_tab: None,
    held_map: -1,
    map_revision: 0,
    dialog_visible: false,
    dialog_revision: 0,
    command_suggestions_revision: 0,
    command_suggestion_id: 0,
    command_suggestion_start: 0,
    command_suggestion_length: 0,
    command_suggestion_count: 0,
});

/// 待应用的视角输入增量（像素）。
static INPUT: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));

/// 虚拟摇杆/按钮输入：forward/strafe 取 -1..1；flags 位 0 跳、1 潜行、2 冲刺。
static MOVE_INPUT: Mutex<(f32, f32, u32)> = Mutex::new((0.0, 0.0, 0));

/// 交互输入：(按住挖掘, 待处理的一次使用/放置, 使用键按下, 使用键松开)。
static ACTION_INPUT: Mutex<(bool, bool, bool, bool)> = Mutex::new((false, false, false, false));

/// 丢弃输入：0 无、1 丢一个、2 丢整组。
static DROP_REQUEST: AtomicU8 = AtomicU8::new(0);

/// 单机存档：玩家位置/视角 + 相对确定性地形生成器的方块修改列表。
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct LocalSave {
    /// x, y, z, yaw, pitch
    #[serde(default)]
    player: [f64; 5],
    /// x, y, z, block state id
    #[serde(default)]
    blocks: Vec<[i64; 4]>,
    /// 背包物品（槽位、物品名、方块状态、数量）
    #[serde(default)]
    inventory: Vec<LocalSaveStack>,
    /// 单机世界中箱子的内容（按方块坐标存储）
    #[serde(default)]
    chests: Vec<LocalChestSave>,
    /// 单机饥饿值（0..=20）；旧存档缺省为满饥饿值。
    #[serde(default = "default_local_food")]
    food: i32,
    /// 单机生命值（1..=20）；旧存档缺省为满生命值。
    #[serde(default = "default_local_health")]
    health: f32,
    /// 单机世界时间（0..24000 游戏刻）；旧存档缺省为 6000（正午前）。
    #[serde(default = "default_local_day_time")]
    day_time: f64,
    /// 单机游戏模式：true = 创造，false = 生存；旧存档缺省为生存。
    #[serde(default)]
    creative: bool,
    /// 单机掉落物实体（物品名、方块状态、数量、位置、速度、年龄与拾取延迟）。
    #[serde(default)]
    drops: Vec<LocalDropSave>,
    /// 单机天气：kind（0 晴 / 1 雨 / 2 雷雨）、雨量/雷量（0..=1）、剩余刻数与随机种子。
    #[serde(default)]
    weather: LocalWeatherSave,
    /// 单机重生点（/spawnpoint 设置）；旧存档缺省使用世界出生点。
    #[serde(default)]
    spawn: Option<[f64; 3]>,
    /// 单机总经验点（原版公式换算等级与进度）；旧存档缺省为 0。
    #[serde(default)]
    xp: i64,
    /// 单机生物实体（类型、位置、朝向与是否由 /summon 召唤）；旧存档缺省为空。
    #[serde(default)]
    mobs: Vec<LocalMobSave>,
    /// 单机附魔种子（决定附魔台三个栏位的等级花费与附魔结果）；旧存档缺省为 0（装载时取默认种子）。
    #[serde(default)]
    enchant_seed: i64,
    /// 单机玩家当前药水效果（id、等级、剩余刻数）；旧存档缺省为空。
    #[serde(default)]
    effects: Vec<(String, i32, i32)>,
    /// 单机吸收护盾值（伤害先扣护盾）；旧存档缺省为 0。
    #[serde(default)]
    absorption: f32,
    /// 单机已点燃的 TNT（位置、速度与剩余引信刻数）；旧存档缺省为空。
    #[serde(default)]
    tnts: Vec<LocalTntSave>,
    /// 单机游戏规则（26.4 snake_case 规则 id）；旧存档缺省为原版默认值。
    #[serde(default)]
    gamerules: LocalGamerules,
    /// 单机地图（制图台与手持地图）；旧存档缺省为空。
    #[serde(default)]
    maps: Vec<maps::LocalMap>,
    /// 单机营火（四槽食物、烹饪进度与总时长）；旧存档缺省为空。
    #[serde(default)]
    campfires: Vec<LocalCampfireSave>,
    /// 单机末影箱（27 槽，玩家专属，不随方块位置变化）；旧存档缺省为空。
    #[serde(default)]
    ender_chest: Vec<LocalSaveStack>,
    /// 单机唱片机（唱片、播放进度与播放列表游标）。
    #[serde(default)]
    jukeboxes: Vec<LocalJukeboxSave>,
    /// 单机讲台（书、页码与页数）；旧存档缺省为空。
    #[serde(default)]
    lecterns: Vec<LocalLecternSave>,
    /// 单机音符盒（乐器、音高与红石供电锁存）；旧存档缺省为空。
    #[serde(default)]
    notes: Vec<LocalNoteSave>,
    /// 单机雕纹书架（六个书槽与最近交互槽位）；旧存档缺省为空。
    #[serde(default)]
    shelves: Vec<LocalShelfSave>,
    /// 单机告示牌（正面/背面文本、染色、发光与打蜡）；旧存档缺省为空。
    #[serde(default)]
    signs: Vec<signs::LocalSignSave>,
}

/// 单机游戏规则（26.4 的 snake_case 规则 id）；旧存档缺省为原版默认值。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
struct LocalGamerules {
    #[serde(default)]
    keep_inventory: bool,
    #[serde(default = "default_local_true")]
    advance_time: bool,
    #[serde(default = "default_local_true")]
    advance_weather: bool,
    #[serde(default = "default_local_true")]
    spawn_mobs: bool,
    #[serde(default = "default_local_true")]
    spawn_monsters: bool,
    #[serde(default = "default_local_true")]
    natural_health_regeneration: bool,
    #[serde(default = "default_local_true")]
    block_drops: bool,
    #[serde(default = "default_local_true")]
    mob_drops: bool,
}

impl Default for LocalGamerules {
    fn default() -> Self {
        Self {
            keep_inventory: false,
            advance_time: true,
            advance_weather: true,
            spawn_mobs: true,
            spawn_monsters: true,
            natural_health_regeneration: true,
            block_drops: true,
            mob_drops: true,
        }
    }
}

impl LocalGamerules {
    /// 按 26.4 规则 id（不含 minecraft: 前缀）读取布尔规则。
    fn get(&self, name: &str) -> Option<bool> {
        match name {
            "keep_inventory" => Some(self.keep_inventory),
            "advance_time" => Some(self.advance_time),
            "advance_weather" => Some(self.advance_weather),
            "spawn_mobs" => Some(self.spawn_mobs),
            "spawn_monsters" => Some(self.spawn_monsters),
            "natural_health_regeneration" => Some(self.natural_health_regeneration),
            "block_drops" => Some(self.block_drops),
            "mob_drops" => Some(self.mob_drops),
            _ => None,
        }
    }

    fn set(&mut self, name: &str, value: bool) -> bool {
        match name {
            "keep_inventory" => self.keep_inventory = value,
            "advance_time" => self.advance_time = value,
            "advance_weather" => self.advance_weather = value,
            "spawn_mobs" => self.spawn_mobs = value,
            "spawn_monsters" => self.spawn_monsters = value,
            "natural_health_regeneration" => self.natural_health_regeneration = value,
            "block_drops" => self.block_drops = value,
            "mob_drops" => self.mob_drops = value,
            _ => return false,
        }
        true
    }
}

/// 支持的本地游戏规则（按字典序，供补全与测试使用）。
const LOCAL_GAMERULES: [&str; 8] = [
    "advance_time",
    "advance_weather",
    "block_drops",
    "keep_inventory",
    "mob_drops",
    "natural_health_regeneration",
    "spawn_mobs",
    "spawn_monsters",
];

fn default_local_true() -> bool {
    true
}

fn default_local_food() -> i32 {
    20
}

fn default_local_health() -> f32 {
    20.0
}

fn default_local_day_time() -> f64 {
    6000.0
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalSaveStack {
    slot: i64,
    item: String,
    state: i64,
    count: i64,
    #[serde(default)]
    damage: i64,
    #[serde(default)]
    components: LocalComponents,
}

/// 单机已点燃 TNT 实体的存档表示。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalTntSave {
    pos: [f64; 3],
    velocity: [f64; 3],
    fuse: f64,
}

/// 单机生物实体的存档表示；`summoned` 标记 /summon 召唤的敌对生物（白天不被清场）。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalMobSave {
    kind: i32,
    pos: [f64; 3],
    yaw: f32,
    #[serde(default)]
    summoned: bool,
    #[serde(default)]
    health: f32,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
struct LocalChestSave {
    x: i64,
    y: i64,
    z: i64,
    slots: Vec<LocalSaveStack>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalCampfireSave {
    x: i64,
    y: i64,
    z: i64,
    #[serde(default)]
    slots: Vec<LocalSaveStack>,
    #[serde(default)]
    progress: Vec<i32>,
    #[serde(default)]
    total: Vec<i32>,
}

/// 单机营火：四个食物槽、烹饪进度与总时长（26.4 CampfireBlockEntity）。
#[derive(Clone)]
struct LocalCampfire {
    slots: Vec<Option<LocalStack>>,
    progress: [i32; campfire::SLOTS],
    total: [i32; campfire::SLOTS],
}

impl LocalCampfire {
    fn new() -> Self {
        Self { slots: vec![None; campfire::SLOTS], progress: [0; campfire::SLOTS], total: [0; campfire::SLOTS] }
    }

    fn from_save(save: &LocalCampfireSave) -> Self {
        let mut campfire = Self::new();
        for s in &save.slots {
            if (0..campfire::SLOTS as i64).contains(&s.slot) {
                campfire.slots[s.slot as usize] = Some(LocalStack { item: s.item.clone(), state: s.state as u32, count: s.count as i32, damage: s.damage.clamp(0, i32::MAX as i64) as i32, components: s.components.clone() });
            }
        }
        for slot in 0..campfire::SLOTS {
            campfire.progress[slot] = save.progress.get(slot).copied().unwrap_or(0).max(0);
            campfire.total[slot] = save.total.get(slot).copied().unwrap_or(0).max(0);
        }
        campfire
    }

    fn to_save(&self, pos: [i32; 3]) -> Option<LocalCampfireSave> {
        let slots: Vec<LocalSaveStack> = self.slots.iter().enumerate().filter_map(|(i, s)| {
            s.as_ref().map(|st| LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() })
        }).collect();
        if slots.is_empty() { return None; }
        Some(LocalCampfireSave { x: pos[0] as i64, y: pos[1] as i64, z: pos[2] as i64, slots, progress: self.progress.to_vec(), total: self.total.to_vec() })
    }
}

/// 单机讲台存档（位置、书、页码与页数）。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalLecternSave {
    x: i64,
    y: i64,
    z: i64,
    #[serde(default)]
    book: Option<LocalSaveStack>,
    #[serde(default)]
    page: i32,
    #[serde(default)]
    page_count: i32,
}

/// 单机讲台（26.4 客户端方块状态只有 facing；书/页码/页数保存在旁路状态中）。
#[derive(Clone, Debug, Default)]
struct LocalLectern {
    book: Option<LocalStack>,
    page: i32,
    page_count: i32,
}

impl LocalLectern {
    fn has_book(&self) -> bool { self.book.is_some() }

    fn set_book(&mut self, book: Option<LocalStack>) {
        match book {
            Some(book) => {
                self.page_count = lectern::page_count(&book);
                self.page = 0;
                self.book = Some(book);
            }
            None => {
                self.book = None;
                self.page = 0;
                self.page_count = 0;
            }
        }
    }

    fn has_book_pages(&self) -> bool { self.page_count > 0 }

    fn set_page(&mut self, page: i32) {
        self.page = lectern::clamp_page(page, self.page_count);
    }

    fn signal(&self) -> i32 { lectern::redstone_signal(self.page, self.page_count, self.book.is_some()) }

    fn from_save(save: &LocalLecternSave) -> Self {
        let mut entry = Self::default();
        if let Some(saved) = &save.book {
            let book = LocalStack {
                item: saved.item.clone(),
                state: saved.state as u32,
                count: saved.count as i32,
                damage: saved.damage as i32,
                components: saved.components.clone(),
            };
            let pages = if save.page_count > 0 { save.page_count } else { lectern::page_count(&book) };
            entry.book = Some(book);
            entry.page_count = pages;
            entry.page = lectern::clamp_page(save.page, pages);
        }
        entry
    }

    fn to_save(&self, pos: [i32; 3]) -> Option<LocalLecternSave> {
        let book = self.book.as_ref()?;
        Some(LocalLecternSave {
            x: pos[0] as i64,
            y: pos[1] as i64,
            z: pos[2] as i64,
            book: Some(LocalSaveStack {
                slot: 0,
                item: book.item.clone(),
                state: book.state as i64,
                count: book.count as i64,
                damage: book.damage as i64,
                components: book.components.clone(),
            }),
            page: self.page,
            page_count: self.page_count,
        })
    }
}

/// 单机音符盒存档（位置、乐器、音高与红石供电锁存）。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalNoteSave {
    x: i64,
    y: i64,
    z: i64,
    #[serde(default)]
    instrument: String,
    #[serde(default)]
    note: i32,
    #[serde(default)]
    powered: bool,
}

fn local_note_from_save(save: &LocalNoteSave) -> note::NoteBlock {
    let mut entry = note::NoteBlock::new(&save.instrument);
    entry.note = save.note.clamp(0, note::NOTE_COUNT as i32 - 1) as u8;
    entry.powered = save.powered;
    entry
}

fn local_note_to_save(pos: [i32; 3], entry: &note::NoteBlock) -> LocalNoteSave {
    LocalNoteSave {
        x: pos[0] as i64,
        y: pos[1] as i64,
        z: pos[2] as i64,
        instrument: entry.instrument.clone(),
        note: entry.note as i32,
        powered: entry.powered,
    }
}

/// 单机雕纹书架存档（位置、六个书槽与最近交互槽位 last_interacted_slot）。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalShelfSave {
    x: i64,
    y: i64,
    z: i64,
    #[serde(default)]
    slots: Vec<LocalSaveStack>,
    #[serde(default = "default_local_shelf_last")]
    last_interacted: i32,
}

fn default_local_shelf_last() -> i32 { -1 }

fn local_shelf_from_save(save: &LocalShelfSave) -> bookshelf::Shelf {
    bookshelf::Shelf {
        slots: bookshelf::Shelf::slots_from_save(&save.slots),
        last_interacted: save.last_interacted.clamp(-1, 5),
    }
}

fn local_shelf_to_save(pos: [i32; 3], shelf: &bookshelf::Shelf) -> LocalShelfSave {
    let slots = (0..6usize).filter_map(|i| {
        let stack = shelf.slots.get(i)?.as_ref()?;
        if stack.count <= 0 || stack.item.is_empty() { return None; }
        Some(LocalSaveStack {
            slot: i as i64,
            item: stack.item.clone(),
            state: stack.state as i64,
            count: 1,
            damage: stack.damage as i64,
            components: stack.components.clone(),
        })
    }).collect();
    LocalShelfSave {
        x: pos[0] as i64,
        y: pos[1] as i64,
        z: pos[2] as i64,
        slots,
        last_interacted: shelf.last_interacted,
    }
}

fn local_sign_from_save(save: &signs::LocalSignSave) -> signs::LocalSign {
    signs::LocalSign {
        front: save.front.clone(),
        back: save.back.clone(),
        waxed: save.waxed,
    }
}

fn local_sign_to_save(pos: [i32; 3], sign: &signs::LocalSign) -> signs::LocalSignSave {
    signs::LocalSignSave {
        x: pos[0] as i64,
        y: pos[1] as i64,
        z: pos[2] as i64,
        front: sign.front.clone(),
        back: sign.back.clone(),
        waxed: sign.waxed,
    }
}

/// 单机唱片机存档（位置、唱片、播放进度与播放列表游标）。
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
struct LocalJukeboxSave {
    x: i64,
    y: i64,
    z: i64,
    #[serde(default)]
    stack: Option<LocalSaveStack>,
    #[serde(default)]
    song: Option<String>,
    #[serde(default)]
    ticks: i64,
    #[serde(default)]
    playlist_pos: i32,
}

fn local_jukebox_from_save(save: &LocalJukeboxSave) -> jukebox::Jukebox {
    let stack = save.stack.as_ref().map(|st| LocalStack {
        item: st.item.clone(),
        state: st.state as u32,
        count: st.count as i32,
        damage: st.damage as i32,
        components: st.components.clone(),
    });
    jukebox::Jukebox::from_parts(stack, save.song.clone(), save.ticks, save.playlist_pos)
}

fn local_jukebox_to_save(pos: [i32; 3], jukebox: &jukebox::Jukebox) -> LocalJukeboxSave {
    let stack = jukebox.stack.as_ref().map(|st| LocalSaveStack {
        slot: 0,
        item: st.item.clone(),
        state: st.state as i64,
        count: st.count as i64,
        damage: st.damage as i64,
        components: st.components.clone(),
    });
    LocalJukeboxSave { x: pos[0] as i64, y: pos[1] as i64, z: pos[2] as i64, stack, song: jukebox.song.clone(), ticks: jukebox.ticks, playlist_pos: jukebox.playlist_pos }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
struct LocalDropSave {
    item: String,
    state: i64,
    count: i64,
    #[serde(default)]
    damage: i64,
    #[serde(default)]
    components: LocalComponents,
    pos: [f64; 3],
    velocity: [f64; 3],
    age: f64,
    pickup_delay: f64,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
struct LocalWeatherSave {
    #[serde(default)]
    kind: u8,
    #[serde(default)]
    rain: f32,
    #[serde(default)]
    thunder: f32,
    #[serde(default = "default_local_weather_ticks")]
    ticks: f64,
    #[serde(default = "default_local_weather_seed")]
    seed: u64,
}

impl Default for LocalWeatherSave {
    fn default() -> Self {
        Self { kind: 0, rain: 0.0, thunder: 0.0, ticks: default_local_weather_ticks(), seed: default_local_weather_seed() }
    }
}

fn default_local_weather_ticks() -> f64 {
    24000.0
}

fn default_local_weather_seed() -> u64 {
    0x9E37_79B9_7F4A_7C15
}

/// 简单 xorshift64 随机数，仅用于单机天气时长/种类。
fn local_weather_random(seed: &mut u64) -> u64 {
    let mut x = if *seed == 0 { default_local_weather_seed() } else { *seed };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *seed = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// 选择下一段天气：18% 雷雨、44% 下雨、38% 晴朗，时长按原版范围取值。
fn local_weather_roll(weather: &mut LocalWeatherSave) {
    let mut seed = weather.seed;
    let pick = local_weather_random(&mut seed);
    let duration = local_weather_random(&mut seed);
    weather.seed = seed;
    let roll = (pick % 100) as u8;
    weather.kind = if roll < 18 { 2 } else if roll < 62 { 1 } else { 0 };
    weather.ticks = match weather.kind {
        2 => 3600.0 + (duration % 8400) as f64,
        1 => 12000.0 + (duration % 12000) as f64,
        _ => 12000.0 + (duration % 48000) as f64,
    };
}

/// 推进单机天气：倒计时结束后掷下一段天气，雨量/雷量以每刻 0.01 向目标过渡。
fn local_weather_step(weather: &mut LocalWeatherSave, ticks: f64) {
    if !weather.rain.is_finite() { weather.rain = 0.0; }
    if !weather.thunder.is_finite() { weather.thunder = 0.0; }
    weather.rain = weather.rain.clamp(0.0, 1.0);
    weather.thunder = weather.thunder.clamp(0.0, 1.0);
    if !weather.ticks.is_finite() || weather.ticks < 0.0 { weather.ticks = 0.0; }
    if weather.kind > 2 { weather.kind = 0; }
    if weather.ticks <= 0.0 { local_weather_roll(weather); }
    let mut remaining = if ticks.is_finite() { ticks.max(0.0) } else { 0.0 };
    while remaining > 0.0 {
        if weather.ticks <= 0.0 { local_weather_roll(weather); }
        let step = remaining.min(weather.ticks.max(1e-6));
        weather.ticks = (weather.ticks - step).max(0.0);
        remaining -= step;
        let target_rain = if weather.kind >= 1 { 1.0 } else { 0.0 };
        let target_thunder = if weather.kind == 2 { 1.0 } else { 0.0 };
        let delta = 0.01 * step as f32;
        weather.rain += (target_rain - weather.rain).clamp(-delta, delta);
        weather.thunder += (target_thunder - weather.thunder).clamp(-delta, delta);
    }
    weather.rain = weather.rain.clamp(0.0, 1.0);
    weather.thunder = weather.thunder.clamp(0.0, 1.0);
}

/// 单机阳光探测器当前应输出的信号强度；该位置不是阳光探测器时返回 None。
fn local_daylight_value(
    world: &xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    pos: [i32; 3],
    day_time: f64,
    weather: &LocalWeatherSave,
) -> Option<u8> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if table.block_name(state) != Some("minecraft:daylight_detector") { return None; }
    let inverted = xycl_render::blockstate::parse_props(table.variant_key(state)).get("inverted").copied() == Some("true");
    let sky = world.light_at(pos[0], pos[1], pos[2]).0;
    Some(daylight::power(day_time, sky, weather.rain, weather.thunder, inverted))
}

/// 按当前时间/光照/天气重算单个阳光探测器的旁路信号强度，返回信号是否改变。
fn local_refresh_daylight(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    pos: [i32; 3],
    day_time: f64,
    weather: &LocalWeatherSave,
) -> bool {
    let Some(power) = local_daylight_value(world, table, pos, day_time, weather) else { return false; };
    let old = world.daylight_power.get(&pos).copied().unwrap_or(0);
    if power == 0 {
        world.daylight_power.remove(&pos);
    } else {
        world.daylight_power.insert(pos, power);
    }
    old != power
}
/// 26.4 时间线 `gameplay/monsters_burn`（布尔轨道、步进插值、or 修饰）在 24000 刻周期内的窗口：
/// 白天 23460..24000 与 0..12542，夜晚 12542..23460 不燃烧。
fn local_sun_burn_window(day_time: f64) -> bool {
    let tick = if day_time.is_finite() { day_time.floor() as i64 } else { 0 }.rem_euclid(24_000);
    tick < 12_542 || tick >= 23_460
}

/// `LevelReader.getLightLevelDependentMagicValue` 的曲线部分（主世界环境光为 0）。
fn local_brightness_magic(raw: i32) -> f32 {
    let v = raw.clamp(0, 15) as f32 / 15.0;
    v / (4.0 - 3.0 * v)
}

/// `Mob.isSunBurnTick` 的随机门槛：`random.nextFloat() * 30.0 < (br - 0.4) * 2.0`（且 br > 0.5）。
fn local_sun_burn_roll(br: f32, roll: f32) -> bool {
    br > 0.5 && roll * 30.0 < (br - 0.4) * 2.0
}

/// `Entity.igniteForSeconds(8.0)`：只延长、不缩短剩余火焰刻。
fn local_ignite_mob_fire(remaining: &mut i32, ticks: i32) {
    if *remaining < ticks { *remaining = ticks; }
}

/// 26.4 `Entity.tick` 火焰：每 20 刻且不在岩浆中时造成 1 点火焰伤害，剩余刻每刻减 1。
fn local_mob_fire_tick(remaining: &mut i32, in_lava: bool) -> bool {
    if *remaining <= 0 { return false; }
    let damage = *remaining % 20 == 0 && !in_lava;
    *remaining -= 1;
    damage
}

/// 26.4 `Mob.isSunBurnTick` 的单机近似：白天窗口 + 眼睛位置亮度 + 不浸水/淋雨/细雪 + 能见天空。
fn local_mob_is_sun_burning(
    world: &xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    pos: [f64; 3],
    day_time: f64,
    weather: &LocalWeatherSave,
    roll: f32,
) -> bool {
    if !local_sun_burn_window(day_time) { return false; }
    let x = pos[0].floor() as i32;
    let z = pos[2].floor() as i32;
    let feet_y = pos[1].floor() as i32;
    let eye_y = (pos[1] + 1.0).floor() as i32;
    let (eye_sky, eye_block) = world.light_at(x, eye_y, z);
    let level = daylight::sky_light_level(day_time, weather.rain, weather.thunder);
    let sky_darken = (15.0 - level) as i32;
    let raw = (eye_sky as i32 - sky_darken).max(eye_block as i32).max(0);
    let br = local_brightness_magic(raw);
    if !local_sun_burn_roll(br, roll) { return false; }
    let wet = |y: i32| matches!(table.block_name(world.block_state(x, y, z)), Some("minecraft:water") | Some("minecraft:powder_snow"));
    if wet(feet_y) || wet(eye_y) { return false; }
    // canSeeSky(眼睛所在方块)：本地以该处天空光满级近似。
    if eye_sky < 15 { return false; }
    if weather.rain > 0.2 && world.light_at(x, feet_y, z).0 >= 15 { return false; }
    true
}

fn local_save_path(game_dir: &str) -> std::path::PathBuf {
    std::path::Path::new(game_dir).join("saves").join("xycl_local.json")
}

fn apply_save_edits(world: &mut xycl_game::world::World, edits: &[[i64; 4]]) {
    for e in edits {
        let _ = world.set_block_state(e[0] as i32, e[1] as i32, e[2] as i32, e[3] as u32);
    }
}

/// Register already-placed tripwire wires/hooks from saved edits so the
/// neighbour-driven tripwire tracking sees them without pulsing on load.
fn register_saved_tripwire(world: &mut xycl_game::world::World, table: &xycl_render::blockstate::BlockStateTable, edits: &[[i64; 4]]) {
    for edit in edits {
        let state = edit[3] as u32;
        let pos = [edit[0] as i32, edit[1] as i32, edit[2] as i32];
        if world.block_state(pos[0], pos[1], pos[2]) != state { continue; }
        if let Some(name) = table.block_name(state) {
            if tripwire::is_wire_name(name) {
                world.tripwire_hooks.remove(&pos);
                world.tripwire_wires.insert(pos);
                world.tripwire_powered.remove(&pos);
                world.tripwire_disarmed.remove(&pos);
                world.tripwire_rechecks.remove(&pos);
            } else if tripwire::is_hook_name(name) {
                world.tripwire_hooks.insert(pos, state);
            }
        }
    }
}

fn record_edit(edits: &mut Vec<[i64; 4]>, x: i32, y: i32, z: i32, state: u32) {
    let key = [x as i64, y as i64, z as i64];
    if let Some(e) = edits.iter_mut().find(|e| e[0] == key[0] && e[1] == key[1] && e[2] == key[2]) {
        e[3] = state as i64;
    } else {
        edits.push([key[0], key[1], key[2], state as i64]);
    }
}

type LocalComponents = xycl_game::drops::LocalItemComponents;

/// 织布机取走结果后消耗 1 面旗帜和 1 个染料（图案物品不消耗）。
fn local_loom_consume_inputs(screen: &mut [Option<LocalStack>]) {
    for index in 0..=1 {
        if let Some(stack) = screen[index].as_mut() {
            stack.count -= 1;
            if stack.count <= 0 { screen[index] = None; }
        }
    }
}

/// 单机模式物品堆（物品名、放置用方块状态、数量）。
#[derive(Clone, PartialEq, Debug, Default)]
struct LocalStack {
    item: String,
    state: u32,
    count: i32,
    /// 工具耐久消耗（0 = 全新，达到物品最大耐久时损坏消失）；方块状态仍由 state 表示。
    damage: i32,
    /// 单机物品组件（铁砧自定义名称、附魔）。
    components: LocalComponents,
}

/// 单机背包：46 槽（9..=35 主背包、36..=44 快捷栏、45 副手）加光标物品。
struct LocalInventory {
    slots: Vec<Option<LocalStack>>,
    cursor: Option<LocalStack>,
    /// 打开的 3x3 合成台：槽 0 结果、1..=9 输入格（背包仍使用 slots 9..=44）。
    table: Option<Vec<Option<LocalStack>>>,
    /// 打开的熔炉：槽 0 输入、1 燃料、2 结果；另存燃烧/烹饪进度（tick）。
    furnace: Option<Vec<Option<LocalStack>>>,
    furnace_kind: craft::CookingStation,
    furnace_burn: i32,
    furnace_burn_total: i32,
    furnace_cook: i32,
    furnace_cook_total: i32,
    /// 打开的箱子/木桶：27 槽（0..=26）；关闭时由单机循环取走并写回世界中的箱子位置。
    chest: Option<Vec<Option<LocalStack>>>,
    /// 打开的容器菜单编号：2 = 箱子/木桶，6 = 发射器/投掷器（3x3）。
    chest_menu: i32,
    /// 打开的容器界面标题（container.chest / container.dispenser / container.dropper）。
    chest_title: String,
    /// 打开的切石机：槽 0 输入、1 结果；输入物品变化时重建可选配方列表。
    stonecutter: Option<Vec<Option<LocalStack>>>,
    stonecutter_list: Vec<(String, i32)>,
    stonecutter_selected: i32,
    stonecutter_input: Option<String>,
    /// 打开的锻造台：槽 0 模板、1 基底、2 附加材料、3 结果（由配方计算）。
    smithing: Option<Vec<Option<LocalStack>>>,
    /// 打开的单机合成器：槽 0..=8 输入格、槽 9 结果；每格可单独禁用（禁用格物品不参与匹配）。
    crafter: Option<Vec<Option<LocalStack>>>,
    crafter_disabled: [bool; 9],
    /// 打开的 26.4 铁砧：槽 0 左输入、槽 1 右输入、槽 2 结果。
    anvil: Option<Vec<Option<LocalStack>>>,
    /// 铁砧改名输入框（UI 最后一次提交的文本）；空文本恢复默认名。
    anvil_name: String,
    /// 是否通过改名按钮提交过文本（未提交时保留物品原自定义名）。
    anvil_renamed: bool,
    /// 当前铁砧结果是否消耗右输入格。
    /// 取走铁砧结果时从右输入格消耗的物品数量（材料修复可能一次消耗多个）。
    anvil_uses_right: i32,
    /// 打开的 26.4 附魔台：槽 0 物品、槽 1 青金石。
    enchanting: Option<Vec<Option<LocalStack>>>,
    /// 三个附魔栏位的等级花费（0 表示不可选）。
    enchanting_costs: [i32; 3],
    /// 附魔台周围的书架数量（最多 15 参与计算）。
    enchanting_power: i32,
    /// 玩家的附魔种子（原版 XpSeed）。
    enchanting_seed: u64,
    /// 打开的 26.4 砂轮：槽 0/1 输入、槽 2 结果（由前两格计算）。
    grindstone: Option<Vec<Option<LocalStack>>>,
    /// 打开的 26.4 酿造台：槽 0..=2 药水瓶、槽 3 原料、槽 4 燃料。
    brewing: Option<Vec<Option<LocalStack>>>,
    brew_time: i32,
    brew_total: i32,
    brew_fuel: i32,
    brew_fuel_total: i32,
    /// 当前酿造使用的原料物品（变化时重置进度）。
    brew_ingredient: Option<String>,
    /// 打开的 26.4 信标：槽 0 支付物（最多 1 个）。
    beacon: Option<Vec<Option<LocalStack>>>,
    /// 最近一次打开的信标位置（关闭界面后仍每 80 刻应用效果）。
    beacon_pos: Option<[i32; 3]>,
    beacon_levels: i32,
    beacon_primary: Option<i32>,
    beacon_secondary: Option<i32>,
    /// 打开的 26.4 织布机：槽 0 旗帜、槽 1 染料、槽 2 图案物品、槽 3 结果。
    loom: Option<Vec<Option<LocalStack>>>,
    /// 当前可选的旗帜图案 id 列表。
    loom_patterns: Vec<String>,
    /// 当前选中的图案索引（-1 = 无）。
    loom_selected: i32,
    /// 打开的 26.4 制图台：槽 0 地图、槽 1 纸张/空地图/玻璃板、槽 2 结果（由前两格计算）。
    cartography: Option<Vec<Option<LocalStack>>>,
    /// 打开的 26.4 讲台：26.4 LecternMenu 只有槽 0 的书，没有玩家背包槽。
    lectern: Option<LocalLectern>,
    /// 打开的讲台方块位置（关闭时写回 local_lecterns）。
    lectern_pos: Option<[i32; 3]>,
}

impl LocalStack {
    /// 合并/堆叠判定：物品、方块状态、耐久与组件都一致才算同类。
    fn same_kind(a: &LocalStack, b: &LocalStack) -> bool {
        a.item == b.item && a.state == b.state && a.damage == b.damage && a.components == b.components
    }
}

impl LocalInventory {
    fn new(hotbar: &[(String, u32)]) -> Self {
        let mut slots: Vec<Option<LocalStack>> = vec![None; 46];
        for (i, (item, state)) in hotbar.iter().enumerate().take(9) {
            slots[36 + i] = Some(LocalStack { item: item.clone(), state: *state, count: 64, ..Default::default()});
        }
        Self { slots, cursor: None, table: None, furnace: None, furnace_kind: craft::CookingStation::Furnace, furnace_burn: 0, furnace_burn_total: 0, furnace_cook: 0, furnace_cook_total: 0, chest: None, chest_menu: 2, chest_title: "container.chest".to_string(), stonecutter: None, stonecutter_list: Vec::new(), stonecutter_selected: -1, stonecutter_input: None, smithing: None, crafter: None, crafter_disabled: [false; 9], anvil: None, anvil_name: String::new(), anvil_renamed: false, anvil_uses_right: 0, enchanting: None, enchanting_costs: [0; 3], enchanting_power: 0, enchanting_seed: enchant::DEFAULT_SEED, grindstone: None, brewing: None, brew_time: 0, brew_total: 0, brew_fuel: 0, brew_fuel_total: 0, brew_ingredient: None, beacon: None, beacon_pos: None, beacon_levels: 0, beacon_primary: None, beacon_secondary: None, loom: None, loom_patterns: Vec::new(), loom_selected: -1, cartography: None, lectern: None, lectern_pos: None }
    }

    fn is_slot(slot: i32) -> bool { (9..=44).contains(&slot) }

    fn held(&self, hotbar: i32) -> Option<&LocalStack> {
        if !(0..9).contains(&hotbar) { return None; }
        self.slots[36 + hotbar as usize].as_ref()
    }

    fn consume_held(&mut self, hotbar: i32) {
        if !(0..9).contains(&hotbar) { return; }
        let cell = &mut self.slots[36 + hotbar as usize];
        if let Some(s) = cell { s.count -= 1; if s.count <= 0 { *cell = None; } }
    }

    /// mode 0 拿放/交换/合并，mode 1 在快捷栏与主背包之间快速移动。
    fn click(&mut self, slot: i32, mode: i32) {
        if !Self::is_slot(slot) { return; }
        let idx = slot as usize;
        match mode {
            0 => self.click_stack(idx),
            1 => {
                let (lo, hi) = if (9..=35).contains(&slot) { (36usize, 45usize) } else { (9usize, 36usize) };
                let Some(mut stack) = self.slots[idx].take() else { return; };
                for i in lo..hi {
                    if stack.count == 0 { break; }
                    if let Some(s) = &mut self.slots[i] {
                        if LocalStack::same_kind(s, &stack) && s.count < 64 {
                            let moved = (64 - s.count).min(stack.count);
                            s.count += moved;
                            stack.count -= moved;
                        }
                    }
                }
                for i in lo..hi {
                    if stack.count == 0 { break; }
                    if self.slots[i].is_none() {
                        self.slots[i] = Some(LocalStack { item: stack.item.clone(), state: stack.state, count: stack.count, damage: stack.damage, components: stack.components.clone(), ..Default::default() });
                        stack.count = 0;
                    }
                }
                if stack.count > 0 { self.slots[idx] = Some(stack); }
            }
            _ => {}
        }
    }

    /// mode 0：光标与指定槽位的拿放/交换/合并。
    fn click_stack(&mut self, idx: usize) {
        Self::stack_click(&mut self.cursor, &mut self.slots[idx]);
    }

    /// 光标与单个槽位的拿放/交换/合并。
    fn stack_click(cur: &mut Option<LocalStack>, cell: &mut Option<LocalStack>) {
        let held = cur.take();
        match (held, cell.take()) {
            (None, Some(s)) => *cur = Some(s),
            (Some(c), None) => *cell = Some(c),
            (Some(mut c), Some(mut s)) => {
                if LocalStack::same_kind(&c, &s) {
                    let moved = (64 - s.count).min(c.count);
                    s.count += moved;
                    c.count -= moved;
                    *cell = Some(s);
                    if c.count > 0 { *cur = Some(c); }
                } else {
                    *cur = Some(s);
                    *cell = Some(c);
                }
            }
            (None, None) => {}
        }
    }

    /// 2x2 合成输入格（槽 1..=4，行优先）的物品名。
    fn craft_grid(&self) -> Vec<Option<String>> {
        (1..=4).map(|i| self.slots[i].as_ref().map(|s| s.item.clone())).collect()
    }

    /// 按当前输入格重算合成结果（槽 0）。
    fn recompute_craft(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        self.slots[0] = match recipes.match_grid(&self.craft_grid(), 2, 2) {
            Some((item, count)) => Some(LocalStack { state: state_of(&item), item, count, ..Default::default()}),
            None => None,
        };
    }

    fn consume_craft_inputs(&mut self) {
        for i in 1..=4 {
            if let Some(s) = &mut self.slots[i] {
                s.count -= 1;
                if s.count <= 0 { self.slots[i] = None; }
            }
        }
    }

    /// 背包 9..=44 还能否放下指定物品（合并同类堆后的空位容量）。
    fn can_fit(&self, item: &str, state: u32, count: i32, damage: i32) -> bool {
        let probe = LocalStack { item: item.to_string(), state, count, damage, ..Default::default() };
        self.can_fit_stack(&probe)
    }

    fn can_fit_stack(&self, stack: &LocalStack) -> bool {
        let mut room = 0;
        for i in 9..=44 {
            match &self.slots[i] {
                None => room += 64,
                Some(s) if LocalStack::same_kind(s, stack) => room += 64 - s.count,
                _ => {}
            }
        }
        room >= stack.count
    }

    /// 单机背包点击：槽 0 取合成结果（mode 1 连续合成进背包），槽 1..=4 操作输入格，其余沿用 click。
    fn click_craft(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if (1..=4).contains(&slot) {
            let idx = slot as usize;
            match mode {
                0 => self.click_stack(idx),
                1 => {
                    if let Some(stack) = self.slots[idx].take() {
                        if self.can_fit_stack(&stack) {
                            self.add_stack(&stack);
                        } else {
                            self.slots[idx] = Some(stack);
                        }
                    }
                }
                _ => {}
            }
            self.recompute_craft(recipes, state_of);
        } else if slot == 0 {
            match mode {
                0 => {
                    let Some(result) = self.slots[0].clone() else { return; };
                    let take = match &mut self.cursor {
                        None => { self.cursor = Some(result.clone()); true }
                        Some(c) => {
                            if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                c.count += result.count;
                                true
                            } else {
                                false
                            }
                        }
                    };
                    if take { self.consume_craft_inputs(); }
                }
                1 => loop {
                    let Some(result) = self.slots[0].clone() else { break; };
                    if !self.can_fit_stack(&result) { break; }
                    self.add_stack(&result);
                    self.consume_craft_inputs();
                    self.recompute_craft(recipes, state_of);
                },
                _ => {}
            }
            self.recompute_craft(recipes, state_of);
        } else {
            self.click(slot, mode);
        }
    }

    /// 关闭背包时把合成输入格里的物品放回背包（放不下的留在格中）。
    fn return_craft(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        for i in 1..=4 {
            if let Some(stack) = self.slots[i].take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    self.slots[i] = Some(stack);
                }
            }
        }
        self.recompute_craft(recipes, state_of);
    }

    /// 将配方书条目放入当前打开的合成网格（2x2 合成格或已打开的 3x3 工作台）。
    /// 需要网格为空且背包原料充足，否则不修改任何状态。
    fn place_book_recipe(&mut self, book: &[craft::BookRecipe], id: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> bool {
        let Some(recipe) = book.get(id as usize).filter(|r| r.id == id) else { return false; };
        let table_open = self.table.is_some();
        let grid_size = if table_open { 3 } else { 2 };
        // 2x2 合成格只在没有打开其他容器时可用。
        if !table_open && (self.furnace.is_some() || self.chest.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some()) {
            return false;
        }
        let placements: Vec<(usize, &craft::Ingredient)> = match recipe.kind {
            "shaped" => {
                let (w, h) = (recipe.width, recipe.height);
                if w <= 0 || h <= 0 || w as usize > grid_size || h as usize > grid_size { return false; }
                if recipe.cells.len() != (w * h) as usize { return false; }
                let mut out = Vec::new();
                for row in 0..h as usize {
                    for col in 0..w as usize {
                        if let Some(ingredient) = &recipe.cells[row * w as usize + col] {
                            out.push((row * grid_size + col, ingredient));
                        }
                    }
                }
                out
            }
            "shapeless" => {
                if recipe.cells.is_empty() || recipe.cells.len() > grid_size * grid_size { return false; }
                let mut out = Vec::new();
                for (i, cell) in recipe.cells.iter().enumerate() {
                    let Some(ingredient) = cell else { return false; };
                    out.push((i, ingredient));
                }
                out
            }
            _ => return false,
        };
        if table_open {
            let Some(table) = self.table.as_ref() else { return false; };
            if table.len() < 10 || table[1..=9].iter().any(|c| c.is_some()) { return false; }
        } else if (1..=4).any(|i| self.slots.get(i).map_or(true, |c| c.is_some())) {
            return false;
        }
        let mut sources: Vec<(usize, String, u32, i32)> = (9..=44)
            .filter_map(|i| self.slots.get(i).and_then(|c| c.as_ref()).map(|s| (i, s.item.clone(), s.state, s.count)))
            .collect();
        let mut chosen: Vec<(usize, String, u32, usize)> = Vec::new();
        for (target, ingredient) in placements {
            let Some(src) = sources.iter_mut().find(|(_, item, _, count)| *count > 0 && recipes.ingredient_matches(ingredient, item)) else { return false; };
            src.3 -= 1;
            chosen.push((src.0, src.1.clone(), src.2, target));
        }
        for (slot, _, _, _) in &chosen {
            if let Some(cell) = self.slots.get_mut(*slot) {
                if let Some(s) = cell {
                    s.count -= 1;
                    if s.count <= 0 { *cell = None; }
                }
            }
        }
        if table_open {
            if let Some(table) = self.table.as_mut() {
                for (_, item, state, target) in chosen {
                    table[target + 1] = Some(LocalStack { item, state, count: 1, ..Default::default()});
                }
            }
            self.recompute_table(recipes, state_of);
        } else {
            for (_, item, state, target) in chosen {
                self.slots[target + 1] = Some(LocalStack { item, state, count: 1, ..Default::default()});
            }
            self.recompute_craft(recipes, state_of);
        }
        true
    }

    fn table_open(&self) -> bool { self.table.is_some() }

    fn anvil_open(&self) -> bool { self.anvil.is_some() }

    fn enchanting_open(&self) -> bool { self.enchanting.is_some() }

    /// 按物品附魔能力与书架数量重算三个附魔栏位的等级花费；不可附魔物品花费全为 0。
    fn refresh_enchanting(&mut self) {
        let costs = match self.enchanting.as_ref().and_then(|screen| screen.first()).and_then(|slot| slot.as_ref()) {
            Some(stack) if enchant::is_enchantable(&stack.item, &stack.components.enchantments) => {
                match enchant::item_enchantability(&stack.item) {
                    Some(ench) => enchant::roll_offers(self.enchanting_seed, ench, self.enchanting_power),
                    None => [0; 3],
                }
            }
            _ => [0; 3],
        };
        self.enchanting_costs = costs;
    }

    /// 打开附魔台：先关闭其他本地站台并退回其中的物品。
    fn open_enchanting(&mut self, power: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() {
            return;
        }
        self.enchanting = Some(vec![None; 2]);
        self.enchanting_power = power.clamp(0, 15);
        self.enchanting_costs = [0; 3];
        self.refresh_enchanting();
    }

    /// 附魔台点击：0 物品、1 青金石、2..=37 映射背包 9..=44。
    fn click_enchanting(&mut self, slot: i32, mode: i32) {
        if (2..=37).contains(&slot) {
            self.click(slot + 7, mode);
            self.refresh_enchanting();
            return;
        }
        if !(0..=1).contains(&slot) { return; }
        let Some(mut screen) = self.enchanting.take() else { return; };
        let idx = slot as usize;
        match mode {
            0 => Self::stack_click(&mut self.cursor, &mut screen[idx]),
            1 => {
                if let Some(stack) = screen[idx].take() {
                    if self.can_fit_stack(&stack) {
                        self.add_stack(&stack);
                    } else {
                        screen[idx] = Some(stack);
                    }
                }
            }
            _ => {}
        }
        self.enchanting = Some(screen);
        self.refresh_enchanting();
    }

    /// 点击附魔台栏位按钮（0..=2）：检查青金石与等级、生成附魔并扣除青金石/等级/重掷种子。
    fn click_enchanting_button(&mut self, button: i32, xp: &mut i64, creative: bool, state_of: &dyn Fn(&str) -> u32) {
        if !(0..=2).contains(&button) { return; }
        let cost = self.enchanting_costs[button as usize];
        if cost <= 0 { return; }
        let level_cost = button + 1;
        let (level, _) = local_xp_progress(*xp);
        let lapis_ok = match self.enchanting.as_ref().and_then(|screen| screen.get(1)).and_then(|slot| slot.as_ref()) {
            Some(stack) => stack.item == "minecraft:lapis_lazuli" && stack.count >= level_cost,
            None => false,
        };
        if !creative && (!lapis_ok || level < level_cost || level < cost) { return; }
        let Some(left) = self.enchanting.as_ref().and_then(|screen| screen.first()).and_then(|slot| slot.clone()) else { return; };
        if !enchant::is_enchantable(&left.item, &left.components.enchantments) { return; }
        let list = enchant::enchant_list(self.enchanting_seed, &left.item, button as usize, cost);
        if list.is_empty() { return; }
        let is_book = left.item == "minecraft:book";
        let result_item = if is_book { "minecraft:enchanted_book".to_string() } else { left.item.clone() };
        let mut result = left.clone();
        result.item = result_item.clone();
        result.state = state_of(&result_item);
        result.count = 1;
        let mut merged: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
        for (id, lvl) in &left.components.enchantments { merged.insert(id.clone(), *lvl); }
        for (id, lvl) in &list { merged.insert(id.clone(), *lvl); }
        result.components.enchantments = merged.into_iter().collect();
        if !creative {
            let new_level = (level - level_cost).max(0);
            *xp = if level >= level_cost { local_xp_total_for_level(new_level) } else { 0 };
        }
        let new_seed = enchant::next_seed(self.enchanting_seed, button as usize, cost);
        if let Some(screen) = self.enchanting.as_mut() {
            screen[0] = Some(result);
            if !creative {
                if let Some(slot) = screen[1].as_mut() {
                    slot.count -= level_cost;
                    if slot.count <= 0 { screen[1] = None; }
                }
            }
        }
        self.enchanting_seed = new_seed;
        self.refresh_enchanting();
    }

    /// 关闭附魔台：物品与青金石放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_enchanting(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.enchanting.take() else { return; };
        let mut remaining = false;
        for input in screen.iter_mut() {
            if let Some(stack) = input.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *input = Some(stack);
                    remaining = true;
                }
            }
        }
        if !remaining {
            self.enchanting_costs = [0; 3];
            self.enchanting_power = 0;
            self.recompute_craft(recipes, state_of);
        } else {
            self.enchanting = Some(screen);
            self.refresh_enchanting();
        }
    }


    fn grindstone_open(&self) -> bool { self.grindstone.is_some() }

    /// 重新计算砂轮结果：单格去除非法附魔，双格合并同名工具的耐久并只保留诅咒。
    fn refresh_grindstone(&mut self, state_of: &dyn Fn(&str) -> u32) {
        let Some(screen) = self.grindstone.as_mut() else { return; };
        let left = screen[0].clone();
        let right = screen[1].clone();
        screen[2] = local_grindstone_result(left.as_ref(), right.as_ref(), state_of);
    }

    /// 打开砂轮：先关闭其他本地站台并退回其中的物品。
    fn open_grindstone(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() || self.anvil.is_some() || self.enchanting.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() {
            return;
        }
        self.grindstone = Some(vec![None; 3]);
    }

    /// 砂轮点击：0/1 输入格、2 结果、3..=38 映射背包 9..=44。
    fn click_grindstone(&mut self, slot: i32, mode: i32, xp: &mut i64, state_of: &dyn Fn(&str) -> u32) {
        if (3..=38).contains(&slot) {
            self.click(slot + 6, mode);
            self.refresh_grindstone(state_of);
            return;
        }
        if !(0..=2).contains(&slot) { return; }
        let Some(mut screen) = self.grindstone.take() else { return; };
        match slot {
            0 | 1 => {
                let idx = slot as usize;
                match mode {
                    0 => {
                        if screen[idx].is_none() {
                            if let Some(cur) = &self.cursor {
                                if !local_grindstone_input_ok(cur) {
                                    self.grindstone = Some(screen);
                                    return;
                                }
                            }
                        }
                        Self::stack_click(&mut self.cursor, &mut screen[idx]);
                    }
                    1 => {
                        if let Some(stack) = screen[idx].take() {
                            if self.can_fit_stack(&stack) {
                                self.add_stack(&stack);
                            } else {
                                screen[idx] = Some(stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                let gain = local_grindstone_xp(screen[0].as_ref(), screen[1].as_ref(), *xp);
                match mode {
                    0 => {
                        if let Some(result) = screen[2].clone() {
                            let take = match &mut self.cursor {
                                None => { self.cursor = Some(result); true }
                                Some(c) => {
                                    if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                        c.count += result.count;
                                        true
                                    } else { false }
                                }
                            };
                            if take {
                                screen[0] = None;
                                screen[1] = None;
                                *xp = xp.saturating_add(gain).min(1_000_000_000);
                            }
                        }
                    }
                    1 => {
                        if let Some(result) = screen[2].clone() {
                            if self.can_fit_stack(&result) {
                                self.add_stack(&result);
                                screen[0] = None;
                                screen[1] = None;
                                *xp = xp.saturating_add(gain).min(1_000_000_000);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.grindstone = Some(screen);
        self.refresh_grindstone(state_of);
    }

    /// 关闭砂轮：输入格放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_grindstone(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.grindstone.take() else { return; };
        let mut remaining = false;
        for input in screen.iter_mut().take(2) {
            if let Some(stack) = input.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *input = Some(stack);
                    remaining = true;
                }
            }
        }
        screen[2] = None;
        if !remaining {
            self.recompute_craft(recipes, state_of);
        } else {
            self.grindstone = Some(screen);
            self.refresh_grindstone(state_of);
        }
    }

    fn beacon_open(&self) -> bool { self.beacon.is_some() }

    /// 选择信标效果：要求支付格有物品并通过 26.4 validateEffects；支付格消耗 1 个。
    fn select_beacon_effect(&mut self, primary: Option<i32>, secondary: Option<i32>) {
        let Some(screen) = self.beacon.as_ref() else { return; };
        if screen.first().and_then(|s| s.as_ref()).is_none() { return; }
        if !local_beacon_valid(primary, secondary, self.beacon_levels) { return; }
        self.beacon_primary = primary;
        self.beacon_secondary = secondary;
        if let Some(screen) = self.beacon.as_mut() {
            screen[0] = None;
        }
    }

    /// 信标点击：槽 0 支付物（只能放 1 个支付物品），1..=36 映射背包 9..=44。
    fn click_beacon(&mut self, slot: i32, mode: i32) {
        if (1..=36).contains(&slot) {
            let idx = (slot + 8) as usize;
            if mode == 1 {
                let pay_empty = self.beacon.as_ref().and_then(|s| s.first()).map_or(true, |s| s.is_none());
                let stack = self.slots.get(idx).and_then(|s| s.as_ref());
                if pay_empty && stack.map_or(false, |s| local_beacon_payment(&s.item) && s.count >= 1) {
                    let mut moved = self.slots[idx].take().unwrap();
                    moved.count = 1;
                    if let Some(st) = self.slots[idx].as_mut() {
                        st.count -= 1;
                        if st.count <= 0 { self.slots[idx] = None; }
                    }
                    if let Some(screen) = self.beacon.as_mut() {
                        screen[0] = Some(moved);
                    }
                    return;
                }
            }
            self.click(slot + 8, mode);
            return;
        }
        if slot != 0 { return; }
        let Some(mut screen) = self.beacon.take() else { return; };
        match mode {
            0 => {
                if screen[0].is_none() {
                    if let Some(cur) = self.cursor.as_mut() {
                        if local_beacon_payment(&cur.item) && cur.count > 0 {
                            let one = LocalStack { count: 1, ..cur.clone() };
                            cur.count -= 1;
                            if cur.count <= 0 { self.cursor = None; }
                            screen[0] = Some(one);
                        }
                    }
                } else if self.cursor.is_none() {
                    self.cursor = screen[0].take();
                } else if let Some(cur) = self.cursor.as_ref() {
                    if local_beacon_payment(&cur.item) && cur.count == 1 {
                        let previous = screen[0].take();
                        screen[0] = self.cursor.take();
                        self.cursor = previous;
                    }
                }
            }
            1 => {
                if let Some(stack) = screen[0].take() {
                    let left = self.add_stack(&stack);
                    if left > 0 {
                        screen[0] = Some(LocalStack { count: left, ..stack });
                    }
                }
            }
            _ => {}
        }
        self.beacon = Some(screen);
    }

    /// 关闭信标界面：支付物退回背包（26.4 原版是掉在玩家脚下，这里简化为放回背包）。
    fn return_beacon(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.beacon.take() else { return; };
        if let Some(stack) = screen[0].take() {
            let left = self.add_stack(&stack);
            if left > 0 {
                screen[0] = Some(LocalStack { count: left, ..stack });
                self.beacon = Some(screen);
                return;
            }
        }
        self.recompute_craft(recipes, state_of);
    }

    fn loom_open(&self) -> bool { self.loom.is_some() }

    fn refresh_loom(&mut self) {
        let Some(screen) = self.loom.as_mut() else { return; };
        screen[3] = None;
        let banner_ok = screen[0].as_ref().map_or(false, |s| loom::is_banner(&s.item) && s.count > 0);
        let dye_ok = screen[1].as_ref().map_or(false, |s| loom::dye_color(&s.item).is_some() && s.count > 0);
        if !banner_ok || !dye_ok {
            self.loom_patterns.clear();
            self.loom_selected = -1;
            return;
        }
        let pattern_item = screen[2].as_ref().map(|s| s.item.as_str());
        let patterns: Vec<String> = loom::selectable_patterns(pattern_item).iter().map(|p| p.to_string()).collect();
        let old = self.loom_patterns.clone();
        let old_selected = self.loom_selected;
        self.loom_patterns = patterns;
        if self.loom_patterns.len() == 1 {
            self.loom_selected = 0;
        } else if old_selected < 0 || old_selected as usize >= old.len() || !self.loom_patterns.contains(&old[old_selected as usize]) {
            self.loom_selected = -1;
        } else {
            let pattern = &old[old_selected as usize];
            self.loom_selected = self.loom_patterns.iter().position(|p| p == pattern).map(|i| i as i32).unwrap_or(-1);
        }
        if self.loom_selected < 0 { return; }
        let pattern = self.loom_patterns[self.loom_selected as usize].clone();
        let Some(banner) = screen[0].as_ref() else { return; };
        let Some(dye_stack) = screen[1].as_ref() else { return; };
        let Some(color) = loom::dye_color(&dye_stack.item) else { return; };
        if banner.components.banner_patterns.len() >= loom::MAX_PATTERN_LAYERS {
            self.loom_selected = -1;
            return;
        }
        let mut result = banner.clone();
        result.count = 1;
        result.components.banner_patterns.push((format!("minecraft:{pattern}"), color));
        screen[3] = Some(result);
    }

    /// 织布机图案按钮：只有 0..loom_patterns.len() 才有效。
    fn select_loom_pattern(&mut self, button: i32) {
        if button < 0 || button as usize >= self.loom_patterns.len() { return; }
        self.loom_selected = button;
        self.refresh_loom();
    }

    /// 织布机点击：槽 0 旗帜（最多 16）、槽 1 染料（64）、槽 2 图案物品（1）、槽 3 结果；屏幕槽 4..39 映射背包 9..44。
    fn click_loom(&mut self, slot: i32, mode: i32) {
        if slot >= 4 {
            if slot <= 39 { self.click(slot + 5, mode); }
            return;
        }
        if slot < 0 { return; }
        let Some(mut screen) = self.loom.take() else { return; };
        if slot <= 2 {
            let s = slot as usize;
            let allowed = |item: &str| match s {
                0 => loom::is_banner(item),
                1 => loom::dye_color(item).is_some(),
                _ => loom::is_pattern_item(item),
            };
            let limit = |item: &str| match s {
                0 => 16,
                1 => 64,
                _ => 1,
            };
            if mode == 1 {
                if let Some(stack) = screen[s].take() {
                    let left = self.add_stack(&stack);
                    if left > 0 { screen[s] = Some(LocalStack { count: left, ..stack }); }
                }
            } else if mode == 0 {
                match (screen[s].take(), self.cursor.take()) {
                    (None, Some(mut cur)) => {
                        if allowed(&cur.item) {
                            let take = cur.count.min(limit(&cur.item));
                            let moved = LocalStack { count: take, ..cur.clone() };
                            cur.count -= take;
                            screen[s] = Some(moved);
                            if cur.count > 0 { self.cursor = Some(cur); }
                        } else {
                            self.cursor = Some(cur);
                        }
                    }
                    (Some(stack), None) => { self.cursor = Some(stack); }
                    (Some(stack), Some(mut cur)) => {
                        if allowed(&cur.item) && LocalStack::same_kind(&stack, &cur) {
                            let room = limit(&cur.item).saturating_sub(stack.count);
                            let moved = cur.count.min(room);
                            if moved > 0 {
                                let mut placed = stack;
                                placed.count += moved;
                                screen[s] = Some(placed);
                                cur.count -= moved;
                                if cur.count > 0 { self.cursor = Some(cur); }
                            } else {
                                screen[s] = Some(stack);
                                self.cursor = Some(cur);
                            }
                        } else if allowed(&cur.item) && cur.count <= limit(&cur.item) {
                            screen[s] = Some(cur);
                            self.cursor = Some(stack);
                        } else {
                            screen[s] = Some(stack);
                            self.cursor = Some(cur);
                        }
                    }
                    (None, None) => {}
                }
            }
        } else if mode == 0 {
            if let Some(result) = screen[3].take() {
                let can = match self.cursor.as_ref() {
                    None => true,
                    Some(cur) => LocalStack::same_kind(cur, &result) && cur.count + result.count <= 64,
                };
                if can {
                    match self.cursor.as_mut() {
                        Some(cur) => cur.count += result.count,
                        None => self.cursor = Some(result),
                    }
                    local_loom_consume_inputs(&mut screen);
                } else {
                    screen[3] = Some(result);
                }
            }
        } else if mode == 1 {
            loop {
                let Some(result) = screen[3].clone() else { break; };
                if !self.can_fit_stack(&result) { break; }
                self.add_stack(&result);
                screen[3] = None;
                local_loom_consume_inputs(&mut screen);
                self.loom = Some(screen);
                self.refresh_loom();
                match self.loom.take() {
                    Some(next) => screen = next,
                    None => return,
                }
            }
        }
        self.loom = Some(screen);
        self.refresh_loom();
    }

    /// 关闭织布机：前三格退回背包（结果与选中状态丢弃）。
    fn return_loom(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.loom.take() else { return; };
        let mut failed = false;
        for index in 0..3 {
            if let Some(stack) = screen[index].take() {
                let left = self.add_stack(&stack);
                if left > 0 {
                    screen[index] = Some(LocalStack { count: left, ..stack });
                    failed = true;
                }
            }
        }
        if failed {
            self.loom = Some(screen);
            self.refresh_loom();
            return;
        }
        self.loom_patterns.clear();
        self.loom_selected = -1;
        self.recompute_craft(recipes, state_of);
    }

    fn cartography_open(&self) -> bool { self.cartography.is_some() }

    fn lectern_open(&self) -> bool { self.lectern.is_some() }

    /// 关闭讲台：把书、页码和方块位置交给调用方写回世界。
    fn take_lectern(&mut self) -> Option<([i32; 3], LocalLectern)> {
        let lectern = self.lectern.take()?;
        let pos = self.lectern_pos.take()?;
        Some((pos, lectern))
    }

    /// 打开讲台：先关闭其他本地站台并退回其中的物品。
    fn open_lectern(&mut self, pos: [i32; 3], lectern: LocalLectern, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.lectern.is_some() || self.chest.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else if self.enchanting.is_some() {
            self.return_enchanting(recipes, state_of);
            if self.enchanting.is_some() { return; }
        } else if self.grindstone.is_some() {
            self.return_grindstone(recipes, state_of);
            if self.grindstone.is_some() { return; }
        } else if self.brewing.is_some() {
            self.return_brewing(recipes, state_of);
            if self.brewing.is_some() { return; }
        } else if self.beacon.is_some() {
            self.return_beacon(recipes, state_of);
            if self.beacon.is_some() { return; }
        } else if self.loom.is_some() {
            self.return_loom(recipes, state_of);
            if self.loom.is_some() { return; }
        } else if self.cartography.is_some() {
            self.return_cartography(recipes, state_of);
            if self.cartography.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon.is_some() || self.loom.is_some() || self.cartography.is_some() {
            return;
        }
        self.return_cursor();
        self.lectern = Some(lectern);
        self.lectern_pos = Some(pos);
    }

    /// 讲台点击：26.4 LecternMenu 只有槽 0；空光标拿走书（拿走即清页码），不能放书或换书。
    fn click_lectern(&mut self, slot: i32, mode: i32) {
        let Some(screen) = self.lectern.as_mut() else { return; };
        if slot != 0 || mode != 0 || self.cursor.is_some() { return; }
        self.cursor = screen.book.take();
        screen.page = 0;
        screen.page_count = 0;
    }

    /// 讲台按钮：1 上一页、2 下一页、>=100 跳到 button-100 页；返回页码是否改变。
    fn lectern_button(&mut self, button: i32) -> bool {
        let Some(screen) = self.lectern.as_mut() else { return false; };
        let next = lectern::button_page(screen.page, screen.page_count, button);
        if next != screen.page {
            screen.page = next;
            true
        } else {
            false
        }
    }

    /// 制图台结果格：纸张缩放、玻璃板锁定、空地图复制两份（26.4 CartographyTableMenu.setupResultSlot）。
    fn refresh_cartography(&mut self, maps: &[maps::LocalMap]) {
        let Some(screen) = self.cartography.as_mut() else { return; };
        screen[2] = None;
        let Some(map_stack) = screen[0].as_ref() else { return; };
        if map_stack.count <= 0 { return; }
        let Some(map_id) = map_stack.components.map_id else { return; };
        let Some(map_data) = maps.iter().find(|m| m.id == map_id) else { return; };
        let Some(add) = screen[1].as_ref() else { return; };
        if add.count <= 0 { return; }
        let result = if add.item == "minecraft:paper" && map_stack.item == "minecraft:filled_map" && !map_data.locked && map_data.scale < 4 {
            let mut r = map_stack.clone();
            r.count = 1;
            r.components.map_post_processing = Some(1);
            Some(r)
        } else if add.item == "minecraft:glass_pane" && !map_data.locked {
            let mut r = map_stack.clone();
            r.count = 1;
            r.components.map_post_processing = Some(0);
            Some(r)
        } else if add.item == "minecraft:map" {
            let mut r = map_stack.clone();
            r.count = 2;
            r.components.map_post_processing = None;
            Some(r)
        } else {
            None
        };
        screen[2] = result;
    }

    /// 制图台点击：槽 0 地图（带 MAP_ID）、槽 1 纸张/空地图/玻璃板、槽 2 结果；屏幕槽 3..=38 映射背包 9..=44。
    fn click_cartography(&mut self, slot: i32, mode: i32, maps: &mut Vec<maps::LocalMap>) {
        if slot >= 3 {
            if slot <= 38 { self.click(slot + 6, mode); }
            return;
        }
        if slot < 0 { return; }
        let Some(mut screen) = self.cartography.take() else { return; };
        if slot <= 1 {
            let s = slot as usize;
            let allowed = |stack: &LocalStack| match s {
                0 => stack.item == "minecraft:filled_map" && stack.components.map_id.is_some(),
                _ => stack.item == "minecraft:paper" || stack.item == "minecraft:map" || stack.item == "minecraft:glass_pane",
            };
            let limit = if s == 0 { 1 } else { 64 };
            if mode == 1 {
                if let Some(stack) = screen[s].take() {
                    let left = self.add_stack(&stack);
                    if left > 0 { screen[s] = Some(LocalStack { count: left, ..stack }); }
                }
            } else if mode == 0 {
                match (screen[s].take(), self.cursor.take()) {
                    (None, Some(mut cur)) => {
                        if allowed(&cur) {
                            let take = cur.count.min(limit);
                            let moved = LocalStack { count: take, ..cur.clone() };
                            cur.count -= take;
                            screen[s] = Some(moved);
                            if cur.count > 0 { self.cursor = Some(cur); }
                        } else {
                            self.cursor = Some(cur);
                        }
                    }
                    (Some(stack), None) => { self.cursor = Some(stack); }
                    (Some(stack), Some(mut cur)) => {
                        if allowed(&cur) && LocalStack::same_kind(&stack, &cur) {
                            let room = limit.saturating_sub(stack.count);
                            let moved = cur.count.min(room);
                            if moved > 0 {
                                let mut placed = stack;
                                placed.count += moved;
                                screen[s] = Some(placed);
                                cur.count -= moved;
                                if cur.count > 0 { self.cursor = Some(cur); }
                            } else {
                                screen[s] = Some(stack);
                                self.cursor = Some(cur);
                            }
                        } else if allowed(&cur) && cur.count <= limit {
                            screen[s] = Some(cur);
                            self.cursor = Some(stack);
                        } else {
                            screen[s] = Some(stack);
                            self.cursor = Some(cur);
                        }
                    }
                    (None, None) => {}
                }
            }
        } else if mode == 0 {
            if let Some(mut result) = screen[2].take() {
                let can = match self.cursor.as_ref() {
                    None => true,
                    Some(cur) => LocalStack::same_kind(cur, &result) && cur.count + result.count <= 64,
                };
                if can {
                    local_cartography_post_process(&mut result, maps);
                    match self.cursor.as_mut() {
                        Some(cur) => cur.count += result.count,
                        None => self.cursor = Some(result),
                    }
                    local_cartography_consume_inputs(&mut screen);
                } else {
                    screen[2] = Some(result);
                }
            }
        } else if mode == 1 {
            loop {
                let Some(mut result) = screen[2].clone() else { break; };
                if !self.can_fit_stack(&result) { break; }
                local_cartography_post_process(&mut result, maps);
                self.add_stack(&result);
                screen[2] = None;
                local_cartography_consume_inputs(&mut screen);
                self.cartography = Some(screen);
                self.refresh_cartography(maps);
                match self.cartography.take() {
                    Some(next) => screen = next,
                    None => return,
                }
            }
        }
        self.cartography = Some(screen);
        self.refresh_cartography(maps);
    }

    /// 关闭制图台：前两格退回背包（结果丢弃）。
    fn return_cartography(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.cartography.take() else { return; };
        let mut failed = false;
        for index in 0..2 {
            if let Some(stack) = screen[index].take() {
                let left = self.add_stack(&stack);
                if left > 0 {
                    screen[index] = Some(LocalStack { count: left, ..stack });
                    failed = true;
                }
            }
        }
        if failed {
            self.cartography = Some(screen);
            return;
        }
        self.recompute_craft(recipes, state_of);
    }

    /// 打开制图台：先关闭其他本地站台并退回其中的物品。
    fn open_cartography(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.cartography.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else if self.enchanting.is_some() {
            self.return_enchanting(recipes, state_of);
            if self.enchanting.is_some() { return; }
        } else if self.grindstone.is_some() {
            self.return_grindstone(recipes, state_of);
            if self.grindstone.is_some() { return; }
        } else if self.brewing.is_some() {
            self.return_brewing(recipes, state_of);
            if self.brewing.is_some() { return; }
        } else if self.beacon.is_some() {
            self.return_beacon(recipes, state_of);
            if self.beacon.is_some() { return; }
        } else if self.loom.is_some() {
            self.return_loom(recipes, state_of);
            if self.loom.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon.is_some() || self.loom.is_some() {
            return;
        }
        self.cartography = Some(vec![None; 3]);
    }

    /// 打开织布机：先关闭其他本地站台并退回其中的物品。
    fn open_loom(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else if self.enchanting.is_some() {
            self.return_enchanting(recipes, state_of);
            if self.enchanting.is_some() { return; }
        } else if self.grindstone.is_some() {
            self.return_grindstone(recipes, state_of);
            if self.grindstone.is_some() { return; }
        } else if self.brewing.is_some() {
            self.return_brewing(recipes, state_of);
            if self.brewing.is_some() { return; }
        } else if self.beacon.is_some() {
            self.return_beacon(recipes, state_of);
            if self.beacon.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon.is_some() {
            return;
        }
        self.loom = Some(vec![None; 4]);
        self.loom_patterns.clear();
        self.loom_selected = -1;
    }

    /// 打开信标：先关闭其他本地站台并退回其中的物品。
    fn open_beacon(&mut self, levels: i32, pos: [i32; 3], recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.beacon.is_some() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else if self.enchanting.is_some() {
            self.return_enchanting(recipes, state_of);
            if self.enchanting.is_some() { return; }
        } else if self.grindstone.is_some() {
            self.return_grindstone(recipes, state_of);
            if self.grindstone.is_some() { return; }
        } else if self.brewing.is_some() {
            self.return_brewing(recipes, state_of);
            if self.brewing.is_some() { return; }
        } else if self.loom.is_some() {
            self.return_loom(recipes, state_of);
            if self.loom.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.loom.is_some() {
            return;
        }
        if self.beacon_pos != Some(pos) {
            self.beacon_primary = None;
            self.beacon_secondary = None;
        }
        self.beacon = Some(vec![None]);
        self.beacon_pos = Some(pos);
        self.beacon_levels = levels.clamp(0, 4);
    }

    fn brewing_open(&self) -> bool { self.brewing.is_some() }

    fn brewing_slot_accepts(index: usize, stack: &LocalStack, recipes: &craft::Recipes) -> bool {
        match index {
            0..=2 => matches!(stack.item.as_str(), "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion"),
            3 => recipes.is_brewing_reagent(&stack.item),
            4 => stack.item == "minecraft:blaze_powder",
            _ => false,
        }
    }

    /// 打开酿造台：先关闭其他本地站台并退回其中的物品。
    fn open_brewing(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else if self.anvil.is_some() {
            self.return_anvil(recipes, state_of);
            if self.anvil.is_some() { return; }
        } else if self.enchanting.is_some() {
            self.return_enchanting(recipes, state_of);
            if self.enchanting.is_some() { return; }
        } else if self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() {
            self.return_grindstone(recipes, state_of);
            if self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() {
            return;
        }
        self.brewing = Some(vec![None; 5]);
        self.brew_time = 0;
        self.brew_total = 0;
        self.brew_fuel = 0;
        self.brew_fuel_total = 0;
        self.brew_ingredient = None;
    }

    /// 单机酿造台推进：先补燃料（烈焰粉 20 次、每次 400 tick），再按配方转换匹配的药水瓶。
    fn tick_brewing(&mut self, recipes: &craft::Recipes, ticks: i32) {
        if self.brewing.is_none() { return; }
        for _ in 0..ticks.max(0) {
            if self.brew_fuel <= 0 {
                let mut consumed = false;
                if let Some(screen) = self.brewing.as_mut() {
                    if let Some(fuel) = screen[4].as_mut() {
                        if fuel.item == "minecraft:blaze_powder" {
                            fuel.count -= 1;
                            consumed = true;
                            if fuel.count <= 0 { screen[4] = None; }
                        }
                    }
                }
                if consumed {
                    self.brew_fuel = 20;
                    self.brew_fuel_total = 20;
                }
            }
            let ingredient = self.brewing.as_ref().and_then(|s| s[3].as_ref()).map(|s| s.item.clone());
            let can_brew = ingredient.as_deref().map_or(false, |ing| {
                self.brewing.as_ref().map_or(false, |screen| {
                    (0..3).any(|i| screen[i].as_ref().is_some_and(|b| recipes.brew(&b.item, b.components.potion.as_deref(), ing).is_some()))
                })
            });
            if self.brew_time > 0 {
                self.brew_time -= 1;
                let same = ingredient.is_some() && ingredient == self.brew_ingredient;
                if self.brew_time == 0 && can_brew && same {
                    if let Some(ing) = ingredient.as_deref() {
                        self.finish_brewing(recipes, ing);
                    }
                } else if !can_brew || !same {
                    self.brew_time = 0;
                    self.brew_ingredient = None;
                }
            } else if can_brew && self.brew_fuel > 0 {
                self.brew_fuel -= 1;
                self.brew_time = 400;
                self.brew_total = 400;
                self.brew_ingredient = ingredient;
            }
        }
    }

    fn finish_brewing(&mut self, recipes: &craft::Recipes, ingredient: &str) {
        let mut changed = false;
        if let Some(screen) = self.brewing.as_mut() {
            for bottle in screen.iter_mut().take(3) {
                let Some(b) = bottle.as_ref() else { continue; };
                if let Some((item, potion)) = recipes.brew(&b.item, b.components.potion.as_deref(), ingredient) {
                    let mut out = b.clone();
                    out.item = item;
                    out.state = 0;
                    out.components.potion = potion;
                    *bottle = Some(out);
                    changed = true;
                }
            }
            if changed {
                if let Some(ing) = screen[3].as_mut() {
                    ing.count -= 1;
                    if ing.count <= 0 { screen[3] = None; }
                }
            }
        }
        self.brew_time = 0;
        self.brew_ingredient = None;
    }

    /// 酿造台点击：0..=2 药水瓶、3 原料、4 燃料、5..=40 映射背包 9..=44。
    fn click_brewing(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes) {
        if (5..=40).contains(&slot) {
            if mode == 1 {
                self.brewing_quick_move(slot + 4, recipes);
            } else {
                self.click(slot + 4, mode);
            }
            return;
        }
        if !(0..=4).contains(&slot) { return; }
        let index = slot as usize;
        if mode == 1 {
            let Some(stack) = self.brewing.as_mut().and_then(|s| s[index].take()) else { return; };
            if self.can_fit_stack(&stack) {
                self.add_stack(&stack);
            } else if let Some(screen) = self.brewing.as_mut() {
                screen[index] = Some(stack);
            }
            return;
        }
        let slot_stack = self.brewing.as_ref().and_then(|s| s[index].clone());
        match (self.cursor.take(), slot_stack) {
            (None, Some(s)) => {
                self.cursor = Some(s);
                if let Some(screen) = self.brewing.as_mut() { screen[index] = None; }
            }
            (Some(cursor), None) => {
                if Self::brewing_slot_accepts(index, &cursor, recipes) {
                    if let Some(screen) = self.brewing.as_mut() { screen[index] = Some(cursor); }
                } else {
                    self.cursor = Some(cursor);
                }
            }
            (Some(mut cursor), Some(s)) => {
                if LocalStack::same_kind(&cursor, &s) {
                    let moved = (64 - s.count).min(cursor.count).max(0);
                    if moved > 0 {
                        cursor.count -= moved;
                        if let Some(t) = self.brewing.as_mut().and_then(|screen| screen[index].as_mut()) {
                            t.count += moved;
                        }
                        if cursor.count > 0 { self.cursor = Some(cursor); }
                    } else {
                        self.cursor = Some(cursor);
                    }
                } else if Self::brewing_slot_accepts(index, &cursor, recipes) {
                    self.cursor = Some(s);
                    if let Some(screen) = self.brewing.as_mut() { screen[index] = Some(cursor); }
                } else {
                    self.cursor = Some(cursor);
                }
            }
            (None, None) => {}
        }
    }

    fn brewing_quick_move(&mut self, inv_slot: i32, recipes: &craft::Recipes) {
        if !(9..=44).contains(&inv_slot) { return; }
        let Some(mut stack) = self.slots[inv_slot as usize].take() else { return; };
        let targets: Vec<usize> = if matches!(stack.item.as_str(), "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion") {
            vec![0, 1, 2]
        } else if recipes.is_brewing_reagent(&stack.item) {
            vec![3]
        } else if stack.item == "minecraft:blaze_powder" {
            vec![4]
        } else {
            Vec::new()
        };
        let mut moved_any = false;
        if let Some(screen) = self.brewing.as_mut() {
            for i in &targets {
                if stack.count <= 0 { break; }
                if let Some(t) = screen[*i].as_mut() {
                    if LocalStack::same_kind(t, &stack) && t.count < 64 {
                        let m = (64 - t.count).min(stack.count);
                        t.count += m;
                        stack.count -= m;
                        moved_any = true;
                    }
                }
            }
            for i in &targets {
                if stack.count <= 0 { break; }
                if screen[*i].is_none() && Self::brewing_slot_accepts(*i, &stack, recipes) {
                    screen[*i] = Some(LocalStack { count: stack.count, ..stack.clone() });
                    stack.count = 0;
                    moved_any = true;
                }
            }
        }
        if stack.count > 0 && (moved_any || self.slots[inv_slot as usize].is_none()) {
            self.slots[inv_slot as usize] = Some(stack);
        }
    }

    /// 关闭酿造台：五个槽位放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_brewing(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.brewing.take() else { return; };
        let mut remaining = false;
        for input in screen.iter_mut().take(5) {
            if let Some(stack) = input.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *input = Some(stack);
                    remaining = true;
                }
            }
        }
        if remaining {
            self.brewing = Some(screen);
        } else {
            self.brew_time = 0;
            self.brew_total = 0;
            self.brew_fuel = 0;
            self.brew_fuel_total = 0;
            self.brew_ingredient = None;
            self.recompute_craft(recipes, state_of);
        }
    }

    /// 打开铁砧：先关闭其他本地站台并退回其中的物品。
    fn open_anvil(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
            if self.furnace.is_some() { return; }
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else if self.smithing.is_some() {
            self.return_smithing(recipes, state_of);
            if self.smithing.is_some() { return; }
        } else if self.crafter.is_some() {
            self.return_crafter(recipes, state_of);
            if self.crafter.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        if self.table.is_some() || self.furnace.is_some() || self.stonecutter.is_some() || self.smithing.is_some() || self.crafter.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() {
            return;
        }
        self.anvil = Some(vec![None; 3]);
        self.anvil_name.clear();
        self.anvil_renamed = false;
        self.anvil_uses_right = 0;
    }

    /// 按 26.4 AnvilMenu.createResult 的简化版计算结果（暂不计算等级花费与 repair_cost）：
    /// 材料修复（每次 max/4，可消耗多个）、同名可损坏物品合并（第二件 + 12% 上限）、
    /// 附魔合并（需 canEnchant 且与已有附魔兼容，同级 +1，上限 max_level）、改名。
    fn refresh_anvil(&mut self, state_of: &dyn Fn(&str) -> u32) {
        let name = self.anvil_name.clone();
        let renamed = self.anvil_renamed;
        let Some(screen) = self.anvil.as_mut() else { return; };
        let left = screen[0].clone();
        let right = screen[1].clone();
        self.anvil_uses_right = 0;
        let Some(left) = left else {
            screen[2] = None;
            return;
        };
        let mut result = left.clone();
        result.count = 1;
        result.state = state_of(&result.item);
        let mut price = 0i32;
        let mut uses_right = 0i32;
        let mut substantial = false;
        if let Some(r) = &right {
            let using_book = r.item == "minecraft:enchanted_book";
            let left_max = local_tool_max_damage(&left.item);
            let repair_material = local_tool_repair_materials(&left.item)
                .map_or(false, |materials| materials.contains(&r.item.as_str()));
            if left_max.is_some() && left.damage > 0 && repair_material {
                let max = left_max.unwrap();
                let mut repair_amount = result.damage.min(max / 4);
                if repair_amount <= 0 {
                    screen[2] = None;
                    return;
                }
                while repair_amount > 0 && uses_right < r.count {
                    result.damage -= repair_amount;
                    price += 1;
                    uses_right += 1;
                    repair_amount = result.damage.min(max / 4);
                }
            } else {
                let same_damageable = r.item == left.item && left_max.is_some();
                if !(using_book || same_damageable) {
                    screen[2] = None;
                    return;
                }
                if let Some(max) = left_max {
                    if !using_book && r.item == left.item {
                        let remaining1 = (max - left.damage.max(0)).max(0);
                        let remaining2 = (max - r.damage.max(0)).max(0);
                        let additional = remaining2 + max * 12 / 100;
                        let remaining = remaining1 + additional;
                        let result_damage = (max - remaining).max(0);
                        if result_damage < result.damage {
                            result.damage = result_damage;
                            price += 2;
                            substantial = true;
                        }
                    }
                }
                let mut merged: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
                for (id, level) in &result.components.enchantments {
                    merged.insert(id.clone(), *level);
                }
                let mut any_compatible = false;
                let mut any_incompatible = false;
                for (id, level) in &r.components.enchantments {
                    let current = merged.get(id).copied().unwrap_or(0);
                    let mut level = if current == *level { *level + 1 } else { (*level).max(current) };
                    let mut compatible = using_book || left.item == "minecraft:enchanted_book" || enchant::can_enchant_item(id, &left.item);
                    for other in merged.keys() {
                        if other != id && !enchant::compatible(id, other) {
                            compatible = false;
                        }
                    }
                    if !compatible {
                        any_incompatible = true;
                        continue;
                    }
                    any_compatible = true;
                    if let Some(limit) = enchant::max_level(id) {
                        level = level.min(limit);
                    }
                    merged.insert(id.clone(), level);
                    price += 1;
                }
                if any_incompatible && !any_compatible {
                    screen[2] = None;
                    return;
                }
                if any_compatible {
                    result.components.enchantments = merged.into_iter().collect();
                    substantial = true;
                }
            }
            // 26.4 onTake: 材料修复按消耗数量扣除；同名合并或附魔合并会清空整个右输入格。
            if substantial && uses_right == 0 {
                uses_right = r.count.max(0);
            }
        }
        if renamed {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                if result.components.name.is_some() {
                    result.components.name = None;
                    price += 1;
                }
            } else {
                let trunc: String = trimmed.chars().take(50).collect();
                if result.components.name.as_deref() != Some(trunc.as_str()) {
                    result.components.name = Some(trunc);
                    price += 1;
                }
            }
        }
        if price <= 0 {
            screen[2] = None;
            self.anvil_uses_right = 0;
            return;
        }
        self.anvil_uses_right = uses_right;
        screen[2] = Some(result);
    }
    /// 提交铁砧改名文本（截断 50 字符）并刷新结果。
    fn set_anvil_name(&mut self, name: &str, state_of: &dyn Fn(&str) -> u32) {
        self.anvil_name = name.chars().take(50).collect();
        self.anvil_renamed = true;
        self.refresh_anvil(state_of);
    }

    /// 铁砧点击：0/1 输入格、2 结果、3..=38 映射背包 9..=44。
    fn click_anvil(&mut self, slot: i32, mode: i32, state_of: &dyn Fn(&str) -> u32) {
        if (3..=38).contains(&slot) {
            self.click(slot + 6, mode);
            self.refresh_anvil(state_of);
            return;
        }
        if !(0..=2).contains(&slot) { return; }
        let Some(mut screen) = self.anvil.take() else { return; };
        match slot {
            0 | 1 => {
                let idx = slot as usize;
                match mode {
                    0 => Self::stack_click(&mut self.cursor, &mut screen[idx]),
                    1 => {
                        if let Some(stack) = screen[idx].take() {
                            if self.can_fit_stack(&stack) {
                                self.add_stack(&stack);
                            } else {
                                screen[idx] = Some(stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                let uses_right = self.anvil_uses_right;
                let consume = |screen: &mut Vec<Option<LocalStack>>| {
                    let mut changed = false;
                    if let Some(left) = &mut screen[0] {
                        left.count -= 1;
                        if left.count <= 0 { screen[0] = None; changed = true; }
                    }
                    if uses_right > 0 {
                        if let Some(right) = &mut screen[1] {
                            right.count -= uses_right;
                            if right.count <= 0 { screen[1] = None; changed = true; }
                        }
                    }
                    let _ = changed;
                };
                match mode {
                    0 => {
                        if let Some(result) = screen[2].clone() {
                            let take = match &mut self.cursor {
                                None => { self.cursor = Some(result); true }
                                Some(c) => {
                                    if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                        c.count += result.count;
                                        true
                                    } else { false }
                                }
                            };
                            if take { consume(&mut screen); }
                        }
                    }
                    1 => {
                        loop {
                            let Some(result) = screen[2].clone() else { break; };
                            if !self.can_fit_stack(&result) { break; }
                            self.add_stack(&result);
                            consume(&mut screen);
                            self.anvil = Some(screen);
                            self.refresh_anvil(state_of);
                            let Some(refreshed) = self.anvil.take() else { return; };
                            screen = refreshed;
                        }
                    }
                    _ => {}
                }
            }
        }
        self.anvil = Some(screen);
        self.refresh_anvil(state_of);
    }

    /// 关闭铁砧：左右输入格放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_anvil(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.anvil.take() else { return; };
        let mut remaining = false;
        for input in screen.iter_mut().take(2) {
            if let Some(stack) = input.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *input = Some(stack);
                    remaining = true;
                }
            }
        }
        screen[2] = None;
        if !remaining {
            self.anvil_name.clear();
            self.anvil_renamed = false;
            self.anvil_uses_right = 0;
            self.recompute_craft(recipes, state_of);
        } else {
            self.anvil = Some(screen);
            self.refresh_anvil(state_of);
        }
    }

    /// 打开 3x3 合成台（先退回 2x2 合成格里的物品）。
    fn open_table(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.table.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        self.return_craft(recipes, state_of);
        self.table = Some(vec![None; 10]);
        self.recompute_table(recipes, state_of);
    }

    fn table_grid(table: &[Option<LocalStack>]) -> Vec<Option<String>> {
        (1..=9).map(|i| table[i].as_ref().map(|s| s.item.clone())).collect()
    }

    fn table_result(table: &[Option<LocalStack>], recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> Option<LocalStack> {
        recipes.match_grid(&Self::table_grid(table), 3, 3)
            .map(|(item, count)| LocalStack { state: state_of(&item), item, count, ..Default::default()})
    }

    /// 按 3x3 输入格重算合成台结果（槽 0）。
    fn recompute_table(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut table) = self.table.take() else { return; };
        table[0] = Self::table_result(&table, recipes, state_of);
        self.table = Some(table);
    }

    /// 3x3 合成台点击：0 结果、1..=9 输入格、10..=45 映射到背包 9..=44。
    fn click_table(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if (10..=45).contains(&slot) {
            self.click(slot - 1, mode);
            return;
        }
        if !(0..=9).contains(&slot) { return; }
        let Some(mut table) = self.table.take() else { return; };
        if slot == 0 {
            match mode {
                0 => {
                    if let Some(result) = table[0].clone() {
                        let take = match &mut self.cursor {
                            None => { self.cursor = Some(result.clone()); true }
                            Some(c) => {
                                if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                    c.count += result.count;
                                    true
                                } else { false }
                            }
                        };
                        if take {
                            for cell in table.iter_mut().skip(1) {
                                if let Some(s) = cell {
                                    s.count -= 1;
                                    if s.count <= 0 { *cell = None; }
                                }
                            }
                        }
                    }
                }
                1 => loop {
                    let Some(result) = table[0].clone() else { break; };
                    if !self.can_fit_stack(&result) { break; }
                    self.add_stack(&result);
                    for cell in table.iter_mut().skip(1) {
                        if let Some(s) = cell {
                            s.count -= 1;
                            if s.count <= 0 { *cell = None; }
                        }
                    }
                    table[0] = Self::table_result(&table, recipes, state_of);
                },
                _ => {}
            }
        } else {
            let idx = slot as usize;
            match mode {
                0 => Self::stack_click(&mut self.cursor, &mut table[idx]),
                1 => {
                    if let Some(stack) = table[idx].take() {
                        if self.can_fit_stack(&stack) {
                            self.add_stack(&stack);
                        } else {
                            table[idx] = Some(stack);
                        }
                    }
                }
                _ => {}
            }
        }
        self.table = Some(table);
        self.recompute_table(recipes, state_of);
    }

    /// 关闭合成台：输入格物品放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_table(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut table) = self.table.take() else { return; };
        for i in 1..=9 {
            if let Some(stack) = table[i].take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    table[i] = Some(stack);
                }
            }
        }
        if table.iter().skip(1).all(|c| c.is_none()) {
            self.recompute_craft(recipes, state_of);
        } else {
            self.table = Some(table);
        }
    }

    fn crafter_open(&self) -> bool { self.crafter.is_some() }

    fn crafter_result(crafter: &[Option<LocalStack>], disabled: &[bool; 9], recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> Option<LocalStack> {
        let grid: Vec<Option<String>> = (0..9)
            .map(|i| if disabled[i] { None } else { crafter[i].as_ref().map(|s| s.item.clone()) })
            .collect();
        recipes.match_grid(&grid, 3, 3).map(|(item, count)| LocalStack { state: state_of(&item), item, count, ..Default::default()})
    }

    fn recompute_crafter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut crafter) = self.crafter.take() else { return; };
        crafter[9] = Self::crafter_result(&crafter, &self.crafter_disabled, recipes, state_of);
        self.crafter = Some(crafter);
    }

    /// 打开单机合成器：先退回其他站台打开着的格子物品。
    fn open_crafter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.crafter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() { self.return_table(recipes, state_of); }
        if self.furnace.is_some() { self.return_furnace(); }
        if self.stonecutter.is_some() { self.return_stonecutter(recipes, state_of); }
        if self.smithing.is_some() { self.return_smithing(recipes, state_of); }
        self.return_craft(recipes, state_of);
        self.crafter_disabled = [false; 9];
        self.crafter = Some(vec![None; 10]);
        self.recompute_crafter(recipes, state_of);
    }

    /// 启用/禁用合成器格子：只有空槽可以禁用（与原版一致）。
    fn set_crafter_slot(&mut self, slot: i32, enabled: bool, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.crafter.is_none() || !(0..9).contains(&slot) { return; }
        let idx = slot as usize;
        if enabled {
            self.crafter_disabled[idx] = false;
        } else if self.crafter.as_ref().is_some_and(|c| c[idx].is_none()) {
            self.crafter_disabled[idx] = true;
        }
        self.recompute_crafter(recipes, state_of);
    }

    fn consume_crafter_inputs(crafter: &mut [Option<LocalStack>], disabled: &[bool; 9]) {
        for i in 0..9 {
            if disabled[i] { continue; }
            if let Some(s) = &mut crafter[i] {
                s.count -= 1;
                if s.count <= 0 { crafter[i] = None; }
            }
        }
    }

    /// 单机合成器点击：槽 0..=8 输入格（禁用格不可操作）、槽 9..=44 玩家背包、槽 45 结果。
    fn click_crafter(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if (9..=44).contains(&slot) {
            self.click(slot, mode);
            return;
        }
        if !(0..=45).contains(&slot) { return; }
        let Some(mut crafter) = self.crafter.take() else { return; };
        if slot == 45 {
            match mode {
                0 => {
                    if let Some(result) = crafter[9].clone() {
                        let take = match &mut self.cursor {
                            None => { self.cursor = Some(result.clone()); true }
                            Some(c) => {
                                LocalStack::same_kind(c, &result) && c.count + result.count <= 64 && { c.count += result.count; true }
                            }
                        };
                        if take { Self::consume_crafter_inputs(&mut crafter, &self.crafter_disabled); }
                    }
                }
                1 => loop {
                    let Some(result) = crafter[9].clone() else { break; };
                    if !self.can_fit_stack(&result) { break; }
                    self.add_stack(&result);
                    Self::consume_crafter_inputs(&mut crafter, &self.crafter_disabled);
                    crafter[9] = Self::crafter_result(&crafter, &self.crafter_disabled, recipes, state_of);
                },
                _ => {}
            }
        } else {
            let idx = slot as usize;
            if !self.crafter_disabled[idx] {
                match mode {
                    0 => Self::stack_click(&mut self.cursor, &mut crafter[idx]),
                    1 => {
                        if let Some(stack) = crafter[idx].take() {
                            if self.can_fit_stack(&stack) {
                                self.add_stack(&stack);
                            } else {
                                crafter[idx] = Some(stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.crafter = Some(crafter);
        self.recompute_crafter(recipes, state_of);
    }

    /// 关闭合成器：把输入格物品放回背包；全部放回后才关闭。
    fn return_crafter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut crafter) = self.crafter.take() else { return; };
        for i in 0..9 {
            if let Some(stack) = crafter[i].take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    crafter[i] = Some(stack);
                }
            }
        }
        if crafter.iter().take(9).all(|c| c.is_none()) {
            self.recompute_craft(recipes, state_of);
        } else {
            self.crafter = Some(crafter);
            self.recompute_crafter(recipes, state_of);
        }
    }

    fn furnace_open(&self) -> bool { self.furnace.is_some() }

    fn stonecutter_open(&self) -> bool { self.stonecutter.is_some() }

    /// 按输入格物品重建切石机可选配方列表（与 26.4 StonecutterMenu 一致：输入物品变化时重置选中与结果）。
    fn refresh_stonecutter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let input_item = self.stonecutter.as_ref().and_then(|s| s.first().and_then(|c| c.as_ref().map(|st| st.item.clone())));
        if self.stonecutter_input != input_item {
            self.stonecutter_input = input_item.clone();
            self.stonecutter_list = input_item.as_deref().map(|item| recipes.stonecut(item)).unwrap_or_default();
            self.stonecutter_selected = if self.stonecutter_list.len() == 1 { 0 } else { -1 };
        }
        let result = if input_item.is_some() {
            self.stonecutter_selected
                .try_into()
                .ok()
                .and_then(|i: usize| self.stonecutter_list.get(i))
                .map(|(item, count)| LocalStack { item: item.clone(), state: state_of(item), count: *count, ..Default::default()})
        } else { None };
        if let Some(screen) = self.stonecutter.as_mut() { screen[1] = result; }
    }

    /// 打开切石机（先退回当前合成格/工作台/熔炉界面里的物品）。
    fn open_stonecutter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.stonecutter.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
        } else {
            self.return_craft(recipes, state_of);
        }
        self.stonecutter = Some(vec![None; 2]);
        self.stonecutter_list.clear();
        self.stonecutter_selected = -1;
        self.stonecutter_input = None;
    }

    /// 选择切石机配方下标（菜单按钮 id 即列表下标）；与已选下标相同或越界时无操作。
    fn select_stonecutter(&mut self, button: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.stonecutter.is_none() || button < 0 || button == self.stonecutter_selected { return; }
        if (button as usize) < self.stonecutter_list.len() {
            self.stonecutter_selected = button;
            self.refresh_stonecutter(recipes, state_of);
        }
    }

    /// 切石机点击：0 输入、1 结果、2..=37 映射到背包 9..=44。
    fn click_stonecutter(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if (2..=37).contains(&slot) {
            self.click(slot + 7, mode);
            return;
        }
        if !(0..=1).contains(&slot) { return; }
        let Some(mut screen) = self.stonecutter.take() else { return; };
        if slot == 1 {
            match mode {
                0 => {
                    if let Some(result) = screen[1].clone() {
                        let take = match &mut self.cursor {
                            None => { self.cursor = Some(result.clone()); true }
                            Some(c) => {
                                if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                    c.count += result.count;
                                    true
                                } else { false }
                            }
                        };
                        if take {
                            if let Some(input) = screen[0].as_mut() {
                                input.count -= 1;
                                if input.count <= 0 { screen[0] = None; }
                            }
                        }
                    }
                }
                1 => loop {
                    let Some(result) = screen[1].clone() else { break; };
                    if !self.can_fit_stack(&result) { break; }
                    self.add_stack(&result);
                    if let Some(input) = screen[0].as_mut() {
                        input.count -= 1;
                        if input.count <= 0 { screen[0] = None; }
                    }
                    self.stonecutter = Some(screen);
                    self.refresh_stonecutter(recipes, state_of);
                    screen = self.stonecutter.take().unwrap_or_else(|| vec![None; 2]);
                },
                _ => {}
            }
        } else {
            match mode {
                0 => Self::stack_click(&mut self.cursor, &mut screen[0]),
                1 => {
                    if let Some(stack) = screen[0].take() {
                        if self.can_fit_stack(&stack) {
                            self.add_stack(&stack);
                        } else {
                            screen[0] = Some(stack);
                        }
                    }
                }
                _ => {}
            }
        }
        self.stonecutter = Some(screen);
        self.refresh_stonecutter(recipes, state_of);
    }

    /// 关闭切石机：输入格物品放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_stonecutter(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.stonecutter.take() else { return; };
        if let Some(stack) = screen[0].take() {
            if self.can_fit_stack(&stack) {
                self.add_stack(&stack);
            } else {
                screen[0] = Some(stack);
            }
        }
        if screen[0].is_none() {
            self.stonecutter_list.clear();
            self.stonecutter_selected = -1;
            self.stonecutter_input = None;
            self.recompute_craft(recipes, state_of);
        } else {
            self.stonecutter = Some(screen);
        }
    }

    fn smithing_open(&self) -> bool { self.smithing.is_some() }

    /// 按 26.4 锻造台规则重算结果槽：模板/基底/附加材料齐全且匹配变换配方时产出结果（数量通常为 1）。
    fn refresh_smithing(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(screen) = self.smithing.as_mut() else { return; };
        let base = screen[1].clone();
        let names: Vec<Option<&str>> = screen[..3].iter().map(|s| s.as_ref().map(|st| st.item.as_str())).collect();
        let result = recipes
            .smith(names[0], names[1], names[2])
            .map(|(item, count)| {
                let mut stack = LocalStack { state: state_of(&item), item, count, ..Default::default() };
                // 26.4 smithing_transform 会把基底的组件补丁（伤害、附魔、自定义名等）套到结果上。
                if let Some(base) = base.clone() {
                    stack.components = base.components;
                    stack.damage = match local_tool_max_damage(&stack.item) {
                        Some(max) => base.damage.max(0).min(max - 1),
                        None => 0,
                    };
                }
                stack
            });
        screen[3] = result;
    }

    /// 打开锻造台（先退回当前打开的其他本地容器/合成格中的物品）。
    fn open_smithing(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.smithing.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else if self.furnace.is_some() {
            self.return_furnace();
        } else if self.stonecutter.is_some() {
            self.return_stonecutter(recipes, state_of);
            if self.stonecutter.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.smithing = Some(vec![None; 4]);
    }

    /// 锻造台点击：0..=2 原料、3 结果（取走消耗三件原料各 1 个）、4..=39 映射背包 9..=44。
    fn click_smithing(&mut self, slot: i32, mode: i32, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if (4..=39).contains(&slot) {
            self.click(slot + 5, mode);
            self.refresh_smithing(recipes, state_of);
            return;
        }
        if !(0..=3).contains(&slot) { return; }
        let Some(mut screen) = self.smithing.take() else { return; };
        let slot = slot as usize;
        match slot {
            0..=2 => match mode {
                0 => Self::stack_click(&mut self.cursor, &mut screen[slot]),
                1 => {
                    if let Some(stack) = screen[slot].take() {
                        if self.can_fit_stack(&stack) {
                            self.add_stack(&stack);
                        } else {
                            screen[slot] = Some(stack);
                        }
                    }
                }
                _ => {}
            },
            _ => {
                let consume = |screen: &mut Vec<Option<LocalStack>>| {
                    for input in screen.iter_mut().take(3) {
                        if let Some(st) = input {
                            st.count -= 1;
                            if st.count <= 0 { *input = None; }
                        }
                    }
                };
                match mode {
                    0 => {
                        if let Some(result) = screen[3].clone() {
                            let take = match &mut self.cursor {
                                None => { self.cursor = Some(result); true }
                                Some(c) => {
                                    if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                        c.count += result.count;
                                        true
                                    } else { false }
                                }
                            };
                            if take { consume(&mut screen); }
                        }
                    }
                    1 => {
                        loop {
                            let Some(result) = screen[3].clone() else { break };
                            if !self.can_fit_stack(&result) { break; }
                            self.add_stack(&result);
                            consume(&mut screen);
                            self.smithing = Some(screen);
                            self.refresh_smithing(recipes, state_of);
                            let Some(refreshed) = self.smithing.take() else { return };
                            screen = refreshed;
                        }
                    }
                    _ => {}
                }
            }
        }
        self.smithing = Some(screen);
        self.refresh_smithing(recipes, state_of);
    }

    /// 关闭锻造台：原料放回背包；全部放回后关闭界面并恢复 2x2 合成。
    fn return_smithing(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut screen) = self.smithing.take() else { return; };
        let mut remaining = false;
        for input in screen.iter_mut().take(3) {
            if let Some(stack) = input.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *input = Some(stack);
                    remaining = true;
                }
            }
        }
        screen[3] = None;
        if !remaining {
            self.recompute_craft(recipes, state_of);
        } else {
            self.smithing = Some(screen);
        }
    }

    /// 打开熔炉（先退回当前合成格/工作台里的物品，退回失败则保持原界面）。
    fn open_furnace(&mut self, kind: craft::CookingStation, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.furnace.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.furnace = Some(vec![None; 3]);
        self.furnace_kind = kind;
        self.furnace_burn = 0;
        self.furnace_burn_total = 0;
        self.furnace_cook = 0;
        self.furnace_cook_total = 0;
    }

    /// 熔炉界面槽位：0 输入、1 燃料、2 结果、3..=38 映射到背包 9..=44。
    fn click_furnace(&mut self, slot: i32, mode: i32) {
        if (3..=38).contains(&slot) {
            self.click(slot + 6, mode);
            return;
        }
        if !(0..=2).contains(&slot) { return; }
        let Some(mut furnace) = self.furnace.take() else { return; };
        match slot {
            0 | 1 => {
                let idx = slot as usize;
                match mode {
                    0 => Self::stack_click(&mut self.cursor, &mut furnace[idx]),
                    1 => {
                        if let Some(stack) = furnace[idx].take() {
                            if self.can_fit_stack(&stack) {
                                self.add_stack(&stack);
                            } else {
                                furnace[idx] = Some(stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
            2 => match mode {
                0 => {
                    if let Some(result) = furnace[2].take() {
                        let take = match &mut self.cursor {
                            None => { self.cursor = Some(result.clone()); true }
                            Some(c) => {
                                if LocalStack::same_kind(c, &result) && c.count + result.count <= 64 {
                                    c.count += result.count;
                                    true
                                } else { false }
                            }
                        };
                        if !take { furnace[2] = Some(result); }
                    }
                }
                1 => {
                    if let Some(result) = furnace[2].take() {
                        if self.can_fit_stack(&result) {
                            self.add_stack(&result);
                        } else {
                            furnace[2] = Some(result);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
        self.furnace = Some(furnace);
    }

    /// 关闭熔炉：输入/燃料/结果放回背包（放不下的留下并保持界面）；全部放回后清空进度。
    fn return_furnace(&mut self) {
        let Some(mut furnace) = self.furnace.take() else { return; };
        for slot in furnace.iter_mut() {
            if let Some(stack) = slot.take() {
                if self.can_fit_stack(&stack) {
                    self.add_stack(&stack);
                } else {
                    *slot = Some(stack);
                }
            }
        }
        if furnace.iter().all(|c| c.is_none()) {
            self.furnace_burn = 0;
            self.furnace_burn_total = 0;
            self.furnace_cook = 0;
            self.furnace_cook_total = 0;
        } else {
            self.furnace = Some(furnace);
        }
    }

    /// 推进熔炉一 tick：燃烧燃料、累计烹饪进度并在完成时产出结果。
    fn tick_furnace(&mut self, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        let Some(mut furnace) = self.furnace.take() else { return; };
        let lit = if self.furnace_burn > 0 {
            self.furnace_burn -= 1;
            true
        } else { false };
        let input_item = furnace[0].as_ref().map(|s| s.item.clone());
        let recipe_result = input_item.as_deref().and_then(|name| recipes.smelt_at(name, self.furnace_kind))
            .map(|r| (r.result.clone(), r.count, r.cooking_time));
        let can_cook = match &recipe_result {
            Some((item, count, _)) => match &furnace[2] {
                None => true,
                Some(out) => out.item == *item && out.count + count <= 64,
            },
            None => false,
        };
        let fuel_ticks = furnace[1].as_ref().map(|s| craft::cooking_fuel_ticks(&s.item)).unwrap_or(0);
        let mut burning = lit;
        if (lit || (fuel_ticks > 0 && input_item.is_some())) && can_cook {
            if !lit && fuel_ticks > 0 && input_item.is_some() {
                let remainder = match furnace[1].as_ref().map(|s| s.item.as_str()) {
                    Some("minecraft:lava_bucket") => Some("minecraft:bucket".to_string()),
                    _ => None,
                };
                if let Some(f) = furnace[1].as_mut() {
                    f.count -= 1;
                    if f.count <= 0 {
                        furnace[1] = remainder.map(|item| LocalStack { state: state_of(&item), item, count: 1, ..Default::default()});
                    }
                }
                self.furnace_burn = fuel_ticks;
                self.furnace_burn_total = fuel_ticks;
                burning = true;
            }
            if burning {
                self.furnace_cook_total = recipe_result.as_ref().map(|r| r.2).unwrap_or(self.furnace_cook_total);
                self.furnace_cook += 1;
                if let Some((item, count, time)) = &recipe_result {
                    if self.furnace_cook >= *time {
                        self.furnace_cook = 0;
                        match furnace[2].as_mut() {
                            Some(out) => out.count += *count,
                            None => furnace[2] = Some(LocalStack { state: state_of(item), item: item.clone(), count: *count, ..Default::default()}),
                        }
                        if input_item.as_deref() == Some("minecraft:wet_sponge")
                            && furnace[1].as_ref().map(|s| s.item.as_str()) == Some("minecraft:bucket")
                        {
                            furnace[1] = Some(LocalStack { state: state_of("minecraft:water_bucket"), item: "minecraft:water_bucket".to_string(), count: 1, ..Default::default()});
                        }
                        if let Some(inp) = furnace[0].as_mut() {
                            inp.count -= 1;
                            if inp.count <= 0 { furnace[0] = None; }
                        }
                    }
                }
            } else {
                self.furnace_cook = 0;
            }
        } else if self.furnace_burn <= 0 {
            self.furnace_cook = (self.furnace_cook - 2).max(0);
        } else {
            self.furnace_cook = 0;
        }
        self.furnace = Some(furnace);
    }

    /// 关闭界面时把光标物品放回背包（放不下的留在光标上）。
    fn chest_open(&self) -> bool { self.chest.is_some() }

    /// 打开箱子（先退回当前合成格/工作台/熔炉里的物品，仍需保持原界面时放弃打开）。
    fn open_chest(&mut self, contents: Vec<Option<LocalStack>>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.chest.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        let mut slots = contents;
        while slots.len() < 27 { slots.push(None); }
        slots.truncate(27);
        self.chest = Some(slots);
        self.chest_menu = 2;
        self.chest_title = "container.chest".to_string();
    }

    /// 打开发射器/投掷器（3x3 容器，menu 6；先退回当前合成格/工作台/熔炉里的物品）。
    fn open_dispenser(&mut self, contents: Vec<Option<LocalStack>>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32, title: &str) {
        if self.chest.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        let mut slots = contents;
        slots.truncate(9);
        while slots.len() < 9 { slots.push(None); }
        self.chest = Some(slots);
        self.chest_menu = 6;
        self.chest_title = title.to_string();
    }

    /// 打开漏斗（5 槽容器，menu 17；先退回当前合成格/工作台/熔炉里的物品）。
    fn open_hopper(&mut self, contents: Vec<Option<LocalStack>>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.chest.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        let mut slots = contents;
        slots.truncate(5);
        while slots.len() < 5 { slots.push(None); }
        self.chest = Some(slots);
        self.chest_menu = 17;
        self.chest_title = "container.hopper".to_string();
    }

    /// 打开潜影盒（27 槽容器，menu 21；先退回当前合成格/工作台/熔炉里的物品）。
    fn open_shulker(&mut self, contents: Vec<Option<LocalStack>>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.chest.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        let mut slots = contents;
        slots.truncate(27);
        while slots.len() < 27 { slots.push(None); }
        self.chest = Some(slots);
        self.chest_menu = 21;
        self.chest_title = "container.shulkerBox".to_string();
    }

    /// 打开末影箱（27 槽容器，menu 2；标题 container.enderchest）。
    fn open_ender_chest(&mut self, contents: Vec<Option<LocalStack>>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) {
        if self.chest.is_some() || self.anvil.is_some() || self.enchanting.is_some() || self.grindstone.is_some() || self.brewing.is_some() || self.beacon_open() || self.loom.is_some() { return; }
        if self.table.is_some() {
            self.return_table(recipes, state_of);
            if self.table.is_some() { return; }
        } else {
            self.return_craft(recipes, state_of);
        }
        self.return_furnace();
        if self.furnace.is_some() { return; }
        let mut slots = contents;
        slots.truncate(27);
        while slots.len() < 27 { slots.push(None); }
        self.chest = Some(slots);
        self.chest_menu = 2;
        self.chest_title = "container.enderchest".to_string();
    }

    /// 箱子/发射器界面槽位：容器格在前，其后 36 格映射到背包 9..=44。
    fn click_chest(&mut self, slot: i32, mode: i32) {
        let Some(len) = self.chest.as_ref().map(|c| c.len() as i32) else { return; };
        if slot >= len && slot < len + 36 {
            self.click(slot - len + 9, mode);
            return;
        }
        if slot < 0 || slot >= len { return; }
        let Some(mut chest) = self.chest.take() else { return; };
        let idx = slot as usize;
        match mode {
            0 => Self::stack_click(&mut self.cursor, &mut chest[idx]),
            1 => {
                if let Some(stack) = chest[idx].take() {
                    if self.can_fit_stack(&stack) {
                        self.add_stack(&stack);
                    } else {
                        chest[idx] = Some(stack);
                    }
                }
            }
            _ => {}
        }
        self.chest = Some(chest);
    }

    /// 关闭箱子界面时取走内容，由单机循环存回该位置的箱子。
    fn take_chest(&mut self) -> Option<Vec<Option<LocalStack>>> { self.chest.take() }

    /// 关闭界面时把光标物品放回背包（放不下的留在光标上）。
    fn return_cursor(&mut self) {
        let Some(mut c) = self.cursor.take() else { return; };
        for i in 9..=44 {
            if c.count == 0 { break; }
            if let Some(s) = &mut self.slots[i] {
                if LocalStack::same_kind(s, &c) && s.count < 64 {
                    let moved = (64 - s.count).min(c.count);
                    s.count += moved;
                    c.count -= moved;
                }
            }
        }
        for i in 9..=44 {
            if c.count == 0 { break; }
            if self.slots[i].is_none() {
                self.slots[i] = Some(LocalStack { item: c.item.clone(), state: c.state, count: c.count, damage: c.damage, components: c.components.clone(), ..Default::default() });
                c.count = 0;
            }
        }
        if c.count > 0 { self.cursor = Some(c); }
    }

    /// 把物品放入背包（先合并同类堆，再找空槽：主背包 9..=35 后快捷栏 36..=44）。
    fn add(&mut self, item: &str, state: u32, count: i32) -> i32 {
        self.add_with_damage(item, state, count, 0)
    }

    /// 同 add，但合并时要求工具伤害相同并把伤害保留到新堆中（死亡掉落的工具）。
    fn add_with_damage(&mut self, item: &str, state: u32, count: i32, damage: i32) -> i32 {
        let stack = LocalStack { item: item.to_string(), state, count, damage, ..Default::default() };
        self.add_stack(&stack)
    }

    /// 按完整物品堆（含伤害与组件）合并/放入背包，返回放不下的数量。
    fn add_stack(&mut self, stack: &LocalStack) -> i32 {
        let mut left = stack.count;
        for i in 9..=44 {
            if left <= 0 { break; }
            if let Some(s) = &mut self.slots[i] {
                if LocalStack::same_kind(s, stack) && s.count < 64 {
                    let moved = (64 - s.count).min(left);
                    s.count += moved;
                    left -= moved;
                }
            }
        }
        for i in (36..=44).chain(9..=35) {
            if left <= 0 { break; }
            if self.slots[i].is_none() {
                let moved = left.min(64);
                self.slots[i] = Some(LocalStack { count: moved, ..stack.clone() });
                left -= moved;
            }
        }
        left
    }
}

/// 统计 26.4 附魔台周围有效书架数量（书架位于台座 ±2 水平、0..=1 高度；书架与台座之间的方块可替换）。
fn local_bookshelf_power(world: &xycl_game::world::World, table: &xycl_render::blockstate::BlockStateTable, pos: [i32; 3]) -> i32 {
    let mut count = 0;
    for dy in 0..=1 {
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() != 2 && dz.abs() != 2 { continue; }
                let (sx, sy, sz) = (pos[0] + dx, pos[1] + dy, pos[2] + dz);
                if table.block_name(world.block_state(sx, sy, sz)) != Some("minecraft:bookshelf") { continue; }
                let gap_name = table.block_name(world.block_state(pos[0] + dx / 2, sy, pos[2] + dz / 2));
                if gap_name.map(enchant::is_replaceable).unwrap_or(false) {
                    count += 1;
                }
            }
        }
    }
    count
}


/// 26.4 信标底座方块（#minecraft:beacon_base_blocks）。
fn local_beacon_base(name: &str) -> bool {
    matches!(name, "minecraft:iron_block" | "minecraft:gold_block" | "minecraft:diamond_block" | "minecraft:emerald_block" | "minecraft:netherite_block")
}

/// 26.4 信标支付物品（#minecraft:beacon_payment_items）。
fn local_beacon_payment(item: &str) -> bool {
    matches!(item, "minecraft:iron_ingot" | "minecraft:gold_ingot" | "minecraft:diamond" | "minecraft:emerald" | "minecraft:netherite_ingot")
}

/// 26.4 BeaconBlockEntity.updateBase：从 y-1 起每层 (2*step+1)^2 都必须是底座方块。
fn local_beacon_levels(world: &xycl_game::world::World, table: &xycl_render::blockstate::BlockStateTable, pos: [i32; 3]) -> i32 {
    let mut levels = 0;
    for step in 1..=4i32 {
        let ly = pos[1] - step;
        if ly < -64 { break; }
        let mut ok = true;
        'layer: for lx in (pos[0] - step)..=(pos[0] + step) {
            for lz in (pos[2] - step)..=(pos[2] + step) {
                if !table.block_name(world.block_state(lx, ly, lz)).map(local_beacon_base).unwrap_or(false) {
                    ok = false;
                    break 'layer;
                }
            }
        }
        if !ok { break; }
        levels = step;
    }
    levels
}

/// 26.4 BeaconBlockEntity 光束判定：信标上方直到世界顶都必须可透光（lightDampening < 15 或基岩）。
fn local_beacon_beam_clear(world: &xycl_game::world::World, table: &xycl_render::blockstate::BlockStateTable, solids: &[bool], pos: [i32; 3]) -> bool {
    for y in (pos[1] + 1)..=319 {
        let state = world.block_state(pos[0], y, pos[2]);
        if local_light_props(state, table, solids).0 >= 15 && table.block_name(state) != Some("minecraft:bedrock") {
            return false;
        }
    }
    true
}

/// 信标有效层级：光束被遮挡时层级按 0 处理（原版此时不应用效果）。
fn local_beacon_active_levels(world: &xycl_game::world::World, table: &xycl_render::blockstate::BlockStateTable, solids: &[bool], pos: [i32; 3]) -> i32 {
    if local_beacon_beam_clear(world, table, solids, pos) { local_beacon_levels(world, table, pos) } else { 0 }
}

/// 信标效果所需层级（0 = 无效果；未知或不可选效果返回 i32::MAX）。
fn local_beacon_required(effect: Option<i32>) -> i32 {
    match effect {
        None => 0,
        Some(id) => match xycl_game::builtin::mob_effect_name(id as u32) {
            Some("minecraft:speed") | Some("minecraft:haste") => 1,
            Some("minecraft:resistance") | Some("minecraft:jump_boost") => 2,
            Some("minecraft:strength") => 3,
            Some("minecraft:regeneration") => 4,
            _ => i32::MAX,
        },
    }
}

/// 26.4 BeaconBlockEntity.validateEffects。
fn local_beacon_valid(primary: Option<i32>, secondary: Option<i32>, levels: i32) -> bool {
    if secondary.is_some() && levels < 4 { return false; }
    let primary_level = local_beacon_required(primary);
    let secondary_level = local_beacon_required(secondary);
    if primary_level == i32::MAX || secondary_level == i32::MAX { return false; }
    if primary_level > levels || secondary_level > levels { return false; }
    if primary_level >= 4 { return false; }
    secondary_level == 0 || secondary_level >= 4 || primary == secondary
}

/// 26.4 BeaconBlockEntity.applyEffects：每 80 刻给范围内玩家施加主效果与（4 级且不同时）次要效果。
fn local_beacon_apply(effects: &mut Vec<(String, i32, i32)>, primary: Option<i32>, secondary: Option<i32>, levels: i32, beacon: [i32; 3], player: [f64; 3]) {
    let Some(primary) = primary else { return; };
    if levels <= 0 { return; }
    let range = (levels * 10 + 10) as f64;
    if player[0] < beacon[0] as f64 - range || player[0] > beacon[0] as f64 + 1.0 + range
        || player[2] < beacon[2] as f64 - range || player[2] > beacon[2] as f64 + 1.0 + range
        || player[1] < beacon[1] as f64 - range || player[1] > beacon[1] as f64 + 1.0 + range + 384.0 {
        return;
    }
    let duration = (9 + levels * 2) * 20;
    let base_amp = if levels >= 4 && secondary == Some(primary) { 1 } else { 0 };
    if let Some(name) = xycl_game::builtin::mob_effect_name(primary as u32) {
        potion::apply(effects, name.strip_prefix("minecraft:").unwrap_or(name), base_amp, duration);
    }
    if levels >= 4 && secondary.is_some() && secondary != Some(primary) {
        if let Some(name) = secondary.and_then(|id| xycl_game::builtin::mob_effect_name(id as u32)) {
            potion::apply(effects, name.strip_prefix("minecraft:").unwrap_or(name), 0, duration);
        }
    }
}


fn local_grindstone_is_curse(id: &str) -> bool {
    id == "minecraft:binding_curse" || id == "minecraft:vanishing_curse"
}

fn local_grindstone_input_ok(stack: &LocalStack) -> bool {
    local_tool_max_damage(&stack.item).is_some() || !stack.components.enchantments.is_empty()
}

/// 26.4 GrindstoneMenu.computeResult（简化：两件合并仅支持可损坏的同名工具）。
fn local_grindstone_result(input: Option<&LocalStack>, additional: Option<&LocalStack>, state_of: &dyn Fn(&str) -> u32) -> Option<LocalStack> {
    if input.is_none() && additional.is_none() { return None; }
    if input.map_or(false, |s| s.count > 1) || additional.map_or(false, |s| s.count > 1) { return None; }
    let merged = match (input, additional) {
        (Some(a), Some(b)) => {
            if a.item != b.item { return None; }
            let max = local_tool_max_damage(&a.item)?;
            if max <= 1 { return None; }
            let remaining1 = (max - a.damage.max(0)).max(0);
            let remaining2 = (max - b.damage.max(0)).max(0);
            let remaining = (remaining1 + remaining2 + max * 5 / 100).min(max);
            let mut result = a.clone();
            result.count = 1;
            result.damage = max - remaining;
            let mut curses: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
            for (id, level) in a.components.enchantments.iter().chain(b.components.enchantments.iter()) {
                if local_grindstone_is_curse(id) {
                    let slot = curses.entry(id.clone()).or_insert(0);
                    *slot = (*slot).max(*level);
                }
            }
            result.components.enchantments = curses.into_iter().collect();
            result
        }
        (Some(a), None) | (None, Some(a)) => {
            if a.components.enchantments.is_empty() { return None; }
            let mut result = a.clone();
            result.count = 1;
            result.components.enchantments = a.components.enchantments.iter()
                .filter(|(id, _)| local_grindstone_is_curse(id))
                .cloned()
                .collect();
            result
        }
        (None, None) => return None,
    };
    let mut result = merged;
    if result.item == "minecraft:enchanted_book" && result.components.enchantments.is_empty() {
        result.item = "minecraft:book".to_string();
        result.state = state_of("minecraft:book");
    }
    Some(result)
}

/// 取走砂轮结果时按被移除的非法附魔最低花费奖励经验：ceil(S/2) + rand(0..ceil(S/2))。
fn local_grindstone_xp(input: Option<&LocalStack>, additional: Option<&LocalStack>, seed: i64) -> i64 {
    let mut amount: i64 = 0;
    for stack in [input, additional].into_iter().flatten() {
        for (id, level) in &stack.components.enchantments {
            if local_grindstone_is_curse(id) { continue; }
            if let Some(def) = enchant::find(id) {
                amount += (def.min_base + def.min_per * (*level - 1).max(0)).max(0) as i64;
            }
        }
    }
    if amount <= 0 { return 0; }
    let half = (amount + 1) / 2;
    let rolled = ((seed as u64).wrapping_mul(6364136223846793005).wrapping_add(0x9E3779B97F4A7C15) >> 33) as i64 % half.max(1);
    half + rolled
}

/// Serialize the single-player loom menu for the iOS pattern picker (same shape as `loom_list_json`).
fn local_loom_list_json(inventory: &LocalInventory) -> String {
    let Some(screen) = inventory.loom.as_ref() else {
        return serde_json::json!({
            "container": -1, "menu": 19, "selected": -1,
            "hasBanner": false, "hasDye": false, "hasPattern": false, "patterns": [],
        }).to_string();
    };
    let present = |i: usize| screen.get(i).and_then(|s| s.as_ref()).is_some_and(|st| st.count > 0);
    let patterns: Vec<serde_json::Value> = inventory.loom_patterns.iter().enumerate().map(|(button, pattern)| {
        serde_json::json!({
            "button": button,
            "id": format!("minecraft:{pattern}"),
            "name": loom::pattern_title(pattern),
        })
    }).collect();
    serde_json::json!({
        "container": 0, "menu": 19, "selected": inventory.loom_selected,
        "hasBanner": present(0), "hasDye": present(1), "hasPattern": present(2),
        "patterns": patterns,
    }).to_string()
}

fn local_screen_snapshot(inv: &LocalInventory) -> (Option<ContainerScreen>, Option<(String, String, i32)>) {
    let mut slots = Vec::new();
    let mut menu = -1;
    let mut properties = Vec::new();
    let (title, count, craft_width) = if let Some(chest) = &inv.chest {
        for (i, s) in chest.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i as i32 + chest.len() as i32 - 9) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = inv.chest_menu;
        (inv.chest_title.as_str(), chest.len() + 36, 0)
    } else if let Some(furnace) = &inv.furnace {
        for (i, s) in furnace.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 6) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = match inv.furnace_kind {
            craft::CookingStation::BlastFurnace => 11,
            craft::CookingStation::Smoker => 23,
            craft::CookingStation::Furnace => 15,
            craft::CookingStation::Campfire => 15,
        };
        properties = vec![
            (0, inv.furnace_burn as i16),
            (1, inv.furnace_burn_total as i16),
            (2, inv.furnace_cook as i16),
            (3, inv.furnace_cook_total as i16),
        ];
        let title = match inv.furnace_kind {
            craft::CookingStation::BlastFurnace => "container.blast_furnace",
            craft::CookingStation::Smoker => "container.smoker",
            craft::CookingStation::Furnace => "container.furnace",
            craft::CookingStation::Campfire => "container.campfire",
        };
        (title, furnace.len() + 36, 0)
    } else if let Some(cutter) = &inv.stonecutter {
        for (i, s) in cutter.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 7) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 25;
        properties = vec![(0, inv.stonecutter_selected as i16)];
        ("container.stonecutter", cutter.len() + 36, 0)
    } else if let Some(smith) = &inv.smithing {
        for (i, s) in smith.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 5) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 22;
        ("container.smithing", smith.len() + 36, 0)
    } else if let Some(crafter) = &inv.crafter {
        for (i, s) in crafter.iter().enumerate().take(9) {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        if let Some(st) = &crafter[9] {
            slots.push((45, st.item.clone(), st.item.clone(), st.count));
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 7;
        for (i, disabled) in inv.crafter_disabled.iter().enumerate() {
            properties.push((i as i16, if *disabled { 1 } else { 0 }));
        }
        properties.push((9, 0));
        ("container.crafter", 46, 0)
    } else if let Some(anvil) = &inv.anvil {
        for (i, s) in anvil.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 6) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 9;
        ("container.anvil", anvil.len() + 36, 0)
    } else if let Some(enchanting) = &inv.enchanting {
        for (i, s) in enchanting.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 7) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 14;
        properties = vec![
            (0, inv.enchanting_costs[0] as i16),
            (1, inv.enchanting_costs[1] as i16),
            (2, inv.enchanting_costs[2] as i16),
        ];
        ("container.enchant", enchanting.len() + 36, 0)
    } else if let Some(grindstone) = &inv.grindstone {
        for (i, s) in grindstone.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 6) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 16;
        ("container.grindstone_title", grindstone.len() + 36, 0)
    } else if let Some(brewing) = &inv.brewing {
        for (i, s) in brewing.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 5) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 12;
        properties = vec![
            (0, inv.brew_time as i16),
            (1, inv.brew_fuel as i16),
            (2, inv.brew_total as i16),
            (3, inv.brew_fuel_total as i16),
        ];
        ("container.brewing", brewing.len() + 36, 0)
    } else if let Some(beacon) = &inv.beacon {
        for (i, s) in beacon.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 8) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 10;
        properties = vec![
            (0, inv.beacon_levels.clamp(0, 4) as i16),
            (1, inv.beacon_primary.map(|id| (id + 1).min(i16::MAX as i32) as i16).unwrap_or(0)),
            (2, inv.beacon_secondary.map(|id| (id + 1).min(i16::MAX as i32) as i16).unwrap_or(0)),
        ];
        ("container.beacon", 37, 0)
    } else if let Some(loom_screen) = &inv.loom {
        for (i, s) in loom_screen.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 5) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 19;
        properties = vec![(0, inv.loom_selected as i16)];
        ("container.loom", 40, 0)
    } else if let Some(cartography) = &inv.cartography {
        for (i, s) in cartography.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i - 6) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        menu = 24;
        ("container.cartography_table", 3 + 36, 0)
    } else if let Some(lectern_screen) = &inv.lectern {
        if let Some(st) = &lectern_screen.book {
            slots.push((0, st.item.clone(), st.item.clone(), st.count));
        }
        menu = 18;
        properties = vec![(0, lectern_screen.page as i16)];
        ("container.lectern", 1, 0)
    } else if let Some(table) = &inv.table {
        for (i, s) in table.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        for (i, s) in inv.slots.iter().enumerate().skip(9).take(36) {
            if let Some(st) = s {
                slots.push(((i + 1) as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        ("container.crafting", table.len() + 36, 3)
    } else {
        for (i, s) in inv.slots.iter().enumerate() {
            if let Some(st) = s {
                slots.push((i as i32, st.item.clone(), st.item.clone(), st.count));
            }
        }
        ("container.inventory", inv.slots.len(), 2)
    };
    (
        Some(ContainerScreen { id: 0, title: title.to_string(), count, slots, menu, properties, local: true, craft_width, columns: 0 }),
        inv.cursor.as_ref().map(|c| (c.item.clone(), c.item.clone(), c.count)),
    )
}

/// 待发送的聊天/命令文本（UI 线程写入，游戏线程发送）。
static CHAT_QUEUE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Pending edited sign lines submitted from the host UI, sent on the next loop tick.
static SIGN_QUEUE: Mutex<Option<[String; 4]>> = Mutex::new(None);
/// Set when the host cancelled the sign editor; clears the pending editor without sending.
static SIGN_CANCEL: AtomicBool = AtomicBool::new(false);

/// 待应用的快捷栏选择（UI 线程写入，游戏线程处理）。
static SLOT_QUEUE: Mutex<Option<i32>> = Mutex::new(None);

/// 待发送的容器点击：(slot, button, mode)。UI 线程写入，游戏线程发送。
static CLICK_QUEUE: Mutex<Vec<(i32, i32, i32)>> = Mutex::new(Vec::new());

/// 容器站台操作请求（铁砧改名、附魔/讲台按钮、信标效果）。
enum ContainerAction {
    Button(i32),
    Rename(String),
    Beacon { primary: Option<i32>, secondary: Option<i32> },
    SlotState { slot: i32, enabled: bool },
}
static CONTAINER_QUEUE: Mutex<Vec<ContainerAction>> = Mutex::new(Vec::new());

/// 配方书操作请求（UI 线程写入，游戏线程发送）。
enum RecipeAction {
    Place { id: i32, make_all: bool },
    Settings { book_type: i32, open: bool, filtering: bool },
}
static RECIPE_QUEUE: Mutex<Vec<RecipeAction>> = Mutex::new(Vec::new());

/// 已解锁配方的 JSON 缓存；客户端配方版本变化时由游戏线程重建。
static RECIPE_CACHE: Mutex<String> = Mutex::new(String::new());

/// 商人交易操作请求：UI 线程写入交易序号，游戏线程发送 SelectTrade。
static TRADE_QUEUE: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// 当前村民交易列表的 JSON 缓存；客户端交易版本变化时由游戏线程重建。
static TRADE_CACHE: Mutex<String> = Mutex::new(String::new());

/// Advancement screen requests from the host UI: open on a tab or close the screen.
enum AdvancementAction {
    Open(String),
    Close,
}
static ADVANCEMENT_QUEUE: Mutex<Vec<AdvancementAction>> = Mutex::new(Vec::new());

/// Advancement definitions and progress JSON cache; rebuilt when the client revision changes.
static ADVANCEMENT_CACHE: Mutex<String> = Mutex::new(String::new());

/// JSON cache for the filled map held in the main hand.
static MAP_CACHE: Mutex<String> = Mutex::new(String::new());

/// Dialog requests from the host UI.
enum DialogAction {
    Click(usize),
    Cancel,
    Input(String, String),
}
static DIALOG_QUEUE: Mutex<Vec<DialogAction>> = Mutex::new(Vec::new());

/// JSON cache for the dialog currently on screen; rebuilt when the client dialog revision changes.
static DIALOG_CACHE: Mutex<String> = Mutex::new(String::new());

/// Latest chat input text from the host UI; only the newest request is sent.
static COMMAND_QUEUE: Mutex<Option<String>> = Mutex::new(None);

/// JSON cache for the latest command suggestions; rebuilt when the client revision changes.
static COMMAND_CACHE: Mutex<String> = Mutex::new(String::new());

/// JSON cache for the open stonecutter menu (filtered recipe list); rebuilt when the
/// screen, input item, selected recipe or recipe tables change.
static STONECUTTER_CACHE: Mutex<String> = Mutex::new(String::new());

/// JSON cache for the open loom menu (selectable banner patterns); rebuilt when the
/// container, selected pattern or resolved pattern list changes.
static LOOM_CACHE: Mutex<String> = Mutex::new(String::new());

/// Transaction id for ServerboundCommandSuggestionPacket.
static COMMAND_REQUEST_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

/// 请求关闭当前打开的服务器容器（UI 线程置位，游戏线程处理）。
static CLOSE_SCREEN: AtomicBool = AtomicBool::new(false);

fn cstring(text: String) -> *mut c_char {
    CString::new(text)
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

fn set_error(message: String) {
    if let Ok(mut s) = STATUS.lock() {
        s.error = Some(message);
    }
}

fn status_with<F: FnOnce(&mut Status)>(f: F) {
    if let Ok(mut s) = STATUS.lock() {
        f(&mut s);
    }
}

/// 当前屏幕快照：打开的服务器容器，或未打开容器时的玩家背包（container 0 编号）。
fn screen_snapshot(client: &xycl_game::GameClient) -> (Option<ContainerScreen>, Option<(String, String, i32)>) {
    let stack_entry = |slot: i32, st: &xycl_game::items::ItemStack| (
        slot,
        st.item_id_name().unwrap_or("minecraft:air").to_string(),
        st.display_name().unwrap_or("item").to_string(),
        st.count,
    );
    let cursor = {
        let c = client.cursor_item();
        if c.is_empty() { None } else { Some((c.item_id_name().unwrap_or("minecraft:air").to_string(), c.display_name().unwrap_or("item").to_string(), c.count)) }
    };
    let screen = if let Some(open) = client.open_container() {
        let slots = open.slots.iter().enumerate().filter(|(_, st)| !st.is_empty()).map(|(i, st)| stack_entry(i as i32, st)).collect();
        let mut properties: Vec<(i16, i16)> = open.properties.iter().map(|(k, v)| (*k, *v)).collect();
        properties.sort_unstable();
        let craft_width = if open.menu_type == 13 { 3 } else { 0 };
        Some(ContainerScreen { id: open.id, title: open.title.clone(), count: open.slots.len(), slots, menu: open.menu_type, properties, local: false, craft_width, columns: open.columns })
    } else {
        let mut slots = Vec::new();
        for inv in 0..=40 {
            if let Some(st) = client.inventory_item(inv) {
                if !st.is_empty() {
                    if let Some(slot) = xycl_game::GameClient::inventory_to_container_slot(inv) {
                        slots.push(stack_entry(slot, st));
                    }
                }
            }
        }
        Some(ContainerScreen { id: 0, title: "container.inventory".into(), count: 46, slots, menu: -1, properties: Vec::new(), local: false, craft_width: 0, columns: 0 })
    };
    (screen, cursor)
}

/// Resolve a slot display to the representative result item and count.
fn recipe_slot_item(display: &xycl_game::recipe::SlotDisplay) -> Option<(i32, i32)> {
    use xycl_game::recipe::{ItemHolderSet, SlotDisplay};
    match display {
        SlotDisplay::Item(id) => Some((*id, 1)),
        SlotDisplay::ItemStack { item_id, count } => Some((*item_id, (*count).max(1))),
        SlotDisplay::Tag(ItemHolderSet::Ids(ids)) => ids.first().map(|id| (*id, 1)),
        SlotDisplay::WithAnyPotion(inner) | SlotDisplay::OnlyWithComponent { source: inner, .. } => recipe_slot_item(inner),
        SlotDisplay::Dyed { target, .. } => recipe_slot_item(target),
        SlotDisplay::SmithingTrim { base, .. } => recipe_slot_item(base),
        SlotDisplay::WithRemainder { input, .. } => recipe_slot_item(input),
        SlotDisplay::Composite(parts) => parts.iter().find_map(recipe_slot_item),
        _ => None,
    }
}

fn friendly_item_name(id: &str) -> String {
    id.strip_prefix("minecraft:").unwrap_or(id).replace('_', " ")
}

/// 解析 `/tp` 坐标：支持绝对小数与 `~`/`~偏移`。
fn parse_local_coord(token: &str, current: f64) -> Option<f64> {
    if token == "~" { return Some(current); }
    if let Some(rest) = token.strip_prefix('~') {
        if rest.is_empty() { return Some(current); }
        return rest.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| current + v);
    }
    token.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// 解析单机 `/summon <生物> [x y z]`，只接受本地模拟支持的生物（`mobs::MOB_IDS` 与 `HOSTILE_IDS`）。
/// 省略坐标时使用 `origin`（玩家脚下）；坐标支持 `~` 偏移并限制在世界边界与建筑高度内。
fn parse_local_summon(text: &str, origin: [f64; 3]) -> Result<(i32, [f64; 3]), String> {
    let mut parts = text.split_whitespace();
    let Some(raw) = parts.next() else { return Err("用法: /summon <生物> [x y z]".to_string()); };
    let name = if raw.contains(':') { raw.to_string() } else { format!("minecraft:{raw}") };
    let allowed = xycl_game::mobs::MOB_IDS.iter().chain(xycl_game::mobs::HOSTILE_IDS.iter()).any(|k| *k == name);
    let some_kind = if allowed { xycl_game::builtin::entity_type_id(&name) } else { None };
    let Some(kind) = some_kind else { return Err(format!("未知生物: {raw}")); };
    let coords: Vec<&str> = parts.collect();
    if coords.is_empty() {
        return Ok((kind as i32, origin));
    }
    if coords.len() != 3 { return Err("用法: /summon <生物> [x y z]".to_string()); }
    let Some(x) = parse_local_coord(coords[0], origin[0]) else { return Err("坐标必须是数字或 ~偏移".to_string()); };
    let Some(y) = parse_local_coord(coords[1], origin[1]) else { return Err("坐标必须是数字或 ~偏移".to_string()); };
    let Some(z) = parse_local_coord(coords[2], origin[2]) else { return Err("坐标必须是数字或 ~偏移".to_string()); };
    Ok((kind as i32, [x.clamp(-2.999e7, 2.999e7), y.clamp(-64.0, 320.0), z.clamp(-2.999e7, 2.999e7)]))
}

/// 解析单机 /weather clear|rain|thunder [秒数] 并直接应用（不发送网络包）。
fn parse_local_weather(text: &str, weather: &mut LocalWeatherSave) -> String {
    let mut parts = text.split_whitespace();
    let Some(raw) = parts.next() else { return "用法: /weather <clear|rain|thunder> [秒数]".to_string(); };
    let (kind, label) = match raw {
        "clear" => (0u8, "晴朗"),
        "rain" => (1, "下雨"),
        "thunder" => (2, "雷雨"),
        _ => return "用法: /weather <clear|rain|thunder> [秒数]".to_string(),
    };
    let duration = match parts.next() {
        Some(v) => match v.parse::<f64>() {
            Ok(n) if n.is_finite() && n > 0.0 => (n * 20.0).min(1_000_000.0),
            _ => return "持续时间必须是正数（秒）".to_string(),
        },
        None => match kind { 2 => 6000.0, 1 => 12000.0, _ => 24000.0 },
    };
    weather.kind = kind;
    // 与原版 /weather 一样立即生效，不再等待雨量逐刻过渡。
    weather.rain = if kind >= 1 { 1.0 } else { 0.0 };
    weather.thunder = if kind == 2 { 1.0 } else { 0.0 };
    weather.ticks = duration;
    format!("天气已设为{}，持续 {} 秒", label, (duration / 20.0).round() as i64)
}

/// 解析 `/spawnpoint [x y z]`：空参数返回 Ok(None) 表示查询，三坐标返回新重生点。
fn parse_local_spawnpoint(rest: &str, origin: [f64; 3]) -> Result<Option<[f64; 3]>, String> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.is_empty() { return Ok(None); }
    if parts.len() != 3 { return Err("用法: /spawnpoint [x y z]".to_string()); }
    let (Some(x), Some(y), Some(z)) = (
        parse_local_coord(parts[0], origin[0]),
        parse_local_coord(parts[1], origin[1]),
        parse_local_coord(parts[2], origin[2]),
    ) else { return Err("坐标必须是数字或 ~偏移".to_string()); };
    Ok(Some([x.clamp(-2.999e7, 2.999e7), y.clamp(-64.0, 320.0), z.clamp(-2.999e7, 2.999e7)]))
}

/// 解析 `/setblock` 或 `/fill` 的三个方块坐标：先按 `/tp` 规则解析（`~` 相对玩家位置），
/// 再向下取整并夹在 26.4 的世界边界与建筑高度（y -64..=319）内。
fn parse_local_block_coords(parts: &[&str], origin: [f64; 3]) -> Result<[i32; 3], String> {
    if parts.len() != 3 { return Err("坐标必须是数字或 ~偏移".to_string()); }
    let (Some(x), Some(y), Some(z)) = (
        parse_local_coord(parts[0], origin[0]),
        parse_local_coord(parts[1], origin[1]),
        parse_local_coord(parts[2], origin[2]),
    ) else { return Err("坐标必须是数字或 ~偏移".to_string()); };
    Ok([
        x.floor().clamp(-29_999_999.0, 29_999_999.0) as i32,
        y.floor().clamp(-64.0, 319.0) as i32,
        z.floor().clamp(-29_999_999.0, 29_999_999.0) as i32,
    ])
}

/// 本地方块名解析：短名补 `minecraft:`，必须存在于 26.4 方块状态表。
fn local_block_id(table: &xycl_render::blockstate::BlockStateTable, raw: &str) -> Result<u32, String> {
    let lower = raw.to_ascii_lowercase();
    let name = if lower.contains(':') { lower } else { format!("minecraft:{lower}") };
    table.find_state(&name, &[]).ok_or_else(|| format!("未知方块: {raw}"))
}

/// 批量合并保存编辑，避免 `/fill` 逐个 `record_edit` 的平方级扫描。
fn merge_local_edits(edits: &mut Vec<[i64; 4]>, changes: &[(i32, i32, i32, u32)]) {
    if changes.is_empty() { return; }
    let mut positions: std::collections::HashMap<[i64; 3], usize> = std::collections::HashMap::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        positions.insert([edit[0], edit[1], edit[2]], index);
    }
    for &(x, y, z, state) in changes {
        let key = [x as i64, y as i64, z as i64];
        if let Some(&index) = positions.get(&key) {
            edits[index][3] = state as i64;
        } else {
            positions.insert(key, edits.len());
            edits.push([key[0], key[1], key[2], state as i64]);
        }
    }
}

/// 单机 `/setblock <x> <y> <z> <方块>`：改本地已加载区块、记录存档编辑并重算光照。
fn local_setblock(
    rest: &str,
    origin: [f64; 3],
    table: &xycl_render::blockstate::BlockStateTable,
    world: &mut xycl_game::world::World,
    edits: &mut Vec<[i64; 4]>,
    solids: &[bool],
) -> String {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() != 4 { return "用法: /setblock <x> <y> <z> <方块>".to_string(); }
    let pos = match parse_local_block_coords(&parts[..3], origin) { Ok(p) => p, Err(e) => return e };
    let state = match local_block_id(table, parts[3]) { Ok(s) => s, Err(e) => return e };
    let state = if fire::is_fire(table.block_name(state).unwrap_or("minecraft:air")) {
        fire::placement_state(world, table, solids, pos).unwrap_or(state)
    } else { state };
    let changed = world.set_block_state(pos[0], pos[1], pos[2], state);
    if fire::is_fire(table.block_name(state).unwrap_or("minecraft:air")) {
        fire::schedule(world, pos, 35);
    }
    composter::schedule_if_level_seven(world, table, pos);
    record_edit(edits, pos[0], pos[1], pos[2], state);
    // 阳光探测器的信号强度来自旁路状态，/setblock 放置的探测器从 0 开始。
    world.daylight_power.remove(&pos);
    if changed {
        xycl_game::light::relight_region(world, pos[0] >> 4, pos[2] >> 4, 1, &|s| local_light_props(s, table, solids));
    }
    let _ = local_redstone_refresh(world, table, solids, edits, &[(pos[0], pos[1], pos[2])]);
    let name = table.block_name(state).unwrap_or("minecraft:air").trim_start_matches("minecraft:");
    format!("已将方块设为 {name} ({} {} {})", pos[0], pos[1], pos[2])
}

/// 单机 `/fill <x1> <y1> <z1> <x2> <y2> <z2> <方块>`：最多 4096 个方块，两角可任意顺序。
fn local_fill(
    rest: &str,
    origin: [f64; 3],
    table: &xycl_render::blockstate::BlockStateTable,
    world: &mut xycl_game::world::World,
    edits: &mut Vec<[i64; 4]>,
    solids: &[bool],
) -> String {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() != 7 { return "用法: /fill <x1> <y1> <z1> <x2> <y2> <z2> <方块>".to_string(); }
    let first = match parse_local_block_coords(&parts[..3], origin) { Ok(p) => p, Err(e) => return e };
    let second = match parse_local_block_coords(&parts[3..6], origin) { Ok(p) => p, Err(e) => return e };
    let state = match local_block_id(table, parts[6]) { Ok(s) => s, Err(e) => return e };
    let min_x = first[0].min(second[0]);
    let max_x = first[0].max(second[0]);
    let min_y = first[1].min(second[1]);
    let max_y = first[1].max(second[1]);
    let min_z = first[2].min(second[2]);
    let max_z = first[2].max(second[2]);
    const MAX_FILL_VOLUME: i64 = 4096;
    let volume = (max_x - min_x + 1) as i64 * (max_y - min_y + 1) as i64 * (max_z - min_z + 1) as i64;
    if volume > MAX_FILL_VOLUME {
        return format!("填充体积过大（{volume} 个方块，最多 {MAX_FILL_VOLUME}）");
    }
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::with_capacity(volume as usize);
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    let fire_fill = fire::is_fire(table.block_name(state).unwrap_or("minecraft:air"));
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let state = if fire_fill { fire::placement_state(world, table, solids, [x, y, z]).unwrap_or(state) } else { state };
                if world.set_block_state(x, y, z, state) {
                    let chunk = (x.div_euclid(16), z.div_euclid(16));
                    if !chunks.contains(&chunk) { chunks.push(chunk); }
                }
                if fire_fill {
                    fire::schedule(world, [x, y, z], 35);
                }
                composter::schedule_if_level_seven(world, table, [x, y, z]);
                changes.push((x, y, z, state));
            }
        }
    }
    merge_local_edits(edits, &changes);
    for &(x, y, z, _) in &changes {
        world.daylight_power.remove(&[x, y, z]);
    }
    for (cx, cz) in chunks {
        xycl_game::light::relight_region(world, cx, cz, 1, &|s| local_light_props(s, table, solids));
    }
    let seeds: Vec<(i32, i32, i32)> = changes.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
    let _ = local_redstone_refresh(world, table, solids, edits, &seeds);
    let name = table.block_name(state).unwrap_or("minecraft:air").trim_start_matches("minecraft:");
    format!("已填充 {volume} 个 {name} 方块")
}

/// 重新计算种子附近的红石线/红石灯，写入存档编辑并重算受影响区块光照。返回改变的坐标。
fn local_redstone_refresh(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    solid_states: &[bool],
    edits: &mut Vec<[i64; 4]>,
    seeds: &[(i32, i32, i32)],
) -> Vec<(i32, i32, i32)> {
    tripwire::neighbor_update(world, table, solid_states, seeds);
    let changes = redstone::update(world, table, seeds);
    if changes.is_empty() {
        return Vec::new();
    }
    merge_local_edits(edits, &changes);
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    for &(x, _, z, _) in &changes {
        let chunk = (x.div_euclid(16), z.div_euclid(16));
        if !chunks.contains(&chunk) {
            chunks.push(chunk);
        }
    }
    for (cx, cz) in chunks {
        xycl_game::light::relight_region(world, cx, cz, 1, &|s| local_light_props(s, table, solid_states));
    }
    changes.into_iter().map(|(x, y, z, _)| (x, y, z)).collect()
}

fn local_push_suggestions(
    entries: &mut Vec<(String, Option<String>)>,
    candidates: impl Iterator<Item = &'static str>,
    current: &str,
    limit: usize,
) {
    let typed = current.to_ascii_lowercase();
    for candidate in candidates {
        if entries.len() >= limit { break; }
        let short = candidate.strip_prefix("minecraft:").unwrap_or(candidate);
        if candidate.starts_with(&typed) || (!typed.contains(':') && short.starts_with(&typed)) {
            entries.push((candidate.to_string(), None));
        }
    }
}

/// 单机本地命令补全：只提示本地真正支持的命令与参数，start/length 是按去掉前导 / 后
/// 命令体的 UTF-16 偏移（与 iOS 宿主的 NSRange、以及在线 CommandSuggestions 一致）。
fn local_command_suggestions(text: &str) -> xycl_game::client::CommandSuggestions {
    use xycl_game::client::CommandSuggestions;
    let Some(body) = text.strip_prefix('/') else { return CommandSuggestions::default(); };
    let last_ws = body.char_indices().rev().find(|(_, c)| c.is_whitespace()).map(|(i, c)| (i, c.len_utf8()));
    let (start, current) = match last_ws {
        Some((i, len)) => (i + len, &body[i + len..]),
        None => (0, body),
    };
    let before = &body[..start];
    let tokens: Vec<&str> = before.split_whitespace().collect();
    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    if tokens.is_empty() {
        let commands = ["clear", "effect", "enchant", "fill", "gamerule", "gamemode", "give", "gm", "help", "kill", "setblock", "spawnpoint", "summon", "time", "tp", "weather", "xp"];
        for command in commands {
            if command.starts_with(&current.to_ascii_lowercase()) { entries.push((command.to_string(), None)); }
        }
    } else {
        let command = tokens[0];
        let arg_index = tokens.len() - 1;
        match command {
            "clear" if arg_index == 0 => {
                let items = xycl_game::builtin::ITEM_NAMES.iter().copied().filter(|name| *name != "minecraft:air");
                local_push_suggestions(&mut entries, items, current, 100);
            }
            "give" if arg_index == 0 => {
                let items = xycl_game::builtin::ITEM_NAMES.iter().copied().filter(|name| *name != "minecraft:air");
                local_push_suggestions(&mut entries, items, current, 100);
            }
            "summon" if arg_index == 0 => {
                let mobs = xycl_game::mobs::MOB_IDS.iter().chain(xycl_game::mobs::HOSTILE_IDS.iter()).copied();
                local_push_suggestions(&mut entries, mobs, current, 100);
            }
            "weather" if arg_index == 0 => {
                local_push_suggestions(&mut entries, ["clear", "rain", "thunder"].iter().copied(), current, 8);
            }
            "time" if arg_index == 0 => {
                local_push_suggestions(&mut entries, ["set", "add"].iter().copied(), current, 8);
            }
            "time" if arg_index == 1 && tokens.get(1) == Some(&"set") => {
                local_push_suggestions(&mut entries, ["day", "noon", "night", "midnight"].iter().copied(), current, 8);
            }
            "gamemode" | "gm" if arg_index == 0 => {
                local_push_suggestions(&mut entries, ["survival", "creative"].iter().copied(), current, 8);
            }
            "xp" if arg_index == 0 => {
                local_push_suggestions(&mut entries, ["query", "set"].iter().copied(), current, 8);
            }
            "effect" if arg_index == 0 => {
                local_push_suggestions(&mut entries, ["clear", "give"].iter().copied(), current, 8);
            }
            "effect" if arg_index == 1 && matches!(tokens.get(1), Some(&"give") | Some(&"clear")) => {
                let names = xycl_game::builtin::MOB_EFFECT_NAMES.iter().copied();
                local_push_suggestions(&mut entries, names, current, 100);
            }
            "enchant" if arg_index == 0 => {
                local_push_suggestions(&mut entries, enchant::ids(), current, 100);
            }
            "gamerule" if arg_index == 0 => {
                local_push_suggestions(&mut entries, LOCAL_GAMERULES.iter().copied(), current, 16);
            }
            "gamerule" if arg_index == 1 => {
                local_push_suggestions(&mut entries, ["true", "false"].iter().copied(), current, 8);
            }
            "setblock" if arg_index == 3 => {
                let blocks = xycl_render::blockstate::BlockStateTable::load().block_names();
                local_push_suggestions(&mut entries, blocks, current, 100);
            }
            "fill" if arg_index == 6 => {
                let blocks = xycl_render::blockstate::BlockStateTable::load().block_names();
                local_push_suggestions(&mut entries, blocks, current, 100);
            }
            _ => {}
        }
    }
    CommandSuggestions {
        id: 0,
        start: body[..start].encode_utf16().count() as i32,
        length: current.encode_utf16().count() as i32,
        entries,
    }
}

/// 单机 /clear：清除背包/快捷栏/副手与光标中的物品，可按物品名和最大数量限制。
fn local_clear_inventory(inventory: &mut LocalInventory, raw_item: Option<&str>, raw_max: Option<&str>) -> String {
    let item = match raw_item {
        Some(raw) => {
            let name = if raw.contains(':') { raw.to_ascii_lowercase() } else { format!("minecraft:{}", raw.to_ascii_lowercase()) };
            if name == "minecraft:air" || xycl_game::builtin::item_id(&name).is_none() {
                return format!("未知物品: {raw}");
            }
            Some(name)
        }
        None => None,
    };
    let mut remaining = match raw_max {
        Some(v) => match v.parse::<i32>() {
            Ok(n) if (1..=2304).contains(&n) => n,
            _ => return "数量必须在 1 到 2304 之间".to_string(),
        },
        None => i32::MAX,
    };
    let mut cleared = 0i32;
    for i in 9..=45 {
        if remaining <= 0 { break; }
        let Some(s) = inventory.slots[i].as_mut() else { continue; };
        if item.as_deref().is_some_and(|name| s.item != name) { continue; }
        let take = s.count.min(remaining);
        if take <= 0 { continue; }
        s.count -= take;
        cleared += take;
        remaining -= take;
        if s.count <= 0 { inventory.slots[i] = None; }
    }
    if remaining > 0 {
        if let Some(s) = inventory.cursor.as_mut() {
            if item.as_deref().is_none_or(|name| s.item == name) {
                let take = s.count.min(remaining);
                if take > 0 {
                    s.count -= take;
                    cleared += take;
                    remaining -= take;
                    if s.count <= 0 { inventory.cursor = None; }
                }
            }
        }
    }
    if cleared == 0 { return "没有可清除的物品".to_string(); }
    let label = item.as_deref().map(friendly_item_name).unwrap_or_else(|| "物品".to_string());
    format!("已清除 {cleared} 个 {label}")
}

/// 26.4 效果注册表查找：接受带/不带 minecraft: 前缀，返回完整 id 与短名。
fn local_effect_key(raw: &str) -> Option<(&'static str, &'static str)> {
    let typed = raw.to_ascii_lowercase();
    let typed = typed.strip_prefix("minecraft:").unwrap_or(&typed);
    xycl_game::builtin::MOB_EFFECT_NAMES.iter().copied().find_map(|full| {
        let short = full.strip_prefix("minecraft:").unwrap_or(full);
        if short == typed { Some((full, short)) } else { None }
    })
}

/// 单机 /effect：give <效果> [秒数] [等级] 与 clear [效果]，直接修改本地效果列表。
fn local_effect_command(rest: &str, effects: &mut Vec<(String, i32, i32)>, health: &mut f32, creative: bool) -> String {
    let usage = "用法: /effect give <效果> [秒数] [等级] | /effect clear [效果]";
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let Some((mode, rest_parts)) = parts.split_first() else { return usage.to_string(); };
    match mode.to_ascii_lowercase().as_str() {
        "clear" => {
            if rest_parts.len() > 1 { return usage.to_string(); }
            if let Some(raw) = rest_parts.first() {
                let Some((full, short)) = local_effect_key(raw) else { return format!("未知效果: {raw}"); };
                let before = effects.len();
                effects.retain(|(name, _, _)| name != full);
                if effects.len() == before { return "目标没有该效果".to_string(); }
                format!("已清除效果 {short}")
            } else {
                effects.clear();
                "已清除全部效果".to_string()
            }
        }
        "give" => {
            if rest_parts.is_empty() || rest_parts.len() > 3 { return usage.to_string(); }
            let raw = rest_parts[0];
            let Some((full, short)) = local_effect_key(raw) else { return format!("未知效果: {raw}"); };
            let seconds = match rest_parts.get(1) {
                Some(v) => match v.parse::<i64>() {
                    Ok(n) if (1..=1_000_000).contains(&n) => n,
                    _ => return "秒数必须在 1 到 1000000 之间".to_string(),
                },
                None => 30,
            };
            let level = match rest_parts.get(2) {
                Some(v) => match v.parse::<i32>() {
                    Ok(n) if (1..=256).contains(&n) => n,
                    _ => return "等级必须在 1 到 256 之间".to_string(),
                },
                None => 1,
            };
            let amp = level - 1;
            if short == "instant_health" || short == "instant_damage" {
                if !creative {
                    if short == "instant_health" {
                        *health = (*health + 4.0 * level as f32).min(20.0);
                    } else {
                        *health = (*health - 6.0 * level as f32).max(0.0);
                    }
                }
            } else {
                let duration = (seconds * 20).min(i32::MAX as i64) as i32;
                potion::apply(effects, full, amp, duration);
            }
            format!("已给予效果 {short}（{seconds} 秒，等级 {level}）")
        }
        _ => usage.to_string(),
    }
}

/// 单机 /enchant：[@s] <附魔> [等级]，主手物品需在 26.4 supported_items 中且与已有附魔兼容。
fn local_enchant_command(rest: &str, inventory: &mut LocalInventory, hotbar: i32) -> String {
    let usage = "用法: /enchant <附魔> [等级]";
    let mut parts = rest.split_whitespace();
    let Some(first) = parts.next() else { return usage.to_string(); };
    let raw_id = if first.starts_with('@') {
        if first != "@s" { return "仅支持以自己为目标（@s）".to_string(); }
        let Some(id) = parts.next() else { return usage.to_string(); };
        id
    } else {
        first
    };
    let raw_level = parts.next();
    if parts.next().is_some() { return usage.to_string(); }
    let id = if raw_id.contains(':') { raw_id.to_ascii_lowercase() } else { format!("minecraft:{}", raw_id.to_ascii_lowercase()) };
    let Some(def) = enchant::find(&id) else { return format!("未知附魔: {raw_id}"); };
    let short = id.strip_prefix("minecraft:").unwrap_or(&id);
    let level = match raw_level {
        None => 1,
        Some(value) => match value.parse::<i32>() {
            Ok(n) if (1..=def.max_level).contains(&n) => n,
            Ok(n) if n > def.max_level => return format!("等级 {n} 超过 {short} 的最大等级 {}", def.max_level),
            _ => return format!("等级必须在 1 到 {} 之间", def.max_level),
        },
    };
    if !(0..9).contains(&hotbar) { return "主手没有物品".to_string(); }
    let idx = 36 + hotbar as usize;
    let Some(stack) = inventory.slots.get(idx).and_then(|cell| cell.as_ref()) else { return "主手没有物品".to_string(); };
    let item = stack.item.clone();
    let item_name = friendly_item_name(&item);
    if !enchant::can_enchant_item(&id, &item) {
        return format!("{item_name} 不能附魔 {short}");
    }
    if let Some((other, _)) = stack.components.enchantments.iter().find(|(other, _)| other != &id && !enchant::compatible(other, &id)) {
        return format!("与已有附魔 {} 不兼容", other.strip_prefix("minecraft:").unwrap_or(other));
    }
    let mut merged: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    for (name, lvl) in &stack.components.enchantments { merged.insert(name.clone(), *lvl); }
    merged.insert(id.clone(), level);
    let Some(stack) = inventory.slots.get_mut(idx).and_then(|cell| cell.as_mut()) else { return "主手没有物品".to_string(); };
    stack.components.enchantments = merged.into_iter().collect();
    format!("已为 {item_name} 附魔 {short} {level} 级")
}

/// 单机 /gamerule：查询或设置本地游戏规则（26.4 同时接受不带前缀和 minecraft: 前缀的 id）。
fn local_gamerule_command(rest: &str, rules: &mut LocalGamerules) -> String {
    let usage = "用法: /gamerule <规则> [值]";
    let mut parts = rest.split_whitespace();
    let Some(raw) = parts.next() else { return usage.to_string(); };
    let raw_lower = raw.to_ascii_lowercase();
    let name = raw_lower.strip_prefix("minecraft:").unwrap_or(&raw_lower);
    let Some(current) = rules.get(name) else { return format!("未知游戏规则: {raw}"); };
    match parts.next() {
        None => format!("游戏规则 {name} 当前为 {current}"),
        Some(value) => {
            if parts.next().is_some() { return usage.to_string(); }
            let parsed = match value.to_ascii_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => return "值必须是 true 或 false".to_string(),
            };
            if parsed == current {
                return format!("游戏规则 {name} 已经是 {parsed}");
            }
            rules.set(name, parsed);
            format!("游戏规则 {name} 已设为 {parsed}")
        }
    }
}

/// 单机命令：不发送网络包，直接修改本地玩家/背包/时间，返回要显示的聊天行。
fn local_command(
    text: &str,
    player: &mut xycl_game::Player,
    inventory: &mut LocalInventory,
    day_time: &mut f64,
    creative: &mut bool,
    xp: &mut i64,
    item_state: &dyn Fn(&str) -> u32,
) -> String {
    let mut parts = text.trim().split_whitespace();
    let Some(name) = parts.next() else { return String::new(); };
    match name {
        "help" => "本地命令: /give <物品> [数量], /clear [物品] [数量], /tp <x> <y> <z>, /time set|add <值>, /gamemode survival|creative, /summon <生物> [x y z], /weather clear|rain|thunder [秒数], /spawnpoint [x y z], /setblock <x> <y> <z> <方块>, /fill <x1> <y1> <z1> <x2> <y2> <z2> <方块>, /xp <数量>[L] | /xp set <数量>[L] | /xp query, /effect give <效果> [秒数] [等级] | /effect clear [效果], /enchant <附魔> [等级], /gamerule <规则> [值], /kill".to_string(),
        "give" => {
            let Some(raw_item) = parts.next() else { return "用法: /give <物品> [数量]".to_string(); };
            let item = if raw_item.contains(':') { raw_item.to_string() } else { format!("minecraft:{raw_item}") };
            if item == "minecraft:air" || xycl_game::builtin::item_id(&item).is_none() {
                return format!("未知物品: {raw_item}");
            }
            let count = match parts.next() {
                Some(v) => match v.parse::<i32>() { Ok(n) if (1..=2304).contains(&n) => n, _ => return "数量必须在 1 到 2304 之间".to_string() },
                None => 1,
            };
            let mut given = LocalStack { item: item.clone(), state: item_state(&item), count, ..Default::default() };
            if matches!(item.as_str(), "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion") {
                given.components.potion = Some("minecraft:water".to_string());
            }
            inventory.add_stack(&given);
            format!("已给予 {} 个 {}", count, friendly_item_name(&item))
        }
        "clear" => {
            let raw_item = parts.next();
            let raw_max = parts.next();
            if parts.next().is_some() { return "用法: /clear [物品] [数量]".to_string(); }
            local_clear_inventory(inventory, raw_item, raw_max)
        }
        "tp" => {
            let (Some(x), Some(y), Some(z)) = (parts.next(), parts.next(), parts.next()) else {
                return "用法: /tp <x> <y> <z>".to_string();
            };
            let (Some(x), Some(y), Some(z)) = (
                parse_local_coord(x, player.position[0]),
                parse_local_coord(y, player.position[1]),
                parse_local_coord(z, player.position[2]),
            ) else { return "坐标必须是数字或 ~偏移".to_string(); };
            let x = x.clamp(-2.999e7, 2.999e7);
            let y = y.clamp(-64.0, 320.0);
            let z = z.clamp(-2.999e7, 2.999e7);
            player.position = [x, y, z];
            player.velocity = [0.0; 3];
            player.on_ground = false;
            format!("已传送到 {:.2} {:.2} {:.2}", x, y, z)
        }
        "time" => {
            let (Some(mode), Some(value)) = (parts.next(), parts.next()) else {
                return "用法: /time set|add <day|noon|night|midnight|刻>".to_string();
            };
            let parse_ticks = |v: &str| v.parse::<i64>().ok().filter(|n| *n >= 0);
            let ticks = match (mode, value) {
                ("set", "day") => 1000,
                ("set", "noon") => 6000,
                ("set", "night") => 13000,
                ("set", "midnight") => 18000,
                ("set", v) => match parse_ticks(v) { Some(n) => n, None => return "时间必须是 0 或正整数的刻".to_string() },
                ("add", v) => match parse_ticks(v) {
                    Some(n) => day_time.rem_euclid(24000.0) as i64 + n,
                    None => return "时间必须是 0 或正整数的刻".to_string(),
                },
                _ => return "用法: /time set|add <day|noon|night|midnight|刻>".to_string(),
            };
            let ticks = ticks.rem_euclid(24000);
            *day_time = ticks as f64;
            format!("已将时间设为 {ticks}")
        }
        "gamemode" | "gm" => {
            let Some(value) = parts.next() else { return "用法: /gamemode survival|creative".to_string(); };
            let Some(mode) = local_gamemode(value) else { return "用法: /gamemode survival|creative".to_string(); };
            *creative = mode;
            format!("游戏模式已切换为{}", if mode { "创造" } else { "生存" })
        }
        "xp" | "experience" => {
            let rest: Vec<&str> = parts.collect();
            local_xp_command(&rest.join(" "), xp)
        }
        other => format!("未知或尚未支持的本地命令: /{other}（输入 /help 查看）"),
    }
}


/// 单机配方书“仅可合成”过滤：背包 9..=44 的物品数量能否满足配方全部原料。
fn local_recipe_craftable(recipes: &craft::Recipes, recipe: &craft::BookRecipe, items: &[(String, i32)]) -> bool {
    let mut counts = items.to_vec();
    for cell in &recipe.cells {
        let Some(ingredient) = cell else { continue; };
        let Some(found) = counts.iter_mut().find(|(item, count)| *count > 0 && recipes.ingredient_matches(ingredient, item)) else {
            return false;
        };
        found.1 -= 1;
    }
    true
}

/// 序列化单机配方书条目（与在线配方书 JSON 结构一致，id 即条目下标）。
fn local_recipe_list_json(book: &[craft::BookRecipe], recipes: &craft::Recipes, filtering: bool, inventory: &LocalInventory) -> String {
    let items: Vec<(String, i32)> = (9..=44)
        .filter_map(|i| inventory.slots.get(i).and_then(|c| c.as_ref()).map(|s| (s.item.clone(), s.count)))
        .collect();
    let mut entries: Vec<serde_json::Value> = book
        .iter()
        .filter(|r| !filtering || local_recipe_craftable(recipes, r, &items))
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "flags": 0,
                "category": r.category,
                "group": serde_json::Value::Null,
                "kind": r.kind,
                "result": { "id": r.result, "name": friendly_item_name(&r.result), "count": r.count },
            })
        })
        .collect();
    entries.sort_by(|a, b| {
        let left = (a["result"]["name"].as_str().unwrap_or(""), a["id"].as_i64().unwrap_or(0));
        let right = (b["result"]["name"].as_str().unwrap_or(""), b["id"].as_i64().unwrap_or(0));
        left.cmp(&right)
    });
    serde_json::json!({ "revision": 0, "total": entries.len(), "recipes": entries }).to_string()
}

/// Serialize unlocked recipe book entries for the host UI (sorted by result name then id).
/// Whether the player's cached inventory can satisfy every ingredient set of a
/// recipe; mirrors the vanilla "only craftable" recipe book filter closely enough
/// for the HUD list (each requirement consumes one matching item).
fn recipe_can_craft(client: &GameClient, requirements: &[xycl_game::recipe::ItemHolderSet]) -> bool {
    let mut counts: Vec<(i32, i32)> = Vec::new();
    for slot in (0..=8).chain(9..=35).chain(std::iter::once(40)) {
        if let Some(stack) = client.inventory_item(slot) {
            if stack.count <= 0 { continue; }
            if let Some(entry) = counts.iter_mut().find(|(id, _)| *id == stack.item_id) {
                entry.1 += stack.count;
            } else {
                counts.push((stack.item_id, stack.count));
            }
        }
    }
    requirements_craftable(&counts, requirements, &|tag, id| client.contains_in_tag("minecraft:item", tag, id))
}

fn requirements_craftable(counts: &[(i32, i32)], requirements: &[xycl_game::recipe::ItemHolderSet], in_tag: &dyn Fn(&str, i32) -> bool) -> bool {
    use xycl_game::recipe::ItemHolderSet;
    let mut counts = counts.to_vec();
    for requirement in requirements {
        let found = counts.iter().position(|(id, count)| *count > 0 && match requirement {
            ItemHolderSet::Tag(tag) => in_tag(tag, *id),
            ItemHolderSet::Ids(ids) => ids.contains(id),
        });
        match found {
            Some(i) => counts[i].1 -= 1,
            None => return false,
        }
    }
    true
}

fn recipe_list_json(client: &GameClient) -> String {
    use xycl_game::recipe::RecipeDisplay;
    let filtering = client.recipe_book().categories[0].1;
    let mut recipes: Vec<serde_json::Value> = client.recipe_book_entries().values().filter_map(|entry| {
        // 客户端配方书只打开合成书（类型 0），其分类为 0..=3；熔炉/切石/锻造条目不能出现在这里。
        if !(0..=3).contains(&entry.display.category) { return None; }
        if filtering {
            if let Some(requirements) = &entry.display.crafting_requirements {
                if !recipe_can_craft(client, requirements) { return None; }
            }
        }
        let (kind, result) = match &entry.display.display {
            RecipeDisplay::Shapeless { result, .. } => ("shapeless", result),
            RecipeDisplay::Shaped { result, .. } => ("shaped", result),
            RecipeDisplay::Furnace { result, .. } => ("furnace", result),
            RecipeDisplay::Stonecutter { result, .. } => ("stonecutter", result),
            RecipeDisplay::Smithing { result, .. } => ("smithing", result),
        };
        let (item_id, count) = recipe_slot_item(result)?;
        let identifier = client.item_name(item_id as u32).unwrap_or("minecraft:air");
        Some(serde_json::json!({
            "id": entry.display.id,
            "flags": entry.flags,
            "category": entry.display.category,
            "group": entry.display.group,
            "kind": kind,
            "result": { "id": identifier, "name": friendly_item_name(identifier), "count": count },
        }))
    }).collect();
    recipes.sort_by(|a, b| {
        let left = (a["result"]["name"].as_str().unwrap_or(""), a["id"].as_i64().unwrap_or(0));
        let right = (b["result"]["name"].as_str().unwrap_or(""), b["id"].as_i64().unwrap_or(0));
        left.cmp(&right)
    });
    serde_json::json!({
        "revision": client.recipe_book_revision(),
        "total": recipes.len(),
        "recipes": recipes,
    }).to_string()
}

/// Filter stonecutter entries by the input item, preserving wire order; the
/// "button" index is the index into the filtered list expected by StonecutterMenu.
fn stonecutter_recipes_json(
    entries: &[xycl_game::recipe::SingleInputEntry],
    item_id: Option<i32>,
    item_name: &dyn Fn(i32) -> Option<String>,
    in_tag: &dyn Fn(&str, i32) -> bool,
) -> Vec<serde_json::Value> {
    use xycl_game::recipe::ItemHolderSet;
    let mut recipes: Vec<serde_json::Value> = Vec::new();
    if let Some(id) = item_id {
        for entry in entries {
            let accepts = match &entry.input {
                ItemHolderSet::Tag(tag) => in_tag(tag, id),
                ItemHolderSet::Ids(ids) => ids.contains(&id),
            };
            if !accepts { continue; }
            let Some((result_id, count)) = recipe_slot_item(&entry.result) else { continue };
            let identifier = item_name(result_id).unwrap_or_else(|| "minecraft:air".to_string());
            let button = recipes.len();
            recipes.push(serde_json::json!({
                "button": button,
                "result": { "id": identifier, "name": friendly_item_name(&identifier), "count": count },
            }));
        }
    }
    recipes
}

/// Serialize the selectable recipes of the open stonecutter menu (menu type 25).
/// Only recipes accepting the item in input slot 0 are listed, in wire order; the
/// "button" index matches the index the server's StonecutterMenu expects.
fn stonecutter_list_json(client: &GameClient) -> String {
    let Some(open) = client.open_container().filter(|c| c.menu_type == 25) else {
        return serde_json::json!({
            "container": -1, "menu": 25, "input": "", "inputName": "",
            "selected": -1, "revision": client.stonecutter_revision(), "recipes": [],
        }).to_string();
    };
    let item_id = open.slots.first().filter(|s| !s.is_empty()).map(|s| s.item_id);
    let input_id = item_id.and_then(|id| client.item_name(id as u32)).unwrap_or("").to_string();
    let selected = open.properties.get(&0).copied().unwrap_or(-1);
    let recipes = stonecutter_recipes_json(
        client.stonecutter_recipes(),
        item_id,
        &|id| client.item_name(id as u32).map(str::to_string),
        &|tag, id| client.contains_in_tag("minecraft:item", tag, id),
    );
    serde_json::json!({
        "container": open.id, "menu": open.menu_type, "input": input_id,
        "inputName": friendly_item_name(&input_id), "selected": selected,
        "revision": client.stonecutter_revision(), "recipes": recipes,
    }).to_string()
}

/// Single-player stonecutter recipe list (same JSON shape as the server-backed
/// list, with container -1 and revision 0).
fn local_stonecutter_json(inv: &LocalInventory) -> String {
    if inv.stonecutter.is_none() {
        return serde_json::json!({
            "container": -1, "menu": 25, "input": "", "inputName": "",
            "selected": -1, "revision": 0, "recipes": [],
        }).to_string();
    }
    let input = inv.stonecutter_input.clone().unwrap_or_default();
    let recipes: Vec<serde_json::Value> = inv.stonecutter_list.iter().enumerate().map(|(button, (item, count))| {
        serde_json::json!({
            "button": button,
            "result": { "id": item, "name": friendly_item_name(item), "count": count },
        })
    }).collect();
    serde_json::json!({
        "container": 0, "menu": 25, "input": input, "inputName": friendly_item_name(&input),
        "selected": inv.stonecutter_selected, "revision": 0, "recipes": recipes,
    }).to_string()
}

/// Selectable loom banner patterns, preserving registry/tag order; "button" is the
/// index the server's LoomMenu expects for ContainerButtonClick.
fn loom_patterns_json(ids: &[i32], names: &dyn Fn(i32) -> Option<String>) -> Vec<serde_json::Value> {
    ids.iter().enumerate().map(|(button, &id)| {
        let identifier = names(id).unwrap_or_else(|| format!("banner_pattern_{id}"));
        serde_json::json!({
            "button": button,
            "id": identifier,
            "name": friendly_item_name(&identifier),
        })
    }).collect()
}

/// Serialize the open loom menu (menu type 19): banner/dye/pattern presence, the
/// selected pattern property (index into the selectable list) and selectable patterns.
fn loom_list_json(client: &GameClient) -> String {
    let Some(open) = client.open_container().filter(|c| c.menu_type == 19) else {
        return serde_json::json!({
            "container": -1, "menu": 19, "selected": -1,
            "hasBanner": false, "hasDye": false, "hasPattern": false, "patterns": [],
        }).to_string();
    };
    let present = |i: usize| open.slots.get(i).is_some_and(|s| !s.is_empty());
    let selected = open.properties.get(&0).copied().unwrap_or(-1);
    let patterns = loom_patterns_json(&client.loom_patterns(), &|id| {
        client.registries().name_of("minecraft:banner_pattern", id as u32).map(str::to_string)
    });
    serde_json::json!({
        "container": open.id, "menu": open.menu_type, "selected": selected,
        "hasBanner": present(0), "hasDye": present(1), "hasPattern": present(2),
        "patterns": patterns,
    }).to_string()
}

/// Serialize the current villager trade list for the host UI.
fn trade_list_json(client: &GameClient) -> String {
    let Some(offers) = client.merchant_offers() else {
        return serde_json::json!({
            "revision": client.merchant_revision(),
            "total": 0,
            "container": -1,
            "offers": [],
        }).to_string();
    };
    let cost = |c: &xycl_game::trading::ItemCost| {
        let identifier = client.item_name(c.item_id as u32).unwrap_or("minecraft:air");
        serde_json::json!({
            "id": identifier,
            "name": friendly_item_name(identifier),
            "count": c.count,
        })
    };
    let list: Vec<serde_json::Value> = offers.offers.iter().map(|o| {
        let result_id = o.result.item_id_name().unwrap_or("minecraft:air");
        serde_json::json!({
            "costA": cost(&o.cost_a),
            "costB": o.cost_b.as_ref().map(&cost),
            "result": {
                "id": result_id,
                "name": friendly_item_name(result_id),
                "count": o.result.count,
            },
            "outOfStock": o.out_of_stock,
            "uses": o.uses,
            "maxUses": o.max_uses,
            "xp": o.xp,
            "demand": o.demand,
            "specialPriceDiff": o.special_price_diff,
            "priceMultiplier": o.price_multiplier,
            "adjustedCostA": o.cost_a_with_discount(),
        })
    }).collect();
    serde_json::json!({
        "revision": client.merchant_revision(),
        "total": list.len(),
        "container": offers.container_id,
        "level": offers.villager_level,
        "villagerXp": offers.villager_xp,
        "showProgress": offers.show_progress,
        "canRestock": offers.can_restock,
        "offers": list,
    }).to_string()
}

/// Serialize the advancement list for the host UI: entries with display info only, sorted by title.
/// Returns (json, total, completed).
fn advancement_list_json(client: &GameClient) -> (String, usize, usize) {
    use xycl_game::advancements::AdvancementProgress;
    let empty = AdvancementProgress::default();
    let mut entries: Vec<serde_json::Value> = client.advancements().values().filter_map(|pos| {
        let display = pos.advancement.display.as_ref()?;
        let progress = client.advancement_progress_for(&pos.id).unwrap_or(&empty);
        let identifier = client.item_name(display.icon_item as u32).unwrap_or("minecraft:air");
        Some(serde_json::json!({
            "id": pos.id,
            "title": display.title,
            "description": display.description,
            "frame": display.frame.name(),
            "parent": pos.advancement.parent,
            "background": display.background,
            "hidden": display.hidden,
            "icon": { "id": identifier, "name": friendly_item_name(identifier), "count": display.icon_count.max(1) },
            "x": pos.x,
            "y": pos.y,
            "completed": progress.is_complete(&pos.advancement),
            "progress": progress.count_completed(&pos.advancement),
            "requirements": pos.advancement.requirements.len(),
        }))
    }).collect();
    entries.sort_by(|a, b| {
        let left = (a["title"].as_str().unwrap_or(""), a["id"].as_str().unwrap_or(""));
        let right = (b["title"].as_str().unwrap_or(""), b["id"].as_str().unwrap_or(""));
        left.cmp(&right)
    });
    let total = entries.len();
    let completed = entries.iter().filter(|e| e["completed"].as_bool().unwrap_or(false)).count();
    let json = serde_json::json!({
        "revision": client.advancement_revision(),
        "total": total,
        "completed": completed,
        "entries": entries,
    }).to_string();
    (json, total, completed)
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
#[derive(Clone, Copy)]
struct Layer(*mut c_void);
unsafe impl Send for Layer {}

#[cfg(any(target_os = "ios", target_os = "macos"))]
unsafe fn create_metal_surface(instance: &wgpu::Instance, layer: Layer) -> Result<wgpu::Surface<'_>, String> {
    instance
        .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer.0))
        .map_err(|e| format!("创建 Metal 表面失败: {e}"))
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
unsafe fn create_metal_surface(_instance: &wgpu::Instance, _layer: Layer) -> Result<wgpu::Surface<'_>, String> {
    Err("Metal 表面仅支持 Apple 平台".into())
}

/// Encode bytes with the standard base64 alphabet (with padding).
fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// JSON payload for the filled map held in the main hand.
fn held_map_json(map_id: i32, revision: u64, map: &xycl_game::map::TrackedMap) -> String {
    let decorations: Vec<serde_json::Value> = map.decorations.iter().map(|d| serde_json::json!({
        "type": d.type_id,
        "x": d.x,
        "y": d.y,
        "rotation": d.rotation,
        "name": d.name,
    })).collect();
    serde_json::json!({
        "available": true,
        "id": map_id,
        "scale": map.scale,
        "locked": map.locked,
        "revision": revision,
        "colors": encode_base64(&map.colors),
        "decorations": decorations,
    }).to_string()
}

/// Serialize a dialog action for the host UI.
/// Serialize the latest command suggestions for the host UI.
fn command_suggestions_json(suggestions: Option<&xycl_game::client::CommandSuggestions>, revision: u64) -> String {
    let Some(s) = suggestions else {
        return serde_json::json!({
            "revision": revision, "id": 0, "start": 0, "length": 0, "entries": []
        }).to_string();
    };
    let entries: Vec<serde_json::Value> = s.entries.iter().map(|(text, tooltip)| serde_json::json!({
        "text": text, "tooltip": tooltip,
    })).collect();
    serde_json::json!({
        "revision": revision, "id": s.id, "start": s.start, "length": s.length, "entries": entries,
    }).to_string()
}

/// Serialize a dialog action for the host UI.
fn dialog_action_json(action: &Option<xycl_game::dialog::DialogClick>) -> serde_json::Value {
    use xycl_game::dialog::DialogClick;
    let Some(action) = action else { return serde_json::Value::Null };
    match action {
        DialogClick::RunCommand(c) => serde_json::json!({ "kind": "run_command", "command": c }),
        DialogClick::SuggestCommand(c) => serde_json::json!({ "kind": "suggest_command", "command": c }),
        DialogClick::OpenUrl(u) => serde_json::json!({ "kind": "open_url", "url": u }),
        DialogClick::ShowDialog(_) => serde_json::json!({ "kind": "show_dialog" }),
        DialogClick::ChangePage(p) => serde_json::json!({ "kind": "change_page", "page": p }),
        DialogClick::CopyToClipboard(v) => serde_json::json!({ "kind": "copy_to_clipboard", "value": v }),
        DialogClick::Custom { id, .. } => serde_json::json!({ "kind": "custom", "id": id }),
        DialogClick::DynamicRunCommand { template } => serde_json::json!({ "kind": "dynamic/run_command", "template": template }),
        DialogClick::DynamicCustom { id, .. } => serde_json::json!({ "kind": "dynamic/custom", "id": id }),
    }
}

/// Serialize the dialog currently on screen for the host UI.
fn dialog_json(active: Option<&xycl_game::dialog::ActiveDialog>, revision: u64) -> String {
    use xycl_game::dialog::{DialogBody, InputControl};
    let Some(active) = active else {
        return serde_json::json!({ "visible": false, "revision": revision }).to_string();
    };
    let dialog = &active.dialog;
    let body: Vec<serde_json::Value> = dialog.body.iter().map(|b| match b {
        DialogBody::Plain { contents, width } => serde_json::json!({
            "type": "plain", "contents": contents, "width": width,
        }),
        DialogBody::Item { item, count, description, show_decorations, show_tooltip, width, height, .. } => serde_json::json!({
            "type": "item",
            "item": item,
            "name": friendly_item_name(item),
            "count": count,
            "description": description,
            "showDecorations": show_decorations,
            "showTooltip": show_tooltip,
            "width": width,
            "height": height,
        }),
    }).collect();
    let inputs: Vec<serde_json::Value> = dialog.inputs.iter().map(|input| {
        let initial = input.initial_value();
        let value = active.inputs.iter().find(|(k, _)| *k == input.key).map(|(_, v)| v.as_str()).unwrap_or(&initial);
        let extra = match &input.control {
            InputControl::Boolean { on_true, on_false, .. } => serde_json::json!({
                "onTrue": on_true, "onFalse": on_false,
            }),
            InputControl::NumberRange { width, label_format, start, end, initial, step } => serde_json::json!({
                "width": width, "labelFormat": label_format, "start": start, "end": end,
                "initial": initial, "step": step,
            }),
            InputControl::SingleOption { width, label_visible, options, initial } => serde_json::json!({
                "width": width, "labelVisible": label_visible, "initial": initial,
                "options": options.iter().map(|o| serde_json::json!({ "id": o.id, "label": o.label })).collect::<Vec<_>>(),
            }),
            InputControl::Text { width, label_visible, initial, max_length, multiline } => serde_json::json!({
                "width": width, "labelVisible": label_visible, "initial": initial,
                "maxLength": max_length, "multiline": multiline,
            }),
        };
        let mut value_json = serde_json::json!({
            "key": input.key,
            "label": input.label,
            "type": input.type_name(),
            "value": value,
        });
        if let (Some(obj), Some(extra)) = (value_json.as_object_mut(), extra.as_object()) {
            for (k, v) in extra { obj.insert(k.clone(), v.clone()); }
        }
        value_json
    }).collect();
    let buttons: Vec<serde_json::Value> = active.buttons.iter().map(|b| serde_json::json!({
        "label": b.label,
        "tooltip": b.tooltip,
        "width": b.width,
        "role": b.role.name(),
        "action": dialog_action_json(&b.action),
    })).collect();
    serde_json::json!({
        "visible": true,
        "revision": revision,
        "kind": dialog.kind.name(),
        "columns": dialog.kind.columns(),
        "buttonWidth": dialog.kind.button_width(),
        "title": dialog.title,
        "externalTitle": dialog.external_title,
        "canCloseWithEscape": dialog.can_close_with_escape,
        "pause": dialog.pause,
        "afterAction": dialog.after_action.name(),
        "body": body,
        "inputs": inputs,
        "buttons": buttons,
    }).to_string()
}

#[cfg_attr(not(feature = "online"), allow(dead_code))]
#[derive(Clone)]
struct LaunchRequest {
    username: String,
    server: String,
    version: String,
    game_dir: String,
    access_token: Option<String>,
    uuid: Option<String>,
    account_type: String,
    world: Option<String>,
}

/// Build the `host:port` connect address for a server Transfer request.
fn transfer_address(host: &str, port: i32) -> Option<String> {
    let host = host.trim();
    if host.is_empty() || !(1..=65535).contains(&port) {
        return None;
    }
    Some(if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") })
}

fn parse_request(request_path: &str) -> Result<LaunchRequest, String> {
    let text = std::fs::read_to_string(request_path).map_err(|e| format!("读取启动请求失败: {e}"))?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("启动请求损坏: {e}"))?;
    let account = value.get("account");
    let field = |key: &str| -> Option<String> {
        account
            .and_then(|a| a.get(key))
            .and_then(|n| n.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
    };
    let username = field("name").unwrap_or_default();
    if username.is_empty() {
        return Err("启动请求缺少账户名称".into());
    }
    let server = value
        .get("server")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("26.4")
        .to_string();
    let game_dir = value
        .get("gameDirectory")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if game_dir.is_empty() {
        return Err("启动请求缺少游戏目录".into());
    }
    let account_type = field("type").unwrap_or_default();
    let access_token = field("accessToken");
    let uuid = field("uuid");
    let world = value
        .get("world")
        .and_then(|w| w.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Ok(LaunchRequest { username, server, version, game_dir, access_token, uuid, account_type, world })
}

#[cfg(feature = "online")]
fn join_callback(request: &LaunchRequest) -> Option<Box<dyn Fn(&str) -> std::result::Result<(), String> + Send + Sync>> {
    if request.account_type != "microsoft" {
        return None;
    }
    let token = request.access_token.clone()?;
    let uuid = request.uuid.clone()?.replace('-', "");
    if uuid.is_empty() {
        return None;
    }
    Some(Box::new(move |server_id: &str| {
        let body = serde_json::json!({
            "accessToken": token,
            "selectedProfile": uuid,
            "serverId": server_id,
        });
        match ureq::post("https://sessionserver.mojang.com/session/minecraft/join").send_json(body) {
            Ok(resp) if resp.status() == 204 || resp.status() == 200 => Ok(()),
            Ok(resp) => Err(format!("joinServer 返回 HTTP {}", resp.status())),
            Err(ureq::Error::Status(code, resp)) => {
                let detail = resp.into_string().unwrap_or_default();
                Err(format!("joinServer 失败 HTTP {code}: {}", detail.trim()))
            }
            Err(e) => Err(format!("joinServer 请求失败: {e}")),
        }
    }))
}

#[cfg(not(feature = "online"))]
fn join_callback(_request: &LaunchRequest) -> Option<Box<dyn Fn(&str) -> std::result::Result<(), String> + Send + Sync>> {
    None
}

static GAME_LOG: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);

fn open_game_log(game_dir: &str) {
    let path = std::path::Path::new(game_dir).join("latestlog.txt");
    let file = std::fs::File::create(&path).ok();
    if let Ok(mut guard) = GAME_LOG.lock() {
        *guard = file;
    }
}

fn log_line(msg: &str) {
    eprintln!("[xycl] {msg}");
    if let Ok(mut guard) = GAME_LOG.lock() {
        if let Some(file) = guard.as_mut() {
            use std::io::Write;
            let _ = writeln!(file, "[XYCL] {msg}");
            let _ = file.flush();
        }
    }
}

#[cfg(feature = "online")]
fn download_server_pack(game_dir: &str, id: &[u8; 16], url: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Read;
    if url.is_empty() { return Err("empty resource pack url".into()); }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("unsupported resource pack url: {url}"));
    }
    let dir = std::path::Path::new(game_dir).join("resourcepacks");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create resourcepacks dir: {e}"))?;
    let mut name = String::new();
    for b in id { name.push_str(&format!("{b:02x}")); }
    let path = dir.join(format!("server_{name}.zip"));
    if path.is_file() { return Ok(path); }
    let resp = ureq::get(url).call().map_err(|e| format!("resource pack download failed: {e}"))?;
    let limit = 64 * 1024 * 1024u64;
    let mut reader = resp.into_reader().take(limit + 1);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(|e| format!("read resource pack: {e}"))?;
    if bytes.len() as u64 > limit { return Err("resource pack too large".into()); }
    std::fs::write(&path, &bytes).map_err(|e| format!("write resource pack: {e}"))?;
    Ok(path)
}

/// Apply pushed server resource packs: download each zip (when online support is enabled), then
/// rebuild the block atlas, entity atlas, icons and banners with the packs layered over the jar.
#[allow(clippy::too_many_arguments)]
fn apply_server_packs(
    game_dir: &str,
    jar_path: &std::path::Path,
    packs: &[([u8; 16], String, String)],
    pack_paths: &mut Vec<std::path::PathBuf>,
    gpu: &Gpu,
    renderer: &mut WorldRenderer,
    atlas: &mut Atlas,
    entity_atlas: &mut xycl_render::entity::EntityAtlas,
    icon_atlas: &mut xycl_render::icons::IconAtlas,
    banner_atlas: &mut xycl_render::entity::BannerAtlas,
    models: &mut BlockModels,
    world: &mut xycl_game::world::World,
    version: &str,
    sound_registry: &mut Option<sound::SoundRegistry>,
) -> Result<usize, String> {
    #[cfg(not(feature = "online"))]
    {
        let _ = (game_dir, jar_path, packs, pack_paths, gpu, renderer, atlas, entity_atlas, icon_atlas, banner_atlas, models, world, version, sound_registry);
        return Err("this build has no TLS backend to download server resource packs".into());
    }
    #[cfg(feature = "online")]
    {
        let mut added = 0usize;
        for (id, url, _hash) in packs {
            let path = download_server_pack(game_dir, id, url)?;
            if !pack_paths.contains(&path) {
                log_line(&format!("applying server resource pack {}", path.display()));
                pack_paths.push(path);
                added += 1;
            }
        }
        if added == 0 { return Ok(0); }
        let mut pack_assets = Assets::open(jar_path)?;
        let mut merged = 0usize;
        for p in pack_paths.iter() {
            match pack_assets.add_pack(p) {
                Ok(n) => { merged = n; log_line(&format!("resource pack {} entries={n}", p.display())); }
                Err(e) => log_line(&format!("skip resource pack {}: {e}", p.display())),
            }
        }
        if merged == 0 { return Ok(0); }
        let new_atlas = Atlas::build(&pack_assets);
        renderer.update_atlas(gpu, &new_atlas);
        *atlas = new_atlas;
        *entity_atlas = xycl_render::entity::EntityAtlas::build(&pack_assets);
        renderer.set_entity_atlas(gpu, entity_atlas);
        *icon_atlas = xycl_render::icons::IconAtlas::build(&pack_assets);
        renderer.set_icon_atlas(gpu, icon_atlas);
        let _ = icon_atlas.write_all(game_dir);
        *banner_atlas = xycl_render::entity::BannerAtlas::load(&pack_assets);
        // Rebuild blockstate/model JSON overrides from the layered assets and remesh every chunk
        // so pack-provided models and textures take effect immediately.
        *models = BlockModels::new(pack_assets);
        let keys: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            world.mark_chunk_dirty(cx, cz);
        }
        log_line(&format!("resource pack: rebuilt block models and flagged {} chunks for remesh", world.chunks.len()));
        *sound_registry = sound::SoundRegistry::open_with_packs(std::path::Path::new(game_dir), version, pack_paths);
        Ok(added)
    }
}

fn run_game(layer: Layer, width: u32, height: u32, request: LaunchRequest) -> Result<(), String> {
    let LaunchRequest { username, server, version, game_dir, .. } = &request;
    let (username, server, version, game_dir) = (username.clone(), server.clone(), version.clone(), game_dir.clone());
    open_game_log(&game_dir);
    log_line(&format!("XYCL native client starting: version={version} user={username} server={}", if server.is_empty() { "<single-player>" } else { &server }));
    let jar_path = std::path::Path::new(&game_dir).join("versions").join(&version).join(format!("{version}.jar"));
    if !jar_path.is_file() {
        log_line(&format!("missing client resources: {}", jar_path.display()));
        return Err(format!("缺少客户端资源: {}", jar_path.display()));
    }
    let assets = Assets::open(&jar_path)?;
    let mut atlas = Atlas::build(&assets);
    let mut entity_atlas = xycl_render::entity::EntityAtlas::build(&assets);
    let mut banner_atlas = xycl_render::entity::BannerAtlas::load(&assets);
    let mut icon_atlas = xycl_render::icons::IconAtlas::build(&assets);
    let mut sound_registry = sound::SoundRegistry::open(std::path::Path::new(&game_dir), &version);
    let _ = icon_atlas.write_all(&game_dir);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let mut surface = unsafe { create_metal_surface(&instance, layer) }?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "没有可用的 Metal 设备".to_string())?;
    let info = adapter.get_info();
    let adapter_info = format!("{:?} {} ({:?})", info.backend, info.name, info.device_type);
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("xycl-game"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        },
        None,
    ))
    .map_err(|e| format!("创建设备失败: {e}"))?;
    let gpu = Gpu { device, queue, adapter_info };
    log_line(&format!("gpu adapter: {}", gpu.adapter_info));
    let mut config = surface
        .get_default_config(&adapter, width.max(1), height.max(1))
        .ok_or_else(|| "当前设备不支持该表面配置".to_string())?;
    config.present_mode = wgpu::PresentMode::Fifo;
    surface.configure(&gpu.device, &config);
    let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("game-depth"),
        size: wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = WorldRenderer::new(&gpu, &atlas, config.format);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    renderer.set_sky(&gpu, &assets);
    renderer.set_icon_atlas(&gpu, &icon_atlas);
    if let Some(png) = Assets::open(&jar_path).ok().and_then(|a| a.read("assets/minecraft/textures/environment/clouds.png")) {
        let _ = renderer.set_clouds_from_png(&gpu, &png);
    }
    let mut models = BlockModels::new(assets);
    let _ = format!("{}", gpu.adapter_info);

    let solid_states = models.collision_table();
    let fluid_states = models.fluid_table();
    if server.is_empty() {
        return run_local_loop(&game_dir, &jar_path, request.world.as_deref(), &mut models, &atlas, &entity_atlas, &icon_atlas, &mut renderer, &gpu, &mut surface, &mut config, &depth_view, solid_states, sound_registry);
    }
    let join = join_callback(&request);
    log_line(&format!("connecting to {server}"));
    let mut client = GameClient::connect_with_join(&server, &username, Duration::from_secs(15), join)
        .map_err(|e| format!("连接服务器 {server} 失败: {e}"))?;
    client.set_solid_states(solid_states);
    client.set_fluid_states(fluid_states);
    status_with(|s| s.connected = true);
    log_line(&format!("connected to {server}; world dimension={:?}", client.dimension()));

    let (mut yaw, mut pitch) = client.look();
    let mut last_chunk_count = u64::MAX;
    let mut chunk_meshes: std::collections::HashMap<(i32, i32), xycl_render::mesh::ChunkMesh> = std::collections::HashMap::new();
    let mut geom_cache = std::collections::HashMap::new();
    let mut pending_dirty: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
    let mut last_block_updates = 0u64;
    let mut last_change = Instant::now();
    let anim_start = Instant::now();
    let mut mining_was = false;
    let mut use_held = false;
    let mut use_started: Option<Instant> = None;
    let mut jump_was_down = false;
    let mut last_jump_tap: Option<Instant> = None;
        let mut last_cracks: Vec<([i32; 3], u8)> = Vec::new();
        let mut last_particles_present = false;
    let mut last_outline: Option<[i32; 3]> = None;
    let mut last_sky_bucket: i64 = i64::MIN;
    let mut last_hand_state: Option<(Option<u32>, Option<[u32; 2]>)> = None;
    let mut last_recipe_revision = u64::MAX;
    let mut last_recipe_key = u64::MAX;
    let mut recipe_list_revision = 0u64;
    let mut last_trade_revision = u64::MAX;
        let mut last_advancement_revision = u64::MAX;
        let mut last_held_map: Option<(i32, u64)> = None;
    let mut last_dialog_revision = u64::MAX;
    let mut last_command_revision = u64::MAX;
    let mut last_command_request: Option<(Instant, String)> = None;
    let mut last_stonecutter_key: Option<(i32, i32, i32, i16, u64)> = None;
    let mut last_loom_key: Option<(i32, i16, Vec<i32>)> = None;
    let mut advancement_count = 0usize;
    let mut advancement_completed = 0usize;
    let mut dead_since: Option<Instant> = None;
    let mut respawn_sent = false;
    let mut pack_paths: Vec<std::path::PathBuf> = Vec::new();
    let aspect = config.width as f32 / config.height.max(1) as f32;
    let mut last_frame = Instant::now();
    // Player skins announced by the tab list are fetched on helper threads and added to the atlas.
    let mut skin_tried: std::collections::HashSet<[u8; 16]> = std::collections::HashSet::new();
    let mut skin_inflight = 0usize;
    let (skin_tx, skin_rx) = std::sync::mpsc::channel::<([u8; 16], bool, Result<(u32, u32, Vec<u8>), String>)>();
    let mut last_skin_scan = Instant::now() - Duration::from_secs(2);

    while RUNNING.load(Ordering::SeqCst) {
        let frame_start = Instant::now();
        let frame_dt = (frame_start.saturating_duration_since(last_frame)).as_secs_f64().clamp(0.0, 0.1);
        last_frame = frame_start;
        let poll_result = client.run_for(Duration::from_millis(12));
        if let Some(target) = client.take_transfer() {
            let _ = &target.properties;
            log_line(&format!("server requested transfer to {}:{}", target.host, target.port));
            return Err(format!("XYCL_TRANSFER {} {}", target.host, target.port));
        }
        if let Err(e) = poll_result {
            log_line(&format!("connection lost: {e}"));
            return Err(format!("连接中断: {e}"));
        }
        let pushed_packs = client.take_resource_packs();
        if !pushed_packs.is_empty() {
            match apply_server_packs(&game_dir, &jar_path, &pushed_packs, &mut pack_paths, &gpu, &mut renderer, &mut atlas, &mut entity_atlas, &mut icon_atlas, &mut banner_atlas, &mut models, client.world_mut(), &version, &mut sound_registry) {
                Ok(n) if n > 0 => {
                    log_line(&format!("server resource packs applied: {n}"));
                    last_hand_state = None;
                }
                Ok(_) => {}
                Err(err) => log_line(&format!("server resource pack not applied: {err}")),
            }
        }
        client.smooth_entities(frame_dt);
        while let Ok((uuid, slim, result)) = skin_rx.try_recv() {
            skin_inflight = skin_inflight.saturating_sub(1);
            match result {
                Ok((w, h, rgba)) => {
                    if entity_atlas.add_player_skin(uuid, w, h, &rgba, slim) {
                        renderer.set_entity_atlas(&gpu, &entity_atlas);
                        log_line(&format!("player skin loaded ({}x{})", w, h));
                    }
                }
                Err(err) => log_line(&format!("player skin failed: {err}")),
            }
        }
        if last_skin_scan.elapsed() >= Duration::from_millis(500) && skin_inflight < 4 {
            last_skin_scan = Instant::now();
            let candidates: Vec<([u8; 16], String, bool)> = client
                .tab_list()
                .players
                .iter()
                .filter(|(uuid, entry)| !skin_tried.contains(*uuid) && entry.skin.is_some())
                .filter_map(|(uuid, entry)| skins::skin_from_property(entry.skin.as_deref()?).map(|(url, slim)| (*uuid, url, slim)))
                .take(4 - skin_inflight)
                .collect();
            for (uuid, url, slim) in candidates {
                skin_tried.insert(uuid);
                #[cfg(feature = "online")]
                {
                    skin_inflight += 1;
                    let tx = skin_tx.clone();
                    std::thread::spawn(move || {
                        let result = skins::fetch_bytes(&url).and_then(|png| {
                            xycl_render::atlas::decode_png(&png).ok_or_else(|| "skin png could not be decoded".to_string())
                        });
                        let _ = tx.send((uuid, slim, result));
                    });
                }
                #[cfg(not(feature = "online"))]
                {
                    log_line(&format!("skipping skin {url}: build has no networking"));
                }
            }
            // Also mark entries without a usable URL as tried so they are not scanned forever.
            for (uuid, entry) in client.tab_list().players.iter() {
                if entry.skin.is_some() && skins::skin_from_property(entry.skin.as_deref().unwrap_or("")).is_none() {
                    skin_tried.insert(*uuid);
                }
            }
        }
        // 死亡后显示死亡信息，1.5 秒后自动发送重生请求并等待服务器 Respawn 包。
        if let Some(message) = client.death_message().map(str::to_string) {
            if !respawn_sent {
                let since = *dead_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(1500) {
                    if client.respawn().is_ok() {
                        respawn_sent = true;
                    }
                }
            }
            status_with(|s| { s.dead = true; s.death_message = message; });
        } else if respawn_sent || dead_since.is_some() {
            dead_since = None;
            respawn_sent = false;
            status_with(|s| { s.dead = false; s.death_message.clear(); });
        }
        if let Ok(mut queue) = CHAT_QUEUE.lock() {
            for text in queue.drain(..) {
                if let Err(e) = client.send_chat(&text) {
                    return Err(format!("发送聊天失败: {e}"));
                }
            }
        }
        if let Ok(mut slot) = SLOT_QUEUE.lock() {
            if let Some(index) = slot.take() {
                if let Err(e) = client.select_hotbar(index) {
                    return Err(format!("切换快捷栏失败: {e}"));
                }
            }
        }
        let drop = DROP_REQUEST.swap(0, Ordering::SeqCst);
        if drop != 0 && client.is_play() {
            if let Err(e) = client.drop_item(drop == 2) {
                log_line(&format!("drop item failed: {e}"));
            }
        }
        if let Ok(mut clicks) = CLICK_QUEUE.lock() {
            for (slot, button, mode) in clicks.drain(..) {
                if client.open_container().is_none() && slot < 0 { continue; }
                if let Err(e) = client.container_click(slot, button, mode) {
                    return Err(format!("容器操作失败: {e}"));
                }
            }
        }
        if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
            for action in queue.drain(..) {
                if !client.is_play() { continue; }
                let Some(open_id) = client.open_container().map(|c| c.id) else {
                    log_line("container action ignored: no open container");
                    continue;
                };
                match action {
                    ContainerAction::Button(button) => {
                        if let Err(e) = client.container_button_click(open_id, button) {
                            log_line(&format!("container button click failed: {e}"));
                        }
                    }
                    ContainerAction::Rename(name) => {
                        if let Err(e) = client.rename_item(&name) {
                            log_line(&format!("container rename failed: {e}"));
                        }
                    }
                    ContainerAction::Beacon { primary, secondary } => {
                        if let Err(e) = client.set_beacon_effects(primary, secondary) {
                            log_line(&format!("beacon effects failed: {e}"));
                        }
                    }
                    ContainerAction::SlotState { slot, enabled } => {
                        if let Err(e) = client.container_slot_state_changed(slot, open_id, enabled) {
                            log_line(&format!("container slot state failed: {e}"));
                        }
                    }
                }
            }
        }
        if let Ok(mut queue) = RECIPE_QUEUE.lock() {
            for action in queue.drain(..) {
                if !client.is_play() { continue; }
                match action {
                    RecipeAction::Place { id, make_all } => {
                        if let Err(e) = client.seen_recipe(id).and_then(|_| client.place_recipe(id, make_all)) {
                            log_line(&format!("recipe place failed: {e}"));
                        }
                    }
                    RecipeAction::Settings { book_type, open, filtering } => {
                        if let Err(e) = client.set_recipe_book_settings(book_type, open, filtering) {
                            log_line(&format!("recipe book settings failed: {e}"));
                        }
                    }
                }
            }
        }
        if let Ok(mut queue) = TRADE_QUEUE.lock() {
            for index in queue.drain(..) {
                if !client.is_play() { continue; }
                if let Err(e) = client.select_trade(index) {
                    log_line(&format!("select trade failed: {e}"));
                }
            }
        }
        if let Ok(mut queue) = ADVANCEMENT_QUEUE.lock() {
            for action in queue.drain(..) {
                if !client.is_play() { continue; }
                match action {
                    AdvancementAction::Open(tab) => {
                        if let Err(e) = client.seen_advancements_open(&tab) {
                            log_line(&format!("open advancement tab failed: {e}"));
                        }
                    }
                    AdvancementAction::Close => {
                        if let Err(e) = client.seen_advancements_closed() {
                            log_line(&format!("close advancement screen failed: {e}"));
                        }
                    }
                }
            }
        }
        if let Ok(mut queue) = DIALOG_QUEUE.lock() {
            for action in queue.drain(..) {
                if !client.is_play() { continue; }
                match action {
                    DialogAction::Click(index) => {
                        if let Err(e) = client.dialog_click(index) {
                            log_line(&format!("dialog click failed: {e}"));
                        }
                    }
                    DialogAction::Cancel => {
                        if let Err(e) = client.dialog_cancel() {
                            log_line(&format!("dialog cancel failed: {e}"));
                        }
                    }
                    DialogAction::Input(key, value) => {
                        if !client.set_dialog_input(&key, &value) {
                            log_line(&format!("dialog input rejected: {key}"));
                        }
                    }
                }
            }
        }
        if let Some(text) = COMMAND_QUEUE.lock().ok().and_then(|mut q| q.take()) {
            if client.is_play() {
                let command = text.strip_prefix('/').unwrap_or(&text).to_string();
                let now = Instant::now();
                let too_soon = last_command_request
                    .as_ref()
                    .is_some_and(|(at, _)| now.duration_since(*at) < Duration::from_millis(120));
                if too_soon {
                    if let Ok(mut q) = COMMAND_QUEUE.lock() { *q = Some(text); }
                } else if !last_command_request
                    .as_ref()
                    .is_some_and(|(_, prev)| *prev == command)
                {
                    let id = COMMAND_REQUEST_ID.fetch_add(1, Ordering::SeqCst);
                    match client.request_command_suggestions(id, &command) {
                        Ok(()) => last_command_request = Some((now, command)),
                        Err(e) => log_line(&format!("command suggestions request failed: {e}")),
                    }
                }
            }
        }
        if CLOSE_SCREEN.swap(false, Ordering::SeqCst) && client.open_container().is_some() {
            if let Err(e) = client.close_container() {
                return Err(format!("关闭容器失败: {e}"));
            }
        }
        if SIGN_CANCEL.swap(false, Ordering::SeqCst) {
            client.clear_sign_editor();
        }
        if let Ok(mut queue) = SIGN_QUEUE.lock() {
            if let Some(lines) = queue.take() {
                if let Some((pos, front)) = client.sign_editor() {
                    if let Err(e) = client.sign_update(pos, lines, front) {
                        return Err(format!("发送告示牌文本失败: {e}"));
                    }
                }
            }
        }
        let count = client.chunks_received();
        // Queue server sound events for playback by the host (WAV paths are cached per asset hash).
        for stop in client.take_stop_sounds() {
            status_with(|s| s.sounds.retain(|pb| {
                let source_matches = stop.source.is_none_or(|src| src == pb.source);
                let event_matches = stop.event.as_deref().is_none_or(|n| n == pb.event);
                !(source_matches && event_matches)
            }));
        }
        for ev in client.take_sounds() {
            if let Some(registry) = sound_registry.as_mut() {
                let p = client.position().unwrap_or([0.0, 0.0, 0.0]);
                if let Some(pb) = registry.playback(&ev, [p[0], p[1] + 1.62, p[2]]) {
                    status_with(|s| {
                        if s.sounds.len() >= 24 { s.sounds.remove(0); }
                        s.sounds.push(pb);
                    });
                }
            }
        }
        if count != last_chunk_count {
            last_chunk_count = count;
            last_change = Instant::now();
            if count == 1 || count % 16 == 0 {
                log_line(&format!("chunks received: {count}"));
            }
        }
        let block_updates = client.block_updates();
        if block_updates != last_block_updates {
            last_block_updates = block_updates;
            last_change = Instant::now();
            status_with(|s| { s.blocks = block_updates; s.destroyed = client.blocks_destroyed(); });
        }
        {
            let health = client.health();
            let food = client.food();
            let held_slot = client.held_slot();
            let (exp_progress, exp_level) = client.experience();
            let (screen, cursor) = screen_snapshot(&client);
            let (title_text, subtitle_text) = client.title();
            let (title_text, subtitle_text, action_bar) = (title_text.to_string(), subtitle_text.to_string(), client.action_bar().to_string());
            let boss_bars: Vec<(String, f32, i32)> = client.boss_bars().iter().map(|b| (b.name.clone(), b.progress, b.color)).collect();
            let raining = client.is_raining();
            let rain_level = client.rain_level();
            let thunder_level = client.thunder_level();
            let tab_header = client.tab_list().header.clone();
            let tab_footer = client.tab_list().footer.clone();
            let tab_players: Vec<(String, i32, i32)> = client.tab_list().listed().iter().map(|e| (
                if e.display_name.as_deref().unwrap_or("").is_empty() { e.name.clone() } else { e.display_name.clone().unwrap_or_default() },
                e.latency,
                client.team_for_player(&e.name).and_then(|t| t.color).unwrap_or(-1),
            )).collect();
            let sidebar: Option<(String, Vec<(String, i32)>)> = client.scoreboard().sidebar_view().map(|(title, rows)| (
                title,
                rows.into_iter().map(|(owner, score)| (owner, score)).collect(),
            ));
            let recipe_book = client.recipe_book();
            let recipe_revision = client.recipe_book_revision();
            let recipe_count = client.recipe_book_entries().len();
            let recipe_inventory_key = {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                if recipe_book.categories[0].1 {
                    recipe_revision.hash(&mut hasher);
                    for slot in (0..=8).chain(9..=35).chain(std::iter::once(40)) {
                        slot.hash(&mut hasher);
                        if let Some(stack) = client.inventory_item(slot) {
                            stack.item_id.hash(&mut hasher);
                            stack.count.hash(&mut hasher);
                        }
                    }
                }
                hasher.finish()
            };
            let trade_revision = client.merchant_revision();
            let trades_available = client.merchant_offers().is_some();
            let trade_container = client.merchant_offers().map(|m| m.container_id).unwrap_or(-1);
            let trade_count = client.merchant_offers().map(|m| m.offers.len()).unwrap_or(0);
            if trade_revision != last_trade_revision {
                last_trade_revision = trade_revision;
                let json = trade_list_json(&client);
                if let Ok(mut cache) = TRADE_CACHE.lock() { *cache = json; }
            }
            if recipe_revision != last_recipe_revision || recipe_inventory_key != last_recipe_key {
                last_recipe_revision = recipe_revision;
                last_recipe_key = recipe_inventory_key;
                let json = recipe_list_json(&client);
                if let Ok(mut cache) = RECIPE_CACHE.lock() { *cache = json; }
                recipe_list_revision = recipe_list_revision.wrapping_add(1);
            }
            let stonecutter_key = client.open_container().filter(|c| c.menu_type == 25).map(|c| {
                let input = c.slots.first().filter(|s| !s.is_empty()).map(|s| s.item_id).unwrap_or(0);
                (c.id, c.menu_type, input, c.properties.get(&0).copied().unwrap_or(-1), client.stonecutter_revision())
            });
            if stonecutter_key != last_stonecutter_key {
                last_stonecutter_key = stonecutter_key;
                let json = stonecutter_list_json(&client);
                if let Ok(mut cache) = STONECUTTER_CACHE.lock() { *cache = json; }
            }
            let loom_key = client.open_container().filter(|c| c.menu_type == 19).map(|c| {
                (c.id, c.properties.get(&0).copied().unwrap_or(-1), client.loom_patterns())
            });
            if loom_key != last_loom_key {
                last_loom_key = loom_key;
                let json = loom_list_json(&client);
                if let Ok(mut cache) = LOOM_CACHE.lock() { *cache = json; }
            }
            let advancement_revision = client.advancement_revision();
            if advancement_revision != last_advancement_revision {
                last_advancement_revision = advancement_revision;
                let (json, total, completed) = advancement_list_json(&client);
                advancement_count = total;
                advancement_completed = completed;
                if let Ok(mut cache) = ADVANCEMENT_CACHE.lock() { *cache = json; }
            }
            let advancement_toasts = client.show_advancements();
            let advancement_tab = client.selected_advancement_tab().map(|tab| tab.to_string());
            let held_map = client.held_item().and_then(|s| s.map_id).filter(|id| client.map(*id).is_some()).unwrap_or(-1);
            let map_revision = client.map_revision();
            let held_map_key = if held_map >= 0 { Some((held_map, map_revision)) } else { None };
            if held_map_key != last_held_map {
                last_held_map = held_map_key;
                let json = match held_map_key {
                    Some((id, _)) => client.map(id).map(|m| held_map_json(id, map_revision, m)).unwrap_or_else(|| "{\"available\":false}".to_string()),
                    None => "{\"available\":false}".to_string(),
                };
                if let Ok(mut cache) = MAP_CACHE.lock() { *cache = json; }
            }
            let dialog_revision = client.dialog_revision();
            if dialog_revision != last_dialog_revision {
                last_dialog_revision = dialog_revision;
                let json = dialog_json(client.dialog_screen(), dialog_revision);
                if let Ok(mut cache) = DIALOG_CACHE.lock() { *cache = json; }
            }
            let dialog_visible = client.dialog_visible();
            let command_suggestions_revision = client.command_suggestions_revision();
            if command_suggestions_revision != last_command_revision {
                last_command_revision = command_suggestions_revision;
                let json = command_suggestions_json(client.command_suggestions(), command_suggestions_revision);
                if let Ok(mut cache) = COMMAND_CACHE.lock() { *cache = json; }
            }
            let (command_suggestion_id, command_suggestion_start, command_suggestion_length, command_suggestion_count) =
                client.command_suggestions().map(|s| (s.id, s.start, s.length, s.entries.len())).unwrap_or((0, 0, 0, 0));
            status_with(|s| {
                s.health = health; s.food = food; s.held_slot = held_slot;
                s.exp_progress = exp_progress; s.exp_level = exp_level;
                if s.screen != screen { s.screen = screen; }
                if s.cursor != cursor { s.cursor = cursor; }
                let hotbar: Vec<(i32, String, String, i32)> = client.hotbar().into_iter().map(|(slot, stack)| (
                    slot,
                    stack.item_id_name().unwrap_or("minecraft:air").to_string(),
                    stack.display_name().unwrap_or("item").to_string(),
                    stack.count,
                )).collect();
                if hotbar != s.hotbar { s.hotbar = hotbar; }
                if s.chat.len() != client.chat().len() {
                    s.chat = client.chat().iter().rev().take(6).rev().cloned().collect();
                }
                if s.title != title_text { s.title = title_text; }
                if s.subtitle != subtitle_text { s.subtitle = subtitle_text; }
                if s.action_bar != action_bar { s.action_bar = action_bar; }
                if s.boss_bars != boss_bars { s.boss_bars = boss_bars; }
                if s.raining != raining { s.raining = raining; }
                if s.rain_level != rain_level { s.rain_level = rain_level; }
                if s.thunder_level != thunder_level { s.thunder_level = thunder_level; }
                if s.tab_header != tab_header { s.tab_header = tab_header; }
                if s.tab_footer != tab_footer { s.tab_footer = tab_footer; }
                if s.tab_players != tab_players { s.tab_players = tab_players; }
                if s.sidebar != sidebar { s.sidebar = sidebar; }
                let effects: Vec<(String, i32, i32)> = client.effects().iter().map(|e| (e.0.clone(), e.1, e.2)).collect();
                if s.effects != effects { s.effects = effects; }
                let cooldowns = client.cooldowns().to_vec();
                if s.cooldowns != cooldowns { s.cooldowns = cooldowns; }
                let sign_editor = client.sign_editor();
                if s.sign_editor != sign_editor { s.sign_editor = sign_editor; }
                let open_book = client.open_book();
                if s.open_book != open_book { s.open_book = open_book; }
                let (difficulty, locked) = client.difficulty();
                if s.difficulty != difficulty { s.difficulty = difficulty; }
                if s.difficulty_locked != locked { s.difficulty_locked = locked; }
                let in_combat = client.in_combat();
                if s.in_combat != in_combat { s.in_combat = in_combat; }
                let simulation_distance = client.simulation_distance();
                if s.simulation_distance != simulation_distance { s.simulation_distance = simulation_distance; }
                let title_times = client.title_times();
                if s.title_times != title_times { s.title_times = title_times; }
                let camera_entity = client.camera_entity();
                if s.camera_entity != camera_entity { s.camera_entity = camera_entity; }
                let spawn_position = client.spawn_position();
                if s.spawn_position != spawn_position { s.spawn_position = spawn_position; }
                if s.server_motd != client.server_motd() { s.server_motd = client.server_motd().to_string(); }
                if s.recipe_book != recipe_book.categories { s.recipe_book = recipe_book.categories; }
                if s.recipe_revision != recipe_revision { s.recipe_revision = recipe_revision; }
                if s.recipe_count != recipe_count { s.recipe_count = recipe_count; }
                if s.recipe_list_revision != recipe_list_revision { s.recipe_list_revision = recipe_list_revision; }
                if s.trades_available != trades_available { s.trades_available = trades_available; }
                if s.trade_container != trade_container { s.trade_container = trade_container; }
                if s.trade_count != trade_count { s.trade_count = trade_count; }
                if s.trade_revision != trade_revision { s.trade_revision = trade_revision; }
                if s.advancement_count != advancement_count { s.advancement_count = advancement_count; }
                if s.advancement_completed != advancement_completed { s.advancement_completed = advancement_completed; }
                if s.advancement_revision != advancement_revision { s.advancement_revision = advancement_revision; }
                if s.advancement_toasts != advancement_toasts { s.advancement_toasts = advancement_toasts; }
                if s.advancement_tab != advancement_tab { s.advancement_tab = advancement_tab; }
                if s.held_map != held_map { s.held_map = held_map; }
                if s.map_revision != map_revision { s.map_revision = map_revision; }
                if s.dialog_revision != dialog_revision { s.dialog_revision = dialog_revision; }
                if s.dialog_visible != dialog_visible { s.dialog_visible = dialog_visible; }
                if s.command_suggestions_revision != command_suggestions_revision { s.command_suggestions_revision = command_suggestions_revision; }
                if s.command_suggestion_id != command_suggestion_id { s.command_suggestion_id = command_suggestion_id; }
                if s.command_suggestion_start != command_suggestion_start { s.command_suggestion_start = command_suggestion_start; }
                if s.command_suggestion_length != command_suggestion_length { s.command_suggestion_length = command_suggestion_length; }
                if s.command_suggestion_count != command_suggestion_count { s.command_suggestion_count = command_suggestion_count; }
            });
        }
        pending_dirty.extend(client.drain_dirty_chunks());
        pending_dirty.retain(|k| client.world().chunks.contains_key(k));
        let mut geometry_changed = false;
        let removed: Vec<(i32, i32)> = chunk_meshes.keys().copied().filter(|k| !client.world().chunks.contains_key(k)).collect();
        for k in removed {
            chunk_meshes.remove(&k);
            renderer.remove_chunk(k);
            geometry_changed = true;
        }
        let stable = last_change.elapsed() >= Duration::from_millis(200);
        if !pending_dirty.is_empty() && client.is_play() && (stable || pending_dirty.len() <= 2) {
            let mut batch: Vec<(i32, i32)> = pending_dirty.iter().copied().take(4).collect();
            batch.sort_unstable();
            for k in &batch { pending_dirty.remove(k); }
            let meshes = xycl_render::mesh::build_chunks_mesh(client.world(), &batch, &mut models, &atlas, &mut geom_cache);
            for (k, m) in meshes {
                renderer.upload_chunk(&gpu, k, &m);
                chunk_meshes.insert(k, m);
            }
            geometry_changed = true;
        }
        if geometry_changed {
            status_with(|s| { s.chunks = count; s.meshed = chunk_meshes.len() as u64; });
        }
        // 服务器传送可能修改视角，先与客户端同步再叠加拖动输入。
        {
            let (cy, cp) = client.look();
            if (cy - yaw).abs() > 0.01 || (cp - pitch).abs() > 0.01 {
                yaw = cy;
                pitch = cp;
            }
        }
        {
            if let Ok(mut input) = INPUT.lock() {
                yaw -= input.0 * 0.15;
                pitch = (pitch + input.1 * 0.15).clamp(-89.0, 89.0);
                *input = (0.0, 0.0);
            }
        }
        client.set_look(yaw, pitch);
        if let Ok(m) = MOVE_INPUT.lock() {
            let jump = m.2 & 1 != 0;
            client.set_input(PlayerInput {
                forward: m.0 > 0.2,
                backward: m.0 < -0.2,
                right: m.1 > 0.2,
                left: m.1 < -0.2,
                jump,
                sneak: m.2 & 2 != 0,
                sprint: m.2 & 4 != 0,
            });
            let jump_pressed = jump && !jump_was_down;
            jump_was_down = jump;
            let abilities = client.abilities();
            if !abilities.can_fly {
                last_jump_tap = None;
            } else if jump_pressed {
                let mut flying = abilities.flying;
                if local_flight_toggle(&mut flying, &mut last_jump_tap, Instant::now()) {
                    let _ = client.send_player_abilities(flying);
                }
            }
        }
        let (want_mine, want_place, want_use_down, want_use_up) = match ACTION_INPUT.lock() {
            Ok(mut a) => { let p = a.1; a.1 = false; let d = a.2; a.2 = false; let u = a.3; a.3 = false; (a.0, p, d, u) }
            Err(_) => (false, false, false, false),
        };
        if want_mine && !mining_was {
            // Pressing dig with an entity under the crosshair attacks it instead of mining.
            if let Some(entity_id) = client.entity_target(3.5) {
                let _ = client.attack_entity(entity_id);
                status_with(|s| s.uses = client.uses());
                client.set_mining(false);
            } else {
                client.set_mining(true);
            }
        } else if !want_mine {
            client.set_mining(false);
        }
        mining_was = want_mine;
        let charge_kind = match client.held_item().and_then(|s| s.item_id_name()) {
            Some("minecraft:bow") => 1u8,
            Some("minecraft:crossbow") => 2u8,
            _ => 0u8,
        };
        if charge_kind == 0 {
            use_held = false;
            use_started = None;
        } else {
            if want_use_down && !use_held {
                use_held = true;
                use_started = Some(Instant::now());
                if let Err(e) = client.use_item() {
                    log_line(&format!("use item failed: {e}"));
                }
            }
            if want_use_up && use_held {
                use_held = false;
                use_started = None;
                if let Err(e) = client.release_use_item() {
                    log_line(&format!("release use failed: {e}"));
                }
            }
        }
        let use_charge = match (use_held, use_started, charge_kind) {
            (true, Some(started), 1) => local_bow_power(started.elapsed().as_secs_f32() * 20.0),
            (true, Some(started), 2) => (started.elapsed().as_secs_f32() / 1.25).min(1.0),
            _ => 0.0,
        };
        status_with(|s| s.use_charge = use_charge);
        if want_place && charge_kind == 0 {
            // Right-click a targeted entity (villager trade, animal breeding) when it is
            // closer than the targeted block; otherwise place/use against the block or air.
            let eye = {
                let p = client.position().unwrap_or([0.0, 0.0, 0.0]);
                [p[0], p[1] + xycl_game::player::EYE_HEIGHT, p[2]]
            };
            let block_hit = client.raycast(4.5);
            let block_distance = block_hit.map(|h| {
                let dx = h.location[0] as f64 - eye[0];
                let dy = h.location[1] as f64 - eye[1];
                let dz = h.location[2] as f64 - eye[2];
                (dx * dx + dy * dy + dz * dz).sqrt()
            });
            let entity_hit = client.entity_target_with_distance(3.0);
            if let Some((id, _)) = entity_hit.filter(|(_, d)| block_distance.is_none_or(|b| *d <= b)) {
                let sneak = MOVE_INPUT.lock().ok().map(|m| m.2 & 2 != 0).unwrap_or(false);
                if let Err(e) = client.interact_entity(id, 0, [0.0, 0.0, 0.0], sneak) {
                    log_line(&format!("interact failed: {e}"));
                }
            } else {
                match block_hit {
                    Some(hit) => { let _ = client.use_item_on(hit.pos, hit.face); }
                    None => { let _ = client.use_item(); }
                }
            }
            status_with(|s| s.uses = client.uses());
        }
        let state_table = xycl_render::blockstate::BlockStateTable::load();
        if xycl_render::entity::prepare_banners(client.world(), &mut entity_atlas, &banner_atlas, state_table) {
            renderer.set_entity_atlas(&gpu, &entity_atlas);
        }
        let mut entity_verts = xycl_render::entity::build_entity_mesh(
            client.entities(),
            &|kind| client.entity_type_name(kind as u32).map(String::from).or_else(|| xycl_game::builtin::entity_type_name(kind as u32).map(String::from)),
            &entity_atlas,
            client.world(),
            anim_start.elapsed().as_secs_f32(),
        );
        entity_verts.extend(xycl_render::entity::build_block_entity_mesh(
            client.world(),
            &entity_atlas,
            state_table,
            &|x, y, z| client.chest_open_amount(x, y, z),
        ));
        renderer.upload_entities(&gpu, &entity_verts);
        let item_verts = xycl_render::mesh::build_item_sprite_mesh(
            client.entities(),
            &|kind| client.entity_type_name(kind as u32).map(String::from).or_else(|| xycl_game::builtin::entity_type_name(kind as u32).map(String::from)),
            &icon_atlas,
            yaw,
            pitch,
            anim_start.elapsed().as_secs_f32(),
        );
        renderer.upload_item_sprites(&gpu, &item_verts);
        let cracks = client.active_cracks();
        let particles_present = !client.particles().is_empty();
        if cracks != last_cracks || particles_present || last_particles_present {
            let mut overlay = xycl_render::mesh::build_crack_mesh(&cracks, &atlas);
            overlay.extend(xycl_render::mesh::build_particle_mesh(client.particles().particles(), &atlas, yaw, pitch));
            renderer.upload_overlay(&gpu, &overlay);
            last_cracks = cracks;
            last_particles_present = particles_present;
        }
        let outline = if client.is_play() { client.raycast(4.5).map(|h| h.pos) } else { None };
        if outline != last_outline {
            last_outline = outline;
            let verts = outline.map(xycl_render::mesh::build_block_outline).unwrap_or_default();
            renderer.upload_outline(&gpu, &verts);
        }
        let pos = client.position().unwrap_or([0.0, 80.0, 0.0]);
        let camera = Camera {
            eye: [pos[0] as f32, pos[1] as f32 + 1.62, pos[2] as f32],
            yaw_deg: yaw,
            pitch_deg: pitch,
            fov_y_deg: 70.0,
            aspect,
        };
        let output = match surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                surface.configure(&gpu.device, &config);
                continue;
            }
            Err(wgpu::SurfaceError::Timeout) => continue,
            Err(e) => return Err(format!("获取绘制表面失败: {e}")),
        };
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("game-frame") });
        let day = client.day_time();
        let sky_bucket = day - day.rem_euclid(20);
        if sky_bucket != last_sky_bucket {
            last_sky_bucket = sky_bucket;
            renderer.upload_sky(&gpu, &xycl_render::mesh::build_sky_mesh(sky_bucket));
        }
        let held_name = client.held_item().filter(|st| !st.is_empty()).and_then(|st| st.item_id_name());
        let held_state = held_name.and_then(|name| models.table().find_state(name, &[]));
        let held_icon = if held_state.is_none() { held_name.and_then(|n| icon_atlas.cells.get(n).copied()) } else { None };
        if Some((held_state, held_icon)) != last_hand_state {
            last_hand_state = Some((held_state, held_icon));
            if let Some(s) = held_state {
                let verts = xycl_render::mesh::build_hand_mesh(&models.state_geometry(s), &atlas);
                renderer.upload_hand(&gpu, &verts);
                renderer.upload_hand_item(&gpu, &[]);
            } else {
                renderer.upload_hand(&gpu, &[]);
                let verts = held_icon.map(|cell| xycl_render::mesh::build_hand_item_mesh(cell, icon_atlas.width, icon_atlas.height, icon_atlas.cell)).unwrap_or_default();
                renderer.upload_hand_item(&gpu, &verts);
            }
        }
        let weather_dim = (1.0 - 0.25 * client.rain_level() - 0.1 * client.thunder_level()).clamp(0.3, 1.0);
        let weather_verts = xycl_render::mesh::build_weather_mesh(camera.eye, client.rain_level(), anim_start.elapsed().as_secs_f32(), false);
        renderer.upload_weather(&gpu, &weather_verts);
        let border = client.world_border();
        let border_verts = xycl_render::mesh::build_border_mesh(border.center_x, border.center_z, border.current_size(std::time::Instant::now()), camera.eye, 256.0);
        renderer.upload_border(&gpu, &border_verts);
        let cloud_verts = xycl_render::mesh::build_cloud_mesh(camera.eye, anim_start.elapsed().as_secs_f32());
        renderer.upload_clouds(&gpu, &cloud_verts);
        let fog_end = client.world().radius.unwrap_or(4).max(2) as f32 * 16.0;
        let eye = camera.eye;
        let eye_fluid = client.fluid_at(eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32);
        match eye_fluid {
            1 => {
                renderer.set_fog(0.0, 18.0);
                renderer.set_fog_color_override(Some([0.05, 0.18, 0.42]));
            }
            2 => {
                renderer.set_fog(0.0, 4.0);
                renderer.set_fog_color_override(Some([0.45, 0.14, 0.04]));
            }
            _ => {
                renderer.set_fog(fog_end * 0.75, fog_end);
                renderer.set_fog_color_override(None);
            }
        }
        let anim_tick = (anim_start.elapsed().as_millis() / 50) as u32;
        renderer.update_animated_atlas(&gpu, &atlas, anim_tick);
        renderer.render(&gpu, &mut encoder, &view, &depth_view, &camera, (xycl_render::gpu::sky_darken_for_time(day) * weather_dim).max(0.12));
        gpu.queue.submit(Some(encoder.finish()));
        output.present();
        status_with(|s| s.frames += 1);
        let elapsed = frame_start.elapsed();
        if elapsed < Duration::from_millis(16) {
            std::thread::sleep(Duration::from_millis(16) - elapsed);
        }
    }
    Ok(())
}


/// Convert a chunk read from a Java Anvil region file into a client chunk.
fn java_chunk_to_world(
    jc: &xycl_game::anvil::JavaChunk,
    table: &xycl_render::blockstate::BlockStateTable,
) -> Result<xycl_game::world::Chunk, String> {
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer, DEFAULT_SECTIONS};
    let empty = |v: i32| PalettedContainer { bits: 0, palette: vec![v], data: Vec::new() };
    let mut sections: Vec<ChunkSection> = (0..DEFAULT_SECTIONS)
        .map(|_| ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: empty(0), biomes: empty(-1) })
        .collect();
    for js in &jc.sections {
        let si = js.y + 4;
        if si < 0 || si as usize >= DEFAULT_SECTIONS { continue; }
        let mut palette_states: Vec<i32> = Vec::with_capacity(js.palette.len());
        for block in &js.palette {
            let props: Vec<(&str, &str)> = block.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let state = table
                .find_state(&block.name, &props)
                .or_else(|| table.find_state(&block.name, &[]))
                .unwrap_or(0);
            palette_states.push(state as i32);
        }
        let mut values = vec![0i32; 4096];
        let mut non_empty = 0u16;
        let mut fluid = 0u16;
        for (i, v) in values.iter_mut().enumerate() {
            let idx = js.values.get(i).copied().unwrap_or(0) as usize;
            let state = palette_states.get(idx).copied().unwrap_or(0);
            *v = state;
            if state != 0 { non_empty = non_empty.saturating_add(1); }
            if let Some(name) = table.block_name(state as u32) {
                if name == "minecraft:water" || name == "minecraft:lava" { fluid = fluid.saturating_add(1); }
            }
        }
        sections[si as usize] = ChunkSection {
            non_empty_blocks: non_empty,
            fluid_count: fluid,
            states: PalettedContainer::from_values(&values),
            biomes: empty(-1),
        };
    }
    // Column height of the highest sky-blocking block, used for an approximate sky-light column.
    let air_name = "minecraft:air";
    let mut top = [-65i32; 256];
    for (si, section) in sections.iter().enumerate() {
        if section.non_empty_blocks == 0 { continue; }
        for i in 0..4096usize {
            let state = section.states.value(i);
            if state == 0 { continue; }
            let Some(name) = table.block_name(state as u32) else { continue };
            if name == air_name || name.ends_with(":leaves") || name == "minecraft:water" { continue; }
            let ly = i >> 8;
            let col = i & 255;
            let wy = -64 + si as i32 * 16 + ly as i32;
            if wy > top[col] { top[col] = wy; }
        }
    }
    let mut sky_light: Vec<Option<Vec<u8>>> = Vec::with_capacity(DEFAULT_SECTIONS);
    for si in 0..DEFAULT_SECTIONS {
        let base = -64 + si as i32 * 16;
        let mut any_dark = false;
        for col in 0..256usize {
            if top[col] >= base { any_dark = true; break; }
        }
        if !any_dark { sky_light.push(None); continue; }
        let mut data = vec![0u8; 2048];
        for col in 0..256usize {
            for ly in 0..16usize {
                let wy = base + ly as i32;
                if wy > top[col] {
                    let idx = (ly << 8) | ((col & 15) << 4) | (col >> 4);
                    data[idx >> 1] |= 15 << ((idx & 1) * 4);
                }
            }
        }
        sky_light.push(Some(data));
    }
    Ok(Chunk {
        x: jc.x,
        z: jc.z,
        heightmaps: std::collections::HashMap::new(),
        sections,
        block_entities: Vec::new(),
        light: None,
        sky_light,
        block_light: Vec::new(),
    })
}

/// Insert Java chunks within `radius` of `center` and drop chunks beyond `radius + 1`.
fn stream_java_world(
    world: &mut xycl_game::world::World,
    save: &xycl_game::anvil::JavaSave,
    table: &xycl_render::blockstate::BlockStateTable,
    center: (i32, i32),
    radius: i32,
) -> Result<bool, String> {
    let mut changed = false;
    for dcx in -radius..=radius {
        for dcz in -radius..=radius {
            let key = (center.0 + dcx, center.1 + dcz);
            if world.chunks.contains_key(&key) { continue; }
            if let Some(jc) = save.chunks.get(&key) {
                let chunk = java_chunk_to_world(jc, table)?;
                world.insert_chunk(chunk);
                changed = true;
            }
        }
    }
    let far: Vec<(i32, i32)> = world
        .chunks
        .keys()
        .copied()
        .filter(|k| (k.0 - center.0).abs() > radius + 1 || (k.1 - center.1).abs() > radius + 1)
        .collect();
    for (cx, cz) in far { world.forget(cx, cz); changed = true; }
    world.center = Some(center);
    Ok(changed)
}
/// 单机模式：本地生成地形、玩家物理与挖掘/放置，不依赖服务器。
#[allow(clippy::too_many_arguments)]
/// Map a block name to the vanilla `block.<kind>` sound event family used for break/place/step sounds.
/// Bucket pickup result for a fluid block state; only sources (level 0) can be scooped.
fn local_cartography_consume_inputs(screen: &mut [Option<LocalStack>]) {
    for index in 0..2 {
        if let Some(stack) = screen[index].as_mut() {
            stack.count -= 1;
            if stack.count <= 0 { screen[index] = None; }
        }
    }
}

/// 结果取走后执行 MAP_POST_PROCESSING：LOCK 生成锁定副本、SCALE 生成放大一档的空白地图（新地图 id）。
fn local_cartography_post_process(result: &mut LocalStack, maps: &mut Vec<maps::LocalMap>) {
    let Some(post) = result.components.map_post_processing.take() else { return; };
    let Some(old_id) = result.components.map_id else { return; };
    let Some(original) = maps.iter().find(|m| m.id == old_id).cloned() else { return; };
    let new_id = maps::next_map_id(maps);
    let data = match post {
        0 => original.locked_copy(new_id),
        1 if original.scale < 4 => original.scaled_copy(new_id),
        _ => return,
    };
    maps.push(data);
    result.components.map_id = Some(new_id);
}

/// 使用空地图：分配新地图 id 并把主手的一张 minecraft:map 换成带 MAP_ID 的 filled_map。
fn local_use_empty_map(
    inventory: &mut LocalInventory,
    hotbar: i32,
    maps: &mut Vec<maps::LocalMap>,
    state_of: &dyn Fn(&str) -> u32,
    px: f64,
    pz: f64,
) -> bool {
    if !(0..9).contains(&hotbar) { return false; }
    let Some(st) = inventory.held(hotbar).cloned() else { return false; };
    if st.item != "minecraft:map" || st.count <= 0 { return false; }
    let id = maps::next_map_id(maps);
    let mut filled = LocalStack {
        item: "minecraft:filled_map".to_string(),
        state: state_of("minecraft:filled_map"),
        count: 1,
        ..Default::default()
    };
    filled.components.map_id = Some(id);
    if st.count > 1 && !inventory.can_fit_stack(&filled) { return false; }
    maps.push(maps::LocalMap::fresh(id, px.floor() as i32, pz.floor() as i32, 0));
    let slot = 36 + hotbar as usize;
    if st.count <= 1 {
        inventory.slots[slot] = None;
    } else if let Some(held) = inventory.slots[slot].as_mut() {
        held.count -= 1;
    }
    let left = inventory.add_stack(&filled);
    if left > 0 && inventory.slots[slot].is_none() {
        inventory.slots[slot] = Some(LocalStack { count: left, ..filled });
    }
    true
}

/// 地图内容指纹（颜色 + 装饰），用于判断采样后是否需要让 HUD 刷新。
fn local_map_fingerprint(map: &maps::LocalMap) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &map.colors {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for d in &map.decorations {
        for v in [d.type_id as i64, d.x as i64, d.y as i64, d.rotation as i64] {
            hash ^= v as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

fn local_bucket_fill_item(table: &xycl_render::blockstate::BlockStateTable, state: u32) -> Option<&'static str> {
    let item = match table.block_name(state)? {
        "minecraft:water" => "minecraft:water_bucket",
        "minecraft:lava" => "minecraft:lava_bucket",
        _ => return None,
    };
    let level = xycl_render::blockstate::parse_props(table.variant_key(state)).get("level").copied().unwrap_or("0");
    if level == "0" { Some(item) } else { None }
}
/// Item dropped when a block is broken in single-player (None means drop the block item itself).
/// 26.4 末影箱掉落：精准采集掉末影箱本身，否则掉 8 个黑曜石（内容保留在玩家末影箱存储中）。
fn local_ender_chest_drops(silk_touch: bool) -> (&'static str, i32) {
    if silk_touch { ("minecraft:ender_chest", 1) } else { ("minecraft:obsidian", 8) }
}

fn local_block_drop(block: &str) -> Option<&'static str> {
    let short = block.strip_prefix("minecraft:").unwrap_or(block);
    match short {
        "stone" => Some("minecraft:cobblestone"),
        "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => Some("minecraft:cauldron"),
        "grass_block" => Some("minecraft:dirt"),
        "coal_ore" | "deepslate_coal_ore" => Some("minecraft:coal"),
        "iron_ore" | "deepslate_iron_ore" => Some("minecraft:raw_iron"),
        "copper_ore" | "deepslate_copper_ore" => Some("minecraft:raw_copper"),
        "gold_ore" | "deepslate_gold_ore" => Some("minecraft:raw_gold"),
        "lapis_ore" | "deepslate_lapis_ore" => Some("minecraft:lapis_lazuli"),
        "diamond_ore" | "deepslate_diamond_ore" => Some("minecraft:diamond"),
        "redstone_ore" | "deepslate_redstone_ore" => Some("minecraft:redstone"),
        "redstone_wire" => Some("minecraft:redstone"),
        "redstone_wall_torch" => Some("minecraft:redstone_torch"),
        "tripwire" => Some("minecraft:string"),
        "oak_leaves" => Some("minecraft:oak_sapling"),
        _ => None,
    }
}

/// Applies a cauldron interaction result to the held hotbar slot (26.4
/// Build the entity list used by single-player pressure plates: the player,
/// local mobs (approximate hitboxes from `mobs::mob_size`) and dropped items.
fn local_plate_entities(
    player: &xycl_game::Player,
    player_alive: bool,
    mobs: &xycl_game::mobs::LocalMobs,
    drops: &xycl_game::drops::LocalDrops,
) -> Vec<plates::PlateEntity> {
    let mut out = Vec::new();
    if player_alive {
        let p = player.position;
        out.push(plates::PlateEntity { bbox: [p[0] - 0.3, p[1], p[2] - 0.3, p[0] + 0.3, p[1] + 1.8, p[2] + 0.3], living: true, item: false });
    }
    for mob in mobs.entities.values() {
        let (width, height) = xycl_game::mobs::mob_size(mob.kind);
        let p = mob.pos;
        out.push(plates::PlateEntity {
            bbox: [p[0] - width / 2.0, p[1], p[2] - width / 2.0, p[0] + width / 2.0, p[1] + height, p[2] + width / 2.0],
            living: true,
            item: false,
        });
    }
    for drop in drops.entities.values() {
        let p = drop.pos;
        out.push(plates::PlateEntity { bbox: [p[0] - 0.125, p[1], p[2] - 0.125, p[0] + 0.125, p[1] + 0.25, p[2] + 0.125], living: false, item: true });
    }
    out
}

/// Advance single-player pressure plates. Returns (position, transition) where
/// transition is Some(pressed) for a signal change and None when the plate was
/// removed (lost support). `next_checks` holds the scheduled re-check time for
/// pressed plates (20 ticks, 10 for weighted plates).
fn local_plate_tick(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    solid_states: &[bool],
    plate_positions: &mut std::collections::HashSet<[i32; 3]>,
    next_checks: &mut std::collections::HashMap<[i32; 3], u64>,
    entities: &[plates::PlateEntity],
    game_time: u64,
    drops: &mut xycl_game::drops::LocalDrops,
    block_drops: bool,
    edits: &mut Vec<[i64; 4]>,
) -> Vec<([i32; 3], Option<bool>)> {
    let mut out = Vec::new();
    let positions: Vec<[i32; 3]> = plate_positions.iter().copied().collect();
    for pos in positions {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let (Some(name), Some(kind)) = (table.block_name(state), table.block_name(state).and_then(plates::kind)) else {
            plate_positions.remove(&pos);
            next_checks.remove(&pos);
            continue;
        };
        let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
        if !solid_states.get(below as usize).copied().unwrap_or(false) {
            if world.set_block_state(pos[0], pos[1], pos[2], 0) {
                record_edit(edits, pos[0], pos[1], pos[2], 0);
                if block_drops {
                    drops.spawn(name, state, 1, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.2, pos[2] as f64 + 0.5], [0.0, 0.2, 0.0]);
                }
                out.push((pos, None));
            }
            plate_positions.remove(&pos);
            next_checks.remove(&pos);
            continue;
        }
        let current = plates::state_signal(table, state);
        if current > 0 {
            if let Some(&due) = next_checks.get(&pos) {
                if game_time < due {
                    continue;
                }
            }
        }
        let signal = plates::signal(kind, pos, entities);
        if signal != current {
            if let Some(next_state) = plates::state_for_signal(table, state, signal) {
                if next_state != state && world.set_block_state(pos[0], pos[1], pos[2], next_state) {
                    record_edit(edits, pos[0], pos[1], pos[2], next_state);
                    out.push((pos, Some(signal > 0)));
                }
            }
        }
        if signal > 0 {
            next_checks.insert(pos, game_time.saturating_add(kind.pressed_ticks()));
        } else {
            next_checks.remove(&pos);
        }
    }
    out
}

/// `createFilledResult`): survival bucket/bottle uses replace the item when the
/// stack empties, otherwise the container is added to the inventory (dropped at
/// the player's feet when full). Creative bucket uses keep the held item.
fn local_cauldron_apply_held(
    inventory: &mut LocalInventory,
    hotbar: i32,
    change: cauldron::HeldChange,
    drops: &mut xycl_game::drops::LocalDrops,
    player_pos: [f64; 3],
) {
    if !(0..9).contains(&hotbar) { return; }
    let index = 36 + hotbar as usize;
    match change {
        cauldron::HeldChange::Keep => {}
        cauldron::HeldChange::Replace(stack) => inventory.slots[index] = Some(stack),
        cauldron::HeldChange::ConsumeOne(stack) => {
            let count = inventory.slots[index].as_ref().map(|s| s.count).unwrap_or(0);
            if count <= 1 {
                inventory.slots[index] = Some(stack);
            } else {
                if let Some(current) = inventory.slots[index].as_mut() { current.count -= 1; }
                let spare = LocalStack { count: 1, ..stack };
                let leftover = inventory.add_stack(&spare);
                if leftover > 0 {
                    drops.spawn(&spare.item, spare.state, leftover, player_pos, [0.0, 0.2, 0.0]);
                }
            }
        }
    }
}

/// 单机近似方块硬度（26.4 常见方块，按原版数值取整）；空气/液体/基岩等不可破坏方块返回无穷。
fn local_block_hardness(block: &str) -> f32 {
    let s = block.strip_prefix("minecraft:").unwrap_or(block);
    if s.is_empty()
        || matches!(
            s,
            "air" | "cave_air" | "void_air" | "water" | "lava" | "bubble_column" | "fire" | "soul_fire"
                | "bedrock" | "barrier" | "light" | "command_block" | "chain_command_block"
                | "repeating_command_block" | "structure_block" | "jigsaw" | "end_portal_frame"
                | "end_portal" | "end_gateway"
        )
    {
        return f32::INFINITY;
    }
    if matches!(s, "obsidian" | "crying_obsidian" | "respawn_anchor") { return 50.0; }
    if signs::is_sign(block) { return 1.0; }
    if pot::is_pot_or_potted(block) { return 0.0; }
    if matches!(s, "wheat" | "carrots" | "potatoes" | "beetroots"
        | "pumpkin_stem" | "melon_stem" | "attached_pumpkin_stem" | "attached_melon_stem") { return 0.0; }
    if s == "ancient_debris" { return 30.0; }
    if s == "ender_chest" { return 22.5; }
    if matches!(s, "redstone_torch" | "redstone_wall_torch" | "tripwire" | "tripwire_hook") { return 0.0; }
    if s == "cauldron" || s.ends_with("_cauldron") { return 2.0; }
    if matches!(s, "anvil" | "chipped_anvil" | "damaged_anvil") { return 5.0; }
    if s == "deepslate" || s == "reinforced_deepslate" { return 3.0; }
    if s.contains("ore") { return if s.starts_with("deepslate_") { 4.5 } else { 3.0 }; }
    if matches!(
        s,
        "stone" | "cobblestone" | "mossy_cobblestone" | "granite" | "diorite" | "andesite" | "tuff"
            | "calcite" | "dripstone_block" | "pointed_dripstone" | "basalt" | "smooth_basalt"
            | "polished_basalt" | "blackstone" | "gilded_blackstone" | "polished_blackstone"
    ) {
        return if s == "stone" { 1.5 } else { 2.0 };
    }
    if matches!(
        s,
        "iron_block" | "gold_block" | "diamond_block" | "emerald_block" | "lapis_block"
            | "redstone_block" | "copper_block" | "netherite_block" | "coal_block"
            | "raw_iron_block" | "raw_gold_block" | "raw_copper_block"
    ) {
        return 5.0;
    }
    if s.contains("furnace") || s.contains("smoker") { return 3.5; }
    if s.contains("sandstone") { return 0.8; }
    if s.contains("terracotta") { return 1.25; }
    if s == "crafting_table" { return 2.25; }
    if matches!(s, "chest" | "trapped_chest" | "barrel") { return 2.5; }
    if s == "shulker_box" || s.ends_with("_shulker_box") { return 2.0; }
    if s.ends_with("_log") || s.ends_with("_wood") || s.contains("planks") || s.contains("fence")
        || s.contains("stairs") || s.contains("slab") || s.contains("door") || s.contains("trapdoor")
        || s.contains("_sign") || s.contains("bookshelf")
    {
        return 2.0;
    }
    if s.contains("leaves") { return 0.2; }
    if s.contains("glass") || s.contains("ice") { return 0.3; }
    if s.contains("netherrack") { return 0.4; }
    if s.contains("wool") || s.contains("carpet") { return 0.8; }
    if s.contains("dirt") || s.contains("grass") || s.contains("sand") || s.contains("gravel")
        || s.contains("clay") || s.contains("farmland") || s.contains("snow") || s.contains("podzol")
        || s.contains("mycelium")
    {
        return 0.5;
    }
    1.0
}

/// 工具类别（pickaxe/axe/shovel/空）与基础挖掘速度（金 12、下界合金 9、钻石 8、铁 6、石/铜 4、木 2）。
fn local_tool_kind(item: &str) -> (&'static str, f32) {
    let s = item.strip_prefix("minecraft:").unwrap_or(item);
    let kind = if s.ends_with("_pickaxe") {
        "pickaxe"
    } else if s.ends_with("_axe") {
        "axe"
    } else if s.ends_with("_shovel") {
        "shovel"
    } else {
        return ("", 1.0);
    };
    let speed = if s.starts_with("golden_") {
        12.0
    } else if s.starts_with("netherite_") {
        9.0
    } else if s.starts_with("diamond_") {
        8.0
    } else if s.starts_with("iron_") {
        6.0
    } else if s.starts_with("stone_") || s.starts_with("copper_") {
        5.0
    } else {
        2.0
    };
    (kind, speed)
}

/// 方块偏好的工具类别；pickaxe 类方块没有镐时挖掘更慢且不掉落。
fn local_block_tool(block: &str) -> &'static str {
    let s = block.strip_prefix("minecraft:").unwrap_or(block);
    if matches!(s, "redstone_wire" | "redstone_torch" | "lever") {
        return "";
    }
    if s == "redstone_lamp" {
        return "pickaxe";
    }
    if s.contains("ore") || s.contains("stone") || s.contains("deepslate") || s.contains("granite")
        || s.contains("diorite") || s.contains("andesite") || s.contains("basalt") || s.contains("blackstone")
        || s.contains("brick") || s.contains("terracotta") || s.contains("furnace") || s.contains("anvil")
        || s.contains("obsidian") || s.contains("netherrack") || s.contains("quartz") || s.contains("prismarine")
        || s.contains("purpur") || s.contains("concrete") || s.contains("cauldron")
        || (s.contains("_block") && (s.contains("iron") || s.contains("gold") || s.contains("diamond")
            || s.contains("emerald") || s.contains("lapis") || s.contains("redstone") || s.contains("copper")
            || s.contains("netherite") || s.contains("coal") || s.contains("raw_")))
    {
        "pickaxe"
    } else if s.ends_with("_log") || s.ends_with("_wood") || s.contains("planks") || s.contains("fence")
        || s.contains("stairs") || s.contains("slab") || s.contains("door") || s.contains("trapdoor")
        || s.contains("_sign") || s.contains("bookshelf") || s.contains("crafting_table") || s.contains("chest")
        || s.contains("barrel")
    {
        "axe"
    } else if s.contains("dirt") || s.contains("grass") || s.contains("sand") || s.contains("gravel")
        || s.contains("clay") || s.contains("farmland") || s.contains("snow") || s.contains("podzol")
        || s.contains("soul_soil")
    {
        "shovel"
    } else {
        ""
    }
}

/// 单机破坏一个方块所需秒数（原版公式：硬度 × (可掉落 1.5 / 不可掉落 5) / 工具速度）。
fn local_mining_seconds(block: &str, held: Option<&str>) -> f32 {
    let hardness = local_block_hardness(block);
    if !hardness.is_finite() { return f32::INFINITY; }
    let (kind, speed) = held.map(local_tool_kind).unwrap_or(("", 1.0));
    let material = local_block_tool(block);
    let correct = !material.is_empty() && kind == material;
    let harvest = material != "pickaxe" || correct;
    let effective = if correct { speed } else { 1.0 };
    hardness * if harvest { 1.5 } else { 5.0 } / effective
}

/// 单机挖掘耗时（含创造模式与效率附魔）：创造模式瞬间破坏可破坏方块，基岩等无硬度上限方块仍不可破坏。
fn local_mining_seconds_mode(block: &str, held: Option<&str>, creative: bool, efficiency: i32) -> f32 {
    let hardness = local_block_hardness(block);
    let mut seconds = local_mining_seconds(block, held);
    if efficiency > 0 && hardness.is_finite() {
        let (kind, speed) = held.map(local_tool_kind).unwrap_or(("", 1.0));
        let material = local_block_tool(block);
        if !material.is_empty() && kind == material {
            let harvest = material != "pickaxe" || kind == "pickaxe";
            let level = efficiency.min(255) as f32;
            let bonus = 1.0 + level * level;
            seconds = hardness * if harvest { 1.5 } else { 5.0 } / (speed + bonus);
        }
    }
    if creative && seconds.is_finite() { 0.0 } else { seconds }
}

/// 读取快捷栏物品上某个附魔的等级（单机组件，id 需带 minecraft: 前缀）。
fn local_held_enchantment(inventory: &LocalInventory, hotbar: i32, id: &str) -> i32 {
    if !(0..9).contains(&hotbar) { return 0; }
    inventory
        .held(hotbar)
        .and_then(|s| s.components.enchantments.iter().find(|(name, _)| name == id).map(|(_, level)| *level))
        .unwrap_or(0)
}

/// 单机保护附魔减伤：每级 4%（与原版 protection 的 4% EPF 一致），最多 20 级。
fn local_protection_multiplier(level: i32) -> f32 {
    (1.0 - 0.04 * level.clamp(0, 20) as f32).max(0.0)
}

/// 单机摔落保护减伤：每级 12%（与原版 feather falling 一致），最多 4 级。
fn local_feather_falling_multiplier(level: i32) -> f32 {
    (1.0 - 0.12 * level.clamp(0, 4) as f32).max(0.0)
}

/// 26.4 护甲（`ArmorMaterials`/`ArmorType`）：返回 (装备槽 0=头/1=胸/2=腿/3=脚, 护甲值, 韧性)。
fn local_armor_stats(item: &str) -> Option<(usize, i32, i32)> {
    let s = item.strip_prefix("minecraft:").unwrap_or(item);
    let (slot, material) = if let Some(m) = s.strip_suffix("_helmet") { (0usize, m) } else if let Some(m) = s.strip_suffix("_chestplate") { (1, m) } else if let Some(m) = s.strip_suffix("_leggings") { (2, m) } else if let Some(m) = s.strip_suffix("_boots") { (3, m) } else { return None; };
    // 26.4 makeDefense(boots, legs, chest, helm, body)
    let (helmet, chest, legs, boots, toughness) = match material {
        "leather" => (1, 3, 2, 1, 0),
        "copper" => (2, 4, 3, 1, 0),
        "chainmail" => (2, 5, 4, 1, 0),
        "iron" => (2, 6, 5, 2, 0),
        "golden" => (2, 5, 3, 1, 0),
        "diamond" => (3, 8, 6, 3, 2),
        "turtle" => (2, 0, 0, 0, 0),
        "netherite" => (3, 8, 6, 3, 3),
        _ => return None,
    };
    let value = match slot { 0 => helmet, 1 => chest, 2 => legs, _ => boots };
    if value <= 0 { return None; }
    Some((slot, value, toughness))
}

/// 已穿装备的 (护甲值合计, 韧性合计)。
fn local_armor_totals(inventory: &LocalInventory) -> (f32, f32) {
    let mut armor = 0.0f32;
    let mut toughness = 0.0f32;
    for index in 5..=8 {
        if let Some(stack) = inventory.slots.get(index).and_then(|s| s.as_ref()) {
            if let Some((_, value, tough)) = local_armor_stats(&stack.item) {
                armor += value as f32;
                toughness += tough as f32;
            }
        }
    }
    (armor, toughness)
}

/// CombatRules.getDamageAfterAbsorb：toughness=2+toughness/4，real=clamp(armor-damage/toughness, armor*0.2, 20)。
/// 吸收效果每级 +4 点护盾（最高 4 级生效），无效果时上限 0。
fn local_absorption_cap(amplifier: Option<i32>) -> f32 {
    amplifier.map_or(0.0, |amp| 4.0 * (amp.clamp(0, 3) + 1) as f32)
}

/// 先扣除吸收护盾，返回仍需由生命值承受的伤害。
fn local_absorb_damage(absorption: &mut f32, amount: f32) -> f32 {
    if !amount.is_finite() || amount <= 0.0 {
        return 0.0;
    }
    let absorbed = absorption.max(0.0).min(amount);
    *absorption = (*absorption - absorbed).max(0.0);
    amount - absorbed
}

/// 26.4 `Player.checkTotemDeathProtection` 的单机版：致命伤害时依次检查主手（36+hotbar）与副手（45）。
/// 消耗一个不死图腾，生命设为 1，清除全部效果并给予再生 II 900 刻、伤害吸收 II 100 刻、抗火 I 800 刻（45/5/40 秒）。
fn local_try_totem(
    inventory: &mut LocalInventory,
    hotbar: i32,
    health: &mut f32,
    effects: &mut Vec<(String, i32, i32)>,
    absorption: &mut f32,
    absorption_max: &mut f32,
    particles: &mut xycl_game::ParticleSystem,
    sound_registry: &mut Option<sound::SoundRegistry>,
    pos: [f64; 3],
) -> bool {
    let main_slot = if (0..9).contains(&hotbar) { 36 + hotbar as usize } else { 46 };
    let mut found = None;
    for slot in [main_slot, 45] {
        let has = inventory.slots.get(slot).and_then(|s| s.as_ref())
            .map(|s| s.item == "minecraft:totem_of_undying" && s.count > 0).unwrap_or(false);
        if has && found.is_none() { found = Some(slot); }
    }
    let Some(slot) = found else { return false; };
    if let Some(cell) = inventory.slots.get_mut(slot) {
        let mut empty = false;
        if let Some(stack) = cell.as_mut() {
            stack.count -= 1;
            if stack.count <= 0 { empty = true; }
        }
        if empty { *cell = None; }
    }
    *health = 1.0;
    effects.clear();
    potion::apply(effects, "regeneration", 1, 900);
    potion::apply(effects, "absorption", 1, 100);
    potion::apply(effects, "fire_resistance", 0, 800);
    *absorption = 8.0;
    *absorption_max = 8.0;
    let center = [pos[0], pos[1] + 1.0, pos[2]];
    particles.spawn_burst(center, [0.9, 0.85, 0.3], 24, 0.6, Some("particle/totem"));
    play_local_sound(sound_registry, "minecraft:item.totem.use", center, center, 1.0, 1.0);
    true
}

/// 26.4 盾牌槽位：主手（36+hotbar）优先，其次副手（45），需为盾牌且数量 > 0。
fn local_shield_slot(inventory: &LocalInventory, hotbar: i32) -> Option<usize> {
    let main_slot = if (0..9).contains(&hotbar) { 36 + hotbar as usize } else { 46 };
    for slot in [main_slot, 45] {
        let has = inventory.slots.get(slot).and_then(|s| s.as_ref())
            .map(|s| s.item == "minecraft:shield" && s.count > 0).unwrap_or(false);
        if has { return Some(slot); }
    }
    None
}

/// `BlocksAttacks.blockDelayTicks()`：盾牌 0.25 秒（5 刻）举起后才能格挡。
fn local_shield_raising(elapsed_secs: f64) -> bool {
    elapsed_secs >= 0.25
}

/// `LivingEntity.applyItemBlocking`：来源需在玩家水平前方 90° 锥内（dot >= 0）。
fn local_shield_faces(origin: [f64; 3], source: [f64; 3], yaw_degrees: f64) -> bool {
    let dx = source[0] - origin[0];
    let dz = source[2] - origin[2];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-9 { return false; }
    let yaw = yaw_degrees.to_radians();
    let dot = (dx / len) * (-yaw.sin()) + (dz / len) * yaw.cos();
    dot >= 0.0
}

/// `BlocksAttacks.ItemDamageFunction.apply`：dealt < 3 不扣耐久，否则 floor(1 + dealt)。
fn local_shield_item_damage(dealt: f32) -> i32 {
    if !(dealt >= 3.0) { return 0; }
    (1.0 + dealt).floor() as i32
}

/// 盾牌格挡后扣耐久；耐久归零移除盾牌并返回损坏物品名。
fn local_shield_hurt(inventory: &mut LocalInventory, slot: usize, dealt: f32) -> Option<String> {
    let loss = local_shield_item_damage(dealt);
    if loss <= 0 { return None; }
    let max = local_tool_max_damage("minecraft:shield").unwrap_or(336);
    let mut broken = false;
    if let Some(stack) = inventory.slots.get_mut(slot).and_then(|c| c.as_mut()) {
        stack.damage = stack.damage.saturating_add(loss);
        if stack.damage >= max { broken = true; }
    }
    if broken {
        if let Some(cell) = inventory.slots.get_mut(slot) { *cell = None; }
        Some("minecraft:shield".to_string())
    } else { None }
}

/// 对一批近战攻击来源逐个判断盾牌格挡：返回 (未格挡次数, 盾牌是否被使用, 损坏物品)。
fn local_shield_absorb_attacks(
    inventory: &mut LocalInventory,
    origin: [f64; 3],
    yaw_degrees: f64,
    raised_slot: Option<usize>,
    sources: &[[f64; 3]],
    dealt: f32,
) -> (usize, bool, Option<String>) {
    let mut unblocked = 0usize;
    let mut used = false;
    let mut broken = None;
    let slot = raised_slot.filter(|&slot| inventory.slots.get(slot).and_then(|c| c.as_ref())
        .map(|s| s.item == "minecraft:shield" && s.count > 0).unwrap_or(false));
    for source in sources {
        if let Some(slot) = slot {
            if local_shield_faces(origin, *source, yaw_degrees) {
                used = true;
                if let Some(item) = local_shield_hurt(inventory, slot, dealt) {
                    if broken.is_none() { broken = Some(item); }
                }
                continue;
            }
        }
        unblocked += 1;
    }
    (unblocked, used, broken)
}

fn local_armor_reduce(armor: f32, toughness: f32, damage: f32) -> f32 {
    if armor <= 0.0 || toughness < 0.0 || damage <= 0.0 { return damage; }
    let scale = 2.0 + toughness / 4.0;
    let real = (armor - damage / scale).clamp(armor * 0.2, 20.0);
    damage * (1.0 - real / 25.0)
}

/// 护甲受击掉耐久：每件损失 max(1, damage/4)，耐久归零移除并返回损坏物品名。
fn local_damage_armor(inventory: &mut LocalInventory, damage: f32) -> Vec<String> {
    let loss = ((damage / 4.0).floor() as i32).max(1);
    let mut broken = Vec::new();
    for index in 5..=8 {
        let Some(max) = inventory.slots.get(index).and_then(|s| s.as_ref()).and_then(|s| local_tool_max_damage(&s.item)) else { continue; };
        let mut remove = false;
        if let Some(s) = inventory.slots[index].as_mut() {
            s.damage = s.damage.saturating_add(loss);
            if s.damage >= max { broken.push(s.item.clone()); remove = true; }
        }
        if remove { inventory.slots[index] = None; }
    }
    broken
}

/// 单机抢夺额外掉落数量：0..=level 均匀分布（与 LootingEnchantFunction 的 nextInt(level+1) 一致）。
fn local_looting_bonus(level: i32, roll: u64) -> i32 {
    if level <= 0 { 0 } else { (roll % (level.clamp(1, 255) as u64 + 1)) as i32 }
}

/// 26.4 `#minecraft:undead` 实体标签（用于亡灵杀手增伤）。
fn local_mob_is_undead(short: &str) -> bool {
    matches!(short, "zombie" | "husk" | "drowned" | "skeleton" | "stray" | "wither_skeleton" | "bogged" | "phantom" | "zombie_villager" | "zombie_horse" | "skeleton_horse" | "zombified_piglin" | "zoglin" | "wither" | "camel_husk" | "zombie_nautilus" | "frostbite" | "parched")
}

/// 26.4 `#minecraft:arthropod` 实体标签（用于节肢杀手增伤）。
fn local_mob_is_arthropod(short: &str) -> bool {
    matches!(short, "bee" | "endermite" | "silverfish" | "spider" | "cave_spider")
}

/// 单机近战伤害：空手 1 点；锋利每级 +0.5（首级 +1，26.4 `minecraft:damage` 数据）；
/// 亡灵杀手/节肢杀手对对应实体标签每级 +2.5（首级即 2.5）。
fn local_melee_damage(sharpness: i32, smite: i32, bane: i32, target: &str) -> f32 {
    let mut damage = 1.0 + if sharpness > 0 { 0.5 * sharpness as f32 + 0.5 } else { 0.0 };
    if smite > 0 && local_mob_is_undead(target) { damage += 2.5 * smite as f32; }
    if bane > 0 && local_mob_is_arthropod(target) { damage += 2.5 * bane as f32; }
    damage
}

/// 时运额外掉落：仅对原版矿石/荧光石类方块生效，使用坐标哈希决定 0..=level 的额外数量。
fn local_fortune_extra(block: &str, level: i32, hx: i32, hy: i32, hz: i32) -> i32 {
    if level <= 0 { return 0; }
    let short = block.strip_prefix("minecraft:").unwrap_or(block);
    let applies = matches!(
        short,
        "coal_ore" | "deepslate_coal_ore" | "iron_ore" | "deepslate_iron_ore" | "copper_ore"
            | "deepslate_copper_ore" | "gold_ore" | "deepslate_gold_ore" | "redstone_ore"
            | "deepslate_redstone_ore" | "emerald_ore" | "deepslate_emerald_ore" | "lapis_ore"
            | "deepslate_lapis_ore" | "diamond_ore" | "deepslate_diamond_ore" | "nether_gold_ore"
            | "nether_quartz_ore" | "glowstone"
    );
    if !applies { return 0; }
    let mut hash = (hx as u32).wrapping_mul(73_856_093)
        ^ (hy as u32).wrapping_mul(19_349_663)
        ^ (hz as u32).wrapping_mul(83_492_791);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0x5BD1_E995);
    hash ^= hash >> 15;
    (hash % (level as u32 + 1)) as i32
}

/// 没有对应镐时石质/金属类方块不会掉落物品。
fn local_block_can_harvest(block: &str, held: Option<&str>) -> bool {
    if local_block_tool(block) != "pickaxe" { return true; }
    held.map(|h| local_tool_kind(h).0 == "pickaxe").unwrap_or(false)
}

/// 26.4 工具的默认最大耐久（来自官方数据报告 max_damage 组件；仅可损坏的挖掘/近战工具）。
fn local_tool_max_damage(item: &str) -> Option<i32> {
    let s = item.strip_prefix("minecraft:").unwrap_or(item);
    match s {
        "copper_axe" => Some(190),
        "copper_hoe" => Some(190),
        "copper_pickaxe" => Some(190),
        "copper_shovel" => Some(190),
        "copper_spear" => Some(190),
        "copper_sword" => Some(190),
        "diamond_axe" => Some(1561),
        "diamond_hoe" => Some(1561),
        "diamond_pickaxe" => Some(1561),
        "diamond_shovel" => Some(1561),
        "diamond_spear" => Some(1561),
        "diamond_sword" => Some(1561),
        "golden_axe" => Some(32),
        "golden_hoe" => Some(32),
        "golden_pickaxe" => Some(32),
        "golden_shovel" => Some(32),
        "golden_spear" => Some(32),
        "golden_sword" => Some(32),
        "iron_axe" => Some(250),
        "iron_hoe" => Some(250),
        "iron_pickaxe" => Some(250),
        "iron_shovel" => Some(250),
        "iron_spear" => Some(250),
        "iron_sword" => Some(250),
        "netherite_axe" => Some(2031),
        "netherite_hoe" => Some(2031),
        "netherite_pickaxe" => Some(2031),
        "netherite_shovel" => Some(2031),
        "netherite_spear" => Some(2031),
        "netherite_sword" => Some(2031),
        "flint_and_steel" => Some(64),
        "bow" => Some(384),
        "crossbow" => Some(465),
        "fishing_rod" => Some(64),
        "shield" => Some(336),
        "chainmail_boots" => Some(195),
        "chainmail_chestplate" => Some(240),
        "chainmail_helmet" => Some(165),
        "chainmail_leggings" => Some(225),
        "copper_boots" => Some(143),
        "copper_chestplate" => Some(176),
        "copper_helmet" => Some(121),
        "copper_leggings" => Some(165),
        "diamond_boots" => Some(429),
        "diamond_chestplate" => Some(528),
        "diamond_helmet" => Some(363),
        "diamond_leggings" => Some(495),
        "golden_boots" => Some(91),
        "golden_chestplate" => Some(112),
        "golden_helmet" => Some(77),
        "golden_leggings" => Some(105),
        "iron_boots" => Some(195),
        "iron_chestplate" => Some(240),
        "iron_helmet" => Some(165),
        "iron_leggings" => Some(225),
        "leather_boots" => Some(65),
        "leather_chestplate" => Some(80),
        "leather_helmet" => Some(55),
        "leather_leggings" => Some(75),
        "netherite_boots" => Some(481),
        "netherite_chestplate" => Some(592),
        "netherite_helmet" => Some(407),
        "netherite_leggings" => Some(555),
        "turtle_helmet" => Some(275),
        "shears" => Some(238),
        "stone_axe" => Some(131),
        "stone_hoe" => Some(131),
        "stone_pickaxe" => Some(131),
        "stone_shovel" => Some(131),
        "stone_spear" => Some(131),
        "stone_sword" => Some(131),
        "wooden_axe" => Some(59),
        "wooden_hoe" => Some(59),
        "wooden_pickaxe" => Some(59),
        "wooden_shovel" => Some(59),
        "wooden_spear" => Some(59),
        "wooden_sword" => Some(59),
        _ => None,
    }
}

/// 铁砧材料修复：26.4 ToolMaterial/MaterialItem 的 repairItems 标签（木/石/铜/铁/金/钻石/下界合金工具）。
/// 剪子没有 REPAIRABLE 组件，只能与另一把剪子合并。
fn local_tool_repair_materials(item: &str) -> Option<&'static [&'static str]> {
    const PLANKS: &[&str] = &[
        "minecraft:oak_planks", "minecraft:spruce_planks", "minecraft:birch_planks",
        "minecraft:jungle_planks", "minecraft:acacia_planks", "minecraft:dark_oak_planks",
        "minecraft:pale_oak_planks", "minecraft:crimson_planks", "minecraft:warped_planks",
        "minecraft:mangrove_planks", "minecraft:bamboo_planks", "minecraft:cherry_planks",
        "minecraft:poplar_planks",
    ];
    const STONE: &[&str] = &["minecraft:cobblestone", "minecraft:blackstone", "minecraft:cobbled_deepslate"];
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    let (material, kind) = short.rsplit_once('_')?;
    if !["sword", "axe", "pickaxe", "shovel", "hoe", "spear"].contains(&kind) { return None; }
    match material {
        "wooden" => Some(PLANKS),
        "stone" => Some(STONE),
        "copper" => Some(&["minecraft:copper_ingot"]),
        "iron" => Some(&["minecraft:iron_ingot"]),
        "golden" => Some(&["minecraft:gold_ingot"]),
        "diamond" => Some(&["minecraft:diamond"]),
        "netherite" => Some(&["minecraft:netherite_ingot"]),
        _ => None,
    }
}

/// 耐久附魔：roll % (level+1) != 0 时免于消耗耐久（与随机数 nextInt(level+1) > 0 等价，免消耗概率 level/(level+1)）。
fn local_unbreaking_keeps(level: i32, roll: u64) -> bool {
    level > 0 && roll % (level as u64 + 1) != 0
}

/// 手持工具消耗 1 点耐久；返回因本次消耗而损坏的物品名。非工具或已空手返回 None。
/// 耐久附魔按概率免消耗（由系统时钟纳秒提供 roll）。
fn local_damage_held_tool(inventory: &mut LocalInventory, hotbar: i32) -> Option<String> {
    if !(0..9).contains(&hotbar) { return None; }
    let index = 36 + hotbar as usize;
    let max = inventory.slots.get(index).and_then(|s| s.as_ref()).and_then(|s| local_tool_max_damage(&s.item))?;
    let unbreaking = local_held_enchantment(inventory, hotbar, "minecraft:unbreaking");
    if unbreaking > 0 {
        let roll = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        if local_unbreaking_keeps(unbreaking, roll) { return None; }
    }
    let mut broken = None;
    if let Some(s) = inventory.slots[index].as_mut() {
        s.damage = s.damage.saturating_add(1);
        if s.damage >= max {
            broken = Some(s.item.clone());
        }
    }
    if broken.is_some() { inventory.slots[index] = None; }
    broken
}

/// 26.4 的锄与锹通过 `minecraft:block_transformer` 组件作用于点击方块：
/// 锹把草方块/泥土/灰化土/砂土/菌丝/缠根泥土在下方有支撑且上方为空气时变成土径；
/// 锄把草方块/土径/泥土变成湿润度 0 的耕地、砂土变泥土（同样要求上方为空气），
/// 缠根泥土任意面直接变泥土。朝向点击面为下方（face 0）时不合格。
fn local_block_transformer_kind(item: &str) -> Option<&'static str> {
    if item.ends_with("_shovel") { Some("shovel") } else if item.ends_with("_hoe") { Some("hoe") } else { None }
}

/// `minecraft:air` 标签（干扰盒判断用）。
fn local_air_tag(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// 计算工具变形结果（目标方块名, 声音事件名）；不满足配方返回 None。
fn local_transformed_block(kind: &str, clicked: &str, above_air: bool, face_ok: bool) -> Option<(&'static str, &'static str)> {
    match kind {
        "shovel" if face_ok && above_air && matches!(clicked, "minecraft:grass_block" | "minecraft:dirt" | "minecraft:podzol" | "minecraft:coarse_dirt" | "minecraft:mycelium" | "minecraft:rooted_dirt") => Some(("minecraft:dirt_path", "minecraft:item.shovel.flatten")),
        "hoe" if clicked == "minecraft:rooted_dirt" => Some(("minecraft:dirt", "minecraft:item.hoe.till")),
        "hoe" if face_ok && above_air && clicked == "minecraft:coarse_dirt" => Some(("minecraft:dirt", "minecraft:item.hoe.till")),
        "hoe" if face_ok && above_air && matches!(clicked, "minecraft:grass_block" | "minecraft:dirt_path" | "minecraft:dirt") => Some(("minecraft:farmland", "minecraft:item.hoe.till")),
        _ => None,
    }
}


/// 单机落地伤害：下落超过 3 格后按 ceil(距离 - 3) 计算，1 点 = 半颗心。
fn local_fall_damage(drop: f64) -> f32 {
    if !drop.is_finite() || drop <= 3.0 { 0.0 } else { (drop - 3.0).ceil() as f32 }
}

/// 单机环境伤害状态：潜水氧气、着火刻数、岩浆伤害节拍（不写入存档，重进/重生重置）。
#[derive(Clone, Debug)]
struct LocalEnvironment {
    air: f64,
    fire_ticks: f64,
    lava_ticks: f64,
    fire_damage_ticks: f64,
    air_roll: u64,
}

impl Default for LocalEnvironment {
    fn default() -> Self {
        Self { air: 300.0, fire_ticks: 0.0, lava_ticks: 0.0, fire_damage_ticks: 0.0, air_roll: 0x243F_6A88_85A3_08D3 }
    }
}

impl LocalEnvironment {
    fn reset(&mut self) { *self = Self::default(); }

    /// 每帧推进环境伤害，返回本帧应扣除的伤害点数（1 点 = 半颗心）。
    /// 头在水中 300 刻后每秒 2 点溺水；接触岩浆每 0.5 秒 4 点并点燃 15 秒；
    /// 离水后着火每秒 1 点，入水或创造立即熄灭；抗火免疫岩浆/着火伤害。
    fn tick(&mut self, dt: f64, head_fluid: u8, feet_fluid: u8, fire_resistant: bool, creative: bool, respiration: i32, water_breathing: bool) -> f32 {
        let ticks = (dt.max(0.0) * 20.0).min(10.0);
        let mut damage = 0.0f32;
        let in_water = head_fluid == 1 || feet_fluid == 1;
        let in_lava = head_fluid == 2 || feet_fluid == 2;
        if creative {
            self.reset();
            return 0.0;
        }
        if in_water && !in_lava {
            self.fire_ticks = 0.0;
            self.fire_damage_ticks = 0.0;
            self.lava_ticks = 0.0;
        }
        if head_fluid == 1 && !in_lava {
            if water_breathing {
                self.air = (self.air + ticks * 4.0).min(300.0);
            } else {
                let mut remaining = ticks.floor() as i32;
                while remaining > 0 {
                    remaining -= 1;
                    if respiration > 0 {
                        self.air_roll = self.air_roll.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                        if (self.air_roll >> 33) % (respiration as u64 + 1) != 0 {
                            continue;
                        }
                    }
                    self.air -= 1.0;
                    if self.air <= -20.0 {
                        damage += 2.0;
                        self.air = 0.0;
                    }
                }
            }
        } else {
            self.air = (self.air + ticks * 4.0).min(300.0);
        }
        if in_lava {
            if fire_resistant {
                self.fire_ticks = 0.0;
                self.lava_ticks = 0.0;
            } else {
                self.fire_ticks = 300.0;
                self.lava_ticks += ticks;
                while self.lava_ticks >= 10.0 {
                    damage += 4.0;
                    self.lava_ticks -= 10.0;
                }
            }
        } else {
            self.lava_ticks = 0.0;
            if self.fire_ticks > 0.0 {
                self.fire_ticks = (self.fire_ticks - ticks).max(0.0);
                if fire_resistant {
                    self.fire_damage_ticks = 0.0;
                } else {
                    self.fire_damage_ticks += ticks;
                    while self.fire_damage_ticks >= 20.0 {
                        damage += 1.0;
                        self.fire_damage_ticks -= 20.0;
                    }
                }
            } else {
                self.fire_damage_ticks = 0.0;
            }
        }
        damage
    }
}

/// 单机简化睡觉：仅原版夜晚时段（12542..=23460 刻）可用床，入睡后时间跳到下一个清晨（24000 的倍数）。
fn local_sleep(day_time: &mut f64) -> bool {
    let ticks = day_time.rem_euclid(24000.0);
    if !(12542.0..=23460.0).contains(&ticks) { return false; }
    *day_time += 24000.0 - ticks;
    true
}

/// 单机游戏模式参数：creative/c/1 → 创造，survival/s/0 → 生存。
fn local_gamemode(value: &str) -> Option<bool> {
    match value {
        "creative" | "c" | "1" => Some(true),
        "survival" | "s" | "0" => Some(false),
        _ => None,
    }
}

/// 单机经验：原版升级所需经验（按当前等级 0 起步）。
fn local_xp_needed(level: i32) -> i64 {
    if level >= 30 {
        112 + (level as i64 - 30) * 9
    } else if level >= 15 {
        37 + (level as i64 - 15) * 5
    } else {
        7 + level as i64 * 2
    }
}

/// 单机经验：把总经验点分解为（等级，当前等级进度 0..=1）。
fn local_xp_progress(total: i64) -> (i32, f32) {
    let mut remaining = total.max(0);
    let mut level = 0i32;
    while level < 100_000 {
        let need = local_xp_needed(level);
        if remaining < need {
            return (level, (remaining as f32 / need as f32).clamp(0.0, 1.0));
        }
        remaining -= need;
        level += 1;
    }
    (level, 0.0)
}

/// 单机经验：达到指定等级所需的总经验点。
fn local_xp_total_for_level(level: i32) -> i64 {
    let mut total = 0i64;
    for l in 0..level.max(0) {
        total = total.saturating_add(local_xp_needed(l));
    }
    total
}

/// 单机挖掘经验：矿石给固定的简化经验值（原版是随机范围）。
fn local_block_xp(block: &str) -> i64 {
    match block.strip_prefix("minecraft:").unwrap_or(block) {
        "coal_ore" | "deepslate_coal_ore" | "nether_gold_ore" | "redstone_ore" | "deepslate_redstone_ore" => 1,
        "iron_ore" | "deepslate_iron_ore" | "copper_ore" | "deepslate_copper_ore" | "gold_ore" | "deepslate_gold_ore"
        | "nether_quartz_ore" | "lapis_ore" | "deepslate_lapis_ore" => 2,
        "diamond_ore" | "deepslate_diamond_ore" | "emerald_ore" | "deepslate_emerald_ore" => 3,
        _ => 0,
    }
}

/// 单机 /xp：<数量>[L] 增加，set <数量>[L] 设置，query 查询；L 后缀表示等级。
fn local_xp_command(rest: &str, xp: &mut i64) -> String {
    const USAGE: &str = "用法: /xp <数量>[L] | /xp set <数量>[L] | /xp query";
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let (mode, arg) = match tokens.as_slice() {
        [] => return USAGE.to_string(),
        ["query"] => ("query", None),
        ["set", value] => ("set", Some(*value)),
        ["add", value] => ("add", Some(*value)),
        [value] => ("add", Some(*value)),
        _ => return USAGE.to_string(),
    };
    if mode == "query" {
        let total = (*xp).max(0);
        let (level, progress) = local_xp_progress(total);
        return format!("经验等级: {level}，当前进度 {:.0}%，总经验 {total}", progress * 100.0);
    }
    let raw = arg.unwrap_or("");
    let (number, levels) = match raw.strip_suffix('L').or_else(|| raw.strip_suffix('l')) {
        Some(v) => (v, true),
        None => (raw, false),
    };
    let Ok(number) = number.parse::<i64>() else { return USAGE.to_string(); };
    if !(1..=1_000_000).contains(&number) { return "数量必须在 1 到 1000000 之间".to_string(); }
    let (current_level, _) = local_xp_progress(*xp);
    if mode == "set" {
        let total = if levels { local_xp_total_for_level(number.min(100_000) as i32) } else { number };
        *xp = total.min(1_000_000_000);
    } else {
        let delta = if levels {
            let mut delta = 0i64;
            for l in current_level..(current_level + number.min(100_000) as i32) {
                delta = delta.saturating_add(local_xp_needed(l));
            }
            delta
        } else {
            number
        };
        *xp = xp.saturating_add(delta).min(1_000_000_000);
    }
    let (level, _) = local_xp_progress(*xp);
    if mode == "set" {
        format!("已将经验值设为 {}（{level} 级）", *xp)
    } else {
        format!("已增加经验（{level} 级，总经验 {}）", *xp)
    }
}

/// 单机创造飞行开关：300ms 内连续两次按下跳跃切换飞行，返回本次是否发生切换。
fn local_flight_toggle(flying: &mut bool, last_jump_tap: &mut Option<Instant>, now: Instant) -> bool {
    if last_jump_tap.map_or(false, |previous| now.duration_since(previous) <= Duration::from_millis(300)) {
        *flying = !*flying;
        *last_jump_tap = None;
        true
    } else {
        *last_jump_tap = Some(now);
        false
    }
}

/// 单机简化重力方块（沙子、红沙、沙砾、可疑的沙/沙砾）：方块被破坏后让上方整列下落。
/// 返回移动的方块数量；每次移动都写入存档修改列表。
fn settle_falling_blocks(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    x: i32, y: i32, z: i32,
    edits: &mut Vec<[i64; 4]>,
    max_distance: i32,
) -> usize {
    let mut moved = 0;
    for yy in (y + 1)..=(y + max_distance) {
        let state = world.block_state(x, yy, z);
        if state == 0 { continue; }
        let Some(name) = table.block_name(state) else { continue; };
        let short = name.strip_prefix("minecraft:").unwrap_or(name);
        if !matches!(short, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel") {
            continue;
        }
        let mut dest = yy;
        while dest > y && world.block_state(x, dest - 1, z) == 0 {
            dest -= 1;
        }
        if dest == yy { continue; }
        if world.set_block_state(x, yy, z, 0) && world.set_block_state(x, dest, z, state) {
            record_edit(edits, x, yy, z, 0);
            record_edit(edits, x, dest, z, state);
            moved += 1;
        }
    }
    moved
}

/// 放置重力方块后让其落到下方第一个实心方块上（简化版单机行为）。
fn settle_placed_falling_block(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    x: i32, y: i32, z: i32,
    edits: &mut Vec<[i64; 4]>,
) -> usize {
    let Some(name) = table.block_name(world.block_state(x, y, z)) else { return 0; };
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    if !matches!(short, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel") {
        return 0;
    }
    let mut ground = y - 1;
    while ground > -64 && world.block_state(x, ground, z) == 0 {
        ground -= 1;
    }
    settle_falling_blocks(world, table, x, ground, z, edits, 64)
}

/// 单机简化饥饿：每 30 秒消耗 1 点饥饿值；饥饿值 >= 18 时每 4 秒回复 1 点生命；
/// 饥饿值为 0 时每 4 秒流失 1 点生命（最低保留 1 点，不致死）。
fn local_food_tick(
    food: &mut i32, health: &mut f32, food_ticks: &mut f64,
    regen_ticks: &mut f64, starve_ticks: &mut f64, hunger: Option<i32>, natural_regeneration: bool, dt: f64,
) {
    let interval = 30.0 / (1.0 + hunger.map_or(0, |amp| amp.clamp(0, 9) + 1) as f64);
    *food_ticks += dt;
    while *food_ticks >= interval {
        *food_ticks -= interval;
        if *food > 0 { *food -= 1; }
    }
    if natural_regeneration && *food >= 18 && *health < 20.0 {
        *regen_ticks += dt;
        while *regen_ticks >= 4.0 {
            *regen_ticks -= 4.0;
            *health = (*health + 1.0).min(20.0);
        }
        *starve_ticks = 0.0;
    } else if *food == 0 && *health > 1.0 {
        *starve_ticks += dt;
        while *starve_ticks >= 4.0 {
            *starve_ticks -= 4.0;
            *health = (*health - 1.0).max(1.0);
        }
        *regen_ticks = 0.0;
    } else {
        *regen_ticks = 0.0;
        *starve_ticks = 0.0;
    }
}

/// 吃一个食物：仅 26.4 食物表或牛奶桶可食用；饥饿值未满（或始终可食用）时恢复
/// `food_nutrition(item)`，返回是否吃掉了物品。
fn local_eat(food: &mut i32, item: &str) -> bool {
    if !food::is_consumable(item) { return false; }
    if !food::always_edible(item) && *food >= 20 { return false; }
    let restore = craft::food_nutrition(item).unwrap_or(0);
    *food = (*food + restore).min(20);
    true
}

fn block_sound_kind(block: &str) -> &'static str {
    let n = block.rsplit(':').next().unwrap_or(block);
    if n.contains("grass") || n.contains("leaves") || n.contains("moss") || n.contains("fern") || n.contains("vine")
        || n.contains("bamboo") || n.contains("wheat") || n.contains("crop") || n.contains("flower")
        || n.contains("sapling") || n.contains("sugar") || n.contains("kelp") || n.contains("seagrass")
        || n.contains("lily") || n.contains("roots") || n.contains("petals") || n.contains("carrot")
        || n.contains("potato") || n.contains("beetroot") || n.contains("stem")
    {
        "grass"
    } else if n.contains("dirt") || n.contains("clay") || n.contains("gravel") || n.contains("mud") || n.contains("soul") {
        "gravel"
    } else if n.contains("sand") {
        "sand"
    } else if n.contains("snow") {
        "snow"
    } else if n.contains("glass") {
        "glass"
    } else if n.contains("wool") || n.contains("carpet") {
        "wool"
    } else if n.contains("copper") {
        "copper"
    } else if n.contains("deepslate") || n.contains("blackstone") || n.contains("basalt") {
        "deepslate"
    } else if n.contains("log") || n.contains("planks") || n.contains("wood") || n.contains("fence") || n.contains("door")
        || n.contains("trapdoor") || n.contains("sign") || n.contains("chest") || n.contains("barrel")
        || n.contains("crafting_table") || n.contains("bookshelf")
        || n.contains("pumpkin") || n.contains("melon")
    {
        "wood"
    } else if n.contains("iron") || n.contains("anvil") || n.contains("bell") || n.contains("rail")
        || n.contains("chain") || n.contains("ladder")
    {
        "metal"
    } else {
        "stone"
    }
}

fn play_local_sound(
    registry: &mut Option<sound::SoundRegistry>,
    event: &str,
    pos: [f64; 3],
    listener: [f64; 3],
    volume: f32,
    pitch: f32,
) {
    let Some(reg) = registry.as_mut() else { return };
    let ev = xycl_game::SoundEvent {
        event: event.to_string(),
        source: 4,
        pos,
        entity: None,
        volume,
        pitch,
        seed: 0,
    };
    if let Some(pb) = reg.playback(&ev, listener) {
        status_with(|s| {
            if s.sounds.len() >= 24 { s.sounds.remove(0); }
            s.sounds.push(pb);
        });
    }
}

/// Nearest local mob hit by a camera ray (feet position plus a 0.7 x 1.8 box).
fn local_entity_target(
    entities: &std::collections::HashMap<i32, xycl_game::Entity>,
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
) -> Option<i32> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-9 { return None; }
    let d = [dir[0] / len, dir[1] / len, dir[2] / len];
    let mut best: Option<(f64, i32)> = None;
    for (id, entity) in entities {
        let half = 0.35;
        let min = [entity.pos[0] - half, entity.pos[1], entity.pos[2] - half];
        let max = [entity.pos[0] + half, entity.pos[1] + 1.8, entity.pos[2] + half];
        let (mut tmin, mut tmax) = (0.0f64, reach);
        let mut hit = true;
        for axis in 0..3 {
            if d[axis].abs() < 1e-9 {
                if eye[axis] < min[axis] || eye[axis] > max[axis] { hit = false; break; }
            } else {
                let t1 = (min[axis] - eye[axis]) / d[axis];
                let t2 = (max[axis] - eye[axis]) / d[axis];
                let (lo, hi) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
                tmin = tmin.max(lo);
                tmax = tmax.min(hi);
                if tmin > tmax { hit = false; break; }
            }
        }
        if hit && best.map(|(t, _)| tmin < t).unwrap_or(true) { best = Some((tmin, *id)); }
    }
    best.map(|(_, id)| id)
}

/// (light_block, emission) for a block state, used by the local light flood fill.
fn local_light_props(state: u32, table: &xycl_render::blockstate::BlockStateTable, solids: &[bool]) -> (u8, u8) {
    if state == 0 { return (0, 0); }
    let Some(name) = table.block_name(state) else { return (0, 0) };
    let solid = *solids.get(state as usize).unwrap_or(&true);
    xycl_game::light::block_light_props(name, solid)
}

fn run_local_loop(
    game_dir: &str,
    jar_path: &std::path::Path,
    world_name: Option<&str>,
    models: &mut BlockModels,
    atlas: &Atlas,
    entity_atlas: &xycl_render::entity::EntityAtlas,
    icon_atlas: &xycl_render::icons::IconAtlas,
    renderer: &mut WorldRenderer,
    gpu: &Gpu,
    surface: &mut wgpu::Surface<'_>,
    config: &mut wgpu::SurfaceConfiguration,
    depth_view: &wgpu::TextureView,
    solid_states: Vec<bool>,
    mut sound_registry: Option<sound::SoundRegistry>,
) -> Result<(), String> {
    use xycl_game::local::{ensure_around_ores, raycast, raycast_hit, LocalWorld, OreIds, TerrainIds};
    use xycl_game::Player;
    use xycl_render::blockstate::BlockStateTable;
    log_line("starting single-player world");
    let fluid_states = models.fluid_table();
    let table = BlockStateTable::load();
    let pick = |name: &str| table.find_state(name, &[]).ok_or_else(|| format!("客户端缺少方块状态 {name}"));
    let ids = TerrainIds {
        stone: pick("minecraft:stone")?,
        dirt: pick("minecraft:dirt")?,
        grass: table.find_state("minecraft:grass_block", &[("snowy", "false")]).ok_or_else(|| "missing grass_block".to_string())?,
        sand: pick("minecraft:sand")?,
        log: table.find_state("minecraft:oak_log", &[("axis", "y")]).ok_or_else(|| "missing oak_log".to_string())?,
        leaves: table.find_state("minecraft:oak_leaves", &[("persistent", "false"), ("distance", "1"), ("waterlogged", "false")]).ok_or_else(|| "missing oak_leaves".to_string())?,
        water: pick("minecraft:water")?,
        snow: pick("minecraft:snow_block")?,
        gravel: pick("minecraft:gravel")?,
    };
    let mut inventory = LocalInventory::new(&[
        ("minecraft:dirt".to_string(), ids.dirt),
        ("minecraft:stone".to_string(), ids.stone),
        ("minecraft:sand".to_string(), ids.sand),
        ("minecraft:oak_log".to_string(), ids.log),
        ("minecraft:torch".to_string(), pick("minecraft:torch")?),
        ("minecraft:glowstone".to_string(), pick("minecraft:glowstone")?),
        ("minecraft:oak_planks".to_string(), pick("minecraft:oak_planks")?),
        ("minecraft:cobblestone".to_string(), pick("minecraft:cobblestone")?),
        ("minecraft:glass".to_string(), pick("minecraft:glass")?),
    ]);
    let recipes = match craft::load_from_jar(jar_path) {
        Ok(r) => {
            log_line(&format!("crafting recipes loaded shaped={} shapeless={} smelting={}", r.shaped_count(), r.shapeless_count(), r.smelting_count()));
            r
        }
        Err(e) => {
            log_line(&format!("crafting recipes unavailable: {e}"));
            craft::Recipes::default()
        }
    };
    let item_state = |item: &str| table.find_state(item, &[]).unwrap_or(0);
    // 单机配方书：2x2 合成格或已打开的 3x3 工作台决定可摆放的配方列表。
    let mut local_recipe_filtering = false;
    let mut local_recipe_open = false;
    let mut local_book_grid = 2usize;
    let mut local_book = recipes.book_recipes(local_book_grid);
    let mut local_recipe_revision = 0u64;
    let mut last_local_recipe_key: Option<(usize, bool, u64)> = None;
    let mut local_held = 0i32;
    let saves_root = std::path::Path::new(game_dir).join("saves");
    let java_save = match world_name {
        Some(name) => {
            let dir = saves_root.join(name);
            log_line(&format!("loading Java world {} from {}", name, dir.display()));
            Some(xycl_game::anvil::JavaSave::load(&dir).map_err(|e| format!("读取存档 {name} 失败: {e}"))?)
        }
        None => None,
    };
    let save_path = match (world_name, &java_save) {
        (Some(name), Some(_)) => saves_root.join(name).join("xycl_edits.json"),
        _ => local_save_path(game_dir),
    };
    let save = std::fs::read_to_string(&save_path)
        .ok()
        .and_then(|t| serde_json::from_str::<LocalSave>(&t).ok())
        .unwrap_or_default();
    if !save.inventory.is_empty() {
        inventory.slots = vec![None; 46];
        for s in &save.inventory {
            if (0..46).contains(&s.slot) {
                inventory.slots[s.slot as usize] = Some(LocalStack { item: s.item.clone(), state: s.state as u32, count: s.count as i32, damage: s.damage.clamp(0, i32::MAX as i64) as i32, components: s.components.clone(), ..Default::default() });
            }
        }
    }
    inventory.recompute_craft(&recipes, &item_state);
    inventory.enchanting_seed = if save.enchant_seed == 0 { enchant::DEFAULT_SEED } else { save.enchant_seed as u64 };
    let mut local_chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
    for chest in &save.chests {
        let mut slots: Vec<Option<LocalStack>> = vec![None; 27];
        for s in &chest.slots {
            if (0..27).contains(&s.slot) {
                slots[s.slot as usize] = Some(LocalStack { item: s.item.clone(), state: s.state as u32, count: s.count as i32, damage: s.damage.clamp(0, i32::MAX as i64) as i32, components: s.components.clone(), ..Default::default() });
            }
        }
        local_chests.insert([chest.x as i32, chest.y as i32, chest.z as i32], slots);
    }
    let mut local_ender_chest: Vec<Option<LocalStack>> = vec![None; 27];
    for s in &save.ender_chest {
        if (0..27).contains(&s.slot) {
            local_ender_chest[s.slot as usize] = Some(LocalStack { item: s.item.clone(), state: s.state as u32, count: s.count as i32, damage: s.damage.clamp(0, i32::MAX as i64) as i32, components: s.components.clone(), ..Default::default() });
        }
    }
    let mut local_campfires: std::collections::HashMap<[i32; 3], LocalCampfire> = std::collections::HashMap::new();
    for camp in &save.campfires {
        local_campfires.insert([camp.x as i32, camp.y as i32, camp.z as i32], LocalCampfire::from_save(camp));
    }
    let mut local_jukeboxes: std::collections::HashMap<[i32; 3], jukebox::Jukebox> = std::collections::HashMap::new();
    for jukebox_save in &save.jukeboxes {
        local_jukeboxes.insert([jukebox_save.x as i32, jukebox_save.y as i32, jukebox_save.z as i32], local_jukebox_from_save(jukebox_save));
    }
    let mut local_jukebox_scan: usize = 0;
    let mut local_lecterns: std::collections::HashMap<[i32; 3], LocalLectern> = std::collections::HashMap::new();
    for lectern_save in &save.lecterns {
        let entry = LocalLectern::from_save(lectern_save);
        if entry.has_book() {
            local_lecterns.insert([lectern_save.x as i32, lectern_save.y as i32, lectern_save.z as i32], entry);
        }
    }
    let mut local_notes: std::collections::HashMap<[i32; 3], note::NoteBlock> = save.notes.iter().map(|entry| ([entry.x as i32, entry.y as i32, entry.z as i32], local_note_from_save(entry))).collect();
    let mut local_note_scan: usize = 0;
    let mut local_shelves: std::collections::HashMap<[i32; 3], bookshelf::Shelf> = save.shelves.iter()
        .filter(|s| s.slots.iter().any(|st| st.count > 0 && bookshelf::is_book(&st.item)) || s.last_interacted >= 0)
        .map(|s| ([s.x as i32, s.y as i32, s.z as i32], local_shelf_from_save(s)))
        .collect();
    let mut local_signs: std::collections::HashMap<[i32; 3], signs::LocalSign> = save.signs.iter()
        .map(|s| ([s.x as i32, s.y as i32, s.z as i32], local_sign_from_save(s)))
        .collect();
    let mut local_sign_editor: Option<([i32; 3], bool)> = None;
    let mut open_chest_pos: Option<[i32; 3]> = None;
    let mut edits: Vec<[i64; 4]> = save.blocks.clone();
    let mut local_plates: std::collections::HashSet<[i32; 3]> = edits.iter().filter(|e| table.block_name(e[3] as u32).map(plates::is_plate).unwrap_or(false)).map(|e| [e[0] as i32, e[1] as i32, e[2] as i32]).collect();
    let mut local_plate_next: std::collections::HashMap<[i32; 3], u64> = std::collections::HashMap::new();
    let mut local_plate_scan: usize = 0;
    let mut local_daylights: std::collections::HashSet<[i32; 3]> = edits.iter().filter(|e| table.block_name(e[3] as u32) == Some("minecraft:daylight_detector")).map(|e| [e[0] as i32, e[1] as i32, e[2] as i32]).collect();
    let mut local_daylight_scan: usize = 0;
    let ores = OreIds {
        coal: table.find_state("minecraft:coal_ore", &[]).unwrap_or(0),
        iron: table.find_state("minecraft:iron_ore", &[]).unwrap_or(0),
        copper: table.find_state("minecraft:copper_ore", &[]).unwrap_or(0),
        gold: table.find_state("minecraft:gold_ore", &[]).unwrap_or(0),
        lapis: table.find_state("minecraft:lapis_ore", &[]).unwrap_or(0),
        diamond: table.find_state("minecraft:diamond_ore", &[]).unwrap_or(0),
        redstone: table.find_state("minecraft:redstone_ore", &[]).unwrap_or(0),
    };
    let (mut world, world_spawn) = match &java_save {
        Some(java) => (xycl_game::world::World::default(), java.spawn),
        None => {
            let local = LocalWorld::new_with_ores(ids, ores, 2);
            let spawn = local.spawn_point();
            (local.world, spawn)
        }
    };
    let mut local_spawn: Option<[f64; 3]> = save.spawn.filter(|p| p.iter().all(|v| v.is_finite()));
    if let Some(p) = local_spawn.as_mut() {
        p[0] = p[0].clamp(-2.999e7, 2.999e7);
        p[1] = p[1].clamp(-64.0, 320.0);
        p[2] = p[2].clamp(-2.999e7, 2.999e7);
    }
    let mut spawn = local_spawn.unwrap_or(world_spawn);
    // Spawn a handful of passive mobs around the spawn point that wander on the terrain.
    let mob_kinds: Vec<i32> = xycl_game::mobs::MOB_IDS
        .iter()
        .filter_map(|name| xycl_game::builtin::entity_type_id(name).map(|k| k as i32))
        .collect();
    let mob_count = if java_save.is_some() { 0 } else { 14 };
    let mut local_mobs = if save.mobs.is_empty() {
        xycl_game::mobs::LocalMobs::spawn(spawn, &mob_kinds, mob_count, 0x5EED_1234_ABCD_9876)
    } else {
        xycl_game::mobs::LocalMobs::spawn(spawn, &[], 0, 0x5EED_1234_ABCD_9876)
    };
    // Hostile mobs summoned by command survive the daylight cull that clears night spawns.
    let mut summoned_hostiles: std::collections::HashSet<i32> = std::collections::HashSet::new();
    local_mobs_restore(&mut local_mobs, &save.mobs, &mut summoned_hostiles);
    let hostile_kinds: Vec<i32> = xycl_game::mobs::HOSTILE_IDS
        .iter()
        .filter_map(|name| xycl_game::builtin::entity_type_id(name).map(|k| k as i32))
        .collect();
    let mut local_health = save.health.clamp(1.0, 20.0);
    let mut local_food = save.food.clamp(0, 20);
    let mut local_creative = save.creative;
    let mut local_gamerules = save.gamerules.clone();
    let mut local_xp = save.xp.max(0);
    let mut local_loot_roll: u64 = 0x1234_5678_9ABC_DEF0;
    let mut local_effects: Vec<(String, i32, i32)> = save.effects.clone();
    let mut local_absorption = if save.absorption.is_finite() { save.absorption.clamp(0.0, 2048.0) } else { 0.0 };
    let mut local_absorption_max = 0.0f32;
    let mut local_food_rng: u64 = 0xA5A5_5A5A_1234_5678;
    let mut local_brew_ticks = 0.0f64;
    let mut local_beacon_ticks = 0.0f64;
    let mut last_local_loom_json = String::new();
    let mut local_effect_ticks = 0.0f64;
    let mut local_regen_effect_ticks = 0.0f64;
    let mut local_poison_effect_ticks = 0.0f64;
    let mut local_flying = false;
    let mut jump_was_down = false;
    let mut last_jump_tap: Option<Instant> = None;
    let mut local_command_revision: u64 = 0;
    let mut local_food_ticks = 0.0f64;
    let mut local_regen_ticks = 0.0f64;
    let mut local_starve_ticks = 0.0f64;
    let mut player_dead = false;
    let mut respawn_at: Option<Instant> = None;
    let mut local_drops = local_drops_from_save(&save.drops);
    let mut player = Player::new(spawn, 0.0, 0.0);
    if save.player[0] != 0.0 || save.player[1] != 0.0 || save.player[2] != 0.0 {
        player.position = [save.player[0], save.player[1], save.player[2]];
        player.yaw = save.player[3] as f32;
        player.pitch = save.player[4] as f32;
    }
    let start_center = ((player.position[0].floor() as i32) >> 4, (player.position[2].floor() as i32) >> 4);
    if let Some(java) = &java_save {
        stream_java_world(&mut world, java, &table, start_center, 2)?;
    } else {
        ensure_around_ores(&mut world, &ids, &ores, start_center, 2);
    }
    apply_save_edits(&mut world, &edits);
    register_saved_tripwire(&mut world, &table, &edits);
    for (pos, entry) in &local_notes {
        if entry.powered && table.block_name(world.block_state(pos[0], pos[1], pos[2])) == Some("minecraft:note_block") {
            world.note_powered.insert(*pos);
        }
    }
    xycl_game::light::relight_region(&mut world, start_center.0, start_center.1, 2, &|state| local_light_props(state, &table, &solid_states));
    let chunks_total = world.chunks.len() as u64;
    let (mut yaw, mut pitch) = (player.yaw, player.pitch);
    let mut chunk_meshes: std::collections::HashMap<(i32, i32), xycl_render::mesh::ChunkMesh> = std::collections::HashMap::new();
    let mut geom_cache = std::collections::HashMap::new();
    let mut pending_dirty: std::collections::HashSet<(i32, i32)> = world.chunks.keys().copied().collect();
    let mut mining_timer = 0.0f64;
    let mut mining_target: Option<(i32, i32, i32)> = None;
    let mut uses = 0u64;
    let mut destroyed = 0u64;
    let aspect = config.width as f32 / config.height.max(1) as f32;
    status_with(|s| { s.connected = true; s.chunks = chunks_total; s.meshed = 0; });
    let mut last_frame = Instant::now();
    let mut last_recenter = Instant::now();
    let mut chunks_total = chunks_total;
    let mut day_time = if save.day_time.is_finite() { save.day_time.rem_euclid(24000.0) } else { 6000.0 };
    let mut local_weather = save.weather.clone();
    let mut last_cracks: Vec<([i32; 3], u8)> = Vec::new();
    let mut last_crack_verts: Vec<xycl_render::mesh::Vertex> = Vec::new();
    let mut local_particles = xycl_game::ParticleSystem::new();
    let mut last_outline: Option<[i32; 3]> = None;
    let mut last_local_sky_bucket: i64 = i64::MIN;
    let mut last_hand_state: Option<(Option<u32>, Option<[u32; 2]>)> = None;
    let mut step_distance = 0.0f64;
    let mut step_count = 0u32;
    let mut prev_pos = player.position;
    let mut fall_peak: Option<f64> = None;
    let mut local_environment = LocalEnvironment::default();
    let mut local_tnts: Vec<LocalTntSave> = save.tnts.iter().filter_map(|t| {
        if !t.pos.iter().all(|v| v.is_finite()) || !t.fuse.is_finite() || t.fuse <= 0.0 { return None; }
        let velocity = if t.velocity.iter().all(|v| v.is_finite()) { t.velocity } else { [0.0; 3] };
        Some(LocalTntSave { pos: t.pos, velocity, fuse: t.fuse.clamp(1.0, LOCAL_TNT_FUSE) })
    }).collect();
    let mut local_tnt_rng: u64 = 0x7F4A_7C15_9E37_79B9;
    let mut local_projectiles: Vec<LocalProjectile> = Vec::new();
    let mut local_projectile_ticks = 0.0f64;
    let mut local_projectile_rng: u64 = 0x94D0_49BB_1331_11EB;
    let mut local_potion_clouds: Vec<LocalPotionCloud> = Vec::new();
    let mut local_charging: Option<(u8, Instant)> = None;
    let mut local_shield_using: Option<(usize, Instant)> = None;
    let mut local_shield_blocking = false;
    let mut local_creeper_swell: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    let mut local_creeper_ticks = 0.0f64;
    let mut local_skeleton_ai: std::collections::HashMap<i32, LocalSkeletonAi> = std::collections::HashMap::new();
    let mut local_skeleton_ticks = 0.0f64;
    let mut local_mob_burning: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    let mut local_burn_rng: u64 = 0xB0B5_A1F3_5EED_2641;
    let mut local_fishing_ticks = 0.0f64;
    let mut local_fishing_rng: u64 = 0x2545_F491_4F6C_DD1D;
    let mut local_fishing: Option<fishing::FishingBobber> = None;
        let mut local_button_timers: Vec<((i32, i32, i32), f64)> = Vec::new();
        let mut local_fuel_ticks = 0.0f64;
        let mut local_fluid_ticks = 0.0f64;
        let mut local_redstone_tick_accum = 0.0f64;
        let mut local_dispense_rng = LocalDispenseRng::new();
        let mut local_hopper_cooldowns: std::collections::HashMap<[i32; 3], i64> = std::collections::HashMap::new();
        let mut local_hoppers: std::collections::HashSet<[i32; 3]> = edits.iter().filter(|e| table.block_name(e[3] as u32) == Some("minecraft:hopper")).map(|e| [e[0] as i32, e[1] as i32, e[2] as i32]).collect();
    let fluid_ids = fluid::FluidIds::new(&table);
    let mut local_nature_rng = nature::NatureRng::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let mut local_maps: Vec<maps::LocalMap> = save.maps.clone();
    let mut local_map_ticks = 0.0f64;
    let mut local_map_revision: u64 = 0;
    let mut last_local_map_key: Option<(i32, u64)> = None;
    let anim_start = Instant::now();
    let mut last_autosave = Instant::now();
    let mut local_chat: Vec<String> = Vec::new();
    while RUNNING.load(Ordering::SeqCst) {
        let frame_start = Instant::now();
        let dt = (frame_start.saturating_duration_since(last_frame)).as_secs_f64().clamp(0.0, 0.05);
        last_frame = frame_start;
        let grid_size = if inventory.table_open() { 3 } else { 2 };
        if grid_size != local_book_grid {
            local_book_grid = grid_size;
            local_book = recipes.book_recipes(grid_size);
        }
        if local_gamerules.advance_time {
            day_time += dt * 20.0;
        }
        if local_gamerules.advance_weather {
            local_weather_step(&mut local_weather, dt * 20.0);
        }
        {
            let raining = local_weather.kind >= 1 || local_weather.rain > 0.2;
            status_with(|s| {
                if (s.rain_level - local_weather.rain).abs() > 1e-6 { s.rain_level = local_weather.rain; }
                if (s.thunder_level - local_weather.thunder).abs() > 1e-6 { s.thunder_level = local_weather.thunder; }
                if s.raining != raining { s.raining = raining; }
            });
        }
        if local_gamerules.spawn_mobs && local_gamerules.spawn_monsters {
            let time_of_day = day_time.rem_euclid(24000.0) as i32;
            let has_hostile = local_mobs.entities.values().any(|e| xycl_game::mobs::is_hostile_kind(e.kind));
            if (13000..23000).contains(&time_of_day) {
                if !has_hostile && !hostile_kinds.is_empty() {
                    let mut night = xycl_game::mobs::LocalMobs::spawn_hostile(player.position, &hostile_kinds, 4, 0x5EED_0000 + time_of_day as u64);
                    local_mobs.entities.extend(night.entities.drain());
                }
            } else if time_of_day < 12000 && has_hostile {
                local_mobs.entities.retain(|id, e| !xycl_game::mobs::is_hostile_kind(e.kind) || summoned_hostiles.contains(id));
            }
        }
        if last_recenter.elapsed() >= Duration::from_millis(500) {
            last_recenter = Instant::now();
            let center = ((player.position[0].floor() as i32) >> 4, (player.position[2].floor() as i32) >> 4);
            let streamed = match &java_save {
                Some(java) => stream_java_world(&mut world, java, &table, center, 2)?,
                None => ensure_around_ores(&mut world, &ids, &ores, center, 2),
            };
            if streamed {
                apply_save_edits(&mut world, &edits);
    register_saved_tripwire(&mut world, &table, &edits);
                xycl_game::light::relight_region(&mut world, center.0, center.1, 2, &|state| local_light_props(state, &table, &solid_states));
                chunks_total = world.chunks.len() as u64;
            }
        }
        if let Ok(mut queue) = CHAT_QUEUE.lock() {
            let messages: Vec<String> = queue.drain(..).collect();
            if !messages.is_empty() {
                for message in messages {
                    if let Some(command) = message.strip_prefix('/') {
                        let summon_tail = command.strip_prefix("summon").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let weather_tail = command.strip_prefix("weather").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let kill_tail = command.strip_prefix("kill").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let spawnpoint_tail = command.strip_prefix("spawnpoint").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let setblock_tail = command.strip_prefix("setblock").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let fill_tail = command.strip_prefix("fill").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let xp_tail = command.strip_prefix("xp").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let effect_tail = command.strip_prefix("effect").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let enchant_tail = command.strip_prefix("enchant").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let gamerule_tail = command.strip_prefix("gamerule").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
                        let response = if let Some(rest) = summon_tail {
                            match parse_local_summon(rest, player.position) {
                                Ok((kind, pos)) => {
                                    let id = local_mobs.spawn_at(kind, pos);
                                    if xycl_game::mobs::is_hostile_kind(kind) { summoned_hostiles.insert(id); }
                                    let name = xycl_game::builtin::entity_type_name(kind as u32).unwrap_or("生物");
                                    format!("已在 {:.2} {:.2} {:.2} 召唤 {}", pos[0], pos[1], pos[2], name.trim_start_matches("minecraft:"))
                                }
                                Err(message) => message,
                            }
                        } else if let Some(rest) = weather_tail {
                            parse_local_weather(rest, &mut local_weather)
                        } else if let Some(rest) = kill_tail {
                            if !rest.trim().is_empty() {
                                "用法: /kill".to_string()
                            } else if local_creative {
                                "创造模式下不会死亡".to_string()
                            } else if player_dead {
                                "玩家已经死亡".to_string()
                            } else {
                                local_health = 0.0;
                                player_dead = true;
                                respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                                local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                                let eye = player.eye_position();
                                play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                                "玩家已死亡".to_string()
                            }
                        } else if let Some(rest) = spawnpoint_tail {
                            match parse_local_spawnpoint(rest, player.position) {
                                Ok(Some(pos)) => {
                                    spawn = pos;
                                    local_spawn = Some(pos);
                                    format!("已将重生点设置为 {:.2} {:.2} {:.2}", pos[0], pos[1], pos[2])
                                }
                                Ok(None) => format!("当前重生点: {:.2} {:.2} {:.2}", spawn[0], spawn[1], spawn[2]),
                                Err(message) => message,
                            }
                        } else if let Some(rest) = setblock_tail {
                            local_setblock(rest, player.position, &table, &mut world, &mut edits, &solid_states)
                        } else if let Some(rest) = fill_tail {
                            local_fill(rest, player.position, &table, &mut world, &mut edits, &solid_states)
                        } else if let Some(rest) = xp_tail {
                            local_xp_command(rest, &mut local_xp)
                        } else if let Some(rest) = effect_tail {
                            local_effect_command(rest, &mut local_effects, &mut local_health, local_creative)
                        } else if let Some(rest) = enchant_tail {
                            local_enchant_command(rest, &mut inventory, local_held)
                        } else if let Some(rest) = gamerule_tail {
                            local_gamerule_command(rest, &mut local_gamerules)
                        } else {
                            local_command(command, &mut player, &mut inventory, &mut day_time, &mut local_creative, &mut local_xp, &item_state)
                        };
                        if local_health <= 0.0 && !player_dead && !local_creative {
                            player_dead = true;
                            respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                            local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                            let eye = player.eye_position();
                            play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                        }
                        for line in response.lines() {
                            if !line.is_empty() { local_chat.push(line.to_string()); }
                        }
                    } else {
                        local_chat.push(format!("Player: {message}"));
                        log_line(&format!("local chat: {message}"));
                    }
                }
                while local_chat.len() > 50 { local_chat.remove(0); }
                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
            }
            local_hoppers = edits.iter().filter(|e| table.block_name(e[3] as u32) == Some("minecraft:hopper")).map(|e| [e[0] as i32, e[1] as i32, e[2] as i32]).collect();
        }
        if let Some(text) = COMMAND_QUEUE.lock().ok().and_then(|mut q| q.take()) {
            let suggestions = local_command_suggestions(&text);
            local_command_revision = local_command_revision.wrapping_add(1);
            let json = command_suggestions_json(Some(&suggestions), local_command_revision);
            if let Ok(mut cache) = COMMAND_CACHE.lock() { *cache = json; }
            let (id, start, length, count) = (suggestions.id, suggestions.start, suggestions.length, suggestions.entries.len());
            status_with(|s| {
                s.command_suggestions_revision = local_command_revision;
                s.command_suggestion_id = id;
                s.command_suggestion_start = start;
                s.command_suggestion_length = length;
                s.command_suggestion_count = count;
            });
        }
        if let Ok(mut slot) = SLOT_QUEUE.lock() {
            if let Some(index) = slot.take() {
                if (0..9).contains(&index) { local_held = index; }
                status_with(|s| { s.held_slot = local_held; });
            }
        }
        let drop = DROP_REQUEST.swap(0, Ordering::SeqCst);
        if drop != 0 && !player_dead {
            if let Some((item, count)) = local_drop_held(&mut inventory, &mut local_drops, local_held, yaw as f64, pitch as f64, player.position, drop == 2) {
                local_chat.push(format!("已丢弃 {} x{}", item.trim_start_matches("minecraft:"), count));
                while local_chat.len() > 50 { local_chat.remove(0); }
                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
            }
        }
        if let Ok(mut q) = CLICK_QUEUE.lock() {
            let clicks: Vec<(i32, i32, i32)> = q.drain(..).collect();
            for (slot, _button, mode) in clicks {
                if inventory.chest_open() {
                    inventory.click_chest(slot, mode);
                } else if inventory.crafter_open() {
                    inventory.click_crafter(slot, mode, &recipes, &item_state);
                } else if inventory.table_open() {
                    inventory.click_table(slot, mode, &recipes, &item_state);
                } else if inventory.furnace_open() {
                    inventory.click_furnace(slot, mode);
                } else if inventory.stonecutter_open() {
                    inventory.click_stonecutter(slot, mode, &recipes, &item_state);
                } else if inventory.smithing_open() {
                    inventory.click_smithing(slot, mode, &recipes, &item_state);
                } else if inventory.anvil_open() {
                    inventory.click_anvil(slot, mode, &item_state);
                } else if inventory.enchanting_open() {
                    inventory.click_enchanting(slot, mode);
                } else if inventory.grindstone_open() {
                    inventory.click_grindstone(slot, mode, &mut local_xp, &item_state);
                } else if inventory.brewing_open() {
                    inventory.click_brewing(slot, mode, &recipes);
                } else if inventory.beacon_open() {
                    inventory.click_beacon(slot, mode);
                } else if inventory.loom_open() {
                    inventory.click_loom(slot, mode);
                } else if inventory.cartography_open() {
                    inventory.click_cartography(slot, mode, &mut local_maps);
                } else if inventory.lectern_open() {
                    inventory.click_lectern(slot, mode);
                } else {
                    inventory.click_craft(slot, mode, &recipes, &item_state);
                }
            }
        }
        if let Ok(mut queue) = RECIPE_QUEUE.lock() {
            let actions: Vec<RecipeAction> = queue.drain(..).collect();
            for action in actions {
                match action {
                    RecipeAction::Place { id, .. } => {
                        if !inventory.place_book_recipe(&local_book, id, &recipes, &item_state) {
                            log_line(&format!("local recipe place failed: id={id}"));
                        }
                    }
                    RecipeAction::Settings { book_type, open, filtering } => {
                        if book_type == 0 {
                            local_recipe_open = open;
                            local_recipe_filtering = filtering;
                        }
                    }
                }
            }
        }
        if CLOSE_SCREEN.swap(false, Ordering::SeqCst) {
            inventory.return_cursor();
            if inventory.chest_open() {
                if let Some(pos) = open_chest_pos.take() {
                    if let Some(contents) = inventory.take_chest() {
                        local_chests.insert(pos, contents);
                    }
                } else if let Some(contents) = inventory.take_chest() {
                    local_ender_chest = contents;
                }
            } else if inventory.crafter_open() {
                inventory.return_crafter(&recipes, &item_state);
            } else if inventory.table_open() {
                inventory.return_table(&recipes, &item_state);
            } else if inventory.furnace_open() {
                inventory.return_furnace();
            } else if inventory.stonecutter_open() {
                inventory.return_stonecutter(&recipes, &item_state);
            } else if inventory.smithing_open() {
                inventory.return_smithing(&recipes, &item_state);
            } else if inventory.anvil_open() {
                inventory.return_anvil(&recipes, &item_state);
            } else if inventory.enchanting_open() {
                inventory.return_enchanting(&recipes, &item_state);
            } else if inventory.grindstone_open() {
                inventory.return_grindstone(&recipes, &item_state);
            } else if inventory.brewing_open() {
                inventory.return_brewing(&recipes, &item_state);
            } else if inventory.beacon_open() {
                inventory.return_beacon(&recipes, &item_state);
            } else if inventory.loom_open() {
                inventory.return_loom(&recipes, &item_state);
            } else if inventory.cartography_open() {
                inventory.return_cartography(&recipes, &item_state);
            } else if inventory.lectern_open() {
                if let Some((pos, entry)) = inventory.take_lectern() {
                    if entry.has_book() {
                        local_lecterns.insert(pos, entry);
                    } else {
                        local_lecterns.remove(&pos);
                        world.lectern_powered.remove(&pos);
                    }
                }
                let seeds = local_sync_lectern_signals(&mut world, &local_lecterns);
                if !seeds.is_empty() {
                    let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                }
            } else {
                inventory.return_craft(&recipes, &item_state);
            }
        }
        if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
            let actions: Vec<ContainerAction> = queue.drain(..).collect();
            for action in actions {
                match action {
                    ContainerAction::Button(button) if inventory.enchanting_open() => {
                        inventory.click_enchanting_button(button, &mut local_xp, local_creative, &item_state);
                    }
                    ContainerAction::Button(button) if inventory.stonecutter_open() => {
                        inventory.select_stonecutter(button, &recipes, &item_state);
                    }
                    ContainerAction::SlotState { slot, enabled } if inventory.crafter_open() => {
                        inventory.set_crafter_slot(slot, enabled, &recipes, &item_state);
                    }
                    ContainerAction::Rename(name) if inventory.anvil_open() => {
                        inventory.set_anvil_name(&name, &item_state);
                    }
                    ContainerAction::Beacon { primary, secondary } if inventory.beacon_open() => {
                        inventory.select_beacon_effect(primary, secondary);
                    }
                    ContainerAction::Button(button) if inventory.loom_open() => {
                        inventory.select_loom_pattern(button);
                    }
                    ContainerAction::Button(button) if inventory.lectern_open() => {
                        // 26.4 LecternMenu：1 上一页、2 下一页、>=100 跳页、3 取书（满背包掉落）。翻页触发 2 刻 powered 脉冲。
                        let mut page_changed = false;
                        let mut taken: Option<LocalStack> = None;
                        if let Some(screen) = inventory.lectern.as_mut() {
                            if button == 3 {
                                taken = screen.book.take();
                                screen.page = 0;
                                screen.page_count = 0;
                            } else {
                                let next = lectern::button_page(screen.page, screen.page_count, button);
                                if next != screen.page {
                                    screen.page = next;
                                    page_changed = true;
                                }
                            }
                        }
                        if let Some(book) = taken {
                            let left = inventory.add_stack(&book);
                            if left > 0 {
                                local_drops.spawn_with_components(&book.item, book.state, left, book.damage, book.components.clone(), player.position, [0.0, 0.2, 0.0]);
                            }
                        }
                        if page_changed {
                            if let Some(pos) = inventory.lectern_pos {
                                world.lectern_powered.insert(pos);
                                redstone::schedule(&mut world, pos, 2);
                                let page = inventory.lectern.as_ref().map(|l| l.page).unwrap_or(0);
                                let eye = player.eye_position();
                                play_local_sound(&mut sound_registry, "minecraft:item.book.page_turn", [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], eye, 1.0, 0.9 + 0.1 * page as f32);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        // 把打开的讲台屏幕（书被拿走、页码变化、翻页按钮）同步回世界旁路状态与比较器信号。
        if inventory.lectern_open() {
            if let (Some(pos), Some(screen)) = (inventory.lectern_pos, inventory.lectern.as_ref()) {
                if screen.has_book() {
                    local_lecterns.insert(pos, screen.clone());
                } else {
                    local_lecterns.remove(&pos);
                    world.lectern_powered.remove(&pos);
                }
            }
            let seeds = local_sync_lectern_signals(&mut world, &local_lecterns);
            if !seeds.is_empty() {
                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
            }
        }
        local_fuel_ticks += dt * 20.0;
        let mut furnace_steps = local_fuel_ticks.floor() as i32;
        local_fuel_ticks -= furnace_steps as f64;
        furnace_steps = furnace_steps.min(4);
        if furnace_steps > 0 && inventory.furnace_open() {
            for _ in 0..furnace_steps {
                inventory.tick_furnace(&recipes, &item_state);
            }
        }
        local_brew_ticks += dt * 20.0;
        let mut brew_steps = local_brew_ticks.floor() as i32;
        local_brew_ticks -= brew_steps as f64;
        brew_steps = brew_steps.min(4);
        if brew_steps > 0 && inventory.brewing_open() {
            inventory.tick_brewing(&recipes, brew_steps);
        }
        local_beacon_ticks += dt * 20.0;
        if local_beacon_ticks >= 80.0 {
            local_beacon_ticks %= 80.0;
            if let Some(pos) = inventory.beacon_pos {
                let levels = local_beacon_active_levels(&world, &table, &solid_states, pos);
                inventory.beacon_levels = levels;
                if levels > 0 {
                    local_beacon_apply(&mut local_effects, inventory.beacon_primary, inventory.beacon_secondary, levels, pos, player.position);
                }
            }
        }
        local_effect_ticks += dt * 20.0;
        let mut effect_steps = local_effect_ticks.floor() as i32;
        local_effect_ticks -= effect_steps as f64;
        effect_steps = effect_steps.min(4);
        if effect_steps > 0 {
            potion::tick(&mut local_effects, effect_steps);
            if !player_dead && !local_creative {
                if let Some(amp) = potion::amplifier(&local_effects, "regeneration") {
                    let interval = (50 >> amp.min(5)).max(1) as f64;
                    local_regen_effect_ticks += effect_steps as f64;
                    while local_regen_effect_ticks >= interval {
                        local_regen_effect_ticks -= interval;
                        local_health = (local_health + 1.0).min(20.0);
                    }
                } else {
                    local_regen_effect_ticks = 0.0;
                }
                if let Some(amp) = potion::amplifier(&local_effects, "poison") {
                    let interval = (25 >> amp.min(5)).max(1) as f64;
                    local_poison_effect_ticks += effect_steps as f64;
                    while local_poison_effect_ticks >= interval {
                        local_poison_effect_ticks -= interval;
                        if local_health > 1.0 {
                            local_health = (local_health - 1.0).max(1.0);
                        }
                    }
                } else {
                    local_poison_effect_ticks = 0.0;
                }
            }
        }
        {
            // 吸收：效果出现或增幅时补满 4*(等级+1) 护盾，效果消失时清空。
            let cap = if local_creative {
                0.0
            } else {
                local_absorption_cap(potion::amplifier(&local_effects, "absorption"))
            };
            if cap <= 0.0 {
                local_absorption = 0.0;
            } else {
                if cap > local_absorption_max {
                    local_absorption += cap - local_absorption_max;
                }
                local_absorption = local_absorption.min(cap);
            }
            local_absorption_max = cap;
        }
        {
            let (screen, cursor) = local_screen_snapshot(&inventory);
            let mut hotbar: Vec<(i32, String, String, i32)> = Vec::new();
            for i in 0..9 {
                if let Some(st) = inventory.held(i) { hotbar.push((i, st.item.clone(), st.item.clone(), st.count)); }
            }
            status_with(|s| { s.held_slot = local_held; s.screen = screen.clone(); s.cursor = cursor.clone(); s.hotbar = hotbar.clone(); });
        }
        {
            let json = local_stonecutter_json(&inventory);
            if let Ok(mut cache) = STONECUTTER_CACHE.lock() { *cache = json; }
        }
        {
            let json = local_loom_list_json(&inventory);
            if json != last_local_loom_json {
                last_local_loom_json = json.clone();
                if let Ok(mut cache) = LOOM_CACHE.lock() { *cache = json; }
            }
        }
        {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            if local_recipe_filtering {
                for i in 9..=44 {
                    if let Some(s) = inventory.slots.get(i).and_then(|c| c.as_ref()) {
                        s.item.hash(&mut hasher);
                        s.count.hash(&mut hasher);
                    }
                }
            }
            let inv_key = hasher.finish();
            let key = (local_book_grid, local_recipe_filtering, inv_key);
            if last_local_recipe_key != Some(key) {
                last_local_recipe_key = Some(key);
                let json = local_recipe_list_json(&local_book, &recipes, local_recipe_filtering, &inventory);
                if let Ok(mut cache) = RECIPE_CACHE.lock() { *cache = json; }
                local_recipe_revision = local_recipe_revision.wrapping_add(1);
            }
            status_with(|s| {
                let rb = (local_recipe_open, local_recipe_filtering);
                if s.recipe_book[0] != rb { s.recipe_book[0] = rb; }
                if s.recipe_count != local_book.len() { s.recipe_count = local_book.len(); }
                if s.recipe_revision != 0 { s.recipe_revision = 0; }
                if s.recipe_list_revision != local_recipe_revision { s.recipe_list_revision = local_recipe_revision; }
            });
        }
        pending_dirty.extend(world.take_dirty());
        pending_dirty.retain(|k| world.chunks.contains_key(k));
        let mut geometry_changed = false;
        let removed: Vec<(i32, i32)> = chunk_meshes.keys().copied().filter(|k| !world.chunks.contains_key(k)).collect();
        for k in removed {
            chunk_meshes.remove(&k);
            renderer.remove_chunk(k);
            geometry_changed = true;
        }
        if !pending_dirty.is_empty() {
            let mut batch: Vec<(i32, i32)> = pending_dirty.iter().copied().take(4).collect();
            batch.sort_unstable();
            for k in &batch { pending_dirty.remove(k); }
            let meshes = xycl_render::mesh::build_chunks_mesh(&world, &batch, models, atlas, &mut geom_cache);
            for (k, m) in meshes {
                renderer.upload_chunk(gpu, k, &m);
                chunk_meshes.insert(k, m);
            }
            geometry_changed = true;
        }
        if geometry_changed && !chunk_meshes.is_empty() {
            status_with(|s| { s.chunks = chunks_total; s.meshed = chunk_meshes.len() as u64; });
        }
        {
            if let Ok(mut input) = INPUT.lock() {
                yaw -= input.0 * 0.15;
                pitch = (pitch + input.1 * 0.15).clamp(-89.0, 89.0);
                *input = (0.0, 0.0);
            }
        }
        let mut input = PlayerInput::default();
        if let Ok(m) = MOVE_INPUT.lock() {
            input.forward = m.0 > 0.2;
            input.backward = m.0 < -0.2;
            input.right = m.1 > 0.2;
            input.left = m.1 < -0.2;
            input.jump = m.2 & 1 != 0;
            input.sneak = m.2 & 2 != 0;
            input.sprint = m.2 & 4 != 0;
        }
        if player_dead { input = PlayerInput::default(); }
        let jump_pressed = input.jump && !jump_was_down;
        jump_was_down = input.jump;
        if !local_creative || player_dead {
            local_flying = false;
            last_jump_tap = None;
        }
        if jump_pressed && local_creative && !player_dead {
            if local_flight_toggle(&mut local_flying, &mut last_jump_tap, Instant::now()) {
                let message = if local_flying {
                    "飞行模式已开启：按住跳跃上升，潜行下降，双击跳跃关闭"
                } else {
                    "飞行模式已关闭"
                };
                local_chat.push(message.to_string());
                while local_chat.len() > 50 { local_chat.remove(0); }
                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
            }
        }
        player.yaw = yaw;
        player.pitch = pitch;
        {
            let world_ref = &world;
            let solid = |x: i32, y: i32, z: i32| -> bool {
                let state = world_ref.block_state(x, y, z);
                state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
            };
            let fluid = |x: i32, y: i32, z: i32| -> u8 {
                let state = world_ref.block_state(x, y, z);
                fluid_states.get(state as usize).copied().unwrap_or(0)
            };
            let speed_multiplier = potion::movement_multiplier(&local_effects);
            let jump_multiplier = potion::jump_multiplier(&local_effects);
            player.tick_with_fluid_flight_and_effects(dt, &input, &solid, &fluid, local_flying, speed_multiplier, jump_multiplier);
        }
        {
            let world_ref = &world;
            let solid = |x: i32, y: i32, z: i32| {
                let state = world_ref.block_state(x, y, z);
                state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
            };
            let exploded = local_tnt_tick(&mut local_tnts, dt, &solid);
            for center in exploded {
                let center = [center[0], center[1].clamp(-64.0, 319.0), center[2]];
                let _ = local_tnt_explode_blocks(&mut world, &table, &solid_states, &mut edits, &mut local_tnts, center, LOCAL_TNT_POWER, &mut local_tnt_rng);
                let eye = player.eye_position();
                play_local_sound(&mut sound_registry, "minecraft:entity.generic.explode", center, eye, 1.0, 1.0);
                local_particles.spawn_burst([center[0], center[1] + 0.5, center[2]], [0.95, 0.85, 0.6], 24, 2.0, Some("particle/poof"));
                let mut hits: Vec<(i32, f32)> = Vec::new();
                for (id, e) in local_mobs.entities.iter() {
                    let d = ((e.pos[0] - center[0]).powi(2) + (e.pos[1] + 0.9 - center[1]).powi(2) + (e.pos[2] - center[2]).powi(2)).sqrt();
                    let damage = local_tnt_damage(d, LOCAL_TNT_POWER);
                    if damage > 0.0 { hits.push((*id, damage)); }
                }
                for (id, damage) in hits {
                    if local_mobs.damage(id, damage) {
                        if let Some(entity) = local_mobs.entities.remove(&id) {
                            local_mobs.health.remove(&id);
                            let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:pig");
                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                            if !local_creative {
                                local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                            }
                        }
                    }
                }
                if !player_dead && !local_creative {
                    let d = ((player.position[0] - center[0]).powi(2) + (player.position[1] + 0.9 - center[1]).powi(2) + (player.position[2] - center[2]).powi(2)).sqrt();
                    let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                    let raw = local_tnt_damage(d, LOCAL_TNT_POWER) * potion::damage_multiplier(&local_effects) as f32 * protection;
                    if raw > 0.0 {
                        let (armor, toughness) = local_armor_totals(&inventory);
                        let reduced = local_armor_reduce(armor, toughness, raw);
                        if armor > 0.0 && reduced > 0.0 {
                            for broken in local_damage_armor(&mut inventory, raw) {
                                local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                while local_chat.len() > 50 { local_chat.remove(0); }
                                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                            }
                        }
                        let remaining = local_absorb_damage(&mut local_absorption, reduced);
                        local_health = (local_health - remaining).max(0.0);
                        let eye = player.eye_position();
                        play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                        if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                            player_dead = true;
                            respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                            local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                        }
                    }
                }
            }
        }
        if !local_projectiles.is_empty() || !local_potion_clouds.is_empty() {
            local_projectile_ticks = (local_projectile_ticks + dt * 20.0).min(4.0);
            let mut simulated = 0;
            while local_projectile_ticks >= 1.0 && simulated < 4 {
                local_projectile_ticks -= 1.0;
                simulated += 1;
                let events = {
                    let world_ref = &world;
                    let solid = |x: i32, y: i32, z: i32| {
                        let state = world_ref.block_state(x, y, z);
                        state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
                    };
                    let fluid = |x: i32, y: i32, z: i32| {
                        fluid_states.get(world_ref.block_state(x, y, z) as usize).copied().unwrap_or(0)
                    };
                    let player_box = Some((
                        [player.position[0] - 0.3, player.position[1], player.position[2] - 0.3],
                        [player.position[0] + 0.3, player.position[1] + 1.8, player.position[2] + 0.3],
                    ));
                    local_projectile_tick_inner(&mut local_projectiles, &solid, &fluid, &local_mobs.entities, player_box)
                };
                for ev in events {
                    match ev.kind {
                        0 => {
                            if let Some(id) = ev.entity {
                                if let Some(entity) = local_mobs.entities.get(&id) {
                                    let target_kind = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("");
                                    let damage = local_snowball_damage(target_kind);
                                    if damage > 0.0 && local_mobs.damage(id, damage) {
                                        if let Some(entity) = local_mobs.entities.remove(&id) {
                                            local_mobs.health.remove(&id);
                                            if !local_creative {
                                                let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:blaze");
                                                let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                                                local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        1 => {
                            local_projectile_rng = local_projectile_rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                            let roll = local_projectile_rng >> 33;
                            if roll % 8 == 0 {
                                let roll2 = if roll % 8 == 0 {
                                    local_projectile_rng = local_projectile_rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                                    local_projectile_rng >> 33
                                } else { 0 };
                                let count = local_egg_chicken_count(roll, roll2);
                                if let Some(kind) = xycl_game::builtin::entity_type_id("minecraft:chicken") {
                                    for n in 0..count {
                                        let offset = (n as f64 - (count as f64 - 1.0) * 0.5) * 0.35;
                                        let id = local_mobs.spawn_at(kind as i32, [ev.pos[0] + offset, ev.pos[1], ev.pos[2]]);
                                        if let Some(chicken) = local_mobs.entities.get_mut(&id) {
                                            chicken.yaw = ((local_projectile_rng >> 8) % 360) as f32;
                                            chicken.goal_yaw = chicken.yaw;
                                            chicken.head_yaw = chicken.yaw;
                                            chicken.goal_head_yaw = chicken.yaw;
                                        }
                                    }
                                }
                            }
                        }
                        2 => {
                            if !player_dead {
                                player.position = ev.old_pos;
                                player.velocity = [0.0; 3];
                                player.on_ground = false;
                                prev_pos = ev.old_pos;
                                fall_peak = None;
                                let teleport_eye = player.eye_position();
                                play_local_sound(&mut sound_registry, "minecraft:entity.player.teleport", teleport_eye, teleport_eye, 1.0, 1.0);
                                if !local_creative {
                                    let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                                    let raw = 5.0 * potion::damage_multiplier(&local_effects) as f32 * protection;
                                    let remaining = local_absorb_damage(&mut local_absorption, raw);
                                    local_health = (local_health - remaining).max(0.0);
                                    play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", teleport_eye, teleport_eye, 1.0, 1.0);
                                    if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                                        player_dead = true;
                                        respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                                        local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                                    }
                                }
                            }
                        }
                        3 => {
                            let center = [player.position[0], player.position[1] + 0.9, player.position[2]];
                            let d = ((center[0] - ev.pos[0]).powi(2) + (center[1] - ev.pos[1]).powi(2) + (center[2] - ev.pos[2]).powi(2)).sqrt();
                            let scale = local_splash_effect_scale(d);
                            if scale > 0.0 && !player_dead {
                                let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                                local_splash_apply_player(&ev.potion, scale, scale, &mut local_health, &mut local_absorption, &mut local_effects, protection, local_creative);
                                if local_health <= 0.0 && !local_creative && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                                    player_dead = true;
                                    respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                                    local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                                }
                            }
                            let ids: Vec<i32> = local_mobs.entities.iter().filter_map(|(id, entity)| {
                                let dx = entity.pos[0] - ev.pos[0];
                                let dy = entity.pos[1] + 0.9 - ev.pos[1];
                                let dz = entity.pos[2] - ev.pos[2];
                                if dx * dx + dy * dy + dz * dz < 16.0 { Some(*id) } else { None }
                            }).collect();
                            for id in ids {
                                let Some(center) = local_mobs.entities.get(&id).map(|e| [e.pos[0], e.pos[1] + 0.9, e.pos[2]]) else { continue; };
                                let d = ((center[0] - ev.pos[0]).powi(2) + (center[1] - ev.pos[1]).powi(2) + (center[2] - ev.pos[2]).powi(2)).sqrt();
                                let scale = local_splash_effect_scale(d);
                                if scale <= 0.0 { continue; }
                                if local_splash_apply_mob(&ev.potion, scale, &mut local_mobs, id) {
                                    if let Some(entity) = local_mobs.entities.remove(&id) {
                                        local_mobs.health.remove(&id);
                                        if !local_creative {
                                            let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:zombie");
                                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                                            local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                                        }
                                    }
                                }
                            }
                        }
                        4 => {
                            local_potion_clouds.push(LocalPotionCloud::new(ev.pos, &ev.potion));
                        }
                        5 => {
                            if ev.shooter.is_some() {
                                // 敌对箭矢命中玩家：先判盾牌格挡（前方 90° 且已举盾 0.25 秒），
                                // 未格挡才走护甲/保护/吸收/图腾结算；存活时沼泽骷髅箭施加 100 刻中毒。
                                if !player_dead && !local_creative {
                                    let raised_slot = match local_shield_using {
                                        Some((slot, started)) if local_shield_raising(started.elapsed().as_secs_f64()) => Some(slot),
                                        _ => None,
                                    };
                                    let blocking_slot = raised_slot.filter(|_| local_shield_faces(player.position, ev.old_pos, yaw as f64));
                                    if let Some(slot) = blocking_slot {
                                        let eye = player.eye_position();
                                        let pitch = 0.8 + ((world.game_time % 101) as f32) * 0.004;
                                        play_local_sound(&mut sound_registry, "minecraft:item.shield.block", eye, eye, 1.0, pitch);
                                        if let Some(broken) = local_shield_hurt(&mut inventory, slot, ev.damage) {
                                            play_local_sound(&mut sound_registry, "minecraft:item.shield.break", eye, eye, 0.8, 0.9);
                                            local_shield_using = None;
                                            local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                            while local_chat.len() > 50 { local_chat.remove(0); }
                                            status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                        }
                                    } else {
                                        let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                                        let raw = ev.damage * potion::damage_multiplier(&local_effects) as f32 * protection;
                                        let (armor, toughness) = local_armor_totals(&inventory);
                                        let reduced = local_armor_reduce(armor, toughness, raw);
                                        if armor > 0.0 && reduced > 0.0 {
                                            for broken in local_damage_armor(&mut inventory, raw) {
                                                local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                                while local_chat.len() > 50 { local_chat.remove(0); }
                                                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                            }
                                        }
                                        let remaining = local_absorb_damage(&mut local_absorption, reduced);
                                        local_health = (local_health - remaining).max(0.0);
                                        let eye = player.eye_position();
                                        play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                                        if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                                            player_dead = true;
                                            respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                                            local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                                        } else if local_health > 0.0 && ev.poison_ticks > 0 {
                                            potion::apply(&mut local_effects, "poison", 0, ev.poison_ticks);
                                        }
                                    }
                                }
                            } else if let Some(id) = ev.entity {
                                let kind = local_mobs.entities.get(&id).map(|e| e.kind);
                                if let Some(kind) = kind {
                                    let raw = ev.damage * potion::damage_multiplier(&local_effects) as f32;
                                    if raw > 0.0 && local_mobs.damage(id, raw) {
                                        local_mobs.entities.remove(&id);
                                        local_mobs.health.remove(&id);
                                        if !local_creative {
                                            let kind_name = xycl_game::builtin::entity_type_name(kind as u32).unwrap_or("minecraft:zombie");
                                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                                            local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let mut ci = 0;
                while ci < local_potion_clouds.len() {
                    let Some(apply_now) = local_potion_clouds[ci].step() else {
                        local_potion_clouds.swap_remove(ci);
                        continue;
                    };
                    if apply_now {
                        let age = local_potion_clouds[ci].age;
                        let potion_id = local_potion_clouds[ci].potion.clone();
                        local_potion_clouds[ci].mob_next.retain(|_, next| *next > age);
                        let mut cloud_removed = false;
                        let in_player_range = local_potion_clouds[ci].contains_player(player.position);
                        if in_player_range && !player_dead && age >= local_potion_clouds[ci].player_next_tick {
                            local_potion_clouds[ci].player_next_tick = age + 20.0;
                            let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                            local_splash_apply_player(&potion_id, 0.5, 1.0, &mut local_health, &mut local_absorption, &mut local_effects, protection, local_creative);
                            local_potion_clouds[ci].radius -= 0.5;
                            if local_potion_clouds[ci].radius < 0.5 {
                                local_potion_clouds.swap_remove(ci);
                                cloud_removed = true;
                            }
                            if local_health <= 0.0 && !local_creative && !player_dead && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                                player_dead = true;
                                respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                                local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                            }
                        }
                        if !cloud_removed {
                            let ids: Vec<i32> = {
                                let cloud = &local_potion_clouds[ci];
                                local_mobs.entities.iter().filter(|(id, entity)| {
                                    cloud.contains_mob(entity.pos) && age >= *cloud.mob_next.get(id).unwrap_or(&0.0)
                                }).map(|(id, _)| *id).collect()
                            };
                            for id in ids {
                                local_potion_clouds[ci].mob_next.insert(id, age + 20.0);
                                if local_splash_apply_mob(&potion_id, 0.5, &mut local_mobs, id) {
                                    if let Some(entity) = local_mobs.entities.remove(&id) {
                                        local_mobs.health.remove(&id);
                                        local_potion_clouds[ci].mob_next.remove(&id);
                                        if !local_creative {
                                            let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:zombie");
                                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                                            local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                                        }
                                    }
                                }
                                local_potion_clouds[ci].radius -= 0.5;
                                if local_potion_clouds[ci].radius < 0.5 {
                                    local_potion_clouds.swap_remove(ci);
                                    cloud_removed = true;
                                    break;
                                }
                            }
                        }
                        if cloud_removed { continue; }
                    }
                    ci += 1;
                }
            }
        } else {
            local_projectile_ticks = 0.0;
        }
        if local_fishing.is_some() && !player_dead {
            local_fishing_ticks = (local_fishing_ticks + dt * 20.0).min(4.0);
            let raining = local_weather.kind >= 1 || local_weather.rain > 0.2;
            let mut remove_fishing = false;
            while local_fishing_ticks >= 1.0 && !remove_fishing {
                local_fishing_ticks -= 1.0;
                let rod_ok = inventory.held(local_held).map_or(false, |s| s.item == "minecraft:fishing_rod");
                if !rod_ok {
                    remove_fishing = true;
                    break;
                }
                let result = {
                    let Some(bobber) = local_fishing.as_mut() else { break; };
                    let world_ref = &world;
                    let solid = |x: i32, y: i32, z: i32| -> bool {
                        let state = world_ref.block_state(x, y, z);
                        state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
                    };
                    let fluid = |x: i32, y: i32, z: i32| -> u8 {
                        fluid_states.get(world_ref.block_state(x, y, z) as usize).copied().unwrap_or(0)
                    };
                    let table_ref = &table;
                    let open_water = |x: i32, y: i32, z: i32| fishing::open_water(world_ref, table_ref, [x, y, z]);
                    let see_sky = |x: i32, y: i32, z: i32| -> bool {
                        for sky_y in y..=319 {
                            let state = world_ref.block_state(x, sky_y, z);
                            if state != 0 && *solid_states.get(state as usize).unwrap_or(&true) { return false; }
                        }
                        true
                    };
                    let pos = bobber.pos;
                    let tick = bobber.tick(&solid, &fluid, &open_water, raining, &see_sky);
                    let dist2 = (pos[0] - player.position[0]).powi(2)
                        + (pos[1] - player.position[1]).powi(2)
                        + (pos[2] - player.position[2]).powi(2);
                    (tick, pos, dist2)
                };
                if result.0.discard || result.2 > 1024.0 {
                    remove_fishing = true;
                } else if result.0.splash {
                    let eye = player.eye_position();
                    play_local_sound(&mut sound_registry, "minecraft:fishing_bobber_splash", result.1, eye, 0.25, 1.0);
                }
            }
            if remove_fishing {
                local_fishing = None;
                local_fishing_ticks = 0.0;
            }
        } else if local_fishing.is_some() {
            local_fishing = None;
            local_fishing_ticks = 0.0;
        }
        let (feet_kind, head_kind) = {
            let fx = player.position[0].floor() as i32;
            let fy = player.position[1].floor() as i32;
            let fz = player.position[2].floor() as i32;
            let feet = fluid_states.get(world.block_state(fx, fy, fz) as usize).copied().unwrap_or(0);
            let eye = player.eye_position();
            let head = fluid_states.get(world.block_state(eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32) as usize).copied().unwrap_or(0);
            (feet, head)
        };
        let feet_fluid = feet_kind != 0;
        if player_dead || feet_fluid || local_creative || potion::amplifier(&local_effects, "slow_falling").is_some() {
            fall_peak = None;
        } else if player.on_ground {
            if let Some(peak) = fall_peak.take() {
                let damage = local_fall_damage(peak - player.position[1]);
                if damage > 0.0 {
                    let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                    let feather = local_feather_falling_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:feather_falling"));
                    let remaining = local_absorb_damage(&mut local_absorption, damage * potion::damage_multiplier(&local_effects) as f32 * protection * feather);
                    local_health = (local_health - remaining).max(0.0);
                    let eye = player.eye_position();
                    play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 0.8);
                    if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                        player_dead = true;
                        respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                        local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                    }
                }
            }
        } else {
            fall_peak = Some(fall_peak.map_or(player.position[1], |p| p.max(player.position[1])));
        }
        if !player_dead {
            let fire_resistant = potion::amplifier(&local_effects, "fire_resistance").is_some();
            let respiration = local_held_enchantment(&inventory, local_held, "minecraft:respiration");
            let water_breathing = potion::amplifier(&local_effects, "minecraft:water_breathing").is_some();
            let env_damage = local_environment.tick(dt, head_kind, feet_kind, fire_resistant, local_creative, respiration, water_breathing);
            if env_damage > 0.0 {
                let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                let remaining = local_absorb_damage(&mut local_absorption, env_damage * potion::damage_multiplier(&local_effects) as f32 * protection);
                local_health = (local_health - remaining).max(0.0);
                let eye = player.eye_position();
                play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                    player_dead = true;
                    respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                    local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                }
            }
        }
        if player.on_ground {
            let moved = ((player.position[0] - prev_pos[0]).powi(2) + (player.position[2] - prev_pos[2]).powi(2)).sqrt();
            step_distance += moved;
            if step_distance > 1.9 {
                step_distance = 0.0;
                let fx = player.position[0].floor() as i32;
                let fy = (player.position[1] - 0.2).floor() as i32;
                let fz = player.position[2].floor() as i32;
                if let Some(block) = table.block_name(world.block_state(fx, fy, fz)) {
                    let event = format!("minecraft:block.{}.step", block_sound_kind(block));
                    let eye = player.eye_position();
                    let pitch_jitter = 0.85 + 0.3 * ((step_count % 4) as f32 / 3.0);
                    play_local_sound(&mut sound_registry, &event, [fx as f64 + 0.5, fy as f64 + 0.5, fz as f64 + 0.5], eye, 0.35, pitch_jitter);
                    step_count = step_count.wrapping_add(1);
                }
            }
        } else {
            step_distance = 0.0;
        }
        prev_pos = player.position;
        {
            let world_ref = &world;
            let solid = |x: i32, y: i32, z: i32| {
                let state = world_ref.block_state(x, y, z);
                state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
            };
            local_drops.tick(dt, &solid);
            if !player_dead {
                let radius_sq = xycl_game::drops::PLAYER_PICKUP_RADIUS * xycl_game::drops::PLAYER_PICKUP_RADIUS;
                let mut picked = Vec::new();
                for (id, e) in local_drops.entities.iter_mut() {
                    let Some(meta) = local_drops.meta.get(id) else { continue; };
                    if meta.pickup_delay > 0.0 { continue; }
                    let dx = e.pos[0] - player.position[0];
                    let dz = e.pos[2] - player.position[2];
                    let dy = e.pos[1] - player.position[1];
                    if dx * dx + dz * dz > radius_sq || !(-0.5..=2.2).contains(&dy) { continue; }
                    let Some((item_id, count)) = e.item else { continue; };
                    let Some(name) = xycl_game::builtin::item_name(item_id) else { continue; };
                    let stack = LocalStack { item: name.to_string(), state: meta.state, count, damage: meta.damage, components: meta.components.clone() };
                    let left = inventory.add_stack(&stack);
                    if left <= 0 {
                        picked.push(*id);
                    } else if left != count {
                        e.item = Some((item_id, left));
                    }
                }
                for id in picked {
                    local_drops.remove(id);
                }
            }
        }
        {
            let attacks = local_mobs.tick_with_target(dt, &world, Some(player.position));
            if !player_dead && !local_creative && !attacks.is_empty() {
                // 盾牌：对每个近战来源单独判断水平朝向与格挡，格挡成功的攻击不造成伤害、不消耗护甲。
                let raised_slot = match local_shield_using {
                    Some((slot, started)) if local_shield_raising(started.elapsed().as_secs_f64()) => Some(slot),
                    _ => None,
                };
                let sources: Vec<[f64; 3]> = attacks.iter().map(|id| local_mobs.entities.get(id).map(|e| e.pos).unwrap_or(player.position)).collect();
                let dealt = 3.0 * potion::damage_multiplier(&local_effects) as f32;
                let (unblocked, shield_used, shield_broken) = local_shield_absorb_attacks(&mut inventory, player.position, yaw as f64, raised_slot, &sources, dealt);
                if shield_used {
                    let eye = player.eye_position();
                    let pitch = 0.8 + ((world.game_time % 101) as f32) * 0.004;
                    play_local_sound(&mut sound_registry, "minecraft:item.shield.block", eye, eye, 1.0, pitch);
                }
                if let Some(broken) = shield_broken {
                    let eye = player.eye_position();
                    play_local_sound(&mut sound_registry, "minecraft:item.shield.break", eye, eye, 0.8, 0.9);
                    local_shield_using = None;
                    local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                    while local_chat.len() > 50 { local_chat.remove(0); }
                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                }
                if unblocked > 0 {
                let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                let raw = dealt * unblocked as f32 * protection;
                let (armor, toughness) = local_armor_totals(&inventory);
                let reduced = local_armor_reduce(armor, toughness, raw);
                if armor > 0.0 && reduced > 0.0 {
                    for broken in local_damage_armor(&mut inventory, raw) {
                        local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                        while local_chat.len() > 50 { local_chat.remove(0); }
                        status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                    }
                }
                let remaining = local_absorb_damage(&mut local_absorption, reduced);
                local_health = (local_health - remaining).max(0.0);
                let eye = player.eye_position();
                play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                    player_dead = true;
                    respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                    local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                }
                }
            }
            // 单机爬行者：30 刻引信（1.5 秒），目标进入 3 格开始膨胀；7 格外、失去视线或目标死亡时消退；
            // 膨胀完成立即爆炸（半径 3），摧毁方块并伤害生物与玩家。
            local_creeper_ticks += dt * 20.0;
            let mut local_creeper_explosions: Vec<[f64; 3]> = Vec::new();
            if local_creeper_ticks >= 1.0 {
                let mut steps = 0;
                while local_creeper_ticks >= 1.0 && steps < 4 {
                    local_creeper_ticks -= 1.0;
                    steps += 1;
                    let ids: Vec<i32> = local_mobs.entities.iter().filter(|(_, e)| xycl_game::builtin::entity_type_name(e.kind as u32) == Some("minecraft:creeper")).map(|(id, _)| *id).collect();
                    for id in ids {
                        let Some(pos) = local_mobs.entities.get(&id).map(|e| e.pos) else { continue; };
                        let swell = local_creeper_swell.get(&id).copied().unwrap_or(0);
                        let (dx, dy, dz) = (player.position[0] - pos[0], player.position[1] - pos[1], player.position[2] - pos[2]);
                        let dist_sq = dx * dx + dy * dy + dz * dz;
                        let mut has_los = false;
                        if !player_dead && dist_sq <= 49.0 && dist_sq > 1e-6 {
                            let target = player.eye_position();
                            let origin = [pos[0], pos[1] + 0.9, pos[2]];
                            let (vx, vy, vz) = (target[0] - origin[0], target[1] - origin[1], target[2] - origin[2]);
                            let len = (vx * vx + vy * vy + vz * vz).sqrt();
                            if len > 1e-6 {
                                has_los = raycast(&world, origin, [vx / len, vy / len, vz / len], len).is_none();
                            }
                        }
                        let dir = local_creeper_swell_dir(dist_sq, has_los, swell);
                        let swell_now = local_creeper_swell.entry(id).or_insert(0);
                        let (primed, exploded) = local_creeper_step(swell_now, dir);
                        if primed {
                            let eye = player.eye_position();
                            play_local_sound(&mut sound_registry, "minecraft:entity.creeper.primed", pos, eye, 1.0, 0.5);
                        }
                        if exploded {
                            local_creeper_explosions.push(pos);
                            local_creeper_swell.remove(&id);
                            local_mobs.entities.remove(&id);
                            local_mobs.health.remove(&id);
                        }
                    }
                    local_creeper_swell.retain(|id, _| local_mobs.entities.contains_key(id));
                }
            }
            for center in local_creeper_explosions {
                let center = [center[0], center[1].clamp(-64.0, 319.0), center[2]];
                let _ = local_tnt_explode_blocks(&mut world, &table, &solid_states, &mut edits, &mut local_tnts, center, LOCAL_CREEPER_EXPLOSION_RADIUS, &mut local_tnt_rng);
                let eye = player.eye_position();
                play_local_sound(&mut sound_registry, "minecraft:entity.generic.explode", center, eye, 1.0, 1.0);
                local_particles.spawn_burst([center[0], center[1] + 0.5, center[2]], [0.95, 0.85, 0.6], 24, 2.0, Some("particle/poof"));
                let mut hits: Vec<(i32, f32)> = Vec::new();
                for (id, e) in local_mobs.entities.iter() {
                    let d = ((e.pos[0] - center[0]).powi(2) + (e.pos[1] + 0.9 - center[1]).powi(2) + (e.pos[2] - center[2]).powi(2)).sqrt();
                    let damage = local_tnt_damage(d, LOCAL_CREEPER_EXPLOSION_RADIUS);
                    if damage > 0.0 { hits.push((*id, damage)); }
                }
                for (id, damage) in hits {
                    if local_mobs.damage(id, damage) {
                        if let Some(entity) = local_mobs.entities.remove(&id) {
                            local_mobs.health.remove(&id);
                            let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:pig");
                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                            if !local_creative {
                                local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                            }
                        }
                    }
                }
                if !player_dead && !local_creative {
                    let d = ((player.position[0] - center[0]).powi(2) + (player.position[1] + 0.9 - center[1]).powi(2) + (player.position[2] - center[2]).powi(2)).sqrt();
                    let protection = local_protection_multiplier(local_held_enchantment(&inventory, local_held, "minecraft:protection"));
                    let raw = local_tnt_damage(d, LOCAL_CREEPER_EXPLOSION_RADIUS) * potion::damage_multiplier(&local_effects) as f32 * protection;
                    if raw > 0.0 {
                        let (armor, toughness) = local_armor_totals(&inventory);
                        let reduced = local_armor_reduce(armor, toughness, raw);
                        if armor > 0.0 && reduced > 0.0 {
                            for broken in local_damage_armor(&mut inventory, raw) {
                                local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                while local_chat.len() > 50 { local_chat.remove(0); }
                                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                            }
                        }
                        let remaining = local_absorb_damage(&mut local_absorption, reduced);
                        local_health = (local_health - remaining).max(0.0);
                        let eye = player.eye_position();
                        play_local_sound(&mut sound_registry, "minecraft:entity.player.hurt", eye, eye, 1.0, 1.0);
                        if local_health <= 0.0 && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                            player_dead = true;
                            respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                            local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                        }
                    }
                }
            }
            // 单机骷髅弓：普通难度下每 40 刻（沼泽骷髅/焦骸 70）起手，拉弓 20 刻后射出带不确定度的箭；
            // 敌对箭矢只命中玩家（箭矢按命中时速度结算伤害），沼泽骷髅的箭命中后施加 100 刻中毒。
            local_skeleton_ticks += dt * 20.0;
            if local_skeleton_ticks >= 1.0 {
                let mut steps = 0;
                while local_skeleton_ticks >= 1.0 && steps < 4 {
                    local_skeleton_ticks -= 1.0;
                    steps += 1;
                    let ids: Vec<i32> = local_mobs.entities.iter().filter(|(_, e)| local_skeleton_short(e.kind).is_some()).map(|(id, _)| *id).collect();
                    for id in ids {
                        let Some((pos, kind)) = local_mobs.entities.get(&id).map(|e| (e.pos, e.kind)) else { continue; };
                        let Some(short) = local_skeleton_short(kind) else { continue; };
                        let (dx, dy, dz) = (player.position[0] - pos[0], player.position[1] - pos[1], player.position[2] - pos[2]);
                        let dist_sq = dx * dx + dy * dy + dz * dz;
                        let eye = [pos[0], pos[1] + 1.74, pos[2]];
                        let mut has_los = false;
                        if !player_dead && dist_sq <= 400.0 && dist_sq > 1e-6 {
                            let target = player.eye_position();
                            let (vx, vy, vz) = (target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]);
                            let len = (vx * vx + vy * vy + vz * vz).sqrt();
                            if len > 1e-6 {
                                has_los = raycast(&world, eye, [vx / len, vy / len, vz / len], len).is_none();
                            }
                        }
                        let interval = local_skeleton_interval(short);
                        let shoot = {
                            let ai = local_skeleton_ai.entry(id).or_insert_with(LocalSkeletonAi::new);
                            local_skeleton_ai_tick(ai, has_los, interval)
                        };
                        if shoot {
                            let r1 = local_next_roll(&mut local_projectile_rng);
                            let r2 = local_next_roll(&mut local_projectile_rng);
                            let base = local_skeleton_arrow_base_damage(1.0, 2, r1, r2);
                            let velocity = local_skeleton_arrow_velocity(eye, player.position, 6.0, &mut || local_next_roll(&mut local_projectile_rng));
                            let poison = if short == "bogged" { 100 } else { 0 };
                            let pitch = 1.0 / (local_next_roll(&mut local_projectile_rng) * 0.4 + 0.8);
                            local_projectiles.push(local_skeleton_arrow(id, eye, velocity, base, poison));
                            let listen = player.eye_position();
                            play_local_sound(&mut sound_registry, "minecraft:entity.skeleton.shoot", pos, listen, 1.0, pitch);
                        }
                    }
                    local_skeleton_ai.retain(|id, _| local_mobs.entities.contains_key(id));
                }
            }
            if let Some(deadline) = respawn_at {
                if player_dead && Instant::now() >= deadline {
                    player = xycl_game::Player::new(spawn, 0.0, 0.0);
                    local_health = 20.0;
                    local_food = 20;
                    local_food_ticks = 0.0;
                    local_regen_ticks = 0.0;
                    local_starve_ticks = 0.0;
                    local_effects.clear();
                    local_absorption = 0.0;
                    local_absorption_max = 0.0;
                    local_environment.reset();
                    local_regen_effect_ticks = 0.0;
                    local_poison_effect_ticks = 0.0;
                    player_dead = false;
                    respawn_at = None;
                }
            }
            if !player_dead && !local_creative {
                let hunger = potion::amplifier(&local_effects, "hunger");
                local_food_tick(&mut local_food, &mut local_health, &mut local_food_ticks, &mut local_regen_ticks, &mut local_starve_ticks, hunger, local_gamerules.natural_health_regeneration, dt);
            }
            let entity_verts = xycl_render::entity::build_entity_mesh(
                &local_mobs.entities,
                &|kind| xycl_game::builtin::entity_type_name(kind as u32).map(String::from),
                entity_atlas,
                &world,
                anim_start.elapsed().as_secs_f32(),
            );
            let mut entity_verts = entity_verts;
            entity_verts.extend(xycl_render::entity::build_block_entity_mesh(
                &world,
                entity_atlas,
                xycl_render::blockstate::BlockStateTable::load(),
                &|_, _, _| 0.0,
            ));
            renderer.upload_entities(gpu, &entity_verts);
            let item_verts = xycl_render::mesh::build_item_sprite_mesh(
                &local_drops.entities,
                &|kind| xycl_game::builtin::entity_type_name(kind as u32).map(String::from),
                icon_atlas,
                yaw,
                pitch,
                anim_start.elapsed().as_secs_f32(),
            );
            renderer.upload_item_sprites(gpu, &item_verts);
        }
        let eye = player.eye_position();
        let yr = (yaw as f64).to_radians();
        let pr = (pitch as f64).to_radians();
        let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
        let (mine, place, use_down, use_up) = match ACTION_INPUT.lock() {
            Ok(mut a) => { let p = a.1; a.1 = false; let d = a.2; a.2 = false; let u = a.3; a.3 = false; (a.0, p, d, u) }
            Err(_) => (false, false, false, false),
        };
        if SIGN_CANCEL.swap(false, Ordering::SeqCst) {
            local_sign_editor = None;
        }
        if let Ok(mut queue) = SIGN_QUEUE.lock() {
            if let Some(lines) = queue.take() {
                if let Some((pos, front)) = local_sign_editor {
                    let entry = local_signs.entry(pos).or_default();
                    entry.side_mut(front).set_lines(lines);
                }
            }
        }
        let charge_weapon = match inventory.held(local_held).map(|s| s.item.as_str()) {
            Some("minecraft:bow") => Some(1u8),
            Some("minecraft:crossbow") => Some(2u8),
            _ => None,
        };
        if player_dead || charge_weapon.is_none() {
            local_charging = None;
        } else if let Some(kind) = charge_weapon {
            if use_down && local_charging.is_none() {
                local_charging = Some((kind, Instant::now()));
            }
            if let Some((started_kind, _)) = local_charging {
                if started_kind != kind {
                    local_charging = Some((kind, Instant::now()));
                }
            }
        }
        // 单机盾牌：主手弓/弩蓄力时不举盾，否则查找主手/副手盾牌；按下使用键开始举盾，松开/换槽/死亡取消。
        let shield_slot_now = if charge_weapon.is_none() && !player_dead { local_shield_slot(&inventory, local_held) } else { None };
        if let Some((slot, _)) = local_shield_using {
            let still_there = inventory.slots.get(slot).and_then(|c| c.as_ref())
                .map(|s| s.item == "minecraft:shield" && s.count > 0).unwrap_or(false);
            if shield_slot_now != Some(slot) || !still_there || player_dead {
                local_shield_using = None;
            }
        }
        if use_down && !player_dead && charge_weapon.is_none() {
            if let Some(slot) = shield_slot_now {
                local_shield_using = Some((slot, Instant::now()));
            }
        }
        if use_up || player_dead {
            local_shield_using = None;
        }
        local_shield_blocking = match local_shield_using {
            Some((slot, started)) => inventory.slots.get(slot).and_then(|c| c.as_ref())
                .map(|s| s.item == "minecraft:shield" && s.count > 0).unwrap_or(false)
                && local_shield_raising(started.elapsed().as_secs_f64()),
            None => false,
        };
        if use_up {
            if let Some((kind, started)) = local_charging.take() {
                if !player_dead {
                    if let Some(st) = inventory.held(local_held).cloned() {
                        if st.count > 0 {
                            let elapsed = started.elapsed().as_secs_f64();
                            let quick = local_held_enchantment(&inventory, local_held, "minecraft:quick_charge");
                            let power_level = local_held_enchantment(&inventory, local_held, "minecraft:power");
                            let infinity = local_held_enchantment(&inventory, local_held, "minecraft:infinity") > 0;
                            let multishot = local_held_enchantment(&inventory, local_held, "minecraft:multishot") > 0;
                            let (power, speed, damage, ready) = match kind {
                                1 => {
                                    let power = local_bow_power((elapsed * 20.0) as f32) as f64;
                                    (power, power * 3.0, local_bow_arrow_damage(power_level), power >= 0.1)
                                }
                                _ => {
                                    let charge_seconds = local_crossbow_charge_seconds(quick);
                                    let power = (elapsed / charge_seconds).min(1.0);
                                    (power, 3.15, 2.0, elapsed >= charge_seconds)
                                }
                            };
                            if ready {
                                if let Some(slot) = local_arrow_slot(&inventory) {
                                    let shots = if kind == 2 && multishot { 3 } else { 1 };
                                    for shot in 0..shots {
                                        let offset = if shots == 1 { 0.0 } else { (shot as f32 - 1.0) * 10.0 };
                                        local_projectiles.push(local_arrow_projectile(player.eye_position(), yaw + offset, pitch, speed, damage));
                                    }
                                    local_consume_arrow(&mut inventory, slot, local_creative, kind == 1 && infinity);
                                    if !local_creative {
                                        if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                            local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                            while local_chat.len() > 50 { local_chat.remove(0); }
                                            status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                        }
                                    }
                                    let sound = if kind == 1 { "minecraft:entity.arrow.shoot" } else { "minecraft:item.crossbow.shoot" };
                                    let sound_pitch = if kind == 1 { 1.0 + power as f32 * 0.5 } else { 1.0 };
                                    let shot_eye = player.eye_position();
                                    play_local_sound(&mut sound_registry, sound, shot_eye, shot_eye, 0.5, sound_pitch);
                                    uses += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        let rod_held = inventory.held(local_held).map_or(false, |s| s.item == "minecraft:fishing_rod");
        if rod_held && !player_dead && (use_down || place) {
            let eye = player.eye_position();
            let roll = (local_fishing_rng % 1000) as f32 / 1000.0;
            if local_fishing.is_some() {
                let (bite, on_ground, open_water, pos) = {
                    let b = local_fishing.as_ref().unwrap();
                    (b.biting(), b.on_ground, b.open_water, b.pos)
                };
                local_fishing = None;
                local_fishing_ticks = 0.0;
                let mut message = None;
                if bite {
                    let luck = local_held_enchantment(&inventory, local_held, "minecraft:luck_of_the_sea");
                    let loot = fishing::loot(luck, open_water, &mut local_fishing_rng);
                    message = Some(format!("钓到了 {} x{}", loot.item.trim_start_matches("minecraft:"), loot.count));
                    let state = if loot.state != 0 { loot.state } else { item_state(&loot.item) };
                    let stack = LocalStack { item: loot.item.clone(), state, count: loot.count, damage: loot.damage, components: loot.components };
                    let left = inventory.add_stack(&stack);
                    if left > 0 {
                        local_drops.spawn_with_components(&stack.item, stack.state, left, stack.damage.max(0), stack.components.clone(), pos, [0.0, 1.2, 0.0]);
                    }
                    let gained = (local_fishing_rng % 6 + 1) as i64;
                    local_xp = local_xp.saturating_add(gained).min(1_000_000_000);
                }
                if message.is_some() {
                    local_chat.push(message.unwrap());
                }
                let dmg = if bite { 1 } else if on_ground { 2 } else { 0 };
                if !local_creative {
                    for _ in 0..dmg {
                        if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                            local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                            break;
                        }
                    }
                }
                while local_chat.len() > 50 { local_chat.remove(0); }
                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                play_local_sound(&mut sound_registry, "minecraft:fishing_bobber_retrieve", eye, eye, 1.0, 0.4 / (roll * 0.4 + 0.8));
                uses += 1;
            } else {
                let luck = local_held_enchantment(&inventory, local_held, "minecraft:luck_of_the_sea");
                let lure = local_held_enchantment(&inventory, local_held, "minecraft:lure") * 20;
                let bobber = fishing::cast(eye, dir, yaw, luck, lure, &mut local_fishing_rng);
                local_fishing = Some(bobber);
                play_local_sound(&mut sound_registry, "minecraft:fishing_bobber_throw", eye, eye, 0.5, 0.4 / (roll * 0.4 + 0.8));
                uses += 1;
            }
        }
        if place && charge_weapon.is_none() && !rod_held {
            // 右键护甲：对应护甲槽为空时穿上（生存模式从快捷栏移出）。
            if let Some(st) = inventory.held(local_held).cloned() {
                if st.count > 0 {
                    if let Some((slot, _, _)) = local_armor_stats(&st.item) {
                        let armor_index = 5 + slot;
                        if armor_index < 9 && inventory.slots[armor_index].is_none() {
                            inventory.slots[armor_index] = Some(st);
                            if inventory.slots[36 + local_held as usize].as_ref().map_or(false, |h| h.count > 1) {
                                if let Some(h) = inventory.slots[36 + local_held as usize].as_mut() { h.count -= 1; }
                            } else {
                                inventory.slots[36 + local_held as usize] = None;
                            }
                            let eye = player.eye_position();
                            play_local_sound(&mut sound_registry, "minecraft:item.armor.equip_generic", eye, eye, 1.0, 1.0);
                            uses += 1;
                        }
                    }
                }
            }
            if let Some((hx, hy, hz, face, hit_point)) = raycast_hit(&world, eye, dir, 5.0) {
                let hit_name = table.block_name(world.block_state(hx, hy, hz));
                let is_crafting_table = hit_name == Some("minecraft:crafting_table");
                let cooking_station = match hit_name {
                    Some("minecraft:furnace") => Some(craft::CookingStation::Furnace),
                    Some("minecraft:blast_furnace") => Some(craft::CookingStation::BlastFurnace),
                    Some("minecraft:smoker") => Some(craft::CookingStation::Smoker),
                    _ => None,
                };
                let is_furnace = cooking_station.is_some();
                let is_chest = matches!(hit_name, Some("minecraft:chest") | Some("minecraft:trapped_chest") | Some("minecraft:barrel"));
                let is_dispenser = matches!(hit_name, Some("minecraft:dispenser") | Some("minecraft:dropper"));
                let is_hopper = hit_name == Some("minecraft:hopper");
                let is_shulker = hit_name.map(|n| n.ends_with("shulker_box")).unwrap_or(false);
                let is_ender_chest = hit_name == Some("minecraft:ender_chest");
                let is_stonecutter = hit_name == Some("minecraft:stonecutter");
                let is_smithing = hit_name == Some("minecraft:smithing_table");
                let is_crafter = hit_name == Some("minecraft:crafter");
                let is_anvil = matches!(hit_name, Some("minecraft:anvil") | Some("minecraft:chipped_anvil") | Some("minecraft:damaged_anvil"));
                let is_enchanting = hit_name == Some("minecraft:enchanting_table");
                let is_grindstone = matches!(hit_name, Some("minecraft:grindstone"));
                let is_brewing = hit_name == Some("minecraft:brewing_stand");
                let is_beacon = hit_name == Some("minecraft:beacon");
                let is_loom = hit_name == Some("minecraft:loom");
                let is_cartography = hit_name == Some("minecraft:cartography_table");
                let is_bed = hit_name.map(|name| name.ends_with("_bed")).unwrap_or(false);
        let is_lever = hit_name == Some("minecraft:lever");
        let is_button = hit_name.map(redstone::is_button_name).unwrap_or(false);
        let is_diode = hit_name == Some("minecraft:repeater") || hit_name == Some("minecraft:comparator");
        let is_daylight = hit_name == Some("minecraft:daylight_detector");
        let is_composter = hit_name == Some("minecraft:composter");
        let is_cauldron = hit_name.map(cauldron::is_cauldron).unwrap_or(false);
        let is_campfire = hit_name.map(campfire::is_campfire).unwrap_or(false);
        let is_jukebox = hit_name == Some("minecraft:jukebox");
        let is_lectern = hit_name.map(lectern::is_lectern).unwrap_or(false);
        let is_bookshelf = hit_name.map(bookshelf::is_chiseled_bookshelf).unwrap_or(false);
        let is_sign = hit_name.map(signs::is_sign).unwrap_or(false);
        let is_pot = hit_name.map(pot::is_pot_or_potted).unwrap_or(false);
        let is_note_block = hit_name == Some("minecraft:note_block");
        let is_openable = hit_name.map(doors::is_openable).unwrap_or(false);
                let off = match face { 0 => (0, -1, 0), 1 => (0, 1, 0), 2 => (0, 0, -1), 3 => (0, 0, 1), 4 => (-1, 0, 0), _ => (1, 0, 0) };
                let (tx, ty, tz) = (hx + off.0, hy + off.1, hz + off.2);
                let px = player.position[0];
                let py = player.position[1];
                let pz = player.position[2];
                let half = xycl_game::player::PLAYER_WIDTH / 2.0;
                let overlaps = (tx as f64) < px + half && (tx as f64 + 1.0) > px - half
                    && (ty as f64) < py + xycl_game::player::PLAYER_HEIGHT && (ty as f64 + 1.0) > py
                    && (tz as f64) < pz + half && (tz as f64 + 1.0) > pz - half;
                // 锄/锹通过 26.4 的 block_transformer 规则改变点击方块，打火石与桶在相邻位置放火/放流体。
                let mut used_on_block = false;
                let held_item = inventory.held(local_held).map(|s| s.item.clone());
                if held_item.as_deref() == Some("minecraft:map")
                    && local_use_empty_map(&mut inventory, local_held, &mut local_maps, &item_state, px, pz)
                {
                    used_on_block = true;
                    uses += 1;
                }
                if !used_on_block && is_cauldron {
                    let block_state = world.block_state(hx, hy, hz);
                    let above_is_water = table.block_name(world.block_state(hx, hy + 1, hz)) == Some("minecraft:water");
                    let held_stack = inventory.held(local_held).cloned();
                    if let Some(result) = cauldron::interact(&table, block_state, held_stack.as_ref(), local_creative, above_is_water) {
                        let mut changed = false;
                        if result.new_state != block_state && world.set_block_state(hx, hy, hz, result.new_state) {
                            xycl_game::light::relight_region(&mut world, hx.div_euclid(16), hz.div_euclid(16), 1, &|state| local_light_props(state, &table, &solid_states));
                            record_edit(&mut edits, hx, hy, hz, result.new_state);
                            changed = true;
                        }
                        if (0..9).contains(&local_held) {
                            local_cauldron_apply_held(&mut inventory, local_held, result.held, &mut local_drops, player.position);
                        }
                        if let Some(sound) = result.sound {
                            play_local_sound(&mut sound_registry, sound, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [eye[0], eye[1], eye[2]], 1.0, 1.0);
                        }
                        if changed {
                            let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                        }
                        uses += 1;
                        used_on_block = true;
                    }
                }
                if !used_on_block && is_composter {
                    if let Some(level) = composter::level(&table, world.block_state(hx, hy, hz)) {
                        if level == composter::READY_LEVEL {
                            let mut changes = Vec::new();
                            if composter::extract(&mut world, &table, [hx, hy, hz], &mut changes) {
                                for &(cx, cy, cz, st) in &changes {
                                    record_edit(&mut edits, cx, cy, cz, st);
                                }
                                let listener = [eye[0], eye[1], eye[2]];
                                play_local_sound(&mut sound_registry, "minecraft:block.composter.empty", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                                let ox = (local_nature_rng.next_u32() % 1000) as f64 / 1000.0 - 0.5;
                                let oz = (local_nature_rng.next_u32() % 1000) as f64 / 1000.0 - 0.5;
                                local_drops.spawn("minecraft:bone_meal", item_state("minecraft:bone_meal"), 1, [hx as f64 + 0.5 + ox, hy as f64 + 1.01, hz as f64 + 0.5 + oz], [0.0, 0.1, 0.0]);
                                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                                uses += 1;
                                used_on_block = true;
                            }
                        } else if let Some(stack) = inventory.held(local_held).cloned() {
                            let mut changes = Vec::new();
                            if let Some(_rolled) = composter::fill(&mut world, &table, [hx, hy, hz], &stack.item, &mut local_nature_rng, &mut changes) {
                                if level < composter::MAX_LEVEL {
                                    for &(cx, cy, cz, st) in &changes {
                                        record_edit(&mut edits, cx, cy, cz, st);
                                    }
                                    let reached_ready = composter::level(&table, world.block_state(hx, hy, hz)) == Some(composter::MAX_LEVEL);
                                    let sound = if reached_ready { "minecraft:block.composter.fill_success" } else { "minecraft:block.composter.fill" };
                                    let listener = [eye[0], eye[1], eye[2]];
                                    play_local_sound(&mut sound_registry, sound, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                                    if !local_creative {
                                        inventory.consume_held(local_held);
                                    }
                                    if !changes.is_empty() {
                                        let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                                    }
                                    uses += 1;
                                }
                                used_on_block = true;
                            }
                        }
                    }
                }
                if !used_on_block && is_jukebox {
                    let pos = [hx, hy, hz];
                    let listener = [eye[0], eye[1], eye[2]];
                    // 26.4 JukeboxBlock.useWithoutItem：有唱片时弹出唱片；空唱片机手持唱片则插入并开始播放。
                    let popped = local_jukeboxes.get(&pos).and_then(|entry| entry.stack.clone());
                    if let Some(stack) = popped {
                        if let Some(entry) = local_jukeboxes.get_mut(&pos) {
                            entry.stop();
                            entry.stack = None;
                        }
                        // 26.4 popOutTheItem: playlist mode drops at block center y+2.2, otherwise y+1.01 with a 0.7 XZ offset.
                        let playlist = table.block_name(world.block_state(hx, hy + 1, hz)).map(jukebox::is_playlist_container).unwrap_or(false);
                        let drop_pos = if playlist {
                            [hx as f64 + 0.5, hy as f64 + 2.2, hz as f64 + 0.5]
                        } else {
                            let ox = (local_nature_rng.next_u32() % 1000) as f64 / 1000.0 - 0.5;
                            let oz = (local_nature_rng.next_u32() % 1000) as f64 / 1000.0 - 0.5;
                            [hx as f64 + 0.5 + ox * 0.7, hy as f64 + 1.01, hz as f64 + 0.5 + oz * 0.7]
                        };
                        local_drops.spawn_with_components(&stack.item, stack.state, 1, stack.damage, stack.components.clone(), drop_pos, [0.0, 0.0, 0.0]);
                        let seeds = local_sync_jukebox_signals(&mut world, &local_jukeboxes);
                        if !seeds.is_empty() {
                            let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                        }
                        used_on_block = true;
                    } else if let Some(stack) = inventory.held(local_held).cloned() {
                        if jukebox::is_music_disc(&stack.item) {
                            if !local_creative {
                                inventory.consume_held(local_held);
                            }
                            let mut inserted = stack;
                            inserted.count = 1;
                            let entry = local_jukeboxes.entry(pos).or_insert_with(jukebox::Jukebox::new);
                            if let Some(song) = entry.set_item(Some(inserted)) {
                                play_local_sound(&mut sound_registry, &jukebox::sound_event(&song), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 3.0, 1.0);
                            }
                            let seeds = local_sync_jukebox_signals(&mut world, &local_jukeboxes);
                            if !seeds.is_empty() {
                                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                            }
                            uses += 1;
                            used_on_block = true;
                        }
                    }
                }
                if !used_on_block && is_lectern {
                    let pos = [hx, hy, hz];
                    let listener = [eye[0], eye[1], eye[2]];
                    // 26.4 LecternBlock.useItemOn/useWithoutItem：有书时打开讲台；无书且手持成书/书与笔时放书并播 item.book.put。
                    let current = local_lecterns.get(&pos).cloned().unwrap_or_default();
                    if current.has_book() {
                        if !inventory.lectern_open() && !inventory.chest_open() && !inventory.beacon_open() && !inventory.loom_open() {
                            inventory.open_lectern(pos, current, &recipes, &item_state);
                        }
                        used_on_block = true;
                    } else if let Some(stack) = inventory.held(local_held).cloned() {
                        if lectern::is_lectern_book(&stack.item) {
                            let mut book = stack;
                            book.count = 1;
                            if !local_creative {
                                inventory.consume_held(local_held);
                            }
                            let mut entry = current;
                            entry.set_book(Some(book));
                            local_lecterns.insert(pos, entry);
                            play_local_sound(&mut sound_registry, "minecraft:item.book.put", [hx as f64 + 0.5, hy as f64 + 1.0, hz as f64 + 0.5], listener, 1.0, 1.0);
                            let seeds = local_sync_lectern_signals(&mut world, &local_lecterns);
                            if !seeds.is_empty() {
                                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                            }
                            uses += 1;
                            used_on_block = true;
                        }
                    }
                }
                if !used_on_block && is_note_block {
                    // 26.4：手持方块时 useItemOn 先在点击面外侧放方块；只有放不下才进入 useWithoutItem 调音。
                    let held_places_block = world.block_state(tx, ty, tz) == 0
                        && inventory.held(local_held).map(|st| st.state != 0).unwrap_or(false);
                    if !held_places_block {
                        let pos = [hx, hy, hz];
                        let listener = [eye[0], eye[1], eye[2]];
                        // 26.4 NoteBlock.useWithoutItem：循环 NOTE 0..=24，并按当前乐器播放（自定义头颅音效未建模时不播）。
                        let instrument = note::instrument_at(&world, &table, pos);
                        let entry = local_notes.entry(pos).or_insert_with(|| note::NoteBlock::new(instrument));
                        entry.refresh_instrument(instrument);
                        let instrument = entry.instrument.clone();
                        let tuned = entry.tune();
                        if note::can_play(&world, pos, &instrument) {
                            if let Some((event, pitch)) = note::play_sound(&instrument, tuned) {
                                play_local_sound(&mut sound_registry, event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, note::VOLUME, pitch);
                            }
                        }
                        uses += 1;
                        used_on_block = true;
                    }
                }
                if !used_on_block && is_campfire {
                    let pos = [hx, hy, hz];
                    let lit = campfire::is_lit(&table, world.block_state(hx, hy, hz));
                    let listener = [eye[0], eye[1], eye[2]];
                    // 26.4 CampfireBlock.useItemOn：可烹饪物品先放入第一个空槽；铲子熄灭火；打火石/火焰弹点燃。
                    let held_cook = held_item.as_deref().and_then(|item| recipes.smelt_at(item, craft::CookingStation::Campfire).map(|r| r.cooking_time));
                    if let Some(cooking_time) = held_cook {
                        let entry = local_campfires.entry(pos).or_insert_with(LocalCampfire::new);
                        if let Some(slot) = entry.slots.iter().position(|s| s.is_none()) {
                            entry.slots[slot] = inventory.held(local_held).cloned();
                            entry.progress[slot] = 0;
                            entry.total[slot] = cooking_time.max(1);
                            if !local_creative {
                                inventory.consume_held(local_held);
                            }
                            uses += 1;
                        }
                        // 原版即使营火未点燃或四槽已满也消耗这次点击并使用该物品。
                        used_on_block = true;
                    } else if lit && held_item.as_deref().map(campfire::is_shovel).unwrap_or(false) {
                        if campfire::set_lit(&mut world, &table, pos, false) {
                            record_edit(&mut edits, hx, hy, hz, world.block_state(hx, hy, hz));
                            play_local_sound(&mut sound_registry, "minecraft:entity.generic.extinguish_fire", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                            if !local_creative {
                                if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                    local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                    while local_chat.len() > 50 { local_chat.remove(0); }
                                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                }
                            }
                            uses += 1;
                            used_on_block = true;
                        }
                    } else if !lit && matches!(held_item.as_deref(), Some("minecraft:flint_and_steel") | Some("minecraft:fire_charge")) {
                        if campfire::set_lit(&mut world, &table, pos, true) {
                            record_edit(&mut edits, hx, hy, hz, world.block_state(hx, hy, hz));
                            let fire_charge = held_item.as_deref() == Some("minecraft:fire_charge");
                            let sound = if fire_charge { "minecraft:item.firecharge.use" } else { "minecraft:item.flintandsteel.use" };
                            play_local_sound(&mut sound_registry, sound, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                            if !local_creative {
                                if fire_charge {
                                    inventory.consume_held(local_held);
                                } else if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                    local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                    while local_chat.len() > 50 { local_chat.remove(0); }
                                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                }
                            }
                            uses += 1;
                            used_on_block = true;
                        }
                    }
                }
                if let Some(item) = held_item.as_deref() {
                    if let Some(kind) = local_block_transformer_kind(item) {
                        let clicked = table.block_name(world.block_state(hx, hy, hz)).unwrap_or("");
                        let above = table.block_name(world.block_state(hx, hy + 1, hz)).unwrap_or("");
                        if let Some((target, sound)) = local_transformed_block(kind, clicked, local_air_tag(above), face != 0) {
                            let state = if target == "minecraft:farmland" {
                                table.find_state(target, &[("moisture", "0")]).or_else(|| table.find_state(target, &[]))
                            } else {
                                table.find_state(target, &[])
                            };
                            if let Some(state) = state {
                                if world.set_block_state(hx, hy, hz, state) {
                                    xycl_game::light::relight_region(&mut world, hx >> 4, hz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                    record_edit(&mut edits, hx, hy, hz, state);
                                    let listener = [eye[0], eye[1], eye[2]];
                                    play_local_sound(&mut sound_registry, sound, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                                    if !local_creative {
                                        if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                            local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                            while local_chat.len() > 50 { local_chat.remove(0); }
                                            status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                        }
                                    }
                                    uses += 1;
                                    used_on_block = true;
                                }
                            }
                        }
                    } else if item == "minecraft:flint_and_steel" {
                        if hit_name == Some("minecraft:tnt") && world.block_state(hx, hy, hz) != 0 && world.set_block_state(hx, hy, hz, 0) {
                            // 26.4：用打火石点击 TNT 会把方块移除并生成点燃的 TNT（引信 80 刻）。
                            record_edit(&mut edits, hx, hy, hz, 0);
                            local_tnt_prime(&mut local_tnts, [hx as f64 + 0.5, hy as f64, hz as f64 + 0.5], [0.0, 4.0, 0.0], LOCAL_TNT_FUSE);
                            let listener = [eye[0], eye[1], eye[2]];
                            play_local_sound(&mut sound_registry, "minecraft:entity.tnt.primed", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                            if !local_creative {
                                if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                    local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                    while local_chat.len() > 50 { local_chat.remove(0); }
                                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                }
                            }
                            uses += 1;
                            used_on_block = true;
                        } else if world.block_state(tx, ty, tz) == 0 {
                            if let Some(state) = fire::placement_state(&world, &table, &solid_states, [tx, ty, tz]) {
                                if world.set_block_state(tx, ty, tz, state) {
                                    fire::schedule(&mut world, [tx, ty, tz], 30 + (local_nature_rng.next_u32() % 10) as u64);
                                    xycl_game::light::relight_region(&mut world, tx >> 4, tz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                    record_edit(&mut edits, tx, ty, tz, state);
                                    let listener = [eye[0], eye[1], eye[2]];
                                    play_local_sound(&mut sound_registry, "minecraft:item.flintandsteel.use", [tx as f64 + 0.5, ty as f64 + 0.5, tz as f64 + 0.5], listener, 1.0, 1.0);
                                    if !local_creative {
                                        if let Some(broken) = local_damage_held_tool(&mut inventory, local_held) {
                                            local_chat.push(format!("{} 已损坏", broken.trim_start_matches("minecraft:")));
                                            while local_chat.len() > 50 { local_chat.remove(0); }
                                            status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                                        }
                                    }
                                    uses += 1;
                                    used_on_block = true;
                                }
                            }
                        }
                    } else if item == "minecraft:water_bucket" || item == "minecraft:lava_bucket" {
                        if world.block_state(tx, ty, tz) == 0 {
                            let (fluid, sound) = if item == "minecraft:water_bucket" { ("minecraft:water", "minecraft:item.bucket.empty_water") } else { ("minecraft:lava", "minecraft:item.bucket.empty_lava") };
                            if let Some(state) = table.find_state(fluid, &[("level", "0")]) {
                                if world.set_block_state(tx, ty, tz, state) {
                                    xycl_game::light::relight_region(&mut world, tx >> 4, tz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                    record_edit(&mut edits, tx, ty, tz, state);
                                    let listener = [eye[0], eye[1], eye[2]];
                                    play_local_sound(&mut sound_registry, sound, [tx as f64 + 0.5, ty as f64 + 0.5, tz as f64 + 0.5], listener, 1.0, 1.0);
                                    if !local_creative && (0..9).contains(&local_held) {
                                        inventory.slots[36 + local_held as usize] = Some(LocalStack { item: "minecraft:bucket".to_string(), state: item_state("minecraft:bucket"), count: 1, ..Default::default() });
                                    }
                                    uses += 1;
                                    used_on_block = true;
                                }
                            }
                        }
                    } else if item == "minecraft:bucket" {
                        let clicked_state = world.block_state(hx, hy, hz);
                        if let Some(filled) = local_bucket_fill_item(&table, clicked_state) {
                            if world.set_block_state(hx, hy, hz, 0) {
                                xycl_game::light::relight_region(&mut world, hx >> 4, hz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                record_edit(&mut edits, hx, hy, hz, 0);
                                let sound = if filled == "minecraft:water_bucket" { "minecraft:item.bucket.fill_water" } else { "minecraft:item.bucket.fill_lava" };
                                let listener = [eye[0], eye[1], eye[2]];
                                play_local_sound(&mut sound_registry, sound, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                                if !local_creative && (0..9).contains(&local_held) {
                                    inventory.slots[36 + local_held as usize] = Some(LocalStack { item: filled.to_string(), state: item_state(filled), count: 1, ..Default::default() });
                                }
                                uses += 1;
                                used_on_block = true;
                            }
                        }
                    } else if item == "minecraft:bone_meal" {
                        let clicked_name = table.block_name(world.block_state(hx, hy, hz)).unwrap_or("");
                        let changed = if let Some(changes) = crops::bonemeal_any(&mut world, &table, [hx, hy, hz], &mut local_nature_rng) {
                            Some(changes)
                        } else if crops::tall_grass_pair(clicked_name).is_some() {
                            crops::bonemeal_tall_grass(&mut world, &table, [hx, hy, hz])
                        } else if clicked_name == "minecraft:grass_block" {
                            crops::grass_bonemeal(&mut world, &table, &solid_states, [hx, hy, hz], &mut local_nature_rng)
                        } else if saplings::is_sapling(clicked_name) {
                            saplings::bone_meal(&mut world, &table, [hx, hy, hz], &mut local_nature_rng)
                        } else {
                            None
                        };
                        if let Some(changes) = changed {
                            for (cx, cy, cz, state) in changes {
                                xycl_game::light::relight_region(&mut world, cx >> 4, cz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                record_edit(&mut edits, cx, cy, cz, state);
                                local_particles.spawn_burst([cx as f64 + 0.5, cy as f64 + 0.5, cz as f64 + 0.5], [0.3, 0.95, 0.35], 12, 1.2, Some("particle/generic_4"));
                            }
                            let listener = [eye[0], eye[1], eye[2]];
                            play_local_sound(&mut sound_registry, "minecraft:item.bone_meal.use", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 1.0);
                            if !local_creative {
                                inventory.consume_held(local_held);
                            }
                            uses += 1;
                            used_on_block = true;
                        }
                    } else if let Some(crop) = crops::seed_crop(item) {
                        let below_name = table.block_name(world.block_state(tx, ty - 1, tz)).unwrap_or("");
                        let soil_ok = if crops::is_crop(crop) {
                            below_name == "minecraft:farmland"
                        } else {
                            crops::supports_vegetation(below_name)
                        };
                        if world.block_state(tx, ty, tz) == 0 && soil_ok {
                            if let Some(state) = crops::plant_state(&table, item) {
                                if world.set_block_state(tx, ty, tz, state) {
                                    xycl_game::light::relight_region(&mut world, tx >> 4, tz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                    record_edit(&mut edits, tx, ty, tz, state);
                                    let listener = [eye[0], eye[1], eye[2]];
                                    play_local_sound(&mut sound_registry, "minecraft:item.crop.plant", [tx as f64 + 0.5, ty as f64 + 0.5, tz as f64 + 0.5], listener, 1.0, 1.0);
                                    if !local_creative {
                                        inventory.consume_held(local_held);
                                    }
                                    uses += 1;
                                    used_on_block = true;
                                }
                            }
                        }
                    }
                }
                if !used_on_block && (is_lever || is_button || is_diode || is_daylight) {
                    let mut handled = false;
                    match redstone::click(&mut world, &table, [hx, hy, hz]) {
                        Some(redstone::Click::Lever { powered }) => {
                            handled = true;
                            play_local_sound(&mut sound_registry, "minecraft:block.lever.click", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 0.3, if powered { 0.6 } else { 0.5 });
                        }
                        Some(redstone::Click::Button { ticks, wooden }) => {
                            handled = true;
                            if ticks > 0 {
                                local_button_timers.retain(|(p, _)| *p != (hx, hy, hz));
                                local_button_timers.push(((hx, hy, hz), ticks as f64));
                            }
                            let event = if wooden { "minecraft:block.wooden_button.click_on" } else { "minecraft:block.stone_button.click_on" };
                            play_local_sound(&mut sound_registry, event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 0.3, 0.5);
                        }
                        Some(redstone::Click::Consumed) => {
                            handled = true;
                        }
                        Some(redstone::Click::Repeater { delay }) => {
                            handled = true;
                            play_local_sound(&mut sound_registry, "minecraft:block.repeater.click", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 0.3, 0.6 + delay as f32 * 0.1);
                        }
                        Some(redstone::Click::Comparator { subtract }) => {
                            handled = true;
                            play_local_sound(&mut sound_registry, "minecraft:block.comparator.click", [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 0.3, if subtract { 0.55 } else { 0.5 });
                        }
                        Some(redstone::Click::Daylight { .. }) => {
                            handled = true;
                            let pos = [hx, hy, hz];
                            local_daylights.insert(pos);
                            // 26.4 切换反转后立即 updateSignalStrength，再通知邻居。
                            let _ = local_refresh_daylight(&mut world, &table, pos, day_time, &local_weather);
                        }
                        None => {}
                    }
                    if handled {
                        let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                        uses += 1;
                        used_on_block = true;
                    }
                }
                if !used_on_block && is_openable {
                    if let Some(toggled) = doors::toggle(&mut world, &table, [hx, hy, hz]) {
                        if let Some(name) = hit_name {
                            let event = doors::sound_event(name, toggled.open);
                            play_local_sound(&mut sound_registry, &event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 1.0, 1.0);
                        }
                        for p in &toggled.changed {
                            let state = world.block_state(p[0], p[1], p[2]);
                            record_edit(&mut edits, p[0], p[1], p[2], state);
                        }
                        uses += 1;
                        used_on_block = true;
                    }
                }
                if !used_on_block && is_bookshelf {
                    let shelf_pos = [hx, hy, hz];
                    let block_state = world.block_state(hx, hy, hz);
                    if let Some(slot) = bookshelf::hit_slot(&table, block_state, shelf_pos, hit_point, face) {
                        used_on_block = true;
                        let mut shelf = local_shelves.remove(&shelf_pos).unwrap_or_default();
                        if slot >= shelf.slots.len() { shelf.slots.resize(slot + 1, None); }
                        let mut refresh = false;
                        if shelf.slots[slot].is_none()
                            && held_item.as_deref().map(bookshelf::is_book).unwrap_or(false)
                        {
                            if let Some(mut one) = inventory.held(local_held).cloned() {
                                one.count = 1;
                                let enchanted = one.item == "minecraft:enchanted_book";
                                shelf.slots[slot] = Some(one);
                                shelf.last_interacted = slot as i32;
                                if !local_creative {
                                    inventory.consume_held(local_held);
                                }
                                let event = bookshelf::sound_event(true, enchanted);
                                play_local_sound(&mut sound_registry, event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [eye[0], eye[1], eye[2]], 1.0, 1.0);
                                refresh = true;
                            }
                        } else if let Some(taken) = shelf.slots[slot].take() {
                            // 26.4 useWithoutItem removeBook：取出书目，放不下则掉落到世界中。
                            let enchanted = taken.item == "minecraft:enchanted_book";
                            shelf.last_interacted = slot as i32;
                            let left = inventory.add_stack(&taken);
                            if left > 0 {
                                local_drops.spawn_with_components(&taken.item, taken.state, left, taken.damage, taken.components.clone(), [hx as f64 + 0.5, hy as f64 + 1.0, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                            }
                            let event = bookshelf::sound_event(false, enchanted);
                            play_local_sound(&mut sound_registry, event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [eye[0], eye[1], eye[2]], 1.0, 1.0);
                            refresh = true;
                        }
                        if refresh {
                            if let Some(new_state) = bookshelf::occupied_state(&table, block_state, &shelf.slots) {
                                if new_state != block_state && world.set_block_state(hx, hy, hz, new_state) {
                                    record_edit(&mut edits, hx, hy, hz, new_state);
                                    let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                                }
                            }
                            uses += 1;
                        }
                        if shelf.has_items() || shelf.last_interacted >= 0 {
                            local_shelves.insert(shelf_pos, shelf);
                        }
                    }
                }
                if !used_on_block && is_sign {
                    let sign_pos = [hx, hy, hz];
                    let block_state = world.block_state(hx, hy, hz);
                    let front = signs::front_side(&table, block_state, sign_pos, player.position);
                    let mut sign = local_signs.remove(&sign_pos).unwrap_or_default();
                    let applied = held_item.as_deref().and_then(|item| signs::apply_item(&mut sign, front, item));
                    if let Some(kind) = applied {
                        play_local_sound(&mut sound_registry, signs::apply_sound(kind), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 1.0, 1.0);
                        if !local_creative {
                            inventory.consume_held(local_held);
                        }
                        uses += 1;
                    } else if sign.waxed {
                        play_local_sound(&mut sound_registry, signs::WAXED_INTERACT_FAIL, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], eye, 1.0, 1.0);
                    } else {
                        local_sign_editor = Some((sign_pos, front));
                    }
                    if sign != signs::LocalSign::default() {
                        local_signs.insert(sign_pos, sign);
                    }
                    used_on_block = true;
                }
                if !used_on_block && is_pot {
                    // 26.4 FlowerPotBlock.useItemOn / useWithoutItem：空盆放入可盆栽植物并消耗 1；
                    // 有内容盆遇到可盆栽物品时 CONSUME 不改变；否则取出内容并恢复空盆。
                    let current = hit_name.unwrap_or("");
                    match pot::use_result(current, held_item.as_deref()) {
                        pot::PotUse::Insert => {
                            if let Some(next) = held_item.as_deref().and_then(|item| pot::potted_state(&table, item)) {
                                if world.set_block_state(hx, hy, hz, next) {
                                    record_edit(&mut edits, hx, hy, hz, next);
                                    if !local_creative {
                                        inventory.consume_held(local_held);
                                    }
                                    uses += 1;
                                }
                            }
                        }
                        pot::PotUse::Empty => {
                            if let Some(content) = pot::content_item(current) {
                                if let Some(empty) = pot::empty_state(&table) {
                                    if world.set_block_state(hx, hy, hz, empty) {
                                        record_edit(&mut edits, hx, hy, hz, empty);
                                        let state = table.find_state(&content, &[]).unwrap_or(0);
                                        let stack = LocalStack { item: content.clone(), state, count: 1, ..Default::default() };
                                        let left = inventory.add_stack(&stack);
                                        if left > 0 {
                                            local_drops.spawn_with_components(&content, state, left, 0, LocalComponents::default(), [hx as f64 + 0.5, hy as f64 + 1.0, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                        }
                                        uses += 1;
                                    }
                                }
                            }
                        }
                        pot::PotUse::Nothing => {}
                    }
                    used_on_block = true;
                }
                if !used_on_block && !is_crafting_table && !is_furnace && !is_chest && !is_dispenser && !is_hopper && !is_shulker && !is_ender_chest && !is_stonecutter && !is_smithing && !is_crafter && !is_anvil && !is_enchanting && !is_grindstone && !is_brewing && !is_beacon && !is_loom && !is_cartography && !is_lectern && !is_bookshelf && !is_bed && !is_lever && !is_button && !is_openable && !inventory.table_open() && !inventory.furnace_open() && !inventory.chest_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.grindstone_open() && !inventory.brewing_open() && !inventory.beacon_open() && !inventory.loom_open() && !inventory.cartography_open() && !inventory.lectern_open() && !overlaps && world.block_state(tx, ty, tz) == 0 {
                    if !is_sign {
                    if let Some(st) = inventory.held(local_held).cloned() {
                        let mut place_state = redstone::orient_placement(&table, redstone::default_placement(&table, st.state), yaw);
                        if st.item == "minecraft:redstone_torch" {
                            // 26.4 torch placement: a side click attaches a wall torch
                            // facing away from the clicked face; clicking a ceiling
                            // fails (floor torches need a floor below).
                            if off.1 == 0 {
                                let facing = if off.0 == 1 { "east" } else if off.0 == -1 { "west" } else if off.2 == 1 { "south" } else if off.2 == -1 { "north" } else { "" };
                                if !facing.is_empty() {
                                    if let Some(wall) = table.find_state("minecraft:redstone_wall_torch", &[("facing", facing), ("lit", "true")]) {
                                        place_state = wall;
                                    }
                                }
                            } else if off.1 == -1 {
                                place_state = 0;
                            }
                        }
                        if st.item == "minecraft:string" {
                            place_state = tripwire::wire_placement_state(&table, &world, [tx, ty, tz]).unwrap_or(0);
                        } else if st.item == "minecraft:tripwire_hook" {
                            let support = world.block_state(hx, hy, hz);
                            let solid = solid_states.get(support as usize).copied().unwrap_or(false);
                            place_state = if off.1 == 0 && solid {
                                tripwire::hook_placement_state(&table, [off.0, off.1, off.2]).unwrap_or(0)
                            } else {
                                0
                            };
                        }
                        if table.block_name(place_state) == Some("minecraft:hopper") {
                            // HopperBlock.getStateForPlacement：FACING 为点击面反方向，轴为 Y 时朝下；默认 ENABLED。
                            let facing = if off.1 != 0 { "down" } else if off.0 == 1 { "west" } else if off.0 == -1 { "east" } else if off.2 == 1 { "north" } else { "south" };
                            place_state = table.state_with(place_state, &[("facing", facing), ("enabled", "true")]).unwrap_or(place_state);
                        }
                        if table.block_name(place_state).map(campfire::is_campfire).unwrap_or(false) {
                            // 26.4 CampfireBlock.getStateForPlacement：FACING 为玩家水平朝向（引擎 yaw 0 朝南），默认点燃。
                            if let Some(placed) = campfire::placement_state(&table, &st.item, yaw) {
                                place_state = placed;
                            }
                        }
                        if table.block_name(place_state) == Some("minecraft:lectern") {
                            // 26.4 LecternBlock.getStateForPlacement：FACING 为玩家水平朝向的反方向（引擎 yaw 0 朝北 → facing south）。
                            if let Some(placed) = lectern::placement_state(&table, yaw) {
                                place_state = placed;
                            }
                        }
                        if table.block_name(place_state) == Some("minecraft:chiseled_bookshelf") {
                            // 26.4 ChiseledBookShelfBlock.getStateForPlacement：FACING 为玩家水平朝向的反方向，六个槽位为空。
                            if let Some(placed) = bookshelf::placement_state(&table, yaw) {
                                place_state = placed;
                            }
                        }
                        if signs::is_sign_item(&st.item) {
                            // 26.4 StandingAndWallBlockItem：点击顶面放站立告示牌（需下方支撑），
                            // 点击侧面放墙告示牌（需点击方块为支撑）；底面（吊挂方向）暂不支持。
                            place_state = if off.1 == -1 {
                                let below = world.block_state(tx, ty - 1, tz);
                                if solid_states.get(below as usize).copied().unwrap_or(false) {
                                    signs::standing_state_for(&table, &st.item, signs::rotation_from_yaw(yaw), false).unwrap_or(0)
                                } else {
                                    0
                                }
                            } else if let Some(facing) = signs::facing_from_off(off) {
                                let clicked = world.block_state(hx, hy, hz);
                                if solid_states.get(clicked as usize).copied().unwrap_or(false) {
                                    signs::wall_block_for(&st.item)
                                        .and_then(|wall| signs::wall_state_for(&table, &wall, facing, false))
                                        .unwrap_or(0)
                                } else {
                                    0
                                }
                            } else {
                                0
                            };
                        }
                        if place_state != 0 && world.set_block_state(tx, ty, tz, place_state) {
                            if table.block_name(place_state) == Some("minecraft:hopper") {
                                local_hoppers.insert([tx, ty, tz]);
                            }
                            if table.block_name(place_state).map(plates::is_plate).unwrap_or(false) {
                                local_plates.insert([tx, ty, tz]);
                            }
                            if table.block_name(place_state) == Some("minecraft:note_block") {
                                let instrument = note::instrument_at(&world, &table, [tx, ty, tz]);
                                local_notes.insert([tx, ty, tz], note::NoteBlock::new(instrument));
                                world.note_powered.remove(&[tx, ty, tz]);
                            }
                            if table.block_name(place_state) == Some("minecraft:daylight_detector") {
                                world.daylight_power.remove(&[tx, ty, tz]);
                                local_daylights.insert([tx, ty, tz]);
                            }
                            if table.block_name(place_state).map(tripwire::is_tripwire_name).unwrap_or(false) {
                                tripwire::on_placed(&mut world, &table, [tx, ty, tz]);
                            }
                            if table.block_name(place_state) == Some("minecraft:chiseled_bookshelf") {
                                local_shelves.remove(&[tx, ty, tz]);
                            }
                            if table.block_name(place_state).map(signs::is_sign).unwrap_or(false) {
                                // setPlacedBy：放置后立即打开正面编辑界面。
                                local_signs.remove(&[tx, ty, tz]);
                                local_sign_editor = Some(([tx, ty, tz], true));
                            }
                            xycl_game::light::relight_region(&mut world, tx >> 4, tz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                            if !local_creative {
                                inventory.consume_held(local_held);
                            }
                            record_edit(&mut edits, tx, ty, tz, place_state);
                            if let Some((_, upper)) = doors::door_placement(&table, place_state) {
                                if world.block_state(tx, ty + 1, tz) == 0 && world.set_block_state(tx, ty + 1, tz, upper) {
                                    record_edit(&mut edits, tx, ty + 1, tz, upper);
                                }
                            }
                            settle_placed_falling_block(&mut world, &table, tx, ty, tz, &mut edits);
                            let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(tx, ty, tz)]);
                            local_particles.spawn_burst([tx as f64 + 0.5, ty as f64 + 0.5, tz as f64 + 0.5], [0.72, 0.72, 0.72], 6, 1.0, Some("particle/poof"));
                            uses += 1;
                            if let Some(block) = table.block_name(place_state) {
                                let event = format!("minecraft:block.{}.place", block_sound_kind(block));
                                let listener = [player.eye_position()[0], player.eye_position()[1], player.eye_position()[2]];
                                play_local_sound(&mut sound_registry, &event, [tx as f64 + 0.5, ty as f64 + 0.5, tz as f64 + 0.5], listener, 1.0, 0.8 + 0.4 * ((uses % 5) as f32 / 4.0));
                            }
                        }
                    }
                    }
                }
                if inventory.anvil_open() && !is_anvil && !is_bed {
                    inventory.return_anvil(&recipes, &item_state);
                }
                if inventory.enchanting_open() && !is_enchanting && !is_bed {
                    inventory.return_enchanting(&recipes, &item_state);
                }
                if inventory.grindstone_open() && !is_grindstone && !is_bed {
                    inventory.return_grindstone(&recipes, &item_state);
                }
                if inventory.brewing_open() && !is_brewing && !is_bed {
                    inventory.return_brewing(&recipes, &item_state);
                }
                if inventory.beacon_open() && !is_beacon && !is_bed {
                    inventory.return_beacon(&recipes, &item_state);
                }
                if inventory.loom_open() && !is_loom && !is_bed {
                    inventory.return_loom(&recipes, &item_state);
                }
                if inventory.cartography_open() && !is_cartography && !is_bed {
                    inventory.return_cartography(&recipes, &item_state);
                }
                if inventory.lectern_open() && !is_lectern && !is_bed {
                    if let Some((pos, entry)) = inventory.take_lectern() {
                        if entry.has_book() {
                            local_lecterns.insert(pos, entry);
                        } else {
                            local_lecterns.remove(&pos);
                            world.lectern_powered.remove(&pos);
                        }
                    }
                    let seeds = local_sync_lectern_signals(&mut world, &local_lecterns);
                    if !seeds.is_empty() {
                        let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                    }
                }
                if is_chest && !inventory.chest_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    let pos = [hx, hy, hz];
                    let contents = local_chests.remove(&pos).unwrap_or_else(|| vec![None; 27]);
                    inventory.open_chest(contents, &recipes, &item_state);
                    if inventory.chest_open() { open_chest_pos = Some(pos); }
                }
                if is_dispenser && !inventory.chest_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    let pos = [hx, hy, hz];
                    let mut contents = local_chests.remove(&pos).unwrap_or_else(|| vec![None; 9]);
                    contents.truncate(9);
                    while contents.len() < 9 { contents.push(None); }
                    let title = if hit_name == Some("minecraft:dropper") { "container.dropper" } else { "container.dispenser" };
                    inventory.open_dispenser(contents, &recipes, &item_state, title);
                    if inventory.chest_open() { open_chest_pos = Some(pos); }
                }
                if is_hopper && !inventory.chest_open() && !inventory.beacon_open() && !inventory.loom_open() {
                    let pos = [hx, hy, hz];
                    let contents = local_chests.remove(&pos).unwrap_or_else(|| vec![None; 5]);
                    inventory.open_hopper(contents, &recipes, &item_state);
                    if inventory.chest_open() { open_chest_pos = Some(pos); }
                }
                if is_shulker && !inventory.chest_open() && !inventory.beacon_open() && !inventory.loom_open()
                    && !local_shulker_blocked(&table, world.block_state(hx, hy + 1, hz))
                {
                    let pos = [hx, hy, hz];
                    let mut contents = local_chests.remove(&pos).unwrap_or_else(|| vec![None; 27]);
                    contents.truncate(27);
                    while contents.len() < 27 { contents.push(None); }
                    inventory.open_shulker(contents, &recipes, &item_state);
                    if inventory.chest_open() { open_chest_pos = Some(pos); }
                }
                if is_lectern && !inventory.lectern_open() && !inventory.chest_open() && !inventory.beacon_open() && !inventory.loom_open() {
                    let pos = [hx, hy, hz];
                    if let Some(entry) = local_lecterns.get(&pos).cloned() {
                        if entry.has_book() {
                            inventory.open_lectern(pos, entry, &recipes, &item_state);
                        }
                    }
                }
                if is_ender_chest && !inventory.chest_open() && !inventory.beacon_open() && !inventory.loom_open() {
                    let contents = local_ender_chest.clone();
                    inventory.open_ender_chest(contents, &recipes, &item_state);
                    if inventory.chest_open() { local_ender_chest = vec![None; 27]; }
                }
                if is_crafting_table && !inventory.table_open() && !inventory.chest_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_table(&recipes, &item_state);
                }
                if let Some(kind) = cooking_station {
                    if !inventory.furnace_open() && !inventory.chest_open() && !inventory.brewing_open() && !inventory.beacon_open() && !inventory.loom_open() {
                        inventory.open_furnace(kind, &recipes, &item_state);
                    }
                }
                if is_stonecutter && !inventory.stonecutter_open() && !inventory.chest_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_stonecutter(&recipes, &item_state);
                }
                if is_smithing && !inventory.smithing_open() && !inventory.chest_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_smithing(&recipes, &item_state);
                }
                if is_crafter && !inventory.crafter_open() && !inventory.chest_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_crafter(&recipes, &item_state);
                }
                if is_anvil && !inventory.anvil_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_anvil(&recipes, &item_state);
                }
                if is_enchanting && !inventory.enchanting_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.grindstone_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    let power = local_bookshelf_power(&world, &table, [hx, hy, hz]);
                    inventory.open_enchanting(power, &recipes, &item_state);
                }
                if is_grindstone && !inventory.grindstone_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.brewing_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_grindstone(&recipes, &item_state);
                }
                if is_brewing && !inventory.brewing_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.grindstone_open()  && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_brewing(&recipes, &item_state);
                }
                if is_beacon && !inventory.beacon_open() && !inventory.loom_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.grindstone_open() && !inventory.brewing_open() {
                    let levels = local_beacon_active_levels(&world, &table, &solid_states, [hx, hy, hz]);
                    inventory.open_beacon(levels, [hx, hy, hz], &recipes, &item_state);
                }
                if is_loom && !inventory.loom_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.grindstone_open() && !inventory.brewing_open() && !inventory.beacon_open() {
                    inventory.open_loom(&recipes, &item_state);
                }
                if is_cartography && !inventory.cartography_open() && !inventory.chest_open() && !inventory.table_open() && !inventory.furnace_open() && !inventory.stonecutter_open() && !inventory.smithing_open() && !inventory.crafter_open() && !inventory.anvil_open() && !inventory.enchanting_open() && !inventory.grindstone_open() && !inventory.brewing_open() && !inventory.beacon_open() && !inventory.loom_open() {
                    inventory.open_cartography(&recipes, &item_state);
                }
                if is_bed && !player_dead {
                    let message = if local_sleep(&mut day_time) { "已睡到天亮" } else { "只能在夜晚睡觉" };
                    local_chat.push(message.to_string());
                    while local_chat.len() > 50 { local_chat.remove(0); }
                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                }
            } else if let Some(st) = inventory.held(local_held).cloned() {
                // 对着空气按“放”键：投掷物投出，药水直接饮用，食物在饥饿值未满时吃一个。
                if st.item == "minecraft:map" && st.count > 0 {
                    if local_use_empty_map(&mut inventory, local_held, &mut local_maps, &item_state, player.position[0], player.position[2]) {
                        uses += 1;
                    }
                }
                let throw_kind = match st.item.as_str() {
                    "minecraft:snowball" => Some(0u8),
                    "minecraft:egg" => Some(1),
                    "minecraft:ender_pearl" => Some(2),
                    "minecraft:splash_potion" => Some(3),
                    "minecraft:lingering_potion" => Some(4),
                    _ => None,
                };
                if let (Some(kind), true) = (throw_kind, st.count > 0) {
                    if kind >= 3 {
                        let potion_id = st.components.potion.clone().unwrap_or_else(|| "minecraft:water".to_string());
                        local_projectiles.push(local_potion_projectile_spawn(kind, &potion_id, eye, yaw, pitch));
                    } else {
                        local_projectiles.push(local_projectile_spawn(kind, eye, dir));
                    }
                    if !local_creative {
                        inventory.consume_held(local_held);
                    }
                    if kind < 3 {
                        let sound = match kind {
                            0 => "minecraft:entity.snowball.throw",
                            1 => "minecraft:entity.egg.throw",
                            _ => "minecraft:entity.ender_pearl.throw",
                        };
                        let throw_eye = player.eye_position();
                        play_local_sound(&mut sound_registry, sound, throw_eye, throw_eye, 0.5, 1.0);
                    }
                    uses += 1;
                } else if st.count > 0 && st.item == "minecraft:potion" {
                    let potion_id = st.components.potion.clone().unwrap_or_else(|| "minecraft:water".to_string());
                    inventory.consume_held(local_held);
                    if !local_creative {
                        inventory.add("minecraft:glass_bottle", item_state("minecraft:glass_bottle"), 1);
                    }
                    for (id, duration, amp) in potion::potion_effects(&potion_id) {
                        if id == "instant_health" {
                            local_health = (local_health + 4.0 * (amp as f32 + 1.0)).min(20.0);
                        } else if id == "instant_damage" {
                            let remaining = local_absorb_damage(&mut local_absorption, 6.0 * (amp as f32 + 1.0));
                            local_health = (local_health - remaining).max(0.0);
                        } else {
                            potion::apply(&mut local_effects, id, amp, duration);
                        }
                    }
                    local_chat.push(format!("喝下了{}", potion::potion_title(&potion_id)));
                    while local_chat.len() > 50 { local_chat.remove(0); }
                    status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                    if local_health <= 0.0 && !player_dead && !local_try_totem(&mut inventory, local_held, &mut local_health, &mut local_effects, &mut local_absorption, &mut local_absorption_max, &mut local_particles, &mut sound_registry, player.position) {
                        player_dead = true;
                        respawn_at = Some(Instant::now() + Duration::from_millis(1500));
                        local_apply_death_drops(&mut inventory, &mut local_drops, player.position, &local_gamerules, &mut open_chest_pos, &mut local_chests, &mut local_ender_chest);
                    }
                } else if st.count > 0 && local_eat(&mut local_food, &st.item) {
                    local_food_ticks = 0.0;
                    inventory.consume_held(local_held);
                    let cleared = food::apply(&st.item, &mut local_effects, &mut local_food_rng);
                    if cleared {
                        local_absorption = 0.0;
                    }
                    if !local_creative {
                        if let Some(rest) = food::container(&st.item) {
                            let state = item_state(rest);
                            inventory.add(rest, state, 1);
                        }
                    }
                    if food::teleports(&st.item) {
                        let (mut tx, mut ty, mut tz) = (player.position[0], player.position[1], player.position[2]);
                        for _ in 0..16 {
                            tx = player.position[0] + (food::next_random(&mut local_food_rng) as f64 / (1u64 << 31) as f64 - 0.5) * 16.0;
                            ty = player.position[1] + (food::next_random(&mut local_food_rng) as f64 / (1u64 << 31) as f64 - 0.5) * 16.0;
                            tz = player.position[2] + (food::next_random(&mut local_food_rng) as f64 / (1u64 << 31) as f64 - 0.5) * 16.0;
                            ty = ty.clamp(-64.0, 319.0);
                            if solid_states.get(world.block_state(tx.floor() as i32, ty.floor() as i32, tz.floor() as i32) as usize).copied().unwrap_or(false) {
                                continue;
                            }
                            if solid_states.get(world.block_state(tx.floor() as i32, (ty.floor() as i32 + 1), tz.floor() as i32) as usize).copied().unwrap_or(false) {
                                continue;
                            }
                            player.position = [tx, ty, tz];
                            player.velocity = [0.0, 0.0, 0.0];
                            player.on_ground = true;
                            fall_peak = None;
                            let eye = player.eye_position();
                            play_local_sound(&mut sound_registry, "minecraft:item.chorus_fruit.teleport", eye, eye, 1.0, 1.0);
                            break;
                        }
                    }
                    let eye = player.eye_position();
                    play_local_sound(&mut sound_registry, "minecraft:entity.player.burp", eye, eye, 1.0, 1.0);
                }
            }
        }
        if mine {
            // Attack the nearest local mob in the crosshair before mining blocks.
            let attacked = if let Some(id) = local_entity_target(&local_mobs.entities, eye, dir, 4.0) {
                let kind = local_mobs.entities.get(&id).map(|e| e.kind).unwrap_or(0);
                let kind_name = xycl_game::builtin::entity_type_name(kind as u32).unwrap_or("minecraft:pig");
                let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                let damage = local_melee_damage(
                    local_held_enchantment(&inventory, local_held, "minecraft:sharpness"),
                    local_held_enchantment(&inventory, local_held, "minecraft:smite"),
                    local_held_enchantment(&inventory, local_held, "minecraft:bane_of_arthropods"),
                    short,
                );
                if !local_mobs.damage(id, damage) {
                    if let Some(entity) = local_mobs.entities.get(&id) {
                        let listener = [eye[0], eye[1], eye[2]];
                        play_local_sound(&mut sound_registry, "minecraft:entity.player.attack.strong", [entity.pos[0], entity.pos[1] + 0.8, entity.pos[2]], listener, 1.0, 1.0);
                        local_particles.spawn_burst([entity.pos[0], entity.pos[1] + 0.9, entity.pos[2]], [1.0, 0.3, 0.3], 8, 1.2, Some("particle/damage"));
                    }
                    true
                } else if let Some(entity) = local_mobs.entities.remove(&id) {
                    local_mobs.health.remove(&id);
                    let (drop, event) = match short {
                        "cow" => (Some("minecraft:beef"), "minecraft:entity.cow.death"),
                        "sheep" => (Some("minecraft:white_wool"), "minecraft:entity.sheep.death"),
                        "chicken" => (Some("minecraft:chicken"), "minecraft:entity.chicken.death"),
                        "pig" => (Some("minecraft:porkchop"), "minecraft:entity.pig.death"),
                        "rabbit" => (Some("minecraft:rabbit"), "minecraft:entity.rabbit.death"),
                        "horse" => (Some("minecraft:leather"), "minecraft:entity.horse.death"),
                        "donkey" => (Some("minecraft:leather"), "minecraft:entity.donkey.death"),
                        "mule" => (Some("minecraft:leather"), "minecraft:entity.mule.death"),
                        "llama" | "trader_llama" => (Some("minecraft:leather"), "minecraft:entity.llama.death"),
                        "camel" => (Some("minecraft:leather"), "minecraft:entity.camel.death"),
                        "parrot" => (Some("minecraft:feather"), "minecraft:entity.parrot.death"),
                        "panda" => (Some("minecraft:bamboo"), "minecraft:entity.panda.death"),
                        "polar_bear" => (Some("minecraft:cod"), "minecraft:entity.polar_bear.death"),
                        "cat" | "ocelot" => (None, "minecraft:entity.cat.death"),
                        "wolf" => (None, "minecraft:entity.wolf.death"),
                        "fox" => (None, "minecraft:entity.fox.death"),
                        "goat" => (None, "minecraft:entity.goat.death"),
                        "zombie" => (Some("minecraft:rotten_flesh"), "minecraft:entity.zombie.death"),
                        "husk" => (Some("minecraft:rotten_flesh"), "minecraft:entity.husk.death"),
                        "drowned" => (Some("minecraft:rotten_flesh"), "minecraft:entity.drowned.death"),
                        "skeleton" => (Some("minecraft:bone"), "minecraft:entity.skeleton.death"),
                        "spider" => (Some("minecraft:string"), "minecraft:entity.spider.death"),
                        "creeper" => (Some("minecraft:gunpowder"), "minecraft:entity.creeper.death"),
                        _ => (Some("minecraft:porkchop"), "minecraft:entity.pig.death"),
                    };
                    if let Some(drop) = drop.filter(|_| local_gamerules.mob_drops) {
                        if let Some(state) = table.find_state(drop, &[]) {
                            let looting = local_held_enchantment(&inventory, local_held, "minecraft:looting");
                            let count = 1 + if looting > 0 {
                                local_loot_roll = local_loot_roll.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                                local_looting_bonus(looting, local_loot_roll >> 33)
                            } else {
                                0
                            };
                            local_drops.spawn(drop, state, count, [entity.pos[0], entity.pos[1] + 0.5, entity.pos[2]], [0.0, 1.8, 0.0]);
                        }
                    }
                    if !local_creative {
                        let gained = match short {
                            "chicken" | "rabbit" | "parrot" => 1,
                            "zombie" | "husk" | "drowned" | "skeleton" | "spider" | "creeper" => 5,
                            _ => 3,
                        };
                        local_xp = local_xp.saturating_add(gained).min(1_000_000_000);
                    }
                    let listener = [eye[0], eye[1], eye[2]];
                    play_local_sound(&mut sound_registry, event, [entity.pos[0], entity.pos[1] + 0.8, entity.pos[2]], listener, 1.0, 1.0);
                    local_particles.spawn_burst([entity.pos[0], entity.pos[1] + 0.9, entity.pos[2]], [0.86, 0.8, 0.72], 16, 1.6, Some("particle/poof"));
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if attacked {
                mining_timer = 0.0;
                mining_target = None;
                if !local_creative {
                    if let Some(broken_tool) = local_damage_held_tool(&mut inventory, local_held) {
                        local_chat.push(format!("{} 已损坏", broken_tool.strip_prefix("minecraft:").unwrap_or(&broken_tool)));
                        while local_chat.len() > 50 { local_chat.remove(0); }
                        status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                    }
                }
            } else {
            mining_timer += dt;
            if let Some((hx, hy, hz, _)) = raycast(&world, eye, dir, 5.0) {
                let broken = world.block_state(hx, hy, hz);
                if mining_target != Some((hx, hy, hz)) {
                    mining_target = Some((hx, hy, hz));
                    mining_timer = 0.0;
                }
                let held_tool = inventory.held(local_held).map(|s| s.item.clone());
                let efficiency = local_held_enchantment(&inventory, local_held, "minecraft:efficiency");
                let seconds = if broken != 0 {
                    local_mining_seconds_mode(table.block_name(broken).unwrap_or(""), held_tool.as_deref(), local_creative, efficiency)
                } else {
                    f32::INFINITY
                };
                if broken != 0 && mining_timer >= seconds as f64 {
                    if held_tool.as_deref() == Some("minecraft:shears") && table.block_name(broken) == Some("minecraft:tripwire") {
                        world.tripwire_disarmed.insert([hx, hy, hz]);
                    }
                    if world.set_block_state(hx, hy, hz, 0) {
                        mining_timer = 0.0;
                        if table.block_name(broken) == Some("minecraft:daylight_detector") {
                            world.daylight_power.remove(&[hx, hy, hz]);
                            local_daylights.remove(&[hx, hy, hz]);
                        }
                        if table.block_name(broken).map(signs::is_sign).unwrap_or(false) {
                            local_signs.remove(&[hx, hy, hz]);
                            if local_sign_editor.map(|(pos, _)| pos) == Some([hx, hy, hz]) {
                                local_sign_editor = None;
                            }
                        }
                        xycl_game::light::relight_region(&mut world, hx >> 4, hz >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                        record_edit(&mut edits, hx, hy, hz, 0);
                        if let Some(broken_name) = table.block_name(broken) {
                            for (p, stem_state) in crops::attached_stems_pointing_at(&world, &table, [hx, hy, hz], broken_name) {
                                if world.set_block_state(p[0], p[1], p[2], stem_state) {
                                    xycl_game::light::relight_region(&mut world, p[0] >> 4, p[2] >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                    record_edit(&mut edits, p[0], p[1], p[2], stem_state);
                                }
                            }
                        }
                        if let Some(other) = crops::double_plant_other(&world, &table, [hx, hy, hz], broken) {
                            if world.set_block_state(other[0], other[1], other[2], 0) {
                                xycl_game::light::relight_region(&mut world, other[0] >> 4, other[2] >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                                record_edit(&mut edits, other[0], other[1], other[2], 0);
                            }
                        }
                        settle_falling_blocks(&mut world, &table, hx, hy, hz, &mut edits, 64);
                        local_button_timers.retain(|(p, _)| *p != (hx, hy, hz));
                        let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[(hx, hy, hz)]);
                        local_particles.spawn_burst([hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.62, 0.62, 0.62], 14, 1.8, Some("particle/poof"));
                        destroyed += 1;
                        if !local_creative {
                            if let Some(broken_tool) = local_damage_held_tool(&mut inventory, local_held) {
                                local_chat.push(format!("{} 已损坏", broken_tool.strip_prefix("minecraft:").unwrap_or(&broken_tool)));
                                while local_chat.len() > 50 { local_chat.remove(0); }
                                status_with(|s| { s.chat = local_chat.iter().rev().take(6).rev().cloned().collect(); });
                            }
                        }
                        if let Some(name) = table.block_name(broken) {
                            local_hoppers.remove(&[hx, hy, hz]);
                            local_hopper_cooldowns.remove(&[hx, hy, hz]);
                            if name == "minecraft:composter"
                                && local_gamerules.block_drops
                                && composter::level(&table, broken) == Some(composter::READY_LEVEL)
                            {
                                if let Some(state) = table.find_state("minecraft:bone_meal", &[]) {
                                    local_drops.spawn("minecraft:bone_meal", state, 1, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                }
                            }
                            if matches!(name, "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:barrel" | "minecraft:dispenser" | "minecraft:dropper" | "minecraft:hopper") || name.ends_with("shulker_box") {
                                if open_chest_pos != Some([hx, hy, hz]) {
                                    if let Some(contents) = local_chests.remove(&[hx, hy, hz]) {
                                        for stack in contents.into_iter().flatten() {
                                            if stack.count > 0 {
                                                local_drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage, stack.components.clone(), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                            }
                                        }
                                    }
                                }
                            }
                            if campfire::is_campfire(name) {
                                if let Some(entry) = local_campfires.remove(&[hx, hy, hz]) {
                                    for stack in entry.slots.into_iter().flatten() {
                                        if stack.count > 0 {
                                            local_drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage, stack.components.clone(), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                        }
                                    }
                                }
                            }
                            if name == "minecraft:jukebox" {
                                if let Some(entry) = local_jukeboxes.remove(&[hx, hy, hz]) {
                                    if let Some(stack) = entry.stack {
                                        local_drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage, stack.components.clone(), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                    }
                                }
                            }
                            if name == "minecraft:lectern" {
                                if let Some(entry) = local_lecterns.remove(&[hx, hy, hz]) {
                                    if let Some(book) = entry.book {
                                        local_drops.spawn_with_components(&book.item, book.state, book.count.max(1), book.damage, book.components.clone(), [hx as f64 + 0.5, hy as f64 + 1.0, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                    }
                                    world.lectern_powered.remove(&[hx, hy, hz]);
                                    let seeds = local_sync_lectern_signals(&mut world, &local_lecterns);
                                    if !seeds.is_empty() {
                                        let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                                    }
                                }
                            }
                            if name == "minecraft:chiseled_bookshelf" {
                                // 26.4 BlockEntity.preRemoveSideEffects：ListBackedContainer 的书本全部掉落。
                                if let Some(entry) = local_shelves.remove(&[hx, hy, hz]) {
                                    for stack in entry.slots.into_iter().flatten() {
                                        if stack.count > 0 {
                                            local_drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage, stack.components.clone(), [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], [0.0, 1.2, 0.0]);
                                        }
                                    }
                                }
                            }
                            if name == "minecraft:note_block" {
                                local_notes.remove(&[hx, hy, hz]);
                                world.note_powered.remove(&[hx, hy, hz]);
                            }
                            if !local_creative && crops::is_crop(name) {
                                if local_gamerules.block_drops {
                                    let fortune = local_held_enchantment(&inventory, local_held, "minecraft:fortune");
                                    let crop_age = crops::age(&table, broken);
                                    for (item, count) in crops::drops(name, crop_age, fortune, &mut local_nature_rng) {
                                        if count > 0 {
                                            local_drops.spawn(item, table.find_state(item, &[]).unwrap_or(0), count, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                        }
                                    }
                                }
                            } else if !local_creative && (crops::is_stem(name) || crops::is_attached_stem(name)) {
                                if let Some(seed) = crops::stem_seed(name) {
                                    if local_gamerules.block_drops {
                                        local_drops.spawn(seed, table.find_state(seed, &[]).unwrap_or(0), 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                    }
                                }
                            } else if !local_creative && name == "minecraft:melon" {
                                if local_gamerules.block_drops {
                                    let silk = local_held_enchantment(&inventory, local_held, "minecraft:silk_touch") > 0;
                                    if silk {
                                        local_drops.spawn("minecraft:melon", broken, 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                    } else {
                                        let fortune = local_held_enchantment(&inventory, local_held, "minecraft:fortune");
                                        for (item, count) in crops::melon_drops(fortune, &mut local_nature_rng) {
                                            local_drops.spawn(item, table.find_state(item, &[]).unwrap_or(0), count, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                        }
                                    }
                                }
                            } else if !local_creative && name == "minecraft:ender_chest" {
                                if local_gamerules.block_drops && local_block_can_harvest(name, held_tool.as_deref()) {
                                    local_xp = local_xp.saturating_add(local_block_xp(name)).min(1_000_000_000);
                                    let silk = local_held_enchantment(&inventory, local_held, "minecraft:silk_touch") > 0;
                                    let (item, count) = local_ender_chest_drops(silk);
                                    let state = if item == "minecraft:ender_chest" { broken } else { table.find_state(item, &[]).unwrap_or(0) };
                                    local_drops.spawn(item, state, count, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                }
                            } else if name == "minecraft:chiseled_bookshelf" {
                                // 26.4 loot_table blocks/chiseled_bookshelf：仅精准采集（tool/can_silk_touch）掉落本体。
                                if !local_creative && local_gamerules.block_drops && local_held_enchantment(&inventory, local_held, "minecraft:silk_touch") > 0 {
                                    local_drops.spawn("minecraft:chiseled_bookshelf", broken, 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                }
                            } else if !local_creative && signs::is_sign(name) && local_gamerules.block_drops && local_block_can_harvest(name, held_tool.as_deref()) {
                                // 26.4 loot_table blocks/*_sign 与 *_wall_sign：墙牌掉落对应站立告示牌物品。
                                if let Some(item) = signs::drop_item(name) {
                                    let drop_state = table.find_state(&item, &[]).unwrap_or(0);
                                    local_drops.spawn(&item, drop_state, 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                }
                            } else if !local_creative && pot::is_potted(name) && local_gamerules.block_drops && local_block_can_harvest(name, held_tool.as_deref()) {
                                // 26.4 loot_table blocks/potted_*：掉落空花盆与对应的植物物品。
                                let pot_item = "minecraft:flower_pot";
                                let pot_state = table.find_state(pot_item, &[]).unwrap_or(0);
                                local_drops.spawn(pot_item, pot_state, 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                if let Some(content) = pot::content_item(name) {
                                    let content_state = table.find_state(&content, &[]).unwrap_or(0);
                                    local_drops.spawn(&content, content_state, 1, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                }
                            } else if !local_creative && local_block_can_harvest(name, held_tool.as_deref()) {
                                local_xp = local_xp.saturating_add(local_block_xp(name)).min(1_000_000_000);
                                let silk = local_held_enchantment(&inventory, local_held, "minecraft:silk_touch") > 0;
                                let fortune = local_held_enchantment(&inventory, local_held, "minecraft:fortune");
                                let base_drop = local_block_drop(name).unwrap_or(name);
                                let (drop_name, drop_count) = if silk && xycl_game::builtin::item_id(name).is_some() {
                                    (name, 1)
                                } else {
                                    (base_drop, 1 + local_fortune_extra(name, fortune, hx, hy, hz))
                                };
                                let item = if xycl_game::builtin::item_id(drop_name).is_some() {
                                    Some(drop_name)
                                } else if xycl_game::builtin::item_id(name).is_some() {
                                    Some(name)
                                } else {
                                    None
                                };
                                if let Some(item) = item.filter(|_| local_gamerules.block_drops) {
                                    let drop_state = if item == name { broken } else { table.find_state(item, &[]).unwrap_or(0) };
                                    local_drops.spawn(item, drop_state, drop_count, [hx as f64 + 0.5, hy as f64 + 0.3, hz as f64 + 0.5], [0.0, 1.6, 0.0]);
                                }
                            }
                            let event = format!("minecraft:block.{}.break", block_sound_kind(name));
                            let listener = [player.eye_position()[0], player.eye_position()[1], player.eye_position()[2]];
                            play_local_sound(&mut sound_registry, &event, [hx as f64 + 0.5, hy as f64 + 0.5, hz as f64 + 0.5], listener, 1.0, 0.8 + 0.4 * ((destroyed % 5) as f32 / 4.0));
                        }
                    }
                } else if broken == 0 {
                    mining_timer = 0.0;
                }
            } else {
                mining_timer = 0.0;
                mining_target = None;
            }
            }
        } else {
            mining_timer = 0.0;
            mining_target = None;
        }
        let mut expired_buttons: Vec<(i32, i32, i32)> = Vec::new();
        local_button_timers.retain_mut(|(pos, remaining)| {
            *remaining -= dt * 20.0;
            if *remaining <= 0.0 {
                expired_buttons.push(*pos);
                false
            } else {
                true
            }
        });
        for pos in expired_buttons {
            let p = [pos.0, pos.1, pos.2];
            if let Some(wooden) = redstone::release_button(&mut world, &table, p) {
                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &[pos]);
                let event = if wooden { "minecraft:block.wooden_button.click_off" } else { "minecraft:block.stone_button.click_off" };
                play_local_sound(&mut sound_registry, event, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5], player.eye_position(), 0.3, 0.5);
            }
        }
        local_redstone_tick_accum += dt * 20.0;
        while local_redstone_tick_accum >= 1.0 {
            local_redstone_tick_accum -= 1.0;
            world.game_time = world.game_time.saturating_add(1);
            // 单机亡灵白昼燃烧：26.4 `burn_in_daylight` 标签 + `Mob.isSunBurnTick`。
            // 白天窗口内按眼睛位置亮度随机点燃 8 秒；水中、淋雨、细雪或看不见天空时不点燃。
            // 火焰每 20 刻造成 1 点伤害（岩浆中不受伤），剩余火焰刻每刻减 1，不存档。
            {
                let burn_ids: Vec<i32> = local_mobs.entities.iter().filter(|(_, e)| xycl_game::mobs::burns_in_daylight(e.kind)).map(|(id, _)| *id).collect();
                let burning_ids: Vec<i32> = local_mob_burning.keys().copied().collect();
                for id in burning_ids {
                    if !local_mobs.entities.contains_key(&id) { local_mob_burning.remove(&id); continue; }
                    let Some(pos) = local_mobs.entities.get(&id).map(|e| e.pos) else { continue; };
                    let feet = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
                    let in_lava = table.block_name(world.block_state(feet[0], feet[1], feet[2])) == Some("minecraft:lava");
                    let (damage, expired) = match local_mob_burning.get_mut(&id) {
                        Some(remaining) => { let d = local_mob_fire_tick(remaining, in_lava); (d, *remaining <= 0) }
                        None => (false, false),
                    };
                    if expired { local_mob_burning.remove(&id); }
                    if damage && local_mobs.damage(id, 1.0) {
                        local_mob_burning.remove(&id);
                        if let Some(entity) = local_mobs.entities.remove(&id) {
                            local_mobs.health.remove(&id);
                            let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("minecraft:pig");
                            let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
                            if !local_creative {
                                local_xp = local_xp.saturating_add(local_mob_xp(short)).min(1_000_000_000);
                            }
                        }
                    }
                }
                for id in burn_ids {
                    let Some(pos) = local_mobs.entities.get(&id).map(|e| e.pos) else { continue; };
                    let roll = local_next_roll(&mut local_burn_rng);
                    if !local_mob_is_sun_burning(&world, &table, pos, day_time, &local_weather, roll) { continue; }
                    let remaining = local_mob_burning.entry(id).or_insert(0);
                    local_ignite_mob_fire(remaining, 160);
                }
                local_mob_burning.retain(|id, _| local_mobs.entities.contains_key(id));
            }
            while local_jukebox_scan < edits.len() {
                let edit = edits[local_jukebox_scan];
                local_jukebox_scan += 1;
                if table.block_name(edit[3] as u32) == Some("minecraft:jukebox") {
                    local_jukeboxes.entry([edit[0] as i32, edit[1] as i32, edit[2] as i32]).or_insert_with(jukebox::Jukebox::new);
                }
            }
            while local_note_scan < edits.len() {
                let edit = edits[local_note_scan];
                local_note_scan += 1;
                if table.block_name(edit[3] as u32) == Some("minecraft:note_block") {
                    let pos = [edit[0] as i32, edit[1] as i32, edit[2] as i32];
                    if world.block_state(pos[0], pos[1], pos[2]) == edit[3] as u32 {
                        let instrument = note::instrument_at(&world, &table, pos);
                        local_notes.entry(pos).or_insert_with(|| note::NoteBlock::new(instrument)).refresh_instrument(instrument);
                    } else {
                        local_notes.remove(&pos);
                        world.note_powered.remove(&pos);
                    }
                }
            }
            let mut note_stale: Vec<[i32; 3]> = Vec::new();
            for (&pos, entry) in local_notes.iter_mut() {
                if world.get(pos[0] >> 4, pos[2] >> 4).is_none() {
                    continue;
                }
                if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:note_block") {
                    note_stale.push(pos);
                    continue;
                }
                let instrument = note::instrument_at(&world, &table, pos);
                entry.refresh_instrument(instrument);
                entry.powered = world.note_powered.contains(&pos);
            }
            for pos in note_stale {
                local_notes.remove(&pos);
                world.note_powered.remove(&pos);
            }
            while local_daylight_scan < edits.len() {
                let edit = edits[local_daylight_scan];
                local_daylight_scan += 1;
                if table.block_name(edit[3] as u32) == Some("minecraft:daylight_detector") {
                    local_daylights.insert([edit[0] as i32, edit[1] as i32, edit[2] as i32]);
                }
            }
            let mut container_seeds = local_sync_container_signals(&mut world, &table, &local_chests, &local_shelves);
            container_seeds.extend(local_sync_jukebox_signals(&mut world, &local_jukeboxes));
            let sign_positions: Vec<[i32; 3]> = local_signs.keys().copied().collect();
            for pos in sign_positions {
                let state = world.block_state(pos[0], pos[1], pos[2]);
                let name = table.block_name(state).unwrap_or("");
                if !signs::is_sign(name) {
                    local_signs.remove(&pos);
                    if local_sign_editor.map(|(p, _)| p) == Some(pos) {
                        local_sign_editor = None;
                    }
                    continue;
                }
                let support = if signs::is_wall_sign(name) {
                    let (dx, dz) = match signs::prop(&table, state, "facing").unwrap_or("") {
                        "north" => (0, -1),
                        "south" => (0, 1),
                        "west" => (-1, 0),
                        "east" => (1, 0),
                        _ => (0, 0),
                    };
                    let behind = world.block_state(pos[0] - dx, pos[1], pos[2] - dz);
                    solid_states.get(behind as usize).copied().unwrap_or(false)
                } else {
                    let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
                    solid_states.get(below as usize).copied().unwrap_or(false)
                };
                if !support && world.set_block_state(pos[0], pos[1], pos[2], 0) {
                    // 26.4 updateShape：失去支撑时告示牌直接破坏（不掉落物品）。
                    xycl_game::light::relight_region(&mut world, pos[0] >> 4, pos[2] >> 4, 1, &|state| local_light_props(state, &table, &solid_states));
                    record_edit(&mut edits, pos[0], pos[1], pos[2], 0);
                    container_seeds.push((pos[0], pos[1], pos[2]));
                    local_signs.remove(&pos);
                    if local_sign_editor.map(|(p, _)| p) == Some(pos) {
                        local_sign_editor = None;
                    }
                }
            }
            while local_plate_scan < edits.len() {
                let edit = edits[local_plate_scan];
                local_plate_scan += 1;
                if table.block_name(edit[3] as u32).map(plates::is_plate).unwrap_or(false) {
                    local_plates.insert([edit[0] as i32, edit[1] as i32, edit[2] as i32]);
                }
            }
            let plate_entities = local_plate_entities(&player, !player_dead && local_health > 0.0, &local_mobs, &local_drops);
            let plate_time = world.game_time;
            for (pos, transition) in local_plate_tick(&mut world, &table, &solid_states, &mut local_plates, &mut local_plate_next, &plate_entities, plate_time, &mut local_drops, local_gamerules.block_drops, &mut edits) {
                container_seeds.push((pos[0], pos[1], pos[2]));
                if let Some(pressed) = transition {
                    if let Some(name) = table.block_name(world.block_state(pos[0], pos[1], pos[2])) {
                        let event = plates::click_sound(name, pressed);
                        play_local_sound(&mut sound_registry, event, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], player.eye_position(), 1.0, 1.0);
                    }
                }
            }
            if world.game_time % 20 == 0 {
                // 26.4 DaylightDetectorBlock ticker：每 20 刻重算有天空光的维度中的探测器。
                let daylight_positions: Vec<[i32; 3]> = local_daylights.iter().copied().collect();
                for pos in daylight_positions {
                    if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:daylight_detector") {
                        local_daylights.remove(&pos);
                        if world.daylight_power.remove(&pos).is_some() {
                            container_seeds.push((pos[0], pos[1], pos[2]));
                        }
                        continue;
                    }
                    if local_refresh_daylight(&mut world, &table, pos, day_time, &local_weather) {
                        container_seeds.push((pos[0], pos[1], pos[2]));
                    }
                }
            }
            let tripwire_now = world.game_time;
            let _ = tripwire::tick(&mut world, &table, &plate_entities, tripwire_now);
            let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &container_seeds);
            for (pos, kind) in std::mem::take(&mut world.tripwire_sounds) {
                let (event, volume, pitch) = match kind {
                    0 => ("minecraft:block.tripwire.click_on", 0.4, 0.6),
                    1 => ("minecraft:block.tripwire.click_off", 0.4, 0.5),
                    2 => ("minecraft:block.tripwire.attach", 0.4, 0.7),
                    _ => ("minecraft:block.tripwire.detach", 0.4, 1.2),
                };
                let listener = [eye[0], eye[1], eye[2]];
                play_local_sound(&mut sound_registry, event, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], listener, volume, pitch);
            }
            for pos in std::mem::take(&mut world.note_fired) {
                if world.get(pos[0] >> 4, pos[2] >> 4).is_none() {
                    continue;
                }
                if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:note_block") {
                    continue;
                }
                // 26.4 NoteBlock.neighborChanged：供电上升沿播放一次；只有 BASE_BLOCK 要求上方为空气（MOB_HEAD/CUSTOM 可被覆盖）。
                let instrument = note::instrument_at(&world, &table, pos);
                let entry = local_notes.entry(pos).or_insert_with(|| note::NoteBlock::new(instrument));
                entry.refresh_instrument(instrument);
                entry.powered = world.note_powered.contains(&pos);
                let instrument = entry.instrument.clone();
                let tune = entry.note;
                if note::can_play(&world, pos, &instrument) {
                    if let Some((event, pitch)) = note::play_sound(&instrument, tune) {
                        let listener = [eye[0], eye[1], eye[2]];
                        play_local_sound(&mut sound_registry, event, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], listener, note::VOLUME, pitch);
                    }
                }
            }
            let fired = std::mem::take(&mut world.dispenser_fired);
            for pos in fired {
                if !matches!(table.block_name(world.block_state(pos[0], pos[1], pos[2])), Some("minecraft:dispenser") | Some("minecraft:dropper")) {
                    continue;
                }
                let mut contents = local_chests.remove(&pos).unwrap_or_else(|| vec![None; 9]);
                contents.truncate(9);
                while contents.len() < 9 { contents.push(None); }
                let success = local_dispense(&mut world, &table, &solid_states, pos, &mut contents, &mut local_drops, &mut local_projectiles, &mut local_tnts, &mut edits, &mut local_dispense_rng);
                if contents.iter().any(|s| s.is_some()) {
                    local_chests.insert(pos, contents);
                }
                let event = if success { "minecraft:block.dispenser.dispense" } else { "minecraft:block.dispenser.fail" };
                play_local_sound(&mut sound_registry, event, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], player.eye_position(), 1.0, 1.0);
            }
            for pos in std::mem::take(&mut world.composter_ready) {
                play_local_sound(&mut sound_registry, "minecraft:block.composter.ready", [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], player.eye_position(), 1.0, 1.0);
            }
            // 漏斗每刻冷却递减，到期尝试推入/吸入，成功则重置 8 刻冷却。
            let hopper_positions: Vec<[i32; 3]> = local_hoppers.iter().copied().collect();
            for pos in hopper_positions {
                if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:hopper") {
                    local_hoppers.remove(&pos);
                    local_hopper_cooldowns.remove(&pos);
                    continue;
                }
                let cooldown = local_hopper_cooldowns.entry(pos).or_insert(0);
                if *cooldown > 0 {
                    *cooldown -= 1;
                    continue;
                }
                let moved = local_hopper_tick(&mut world, &table, &solid_states, pos, &mut local_chests, &mut local_drops, open_chest_pos, &mut local_nature_rng, &mut edits);
                if moved {
                    *cooldown = 8;
                }
            }
            // 每刻在玩家附近的 3x3 区块、上下 2 个区段内运行自然随机刻：树叶腐烂、草蔓延、耕地湿润。
            let px = player.position[0].floor() as i32;
            let py = player.position[1].floor() as i32;
            let pz = player.position[2].floor() as i32;
            let precipitation = if local_weather.kind > 0 && local_weather.rain > 0.0 {
                Some(cauldron::Precipitation::Rain)
            } else {
                None
            };
            let nature_out = nature::tick_near_with_weather(&mut world, &table, [px, py, pz], &mut local_nature_rng, precipitation);
            if !nature_out.changes.is_empty() {
                merge_local_edits(&mut edits, &nature_out.changes);
                let mut chunks: Vec<(i32, i32)> = Vec::new();
                for &(x, _, z, _) in &nature_out.changes {
                    let chunk = (x.div_euclid(16), z.div_euclid(16));
                    if !chunks.contains(&chunk) { chunks.push(chunk); }
                }
                for (cx, cz) in chunks {
                    xycl_game::light::relight_region(&mut world, cx, cz, 1, &|state| local_light_props(state, &table, &solid_states));
                }
                let seeds: Vec<(i32, i32, i32)> = nature_out.changes.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
                let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
            }
            for (x, y, z, item) in nature_out.drops {
                local_drops.spawn(&item, 0, 1, [x as f64 + 0.5, y as f64 + 0.2, z as f64 + 0.5], [0.0, 0.1, 0.0]);
            }
            // 火：处理到期刻（30~39 刻重排、增龄、邻格燃尽、蔓延、下雨熄灭、TNT 点燃）。
            let fired_fire = std::mem::take(&mut world.fire_fired);
            if !fired_fire.is_empty() {
                let raining = local_weather.kind > 0 && local_weather.rain > 0.0;
                let fire_out = fire::tick_fired(&mut world, &table, &solid_states, &fired_fire, &mut local_nature_rng, raining, 2);
                if !fire_out.changes.is_empty() {
                    merge_local_edits(&mut edits, &fire_out.changes);
                    let mut chunks: Vec<(i32, i32)> = Vec::new();
                    for &(x, _, z, _) in &fire_out.changes {
                        let chunk = (x.div_euclid(16), z.div_euclid(16));
                        if !chunks.contains(&chunk) { chunks.push(chunk); }
                    }
                    for (cx, cz) in chunks {
                        xycl_game::light::relight_region(&mut world, cx, cz, 1, &|state| local_light_props(state, &table, &solid_states));
                    }
                    let seeds: Vec<(i32, i32, i32)> = fire_out.changes.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
                    let _ = local_redstone_refresh(&mut world, &table, &solid_states, &mut edits, &seeds);
                }
                for pos in fire_out.tnt {
                    local_tnt_prime(&mut local_tnts, [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5], [0.0, 0.0, 0.0], LOCAL_TNT_FUSE);
                    play_local_sound(&mut sound_registry, "minecraft:entity.tnt.primed", [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], player.eye_position(), 1.0, 1.0);
                }
            }
            // 营火：点燃时每个有物品的槽位 +1 刻（到 total 刻后掉出烹饪结果并清空）；熄灭时每刻 -2 刻。
            let mut campfire_remove: Vec<[i32; 3]> = Vec::new();
            let mut campfire_done: Vec<([i32; 3], Vec<LocalStack>)> = Vec::new();
            for (&pos, entry) in local_campfires.iter_mut() {
                let state = world.block_state(pos[0], pos[1], pos[2]);
                if !table.block_name(state).map(campfire::is_campfire).unwrap_or(false) {
                    campfire_remove.push(pos);
                    continue;
                }
                let lit = campfire::is_lit(&table, state);
                let mut occupied = [false; campfire::SLOTS];
                for slot in 0..campfire::SLOTS {
                    occupied[slot] = entry.slots[slot].is_some();
                }
                let done = campfire::tick(&mut entry.progress, &entry.total, occupied, lit);
                if !done.is_empty() {
                    let mut out = Vec::new();
                    for slot in done {
                        if let Some(stack) = entry.slots[slot].take() {
                            out.push(stack);
                        }
                        entry.progress[slot] = 0;
                        entry.total[slot] = 0;
                    }
                    campfire_done.push((pos, out));
                }
            }
            for pos in campfire_remove {
                if let Some(entry) = local_campfires.remove(&pos) {
                    for stack in entry.slots.into_iter().flatten() {
                        local_drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage, stack.components.clone(), [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], [0.0, 0.1, 0.0]);
                    }
                }
            }
            for (pos, stacks) in campfire_done {
                for stack in stacks {
                    let (item, count) = match recipes.smelt_at(&stack.item, craft::CookingStation::Campfire) {
                        Some(r) => (r.result.clone(), r.count),
                        None => (stack.item.clone(), stack.count),
                    };
                    let state = table.find_state(&item, &[]).unwrap_or(0);
                    local_drops.spawn_with_components(&item, state, count, 0, LocalComponents::default(), [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], [0.0, 0.1, 0.0]);
                }
            }
            let jukebox_positions: Vec<[i32; 3]> = local_jukeboxes.keys().copied().collect();
            let mut jukebox_remove: Vec<[i32; 3]> = Vec::new();
            for pos in jukebox_positions {
                if world.get(pos[0] >> 4, pos[2] >> 4).is_none() {
                    continue;
                }
                if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:jukebox") {
                    jukebox_remove.push(pos);
                    continue;
                }
                let above = [pos[0], pos[1] + 1, pos[2]];
                let chest = match table.block_name(world.block_state(above[0], above[1], above[2])) {
                    Some(name) if jukebox::is_playlist_container(name) => local_chests.get_mut(&above),
                    _ => None,
                };
                let outcome = match local_jukeboxes.get_mut(&pos) {
                    Some(entry) => jukebox::tick(entry, chest),
                    None => jukebox::Tick::Idle,
                };
                if let jukebox::Tick::Played(song) = outcome {
                    let listener = [eye[0], eye[1], eye[2]];
                    play_local_sound(&mut sound_registry, &jukebox::sound_event(&song), [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], listener, 3.0, 1.0);
                }
            }
            for pos in jukebox_remove {
                local_jukeboxes.remove(&pos);
            }
        }
        if let Some(fluid_ids) = &fluid_ids {
            local_fluid_ticks += dt * 20.0;
            while local_fluid_ticks >= 5.0 {
                local_fluid_ticks -= 5.0;
                let bx = player.position[0].floor() as i32;
                let by = player.position[1].floor() as i32;
                let bz = player.position[2].floor() as i32;
                let min = [bx - 16, (by - 16).max(-64), bz - 16];
                let max = [bx + 16, (by + 16).min(319), bz + 16];
                let changes = fluid::tick(&mut world, &table, &solid_states, fluid_ids, min, max, 12);
                if !changes.is_empty() {
                    merge_local_edits(&mut edits, &changes);
                    let mut chunks: Vec<(i32, i32)> = Vec::new();
                    for &(x, _, z, _) in &changes {
                        let chunk = (x.div_euclid(16), z.div_euclid(16));
                        if !chunks.contains(&chunk) {
                            chunks.push(chunk);
                        }
                    }
                    for (cx, cz) in chunks {
                        xycl_game::light::relight_region(&mut world, cx, cz, 1, &|state| local_light_props(state, &table, &solid_states));
                    }
                }
            }
        }
        let local_held_map = inventory.held(local_held).and_then(|s| {
            if s.item == "minecraft:filled_map" { s.components.map_id } else { None }
        }).unwrap_or(-1);
        if local_held_map >= 0 {
            if let Some(index) = local_maps.iter().position(|m| m.id == local_held_map) {
                local_map_ticks += dt * 20.0;
                let mut map_steps = local_map_ticks.floor() as i32;
                local_map_ticks -= map_steps as f64;
                map_steps = map_steps.min(4);
                for _ in 0..map_steps {
                    let mut updated = local_maps[index].clone();
                    updated.update(&world, &table, player.position[0], player.position[2], yaw, false);
                    let changed = local_map_fingerprint(&updated) != local_map_fingerprint(&local_maps[index]);
                    local_maps[index] = updated;
                    if changed { local_map_revision = local_map_revision.wrapping_add(1); }
                }
            }
        }
        let local_map_key = if local_held_map >= 0 { Some((local_held_map, local_map_revision)) } else { None };
        if local_map_key != last_local_map_key {
            last_local_map_key = local_map_key;
            let json = match local_map_key.and_then(|(id, _)| local_maps.iter().find(|m| m.id == id)) {
                Some(m) => held_map_json(m.id, local_map_revision, &m.tracked()),
                None => "{\"available\":false}".to_string(),
            };
            if let Ok(mut cache) = MAP_CACHE.lock() { *cache = json; }
        }
        let use_charge = match local_charging {
            Some((1, started)) => local_bow_power(started.elapsed().as_secs_f32() * 20.0),
            Some((_, started)) => {
                let quick = local_held_enchantment(&inventory, local_held, "minecraft:quick_charge");
                (started.elapsed().as_secs_f64() / local_crossbow_charge_seconds(quick)).min(1.0) as f32
            }
            None => 0.0,
        };
        let (exp_level, exp_progress) = local_xp_progress(local_xp);
        let sign_editor_now = local_sign_editor;
        let sign_lines_now: [String; 4] = sign_editor_now
            .and_then(|(pos, front)| local_signs.get(&pos).map(|s| s.side(front).lines.clone()))
            .unwrap_or_default();
        status_with(|s| {
            s.blocks = 1;
            s.uses = uses;
            s.destroyed = destroyed;
            s.health = local_health;
            s.food = local_food;
            s.dead = player_dead;
            s.exp_level = exp_level;
            s.exp_progress = exp_progress;
            s.effects = local_effects.clone();
            s.air_supply = (local_environment.air.max(0.0) as f32).min(300.0);
            s.burning = local_environment.fire_ticks > 0.0;
            s.blocking = local_shield_blocking;
            s.absorption = local_absorption.max(0.0);
            s.held_map = local_held_map;
            s.map_revision = local_map_revision;
            s.use_charge = use_charge;
            s.sign_editor = sign_editor_now;
            s.sign_lines = sign_lines_now.clone();
            if player_dead {
                if s.death_message.is_empty() { s.death_message = "你被僵尸击杀了".to_string(); }
            } else {
                s.death_message.clear();
            }
        });
        let mut cracks: Vec<([i32; 3], u8)> = Vec::new();
        if mine && mining_timer > 0.0 {
            if let Some((hx, hy, hz, _)) = raycast(&world, eye, dir, 5.0) {
                let stage = ((mining_timer / 0.25 * 10.0) as u8).min(9);
                cracks.push(([hx, hy, hz], stage));
            }
        }
        local_particles.tick(dt as f32);
        if cracks != last_cracks {
            last_crack_verts = xycl_render::mesh::build_crack_mesh(&cracks, atlas);
            last_cracks = cracks;
        }
        let mut overlay = last_crack_verts.clone();
        overlay.extend(xycl_render::mesh::build_particle_mesh(local_particles.particles(), atlas, yaw, pitch));
        renderer.upload_overlay(gpu, &overlay);
        if last_autosave.elapsed() >= Duration::from_secs(30) {
            if let Some((inv_save, chest_save, ender_save)) = local_save_snapshot(&inventory, &local_chests, &local_ender_chest, open_chest_pos) {
                        let drop_save = local_drops_snapshot(&local_drops);
                        let mut campfire_save: Vec<LocalCampfireSave> = local_campfires.iter().filter_map(|(pos, c)| c.to_save(*pos)).collect();
                        campfire_save.sort_by_key(|c| (c.x, c.y, c.z));
                        let mut jukebox_save: Vec<LocalJukeboxSave> = local_jukeboxes.iter().map(|(pos, jb)| local_jukebox_to_save(*pos, jb)).filter(|j| j.stack.is_some() || j.song.is_some()).collect();
                        jukebox_save.sort_by_key(|j| (j.x, j.y, j.z));
                        let mut lectern_save: Vec<LocalLecternSave> = local_lecterns.iter().filter_map(|(pos, l)| l.to_save(*pos)).collect();
                        lectern_save.sort_by_key(|l| (l.x, l.y, l.z));
                        let mut note_save: Vec<LocalNoteSave> = local_notes.iter().map(|(pos, entry)| {
                            let mut save = local_note_to_save(*pos, entry);
                            save.powered = world.note_powered.contains(pos);
                            save
                        }).collect();
                        note_save.sort_by_key(|n| (n.x, n.y, n.z));
                        let mut shelf_save: Vec<LocalShelfSave> = local_shelves.iter().filter(|(_, s)| s.has_items() || s.last_interacted >= 0).map(|(pos, s)| local_shelf_to_save(*pos, s)).collect();
                        shelf_save.sort_by_key(|s| (s.x, s.y, s.z));
                        let mut sign_save: Vec<signs::LocalSignSave> = local_signs.iter().map(|(pos, s)| local_sign_to_save(*pos, s)).collect();
                        sign_save.sort_by_key(|s| (s.x, s.y, s.z));
                        save_local_world(&save_path, &player, yaw, pitch, &edits, &inv_save, &chest_save, local_food, local_health, day_time, local_creative, &drop_save, &local_weather, local_spawn, local_xp, &local_mobs_snapshot(&local_mobs.entities, &summoned_hostiles, &local_mobs.health), inventory.enchanting_seed as i64, &local_effects, local_absorption, &local_tnts, &local_gamerules, &local_maps, &campfire_save, &ender_save, &jukebox_save, &lectern_save, &note_save, &shelf_save, &sign_save);
                last_autosave = Instant::now();
            }
        }
        let outline = raycast(&world, eye, dir, 5.0).map(|(x, y, z, _)| [x, y, z]);
        if outline != last_outline {
            last_outline = outline;
            let verts = outline.map(xycl_render::mesh::build_block_outline).unwrap_or_default();
            renderer.upload_outline(gpu, &verts);
        }
        let camera = Camera {
            eye: [eye[0] as f32, eye[1] as f32, eye[2] as f32],
            yaw_deg: yaw,
            pitch_deg: pitch,
            fov_y_deg: 70.0,
            aspect,
        };
        let output = match surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                surface.configure(&gpu.device, config);
                continue;
            }
            Err(wgpu::SurfaceError::Timeout) => continue,
            Err(e) => return Err(format!("获取绘制表面失败: {e}")),
        };
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("game-frame") });
        let sky_bucket = (day_time as i64) - (day_time as i64).rem_euclid(20);
        if sky_bucket != last_local_sky_bucket {
            last_local_sky_bucket = sky_bucket;
            renderer.upload_sky(gpu, &xycl_render::mesh::build_sky_mesh(sky_bucket));
        }
        let held_stack = inventory.held(local_held);
        // Non-block items (coal, raw iron, diamonds...) carry state 0 and are drawn as an icon sprite.
        let held_state = held_stack.map(|s| s.state).filter(|&st| st != 0);
        let held_icon = if held_state.is_none() { held_stack.and_then(|s| icon_atlas.cells.get(&s.item).copied()) } else { None };
        if Some((held_state, held_icon)) != last_hand_state {
            last_hand_state = Some((held_state, held_icon));
            if let Some(s) = held_state {
                let verts = xycl_render::mesh::build_hand_mesh(&models.state_geometry(s), &atlas);
                renderer.upload_hand(gpu, &verts);
                renderer.upload_hand_item(gpu, &[]);
            } else {
                renderer.upload_hand(gpu, &[]);
                let verts = held_icon.map(|cell| xycl_render::mesh::build_hand_item_mesh(cell, icon_atlas.width, icon_atlas.height, icon_atlas.cell)).unwrap_or_default();
                renderer.upload_hand_item(gpu, &verts);
            }
        }
        let weather_dim = (1.0 - 0.25 * local_weather.rain - 0.1 * local_weather.thunder).clamp(0.3, 1.0);
        let weather_verts = xycl_render::mesh::build_weather_mesh(camera.eye, local_weather.rain, anim_start.elapsed().as_secs_f32(), false);
        renderer.upload_weather(gpu, &weather_verts);
        let cloud_verts = xycl_render::mesh::build_cloud_mesh(camera.eye, anim_start.elapsed().as_secs_f32());
        renderer.upload_clouds(gpu, &cloud_verts);
        let fog_end = world.radius.unwrap_or(2).max(2) as f32 * 16.0;
        let eye = camera.eye;
        let eye_state = world.block_state(eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32);
        let eye_fluid = fluid_states.get(eye_state as usize).copied().unwrap_or(0);
        match eye_fluid {
            1 => {
                renderer.set_fog(0.0, 18.0);
                renderer.set_fog_color_override(Some([0.05, 0.18, 0.42]));
            }
            2 => {
                renderer.set_fog(0.0, 4.0);
                renderer.set_fog_color_override(Some([0.45, 0.14, 0.04]));
            }
            _ => {
                renderer.set_fog(fog_end * 0.75, fog_end);
                renderer.set_fog_color_override(None);
            }
        }
        let anim_tick = (anim_start.elapsed().as_millis() / 50) as u32;
        renderer.update_animated_atlas(gpu, atlas, anim_tick);
        renderer.render(gpu, &mut encoder, &view, depth_view, &camera, (xycl_render::gpu::sky_darken_for_time(day_time as i64) * weather_dim).max(0.12));
        gpu.queue.submit(Some(encoder.finish()));
        output.present();
        status_with(|s| s.frames += 1);
        let elapsed = frame_start.elapsed();
        if elapsed < Duration::from_millis(16) {
            std::thread::sleep(Duration::from_millis(16) - elapsed);
        }
    }
    {
        inventory.return_table(&recipes, &item_state);
        inventory.return_anvil(&recipes, &item_state);
        inventory.return_enchanting(&recipes, &item_state);
        inventory.return_grindstone(&recipes, &item_state);
        inventory.return_brewing(&recipes, &item_state);
        inventory.return_beacon(&recipes, &item_state);
        inventory.return_loom(&recipes, &item_state);
        inventory.return_cartography(&recipes, &item_state);
        if inventory.lectern_open() {
            if let Some((pos, entry)) = inventory.take_lectern() {
                if entry.has_book() {
                    local_lecterns.insert(pos, entry);
                } else {
                    local_lecterns.remove(&pos);
                    world.lectern_powered.remove(&pos);
                }
            }
        }
        inventory.return_furnace();
        inventory.return_stonecutter(&recipes, &item_state);
        inventory.return_smithing(&recipes, &item_state);
        inventory.return_crafter(&recipes, &item_state);
        inventory.return_cursor();
        if let Some(pos) = open_chest_pos.take() {
            if let Some(contents) = inventory.take_chest() {
                local_chests.insert(pos, contents);
            }
        }
        if inventory.chest_open() {
            if let Some(contents) = inventory.take_chest() {
                local_ender_chest = contents;
            }
        }
        let inv_save: Vec<LocalSaveStack> = inventory.slots.iter().enumerate().filter_map(|(i, s)| {
            s.as_ref().map(|st| LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() })
        }).collect();
        let mut chest_save: Vec<LocalChestSave> = local_chests.iter().filter_map(|(pos, contents)| {
            let slots: Vec<LocalSaveStack> = contents.iter().enumerate().filter_map(|(i, s)| {
                s.as_ref().map(|st| LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() })
            }).collect();
            if slots.is_empty() { None } else { Some(LocalChestSave { x: pos[0] as i64, y: pos[1] as i64, z: pos[2] as i64, slots }) }
        }).collect();
        chest_save.sort_by_key(|c| (c.x, c.y, c.z));
        let drop_save = local_drops_snapshot(&local_drops);
        let mut campfire_save: Vec<LocalCampfireSave> = local_campfires.iter().filter_map(|(pos, c)| c.to_save(*pos)).collect();
        campfire_save.sort_by_key(|c| (c.x, c.y, c.z));
        let mut jukebox_save: Vec<LocalJukeboxSave> = local_jukeboxes.iter().map(|(pos, jb)| local_jukebox_to_save(*pos, jb)).filter(|j| j.stack.is_some() || j.song.is_some()).collect();
        jukebox_save.sort_by_key(|j| (j.x, j.y, j.z));
        let mut lectern_save: Vec<LocalLecternSave> = local_lecterns.iter().filter_map(|(pos, l)| l.to_save(*pos)).collect();
        lectern_save.sort_by_key(|l| (l.x, l.y, l.z));
        let mut note_save: Vec<LocalNoteSave> = local_notes.iter().map(|(pos, entry)| {
            let mut save = local_note_to_save(*pos, entry);
            save.powered = world.note_powered.contains(pos);
            save
        }).collect();
        note_save.sort_by_key(|n| (n.x, n.y, n.z));
        let mut shelf_save: Vec<LocalShelfSave> = local_shelves.iter().filter(|(_, s)| s.has_items() || s.last_interacted >= 0).map(|(pos, s)| local_shelf_to_save(*pos, s)).collect();
        shelf_save.sort_by_key(|s| (s.x, s.y, s.z));
        let mut sign_save: Vec<signs::LocalSignSave> = local_signs.iter().map(|(pos, s)| local_sign_to_save(*pos, s)).collect();
        sign_save.sort_by_key(|s| (s.x, s.y, s.z));
        let ender_save: Vec<LocalSaveStack> = local_ender_chest.iter().enumerate().filter_map(|(i, s)| {
            s.as_ref().map(|st| LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() })
        }).collect();
    save_local_world(&save_path, &player, yaw, pitch, &edits, &inv_save, &chest_save, local_food, local_health, day_time, local_creative, &drop_save, &local_weather, local_spawn, local_xp, &local_mobs_snapshot(&local_mobs.entities, &summoned_hostiles, &local_mobs.health), inventory.enchanting_seed as i64, &local_effects, local_absorption, &local_tnts, &local_gamerules, &local_maps, &campfire_save, &ender_save, &jukebox_save, &lectern_save, &note_save, &shelf_save, &sign_save);
    }
    Ok(())
}

/// 将单机世界（玩家位置/视角、方块修改与背包）写入 JSON 存档。

/// 快照单机存档内容。光标上拿着物品时返回 None，避免把光标物品从存档里丢掉。
fn local_save_snapshot(
    inventory: &LocalInventory,
    local_chests: &std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    local_ender_chest: &[Option<LocalStack>],
    open_chest_pos: Option<[i32; 3]>,
) -> Option<(Vec<LocalSaveStack>, Vec<LocalChestSave>, Vec<LocalSaveStack>)> {
    if inventory.cursor.is_some() {
        return None;
    }
    let to_save = |slots: &[Option<LocalStack>]| -> Vec<LocalSaveStack> {
        slots.iter().enumerate().filter_map(|(i, s)| {
            s.as_ref().map(|st| LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() })
        }).collect()
    };
    let inv_save = to_save(&inventory.slots);
    let mut chest_save: Vec<LocalChestSave> = local_chests.iter().filter_map(|(pos, contents)| {
        let slots = to_save(contents);
        if slots.is_empty() { None } else { Some(LocalChestSave { x: pos[0] as i64, y: pos[1] as i64, z: pos[2] as i64, slots }) }
    }).collect();
    if let Some(pos) = open_chest_pos {
        if let Some(contents) = inventory.chest.as_ref() {
            let slots = to_save(contents);
            if !slots.is_empty() {
                chest_save.push(LocalChestSave { x: pos[0] as i64, y: pos[1] as i64, z: pos[2] as i64, slots });
            }
        }
    }
    chest_save.sort_by_key(|c| (c.x, c.y, c.z));
    let ender_slots: &[Option<LocalStack>] = if inventory.chest_open() && inventory.chest_title == "container.enderchest" {
        inventory.chest.as_deref().unwrap_or(local_ender_chest)
    } else {
        local_ender_chest
    };
    let ender_save = to_save(ender_slots);
    Some((inv_save, chest_save, ender_save))
}

/// 单机 TNT 的引信刻数、爆炸强度和方块破坏半径。
const LOCAL_TNT_FUSE: f64 = 80.0;
const LOCAL_TNT_POWER: f32 = 4.0;
const LOCAL_TNT_BLOCK_RADIUS: f64 = 6.0;
/// 单机爬行者：引信 30 刻（1.5 秒）与爆炸半径 3（26.4 `maxSwell` / `explosionRadius`）。
const LOCAL_CREEPER_MAX_SWELL: i32 = 30;
const LOCAL_CREEPER_EXPLOSION_RADIUS: f32 = 3.0;

/// 26.4 SwellGoal：目标在 3 格内开始膨胀；已膨胀后 7 格内且视线可达才继续，否则消退。
fn local_creeper_swell_dir(dist_sq: f64, has_los: bool, swell: i32) -> i32 {
    if has_los && (dist_sq < 9.0 || (swell > 0 && dist_sq <= 49.0)) { 1 } else { -1 }
}

/// 推进爬行者一游戏刻的引信；返回（本刻开始膨胀鸣响, 本刻达到 30 刻爆炸）。
fn local_creeper_step(swell: &mut i32, dir: i32) -> (bool, bool) {
    let primed = dir > 0 && *swell == 0;
    *swell = (*swell + dir).clamp(0, LOCAL_CREEPER_MAX_SWELL);
    (primed, *swell >= LOCAL_CREEPER_MAX_SWELL)
}

fn local_tnt_random(rng: &mut u64) -> u64 {
    *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *rng >> 33
}

/// 连锁爆炸时 TNT 使用的短引信：26.4 `getRandomShortFuse` 的取值范围，简化为 10..29 刻。
fn local_tnt_short_fuse(rng: &mut u64) -> f64 {
    (local_tnt_random(rng) % 20 + 10) as f64
}

/// 26.4 `BowItem.getPowerForTime`：拉弓刻数换算为 0..1 的力度。
fn local_bow_power(ticks: f32) -> f32 {
    let x = (ticks / 20.0).clamp(0.0, 1.0);
    ((x * x + x * 2.0) / 3.0).min(1.0)
}

/// 26.4 弓的 `minecraft:power`：箭基础伤害 2 点；每级 +0.5，首级额外 +0.5。
fn local_bow_arrow_damage(power_level: i32) -> f32 {
    2.0 + if power_level > 0 { 0.5 * power_level as f32 + 0.5 } else { 0.0 }
}

/// 26.4 弩蓄力时间：1.25 秒，`quick_charge` 每级 -0.25 秒，最低 0.25 秒。
fn local_crossbow_charge_seconds(quick_charge: i32) -> f64 {
    (1.25 - 0.25 * quick_charge.clamp(0, 5) as f64).max(0.25)
}

/// 搜索背包（9..=45，含快捷栏与副手）中的箭，返回第一个匹配的槽位。
fn local_arrow_slot(inventory: &LocalInventory) -> Option<usize> {
    (9..=45).find(|&i| inventory.slots.get(i).and_then(|s| s.as_ref()).map_or(false, |s| {
        matches!(s.item.as_str(), "minecraft:arrow" | "minecraft:tipped_arrow" | "minecraft:spectral_arrow")
    }))
}

/// 射箭时消耗一支箭；创造模式、或 `infinity` 加普通箭时不消耗。返回是否消耗。
fn local_consume_arrow(inventory: &mut LocalInventory, slot: usize, creative: bool, infinity: bool) -> bool {
    let mut remove = false;
    if let Some(stack) = inventory.slots.get_mut(slot).and_then(|s| s.as_mut()) {
        if creative || (infinity && stack.item == "minecraft:arrow") { return false; }
        stack.count -= 1;
        remove = stack.count <= 0;
    } else {
        return false;
    }
    if remove { inventory.slots[slot] = None; }
    true
}

/// 26.4 `Arrow`：从眼下方 0.1 格沿视线射出，重力 0.05，水中阻力 0.6（见 `local_projectile_tick`），命中即停。
fn local_arrow_projectile(eye: [f64; 3], yaw: f32, pitch: f32, speed: f64, damage: f32) -> LocalProjectile {
    let yr = (yaw as f64).to_radians();
    let pr = (pitch as f64).to_radians();
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    LocalProjectile {
        kind: 5,
        pos: [eye[0], eye[1] - 0.1, eye[2]],
        velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
        age: 0.0,
        gravity: 0.05,
        potion: String::new(),
        damage,
        shooter: None,
        poison_ticks: 0,
    }
}

/// 单机投掷物：雪球 0、鸡蛋 1、末影珍珠 2、喷溅药水 3、滞留药水 4、箭 5。只存在于当前会话，不写入存档。
#[derive(Clone, Debug)]
struct LocalProjectile {
    kind: u8,
    pos: [f64; 3],
    velocity: [f64; 3],
    age: f64,
    gravity: f64,
    potion: String,
    damage: f32,
    /// 射出该投掷物的生物 id（骷髅箭矢为 Some）；None 表示玩家投掷/发射器。
    shooter: Option<i32>,
    /// 命中后施加的中毒刻数（沼泽骷髅箭）。
    poison_ticks: i32,
}

/// 固定刻模拟中的一次投掷物命中。
struct LocalProjectileHit {
    kind: u8,
    entity: Option<i32>,
    old_pos: [f64; 3],
    pos: [f64; 3],
    potion: String,
    damage: f32,
    shooter: Option<i32>,
    poison_ticks: i32,
}

/// 雪球/鸡蛋/末影珍珠初速 1.5，从眼睛下方 0.1 格投出（`ThrowableItemProjectile`）。
fn local_projectile_spawn(kind: u8, eye: [f64; 3], dir: [f64; 3]) -> LocalProjectile {
    LocalProjectile {
        kind,
        pos: [eye[0], eye[1] - 0.1, eye[2]],
        velocity: [dir[0] * 1.5, dir[1] * 1.5, dir[2] * 1.5],
        age: 0.0,
        gravity: 0.03,
        potion: String::new(),
        damage: 0.0,
        shooter: None,
        poison_ticks: 0,
    }
}

/// 26.4 `ThrowablePotionItem`：初速 0.5，俯仰偏移 -20°（`spawnProjectileFromRotation(..., -20.0, 0.5)`），
/// 重力取 `ThrownPotion` 默认值 0.05。
fn local_potion_projectile_spawn(kind: u8, potion_id: &str, eye: [f64; 3], yaw: f32, pitch: f32) -> LocalProjectile {
    let yr = (yaw as f64).to_radians();
    let pr = (pitch as f64).to_radians() - 20.0f64.to_radians();
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    LocalProjectile {
        kind,
        pos: [eye[0], eye[1] - 0.1, eye[2]],
        velocity: [dir[0] * 0.5, dir[1] * 0.5, dir[2] * 0.5],
        age: 0.0,
        gravity: 0.05,
        potion: potion_id.to_string(),
        damage: 0.0,
        shooter: None,
        poison_ticks: 0,
    }
}

/// 推进投掷物一刻：重力 0.03、空气阻力 0.99（水中 0.8），沿移动路径以 0.2 格步长
/// 检测实心方块与实体 AABB。命中的投掷物被移除并返回事件，寿命 1200 刻后直接消失。
fn local_projectile_tick(
    projectiles: &mut Vec<LocalProjectile>,
    solid: &dyn Fn(i32, i32, i32) -> bool,
    fluid: &dyn Fn(i32, i32, i32) -> u8,
    entities: &std::collections::HashMap<i32, xycl_game::Entity>,
) -> Vec<LocalProjectileHit> {
    local_projectile_tick_inner(projectiles, solid, fluid, entities, None)
}

/// 线段与 AABB 相交（slab 法），用于敌对箭矢检测玩家碰撞箱。
fn local_segment_hits_box(a: [f64; 3], b: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    let mut tmin = 0.0f64;
    let mut tmax = 1.0f64;
    for i in 0..3 {
        let d = b[i] - a[i];
        if d.abs() < 1e-12 {
            if a[i] < min[i] || a[i] > max[i] { return false; }
        } else {
            let t1 = (min[i] - a[i]) / d;
            let t2 = (max[i] - a[i]) / d;
            let (lo, hi) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
            tmin = tmin.max(lo);
            tmax = tmax.min(hi);
            if tmin > tmax { return false; }
        }
    }
    true
}

fn local_projectile_tick_inner(
    projectiles: &mut Vec<LocalProjectile>,
    solid: &dyn Fn(i32, i32, i32) -> bool,
    fluid: &dyn Fn(i32, i32, i32) -> u8,
    entities: &std::collections::HashMap<i32, xycl_game::Entity>,
    player_box: Option<([f64; 3], [f64; 3])>,
) -> Vec<LocalProjectileHit> {
    let mut hits = Vec::new();
    let mut i = 0;
    while i < projectiles.len() {
        let p = &mut projectiles[i];
        let old_pos = p.pos;
        p.age += 1.0;
        p.velocity[1] -= p.gravity;
        let in_water = fluid(p.pos[0].floor() as i32, p.pos[1].floor() as i32, p.pos[2].floor() as i32) == 1;
        let inertia = if in_water { if p.kind == 5 { 0.6 } else { 0.8 } } else { 0.99 };
        p.velocity = [p.velocity[0] * inertia, p.velocity[1] * inertia, p.velocity[2] * inertia];
        let delta = p.velocity;
        let distance = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
        let steps = ((distance / 0.2).ceil() as i32).max(1);
        let step = [delta[0] / steps as f64, delta[1] / steps as f64, delta[2] / steps as f64];
        let step_len = distance / steps as f64;
        let mut hit: Option<(Option<i32>, [f64; 3])> = None;
        if distance > 1e-9 {
            for _ in 0..steps {
                let next = [p.pos[0] + step[0], p.pos[1] + step[1], p.pos[2] + step[2]];
                if solid(next[0].floor() as i32, next[1].floor() as i32, next[2].floor() as i32) {
                    hit = Some((None, p.pos));
                    break;
                }
                if p.shooter.is_some() {
                    if let Some((min, max)) = player_box {
                        if local_segment_hits_box(p.pos, next, min, max) {
                            hit = Some((Some(-1), p.pos));
                            break;
                        }
                    }
                } else if let Some(id) = local_entity_target(entities, p.pos, step, step_len) {
                    hit = Some((Some(id), p.pos));
                    break;
                }
                p.pos = next;
            }
        }
        if let Some((entity, pos)) = hit {
            let damage = if p.shooter.is_some() {
                let speed = (p.velocity[0] * p.velocity[0] + p.velocity[1] * p.velocity[1] + p.velocity[2] * p.velocity[2]).sqrt() as f32;
                local_arrow_hit_damage(speed, p.damage)
            } else {
                p.damage
            };
            hits.push(LocalProjectileHit { kind: p.kind, entity, old_pos, pos, potion: p.potion.clone(), damage, shooter: p.shooter, poison_ticks: p.poison_ticks });
            projectiles.swap_remove(i);
        } else if p.age >= 1200.0 {
            projectiles.swap_remove(i);
        } else {
            i += 1;
        }
    }
    hits
}

/// 单机统一 LCG 0.0..1.0 随机数（与鸡蛋/发射器一致）。
fn local_next_roll(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((*state >> 33) as f32) / (1u64 << 31) as f32
}

/// 26.4 `RandomSource.triangle(mean, deviation)` = mean + (nextFloat + nextFloat - 1) * deviation。
fn local_triangle(mean: f32, deviation: f32, r1: f32, r2: f32) -> f32 {
    mean + (r1 + r2 - 1.0) * deviation
}

/// 26.4 骷髅家族（持弓的远程亡灵）短名；`skeleton_horse` 等不算。
fn local_skeleton_short(kind: i32) -> Option<&'static str> {
    let name = xycl_game::builtin::entity_type_name(kind as u32)?;
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        s @ ("skeleton" | "stray" | "wither_skeleton" | "bogged" | "parched") => Some(s),
        _ => None,
    }
}

/// 26.4 `AbstractSkeleton` 普通难度攻击间隔：骷髅 40，沼泽骷髅/焦骸 70（困难 20/50）。
fn local_skeleton_interval(short: &str) -> i32 {
    if matches!(short, "bogged" | "parched") { 70 } else { 40 }
}

/// 26.4 `AbstractArrow.setBaseDamageFromMob`：power*2 + triangle(难度 id*0.11, 0.57425)。
fn local_skeleton_arrow_base_damage(power: f32, difficulty_id: i32, r1: f32, r2: f32) -> f32 {
    power * 2.0 + local_triangle(difficulty_id as f32 * 0.11, 0.57425, r1, r2)
}

/// 26.4 `Projectile.getMovementToShoot`（骷髅：1.6 速度、瞄准玩家脚上方 1/3 格，并按重力*4 修正弹道）。
/// `roll` 依次提供 6 个 [0,1) 随机数（三轴各一次 triangle(0, 0.0172275*uncertainty)）。
fn local_skeleton_arrow_velocity(eye: [f64; 3], target: [f64; 3], uncertainty: f32, roll: &mut dyn FnMut() -> f32) -> [f64; 3] {
    let arrow_y = eye[1] - 0.1;
    let dx = target[0] - eye[0];
    let dz = target[2] - eye[2];
    let dy = target[1] + 0.3333333333333333 - arrow_y;
    let horizontal = (dx * dx + dz * dz).sqrt();
    let aim = [dx, dy + horizontal * 0.2, dz];
    let len = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt().max(1e-9);
    let mut velocity = [0.0f64; 3];
    for axis in 0..3 {
        let noise = local_triangle(0.0, 0.0172275 * uncertainty, roll(), roll()) as f64;
        velocity[axis] = (aim[axis] / len + noise) * 1.6;
    }
    velocity
}

/// 26.4 `AbstractArrow.onHitEntity`：`Mth.ceil(Math.clamp(|delta| * baseDamage, 0, MAX))`。
fn local_arrow_hit_damage(speed: f32, base_damage: f32) -> f32 {
    (speed * base_damage).clamp(0.0, i32::MAX as f32).ceil()
}

/// 单机骷髅弓 AI 状态（复刻 `RangedBowAttackGoal` 的 seeTime/attackTime/拉弓计数）。
#[derive(Clone, Debug)]
struct LocalSkeletonAi {
    see_time: i32,
    attack_time: i32,
    drawing: bool,
    draw_ticks: i32,
}

impl LocalSkeletonAi {
    fn new() -> Self {
        Self { see_time: 0, attack_time: 0, drawing: false, draw_ticks: 0 }
    }
}

/// 推进骷髅弓 AI 一刻，返回是否射出一箭（拉弓满 20 刻且仍有视线）。
fn local_skeleton_ai_tick(ai: &mut LocalSkeletonAi, has_los: bool, interval: i32) -> bool {
    let had_los = ai.see_time > 0;
    if has_los != had_los { ai.see_time = 0; }
    ai.see_time = if has_los { ai.see_time.saturating_add(1) } else { ai.see_time.saturating_sub(1) };
    if ai.drawing {
        ai.draw_ticks += 1;
        if !has_los && ai.see_time < -60 {
            ai.drawing = false;
            ai.draw_ticks = 0;
        } else if has_los && ai.draw_ticks >= 20 {
            ai.drawing = false;
            ai.draw_ticks = 0;
            ai.attack_time = interval;
            return true;
        }
    } else {
        ai.attack_time -= 1;
        if ai.attack_time <= 0 && ai.see_time >= -60 {
            ai.drawing = true;
            ai.draw_ticks = 0;
        }
    }
    false
}

/// 生成一支骷髅箭：从骷髅眼下方 0.1 格射出，`damage` 存基础伤害（命中时再用速度乘以它）。
fn local_skeleton_arrow(shooter: i32, eye: [f64; 3], velocity: [f64; 3], base_damage: f32, poison_ticks: i32) -> LocalProjectile {
    LocalProjectile {
        kind: 5,
        pos: [eye[0], eye[1] - 0.1, eye[2]],
        velocity,
        age: 0.0,
        gravity: 0.05,
        potion: String::new(),
        damage: base_damage,
        shooter: Some(shooter),
        poison_ticks,
    }
}

/// 26.4 `Snowball.getDamage`：命中烈焰人 3 点，其余实体 0 点。
fn local_snowball_damage(target_kind: &str) -> f32 {
    if target_kind == "minecraft:blaze" { 3.0 } else { 0.0 }
}

/// 26.4 `ThrownEgg`：1/8 概率生成 1 只鸡，若再命中 1/32 则生成 4 只。
fn local_egg_chicken_count(first_roll: u64, second_roll: u64) -> usize {
    if first_roll % 8 != 0 { 0 } else if second_roll % 32 == 0 { 4 } else { 1 }
}

/// 26.4 `ThrownSplashPotion`：距命中点 4 格内，距离 d 的效果强度为 `1 - d/4`。
fn local_splash_effect_scale(distance: f64) -> f64 {
    if !distance.is_finite() || distance >= 4.0 {
        0.0
    } else {
        1.0 - distance.max(0.0) / 4.0
    }
}

/// 26.4 `InstantenousMobEffect.applyInstantenousEffect`：
/// 治疗 `(int)(proximity * (4 << amplifier) + 0.5)`，伤害 `(int)(proximity * (6 << amplifier) + 0.5)`。
fn local_instant_potion_amount(effect: &str, amplifier: i32, scale: f64) -> f32 {
    let amp = amplifier.clamp(0, 20) as u32;
    let base = if effect == "instant_health" {
        4.0
    } else if effect == "instant_damage" {
        6.0
    } else {
        return 0.0;
    };
    ((scale.max(0.0) * base * (1u64 << amp) as f64) + 0.5).floor() as f32
}

/// 对玩家结算喷溅/滞留药水：即时效果直接改生命/吸收；非即时效果按 `duration_scale` 缩放时长，
/// 缩放后不超过 20 刻则跳过（26.4 `MobEffectInstance.endsWithin(20)`）。
fn local_splash_apply_player(
    potion_id: &str,
    instant_scale: f64,
    duration_scale: f64,
    health: &mut f32,
    absorb: &mut f32,
    effects: &mut Vec<(String, i32, i32)>,
    protection: f32,
    creative: bool,
) {
    for (id, duration, amp) in potion::potion_effects(potion_id) {
        if id == "instant_health" {
            *health = (*health + local_instant_potion_amount(id, amp, instant_scale)).min(20.0);
        } else if id == "instant_damage" {
            if creative { continue; }
            let amount = local_instant_potion_amount(id, amp, instant_scale)
                * potion::damage_multiplier(effects) as f32
                * protection;
            let remaining = local_absorb_damage(absorb, amount);
            *health = (*health - remaining).max(0.0);
        } else {
            let scaled = (duration as f64 * duration_scale + 0.5) as i32;
            if scaled <= 20 { continue; }
            potion::apply(effects, id, amp, scaled);
        }
    }
}

/// 对本地生物结算药水的即时效果：无效果表，持续效果暂不施加。26.4 中治疗伤害药水对亡灵
/// 生物反向（`isInvertedHealAndHarm`）。返回生物是否死亡。
fn local_splash_apply_mob(potion_id: &str, scale: f64, mobs: &mut xycl_game::mobs::LocalMobs, id: i32) -> bool {
    let Some(entity) = mobs.entities.get(&id) else { return false; };
    let kind_name = xycl_game::builtin::entity_type_name(entity.kind as u32).unwrap_or("");
    let short = kind_name.strip_prefix("minecraft:").unwrap_or(kind_name);
    let undead = local_mob_is_undead(short);
    let mut killed = false;
    for (fx, _duration, amp) in potion::potion_effects(potion_id) {
        let amount = local_instant_potion_amount(fx, amp, scale);
        if amount <= 0.0 { continue; }
        let hurts = (fx == "instant_damage") != undead;
        if hurts {
            if mobs.damage(id, amount) { killed = true; }
        } else {
            mobs.heal(id, amount);
        }
    }
    killed
}

/// 26.4 `AreaEffectCloud`（滞留药水云）：半径 3、每刻 -0.005、持续 600 刻、等待 10 刻、
/// 每 5 刻结算一次、每个目标 20 刻冷却、每有一个目标生效半径 -0.5、半径 <0.5 消失。
#[derive(Clone, Debug)]
struct LocalPotionCloud {
    pos: [f64; 3],
    potion: String,
    radius: f32,
    age: f64,
    player_next_tick: f64,
    mob_next: std::collections::HashMap<i32, f64>,
}

impl LocalPotionCloud {
    fn new(pos: [f64; 3], potion_id: &str) -> Self {
        Self {
            pos,
            potion: potion_id.to_string(),
            radius: 3.0,
            age: 0.0,
            player_next_tick: 0.0,
            mob_next: std::collections::HashMap::new(),
        }
    }

    /// 推进云一刻，返回是否处于 5 刻结算节点；到期或半径耗尽时返回 None（云消失）。
    fn step(&mut self) -> Option<bool> {
        self.age += 1.0;
        if self.age - 10.0 >= 600.0 { return None; }
        if self.age < 10.0 { return Some(false); }
        self.radius -= 0.005;
        if self.radius < 0.5 { return None; }
        Some((self.age as i64) % 5 == 0)
    }

    fn contains_player(&self, player_pos: [f64; 3]) -> bool {
        let dx = player_pos[0] - self.pos[0];
        let dz = player_pos[2] - self.pos[2];
        dx * dx + dz * dz <= (self.radius as f64) * (self.radius as f64)
            && player_pos[1] < self.pos[1] + 0.5
            && player_pos[1] + 1.8 > self.pos[1]
    }

    fn contains_mob(&self, mob_pos: [f64; 3]) -> bool {
        let dx = mob_pos[0] - self.pos[0];
        let dz = mob_pos[2] - self.pos[2];
        dx * dx + dz * dz <= (self.radius as f64) * (self.radius as f64)
            && mob_pos[1] < self.pos[1] + 0.5
            && mob_pos[1] + 1.8 > self.pos[1]
    }
}

/// 单机发射器/投掷器的简单随机源（xorshift，非加密用途）。
struct LocalDispenseRng {
    state: u64,
}

impl LocalDispenseRng {
    fn new() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self { state: (t ^ 0x9E37_79B9_7F4A_7C15) | 1 }
    }

    fn next_f64(&mut self) -> f64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        ((self.state >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    fn triangle(&mut self, center: f64, spread: f64) -> f64 {
        center + spread * (self.next_f64() - self.next_f64())
    }
}

fn local_dispense_facing(table: &xycl_render::blockstate::BlockStateTable, state: u32) -> [i32; 3] {
    match xycl_render::blockstate::parse_props(table.variant_key(state)).get("facing").copied().unwrap_or("north") {
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => [0, 0, -1],
    }
}

fn local_dispense_drop(
    drops: &mut xycl_game::drops::LocalDrops,
    stack: &LocalStack,
    count: i32,
    pos: [f64; 3],
    dir: [f64; 3],
    rng: &mut LocalDispenseRng,
) {
    let speed = 0.2 + rng.next_f64() * 0.1;
    let spread = 0.0172275 * 6.0;
    let velocity = [
        rng.triangle(dir[0] * speed, spread),
        rng.triangle(dir[1] * speed + 0.2, spread),
        rng.triangle(dir[2] * speed, spread),
    ];
    drops.spawn_with_components(&stack.item, stack.state, count.max(1), stack.damage, stack.components.clone(), pos, velocity);
}

fn local_dispensed_projectile(item: &str) -> Option<(u8, f64, f64, f64)> {
    match item {
        "minecraft:snowball" => Some((0, 1.1, 6.0, 0.03)),
        "minecraft:egg" => Some((1, 1.1, 6.0, 0.03)),
        "minecraft:ender_pearl" => Some((2, 1.1, 6.0, 0.03)),
        "minecraft:splash_potion" => Some((3, 1.375, 3.0, 0.05)),
        "minecraft:lingering_potion" => Some((4, 1.375, 3.0, 0.05)),
        "minecraft:arrow" | "minecraft:spectral_arrow" => Some((5, 1.1, 6.0, 0.05)),
        _ => None,
    }
}

/// 单机发射器/投掷器的一次投掷（26.4 dispense_behavior 的简化实现）：
/// 水桶/岩浆桶放源并掉落空桶，空桶舀源并掉落满桶，打火石点燃前方 TNT 或点火（耗 1 耐久），
/// TNT 点燃前方 TNT 方块或在发射口生成点燃的 TNT，投射物按 26.4 速度/散布射出，
/// 其余物品（含暂未实现的剪刀）从发射口掉落并继承耐久与组件。投掷器同样向前掉落，不做容器插入。
/// 返回 false 表示发射失败（空容器或打火石未点燃），由调用方播放失败音效。
fn local_dispense(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    solid_states: &[bool],
    pos: [i32; 3],
    contents: &mut Vec<Option<LocalStack>>,
    drops: &mut xycl_game::drops::LocalDrops,
    projectiles: &mut Vec<LocalProjectile>,
    tnts: &mut Vec<LocalTntSave>,
    edits: &mut Vec<[i64; 4]>,
    rng: &mut LocalDispenseRng,
) -> bool {
    let block = world.block_state(pos[0], pos[1], pos[2]);
    let Some(block_name) = table.block_name(block) else { return false; };
    if !redstone::is_dispenser_name(block_name) { return false; }
    let facing = local_dispense_facing(table, block);
    let f = [facing[0] as f64, facing[1] as f64, facing[2] as f64];
    // 26.4 DispenserBlock.getDispensePosition(source, 0.7, offset)：发射口中心加 0.7 格朝向偏移。
    let dispense_center = [
        pos[0] as f64 + 0.5 + f[0] * 0.7,
        pos[1] as f64 + 0.5 + f[1] * 0.7,
        pos[2] as f64 + 0.5 + f[2] * 0.7,
    ];
    let projectile_pos = [dispense_center[0], dispense_center[1] + 0.1, dispense_center[2]];
    // DropItemDispenseBehavior.spawnItem：水平朝向时再下移 0.15625，竖直朝向时下移 0.125。
    let drop_pos = [
        dispense_center[0],
        dispense_center[1] - if f[1] != 0.0 { 0.125 } else { 0.15625 },
        dispense_center[2],
    ];
    let target = [pos[0] + facing[0], pos[1] + facing[1], pos[2] + facing[2]];
    let available: Vec<usize> = contents.iter().enumerate().filter(|(_, s)| s.as_ref().map_or(false, |x| x.count > 0)).map(|(i, _)| i).collect();
    if available.is_empty() { return false; }
    let idx = available[(rng.next_f64() * available.len() as f64).floor() as usize % available.len()];
    let Some(stack) = contents[idx].clone() else { return false; };
    let item = stack.item.as_str();
    let mut consume = true;
    let mut extra_drop: Option<String> = None;
    let t_state = world.block_state(target[0], target[1], target[2]);
    let t_name = table.block_name(t_state);
    let place_success = |world: &mut xycl_game::world::World, edits: &mut Vec<[i64; 4]>, at: [i32; 3], state: u32| -> bool {
        if !world.set_block_state(at[0], at[1], at[2], state) { return false; }
        xycl_game::light::relight_region(world, at[0] >> 4, at[2] >> 4, 1, &|state| local_light_props(state, table, solid_states));
        record_edit(edits, at[0], at[1], at[2], state);
        true
    };
    if item == "minecraft:water_bucket" || item == "minecraft:lava_bucket" {
        let fluid = if item == "minecraft:water_bucket" { "minecraft:water" } else { "minecraft:lava" };
        let placed = t_state == 0 && table.find_state(fluid, &[("level", "0")]).map_or(false, |src| place_success(world, edits, target, src));
        extra_drop = Some(if placed { "minecraft:bucket".to_string() } else { item.to_string() });
    } else if item == "minecraft:bucket" {
        let level_zero = xycl_render::blockstate::parse_props(table.variant_key(t_state)).get("level").copied().unwrap_or("0") == "0";
        let filled = match (t_name, level_zero) {
            (Some("minecraft:water"), true) => Some("minecraft:water_bucket"),
            (Some("minecraft:lava"), true) => Some("minecraft:lava_bucket"),
            _ => None,
        };
        let emptied = filled.is_some() && place_success(world, edits, target, 0);
        extra_drop = Some(if emptied { filled.unwrap_or("minecraft:bucket").to_string() } else { "minecraft:bucket".to_string() });
    } else if item == "minecraft:flint_and_steel" {
        let lit = if t_name == Some("minecraft:tnt") && place_success(world, edits, target, 0) {
            local_tnt_prime(tnts, [target[0] as f64 + 0.5, target[1] as f64, target[2] as f64 + 0.5], [0.0, 0.0, 0.0], LOCAL_TNT_FUSE);
            true
        } else if t_state == 0 {
            fire::placement_state(world, table, solid_states, target).map_or(false, |state| {
                let placed = place_success(world, edits, target, state);
                if placed { fire::schedule(world, target, (30.0 + rng.next_f64() * 10.0) as u64); }
                placed
            })
        } else { false };
        if !lit { return false; }
        consume = false;
        if let Some(s) = contents[idx].as_mut() {
            s.damage += 1;
            if s.damage >= 64 { contents[idx] = None; }
        }
    } else if item == "minecraft:tnt" {
        // SpawnTNTDispenseBehavior：在朝向方块中心生成点燃的 TNT（无初速度），前方已有 TNT 方块只移除它。
        if t_name == Some("minecraft:tnt") {
            place_success(world, edits, target, 0);
        }
        local_tnt_prime(tnts, [target[0] as f64 + 0.5, target[1] as f64, target[2] as f64 + 0.5], [0.0, 0.0, 0.0], LOCAL_TNT_FUSE);
    } else if let Some((kind, power, uncertainty, gravity)) = local_dispensed_projectile(item) {
        let mut velocity = [0.0; 3];
        for (i, v) in velocity.iter_mut().enumerate() {
            *v = (f[i] + rng.triangle(0.0, 0.0172275 * uncertainty)) * power;
        }
        let potion = if kind == 3 || kind == 4 {
            stack.components.potion.clone().unwrap_or_else(|| "minecraft:water".to_string())
        } else { String::new() };
        projectiles.push(LocalProjectile {
            kind,
            pos: projectile_pos,
            velocity,
            age: 0.0,
            gravity,
            potion,
            damage: 0.0,
            shooter: None,
            poison_ticks: 0,
        });
    } else {
        local_dispense_drop(drops, &stack, 1, drop_pos, f, rng);
    }
    if consume {
        if let Some(s) = contents[idx].as_mut() {
            s.count -= 1;
            if s.count <= 0 { contents[idx] = None; }
        }
    }
    if let Some(name) = extra_drop {
        let output = LocalStack { item: name, state: 0, count: 1, ..Default::default() };
        local_dispense_drop(drops, &output, 1, drop_pos, f, rng);
    }
    true
}

/// 单机可被漏斗存取的容器容量：箱子/木桶 27 格、发射器/投掷器 9 格、漏斗 5 格。
/// 熔炉等站台不参与漏斗（单机熔炉目前不保存内容）。
/// 广播唱片机对比较器的模拟信号：正在播放唱片时输出该唱片的比较器强度。
fn local_sync_jukebox_signals(world: &mut xycl_game::world::World, jukeboxes: &std::collections::HashMap<[i32; 3], jukebox::Jukebox>) -> Vec<(i32, i32, i32)> {
    let mut next: std::collections::HashMap<[i32; 3], i32> = std::collections::HashMap::new();
    for (pos, entry) in jukeboxes {
        if entry.song.is_none() {
            continue;
        }
        let level = entry.comparator_output();
        if level > 0 {
            next.insert(*pos, level);
        }
    }
    let mut changed: Vec<(i32, i32, i32)> = Vec::new();
    for (pos, level) in &next {
        if world.jukebox_signals.get(pos) != Some(level) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    for pos in world.jukebox_signals.keys() {
        if !next.contains_key(pos) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    world.jukebox_signals = next;
    changed.sort();
    changed.dedup();
    changed
}

/// 广播讲台对比较器的模拟信号（26.4 LecternBlockEntity.getRedstoneSignal：按页码进度 1..=15）。
fn local_sync_lectern_signals(world: &mut xycl_game::world::World, lecterns: &std::collections::HashMap<[i32; 3], LocalLectern>) -> Vec<(i32, i32, i32)> {
    let mut next: std::collections::HashMap<[i32; 3], i32> = std::collections::HashMap::new();
    for (pos, entry) in lecterns {
        if !entry.has_book() { continue; }
        let level = entry.signal();
        if level > 0 { next.insert(*pos, level); }
    }
    let mut changed: Vec<(i32, i32, i32)> = Vec::new();
    for (pos, level) in &next {
        if world.lectern_signals.get(pos) != Some(level) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    for pos in world.lectern_signals.keys() {
        if !next.contains_key(pos) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    world.lectern_signals = next;
    changed.sort();
    changed.dedup();
    changed
}

fn local_container_size(table: &xycl_render::blockstate::BlockStateTable, state: u32) -> Option<usize> {
    match table.block_name(state) {
        Some("minecraft:chest") | Some("minecraft:trapped_chest") | Some("minecraft:barrel") => Some(27),
        Some("minecraft:dispenser") | Some("minecraft:dropper") => Some(9),
        Some("minecraft:hopper") => Some(5),
        Some(name) if name.ends_with("shulker_box") => Some(27),
        _ => None,
    }
}

/// 潜影盒能否打开：上方被潜影盒压住时无法开启（26.4 的完整开盖碰撞盒检查在此简化）。
fn local_shulker_blocked(table: &xycl_render::blockstate::BlockStateTable, above_state: u32) -> bool {
    table.block_name(above_state).map(|n| n.ends_with("shulker_box")).unwrap_or(false)
}

/// 容器给比较器的模拟信号强度（26.4 Container.getRedstoneSignal 的简化：每格按 64 堆叠上限）：
/// floor(Σ(count / 64) / 容器格数 × 14) + (有物品 ? 1 : 0)，限制在 0..=15。
fn local_chest_analog_signal(slots: &[Option<LocalStack>], size: usize) -> i32 {
    if size == 0 { return 0; }
    let mut total = 0.0f32;
    let mut any = false;
    for slot in slots.iter().take(size) {
        if let Some(stack) = slot {
            if stack.count > 0 && !stack.item.is_empty() {
                total += (stack.count.min(64) as f32) / 64.0;
                any = true;
            }
        }
    }
    if !any { return 0; }
    (((total / size as f32) * 14.0).floor() as i32 + 1).clamp(0, 15)
}

/// 把本地容器（箱子/木桶/漏斗/发射器/投掷器/潜影盒）的模拟信号同步进
/// World::container_signals，返回信号发生变化的容器坐标（作为红石刷新种子）。
fn local_sync_container_signals(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    chests: &std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    shelves: &std::collections::HashMap<[i32; 3], bookshelf::Shelf>,
) -> Vec<(i32, i32, i32)> {
    let mut next: std::collections::HashMap<[i32; 3], i32> = std::collections::HashMap::new();
    for (&pos, slots) in chests {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let Some(size) = local_container_size(table, state) else { continue; };
        let signal = local_chest_analog_signal(slots, size);
        if signal > 0 {
            next.insert(pos, signal);
        }
    }
    // 雕纹书架：26.4 getAnalogOutputSignal 返回 last_interacted_slot + 1。
    for (&pos, shelf) in shelves {
        let signal = shelf.analog_signal();
        if signal > 0 && table.block_name(world.block_state(pos[0], pos[1], pos[2])) == Some("minecraft:chiseled_bookshelf") {
            next.insert(pos, signal);
        }
    }
    let mut changed: Vec<(i32, i32, i32)> = Vec::new();
    for (&pos, &signal) in &next {
        if world.container_signals.get(&pos).copied() != Some(signal) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    for &pos in world.container_signals.keys() {
        if !next.contains_key(&pos) {
            changed.push((pos[0], pos[1], pos[2]));
        }
    }
    world.container_signals = next;
    changed.sort_unstable();
    changed.dedup();
    changed
}

fn local_take_container(
    chests: &mut std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    pos: [i32; 3],
    size: usize,
) -> Vec<Option<LocalStack>> {
    let mut slots = chests.remove(&pos).unwrap_or_default();
    slots.truncate(size);
    while slots.len() < size { slots.push(None); }
    slots
}

fn local_put_container(
    chests: &mut std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    pos: [i32; 3],
    slots: Vec<Option<LocalStack>>,
) {
    if slots.iter().any(|s| s.is_some()) {
        chests.insert(pos, slots);
    } else {
        chests.remove(&pos);
    }
}

/// 尝试把 `stack` 中至多 `limit` 个物品放进 `slots`（先合并同类堆叠，再占空格，单格上限 64）。
/// 返回实际放入的数量。
fn local_container_move(slots: &mut [Option<LocalStack>], mut stack: LocalStack, limit: i32) -> i32 {
    let want = stack.count.min(limit);
    if want <= 0 || stack.item.is_empty() { return 0; }
    stack.count = want;
    let mut left = want;
    for cell in slots.iter_mut() {
        if left <= 0 { break; }
        if let Some(s) = cell {
            if LocalStack::same_kind(s, &stack) && s.count < 64 {
                let moved = (64 - s.count).min(left);
                s.count += moved;
                left -= moved;
            }
        }
    }
    for cell in slots.iter_mut() {
        if left <= 0 { break; }
        if cell.is_none() {
            let mut placed = stack.clone();
            placed.count = left;
            *cell = Some(placed);
            left = 0;
        }
    }
    want - left
}

/// 单机漏斗的一刻（26.4 HopperBlockEntity 的简化实现）：
/// 先把自身槽 0..5 每格至多 1 个推向 facing 方向的容器（箱子/木桶、发射器/投掷器、漏斗），
/// 自身未满时再从正上方容器取 1 个，或吸取上方吸入口 AABB 内的掉落物整堆（上方须非实心）。
/// 打开中的界面容器不参与移动（由调用方保证不移动玩家正在查看的容器）。
/// 返回是否发生了移动；调用方据此设置 8 刻冷却。
fn local_hopper_tick(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    solid_states: &[bool],
    pos: [i32; 3],
    chests: &mut std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    drops: &mut xycl_game::drops::LocalDrops,
    open: Option<[i32; 3]>,
    rng: &mut nature::NatureRng,
    edits: &mut Vec<[i64; 4]>,
) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if table.block_name(state) != Some("minecraft:hopper") { return false; }
    let props = xycl_render::blockstate::parse_props(table.variant_key(state));
    if props.get("enabled").copied().unwrap_or("true") != "true" { return false; }
    let facing = local_dispense_facing(table, state);
    let mut changed = false;
    let mut hopper_slots = local_take_container(chests, pos, 5);
    // 1) 向 facing 容器推出：每次只移动 1 个，槽 0..5 顺序取第一个能放下的。
    let target = [pos[0] + facing[0], pos[1] + facing[1], pos[2] + facing[2]];
    let target_state = world.block_state(target[0], target[1], target[2]);
    if open != Some(target) && open != Some(pos) {
        if let Some(size) = local_container_size(table, target_state) {
            let mut target_slots = local_take_container(chests, target, size);
            for slot in hopper_slots.iter_mut() {
                let Some(stack) = slot.as_ref() else { continue; };
                if stack.count <= 0 { continue; }
                let mut one = stack.clone();
                one.count = 1;
                if local_container_move(&mut target_slots, one, 1) == 1 {
                    if let Some(s) = slot {
                        s.count -= 1;
                        if s.count <= 0 { *slot = None; }
                    }
                    changed = true;
                    break;
                }
            }
            local_put_container(chests, target, target_slots);
        } else if facing == [0, -1, 0] {
            // 26.4 ComposterBlock.InputContainer：只能从上方（漏斗朝下）放入，level < 7，每层消耗 1 个可堆肥物品。
            if let Some(level) = crate::composter::level(table, target_state) {
                if level < crate::composter::MAX_LEVEL {
                    for slot in hopper_slots.iter_mut() {
                        let Some(stack) = slot.as_ref() else { continue; };
                        if stack.count <= 0 || crate::composter::compost_chance(&stack.item).is_none() { continue; }
                        let item = stack.item.clone();
                        let mut changes = Vec::new();
                        if crate::composter::fill(world, table, target, &item, rng, &mut changes).is_some() {
                            if let Some(s) = slot {
                                s.count -= 1;
                                if s.count <= 0 { *slot = None; }
                            }
                            for &(x, y, z, state) in &changes {
                                record_edit(edits, x, y, z, state);
                            }
                            if !changes.is_empty() {
                                let _ = local_redstone_refresh(world, table, solid_states, edits, &[(target[0], target[1], target[2])]);
                            }
                            changed = true;
                            break;
                        }
                    }
                }
            }
        }
    }
    // 2) 自身仍有空间时从上方容器/掉落物吸入 1 个物品（或一整堆）。
    let has_space = hopper_slots.iter().any(|s| match s { None => true, Some(x) => x.count < 64 });
    if has_space && open != Some(pos) {
        let mut sucked = false;
        let above = [pos[0], pos[1] + 1, pos[2]];
        let above_state = world.block_state(above[0], above[1], above[2]);
        if let Some(size) = local_container_size(table, above_state) {
            if open != Some(above) {
                let mut source_slots = local_take_container(chests, above, size);
                for slot in source_slots.iter_mut() {
                    let Some(stack) = slot.clone() else { continue; };
                    let want = stack.count.min(1);
                    if want <= 0 { continue; }
                    let mut one = stack.clone();
                    one.count = want;
                    if local_container_move(&mut hopper_slots, one, 1) >= 1 {
                        if let Some(s) = slot {
                            s.count -= want;
                            if s.count <= 0 { *slot = None; }
                        }
                        sucked = true;
                        changed = true;
                        break;
                    }
                }
                local_put_container(chests, above, source_slots);
            }
        } else if let Some(level) = crate::composter::level(table, above_state) {
            // 26.4 ComposterBlock.OutputContainer：只有 ready(8) 可从下方抽取 1 个骨粉；低等级堆肥桶阻挡掉落物吸取。
            if level == crate::composter::READY_LEVEL && open != Some(above) {
                let mut trial = hopper_slots.clone();
                let meal = LocalStack { item: "minecraft:bone_meal".into(), state: 0, count: 1, ..Default::default() };
                if local_container_move(&mut trial, meal, 1) == 1 {
                    let mut changes = Vec::new();
                    if crate::composter::extract(world, table, above, &mut changes) {
                        hopper_slots = trial;
                        for &(x, y, z, state) in &changes {
                            record_edit(edits, x, y, z, state);
                        }
                        let _ = local_redstone_refresh(world, table, solid_states, edits, &[(above[0], above[1], above[2])]);
                        changed = true;
                    }
                }
            }
        } else {
            // 上方没有容器时，只要上方方块不是实心（Hopper.SUCK_AABB 区域）就吸取掉落物。
            let blocked = above_state != 0 && *solid_states.get(above_state as usize).unwrap_or(&false);
            if !blocked {
                let min = [pos[0] as f64, pos[1] as f64 + 11.0 / 16.0, pos[2] as f64];
                let max = [pos[0] as f64 + 1.0, pos[1] as f64 + 2.0, pos[2] as f64 + 1.0];
                let mut ids: Vec<i32> = drops.entities.keys().copied().collect();
                ids.sort_unstable();
                for id in ids {
                    let candidate = {
                        let Some(entity) = drops.entities.get(&id) else { continue; };
                        let Some((item_id, count)) = entity.item else { continue; };
                        if count <= 0 { continue; }
                        let p = entity.pos;
                        let overlaps = p[0] + 0.125 >= min[0] && p[0] - 0.125 <= max[0]
                            && p[2] + 0.125 >= min[2] && p[2] - 0.125 <= max[2]
                            && p[1] + 0.25 >= min[1] && p[1] <= max[1];
                        if !overlaps { continue; }
                        let Some(meta) = drops.meta.get(&id) else { continue; };
                        let Some(name) = xycl_game::builtin::item_name(item_id) else { continue; };
                        (LocalStack { item: name.to_string(), state: meta.state, count, damage: meta.damage, components: meta.components.clone() }, count)
                    };
                    let (stack, count) = candidate;
                    let moved = local_container_move(&mut hopper_slots, stack, count);
                    if moved > 0 {
                        if moved >= count {
                            drops.remove(id);
                        } else if let Some(entity) = drops.entities.get_mut(&id) {
                            if let Some((item_id, _)) = entity.item { entity.item = Some((item_id, count - moved)); }
                        }
                        sucked = true;
                        changed = true;
                        break;
                    }
                }
            }
        }
        let _ = sucked;
    }
    local_put_container(chests, pos, hopper_slots);
    changed
}

fn local_tnt_prime(tnts: &mut Vec<LocalTntSave>, pos: [f64; 3], velocity: [f64; 3], fuse: f64) {
    if !pos.iter().all(|v| v.is_finite()) || !velocity.iter().all(|v| v.is_finite()) || !fuse.is_finite() {
        return;
    }
    tnts.push(LocalTntSave { pos, velocity, fuse: fuse.clamp(1.0, LOCAL_TNT_FUSE) });
}

/// 推进已点燃的 TNT：引信按刻递减，速度受重力与空气阻力影响，落到实心方块表面停住。
/// 返回本帧引信结束的 TNT 位置（由调用方执行爆炸）。
fn local_tnt_tick(
    tnts: &mut Vec<LocalTntSave>,
    dt: f64,
    solid: &dyn Fn(i32, i32, i32) -> bool,
) -> Vec<[f64; 3]> {
    let dt = dt.clamp(0.0, 0.1);
    let mut exploded = Vec::new();
    let drag = 0.98f64.powf(dt * 20.0);
    let mut i = 0;
    while i < tnts.len() {
        let t = &mut tnts[i];
        t.fuse -= dt * 20.0;
        if t.fuse <= 0.0 {
            exploded.push(t.pos);
            tnts.swap_remove(i);
            continue;
        }
        t.velocity[1] -= 16.0 * dt;
        t.pos[0] += t.velocity[0] * dt;
        t.pos[1] += t.velocity[1] * dt;
        t.pos[2] += t.velocity[2] * dt;
        if t.velocity[1] < 0.0 {
            let bx = t.pos[0].floor() as i32;
            let bz = t.pos[2].floor() as i32;
            let by = (t.pos[1] - 0.001).floor() as i32;
            if solid(bx, by, bz) {
                t.pos[1] = (by + 1) as f64;
                t.velocity = [t.velocity[0] * 0.7, 0.0, t.velocity[2] * 0.7];
            }
        }
        t.velocity = [t.velocity[0] * drag, t.velocity[1] * drag, t.velocity[2] * drag];
        i += 1;
    }
    exploded
}

/// 26.4 爆炸对实体伤害随距离衰减：`radius = power * 2`，`e = 1 - distance/radius`，
/// `damage = (e*e + e) / 2 * 7 * radius + 1`（未计算遮挡暴露比例）。
fn local_tnt_damage(distance: f64, power: f32) -> f32 {
    let radius = power as f64 * 2.0;
    if !distance.is_finite() || radius <= 0.0 || distance >= radius {
        return 0.0;
    }
    let e = 1.0 - distance / radius;
    ((e * e + e) / 2.0 * 7.0 * radius + 1.0) as f32
}

/// 单机爆炸简化的不可破坏方块：基岩类、高爆抗方块与流体。
fn local_tnt_block_protected(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "bedrock" | "barrier" | "structure_void" | "structure_block" | "jigsaw"
            | "command_block" | "repeating_command_block" | "chain_command_block"
            | "obsidian" | "crying_obsidian" | "respawn_anchor" | "enchanting_table"
            | "ender_chest" | "anvil" | "chipped_anvil" | "damaged_anvil" | "end_portal"
            | "end_portal_frame" | "end_gateway" | "nether_portal" | "reinforced_deepslate"
            | "light" | "water" | "lava"
    )
}

/// 单机 TNT 爆炸：破坏半径 6 内除保护方块外的方块（不掉落物品），范围内的 TNT 转为短引信已点燃 TNT。
/// 返回被破坏的方块数量。
fn local_tnt_explode_blocks(
    world: &mut xycl_game::world::World,
    table: &xycl_render::blockstate::BlockStateTable,
    solids: &[bool],
    edits: &mut Vec<[i64; 4]>,
    tnts: &mut Vec<LocalTntSave>,
    center: [f64; 3],
    power: f32,
    rng: &mut u64,
) -> usize {
    let radius = (power as f64 * 1.5).min(LOCAL_TNT_BLOCK_RADIUS).max(0.0);
    let cx = center[0].floor() as i32;
    let cy = center[1].floor() as i32;
    let cz = center[2].floor() as i32;
    let r = radius.ceil() as i32;
    let mut destroyed = 0usize;
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut chunks: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
    for x in cx - r..=cx + r {
        for y in (cy - r..=cy + r).filter(|y| (-64..=319).contains(y)) {
            for z in cz - r..=cz + r {
                let dx = x as f64 + 0.5 - center[0];
                let dy = y as f64 + 0.5 - center[1];
                let dz = z as f64 + 0.5 - center[2];
                if (dx * dx + dy * dy + dz * dz).sqrt() > radius {
                    continue;
                }
                let state = world.block_state(x, y, z);
                if state == 0 {
                    continue;
                }
                let Some(name) = table.block_name(state) else { continue; };
                if local_tnt_block_protected(name) {
                    continue;
                }
                if name == "minecraft:tnt" {
                    if world.set_block_state(x, y, z, 0) {
                        changes.push((x, y, z, 0));
                        chunks.insert((x >> 4, z >> 4));
                        local_tnt_prime(tnts, [x as f64 + 0.5, y as f64, z as f64 + 0.5], [0.0, 4.0, 0.0], local_tnt_short_fuse(rng));
                    }
                    continue;
                }
                if world.set_block_state(x, y, z, 0) {
                    changes.push((x, y, z, 0));
                    chunks.insert((x >> 4, z >> 4));
                    destroyed += 1;
                }
            }
        }
    }
    merge_local_edits(edits, &changes);
    for (cx, cz) in chunks {
        xycl_game::light::relight_region(world, cx, cz, 1, &|state| local_light_props(state, table, solids));
    }
    let seeds: Vec<(i32, i32, i32)> = changes.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
    let _ = local_redstone_refresh(world, table, solids, edits, &seeds);
    destroyed
}

/// 单机生物击杀经验（原版近似值：小动物 1、常见敌对生物 5、其余 3）。
fn local_mob_xp(short: &str) -> i64 {
    match short {
        "chicken" | "rabbit" | "parrot" => 1,
        "zombie" | "husk" | "drowned" | "skeleton" | "spider" | "creeper" => 5,
        _ => 3,
    }
}
fn local_drop_inventory(inventory: &mut LocalInventory, drops: &mut xycl_game::drops::LocalDrops, pos: [f64; 3]) {
    let mut index = 0usize;
    let mut drop_stack = |stack: LocalStack, index: usize, drops: &mut xycl_game::drops::LocalDrops| {
        if stack.count <= 0 || stack.item.is_empty() {
            return;
        }
        let angle = index as f64 * 2.399_963_229_728_653;
        let speed = 0.9 + (index % 5) as f64 * 0.15;
        let velocity = [angle.cos() * speed, 1.4 + (index % 3) as f64 * 0.25, angle.sin() * speed];
        drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage.max(0), stack.components.clone(), [pos[0], pos[1] + 0.8, pos[2]], velocity);
    };
    for slot in inventory.slots.iter_mut() {
        if let Some(stack) = slot.take() {
            drop_stack(stack, index, drops);
            index += 1;
        }
    }
    if let Some(stack) = inventory.cursor.take() {
        drop_stack(stack, index, drops);
    }
}

/// 单机快捷栏丢弃：all=false 丢一个，all=true 丢掉整组。返回丢出的物品与数量。
fn local_drop_held(
    inventory: &mut LocalInventory,
    drops: &mut xycl_game::drops::LocalDrops,
    hotbar: i32,
    yaw: f64,
    pitch: f64,
    pos: [f64; 3],
    all: bool,
) -> Option<(String, i32)> {
    if !(0..9).contains(&hotbar) {
        return None;
    }
    let index = 36 + hotbar as usize;
    let dropped = {
        let cell = inventory.slots.get_mut(index)?;
        let stack = cell.as_mut()?;
        if stack.count <= 0 || stack.item.is_empty() {
            return None;
        }
        let take = if all { stack.count } else { 1 };
        stack.count -= take;
        let empty = stack.count <= 0;
        let dropped = LocalStack { item: stack.item.clone(), state: stack.state, count: take, damage: stack.damage, components: stack.components.clone() };
        if empty {
            *cell = None;
        }
        dropped
    };
    let yaw = yaw.to_radians();
    let pitch = pitch.to_radians();
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let origin = [pos[0], pos[1] + xycl_game::player::EYE_HEIGHT - 0.3, pos[2]];
    let velocity = [dir[0] * 0.3, dir[1] * 0.3 + 0.1, dir[2] * 0.3];
    drops.spawn_with_components(&dropped.item, dropped.state, dropped.count, dropped.damage.max(0), dropped.components.clone(), origin, velocity);
    Some((dropped.item, dropped.count))
}

/// 从打开中的站台/合成界面取出仍属于玩家的输入物品并关闭界面（不含箱子）。
fn local_take_open_container_stacks(inventory: &mut LocalInventory) -> Vec<LocalStack> {
    let mut stacks: Vec<LocalStack> = Vec::new();
    if let Some(table) = inventory.table.take() {
        stacks.extend(table.into_iter().skip(1).flatten());
    }
    if let Some(furnace) = inventory.furnace.take() {
        stacks.extend(furnace.into_iter().flatten());
        inventory.furnace_burn = 0;
        inventory.furnace_burn_total = 0;
        inventory.furnace_cook = 0;
        inventory.furnace_cook_total = 0;
    }
    if let Some(stonecutter) = inventory.stonecutter.take() {
        stacks.extend(stonecutter.into_iter().enumerate().filter(|(i, _)| *i != 1).flat_map(|(_, s)| s));
        inventory.stonecutter_list.clear();
        inventory.stonecutter_selected = -1;
        inventory.stonecutter_input = None;
    }
    if let Some(smithing) = inventory.smithing.take() {
        stacks.extend(smithing.into_iter().take(3).flatten());
    }
    if let Some(crafter) = inventory.crafter.take() {
        stacks.extend(crafter.into_iter().take(9).flatten());
    }
    if let Some(anvil) = inventory.anvil.take() {
        stacks.extend(anvil.into_iter().take(2).flatten());
        inventory.anvil_name.clear();
        inventory.anvil_renamed = false;
        inventory.anvil_uses_right = 0;
    }
    if let Some(enchanting) = inventory.enchanting.take() {
        stacks.extend(enchanting.into_iter().flatten());
        inventory.enchanting_costs = [0; 3];
        inventory.enchanting_power = 0;
    }
    if let Some(grindstone) = inventory.grindstone.take() {
        stacks.extend(grindstone.into_iter().take(2).flatten());
    }
    if let Some(brewing) = inventory.brewing.take() {
        stacks.extend(brewing.into_iter().take(5).flatten());
        inventory.brew_time = 0;
        inventory.brew_total = 0;
        inventory.brew_fuel = 0;
        inventory.brew_fuel_total = 0;
        inventory.brew_ingredient = None;
    }
    if let Some(beacon) = inventory.beacon.take() {
        stacks.extend(beacon.into_iter().flatten());
    }
    if let Some(loom_screen) = inventory.loom.take() {
        stacks.extend(loom_screen.into_iter().take(3).flatten());
    }
    if let Some(cartography) = inventory.cartography.take() {
        stacks.extend(cartography.into_iter().take(2).flatten());
    }
    stacks
}

fn local_spawn_death_stack(drops: &mut xycl_game::drops::LocalDrops, stack: &LocalStack, index: usize, pos: [f64; 3]) {
    if stack.count <= 0 || stack.item.is_empty() { return; }
    let angle = index as f64 * 2.399_963_229_728_653;
    let speed = 0.9 + (index % 5) as f64 * 0.15;
    let velocity = [angle.cos() * speed, 1.4 + (index % 3) as f64 * 0.25, angle.sin() * speed];
    drops.spawn_with_components(&stack.item, stack.state, stack.count, stack.damage.max(0), stack.components.clone(), [pos[0], pos[1] + 0.8, pos[2]], velocity);
}

/// 死亡时把打开中的箱子/站台内物品也散落到死亡位置（跳过得出的合成结果格），并关闭界面。
fn local_drop_open_containers(inventory: &mut LocalInventory, drops: &mut xycl_game::drops::LocalDrops, pos: [f64; 3], ender_chest: &mut Vec<Option<LocalStack>>) -> bool {
    let mut stacks: Vec<LocalStack> = Vec::new();
    let mut chest_was_open = false;
    if let Some(chest) = inventory.chest.take() {
        if inventory.chest_title == "container.enderchest" {
            *ender_chest = chest;
        } else {
            chest_was_open = true;
            stacks.extend(chest.into_iter().flatten());
        }
    }
    stacks.extend(local_take_open_container_stacks(inventory));
    for (offset, stack) in stacks.into_iter().enumerate() {
        local_spawn_death_stack(drops, &stack, 47 + offset, pos);
    }
    chest_was_open
}

/// 死亡掉落：keep_inventory 为 false 时按原版散落全部物品；为 true 时保留背包，
/// 关闭打开的站台并把其输入物品放回背包，箱子内容留在箱子里。
fn local_apply_death_drops(
    inventory: &mut LocalInventory,
    drops: &mut xycl_game::drops::LocalDrops,
    pos: [f64; 3],
    gamerules: &LocalGamerules,
    open_chest_pos: &mut Option<[i32; 3]>,
    local_chests: &mut std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>>,
    ender_chest: &mut Vec<Option<LocalStack>>,
) {
    if !gamerules.keep_inventory {
        local_drop_inventory(inventory, drops, pos);
        if local_drop_open_containers(inventory, drops, pos, ender_chest) {
            if let Some(chest_pos) = open_chest_pos.take() {
                local_chests.remove(&chest_pos);
            }
        }
        return;
    }
    if inventory.chest_open() {
        if let Some(chest_pos) = open_chest_pos.take() {
            if let Some(contents) = inventory.take_chest() {
                local_chests.insert(chest_pos, contents);
            }
        } else if let Some(contents) = inventory.take_chest() {
            *ender_chest = contents;
        }
    }
    let stacks = local_take_open_container_stacks(inventory);
    let mut index = 0usize;
    for stack in stacks {
        if stack.count <= 0 || stack.item.is_empty() { continue; }
        let left = inventory.add_stack(&stack);
        if left > 0 {
            let mut rest = stack;
            rest.count = left;
            local_spawn_death_stack(drops, &rest, 47 + index, pos);
            index += 1;
        }
    }
}
fn local_drops_snapshot(drops: &xycl_game::drops::LocalDrops) -> Vec<LocalDropSave> {
    let mut ids: Vec<i32> = drops.entities.keys().copied().collect();
    ids.sort_unstable();
    ids.into_iter().filter_map(|id| {
        let e = drops.entities.get(&id)?;
        let meta = drops.meta.get(&id)?;
        let (item_id, count) = e.item?;
        if count <= 0 {
            return None;
        }
        let item = xycl_game::builtin::item_name(item_id)?.to_string();
        Some(LocalDropSave {
            item,
            state: meta.state as i64,
            count: count as i64,
            damage: meta.damage.max(0) as i64,
            components: meta.components.clone(),
            pos: e.pos,
            velocity: e.velocity,
            age: meta.age,
            pickup_delay: meta.pickup_delay,
        })
    }).collect()
}

fn local_drops_from_save(saved: &[LocalDropSave]) -> xycl_game::drops::LocalDrops {
    let mut drops = xycl_game::drops::LocalDrops::new();
    for d in saved {
        let count = d.count.clamp(1, i32::MAX as i64) as i32;
        let damage = d.damage.clamp(0, i32::MAX as i64) as i32;
        let id = drops.spawn_with_components(&d.item, d.state.max(0) as u32, count, damage, d.components.clone(), d.pos, d.velocity);
        if let Some(meta) = drops.meta.get_mut(&id) {
            meta.age = if d.age.is_finite() { d.age.clamp(0.0, 299.0) } else { 0.0 };
            meta.pickup_delay = if d.pickup_delay.is_finite() { d.pickup_delay.clamp(0.0, 5.0) } else { 0.0 };
        }
    }
    drops
}

/// 把单机生物实体转换为存档条目（按 id 排序，跳过非有限坐标/朝向）。
fn local_mobs_snapshot(entities: &std::collections::HashMap<i32, xycl_game::Entity>, summoned: &std::collections::HashSet<i32>, health: &std::collections::HashMap<i32, f32>) -> Vec<LocalMobSave> {
    let mut ids: Vec<i32> = entities.keys().copied().collect();
    ids.sort_unstable();
    ids.into_iter().filter_map(|id| {
        let e = entities.get(&id)?;
        if !e.pos.iter().all(|v| v.is_finite()) || !e.yaw.is_finite() { return None; }
        let max = xycl_game::mobs::mob_max_health(e.kind);
        let hp = health.get(&id).copied().filter(|h| h.is_finite() && *h > 0.0).map(|h| h.min(max)).unwrap_or(max);
        Some(LocalMobSave { kind: e.kind, pos: e.pos, yaw: e.yaw, summoned: summoned.contains(&id), health: hp })
    }).collect()
}

/// 从存档恢复单机生物实体；返回的 id 与存档 id 无关，/summon 召唤的敌对生物重新登记以免被白天清场。
fn local_mobs_restore(mobs: &mut xycl_game::mobs::LocalMobs, saved: &[LocalMobSave], summoned: &mut std::collections::HashSet<i32>) {
    for s in saved {
        if !s.pos.iter().all(|v| v.is_finite()) || !s.yaw.is_finite() { continue; }
        if xycl_game::builtin::entity_type_name(s.kind as u32).is_none() { continue; }
        let pos = [s.pos[0].clamp(-2.999e7, 2.999e7), s.pos[1].clamp(-64.0, 320.0), s.pos[2].clamp(-2.999e7, 2.999e7)];
        let id = mobs.spawn_at(s.kind, pos);
        if let Some(e) = mobs.entities.get_mut(&id) {
            e.yaw = s.yaw;
            e.goal_yaw = s.yaw;
            e.head_yaw = s.yaw;
            e.goal_head_yaw = s.yaw;
        }
        if s.health.is_finite() && s.health > 0.0 {
            mobs.health.insert(id, s.health.min(xycl_game::mobs::mob_max_health(s.kind)));
        }
        if s.summoned { summoned.insert(id); }
    }
}

fn save_local_world(path: &std::path::Path, player: &xycl_game::Player, yaw: f32, pitch: f32, edits: &[[i64; 4]], inventory: &[LocalSaveStack], chests: &[LocalChestSave], food: i32, health: f32, day_time: f64, creative: bool, drops: &[LocalDropSave], weather: &LocalWeatherSave, spawn: Option<[f64; 3]>, xp: i64, mobs: &[LocalMobSave], enchant_seed: i64, effects: &[(String, i32, i32)], absorption: f32, tnts: &[LocalTntSave], gamerules: &LocalGamerules, maps: &[maps::LocalMap], campfires: &[LocalCampfireSave], ender_chest: &[LocalSaveStack], jukeboxes: &[LocalJukeboxSave], lecterns: &[LocalLecternSave], notes: &[LocalNoteSave], shelves: &[LocalShelfSave], signs: &[signs::LocalSignSave]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out = LocalSave {
        player: [player.position[0], player.position[1], player.position[2], yaw as f64, pitch as f64],
        blocks: edits.to_vec(),
        inventory: inventory.to_vec(),
        chests: chests.to_vec(),
        food: food.clamp(0, 20),
        health: if health.is_finite() { health.clamp(1.0, 20.0) } else { 20.0 },
        day_time: if day_time.is_finite() { day_time.rem_euclid(24000.0) } else { 6000.0 },
        creative,
        drops: drops.to_vec(),
        weather: weather.clone(),
        spawn: spawn.map(|p| [p[0].clamp(-2.999e7, 2.999e7), p[1].clamp(-64.0, 320.0), p[2].clamp(-2.999e7, 2.999e7)]),
        xp: xp.max(0),
        mobs: mobs.to_vec(),
        enchant_seed: enchant_seed.max(0),
        effects: effects.to_vec(),
        absorption: if absorption.is_finite() { absorption.clamp(0.0, 2048.0) } else { 0.0 },
        tnts: tnts.to_vec(),
        gamerules: gamerules.clone(),
        maps: maps.to_vec(),
        campfires: campfires.to_vec(),
        ender_chest: ender_chest.to_vec(),
        jukeboxes: jukeboxes.to_vec(),
        lecterns: lecterns.to_vec(),
        notes: notes.to_vec(),
        shelves: shelves.to_vec(),
        signs: signs.to_vec(),
    };
    if let Ok(text) = serde_json::to_string(&out) {
        let _ = std::fs::write(path, text);
    }
}

/// 在指定 CAMetalLayer 上启动原生游戏会话。返回 {"ok":true} 或 {"ok":false,"error":"..."}。
#[no_mangle]
pub extern "C" fn xycl_game_start(layer: *mut c_void, width: u32, height: u32, request_path: *const c_char) -> *mut c_char {
    if layer.is_null() || request_path.is_null() {
        return cstring(serde_json::json!({"ok":false,"error":"invalid arguments"}).to_string());
    }
    if ACTIVE.load(Ordering::SeqCst) {
        if RUNNING.load(Ordering::SeqCst) {
            return cstring(serde_json::json!({"ok":false,"error":"游戏已在运行"}).to_string());
        }
        // A previous session was just stopped: wait briefly for its thread to exit so
        // relaunching right after leaving the game does not fail spuriously.
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        while ACTIVE.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return cstring(serde_json::json!({"ok":false,"error":"游戏正在退出，请稍后再试"}).to_string());
    }
    let request_path = unsafe { CStr::from_ptr(request_path) }.to_string_lossy().to_string();
    let request = match parse_request(&request_path) {
        Ok(v) => v,
        Err(e) => {
            ACTIVE.store(false, Ordering::SeqCst);
            return cstring(serde_json::json!({"ok":false,"error":e}).to_string());
        }
    };
    if let Ok(mut queue) = CHAT_QUEUE.lock() { queue.clear(); }
    if let Ok(mut slot) = SLOT_QUEUE.lock() { *slot = None; }
    if let Ok(mut clicks) = CLICK_QUEUE.lock() { clicks.clear(); }
    if let Ok(mut queue) = CONTAINER_QUEUE.lock() { queue.clear(); }
    if let Ok(mut queue) = RECIPE_QUEUE.lock() { queue.clear(); }
    if let Ok(mut cache) = RECIPE_CACHE.lock() { cache.clear(); }
    if let Ok(mut cache) = STONECUTTER_CACHE.lock() { cache.clear(); }
    if let Ok(mut cache) = LOOM_CACHE.lock() { cache.clear(); }
    if let Ok(mut queue) = TRADE_QUEUE.lock() { queue.clear(); }
    if let Ok(mut cache) = TRADE_CACHE.lock() { cache.clear(); }
    if let Ok(mut queue) = ADVANCEMENT_QUEUE.lock() { queue.clear(); }
    if let Ok(mut cache) = ADVANCEMENT_CACHE.lock() { cache.clear(); }
    if let Ok(mut cache) = MAP_CACHE.lock() { cache.clear(); }
    if let Ok(mut queue) = DIALOG_QUEUE.lock() { queue.clear(); }
    if let Ok(mut cache) = DIALOG_CACHE.lock() { cache.clear(); }
    if let Ok(mut queue) = COMMAND_QUEUE.lock() { *queue = None; }
    if let Ok(mut cache) = COMMAND_CACHE.lock() { cache.clear(); }
    COMMAND_REQUEST_ID.store(1, Ordering::SeqCst);
    CLOSE_SCREEN.store(false, Ordering::SeqCst);
    DROP_REQUEST.store(0, Ordering::SeqCst);
    if let Ok(mut input) = ACTION_INPUT.lock() { *input = (false, false, false, false); }
    status_with(|s| {
        s.error = None; s.connected = false; s.chunks = 0; s.meshed = 0; s.frames = 0; s.blocks = 0;
        s.uses = 0; s.destroyed = 0; s.health = 20.0; s.food = 20; s.held_slot = 0;
        s.exp_level = 0; s.exp_progress = 0.0; s.chat.clear();
        s.title.clear(); s.subtitle.clear(); s.action_bar.clear();
        s.boss_bars.clear();
        s.dead = false; s.death_message.clear();
        s.raining = false; s.rain_level = 0.0; s.thunder_level = 0.0;
        s.air_supply = 300.0; s.burning = false; s.blocking = false; s.absorption = 0.0; s.use_charge = 0.0;
        s.hotbar.clear();
        s.screen = None; s.cursor = None;
        s.sounds.clear();
        s.tab_header.clear(); s.tab_footer.clear();
        s.tab_players.clear(); s.sidebar = None;
        s.effects.clear(); s.cooldowns.clear();
        s.recipe_book = [(false, false); 4]; s.recipe_count = 0; s.recipe_revision = 0; s.recipe_list_revision = 0;
        s.trades_available = false; s.trade_container = -1; s.trade_count = 0; s.trade_revision = 0;
        s.advancement_count = 0; s.advancement_completed = 0; s.advancement_revision = 0;
        s.advancement_toasts = false; s.advancement_tab = None;
        s.held_map = -1; s.map_revision = 0;
        s.dialog_visible = false; s.dialog_revision = 0;
        s.command_suggestions_revision = 0; s.command_suggestion_id = 0;
        s.command_suggestion_start = 0; s.command_suggestion_length = 0; s.command_suggestion_count = 0;
    });
    RUNNING.store(true, Ordering::SeqCst);
    let layer = Layer(layer);
    let spawned = std::thread::Builder::new().name("xycl-game".into()).spawn(move || {
        let mut current = request;
        let outcome = loop {
            let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_game(layer, width, height, current.clone())));
            match attempt {
                // The server asked us to reconnect elsewhere (Transfer packet): keep the same
                // session and engine thread, just point the connect address at the new host.
                Ok(Err(e)) if e.starts_with("XYCL_TRANSFER ") => {
                    let mut parts = e.split_whitespace();
                    let _ = parts.next();
                    let host = parts.next().unwrap_or("");
                    let port: i32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(25565);
                    let Some(addr) = transfer_address(host, port) else {
                        break Ok(Err("服务器转移地址无效".to_string()));
                    };
                    log_line(&format!("transferring to {addr}"));
                    current.server = addr;
                    status_with(|s| { s.connected = false; s.chunks = 0; s.meshed = 0; s.error = None; });
                    continue;
                }
                other => break other,
            }
        };
        match outcome {
            Ok(Ok(())) => log_line("game loop exited"),
            Ok(Err(e)) => { log_line(&format!("game stopped with error: {e}")); set_error(e); }
            Err(payload) => { let msg = format!("引擎线程崩溃: {}", panic_message(&payload)); log_line(&msg); set_error(msg); }
        }
        RUNNING.store(false, Ordering::SeqCst);
        ACTIVE.store(false, Ordering::SeqCst);
    });
    if let Err(e) = spawned {
        RUNNING.store(false, Ordering::SeqCst);
        ACTIVE.store(false, Ordering::SeqCst);
        return cstring(serde_json::json!({"ok":false,"error":format!("无法启动游戏线程: {e}")}).to_string());
    }
    cstring(serde_json::json!({"ok":true}).to_string())
}

/// 请求停止游戏会话（线程会在当前帧结束后退出）。
#[no_mangle]
pub extern "C" fn xycl_game_stop() {
    RUNNING.store(false, Ordering::SeqCst);
}

fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// 查询会话状态：{"running":bool,"error":string|null,"connected":bool,"chunks":n,"meshed":n,"frames":n}。
#[no_mangle]
pub extern "C" fn xycl_game_status() -> *mut c_char {
    let (error, connected, chunks, meshed, frames, blocks, uses, destroyed, health, food, held_slot, exp_level, exp_progress, chat, dead, death_message) = match STATUS.lock() {
        Ok(s) => (s.error.clone(), s.connected, s.chunks, s.meshed, s.frames, s.blocks, s.uses, s.destroyed,
                  s.health, s.food, s.held_slot, s.exp_level, s.exp_progress, s.chat.clone(), s.dead, s.death_message.clone()),
        Err(_) => (Some("status unavailable".into()), false, 0, 0, 0, 0, 0, 0, 20.0, 20, 0, 0, 0.0, Vec::new(), false, String::new()),
    };
    let hotbar: Vec<serde_json::Value> = STATUS.lock().map(|s| s.hotbar.iter().map(|(slot, id, name, count)| serde_json::json!({"slot": slot, "id": id, "name": name, "count": count})).collect()).unwrap_or_default();
    let (screen, cursor) = STATUS.lock().map(|s| (s.screen.clone(), s.cursor.clone())).unwrap_or((None, None));
    let screen_json: Option<serde_json::Value> = screen.map(|sc| {
        let slots: Vec<serde_json::Value> = sc.slots.iter().map(|(slot, id, name, count)| serde_json::json!({"slot": slot, "id": id, "name": name, "count": count})).collect();
        container_screen_json(&sc, slots)
    });
    let cursor_json: Option<serde_json::Value> = cursor.map(|(id, name, count)| serde_json::json!({"id": id, "name": name, "count": count}));
    let sounds: Vec<serde_json::Value> = STATUS.lock().map(|mut s| s.sounds.drain(..).map(|pb| serde_json::json!({
        "path": pb.path, "volume": pb.volume, "pitch": pb.pitch, "x": pb.pos[0], "y": pb.pos[1], "z": pb.pos[2]
    })).collect()).unwrap_or_default();
    let (title, subtitle, action_bar) = STATUS.lock().map(|s| (s.title.clone(), s.subtitle.clone(), s.action_bar.clone())).unwrap_or_default();
    let boss_bars: Vec<serde_json::Value> = STATUS.lock().map(|s| s.boss_bars.iter().map(|(name, progress, color)| serde_json::json!({"name": name, "progress": progress, "color": color})).collect()).unwrap_or_default();
    let (raining, rain_level, thunder_level) = STATUS.lock().map(|s| (s.raining, s.rain_level, s.thunder_level)).unwrap_or((false, 0.0, 0.0));
    let (air_supply, burning, blocking, absorption, use_charge) = STATUS.lock().map(|s| (s.air_supply, s.burning, s.blocking, s.absorption, s.use_charge)).unwrap_or((300.0, false, false, 0.0, 0.0));
    let (effects, cooldowns) = STATUS.lock().map(|s| (s.effects.clone(), s.cooldowns.clone())).unwrap_or_default();
    let effects_json: Vec<serde_json::Value> = effects.iter().map(|(name, amplifier, duration)| serde_json::json!({"name": name, "amplifier": amplifier, "duration": duration})).collect();
    let cooldowns_json: Vec<serde_json::Value> = cooldowns.iter().map(|(group, ticks)| serde_json::json!({"group": group, "ticks": ticks})).collect();
    let (sign_editor, sign_lines, open_book, difficulty, difficulty_locked, in_combat, simulation_distance, title_times, camera_entity, server_motd, spawn_position) = STATUS.lock().map(|s| (s.sign_editor, s.sign_lines.clone(), s.open_book, s.difficulty, s.difficulty_locked, s.in_combat, s.simulation_distance, s.title_times, s.camera_entity, s.server_motd.clone(), s.spawn_position)).unwrap_or((None, Default::default(), None, 2, false, false, 10, [20, 60, 20], None, String::new(), None));
    let sign_editor_json: Option<serde_json::Value> = sign_editor.map(|(pos, front)| serde_json::json!({"x": pos[0], "y": pos[1], "z": pos[2], "front": front, "lines": sign_lines}));
    let spawn_position_json: Option<serde_json::Value> = spawn_position.map(|(pos, yaw, pitch)| serde_json::json!({"x": pos[0], "y": pos[1], "z": pos[2], "yaw": yaw, "pitch": pitch}));
    let (recipe_book, recipe_count, recipe_revision, recipe_list_revision) = STATUS.lock().map(|s| (s.recipe_book, s.recipe_count, s.recipe_revision, s.recipe_list_revision)).unwrap_or(([(false, false); 4], 0, 0, 0));
    let recipe_open: Vec<bool> = recipe_book.iter().map(|(open, _)| *open).collect();
    let recipe_filtering: Vec<bool> = recipe_book.iter().map(|(_, filtering)| *filtering).collect();
    let (trades_available, trade_container, trade_count, trade_revision) = STATUS.lock().map(|s| (s.trades_available, s.trade_container, s.trade_count, s.trade_revision)).unwrap_or((false, -1, 0, 0));
    let (advancement_count, advancement_completed, advancement_revision, advancement_toasts, advancement_tab) = STATUS.lock().map(|s| (s.advancement_count, s.advancement_completed, s.advancement_revision, s.advancement_toasts, s.advancement_tab.clone())).unwrap_or((0, 0, 0, false, None));
    let (held_map, map_revision) = STATUS.lock().map(|s| (s.held_map, s.map_revision)).unwrap_or((-1, 0));
    let (dialog_visible, dialog_revision) = STATUS.lock().map(|s| (s.dialog_visible, s.dialog_revision)).unwrap_or((false, 0));
    let (command_suggestions_revision, command_suggestion_id, command_suggestion_start, command_suggestion_length, command_suggestion_count) = STATUS.lock().map(|s| (s.command_suggestions_revision, s.command_suggestion_id, s.command_suggestion_start, s.command_suggestion_length, s.command_suggestion_count)).unwrap_or((0, 0, 0, 0, 0));
    let (tab_header, tab_footer, tab_players, sidebar) = STATUS.lock().map(|s| (s.tab_header.clone(), s.tab_footer.clone(), s.tab_players.clone(), s.sidebar.clone())).unwrap_or_default();
    let tab_json: Vec<serde_json::Value> = tab_players.iter().map(|(name, latency, color)| serde_json::json!({"name": name, "latency": latency, "color": color})).collect();
    let sidebar_json: Option<serde_json::Value> = sidebar.map(|(title, rows)| {
        let entries: Vec<serde_json::Value> = rows.iter().map(|(name, score)| serde_json::json!({"name": name, "score": score})).collect();
        serde_json::json!({"title": title, "entries": entries})
    });
    cstring(serde_json::json!({
        "running": ACTIVE.load(Ordering::SeqCst),
        "error": error,
        "connected": connected,
        "chunks": chunks,
        "meshed": meshed,
        "frames": frames,
        "blocks": blocks,
        "uses": uses,
        "destroyed": destroyed,
        "health": health,
        "food": food,
        "heldSlot": held_slot,
        "hotbar": hotbar,
        "screen": screen_json,
        "cursor": cursor_json,
        "sounds": sounds,
        "expLevel": exp_level,
        "expProgress": exp_progress,
        "chat": chat,
        "title": title,
        "subtitle": subtitle,
        "actionBar": action_bar,
        "bossBars": boss_bars,
        "dead": dead,
        "deathMessage": death_message,
        "weather": { "raining": raining, "rain": rain_level, "thunder": thunder_level },
        "airSupply": air_supply,
        "burning": burning,
        "blocking": blocking,
        "absorption": absorption,
        "useCharge": use_charge,
        "tabHeader": tab_header,
        "tabFooter": tab_footer,
        "tabPlayers": tab_json,
        "sidebar": sidebar_json,
        "effects": effects_json,
        "cooldowns": cooldowns_json,
        "signEditor": sign_editor_json,
        "openBook": open_book,
        "difficulty": difficulty,
        "difficultyLocked": difficulty_locked,
        "inCombat": in_combat,
        "simulationDistance": simulation_distance,
        "titleTimes": title_times,
        "cameraEntity": camera_entity,
        "serverMotd": server_motd,
        "spawnPosition": spawn_position_json,
        "recipeBook": {
            "open": recipe_open,
            "filtering": recipe_filtering,
            "count": recipe_count,
            "revision": recipe_revision,
            "listRevision": recipe_list_revision,
        },
        "trades": {
            "available": trades_available,
            "container": trade_container,
            "count": trade_count,
            "revision": trade_revision,
        },
        "advancements": {
            "count": advancement_count,
            "completed": advancement_completed,
            "revision": advancement_revision,
            "toasts": advancement_toasts,
            "tab": advancement_tab,
        },
        "map": {
            "id": held_map,
            "revision": map_revision,
        },
        "dialog": {
            "visible": dialog_visible,
            "revision": dialog_revision,
        },
        "commands": {
            "revision": command_suggestions_revision,
            "id": command_suggestion_id,
            "start": command_suggestion_start,
            "length": command_suggestion_length,
            "count": command_suggestion_count,
        },
    })
    .to_string())
}

/// 丢弃手持物品：all 非 0 丢整组，否则只丢一个。
#[no_mangle]
pub extern "C" fn xycl_game_drop_item(all: i32) {
    DROP_REQUEST.store(if all != 0 { 2 } else { 1 }, Ordering::SeqCst);
}

/// 交互输入：action 0=松开挖掘，1=按住挖掘，2=使用/放置一次，3=使用键按下，4=使用键松开。
#[no_mangle]
pub extern "C" fn xycl_game_action(action: u32) {
    if let Ok(mut a) = ACTION_INPUT.lock() {
        match action {
            0 => a.0 = false,
            1 => a.0 = true,
            2 => a.1 = true,
            3 => a.2 = true,
            4 => a.3 = true,
            _ => {}
        }
    }
}

/// 发送聊天消息（以 '/' 开头时发送命令）。
#[no_mangle]
pub extern "C" fn xycl_game_chat(text: *const c_char) {
    if text.is_null() {
        return;
    }
    let message = unsafe { CStr::from_ptr(text) }.to_string_lossy().trim().to_string();
    if message.is_empty() || message.chars().count() > 256 {
        return;
    }
    if let Ok(mut queue) = CHAT_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(message);
        }
    }
}

/// 提交告示牌编辑文本（4 行，空字符串表示留空）；仅当服务端正在请求编辑告示牌时生效。
#[no_mangle]
pub extern "C" fn xycl_game_sign_update(l0: *const c_char, l1: *const c_char, l2: *const c_char, l3: *const c_char) {
    let read = |p: *const c_char| -> String {
        if p.is_null() { return String::new(); }
        unsafe { CStr::from_ptr(p) }.to_string_lossy().chars().take(384).collect()
    };
    if let Ok(mut queue) = SIGN_QUEUE.lock() {
        *queue = Some([read(l0), read(l1), read(l2), read(l3)]);
    }
}

/// 取消当前告示牌编辑（不发送内容）。
#[no_mangle]
pub extern "C" fn xycl_game_sign_cancel() {
    SIGN_CANCEL.store(true, Ordering::SeqCst);
}

/// 选择快捷栏格子（0..=8）。
#[no_mangle]
pub extern "C" fn xycl_game_select_slot(slot: i32) {
    if (0..=8).contains(&slot) {
        if let Ok(mut s) = SLOT_QUEUE.lock() {
            *s = Some(slot);
        }
    }
}

/// 点击当前屏幕槽位：slot 为菜单槽位（-1 表示光标），button 0=左键 1=右键，mode 0=拿起/放置、1=快速移动、2=交换、4=丢弃、6=收集全部。
#[no_mangle]
pub extern "C" fn xycl_game_click(slot: i32, button: i32, mode: i32) {
    if let Ok(mut queue) = CLICK_QUEUE.lock() {
        if queue.len() < 32 {
            queue.push((slot, button, mode));
        }
    }
}

/// 请求关闭当前打开的服务器容器。
#[no_mangle]
pub extern "C" fn xycl_game_close_screen() {
    CLOSE_SCREEN.store(true, Ordering::SeqCst);
}

/// 设置配方书状态：book_type 0=合成 1=熔炉 2=高炉 3=烟熏炉；open/filtering 非 0 为真。
#[no_mangle]
pub extern "C" fn xycl_game_recipe_book_set(book_type: i32, open: i32, filtering: i32) {
    if !(0..4).contains(&book_type) { return; }
    if let Ok(mut queue) = RECIPE_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(RecipeAction::Settings { book_type, open: open != 0, filtering: filtering != 0 });
        }
    }
}

/// 将已解锁配方放入当前合成格（make_all 非 0 时按最大数量），同时标记该配方为已读。
#[no_mangle]
pub extern "C" fn xycl_game_recipe_place(recipe_id: i32, make_all: i32) {
    if recipe_id < 0 { return; }
    if let Ok(mut queue) = RECIPE_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(RecipeAction::Place { id: recipe_id, make_all: make_all != 0 });
        }
    }
}

/// 已解锁配方列表 JSON（按结果名排序）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_recipes() -> *mut c_char {
    let json = RECIPE_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({"revision": 0, "total": 0, "recipes": []}).to_string())
    } else {
        cstring(json)
    }
}

/// 选择当前村民交易列表中的报价（0 起），由游戏线程发送 SelectTrade。
#[no_mangle]
pub extern "C" fn xycl_game_trade_select(offer_index: i32) {
    if offer_index < 0 { return; }
    if let Ok(mut queue) = TRADE_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(offer_index);
        }
    }
}

/// 当前村民交易列表 JSON（revision、level、villagerXp、canRestock 与 offers）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_trades() -> *mut c_char {
    let json = TRADE_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({"revision": 0, "total": 0, "container": -1, "offers": []}).to_string())
    } else {
        cstring(json)
    }
}

/// 进度界面打开/关闭：tab 非空时发送 SeenAdvancements(OPENED_TAB)，空指针或空串发送 CLOSED_SCREEN。
#[no_mangle]
pub extern "C" fn xycl_game_advancement_tab(tab: *const c_char) {
    let tab = if tab.is_null() { String::new() } else { unsafe { CStr::from_ptr(tab) }.to_string_lossy().to_string() };
    if let Ok(mut queue) = ADVANCEMENT_QUEUE.lock() {
        if queue.len() < 16 {
            if tab.is_empty() {
                queue.push(AdvancementAction::Close);
            } else {
                queue.push(AdvancementAction::Open(tab));
            }
        }
    }
}

/// 进度列表 JSON（revision、total、completed 与 entries）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_advancements() -> *mut c_char {
    let json = ADVANCEMENT_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({"revision": 0, "total": 0, "completed": 0, "entries": []}).to_string())
    } else {
        cstring(json)
    }
}

/// 当前手持地图 JSON（颜色以 base64 编码并附装饰标记）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_held_map() -> *mut c_char {
    let json = MAP_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({"available": false}).to_string())
    } else {
        cstring(json)
    }
}

/// 当前对话框 JSON（标题、正文、输入控件与按钮）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_dialog() -> *mut c_char {
    let json = DIALOG_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({ "visible": false, "revision": 0 }).to_string())
    } else {
        cstring(json)
    }
}

/// 当前切石机菜单的可选配方 JSON（按输入物品过滤，button 为服务器菜单按钮索引）；
/// 调用方用 xycl_game_free_string 释放。未打开切石机时返回 container=-1、recipes=[]。
#[no_mangle]
pub extern "C" fn xycl_game_stonecutter_recipes() -> *mut c_char {
    let json = STONECUTTER_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({
            "container": -1, "menu": 25, "input": "", "inputName": "",
            "selected": -1, "revision": 0, "recipes": [],
        }).to_string())
    } else {
        cstring(json)
    }
}

/// 当前织布机菜单（menu=19）的可选旗帜图案 JSON（button 为服务器菜单按钮索引）；
/// 调用方用 xycl_game_free_string 释放。未打开织布机时返回 container=-1、patterns=[]。
#[no_mangle]
pub extern "C" fn xycl_game_loom_patterns() -> *mut c_char {
    let json = LOOM_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({
            "container": -1, "menu": 19, "selected": -1,
            "hasBanner": false, "hasDye": false, "hasPattern": false, "patterns": [],
        }).to_string())
    } else {
        cstring(json)
    }
}

/// 屏幕 JSON：id、标题、槽位总数、菜单类型 id、容器属性（属性 id 字符串作键）与物品槽。
fn container_screen_json(sc: &ContainerScreen, slots: Vec<serde_json::Value>) -> serde_json::Value {
    let properties: serde_json::Map<String, serde_json::Value> = sc.properties.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect();
    serde_json::json!({
        "id": sc.id,
        "title": sc.title,
        "count": sc.count,
        "menu": sc.menu,
        "properties": properties,
        "slots": slots,
        "local": sc.local,
        "craft": sc.craft_width,
        "columns": sc.columns,
    })
}

/// 点击当前对话框的第 index 个按钮（顺序同 xycl_game_dialog 的 buttons）。
#[no_mangle]
pub extern "C" fn xycl_game_dialog_click(index: i32) {
    if index < 0 { return; }
    if let Ok(mut queue) = DIALOG_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(DialogAction::Click(index as usize));
        }
    }
}

/// 取消当前对话框（Escape / 关闭按钮）。
#[no_mangle]
pub extern "C" fn xycl_game_dialog_cancel() {
    if let Ok(mut queue) = DIALOG_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(DialogAction::Cancel);
        }
    }
}

/// 修改当前对话框的输入值；返回非 0 表示该输入键存在（仍可能因校验失败而未采纳）。
#[no_mangle]
pub extern "C" fn xycl_game_dialog_input(key: *const c_char, value: *const c_char) -> i32 {
    if key.is_null() || value.is_null() { return 0; }
    let key = unsafe { CStr::from_ptr(key) }.to_string_lossy().to_string();
    let value = unsafe { CStr::from_ptr(value) }.to_string_lossy().to_string();
    if key.is_empty() { return 0; }
    if let Ok(mut queue) = DIALOG_QUEUE.lock() {
        if queue.len() < 16 {
            queue.push(DialogAction::Input(key, value));
            return 1;
        }
    }
    0
}

/// 请求命令补全建议：text 以 '/' 开头时发送去掉斜线的命令文本，只保留最新一次请求。
#[no_mangle]
pub extern "C" fn xycl_game_command_request(text: *const c_char) {
    if text.is_null() { return; }
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy().to_string();
    if text.len() > 32500 { return; }
    if let Ok(mut queue) = COMMAND_QUEUE.lock() { *queue = Some(text); }
}

/// 最新命令补全建议 JSON（revision、id、start、length 与 entries）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_command_suggestions() -> *mut c_char {
    let json = COMMAND_CACHE.lock().ok().map(|s| s.clone()).unwrap_or_default();
    if json.is_empty() {
        cstring(serde_json::json!({"revision": 0, "id": 0, "start": 0, "length": 0, "entries": []}).to_string())
    } else {
        cstring(json)
    }
}

/// 点击当前打开容器/玩家背包的菜单按钮（附魔台 0..2、讲台翻页/取书、切石机配方序号）。
#[no_mangle]
pub extern "C" fn xycl_game_container_button(button_id: i32) {
    if button_id < 0 { return; }
    if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
        if queue.len() < 32 {
            queue.push(ContainerAction::Button(button_id));
        }
    }
}

/// 在线合成器：切换某个合成格的启用状态（ServerboundContainerSlotStateChanged）。
#[no_mangle]
pub extern "C" fn xycl_game_container_slot_state(slot: i32, enabled: i32) {
    if !(0..=255).contains(&slot) { return; }
    if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
        if queue.len() < 32 {
            queue.push(ContainerAction::SlotState { slot, enabled: enabled != 0 });
        }
    }
}

/// 铁砧改名：发送 ServerboundRenameItem（超过 50 个字符的部分截断）。
#[no_mangle]
pub extern "C" fn xycl_game_rename_item(name: *const c_char) {
    if name.is_null() { return; }
    let name: String = unsafe { CStr::from_ptr(name) }.to_string_lossy().chars().take(50).collect();
    if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
        if queue.len() < 32 {
            queue.push(ContainerAction::Rename(name));
        }
    }
}

/// 设置信标效果：参数为 mob effect holder id，负数表示不选。
#[no_mangle]
pub extern "C" fn xycl_game_beacon_effects(primary: i32, secondary: i32) {
    let effect = |id: i32| if id < 0 || id > 4096 { None } else { Some(id) };
    if let Ok(mut queue) = CONTAINER_QUEUE.lock() {
        if queue.len() < 32 {
            queue.push(ContainerAction::Beacon { primary: effect(primary), secondary: effect(secondary) });
        }
    }
}

/// 26.4 BeaconBlockEntity.BEACON_EFFECTS 的主效果列表（次要效果只允许 regeneration）。
/// 主效果要求等级 < 4，而 regeneration 的 requiredLevels 为 4，故只能作为次要效果。
const BEACON_EFFECT_NAMES: [&str; 5] = [
    "minecraft:speed", "minecraft:haste", "minecraft:resistance",
    "minecraft:jump_boost", "minecraft:strength",
];

/// 信标可选主效果 JSON（id 与效果名）；调用方用 xycl_game_free_string 释放。
#[no_mangle]
pub extern "C" fn xycl_game_beacon_choices() -> *mut c_char {
    let entries: Vec<serde_json::Value> = xycl_game::builtin::MOB_EFFECT_NAMES.iter().enumerate()
        .filter(|(_, name)| BEACON_EFFECT_NAMES.contains(name))
        .map(|(id, name)| serde_json::json!({"id": id, "name": name}))
        .collect();
    cstring(serde_json::json!({"primary": entries, "secondary": [{"id": xycl_game::builtin::MOB_EFFECT_NAMES.iter().position(|n| *n == "minecraft:regeneration").unwrap_or(0), "name": "minecraft:regeneration"}]}).to_string())
}

/// 设置移动输入：forward/strafe 取 -1..1（前正、右正）；flags 位 0 跳、1 潜行、2 冲刺。
#[no_mangle]
pub extern "C" fn xycl_game_move(forward: f32, strafe: f32, flags: u32) {
    if let Ok(mut m) = MOVE_INPUT.lock() {
        *m = (forward.clamp(-1.0, 1.0), strafe.clamp(-1.0, 1.0), flags);
    }
}

/// 单指拖动产生的视角增量（像素）；fingers == 1 时生效。
#[no_mangle]
pub extern "C" fn xycl_game_touch(dx: f32, dy: f32, fingers: i32) {
    if fingers == 1 {
        if let Ok(mut input) = INPUT.lock() {
            input.0 += dx;
            input.1 += dy;
        }
    }
}

#[no_mangle]
pub extern "C" fn xycl_game_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { let _ = CString::from_raw(ptr); }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_block_drops_map_vanilla_items() {
        use super::local_block_drop;
        assert_eq!(local_block_drop("minecraft:stone"), Some("minecraft:cobblestone"));
        assert_eq!(local_block_drop("minecraft:grass_block"), Some("minecraft:dirt"));
        assert_eq!(local_block_drop("minecraft:iron_ore"), Some("minecraft:raw_iron"));
        assert_eq!(local_block_drop("minecraft:deepslate_diamond_ore"), Some("minecraft:diamond"));
        assert_eq!(local_block_drop("minecraft:oak_log"), None);
    }

    #[test]
    fn falling_blocks_drop_into_broken_column() {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let sand = table.find_state("minecraft:sand", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: std::collections::HashMap::new(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        for y in 61..=63 { assert!(world.set_block_state(4, y, 7, sand)); }
        assert!(world.set_block_state(4, 64, 7, stone));
        let mut edits = Vec::new();
        let moved = settle_falling_blocks(&mut world, &table, 4, 60, 7, &mut edits, 64);
        assert_eq!(moved, 3);
        for y in 60..=62 { assert_eq!(world.block_state(4, y, 7), sand, "sand at {y}"); }
        assert_eq!(world.block_state(4, 63, 7), 0);
        assert_eq!(world.block_state(4, 64, 7), stone);
        assert!(edits.iter().any(|e| e == &[4, 60, 7, sand as i64]));
        assert!(edits.iter().any(|e| e == &[4, 63, 7, 0]));
        // 下方是实心方块时不再下落。
        assert!(world.set_block_state(4, 59, 7, stone));
        assert_eq!(settle_falling_blocks(&mut world, &table, 4, 60, 7, &mut edits, 64), 0);
    }

    #[test]
    fn placed_sand_falls_to_the_first_solid_block() {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let sand = table.find_state("minecraft:sand", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: std::collections::HashMap::new(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        assert!(world.set_block_state(4, 60, 7, stone));
        assert!(world.set_block_state(4, 70, 7, sand));
        let mut edits = Vec::new();
        assert_eq!(settle_placed_falling_block(&mut world, &table, 4, 70, 7, &mut edits), 1);
        assert_eq!(world.block_state(4, 70, 7), 0);
        assert_eq!(world.block_state(4, 61, 7), sand);
        // 放在石头上方不下落。
        assert!(world.set_block_state(4, 61, 7, 0));
        assert!(world.set_block_state(4, 61, 7, sand));
        assert_eq!(settle_placed_falling_block(&mut world, &table, 4, 61, 7, &mut edits), 0);
        assert_eq!(world.block_state(4, 61, 7), sand);
    }

    #[test]
    fn local_sleep_skips_night_to_dawn() {
        use super::local_sleep;
        let mut noon = 6000.0;
        assert!(!local_sleep(&mut noon));
        assert_eq!(noon, 6000.0);
        let mut night = 13000.0;
        assert!(local_sleep(&mut night));
        assert_eq!(night, 24000.0);
        let mut midnight = 18000.0;
        assert!(local_sleep(&mut midnight));
        assert_eq!(midnight, 24000.0);
        let mut too_late = 23461.0;
        assert!(!local_sleep(&mut too_late));
        assert_eq!(too_late, 23461.0);
    }

    #[test]
    fn local_fall_damage_requires_three_block_drop() {
        use super::local_fall_damage;
        assert_eq!(local_fall_damage(0.0), 0.0);
        assert_eq!(local_fall_damage(3.0), 0.0);
        assert_eq!(local_fall_damage(3.1), 1.0);
        assert_eq!(local_fall_damage(4.0), 1.0);
        assert_eq!(local_fall_damage(10.5), 8.0);
        assert_eq!(local_fall_damage(f64::NAN), 0.0);
        assert_eq!(local_fall_damage(f64::INFINITY), 0.0);
    }

    #[test]
    fn local_environment_damages_for_drowning_lava_and_fire() {
        use super::LocalEnvironment;
        let mut env = LocalEnvironment::default();
        let mut total = 0.0f32;
        for _ in 0..300 { total += env.tick(0.05, 1, 1, false, false, 0, false); }
        assert_eq!(total, 0.0, "first 15 seconds underwater are safe");
        for _ in 0..20 { total += env.tick(0.05, 1, 1, false, false, 0, false); }
        assert_eq!(total, 2.0, "drowning deals 2 after air runs out");
        assert_eq!(env.air, 0.0);
        total = 0.0;
        for _ in 0..40 { total += env.tick(0.05, 1, 1, false, false, 0, false); }
        assert_eq!(total, 4.0, "drowning repeats every second");
        env.tick(0.05, 0, 0, false, false, 0, false);
        assert_eq!(env.air, 4.0, "surfacing refills 4 air per tick");
        for _ in 0..75 { env.tick(0.05, 0, 0, false, false, 0, false); }
        assert_eq!(env.air, 300.0);

        let mut lava = LocalEnvironment::default();
        let mut total = 0.0f32;
        for _ in 0..2 { total += lava.tick(0.5, 2, 2, false, false, 0, false); }
        assert_eq!(total, 8.0);
        assert_eq!(lava.fire_ticks, 300.0);
        let mut burning = 0.0f32;
        for _ in 0..20 { burning += lava.tick(0.5, 0, 0, false, false, 0, false); }
        assert_eq!(burning, 10.0);
        assert_eq!(lava.fire_ticks, 100.0);

        let mut water = LocalEnvironment::default();
        assert_eq!(water.tick(0.5, 2, 2, false, false, 0, false), 4.0);
        assert_eq!(water.fire_ticks, 300.0);
        assert_eq!(water.tick(0.5, 1, 1, false, false, 0, false), 0.0);
        assert_eq!(water.fire_ticks, 0.0);
        for _ in 0..20 { assert_eq!(water.tick(0.5, 0, 0, false, false, 0, false), 0.0); }

        let mut resist = LocalEnvironment::default();
        for _ in 0..10 { assert_eq!(resist.tick(0.5, 2, 2, true, false, 0, false), 0.0); }
        assert_eq!(resist.fire_ticks, 0.0);
        resist.fire_ticks = 100.0;
        assert_eq!(resist.tick(0.5, 0, 0, true, false, 0, false), 0.0);
        assert_eq!(resist.fire_ticks, 90.0);
        let mut burn = LocalEnvironment::default();
        burn.fire_ticks = 100.0;
        let mut dmg = 0.0f32;
        for _ in 0..10 { dmg += burn.tick(0.5, 0, 0, false, false, 0, false); }
        assert_eq!(dmg, 5.0);

        let mut creative = LocalEnvironment::default();
        for _ in 0..10 { assert_eq!(creative.tick(0.5, 2, 2, false, true, 0, false), 0.0); }
        assert_eq!(creative.fire_ticks, 0.0);
        assert_eq!(creative.air, 300.0);
        for _ in 0..400 { assert_eq!(creative.tick(0.05, 1, 1, false, true, 0, false), 0.0); }
        assert_eq!(creative.air, 300.0);

        let mut respiration = LocalEnvironment::default();
        for _ in 0..300 { assert_eq!(respiration.tick(0.05, 1, 1, false, false, 10, false), 0.0); }
        assert!(respiration.air > 250.0 && respiration.air < 300.0, "respiration slows air loss: {}", respiration.air);
        let mut wb = LocalEnvironment::default();
        wb.air = 100.0;
        assert_eq!(wb.tick(0.5, 1, 1, false, false, 0, true), 0.0);
        assert_eq!(wb.air, 140.0);
        assert_eq!(wb.tick(0.5, 1, 1, false, false, 0, true), 0.0);
        assert_eq!(wb.air, 180.0);
    }

    #[test]
    fn local_block_transformers_match_26_4_hoe_and_shovel_rules() {
        use super::{local_air_tag, local_block_transformer_kind, local_tool_max_damage, local_transformed_block};
        assert_eq!(local_block_transformer_kind("minecraft:iron_shovel"), Some("shovel"));
        assert_eq!(local_block_transformer_kind("minecraft:netherite_hoe"), Some("hoe"));
        assert_eq!(local_block_transformer_kind("minecraft:iron_pickaxe"), None);
        assert!(local_air_tag("minecraft:air") && local_air_tag("minecraft:cave_air") && local_air_tag("minecraft:void_air"));
        assert!(!local_air_tag("minecraft:water"));
        let shovel = Some(("minecraft:dirt_path", "minecraft:item.shovel.flatten"));
        for block in ["minecraft:grass_block", "minecraft:dirt", "minecraft:podzol", "minecraft:coarse_dirt", "minecraft:mycelium", "minecraft:rooted_dirt"] {
            assert_eq!(local_transformed_block("shovel", block, true, true), shovel);
            assert_eq!(local_transformed_block("shovel", block, false, true), None);
            assert_eq!(local_transformed_block("shovel", block, true, false), None);
        }
        assert_eq!(local_transformed_block("hoe", "minecraft:grass_block", true, true), Some(("minecraft:farmland", "minecraft:item.hoe.till")));
        assert_eq!(local_transformed_block("hoe", "minecraft:dirt_path", true, true), Some(("minecraft:farmland", "minecraft:item.hoe.till")));
        assert_eq!(local_transformed_block("hoe", "minecraft:dirt", true, true), Some(("minecraft:farmland", "minecraft:item.hoe.till")));
        assert_eq!(local_transformed_block("hoe", "minecraft:coarse_dirt", true, true), Some(("minecraft:dirt", "minecraft:item.hoe.till")));
        assert_eq!(local_transformed_block("hoe", "minecraft:rooted_dirt", false, false), Some(("minecraft:dirt", "minecraft:item.hoe.till")));
        assert_eq!(local_transformed_block("hoe", "minecraft:stone", true, true), None);
        assert_eq!(local_transformed_block("hoe", "minecraft:grass_block", false, true), None);
        let table = xycl_render::blockstate::BlockStateTable::load();
        assert!(table.find_state("minecraft:dirt_path", &[]).is_some());
        assert!(table.find_state("minecraft:farmland", &[("moisture", "0")]).is_some());
        assert!(table.find_state("minecraft:fire", &[]).is_some());
        assert!(table.find_state("minecraft:water", &[]).is_some());
        assert!(table.find_state("minecraft:lava", &[]).is_some());
        assert_eq!(local_tool_max_damage("minecraft:flint_and_steel"), Some(64));
    }

    #[test]
    fn local_armor_stats_reduce_damage_and_wear_durability() {
        use super::{local_armor_reduce, local_armor_stats, local_armor_totals, local_damage_armor, local_tool_max_damage};
        assert_eq!(local_armor_stats("minecraft:iron_helmet"), Some((0, 2, 0)));
        assert_eq!(local_armor_stats("minecraft:diamond_chestplate"), Some((1, 8, 2)));
        assert_eq!(local_armor_stats("minecraft:netherite_boots"), Some((3, 3, 3)));
        assert_eq!(local_armor_stats("minecraft:copper_leggings"), Some((2, 3, 0)));
        assert_eq!(local_armor_stats("minecraft:golden_chestplate"), Some((1, 5, 0)));
        assert_eq!(local_armor_stats("minecraft:chainmail_helmet"), Some((0, 2, 0)));
        assert_eq!(local_armor_stats("minecraft:leather_boots"), Some((3, 1, 0)));
        assert_eq!(local_armor_stats("minecraft:turtle_helmet"), Some((0, 2, 0)));
        assert_eq!(local_armor_stats("minecraft:turtle_chestplate"), None);
        assert_eq!(local_armor_stats("minecraft:diamond_sword"), None);
        assert_eq!(local_armor_stats("minecraft:wolf_armor"), None);
        assert_eq!(local_tool_max_damage("minecraft:diamond_chestplate"), Some(528));
        assert_eq!(local_tool_max_damage("minecraft:leather_helmet"), Some(55));
        assert_eq!(local_tool_max_damage("minecraft:turtle_helmet"), Some(275));
        assert_eq!(local_tool_max_damage("minecraft:netherite_boots"), Some(481));
        assert_eq!(local_tool_max_damage("minecraft:copper_leggings"), Some(165));
        let mut inv = LocalInventory::new(&[]);
        inv.slots[5] = Some(LocalStack { item: "minecraft:diamond_helmet".into(), count: 1, ..Default::default() });
        inv.slots[6] = Some(LocalStack { item: "minecraft:diamond_chestplate".into(), count: 1, ..Default::default() });
        inv.slots[8] = Some(LocalStack { item: "minecraft:netherite_boots".into(), count: 1, ..Default::default() });
        assert_eq!(local_armor_totals(&inv), (14.0, 7.0));
        assert_eq!(local_armor_reduce(0.0, 0.0, 12.0), 12.0);
        let reduced = local_armor_reduce(14.0, 5.0, 12.0);
        assert!((reduced - 12.0 * (1.0 - (14.0 - 12.0 / 3.25) / 25.0)).abs() < 1e-4, "reduced={reduced}");
        let high = local_armor_reduce(14.0, 5.0, 200.0);
        assert!((high - 200.0 * (1.0 - (14.0 * 0.2) / 25.0)).abs() < 1e-4, "high={high}");
        assert_eq!(local_damage_armor(&mut inv, 12.0), Vec::<String>::new());
        assert_eq!(inv.slots[5].as_ref().unwrap().damage, 3);
        assert_eq!(inv.slots[6].as_ref().unwrap().damage, 3);
        assert_eq!(inv.slots[8].as_ref().unwrap().damage, 3);
        let broken = local_damage_armor(&mut inv, 2400.0);
        assert_eq!(broken, vec!["minecraft:diamond_helmet".to_string(), "minecraft:diamond_chestplate".to_string(), "minecraft:netherite_boots".to_string()]);
        assert!(inv.slots[5].is_none() && inv.slots[6].is_none() && inv.slots[8].is_none());
        assert_eq!(local_armor_totals(&inv), (0.0, 0.0));
    }
    #[test]
    fn local_totem_rescues_lethal_damage_from_hand_and_offhand() {
        use super::{local_try_totem, LocalInventory, LocalStack};
        let mut particles = xycl_game::ParticleSystem::new();
        let mut sounds: Option<sound::SoundRegistry> = None;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack { item: "minecraft:totem_of_undying".into(), count: 2, ..Default::default() });
        let mut health = 0.0f32;
        let mut effects = vec![("minecraft:speed".to_string(), 1, 100)];
        let mut absorption = 3.0f32;
        let mut absorption_max = 16.0f32;
        assert!(local_try_totem(&mut inv, 0, &mut health, &mut effects, &mut absorption, &mut absorption_max, &mut particles, &mut sounds, [0.0, 64.0, 0.0]));
        assert_eq!(health, 1.0);
        assert_eq!(inv.slots[36].as_ref().unwrap().count, 1);
        assert_eq!(effects, vec![
            ("minecraft:absorption".to_string(), 1, 100),
            ("minecraft:fire_resistance".to_string(), 0, 800),
            ("minecraft:regeneration".to_string(), 1, 900),
        ]);
        assert_eq!(absorption, 8.0);
        assert_eq!(absorption_max, 8.0);
        let mut inv = LocalInventory::new(&[]);
        inv.slots[45] = Some(LocalStack { item: "minecraft:totem_of_undying".into(), count: 1, ..Default::default() });
        let mut health = 0.0f32;
        let mut absorption = 0.0f32;
        let mut absorption_max = 0.0f32;
        assert!(local_try_totem(&mut inv, 3, &mut health, &mut effects, &mut absorption, &mut absorption_max, &mut particles, &mut sounds, [0.0, 64.0, 0.0]));
        assert_eq!(health, 1.0);
        assert!(inv.slots[45].is_none());
        assert!(effects.iter().any(|(name, _, _)| name == "minecraft:regeneration"));
        let mut inv = LocalInventory::new(&[]);
        let mut health = 0.0f32;
        let mut absorption = 0.0f32;
        let mut absorption_max = 0.0f32;
        let before = effects.clone();
        assert!(!local_try_totem(&mut inv, 8, &mut health, &mut effects, &mut absorption, &mut absorption_max, &mut particles, &mut sounds, [0.0, 64.0, 0.0]));
        assert_eq!(health, 0.0);
        assert_eq!(effects, before);
        assert_eq!(absorption, 0.0);
    }
    #[test]
    fn local_shield_blocks_front_attacks_uses_durability_and_breaks() {
        use super::{local_shield_absorb_attacks, local_shield_faces, local_shield_item_damage, local_shield_raising, local_shield_slot, LocalInventory, LocalStack};
        // 90° 水平锥（yaw 0 面向 +Z）：正前方与 90° 边界格挡，背后与斜后方不格挡，零距离不格挡。
        assert!(local_shield_faces([0.0, 64.0, 0.0], [0.0, 64.0, 2.0], 0.0));
        assert!(local_shield_faces([0.0, 64.0, 0.0], [2.0, 64.0, 0.0], 0.0));
        assert!(local_shield_faces([0.0, 64.0, 0.0], [-2.0, 64.0, 0.0], 0.0));
        assert!(!local_shield_faces([0.0, 64.0, 0.0], [0.0, 64.0, -2.0], 0.0));
        assert!(!local_shield_faces([0.0, 64.0, 0.0], [2.0, 64.0, -2.0], 0.0));
        assert!(!local_shield_faces([0.0, 64.0, 0.0], [2.0, 64.0, 0.0], 90.0));
        assert!(local_shield_faces([0.0, 64.0, 0.0], [2.0, 64.0, 0.0], -90.0));
        assert!(!local_shield_faces([0.0, 64.0, 0.0], [0.0, 64.0, 0.0], 0.0));
        // 0.25 秒举盾延迟与耐久阈值 3（floor(1+dealt)）。
        assert!(!local_shield_raising(0.249));
        assert!(local_shield_raising(0.25));
        assert_eq!(local_shield_item_damage(2.99), 0);
        assert_eq!(local_shield_item_damage(3.0), 4);
        assert_eq!(local_shield_item_damage(6.5), 7);
        // 主手盾牌优先于副手；只有正前方攻击格挡并扣主手耐久。
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack { item: "minecraft:shield".into(), count: 1, ..Default::default() });
        inv.slots[45] = Some(LocalStack { item: "minecraft:shield".into(), count: 1, damage: 7, ..Default::default() });
        assert_eq!(local_shield_slot(&inv, 0), Some(36));
        let (unblocked, used, broken) = local_shield_absorb_attacks(&mut inv, [0.0, 64.0, 0.0], 0.0, Some(36), &[[0.0, 64.0, 2.0], [0.0, 64.0, -2.0]], 3.0);
        assert_eq!((unblocked, used, broken), (1, true, None));
        assert_eq!(inv.slots[36].as_ref().unwrap().damage, 4);
        assert_eq!(inv.slots[45].as_ref().unwrap().damage, 7);
        // 伤害 <3 不扣耐久；未举盾时攻击全部落下。
        let (unblocked, used, _) = local_shield_absorb_attacks(&mut inv, [0.0, 64.0, 0.0], 0.0, Some(36), &[[0.0, 64.0, 2.0]], 2.5);
        assert_eq!((unblocked, used), (0, true));
        assert_eq!(inv.slots[36].as_ref().unwrap().damage, 4);
        let (unblocked, used, _) = local_shield_absorb_attacks(&mut inv, [0.0, 64.0, 0.0], 0.0, None, &[[0.0, 64.0, 2.0]], 3.0);
        assert_eq!((unblocked, used), (1, false));
        // 耐久 336 耗尽后移除盾牌并报告损坏。
        let mut inv = LocalInventory::new(&[]);
        inv.slots[45] = Some(LocalStack { item: "minecraft:shield".into(), count: 1, damage: 332, ..Default::default() });
        let (unblocked, used, broken) = local_shield_absorb_attacks(&mut inv, [0.0, 64.0, 0.0], 0.0, Some(45), &[[0.0, 64.0, 2.0]], 5.0);
        assert_eq!((unblocked, used), (0, true));
        assert_eq!(broken.as_deref(), Some("minecraft:shield"));
        assert!(inv.slots[45].is_none());
    }
    #[test]
    fn creative_mining_is_instant_but_keeps_bedrock_unbreakable() {
        use super::{local_gamemode, local_mining_seconds_mode};
        assert_eq!(local_gamemode("creative"), Some(true));
        assert_eq!(local_gamemode("c"), Some(true));
        assert_eq!(local_gamemode("1"), Some(true));
        assert_eq!(local_gamemode("survival"), Some(false));
        assert_eq!(local_gamemode("s"), Some(false));
        assert_eq!(local_gamemode("0"), Some(false));
        assert_eq!(local_gamemode("adventure"), None);
        let stone = local_mining_seconds_mode("minecraft:stone", None, false, 0);
        assert!(stone.is_finite() && stone > 0.0);
        assert_eq!(local_mining_seconds_mode("minecraft:stone", None, true, 0), 0.0);
        assert!(local_mining_seconds_mode("minecraft:bedrock", Some("minecraft:diamond_pickaxe"), true, 0).is_infinite());
    }

    #[test]
    fn local_enchantments_speed_mining_save_durability_and_boost_ore_drops() {
        use super::{local_block_drop, local_fortune_extra, local_held_enchantment, local_mining_seconds_mode, local_unbreaking_keeps, LocalComponents, LocalInventory, LocalStack};
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack {
            item: "minecraft:diamond_pickaxe".to_string(),
            state: 0,
            count: 1,
            components: LocalComponents {
                enchantments: vec![("minecraft:efficiency".to_string(), 6), ("minecraft:unbreaking".to_string(), 3)],
                ..Default::default()
            },
            ..Default::default()
        });
        assert_eq!(local_held_enchantment(&inv, 0, "minecraft:efficiency"), 6);
        assert_eq!(local_held_enchantment(&inv, 0, "minecraft:fortune"), 0);
        assert_eq!(local_held_enchantment(&inv, 1, "minecraft:efficiency"), 0);
        let base = local_mining_seconds_mode("minecraft:stone", Some("minecraft:diamond_pickaxe"), false, 0);
        let fast = local_mining_seconds_mode("minecraft:stone", Some("minecraft:diamond_pickaxe"), false, 6);
        assert!(fast < base * 0.25, "base={base} fast={fast}");
        // 工具不匹配（锹挖石头）时效率附魔不生效。
        let shovel = local_mining_seconds_mode("minecraft:stone", Some("minecraft:diamond_shovel"), false, 0);
        let shovel_fast = local_mining_seconds_mode("minecraft:stone", Some("minecraft:diamond_shovel"), false, 6);
        assert_eq!(shovel, shovel_fast);
        // 耐久附魔：level 3 时 4 次里有 3 次免消耗（roll % 4 != 0）。
        assert!(!local_unbreaking_keeps(0, 1));
        assert!(!local_unbreaking_keeps(3, 0));
        assert!(!local_unbreaking_keeps(3, 4));
        assert!(local_unbreaking_keeps(3, 1));
        assert!(local_unbreaking_keeps(3, 3));
        // 时运：矿石最多 level 个额外掉落，非矿石不受影响。
        let mut positive = false;
        for x in 0..40 {
            let extra = local_fortune_extra("minecraft:diamond_ore", 3, x, 12, -7);
            assert!((0..=3).contains(&extra));
            positive |= extra > 0;
            assert_eq!(local_fortune_extra("minecraft:dirt", 3, x, 12, -7), 0);
            assert_eq!(local_fortune_extra("minecraft:diamond_ore", 0, x, 12, -7), 0);
        }
        assert!(positive);
        // 精准采集走方块自身：钻石矿掉钻石矿而不是钻石。
        assert_eq!(local_block_drop("minecraft:diamond_ore"), Some("minecraft:diamond"));
    }

    #[test]
    fn creative_flight_toggles_on_double_tap_within_300ms() {
        use super::local_flight_toggle;
        use std::time::{Duration, Instant};
        let base = Instant::now();
        let mut flying = false;
        let mut last = None;
        assert!(!local_flight_toggle(&mut flying, &mut last, base));
        assert!(!flying);
        assert!(local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(100)));
        assert!(flying);
        assert!(!local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(500)));
        assert!(flying);
        assert!(local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(650)));
        assert!(!flying);
        // A slow second tap starts a new double-tap window rather than toggling. 
        assert!(!local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(1200)));
        assert!(!local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(1700)));
        assert!(!flying);
        assert!(local_flight_toggle(&mut flying, &mut last, base + Duration::from_millis(1800)));
        assert!(flying);
    }

    #[test]
    fn parse_local_summon_accepts_short_names_and_relative_coordinates() {
        use super::parse_local_summon;
        let origin = [5.0, 70.0, -3.0];
        let pig = xycl_game::builtin::entity_type_id("minecraft:pig").expect("pig") as i32;
        let zombie = xycl_game::builtin::entity_type_id("minecraft:zombie").expect("zombie") as i32;
        let (kind, pos) = parse_local_summon("pig", origin).expect("default position");
        assert_eq!(kind, pig);
        assert_eq!(pos, origin);
        let (kind, pos) = parse_local_summon("minecraft:zombie ~1 80 ~-2", origin).expect("relative position");
        assert_eq!(kind, zombie);
        assert_eq!(pos, [6.0, 80.0, -5.0]);
        let (_, pos) = parse_local_summon("cow 1 -500 3", origin).expect("clamped y");
        assert_eq!(pos, [1.0, -64.0, 3.0]);
        assert!(parse_local_summon("", origin).is_err());
        assert!(parse_local_summon("blaze", origin).is_err());
        assert!(parse_local_summon("pig 1 2", origin).is_err());
        assert!(parse_local_summon("pig 1 abc 3", origin).is_err());
        assert!(parse_local_summon("pig 1 2 3 4", origin).is_err());
    }

    #[test]
    fn local_mining_times_follow_hardness_and_tools() {
        use super::{local_block_can_harvest as can, local_mining_seconds as secs};
        assert!((secs("minecraft:stone", Some("minecraft:iron_pickaxe")) - 0.375).abs() < 1e-4);
        assert!((secs("minecraft:stone", None) - 7.5).abs() < 1e-4);
        assert!((secs("minecraft:dirt", None) - 0.75).abs() < 1e-4);
        assert!((secs("minecraft:dirt", Some("minecraft:iron_shovel")) - 0.125).abs() < 1e-4);
        assert!((secs("minecraft:oak_log", Some("minecraft:iron_axe")) - 0.5).abs() < 1e-4);
        assert!((secs("minecraft:diamond_ore", Some("minecraft:diamond_pickaxe")) - 0.5625).abs() < 1e-4);
        assert!((secs("minecraft:obsidian", Some("minecraft:iron_pickaxe")) - 12.5).abs() < 1e-4);
        assert!(secs("minecraft:bedrock", Some("minecraft:diamond_pickaxe")).is_infinite());
        assert!(secs("minecraft:water", None).is_infinite());
        assert!(!can("minecraft:stone", None));
        assert!(can("minecraft:stone", Some("minecraft:wooden_pickaxe")));
        assert!(can("minecraft:dirt", None));
    }

    use super::*;

    #[test]
    fn transfer_address_handles_ipv6_and_rejects_bad_port() {
        assert_eq!(transfer_address("play.example.org", 25566).as_deref(), Some("play.example.org:25566"));
        assert_eq!(transfer_address(" 2001:db8::1 ", 25565).as_deref(), Some("[2001:db8::1]:25565"));
        assert_eq!(transfer_address("", 25565), None);
        assert_eq!(transfer_address("host", 0), None);
        assert_eq!(transfer_address("host", 70000), None);
    }

    #[test]
    fn local_save_edits_replace_and_append() {
        let mut edits: Vec<[i64; 4]> = Vec::new();
        record_edit(&mut edits, 1, 70, -3, 10);
        record_edit(&mut edits, 1, 70, -3, 0);
        record_edit(&mut edits, 2, 70, -3, 10);
        assert_eq!(edits, vec![[1, 70, -3, 0], [2, 70, -3, 10]]);
    }

    #[test]
    fn local_entity_target_hits_box_in_front() {
        let mut entities = std::collections::HashMap::new();
        entities.insert(7, xycl_game::Entity {
            id: 7, uuid: [7; 16], kind: 0, pos: [0.5, 64.0, 0.5], goal_pos: [0.5, 64.0, 0.5],
            velocity: [0.0; 3], yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0,
            head_yaw: 0.0, goal_head_yaw: 0.0, on_ground: true, hurt_ticks: 0, death_ticks: 0,
            shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default()
        });
        let eye = [0.5, 65.0, 4.5];
        assert_eq!(local_entity_target(&entities, eye, [0.0, 0.0, -1.0], 5.0), Some(7));
        assert_eq!(local_entity_target(&entities, eye, [0.0, 0.0, -1.0], 2.0), None);
        assert_eq!(local_entity_target(&entities, eye, [0.0, 0.0, 1.0], 5.0), None);
    }

    #[test]
    fn local_save_roundtrip_json() {
        let dir = std::env::temp_dir().join(format!("xycl-save-test-{}", std::process::id()));
        let path = dir.join("saves").join("xycl_local.json");
        let player = xycl_game::Player::new([1.5, 70.0, -2.5], 0.0, 0.0);
        let edits = vec![[1, 69, -3, 10]];
        let inventory = vec![LocalSaveStack { slot: 36, item: "minecraft:iron_pickaxe".to_string(), state: 0, count: 1, damage: 17, ..Default::default()}];
        let chests = vec![LocalChestSave {
            x: 2, y: 69, z: -4,
            slots: vec![LocalSaveStack { slot: 3, item: "minecraft:bread".to_string(), state: 0, count: 5, ..Default::default()}],
        }];
        let drops = vec![LocalDropSave {
            item: "minecraft:stone".to_string(),
            state: 3,
            count: 5,
            damage: 11,
            pos: [3.5, 64.0, 4.5],
            velocity: [0.0, 1.5, 0.0],
            age: 12.5,
            pickup_delay: 0.25,
            components: LocalComponents::default(),
        }];
        let weather = LocalWeatherSave { kind: 2, rain: 0.7, thunder: 0.25, ticks: 1234.0, seed: 99 };
        let mobs = vec![
            LocalMobSave { kind: 1, pos: [4.5, 66.0, -3.5], yaw: 45.0, summoned: false, health: 10.0 },
            LocalMobSave { kind: 2, pos: [8.5, 67.0, -6.5], yaw: 90.0, summoned: true, health: 20.0 },
        ];
        let effects = vec![("minecraft:speed".to_string(), 1, 200)];
        let saved_maps = vec![maps::LocalMap::fresh(3, 10, -20, 1)];
        let campfire_saves = vec![LocalCampfireSave { x: 1, y: 2, z: 3, slots: vec![LocalSaveStack { slot: 0, item: "minecraft:potato".to_string(), state: 0, count: 1, ..Default::default() }], progress: vec![123, 0, 0, 0], total: vec![600, 0, 0, 0] }];
        let ender_saves = vec![LocalSaveStack { slot: 2, item: "minecraft:diamond".to_string(), state: 0, count: 5, ..Default::default() }];
        let jukebox_saves = vec![LocalJukeboxSave { x: 4, y: 70, z: 5, stack: Some(LocalSaveStack { slot: 0, item: "minecraft:music_disc_13".to_string(), state: 0, count: 1, ..Default::default() }), song: Some("13".to_string()), ticks: 77, playlist_pos: 2 }];
        let lectern_saves = vec![LocalLecternSave { x: 4, y: 71, z: 5, book: Some(LocalSaveStack { slot: 0, item: "minecraft:written_book".to_string(), state: 0, count: 1, ..Default::default() }), page: 2, page_count: 5 }];
        let note_saves = vec![LocalNoteSave { x: 6, y: 70, z: 5, instrument: "bass".to_string(), note: 12, powered: true }];
        let shelf_saves = vec![LocalShelfSave {
            x: 7, y: 70, z: 5,
            slots: vec![LocalSaveStack { slot: 4, item: "minecraft:enchanted_book".to_string(), state: 0, count: 1, damage: 0, components: LocalComponents { enchantments: vec![("minecraft:sharpness".to_string(), 3)], ..Default::default() } }],
            last_interacted: 4,
        }];
        let sign_saves = vec![signs::LocalSignSave {
            x: 8, y: 70, z: 5,
            front: signs::LocalSignText { lines: ["hello".to_string(), "world".to_string(), String::new(), String::new()], color: 14, glowing: true },
            back: signs::LocalSignText::default(),
            waxed: false,
        }];
        save_local_world(&path, &player, 45.0, -10.0, &edits, &inventory, &chests, 13, 7.5, 7000.0, true, &drops, &weather, Some([2.5, 72.0, 3.5]), 42, &mobs, 987654321, &effects, 6.0, &[], &LocalGamerules::default(), &saved_maps, &campfire_saves, &ender_saves, &jukebox_saves, &lectern_saves, &note_saves, &shelf_saves, &sign_saves);
        let text = std::fs::read_to_string(&path).unwrap();
        let parsed: LocalSave = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.blocks, edits);
        assert_eq!(parsed.enchant_seed, 987654321);
        assert_eq!(parsed.effects, effects);
        assert_eq!(parsed.absorption, 6.0);
        assert_eq!(parsed.ender_chest, ender_saves);
        assert_eq!(parsed.jukeboxes, jukebox_saves);
        assert_eq!(parsed.lecterns, lectern_saves);
        assert_eq!(parsed.notes, note_saves);
        assert_eq!(parsed.shelves, shelf_saves);
        assert_eq!(parsed.signs, sign_saves);
        let legacy_save: LocalSave = serde_json::from_str("{}").unwrap();
        assert!(legacy_save.ender_chest.is_empty());
        assert!(legacy_save.jukeboxes.is_empty());
        assert!(legacy_save.lecterns.is_empty());
        assert!(legacy_save.notes.is_empty());
        assert!(legacy_save.shelves.is_empty());
        assert!(legacy_save.signs.is_empty());
        assert_eq!(legacy_save.enchant_seed, 0);
        assert!(legacy_save.effects.is_empty());
        assert_eq!(legacy_save.absorption, 0.0);
        assert_eq!(parsed.player, [1.5, 70.0, -2.5, 45.0, -10.0]);
        assert_eq!(parsed.inventory, inventory);
        let legacy_stack: LocalSaveStack = serde_json::from_str("{\"slot\":0,\"item\":\"minecraft:dirt\",\"state\":0,\"count\":1}").unwrap();
        assert_eq!(legacy_stack.damage, 0);
        let legacy_drop: LocalDropSave = serde_json::from_str("{\"item\":\"minecraft:stone\",\"state\":0,\"count\":1,\"pos\":[0,0,0],\"velocity\":[0,0,0],\"age\":0,\"pickup_delay\":0}").unwrap();
        assert_eq!(legacy_drop.damage, 0);
        assert_eq!(parsed.chests, chests);
        assert_eq!(parsed.drops, drops);
        assert_eq!(parsed.weather, weather);
        assert_eq!(parsed.spawn, Some([2.5, 72.0, 3.5]));
        assert_eq!(parsed.xp, 42);
        assert_eq!(parsed.maps, saved_maps);
        assert!(legacy_save.maps.is_empty());
        assert_eq!(parsed.campfires, campfire_saves);
        assert!(legacy_save.campfires.is_empty());
        assert_eq!(parsed.mobs, mobs);
        assert_eq!(parsed.food, 13);
        assert!((parsed.health - 7.5).abs() < 1e-4);
        assert!((parsed.day_time - 7000.0).abs() < 1e-4);
        assert!(parsed.creative);
        // 旧存档缺少 food 字段时按满饥饿值读回。
        let legacy = "{\"player\":[0,0,0,0,0],\"blocks\":[],\"inventory\":[],\"chests\":[]}";
        let parsed_legacy: LocalSave = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed_legacy.food, 20);
        assert_eq!(parsed_legacy.health, 20.0);
        assert_eq!(parsed_legacy.day_time, 6000.0);
        assert!(!parsed_legacy.creative);
        assert!(parsed_legacy.drops.is_empty());
        assert_eq!(parsed_legacy.weather, LocalWeatherSave::default());
        assert_eq!(parsed_legacy.spawn, None);
        assert_eq!(parsed_legacy.xp, 0);
        assert!(parsed_legacy.mobs.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_mobs_snapshot_and_restore_keep_kind_position_yaw_and_summoned_hostiles() {
        let pig = xycl_game::builtin::entity_type_id("minecraft:pig").unwrap() as i32;
        let zombie = xycl_game::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let saved = vec![
            LocalMobSave { kind: pig, pos: [4.5, 66.0, -3.5], yaw: 45.0, summoned: false, health: 10.0 },
            LocalMobSave { kind: zombie, pos: [8.5, 67.0, -6.5], yaw: 90.0, summoned: true, health: 5.0 },
            LocalMobSave { kind: pig, pos: [f64::NAN, 66.0, 0.0], yaw: 0.0, summoned: false, health: 0.0 },
            LocalMobSave { kind: 999_999, pos: [0.0, 66.0, 0.0], yaw: 0.0, summoned: false, health: 0.0 },
        ];
        let mut mobs = xycl_game::mobs::LocalMobs::spawn([0.0, 64.0, 0.0], &[], 0, 1);
        let mut summoned = std::collections::HashSet::new();
        local_mobs_restore(&mut mobs, &saved, &mut summoned);
        assert_eq!(mobs.entities.len(), 2);
        assert_eq!(summoned.len(), 1);
        assert!(mobs.health.values().any(|v| (*v - 10.0).abs() < 1e-6));
        assert!(mobs.health.values().any(|v| (*v - 5.0).abs() < 1e-6));
        let snapshot = local_mobs_snapshot(&mobs.entities, &summoned, &mobs.health);
        assert_eq!(snapshot, saved[..2].to_vec());
        assert!(snapshot[1].summoned);
        assert!(!snapshot[0].summoned);
    }

    #[test]
    fn local_weather_rolls_and_transitions_rain_and_thunder() {
        let mut weather = LocalWeatherSave { kind: 0, rain: 0.0, thunder: 0.0, ticks: 100.0, seed: 7 };
        local_weather_step(&mut weather, 50.0);
        assert_eq!(weather.kind, 0);
        assert!((weather.ticks - 50.0).abs() < 1e-9);
        assert_eq!(weather.rain, 0.0);
        local_weather_step(&mut weather, 50.0);
        assert_eq!(weather.kind, 0);
        assert_eq!(weather.ticks, 0.0);
        local_weather_step(&mut weather, 1.0);
        let mut seed = 7u64;
        let pick = local_weather_random(&mut seed);
        let duration = local_weather_random(&mut seed);
        let roll = (pick % 100) as u8;
        let expected = if roll < 18 { 2 } else if roll < 62 { 1 } else { 0 };
        assert_eq!(weather.kind, expected);
        assert_eq!(weather.seed, seed);
        assert!(weather.ticks >= 3598.0 && weather.ticks <= 60000.0);
        let _ = duration;
        let mut rain = LocalWeatherSave { kind: 1, rain: 0.0, thunder: 0.0, ticks: 1000.0, seed: 7 };
        local_weather_step(&mut rain, 100.0);
        assert!((rain.rain - 1.0).abs() < 1e-6);
        assert_eq!(rain.thunder, 0.0);
        let mut storm = LocalWeatherSave { kind: 2, rain: 0.0, thunder: 0.0, ticks: 1000.0, seed: 7 };
        local_weather_step(&mut storm, 50.0);
        assert!((storm.rain - 0.5).abs() < 1e-6);
        assert!((storm.thunder - 0.5).abs() < 1e-6);
        let mut cleared = LocalWeatherSave { kind: 0, rain: 1.0, thunder: 0.4, ticks: 1000.0, seed: 7 };
        local_weather_step(&mut cleared, 45.0);
        assert!((cleared.rain - 0.55).abs() < 1e-6);
        assert_eq!(cleared.thunder, 0.0);
        let mut broken = LocalWeatherSave { kind: 9, rain: f32::NAN, thunder: f32::INFINITY, ticks: f64::NAN, seed: 0 };
        local_weather_step(&mut broken, f64::NAN);
        assert!(broken.kind <= 2 && broken.rain.is_finite() && broken.thunder.is_finite() && broken.ticks > 0.0);
    }

    #[test]
    fn local_weather_command_sets_state_and_validates() {
        let mut weather = LocalWeatherSave::default();
        let msg = parse_local_weather("rain", &mut weather);
        assert_eq!((weather.kind, weather.rain, weather.thunder), (1, 1.0, 0.0));
        assert!((weather.ticks - 12000.0).abs() < 1e-9);
        assert!(msg.contains("下雨") && msg.contains("600"));
        let msg = parse_local_weather("thunder 30", &mut weather);
        assert_eq!((weather.kind, weather.rain, weather.thunder), (2, 1.0, 1.0));
        assert!((weather.ticks - 600.0).abs() < 1e-9);
        assert!(msg.contains("雷雨") && msg.contains("30"));
        let msg = parse_local_weather("clear 5", &mut weather);
        assert_eq!((weather.kind, weather.rain, weather.thunder), (0, 0.0, 0.0));
        assert!((weather.ticks - 100.0).abs() < 1e-9);
        assert!(msg.contains("晴朗"));
        assert!(parse_local_weather("", &mut weather).starts_with("用法"));
        assert!(parse_local_weather("snow", &mut weather).starts_with("用法"));
        assert!(parse_local_weather("rain -5", &mut weather).contains("正数"));
        assert!(parse_local_weather("rain abc", &mut weather).contains("正数"));
        assert_eq!(weather.kind, 0);
    }

    #[test]
    fn local_drops_snapshot_and_restore_keep_entity_state() {
        let mut drops = xycl_game::drops::LocalDrops::new();
        let id = drops.spawn_with_damage("minecraft:stone", 7, 3, 42, [1.5, 64.0, 2.5], [0.25, 0.0, -0.5]);
        let meta = drops.meta.get_mut(&id).unwrap();
        meta.age = 42.0;
        meta.pickup_delay = 0.0;
        drops.spawn("minecraft:not_an_item", 0, 1, [0.0; 3], [0.0; 3]);
        let saved = local_drops_snapshot(&drops);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].item, "minecraft:stone");
        assert_eq!((saved[0].state, saved[0].count), (7, 3));
        assert_eq!(saved[0].damage, 42);
        assert_eq!(saved[0].pos, [1.5, 64.0, 2.5]);
        assert_eq!(saved[0].velocity, [0.25, 0.0, -0.5]);
        let restored = local_drops_from_save(&saved);
        assert_eq!(restored.entities.len(), 1);
        let e = restored.entities.values().next().unwrap();
        assert_eq!(e.item, Some((xycl_game::builtin::item_id("minecraft:stone").unwrap(), 3)));
        assert_eq!(e.pos, [1.5, 64.0, 2.5]);
        let meta = restored.meta.values().next().unwrap();
        assert_eq!(meta.state, 7);
        assert_eq!(meta.damage, 42);
        assert_eq!(meta.age, 42.0);
        assert_eq!(meta.pickup_delay, 0.0);
        // Out-of-range saved values are clamped instead of producing unusable entities.
        let clamped = local_drops_from_save(&[
            LocalDropSave { item: "minecraft:dirt".to_string(), state: -5, count: 0, damage: -3, components: LocalComponents::default(), pos: [0.0; 3], velocity: [0.0; 3], age: f64::NAN, pickup_delay: 99.0 },
            LocalDropSave { item: "minecraft:not_an_item".to_string(), state: 0, count: 1, damage: 0, components: LocalComponents::default(), pos: [0.0; 3], velocity: [0.0; 3], age: 0.0, pickup_delay: 0.0 },
        ]);
        assert_eq!(clamped.entities.len(), 1);
        let meta = clamped.meta.values().next().unwrap();
        assert_eq!(meta.state, 0);
        assert_eq!(meta.damage, 0);
        assert_eq!(meta.age, 0.0);
        assert_eq!(meta.pickup_delay, 5.0);
    }

    #[test]
    fn local_death_drops_spawn_inventory_with_damage() {
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:iron_pickaxe".to_string(), state: 0, count: 1, damage: 7 , ..Default::default() });
        inv.slots[10] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 10, damage: 0 , ..Default::default() });
        inv.slots[36] = Some(LocalStack { item: "minecraft:stone".to_string(), state: 5, count: 2, damage: 0 , ..Default::default() });
        inv.cursor = Some(LocalStack { item: "minecraft:bread".to_string(), state: 0, count: 4, damage: 0 , ..Default::default() });
        let mut drops = xycl_game::drops::LocalDrops::new();
        local_drop_inventory(&mut inv, &mut drops, [2.5, 64.0, 3.5]);
        assert!(inv.slots.iter().all(|s| s.is_none()));
        assert!(inv.cursor.is_none());
        assert_eq!(drops.entities.len(), 4);
        let mut found = Vec::new();
        for (id, e) in &drops.entities {
            let (item_id, count) = e.item.unwrap();
            let name = xycl_game::builtin::item_name(item_id).unwrap().to_string();
            let meta = drops.meta.get(id).unwrap();
            found.push((name, meta.state, count, meta.damage));
            assert!(e.pos[1] > 64.0);
        }
        found.sort();
        assert_eq!(found, vec![
            ("minecraft:bread".to_string(), 0, 4, 0),
            ("minecraft:dirt".to_string(), 0, 10, 0),
            ("minecraft:iron_pickaxe".to_string(), 0, 1, 7),
            ("minecraft:stone".to_string(), 5, 2, 0),
        ]);
    }

    #[test]
    fn local_drop_held_drops_one_or_all_and_keeps_damage() {
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack { item: "minecraft:iron_pickaxe".to_string(), state: 0, count: 1, damage: 17 , ..Default::default() });
        inv.slots[37] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 10, damage: 0 , ..Default::default() });
        let mut drops = xycl_game::drops::LocalDrops::new();
        let (item, count) = local_drop_held(&mut inv, &mut drops, 1, 0.0, 0.0, [2.5, 64.0, 3.5], false).unwrap();
        assert_eq!((item.as_str(), count), ("minecraft:dirt", 1));
        assert_eq!(inv.slots[37].as_ref().unwrap().count, 9);
        assert_eq!(drops.entities.len(), 1);
        let (id, entity) = drops.entities.iter().next().unwrap();
        let (item_id, dropped_count) = entity.item.unwrap();
        assert_eq!(xycl_game::builtin::item_name(item_id), Some("minecraft:dirt"));
        assert_eq!(dropped_count, 1);
        assert_eq!(drops.meta.get(id).unwrap().damage, 0);
        // 丢整组清空快捷栏槽位并保留工具伤害。
        let (item, count) = local_drop_held(&mut inv, &mut drops, 0, 0.0, 0.0, [2.5, 64.0, 3.5], true).unwrap();
        assert_eq!((item.as_str(), count), ("minecraft:iron_pickaxe", 1));
        assert!(inv.slots[36].is_none());
        assert!(drops.meta.values().any(|m| m.damage == 17));
        let (item, count) = local_drop_held(&mut inv, &mut drops, 1, 0.0, 0.0, [2.5, 64.0, 3.5], true).unwrap();
        assert_eq!((item.as_str(), count), ("minecraft:dirt", 9));
        assert!(inv.slots[37].is_none());
        assert_eq!(drops.entities.len(), 3);
        // 空槽和越界快捷栏不产生物品。
        assert!(local_drop_held(&mut inv, &mut drops, 1, 0.0, 0.0, [2.5, 64.0, 3.5], false).is_none());
        assert!(local_drop_held(&mut inv, &mut drops, 9, 0.0, 0.0, [2.5, 64.0, 3.5], false).is_none());
        assert_eq!(drops.entities.len(), 3);
    }

    #[test]
    fn local_drop_open_containers_drops_station_items_and_skips_derived_results() {
        let mut inv = LocalInventory::new(&[]);
        let s = |item: &str, count: i32, damage: i32| LocalStack { item: format!("minecraft:{item}"), state: 0, count, damage, components: LocalComponents::default() };
        inv.chest = Some(vec![Some(s("iron_sword", 1, 3)), None, Some(s("dirt", 64, 0))]);
        inv.table = Some(vec![Some(s("oak_planks", 4, 0)), Some(s("oak_log", 1, 0))]);
        inv.furnace = Some(vec![Some(s("raw_iron", 2, 0)), Some(s("coal", 3, 0)), Some(s("iron_ingot", 1, 0))]);
        inv.stonecutter = Some(vec![Some(s("stone", 5, 0)), Some(s("stone_bricks", 1, 0))]);
        inv.smithing = Some(vec![Some(s("netherite_upgrade_smithing_template", 1, 0)), Some(s("diamond_sword", 1, 0)), Some(s("netherite_ingot", 2, 0)), Some(s("netherite_sword", 1, 0))]);
        let mut crafter = vec![None; 10];
        for i in 0..9 { crafter[i] = Some(s("redstone", 1, 0)); }
        crafter[9] = Some(s("beacon", 1, 0));
        inv.crafter = Some(crafter);
        inv.anvil = Some(vec![Some(s("diamond_sword", 1, 2)), Some(s("dirt", 7, 0)), Some(s("diamond", 1, 0))]);
        inv.grindstone = Some(vec![Some(s("diamond_sword", 1, 5)), Some(s("diamond_sword", 1, 6)), Some(s("diamond_sword", 1, 0))]);
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut ender_chest = vec![None; 27];
        let chest_was_open = local_drop_open_containers(&mut inv, &mut drops, [2.5, 64.0, 3.5], &mut ender_chest);
        assert!(chest_was_open);
        assert!(inv.chest.is_none() && inv.table.is_none() && inv.furnace.is_none() && inv.stonecutter.is_none() && inv.smithing.is_none() && inv.crafter.is_none() && inv.anvil.is_none() && inv.grindstone.is_none());
        assert_eq!(drops.entities.len(), 23);
        let mut names: Vec<String> = Vec::new();
        for (id, e) in &drops.entities {
            let (item_id, _) = e.item.unwrap();
            let name = xycl_game::builtin::item_name(item_id).unwrap().to_string();
            if name == "minecraft:iron_sword" {
                assert_eq!(drops.meta.get(id).unwrap().damage, 3);
            }
            names.push(name);
        }
        assert!(!names.iter().any(|n| n == "minecraft:oak_planks" || n == "minecraft:stone_bricks" || n == "minecraft:netherite_sword" || n == "minecraft:beacon"));
        assert_eq!(names.iter().filter(|n| *n == "minecraft:redstone").count(), 9);
        assert_eq!(names.iter().filter(|n| *n == "minecraft:diamond_sword").count(), 4);
        let mut fresh = LocalInventory::new(&[]);
        assert!(!local_drop_open_containers(&mut fresh, &mut drops, [2.5, 64.0, 3.5], &mut ender_chest));
    }

    #[test]
    fn dropped_damaged_tool_pickup_preserves_damage_and_separates_stacks() {
        let mut inv = LocalInventory::new(&[]);
        assert_eq!(inv.add_with_damage("minecraft:iron_pickaxe", 0, 1, 7), 0);
        assert_eq!(inv.add_with_damage("minecraft:iron_pickaxe", 0, 1, 8), 0);
        let slots: Vec<(usize, i32)> = inv.slots.iter().enumerate().filter_map(|(i, s)| {
            s.as_ref().map(|s| (i, s.damage))
        }).collect();
        assert_eq!(slots, vec![(36, 7), (37, 8)]);
        assert_eq!(inv.add_with_damage("minecraft:dirt", 0, 2, 0), 0);
        assert_eq!(inv.add("minecraft:dirt", 0, 3), 0);
        let dirt = inv.slots.iter().flatten().find(|s| s.item == "minecraft:dirt").unwrap();
        assert_eq!((dirt.count, dirt.damage), (5, 0));
    }

    #[test]
    fn inventory_moves_preserve_tool_damage_and_can_fit_checks_damage() {
        let mut inv = LocalInventory::new(&[]);
        inv.furnace = Some(vec![
            Some(LocalStack { item: "minecraft:iron_pickaxe".to_string(), state: 0, count: 1, damage: 12 , ..Default::default() }),
            None,
            None,
        ]);
        inv.return_furnace();
        assert!(inv.furnace.is_none());
        let moved = inv.slots.iter().flatten().find(|s| s.item == "minecraft:iron_pickaxe").unwrap();
        assert_eq!((moved.count, moved.damage), (1, 12));

        let mut chest = vec![None; 27];
        chest[0] = Some(LocalStack { item: "minecraft:iron_shovel".to_string(), state: 0, count: 1, damage: 9 , ..Default::default() });
        inv.chest = Some(chest);
        inv.click_chest(0, 1);
        let chest = inv.take_chest().unwrap();
        assert!(chest[0].is_none());
        let shovel = inv.slots.iter().flatten().find(|s| s.item == "minecraft:iron_shovel").unwrap();
        assert_eq!((shovel.count, shovel.damage), (1, 9));

        let mut full = LocalInventory::new(&[]);
        for i in 9..=45 {
            full.slots[i] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 64, damage: 0 , ..Default::default() });
        }
        full.slots[44] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 10, damage: 0 , ..Default::default() });
        assert!(full.can_fit("minecraft:dirt", 0, 54, 0));
        assert!(!full.can_fit("minecraft:dirt", 0, 1, 5));
    }

    #[test]
    fn local_save_snapshot_keeps_held_chest_and_skips_cursor() {
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 10, count: 64, ..Default::default()});
        let mut closed = vec![None; 27];
        closed[4] = Some(LocalStack { item: "minecraft:bread".to_string(), state: 0, count: 3, ..Default::default()});
        let mut chests = std::collections::HashMap::new();
        chests.insert([1, 70, 2], closed);
        let mut open = vec![None; 27];
        open[9] = Some(LocalStack { item: "minecraft:apple".to_string(), state: 0, count: 2, ..Default::default()});
        inv.chest = Some(open);
        let (inv_save, chest_save, _ender_save) = local_save_snapshot(&inv, &chests, &[], Some([5, 70, 6])).unwrap();
        assert_eq!(inv_save.len(), 1);
        assert_eq!(inv_save[0].slot, 36);
        assert_eq!(inv_save[0].item, "minecraft:dirt");
        assert_eq!(chest_save.len(), 2);
        assert_eq!((chest_save[0].x, chest_save[0].y, chest_save[0].z), (1, 70, 2));
        assert_eq!(chest_save[0].slots[0].item, "minecraft:bread");
        assert_eq!((chest_save[1].x, chest_save[1].y, chest_save[1].z), (5, 70, 6));
        assert_eq!(chest_save[1].slots[0].slot, 9);
        assert_eq!(chest_save[1].slots[0].item, "minecraft:apple");
        // 光标拿着物品时跳过快照，避免存档丢失光标上的物品。
        inv.cursor = Some(LocalStack { item: "minecraft:stone".to_string(), state: 0, count: 1, ..Default::default()});
        assert!(local_save_snapshot(&inv, &chests, &[], Some([5, 70, 6])).is_none());
    }

    #[test]
    fn java_chunk_converts_into_world_chunk() {
        use xycl_game::anvil::{JavaBlock, JavaChunk, JavaSection};
        let table = xycl_render::blockstate::BlockStateTable::load();
        let stone = table.find_state("minecraft:stone", &[]).unwrap() as i32;
        let grass = table.find_state("minecraft:grass_block", &[("snowy", "false")]).unwrap() as i32;
        let mut values = vec![0u16; 4096];
        for (i, v) in values.iter_mut().enumerate() {
            *v = if i >> 8 == 15 { 1 } else { 0 };
        }
        let jc = JavaChunk {
            x: 3,
            z: -2,
            sections: vec![JavaSection {
                y: 4,
                palette: vec![
                    JavaBlock { name: "minecraft:stone".into(), props: vec![] },
                    JavaBlock { name: "minecraft:grass_block".into(), props: vec![("snowy".into(), "false".into())] },
                ],
                values,
            }],
        };
        let chunk = java_chunk_to_world(&jc, table).unwrap();
        assert_eq!((chunk.x, chunk.z), (3, -2));
        assert_eq!(chunk.sections.len(), 24);
        assert_eq!(chunk.sections[8].states.value(0), stone);
        assert_eq!(chunk.sections[8].states.value(15 << 8), grass);
        let mut world = xycl_game::world::World::default();
        world.insert_chunk(chunk);
        assert_eq!(world.block_state(3 * 16, 79, -2 * 16), grass as u32);
        assert_eq!(world.light_at(3 * 16, 79, -2 * 16), (0, 0));
        assert_eq!(world.light_at(3 * 16, 80, -2 * 16), (15, 0));
    }
    #[test]
    fn local_inventory_pickup_place_merge_and_quick_move() {
        let mut inv = LocalInventory::new(&[("minecraft:dirt".to_string(), 10)]);
        assert_eq!(inv.held(0).map(|s| s.count), Some(64));
        // pickup into cursor, place into main inventory
        inv.click(36, 0);
        assert!(inv.slots[36].is_none());
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(64));
        inv.click(9, 0);
        assert_eq!(inv.slots[9].as_ref().map(|s| s.count), Some(64));
        assert!(inv.cursor.is_none());
        // consume one from hotbar does not affect main slot 9
        inv.consume_held(0);
        assert_eq!(inv.slots[9].as_ref().map(|s| s.count), Some(64));
        // quick move main -> hotbar (empty now)
        inv.click(9, 1);
        assert!(inv.slots[9].is_none());
        assert_eq!(inv.slots[36].as_ref().map(|s| s.count), Some(64));
        // pickup partial merge: cursor 10, slot has 64 -> fills 64 cap
        inv.slots[10] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 10, count: 60, ..Default::default()});
        inv.cursor = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 10, count: 10, ..Default::default()});
        inv.click(10, 0);
        assert_eq!(inv.slots[10].as_ref().map(|s| s.count), Some(64));
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(6));
        inv.return_cursor();
        assert!(inv.cursor.is_none());
    }

    #[test]
    fn local_inventory_add_merges_then_fills_empty() {
        let mut inv = LocalInventory::new(&[("minecraft:dirt".to_string(), 10)]);
        inv.add("minecraft:dirt", 10, 40);
        assert_eq!(inv.slots[37].as_ref().map(|s| s.count), Some(40));
        inv.add("minecraft:dirt", 10, 30);
        assert_eq!(inv.slots[37].as_ref().map(|s| s.count), Some(64));
        assert_eq!(inv.slots[38].as_ref().map(|s| s.count), Some(6));
        inv.add("minecraft:glass", 0, 5);
        assert_eq!(inv.slots[39].as_ref().map(|s| s.item.as_str()), Some("minecraft:glass"));
    }

    #[test]
    fn tool_durability_consumes_breaks_and_preserves_damage() {
        assert_eq!(local_tool_max_damage("minecraft:wooden_pickaxe"), Some(59));
        assert_eq!(local_tool_max_damage("minecraft:diamond_pickaxe"), Some(1561));
        assert_eq!(local_tool_max_damage("minecraft:shears"), Some(238));
        assert_eq!(local_tool_max_damage("minecraft:dirt"), None);
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(LocalStack { item: "minecraft:wooden_pickaxe".to_string(), state: 0, count: 1, damage: 57, ..Default::default() });
        assert_eq!(local_damage_held_tool(&mut inv, 0), None);
        assert_eq!(inv.slots[36].as_ref().map(|s| s.damage), Some(58));
        assert_eq!(local_damage_held_tool(&mut inv, 0), Some("minecraft:wooden_pickaxe".to_string()));
        assert!(inv.slots[36].is_none());
        inv.slots[37] = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 4, ..Default::default() });
        assert_eq!(local_damage_held_tool(&mut inv, 1), None);
        assert_eq!(inv.slots[37].as_ref().map(|s| (s.count, s.damage)), Some((4, 0)));
        inv.slots[10] = Some(LocalStack { item: "minecraft:iron_sword".to_string(), state: 0, count: 1, damage: 7, ..Default::default() });
        inv.cursor = Some(LocalStack { item: "minecraft:iron_sword".to_string(), state: 0, count: 1, damage: 9, ..Default::default() });
        inv.return_cursor();
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[10].as_ref().map(|s| (s.count, s.damage)), Some((1, 7)));
        assert_eq!(inv.slots[9].as_ref().map(|s| (s.count, s.damage)), Some((1, 9)));
        inv.slots[12] = Some(LocalStack { item: "minecraft:iron_sword".to_string(), state: 0, count: 1, damage: 3, ..Default::default() });
        inv.cursor = Some(LocalStack { item: "minecraft:iron_sword".to_string(), state: 0, count: 1, damage: 3, ..Default::default() });
        inv.return_cursor();
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[12].as_ref().map(|s| (s.count, s.damage)), Some((2, 3)));
    }

    #[test]
    fn block_sound_kinds_match_vanilla_families() {
        assert_eq!(block_sound_kind("minecraft:stone"), "stone");
        assert_eq!(block_sound_kind("minecraft:grass_block"), "grass");
        assert_eq!(block_sound_kind("minecraft:oak_leaves"), "grass");
        assert_eq!(block_sound_kind("minecraft:dirt"), "gravel");
        assert_eq!(block_sound_kind("minecraft:gravel"), "gravel");
        assert_eq!(block_sound_kind("minecraft:sand"), "sand");
        assert_eq!(block_sound_kind("minecraft:snow_block"), "snow");
        assert_eq!(block_sound_kind("minecraft:glass"), "glass");
        assert_eq!(block_sound_kind("minecraft:white_wool"), "wool");
        assert_eq!(block_sound_kind("minecraft:oak_log"), "wood");
        assert_eq!(block_sound_kind("minecraft:oak_planks"), "wood");
        assert_eq!(block_sound_kind("minecraft:deepslate"), "deepslate");
        assert_eq!(block_sound_kind("minecraft:copper_block"), "copper");
        assert_eq!(block_sound_kind("minecraft:iron_block"), "metal");
    }

    #[test]
    fn local_crafting_consumes_inputs_and_quick_crafts() {
        let recipes = craft::Recipes::from_json(&[
            ("r1".to_string(), r##"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_log"},"pattern":["#"],"result":{"count":4,"id":"minecraft:oak_planks"}}"##.to_string()),
        ], &[]);
        let state_of = |item: &str| if item == "minecraft:oak_planks" { 7 } else { 0 };
        let mut inv = LocalInventory::new(&[("minecraft:oak_log".to_string(), 10)]);
        inv.click_craft(36, 0, &recipes, &state_of);
        inv.click_craft(1, 0, &recipes, &state_of);
        assert_eq!(inv.slots[1].as_ref().map(|s| s.count), Some(64));
        assert_eq!(inv.slots[0].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:oak_planks", 7, 4)));
        inv.click_craft(0, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_planks", 4)));
        assert_eq!(inv.slots[1].as_ref().map(|s| s.count), Some(63));
        assert_eq!(inv.slots[0].as_ref().map(|s| s.count), Some(4));
        inv.click_craft(0, 1, &recipes, &state_of);
        assert!(inv.slots[1].is_none());
        assert!(inv.slots[0].is_none());
        let total: i32 = (9..=44).filter_map(|i| inv.slots[i].as_ref()).filter(|s| s.item == "minecraft:oak_planks").map(|s| s.count).sum();
        assert_eq!(total, 252);
        inv.slots[2] = Some(LocalStack { item: "minecraft:stick".to_string(), state: 0, count: 5, ..Default::default()});
        inv.return_craft(&recipes, &state_of);
        assert!(inv.slots[2].is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:stick" && s.count == 5)));
    }

    #[test]
    fn local_crafting_applies_transmute_and_imbue_recipes() {
        let recipes = craft::Recipes::from_json(&[
            ("t".to_string(), r##"{"type":"minecraft:crafting_transmute","input":"#minecraft:shulker_boxes","material":"minecraft:black_dye","result":{"id":"minecraft:black_shulker_box"}}"##.to_string()),
            ("i".to_string(), r##"{"type":"minecraft:crafting_imbue","source":"minecraft:lingering_potion","material":"minecraft:arrow","result":{"id":"minecraft:tipped_arrow","count":8}}"##.to_string()),
        ], &[("data/minecraft/tags/item/shulker_boxes.json".to_string(), r##"{"values":["minecraft:white_shulker_box"]}"##.to_string())]);
        let state_of = |item: &str| if item == "minecraft:black_shulker_box" || item == "minecraft:tipped_arrow" { 11 } else { 0 };
        // 2x2 染色变换：白潜影盒 + 黑染料 → 黑潜影盒。
        let mut inv = LocalInventory::new(&[("minecraft:white_shulker_box".to_string(), 0), ("minecraft:black_dye".to_string(), 0)]);
        inv.click_craft(36, 0, &recipes, &state_of);
        inv.click_craft(1, 0, &recipes, &state_of);
        inv.click_craft(37, 0, &recipes, &state_of);
        inv.click_craft(2, 0, &recipes, &state_of);
        assert_eq!(inv.slots[0].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:black_shulker_box", 11, 1)));
        inv.click_craft(0, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:black_shulker_box", 1)));
        assert_eq!(inv.slots[1].as_ref().map(|s| s.count), Some(63));
        assert_eq!(inv.slots[2].as_ref().map(|s| s.count), Some(63));
        // 3x3 灌注：中心滞留药水 + 8 支箭 → 8 支药水箭。
        let mut inv = LocalInventory::new(&[]);
        inv.open_table(&recipes, &state_of);
        {
            let table = inv.table.as_mut().unwrap();
            for slot in [1, 2, 3, 4, 6, 7, 8, 9] {
                table[slot] = Some(LocalStack { item: "minecraft:arrow".into(), state: 0, count: 5, ..Default::default()});
            }
            table[5] = Some(LocalStack { item: "minecraft:lingering_potion".into(), state: 0, count: 2, ..Default::default()});
        }
        inv.recompute_table(&recipes, &state_of);
        assert_eq!(inv.table.as_ref().unwrap()[0].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:tipped_arrow", 11, 8)));
        inv.click_table(0, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:tipped_arrow", 8)));
        let table = inv.table.as_ref().unwrap();
        assert!(table[1..=9].iter().enumerate().all(|(i, c)| {
            let s = c.as_ref().unwrap();
            if i == 4 { s.item == "minecraft:lingering_potion" && s.count == 1 } else { s.item == "minecraft:arrow" && s.count == 4 }
        }));
    }

    #[test]
    fn local_crafting_table_uses_3x3_grid_and_remaps_inventory_slots() {
        let recipes = craft::Recipes::from_json(&[
            ("t".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_planks"},"pattern":["##","##"],"result":{"count":1,"id":"minecraft:crafting_table"}}"###.to_string()),
        ], &[]);
        let state_of = |item: &str| if item == "minecraft:crafting_table" { 9 } else { 7 };
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 8, ..Default::default()});
        // 2x2 合成格里的物品在打开合成台时退回背包
        inv.slots[1] = Some(LocalStack { item: "minecraft:stick".into(), state: 3, count: 2, ..Default::default()});
        inv.open_table(&recipes, &state_of);
        assert!(inv.slots[1].is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:stick" && s.count == 2)));
        {
            let table = inv.table.as_mut().unwrap();
            table[1] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 1, ..Default::default()});
            table[2] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 1, ..Default::default()});
            table[4] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 1, ..Default::default()});
            table[5] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 1, ..Default::default()});
        }
        inv.recompute_table(&recipes, &state_of);
        assert_eq!(inv.table.as_ref().unwrap()[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:crafting_table", 1)));
        inv.click_table(0, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.state)), Some(("minecraft:crafting_table", 9)));
        assert!(inv.table.as_ref().unwrap().iter().skip(1).all(|c| c.is_none()));
        // 屏幕槽 10 映射到背包槽 9
        inv.click_table(10, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_planks", 8)));
        inv.click_table(10, 0, &recipes, &state_of);
        assert_eq!(inv.slots[9].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_planks", 8)));
        let (screen, _) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!(screen.craft_width, 3);
        assert_eq!(screen.count, 46);
        assert!(screen.slots.iter().all(|(slot, ..)| (0..=45).contains(slot)));
        assert!(screen.slots.iter().any(|(slot, item, ..)| *slot == 10 && item == "minecraft:oak_planks"));
        // 关闭合成台退回输入格物品并恢复 2x2 合成
        inv.table.as_mut().unwrap()[1] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 2, ..Default::default()});
        inv.return_table(&recipes, &state_of);
        assert!(inv.table.is_none());
        inv.slots[1] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 7, count: 1, ..Default::default()});
        inv.recompute_craft(&recipes, &state_of);
        assert!(inv.slots[0].is_none());
    }

    #[test]
    fn local_commands_give_tp_and_time() {
        let mut inventory = LocalInventory::new(&[]);
        let mut player = xycl_game::Player::new([0.0, 64.0, 0.0], 0.0, 0.0);
        let mut day_time = 6000.0f64;
        let mut creative = false;
        let mut xp = 0i64;
        let state_of = |_item: &str| 0u32;
        let reply = local_command("give oak_planks 16", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已给予 16 个 oak planks"), "reply={reply}");
        let total: i32 = inventory.slots.iter().flatten().filter(|s| s.item == "minecraft:oak_planks").map(|s| s.count).sum();
        assert_eq!(total, 16);
        let reply = local_command("give minecraft:stick", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已给予 1 个 stick"), "reply={reply}");
        let reply = local_command("give potion 2", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已给予 2 个"), "reply={reply}");
        let potions = inventory.slots.iter().flatten().filter(|s| s.item == "minecraft:potion").collect::<Vec<_>>();
        assert_eq!(potions.len(), 1);
        assert_eq!(potions[0].count, 2);
        assert_eq!(potions[0].components.potion.as_deref(), Some("minecraft:water"));
        let reply = local_command("give not_an_item 3", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("未知物品"), "reply={reply}");
        let reply = local_command("give stick 0", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("数量必须"), "reply={reply}");
        let reply = local_command("tp ~1.5 100 -20", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已传送"), "reply={reply}");
        assert_eq!(player.position, [1.5, 100.0, -20.0]);
        assert_eq!(player.velocity, [0.0; 3]);
        let reply = local_command("tp not a coord", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("坐标必须是"), "reply={reply}");
        assert_eq!(player.position, [1.5, 100.0, -20.0]);
        let reply = local_command("time set noon", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("6000"), "reply={reply}");
        assert_eq!(day_time, 6000.0);
        local_command("time add 200", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert_eq!(day_time, 6200.0);
        local_command("time set midnight", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert_eq!(day_time, 18000.0);
        local_command("time set 25000", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert_eq!(day_time, 1000.0);
        let reply = local_command("gamemode creative", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("创造"), "reply={reply}");
        assert!(creative);
        let reply = local_command("gamemode bogus", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("用法"), "reply={reply}");
        assert!(creative);
        let reply = local_command("gm survival", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("生存"), "reply={reply}");
        assert!(!creative);
        let reply = local_command("gamemode 1", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(creative, "reply={reply}");
        let reply = local_command("bogus", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("未知或尚未支持的本地命令: /bogus"), "reply={reply}");
        let reply = local_command("help", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("/give") && reply.contains("/tp") && reply.contains("/time") && reply.contains("/gamemode"));
        assert!(reply.contains("/kill") && reply.contains("/spawnpoint"), "reply={reply}");
        assert!(reply.contains("/setblock") && reply.contains("/fill"), "reply={reply}");
        assert!(reply.contains("/xp"), "reply={reply}");
        assert!(reply.contains("/clear"), "reply={reply}");
    }

    #[test]
    fn local_clear_command_removes_matching_slots_and_cursor() {
        let mut inventory = LocalInventory::new(&[]);
        assert_eq!(inventory.add("minecraft:oak_planks", 0, 100), 0);
        assert_eq!(inventory.add("minecraft:dirt", 0, 10), 0);
        inventory.cursor = Some(LocalStack { item: "minecraft:dirt".to_string(), state: 0, count: 5, damage: 0 , ..Default::default() });
        let mut player = xycl_game::Player::new([0.0, 64.0, 0.0], 0.0, 0.0);
        let mut day_time = 6000.0f64;
        let mut creative = false;
        let mut xp = 0i64;
        let state_of = |_item: &str| 0u32;
        let count = |inventory: &LocalInventory, item: &str| -> i32 {
            inventory.slots.iter().flatten().filter(|s| s.item == item).map(|s| s.count).sum::<i32>()
                + inventory.cursor.as_ref().filter(|s| s.item == item).map_or(0, |s| s.count)
        };
        let reply = local_command("clear oak_planks 70", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已清除 70 个 oak planks"), "reply={reply}");
        assert_eq!(count(&inventory, "minecraft:oak_planks"), 30);
        assert_eq!(count(&inventory, "minecraft:dirt"), 15);
        let reply = local_command("clear minecraft:dirt 3", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已清除 3 个 dirt"), "reply={reply}");
        assert_eq!(inventory.cursor.as_ref().map(|s| s.count), Some(5));
        let reply = local_command("clear dirt 100", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已清除 12 个 dirt"), "reply={reply}");
        assert!(inventory.cursor.is_none());
        assert_eq!(count(&inventory, "minecraft:dirt"), 0);
        let before = count(&inventory, "minecraft:oak_planks");
        let reply = local_command("clear not_an_item", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("未知物品"), "reply={reply}");
        let reply = local_command("clear oak_planks 0", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("数量必须"), "reply={reply}");
        let reply = local_command("clear oak_planks 1 extra", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("用法"), "reply={reply}");
        assert_eq!(count(&inventory, "minecraft:oak_planks"), before);
        let reply = local_command("clear", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("已清除 30 个 物品"), "reply={reply}");
        assert!(inventory.slots[9..=45].iter().all(Option::is_none));
        assert!(inventory.cursor.is_none());
        let reply = local_command("clear", &mut player, &mut inventory, &mut day_time, &mut creative, &mut xp, &state_of);
        assert!(reply.contains("没有可清除的物品"), "reply={reply}");
    }

    #[test]
    fn parse_local_spawnpoint_validates_relative_coordinates() {
        assert_eq!(parse_local_spawnpoint("", [1.0, 64.0, 2.0]), Ok(None));
        assert_eq!(parse_local_spawnpoint("~2 70 ~-4", [1.0, 64.0, 2.0]), Ok(Some([3.0, 70.0, -2.0])));
        assert_eq!(parse_local_spawnpoint("10 999 -3", [0.0; 3]), Ok(Some([10.0, 320.0, -3.0])));
        assert_eq!(parse_local_spawnpoint("10 -999 -3", [0.0; 3]), Ok(Some([10.0, -64.0, -3.0])));
        assert!(parse_local_spawnpoint("1 2", [0.0; 3]).unwrap_err().contains("用法"));
        assert!(parse_local_spawnpoint("1 x 3", [0.0; 3]).unwrap_err().contains("坐标"));
    }

    #[test]
    fn local_setblock_and_fill_edit_world_and_save_edits() {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let dirt = table.find_state("minecraft:dirt", &[]).unwrap();
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: std::collections::HashMap::new(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        let mut edits: Vec<[i64; 4]> = Vec::new();
        let reply = local_setblock("~ ~ ~ stone", [4.9, 65.2, 7.8], &table, &mut world, &mut edits, &[]);
        assert!(reply.contains("已将方块设为 stone"), "{reply}");
        assert_eq!(world.block_state(4, 65, 7), stone);
        assert!(edits.iter().any(|e| e == &[4, 65, 7, stone as i64]));
        let reply = local_setblock("100 70 0 air", [0.0; 3], &table, &mut world, &mut edits, &[]);
        assert!(reply.contains("已将方块设为 air"), "{reply}");
        assert!(edits.iter().any(|e| e == &[100, 70, 0, 0]));
        let before = edits.len();
        let reply = local_setblock("4 66 7 no_such_block", [0.0; 3], &table, &mut world, &mut edits, &[]);
        assert!(reply.contains("未知方块"), "{reply}");
        assert_eq!(edits.len(), before);
        assert!(local_setblock("4 66 7", [0.0; 3], &table, &mut world, &mut edits, &[]).contains("用法"));
        let reply = local_fill("2 66 3 0 67 1 dirt", [0.0; 3], &table, &mut world, &mut edits, &[]);
        assert!(reply.contains("已填充 18 个 dirt"), "{reply}");
        for x in 0..=2 {
            for y in 66..=67 {
                for z in 1..=3 { assert_eq!(world.block_state(x, y, z), dirt, "dirt at {x} {y} {z}"); }
            }
        }
        assert!(edits.iter().any(|e| e == &[0, 66, 1, dirt as i64]));
        local_setblock("4 65 7 dirt", [0.0; 3], &table, &mut world, &mut edits, &[]);
        assert_eq!(edits.iter().filter(|e| e[0] == 4 && e[1] == 65 && e[2] == 7).count(), 1);
        assert!(edits.iter().any(|e| e == &[4, 65, 7, dirt as i64]));
        let before = edits.len();
        let reply = local_fill("0 -64 0 5000 0 0 stone", [0.0; 3], &table, &mut world, &mut edits, &[]);
        assert!(reply.contains("体积过大"), "{reply}");
        assert_eq!(edits.len(), before);
        assert!(local_fill("0 0 0 1 1 1", [0.0; 3], &table, &mut world, &mut edits, &[]).contains("用法"));
    }

    #[test]
    fn local_command_suggestions_cover_supported_commands_and_utf16_ranges() {
        fn texts(s: &xycl_game::client::CommandSuggestions) -> Vec<&str> { s.entries.iter().map(|(t, _)| t.as_str()).collect() }
        assert!(local_command_suggestions("give stone").entries.is_empty());
        let all = local_command_suggestions("/");
        assert_eq!((all.start, all.length), (0, 0));
        assert_eq!(texts(&all).len(), 17);
        assert!(texts(&all).contains(&"give"));
        assert!(texts(&all).contains(&"gamerule"));
        assert!(texts(&all).contains(&"effect"));
        assert!(texts(&all).contains(&"enchant"));
        assert!(texts(&all).contains(&"clear"));
        assert!(texts(&all).contains(&"xp"));
        assert!(texts(&all).contains(&"weather"));
        assert!(texts(&all).contains(&"fill"));
        assert!(texts(&all).contains(&"setblock"));
        let effect = local_command_suggestions("/effect ");
        assert_eq!(texts(&effect), vec!["clear", "give"]);
        let effects_hint = local_command_suggestions("/effect give ");
        assert_eq!((effects_hint.start, effects_hint.length), (12, 0));
        assert_eq!(texts(&effects_hint).len(), 41);
        assert!(texts(&effects_hint).contains(&"minecraft:speed"));
        let effect_filtered = local_command_suggestions("/effect give sp");
        assert_eq!(texts(&effect_filtered), vec!["minecraft:speed"]);
        assert_eq!((effect_filtered.start, effect_filtered.length), (12, 2));
        let enchants = local_command_suggestions("/enchant ");
        assert_eq!((enchants.start, enchants.length), (8, 0));
        assert_eq!(texts(&enchants).len(), 43);
        assert!(texts(&enchants).contains(&"minecraft:sharpness"));
        let sharpness = local_command_suggestions("/enchant sh");
        assert_eq!(texts(&sharpness), vec!["minecraft:sharpness"]);
        assert_eq!((sharpness.start, sharpness.length), (8, 2));
        let commands = local_command_suggestions("/g");
        assert_eq!((commands.start, commands.length), (0, 1));
        assert_eq!(texts(&commands), vec!["gamerule", "gamemode", "give", "gm"]);
        let items = local_command_suggestions("/give ");
        assert_eq!((items.start, items.length), (5, 0));
        assert_eq!(texts(&items).len(), 100);
        assert!(texts(&items).contains(&"minecraft:stone"));
        assert!(!texts(&items).contains(&"minecraft:air"));
        let filtered = local_command_suggestions("/give oak_p");
        assert_eq!((filtered.start, filtered.length), (5, 5));
        assert!(texts(&filtered).contains(&"minecraft:oak_planks"));
        assert!(texts(&filtered).iter().all(|name| name.starts_with("minecraft:oak_p")));
        let mobs = local_command_suggestions("/summon zom");
        assert_eq!((mobs.start, mobs.length), (7, 3));
        assert!(texts(&mobs).contains(&"minecraft:zombie"));
        let weather = local_command_suggestions("/weather th");
        assert_eq!(texts(&weather), vec!["thunder"]);
        assert_eq!((weather.start, weather.length), (8, 2));
        let weather = local_command_suggestions("/weather ");
        assert_eq!(texts(&weather), vec!["clear", "rain", "thunder"]);
        let time = local_command_suggestions("/time set ");
        assert_eq!((time.start, time.length), (9, 0));
        assert_eq!(texts(&time), vec!["day", "noon", "night", "midnight"]);
        assert!(local_command_suggestions("/time add ").entries.is_empty());
        assert_eq!(texts(&local_command_suggestions("/gm cr")), vec!["creative"]);
        assert_eq!(texts(&local_command_suggestions("/gamemode ")), vec!["survival", "creative"]);
        let rules = local_command_suggestions("/gamerule ");
        assert_eq!((rules.start, rules.length), (9, 0));
        assert_eq!(texts(&rules).len(), 8);
        assert!(texts(&rules).contains(&"keep_inventory"));
        assert_eq!(texts(&local_command_suggestions("/gamerule keep")), vec!["keep_inventory"]);
        let rule_values = local_command_suggestions("/gamerule keep_inventory ");
        assert_eq!((rule_values.start, rule_values.length), (24, 0));
        assert_eq!(texts(&rule_values), vec!["true", "false"]);
        let clear = local_command_suggestions("/clear st");
        assert_eq!((clear.start, clear.length), (6, 2));
        assert!(texts(&clear).contains(&"minecraft:stone"));
        assert!(texts(&local_command_suggestions("/clear ")).iter().all(|name| *name != "minecraft:air"));
        let setblock = local_command_suggestions("/setblock 1 2 3 st");
        assert_eq!((setblock.start, setblock.length), (15, 2));
        assert!(texts(&setblock).contains(&"minecraft:stone"));
        let blocks = local_command_suggestions("/setblock 1 2 3 ");
        assert_eq!((blocks.start, blocks.length), (15, 0));
        assert_eq!(texts(&blocks).len(), 100);
        let fill = local_command_suggestions("/fill 1 2 3 4 5 6 st");
        assert_eq!((fill.start, fill.length), (17, 2));
        assert!(texts(&fill).contains(&"minecraft:stone"));
        let unicode = local_command_suggestions("/give 石头");
        assert_eq!((unicode.start, unicode.length), (5, 2));
        assert!(unicode.entries.is_empty());
        assert!(local_command_suggestions("/kill ").entries.is_empty());
        assert_eq!(texts(&local_command_suggestions("/xp ")), vec!["query", "set"]);
        assert_eq!(texts(&local_command_suggestions("/xp s")), vec!["set"]);
        assert_eq!((local_command_suggestions("/xp q").start, local_command_suggestions("/xp q").length), (3, 1));
    }

    #[test]
    fn local_xp_progress_uses_vanilla_level_curve_and_command() {
        assert_eq!((local_xp_needed(0), local_xp_needed(14)), (7, 35));
        assert_eq!((local_xp_needed(15), local_xp_needed(29)), (37, 107));
        assert_eq!((local_xp_needed(30), local_xp_needed(31)), (112, 121));
        assert_eq!(local_xp_progress(0), (0, 0.0));
        assert_eq!(local_xp_progress(7), (1, 0.0));
        assert_eq!(local_xp_total_for_level(2), 16);
        let (level, progress) = local_xp_progress(10);
        assert_eq!(level, 1);
        assert!((progress - 3.0 / 9.0).abs() < 1e-6);
        let (level, progress) = local_xp_progress(315);
        assert_eq!((level, progress), (15, 0.0));
        let (level, progress) = local_xp_progress(1395);
        assert_eq!((level, progress), (30, 0.0));
        assert_eq!(local_xp_progress(-50), (0, 0.0));
        let mut xp = 0i64;
        let reply = local_xp_command("query", &mut xp);
        assert!(reply.contains("经验等级: 0"), "{reply}");
        let reply = local_xp_command("7", &mut xp);
        assert!(reply.contains("1 级"), "{reply}");
        assert_eq!(xp, 7);
        let reply = local_xp_command("add 3", &mut xp);
        assert!(reply.contains("10"), "{reply}");
        assert_eq!(xp, 10);
        local_xp_command("set 2L", &mut xp);
        assert_eq!(xp, 16);
        local_xp_command("add 1L", &mut xp);
        assert_eq!(xp, 27);
        local_xp_command("set 315", &mut xp);
        assert_eq!(local_xp_progress(xp), (15, 0.0));
        assert!(local_xp_command("set 0", &mut xp).contains("数量必须"));
        assert!(local_xp_command("set -5", &mut xp).contains("数量必须"));
        assert!(local_xp_command("abc", &mut xp).contains("用法"));
        assert!(local_xp_command("set", &mut xp).contains("用法"));
        assert!(local_xp_command("query extra", &mut xp).contains("用法"));
        assert!(local_xp_command("1000001", &mut xp).contains("数量必须"));
        assert_eq!(local_block_xp("minecraft:coal_ore"), 1);
        assert_eq!(local_block_xp("deepslate_diamond_ore"), 3);
        assert_eq!(local_block_xp("dirt"), 0);
    }

    #[test]
    fn local_recipe_book_lists_and_places_craftable_recipes() {
        let recipes = craft::Recipes::from_json(&[
            ("planks".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_log"},"pattern":["#"],"result":{"count":4,"id":"minecraft:oak_planks"}}"###.to_string()),
            ("sticks".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_planks"},"pattern":["#","#"],"result":{"count":4,"id":"minecraft:stick"}}"###.to_string()),
            ("table".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_planks"},"pattern":["##","##"],"result":{"count":1,"id":"minecraft:crafting_table"}}"###.to_string()),
            ("torch".to_string(), r###"{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:coal","minecraft:stick"],"result":{"count":4,"id":"minecraft:torch"}}"###.to_string()),
            ("wide".to_string(), r####"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_planks"},"pattern":["###","###","###"],"result":{"count":1,"id":"minecraft:iron_ingot"}}"####.to_string()),
        ], &[]);
        let state_of = |item: &str| match item {
            "minecraft:oak_planks" => 7,
            "minecraft:stick" => 8,
            "minecraft:crafting_table" => 9,
            "minecraft:torch" => 10,
            _ => 0,
        };
        let book = recipes.book_recipes(2);
        assert_eq!(book.len(), 4);
        assert!(book.iter().all(|r| r.kind == "shapeless" || (r.width <= 2 && r.height <= 2)));
        assert!(book.iter().all(|r| r.result != "minecraft:iron_ingot"));
        let planks_id = book.iter().find(|r| r.result == "minecraft:oak_planks").unwrap().id;
        let torch_id = book.iter().find(|r| r.result == "minecraft:torch").unwrap().id;
        // 仅可合成过滤：日志能合成木板，但没有木板所以木棍不可合成，没有煤炭所以火把不可合成。
        let mut inv = LocalInventory::new(&[("minecraft:oak_log".to_string(), 6)]);
        let json = local_recipe_list_json(&book, &recipes, true, &inv);
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        let names: Vec<&str> = parsed["recipes"].as_array().unwrap().iter().map(|r| r["result"]["id"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["minecraft:oak_planks"]);
        let json_all = local_recipe_list_json(&book, &recipes, false, &inv);
        let parsed_all: serde_json::Value = serde_json::from_str(&json_all).unwrap();
        assert_eq!(parsed_all["total"], 4);
        // 放入配方：一个原木变成 2x2 合成格里的原木，结果槽是 4 块木板；未消耗背包时再放失败。
        assert!(inv.place_book_recipe(&book, planks_id, &recipes, &state_of));
        assert_eq!(inv.slots[1].as_ref().map(|s| (s.item.as_str(), s.count as usize)), Some(("minecraft:oak_log", 1)));
        assert_eq!(inv.slots[0].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:oak_planks", 7, 4)));
        assert!(!inv.place_book_recipe(&book, torch_id, &recipes, &state_of));
        // 无序配方：煤炭 + 木棍放入两个格子得到 4 支火把。
        let mut inv = LocalInventory::new(&[("minecraft:coal".to_string(), 0), ("minecraft:stick".to_string(), 8)]);
        assert!(inv.place_book_recipe(&book, torch_id, &recipes, &state_of));
        assert!(inv.slots[1].is_some() && inv.slots[2].is_some() && inv.slots[3].is_none() && inv.slots[4].is_none());
        assert_eq!(inv.slots[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:torch", 4)));
        assert_eq!(inv.slots[36].as_ref().map(|s| s.count), Some(63));
        assert_eq!(inv.slots[37].as_ref().map(|s| s.count), Some(63));
        // 3x3 工作台：book_recipes(3) 包含 3x3 配方并放到正确格子。
        let book3 = recipes.book_recipes(3);
        assert_eq!(book3.len(), 5);
        let table3 = book3.iter().find(|r| r.result == "minecraft:crafting_table").unwrap().id;
        let mut inv = LocalInventory::new(&[("minecraft:oak_planks".to_string(), 7)]);
        inv.slots[36].as_mut().unwrap().count = 3;
        assert!(!inv.place_book_recipe(&book3, table3, &recipes, &state_of));
        inv.slots[36].as_mut().unwrap().count = 4;
        inv.open_table(&recipes, &state_of);
        assert!(inv.place_book_recipe(&book3, table3, &recipes, &state_of));
        let table = inv.table.as_ref().unwrap();
        assert!(table[1].is_some() && table[2].is_some() && table[4].is_some() && table[5].is_some());
        assert!(table[3].is_none() && table[6].is_none() && table[7].is_none());
        assert_eq!(table[0].as_ref().map(|s| (s.item.as_str(), s.state)), Some(("minecraft:crafting_table", 9)));
        assert!(inv.slots[36].is_none());
    }

    #[test]
    fn real_jar_recipe_book_places_common_recipes() {
        let path = std::path::Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let recipes = craft::load_from_jar(path).expect("load jar");
        let state_of = |_item: &str| 0u32;
        let book = recipes.book_recipes(2);
        let planks = book.iter().find(|r| r.result == "minecraft:oak_planks").expect("planks recipe").id;
        let torch = book.iter().find(|r| r.result == "minecraft:torch").expect("torch recipe").id;
        let mut inv = LocalInventory::new(&[("minecraft:oak_log".to_string(), 0)]);
        // 只有原木时“仅可合成”只列出木板类配方。
        let filtered: serde_json::Value = serde_json::from_str(&local_recipe_list_json(&book, &recipes, true, &inv)).unwrap();
        let names: Vec<&str> = filtered["recipes"].as_array().unwrap().iter().map(|r| r["result"]["id"].as_str().unwrap()).collect();
        assert!(names.contains(&"minecraft:oak_planks"), "names={names:?}");
        assert!(!names.contains(&"minecraft:stick"));
        assert!(!names.contains(&"minecraft:torch"));
        // 从配方书放入木板配方：合成格 1 为原木，结果槽 0 为 4 块木板。
        assert!(inv.place_book_recipe(&book, planks, &recipes, &state_of));
        assert_eq!(inv.slots[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_planks", 4)));
        assert_eq!(inv.slots[1].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_log", 1)));
        assert!(!inv.place_book_recipe(&book, torch, &recipes, &state_of));
        // 3x3 工作台配方也能从配方书放入。
        let book3 = recipes.book_recipes(3);
        let pickaxe = book3.iter().find(|r| r.result == "minecraft:iron_pickaxe").expect("pickaxe recipe").id;
        let mut inv = LocalInventory::new(&[
            ("minecraft:iron_ingot".to_string(), 0),
            ("minecraft:stick".to_string(), 0),
        ]);
        inv.open_table(&recipes, &state_of);
        assert!(inv.place_book_recipe(&book3, pickaxe, &recipes, &state_of));
        let table = inv.table.as_ref().unwrap();
        assert!(table[1].is_some() && table[2].is_some() && table[3].is_some() && table[5].is_some() && table[8].is_some());
        assert!(table[4].is_none() && table[6].is_none() && table[7].is_none() && table[9].is_none());
        assert_eq!(table[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:iron_pickaxe", 1)));
    }

    #[test]
    fn local_crafter_crafts_and_only_disables_empty_cells() {
        let recipes = craft::Recipes::from_json(&[
            ("p".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_log"},"pattern":["#"],"result":{"count":4,"id":"minecraft:oak_planks"}}"###.to_string()),
        ], &[]);
        let state_of = |item: &str| if item == "minecraft:oak_planks" { 7 } else { 6 };
        let mut inv = LocalInventory::new(&[("minecraft:oak_log".to_string(), 6)]);
        inv.open_crafter(&recipes, &state_of);
        // 屏幕槽 36 = 快捷栏 0（背包槽 36）；把原木放到合成器格 1。
        inv.click_crafter(36, 0, &recipes, &state_of);
        inv.click_crafter(1, 0, &recipes, &state_of);
        let result = inv.crafter.as_ref().unwrap()[9].clone().unwrap();
        assert_eq!((result.item.as_str(), result.count), ("minecraft:oak_planks", 4));
        // 空槽 0 可禁用；已有物品的槽 1 禁用会被忽略。
        inv.set_crafter_slot(0, false, &recipes, &state_of);
        assert!(inv.crafter_disabled[0]);
        inv.set_crafter_slot(1, false, &recipes, &state_of);
        assert!(!inv.crafter_disabled[1]);
        inv.set_crafter_slot(0, true, &recipes, &state_of);
        assert!(!inv.crafter_disabled[0]);
        assert_eq!(inv.crafter.as_ref().unwrap()[9].as_ref().map(|s| s.count), Some(4));
        // 取结果：光标得到 4 块木板，输入格原木 64 → 63。
        inv.click_crafter(45, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:oak_planks", 4)));
        assert_eq!(inv.crafter.as_ref().unwrap()[1].as_ref().map(|s| s.count), Some(63));
        let (screen, _) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!((screen.menu, screen.count, screen.craft_width), (7, 46, 0));
        assert_eq!(screen.properties.iter().filter(|(_, v)| *v == 0).count() >= 9, true);
        assert!(screen.slots.iter().any(|(slot, item, ..)| *slot == 45 && item == "minecraft:oak_planks"));
        // 把结果放回快捷栏，关闭合成器时输入格原木退回背包。
        inv.click_crafter(36, 0, &recipes, &state_of);
        inv.return_crafter(&recipes, &state_of);
        assert!(inv.crafter.is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:oak_log")));
    }

    #[test]
    fn local_stonecutter_selects_and_takes_recipe() {
        let recipes = craft::Recipes::from_json(&[
            ("a".to_string(), r##"{"type":"minecraft:stonecutting","ingredient":"minecraft:stone","result":{"id":"minecraft:stone_slab","count":2}}"##.to_string()),
            ("b".to_string(), r##"{"type":"minecraft:stonecutting","ingredient":"minecraft:stone","result":{"id":"minecraft:stone_bricks"}}"##.to_string()),
            ("c".to_string(), r##"{"type":"minecraft:stonecutting","ingredient":"minecraft:oak_log","result":{"id":"minecraft:oak_planks"}}"##.to_string()),
        ], &[]);
        let state_of = |item: &str| match item {
            "minecraft:stone" => 3,
            "minecraft:stone_slab" => 4,
            "minecraft:stone_bricks" => 5,
            _ => 0,
        };
        assert_eq!(recipes.stonecutting_count(), 3);
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:stone".into(), state: 3, count: 16, ..Default::default()});
        inv.open_stonecutter(&recipes, &state_of);
        assert!(inv.stonecutter_open());
        // 屏幕槽 2 映射到背包槽 9：拿起石头放入输入槽 0。
        inv.click_stonecutter(2, 0, &recipes, &state_of);
        inv.click_stonecutter(0, 0, &recipes, &state_of);
        assert_eq!(inv.stonecutter_list.len(), 2);
        assert_eq!(inv.stonecutter_selected, -1);
        assert!(inv.stonecutter.as_ref().unwrap()[1].is_none());
        // 选中第二项（石砖），结果槽出现石砖；无效按钮 id 被忽略。
        inv.select_stonecutter(1, &recipes, &state_of);
        inv.select_stonecutter(9, &recipes, &state_of);
        assert_eq!(inv.stonecutter_selected, 1);
        assert_eq!(inv.stonecutter.as_ref().unwrap()[1].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:stone_bricks", 5, 1)));
        inv.click_stonecutter(1, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:stone_bricks", 1)));
        assert_eq!(inv.stonecutter.as_ref().unwrap()[0].as_ref().map(|s| s.count), Some(15));
        // 状态快照：menu 25、38 槽、selected 写入 properties[0]。
        let (screen, cursor) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!(screen.menu, 25);
        assert_eq!(screen.title, "container.stonecutter");
        assert_eq!(screen.count, 38);
        assert_eq!(screen.properties, vec![(0, 1)]);
        assert!(screen.slots.iter().any(|(slot, item, ..)| *slot == 0 && item == "minecraft:stone"));
        assert!(screen.slots.iter().all(|(slot, ..)| *slot != 2));
        assert_eq!(cursor.as_ref().map(|c| c.0.as_str()), Some("minecraft:stone_bricks"));
        // 关闭切石机：输入退回背包，界面关闭。
        inv.return_stonecutter(&recipes, &state_of);
        assert!(inv.stonecutter.is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:stone" && s.count == 15)));
    }

    #[test]
    fn local_smithing_table_transforms_with_template_base_and_addition() {
        let recipes = craft::Recipes::from_json(&[
            ("a".to_string(), r##"{"type":"minecraft:smithing_transform","template":"minecraft:netherite_upgrade_smithing_template","base":"minecraft:diamond_axe","addition":"minecraft:netherite_ingot","result":{"id":"minecraft:netherite_axe"}}"##.to_string()),
        ], &[]);
        let state_of = |item: &str| match item {
            "minecraft:netherite_upgrade_smithing_template" => 10,
            "minecraft:diamond_axe" => 11,
            "minecraft:netherite_ingot" => 12,
            "minecraft:netherite_axe" => 13,
            _ => 0,
        };
        assert_eq!(recipes.smithing_count(), 1);
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:netherite_upgrade_smithing_template".into(), state: 10, count: 2, ..Default::default()});
        inv.slots[10] = Some(LocalStack { item: "minecraft:diamond_axe".into(), state: 11, count: 1, damage: 5, components: LocalComponents { name: Some("Chopper".into()), enchantments: vec![("minecraft:sharpness".into(), 3)], ..Default::default() }, ..Default::default()});
        inv.slots[11] = Some(LocalStack { item: "minecraft:netherite_ingot".into(), state: 12, count: 3, ..Default::default()});
        inv.slots[12] = Some(LocalStack { item: "minecraft:diamond_axe".into(), state: 11, count: 1, ..Default::default()});
        inv.open_smithing(&recipes, &state_of);
        assert!(inv.smithing_open());
        // 屏幕槽 4/5/6 映射到背包 9/10/11：依次放入模板、钻石斧、下界合金锭。
        inv.click_smithing(4, 0, &recipes, &state_of);
        inv.click_smithing(0, 0, &recipes, &state_of);
        inv.click_smithing(5, 0, &recipes, &state_of);
        inv.click_smithing(1, 0, &recipes, &state_of);
        inv.click_smithing(6, 0, &recipes, &state_of);
        inv.click_smithing(2, 0, &recipes, &state_of);
        assert!(inv.cursor.is_none());
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 22);
        assert_eq!(screen.title, "container.smithing");
        assert_eq!(screen.count, 40);
        assert!(screen.slots.iter().any(|(slot, item, _, count)| *slot == 3 && item == "minecraft:netherite_axe" && *count == 1));
        let forged = inv.smithing.as_ref().unwrap()[3].clone().unwrap();
        assert_eq!(forged.damage, 5);
        assert_eq!(forged.components.name.as_deref(), Some("Chopper"));
        assert_eq!(forged.components.enchantments, vec![("minecraft:sharpness".to_string(), 3)]);
        // 结果槽快速移动：直接进背包并消耗三件原料各 1 个。
        inv.click_smithing(3, 1, &recipes, &state_of);
        let inv_has_axe = (9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:netherite_axe"));
        assert!(inv_has_axe);
        let inputs: Vec<Option<i32>> = inv.smithing.as_ref().unwrap()[..3].iter().map(|s| s.as_ref().map(|s| s.count)).collect();
        assert_eq!(inputs, vec![Some(1), None, Some(2)]);
        // 再放一把钻石斧并取走结果：结果进光标，剩余模板/锭各减 1。
        inv.click_smithing(7, 0, &recipes, &state_of);
        inv.click_smithing(1, 0, &recipes, &state_of);
        inv.click_smithing(3, 0, &recipes, &state_of);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:netherite_axe", 13, 1)));
        let inputs: Vec<Option<i32>> = inv.smithing.as_ref().unwrap()[..3].iter().map(|s| s.as_ref().map(|s| s.count)).collect();
        assert_eq!(inputs, vec![None, None, Some(1)]);
        // 关闭锻造台：剩余原料退回背包，界面关闭。
        inv.return_smithing(&recipes, &state_of);
        assert!(inv.smithing.is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:netherite_ingot" && s.count == 1)));
    }

    #[test]
    fn local_furnace_smelts_with_fuel_and_maps_screen_slots() {
        let recipes = craft::Recipes::from_json(&[
            ("s".to_string(), r##"{"type":"minecraft:smelting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":2,"experience":0.7}"##.to_string()),
        ], &[]);
        let state_of = |item: &str| match item {
            "minecraft:raw_iron" => 5,
            "minecraft:coal" => 6,
            "minecraft:iron_ingot" => 7,
            _ => 0,
        };
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:raw_iron".into(), state: 5, count: 5, ..Default::default()});
        inv.slots[10] = Some(LocalStack { item: "minecraft:coal".into(), state: 6, count: 6, ..Default::default()});
        inv.open_furnace(craft::CookingStation::Furnace, &recipes, &state_of);
        assert!(inv.furnace_open());
        // 屏幕槽 3..=38 映射到背包 9..=44：拿起矿铁放入输入槽。
        inv.click_furnace(3, 0);
        inv.click_furnace(0, 0);
        // 拿起煤放入燃料槽。
        inv.click_furnace(4, 0);
        inv.click_furnace(1, 0);
        assert_eq!(inv.furnace.as_ref().unwrap()[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:raw_iron", 5)));
        assert_eq!(inv.furnace.as_ref().unwrap()[1].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:coal", 6)));
        inv.tick_furnace(&recipes, &state_of);
        assert_eq!(inv.furnace_burn, 1600);
        assert_eq!(inv.furnace_burn_total, 1600);
        assert_eq!(inv.furnace_cook_total, 2);
        assert_eq!(inv.furnace_cook, 1);
        assert_eq!(inv.furnace.as_ref().unwrap()[1].as_ref().map(|s| s.count), Some(5));
        inv.tick_furnace(&recipes, &state_of);
        let furnace = inv.furnace.as_ref().unwrap();
        assert_eq!(furnace[2].as_ref().map(|s| (s.item.as_str(), s.state, s.count)), Some(("minecraft:iron_ingot", 7, 1)));
        assert_eq!(furnace[0].as_ref().map(|s| s.count), Some(4));
        assert_eq!(inv.furnace_cook, 0);
        // 结果槽取到光标，再放到屏幕槽 3（背包槽 9）。
        inv.click_furnace(2, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:iron_ingot", 1)));
        inv.click_furnace(3, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[9].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:iron_ingot", 1)));
        // 状态快照：menu 15、39 槽、燃烧/烹饪进度写入 properties。
        let (screen, _) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!(screen.menu, 15);
        assert_eq!(screen.count, 39);
        assert_eq!(screen.title, "container.furnace");
        assert_eq!(screen.properties[0], (0, inv.furnace_burn as i16));
        assert_eq!(screen.properties[2], (2, 0));
        assert!(screen.slots.iter().all(|(slot, ..)| (0..=38).contains(slot)));
        // 关闭熔炉退回物品并清空进度。
        inv.return_furnace();
        assert!(!inv.furnace_open());
        assert_eq!(inv.furnace_burn, 0);
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:raw_iron" && s.count == 4)));
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:coal" && s.count == 5)));
    }

    #[test]
    fn local_brewing_converts_water_and_returns_bottles_on_close() {
        let recipes = craft::Recipes::from_json(&[
            ("awkward".to_string(), r##"{"type":"minecraft:brewing","input":{"item":"minecraft:potion","potion_contents":{"potions":"minecraft:water"}},"reagent":{"item":"minecraft:nether_wart"},"output":{"id":"minecraft:potion","components":{"minecraft:potion_contents":{"potion":"minecraft:awkward"}}}}"##.to_string()),
        ], &[]);
        assert_eq!(recipes.brewing_count(), 1);
        assert!(recipes.is_brewing_reagent("minecraft:nether_wart"));
        assert_eq!(recipes.brew("minecraft:potion", Some("minecraft:water"), "minecraft:nether_wart"), Some(("minecraft:potion".to_string(), Some("minecraft:awkward".to_string()))));
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:potion".into(), state: 0, count: 2, components: LocalComponents { potion: Some("minecraft:water".into()), ..Default::default() }, ..Default::default() });
        inv.slots[10] = Some(LocalStack { item: "minecraft:nether_wart".into(), state: 0, count: 3, ..Default::default() });
        inv.slots[11] = Some(LocalStack { item: "minecraft:blaze_powder".into(), state: 0, count: 1, ..Default::default() });
        inv.open_brewing(&recipes, &state_of);
        assert!(inv.brewing_open());
        inv.click_brewing(5, 1, &recipes);
        inv.click_brewing(6, 1, &recipes);
        inv.click_brewing(7, 1, &recipes);
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 12);
        assert_eq!(screen.title, "container.brewing");
        assert_eq!(screen.count, 41);
        assert_eq!(screen.properties, vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
        inv.tick_brewing(&recipes, 1);
        assert_eq!(inv.brew_fuel, 19);
        assert_eq!(inv.brew_time, 400);
        assert_eq!(inv.brew_total, 400);
        inv.tick_brewing(&recipes, 400);
        let brewing = inv.brewing.as_ref().unwrap();
        let merged = brewing[0].as_ref().unwrap();
        assert_eq!(merged.item, "minecraft:potion");
        assert_eq!(merged.count, 2);
        assert_eq!(merged.components.potion.as_deref(), Some("minecraft:awkward"));
        assert!(brewing[1].is_none());
        assert!(brewing[2].is_none());
        assert_eq!(brewing[3].as_ref().unwrap().item, "minecraft:nether_wart");
        assert_eq!(brewing[3].as_ref().unwrap().count, 2);
        assert!(brewing[4].is_none());
        assert_eq!(inv.brew_time, 0);
        assert_eq!(inv.brew_fuel, 19);
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.properties[1], (1, 19));
        inv.return_brewing(&recipes, &state_of);
        assert!(!inv.brewing_open());
        let awkward: Vec<&LocalStack> = inv.slots.iter().flatten().filter(|s| s.components.potion.as_deref() == Some("minecraft:awkward")).collect();
        assert_eq!(awkward.len(), 1);
        assert_eq!(awkward[0].count, 2);
        assert_eq!(inv.brew_fuel, 0);
    }

    #[test]
    fn local_blast_furnace_and_smoker_use_their_own_recipes() {
        let recipes = craft::Recipes::from_json(&[
            ("s".to_string(), r##"{"type":"minecraft:smelting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":200}"##.to_string()),
            ("b".to_string(), r##"{"type":"minecraft:blasting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":2}"##.to_string()),
            ("k".to_string(), r##"{"type":"minecraft:smoking","ingredient":"minecraft:beef","result":{"id":"minecraft:cooked_beef"},"cookingtime":2}"##.to_string()),
        ], &[]);
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:raw_iron".into(), state: 0, count: 1, ..Default::default()});
        inv.slots[10] = Some(LocalStack { item: "minecraft:coal".into(), state: 0, count: 2, ..Default::default()});
        inv.open_furnace(craft::CookingStation::BlastFurnace, &recipes, &state_of);
        inv.click_furnace(3, 0); inv.click_furnace(0, 0);
        inv.click_furnace(4, 0); inv.click_furnace(1, 0);
        inv.tick_furnace(&recipes, &state_of);
        assert_eq!((inv.furnace_burn_total, inv.furnace_cook_total, inv.furnace_cook), (1600, 2, 1));
        inv.tick_furnace(&recipes, &state_of);
        let furnace = inv.furnace.as_ref().unwrap();
        assert_eq!(furnace[2].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:iron_ingot", 1)));
        let (screen, _) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!((screen.menu, screen.title.as_str()), (11, "container.blast_furnace"));
        assert_eq!(screen.properties[2], (2, 0));
        inv.return_furnace();
        assert!(!inv.furnace_open());
        // 烟熏炉只接受 smoking 配方：牛肉烤熟，生铁不烧。
        inv.slots[9] = Some(LocalStack { item: "minecraft:beef".into(), state: 0, count: 1, ..Default::default()});
        inv.slots[10] = Some(LocalStack { item: "minecraft:coal".into(), state: 0, count: 4, ..Default::default()});
        inv.open_furnace(craft::CookingStation::Smoker, &recipes, &state_of);
        assert_eq!(local_screen_snapshot(&inv).0.unwrap().title, "container.smoker");
        inv.click_furnace(3, 0); inv.click_furnace(0, 0);
        inv.click_furnace(4, 0); inv.click_furnace(1, 0);
        inv.tick_furnace(&recipes, &state_of);
        inv.tick_furnace(&recipes, &state_of);
        let furnace = inv.furnace.as_ref().unwrap();
        assert_eq!(furnace[2].as_ref().map(|s| s.item.as_str()), Some("minecraft:cooked_beef"));
        let (screen, _) = local_screen_snapshot(&inv);
        assert_eq!(screen.unwrap().menu, 23);
        inv.return_furnace();
        inv.slots[9] = Some(LocalStack { item: "minecraft:raw_iron".into(), state: 0, count: 1, ..Default::default()});
        inv.slots[10] = Some(LocalStack { item: "minecraft:coal".into(), state: 0, count: 4, ..Default::default()});
        inv.open_furnace(craft::CookingStation::Smoker, &recipes, &state_of);
        inv.click_furnace(3, 0); inv.click_furnace(0, 0);
        inv.click_furnace(4, 0); inv.click_furnace(1, 0);
        inv.tick_furnace(&recipes, &state_of);
        assert_eq!(inv.furnace.as_ref().unwrap()[2], None);
        assert_eq!(inv.furnace_burn, 0);
    }

    #[test]
    fn local_chest_stores_items_and_maps_screen_slots() {
        let recipes = craft::Recipes::default();
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:cobblestone".into(), state: 4, count: 12, ..Default::default()});
        inv.open_chest(vec![], &recipes, &state_of);
        assert!(inv.chest_open());
        assert_eq!(inv.chest.as_ref().map(|c| c.len()), Some(27));
        // 屏幕槽 27 映射到背包 9；拿起后再放到箱子槽 5。
        inv.click_chest(27, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:cobblestone", 12)));
        inv.click_chest(5, 0);
        assert!(inv.cursor.is_none());
        assert!(inv.slots[9].is_none());
        let (screen, _) = local_screen_snapshot(&inv);
        let screen = screen.unwrap();
        assert_eq!(screen.menu, 2);
        assert_eq!(screen.count, 63);
        assert_eq!(screen.title, "container.chest");
        assert!(screen.properties.is_empty());
        assert!(screen.slots.iter().any(|(slot, item, _, count)| *slot == 5 && item == "minecraft:cobblestone" && *count == 12));
        // 箱子槽 mode 1 快速移回背包 9..=35，再放回箱子并关闭。
        inv.click_chest(5, 1);
        assert_eq!(inv.slots[36].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:cobblestone", 12)));
        assert!(inv.chest.as_ref().unwrap()[5].is_none());
        // 屏幕槽 54 映射到快捷栏 36，再放到箱子槽 26 并关闭。
        inv.click_chest(54, 0);
        inv.click_chest(26, 0);
        let contents = inv.take_chest().unwrap();
        assert!(!inv.chest_open());
        assert_eq!(contents[26].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:cobblestone", 12)));
    }

    #[test]
    fn local_hunger_drains_regens_starves_and_eats_food() {
        let mut food = 20;
        let mut health = 20.0f32;
        let (mut food_ticks, mut regen_ticks, mut starve_ticks) = (0.0, 0.0, 0.0);
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, true, 30.0);
        assert_eq!(food, 19);
        food = 18;
        health = 10.0;
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, true, 4.0);
        assert_eq!((food, health), (18, 11.0));
        food = 0;
        health = 2.0;
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, true, 8.0);
        assert_eq!((food, health), (0, 1.0));
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, true, 8.0);
        assert_eq!(health, 1.0);
        food = 10;
        assert!(local_eat(&mut food, "minecraft:cooked_beef"));
        assert_eq!(food, 18);
        assert!(!local_eat(&mut food, "minecraft:stone"));
        food = 20;
        assert!(!local_eat(&mut food, "minecraft:bread"));
        assert_eq!(food, 20);
        // 饥饿效果加快食物消耗：等级 2（amplifier+1=3）时 30 秒间隔变为 10 秒。
        food = 10;
        food_ticks = 0.0;
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, Some(2), true, 10.0);
        assert_eq!(food, 9);
    }

    #[test]
    fn local_food_effects_absorption_and_containers_use_26_4_rules() {
        // 始终可食用物品在饥饿值满时也可吃；普通食物不行。
        let mut food = 20;
        assert!(local_eat(&mut food, "minecraft:golden_apple"));
        assert_eq!(food, 20);
        assert!(local_eat(&mut food, "minecraft:milk_bucket"));
        assert_eq!(food, 20);
        food = 10;
        assert!(local_eat(&mut food, "minecraft:mushroom_stew"));
        assert_eq!(food, 16);
        assert_eq!(craft::food_nutrition("minecraft:poisonous_potato"), Some(2));
        assert_eq!(craft::food_nutrition("minecraft:glow_berries"), Some(2));
        food = 19;
        assert!(local_eat(&mut food, "minecraft:poisonous_potato"));
        assert_eq!(food, 20);

        // 金苹果：再生 100 刻 I + 吸收 2400 刻 I；护盾上限 4。
        let mut active = Vec::new();
        let mut rng = 0x99u64;
        assert!(!food::apply("minecraft:golden_apple", &mut active, &mut rng));
        assert_eq!(potion::amplifier(&active, "regeneration"), Some(1));
        assert_eq!(potion::amplifier(&active, "absorption"), Some(0));
        assert_eq!(local_absorption_cap(potion::amplifier(&active, "absorption")), 4.0);
        assert_eq!(local_absorption_cap(Some(3)), 16.0);
        assert_eq!(local_absorption_cap(Some(9)), 16.0);
        assert_eq!(local_absorption_cap(None), 0.0);
        let mut shield = 4.0f32;
        assert_eq!(local_absorb_damage(&mut shield, 3.0), 0.0);
        assert_eq!(shield, 1.0);
        assert_eq!(local_absorb_damage(&mut shield, 5.0), 4.0);
        assert_eq!(shield, 0.0);
        assert_eq!(local_absorb_damage(&mut shield, 2.0), 2.0);
        assert_eq!(local_absorb_damage(&mut shield, f32::NAN), 0.0);

        // 牛奶清空全部效果；蜂蜜瓶移除中毒但保留其它效果。
        potion::apply(&mut active, "poison", 0, 100);
        potion::apply(&mut active, "speed", 0, 100);
        assert!(!food::apply("minecraft:honey_bottle", &mut active, &mut rng));
        assert_eq!(potion::amplifier(&active, "poison"), None);
        assert_eq!(potion::amplifier(&active, "speed"), Some(0));
        assert!(food::apply("minecraft:milk_bucket", &mut active, &mut rng));
        assert!(active.is_empty());
        assert_eq!(food::container("minecraft:mushroom_stew"), Some("minecraft:bowl"));
        assert_eq!(food::container("minecraft:honey_bottle"), Some("minecraft:glass_bottle"));
        assert_eq!(food::container("minecraft:milk_bucket"), Some("minecraft:bucket"));
        assert!(food::teleports("minecraft:chorus_fruit"));
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn held_map_json_encodes_colors_and_decorations() {
        let mut map = xycl_game::map::TrackedMap::default();
        map.scale = 2;
        map.locked = true;
        map.colors[0] = 0x25;
        map.decorations.push(xycl_game::map::MapDecoration { type_id: 3, x: -12, y: 34, rotation: 1, name: Some("Home".to_string()) });
        let value: serde_json::Value = serde_json::from_str(&held_map_json(7, 9, &map)).unwrap();
        assert_eq!(value["available"], true);
        assert_eq!(value["id"], 7);
        assert_eq!(value["scale"], 2);
        assert_eq!(value["locked"], true);
        assert_eq!(value["revision"], 9);
        let colors = value["colors"].as_str().unwrap();
        assert_eq!(colors.len(), 21848);
        assert!(colors.starts_with("JQAAAA"), "{}", &colors[..16]);
        assert_eq!(value["decorations"][0]["type"], 3);
        assert_eq!(value["decorations"][0]["x"], -12);
        assert_eq!(value["decorations"][0]["y"], 34);
        assert_eq!(value["decorations"][0]["name"], "Home");
    }

    #[test]
    fn dialog_json_encodes_kind_inputs_and_buttons() {
        use xycl_game::dialog::*;
        let buttons = vec![
            DialogButton { label: "Say".into(), tooltip: None, width: 150, role: DialogButtonRole::Main, action: Some(DialogClick::DynamicRunCommand { template: "/say $(name)".into() }) },
            DialogButton { label: "返回".into(), tooltip: None, width: 150, role: DialogButtonRole::Exit, action: None },
        ];
        let dialog = Dialog {
            title: "XYCL Dialog Test".into(),
            external_title: Some("XYCL Menu".into()),
            can_close_with_escape: true,
            pause: true,
            after_action: AfterAction::Close,
            body: vec![
                DialogBody::Plain { contents: "Hello".into(), width: 200 },
                DialogBody::Item { item: "minecraft:diamond".into(), count: 2, components: None, description: Some("A diamond".into()), show_decorations: true, show_tooltip: false, width: 16, height: 16 },
            ],
            inputs: vec![DialogInput {
                key: "name".into(),
                label: "Name".into(),
                control: InputControl::Text { width: 200, label_visible: true, initial: "Alex".into(), max_length: 8, multiline: false },
            }],
            kind: DialogKind::MultiAction { columns: 2 },
            buttons: buttons.clone(),
            exit_button: None,
        };
        let active = ActiveDialog {
            source: DialogRef::Registry(0),
            dialog,
            inputs: vec![("name".into(), "Alex".into())],
            buttons,
        };
        let value: serde_json::Value = serde_json::from_str(&dialog_json(Some(&active), 4)).unwrap();
        assert_eq!(value["visible"], true);
        assert_eq!(value["revision"], 4);
        assert_eq!(value["kind"], "multi_action");
        assert_eq!(value["columns"], 2);
        assert_eq!(value["title"], "XYCL Dialog Test");
        assert_eq!(value["externalTitle"], "XYCL Menu");
        assert_eq!(value["afterAction"], "close");
        assert_eq!(value["body"][0]["type"], "plain");
        assert_eq!(value["body"][0]["contents"], "Hello");
        assert_eq!(value["body"][1]["type"], "item");
        assert_eq!(value["body"][1]["name"], "diamond");
        assert_eq!(value["body"][1]["count"], 2);
        assert_eq!(value["body"][1]["showTooltip"], false);
        assert_eq!(value["inputs"][0]["key"], "name");
        assert_eq!(value["inputs"][0]["type"], "text");
        assert_eq!(value["inputs"][0]["value"], "Alex");
        assert_eq!(value["inputs"][0]["maxLength"], 8);
        assert_eq!(value["buttons"][0]["role"], "main");
        assert_eq!(value["buttons"][0]["action"]["kind"], "dynamic/run_command");
        assert_eq!(value["buttons"][0]["action"]["template"], "/say $(name)");
        assert_eq!(value["buttons"][1]["role"], "exit");
        assert!(value["buttons"][1]["action"].is_null());
        let hidden: serde_json::Value = serde_json::from_str(&dialog_json(None, 5)).unwrap();
        assert_eq!(hidden["visible"], false);
        assert_eq!(hidden["revision"], 5);
    }

    #[test]
    fn command_suggestions_json_encodes_range_and_tooltips() {
        let suggestions = xycl_game::client::CommandSuggestions {
            id: 7,
            start: 2,
            length: 3,
            entries: vec![("help".to_string(), Some("show help".to_string())), ("hello".to_string(), None)],
        };
        let value: serde_json::Value = serde_json::from_str(&command_suggestions_json(Some(&suggestions), 3)).unwrap();
        assert_eq!(value["revision"], 3);
        assert_eq!(value["id"], 7);
        assert_eq!(value["start"], 2);
        assert_eq!(value["length"], 3);
        assert_eq!(value["entries"][0]["text"], "help");
        assert_eq!(value["entries"][0]["tooltip"], "show help");
        assert!(value["entries"][1]["tooltip"].is_null());
        let empty: serde_json::Value = serde_json::from_str(&command_suggestions_json(None, 0)).unwrap();
        assert_eq!(empty["entries"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn container_screen_json_encodes_menu_and_properties() {
        let sc = ContainerScreen {
            id: 3,
            title: "Beacon".to_string(),
            count: 37,
            slots: vec![(0, "minecraft:iron_ingot".to_string(), "Iron Ingot".to_string(), 5)],
            menu: 10,
            properties: vec![(0, 4), (1, 0), (2, -1)],
            local: false,
            craft_width: 0,
            columns: 0,
        };
        let value = container_screen_json(&sc, vec![serde_json::json!({"slot": 0, "id": "minecraft:iron_ingot", "name": "Iron Ingot", "count": 5})]);
        assert_eq!(value["id"], 3);
        assert_eq!(value["menu"], 10);
        assert_eq!(value["count"], 37);
        assert_eq!(value["properties"]["0"], 4);
        assert_eq!(value["properties"]["2"], -1);
        assert_eq!(value["slots"][0]["name"], "Iron Ingot");
        assert_eq!(value["local"], false);
        assert_eq!(value["craft"], 0);
        assert_eq!(value["columns"], 0);
    }

    #[test]
    fn beacon_choices_list_vanilla_effects() {
        let ptr = xycl_game_beacon_choices();
        let text = unsafe { std::ffi::CStr::from_ptr(ptr) }.to_string_lossy().to_string();
        unsafe { xycl_game_free_string(ptr) };
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let names: Vec<&str> = value["primary"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), 5);
        assert!(names.contains(&"minecraft:speed"));
        assert!(!names.contains(&"minecraft:regeneration"));
        assert_eq!(value["secondary"][0]["name"], "minecraft:regeneration");
    }

    #[test]
    fn stonecutter_list_filters_by_input_and_renumbers_buttons() {
        use xycl_game::recipe::{ItemHolderSet, SingleInputEntry, SlotDisplay};
        let entries = vec![
            SingleInputEntry { input: ItemHolderSet::Tag("minecraft:stone_tool_materials".into()), result: SlotDisplay::ItemStack { item_id: 1, count: 2 } },
            SingleInputEntry { input: ItemHolderSet::Ids(vec![3]), result: SlotDisplay::Item(5) },
            SingleInputEntry { input: ItemHolderSet::Ids(vec![4]), result: SlotDisplay::Item(6) },
            SingleInputEntry { input: ItemHolderSet::Ids(vec![3]), result: SlotDisplay::Item(7) },
        ];
        let name = |id: i32| match id {
            1 => Some("minecraft:stone_slab".to_string()),
            5 => Some("minecraft:stone_stairs".to_string()),
            7 => Some("minecraft:stone_bricks".to_string()),
            _ => None,
        };
        let in_tag = |tag: &str, id: i32| tag == "minecraft:stone_tool_materials" && id == 3;
        let recipes = stonecutter_recipes_json(&entries, Some(3), &name, &in_tag);
        assert_eq!(recipes.len(), 3);
        assert_eq!(recipes[0]["button"], 0);
        assert_eq!(recipes[0]["result"]["name"], "stone slab");
        assert_eq!(recipes[0]["result"]["count"], 2);
        assert_eq!(recipes[1]["button"], 1);
        assert_eq!(recipes[1]["result"]["name"], "stone stairs");
        assert_eq!(recipes[2]["button"], 2);
        assert_eq!(recipes[2]["result"]["id"], "minecraft:stone_bricks");
        assert!(stonecutter_recipes_json(&entries, None, &name, &in_tag).is_empty());
    }

    #[test]
    fn loom_patterns_keep_order_and_fallback_names() {
        let names = |id: i32| match id {
            1 => Some("minecraft:border".to_string()),
            4 => Some("minecraft:creeper".to_string()),
            _ => None,
        };
        let patterns = loom_patterns_json(&[1, 4, 9], &names);
        assert_eq!(patterns.len(), 3);
        assert_eq!(patterns[0]["button"], 0);
        assert_eq!(patterns[0]["id"], "minecraft:border");
        assert_eq!(patterns[0]["name"], "border");
        assert_eq!(patterns[1]["button"], 1);
        assert_eq!(patterns[1]["name"], "creeper");
        assert_eq!(patterns[2]["button"], 2);
        assert_eq!(patterns[2]["id"], "banner_pattern_9");
        assert_eq!(patterns[2]["name"], "banner pattern 9");
    }

    #[test]
    fn recipe_filter_matches_requirements_and_consumes_counts() {
        use xycl_game::recipe::ItemHolderSet;
        let req = |tag: &str, ids: &[i32]| if tag.is_empty() { ItemHolderSet::Ids(ids.to_vec()) } else { ItemHolderSet::Tag(tag.to_string()) };
        let in_tag = |tag: &str, id: i32| tag == "planks" && (id == 10 || id == 11);
        let counts = vec![(10, 2), (20, 1)];
        assert!(requirements_craftable(&counts, &[req("planks", &[]), req("", &[20])], &in_tag));
        assert!(!requirements_craftable(&[(10, 1)], &[req("planks", &[]), req("planks", &[])], &in_tag));
        assert!(!requirements_craftable(&counts, &[req("", &[99])], &in_tag));
        assert!(requirements_craftable(&counts, &[], &in_tag));
    }

    #[test]
    fn inventory_add_returns_leftover_when_full() {
        let mut inv = LocalInventory::new(&[]);
        for i in 9..=44 {
            inv.slots[i] = Some(LocalStack { item: "minecraft:stone".to_string(), state: 0, count: 64, ..Default::default()});
        }
        assert_eq!(inv.add("minecraft:stone", 0, 10), 10);
        inv.slots[9] = Some(LocalStack { item: "minecraft:stone".to_string(), state: 0, count: 60, ..Default::default()});
        assert_eq!(inv.add("minecraft:stone", 0, 10), 6);
        assert_eq!(inv.slots[9].as_ref().unwrap().count, 64);
        inv.slots[10] = None;
        assert_eq!(inv.add("minecraft:dirt", 0, 100), 36);
        assert_eq!(inv.slots[10].as_ref().unwrap().count, 64);
    }

    #[test]
    fn local_anvil_renames_repairs_and_merges_enchantments() {
        use xycl_game::drops::LocalItemComponents as C;
        let recipes = crate::craft::Recipes::default();
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:iron_pickaxe".into(), state: 0, count: 1, damage: 100, components: C::default() });
        inv.slots[10] = Some(LocalStack { item: "minecraft:iron_pickaxe".into(), state: 0, count: 1, damage: 50, components: C::default() });
        inv.open_anvil(&recipes, &state_of);
        assert!(inv.anvil_open());
        inv.click_anvil(3, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(4, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.item, "minecraft:iron_pickaxe");
        // 26.4: remaining = (250-100) + (250-50) + 250*12/100 → 结果耐久修满。
        assert_eq!(result.damage, 0);
        assert_eq!(result.count, 1);
        inv.click_anvil(2, 0, &state_of);
        let taken = inv.cursor.clone().unwrap();
        assert_eq!((taken.item.as_str(), taken.damage), ("minecraft:iron_pickaxe", 0));
        let screen = inv.anvil.as_ref().unwrap();
        assert!(screen[0].is_none() && screen[1].is_none() && screen[2].is_none());
        inv.click_anvil(3, 0, &state_of);
        assert!(inv.cursor.is_none());

        inv.slots[11] = Some(LocalStack { item: "minecraft:diamond_sword".into(), state: 0, count: 1, damage: 0, components: C { name: Some("A".into()), enchantments: vec![("minecraft:sharpness".into(), 3), ("minecraft:unbreaking".into(), 2)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[12] = Some(LocalStack { item: "minecraft:diamond_sword".into(), state: 0, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:sharpness".into(), 3), ("minecraft:unbreaking".into(), 1), ("minecraft:looting".into(), 2)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.click_anvil(5, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(6, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.components.enchantments, vec![
            ("minecraft:looting".to_string(), 2),
            ("minecraft:sharpness".to_string(), 4),
            ("minecraft:unbreaking".to_string(), 2),
        ]);
        assert_eq!(result.components.name.as_deref(), Some("A"));
        inv.set_anvil_name("  Excalibur  ", &state_of);
        assert_eq!(inv.anvil.as_ref().unwrap()[2].as_ref().unwrap().components.name.as_deref(), Some("Excalibur"));
        inv.set_anvil_name(&"x".repeat(60), &state_of);
        assert_eq!(inv.anvil.as_ref().unwrap()[2].as_ref().unwrap().components.name.as_ref().unwrap().chars().count(), 50);
        inv.set_anvil_name("Excalibur", &state_of);
        inv.click_anvil(2, 0, &state_of);
        let taken = inv.cursor.clone().unwrap();
        assert_eq!(taken.components.name.as_deref(), Some("Excalibur"));
        assert_eq!(taken.components.enchantments.len(), 3);
        assert_eq!(taken.damage, 0);
        assert!(inv.anvil.as_ref().unwrap()[0].is_none() && inv.anvil.as_ref().unwrap()[1].is_none());
        inv.click_anvil(5, 0, &state_of);
        assert!(inv.cursor.is_none());

        // 右侧为空时仅改名不消耗任何物品。
        inv.slots[13] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: C { name: Some("Old".into()), enchantments: vec![], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[14] = Some(LocalStack { item: "minecraft:dirt".into(), state: 0, count: 3, damage: 0, components: C::default() });
        inv.click_anvil(7, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.set_anvil_name("", &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.components.name, None);
        assert_eq!(inv.anvil_uses_right, 0);
        inv.click_anvil(2, 0, &state_of);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:iron_sword");
        let screen = inv.anvil.as_ref().unwrap();
        assert!(screen[0].is_none() && screen[1].is_none() && screen[2].is_none());
        inv.click_anvil(7, 0, &state_of);
        assert!(inv.cursor.is_none());
        inv.return_anvil(&recipes, &state_of);
        assert!(!inv.anvil_open());
        assert!(inv.anvil_name.is_empty() && !inv.anvil_renamed && inv.anvil_uses_right == 0);
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:dirt" && s.count == 3)));

        // 右侧放入无法参与合成的物品时不能仅靠改名完成（原版要求右侧为附魔书或同名可损坏物品）。
        inv.slots[15] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: C { name: Some("Old".into()), enchantments: vec![], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(9, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(8, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        inv.set_anvil_name("New", &state_of);
        assert!(inv.anvil.as_ref().unwrap()[2].is_none());
        inv.return_anvil(&recipes, &state_of);
    }

    #[test]
    fn local_anvil_material_repair_and_enchant_compatibility_follow_26_4() {
        use xycl_game::drops::LocalItemComponents as C;
        let recipes = crate::craft::Recipes::default();
        let state_of = |_item: &str| 0u32;
        assert!(local_tool_repair_materials("minecraft:wooden_pickaxe").unwrap().contains(&"minecraft:oak_planks"));
        assert!(local_tool_repair_materials("minecraft:stone_sword").unwrap().contains(&"minecraft:cobblestone"));
        assert!(local_tool_repair_materials("minecraft:shears").is_none());
        let mut inv = LocalInventory::new(&[]);
        // 材料修复：钻石镐 1000 伤害 + 2 颗钻石，每颗修 max/4=390 → 1000→610→220，消耗 2 个。
        inv.slots[9] = Some(LocalStack { item: "minecraft:diamond_pickaxe".into(), state: 0, count: 1, damage: 1000, components: C::default() });
        inv.slots[10] = Some(LocalStack { item: "minecraft:diamond".into(), state: 0, count: 2, damage: 0, components: C::default() });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(3, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(4, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!((result.item.as_str(), result.damage), ("minecraft:diamond_pickaxe", 220));
        assert_eq!(inv.anvil_uses_right, 2);
        inv.set_anvil_name("Digger", &state_of);
        assert_eq!(inv.anvil.as_ref().unwrap()[2].as_ref().unwrap().components.name.as_deref(), Some("Digger"));
        inv.click_anvil(2, 0, &state_of);
        let taken = inv.cursor.clone().unwrap();
        assert_eq!((taken.damage, taken.components.name.as_deref()), (220, Some("Digger")));
        let screen = inv.anvil.as_ref().unwrap();
        assert!(screen[0].is_none() && screen[1].is_none());
        inv.click_anvil(3, 0, &state_of);
        assert!(inv.cursor.is_none());
        inv.return_anvil(&recipes, &state_of);
        // 木镐 + 橡木木板（1 个）：伤害 40 → 26。
        inv.slots[11] = Some(LocalStack { item: "wooden_pickaxe".into(), state: 0, count: 1, damage: 40, components: C::default() });
        inv.slots[12] = Some(LocalStack { item: "minecraft:oak_planks".into(), state: 0, count: 1, damage: 0, components: C::default() });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(5, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(6, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        assert_eq!(inv.anvil.as_ref().unwrap()[2].as_ref().unwrap().damage, 26);
        inv.return_anvil(&recipes, &state_of);
        // 铁镐 + 钻石不是修复材料，也不是同名物品：无结果（即使改名）。
        inv.slots[13] = Some(LocalStack { item: "minecraft:iron_pickaxe".into(), state: 0, count: 1, damage: 100, components: C::default() });
        inv.slots[14] = Some(LocalStack { item: "minecraft:diamond".into(), state: 0, count: 1, damage: 0, components: C::default() });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(7, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(8, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        inv.set_anvil_name("X", &state_of);
        assert!(inv.anvil.as_ref().unwrap()[2].is_none());
        assert_eq!(inv.anvil_uses_right, 0);
        inv.return_anvil(&recipes, &state_of);
        // 锋利 3 的钻石剑 + 亡灵杀手 2 附魔书：互斥且无任何可应用附魔 → 无结果。
        inv.slots[15] = Some(LocalStack { item: "minecraft:diamond_sword".into(), state: 0, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:sharpness".into(), 3)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[16] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:smite".into(), 2)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(9, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(10, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        assert!(inv.anvil.as_ref().unwrap()[2].is_none());
        inv.return_anvil(&recipes, &state_of);
        // 附魔书同时带互斥与兼容附魔：只应用兼容的，保留剑上已有附魔。
        inv.slots[15] = Some(LocalStack { item: "minecraft:diamond_sword".into(), state: 0, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:sharpness".into(), 3)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[16] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:smite".into(), 2), ("minecraft:unbreaking".into(), 1)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(9, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(10, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.components.enchantments, vec![("minecraft:sharpness".to_string(), 3), ("minecraft:unbreaking".to_string(), 1)]);
        inv.return_anvil(&recipes, &state_of);
        // 附魔书 + 附魔书：书可接受任意附魔，同级相加并封顶。
        inv.slots[17] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:sharpness".into(), 5)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[18] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:sharpness".into(), 5), ("minecraft:mending".into(), 1)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(11, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(12, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        let result = inv.anvil.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.item, "minecraft:enchanted_book");
        assert_eq!(result.components.enchantments, vec![("minecraft:mending".to_string(), 1), ("minecraft:sharpness".to_string(), 5)]);
        inv.return_anvil(&recipes, &state_of);
        // 弓的无限与经验修补互斥：无兼容附魔时不产生结果。
        inv.slots[19] = Some(LocalStack { item: "minecraft:bow".into(), state: 0, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:infinity".into(), 1)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[20] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C { name: None, enchantments: vec![("minecraft:mending".into(), 1)], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(13, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(14, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        assert!(inv.anvil.as_ref().unwrap()[2].is_none());
        inv.return_anvil(&recipes, &state_of);
        // 仅改名：右侧附魔书（无附魔）不参与合成，取走结果后仍保留。
        inv.slots[21] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: C { name: Some("Old".into()), enchantments: vec![], potion: None, banner_patterns: Vec::new(), ..Default::default() } });
        inv.slots[22] = Some(LocalStack { item: "minecraft:enchanted_book".into(), state: 2, count: 1, damage: 0, components: C::default() });
        inv.open_anvil(&recipes, &state_of);
        inv.click_anvil(15, 0, &state_of);
        inv.click_anvil(0, 0, &state_of);
        inv.click_anvil(16, 0, &state_of);
        inv.click_anvil(1, 0, &state_of);
        inv.set_anvil_name("Renamed", &state_of);
        assert!(inv.anvil.as_ref().unwrap()[2].is_some());
        assert_eq!(inv.anvil_uses_right, 0);
        inv.click_anvil(2, 0, &state_of);
        assert_eq!(inv.cursor.as_ref().unwrap().components.name.as_deref(), Some("Renamed"));
        assert!(inv.anvil.as_ref().unwrap()[1].is_some());
        inv.return_anvil(&recipes, &state_of);
    }
    #[test]
    fn local_components_persist_and_keep_distinct_stacks() {
        use xycl_game::drops::LocalItemComponents as C;
        let comps = C { name: Some("Excalibur".into()), enchantments: vec![("minecraft:sharpness".into(), 5)], potion: None, banner_patterns: Vec::new(), ..Default::default() };
        let stack = LocalSaveStack { slot: 9, item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 7, components: comps.clone() };
        let parsed: LocalSaveStack = serde_json::from_str(&serde_json::to_string(&stack).unwrap()).unwrap();
        assert_eq!(parsed.components, comps);
        let legacy: LocalSaveStack = serde_json::from_str(r#"{"slot":9,"item":"minecraft:dirt","state":0,"count":1,"damage":0}"#).unwrap();
        assert_eq!(legacy.components, C::default());
        let drop = LocalDropSave { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 7, components: comps.clone(), pos: [0.0; 3], velocity: [0.0; 3], age: 0.0, pickup_delay: 0.0 };
        let legacy_drop: LocalDropSave = serde_json::from_str(r#"{"item":"minecraft:dirt","state":0,"count":1,"damage":0,"pos":[0.0,0.0,0.0],"velocity":[0.0,0.0,0.0],"age":0.0,"pickup_delay":0.0}"#).unwrap();
        assert_eq!(legacy_drop.components, C::default());
        let drops = local_drops_from_save(&[drop.clone()]);
        let snap = local_drops_snapshot(&drops);
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].components, comps);
        assert_eq!(snap[0].damage, 7);

        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: comps.clone() });
        inv.cursor = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: C::default() });
        inv.click(9, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().components, comps);
        assert_eq!(inv.slots[9].as_ref().unwrap().components, C::default());
        inv.slots[9] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: comps.clone() });
        inv.cursor = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: comps.clone() });
        inv.click(9, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[9].as_ref().unwrap().count, 2);
        assert_eq!(inv.slots[9].as_ref().unwrap().components, comps);
        inv.slots[36] = Some(LocalStack { item: "minecraft:iron_sword".into(), state: 0, count: 1, damage: 0, components: comps.clone() });
        let mut drops = xycl_game::drops::LocalDrops::new();
        local_drop_held(&mut inv, &mut drops, 0, 0.0, 0.0, [0.0, 64.0, 0.0], false).unwrap();
        assert!(drops.meta.values().any(|m| m.components == comps));
    }

    #[test]
    fn local_enchanting_uses_levels_lapis_and_reseeds() {
        use xycl_game::drops::LocalItemComponents as C;
        let recipes = crate::craft::Recipes::default();
        let state_of = |item: &str| if item == "minecraft:enchanted_book" { 2 } else { 0u32 };
        let mut inv = LocalInventory::new(&[]);
        inv.slots[9] = Some(LocalStack { item: "minecraft:diamond_sword".into(), state: 0, count: 1, damage: 0, components: C::default() });
        inv.slots[10] = Some(LocalStack { item: "minecraft:lapis_lazuli".into(), state: 0, count: 10, damage: 0, components: C::default() });
        inv.open_enchanting(15, &recipes, &state_of);
        assert!(inv.enchanting_open());
        assert_eq!(inv.enchanting_costs, [0; 3]);
        inv.click_enchanting(2, 0);
        inv.click_enchanting(0, 0);
        inv.click_enchanting(3, 0);
        inv.click_enchanting(1, 0);
        assert!(inv.cursor.is_none());
        assert!(inv.enchanting_costs[0] >= 1 && inv.enchanting_costs[1] >= 2 && inv.enchanting_costs[2] >= 30);
        let mut xp = local_xp_total_for_level(20);
        let seed = inv.enchanting_seed;
        inv.click_enchanting_button(0, &mut xp, false, &state_of);
        let sword = inv.enchanting.as_ref().unwrap()[0].clone().unwrap();
        assert!(!sword.components.enchantments.is_empty());
        assert_eq!(sword.item, "minecraft:diamond_sword");
        assert_eq!(xp, local_xp_total_for_level(19));
        assert_eq!(inv.enchanting.as_ref().unwrap()[1].as_ref().unwrap().count, 9);
        assert_eq!(inv.enchanting_costs, [0; 3]);
        assert_ne!(inv.enchanting_seed, seed);

        // 已附魔的剑不可再附魔，花费保持全 0。
        let spent_xp = xp;
        inv.click_enchanting_button(0, &mut xp, false, &state_of);
        assert_eq!(xp, spent_xp);

        // 换成一本书：创造模式绕过青金石/等级检查并生成附魔书。
        inv.click_enchanting(0, 0);
        inv.click_enchanting(2, 0);
        inv.slots[11] = Some(LocalStack { item: "minecraft:book".into(), state: 0, count: 2, damage: 0, components: C::default() });
        inv.click_enchanting(4, 0);
        inv.click_enchanting(0, 0);
        assert!(inv.enchanting_costs[2] >= 30);
        let lapis_before = inv.enchanting.as_ref().unwrap()[1].as_ref().unwrap().count;
        let xp_before = xp;
        let seed_before = inv.enchanting_seed;
        inv.click_enchanting_button(2, &mut xp, true, &state_of);
        let book = inv.enchanting.as_ref().unwrap()[0].clone().unwrap();
        assert_eq!(book.item, "minecraft:enchanted_book");
        assert_eq!(book.state, 2);
        assert_eq!(book.components.enchantments.len(), 1);
        assert_eq!(xp, xp_before);
        assert_eq!(inv.enchanting.as_ref().unwrap()[1].as_ref().unwrap().count, lapis_before);
        assert_ne!(inv.enchanting_seed, seed_before);

        // 关闭附魔台会把物品与青金石退回背包并清空花费。
        inv.return_enchanting(&recipes, &state_of);
        assert!(!inv.enchanting_open());
        assert_eq!(inv.enchanting_costs, [0; 3]);
        assert_eq!(inv.enchanting_power, 0);
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:enchanted_book"));
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:lapis_lazuli" && s.count == 9));
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:diamond_sword"));
    }

    #[test]
    fn local_grindstone_removes_enchantments_merges_tools_and_awards_xp() {
        use xycl_game::drops::LocalItemComponents as C;
        let recipes = crate::craft::Recipes::default();
        let state_of = |item: &str| if item == "minecraft:book" { 7 } else { 0u32 };
        let stack = |item: &str, count: i32, damage: i32, enchants: Vec<(&str, i32)>| LocalStack {
            item: format!("minecraft:{item}"), state: 0, count, damage,
            components: C { enchantments: enchants.into_iter().map(|(id, level)| (id.to_string(), level)).collect(), ..Default::default() },
        };
        let mut inv = LocalInventory::new(&[]);
        let mut xp = local_xp_total_for_level(5);

        // 不可损坏且无附魔的物品不能放入输入格。
        inv.cursor = Some(stack("dirt", 4, 0, vec![]));
        inv.open_grindstone(&recipes, &state_of);
        inv.click_grindstone(0, 0, &mut xp, &state_of);
        assert!(inv.grindstone.as_ref().unwrap()[0].is_none());
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:dirt");
        inv.click_grindstone(2, 0, &mut xp, &state_of);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:dirt");
        inv.cursor = None;

        // 两把带附魔的钻石剑：耐久合并，只保留诅咒。
        let max = 1561;
        let left = stack("diamond_sword", 1, 1000, vec![("minecraft:sharpness", 2), ("minecraft:binding_curse", 1)]);
        let right = stack("diamond_sword", 1, 1500, vec![("minecraft:sharpness", 3), ("minecraft:unbreaking", 1), ("minecraft:vanishing_curse", 1)]);
        inv.grindstone.as_mut().unwrap()[0] = Some(left.clone());
        inv.grindstone.as_mut().unwrap()[1] = Some(right.clone());
        inv.refresh_grindstone(&state_of);
        let result = inv.grindstone.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.damage, max - ((max - 1000) + (max - 1500) + max * 5 / 100));
        assert_eq!(result.components.enchantments, vec![("minecraft:binding_curse".to_string(), 1), ("minecraft:vanishing_curse".to_string(), 1)]);
        assert_eq!(result.count, 1);

        let mut amount = 0i64;
        for (id, level) in [("minecraft:sharpness", 2), ("minecraft:sharpness", 3), ("minecraft:unbreaking", 1)] {
            let def = enchant::find(id).unwrap();
            amount += (def.min_base + def.min_per * (level - 1)) as i64;
        }
        let half = (amount + 1) / 2;
        let before = xp;
        inv.click_grindstone(2, 0, &mut xp, &state_of);
        let gained = xp - before;
        assert!(gained >= half && gained < half * 2);
        assert_eq!(gained, local_grindstone_xp(Some(&left), Some(&right), before));
        let taken = inv.cursor.clone().unwrap();
        assert_eq!(taken.components.enchantments.len(), 2);
        assert!(inv.grindstone.as_ref().unwrap()[0].is_none() && inv.grindstone.as_ref().unwrap()[1].is_none());
        inv.cursor = None;

        // 单格附魔书：去附魔后变回普通书（保留自定义名称）。
        let mut book = stack("enchanted_book", 1, 0, vec![("minecraft:mending", 1)]);
        book.state = 9;
        book.components.name = Some("附魔书".to_string());
        inv.grindstone.as_mut().unwrap()[0] = Some(book);
        inv.refresh_grindstone(&state_of);
        let result = inv.grindstone.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.item, "minecraft:book");
        assert_eq!(result.state, 7);
        assert!(result.components.enchantments.is_empty());
        assert_eq!(result.components.name.as_deref(), Some("附魔书"));

        // 单格无附魔工具不出结果；关闭后物品原样退回背包。
        inv.grindstone.as_mut().unwrap()[0] = Some(stack("iron_pickaxe", 1, 5, vec![]));
        inv.grindstone.as_mut().unwrap()[1] = None;
        inv.refresh_grindstone(&state_of);
        assert!(inv.grindstone.as_ref().unwrap()[2].is_none());
        inv.return_grindstone(&recipes, &state_of);
        assert!(!inv.grindstone_open());
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:iron_pickaxe" && s.damage == 5 && s.components.enchantments.is_empty()));

        // 单格有附魔的工具去附魔后保留原工具与耐久；shift 取走结果进入背包。
        inv.open_grindstone(&recipes, &state_of);
        inv.grindstone.as_mut().unwrap()[1] = Some(stack("iron_pickaxe", 1, 12, vec![("minecraft:efficiency", 2), ("minecraft:vanishing_curse", 1)]));
        inv.refresh_grindstone(&state_of);
        let result = inv.grindstone.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!((result.item.as_str(), result.damage), ("minecraft:iron_pickaxe", 12));
        assert_eq!(result.components.enchantments, vec![("minecraft:vanishing_curse".to_string(), 1)]);
        let before = xp;
        inv.click_grindstone(2, 1, &mut xp, &state_of);
        assert!(xp > before);
        assert!(inv.grindstone.as_ref().unwrap()[2].is_none());
        assert!(inv.grindstone.as_ref().unwrap()[0].is_none() && inv.grindstone.as_ref().unwrap()[1].is_none());
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:iron_pickaxe" && s.damage == 12 && s.components.enchantments == vec![("minecraft:vanishing_curse".to_string(), 1)]));

        // 关闭砂轮：带附魔的输入格原样放回背包（不去附魔）。
        let enchanted = stack("iron_pickaxe", 1, 9, vec![("minecraft:efficiency", 2)]);
        inv.grindstone.as_mut().unwrap()[0] = Some(enchanted.clone());
        inv.refresh_grindstone(&state_of);
        inv.return_grindstone(&recipes, &state_of);
        assert!(!inv.grindstone_open());
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:iron_pickaxe" && s.damage == 9 && s.components.enchantments == enchanted.components.enchantments));
    }

    #[test]
    fn bookshelf_power_counts_valid_shelves_and_blocks_obstructed_ones() {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let shelf = table.find_state("minecraft:bookshelf", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: std::collections::HashMap::new(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        world.set_block_state(8, 64, 8, table.find_state("minecraft:enchanting_table", &[]).unwrap());
        world.set_block_state(10, 64, 8, shelf);
        world.set_block_state(6, 64, 8, shelf);
        world.set_block_state(8, 64, 10, shelf);
        world.set_block_state(8, 64, 9, stone);
        world.set_block_state(10, 65, 8, shelf);
        assert_eq!(local_bookshelf_power(&world, table, [8, 64, 8]), 3);
        world.set_block_state(9, 64, 8, stone);
        assert_eq!(local_bookshelf_power(&world, table, [8, 64, 8]), 2);
    }
    fn beacon_test_world() -> (&'static xycl_render::blockstate::BlockStateTable, xycl_game::world::World, Vec<bool>) {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        for name in ["minecraft:stone", "minecraft:beacon", "minecraft:iron_block", "minecraft:gold_block", "minecraft:diamond_block", "minecraft:emerald_block", "minecraft:netherite_block"] {
            solids[table.find_state(name, &[]).unwrap() as usize] = true;
        }
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: std::collections::HashMap::new(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        (table, world, solids)
    }

    #[test]
    fn local_beacon_pyramid_levels_beams_and_effects_follow_26_4() {
        let (table, mut world, solids) = beacon_test_world();
        let iron = table.find_state("minecraft:iron_block", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(8, 64, 8, table.find_state("minecraft:beacon", &[]).unwrap());
        for step in 1..=2i32 {
            for x in (8 - step)..=(8 + step) {
                for z in (8 - step)..=(8 + step) {
                    world.set_block_state(x, 64 - step, z, iron);
                }
            }
        }
        assert_eq!(local_beacon_levels(&world, table, [8, 64, 8]), 2);
        for step in 3..=4i32 {
            for x in (8 - step)..=(8 + step) {
                for z in (8 - step)..=(8 + step) {
                    world.set_block_state(x, 64 - step, z, iron);
                }
            }
        }
        assert_eq!(local_beacon_levels(&world, table, [8, 64, 8]), 4);
        world.set_block_state(5, 61, 5, 0);
        assert_eq!(local_beacon_levels(&world, table, [8, 64, 8]), 2);
        world.set_block_state(5, 61, 5, iron);
        assert_eq!(local_beacon_active_levels(&world, table, &solids, [8, 64, 8]), 4);
        world.set_block_state(8, 75, 8, stone);
        assert_eq!(local_beacon_active_levels(&world, table, &solids, [8, 64, 8]), 0);
        world.set_block_state(8, 75, 8, 0);
        assert_eq!(local_beacon_active_levels(&world, table, &solids, [8, 64, 8]), 4);

        // speed=0, haste=2, strength=4, jump_boost=7, regeneration=9, resistance=10
        assert_eq!(local_beacon_required(None), 0);
        assert_eq!(local_beacon_required(Some(0)), 1);
        assert_eq!(local_beacon_required(Some(2)), 1);
        assert_eq!(local_beacon_required(Some(7)), 2);
        assert_eq!(local_beacon_required(Some(4)), 3);
        assert_eq!(local_beacon_required(Some(9)), 4);
        assert!(local_beacon_valid(Some(0), None, 1));
        assert!(local_beacon_valid(None, None, 0));
        assert!(!local_beacon_valid(Some(0), None, 0));
        assert!(!local_beacon_valid(Some(4), None, 2));
        assert!(!local_beacon_valid(Some(4), Some(9), 3));
        assert!(!local_beacon_valid(Some(0), Some(2), 4));
        assert!(!local_beacon_valid(Some(9), None, 4));
        assert!(!local_beacon_valid(Some(0), Some(0), 3));
        assert!(local_beacon_valid(Some(4), Some(9), 4));
        assert!(local_beacon_valid(None, Some(9), 4));
        assert!(!local_beacon_valid(Some(999_999), None, 4));

        let mut effects = Vec::new();
        local_beacon_apply(&mut effects, Some(0), None, 1, [8, 64, 8], [8.5, 64.0, 8.5]);
        assert_eq!(effects, vec![("minecraft:speed".to_string(), 0, 220)]);
        local_beacon_apply(&mut effects, Some(0), None, 1, [8, 64, 8], [100.0, 64.0, 8.5]);
        assert_eq!(effects.len(), 1);
        let mut effects = Vec::new();
        local_beacon_apply(&mut effects, Some(4), Some(9), 4, [8, 64, 8], [8.5, 64.0, 8.5]);
        assert_eq!(effects, vec![("minecraft:regeneration".to_string(), 0, 340), ("minecraft:strength".to_string(), 0, 340)]);
        let mut effects = Vec::new();
        local_beacon_apply(&mut effects, Some(0), Some(0), 4, [8, 64, 8], [8.5, 64.0, 8.5]);
        assert_eq!(effects, vec![("minecraft:speed".to_string(), 1, 340)]);
    }

    #[test]
    fn local_beacon_accepts_payment_validates_effects_and_returns_payment() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        inv.slots[10] = Some(LocalStack { item: "minecraft:iron_ingot".into(), state: 0, count: 1, damage: 0, components: Default::default() });
        inv.slots[12] = Some(LocalStack { item: "minecraft:gold_ingot".into(), state: 0, count: 2, damage: 0, components: Default::default() });
        inv.open_beacon(2, [8, 64, 8], &recipes, &state_of);
        assert!(inv.beacon_open());
        assert_eq!(inv.beacon_levels, 2);
        let screen = inv.beacon.as_ref().unwrap();
        assert_eq!(screen.len(), 1);
        inv.click_beacon(2, 1);
        assert!(inv.slots[10].is_none());
        assert_eq!(inv.beacon.as_ref().unwrap()[0].as_ref().unwrap().item, "minecraft:iron_ingot");
        inv.select_beacon_effect(Some(0), None);
        assert_eq!(inv.beacon_primary, Some(0));
        assert!(inv.beacon_secondary.is_none());
        assert!(inv.beacon.as_ref().unwrap()[0].is_none());
        // 无支付物时不能改效果
        inv.select_beacon_effect(Some(2), None);
        assert_eq!(inv.beacon_primary, Some(0));
        inv.click_beacon(4, 1);
        assert!(inv.slots[12].is_none());
        // 2 级不能选力量(3 级)
        inv.select_beacon_effect(Some(4), None);
        assert_eq!(inv.beacon_primary, Some(0));
        inv.beacon_levels = 4;
        inv.select_beacon_effect(Some(4), Some(9));
        assert_eq!((inv.beacon_primary, inv.beacon_secondary), (Some(4), Some(9)));
        assert!(inv.beacon.as_ref().unwrap()[0].is_none());
        // 光标拆 1 个从 2 个金锭放入支付格
        inv.cursor = Some(LocalStack { item: "minecraft:gold_ingot".into(), state: 0, count: 2, damage: 0, components: Default::default() });
        inv.click_beacon(0, 0);
        assert_eq!(inv.beacon.as_ref().unwrap()[0].as_ref().unwrap().count, 1);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 1);
        // 光标空时拿起，光标的非支付物不能放入
        inv.cursor = Some(LocalStack { item: "minecraft:dirt".into(), state: 0, count: 1, damage: 0, components: Default::default() });
        inv.click_beacon(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:dirt");
        assert!(inv.beacon.as_ref().unwrap()[0].is_some());
        inv.cursor = None;
        inv.click_beacon(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:gold_ingot");
        assert!(inv.beacon.as_ref().unwrap()[0].is_none());
        inv.click_beacon(0, 0);
        assert!(inv.cursor.is_none());
        assert!(inv.beacon.as_ref().unwrap()[0].is_some());
        inv.click_beacon(0, 1);
        assert!(inv.beacon.as_ref().unwrap()[0].is_none());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:gold_ingot")));
        // 关闭界面退回支付物
        inv.beacon.as_mut().unwrap()[0] = Some(LocalStack { item: "minecraft:emerald".into(), state: 0, count: 1, damage: 0, components: Default::default() });
        inv.return_beacon(&recipes, &state_of);
        assert!(!inv.beacon_open());
        assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == "minecraft:emerald")));
        assert_eq!(inv.beacon_pos, Some([8, 64, 8]));
    }

    #[test]
    fn local_loom_selects_patterns_consumes_banner_and_dye_and_returns_inputs() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |_item: &str| 0u32;
        let mut inv = LocalInventory::new(&[]);
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        inv.open_loom(&recipes, &state_of);
        assert!(inv.loom_open());
        assert_eq!(inv.loom.as_ref().unwrap().len(), 4);
        assert!(inv.loom_patterns.is_empty());
        assert_eq!(inv.loom_selected, -1);
        inv.cursor = Some(stack("minecraft:white_banner", 2));
        inv.click_loom(0, 0);
        assert_eq!(inv.loom.as_ref().unwrap()[0].as_ref().unwrap().count, 2);
        assert!(inv.cursor.is_none());
        inv.cursor = Some(stack("minecraft:red_dye", 2));
        inv.click_loom(1, 0);
        assert_eq!(inv.loom.as_ref().unwrap()[1].as_ref().unwrap().count, 2);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.loom_patterns.len(), 32);
        assert_eq!(inv.loom_selected, -1);
        assert!(inv.loom.as_ref().unwrap()[3].is_none());
        inv.select_loom_pattern(99);
        assert_eq!(inv.loom_selected, -1);
        inv.select_loom_pattern(0);
        assert_eq!(inv.loom_selected, 0);
        let result = inv.loom.as_ref().unwrap()[3].clone().unwrap();
        assert_eq!(result.item, "minecraft:white_banner");
        assert_eq!(result.count, 1);
        assert_eq!(result.components.banner_patterns, vec![("minecraft:square_bottom_left".to_string(), 14)]);
        // 取走结果消耗 1 旗帜 1 染料，输入旗帜本身不携带图案；结果按剩余输入重新生成。
        inv.click_loom(3, 0);
        let taken = inv.cursor.clone().unwrap();
        assert_eq!(taken.components.banner_patterns.len(), 1);
        assert_eq!(inv.loom.as_ref().unwrap()[0].as_ref().unwrap().count, 1);
        assert_eq!(inv.loom.as_ref().unwrap()[1].as_ref().unwrap().count, 1);
        assert!(inv.loom.as_ref().unwrap()[3].is_some());
        // 再次取走：光标同类合并为 2 面，第二次消耗后旗帜与染料用尽，selected=-1、无可选图案。
        inv.click_loom(3, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 2);
        assert_eq!(inv.cursor.as_ref().unwrap().components.banner_patterns.len(), 1);
        assert!(inv.loom.as_ref().unwrap()[0].is_none());
        assert!(inv.loom.as_ref().unwrap()[1].is_none());
        assert!(inv.loom_patterns.is_empty());
        assert_eq!(inv.loom_selected, -1);
        assert!(inv.loom.as_ref().unwrap()[3].is_none());
        // 光标里的两面旗帜放回槽 0，再放染料。
        inv.click_loom(0, 0);
        assert_eq!(inv.loom.as_ref().unwrap()[0].as_ref().unwrap().count, 2);
        assert!(inv.cursor.is_none());
        inv.cursor = Some(stack("minecraft:red_dye", 2));
        inv.click_loom(1, 0);
        assert_eq!(inv.loom_patterns.len(), 32);
        // 放入图案物品后可选列表只剩该物品提供的图案，单元素列表自动选中 0。
        inv.cursor = Some(stack("minecraft:creeper_banner_pattern", 1));
        inv.click_loom(2, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.loom_patterns, vec!["creeper".to_string()]);
        assert_eq!(inv.loom_selected, 0);
        let result = inv.loom.as_ref().unwrap()[3].clone().unwrap();
        assert_eq!(result.count, 1);
        assert_eq!(result.components.banner_patterns, vec![("minecraft:square_bottom_left".to_string(), 14), ("minecraft:creeper".to_string(), 14)]);
        // 移走图案物品回到 32 项列表，旧选择 creeper 不在其中 → selected=-1，无结果。
        inv.click_loom(2, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:creeper_banner_pattern");
        assert_eq!(inv.loom_patterns.len(), 32);
        assert_eq!(inv.loom_selected, -1);
        assert!(inv.loom.as_ref().unwrap()[3].is_none());
        // 把图案物品放回（光标为空），取走结果两次直到材料用尽。
        inv.click_loom(2, 0);
        assert_eq!(inv.loom_patterns, vec!["creeper".to_string()]);
        inv.select_loom_pattern(0);
        inv.click_loom(3, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().components.banner_patterns, vec![("minecraft:square_bottom_left".to_string(), 14), ("minecraft:creeper".to_string(), 14)]);
        inv.click_loom(3, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 2);
        assert!(inv.loom_patterns.is_empty());
        assert_eq!(inv.loom_selected, -1);
        // 已有 6 层图案的旗帜不能再加层：selected=-1 且无结果。
        inv.cursor = None;
        inv.loom.as_mut().unwrap()[0] = Some(stack("minecraft:white_banner", 1));
        inv.loom.as_mut().unwrap()[1] = Some(stack("minecraft:blue_dye", 1));
        inv.loom.as_mut().unwrap()[2] = Some(stack("minecraft:creeper_banner_pattern", 1));
        inv.loom.as_mut().unwrap()[0].as_mut().unwrap().components.banner_patterns = (0..6).map(|i| (format!("minecraft:p{i}"), i as i32)).collect();
        inv.refresh_loom();
        assert_eq!(inv.loom_patterns, vec!["creeper".to_string()]);
        assert_eq!(inv.loom_selected, -1);
        assert!(inv.loom.as_ref().unwrap()[3].is_none());
        // 关闭界面退回旗帜、染料与图案物品（不退回结果）。
        inv.loom.as_mut().unwrap()[0].as_mut().unwrap().components.banner_patterns.clear();
        inv.return_loom(&recipes, &state_of);
        assert!(!inv.loom_open());
        assert!(inv.loom_patterns.is_empty());
        assert_eq!(inv.loom_selected, -1);
        for item in ["minecraft:white_banner", "minecraft:blue_dye", "minecraft:creeper_banner_pattern"] {
            assert!((9..=44).any(|i| inv.slots[i].as_ref().map_or(false, |s| s.item == item)), "{item} should return to inventory");
        }
    }

    #[test]
    fn local_effect_command_applies_clears_and_validates() {
        let mut effects: Vec<(String, i32, i32)> = Vec::new();
        let mut health = 10.0f32;
        assert!(local_effect_command("", &mut effects, &mut health, false).contains("用法"));
        assert!(local_effect_command("give nope", &mut effects, &mut health, false).contains("未知效果"));
        assert!(local_effect_command("give speed 0", &mut effects, &mut health, false).contains("秒数"));
        assert!(local_effect_command("give speed 1000001", &mut effects, &mut health, false).contains("秒数"));
        assert!(local_effect_command("give speed 30 0", &mut effects, &mut health, false).contains("等级"));
        assert!(local_effect_command("give speed 30 257", &mut effects, &mut health, false).contains("等级"));
        assert!(local_effect_command("give speed 30 1 extra", &mut effects, &mut health, false).contains("用法"));
        let reply = local_effect_command("give speed", &mut effects, &mut health, false);
        assert!(reply.contains("speed") && reply.contains("30 秒") && reply.contains("等级 1"), "{reply}");
        assert_eq!(effects, vec![("minecraft:speed".to_string(), 0, 600)]);
        let reply = local_effect_command("give minecraft:strength 10 2", &mut effects, &mut health, false);
        assert!(reply.contains("strength") && reply.contains("10 秒") && reply.contains("等级 2"), "{reply}");
        assert_eq!(effects.iter().find(|(n, _, _)| n == "minecraft:strength"), Some(&("minecraft:strength".to_string(), 1, 200)));
        // 同效果再给予更高等级覆盖，低等级不覆盖。
        local_effect_command("give speed 5 2", &mut effects, &mut health, false);
        assert_eq!(effects.iter().find(|(n, _, _)| n == "minecraft:speed"), Some(&("minecraft:speed".to_string(), 1, 100)));
        // 即时效果直接改血量，创造模式不生效。
        let reply = local_effect_command("give instant_health 5 2", &mut effects, &mut health, false);
        assert!(reply.contains("instant_health"), "{reply}");
        assert_eq!(health, 18.0);
        assert!(effects.iter().all(|(n, _, _)| n != "minecraft:instant_health"));
        let before = health;
        local_effect_command("give instant_damage 5 3", &mut effects, &mut health, true);
        assert_eq!(health, before);
        local_effect_command("give instant_damage 5 3", &mut effects, &mut health, false);
        assert_eq!(health, 0.0);
        // clear 只清除指定效果，全部 clear 清空；不存在的效果提示。
        let reply = local_effect_command("clear strength", &mut effects, &mut health, false);
        assert!(reply.contains("strength"), "{reply}");
        assert!(effects.iter().all(|(n, _, _)| n != "minecraft:strength"));
        assert!(local_effect_command("clear strength", &mut effects, &mut health, false).contains("没有"));
        assert!(!effects.is_empty());
        assert!(local_effect_command("clear", &mut effects, &mut health, false).contains("已清除全部效果"));
        assert!(effects.is_empty());
        assert!(local_effect_command("clear speed extra", &mut effects, &mut health, false).contains("用法"));
        assert!(local_effect_command("grant speed", &mut effects, &mut health, false).contains("用法"));
    }

    #[test]
    fn local_enchant_command_applies_replaces_and_rejects_incompatible() {
        let mut inventory = LocalInventory::new(&[]);
        let mut sword = LocalStack { item: "minecraft:diamond_sword".to_string(), count: 1, damage: 7, ..Default::default() };
        sword.components.name = Some("Blade".to_string());
        inventory.slots[36] = Some(sword);
        assert!(local_enchant_command("", &mut inventory, 0).contains("用法"));
        assert!(local_enchant_command("sharpness 5", &mut inventory, 1).contains("主手没有物品"));
        assert!(local_enchant_command("bogus 1", &mut inventory, 0).contains("未知附魔"));
        assert!(local_enchant_command("sharpness 0", &mut inventory, 0).contains("等级必须在 1 到 5"));
        assert!(local_enchant_command("sharpness 6", &mut inventory, 0).contains("超过"));
        assert!(local_enchant_command("sharpness 2 extra", &mut inventory, 0).contains("用法"));
        assert!(local_enchant_command("@e sharpness 1", &mut inventory, 0).contains("@s"));
        let reply = local_enchant_command("sharpness 5", &mut inventory, 0);
        assert!(reply.contains("sharpness 5 级"), "{reply}");
        let held = inventory.held(0).unwrap();
        assert_eq!(held.components.enchantments, vec![("minecraft:sharpness".to_string(), 5)]);
        assert_eq!(held.damage, 7);
        assert_eq!(held.components.name.as_deref(), Some("Blade"));
        // 同名附魔按给定等级替换；不同 id 按 id 排序保留。
        local_enchant_command("minecraft:sharpness 2", &mut inventory, 0);
        let reply = local_enchant_command("@s unbreaking 3", &mut inventory, 0);
        assert!(reply.contains("unbreaking 3 级"), "{reply}");
        assert_eq!(inventory.held(0).unwrap().components.enchantments, vec![("minecraft:sharpness".to_string(), 2), ("minecraft:unbreaking".to_string(), 3)]);
        // 互斥附魔被拒绝，已有附魔不变。
        let reply = local_enchant_command("smite 1", &mut inventory, 0);
        assert!(reply.contains("不兼容") && reply.contains("sharpness"), "{reply}");
        assert_eq!(inventory.held(0).unwrap().components.enchantments.len(), 2);
        // 不支持的物品与书被拒绝（26.4 supported_items）。
        inventory.slots[36] = Some(LocalStack { item: "minecraft:dirt".to_string(), count: 1, ..Default::default() });
        assert!(local_enchant_command("sharpness 1", &mut inventory, 0).contains("不能附魔"));
        inventory.slots[36] = Some(LocalStack { item: "minecraft:book".to_string(), count: 1, ..Default::default() });
        assert!(local_enchant_command("sharpness 1", &mut inventory, 0).contains("不能附魔"));
        inventory.slots[36] = Some(LocalStack { item: "minecraft:bow".to_string(), count: 1, ..Default::default() });
        let reply = local_enchant_command("power 4", &mut inventory, 0);
        assert!(reply.contains("power 4 级"), "{reply}");
    }

    #[test]
    fn local_melee_damage_and_mob_health_scale_with_weapon_enchantments() {
        assert_eq!(local_melee_damage(0, 0, 0, "zombie"), 1.0);
        assert_eq!(local_melee_damage(1, 0, 0, "zombie"), 2.0);
        assert_eq!(local_melee_damage(3, 0, 0, "zombie"), 3.0);
        assert_eq!(local_melee_damage(0, 2, 0, "zombie"), 6.0);
        assert_eq!(local_melee_damage(0, 2, 0, "spider"), 1.0);
        assert_eq!(local_melee_damage(0, 0, 3, "spider"), 8.5);
        assert_eq!(local_melee_damage(0, 0, 3, "zombie"), 1.0);
        assert_eq!(local_melee_damage(2, 1, 1, "drowned"), 1.0 + 1.5 + 2.5);
        assert!(local_mob_is_undead("phantom") && local_mob_is_undead("drowned") && !local_mob_is_undead("pig"));
        assert!(local_mob_is_arthropod("bee") && local_mob_is_arthropod("silverfish") && !local_mob_is_arthropod("cow"));
        let pig = xycl_game::builtin::entity_type_id("minecraft:pig").unwrap() as i32;
        assert_eq!(xycl_game::mobs::mob_max_health(pig), 10.0);
        let mut mobs = xycl_game::mobs::LocalMobs::spawn([0.0, 64.0, 0.0], &[], 0, 1);
        let id = mobs.spawn_at(pig, [0.5, 65.0, 0.5]);
        assert_eq!(mobs.health.get(&id), Some(&10.0));
        assert!(!mobs.damage(id, 3.0));
        assert_eq!(mobs.health.get(&id), Some(&7.0));
        assert_eq!(mobs.entities.get(&id).map(|e| e.hurt_ticks), Some(10));
        assert!(!mobs.damage(id, 6.5));
        assert!(mobs.damage(id, 0.5));
        assert_eq!(mobs.health.get(&id), Some(&0.0));
        assert!(!mobs.damage(id, f32::NAN));
        assert!(!mobs.damage(999_999, 1.0));
    }

    #[test]
    fn local_protection_feather_falling_and_looting_scale_with_enchantment_level() {
        assert_eq!(local_protection_multiplier(0), 1.0);
        assert!((local_protection_multiplier(4) - 0.84).abs() < 1e-6);
        assert!((local_protection_multiplier(20) - 0.2).abs() < 1e-6);
        assert!((local_protection_multiplier(99) - 0.2).abs() < 1e-6);
        assert_eq!(local_feather_falling_multiplier(0), 1.0);
        assert!((local_feather_falling_multiplier(4) - 0.52).abs() < 1e-6);
        assert!((local_feather_falling_multiplier(9) - 0.52).abs() < 1e-6);
        assert_eq!(local_looting_bonus(0, 123), 0);
        assert_eq!(local_looting_bonus(3, 0), 0);
        assert_eq!(local_looting_bonus(3, 3), 3);
        assert_eq!(local_looting_bonus(3, 4), 0);
        assert_eq!(local_looting_bonus(3, u64::MAX), 3);
        let mut inv = LocalInventory::new(&[("minecraft:diamond_sword".to_string(), 0)]);
        inv.slots[36].as_mut().unwrap().components.enchantments = vec![
            ("minecraft:looting".to_string(), 3),
            ("minecraft:protection".to_string(), 4),
            ("minecraft:feather_falling".to_string(), 2),
        ];
        assert_eq!(local_held_enchantment(&inv, 0, "minecraft:looting"), 3);
        assert!((local_protection_multiplier(local_held_enchantment(&inv, 0, "minecraft:protection")) - 0.84).abs() < 1e-6);
        assert!((local_feather_falling_multiplier(local_held_enchantment(&inv, 0, "minecraft:feather_falling")) - 0.76).abs() < 1e-6);
    }

    #[test]
    fn local_tnt_primes_ticks_falls_and_damage_falls_off_with_distance() {
        let mut tnts = Vec::new();
        local_tnt_prime(&mut tnts, [8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 2.0);
        local_tnt_prime(&mut tnts, [f64::NAN, 0.0, 0.0], [0.0; 3], 80.0);
        local_tnt_prime(&mut tnts, [0.0, 0.0, 0.0], [0.0; 3], 500.0);
        assert_eq!(tnts.len(), 2);
        assert_eq!(tnts[1].fuse, 80.0);
        let exploded = local_tnt_tick(&mut tnts, 0.05, &|_, _, _| false);
        assert!(exploded.is_empty());
        assert!((tnts[0].fuse - 1.0).abs() < 1e-9);
        let exploded = local_tnt_tick(&mut tnts, 0.05, &|_, _, _| false);
        assert_eq!(exploded.len(), 1);
        assert_eq!(exploded[0][0], 8.5);
        assert_eq!(exploded[0][2], 8.5);
        assert!((exploded[0][1] - 69.96).abs() < 1e-6);
        assert_eq!(tnts.len(), 1);

        tnts.clear();
        local_tnt_prime(&mut tnts, [8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 80.0);
        for _ in 0..150 {
            let _ = local_tnt_tick(&mut tnts, 0.01, &|_, y, _| y <= 65);
        }
        assert_eq!(tnts.len(), 1);
        assert!((tnts[0].pos[1] - 66.0).abs() < 1e-9);
        assert_eq!(tnts[0].velocity[1], 0.0);
        assert!((tnts[0].fuse - 50.0).abs() < 1e-6);

        let mut rng = 0x1234u64;
        for _ in 0..200 {
            let fuse = local_tnt_short_fuse(&mut rng);
            assert!((10.0..=29.0).contains(&fuse));
        }
        assert!((local_tnt_damage(0.0, 4.0) - 57.0).abs() < 1e-4);
        assert!((local_tnt_damage(4.0, 4.0) - 22.0).abs() < 1e-4);
        assert_eq!(local_tnt_damage(8.0, 4.0), 0.0);
        assert_eq!(local_tnt_damage(f64::NAN, 4.0), 0.0);
        for name in ["minecraft:bedrock", "obsidian", "water", "lava"] {
            assert!(local_tnt_block_protected(name));
        }
        for name in ["minecraft:stone", "minecraft:dirt", "minecraft:tnt"] {
            assert!(!local_tnt_block_protected(name));
        }
    }

    #[test]
    fn local_tnt_explode_breaks_radius_protects_tough_blocks_and_chains_tnt() {
        let (table, mut world, solids) = beacon_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let dirt = table.find_state("minecraft:dirt", &[]).unwrap();
        let obsidian = table.find_state("minecraft:obsidian", &[]).unwrap();
        let tnt = table.find_state("minecraft:tnt", &[]).unwrap();
        world.set_block_state(6, 65, 6, stone);
        world.set_block_state(2, 65, 6, dirt);
        world.set_block_state(11, 65, 6, stone);
        world.set_block_state(12, 65, 6, stone);
        world.set_block_state(6, 66, 6, obsidian);
        world.set_block_state(7, 66, 6, tnt);
        let mut edits = Vec::new();
        let mut tnts = Vec::new();
        let mut rng = 0x55u64;
        let destroyed = local_tnt_explode_blocks(&mut world, table, &solids, &mut edits, &mut tnts, [6.5, 65.0, 6.5], 4.0, &mut rng);
        assert_eq!(destroyed, 3);
        assert_eq!(world.block_state(6, 65, 6), 0);
        assert_eq!(world.block_state(2, 65, 6), 0);
        assert_eq!(world.block_state(11, 65, 6), 0);
        assert_eq!(world.block_state(12, 65, 6), stone);
        assert_eq!(world.block_state(6, 66, 6), obsidian);
        assert_eq!(world.block_state(7, 66, 6), 0);
        assert_eq!(tnts.len(), 1);
        assert!((10.0..=29.0).contains(&tnts[0].fuse));
        assert_eq!(tnts[0].velocity, [0.0, 4.0, 0.0]);
        assert_eq!(edits.len(), 4);
    }

    #[test]
    fn local_tnt_save_roundtrips_and_defaults_for_old_saves() {
        let saved: LocalSave = serde_json::from_str(r#"{"tnts":[{"pos":[1.5,70.0,-2.5],"velocity":[0.0,3.0,0.0],"fuse":42.0}]}"#).unwrap();
        assert_eq!(saved.tnts.len(), 1);
        assert_eq!(saved.tnts[0].pos, [1.5, 70.0, -2.5]);
        assert_eq!(saved.tnts[0].velocity, [0.0, 3.0, 0.0]);
        assert_eq!(saved.tnts[0].fuse, 42.0);
        let legacy: LocalSave = serde_json::from_str("{}").unwrap();
        assert!(legacy.tnts.is_empty());
    }

    #[test]
    fn local_bow_power_and_arrow_damage_follow_26_4() {
        assert_eq!(local_bow_power(0.0), 0.0);
        assert!((local_bow_power(10.0) - 0.416_666_7).abs() < 1e-5);
        assert_eq!(local_bow_power(20.0), 1.0);
        assert_eq!(local_bow_power(40.0), 1.0);
        assert_eq!(local_bow_arrow_damage(0), 2.0);
        assert_eq!(local_bow_arrow_damage(1), 3.0);
        assert_eq!(local_bow_arrow_damage(5), 5.0);
        assert_eq!(local_crossbow_charge_seconds(0), 1.25);
        assert_eq!(local_crossbow_charge_seconds(3), 0.5);
        assert_eq!(local_crossbow_charge_seconds(9), 0.25);
        let arrow = local_arrow_projectile([0.5, 66.0, 6.5], -90.0, 0.0, 3.0, 5.0);
        assert_eq!(arrow.kind, 5);
        assert_eq!(arrow.damage, 5.0);
        assert_eq!(arrow.gravity, 0.05);
        assert!((arrow.velocity[0] - 3.0).abs() < 1e-9 && arrow.velocity[1].abs() < 1e-9);
        let no_solid = |_: i32, _: i32, _: i32| false;
        let water = |_: i32, _: i32, _: i32| 1u8;
        let entities = std::collections::HashMap::new();
        let mut list = vec![arrow];
        let hits = local_projectile_tick(&mut list, &no_solid, &water, &entities);
        assert!(hits.is_empty());
        let moved = &list[0];
        assert!((moved.velocity[0] - 1.8).abs() < 1e-9);
        assert!((moved.velocity[1] + 0.03).abs() < 1e-9);
    }

    #[test]
    fn local_skeleton_bow_formulas_follow_26_4() {
        assert_eq!(local_skeleton_short(xycl_game::builtin::entity_type_id("minecraft:skeleton").unwrap() as i32), Some("skeleton"));
        assert_eq!(local_skeleton_short(xycl_game::builtin::entity_type_id("minecraft:bogged").unwrap() as i32), Some("bogged"));
        assert_eq!(local_skeleton_short(xycl_game::builtin::entity_type_id("minecraft:zombie").unwrap() as i32), None);
        assert_eq!(local_skeleton_short(xycl_game::builtin::entity_type_id("minecraft:skeleton_horse").unwrap() as i32), None);
        assert_eq!(local_skeleton_interval("skeleton"), 40);
        assert_eq!(local_skeleton_interval("stray"), 40);
        assert_eq!(local_skeleton_interval("wither_skeleton"), 40);
        assert_eq!(local_skeleton_interval("bogged"), 70);
        assert_eq!(local_skeleton_interval("parched"), 70);
        // power 1.0、普通难度 id 2、两次掷骰都是 0.5 → 2.0 + 2*0.11 = 2.22。
        assert!((local_skeleton_arrow_base_damage(1.0, 2, 0.5, 0.5) - 2.22).abs() < 1e-5);
        assert!((local_skeleton_arrow_base_damage(1.0, 2, 0.0, 1.0) - 2.22).abs() < 1e-5);
        assert!((local_skeleton_arrow_base_damage(1.0, 2, 0.0, 0.0) - (2.22 - 0.57425)).abs() < 1e-5);
        assert_eq!(local_arrow_hit_damage(3.0, 2.0), 6.0);
        assert_eq!(local_arrow_hit_damage(3.1, 2.2), 7.0);
        // 无噪声时：归一化瞄准向量（含 0.2*水平距离的弹道修正）乘 1.6。
        let mut flat = [0.5f32; 6].into_iter();
        let v = local_skeleton_arrow_velocity([0.0, 64.0, 0.0], [10.0, 64.0, 0.0], 6.0, &mut || flat.next().unwrap());
        // 箭从眼下方 0.1 格射出，所以竖直分量 = 0.3333 + 0.1 + 水平距离*0.2。
        let aim = [10.0f64, 0.3333333333333333 + 0.1 + 2.0, 0.0];
        let len = (aim[0] * aim[0] + aim[1] * aim[1]).sqrt();
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        assert!((speed - 1.6).abs() < 1e-9);
        assert!((v[0] - aim[0] / len * 1.6).abs() < 1e-9);
        assert!((v[1] - aim[1] / len * 1.6).abs() < 1e-9);
        assert!(v[2].abs() < 1e-12);
        // 低掷骰（0.0+0.0-1）使每轴减去 0.0172275*6，再整体乘 1.6。
        let mut low = [0.0f32; 6].into_iter();
        let v = local_skeleton_arrow_velocity([0.0, 64.0, 0.0], [10.0, 64.0, 0.0], 6.0, &mut || low.next().unwrap());
        let noise = local_triangle(0.0, 0.0172275 * 6.0, 0.0, 0.0) as f64;
        assert!((v[0] - (aim[0] / len + noise) * 1.6).abs() < 1e-9);
        assert!((v[2] - noise * 1.6).abs() < 1e-9);
    }

    #[test]
    fn local_skeleton_ai_draws_for_twenty_ticks_and_cancels_without_sight() {
        let mut ai = LocalSkeletonAi::new();
        for _ in 0..100 {
            assert!(!local_skeleton_ai_tick(&mut ai, false, 40));
        }
        assert!(!ai.drawing);
        let mut shot_tick = None;
        for tick in 1..=100 {
            if local_skeleton_ai_tick(&mut ai, true, 40) {
                shot_tick = Some(tick);
                break;
            }
        }
        // 起手刻（attack_time 递减到 0）之后拉弓 20 刻，第 21 刻射出并重置 40 刻间隔。
        assert_eq!(shot_tick, Some(21));
        assert_eq!(ai.attack_time, 40);
        let mut next_shot = None;
        for tick in 1..=100 {
            if local_skeleton_ai_tick(&mut ai, true, 40) {
                next_shot = Some(tick);
                break;
            }
        }
        assert_eq!(next_shot, Some(60));
        // 失去视线：先清零再递减，seeTime < -60 时松开弓，不会射出。
        let mut ai = LocalSkeletonAi::new();
        for _ in 0..5 {
            assert!(!local_skeleton_ai_tick(&mut ai, true, 40));
        }
        assert!(ai.drawing);
        let mut cancelled = None;
        for tick in 1..=200 {
            assert!(!local_skeleton_ai_tick(&mut ai, false, 40));
            if !ai.drawing {
                cancelled = Some(tick);
                break;
            }
        }
        assert_eq!(cancelled, Some(61));
    }

    #[test]
    fn local_hostile_arrows_hit_only_the_player_box() {
        let no_solid = |_: i32, _: i32, _: i32| false;
        let air = |_: i32, _: i32, _: i32| 0u8;
        let entities = std::collections::HashMap::new();
        let box_min = [-0.3, 64.0, -0.3];
        let box_max = [0.3, 65.8, 0.3];
        let arrow = |shooter: Option<i32>| LocalProjectile {
            kind: 5, pos: [0.0, 64.5, -0.4], velocity: [0.0, 0.0, 0.8], age: 0.0, gravity: 0.05,
            potion: String::new(), damage: 2.0, shooter, poison_ticks: if shooter.is_some() { 100 } else { 0 },
        };
        let mut hostile = vec![arrow(Some(7))];
        let hits = local_projectile_tick_inner(&mut hostile, &no_solid, &air, &entities, Some((box_min, box_max)));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entity, Some(-1));
        assert_eq!(hits[0].shooter, Some(7));
        assert_eq!(hits[0].poison_ticks, 100);
        assert_eq!(hits[0].damage, 2.0);
        assert!(hostile.is_empty());
        // 玩家自己的箭不检测玩家碰撞箱，也不对生物列表走敌对路径。
        let mut own = vec![arrow(None)];
        let hits = local_projectile_tick_inner(&mut own, &no_solid, &air, &entities, Some((box_min, box_max)));
        assert!(hits.is_empty());
        assert_eq!(own.len(), 1);
        assert!(local_segment_hits_box([0.0, 64.0, -1.0], [0.0, 64.0, 1.0], box_min, box_max));
        assert!(!local_segment_hits_box([1.0, 64.0, -1.0], [1.0, 64.0, 1.0], box_min, box_max));
    }

    #[test]
    fn local_arrow_ammo_selection_and_infinity_consumption() {
        let mut inv = LocalInventory::new(&[]);
        inv.slots[40] = Some(LocalStack { item: "minecraft:arrow".to_string(), state: 0, count: 2, ..Default::default() });
        let slot = local_arrow_slot(&inv).expect("arrow slot");
        assert_eq!(slot, 40);
        assert!(!local_consume_arrow(&mut inv, slot, false, true));
        assert_eq!(inv.slots[40].as_ref().map(|s| s.count), Some(2));
        assert!(local_consume_arrow(&mut inv, slot, false, false));
        assert_eq!(inv.slots[40].as_ref().map(|s| s.count), Some(1));
        assert!(!local_consume_arrow(&mut inv, slot, true, false));
        assert_eq!(inv.slots[40].as_ref().map(|s| s.count), Some(1));
        assert!(local_consume_arrow(&mut inv, slot, false, false));
        assert!(inv.slots[40].is_none());
        inv.slots[41] = Some(LocalStack { item: "minecraft:tipped_arrow".to_string(), state: 0, count: 1, ..Default::default() });
        inv.slots[45] = Some(LocalStack { item: "minecraft:spectral_arrow".to_string(), state: 0, count: 1, ..Default::default() });
        let slot = local_arrow_slot(&inv).expect("tipped arrow slot");
        assert_eq!(slot, 41);
        assert!(local_consume_arrow(&mut inv, slot, false, true));
        assert!(inv.slots[41].is_none());
        assert_eq!(local_arrow_slot(&inv), Some(45));
        assert!(local_consume_arrow(&mut inv, 45, false, false));
        assert!(local_arrow_slot(&inv).is_none());
    }

    #[test]
    fn local_arrow_flies_hits_mob_and_stops_at_blocks() {
        let no_solid = |_: i32, _: i32, _: i32| false;
        let no_fluid = |_: i32, _: i32, _: i32| 0u8;
        let entities = std::collections::HashMap::new();
        let wall = |x: i32, _: i32, _: i32| x >= 2;
        let mut list = vec![local_arrow_projectile([0.5, 66.0, 6.5], -90.0, 0.0, 3.0, 2.0)];
        let mut last = None;
        for _ in 0..20 {
            let mut hits = local_projectile_tick(&mut list, &wall, &no_fluid, &entities);
            if !hits.is_empty() { last = Some(hits.remove(0)); break; }
        }
        let hit = last.expect("arrow wall hit");
        assert_eq!(hit.kind, 5);
        assert!(hit.entity.is_none());
        assert_eq!(hit.damage, 2.0);
        assert!(hit.pos[0] < 2.0 && list.is_empty());
        let zombie = xycl_game::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let mut mobs = xycl_game::mobs::LocalMobs::spawn([4.5, 65.0, 6.5], &[], 0, 1);
        let id = mobs.spawn_at(zombie, [2.5, 65.0, 6.5]);
        let mut list = vec![local_arrow_projectile([0.5, 66.0, 6.5], -90.0, 0.0, 3.0, local_bow_arrow_damage(5))];
        let mut last = None;
        for _ in 0..20 {
            let mut hits = local_projectile_tick(&mut list, &no_solid, &no_fluid, &mobs.entities);
            if !hits.is_empty() { last = Some(hits.remove(0)); break; }
        }
        let hit = last.expect("arrow mob hit");
        assert_eq!(hit.kind, 5);
        assert_eq!(hit.entity, Some(id));
        assert_eq!(hit.damage, 5.0);
        assert!(!mobs.damage(id, hit.damage));
        assert_eq!(mobs.health[&id], 15.0);
    }

    #[test]
    #[test]
    fn local_projectiles_follow_throwable_physics_and_hit_blocks() {
        let spawned = local_projectile_spawn(0, [1.0, 65.0, 2.0], [0.0, 0.0, 1.0]);
        assert_eq!(spawned.pos, [1.0, 64.9, 2.0]);
        assert_eq!(spawned.velocity, [0.0, 0.0, 1.5]);
        let mut projectiles = vec![spawned];
        let no_solid = |_: i32, _: i32, _: i32| false;
        let no_fluid = |_: i32, _: i32, _: i32| 0u8;
        let entities = std::collections::HashMap::new();
        let hits = local_projectile_tick(&mut projectiles, &no_solid, &no_fluid, &entities);
        assert!(hits.is_empty());
        assert_eq!(projectiles.len(), 1);
        assert!(projectiles[0].velocity[0].abs() < 1e-12);
        assert!((projectiles[0].velocity[1] + 0.0297).abs() < 1e-9);
        assert!((projectiles[0].velocity[2] - 1.485).abs() < 1e-9);
        assert!((projectiles[0].pos[2] - 3.485).abs() < 1e-9);
        // 水中阻力 0.8。
        let water = |_: i32, _: i32, _: i32| 1u8;
        let before = projectiles[0].velocity[2];
        let _ = local_projectile_tick(&mut projectiles, &no_solid, &water, &entities);
        assert!((projectiles[0].velocity[2] - before * 0.8).abs() < 1e-9);
        // 撞到实心方块后移除并给出命中事件。
        let mut projectiles = vec![local_projectile_spawn(2, [0.5, 65.0, 0.5], [1.0, 0.0, 0.0])];
        let wall = |x: i32, _: i32, _: i32| x >= 2;
        let mut last = None;
        for _ in 0..10 {
            let mut hits = local_projectile_tick(&mut projectiles, &wall, &no_fluid, &entities);
            if !hits.is_empty() { last = Some(hits.remove(0)); break; }
        }
        let hit = last.expect("wall hit");
        assert_eq!(hit.kind, 2);
        assert!(hit.entity.is_none());
        assert!(hit.pos[0] < 2.0 && hit.old_pos[0] < 2.0);
        assert!(projectiles.is_empty());
    }

    #[test]
    fn local_projectile_hits_mob_and_egg_and_pearl_rules_follow_26_4() {
        let blaze = xycl_game::builtin::entity_type_id("minecraft:blaze").unwrap() as i32;
        let zombie = xycl_game::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let mut mobs = xycl_game::mobs::LocalMobs::spawn([4.5, 65.0, 6.5], &[], 0, 1);
        let id = mobs.spawn_at(blaze, [2.5, 65.0, 6.5]);
        let mut projectiles = vec![local_projectile_spawn(0, [0.5, 66.0, 6.5], [1.0, 0.0, 0.0])];
        let no_solid = |_: i32, _: i32, _: i32| false;
        let no_fluid = |_: i32, _: i32, _: i32| 0u8;
        let mut hit = None;
        for _ in 0..10 {
            let mut hits = local_projectile_tick(&mut projectiles, &no_solid, &no_fluid, &mobs.entities);
            if !hits.is_empty() { hit = Some(hits.remove(0)); break; }
        }
        let hit = hit.expect("entity hit");
        assert_eq!(hit.entity, Some(id));
        let name = xycl_game::builtin::entity_type_name(mobs.entities[&id].kind as u32).unwrap();
        assert_eq!(local_snowball_damage(name), 3.0);
        assert!(!mobs.damage(id, local_snowball_damage(name)));
        let zombie_id = mobs.spawn_at(zombie, [2.5, 65.0, 6.5]);
        assert_eq!(local_snowball_damage("minecraft:zombie"), 0.0);
        assert_eq!(local_snowball_damage("minecraft:blaze"), 3.0);
        assert_eq!(local_egg_chicken_count(0, 0), 4);
        assert_eq!(local_egg_chicken_count(8, 1), 1);
        assert_eq!(local_egg_chicken_count(1, 0), 0);
        let _ = zombie_id;
    }

    #[test]
    fn local_splash_potion_scales_effects_and_lingering_cloud_tick() {
        // 4 格内线性衰减。
        assert!((local_splash_effect_scale(0.0) - 1.0).abs() < 1e-9);
        assert!((local_splash_effect_scale(2.0) - 0.5).abs() < 1e-9);
        assert_eq!(local_splash_effect_scale(4.0), 0.0);
        assert_eq!(local_splash_effect_scale(9.0), 0.0);
        assert_eq!(local_splash_effect_scale(f64::NAN), 0.0);
        assert!((local_splash_effect_scale(-1.0) - 1.0).abs() < 1e-9);
        // 即时公式 (int)(scale * (base << amp) + 0.5)。
        assert_eq!(local_instant_potion_amount("instant_health", 0, 1.0), 4.0);
        assert_eq!(local_instant_potion_amount("instant_health", 1, 1.0), 8.0);
        assert_eq!(local_instant_potion_amount("instant_health", 0, 0.5), 2.0);
        assert_eq!(local_instant_potion_amount("instant_damage", 0, 1.0), 6.0);
        assert_eq!(local_instant_potion_amount("instant_damage", 1, 1.0), 12.0);
        assert_eq!(local_instant_potion_amount("instant_damage", 0, 0.5), 3.0);
        assert_eq!(local_instant_potion_amount("speed", 0, 1.0), 0.0);
        // 对玩家：治疗、吸收护盾、保护附魔与持续时间缩放。
        let mut effects = Vec::new();
        let mut health = 10.0f32;
        let mut absorb = 0.0f32;
        local_splash_apply_player("minecraft:healing", 1.0, 1.0, &mut health, &mut absorb, &mut effects, 1.0, false);
        assert_eq!(health, 14.0);
        local_splash_apply_player("minecraft:strong_healing", 0.5, 0.5, &mut health, &mut absorb, &mut effects, 1.0, false);
        assert_eq!(health, 18.0);
        let mut health = 20.0f32;
        let mut absorb = 5.0f32;
        local_splash_apply_player("minecraft:harming", 1.0, 1.0, &mut health, &mut absorb, &mut effects, 0.5, false);
        // 6 点伤害 * 保护 0.5 = 3，先由 5 点吸收护盾承担。
        assert_eq!(health, 20.0);
        assert!((absorb - 2.0).abs() < 1e-6);
        let mut health = 20.0f32;
        let mut absorb = 0.0f32;
        local_splash_apply_player("minecraft:harming", 1.0, 1.0, &mut health, &mut absorb, &mut effects, 0.5, false);
        assert_eq!(health, 17.0);
        // 创造模式不受瞬间伤害。
        let mut health = 20.0f32;
        local_splash_apply_player("minecraft:harming", 1.0, 1.0, &mut health, &mut absorb, &mut effects, 1.0, true);
        assert_eq!(health, 20.0);
        // 非即时效果按 scale 缩短：迅捷 3600 * 0.5 = 1800；缓慢 400 * 0.04 = 16 <= 20 跳过。
        local_splash_apply_player("minecraft:swiftness", 0.5, 0.5, &mut health, &mut absorb, &mut effects, 1.0, false);
        assert!(effects.iter().any(|(name, _, duration)| name == "minecraft:speed" && *duration == 1800));
        local_splash_apply_player("minecraft:strong_slowness", 0.04, 0.04, &mut health, &mut absorb, &mut effects, 1.0, false);
        assert!(effects.iter().all(|(name, _, _)| name != "minecraft:slowness"));
        // 对生物：只结算即时效果，亡灵的治疗/伤害反向。
        let zombie = xycl_game::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let mut mobs = xycl_game::mobs::LocalMobs::spawn([0.0, 64.0, 0.0], &[], 0, 1);
        let id = mobs.spawn_at(zombie, [0.5, 65.0, 0.5]);
        assert!(!local_splash_apply_mob("minecraft:harming", 0.5, &mut mobs, id));
        assert_eq!(mobs.health.get(&id), Some(&20.0));
        assert!(!local_splash_apply_mob("minecraft:healing", 1.0, &mut mobs, id));
        assert_eq!(mobs.health.get(&id), Some(&16.0));
        // 滞留药水云：等待 10 刻，之后每 5 刻结算，半径每刻 -0.005，约 510 刻耗尽。
        let mut cloud = LocalPotionCloud::new([8.0, 64.0, 8.0], "minecraft:poison");
        assert_eq!(cloud.radius, 3.0);
        for tick in 1..=9 {
            assert_eq!(cloud.step(), Some(false), "tick {tick}");
        }
        assert_eq!(cloud.step(), Some(true)); // age 10
        assert!((cloud.radius - 2.995).abs() < 1e-4);
        assert_eq!(cloud.step(), Some(false));
        assert_eq!(cloud.step(), Some(false));
        assert_eq!(cloud.step(), Some(false));
        assert_eq!(cloud.step(), Some(false));
        assert_eq!(cloud.step(), Some(true)); // age 15
        assert!(cloud.contains_player([8.5, 64.2, 8.5]));
        assert!(!cloud.contains_player([12.0, 64.2, 8.5]));
        assert!(!cloud.contains_player([8.5, 65.0, 8.5]));
        assert!(!cloud.contains_player([8.5, 62.0, 8.5]));
        let mut stepped = 15usize;
        loop {
            match cloud.step() {
                Some(_) => stepped += 1,
                None => break,
            }
            assert!(stepped < 1000);
        }
        // 浮点累计误差可能让半径提前一刻跌破 0.5。
        assert!((508..=509).contains(&stepped));
        // 喷溅/滞留投掷：初速 0.5、俯仰 -20°、重力 0.05。
        let thrown = local_potion_projectile_spawn(3, "minecraft:healing", [1.0, 65.0, 2.0], 0.0, 0.0);
        assert_eq!(thrown.kind, 3);
        assert_eq!(thrown.pos, [1.0, 64.9, 2.0]);
        assert_eq!(thrown.gravity, 0.05);
        assert_eq!(thrown.potion, "minecraft:healing");
        assert!((thrown.velocity[1] - 0.5 * 20.0f64.to_radians().sin()).abs() < 1e-9);
        assert!((thrown.velocity[2] - 0.5 * 20.0f64.to_radians().cos()).abs() < 1e-9);
        assert_eq!(thrown.velocity[0], 0.0);
        let lingering = local_potion_projectile_spawn(4, "minecraft:poison", [1.0, 65.0, 2.0], 0.0, 0.0);
        assert_eq!(lingering.kind, 4);
        assert_eq!(lingering.gravity, 0.05);
    }

    #[test]
    fn local_fishing_open_water_follows_26_4_column_rules() {
        let (table, mut world, _solids) = beacon_test_world();
        let water = table.find_state("minecraft:water", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for x in 6..=10 {
            for z in 6..=10 {
                world.set_block_state(x, 62, z, water);
                world.set_block_state(x, 63, z, water);
            }
        }
        assert!(crate::fishing::open_water(&world, table, [8, 63, 8]));
        // 某一层混入石头即失败。
        world.set_block_state(6, 63, 6, stone);
        assert!(!crate::fishing::open_water(&world, table, [8, 63, 8]));
        world.set_block_state(6, 63, 6, water);
        // 上方空气层之上不能再出现水层。
        world.set_block_state(8, 65, 8, water);
        assert!(!crate::fishing::open_water(&world, table, [8, 63, 8]));
        world.set_block_state(8, 65, 8, 0);
        // 最底层（y=-1）必须是水：只有一层水、下方是空气时不算开阔水面。
        let (table2, mut world2, _) = beacon_test_world();
        let water2 = table2.find_state("minecraft:water", &[]).unwrap();
        for x in 6..=10 {
            for z in 6..=10 {
                world2.set_block_state(x, 63, z, water2);
            }
        }
        assert!(!crate::fishing::open_water(&world2, table2, [8, 63, 8]));
        // 5x5 区域外不影响；底层补水后为开阔水面。
        world2.set_block_state(5, 63, 8, table2.find_state("minecraft:stone", &[]).unwrap());
        for x in 6..=10 {
            for z in 6..=10 {
                world2.set_block_state(x, 62, z, water2);
            }
        }
        assert!(crate::fishing::open_water(&world2, table2, [8, 63, 8]));
    }
    #[test]
    fn local_redstone_lever_wire_lamp_and_button_follow_simplified_rules() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let stone_button = table.find_state("minecraft:stone_button", &[("powered", "false")]).unwrap();
        let oak_button = table.find_state("minecraft:oak_button", &[("powered", "false")]).unwrap();
        let redstone = table.find_state("minecraft:redstone_block", &[]).unwrap();
        assert_eq!(redstone::default_placement(table, table.find_state("minecraft:lever", &[]).unwrap()), lever);
        assert_eq!(redstone::default_placement(table, table.find_state("minecraft:redstone_lamp", &[]).unwrap()), lamp);
        assert_eq!(redstone::default_placement(table, table.find_state("minecraft:stone_button", &[]).unwrap()), stone_button);
        assert_eq!(redstone::default_placement(table, redstone), redstone);
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let power_at = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lit_at = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        world.set_block_state(8, 65, 8, lever);
        world.set_block_state(9, 65, 8, wire);
        world.set_block_state(10, 65, 8, wire);
        world.set_block_state(11, 65, 8, lamp);
        let _ = redstone::update(&mut world, table, &[(8, 65, 8)]);
        assert_eq!(power_at(&world, [9, 65, 8]), 0);
        assert!(!lit_at(&world, [11, 65, 8]));
        assert_eq!(redstone::click(&mut world, table, [8, 65, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(8, 65, 8)]);
        assert_eq!(power_at(&world, [9, 65, 8]), 15);
        assert_eq!(power_at(&world, [10, 65, 8]), 14);
        assert!(lit_at(&world, [11, 65, 8]));
        assert_eq!(redstone::click(&mut world, table, [8, 65, 8]), Some(redstone::Click::Lever { powered: false }));
        let changed = redstone::update(&mut world, table, &[(8, 65, 8)]);
        assert!(changed.contains(&(11, 65, 8, lamp)));
        assert_eq!(power_at(&world, [9, 65, 8]), 0);
        assert!(!lit_at(&world, [11, 65, 8]));
        assert!(changed.iter().any(|&(x, y, z, state)| {
            (x, y, z) == (9, 65, 8)
                && parse_props(table.variant_key(state)).get("power").copied() == Some("0")
        }));
        assert_eq!(redstone::click(&mut world, table, [8, 65, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(8, 65, 8)]);
        world.set_block_state(10, 66, 8, redstone);
        let _ = redstone::update(&mut world, table, &[(10, 66, 8)]);
        assert_eq!(power_at(&world, [10, 65, 8]), 15);
        world.set_block_state(10, 66, 8, 0);
        let _ = redstone::update(&mut world, table, &[(10, 66, 8)]);
        assert_eq!(power_at(&world, [10, 65, 8]), 14);

        world.set_block_state(8, 70, 8, stone_button);
        world.set_block_state(9, 70, 8, lamp);
        assert_eq!(redstone::click(&mut world, table, [8, 70, 8]), Some(redstone::Click::Button { ticks: 20, wooden: false }));
        let _ = redstone::update(&mut world, table, &[(8, 70, 8)]);
        assert!(lit_at(&world, [9, 70, 8]));
        assert_eq!(redstone::click(&mut world, table, [8, 70, 8]), Some(redstone::Click::Consumed));
        assert_eq!(redstone::release_button(&mut world, table, [8, 70, 8]), Some(false));
        let _ = redstone::update(&mut world, table, &[(8, 70, 8)]);
        assert!(!lit_at(&world, [9, 70, 8]));
        assert_eq!(redstone::release_button(&mut world, table, [8, 70, 8]), None);
        world.set_block_state(8, 75, 8, oak_button);
        world.set_block_state(9, 75, 8, lamp);
        assert_eq!(redstone::click(&mut world, table, [8, 75, 8]), Some(redstone::Click::Button { ticks: 30, wooden: true }));
        let _ = redstone::update(&mut world, table, &[(8, 75, 8)]);
        assert!(lit_at(&world, [9, 75, 8]));
        assert_eq!(redstone::release_button(&mut world, table, [8, 75, 8]), Some(true));
        let _ = redstone::update(&mut world, table, &[(8, 75, 8)]);
        assert!(!lit_at(&world, [9, 75, 8]));
        assert!(local_block_drop("minecraft:redstone_wire") == Some("minecraft:redstone"));
        assert!(local_block_can_harvest("minecraft:redstone_wire", None));

        world.set_block_state(2, 65, 2, wire);
        world.set_block_state(3, 65, 2, redstone);
        let changed = redstone::update(&mut world, table, &[(2, 65, 2)]);
        assert!(!changed.is_empty());
        assert_eq!(power_at(&world, [2, 65, 2]), 15);
        assert_eq!(prop(&world, [2, 65, 2], "east").as_deref(), Some("side"));
        assert_eq!(prop(&world, [2, 65, 2], "west").as_deref(), Some("none"));

        // Doors (both halves), trapdoors and fence gates follow adjacent power;
        // iron doors only open via redstone.
        let door_lower = table.find_state("minecraft:oak_door", &[("half", "lower"), ("open", "false")]).unwrap();
        let door_upper = table.find_state("minecraft:oak_door", &[("half", "upper"), ("open", "false")]).unwrap();
        let trapdoor = table.find_state("minecraft:oak_trapdoor", &[("open", "false")]).unwrap();
        let gate = table.find_state("minecraft:oak_fence_gate", &[("open", "false")]).unwrap();
        let iron_lower = table.find_state("minecraft:iron_door", &[("half", "lower"), ("open", "false")]).unwrap();
        let iron_upper = table.find_state("minecraft:iron_door", &[("half", "upper"), ("open", "false")]).unwrap();
        world.set_block_state(2, 70, 2, lever);
        world.set_block_state(3, 70, 2, wire);
        world.set_block_state(4, 70, 2, door_lower);
        world.set_block_state(4, 71, 2, door_upper);
        world.set_block_state(3, 71, 2, trapdoor);
        world.set_block_state(3, 69, 2, gate);
        world.set_block_state(7, 70, 2, iron_lower);
        world.set_block_state(7, 71, 2, iron_upper);
        world.set_block_state(6, 70, 2, wire);
        world.set_block_state(5, 70, 2, lever);
        let _ = redstone::update(&mut world, table, &[(2, 70, 2), (5, 70, 2)]);
        assert_eq!(prop(&world, [4, 70, 2], "open").as_deref(), Some("false"));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        assert_eq!(redstone::click(&mut world, table, [5, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let changed = redstone::update(&mut world, table, &[(2, 70, 2), (5, 70, 2)]);
        assert_eq!(prop(&world, [4, 70, 2], "open").as_deref(), Some("true"));
        assert_eq!(prop(&world, [4, 71, 2], "open").as_deref(), Some("true"));
        assert_eq!(prop(&world, [3, 71, 2], "open").as_deref(), Some("true"));
        assert_eq!(prop(&world, [3, 69, 2], "open").as_deref(), Some("true"));
        assert_eq!(prop(&world, [7, 70, 2], "open").as_deref(), Some("true"));
        assert_eq!(prop(&world, [7, 71, 2], "open").as_deref(), Some("true"));
        assert!(changed.contains(&(4, 71, 2, table.state_with(door_upper, &[("open", "true")]).unwrap())));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        assert_eq!(redstone::click(&mut world, table, [5, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2), (5, 70, 2)]);
        assert_eq!(prop(&world, [4, 70, 2], "open").as_deref(), Some("false"));
        assert_eq!(prop(&world, [4, 71, 2], "open").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 71, 2], "open").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 69, 2], "open").as_deref(), Some("false"));
        assert_eq!(prop(&world, [7, 70, 2], "open").as_deref(), Some("false"));
        assert_eq!(prop(&world, [7, 71, 2], "open").as_deref(), Some("false"));
    }

    #[test]
    fn local_repeaters_and_comparators_follow_delays_locking_and_compare_modes() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let lit_at = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        let power_at = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        // A repeater facing west takes its input from the west and outputs east.
        let repeater = table.find_state("minecraft:repeater", &[("facing", "west"), ("delay", "1"), ("powered", "false")]).unwrap();
        world.set_block_state(1, 70, 4, lever);
        world.set_block_state(2, 70, 4, wire);
        world.set_block_state(3, 70, 4, repeater);
        world.set_block_state(4, 70, 4, wire);
        world.set_block_state(5, 70, 4, lamp);
        let _ = redstone::update(&mut world, table, &[(1, 70, 4)]);
        assert_eq!(redstone::click(&mut world, table, [1, 70, 4]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(1, 70, 4)]);
        assert_eq!(power_at(&world, [2, 70, 4]), 15);
        assert_eq!(prop(&world, [3, 70, 4], "powered").as_deref(), Some("false"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 70, 4], "powered").as_deref(), Some("false"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 70, 4], "powered").as_deref(), Some("true"));
        assert_eq!(power_at(&world, [4, 70, 4]), 15);
        assert!(lit_at(&world, [5, 70, 4]));
        // Clicking cycles delay 1 -> 2 -> 3 -> 4 -> 1; delay 2 means four ticks.
        assert_eq!(redstone::click(&mut world, table, [3, 70, 4]), Some(redstone::Click::Repeater { delay: 2 }));
        assert_eq!(redstone::click(&mut world, table, [3, 70, 4]), Some(redstone::Click::Repeater { delay: 3 }));
        assert_eq!(redstone::click(&mut world, table, [3, 70, 4]), Some(redstone::Click::Repeater { delay: 4 }));
        assert_eq!(redstone::click(&mut world, table, [3, 70, 4]), Some(redstone::Click::Repeater { delay: 1 }));
        assert_eq!(redstone::click(&mut world, table, [3, 70, 4]), Some(redstone::Click::Repeater { delay: 2 }));
        let _ = redstone::update(&mut world, table, &[(3, 70, 4)]);
        assert_eq!(redstone::click(&mut world, table, [1, 70, 4]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(1, 70, 4)]);
        tick(&mut world, 3);
        assert_eq!(prop(&world, [3, 70, 4], "powered").as_deref(), Some("true"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 70, 4], "powered").as_deref(), Some("false"));
        assert!(!lit_at(&world, [5, 70, 4]));
        // A wire beside a repeater (not on its axis) does not connect to it.
        world.set_block_state(3, 70, 5, wire);
        let _ = redstone::update(&mut world, table, &[(3, 70, 4)]);
        assert_eq!(prop(&world, [3, 70, 5], "north").as_deref(), Some("none"));
        // Comparator facing west: input from the west, side lever on its north side.
        let comparator = table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap();
        world.set_block_state(1, 74, 8, lever);
        world.set_block_state(2, 74, 8, wire);
        world.set_block_state(3, 74, 8, comparator);
        world.set_block_state(4, 74, 8, wire);
        world.set_block_state(5, 74, 8, lamp);
        world.set_block_state(3, 74, 7, lever);
        assert_eq!(redstone::click(&mut world, table, [1, 74, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(1, 74, 8)]);
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("false"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("true"));
        assert_eq!(power_at(&world, [4, 74, 8]), 15);
        assert!(lit_at(&world, [5, 74, 8]));
        // Compare mode keeps the output on when the side equals the input.
        assert_eq!(redstone::click(&mut world, table, [3, 74, 7]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(3, 74, 7)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("true"));
        // Switching to subtract mode turns it off when side == input.
        assert_eq!(redstone::click(&mut world, table, [3, 74, 8]), Some(redstone::Click::Comparator { subtract: true }));
        let _ = redstone::update(&mut world, table, &[(3, 74, 8)]);
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("true"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("false"));
        assert!(!lit_at(&world, [5, 74, 8]));
        // Subtract with the side off: input 15 turns the output back on.
        assert_eq!(redstone::click(&mut world, table, [3, 74, 7]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(3, 74, 7)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("true"));
        assert!(lit_at(&world, [5, 74, 8]));
        // Subtract with side == input stays off.
        assert_eq!(redstone::click(&mut world, table, [3, 74, 7]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(3, 74, 7)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 74, 8], "powered").as_deref(), Some("false"));
        // A side repeater pointing into a repeater locks it (holds its state).
        let side_r = table.find_state("minecraft:repeater", &[("facing", "south"), ("delay", "1"), ("powered", "false")]).unwrap();
        let main_r = table.find_state("minecraft:repeater", &[("facing", "west"), ("delay", "1"), ("powered", "false")]).unwrap();
        world.set_block_state(1, 78, 8, lever);
        world.set_block_state(2, 78, 8, wire);
        world.set_block_state(3, 78, 8, main_r);
        world.set_block_state(4, 78, 8, wire);
        world.set_block_state(5, 78, 8, lamp);
        world.set_block_state(3, 78, 9, side_r);
        world.set_block_state(3, 78, 10, wire);
        world.set_block_state(3, 78, 11, lever);
        assert_eq!(redstone::click(&mut world, table, [3, 78, 11]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(3, 78, 11)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 78, 9], "powered").as_deref(), Some("true"));
        assert_eq!(prop(&world, [3, 78, 8], "locked").as_deref(), Some("true"));
        // Main input turns on, but the locked repeater holds its unpowered state.
        assert_eq!(redstone::click(&mut world, table, [1, 78, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(1, 78, 8)]);
        tick(&mut world, 6);
        assert_eq!(prop(&world, [3, 78, 8], "powered").as_deref(), Some("false"));
        assert!(!lit_at(&world, [5, 78, 8]));
        // Unlocking lets the pending input propagate after the configured delay.
        assert_eq!(redstone::click(&mut world, table, [3, 78, 11]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(3, 78, 11)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 78, 9], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 78, 8], "locked").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 78, 8], "powered").as_deref(), Some("false"));
        tick(&mut world, 2);
        assert_eq!(prop(&world, [3, 78, 8], "powered").as_deref(), Some("true"));
        assert!(lit_at(&world, [5, 78, 8]));
    }

    #[test]
    fn local_pistons_push_limits_sticky_pull_and_redstone_blocking() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let planks = table.find_state("minecraft:oak_planks", &[]).unwrap();
        let piston = table.find_state("minecraft:piston", &[("facing", "south"), ("extended", "false")]).unwrap();
        let sticky = table.find_state("minecraft:sticky_piston", &[("facing", "south"), ("extended", "false")]).unwrap();
        let piston_east = table.find_state("minecraft:piston", &[("facing", "east"), ("extended", "false")]).unwrap();
        let head = table.find_state("minecraft:piston_head", &[("facing", "south"), ("type", "normal"), ("short", "false")]).unwrap();
        let head_east = table.find_state("minecraft:piston_head", &[("facing", "east"), ("type", "normal"), ("short", "false")]).unwrap();
        // A normal piston pushes two blocks and leaves them in place when it retracts.
        world.set_block_state(2, 70, 2, piston);
        world.set_block_state(1, 70, 2, lever);
        world.set_block_state(2, 70, 3, stone);
        world.set_block_state(2, 70, 4, planks);
        let _ = redstone::update(&mut world, table, &[(1, 70, 2)]);
        assert_eq!(prop(&world, [2, 70, 2], "extended").as_deref(), Some("false"));
        assert_eq!(redstone::click(&mut world, table, [1, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(1, 70, 2)]);
        assert_eq!(prop(&world, [2, 70, 2], "extended").as_deref(), Some("true"));
        assert_eq!(world.block_state(2, 70, 3), head);
        assert_eq!(world.block_state(2, 70, 4), stone);
        assert_eq!(world.block_state(2, 70, 5), planks);
        assert_eq!(redstone::click(&mut world, table, [1, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(1, 70, 2)]);
        assert_eq!(prop(&world, [2, 70, 2], "extended").as_deref(), Some("false"));
        assert_eq!(world.block_state(2, 70, 3), 0);
        assert_eq!(world.block_state(2, 70, 4), stone);
        assert_eq!(world.block_state(2, 70, 5), planks);
        // A sticky piston pulls the block two cells in front back on retraction.
        world.set_block_state(6, 70, 2, sticky);
        world.set_block_state(5, 70, 2, lever);
        world.set_block_state(6, 70, 3, stone);
        world.set_block_state(6, 70, 4, planks);
        assert_eq!(redstone::click(&mut world, table, [5, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(5, 70, 2)]);
        assert_eq!(prop(&world, [6, 70, 2], "extended").as_deref(), Some("true"));
        assert_eq!(world.block_state(6, 70, 3), table.find_state("minecraft:piston_head", &[("facing", "south"), ("type", "sticky"), ("short", "false")]).unwrap());
        assert_eq!(world.block_state(6, 70, 4), stone);
        assert_eq!(world.block_state(6, 70, 5), planks);
        assert_eq!(redstone::click(&mut world, table, [5, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(5, 70, 2)]);
        assert_eq!(prop(&world, [6, 70, 2], "extended").as_deref(), Some("false"));
        assert_eq!(world.block_state(6, 70, 3), stone);
        assert_eq!(world.block_state(6, 70, 4), 0);
        assert_eq!(world.block_state(6, 70, 5), planks);
        // Twelve blocks can be pushed; thirteen cannot.
        world.set_block_state(2, 73, 2, piston_east);
        world.set_block_state(2, 73, 1, lever);
        for x in 3..=14 {
            world.set_block_state(x, 73, 2, stone);
        }
        assert_eq!(redstone::click(&mut world, table, [2, 73, 1]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 73, 1)]);
        assert_eq!(prop(&world, [2, 73, 2], "extended").as_deref(), Some("true"));
        assert_eq!(world.block_state(3, 73, 2), head_east);
        for x in 4..=15 {
            assert_eq!(world.block_state(x, 73, 2), stone);
        }
        world.set_block_state(2, 76, 2, piston_east);
        world.set_block_state(2, 76, 1, lever);
        for x in 3..=15 {
            world.set_block_state(x, 76, 2, stone);
        }
        assert_eq!(redstone::click(&mut world, table, [2, 76, 1]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 76, 1)]);
        assert_eq!(prop(&world, [2, 76, 2], "extended").as_deref(), Some("false"));
        assert_eq!(world.block_state(3, 76, 2), stone);
        // Obsidian blocks a push entirely.
        let obsidian = table.find_state("minecraft:obsidian", &[]).unwrap();
        world.set_block_state(2, 67, 8, piston_east);
        world.set_block_state(1, 67, 8, lever);
        world.set_block_state(3, 67, 8, obsidian);
        assert_eq!(redstone::click(&mut world, table, [1, 67, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(1, 67, 8)]);
        assert_eq!(prop(&world, [2, 67, 8], "extended").as_deref(), Some("false"));
        assert_eq!(world.block_state(3, 67, 8), obsidian);
        assert_eq!(world.block_state(2, 67, 9), 0);
        // Pushing a redstone block next to a lamp lights the lamp in the same update.
        let redstone_block = table.find_state("minecraft:redstone_block", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        world.set_block_state(6, 67, 11, piston);
        world.set_block_state(5, 67, 11, lever);
        world.set_block_state(6, 67, 12, redstone_block);
        world.set_block_state(6, 67, 14, lamp);
        assert_eq!(redstone::click(&mut world, table, [5, 67, 11]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(5, 67, 11)]);
        assert_eq!(prop(&world, [6, 67, 11], "extended").as_deref(), Some("true"));
        assert_eq!(world.block_state(6, 67, 12), head);
        assert_eq!(world.block_state(6, 67, 13), redstone_block);
        assert_eq!(prop(&world, [6, 67, 14], "lit").as_deref(), Some("true"));
        // A torch behind a pushed block is destroyed while the block moves into place.
        let torch = table.find_state("minecraft:torch", &[]).unwrap();
        world.set_block_state(2, 70, 7, piston_east);
        world.set_block_state(2, 70, 6, lever);
        world.set_block_state(3, 70, 7, stone);
        world.set_block_state(4, 70, 7, torch);
        assert_eq!(redstone::click(&mut world, table, [2, 70, 6]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 6)]);
        assert_eq!(prop(&world, [2, 70, 7], "extended").as_deref(), Some("true"));
        assert_eq!(world.block_state(3, 70, 7), head_east);
        assert_eq!(world.block_state(4, 70, 7), stone);
    }

    #[test]
    fn local_observers_pulse_for_two_ticks_on_front_changes_and_output_backwards() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        let observer = table.find_state("minecraft:observer", &[("facing", "east"), ("powered", "false")]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let planks = table.find_state("minecraft:oak_planks", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        // Placement facing follows the player's look direction (engine yaw 0 = south).
        let placed = redstone::orient_placement(&table, table.find_state("minecraft:observer", &[]).unwrap(), 0.0);
        assert_eq!(parse_props(table.variant_key(placed)).get("facing"), Some(&"south"));
        // The observer detects changes on its facing (east) side and emits west.
        world.set_block_state(4, 70, 4, observer);
        world.set_block_state(5, 70, 4, stone);
        world.set_block_state(3, 70, 4, lamp);
        world.set_block_state(6, 70, 4, lamp);
        let _ = redstone::update(&mut world, table, &[(4, 70, 4)]);
        assert_eq!(prop(&world, [4, 70, 4], "powered").as_deref(), Some("false"));
        assert!(world.set_block_state(5, 70, 4, planks));
        let _ = redstone::update(&mut world, table, &[(5, 70, 4)]);
        tick(&mut world, 1);
        assert_eq!(prop(&world, [4, 70, 4], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 70, 4], "lit").as_deref(), Some("false"));
        tick(&mut world, 1);
        assert_eq!(prop(&world, [4, 70, 4], "powered").as_deref(), Some("true"));
        assert_eq!(prop(&world, [3, 70, 4], "lit").as_deref(), Some("true"));
        assert_eq!(prop(&world, [6, 70, 4], "lit").as_deref(), Some("false"));
        // The pulse lasts two ticks, then the observer turns itself off.
        tick(&mut world, 2);
        assert_eq!(prop(&world, [4, 70, 4], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 70, 4], "lit").as_deref(), Some("false"));
        // A change on the output side does not trigger the observer.
        assert!(world.set_block_state(3, 70, 4, stone));
        let _ = redstone::update(&mut world, table, &[(3, 70, 4)]);
        tick(&mut world, 3);
        assert_eq!(prop(&world, [4, 70, 4], "powered").as_deref(), Some("false"));
        // Wires connect only on the output (west) side and carry the pulse to a lamp.
        world.set_block_state(4, 70, 6, observer);
        world.set_block_state(3, 70, 6, wire);
        world.set_block_state(5, 70, 6, wire);
        let _ = redstone::update(&mut world, table, &[(4, 70, 6)]);
        assert_eq!(prop(&world, [3, 70, 6], "east").as_deref(), Some("side"));
        assert_eq!(prop(&world, [5, 70, 6], "west").as_deref(), Some("none"));
        world.set_block_state(4, 70, 8, observer);
        world.set_block_state(5, 70, 8, stone);
        world.set_block_state(3, 70, 8, wire);
        world.set_block_state(2, 70, 8, lamp);
        let _ = redstone::update(&mut world, table, &[(4, 70, 8)]);
        assert!(world.set_block_state(5, 70, 8, planks));
        let _ = redstone::update(&mut world, table, &[(5, 70, 8)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [4, 70, 8], "powered").as_deref(), Some("true"));
        assert_eq!(prop(&world, [3, 70, 8], "power").as_deref(), Some("15"));
        assert_eq!(prop(&world, [2, 70, 8], "lit").as_deref(), Some("true"));
        tick(&mut world, 2);
        assert_eq!(prop(&world, [4, 70, 8], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 70, 8], "power").as_deref(), Some("0"));
        assert_eq!(prop(&world, [2, 70, 8], "lit").as_deref(), Some("false"));
    }

    #[test]
    fn local_gamerules_command_and_defaults_follow_26_4_names() {
        let defaults = LocalGamerules::default();
        for name in LOCAL_GAMERULES {
            assert!(defaults.get(name).is_some(), "{name}");
        }
        assert!(!defaults.keep_inventory);
        assert!(defaults.advance_time && defaults.advance_weather);
        assert!(defaults.spawn_mobs && defaults.spawn_monsters);
        assert!(defaults.natural_health_regeneration && defaults.block_drops && defaults.mob_drops);
        let legacy: LocalSave = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.gamerules, defaults);
        let partial: LocalSave = serde_json::from_str(r#"{"gamerules":{"keep_inventory":true,"advance_time":false}}"#).unwrap();
        assert!(partial.gamerules.keep_inventory && !partial.gamerules.advance_time);
        assert!(partial.gamerules.advance_weather && partial.gamerules.spawn_mobs);
        assert_eq!(LOCAL_GAMERULES.len(), 8);
        let mut rules = LocalGamerules::default();
        assert_eq!(local_gamerule_command("", &mut rules), "用法: /gamerule <规则> [值]");
        assert_eq!(local_gamerule_command("keep_inventory", &mut rules), "游戏规则 keep_inventory 当前为 false");
        assert_eq!(local_gamerule_command("minecraft:keep_inventory true", &mut rules), "游戏规则 keep_inventory 已设为 true");
        assert_eq!(local_gamerule_command("KEEP_INVENTORY TRUE", &mut rules), "游戏规则 keep_inventory 已经是 true");
        assert_eq!(local_gamerule_command("advance_time false", &mut rules), "游戏规则 advance_time 已设为 false");
        assert_eq!(local_gamerule_command("minecraft:advance_weather", &mut rules), "游戏规则 advance_weather 当前为 true");
        assert_eq!(local_gamerule_command("unknown_rule", &mut rules), "未知游戏规则: unknown_rule");
        assert_eq!(local_gamerule_command("spawn_mobs maybe", &mut rules), "值必须是 true 或 false");
        assert_eq!(local_gamerule_command("spawn_monsters true extra", &mut rules), "用法: /gamerule <规则> [值]");
        for name in LOCAL_GAMERULES {
            let reply = local_gamerule_command(&format!("{name} false"), &mut rules);
            assert!(reply.starts_with("游戏规则 ") && reply.contains("false"), "{reply}");
            assert_eq!(rules.get(name), Some(false), "{name}");
            let reply = local_gamerule_command(&format!("minecraft:{name} true"), &mut rules);
            assert!(reply.contains(name) && reply.contains("true"), "{reply}");
            assert_eq!(rules.get(name), Some(true), "{name}");
        }
        let mut custom = LocalGamerules::default();
        custom.keep_inventory = true;
        custom.advance_time = false;
        custom.advance_weather = false;
        custom.spawn_mobs = false;
        custom.spawn_monsters = false;
        custom.natural_health_regeneration = false;
        custom.block_drops = false;
        custom.mob_drops = false;
        let saved = LocalSave { gamerules: custom.clone(), ..Default::default() };
        let text = serde_json::to_string(&saved).unwrap();
        let parsed: LocalSave = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.gamerules, custom);
    }

    #[test]
    fn local_gamerule_hooks_cover_natural_regeneration_and_keep_inventory() {
        let mut food = 20;
        let mut health = 10.0f32;
        let mut food_ticks = 0.0;
        let mut regen_ticks = 0.0;
        let mut starve_ticks = 0.0;
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, false, 4.0);
        assert_eq!(health, 10.0);
        assert_eq!(regen_ticks, 0.0);
        local_food_tick(&mut food, &mut health, &mut food_ticks, &mut regen_ticks, &mut starve_ticks, None, true, 4.0);
        assert_eq!(health, 11.0);
        assert_eq!(regen_ticks, 0.0);

        let stack = |item: &str, count: i32| LocalStack { item: format!("minecraft:{item}"), state: 0, count, components: LocalComponents::default(), ..Default::default() };
        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(stack("diamond_pickaxe", 1));
        inv.anvil = Some(vec![Some(stack("diamond_sword", 1)), Some(stack("dirt", 7)), Some(stack("diamond_sword", 1))]);
        inv.anvil_renamed = true;
        inv.anvil_name = "Blade".to_string();
        inv.anvil_uses_right = 1;
        inv.chest = Some(vec![Some(stack("bread", 5)), None, Some(stack("dirt", 2))]);
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut chests = std::collections::HashMap::new();
        let mut open_chest_pos = Some([10, 64, 10]);
        let keep = LocalGamerules { keep_inventory: true, ..Default::default() };
        let mut ender_chest = vec![None; 27];
        local_apply_death_drops(&mut inv, &mut drops, [2.5, 64.0, 3.5], &keep, &mut open_chest_pos, &mut chests, &mut ender_chest);
        assert!(drops.entities.is_empty());
        assert!(inv.slots[36].is_some());
        assert!(inv.anvil.is_none() && !inv.anvil_renamed && inv.anvil_name.is_empty() && inv.anvil_uses_right == 0);
        assert_eq!(chests.get(&[10, 64, 10]).map(|c| c.iter().flatten().map(|s| s.count).sum::<i32>()), Some(7));
        assert!(inv.chest.is_none());
        let items: Vec<&str> = inv.slots.iter().flatten().map(|s| s.item.as_str()).collect();
        assert!(items.contains(&"minecraft:diamond_sword"));
        assert!(items.contains(&"minecraft:dirt"));

        let mut inv = LocalInventory::new(&[]);
        inv.slots[36] = Some(stack("diamond_pickaxe", 1));
        inv.anvil = Some(vec![Some(stack("diamond_sword", 1)), Some(stack("dirt", 7)), Some(stack("diamond_sword", 1))]);
        inv.chest = Some(vec![Some(stack("bread", 5))]);
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut chests = std::collections::HashMap::new();
        chests.insert([10, 64, 10], vec![None; 27]);
        let mut open_chest_pos = Some([10, 64, 10]);
        let drop_all = LocalGamerules::default();
        let mut ender_chest = vec![None; 27];
        local_apply_death_drops(&mut inv, &mut drops, [2.5, 64.0, 3.5], &drop_all, &mut open_chest_pos, &mut chests, &mut ender_chest);
        assert!(inv.slots.iter().all(|s| s.is_none()));
        assert!(inv.chest.is_none() && inv.anvil.is_none());
        assert_eq!(open_chest_pos, None);
        assert!(chests.is_empty());
        assert_eq!(drops.entities.len(), 4);
    }

    #[test]
    fn bucket_pickup_only_accepts_source_fluid_blocks() {
        let table = xycl_render::blockstate::BlockStateTable::load();
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        let flowing = table.find_state("minecraft:water", &[("level", "3")]).unwrap();
        let lava = table.find_state("minecraft:lava", &[("level", "0")]).unwrap();
        let flowing_lava = table.find_state("minecraft:lava", &[("level", "8")]).unwrap();
        assert_eq!(local_bucket_fill_item(&table, water), Some("minecraft:water_bucket"));
        assert_eq!(local_bucket_fill_item(&table, lava), Some("minecraft:lava_bucket"));
        assert_eq!(local_bucket_fill_item(&table, flowing), None);
        assert_eq!(local_bucket_fill_item(&table, flowing_lava), None);
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        assert_eq!(local_bucket_fill_item(&table, stone), None);
    }

    #[test]
    fn local_cartography_table_scales_locks_copies_maps_and_returns_inputs() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |item: &str| if item == "minecraft:filled_map" { 42u32 } else { 0u32 };
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        let mut inv = LocalInventory::new(&[]);
        let mut maps = vec![maps::LocalMap::fresh(0, 0, 0, 0)];
        inv.open_cartography(&recipes, &state_of);
        assert!(inv.cartography_open());
        assert_eq!(inv.cartography.as_ref().unwrap().len(), 3);
        // 槽 0 必须带 MAP_ID 的 filled_map；空地图不能直接放进去。
        inv.cursor = Some(stack("minecraft:filled_map", 1));
        inv.click_cartography(0, 0, &mut maps);
        assert!(inv.cartography.as_ref().unwrap()[0].is_none());
        assert!(inv.cursor.is_some());
        inv.cursor.as_mut().unwrap().components.map_id = Some(0);
        inv.click_cartography(0, 0, &mut maps);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.cartography.as_ref().unwrap()[0].as_ref().unwrap().components.map_id, Some(0));
        inv.cursor = Some(stack("minecraft:paper", 4));
        inv.click_cartography(1, 0, &mut maps);
        let result = inv.cartography.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.item, "minecraft:filled_map");
        assert_eq!(result.count, 1);
        assert_eq!(result.components.map_id, Some(0));
        assert_eq!(result.components.map_post_processing, Some(1));
        assert_eq!(maps.len(), 1);
        // 取走结果：消耗 1 张地图 + 1 张纸，新地图 id 放大一档且为空白。
        inv.click_cartography(2, 0, &mut maps);
        let taken = inv.cursor.clone().unwrap();
        assert_eq!(taken.components.map_post_processing, None);
        assert_eq!(taken.components.map_id, Some(1));
        assert_eq!(maps.len(), 2);
        assert_eq!(maps[1].id, 1);
        assert_eq!(maps[1].scale, 1);
        assert_eq!((maps[1].center_x, maps[1].center_z), (64, 64));
        assert!(maps[1].colors.iter().all(|&c| c == 0));
        assert_eq!(maps[0], maps::LocalMap::fresh(0, 0, 0, 0));
        assert!(inv.cartography.as_ref().unwrap()[0].is_none());
        assert_eq!(inv.cartography.as_ref().unwrap()[1].as_ref().unwrap().count, 3);
        assert!(inv.cartography.as_ref().unwrap()[2].is_none());
        // 把结果放回槽 0，玻璃板锁定：新地图保留颜色并 locked=true，输入各减 1。
        inv.click_cartography(0, 0, &mut maps);
        inv.cursor = Some(stack("minecraft:glass_pane", 1));
        inv.click_cartography(1, 0, &mut maps);
        // 槽 1 原有纸张被换到光标，先清空光标再取结果。
        inv.cursor = None;
        let result = inv.cartography.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.components.map_post_processing, Some(0));
        inv.click_cartography(2, 0, &mut maps);
        let locked = inv.cursor.clone().unwrap();
        assert_eq!(locked.components.map_post_processing, None);
        assert_eq!(locked.components.map_id, Some(2));
        assert_eq!(maps.len(), 3);
        assert!(maps[2].locked);
        assert_eq!(maps[2].id, 2);
        assert_eq!(maps[2].center_x, 64);
        assert!(inv.cartography.as_ref().unwrap()[0].is_none());
        assert!(inv.cartography.as_ref().unwrap()[1].is_none());
        // 已锁定地图放纸张不再产生结果。
        inv.click_cartography(0, 0, &mut maps);
        inv.cursor = Some(stack("minecraft:paper", 1));
        inv.click_cartography(1, 0, &mut maps);
        assert!(inv.cartography.as_ref().unwrap()[2].is_none());
        // 取出纸张，换成空地图：复制结果 2 份，同一 map id、无后处理。
        inv.click_cartography(1, 0, &mut maps);
        inv.cursor = Some(stack("minecraft:map", 1));
        inv.click_cartography(1, 0, &mut maps);
        inv.cursor = None;
        let result = inv.cartography.as_ref().unwrap()[2].clone().unwrap();
        assert_eq!(result.count, 2);
        assert_eq!(result.components.map_id, Some(2));
        assert_eq!(result.components.map_post_processing, None);
        let before_maps = maps.len();
        inv.click_cartography(2, 0, &mut maps);
        assert_eq!(maps.len(), before_maps);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 2);
        assert_eq!(inv.cursor.as_ref().unwrap().components.map_id, Some(2));
        assert!(inv.cartography.as_ref().unwrap()[0].is_none());
        assert!(inv.cartography.as_ref().unwrap()[1].is_none());
        // 关闭制图台：输入退回背包（光标里复制的地图放回槽 0 后关闭）。
        inv.click_cartography(0, 0, &mut maps);
        inv.cursor = None;
        inv.return_cartography(&recipes, &state_of);
        assert!(!inv.cartography_open());
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:filled_map" && s.components.map_id == Some(2)));
    }

    #[test]
    fn local_empty_map_becomes_filled_map_with_a_fresh_map_id() {
        let mut inv = LocalInventory::new(&[("minecraft:map".to_string(), 0), ("minecraft:stone".to_string(), 0)]);
        let mut maps = vec![maps::LocalMap::fresh(4, 0, 0, 0)];
        let state_of = |item: &str| if item == "minecraft:filled_map" { 42u32 } else { 0u32 };
        assert!(local_use_empty_map(&mut inv, 0, &mut maps, &state_of, 0.5, 0.5));
        assert_eq!(maps.len(), 2);
        assert_eq!(maps[1].id, 5);
        assert_eq!((maps[1].center_x, maps[1].center_z), (0, 0));
        let slot = inv.slots[36].as_ref().unwrap();
        assert_eq!(slot.item, "minecraft:map");
        assert_eq!(slot.count, 63);
        assert!(inv.slots.iter().flatten().any(|s| s.item == "minecraft:filled_map" && s.state == 42 && s.components.map_id == Some(5)));
        // 最后一张空地图用掉后槽位为空，且不可再被使用。
        inv.slots[36].as_mut().unwrap().count = 1;
        assert!(local_use_empty_map(&mut inv, 0, &mut maps, &state_of, 0.5, 0.5));
        // 用掉最后一张空地图后，新的 filled_map 被放进同一快捷栏槽位。
        assert_eq!(inv.slots[36].as_ref().unwrap().item, "minecraft:filled_map");
        assert_eq!(inv.slots[36].as_ref().unwrap().components.map_id, Some(6));
        assert!(inv.slots.iter().flatten().all(|s| s.item != "minecraft:map"));
        assert!(!local_use_empty_map(&mut inv, 0, &mut maps, &state_of, 0.5, 0.5));
        // 非空地图物品不触发。
        assert!(!local_use_empty_map(&mut inv, 1, &mut maps, &state_of, 0.5, 0.5));
    }

    #[test]
    fn local_dispensers_fire_four_ticks_after_power_and_reset_on_unpower() {
        let (table, mut world, _solids) = beacon_test_world();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let dispenser = table.find_state("minecraft:dispenser", &[("facing", "east")]).unwrap();
        let dropper = table.find_state("minecraft:dropper", &[("facing", "east")]).unwrap();
        world.set_block_state(2, 70, 2, lever);
        world.set_block_state(3, 70, 2, dispenser);
        world.set_block_state(2, 70, 8, lever);
        world.set_block_state(3, 70, 8, dropper);
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 8]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2), (2, 70, 8)]);
        assert!(world.dispenser_fired.is_empty());
        for _ in 0..3 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
            assert!(world.dispenser_fired.is_empty());
        }
        world.game_time += 1;
        let _ = redstone::update(&mut world, table, &[]);
        let mut fired = std::mem::take(&mut world.dispenser_fired);
        fired.sort();
        assert_eq!(fired, vec![[3, 70, 2], [3, 70, 8]]);
        for _ in 0..8 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
            assert!(world.dispenser_fired.is_empty());
        }
        assert!(world.dispenser_powered.contains(&[3, 70, 2]));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert!(!world.dispenser_powered.contains(&[3, 70, 2]));
        assert!(world.dispenser_powered.contains(&[3, 70, 8]));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        for _ in 0..4 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert_eq!(std::mem::take(&mut world.dispenser_fired), vec![[3, 70, 2]]);
        for _ in 0..4 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert!(world.dispenser_fired.is_empty());
    }

    #[test]
    fn local_dispense_handles_projectiles_items_buckets_flint_and_tnt() {
        let (table, mut world, solids) = beacon_test_world();
        let dispenser = table.find_state("minecraft:dispenser", &[("facing", "east")]).unwrap();
        let dropper = table.find_state("minecraft:dropper", &[("facing", "east")]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let tnt_block = table.find_state("minecraft:tnt", &[]).unwrap();
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        let fire = table.find_state("minecraft:fire", &[
            ("age", "0"), ("north", "false"), ("east", "false"),
            ("south", "false"), ("west", "false"), ("up", "false"),
        ]).unwrap();
        for x in 0..16 {
            for z in 0..16 {
                world.set_block_state(x, 69, z, stone);
            }
        }
        world.set_block_state(2, 70, 2, dispenser);
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, ..Default::default() };
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut projectiles: Vec<LocalProjectile> = Vec::new();
        let mut tnts: Vec<LocalTntSave> = Vec::new();
        let mut edits: Vec<[i64; 4]> = Vec::new();
        let mut rng = LocalDispenseRng { state: 1 };
        let mut contents: Vec<Option<LocalStack>> = vec![None; 9];
        assert!(!local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        // 雪球按 26.4 速度 1.1 与散布从发射口射出，并消耗 1 个。
        contents[0] = Some(stack("minecraft:snowball", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert!(contents[0].is_none());
        assert_eq!(projectiles.len(), 1);
        assert_eq!(projectiles[0].kind, 0);
        assert_eq!(projectiles[0].gravity, 0.03);
        assert!((projectiles[0].pos[0] - 3.2).abs() < 1e-9);
        assert!((projectiles[0].pos[1] - 70.6).abs() < 1e-9);
        assert!(projectiles[0].velocity[0] > 0.5);
        // 喷溅药水携带栈上的药水 id，速度 1.375。
        let mut potion = stack("minecraft:splash_potion", 1);
        potion.components.potion = Some("minecraft:strength".into());
        contents[0] = Some(potion);
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(projectiles.len(), 2);
        assert_eq!(projectiles[1].kind, 3);
        assert_eq!(projectiles[1].potion, "minecraft:strength");
        assert_eq!(projectiles[1].gravity, 0.05);
        assert!(projectiles[1].velocity[0] > 1.0);
        // 普通物品向前掉落 1 个。
        contents[0] = Some(stack("minecraft:stone", 3));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(contents[0].as_ref().unwrap().count, 2);
        assert_eq!(drops.entities.len(), 1);
        let only = drops.entities.values().next().unwrap();
        assert_eq!(only.item, Some((xycl_game::builtin::item_id("minecraft:stone").unwrap(), 1)));
        // 水桶放下水源并掉落空桶。
        contents[0] = Some(stack("minecraft:water_bucket", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(world.block_state(3, 70, 2), water);
        assert!(contents[0].is_none());
        assert!(edits.contains(&[3, 70, 2, water as i64]));
        let bucket_id = xycl_game::builtin::item_id("minecraft:bucket").unwrap();
        let newest = |drops: &xycl_game::drops::LocalDrops| -> Option<(u32, i32)> {
            drops.entities.values().max_by_key(|e| e.id).and_then(|e| e.item)
        };
        assert_eq!(newest(&drops), Some((bucket_id, 1)));
        // 空桶舀起前方水源并掉落水桶。
        contents[0] = Some(stack("minecraft:bucket", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(world.block_state(3, 70, 2), 0);
        assert_eq!(newest(&drops), Some((xycl_game::builtin::item_id("minecraft:water_bucket").unwrap(), 1)));
        // 打火石点燃空气并消耗 1 点耐久，不在有效目标上失败且不消耗。
        contents[0] = Some(stack("minecraft:flint_and_steel", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(world.block_state(3, 70, 2), fire);
        assert_eq!(contents[0].as_ref().unwrap().damage, 1);
        assert_eq!(contents[0].as_ref().unwrap().count, 1);
        assert!(!local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(contents[0].as_ref().unwrap().damage, 1);
        // TNT 物品在发射口生成点燃的引信实体。
        contents[0] = Some(stack("minecraft:tnt", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(tnts.len(), 1);
        assert_eq!(tnts[0].pos, [3.5, 70.0, 2.5]);
        assert_eq!(tnts[0].velocity, [0.0, 0.0, 0.0]);
        assert!(contents[0].is_none());
        // 前方是 TNT 方块时点燃该方块（移除方块并在方块处生成实体）。
        world.set_block_state(3, 70, 2, tnt_block);
        contents[0] = Some(stack("minecraft:tnt", 1));
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(world.block_state(3, 70, 2), 0);
        assert_eq!(tnts.len(), 2);
        assert_eq!(tnts[1].pos, [3.5, 70.0, 2.5]);
        assert!(edits.contains(&[3, 70, 2, 0]));
        // 投掷器只向前掉落，不做容器插入，并保留物品耐久。
        world.set_block_state(2, 70, 2, dropper);
        let mut shears = stack("minecraft:shears", 1);
        shears.damage = 50;
        contents[0] = Some(shears);
        assert!(local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
        assert_eq!(world.block_state(3, 70, 2), 0);
        let newest_id = drops.entities.values().max_by_key(|e| e.id).unwrap().id;
        assert_eq!(drops.meta.get(&newest_id).unwrap().damage, 50);
        assert_eq!(drops.entities.get(&newest_id).unwrap().item, Some((xycl_game::builtin::item_id("minecraft:shears").unwrap(), 1)));
        assert!(contents[0].is_none());
        // 空发射器失败。
        assert!(!local_dispense(&mut world, table, &solids, [2, 70, 2], &mut contents, &mut drops, &mut projectiles, &mut tnts, &mut edits, &mut rng));
    }

    #[test]
    fn local_dispenser_menu_uses_nine_slots_and_rejects_when_busy() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |_: &str| 0u32;
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        let mut inv = LocalInventory::new(&[]);
        let mut contents = vec![None; 9];
        contents[0] = Some(stack("minecraft:stone", 5));
        inv.open_dispenser(contents, &recipes, &state_of, "container.dispenser");
        assert!(inv.chest_open());
        assert_eq!(inv.chest_menu, 6);
        assert_eq!(inv.chest_title, "container.dispenser");
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 6);
        assert_eq!(screen.title, "container.dispenser");
        assert_eq!(screen.count, 45);
        assert_eq!(screen.craft_width, 0);
        assert_eq!(screen.slots.iter().find(|s| s.0 == 0).map(|s| (s.2.as_str(), s.3)), Some(("minecraft:stone", 5)));
        // 屏幕槽 0..=8 是容器，9..=44 是玩家背包。
        inv.click_chest(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().item, "minecraft:stone");
        assert_eq!(inv.cursor.as_ref().unwrap().count, 5);
        inv.click_chest(9, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[9].as_ref().unwrap().item, "minecraft:stone");
        assert_eq!(inv.slots[9].as_ref().unwrap().count, 5);
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.slots.iter().find(|s| s.0 == 9).map(|s| (s.2.as_str(), s.3)), Some(("minecraft:stone", 5)));
        // 快速移动：容器槽 mode 1 送入背包（快捷栏）。
        inv.chest.as_mut().unwrap()[0] = Some(stack("minecraft:dirt", 3));
        inv.click_chest(0, 1);
        assert!(inv.chest.as_ref().unwrap()[0].is_none());
        assert!(inv.slots[36].as_ref().map_or(false, |s| s.item == "minecraft:dirt"));
        // 关闭后把 9 格内容交还调用方。
        let taken = inv.take_chest().unwrap();
        assert_eq!(taken.len(), 9);
        assert!(!inv.chest_open());
        assert!(taken.iter().all(|s| s.is_none()));
        // 其他界面打开时拒绝再打开发射器。
        let mut inv = LocalInventory::new(&[]);
        inv.chest = Some(vec![Some(stack("minecraft:bread", 2)); 27]);
        inv.chest_menu = 2;
        inv.chest_title = "container.chest".into();
        inv.open_dispenser(vec![None; 9], &recipes, &state_of, "container.dropper");
        assert_eq!(inv.chest_menu, 2);
        assert_eq!(inv.chest_title, "container.chest");
        assert_eq!(inv.chest.as_ref().unwrap().len(), 27);
        // 箱子仍按 menu 2 与 27 格布局。
        inv.chest = Some(vec![None; 27]);
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 2);
        assert_eq!(screen.title, "container.chest");
        assert_eq!(screen.count, 63);
        let mut inv = LocalInventory::new(&[]);
        inv.open_dispenser(vec![None; 9], &recipes, &state_of, "container.dropper");
        assert_eq!(inv.chest_menu, 6);
        assert_eq!(inv.chest_title, "container.dropper");
        assert_eq!(inv.chest.as_ref().unwrap().len(), 9);
    }

    #[test]
    fn local_hoppers_disable_when_powered_and_re_enable_when_not() {
        let (table, mut world, _solids) = beacon_test_world();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let hopper = table.find_state("minecraft:hopper", &[("facing", "down"), ("enabled", "true")]).unwrap();
        world.set_block_state(2, 70, 2, lever);
        world.set_block_state(3, 70, 2, hopper);
        let enabled = |world: &xycl_game::world::World| {
            let state = world.block_state(3, 70, 2);
            xycl_render::blockstate::parse_props(table.variant_key(state)).get("enabled").copied() == Some("true")
        };
        assert!(enabled(&world));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert!(!enabled(&world));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 2]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert!(enabled(&world));
    }

    #[test]
    fn local_hopper_pushes_pulls_and_absorbs_dropped_items() {
        let (table, mut world, solids) = beacon_test_world();
        let hopper = table.find_state("minecraft:hopper", &[("facing", "east"), ("enabled", "true")]).unwrap();
        let hopper_off = table.find_state("minecraft:hopper", &[("facing", "east"), ("enabled", "false")]).unwrap();
        let chest = table.find_state("minecraft:chest", &[("facing", "north")]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, ..Default::default() };
        // 5,70,5 漏斗朝东，目标 6,70,5 箱子；上方 5,71,5 箱子。
        world.set_block_state(5, 70, 5, hopper);
        world.set_block_state(6, 70, 5, chest);
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut hopper_slots = vec![None; 5];
        hopper_slots[0] = Some(stack("minecraft:stone", 10));
        chests.insert([5, 70, 5], hopper_slots);
        // 打开中的容器不参与移动。
        assert!(!local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, Some([5, 70, 5]), &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert_eq!(chests.get(&[5, 70, 5]).unwrap()[0].as_ref().unwrap().count, 10);
        // 推入：一次移动 1 个。
        assert!(local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert_eq!(chests.get(&[5, 70, 5]).unwrap()[0].as_ref().unwrap().count, 9);
        assert_eq!(chests.get(&[6, 70, 5]).unwrap()[0].as_ref().unwrap().count, 1);
        // 上方箱子：同刻推入 1 个并吸入 1 个。
        world.set_block_state(5, 71, 5, chest);
        let mut top = vec![None; 27];
        top[3] = Some(stack("minecraft:dirt", 4));
        chests.insert([5, 71, 5], top);
        assert!(local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        let h = chests.get(&[5, 70, 5]).unwrap();
        assert_eq!(h[0].as_ref().unwrap().count, 8);
        assert!(h.iter().flatten().any(|s| s.item == "minecraft:dirt" && s.count == 1));
        assert_eq!(chests.get(&[6, 70, 5]).unwrap()[0].as_ref().unwrap().count, 2);
        assert_eq!(chests.get(&[5, 71, 5]).unwrap()[3].as_ref().unwrap().count, 3);
        // 关闭的漏斗（enabled=false）不推不吸。
        world.set_block_state(5, 70, 5, hopper_off);
        world.set_block_state(5, 71, 5, 0);
        assert!(!local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        world.set_block_state(5, 70, 5, hopper);
        // 上方无容器时吸取吸入口内的掉落物整堆（x∈[2,3], y∈[70.6875,72], z∈[10,11]）。
        world.set_block_state(2, 70, 10, hopper);
        let id = drops.spawn("minecraft:emerald", 0, 3, [2.5, 71.0, 10.5], [0.0, 0.0, 0.0]);
        assert!(id > 0);
        assert!(local_hopper_tick(&mut world, table, &solids, [2, 70, 10], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert!(drops.entities.is_empty());
        let h = chests.get(&[2, 70, 10]).unwrap();
        assert!(h.iter().flatten().any(|s| s.item == "minecraft:emerald" && s.count == 3));
        // 上方是实心方块时无法吸取掉落物；漏斗自身无物品可推，返回 false。
        world.set_block_state(2, 71, 10, stone);
        let _ = drops.spawn("minecraft:emerald", 0, 2, [2.5, 71.0, 10.5], [0.0, 0.0, 0.0]);
        assert!(!local_hopper_tick(&mut world, table, &solids, [2, 70, 10], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert_eq!(drops.entities.len(), 1);
        assert_eq!(chests.get(&[2, 70, 10]).unwrap().iter().flatten().map(|s| s.count).sum::<i32>(), 3);
        // 目标容器正被玩家打开时不推出（物品留在漏斗中）。
        assert!(!local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, Some([6, 70, 5]), &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert_eq!(chests.get(&[6, 70, 5]).unwrap()[0].as_ref().unwrap().count, 2);
    }

    #[test]
    fn local_hopper_menu_uses_five_slots_and_rejects_when_busy() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |_: &str| 0u32;
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        let mut inv = LocalInventory::new(&[]);
        let mut contents = vec![None; 5];
        contents[0] = Some(stack("minecraft:stone", 7));
        inv.open_hopper(contents, &recipes, &state_of);
        assert!(inv.chest_open());
        assert_eq!(inv.chest_menu, 17);
        assert_eq!(inv.chest_title, "container.hopper");
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 17);
        assert_eq!(screen.title, "container.hopper");
        assert_eq!(screen.count, 41);
        assert_eq!(screen.craft_width, 0);
        assert_eq!(screen.slots.iter().find(|s| s.0 == 0).map(|s| (s.2.as_str(), s.3)), Some(("minecraft:stone", 7)));
        // 屏幕槽 0..=4 是漏斗，5..=40 是玩家背包（映射到背包 9..=44）。
        inv.click_chest(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 7);
        inv.click_chest(5, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[9].as_ref().unwrap().item, "minecraft:stone");
        assert_eq!(inv.slots[9].as_ref().unwrap().count, 7);
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.slots.iter().find(|s| s.0 == 5).map(|s| (s.2.as_str(), s.3)), Some(("minecraft:stone", 7)));
        // 快速移动：漏斗槽 mode 1 送入快捷栏。
        inv.chest.as_mut().unwrap()[1] = Some(stack("minecraft:dirt", 2));
        inv.click_chest(1, 1);
        assert!(inv.chest.as_ref().unwrap()[1].is_none());
        assert!(inv.slots[36].as_ref().map_or(false, |s| s.item == "minecraft:dirt"));
        let taken = inv.take_chest().unwrap();
        assert_eq!(taken.len(), 5);
        assert!(!inv.chest_open());
        // 其他界面打开时拒绝打开漏斗。
        let mut inv = LocalInventory::new(&[]);
        inv.chest = Some(vec![Some(stack("minecraft:bread", 2)); 27]);
        inv.chest_menu = 2;
        inv.chest_title = "container.chest".into();
        inv.open_hopper(vec![None; 5], &recipes, &state_of);
        assert_eq!(inv.chest_menu, 2);
        assert_eq!(inv.chest.as_ref().unwrap().len(), 27);
    }

    #[test]
    fn local_fire_schedules_spreads_ages_and_primes_tnt() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, solids) = beacon_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for x in 0..16 {
            for z in 0..16 {
                world.set_block_state(x, 69, z, stone);
            }
        }
        let tnt = table.find_state("minecraft:tnt", &[]).unwrap();
        let planks = table.find_state("minecraft:oak_planks", &[]).unwrap();
        let fire_base = table.find_state("minecraft:fire", &[
            ("age", "0"), ("north", "false"), ("east", "false"),
            ("south", "false"), ("west", "false"), ("up", "false"),
        ]).unwrap();
        let pos = [4, 70, 5];
        world.set_block_state(pos[0], pos[1], pos[2], fire_base);
        fire::schedule(&mut world, pos, 5);
        fire::schedule(&mut world, pos, 5);
        assert_eq!(world.scheduled_ticks.len(), 1);
        for _ in 0..4 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
            assert!(world.fire_fired.is_empty());
        }
        world.game_time += 1;
        let _ = redstone::update(&mut world, table, &[]);
        assert_eq!(world.fire_fired, vec![pos]);
        assert!(world.scheduled_ticks.is_empty());
        let tnt_positions = [[3, 70, 5], [5, 70, 5], [4, 70, 4], [4, 70, 6]];
        for p in tnt_positions {
            world.set_block_state(p[0], p[1], p[2], tnt);
        }
        world.set_block_state(4, 71, 5, planks);
        let mut rng = crate::nature::NatureRng::new(7);
        let mut primed = Vec::new();
        let mut max_age = 0u8;
        for _ in 0..4000 {
            let mut fires = Vec::new();
            for x in 2..=7 {
                for z in 3..=7 {
                    for y in 70..=74 {
                        let s = world.block_state(x, y, z);
                        if table.block_name(s) == Some("minecraft:fire") {
                            fires.push([x, y, z]);
                            if let Some(a) = parse_props(table.variant_key(s)).get("age").and_then(|v| v.parse::<u8>().ok()) {
                                max_age = max_age.max(a);
                            }
                        }
                    }
                }
            }
            if fires.is_empty() { break; }
            let out = fire::tick_fired(&mut world, table, &solids, &fires, &mut rng, false, 2);
            primed.extend(out.tnt.iter().copied());
        }
        assert!(max_age > 0, "fire should age over time");
        assert!(primed.iter().any(|p| tnt_positions.contains(p)), "a burning TNT neighbour should be primed");
        assert!(primed.iter().all(|p| world.block_state(p[0], p[1], p[2]) != tnt));
        assert_ne!(world.block_state(4, 71, 5), planks);
    }

    #[test]
    fn local_fire_rain_extinguishes_and_netherrack_fire_stays_dry() {
        let (table, mut world, mut solids) = beacon_test_world();
        let netherrack = table.find_state("minecraft:netherrack", &[]).unwrap();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let planks = table.find_state("minecraft:oak_planks", &[]).unwrap();
        solids[netherrack as usize] = true;
        let setup = |world: &mut xycl_game::world::World, x: i32, floor: u32| {
            world.set_block_state(x, 69, 5, floor);
            world.set_block_state(x + 1, 70, 5, planks);
            let state = fire::placement_state(world, table, &solids, [x, 70, 5]).unwrap();
            world.set_block_state(x, 70, 5, state);
        };
        setup(&mut world, 4, stone);
        setup(&mut world, 9, netherrack);
        let mut rng = crate::nature::NatureRng::new(11);
        for _ in 0..2000 {
            if table.block_name(world.block_state(4, 70, 5)) != Some("minecraft:fire") { break; }
            fire::tick_fired(&mut world, table, &solids, &[[4, 70, 5]], &mut rng, true, 2);
        }
        assert_ne!(table.block_name(world.block_state(4, 70, 5)), Some("minecraft:fire"));
        for _ in 0..500 {
            fire::tick_fired(&mut world, table, &solids, &[[9, 70, 5]], &mut rng, false, 2);
        }
        assert_eq!(table.block_name(world.block_state(9, 70, 5)), Some("minecraft:fire"));
    }

    #[test]
    fn local_fire_placement_uses_26_4_neighbours_and_flammable_table() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, solids) = beacon_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for x in 0..16 {
            for z in 0..16 {
                world.set_block_state(x, 69, z, stone);
            }
        }
        let prop = |state: u32, key: &str| parse_props(table.variant_key(state)).get(key).map(|v| v.to_string());
        let base = fire::placement_state(&world, table, &solids, [5, 70, 5]).unwrap();
        assert_eq!(table.block_name(base), Some("minecraft:fire"));
        for key in ["north", "east", "south", "west", "up"] {
            assert_eq!(prop(base, key).as_deref(), Some("false"));
        }
        // Without a solid floor, fire uses the neighbours it can spread into.
        world.set_block_state(6, 71, 5, table.find_state("minecraft:oak_planks", &[]).unwrap());
        let beside = fire::placement_state(&world, table, &solids, [5, 71, 5]).unwrap();
        assert_eq!(prop(beside, "east").as_deref(), Some("true"));
        assert_eq!(prop(beside, "west").as_deref(), Some("false"));
        world.set_block_state(2, 69, 5, table.find_state("minecraft:soul_sand", &[]).unwrap());
        let soul = fire::placement_state(&world, table, &solids, [2, 70, 5]).unwrap();
        assert_eq!(table.block_name(soul), Some("minecraft:soul_fire"));
        assert_eq!(fire::placement_state(&world, table, &solids, [12, 72, 12]), None);
        for (name, ignite, burn) in [
            ("minecraft:oak_planks", 5, 20), ("minecraft:oak_log", 5, 5),
            ("minecraft:oak_leaves", 30, 60), ("minecraft:tnt", 15, 100),
            ("minecraft:white_wool", 30, 60), ("minecraft:stripped_pale_oak_wood", 5, 5),
            ("minecraft:red_carpet", 60, 20),
        ] {
            assert_eq!(fire::flammable(name), Some((ignite, burn)), "{name}");
        }
        assert_eq!(fire::flammable("minecraft:stone"), None);
    }

    #[test]
    fn local_campfires_use_campfire_cooking_recipes_and_store_food_and_progress() {
        let path = std::path::Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let recipes = craft::load_from_jar(path).expect("load jar");
        let potato = recipes.smelt_at("minecraft:potato", craft::CookingStation::Campfire).expect("potato campfire recipe");
        assert_eq!(potato.result, "minecraft:baked_potato");
        assert_eq!(potato.cooking_time, 600);
        assert_eq!(recipes.smelt_at("minecraft:beef", craft::CookingStation::Campfire).unwrap().result, "minecraft:cooked_beef");
        assert!(recipes.smelt_at("minecraft:oak_planks", craft::CookingStation::Campfire).is_none());
        assert!(recipes.smelt_at("minecraft:potato", craft::CookingStation::Furnace).is_some());

        let (table, mut world, _solids) = beacon_test_world();
        let placed = campfire::placement_state(&table, "minecraft:campfire", 0.0).unwrap();
        assert!(world.set_block_state(4, 70, 4, placed));
        assert!(campfire::is_lit(&table, placed));

        let mut fire_place = LocalCampfire::new();
        fire_place.slots[2] = Some(LocalStack { item: "minecraft:potato".into(), state: 0, count: 1, damage: 0, components: Default::default() });
        fire_place.total[2] = potato.cooking_time;
        let mut finished = Vec::new();
        for _ in 0..600 {
            let done = campfire::tick(&mut fire_place.progress, &fire_place.total, [false, false, true, false], true);
            if !done.is_empty() {
                finished = done;
                break;
            }
        }
        assert_eq!(finished, vec![2]);
        assert_eq!(fire_place.progress[2], 600);
        let stack = fire_place.slots[2].take().unwrap();
        let cooked = recipes.smelt_at(&stack.item, craft::CookingStation::Campfire).unwrap();
        assert_eq!(cooked.result, "minecraft:baked_potato");

        // 铲子熄灭 / 打火石点燃对应 lit 属性切换（26.4 blockstate 只有 facing/lit）。
        assert!(campfire::set_lit(&mut world, &table, [4, 70, 4], false));
        assert!(!campfire::is_lit(&table, world.block_state(4, 70, 4)));
        assert!(campfire::set_lit(&mut world, &table, [4, 70, 4], true));
        assert!(campfire::is_lit(&table, world.block_state(4, 70, 4)));

        // 食物、进度与总时长随 LocalSave 持久化。
        fire_place.slots[0] = Some(LocalStack { item: "minecraft:beef".into(), state: 0, count: 1, damage: 0, components: Default::default() });
        fire_place.progress[0] = 42;
        fire_place.total[0] = 600;
        let saved = fire_place.to_save([4, 70, 4]).unwrap();
        let restored = LocalCampfire::from_save(&saved);
        assert_eq!(restored.progress[0], 42);
        assert_eq!(restored.total[0], 600);
        assert_eq!(restored.slots[0].as_ref().map(|s| s.item.as_str()), Some("minecraft:beef"));
        assert!(restored.slots[2].is_none());
    }

    #[test]
    fn local_shulker_boxes_use_twenty_seven_slots_menu_twenty_one_and_accept_hoppers() {
        let (table, mut world, solids) = beacon_test_world();
        let shulker = table.find_state("minecraft:white_shulker_box", &[]).unwrap();
        let plain = table.find_state("minecraft:shulker_box", &[]).unwrap();
        let stone_state = table.find_state("minecraft:stone", &[]).unwrap();
        let hopper = table.find_state("minecraft:hopper", &[("facing", "east"), ("enabled", "true")]).unwrap();
        let hopper_down = table.find_state("minecraft:hopper", &[("facing", "down"), ("enabled", "true")]).unwrap();
        // 26.4：潜影盒可被漏斗存取（27 格）；上方是潜影盒时无法打开（简化版只检查方块名）。
        assert_eq!(local_container_size(table, shulker), Some(27));
        assert_eq!(local_container_size(table, plain), Some(27));
        assert_eq!(local_container_size(table, hopper), Some(5));
        assert!(local_shulker_blocked(table, shulker));
        assert!(local_shulker_blocked(table, plain));
        assert!(!local_shulker_blocked(table, stone_state));
        assert!(!local_shulker_blocked(table, 0));

        let recipes = crate::craft::Recipes::default();
        let state_of = |_: &str| 0u32;
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        let mut inv = LocalInventory::new(&[]);
        let mut contents = vec![None; 27];
        contents[0] = Some(stack("minecraft:stone", 7));
        contents[1] = Some(stack("minecraft:dirt", 2));
        inv.open_shulker(contents, &recipes, &state_of);
        assert!(inv.chest_open());
        assert_eq!(inv.chest_menu, 21);
        assert_eq!(inv.chest_title, "container.shulkerBox");
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!(screen.menu, 21);
        assert_eq!(screen.title, "container.shulkerBox");
        assert_eq!(screen.count, 63);
        assert_eq!(screen.craft_width, 0);
        assert_eq!(screen.slots.iter().find(|s| s.0 == 0).map(|s| (s.2.as_str(), s.3)), Some(("minecraft:stone", 7)));
        // 屏幕槽 0..=26 是潜影盒，27..=62 是玩家背包（映射到背包 9..=44）。
        inv.click_chest(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 7);
        inv.click_chest(27, 0);
        assert!(inv.cursor.is_none());
        assert_eq!(inv.slots[9].as_ref().unwrap().item, "minecraft:stone");
        assert_eq!(inv.slots[9].as_ref().unwrap().count, 7);
        inv.click_chest(1, 1);
        assert!(inv.chest.as_ref().unwrap()[1].is_none());
        assert!(inv.slots[36].as_ref().map_or(false, |s| s.item == "minecraft:dirt"));
        let taken = inv.take_chest().unwrap();
        assert_eq!(taken.len(), 27);
        assert!(!inv.chest_open());
        // 其他界面打开时拒绝打开潜影盒。
        let mut inv = LocalInventory::new(&[]);
        inv.chest = Some(vec![None; 27]);
        inv.chest_menu = 2;
        inv.chest_title = "container.chest".into();
        inv.open_shulker(vec![None; 27], &recipes, &state_of);
        assert_eq!(inv.chest_menu, 2);
        assert_eq!(inv.chest_title, "container.chest");
        assert_eq!(inv.chest.as_ref().unwrap().len(), 27);

        // 漏斗（5,70,5 朝东）向（6,70,5）潜影盒推出 1 个；（6,69,5）漏斗从上方潜影盒吸入 1 个。
        world.set_block_state(5, 70, 5, hopper);
        world.set_block_state(6, 70, 5, shulker);
        world.set_block_state(6, 69, 5, hopper_down);
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut hopper_slots = vec![None; 5];
        hopper_slots[0] = Some(stack("minecraft:stone", 10));
        chests.insert([5, 70, 5], hopper_slots);
        assert!(local_hopper_tick(&mut world, table, &solids, [5, 70, 5], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        assert_eq!(chests.get(&[5, 70, 5]).unwrap()[0].as_ref().unwrap().count, 9);
        let box_slots = chests.get(&[6, 70, 5]).unwrap();
        assert!(box_slots.iter().flatten().any(|s| s.item == "minecraft:stone" && s.count == 1));
        assert!(local_hopper_tick(&mut world, table, &solids, [6, 69, 5], &mut chests, &mut drops, None, &mut nature::NatureRng::new(1), &mut Vec::new()));
        let pulled = chests.get(&[6, 69, 5]).unwrap();
        assert!(pulled.iter().flatten().any(|s| s.item == "minecraft:stone" && s.count == 1));
        assert!(chests.get(&[6, 70, 5]).is_none());
    }

    #[test]
    fn local_ender_chest_uses_menu_two_and_keeps_contents_across_close_death_and_saves() {
        let recipes = crate::craft::Recipes::default();
        let state_of = |_: &str| 0u32;
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, damage: 0, components: Default::default() };
        let mut inv = LocalInventory::new(&[]);
        let mut contents = vec![None; 27];
        contents[0] = Some(stack("minecraft:diamond", 5));
        contents[26] = Some(stack("minecraft:bread", 3));
        inv.open_ender_chest(contents.clone(), &recipes, &state_of);
        assert!(inv.chest_open());
        assert_eq!(inv.chest_menu, 2);
        assert_eq!(inv.chest_title, "container.enderchest");
        let screen = local_screen_snapshot(&inv).0.unwrap();
        assert_eq!((screen.menu, screen.title.as_str(), screen.count, screen.craft_width), (2, "container.enderchest", 63, 0));
        // 槽位映射与箱子一致：屏幕槽 0..=26 是末影箱，27..=62 是玩家背包（映射到背包 9..=44）。
        inv.click_chest(0, 0);
        assert_eq!(inv.cursor.as_ref().unwrap().count, 5);
        inv.click_chest(27, 0);
        assert_eq!(inv.slots[9].as_ref().unwrap().item, "minecraft:diamond");
        let taken = inv.take_chest().unwrap();
        assert_eq!(taken[0], None);
        assert_eq!(taken[26].as_ref().unwrap().item, "minecraft:bread");

        // 其他界面打开时拒绝打开末影箱。
        inv.chest = Some(vec![None; 27]);
        inv.chest_menu = 2;
        inv.chest_title = "container.chest".into();
        inv.open_ender_chest(contents.clone(), &recipes, &state_of);
        assert_eq!(inv.chest_title, "container.chest");
        assert_eq!(inv.chest.as_ref().unwrap().len(), 27);

        // 死亡时打开中的末影箱内容写回玩家末影箱存储，不掉落也不写入 local_chests。
        let mut inv = LocalInventory::new(&[]);
        inv.chest = Some(contents.clone());
        inv.chest_title = "container.enderchest".into();
        inv.chest_menu = 2;
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let mut ender_chest: Vec<Option<LocalStack>> = vec![None; 27];
        let mut open_chest_pos = None;
        let drop_all = LocalGamerules::default();
        local_apply_death_drops(&mut inv, &mut drops, [2.5, 64.0, 3.5], &drop_all, &mut open_chest_pos, &mut chests, &mut ender_chest);
        assert!(drops.entities.is_empty());
        assert!(chests.is_empty());
        assert_eq!(ender_chest[0].as_ref().unwrap().count, 5);
        assert_eq!(ender_chest[26].as_ref().unwrap().item, "minecraft:bread");
        assert!(inv.chest.is_none());

        // 自动存档快照：打开末影箱时保存界面中的内容。
        let mut inv = LocalInventory::new(&[]);
        inv.chest = Some(contents);
        inv.chest_title = "container.enderchest".into();
        inv.chest_menu = 2;
        let (_, chest_save, ender_save) = local_save_snapshot(&inv, &chests, &ender_chest, None).unwrap();
        assert!(chest_save.is_empty());
        assert_eq!(ender_save.len(), 2);
        assert_eq!(ender_save[0].slot, 0);
        assert_eq!(ender_save[0].item, "minecraft:diamond");
        assert_eq!(local_ender_chest_drops(true), ("minecraft:ender_chest", 1));
        assert_eq!(local_ender_chest_drops(false), ("minecraft:obsidian", 8));
    }

    #[test]
    fn local_chest_analog_signal_matches_vanilla_ratio() {
        let stack = |count: i32| Some(LocalStack { item: "minecraft:stone".into(), state: 0, count, ..Default::default() });
        assert_eq!(local_chest_analog_signal(&vec![None; 27], 27), 0);
        let mut slots = vec![None; 27];
        slots[0] = stack(1);
        assert_eq!(local_chest_analog_signal(&slots, 27), 1);
        assert_eq!(local_chest_analog_signal(&slots[..5], 5), 1);
        let half: Vec<Option<LocalStack>> = (0..5).map(|i| if i < 5 { stack(32) } else { None }).collect();
        assert_eq!(local_chest_analog_signal(&half, 5), 8);
        let full = vec![stack(64); 27];
        assert_eq!(local_chest_analog_signal(&full, 27), 15);
        let eighteen: Vec<Option<LocalStack>> = (0..27).map(|i| if i < 18 { stack(64) } else { None }).collect();
        assert_eq!(local_chest_analog_signal(&eighteen, 27), 10);
        let nine = vec![stack(64); 9];
        assert_eq!(local_chest_analog_signal(&nine, 9), 15);
    }

    #[test]
    fn local_comparators_read_container_and_composter_analog_signals() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let power_at = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lit_at = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        // Chest at (1,70,4) feeds a comparator at (2,70,4) facing west, then wire and lamp.
        world.set_block_state(1, 70, 4, table.find_state("minecraft:chest", &[]).unwrap());
        world.set_block_state(2, 70, 4, table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap());
        world.set_block_state(3, 70, 4, table.find_state("minecraft:redstone_wire", &[]).unwrap());
        world.set_block_state(4, 70, 4, table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap());
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let stone = |count: i32| Some(LocalStack { item: "minecraft:stone".into(), state: 0, count, ..Default::default() });
        let mut slots = vec![None; 27];
        slots[0] = stone(1);
        chests.insert([1, 70, 4], slots);
        let empty_shelves: std::collections::HashMap<[i32; 3], bookshelf::Shelf> = std::collections::HashMap::new();
        let seeds = local_sync_container_signals(&mut world, table, &chests, &empty_shelves);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        assert_eq!(world.container_signals.get(&[1, 70, 4]), Some(&1));
        let _ = redstone::update(&mut world, table, &seeds);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("true"));
        assert_eq!(world.comparator_outputs.get(&[2, 70, 4]), Some(&1));
        assert_eq!(power_at(&world, [3, 70, 4]), 1);
        assert!(lit_at(&world, [4, 70, 4]));
        // Filling the chest raises the comparator strength without turning it off.
        chests.get_mut(&[1, 70, 4]).unwrap().iter_mut().for_each(|slot| *slot = stone(64));
        let seeds = local_sync_container_signals(&mut world, table, &chests, &empty_shelves);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        let _ = redstone::update(&mut world, table, &seeds);
        tick(&mut world, 1);
        assert_eq!(power_at(&world, [3, 70, 4]), 1);
        tick(&mut world, 1);
        assert_eq!(world.comparator_outputs.get(&[2, 70, 4]), Some(&15));
        assert_eq!(power_at(&world, [3, 70, 4]), 15);
        // A side lever equal to the input keeps compare on at 15, subtract turns it off.
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        world.set_block_state(2, 70, 3, lever);
        assert_eq!(redstone::click(&mut world, table, [2, 70, 3]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 3)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 70, 4]), Some(&15));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 4]), Some(redstone::Click::Comparator { subtract: true }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 4)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("false"));
        assert_eq!(power_at(&world, [3, 70, 4]), 0);
        assert!(!lit_at(&world, [4, 70, 4]));
        assert_eq!(redstone::click(&mut world, table, [2, 70, 3]), Some(redstone::Click::Lever { powered: false }));
        let _ = redstone::update(&mut world, table, &[(2, 70, 3)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("true"));
        assert_eq!(power_at(&world, [3, 70, 4]), 15);
        // Emptying the chest lowers the comparator to 0 and switches the lamp off.
        chests.remove(&[1, 70, 4]);
        let seeds = local_sync_container_signals(&mut world, table, &chests, &empty_shelves);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        assert!(world.container_signals.is_empty());
        let _ = redstone::update(&mut world, table, &seeds);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("false"));
        assert_eq!(power_at(&world, [3, 70, 4]), 0);
        // A composter feeds its level (0..=8) directly to a comparator.
        world.set_block_state(1, 74, 4, table.find_state("minecraft:composter", &[("level", "7")]).unwrap());
        world.set_block_state(2, 74, 4, table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap());
        world.set_block_state(3, 74, 4, table.find_state("minecraft:redstone_wire", &[]).unwrap());
        world.set_block_state(4, 74, 4, table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&7));
        assert_eq!(power_at(&world, [3, 74, 4]), 7);
        assert!(lit_at(&world, [4, 74, 4]));
        world.set_block_state(1, 74, 4, table.find_state("minecraft:composter", &[("level", "8")]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&8));
        assert_eq!(power_at(&world, [3, 74, 4]), 8);
    }

    #[test]
    fn local_cauldrons_feed_comparators_and_replace_used_bottles() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let power_at = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lit_at = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        let water3 = table.find_state("minecraft:water_cauldron", &[("level", "3")]).unwrap();
        world.set_block_state(1, 74, 4, water3);
        world.set_block_state(2, 74, 4, table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap());
        world.set_block_state(3, 74, 4, table.find_state("minecraft:redstone_wire", &[]).unwrap());
        world.set_block_state(4, 74, 4, table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&3));
        assert_eq!(power_at(&world, [3, 74, 4]), 3);
        assert!(lit_at(&world, [4, 74, 4]));
        // A glass bottle lowers the level to 2, and the comparator follows after two ticks.
        let bottle = LocalStack { item: "minecraft:glass_bottle".into(), count: 1, ..Default::default() };
        let result = cauldron::interact(table, water3, Some(&bottle), false, false).unwrap();
        assert!(world.set_block_state(1, 74, 4, result.new_state));
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&2));
        assert_eq!(power_at(&world, [3, 74, 4]), 2);
        // Emptying the cauldron turns the comparator and lamp off.
        world.set_block_state(1, 74, 4, table.find_state("minecraft:cauldron", &[]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(prop(&world, [2, 74, 4], "powered").as_deref(), Some("false"));
        assert_eq!(power_at(&world, [3, 74, 4]), 0);
        assert!(!lit_at(&world, [4, 74, 4]));
        // Lava reads 3 and a level-1 powder snow cauldron reads 1.
        world.set_block_state(1, 74, 4, table.find_state("minecraft:lava_cauldron", &[]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&3));
        assert_eq!(power_at(&world, [3, 74, 4]), 3);
        assert!(lit_at(&world, [4, 74, 4]));
        world.set_block_state(1, 74, 4, table.find_state("minecraft:powder_snow_cauldron", &[("level", "1")]).unwrap());
        let _ = redstone::update(&mut world, table, &[(1, 74, 4)]);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 74, 4]), Some(&1));
        assert_eq!(power_at(&world, [3, 74, 4]), 1);
        // Held result application: a single bottle/bucket is replaced, stacked
        // banners lose one and the cleaned banner goes to the inventory.
        let mut inventory = LocalInventory::new(&[]);
        let mut drops = xycl_game::drops::LocalDrops::default();
        let potion = LocalStack { item: "minecraft:potion".into(), count: 1, components: LocalComponents { potion: Some("minecraft:water".into()), ..Default::default() }, ..Default::default() };
        let empty = table.find_state("minecraft:cauldron", &[]).unwrap();
        let result = cauldron::interact(table, empty, Some(&potion), false, false).unwrap();
        local_cauldron_apply_held(&mut inventory, 0, result.held, &mut drops, [0.0, 0.0, 0.0]);
        assert_eq!(inventory.held(0).unwrap().item, "minecraft:glass_bottle");
        let mut banner = LocalStack { item: "minecraft:white_banner".into(), count: 3, ..Default::default() };
        banner.components.banner_patterns.push(("minecraft:stripe_top".into(), 1));
        inventory.slots[36] = Some(banner.clone());
        let water1 = table.find_state("minecraft:water_cauldron", &[("level", "1")]).unwrap();
        let result = cauldron::interact(table, water1, Some(&banner), false, false).unwrap();
        local_cauldron_apply_held(&mut inventory, 0, result.held, &mut drops, [0.0, 0.0, 0.0]);
        assert_eq!(inventory.held(0).unwrap().count, 2);
        let spare = (37..=44).find_map(|i| inventory.slots[i].as_ref()).unwrap();
        assert_eq!(spare.item, "minecraft:white_banner");
        assert!(spare.components.banner_patterns.is_empty());
        let mut one = LocalStack { item: "minecraft:white_banner".into(), count: 1, ..Default::default() };
        one.components.banner_patterns.push(("minecraft:stripe_top".into(), 1));
        let mut inventory = LocalInventory::new(&[]);
        inventory.slots[36] = Some(one);
        let result = cauldron::interact(table, water1, Some(inventory.held(0).unwrap()), false, false).unwrap();
        local_cauldron_apply_held(&mut inventory, 0, result.held, &mut drops, [0.0, 0.0, 0.0]);
        let cleaned = inventory.held(0).unwrap();
        assert_eq!(cleaned.item, "minecraft:white_banner");
        assert_eq!(cleaned.count, 1);
        assert!(cleaned.components.banner_patterns.is_empty());
    }

    #[test]
    fn local_chiseled_bookshelf_occupancy_drives_comparator_and_saves() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let power_at = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        // 雕纹书架 (1,70,4) 朝东，比较器 (2,70,4) 朝西读取它，红石线 (3,70,4) 与红石灯 (4,70,4)。
        let empty = bookshelf::placement_state(&table, 90.0).unwrap();
        assert!(table.variant_key(empty).contains("facing=east"));
        let mut shelf = bookshelf::Shelf::new();
        shelf.slots[2] = Some(LocalStack { item: "minecraft:book".into(), count: 1, ..Default::default() });
        shelf.last_interacted = 2;
        let occupied = bookshelf::occupied_state(&table, empty, &shelf.slots).unwrap();
        assert!(table.variant_key(occupied).contains("slot_2_occupied=true"));
        assert!(table.variant_key(occupied).contains("slot_0_occupied=false"));
        world.set_block_state(1, 70, 4, occupied);
        world.set_block_state(2, 70, 4, table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap());
        world.set_block_state(3, 70, 4, table.find_state("minecraft:redstone_wire", &[]).unwrap());
        world.set_block_state(4, 70, 4, table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap());
        let chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let mut shelves = std::collections::HashMap::new();
        shelves.insert([1, 70, 4], shelf.clone());
        let seeds = local_sync_container_signals(&mut world, &table, &chests, &shelves);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        assert_eq!(world.container_signals.get(&[1, 70, 4]), Some(&3));
        let _ = redstone::update(&mut world, &table, &seeds);
        tick(&mut world, 2);
        assert_eq!(world.comparator_outputs.get(&[2, 70, 4]), Some(&3));
        assert_eq!(power_at(&world, [3, 70, 4]), 3);
        assert_eq!(prop(&world, [4, 70, 4], "lit").as_deref(), Some("true"));
        // 再次交互第 6 槽（索引 5）后比较器输出 last_interacted + 1 = 6。
        let mut shelf = shelf;
        shelf.last_interacted = 5;
        shelves.insert([1, 70, 4], shelf.clone());
        let seeds = local_sync_container_signals(&mut world, &table, &chests, &shelves);
        assert_eq!(world.container_signals.get(&[1, 70, 4]), Some(&6));
        let _ = redstone::update(&mut world, &table, &seeds);
        tick(&mut world, 2);
        assert_eq!(power_at(&world, [3, 70, 4]), 6);
        // 清空书架并重置 last_interacted 后信号归零、灯熄灭。
        shelves.clear();
        let seeds = local_sync_container_signals(&mut world, &table, &chests, &shelves);
        assert!(world.container_signals.is_empty());
        let _ = redstone::update(&mut world, &table, &seeds);
        tick(&mut world, 2);
        assert_eq!(power_at(&world, [3, 70, 4]), 0);
        assert_eq!(prop(&world, [4, 70, 4], "lit").as_deref(), Some("false"));
        // 存档往返：书槽、组件与最近交互槽位。
        shelf.slots[4] = Some(LocalStack { item: "minecraft:enchanted_book".into(), count: 1, components: LocalComponents { enchantments: vec![("minecraft:unbreaking".to_string(), 2)], ..Default::default() }, ..Default::default() });
        let saved = local_shelf_to_save([1, 70, 4], &shelf);
        assert_eq!(saved.last_interacted, 5);
        assert_eq!(saved.slots.len(), 2);
        assert_eq!(saved.slots[0].count, 1);
        let restored = local_shelf_from_save(&saved);
        assert_eq!(restored.slots[2].as_ref().unwrap().item, "minecraft:book");
        assert_eq!(restored.slots[4].as_ref().unwrap().components.enchantments, vec![("minecraft:unbreaking".to_string(), 2)]);
        assert!(restored.slots[0].is_none());
        assert_eq!(restored.analog_signal(), 6);
        let legacy: LocalShelfSave = serde_json::from_str("{\"x\":1,\"y\":2,\"z\":3}").unwrap();
        assert!(legacy.slots.is_empty());
        assert_eq!(legacy.last_interacted, -1);
        let empty_shelf = local_shelf_from_save(&legacy);
        assert!(!empty_shelf.has_items());
        assert_eq!(empty_shelf.analog_signal(), 0);
    }

    #[test]
    fn local_hoppers_feed_composters_and_extract_bone_meal() {
        let (table, mut world, solids) = beacon_test_world();
        let down = table.find_state("minecraft:hopper", &[("facing", "down"), ("enabled", "true")]).unwrap();
        let up = down;
        let side = table.find_state("minecraft:hopper", &[("facing", "east"), ("enabled", "true")]).unwrap();
        let compost = |level: u32| {
            let text = level.to_string();
            table.find_state("minecraft:composter", &[("level", text.as_str())]).unwrap()
        };
        let stack = |item: &str, count: i32| LocalStack { item: item.into(), state: 0, count, ..Default::default() };
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        let mut drops = xycl_game::drops::LocalDrops::new();
        let mut rng = nature::NatureRng::new(7);
        let mut edits: Vec<[i64; 4]> = Vec::new();
        // 朝下的漏斗把可堆肥物品送进正下方的堆肥桶：每层消耗 1 个，失败掷骰也消耗。
        world.set_block_state(2, 70, 5, compost(0));
        world.set_block_state(2, 71, 5, down);
        let mut hopper_slots = vec![None; 5];
        hopper_slots[0] = Some(stack("minecraft:oak_sapling", 20));
        chests.insert([2, 71, 5], hopper_slots);
        assert!(local_hopper_tick(&mut world, &table, &solids, [2, 71, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(crate::composter::level(&table, world.block_state(2, 70, 5)), Some(1));
        assert_eq!(chests.get(&[2, 71, 5]).unwrap()[0].as_ref().unwrap().count, 19);
        assert!(edits.iter().any(|e| e[0] == 2 && e[1] == 70 && e[2] == 5 && e[3] == world.block_state(2, 70, 5) as i64));
        let mut level = 1;
        let mut expected_count = 19;
        while level < 7 {
            assert!(local_hopper_tick(&mut world, &table, &solids, [2, 71, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
            expected_count -= 1;
            assert_eq!(chests.get(&[2, 71, 5]).unwrap()[0].as_ref().unwrap().count, expected_count);
            let next = crate::composter::level(&table, world.block_state(2, 70, 5)).unwrap();
            assert!(next == level || next == level + 1);
            level = next;
        }
        // 7 级堆肥桶是 EmptyContainer：不再接收，也不消耗物品。
        assert!(!local_hopper_tick(&mut world, &table, &solids, [2, 71, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(chests.get(&[2, 71, 5]).unwrap()[0].as_ref().unwrap().count, expected_count);
        // ready(8) 的堆肥桶从下方被漏斗抽取 1 个骨粉并清空。
        world.set_block_state(2, 70, 5, compost(8));
        world.set_block_state(2, 69, 5, up);
        chests.insert([2, 69, 5], vec![None; 5]);
        assert!(local_hopper_tick(&mut world, &table, &solids, [2, 69, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(crate::composter::level(&table, world.block_state(2, 70, 5)), Some(0));
        assert!(chests.get(&[2, 69, 5]).unwrap().iter().flatten().any(|s| s.item == "minecraft:bone_meal" && s.count == 1));
        // 不可堆肥物品不会被送入。
        world.set_block_state(8, 70, 5, compost(0));
        world.set_block_state(8, 71, 5, down);
        let mut stone_slots = vec![None; 5];
        stone_slots[0] = Some(stack("minecraft:stone", 2));
        chests.insert([8, 71, 5], stone_slots);
        assert!(!local_hopper_tick(&mut world, &table, &solids, [8, 71, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(crate::composter::level(&table, world.block_state(8, 70, 5)), Some(0));
        assert_eq!(chests.get(&[8, 71, 5]).unwrap()[0].as_ref().unwrap().count, 2);
        // 侧面推入不合法（InputContainer 只接受 UP 面）。
        world.set_block_state(8, 70, 10, compost(0));
        world.set_block_state(7, 70, 10, side);
        let mut sapling_slots = vec![None; 5];
        sapling_slots[0] = Some(stack("minecraft:oak_sapling", 2));
        chests.insert([7, 70, 10], sapling_slots);
        assert!(!local_hopper_tick(&mut world, &table, &solids, [7, 70, 10], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(crate::composter::level(&table, world.block_state(8, 70, 10)), Some(0));
        assert_eq!(chests.get(&[7, 70, 10]).unwrap()[0].as_ref().unwrap().count, 2);
        // 7 级堆肥桶拒绝上方漏斗，即便物品可堆肥。
        world.set_block_state(12, 70, 5, compost(7));
        world.set_block_state(12, 71, 5, down);
        let mut seven_slots = vec![None; 5];
        seven_slots[0] = Some(stack("minecraft:apple", 2));
        chests.insert([12, 71, 5], seven_slots);
        assert!(!local_hopper_tick(&mut world, &table, &solids, [12, 71, 5], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(crate::composter::level(&table, world.block_state(12, 70, 5)), Some(7));
        assert_eq!(chests.get(&[12, 71, 5]).unwrap()[0].as_ref().unwrap().count, 2);
        // 未 ready 的堆肥桶占据上方容器位置，阻挡掉落物吸取。
        world.set_block_state(12, 70, 10, compost(3));
        world.set_block_state(12, 69, 10, up);
        chests.insert([12, 69, 10], vec![None; 5]);
        let _ = drops.spawn("minecraft:emerald", 0, 2, [12.5, 71.0, 10.5], [0.0, 0.0, 0.0]);
        assert!(!local_hopper_tick(&mut world, &table, &solids, [12, 69, 10], &mut chests, &mut drops, None, &mut rng, &mut edits));
        assert_eq!(drops.entities.len(), 1);
    }

    #[test]
    fn local_jukeboxes_feed_comparators_and_emit_strong_power_while_playing() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let jukebox_state = table.find_state("minecraft:jukebox", &[]).unwrap();
        let comparator = table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        // Playing jukebox at (1,70,4) -> comparator (2,70,4) facing west -> wire -> lamp.
        world.set_block_state(1, 70, 4, jukebox_state);
        world.set_block_state(2, 70, 4, comparator);
        world.set_block_state(3, 70, 4, wire);
        world.set_block_state(4, 70, 4, lamp);
        // A second jukebox with a lamp directly on its side: playing emits strong power 15.
        world.set_block_state(1, 74, 4, jukebox_state);
        world.set_block_state(1, 74, 5, lamp);
        let disc = |item: &str| LocalStack { item: item.into(), count: 1, ..Default::default() };
        let mut jukeboxes: std::collections::HashMap<[i32; 3], jukebox::Jukebox> = std::collections::HashMap::new();
        let mut entry = jukebox::Jukebox::new();
        assert_eq!(entry.set_item(Some(disc("minecraft:music_disc_13"))), Some("13".to_string()));
        assert_eq!(entry.comparator_output(), 1);
        jukeboxes.insert([1, 70, 4], entry);
        let mut entry = jukebox::Jukebox::new();
        assert_eq!(entry.set_item(Some(disc("minecraft:music_disc_5"))), Some("5".to_string()));
        jukeboxes.insert([1, 74, 4], entry);
        let seeds = local_sync_jukebox_signals(&mut world, &jukeboxes);
        assert_eq!(seeds, vec![(1, 70, 4), (1, 74, 4)]);
        assert_eq!(world.jukebox_signals.get(&[1, 70, 4]), Some(&1));
        assert_eq!(world.jukebox_signals.get(&[1, 74, 4]), Some(&15));
        let _ = redstone::update(&mut world, table, &seeds);
        for _ in 0..2 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("true"));
        assert_eq!(world.comparator_outputs.get(&[2, 70, 4]), Some(&1));
        assert_eq!(prop(&world, [3, 70, 4], "power").as_deref(), Some("1"));
        assert_eq!(prop(&world, [4, 70, 4], "lit").as_deref(), Some("true"));
        assert_eq!(prop(&world, [1, 74, 5], "lit").as_deref(), Some("true"));
        // Stopping playback clears both the analog and the strong signal.
        jukeboxes.get_mut(&[1, 70, 4]).unwrap().stop();
        jukeboxes.get_mut(&[1, 74, 4]).unwrap().stop();
        let seeds = local_sync_jukebox_signals(&mut world, &jukeboxes);
        assert_eq!(seeds, vec![(1, 70, 4), (1, 74, 4)]);
        assert!(world.jukebox_signals.is_empty());
        let _ = redstone::update(&mut world, table, &seeds);
        for _ in 0..2 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert_eq!(prop(&world, [2, 70, 4], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [3, 70, 4], "power").as_deref(), Some("0"));
        assert_eq!(prop(&world, [4, 70, 4], "lit").as_deref(), Some("false"));
        assert_eq!(prop(&world, [1, 74, 5], "lit").as_deref(), Some("false"));
    }

    #[test]
    fn local_jukebox_playlists_swap_discs_from_the_chest_above_and_save_progress() {
        let (table, mut world, _solids) = beacon_test_world();
        let jukebox_state = table.find_state("minecraft:jukebox", &[]).unwrap();
        let chest_state = table.find_state("minecraft:chest", &[]).unwrap();
        world.set_block_state(1, 70, 4, jukebox_state);
        world.set_block_state(1, 71, 4, chest_state);
        let disc = |item: &str| Some(LocalStack { item: item.into(), count: 1, ..Default::default() });
        let mut chest = vec![None; 27];
        chest[3] = disc("minecraft:music_disc_13");
        chest[7] = disc("minecraft:music_disc_5");
        chest[9] = disc("minecraft:stone");
        let mut chests: std::collections::HashMap<[i32; 3], Vec<Option<LocalStack>>> = std::collections::HashMap::new();
        chests.insert([1, 71, 4], chest);
        let mut entry = jukebox::Jukebox::new();
        // Empty jukebox under a playlist container pulls the first disc.
        match jukebox::tick(&mut entry, chests.get_mut(&[1, 71, 4])) {
            jukebox::Tick::Played(song) => assert_eq!(song, "13"),
            _ => panic!("expected the chest's first disc to start playing"),
        }
        assert_eq!(entry.playlist_pos, 3);
        assert_eq!(entry.stack.as_ref().unwrap().item, "minecraft:music_disc_13");
        assert!(chests[&[1, 71, 4]][3].is_none());
        let mut jukeboxes: std::collections::HashMap<[i32; 3], jukebox::Jukebox> = std::collections::HashMap::new();
        jukeboxes.insert([1, 70, 4], entry.clone());
        let seeds = local_sync_jukebox_signals(&mut world, &jukeboxes);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        assert_eq!(world.jukebox_signals.get(&[1, 70, 4]), Some(&1));
        // 178s song: 3560 ticks + 20 -> finishing in playlist mode swaps in the next disc immediately.
        for _ in 0..3580 {
            assert!(matches!(jukebox::tick(&mut entry, chests.get_mut(&[1, 71, 4])), jukebox::Tick::Idle));
        }
        match jukebox::tick(&mut entry, chests.get_mut(&[1, 71, 4])) {
            jukebox::Tick::Played(song) => assert_eq!(song, "5"),
            _ => panic!("expected the next playlist disc"),
        }
        assert_eq!(entry.playlist_pos, 7);
        assert_eq!(chests[&[1, 71, 4]][7].as_ref().unwrap().item, "minecraft:music_disc_13");
        assert_eq!(entry.comparator_output(), 15);
        jukeboxes.insert([1, 70, 4], entry.clone());
        let seeds = local_sync_jukebox_signals(&mut world, &jukeboxes);
        assert_eq!(seeds, vec![(1, 70, 4)]);
        assert_eq!(world.jukebox_signals.get(&[1, 70, 4]), Some(&15));
        // Save/load keeps the disc, song, progress and playlist cursor.
        entry.ticks = 77;
        let saved = local_jukebox_to_save([1, 70, 4], &entry);
        assert_eq!(saved.song.as_deref(), Some("5"));
        assert_eq!(saved.ticks, 77);
        assert_eq!(saved.playlist_pos, 7);
        let loaded = local_jukebox_from_save(&saved);
        assert_eq!(loaded.stack.as_ref().unwrap().item, "minecraft:music_disc_5");
        assert_eq!(loaded.song.as_deref(), Some("5"));
        assert_eq!(loaded.ticks, 77);
        assert_eq!(loaded.playlist_pos, 7);
        assert_eq!(loaded.comparator_output(), 15);
    }

    #[test]
    fn local_lecterns_pages_feed_comparators_and_keep_book_and_page_in_saves() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let lectern_state = lectern::placement_state(&table, 0.0).unwrap();
        let comparator = table.find_state("minecraft:comparator", &[("facing", "west"), ("mode", "compare"), ("powered", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let pos = [2, 70, 5];
        world.set_block_state(pos[0], pos[1], pos[2], lectern_state);
        world.set_block_state(3, 70, 5, comparator);
        world.set_block_state(4, 70, 5, wire);
        world.set_block_state(5, 70, 5, lamp);
        world.set_block_state(2, 70, 6, lamp);
        let book = LocalStack {
            item: "minecraft:written_book".into(),
            count: 1,
            components: LocalComponents { book_pages: vec!["a".into(), "b".into(), "c".into()], ..Default::default() },
            ..Default::default()
        };
        let mut lecterns: std::collections::HashMap<[i32; 3], LocalLectern> = std::collections::HashMap::new();
        let mut entry = LocalLectern::default();
        entry.set_book(Some(book.clone()));
        assert_eq!(entry.page_count, 3);
        assert_eq!(entry.signal(), 1);
        lecterns.insert(pos, entry.clone());
        let seeds = local_sync_lectern_signals(&mut world, &lecterns);
        assert_eq!(seeds, vec![(2, 70, 5)]);
        assert_eq!(world.lectern_signals.get(&pos), Some(&1));
        let _ = redstone::update(&mut world, table, &seeds);
        for _ in 0..2 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert_eq!(prop(&world, [3, 70, 5], "powered").as_deref(), Some("true"));
        assert_eq!(world.comparator_outputs.get(&[3, 70, 5]), Some(&1));
        assert_eq!(prop(&world, [4, 70, 5], "power").as_deref(), Some("1"));
        assert_eq!(prop(&world, [5, 70, 5], "lit").as_deref(), Some("true"));
        assert_eq!(prop(&world, [2, 70, 6], "lit").as_deref(), Some("false"));

        // Open the lectern menu with the book and flip to the next page.
        let recipes = craft::Recipes::default();
        let state_of = |_name: &str| 0u32;
        let mut inventory = LocalInventory::new(&[]);
        inventory.open_lectern(pos, entry, &recipes, &state_of);
        assert!(inventory.lectern_open());
        let (screen, _) = local_screen_snapshot(&inventory);
        let screen = screen.expect("lectern screen");
        assert_eq!(screen.menu, 18);
        assert_eq!(screen.title, "container.lectern");
        assert_eq!(screen.count, 1);
        assert_eq!(screen.properties, vec![(0, 0)]);
        assert_eq!(screen.slots.len(), 1);
        assert_eq!(screen.slots[0], (0, "minecraft:written_book".to_string(), "minecraft:written_book".to_string(), 1));
        assert!(inventory.lectern_button(2));
        let screen = inventory.lectern.clone().unwrap();
        assert_eq!(screen.page, 1);
        lecterns.insert(pos, screen);
        // A page change pulses 15 power for two ticks and updates the analog output to floor(1/2*14)+1 = 8.
        world.lectern_powered.insert(pos);
        redstone::schedule(&mut world, pos, 2);
        let seeds = local_sync_lectern_signals(&mut world, &lecterns);
        assert_eq!(seeds, vec![(2, 70, 5)]);
        let _ = redstone::update(&mut world, table, &seeds);
        assert_eq!(prop(&world, [2, 70, 6], "lit").as_deref(), Some("true"));
        assert_eq!(prop(&world, [5, 70, 5], "lit").as_deref(), Some("true"));
        for _ in 0..2 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert!(!world.lectern_powered.contains(&pos));
        assert_eq!(prop(&world, [2, 70, 6], "lit").as_deref(), Some("false"));
        assert_eq!(world.comparator_outputs.get(&[3, 70, 5]), Some(&8));
        assert_eq!(prop(&world, [4, 70, 5], "power").as_deref(), Some("8"));
        assert_eq!(prop(&world, [5, 70, 5], "lit").as_deref(), Some("true"));

        // Taking the book clears the analog signal.
        inventory.click_lectern(0, 0);
        assert_eq!(inventory.cursor.as_ref().unwrap().item, "minecraft:written_book");
        let (closed_pos, closed) = inventory.take_lectern().unwrap();
        assert_eq!(closed_pos, pos);
        assert!(!closed.has_book());
        lecterns.remove(&pos);
        let seeds = local_sync_lectern_signals(&mut world, &lecterns);
        assert_eq!(seeds, vec![(2, 70, 5)]);
        let _ = redstone::update(&mut world, table, &seeds);
        for _ in 0..2 {
            world.game_time += 1;
            let _ = redstone::update(&mut world, table, &[]);
        }
        assert_eq!(prop(&world, [3, 70, 5], "powered").as_deref(), Some("false"));
        assert_eq!(prop(&world, [4, 70, 5], "power").as_deref(), Some("0"));
        assert_eq!(prop(&world, [5, 70, 5], "lit").as_deref(), Some("false"));

        // Save round trip keeps the book, page and page count.
        let mut saved_lectern = LocalLectern::default();
        saved_lectern.set_book(Some(book.clone()));
        saved_lectern.set_page(2);
        let saved = saved_lectern.to_save(pos).expect("saved lectern");
        assert_eq!(saved.page, 2);
        assert_eq!(saved.page_count, 3);
        let loaded = LocalLectern::from_save(&saved);
        assert_eq!(loaded.page, 2);
        assert_eq!(loaded.page_count, 3);
        assert_eq!(loaded.signal(), 15);
        assert_eq!(loaded.book.as_ref().unwrap().components.book_pages, vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        assert!(LocalLectern::default().to_save(pos).is_none());
    }

    #[test]
    fn local_pressure_plates_press_lamps_and_recheck_on_schedule() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, solids) = beacon_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let wood = table.find_state("minecraft:oak_pressure_plate", &[("powered", "false")]).unwrap();
        assert_eq!(redstone::default_placement(table, table.find_state("minecraft:oak_pressure_plate", &[]).unwrap()), wood);
        let heavy_default = redstone::default_placement(table, table.find_state("minecraft:heavy_weighted_pressure_plate", &[]).unwrap());
        assert_eq!(plates::state_signal(table, heavy_default), 0);
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            parse_props(table.variant_key(world.block_state(p[0], p[1], p[2]))).get(key).map(|v| v.to_string())
        };
        let wire_power = |world: &xycl_game::world::World, p: [i32; 3]| -> i32 {
            prop(world, p, "power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lamp_lit = |world: &xycl_game::world::World, p: [i32; 3]| prop(world, p, "lit").as_deref() == Some("true");
        let mut plates_set: std::collections::HashSet<[i32; 3]> = std::collections::HashSet::new();
        let mut next = std::collections::HashMap::new();
        let mut edits: Vec<[i64; 4]> = Vec::new();
        let mut drops = xycl_game::drops::LocalDrops::new();

        // Wooden plate (2,70,2) + wire + lamp: the player presses and releases it.
        world.set_block_state(2, 69, 2, stone);
        world.set_block_state(2, 70, 2, wood);
        world.set_block_state(3, 70, 2, wire);
        world.set_block_state(4, 70, 2, lamp);
        plates_set.insert([2, 70, 2]);
        let player = plates::PlateEntity { bbox: [2.2, 70.0, 2.2, 2.8, 71.8, 2.8], living: true, item: false };
        let pressed = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[player], 0, &mut drops, true, &mut edits);
        assert_eq!(pressed, vec![([2, 70, 2], Some(true))]);
        assert_eq!(next.get(&[2, 70, 2]), Some(&20));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert_eq!(wire_power(&world, [3, 70, 2]), 15);
        assert!(lamp_lit(&world, [4, 70, 2]));
        let early = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[], 19, &mut drops, true, &mut edits);
        assert!(early.is_empty());
        assert_eq!(plates::state_signal(table, world.block_state(2, 70, 2)), 15);
        let released = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[], 20, &mut drops, true, &mut edits);
        assert_eq!(released, vec![([2, 70, 2], Some(false))]);
        assert!(!next.contains_key(&[2, 70, 2]));
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert_eq!(wire_power(&world, [3, 70, 2]), 0);
        assert!(!lamp_lit(&world, [4, 70, 2]));

        // Stone plates ignore dropped items; wooden plates count them.
        let stone_plate = table.find_state("minecraft:stone_pressure_plate", &[("powered", "false")]).unwrap();
        world.set_block_state(6, 69, 2, stone);
        world.set_block_state(6, 70, 2, stone_plate);
        plates_set.insert([6, 70, 2]);
        let item = plates::PlateEntity { bbox: [6.4, 70.0, 2.4, 6.65, 70.25, 2.65], living: false, item: true };
        let none = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[item], 0, &mut drops, true, &mut edits);
        assert!(none.is_empty());
        assert_eq!(plates::state_signal(table, world.block_state(6, 70, 2)), 0);
        world.set_block_state(9, 69, 2, stone);
        world.set_block_state(9, 70, 2, wood);
        world.set_block_state(10, 70, 2, lamp);
        plates_set.insert([9, 70, 2]);
        let wooden_item = plates::PlateEntity { bbox: [9.4, 70.0, 2.4, 9.65, 70.25, 2.65], living: false, item: true };
        let item_pressed = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[wooden_item], 0, &mut drops, true, &mut edits);
        assert_eq!(item_pressed, vec![([9, 70, 2], Some(true))]);
        let _ = redstone::update(&mut world, table, &[(9, 70, 2)]);
        assert!(lamp_lit(&world, [10, 70, 2]));

        // Light weighted plate: ceil(items / 15 * 15), re-checked every 10 ticks.
        plates_set.clear();
        next.clear();
        let light = table.find_state("minecraft:light_weighted_pressure_plate", &[("power", "0")]).unwrap();
        world.set_block_state(2, 69, 6, stone);
        world.set_block_state(2, 70, 6, light);
        world.set_block_state(3, 70, 6, wire);
        plates_set.insert([2, 70, 6]);
        let all_items = |n: usize| -> Vec<plates::PlateEntity> {
            (0..n).map(|_| plates::PlateEntity { bbox: [2.4, 70.0, 6.4, 2.65, 70.25, 6.65], living: false, item: true }).collect()
        };
        let five = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &all_items(5), 100, &mut drops, true, &mut edits);
        assert_eq!(five, vec![([2, 70, 6], Some(true))]);
        assert_eq!(plates::state_signal(table, world.block_state(2, 70, 6)), 5);
        assert_eq!(next.get(&[2, 70, 6]), Some(&110));
        let _ = redstone::update(&mut world, table, &[(2, 70, 6)]);
        assert_eq!(wire_power(&world, [3, 70, 6]), 5);
        let waiting = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &all_items(10), 105, &mut drops, true, &mut edits);
        assert!(waiting.is_empty());
        assert_eq!(plates::state_signal(table, world.block_state(2, 70, 6)), 5);
        let ten = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &all_items(10), 110, &mut drops, true, &mut edits);
        assert_eq!(ten, vec![([2, 70, 6], Some(true))]);
        assert_eq!(plates::state_signal(table, world.block_state(2, 70, 6)), 10);
        assert_eq!(next.get(&[2, 70, 6]), Some(&120));
        let off = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[], 120, &mut drops, true, &mut edits);
        assert_eq!(off, vec![([2, 70, 6], Some(false))]);
        assert_eq!(plates::state_signal(table, world.block_state(2, 70, 6)), 0);

        // Breaking the support removes the plate and drops it.
        plates_set.insert([6, 70, 2]);
        world.set_block_state(6, 69, 2, 0);
        let removed = local_plate_tick(&mut world, table, &solids, &mut plates_set, &mut next, &[], 0, &mut drops, true, &mut edits);
        assert!(removed.contains(&([6, 70, 2], None)));
        assert!(!plates_set.contains(&[6, 70, 2]));
        assert_eq!(world.block_state(6, 70, 2), 0);
        assert!(drops.entities.values().any(|e| e.item.map(|(id, _)| id) == xycl_game::builtin::item_id("minecraft:stone_pressure_plate")));
    }

    #[test]
    fn local_note_blocks_use_block_instruments_and_fire_on_power_edges() {
        let (table, mut world, _solids) = beacon_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let planks = table.find_state("minecraft:oak_planks", &[]).unwrap();
        let note_state = table.find_state("minecraft:note_block", &[]).unwrap();
        let skull = table.find_state("minecraft:skeleton_skull", &[]).unwrap();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        world.set_block_state(2, 69, 4, stone);
        world.set_block_state(2, 70, 4, note_state);
        assert_eq!(note::instrument_at(&world, &table, [2, 70, 4]), "basedrum");
        world.set_block_state(2, 69, 4, planks);
        assert_eq!(note::instrument_at(&world, &table, [2, 70, 4]), "bass");
        world.set_block_state(2, 71, 4, skull);
        assert_eq!(note::instrument_at(&world, &table, [2, 70, 4]), "skeleton");
        assert!(note::can_play(&world, [2, 70, 4], "skeleton"));
        assert_eq!(note::play_sound("skeleton", 24), Some(("minecraft:block.note_block.imitate.skeleton", 1.0)));
        let mut entry = note::NoteBlock::new(note::instrument_at(&world, &table, [2, 70, 4]));
        assert_eq!(entry.tune(), 1);
        let saved = local_note_to_save([2, 70, 4], &entry);
        let restored = local_note_from_save(&saved);
        assert_eq!(restored.instrument, "skeleton");
        assert_eq!(restored.note, 1);

        world.set_block_state(1, 70, 4, lever);
        let _ = redstone::click(&mut world, &table, [1, 70, 4]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 4)]);
        assert_eq!(world.note_fired, vec![[2, 70, 4]]);
        assert!(world.note_powered.contains(&[2, 70, 4]));
        world.note_fired.clear();
        let _ = redstone::update(&mut world, &table, &[]);
        assert!(world.note_fired.is_empty());
        let _ = redstone::click(&mut world, &table, [1, 70, 4]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 4)]);
        assert!(!world.note_powered.contains(&[2, 70, 4]));
        assert!(world.note_fired.is_empty());
        let _ = redstone::click(&mut world, &table, [1, 70, 4]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 4)]);
        assert_eq!(world.note_fired, vec![[2, 70, 4]]);
    }

    #[test]
    fn local_redstone_torches_invert_support_power_and_refuse_after_burnout() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let lit = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let torch_off = table.find_state("minecraft:redstone_torch", &[]).unwrap();
        let torch_on = table.find_state("minecraft:redstone_torch", &[("lit", "true")]).unwrap();
        assert_eq!(redstone::default_placement(table, torch_off), torch_on);
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let wire = table.find_state("minecraft:redstone_wire", &[]).unwrap();
        world.set_block_state(2, 70, 2, stone);
        world.set_block_state(1, 70, 2, lever);
        world.set_block_state(2, 71, 2, torch_on);
        world.set_block_state(3, 71, 2, lamp);
        world.set_block_state(2, 72, 2, wire);
        let _ = redstone::update(&mut world, &table, &[(2, 71, 2)]);
        assert!(lit(&world, [2, 71, 2]));
        assert!(lit(&world, [3, 71, 2]));
        // A floor torch does not power the block above it.
        assert_eq!(prop(&world, [2, 72, 2], "power").as_deref(), Some("0"));
        assert_eq!(redstone::click(&mut world, &table, [1, 70, 2]), Some(redstone::Click::Lever { powered: true }));
        let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
        tick(&mut world, 1);
        assert!(lit(&world, [2, 71, 2]));
        tick(&mut world, 1);
        assert!(!lit(&world, [2, 71, 2]));
        assert!(!lit(&world, [3, 71, 2]));
        let _ = redstone::click(&mut world, &table, [1, 70, 2]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
        tick(&mut world, 2);
        assert!(lit(&world, [2, 71, 2]));
        assert!(lit(&world, [3, 71, 2]));
        // Three more fast pulses hit the eight-toggle limit (60 ticks): the
        // torch then refuses to relight even though the input is off.
        for _ in 0..3 {
            let _ = redstone::click(&mut world, &table, [1, 70, 2]);
            let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
            tick(&mut world, 2);
            assert!(!lit(&world, [2, 71, 2]));
            let _ = redstone::click(&mut world, &table, [1, 70, 2]);
            let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
            tick(&mut world, 2);
        }
        assert!(!lit(&world, [2, 71, 2]));
        assert!(!lit(&world, [3, 71, 2]));
        tick(&mut world, 62);
        assert!(!lit(&world, [2, 71, 2]));
        let _ = redstone::click(&mut world, &table, [1, 70, 2]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
        tick(&mut world, 2);
        assert!(!lit(&world, [2, 71, 2]));
        let _ = redstone::click(&mut world, &table, [1, 70, 2]);
        let _ = redstone::update(&mut world, &table, &[(1, 70, 2)]);
        tick(&mut world, 2);
        assert!(lit(&world, [2, 71, 2]));
        assert!(lit(&world, [3, 71, 2]));
    }

    #[test]
    fn redstone_wall_torches_power_sides_but_not_facing_and_drop_floor_torch_item() {
        use xycl_render::blockstate::parse_props;
        let (table, mut world, _solids) = beacon_test_world();
        let prop = |world: &xycl_game::world::World, p: [i32; 3], key: &str| -> Option<String> {
            let state = world.block_state(p[0], p[1], p[2]);
            parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
        };
        let lit = |world: &xycl_game::world::World, p: [i32; 3]| -> bool {
            prop(world, p, "lit").as_deref() == Some("true")
        };
        let tick = |world: &mut xycl_game::world::World, n: usize| {
            for _ in 0..n {
                world.game_time += 1;
                let _ = redstone::update(world, table, &[]);
            }
        };
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let lever = table.state_with(table.find_state("minecraft:lever", &[]).unwrap(), &[("powered", "false")]).unwrap();
        let wall_on = table.find_state("minecraft:redstone_wall_torch", &[("facing", "east"), ("lit", "true")]).unwrap();
        let lamp = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        world.set_block_state(6, 70, 4, stone);
        world.set_block_state(7, 70, 4, wall_on);
        world.set_block_state(8, 70, 4, lamp);
        world.set_block_state(7, 71, 4, lamp);
        world.set_block_state(5, 70, 4, lever);
        let _ = redstone::update(&mut world, &table, &[(7, 70, 4)]);
        assert!(lit(&world, [7, 70, 4]));
        // FACING (east) gets no signal; the lamp above does.
        assert!(!lit(&world, [8, 70, 4]));
        assert!(lit(&world, [7, 71, 4]));
        let _ = redstone::click(&mut world, &table, [5, 70, 4]);
        let _ = redstone::update(&mut world, &table, &[(5, 70, 4)]);
        tick(&mut world, 2);
        assert!(!lit(&world, [7, 70, 4]));
        assert!(!lit(&world, [7, 71, 4]));
        let _ = redstone::click(&mut world, &table, [5, 70, 4]);
        let _ = redstone::update(&mut world, &table, &[(5, 70, 4)]);
        tick(&mut world, 2);
        assert!(lit(&world, [7, 70, 4]));
        assert!(lit(&world, [7, 71, 4]));
        assert_eq!(local_block_drop("minecraft:redstone_wall_torch"), Some("minecraft:redstone_torch"));
        assert_eq!(local_block_hardness("minecraft:redstone_torch"), 0.0);
        assert_eq!(local_block_hardness("minecraft:redstone_wall_torch"), 0.0);
        assert_eq!(prop(&world, [7, 70, 4], "facing").as_deref(), Some("east"));
    }

    #[test]
    fn local_daylight_detector_follows_time_weather_and_inversion() {
        let (table, mut world, _solids) = beacon_test_world();
        let clear = LocalWeatherSave::default();
        let detector = table.find_state("minecraft:daylight_detector", &[("inverted", "false")]).unwrap();
        let inverted_state = table.find_state("minecraft:daylight_detector", &[("inverted", "true")]).unwrap();
        let lamp_off = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let lamp_on = table.find_state("minecraft:redstone_lamp", &[("lit", "true")]).unwrap();
        let pos = [4, 70, 4];
        let lamp = [5, 70, 4];
        assert!(world.set_block_state(pos[0], pos[1], pos[2], detector));
        assert!(world.set_block_state(lamp[0], lamp[1], lamp[2], lamp_off));
        // beacon_test_world 的 0,0 区块没有天空光段，light_at 回退为 15。
        assert_eq!(world.light_at(pos[0], pos[1], pos[2]).0, 15);
        assert!(local_refresh_daylight(&mut world, &table, pos, 6000.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied(), Some(15));
        let _ = redstone::update(&mut world, &table, &[(4, 70, 4)]);
        assert_eq!(world.block_state(lamp[0], lamp[1], lamp[2]), lamp_on);
        // 22:00 之后有效天空亮度低于太阳角要求，输出 0 并熄灭红石灯。
        assert!(local_refresh_daylight(&mut world, &table, pos, 19000.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied().unwrap_or(0), 0);
        let _ = redstone::update(&mut world, &table, &[(4, 70, 4)]);
        assert_eq!(world.block_state(lamp[0], lamp[1], lamp[2]), lamp_off);
        // 13:00 左右傍晚的太阳角让 4 级亮度降到 2。
        assert!(local_refresh_daylight(&mut world, &table, pos, 13000.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied(), Some(2));
        let _ = redstone::update(&mut world, &table, &[(4, 70, 4)]);
        assert_eq!(world.block_state(lamp[0], lamp[1], lamp[2]), lamp_on);
        // 雨天在正午把 15 级降到 12 级，灯仍然亮着。
        let rain = LocalWeatherSave { rain: 1.0, ..LocalWeatherSave::default() };
        assert!(local_refresh_daylight(&mut world, &table, pos, 6000.0, &rain));
        assert_eq!(world.daylight_power.get(&pos).copied(), Some(12));
        // 点击切换反转：26.4 的 updateSignalStrength 用 15 - target，不乘太阳角。
        assert_eq!(redstone::click(&mut world, &table, pos), Some(redstone::Click::Daylight { inverted: true }));
        assert_eq!(world.block_state(pos[0], pos[1], pos[2]), inverted_state);
        assert!(local_refresh_daylight(&mut world, &table, pos, 6000.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied().unwrap_or(0), 0);
        let _ = redstone::update(&mut world, &table, &[(4, 70, 4)]);
        assert_eq!(world.block_state(lamp[0], lamp[1], lamp[2]), lamp_off);
        assert!(local_refresh_daylight(&mut world, &table, pos, 13670.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied(), Some(11));
        let _ = redstone::update(&mut world, &table, &[(4, 70, 4)]);
        assert_eq!(world.block_state(lamp[0], lamp[1], lamp[2]), lamp_on);
        assert_eq!(redstone::click(&mut world, &table, pos), Some(redstone::Click::Daylight { inverted: false }));
        assert!(local_refresh_daylight(&mut world, &table, pos, 6000.0, &clear));
        assert_eq!(world.daylight_power.get(&pos).copied(), Some(15));
        // 非探测器位置不会写入信号表。
        assert!(!local_refresh_daylight(&mut world, &table, lamp, 6000.0, &clear));
        assert!(!world.daylight_power.contains_key(&lamp));
    }

    #[test]
    #[test]
    fn local_sun_burn_window_magic_and_fire_ticks_follow_26_4() {
        assert!(local_sun_burn_window(0.0));
        assert!(local_sun_burn_window(12_541.9));
        assert!(!local_sun_burn_window(12_542.0));
        assert!(!local_sun_burn_window(18_000.0));
        assert!(!local_sun_burn_window(23_459.0));
        assert!(local_sun_burn_window(23_460.0));
        assert!(local_sun_burn_window(23_999.0));
        assert!(local_sun_burn_window(24_000.0));
        assert!(!local_sun_burn_window(42_000.0));
        assert!(local_sun_burn_window(f64::NAN));
        let id = |name: &str| xycl_game::builtin::entity_type_id(name).unwrap() as i32;
        for name in ["skeleton", "stray", "wither_skeleton", "bogged", "zombie", "zombie_horse", "zombie_villager", "drowned", "zombie_nautilus", "frostbite", "phantom"] {
            assert!(xycl_game::mobs::burns_in_daylight(id(&format!("minecraft:{name}"))), "{name}");
        }
        for name in ["parched", "husk", "creeper", "spider", "pig", "skeleton_horse"] {
            assert!(!xycl_game::mobs::burns_in_daylight(id(&format!("minecraft:{name}"))), "{name}");
        }
        assert!((local_brightness_magic(15) - 1.0).abs() < 1e-6);
        assert_eq!(local_brightness_magic(0), 0.0);
        let v = 8.0f32 / 15.0;
        assert!((local_brightness_magic(8) - v / (4.0 - 3.0 * v)).abs() < 1e-6);
        assert_eq!(local_brightness_magic(99), local_brightness_magic(15));
        assert!(local_sun_burn_roll(1.0, 0.0399));
        assert!(!local_sun_burn_roll(1.0, 0.05));
        assert!(!local_sun_burn_roll(0.5, 0.0));
        assert!(!local_sun_burn_roll(0.4, 0.0));
        let mut fire = 0;
        local_ignite_mob_fire(&mut fire, 160);
        assert_eq!(fire, 160);
        local_ignite_mob_fire(&mut fire, 40);
        assert_eq!(fire, 160);
        let mut ticks = 0;
        let mut hits = 0;
        let mut remaining = fire;
        while remaining > 0 {
            ticks += 1;
            if local_mob_fire_tick(&mut remaining, false) { hits += 1; }
        }
        assert_eq!((ticks, hits), (160, 8));
        // 岩浆中不受伤但仍消耗火焰刻。
        let mut lava = 20;
        assert!(!local_mob_fire_tick(&mut lava, true));
        assert_eq!(lava, 19);
        let mut air = 20;
        assert!(local_mob_fire_tick(&mut air, false));
        assert_eq!(air, 19);
        let mut zero = 0;
        assert!(!local_mob_fire_tick(&mut zero, false));
    }

    #[test]
    fn local_mob_sun_burn_checks_light_water_rain_and_sky() {
        let (table, mut world, _solids) = beacon_test_world();
        let clear = LocalWeatherSave::default();
        let pos = [4.0, 70.0, 4.0];
        // beacon_test_world 没有天空光段，light_at 回退 15：正午全亮燃烧，roll 0.04 不燃烧。
        assert!(local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.05));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 18_000.0, &clear, 0.0));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 12_542.0, &clear, 0.0));
        // 午夜 0 刻已在燃烧窗口内且时间线天空亮度接近满值。
        assert!(local_mob_is_sun_burning(&world, &table, pos, 0.0, &clear, 0.0));
        let rain = LocalWeatherSave { kind: 1, rain: 1.0, ..LocalWeatherSave::default() };
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &rain, 0.0));
        let thunder = LocalWeatherSave { kind: 2, rain: 1.0, thunder: 1.0, ..LocalWeatherSave::default() };
        // 雷雨正午亮度 9.199… → skyDarken 5 → raw 10 → br 约 0.333，不燃烧。
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &thunder, 0.0));
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        assert!(world.set_block_state(4, 70, 4, water));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
        let powder = table.find_state("minecraft:powder_snow", &[]).unwrap();
        assert!(world.set_block_state(4, 70, 4, powder));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
        world.set_block_state(4, 70, 4, 0);
        assert!(local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
        // 遮光：眼睛所在区段天空光为 0，不燃烧；恢复后继续燃烧。
        let section = ((71 + 64) >> 4) as usize;
        if let Some(chunk) = world.chunks.get_mut(&(0, 0)) { chunk.sky_light[section] = Some(vec![0u8; 2048]); }
        assert_eq!(world.light_at(4, 71, 4), (0, 0));
        assert!(!local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
        if let Some(chunk) = world.chunks.get_mut(&(0, 0)) { chunk.sky_light[section] = None; }
        assert!(local_mob_is_sun_burning(&world, &table, pos, 6000.0, &clear, 0.0));
    }

    #[test]
    fn local_creeper_fuse_swell_and_explosion_logic_follows_26_4() {
        // 目标在 3 格内开始膨胀；已膨胀后 7 格内且视线可达才继续。
        assert_eq!(local_creeper_swell_dir(8.99, true, 0), 1);
        assert_eq!(local_creeper_swell_dir(8.99, false, 0), -1);
        assert_eq!(local_creeper_swell_dir(9.0, true, 0), -1);
        assert_eq!(local_creeper_swell_dir(10.0, true, 5), 1);
        assert_eq!(local_creeper_swell_dir(49.0, true, 5), 1);
        assert_eq!(local_creeper_swell_dir(49.01, true, 5), -1);
        assert_eq!(local_creeper_swell_dir(10.0, false, 5), -1);
        // 30 刻引信：从 0 开始每刻 +1，第 30 刻爆炸；中途消退可回到 0。
        let mut swell = 0;
        assert_eq!(local_creeper_step(&mut swell, 1), (true, false));
        assert_eq!(swell, 1);
        for _ in 0..28 { assert_eq!(local_creeper_step(&mut swell, 1), (false, false)); }
        assert_eq!(swell, 29);
        assert_eq!(local_creeper_step(&mut swell, 1), (false, true));
        assert_eq!(swell, 30);
        // 已在最大引信时继续膨胀不再鸣响；回退到 0 后不越过 0；再次进入 3 格会重新鸣响。
        assert_eq!(local_creeper_step(&mut swell, 1), (false, true));
        for _ in 0..30 { let _ = local_creeper_step(&mut swell, -1); }
        assert_eq!(swell, 0);
        let _ = local_creeper_step(&mut swell, -1);
        assert_eq!(swell, 0);
        assert_eq!(local_creeper_step(&mut swell, 1), (true, false));
        // 爆炸伤害随距离衰减使用 power 3（最大 43，距离 6 为 0）。
        assert_eq!(local_tnt_damage(0.0, LOCAL_CREEPER_EXPLOSION_RADIUS), 43.0);
        assert_eq!(local_tnt_damage(6.0, LOCAL_CREEPER_EXPLOSION_RADIUS), 0.0);
    }
}
