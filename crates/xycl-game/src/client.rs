use crate::crypto::KeyExchange;
use crate::error::{Error, Result};
use crate::framing::Connection;
use crate::io::{Reader, Writer};
use crate::java::iv_pair;
use crate::entities::Entities;
use crate::items::{read_item_stack, ItemStack};
use crate::nbt::{read_component, read_nbt, Nbt};
use crate::player::{Player, PlayerInput};
use crate::registry::Registries;
use crate::sounds::{read_sound_entity_packet, read_sound_packet, read_stop_sound_packet, SoundEvent, StopSound};
use crate::world::{decode_light, read_chunk_data, read_light, World};
use md5::{Digest, Md5};
use std::collections::VecDeque;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

// Login protocol (26.4, protocol 778).
const CB_LOGIN_DISCONNECT: i32 = 0;
const CB_LOGIN_KEY: i32 = 1;
const CB_LOGIN_FINISHED: i32 = 2;
const CB_LOGIN_SETUP_COMPRESSION: i32 = 3;
const CB_LOGIN_CUSTOM_QUERY: i32 = 4;
const CB_LOGIN_COOKIE_REQUEST: i32 = 5;
const CB_LOGIN_APPLY_OPTIONS: i32 = 6;
const SB_LOGIN_HELLO: i32 = 0;
const SB_LOGIN_KEY: i32 = 1;
const SB_LOGIN_CUSTOM_QUERY_ANSWER: i32 = 2;
const SB_LOGIN_ACKNOWLEDGED: i32 = 3;
const SB_LOGIN_COOKIE_RESPONSE: i32 = 4;
const SB_LOGIN_OPTIONS_APPLIED: i32 = 5;

// Configuration protocol.
const CB_CFG_COOKIE_REQUEST: i32 = 0;
const CB_CFG_CUSTOM_PAYLOAD: i32 = 1;
const CB_CFG_DISCONNECT: i32 = 2;
const CB_CFG_FINISH_CONFIGURATION: i32 = 3;
const CB_CFG_KEEP_ALIVE: i32 = 4;
const CB_CFG_PING: i32 = 5;
const CB_CFG_RESET_CHAT: i32 = 6;
const CB_CFG_REGISTRY_DATA: i32 = 7;
const CB_CFG_RESOURCE_PACK_POP: i32 = 8;
const CB_CFG_RESOURCE_PACK_PUSH: i32 = 9;
const CB_CFG_POST_EFFECTS: i32 = 10;
const CB_CFG_STORE_COOKIE: i32 = 11;
const CB_CFG_TRANSFER: i32 = 12;
const CB_CFG_UPDATE_ENABLED_FEATURES: i32 = 13;
const CB_CFG_SELECT_KNOWN_PACKS: i32 = 15;
const CB_CFG_UPDATE_TAGS: i32 = 14;
const CB_CFG_CUSTOM_REPORT_DETAILS: i32 = 16;
const CB_CFG_SERVER_LINKS: i32 = 17;
const CB_CFG_CLEAR_DIALOG: i32 = 18;
const CB_CFG_SHOW_DIALOG: i32 = 19;
const CB_CFG_CODE_OF_CONDUCT: i32 = 20;
const CB_CFG_COMMANDS: i32 = 21;
const SB_CFG_CLIENT_INFORMATION: i32 = 0;
const SB_CFG_COOKIE_RESPONSE: i32 = 1;
const SB_CFG_CUSTOM_PAYLOAD: i32 = 2;
const SB_CFG_FINISH_CONFIGURATION: i32 = 3;
const SB_CFG_KEEP_ALIVE: i32 = 4;
const SB_CFG_PONG: i32 = 5;
const SB_CFG_RESOURCE_PACK: i32 = 6;
const SB_CFG_SELECT_KNOWN_PACKS: i32 = 7;
const SB_CFG_ACCEPT_CODE_OF_CONDUCT: i32 = 9;

// Play protocol (26.4).
const CB_PLAY_ADD_ENTITY: i32 = 1;
const CB_PLAY_EXPLODE: i32 = 37;
const CB_PLAY_LEVEL_EVENT: i32 = 48;
const CB_PLAY_COOLDOWN: i32 = 23;
const CB_PLAY_CHANGE_DIFFICULTY: i32 = 11;
const CB_PLAY_DELETE_CHAT: i32 = 32;
const CB_PLAY_DISGUISED_CHAT: i32 = 34;
const CB_PLAY_ADD_TRANSIENT_BLOCK: i32 = 38;
const CB_PLAY_MOVE_VEHICLE: i32 = 59;
const CB_PLAY_OPEN_BOOK: i32 = 60;
const CB_PLAY_OPEN_SIGN_EDITOR: i32 = 62;
const CB_PLAY_PONG_RESPONSE: i32 = 64;
const CB_PLAY_PLAYER_COMBAT_END: i32 = 68;
const CB_PLAY_PLAYER_COMBAT_ENTER: i32 = 69;
const CB_PLAY_PLAYER_LOOK_AT: i32 = 73;
const CB_PLAY_SERVER_DATA: i32 = 89;
const CB_PLAY_SET_CAMERA: i32 = 96;
const CB_PLAY_SET_DEFAULT_SPAWN_POSITION: i32 = 100;
const CB_PLAY_SET_ENTITY_LINK: i32 = 103;
const CB_PLAY_SET_PASSENGERS: i32 = 110;
const CB_PLAY_SET_SIMULATION_DISTANCE: i32 = 114;
const CB_PLAY_SET_TITLES_ANIMATION: i32 = 118;
const CB_PLAY_SWING_ANIMATION: i32 = 124;
const CB_PLAY_PROJECTILE_POWER: i32 = 139;
const CB_PLAY_DAMAGE_EVENT: i32 = 26;
const CB_PLAY_TRANSFER: i32 = 133;
const CB_PLAY_SET_PLAYER_TEAM: i32 = 112;
const CB_PLAY_TAKE_ITEM_ENTITY: i32 = 128;
const CB_PLAY_MERCHANT_OFFERS: i32 = 54;
const CB_PLAY_POST_EFFECTS: i32 = 84;
const CB_PLAY_TICKING_STATE: i32 = 131;
const CB_PLAY_TICKING_STEP: i32 = 132;
const CB_PLAY_SERVER_LINKS: i32 = 141;
const CB_PLAY_MOVE_MINECART_ALONG_TRACK: i32 = 57;
const CB_PLAY_COOKIE_REQUEST: i32 = 22;
const CB_PLAY_WAYPOINT: i32 = 142;
const CB_PLAY_INITIALIZE_BORDER: i32 = 45;
const CB_PLAY_SET_BORDER_CENTER: i32 = 91;
const CB_PLAY_SET_BORDER_LERP_SIZE: i32 = 92;
const CB_PLAY_SET_BORDER_SIZE: i32 = 93;
const CB_PLAY_SET_BORDER_WARNING_DELAY: i32 = 94;
const CB_PLAY_SET_BORDER_WARNING_DISTANCE: i32 = 95;
const SB_PLAY_COOKIE_RESPONSE: i32 = 21;
const CB_PLAY_HURT_ANIMATION: i32 = 44;
const CB_PLAY_PLAYER_ROTATION: i32 = 75;
const CB_PLAY_REMOVE_MOB_EFFECT: i32 = 80;
const CB_PLAY_UPDATE_ATTRIBUTES: i32 = 135;
const CB_PLAY_UPDATE_MOB_EFFECT: i32 = 136;
const CB_PLAY_ADD_ENTITY_MOTION: i32 = 2;
const CB_PLAY_ENTITY_POSITION_SYNC: i32 = 36;
const CB_PLAY_SET_ENTITY_MOTION: i32 = 104;
const CB_PLAY_REMOVE_ENTITIES: i32 = 79;
const CB_PLAY_MOVE_ENTITY_POS: i32 = 55;
const CB_PLAY_MOVE_ENTITY_POS_ROT: i32 = 56;
const CB_PLAY_MOVE_ENTITY_ROT: i32 = 58;
const CB_PLAY_ROTATE_HEAD: i32 = 86;
const CB_PLAY_ENTITY_EVENT: i32 = 35;
const CB_PLAY_SET_ENTITY_DATA: i32 = 102;
const CB_PLAY_SET_EQUIPMENT: i32 = 105;
const CB_PLAY_ANIMATE: i32 = 3;
const CB_PLAY_TELEPORT_ENTITY: i32 = 129;
const CB_PLAY_CHUNK_BATCH_FINISHED: i32 = 12;
const CB_PLAY_CHUNK_BATCH_START: i32 = 13;
const CB_PLAY_CHUNKS_BIOMES: i32 = 14;
const CB_PLAY_BLOCK_CHANGED_ACK: i32 = 5;
const CB_PLAY_LEVEL_PARTICLES: i32 = 49;
const CB_PLAY_SOUND: i32 = 120;
const CB_PLAY_SOUND_ENTITY: i32 = 119;
const CB_PLAY_STOP_SOUND: i32 = 122;
const CB_PLAY_BLOCK_DESTRUCTION: i32 = 6;
const CB_PLAY_BLOCK_UPDATE: i32 = 9;
const CB_PLAY_BLOCK_EVENT: i32 = 8;
const CB_PLAY_DISCONNECT: i32 = 33;
const CB_PLAY_FORGET_LEVEL_CHUNK: i32 = 39;
const CB_PLAY_KEEP_ALIVE: i32 = 46;
const CB_PLAY_LEVEL_CHUNK_WITH_LIGHT: i32 = 47;
const CB_PLAY_LIGHT_UPDATE: i32 = 50;
const CB_PLAY_LOGIN: i32 = 51;
const CB_PLAY_PING: i32 = 63;
const CB_PLAY_PLAYER_CHAT: i32 = 67;
const CB_PLAY_PLAYER_POSITION: i32 = 74;
const CB_PLAY_SET_EXPERIENCE: i32 = 106;
const CB_PLAY_SET_HEALTH: i32 = 107;
const CB_PLAY_SET_HELD_SLOT: i32 = 108;
const CB_PLAY_PLAYER_ABILITIES: i32 = 66;
const CB_PLAY_PLAYER_COMBAT_KILL: i32 = 70;
const CB_PLAY_RESPAWN: i32 = 85;
const CB_PLAY_GAME_EVENT: i32 = 40;
const CB_PLAY_CONTAINER_CLOSE: i32 = 18;
const CB_PLAY_CONTAINER_SET_CONTENT: i32 = 19;
const CB_PLAY_CONTAINER_SET_DATA: i32 = 20;
const CB_PLAY_CONTAINER_SET_SLOT: i32 = 21;
const CB_PLAY_OPEN_SCREEN: i32 = 61;
const SB_PLAY_CONTAINER_CLICK: i32 = 18;
const SB_PLAY_CONTAINER_CLOSE: i32 = 19;
const CB_PLAY_SET_CURSOR_ITEM: i32 = 99;
const CB_PLAY_SET_PLAYER_INVENTORY: i32 = 111;
const CB_PLAY_SYSTEM_CHAT: i32 = 125;
const CB_PLAY_CLEAR_TITLES: i32 = 15;
const CB_PLAY_SET_ACTION_BAR_TEXT: i32 = 90;
const CB_PLAY_BOSS_EVENT: i32 = 10;
const CB_PLAY_SET_SUBTITLE_TEXT: i32 = 115;
const CB_PLAY_SET_TITLE_TEXT: i32 = 117;
const CB_PLAY_SET_CHUNK_CACHE_CENTER: i32 = 97;
const CB_PLAY_SET_TIME: i32 = 116;
const CB_PLAY_SET_CHUNK_CACHE_RADIUS: i32 = 98;
const CB_PLAY_START_CONFIGURATION: i32 = 121;
const CB_PLAY_SECTION_BLOCKS_UPDATE: i32 = 87;
const CB_PLAY_PLAYER_INFO_REMOVE: i32 = 71;
const CB_PLAY_PLAYER_INFO_UPDATE: i32 = 72;
const CB_PLAY_SET_OBJECTIVE: i32 = 109;
const CB_PLAY_SET_DISPLAY_OBJECTIVE: i32 = 101;
const CB_PLAY_SET_SCORE: i32 = 113;
const CB_PLAY_RESET_SCORE: i32 = 81;
const CB_PLAY_TAB_LIST: i32 = 126;
const CB_PLAY_RESOURCE_PACK_POP: i32 = 82;
const CB_PLAY_RESOURCE_PACK_PUSH: i32 = 83;
const CB_PLAY_CUSTOM_PAYLOAD: i32 = 25;
const CB_PLAY_DEBUG_SAMPLE: i32 = 31;
const CB_PLAY_DEBUG_BLOCK_VALUE: i32 = 27;
const CB_PLAY_DEBUG_CHUNK_VALUE: i32 = 28;
const CB_PLAY_DEBUG_ENTITY_VALUE: i32 = 29;
const CB_PLAY_DEBUG_EVENT: i32 = 30;
const CB_PLAY_GAME_RULE_VALUES: i32 = 41;
const CB_PLAY_GAME_TEST_HIGHLIGHT_POS: i32 = 42;
const CB_PLAY_MOUNT_SCREEN_OPEN: i32 = 43;
const CB_PLAY_LOW_DISK_SPACE_WARNING: i32 = 52;
const CB_PLAY_RECIPE_BOOK_REMOVE: i32 = 77;
const CB_PLAY_RECIPE_BOOK_SETTINGS: i32 = 78;
const CB_PLAY_PLACE_GHOST_RECIPE: i32 = 65;
const CB_PLAY_RECIPE_BOOK_ADD: i32 = 76;
const CB_PLAY_UPDATE_RECIPES: i32 = 137;
const CB_PLAY_UPDATE_TAGS: i32 = 138;
const CB_PLAY_CUSTOM_CHAT_COMPLETIONS: i32 = 24;
const CB_PLAY_SELECT_ADVANCEMENTS_TAB: i32 = 88;
const CB_PLAY_STORE_COOKIE: i32 = 123;
const CB_PLAY_TAG_QUERY: i32 = 127;
const CB_PLAY_COMMAND_SUGGESTIONS: i32 = 16;
const CB_PLAY_TEST_INSTANCE_BLOCK_STATUS: i32 = 130;
const CB_PLAY_CUSTOM_REPORT_DETAILS: i32 = 140;
const CB_PLAY_CLEAR_DIALOG: i32 = 143;
const CB_PLAY_BLOCK_ENTITY_DATA: i32 = 7;
const CB_PLAY_AWARD_STATS: i32 = 4;
const CB_PLAY_COMMANDS: i32 = 17;
const CB_PLAY_MAP_ITEM_DATA: i32 = 53;
const CB_PLAY_SHOW_DIALOG: i32 = 144;
const CB_PLAY_UPDATE_ADVANCEMENTS: i32 = 134;
const SB_PLAY_ACCEPT_TELEPORTATION: i32 = 0;
const SB_PLAY_ATTACK: i32 = 1;
const SB_PLAY_INTERACT: i32 = 26;
const SB_PLAY_SET_CARRIED_ITEM: i32 = 54;
const SB_PLAY_CHAT_COMMAND: i32 = 7;
const SB_PLAY_CHAT: i32 = 9;
const SB_PLAY_CHUNK_BATCH_RECEIVED: i32 = 11;
const SB_PLAY_CLIENT_TICK_END: i32 = 13;
const SB_PLAY_RESOURCE_PACK: i32 = 50;
const SB_PLAY_CLIENT_COMMAND: i32 = 12;
const SB_PLAY_PLAYER_ACTION: i32 = 41;
const SB_PLAY_PUNCH: i32 = 46;
const SB_PLAY_USE_ITEM_ON: i32 = 66;
const SB_PLAY_USE_ITEM: i32 = 67;
const SB_PLAY_KEEP_ALIVE: i32 = 28;
const SB_PLAY_MOVE_PLAYER_POS_ROT: i32 = 31;
const SB_PLAY_PLAYER_INPUT: i32 = 43;
const SB_PLAY_PLAYER_LOADED: i32 = 44;
const SB_PLAY_PONG: i32 = 45;
const SB_PLAY_CONFIGURATION_ACKNOWLEDGED: i32 = 16;
const SB_PLAY_SIGN_UPDATE: i32 = 62;
const SB_PLAY_COMMAND_SUGGESTION: i32 = 15;
const SB_PLAY_CONTAINER_BUTTON_CLICK: i32 = 17;
const SB_PLAY_CONTAINER_SLOT_STATE_CHANGED: i32 = 20;
const SB_PLAY_PICK_ITEM_FROM_BLOCK: i32 = 36;
const SB_PLAY_PICK_ITEM_FROM_ENTITY: i32 = 37;
const SB_PLAY_PLACE_RECIPE: i32 = 39;
const SB_PLAY_RECIPE_BOOK_CHANGE_SETTINGS: i32 = 47;
const SB_PLAY_RECIPE_BOOK_SEEN_RECIPE: i32 = 48;
const SB_PLAY_RENAME_ITEM: i32 = 49;
const SB_PLAY_SEEN_ADVANCEMENTS: i32 = 51;
const SB_PLAY_SELECT_TRADE: i32 = 52;
const SB_PLAY_SET_BEACON: i32 = 53;
const SB_PLAY_PLAYER_COMMAND: i32 = 42;
const SB_PLAY_CUSTOM_CLICK_ACTION: i32 = 68;
const SB_PLAY_BLOCK_ENTITY_TAG_QUERY: i32 = 2;
const SB_PLAY_BUNDLE_ITEM_SELECTED: i32 = 3;
const SB_PLAY_CHANGE_DIFFICULTY: i32 = 4;
const SB_PLAY_CHANGE_GAME_MODE: i32 = 5;
const SB_PLAY_CHAT_ACK: i32 = 6;
const SB_PLAY_CLIENT_INFORMATION: i32 = 14;
const SB_PLAY_CUSTOM_PAYLOAD: i32 = 22;
const SB_PLAY_DEBUG_SUBSCRIPTION_REQUEST: i32 = 23;
const SB_PLAY_EDIT_BOOK: i32 = 24;
const SB_PLAY_ENTITY_TAG_QUERY: i32 = 25;
const SB_PLAY_JIGSAW_GENERATE: i32 = 27;
const SB_PLAY_LOCK_DIFFICULTY: i32 = 29;
const SB_PLAY_MOVE_VEHICLE: i32 = 34;
const SB_PLAY_PADDLE_BOAT: i32 = 35;
const SB_PLAY_PLAYER_ABILITIES: i32 = 40;
const SB_PLAY_SET_CREATIVE_MODE_SLOT: i32 = 57;
const SB_PLAY_SET_GAME_RULE: i32 = 58;
const SB_PLAY_SPECTATOR_ACTION: i32 = 63;
const SB_PLAY_TELEPORT_TO_ENTITY: i32 = 64;
const SB_PLAY_CHAT_COMMAND_SIGNED: i32 = 8;
const SB_PLAY_CHAT_SESSION_UPDATE: i32 = 10;
const SB_PLAY_MOVE_PLAYER_POS: i32 = 30;
const SB_PLAY_MOVE_PLAYER_ROT: i32 = 32;
const SB_PLAY_MOVE_PLAYER_STATUS_ONLY: i32 = 33;
const SB_PLAY_PING_REQUEST: i32 = 38;
const SB_PLAY_SET_COMMAND_BLOCK: i32 = 55;
const SB_PLAY_SET_COMMAND_MINECART: i32 = 56;
const SB_PLAY_SET_JIGSAW_BLOCK: i32 = 59;
const SB_PLAY_SET_STRUCTURE_BLOCK: i32 = 60;
const SB_PLAY_SET_TEST_BLOCK: i32 = 61;
const SB_PLAY_TEST_INSTANCE_BLOCK_ACTION: i32 = 65;

pub const TICK_INTERVAL: Duration = Duration::from_millis(50);

const ACTION_START_DESTROY_BLOCK: u8 = 0;
const ACTION_ABORT_DESTROY_BLOCK: u8 = 2;
const ACTION_STOP_DESTROY_BLOCK: u8 = 3;
const ACTION_DROP_ALL_ITEMS: u8 = 4;
const ACTION_DROP_ITEM: u8 = 5;
const ACTION_RELEASE_USE_ITEM: u8 = 6;

/// Result of a voxel ray cast from the player's eye.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub pos: [i32; 3],
    /// Direction 3D data value of the face that was entered:
    /// 0=down 1=up 2=north 3=south 4=west 5=east.
    pub face: u8,
    /// World-space hit location.
    pub location: [f32; 3],
    pub inside: bool,
}

/// LpVec3: 3 low bytes of a packed triple (optional VarInt scale continuation)
/// followed by the big-endian upper 32 bits of the packed buffer.
fn write_lp_vec3(w: &mut Writer, v: [f64; 3]) {
    let sanitize = |x: f64| if x.is_nan() { 0.0 } else { x.clamp(-1.7179869183e10, 1.7179869183e10) };
    let (x, y, z) = (sanitize(v[0]), sanitize(v[1]), sanitize(v[2]));
    let len = x.abs().max(y.abs()).max(z.abs());
    if len < 3.051944088384301e-5 {
        w.u8(0);
        return;
    }
    let scale = len.ceil() as i64;
    let partial = (scale & 3) != scale;
    let markers = if partial { (scale & 3) | 4 } else { scale };
    let pack = |q: f64| ((q * 0.5 + 0.5) * 32766.0).round() as i64;
    let xn = pack(x / scale as f64) << 3;
    let yn = pack(y / scale as f64) << 18;
    let zn = pack(z / scale as f64) << 33;
    let buffer = markers | xn | yn | zn;
    w.u8(buffer as u8);
    w.u8((buffer >> 8) as u8);
    w.bytes(&((buffer >> 16) as u32).to_be_bytes());
    if partial {
        w.varint((scale >> 2) as i32);
    }
}

/// Menu opened by the server (container id != 0). Item slots use the menu's own
/// raw slot numbering (container slots first, then the player inventory part).
#[derive(Debug, Clone, PartialEq)]
pub struct OpenContainer {
    pub id: i32,
    pub menu_type: i32,
    pub title: String,
    pub slots: Vec<ItemStack>,
    pub state_id: i32,
    /// Container property values from ClientboundContainerSetData (for example
    /// beacon levels/primary/secondary or lectern page). Cleared when the menu closes.
    pub properties: std::collections::HashMap<i16, i16>,
    /// Storage column count for mount screens (ClientboundMountScreenOpenPacket).
    /// Always 0 for menus opened by ClientboundOpenScreenPacket.
    pub columns: i32,
}

/// Synthetic menu type used for AbstractHorse-style mount inventories: slots 0/1
/// are saddle and body armor, followed by `columns * 3` storage slots and then
/// the 36 player inventory slots.
pub const MOUNT_MENU_HORSE: i32 = 1000;
/// Synthetic menu type used for AbstractNautilus mount inventories: slots 0/1
/// are saddle and armor, followed by the 36 player inventory slots.
pub const MOUNT_MENU_NAUTILUS: i32 = 1001;

/// Map an entity type identifier to the mount menu vanilla opens for it.
pub fn mount_menu_for_entity(name: &str) -> Option<i32> {
    match name {
        "minecraft:camel"
        | "minecraft:camel_husk"
        | "minecraft:donkey"
        | "minecraft:horse"
        | "minecraft:llama"
        | "minecraft:trader_llama"
        | "minecraft:mule"
        | "minecraft:skeleton_horse"
        | "minecraft:zombie_horse" => Some(MOUNT_MENU_HORSE),
        "minecraft:nautilus" | "minecraft:zombie_nautilus" => Some(MOUNT_MENU_NAUTILUS),
        _ => None,
    }
}

/// One boss bar as sent by ClientboundBossEventPacket.
#[derive(Debug, Clone, PartialEq)]
pub struct BossBar {
    pub id: [u8; 16],
    pub name: String,
    pub progress: f32,
    pub color: i32,
    pub overlay: i32,
}

#[derive(Clone, Copy)]
struct Mining {
    pos: [i32; 3],
    face: u8,
    started: Instant,
    stop_sent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State { Login, Configuration, Play }

struct PendingKeys { a_to_b: [u8; 16], b_to_a: [u8; 16] }

/// Player abilities as sent by the server (ClientboundPlayerAbilitiesPacket).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abilities {
    pub invulnerable: bool,
    pub flying: bool,
    pub can_fly: bool,
    pub instabuild: bool,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl Default for Abilities {
    fn default() -> Self {
        Self { invulnerable: false, flying: false, can_fly: false, instabuild: false, flying_speed: 0.05, walking_speed: 0.1 }
    }
}

/// Offline-mode UUID bytes: MD5("OfflinePlayer:" + name) with version 3 / variant 2.
pub fn offline_uuid_bytes(name: &str) -> [u8; 16] {
    let digest = Md5::digest(format!("OfflinePlayer:{name}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest);
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes
}

pub struct GameClient {
    conn: Connection,
    state: State,
    username: String,
    pending_keys: Option<PendingKeys>,
    pending_compression: i32,
    iv_server_to_client: [u8; 16],
    iv_client_to_server: [u8; 16],
    joined: bool,
    player_id: Option<i32>,
    position: Option<[f64; 3]>,
    world: World,
    entities: Entities,
    /// Last biome section buffer received per chunk (ChunkPos packed long -> raw buffer).
    chunk_biomes: std::collections::HashMap<i64, Vec<u8>>,
    dimension: Option<String>,
    chunks_received: u64,
    last_tick: Instant,
    verbose: bool,
    player: Player,
    input: PlayerInput,
    last_input: PlayerInput,
    last_sent: Option<([f64; 3], f32, f32, bool, bool)>,
    /// After a respawn the server will teleport us; ignore stale movement until its position packet arrives.
    respawn_pending: bool,
    join_server: Option<Box<dyn Fn(&str) -> std::result::Result<(), String> + Send + Sync>>,
    solid_states: Vec<bool>,
    fluid_states: Vec<u8>,
    sequence: i32,
    acked_sequence: i32,
    mining: Option<Mining>,
    mining_held: bool,
    last_hit: Option<RayHit>,
    block_updates: u64,
    uses: u64,
    blocks_destroyed: u64,
    health: f32,
    food: i32,
    saturation: f32,
    exp_progress: f32,
    exp_level: i32,
    held_slot: i32,
    chat: VecDeque<String>,
    title: Option<String>,
    subtitle: Option<String>,
    title_ticks: i32,
    action_bar: Option<String>,
    action_bar_ticks: i32,
    boss_bars: Vec<BossBar>,
    game_time: i64,
    /// Overworld clock total ticks (0 = sunrise, 6000 = noon, 18000 = midnight).
    day_time: i64,
    /// Block destruction animations reported by the server: entity id -> (pos, progress stage 0..9).
    block_destroying: std::collections::HashMap<i32, ([i32; 3], u8)>,
    /// Chest lid openness per block position, 0..1, smoothed toward `chest_targets`.
    chest_open: std::collections::HashMap<[i32; 3], f32>,
    chest_targets: std::collections::HashMap<[i32; 3], bool>,
    /// Server resource packs pushed since the last poll: (id hex, url, sha1 hash).
    pending_resource_packs: Vec<([u8; 16], String, String)>,
    particles: crate::particles::ParticleSystem,
    /// Sound events received from the server, in arrival order.
    sounds: VecDeque<SoundEvent>,
    stop_sounds: VecDeque<StopSound>,
    /// Local player mob effects: (effect name, amplifier, duration ticks, flags).
    effects: Vec<(String, i32, i32, u8)>,
    /// Active item cooldown groups: (group id, remaining ticks).
    cooldowns: Vec<(String, i32)>,
    death_message: Option<String>,
    abilities: Abilities,
    fall_flying: bool,
    firework_boost_ticks: f64,
    last_elytra_tap: Option<Instant>,
    game_mode: i32,
    is_raining: bool,
    rain_level: f32,
    thunder_level: f32,
    registries: Registries,
    /// Player inventory by normalized slot: 0..8 hotbar, 9..35 main, 36..39 armor,
    /// 40 offhand. Only non-empty stacks are stored.
    inventory: std::collections::HashMap<i32, ItemStack>,
    cursor_item: ItemStack,
    inventory_state_id: i32,
    open_container: Option<OpenContainer>,
    /// Latest villager trade list from ClientboundMerchantOffersPacket.
    merchant_offers: Option<crate::trading::MerchantOffers>,
    /// Incremented whenever the trade list (or the container it belongs to) changes.
    merchant_revision: u64,
    tab: crate::tablist::TabList,
    scoreboard: crate::scoreboard::Scoreboard,
    /// Open sign editor from the server: (block position, front side).
    sign_editor: Option<([i32; 3], bool)>,
    /// Interaction hand of an opened book editor (0 main, 1 offhand).
    open_book: Option<i32>,
    /// Server difficulty (0 peaceful .. 3 hard) and whether it is locked.
    difficulty: i32,
    difficulty_locked: bool,
    /// Whether the server currently reports the player as in combat.
    in_combat: bool,
    /// Simulation distance sent by the server.
    simulation_distance: i32,
    /// Title animation timings: (fade in, stay, fade out) in ticks.
    title_times: [i32; 3],
    /// Camera entity id override set by the server.
    camera_entity: Option<i32>,
    /// MOTD string from the server data packet.
    server_motd: String,
    /// World default spawn: (block position, yaw, pitch).
    spawn_position: Option<([i32; 3], f32, f32)>,
    /// Server-provided transient block overrides (position -> block state id).
    transient_blocks: std::collections::HashMap<[i32; 3], u32>,
    /// Scoreboard teams by name (ClientboundSetPlayerTeamPacket).
    teams: std::collections::HashMap<String, TeamInfo>,
    /// Post effect identifiers from ClientboundPostEffectsPacket.
    post_effects: Vec<String>,
    /// Feature identifiers enabled by ClientboundUpdateEnabledFeaturesPacket.
    enabled_features: Vec<String>,
    /// Server tick rate and frozen state (ClientboundTickingStatePacket).
    tick_rate: f32,
    tick_frozen: bool,
    /// Pending tick steps from ClientboundTickingStepPacket.
    tick_steps: i32,
    /// Server links (label, url) from ClientboundServerLinksPacket.
    server_links: Vec<(String, String)>,
    /// Tracked waypoints (locator bars) from ClientboundTrackedWaypointPacket.
    waypoints: std::collections::HashMap<String, Waypoint>,
    /// World border state from InitializeBorder / SetBorder* packets.
    world_border: WorldBorder,
    /// Server-requested transfer to another host (ClientboundTransferPacket).
    transfer: Option<TransferTarget>,
    /// Server brand reported through the `minecraft:brand` custom payload.
    server_brand: String,
    /// Other custom payload channels seen recently: (channel, payload length), bounded.
    custom_payloads: VecDeque<(String, usize)>,
    /// Cookies stored by ClientboundStoreCookiePacket: key -> payload.
    cookies: std::collections::HashMap<String, Vec<u8>>,
    /// Game rule values sent by the server: name -> string value.
    game_rules: std::collections::HashMap<String, String>,
    /// Low disk space warning flag (unit packet, never cleared by the protocol).
    low_disk_space: bool,
    /// GameTest highlight positions (absolute, relative).
    game_test_highlight: Option<([i32; 3], [i32; 3])>,
    /// Latest debug sample: (sample type id, values).
    debug_sample: Option<(i32, Vec<i64>)>,
    /// Latest clientbound debug value per block/chunk/entity (removed when the update has no value).
    debug_blocks: std::collections::HashMap<[i32; 3], crate::debug::DebugUpdate>,
    debug_chunks: std::collections::HashMap<(i32, i32), crate::debug::DebugUpdate>,
    debug_entities: std::collections::HashMap<i32, crate::debug::DebugUpdate>,
    /// Recent clientbound debug events, bounded to 64 entries.
    debug_events: VecDeque<crate::debug::DebugEvent>,
    debug_update_count: u64,
    debug_event_count: u64,
    /// Suggested chat/command completion entries from the server.
    chat_completions: Vec<String>,
    /// Selected advancements tab identifier.
    selected_advancement_tab: Option<String>,
    /// Last tag query response: (transaction id, optional NBT).
    tag_query: Option<(i32, Option<Nbt>)>,
    /// Test instance block status: (status text, optional size).
    test_instance_status: Option<(String, Option<[i32; 3]>)>,
    pong_time: Option<i64>,
    /// Custom report details sent by the server: key -> value.
    custom_report_details: std::collections::HashMap<String, String>,
    /// SHOW_DIALOG: the dialog currently shown with resolved buttons and input values.
    dialog_screen: Option<crate::dialog::ActiveDialog>,
    /// Incremented whenever the shown dialog, its inputs or its resolution changes.
    dialog_revision: u64,
    /// Client-side hints produced by dialog actions for the host UI.
    dialog_url: Option<String>,
    dialog_clipboard: Option<String>,
    dialog_suggestion: Option<String>,
    /// Last command suggestions response from the server.
    command_suggestions: Option<CommandSuggestions>,
    /// Incremented on every ClientboundCommandSuggestionsPacket so hosts can refresh on demand.
    command_suggestions_revision: u64,
    /// Command tree from COMMANDS (server-side Brigadier nodes).
    command_tree: Option<crate::commands::CommandTree>,
    /// Registry identifier -> tag identifier -> registry ids (UPDATE_TAGS).
    tags: std::collections::HashMap<String, std::collections::HashMap<String, Vec<i32>>>,
    /// Recipe book UI state for crafting/furnace/blast furnace/smoker (open, filtering).
    recipe_book: RecipeBookSettings,
    /// UPDATE_RECIPES: recipe property set key -> item holder ids.
    recipe_property_sets: std::collections::HashMap<String, Vec<i32>>,
    /// UPDATE_RECIPES: stonecutter selectable single-input entries.
    stonecutter_recipes: Vec<crate::recipe::SingleInputEntry>,
    /// Incremented whenever UPDATE_RECIPES replaces the recipe tables.
    stonecutter_revision: u64,
    /// RECIPE_BOOK_ADD: recipe display id -> entry (flags + display).
    recipe_book_entries: std::collections::HashMap<i32, crate::recipe::RecipeBookEntry>,
    /// Incremented whenever the unlocked recipe entry set changes (used by the UI to refresh).
    recipe_book_revision: u64,
    /// PLACE_GHOST_RECIPE: container id and display to preview.
    ghost_recipe: Option<crate::recipe::PlaceGhostRecipe>,
    /// AWARD_STATS: (stat type id, value id) -> counter value.
    stats: std::collections::HashMap<(i32, i32), i32>,
    /// MAP_ITEM_DATA: tracked filled maps by map id.
    maps: std::collections::HashMap<i32, crate::map::TrackedMap>,
    /// Incremented whenever a tracked map receives an update.
    map_revision: u64,
    /// UPDATE_ADVANCEMENTS: advancement id -> positioned definition.
    advancements: std::collections::HashMap<String, crate::advancements::PositionedAdvancement>,
    /// UPDATE_ADVANCEMENTS: advancement id -> per-criterion progress.
    advancement_progress: std::collections::HashMap<String, crate::advancements::AdvancementProgress>,
    /// UPDATE_ADVANCEMENTS: true when the server asked for advancement completion toasts.
    show_advancements: bool,
    /// Incremented whenever the advancement definitions or progress change.
    advancement_revision: u64,
}

/// RecipeBookSettings packet: (open, filtering) for crafting, furnace, blast furnace and smoker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecipeBookSettings {
    /// (open, filtering) per RecipeBookType: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
    pub categories: [(bool, bool); 4],
}

/// ClientboundCommandSuggestionsPacket: transaction id, replaced range start/length and matches.
#[derive(Clone, Debug, Default)]
pub struct CommandSuggestions {
    pub id: i32,
    pub start: i32,
    pub length: i32,
    pub entries: Vec<(String, Option<String>)>,
}

/// Where the server asked the client to reconnect (Transfer packet).
#[derive(Clone, Debug)]
pub struct TransferTarget {
    pub host: String,
    pub port: i32,
    pub properties: Vec<(String, String)>,
}

/// Client-side world border (center, size, lerp and warning settings).
#[derive(Clone, Debug)]
pub struct WorldBorder {
    pub center_x: f64,
    pub center_z: f64,
    /// Size at the start of the current lerp (or the static size).
    pub size: f64,
    pub to_size: f64,
    lerp_start: Option<Instant>,
    lerp_duration_ms: i64,
    pub absolute_max: i32,
    pub warning_blocks: i32,
    pub warning_time: i32,
}
impl Default for WorldBorder {
    fn default() -> Self {
        WorldBorder { center_x: 0.0, center_z: 0.0, size: 59999968.0, to_size: 59999968.0, lerp_start: None, lerp_duration_ms: 0, absolute_max: 29999984, warning_blocks: 5, warning_time: 15 }
    }
}
impl WorldBorder {
    /// Size in blocks at `now`, interpolating an in-progress lerp linearly.
    pub fn current_size(&self, now: Instant) -> f64 {
        match self.lerp_start {
            Some(start) if self.lerp_duration_ms > 0 => {
                let p = ((now.duration_since(start).as_millis() as f64) / self.lerp_duration_ms as f64).clamp(0.0, 1.0);
                self.size + (self.to_size - self.size) * p
            }
            _ => self.size,
        }
    }
    fn set_lerp(&mut self, old_size: f64, new_size: f64, lerp_ms: i64) {
        self.size = old_size;
        self.to_size = new_size;
        self.lerp_start = Some(Instant::now());
        self.lerp_duration_ms = lerp_ms;
    }
}

/// A tracked waypoint (ClientboundTrackedWaypointPacket / TrackedWaypoint).
#[derive(Clone, Debug, Default)]
pub struct Waypoint {
    /// Identifier: UUID hex or namespaced string key.
    pub id: String,
    /// Icon style identifier (Waypoint.Icon style).
    pub style: String,
    /// Optional RGB color from Waypoint.Icon.
    pub color: Option<i32>,
    /// 0 EMPTY, 1 VEC3I, 2 CHUNK, 3 AZIMUTH.
    pub kind: u8,
    /// VEC3I block position, or CHUNK (x, 0, z).
    pub pos: [i32; 3],
    /// AZIMUTH angle in degrees.
    pub angle: f32,
}

/// UPDATE_TAGS: registry id -> tag id -> list of registry ids.
fn decode_update_tags(r: &mut Reader<'_>) -> Result<Vec<(String, std::collections::HashMap<String, Vec<i32>>)>> {
    let registry_count = r.read_varint()?;
    if !(0..=4096).contains(&registry_count) {
        return Err(Error::Protocol(format!("bad tag registry count {registry_count}")));
    }
    let mut out = Vec::with_capacity(registry_count as usize);
    for _ in 0..registry_count {
        let registry = r.read_utf(32767)?;
        let tag_count = r.read_varint()?;
        if !(0..=65536).contains(&tag_count) {
            return Err(Error::Protocol(format!("bad tag count {tag_count} for {registry}")));
        }
        let mut tags = std::collections::HashMap::with_capacity(tag_count as usize);
        for _ in 0..tag_count {
            let tag = r.read_utf(32767)?;
            let id_count = r.read_varint()?;
            if !(0..=1_048_576).contains(&id_count) {
                return Err(Error::Protocol(format!("bad tag value count {id_count} for {registry}/{tag}")));
            }
            let mut ids = Vec::with_capacity(id_count as usize);
            for _ in 0..id_count {
                ids.push(r.read_varint()?);
            }
            tags.insert(tag, ids);
        }
        out.push((registry, tags));
    }
    Ok(out)
}

/// ChunksBiomes packet: (ChunkPos packed long, raw biome PalettedContainer buffer) list.
fn decode_chunk_biomes(r: &mut Reader<'_>) -> Result<Vec<(i64, Vec<u8>)>> {
    let count = r.read_varint()?;
    if !(0..=4096).contains(&count) {
        return Err(Error::Protocol(format!("bad chunk biome count {count}")));
    }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let pos = r.read_i64()?;
        let data = r.read_byte_array(0x200000)?;
        out.push((pos, data));
    }
    Ok(out)
}

/// ClientboundTransferPacket: host (UTF), port (VarInt), properties map<string,string>.
fn decode_transfer(r: &mut Reader<'_>) -> Result<TransferTarget> {
    let host = r.read_utf(32767)?;
    let port = r.read_varint()?;
    let count = r.read_varint()?;
    if !(0..=256).contains(&count) {
        return Err(Error::Protocol(format!("bad transfer property count {count}")));
    }
    let mut properties = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let k = r.read_utf(32767)?;
        let v = r.read_utf(32767)?;
        properties.push((k, v));
    }
    Ok(TransferTarget { host, port, properties })
}

/// ClientboundStoreCookiePacket: Identifier key + byte array (max 5120).
fn decode_store_cookie(r: &mut Reader<'_>) -> Result<(String, Vec<u8>)> {
    let key = r.read_utf(32767)?;
    let payload = r.read_byte_array(5120)?;
    Ok((key, payload))
}

/// ServerboundCookieResponsePacket body: key followed by an optional byte array (max 5120).
fn encode_cookie_response(cookies: &std::collections::HashMap<String, Vec<u8>>, key: &str) -> Vec<u8> {
    let mut w = Writer::new();
    w.utf(key);
    match cookies.get(key) {
        Some(payload) if payload.len() <= 5120 => {
            w.bool(true);
            w.varint(payload.len() as i32);
            w.bytes(payload);
        }
        _ => w.bool(false),
    }
    w.into_vec()
}

/// ClientboundGameRuleValuesPacket: map<ResourceKey<GameRule>, String>.
fn decode_game_rules(r: &mut Reader<'_>) -> Result<Vec<(String, String)>> {
    let count = r.read_varint()?;
    if !(0..=1024).contains(&count) { return Err(Error::Protocol(format!("bad game rule count {count}"))); }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name = r.read_utf(32767)?;
        let value = r.read_utf(32767)?;
        out.push((name, value));
    }
    Ok(out)
}

/// ClientboundMountScreenOpenPacket: container id (VarInt), inventory columns (VarInt), entity id (int).
fn decode_mount_open(r: &mut Reader<'_>) -> Result<(i32, i32, i32)> {
    Ok((r.read_varint()?, r.read_varint()?, r.read_i32()?))
}

/// ClientboundDebugSamplePacket: long array + RemoteDebugSampleType enum (VarInt).
fn decode_debug_sample(r: &mut Reader<'_>) -> Result<(i32, Vec<i64>)> {
    let count = r.read_varint()?;
    if !(0..=2048).contains(&count) { return Err(Error::Protocol(format!("bad debug sample size {count}"))); }
    let mut values = Vec::with_capacity(count as usize);
    for _ in 0..count { values.push(r.read_i64()?); }
    let kind = r.read_varint()?;
    Ok((kind, values))
}

/// ClientboundCustomChatCompletionsPacket: action enum (VarInt) + list of strings.
fn decode_chat_completions(r: &mut Reader<'_>) -> Result<(i32, Vec<String>)> {
    let action = r.read_varint()?;
    let count = r.read_varint()?;
    if !(0..=8192).contains(&count) { return Err(Error::Protocol(format!("bad chat completion count {count}"))); }
    let mut names = Vec::with_capacity(count as usize);
    for _ in 0..count { names.push(r.read_utf(4096)?); }
    Ok((action, names))
}

/// ClientboundCommandSuggestionsPacket: id, start, length, list<(utf text, optional Component tooltip)>.
fn decode_command_suggestions(r: &mut Reader<'_>) -> Result<CommandSuggestions> {
    let id = r.read_varint()?;
    let start = r.read_varint()?;
    let length = r.read_varint()?;
    let count = r.read_varint()?;
    if !(0..=4096).contains(&count) { return Err(Error::Protocol(format!("bad suggestion count {count}"))); }
    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let text = r.read_utf(1024)?;
        let tooltip = if r.read_bool()? { Some(read_component(r)?) } else { None };
        entries.push((text, tooltip));
    }
    Ok(CommandSuggestions { id, start, length, entries })
}

/// ClientboundTestInstanceBlockStatus: Component + optional Vec3i size.
fn decode_test_instance_status(r: &mut Reader<'_>) -> Result<(String, Option<[i32; 3]>)> {
    let status = read_component(r)?;
    let size = if r.read_bool()? { Some([r.read_varint()?, r.read_varint()?, r.read_varint()?]) } else { None };
    Ok((status, size))
}

/// ClientboundCustomReportDetailsPacket: map<string(128), string(4096)>, max 32 entries.
fn decode_custom_report_details(r: &mut Reader<'_>) -> Result<Vec<(String, String)>> {
    let count = r.read_varint()?;
    if !(0..=32).contains(&count) { return Err(Error::Protocol(format!("bad report detail count {count}"))); }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let key = r.read_utf(128)?;
        let value = r.read_utf(4096)?;
        out.push((key, value));
    }
    Ok(out)
}

/// ClientboundPostEffectsPacket: list of post effect identifiers.
fn decode_post_effects(r: &mut Reader<'_>) -> Result<Vec<String>> {
    let count = r.read_varint()?;
    if !(0..=256).contains(&count) { return Err(Error::Protocol(format!("bad post effect count {count}"))); }
    let mut list = Vec::with_capacity(count as usize);
    for _ in 0..count { list.push(r.read_utf(32767)?); }
    Ok(list)
}

/// ClientboundUpdateEnabledFeaturesPacket: list of feature identifiers.
fn decode_enabled_features(r: &mut Reader<'_>) -> Result<Vec<String>> {
    let count = r.read_varint()?;
    if !(0..=4096).contains(&count) {
        return Err(Error::Protocol(format!("bad enabled feature count {count}")));
    }
    let mut features = Vec::with_capacity(count as usize);
    for _ in 0..count { features.push(r.read_utf(32767)?); }
    Ok(features)
}

/// ClientboundServerLinksPacket: (known type label or component text, url) entries.
fn decode_server_links(r: &mut Reader<'_>) -> Result<Vec<(String, String)>> {
    const KNOWN: [&str; 10] = ["report_bug", "community_guidelines", "support", "status", "feedback", "community", "website", "forums", "news", "announcements"];
    let count = r.read_varint()?;
    if !(0..=256).contains(&count) { return Err(Error::Protocol(format!("bad server link count {count}"))); }
    let mut links = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let label = if r.read_bool()? {
            let id = r.read_varint()?;
            KNOWN.get(id.max(0) as usize).copied().unwrap_or("unknown").to_string()
        } else { read_component(r)? };
        let url = r.read_utf(32767)?;
        links.push((label, url));
    }
    Ok(links)
}

/// Decodes a ClientboundTrackedWaypointPacket payload (operation + TrackedWaypoint)
/// into (operation, identifier key, waypoint).
fn decode_waypoint(r: &mut Reader<'_>) -> Result<(u8, String, Waypoint)> {
    let op = r.read_u8()?;
    let id = if r.read_bool()? {
        format!("uuid:{}", r.read_uuid()?.iter().map(|b| format!("{b:02x}")).collect::<String>())
    } else {
        format!("id:{}", r.read_utf(32767)?)
    };
    let style = r.read_utf(32767)?;
    let color = if r.read_bool()? { Some(r.read_i32()?) } else { None };
    let kind = r.read_u8()?;
    let mut wp = Waypoint { id: id.clone(), style, color, kind, pos: [0; 3], angle: 0.0 };
    match kind {
        0 => {}
        1 => wp.pos = [r.read_varint()?, r.read_varint()?, r.read_varint()?],
        2 => { wp.pos[0] = r.read_varint()?; wp.pos[2] = r.read_varint()?; }
        3 => wp.angle = r.read_f32()?,
        other => return Err(Error::Protocol(format!("waypoint type {other}"))),
    }
    Ok((op, id, wp))
}

/// A scoreboard team as sent by ClientboundSetPlayerTeamPacket method 0/2.
#[derive(Clone, Debug, Default)]
pub struct TeamInfo {
    pub name: String,
    pub display_name: String,
    pub prefix: String,
    pub suffix: String,
    /// TeamColor enum id 0..15, or None for no color.
    pub color: Option<i32>,
    /// Option flags byte (bit 0 friendly fire, bit 1 see friendly invisibles).
    pub options: u8,
    pub players: Vec<String>,
}

impl GameClient {
    /// Connect to a Minecraft server and complete login + configuration.
    pub fn connect(addr: &str, username: &str, timeout: Duration) -> Result<Self> {
        Self::connect_with_join(addr, username, timeout, None)
    }

    /// Like [`GameClient::connect`], with an optional callback that receives the
    /// 40-char joinServer digest for online-mode servers and must authenticate
    /// the session (POST /session/minecraft/join) before returning `Ok(())`.
    pub fn connect_with_join(
        addr: &str,
        username: &str,
        timeout: Duration,
        join_server: Option<Box<dyn Fn(&str) -> std::result::Result<(), String> + Send + Sync>>,
    ) -> Result<Self> {
        if username.is_empty() || username.chars().count() > 16 {
            return Err(Error::Protocol("username must be 1..=16 characters".into()));
        }
        let addrs: Vec<SocketAddr> = addr.to_socket_addrs()?.collect();
        let mut stream: Option<TcpStream> = None;
        let mut last_err: Option<std::io::Error> = None;
        for a in &addrs {
            match TcpStream::connect_timeout(a, timeout) {
                Ok(s) => { stream = Some(s); break; }
                Err(e) => last_err = Some(e),
            }
        }
        let stream = match stream {
            Some(s) => s,
            None => return Err(match last_err { Some(e) => Error::Io(e), None => Error::Protocol(format!("cannot resolve {addr}")) }),
        };
        let mut c = Self {
            conn: Connection::new(stream)?,
            state: State::Login,
            username: username.to_string(),
            pending_keys: None,
            pending_compression: -1,
            iv_server_to_client: [0u8; 16],
            iv_client_to_server: [0u8; 16],
            joined: false,
            player_id: None,
            position: None,
            world: World::default(),
            entities: Entities::default(),
            chunk_biomes: std::collections::HashMap::new(),
            dimension: None,
            chunks_received: 0,
            last_tick: Instant::now(),
            verbose: std::env::var_os("XYCL_DEBUG").is_some(),
            player: Player::default(),
            input: PlayerInput::default(),
            last_input: PlayerInput::default(),
            last_sent: None,
            respawn_pending: false,
            join_server,
            solid_states: Vec::new(),
            fluid_states: Vec::new(),
            sequence: 0,
            acked_sequence: 0,
            mining: None,
            mining_held: false,
            last_hit: None,
            block_updates: 0,
            uses: 0,
            blocks_destroyed: 0,
            health: 20.0,
            food: 20,
            saturation: 0.0,
            exp_progress: 0.0,
            exp_level: 0,
            held_slot: 0,
            chat: VecDeque::new(),
            title: None,
            subtitle: None,
            title_ticks: 0,
            action_bar: None,
            action_bar_ticks: 0,
            boss_bars: Vec::new(),
            game_time: 0,
            day_time: 6000,
            block_destroying: std::collections::HashMap::new(),
            chest_open: std::collections::HashMap::new(),
            chest_targets: std::collections::HashMap::new(),
        pending_resource_packs: Vec::new(),
            death_message: None,
            abilities: Abilities::default(),
            fall_flying: false,
            firework_boost_ticks: 0.0,
            last_elytra_tap: None,
            game_mode: 0,
            is_raining: false,
            rain_level: 0.0,
            thunder_level: 0.0,
            registries: Registries::default(),
            inventory: std::collections::HashMap::new(),
            cursor_item: ItemStack::default(),
            inventory_state_id: 0,
            open_container: None,
            merchant_offers: None,
            merchant_revision: 0,
            tab: Default::default(),
            scoreboard: Default::default(),
            sign_editor: None,
            open_book: None,
            difficulty: 2,
            difficulty_locked: false,
            in_combat: false,
            simulation_distance: 10,
            title_times: [20, 60, 20],
            camera_entity: None,
            server_motd: String::new(),
            spawn_position: None,
            transient_blocks: std::collections::HashMap::new(),
        teams: std::collections::HashMap::new(),
        post_effects: Vec::new(),
        enabled_features: Vec::new(),
        tick_rate: 20.0,
        tick_frozen: false,
        tick_steps: 0,
        server_links: Vec::new(),
            waypoints: std::collections::HashMap::new(),
            world_border: WorldBorder::default(),
        transfer: None,
            server_brand: String::new(),
            custom_payloads: VecDeque::new(),
            cookies: std::collections::HashMap::new(),
            game_rules: std::collections::HashMap::new(),
            low_disk_space: false,
            game_test_highlight: None,
            debug_sample: None,
            debug_blocks: std::collections::HashMap::new(),
            debug_chunks: std::collections::HashMap::new(),
            debug_entities: std::collections::HashMap::new(),
            debug_events: VecDeque::new(),
            debug_update_count: 0,
            debug_event_count: 0,
            chat_completions: Vec::new(),
            selected_advancement_tab: None,
            tag_query: None,
            test_instance_status: None,
            pong_time: None,
            custom_report_details: std::collections::HashMap::new(),
            dialog_screen: None,
            dialog_revision: 0,
            dialog_url: None,
            dialog_clipboard: None,
            dialog_suggestion: None,
            command_suggestions: None,
            command_suggestions_revision: 0,
            command_tree: None,
            tags: std::collections::HashMap::new(),
            recipe_book: RecipeBookSettings::default(),
            recipe_property_sets: std::collections::HashMap::new(),
            stonecutter_recipes: Vec::new(),
            stonecutter_revision: 0,
        recipe_book_entries: std::collections::HashMap::new(),
        recipe_book_revision: 0,
        ghost_recipe: None,
            stats: std::collections::HashMap::new(),
        maps: std::collections::HashMap::new(),
        map_revision: 0,
            advancements: std::collections::HashMap::new(),
            advancement_progress: std::collections::HashMap::new(),
            show_advancements: false,
            advancement_revision: 0,
            particles: crate::particles::ParticleSystem::new(),
            sounds: VecDeque::new(),
            stop_sounds: VecDeque::new(),
            effects: Vec::new(),
            cooldowns: Vec::new(),
        };
        let (host, port) = split_host_port(addr);
        c.send_handshake(&host, port)?;
        c.send_login_hello()?;
        let deadline = Instant::now() + timeout;
        c.pump(deadline, &|c| c.joined, false)?;
        Ok(c)
    }

    pub fn set_verbose(&mut self, verbose: bool) { self.verbose = verbose; }
    pub fn is_play(&self) -> bool { self.state == State::Play }
    pub fn player_id(&self) -> Option<i32> { self.player_id }
    pub fn position(&self) -> Option<[f64; 3]> { self.position }
    pub fn world(&self) -> &World { &self.world }

    /// Mutable access to the world (used to flag chunks for remeshing, e.g. after an asset reload).
    pub fn world_mut(&mut self) -> &mut World { &mut self.world }

    /// Take the set of chunks whose geometry needs to be rebuilt (block edits, new chunks, light).
    pub fn drain_dirty_chunks(&mut self) -> Vec<(i32, i32)> { self.world.take_dirty() }

    /// Remote entities currently tracked (excluding the local player).
    pub fn entities(&self) -> &std::collections::HashMap<i32, crate::entities::Entity> { &self.entities.map }
    /// Ease remote entity positions/rotations toward their last server targets (call once per frame).
    pub fn smooth_entities(&mut self, dt: f64) { self.entities.smooth(dt); }
    pub fn dimension(&self) -> Option<&str> { self.dimension.as_deref() }
    pub fn chunks_received(&self) -> u64 { self.chunks_received }
    pub fn player(&self) -> &Player { &self.player }
    /// Openness (0..1) of a chest lid at the given block position.
    pub fn chest_open_amount(&self, x: i32, y: i32, z: i32) -> f32 {
        self.chest_open.get(&[x, y, z]).copied().unwrap_or(0.0)
    }
    pub fn look(&self) -> (f32, f32) { (self.player.yaw, self.player.pitch) }
    pub fn set_look(&mut self, yaw: f32, pitch: f32) {
        self.player.yaw = yaw;
        self.player.pitch = pitch.clamp(-90.0, 90.0);
    }
    pub fn set_input(&mut self, input: PlayerInput) { self.input = input; }

    pub fn last_hit(&self) -> Option<RayHit> { self.last_hit }
    pub fn block_updates(&self) -> u64 { self.block_updates }
    pub fn uses(&self) -> u64 { self.uses }
    pub fn blocks_destroyed(&self) -> u64 { self.blocks_destroyed }
    pub fn acked_sequence(&self) -> i32 { self.acked_sequence }
    pub fn mining_target(&self) -> Option<[i32; 3]> { self.mining.map(|m| m.pos) }

    /// Current mining progress as (block pos, crack stage 0..9).
    pub fn mining_progress(&self) -> Option<([i32; 3], u8)> {
        self.mining.map(|m| {
            let p = (m.started.elapsed().as_secs_f32() / 0.65).min(0.999);
            (m.pos, (p * 10.0) as u8)
        })
    }

    /// Crack overlays to draw: server-reported block destruction plus our own mining.
    pub fn particles(&self) -> &crate::particles::ParticleSystem { &self.particles }
    /// Local player mob effects: (name, amplifier, duration ticks, flags).
    pub fn effects(&self) -> &[(String, i32, i32, u8)] { &self.effects }
    /// Active item cooldown groups: (group id, remaining ticks).
    pub fn cooldowns(&self) -> &[(String, i32)] { &self.cooldowns }
    /// Pending sign editor, if the server asked us to edit a sign.
    pub fn sign_editor(&self) -> Option<([i32; 3], bool)> { self.sign_editor }
    /// Interaction hand of an opened book editor.
    pub fn open_book(&self) -> Option<i32> { self.open_book }
    /// Server difficulty (0..3) and lock flag.
    pub fn difficulty(&self) -> (i32, bool) { (self.difficulty, self.difficulty_locked) }
    pub fn in_combat(&self) -> bool { self.in_combat }
    pub fn simulation_distance(&self) -> i32 { self.simulation_distance }
    pub fn title_times(&self) -> [i32; 3] { self.title_times }
    pub fn camera_entity(&self) -> Option<i32> { self.camera_entity }
    pub fn server_motd(&self) -> &str { &self.server_motd }
    pub fn spawn_position(&self) -> Option<([i32; 3], f32, f32)> { self.spawn_position }
    pub fn transient_blocks(&self) -> &std::collections::HashMap<[i32; 3], u32> { &self.transient_blocks }

    /// Take the buffered sound events received since the last call.
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> { self.sounds.drain(..).collect() }

    /// Take the buffered stop-sound requests received since the last call.
    pub fn take_stop_sounds(&mut self) -> Vec<StopSound> { self.stop_sounds.drain(..).collect() }

    pub fn active_cracks(&self) -> Vec<([i32; 3], u8)> {
        let mut out: Vec<([i32; 3], u8)> = self.block_destroying.values().copied().collect();
        if let Some(hit) = self.mining_progress() { out.push(hit); }
        out
    }
    pub fn health(&self) -> f32 { self.health }
    pub fn food(&self) -> i32 { self.food }
    pub fn saturation(&self) -> f32 { self.saturation }
    pub fn experience(&self) -> (f32, i32) { (self.exp_progress, self.exp_level) }
    pub fn held_slot(&self) -> i32 { self.held_slot }
    pub fn game_time(&self) -> i64 { self.game_time }
    pub fn day_time(&self) -> i64 { self.day_time }
    pub fn chat(&self) -> &VecDeque<String> { &self.chat }
    /// Current title and subtitle text (empty when nothing is shown).
    pub fn title(&self) -> (&str, &str) {
        (self.title.as_deref().unwrap_or(""), self.subtitle.as_deref().unwrap_or(""))
    }
    pub fn action_bar(&self) -> &str { self.action_bar.as_deref().unwrap_or("") }
    /// Active boss bars in insertion order (server-sent, max 4 kept).
pub fn boss_bars(&self) -> &[BossBar] { &self.boss_bars }
    pub fn tab_list(&self) -> &crate::tablist::TabList { &self.tab }
    pub fn scoreboard(&self) -> &crate::scoreboard::Scoreboard { &self.scoreboard }
    pub fn teams(&self) -> &std::collections::HashMap<String, TeamInfo> { &self.teams }
    pub fn post_effects(&self) -> &[String] { &self.post_effects }
    pub fn tick_frozen(&self) -> bool { self.tick_frozen }
    pub fn tick_rate(&self) -> f32 { self.tick_rate }
    pub fn tick_steps(&self) -> i32 { self.tick_steps }
    pub fn server_links(&self) -> &[(String, String)] { &self.server_links }
    pub fn waypoints(&self) -> &std::collections::HashMap<String, Waypoint> { &self.waypoints }
    pub fn world_border(&self) -> &WorldBorder { &self.world_border }
    pub fn chunk_biomes(&self) -> &std::collections::HashMap<i64, Vec<u8>> { &self.chunk_biomes }

    /// Take a pending server transfer request, if one arrived.
    pub fn take_transfer(&mut self) -> Option<TransferTarget> { self.transfer.take() }
    pub fn server_brand(&self) -> &str { &self.server_brand }
    pub fn custom_payloads(&self) -> &VecDeque<(String, usize)> { &self.custom_payloads }
    pub fn cookies(&self) -> &std::collections::HashMap<String, Vec<u8>> { &self.cookies }
    pub fn game_rules(&self) -> &std::collections::HashMap<String, String> { &self.game_rules }
    pub fn low_disk_space(&self) -> bool { self.low_disk_space }
    pub fn game_test_highlight(&self) -> Option<([i32; 3], [i32; 3])> { self.game_test_highlight }
    pub fn debug_sample(&self) -> Option<&(i32, Vec<i64>)> { self.debug_sample.as_ref() }
    pub fn debug_blocks(&self) -> &std::collections::HashMap<[i32; 3], crate::debug::DebugUpdate> { &self.debug_blocks }
    pub fn debug_chunks(&self) -> &std::collections::HashMap<(i32, i32), crate::debug::DebugUpdate> { &self.debug_chunks }
    pub fn debug_entities(&self) -> &std::collections::HashMap<i32, crate::debug::DebugUpdate> { &self.debug_entities }
    pub fn debug_events(&self) -> &VecDeque<crate::debug::DebugEvent> { &self.debug_events }
    pub fn debug_update_count(&self) -> u64 { self.debug_update_count }
    pub fn debug_event_count(&self) -> u64 { self.debug_event_count }
    pub fn chat_completions(&self) -> &[String] { &self.chat_completions }
    pub fn selected_advancement_tab(&self) -> Option<&str> { self.selected_advancement_tab.as_deref() }
    pub fn tag_query(&self) -> Option<&(i32, Option<Nbt>)> { self.tag_query.as_ref() }
    pub fn test_instance_status(&self) -> Option<&(String, Option<[i32; 3]>)> { self.test_instance_status.as_ref() }
    /// Last timestamp echoed back by the server in a PongResponse packet.
    pub fn pong_time(&self) -> Option<i64> { self.pong_time }
    pub fn custom_report_details(&self) -> &std::collections::HashMap<String, String> { &self.custom_report_details }
    /// Feature identifiers enabled by ClientboundUpdateEnabledFeaturesPacket.
    pub fn enabled_features(&self) -> &[String] { &self.enabled_features }
    pub fn dialog_visible(&self) -> bool { self.dialog_screen.is_some() }
    pub fn command_suggestions(&self) -> Option<&CommandSuggestions> { self.command_suggestions.as_ref() }
    pub fn command_suggestions_revision(&self) -> u64 { self.command_suggestions_revision }
    pub fn command_tree(&self) -> Option<&crate::commands::CommandTree> { self.command_tree.as_ref() }
    pub fn tag_ids(&self, registry: &str, tag: &str) -> Option<&[i32]> {
        self.tags.get(registry).and_then(|tags| tags.get(tag)).map(|ids| ids.as_slice())
    }
    pub fn contains_in_tag(&self, registry: &str, tag: &str, id: i32) -> bool {
        self.tag_ids(registry, tag).is_some_and(|ids| ids.contains(&id))
    }
    pub fn recipe_book(&self) -> RecipeBookSettings { self.recipe_book }
    pub fn recipe_property_sets(&self) -> &std::collections::HashMap<String, Vec<i32>> {
        &self.recipe_property_sets
    }
    pub fn stonecutter_recipes(&self) -> &[crate::recipe::SingleInputEntry] {
        &self.stonecutter_recipes
    }
    pub fn stonecutter_revision(&self) -> u64 { self.stonecutter_revision }
    /// Selectable banner patterns for the open loom menu (menu type 19), in the
    /// order `LoomMenu.clickMenuButton` expects. Empty unless banner (slot 0) and
    /// dye (slot 1) are both present; an empty pattern slot (2) yields the
    /// `no_item_required` tag, otherwise the pattern item's
    /// `provides_banner_patterns` holder set resolved to registry ids.
    pub fn loom_patterns(&self) -> Vec<i32> {
        let Some(open) = self.open_container.as_ref().filter(|c| c.menu_type == 19) else { return Vec::new(); };
        let present = |i: usize| open.slots.get(i).is_some_and(|s| !s.is_empty());
        if !present(0) || !present(1) { return Vec::new(); }
        if !present(2) {
            return self.tag_ids("minecraft:banner_pattern", "minecraft:no_item_required")
                .map(|ids| ids.to_vec()).unwrap_or_default();
        }
        let Some(stack) = open.slots.get(2) else { return Vec::new(); };
        match stack.banner_pattern_provider.as_ref() {
            Some(crate::recipe::ItemHolderSet::Tag(tag)) => self
                .tag_ids("minecraft:banner_pattern", tag)
                .map(|ids| ids.to_vec()).unwrap_or_default(),
            Some(crate::recipe::ItemHolderSet::Ids(ids)) => ids.iter().copied().filter(|id| *id >= 0).collect(),
            None => {
                // 26.4 pattern items carry provides_banner_patterns as a delayed (client-side)
                // component, so it is absent from the wire stack; resolve the item's default
                // `minecraft:pattern_item/<base>` banner pattern tag instead.
                let Some(name) = self.item_name(stack.item_id as u32) else { return Vec::new(); };
                let Some(base) = name.strip_prefix("minecraft:").and_then(|n| n.strip_suffix("_banner_pattern")) else {
                    return Vec::new();
                };
                let tag = format!("minecraft:pattern_item/{base}");
                self.tag_ids("minecraft:banner_pattern", &tag).map(|ids| ids.to_vec()).unwrap_or_default()
            }
        }
    }
    pub fn recipe_book_entries(&self) -> &std::collections::HashMap<i32, crate::recipe::RecipeBookEntry> {
        &self.recipe_book_entries
    }
    pub fn recipe_book_revision(&self) -> u64 { self.recipe_book_revision }
    pub fn ghost_recipe(&self) -> Option<&crate::recipe::PlaceGhostRecipe> { self.ghost_recipe.as_ref() }
    pub fn stats(&self) -> &std::collections::HashMap<(i32, i32), i32> { &self.stats }
    pub fn stat_value(&self, stat_type: i32, value_id: i32) -> Option<i32> {
        self.stats.get(&(stat_type, value_id)).copied()
    }
    pub fn maps(&self) -> &std::collections::HashMap<i32, crate::map::TrackedMap> { &self.maps }
    pub fn map(&self, map_id: i32) -> Option<&crate::map::TrackedMap> { self.maps.get(&map_id) }
    /// Revision bumped on every MAP_ITEM_DATA update, used by UIs to refresh held map images.
    pub fn map_revision(&self) -> u64 { self.map_revision }
    pub fn dialog(&self) -> Option<&crate::dialog::DialogRef> {
        self.dialog_screen.as_ref().map(|d| &d.source)
    }
    pub fn dialog_screen(&self) -> Option<&crate::dialog::ActiveDialog> { self.dialog_screen.as_ref() }
    pub fn dialog_revision(&self) -> u64 { self.dialog_revision }
    pub fn take_dialog_url(&mut self) -> Option<String> { self.dialog_url.take() }
    pub fn take_dialog_clipboard(&mut self) -> Option<String> { self.dialog_clipboard.take() }
    pub fn take_dialog_suggestion(&mut self) -> Option<String> { self.dialog_suggestion.take() }
    pub fn advancements(&self) -> &std::collections::HashMap<String, crate::advancements::PositionedAdvancement> {
        &self.advancements
    }
    pub fn advancement_progress(&self) -> &std::collections::HashMap<String, crate::advancements::AdvancementProgress> {
        &self.advancement_progress
    }
    pub fn advancement_progress_for(&self, id: &str) -> Option<&crate::advancements::AdvancementProgress> {
        self.advancement_progress.get(id)
    }
    /// True when the last UPDATE_ADVANCEMENTS packet enabled advancement toasts.
    /// This flag does not open the advancement screen (26.4 client only uses it for toasts).
    pub fn show_advancements(&self) -> bool { self.show_advancements }
    pub fn advancement_revision(&self) -> u64 { self.advancement_revision }
    /// Finds the team a player name belongs to (teams list player names directly).
    pub fn team_for_player(&self, player: &str) -> Option<&TeamInfo> {
        self.teams.values().find(|t| t.players.iter().any(|p| p == player))
    }
    /// Death screen message, set by ClientboundPlayerCombatKillPacket and cleared on respawn.
    pub fn death_message(&self) -> Option<&str> { self.death_message.as_deref() }
    pub fn is_dead(&self) -> bool { self.death_message.is_some() }
    pub fn abilities(&self) -> Abilities { self.abilities }
    pub fn game_mode(&self) -> i32 { self.game_mode }
    /// Client-level rain state: the 26.4 server only streams RAIN_LEVEL_CHANGE, so treat a
    /// non-trivial rain level as raining (vanilla ClientLevel uses a 0.2 threshold).
    pub fn is_raining(&self) -> bool { self.is_raining || self.rain_level > 0.2 }
    pub fn rain_level(&self) -> f32 { self.rain_level }
    pub fn thunder_level(&self) -> f32 { self.thunder_level }
    /// Registries synchronized by the server during configuration.
    pub fn registries(&self) -> &Registries { &self.registries }
    pub fn item_name(&self, id: u32) -> Option<&str> { self.registries.item_name(id) }
    pub fn entity_type_name(&self, id: u32) -> Option<&str> { self.registries.entity_type_name(id) }
    /// Non-empty stack in a normalized inventory slot (0..8 hotbar, 9..35 main,
    /// 36..39 armor, 40 offhand).
    pub fn inventory_item(&self, slot: i32) -> Option<&ItemStack> { self.inventory.get(&slot) }
    pub fn cursor_item(&self) -> &ItemStack { &self.cursor_item }
    /// Menu currently opened by the server, if any.
    pub fn open_container(&self) -> Option<&OpenContainer> { self.open_container.as_ref() }
    pub fn merchant_offers(&self) -> Option<&crate::trading::MerchantOffers> { self.merchant_offers.as_ref() }
    /// Revision counter for `merchant_offers`; changes when the offer list or its container changes.
    pub fn merchant_revision(&self) -> u64 { self.merchant_revision }
    fn set_merchant_offers(&mut self, offers: Option<crate::trading::MerchantOffers>) {
        if self.merchant_offers != offers {
            self.merchant_offers = offers;
            self.merchant_revision = self.merchant_revision.wrapping_add(1);
        }
    }
    /// Raw container-0 (player inventory) slot for a normalized inventory slot.
    pub fn inventory_to_container_slot(inv_slot: i32) -> Option<i32> {
        match inv_slot {
            0..=8 => Some(36 + inv_slot),
            9..=35 => Some(inv_slot),
            36..=39 => Some(8 - (inv_slot - 36)),
            40 => Some(45),
            _ => None,
        }
    }
    /// Send a container click. mode: 0 pickup, 1 quick move, 2 swap, 3 clone, 4 throw, 5 quick craft, 6 pickup all.
    pub fn container_click(&mut self, slot: i32, button: i32, mode: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("container click can only be sent in play state".into()));
        }
        let (container_id, state_id) = match &self.open_container {
            Some(c) => (c.id, c.state_id),
            None => (0, self.inventory_state_id),
        };
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(state_id);
        w.u16(slot as u16);
        w.u8(button as u8 & 0xff);
        w.varint(mode);
        w.varint(0);
        // Deliberately send a carried-item hash that never matches the server's
        // real cursor (air with count 1). The server only uses this field to
        // track what the client already knows, so a mismatch makes it resend the
        // authoritative cursor item after every click.
        w.bool(true);
        w.varint(0);
        w.varint(1);
        w.varint(0);
        w.varint(0);
        self.log(&format!("send container click id={container_id} state={state_id} slot={slot} button={button} mode={mode}"));
        self.conn.send_packet(SB_PLAY_CONTAINER_CLICK, &w.into_vec())
    }
    /// Close the server-opened container (no-op when none is open).
    pub fn close_container(&mut self) -> Result<()> {
        let Some(open) = self.open_container.take() else { return Ok(()); };
        sync_player_inventory_from_menu(&mut self.inventory, open.menu_type, &open.slots);
        // The server does not echo a close packet for a client-initiated close.
        self.set_merchant_offers(None);
        self.cursor_item = ItemStack::default();
        let mut w = Writer::new();
        w.varint(open.id);
        self.conn.send_packet(SB_PLAY_CONTAINER_CLOSE, &w.into_vec())
    }
    /// Non-empty hotbar stacks as (hotbar index 0..8, stack).
    pub fn hotbar(&self) -> Vec<(i32, ItemStack)> {
        (0..9).filter_map(|s| self.inventory.get(&s).map(|st| (s, st.clone()))).collect()
    }
    pub fn held_item(&self) -> Option<&ItemStack> { self.inventory.get(&self.held_slot) }

    pub fn is_fall_flying(&self) -> bool { self.fall_flying }

    pub fn elytra_glidable(&self) -> bool {
        self.inventory.get(&38).is_some_and(|st| {
            st.item_id_name() == Some("minecraft:elytra")
                && st.count > 0
                && st.damage.unwrap_or(0) + 1 < st.max_damage.unwrap_or(432)
        })
    }

    pub fn start_fall_flying(&mut self) -> Result<()> {
        if self.fall_flying { return Ok(()); }
        self.player_command(6, 0)?;
        self.fall_flying = true;
        Ok(())
    }

    fn predict_firework_boost(&mut self) {
        if !self.fall_flying { return; }
        let Some(st) = self.inventory.get(&self.held_slot) else { return; };
        if st.item_id_name() != Some("minecraft:firework_rocket") || st.count <= 0 { return; }
        let flight = st.fireworks.as_ref().map_or(0, |f| f.flight_duration.max(0));
        self.firework_boost_ticks = (10 * (1 + flight) + 6) as f64;
    }

    /// Ask the server to respawn the player (ClientCommand PERFORM_RESPAWN).
    pub fn respawn(&mut self) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("respawn can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(0);
        self.conn.send_packet(SB_PLAY_CLIENT_COMMAND, &w.into_vec())
    }
    /// Send ServerboundPlayerCommand for the local player. `action` is the
    /// 26.4 wire enum: 0 stop sleeping, 1 start sprinting, 2 stop sprinting,
    /// 3 start riding jump, 4 stop riding jump, 5 open inventory,
    /// 6 start fall flying. `data` is the jump boost for riding actions.
    pub fn player_command(&mut self, action: i32, data: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("player command can only be sent in play state".into()));
        }
        if !(0..=6).contains(&action) || data < 0 {
            return Err(Error::Protocol("invalid player command".into()));
        }
        let Some(player_id) = self.player_id else {
            return Err(Error::Protocol("player id is not known yet".into()));
        };
        let mut w = Writer::new();
        w.varint(player_id);
        w.varint(action);
        w.varint(data);
        self.log(&format!("send player command id={player_id} action={action} data={data}"));
        self.conn.send_packet(SB_PLAY_PLAYER_COMMAND, &w.into_vec())
    }
    /// Tell the server the local player stopped sleeping (PlayerCommand action 0).
    pub fn stop_sleeping(&mut self) -> Result<()> { self.player_command(0, 0) }
    /// Dismiss the pending sign editor without sending anything (player cancelled).
    pub fn clear_sign_editor(&mut self) { self.sign_editor = None; }
    /// Submit edited sign text (ServerboundSignUpdate): position, four lines and the side.
    pub fn sign_update(&mut self, pos: [i32; 3], lines: [String; 4], front: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("sign update can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.i64(block_pos_long(pos));
        for line in &lines {
            if line.len() > 384 { return Err(Error::Protocol("sign line too long".into())); }
            w.utf(line);
        }
        w.varint(if front { 1 } else { 0 });
        self.sign_editor = None;
        self.conn.send_packet(SB_PLAY_SIGN_UPDATE, &w.into_vec())
    }

    /// Ask the server to fill the open crafting grid from a recipe book entry.
    pub fn place_recipe(&mut self, recipe_display_id: i32, make_all: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("place recipe can only be sent in play state".into()));
        }
        if recipe_display_id < 0 {
            return Err(Error::Protocol(format!("recipe display id out of range: {recipe_display_id}")));
        }
        let container_id = self.open_container.as_ref().map(|c| c.id).unwrap_or(0);
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(recipe_display_id);
        w.bool(make_all);
        self.log(&format!("send place recipe container={container_id} recipe={recipe_display_id} make_all={make_all}"));
        self.conn.send_packet(SB_PLAY_PLACE_RECIPE, &w.into_vec())
    }

    /// Change recipe book state (book_type: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker).
    pub fn set_recipe_book_settings(&mut self, book_type: i32, open: bool, filtering: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("recipe book settings can only be sent in play state".into()));
        }
        if !(0..4).contains(&book_type) {
            return Err(Error::Protocol(format!("recipe book type out of range: {book_type}")));
        }
        let mut w = Writer::new();
        w.varint(book_type);
        w.bool(open);
        w.bool(filtering);
        self.recipe_book.categories[book_type as usize] = (open, filtering);
        self.log(&format!("send recipe book settings type={book_type} open={open} filtering={filtering}"));
        self.conn.send_packet(SB_PLAY_RECIPE_BOOK_CHANGE_SETTINGS, &w.into_vec())
    }

    /// Mark a recipe book entry as seen (clears its notification highlight locally).
    pub fn seen_recipe(&mut self, recipe_display_id: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("seen recipe can only be sent in play state".into()));
        }
        if recipe_display_id < 0 {
            return Err(Error::Protocol(format!("recipe display id out of range: {recipe_display_id}")));
        }
        let mut w = Writer::new();
        w.varint(recipe_display_id);
        if let Some(entry) = self.recipe_book_entries.get_mut(&recipe_display_id) {
            entry.flags &= !crate::recipe::RecipeBookEntry::FLAG_NOTIFICATION;
        }
        self.conn.send_packet(SB_PLAY_RECIPE_BOOK_SEEN_RECIPE, &w.into_vec())
    }

    /// Tell the server the advancement tab with this id is open (server replies with progress).
    pub fn seen_advancements_open(&mut self, tab_id: &str) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("seen advancements can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(0); // Action.OPENED_TAB
        w.utf(tab_id);
        self.selected_advancement_tab = Some(tab_id.to_string());
        self.log(&format!("send seen advancements open tab={tab_id}"));
        self.conn.send_packet(SB_PLAY_SEEN_ADVANCEMENTS, &w.into_vec())
    }

    /// Tell the server the advancement screen was closed.
    pub fn seen_advancements_closed(&mut self) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("seen advancements can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(1); // Action.CLOSED_SCREEN
        self.selected_advancement_tab = None;
        self.conn.send_packet(SB_PLAY_SEEN_ADVANCEMENTS, &w.into_vec())
    }

    /// Request Brigadier command suggestions for the text after "/".
    pub fn request_command_suggestions(&mut self, id: i32, command: &str) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("command suggestions can only be sent in play state".into()));
        }
        if command.len() > 32500 {
            return Err(Error::Protocol("command text is longer than 32500 bytes".into()));
        }
        let mut w = Writer::new();
        w.varint(id);
        w.utf(command);
        self.log(&format!("send command suggestions id={id} text={command}"));
        self.conn.send_packet(SB_PLAY_COMMAND_SUGGESTION, &w.into_vec())
    }

    /// Select a villager trade offer by index (ServerboundSelectTrade).
    pub fn select_trade(&mut self, offer_index: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("select trade can only be sent in play state".into()));
        }
        if offer_index < 0 {
            return Err(Error::Protocol(format!("trade index out of range: {offer_index}")));
        }
        let mut w = Writer::new();
        w.varint(offer_index);
        self.log(&format!("send select trade {offer_index}"));
        self.conn.send_packet(SB_PLAY_SELECT_TRADE, &w.into_vec())
    }

    /// Click a container button (e.g. enchantment offers, stonecutter recipe buttons, lectern page).
    pub fn container_button_click(&mut self, container_id: i32, button_id: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("container button click can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(button_id);
        self.log(&format!("send container button click container={container_id} button={button_id}"));
        self.conn.send_packet(SB_PLAY_CONTAINER_BUTTON_CLICK, &w.into_vec())
    }

    /// Report a container slot state toggle (e.g. recipe book visibility placeholder).
    pub fn container_slot_state_changed(&mut self, slot_id: i32, container_id: i32, new_state: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("container slot state can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(slot_id);
        w.varint(container_id);
        w.bool(new_state);
        self.conn.send_packet(SB_PLAY_CONTAINER_SLOT_STATE_CHANGED, &w.into_vec())
    }

    /// Rename the item in an anvil menu.
    pub fn rename_item(&mut self, name: &str) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("rename item can only be sent in play state".into()));
        }
        if name.chars().count() > 50 {
            return Err(Error::Protocol("item name is longer than 50 characters".into()));
        }
        let mut w = Writer::new();
        w.utf(name);
        self.log(&format!("send rename item \"{name}\""));
        self.conn.send_packet(SB_PLAY_RENAME_ITEM, &w.into_vec())
    }

    /// Pick block from the world (middle click / creative pick).
    pub fn pick_item_from_block(&mut self, pos: [i32; 3], include_data: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("pick item can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.i64(block_pos_long(pos));
        w.bool(include_data);
        self.conn.send_packet(SB_PLAY_PICK_ITEM_FROM_BLOCK, &w.into_vec())
    }

    /// Pick block from a tracked entity.
    pub fn pick_item_from_entity(&mut self, entity_id: i32, include_data: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("pick item can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        w.varint(entity_id);
        w.bool(include_data);
        self.conn.send_packet(SB_PLAY_PICK_ITEM_FROM_ENTITY, &w.into_vec())
    }

    /// Set beacon effects (mob effect holder ids) in an open beacon menu.
    pub fn set_beacon_effects(&mut self, primary: Option<i32>, secondary: Option<i32>) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("set beacon can only be sent in play state".into()));
        }
        let mut w = Writer::new();
        for effect in [primary, secondary] {
            match effect {
                Some(id) if id >= 0 => { w.bool(true); w.varint(id); }
                Some(id) => return Err(Error::Protocol(format!("mob effect id out of range: {id}"))),
                None => w.bool(false),
            }
        }
        self.conn.send_packet(SB_PLAY_SET_BEACON, &w.into_vec())
    }

    /// Take server resource pack pushes received since the last call.
    pub fn take_resource_packs(&mut self) -> Vec<([u8; 16], String, String)> {
        std::mem::take(&mut self.pending_resource_packs)
    }

    fn send_play_packet(&mut self, id: i32, bytes: &[u8]) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("packet can only be sent in play state".into()));
        }
        self.conn.send_packet(id, bytes)
    }

    /// Select a slot inside a bundle (ServerboundSelectBundleItem).
    pub fn select_bundle_item(&mut self, slot_id: i32, selected_item_index: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_select_bundle_item(slot_id, selected_item_index)?;
        self.send_play_packet(SB_PLAY_BUNDLE_ITEM_SELECTED, &bytes)
    }

    /// Change the world difficulty while sitting in the pause menu (0..=3).
    pub fn change_difficulty(&mut self, difficulty: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_change_difficulty(difficulty)?;
        self.log(&format!("send change difficulty {difficulty}"));
        self.send_play_packet(SB_PLAY_CHANGE_DIFFICULTY, &bytes)
    }

    /// Change the local player's game mode (0 survival, 1 creative, 2 adventure, 3 spectator).
    pub fn change_game_mode(&mut self, mode: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_change_game_mode(mode)?;
        self.log(&format!("send change game mode {mode}"));
        self.send_play_packet(SB_PLAY_CHANGE_GAME_MODE, &bytes)
    }

    /// Acknowledge chat messages up to an offset (ServerboundChatAck).
    pub fn acknowledge_chat(&mut self, offset: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_chat_ack(offset)?;
        self.send_play_packet(SB_PLAY_CHAT_ACK, &bytes)
    }

    /// Resend the default client information (locale en_us, view distance 2, full chat).
    pub fn send_client_information(&mut self) -> Result<()> {
        let bytes = crate::serverbound::encode_client_information("en_us", 2, 0, true, 0, 1, false, false, 0)?;
        self.send_play_packet(SB_PLAY_CLIENT_INFORMATION, &bytes)
    }

    /// Send a custom payload on a plugin channel (payload bytes are sent verbatim).
    pub fn send_custom_payload(&mut self, channel: &str, payload: &[u8]) -> Result<()> {
        let bytes = crate::serverbound::encode_custom_payload(channel, payload)?;
        self.log(&format!("send custom payload {channel} ({} bytes)", payload.len()));
        self.send_play_packet(SB_PLAY_CUSTOM_PAYLOAD, &bytes)
    }

    /// Request debug subscriptions by registry id; the server only then sends debug value packets.
    pub fn request_debug_subscriptions(&mut self, ids: &[i32]) -> Result<()> {
        let bytes = crate::serverbound::encode_debug_subscription_request(ids)?;
        self.log(&format!("send debug subscriptions {ids:?}"));
        self.send_play_packet(SB_PLAY_DEBUG_SUBSCRIPTION_REQUEST, &bytes)
    }

    /// Send edited book pages and an optional title for a slot.
    pub fn edit_book(&mut self, slot: i32, pages: &[String], title: Option<&str>) -> Result<()> {
        let bytes = crate::serverbound::encode_edit_book(slot, pages, title)?;
        self.log(&format!("send edit book slot={slot} pages={}", pages.len()));
        self.send_play_packet(SB_PLAY_EDIT_BOOK, &bytes)
    }

    /// Query a block entity's NBT (server answers with ClientboundTagQuery).
    pub fn query_block_entity_tag(&mut self, transaction_id: i32, pos: [i32; 3]) -> Result<()> {
        let bytes = crate::serverbound::encode_block_entity_tag_query(transaction_id, pos)?;
        self.send_play_packet(SB_PLAY_BLOCK_ENTITY_TAG_QUERY, &bytes)
    }

    /// Query an entity's NBT (server answers with ClientboundTagQuery).
    pub fn query_entity_tag(&mut self, transaction_id: i32, entity_id: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_entity_tag_query(transaction_id, entity_id)?;
        self.send_play_packet(SB_PLAY_ENTITY_TAG_QUERY, &bytes)
    }

    /// Ask a jigsaw block to generate its structure for the given number of levels.
    pub fn jigsaw_generate(&mut self, pos: [i32; 3], levels: i32, keep_jigsaws: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_jigsaw_generate(pos, levels, keep_jigsaws)?;
        self.send_play_packet(SB_PLAY_JIGSAW_GENERATE, &bytes)
    }

    /// Toggle the difficulty lock in the pause menu.
    pub fn lock_difficulty(&mut self, locked: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_lock_difficulty(locked);
        self.send_play_packet(SB_PLAY_LOCK_DIFFICULTY, &bytes)
    }

    /// Move the vehicle the player is riding (position, yaw, pitch, onGround).
    pub fn move_vehicle(&mut self, x: f64, y: f64, z: f64, y_rot: f32, x_rot: f32, on_ground: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_move_vehicle(x, y, z, y_rot, x_rot, on_ground);
        self.send_play_packet(SB_PLAY_MOVE_VEHICLE, &bytes)
    }

    /// Send the current left/right paddle input while riding a boat.
    pub fn paddle_boat(&mut self, left: bool, right: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_paddle_boat(left, right);
        self.send_play_packet(SB_PLAY_PADDLE_BOAT, &bytes)
    }

    /// Report whether the local player is flying (creative/spectator abilities).
    pub fn send_player_abilities(&mut self, flying: bool) -> Result<()> {
        // The server does not echo this toggle back: the client predicts its own
        // flight state locally, exactly like the vanilla local player does.
        if self.abilities.can_fly {
            self.abilities.flying = flying;
        }
        let bytes = crate::serverbound::encode_player_abilities(flying);
        self.send_play_packet(SB_PLAY_PLAYER_ABILITIES, &bytes)
    }

    /// Set a slot in the creative inventory (slot as sent on the wire; count 0 clears it).
    pub fn set_creative_mode_slot(&mut self, slot: i16, item_id: i32, count: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_set_creative_mode_slot(slot, item_id, count)?;
        self.log(&format!("send creative slot {slot} item={item_id} count={count}"));
        self.send_play_packet(SB_PLAY_SET_CREATIVE_MODE_SLOT, &bytes)
    }

    /// Change game rules by identifier (e.g. minecraft:do_daylight_cycle = false).
    pub fn set_game_rules(&mut self, rules: &[(String, String)]) -> Result<()> {
        let bytes = crate::serverbound::encode_set_game_rule(rules)?;
        self.log(&format!("send game rules ({})", rules.len()));
        self.send_play_packet(SB_PLAY_SET_GAME_RULE, &bytes)
    }

    /// Spectate an entity (Some(id)) or stop spectating (None).
    pub fn spectator_action(&mut self, entity_id: Option<i32>) -> Result<()> {
        let bytes = crate::serverbound::encode_spectator_action(entity_id)?;
        self.send_play_packet(SB_PLAY_SPECTATOR_ACTION, &bytes)
    }

    /// Teleport to another player by UUID.
    pub fn teleport_to_entity(&mut self, uuid: [u8; 16]) -> Result<()> {
        let bytes = crate::serverbound::encode_teleport_to_entity(uuid);
        self.send_play_packet(SB_PLAY_TELEPORT_TO_ENTITY, &bytes)
    }

    /// Send a position-only player movement packet (ServerboundMovePlayerPacket.Pos).
    pub fn send_move_player_pos(&mut self, x: f64, y: f64, z: f64, on_ground: bool, horizontal_collision: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_move_player_pos(x, y, z, on_ground, horizontal_collision);
        self.send_play_packet(SB_PLAY_MOVE_PLAYER_POS, &bytes)
    }

    /// Send a rotation-only player movement packet (ServerboundMovePlayerPacket.Rot).
    pub fn send_move_player_rot(&mut self, y_rot: f32, x_rot: f32, on_ground: bool, horizontal_collision: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_move_player_rot(y_rot, x_rot, on_ground, horizontal_collision);
        self.send_play_packet(SB_PLAY_MOVE_PLAYER_ROT, &bytes)
    }

    /// Send only the on-ground/collision flags (ServerboundMovePlayerPacket.StatusOnly).
    pub fn send_move_player_status(&mut self, on_ground: bool, horizontal_collision: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_move_player_status(on_ground, horizontal_collision);
        self.send_play_packet(SB_PLAY_MOVE_PLAYER_STATUS_ONLY, &bytes)
    }

    /// Request a latency ping with the given request time (echoed in PongResponse).
    pub fn ping_request(&mut self, time: i64) -> Result<()> {
        let bytes = crate::serverbound::encode_ping_request(time);
        self.pong_time = None;
        self.send_play_packet(SB_PLAY_PING_REQUEST, &bytes)
    }

    /// Update the chat session's profile public key (no signature is sent by vanilla for
    /// unsigned chat, but servers with enforce-secure-profile expect this to precede signed chat).
    pub fn chat_session_update(&mut self, session_uuid: [u8; 16], expires_at_millis: i64, public_key_x509: &[u8], key_signature: &[u8]) -> Result<()> {
        let bytes = crate::serverbound::encode_chat_session_update(session_uuid, expires_at_millis, public_key_x509, key_signature)?;
        self.send_play_packet(SB_PLAY_CHAT_SESSION_UPDATE, &bytes)
    }

    /// Send a signed chat command with argument signatures and a last-seen acknowledgement.
    pub fn send_signed_chat_command(&mut self, command: &str, timestamp_millis: i64, salt: i64, argument_signatures: &[(String, [u8; 256])], last_seen_offset: i32, acknowledged: [u8; 3], checksum: u8) -> Result<()> {
        let bytes = crate::serverbound::encode_chat_command_signed(command, timestamp_millis, salt, argument_signatures, last_seen_offset, acknowledged, checksum)?;
        self.log(&format!("send signed command /{command}"));
        self.send_play_packet(SB_PLAY_CHAT_COMMAND_SIGNED, &bytes)
    }

    /// Update a command block (mode 0 sequence, 1 auto, 2 redstone).
    pub fn set_command_block(&mut self, pos: [i32; 3], command: &str, mode: i32, track_output: bool, conditional: bool, automatic: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_set_command_block(pos, command, mode, track_output, conditional, automatic)?;
        self.send_play_packet(SB_PLAY_SET_COMMAND_BLOCK, &bytes)
    }

    /// Update a command block minecart's command.
    pub fn set_command_minecart(&mut self, entity_id: i32, command: &str, track_output: bool) -> Result<()> {
        let bytes = crate::serverbound::encode_set_command_minecart(entity_id, command, track_output)?;
        self.send_play_packet(SB_PLAY_SET_COMMAND_MINECART, &bytes)
    }

    /// Update a jigsaw block's pool/target/joint and priorities.
    #[allow(clippy::too_many_arguments)]
    pub fn set_jigsaw_block(&mut self, pos: [i32; 3], name: &str, target: &str, pool: &str, final_state: &str, joint: &str, selection_priority: i32, placement_priority: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_set_jigsaw_block(pos, name, target, pool, final_state, joint, selection_priority, placement_priority)?;
        self.send_play_packet(SB_PLAY_SET_JIGSAW_BLOCK, &bytes)
    }

    /// Update a structure block (see [`crate::serverbound::StructureBlockUpdate`]).
    pub fn set_structure_block(&mut self, update: &crate::serverbound::StructureBlockUpdate<'_>) -> Result<()> {
        let bytes = crate::serverbound::encode_set_structure_block(update)?;
        self.send_play_packet(SB_PLAY_SET_STRUCTURE_BLOCK, &bytes)
    }

    /// Update a test block (mode 0 start, 1 log, 2 fail, 3 accept).
    pub fn set_test_block(&mut self, pos: [i32; 3], mode: i32, message: &str) -> Result<()> {
        let bytes = crate::serverbound::encode_set_test_block(pos, mode, message)?;
        self.send_play_packet(SB_PLAY_SET_TEST_BLOCK, &bytes)
    }

    /// Control a test instance block (action 0 init .. 6 run).
    #[allow(clippy::too_many_arguments)]
    pub fn test_instance_block_action(&mut self, pos: [i32; 3], action: i32, test: Option<&str>, size: [i32; 3], rotation: i32, ignore_entities: bool, status: i32, error_message: Option<&str>) -> Result<()> {
        let bytes = crate::serverbound::encode_test_instance_block_action(pos, action, test, size, rotation, ignore_entities, status, error_message)?;
        self.send_play_packet(SB_PLAY_TEST_INSTANCE_BLOCK_ACTION, &bytes)
    }

    /// Select a hotbar slot (0..=8) by sending `ServerboundSetCarriedItem`.
    pub fn select_hotbar(&mut self, slot: i32) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("hotbar selection can only be sent in play state".into()));
        }
        if !(0..=8).contains(&slot) {
            return Err(Error::Protocol(format!("hotbar slot out of range: {slot}")));
        }
        self.held_slot = slot;
        let mut w = Writer::new();
        w.u16(slot as u16);
        self.log(&format!("send select hotbar {slot}"));
        self.conn.send_packet(SB_PLAY_SET_CARRIED_ITEM, &w.into_vec())
    }

    /// Send a chat message (or a command when the text starts with '/') to the server.
    pub fn send_chat(&mut self, message: &str) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("chat can only be sent in play state".into()));
        }
        let text = message.trim();
        if text.is_empty() {
            return Ok(());
        }
        if let Some(command) = text.strip_prefix('/') {
            let mut w = Writer::new();
            w.utf(command);
            self.log(&format!("send command /{command}"));
            return self.conn.send_packet(SB_PLAY_CHAT_COMMAND, &w.into_vec());
        }
        if text.chars().count() > 256 {
            return Err(Error::Protocol("chat message is longer than 256 characters".into()));
        }
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let mut w = Writer::new();
        w.utf(text);
        w.i64(millis);      // timestamp (epoch millis)
        w.i64(0);           // salt
        w.bool(false);      // no message signature (unsigned chat)
        w.varint(0);        // last-seen offset
        w.bytes(&[0, 0, 0]); // 20-bit acknowledged bitset, all clear
        w.u8(1);            // checksum of an empty last-seen list
        self.log(&format!("send chat: {text}"));
        self.conn.send_packet(SB_PLAY_CHAT, &w.into_vec())
    }

    /// Resolve a dialog holder (inline NBT, registry id, or registry name) into a parsed dialog.
    pub fn resolve_dialog(&self, source: &crate::dialog::DialogRef) -> Result<Option<crate::dialog::Dialog>> {
        let nbt = match source {
            crate::dialog::DialogRef::Inline(nbt) => Some(nbt.clone()),
            crate::dialog::DialogRef::Registry(id) => {
                if *id < 0 {
                    return Err(Error::Protocol(format!("dialog id out of range: {id}")));
                }
                self.registries.data_of("minecraft:dialog", *id as u32).cloned()
            }
            crate::dialog::DialogRef::Named(name) => {
                let name = crate::dialog::normalize_identifier(name);
                self.registries
                    .id_of("minecraft:dialog", &name)
                    .and_then(|id| self.registries.data_of("minecraft:dialog", id))
                    .cloned()
            }
        };
        match nbt {
            Some(nbt) => crate::dialog::parse_dialog(&nbt).map(Some),
            None => Ok(None),
        }
    }

    /// Replace the shown dialog and bump the revision.
    fn set_dialog(&mut self, dialog: Option<crate::dialog::ActiveDialog>) {
        self.dialog_screen = dialog;
        self.dialog_revision = self.dialog_revision.wrapping_add(1);
    }

    /// Show a dialog from a SHOW_DIALOG packet or from a ShowDialog action.
    fn show_dialog_source(&mut self, source: crate::dialog::DialogRef) {
        let dialog = match self.resolve_dialog(&source) {
            Ok(Some(dialog)) => dialog,
            Ok(None) => {
                self.log(&format!("dialog unavailable source={source:?}"));
                self.set_dialog(None);
                return;
            }
            Err(e) => {
                self.log(&format!("dialog parse failed: {e}"));
                self.set_dialog(None);
                return;
            }
        };
        let mut buttons = dialog.buttons.clone();
        match &dialog.kind {
            crate::dialog::DialogKind::ServerLinks { button_width, .. } => {
                for (label, url) in &self.server_links {
                    buttons.push(crate::dialog::DialogButton {
                        label: label.clone(),
                        tooltip: None,
                        width: *button_width,
                        role: crate::dialog::DialogButtonRole::Entry,
                        action: Some(crate::dialog::DialogClick::OpenUrl(url.clone())),
                    });
                }
            }
            crate::dialog::DialogKind::DialogList { button_width, source, .. } => {
                let holders: Vec<crate::dialog::DialogRef> = match source {
                    crate::dialog::DialogListSource::Dialogs(refs) => refs.clone(),
                    crate::dialog::DialogListSource::Tag(tag) => self
                        .tag_ids("minecraft:dialog", tag)
                        .unwrap_or(&[])
                        .iter()
                        .filter(|id| **id >= 0)
                        .map(|id| crate::dialog::DialogRef::Registry(*id))
                        .collect(),
                };
                for holder in holders {
                    match self.resolve_dialog(&holder) {
                        Ok(Some(sub)) => buttons.push(crate::dialog::DialogButton {
                            label: sub.external_name().to_string(),
                            tooltip: None,
                            width: *button_width,
                            role: crate::dialog::DialogButtonRole::Entry,
                            action: Some(crate::dialog::DialogClick::ShowDialog(holder)),
                        }),
                        _ => self.log(&format!("dialog list entry unavailable {holder:?}")),
                    }
                }
            }
            _ => {}
        }
        if let Some(exit) = &dialog.exit_button {
            buttons.push(exit.clone());
        }
        let inputs: Vec<(String, String)> = dialog
            .inputs
            .iter()
            .map(|input| (input.key.clone(), input.initial_value()))
            .collect();
        let kind = dialog.kind.name();
        let title = dialog.title.clone();
        self.log(&format!(
            "dialog opened kind={kind} title={title:?} buttons={} inputs={}",
            buttons.len(),
            inputs.len()
        ));
        self.set_dialog(Some(crate::dialog::ActiveDialog { source, dialog, inputs, buttons }));
    }

    /// Click one of the shown dialog's buttons by index (see ActiveDialog::buttons).
    pub fn dialog_click(&mut self, index: usize) -> Result<()> {
        let Some(active) = self.dialog_screen.as_ref() else {
            return Ok(());
        };
        let Some(button) = active.buttons.get(index).cloned() else {
            return Err(Error::Protocol(format!("dialog button index out of range: {index}")));
        };
        self.log(&format!(
            "dialog click index={index} label={:?} action={:?}",
            button.label,
            button.action.as_ref().map(|a| a.kind_name())
        ));
        self.run_dialog_click(button.action)
    }

    /// Cancel the shown dialog; runs its onCancel action and closing behaviour.
    pub fn dialog_cancel(&mut self) -> Result<()> {
        let Some(active) = self.dialog_screen.as_ref() else {
            return Ok(());
        };
        let action = active.dialog.on_cancel();
        self.log(&format!("dialog cancel action={:?}", action.as_ref().map(|a| a.kind_name())));
        self.run_dialog_click(action)
    }

    fn run_dialog_click(&mut self, action: Option<crate::dialog::DialogClick>) -> Result<()> {
        let Some((after, inputs)) = self
            .dialog_screen
            .as_ref()
            .map(|a| (a.dialog.after_action, a.inputs.clone()))
        else {
            return Ok(());
        };
        use crate::dialog::{AfterAction, DialogClick};
        match action {
            None => {}
            Some(DialogClick::ShowDialog(source)) => {
                self.show_dialog_source(source);
                return Ok(());
            }
            Some(DialogClick::RunCommand(command)) => self.send_dialog_command(&command)?,
            Some(DialogClick::DynamicRunCommand { template }) => {
                let command = crate::dialog::substitute_template(&template, &inputs);
                self.send_dialog_command(&command)?;
            }
            Some(DialogClick::SuggestCommand(command)) => self.dialog_suggestion = Some(command),
            Some(DialogClick::OpenUrl(url)) => self.dialog_url = Some(url),
            Some(DialogClick::CopyToClipboard(value)) => self.dialog_clipboard = Some(value),
            Some(DialogClick::Custom { id, payload }) => self.send_custom_click(&id, payload.as_ref())?,
            Some(DialogClick::DynamicCustom { id, additions }) => {
                let payload = crate::dialog::custom_payload_with_inputs(additions.as_ref(), &inputs);
                self.send_custom_click(&id, Some(&payload))?;
            }
            Some(DialogClick::ChangePage(page)) => {
                self.log(&format!("dialog change_page ignored page={page}"));
            }
        }
        match after {
            AfterAction::Close | AfterAction::WaitForResponse => {
                if self.dialog_screen.is_some() {
                    self.set_dialog(None);
                }
            }
            AfterAction::None => {}
        }
        Ok(())
    }

    fn send_dialog_command(&mut self, command: &str) -> Result<()> {
        let command = command.trim().trim_start_matches('/');
        if command.is_empty() {
            return Ok(());
        }
        self.send_chat(&format!("/{command}"))
    }

    fn send_custom_click(&mut self, id: &str, payload: Option<&Nbt>) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("custom click action can only be sent in play state".into()));
        }
        let bytes = match payload {
            Some(tag) => {
                let mut w = Writer::new();
                crate::nbt::write_nbt(&mut w, tag)?;
                let bytes = w.into_vec();
                if bytes.len() > 65536 {
                    return Err(Error::Protocol("custom click payload is larger than 65536 bytes".into()));
                }
                bytes
            }
            None => vec![0u8],
        };
        let mut w = Writer::new();
        w.utf(id);
        w.varint(bytes.len() as i32);
        w.bytes(&bytes);
        self.log(&format!("send custom click action id={id} payload_bytes={}", bytes.len()));
        self.conn.send_packet(SB_PLAY_CUSTOM_CLICK_ACTION, &w.into_vec())
    }

    /// Update one input of the shown dialog; truncates text inputs to max_length characters.
    pub fn set_dialog_input(&mut self, key: &str, value: &str) -> bool {
        let validation = {
            let Some(active) = self.dialog_screen.as_ref() else {
                return false;
            };
            let Some(input) = active.dialog.inputs.iter().find(|i| i.key == key) else {
                return false;
            };
            let value = match &input.control {
                crate::dialog::InputControl::Text { max_length, .. } => {
                    value.chars().take(*max_length as usize).collect::<String>()
                }
                _ => value.to_string(),
            };
            (input.accepts(&value), value)
        };
        let (ok, value) = validation;
        if !ok {
            self.log(&format!("dialog input rejected key={key} value={value:?}"));
            return false;
        }
        let Some(active) = self.dialog_screen.as_mut() else {
            return false;
        };
        let Some(slot) = active.inputs.iter_mut().find(|(k, _)| k == key) else {
            return false;
        };
        slot.1 = value;
        self.dialog_revision = self.dialog_revision.wrapping_add(1);
        true
    }

    /// Nearest tracked entity hit by the crosshair ray within `reach` blocks.
    pub fn entity_target(&self, reach: f64) -> Option<i32> {
        self.entity_target_with_distance(reach).map(|(id, _)| id)
    }

    /// Nearest tracked entity hit by the crosshair ray, with the ray distance.
    pub fn entity_target_with_distance(&self, reach: f64) -> Option<(i32, f64)> {
        let pos = self.player.position;
        let origin = [pos[0], pos[1] + crate::player::EYE_HEIGHT, pos[2]];
        let yaw = (self.player.yaw as f64).to_radians();
        let pitch = (self.player.pitch as f64).to_radians();
        let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
        let mut best: Option<(f64, i32)> = None;
        for e in self.entities.map.values() {
            let min = [e.pos[0] - 0.3, e.pos[1], e.pos[2] - 0.3];
            let max = [e.pos[0] + 0.3, e.pos[1] + 1.8, e.pos[2] + 0.3];
            if let Some(t) = ray_aabb(origin, dir, min, max) {
                if t <= reach && best.map_or(true, |(bt, _)| t < bt) {
                    best = Some((t, e.id));
                }
            }
        }
        best.map(|(t, id)| (id, t))
    }

    /// Left click on an entity: ServerboundAttackPacket (VarInt id) plus a swing.
    pub fn attack_entity(&mut self, id: i32) -> Result<()> {
        let mut w = Writer::new();
        w.varint(id);
        self.conn.send_packet(SB_PLAY_ATTACK, &w.into_vec())?;
        self.conn.send_packet(SB_PLAY_PUNCH, &[])?;
        self.uses += 1;
        Ok(())
    }

    /// Right click on an entity. `hand` is 0 (main) or 1 (offhand) and `location`
    /// is the interaction point sent as an LpVec3; `[0.0, 0.0, 0.0]` is accepted.
    pub fn interact_entity(&mut self, id: i32, hand: i32, location: [f64; 3], shift: bool) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("entity interaction can only be sent in play state".into()));
        }
        if !(0..=1).contains(&hand) {
            return Err(Error::Protocol(format!("bad interaction hand {hand}")));
        }
        let mut w = Writer::new();
        w.varint(id);
        w.varint(hand);
        write_lp_vec3(&mut w, location);
        w.bool(shift);
        self.log(&format!("send interact entity={id} hand={hand} shift={shift}"));
        self.conn.send_packet(SB_PLAY_INTERACT, &w.into_vec())
    }

    /// Hold-to-mine flag: while true the client keeps breaking the block under
    /// the crosshair; releasing aborts the break.
    pub fn set_mining(&mut self, on: bool) { self.mining_held = on; }

    /// Throw one item (all=false) or the whole selected stack (all=true).
    /// The server drops the item without echoing anything back: `ServerPlayer.drop`
    /// updates its remote-slot cache before the next broadcast, so the removal is
    /// predicted locally the same way the vanilla client predicts it.
    pub fn drop_item(&mut self, all: bool) -> Result<()> {
        let action = if all { ACTION_DROP_ALL_ITEMS } else { ACTION_DROP_ITEM };
        self.send_player_action(action, [0, 0, 0], 0, 0)?;
        let slot = self.held_slot;
        let remove = if let Some(stack) = self.inventory.get_mut(&slot) {
            stack.count = if all { 0 } else { stack.count - 1 };
            stack.count <= 0
        } else {
            false
        };
        if remove { self.inventory.remove(&slot); }
        Ok(())
    }

    /// Cast a ray from the eye along the look direction and return the first
    /// solid block within `reach` blocks.
    pub fn raycast(&self, reach: f64) -> Option<RayHit> {
        let pos = self.player.position;
        let origin = [pos[0], pos[1] + crate::player::EYE_HEIGHT, pos[2]];
        let yaw = (self.player.yaw as f64).to_radians();
        let pitch = (self.player.pitch as f64).to_radians();
        let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
        let mut block = [origin[0].floor() as i32, origin[1].floor() as i32, origin[2].floor() as i32];
        if self.block_is_solid(block[0], block[1], block[2]) {
            self.last_hit_dummy();
            return Some(RayHit {
                pos: block,
                face: 1,
                location: [origin[0] as f32, origin[1] as f32, origin[2] as f32],
                inside: true,
            });
        }
        let mut step = [0i32; 3];
        let mut t_max = [f64::INFINITY; 3];
        let mut t_delta = [f64::INFINITY; 3];
        for a in 0..3 {
            if dir[a] > 0.0 {
                step[a] = 1;
                t_max[a] = ((block[a] + 1) as f64 - origin[a]) / dir[a];
                t_delta[a] = 1.0 / dir[a];
            } else if dir[a] < 0.0 {
                step[a] = -1;
                t_max[a] = (block[a] as f64 - origin[a]) / dir[a];
                t_delta[a] = -1.0 / dir[a];
            }
        }
        let face_for = |axis: usize, step: i32| -> u8 {
            match axis {
                0 => if step > 0 { 4 } else { 5 },
                1 => if step > 0 { 0 } else { 1 },
                _ => if step > 0 { 2 } else { 3 },
            }
        };
        let mut t = 0.0;
        for _ in 0..64 {
            let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] { 0 } else if t_max[1] <= t_max[2] { 1 } else { 2 };
            t = t_max[axis];
            if t > reach { return None; }
            block[axis] += step[axis];
            t_max[axis] += t_delta[axis];
            if self.block_is_solid(block[0], block[1], block[2]) {
                return Some(RayHit {
                    pos: block,
                    face: face_for(axis, step[axis]),
                    location: [
                        (origin[0] + dir[0] * t) as f32,
                        (origin[1] + dir[1] * t) as f32,
                        (origin[2] + dir[2] * t) as f32,
                    ],
                    inside: false,
                });
            }
        }
        None
    }

    fn last_hit_dummy(&self) {}

    /// Right click a specific block face (used by the touch UI / tests).
    pub fn use_item_on(&mut self, pos: [i32; 3], face: u8) -> Result<()> {
        if self.state != State::Play {
            return Err(Error::Protocol("use_item can only be sent in play state".into()));
        }
        let seq = self.sequence;
        self.sequence += 1;
        let mut w = Writer::new();
        w.varint(0); // MAIN_HAND
        w.i64(block_pos_long(pos));
        w.varint(face as i32);
        w.f32(0.5);
        w.f32(0.5);
        w.f32(0.5);
        w.bool(false);
        w.bool(false);
        w.varint(seq);
        self.log(&format!("send use_item_on pos={pos:?} face={face} seq={seq}"));
        self.conn.send_packet(SB_PLAY_USE_ITEM_ON, &w.into_vec())?;
        self.conn.send_packet(SB_PLAY_PUNCH, &[])?;
        self.uses += 1;
        self.predict_firework_boost();
        Ok(())
    }

    /// Release the use key (bow draw / crossbow charge) with a zeroed player action.
    pub fn release_use_item(&mut self) -> Result<()> {
        self.send_player_action(ACTION_RELEASE_USE_ITEM, [0, 0, 0], 0, 0)
    }

    /// Right click: place/use against the targeted block, or use the held item
    /// in the air. Returns the block that was targeted, if any.
    pub fn use_item(&mut self) -> Result<Option<RayHit>> {
        let hit = self.raycast(4.5);
        self.last_hit = hit;
        let seq = self.sequence;
        self.sequence += 1;
        let mut w = Writer::new();
        w.varint(0); // MAIN_HAND
        match hit {
            Some(h) => {
                w.i64(block_pos_long(h.pos));
                w.varint(h.face as i32);
                w.f32(h.location[0] - h.pos[0] as f32);
                w.f32(h.location[1] - h.pos[1] as f32);
                w.f32(h.location[2] - h.pos[2] as f32);
                w.bool(h.inside);
                w.bool(false);
                w.varint(seq);
                self.conn.send_packet(SB_PLAY_USE_ITEM_ON, &w.into_vec())?;
            }
            None => {
                w.varint(seq);
                w.f32(self.player.yaw);
                w.f32(self.player.pitch);
                self.conn.send_packet(SB_PLAY_USE_ITEM, &w.into_vec())?;
            }
        }
        self.conn.send_packet(SB_PLAY_PUNCH, &[])?;
        self.uses += 1;
        self.predict_firework_boost();
        Ok(hit)
    }

    fn send_player_action(&mut self, action: u8, pos: [i32; 3], face: u8, seq: i32) -> Result<()> {
        let bytes = crate::serverbound::encode_player_action(action, pos, face, seq);
        self.conn.send_packet(SB_PLAY_PLAYER_ACTION, &bytes)
    }

    fn tick_action(&mut self) -> Result<()> {
        if self.mining_held {
            if self.mining.is_none() {
                let hit = self.raycast(4.5);
                self.last_hit = hit;
                if let Some(h) = hit {
                    let seq = self.sequence;
                    self.sequence += 1;
                    self.send_player_action(ACTION_START_DESTROY_BLOCK, h.pos, h.face, seq)?;
                    self.conn.send_packet(SB_PLAY_PUNCH, &[])?;
                    self.mining = Some(Mining { pos: h.pos, face: h.face, started: Instant::now(), stop_sent: false });
                }
            } else if let Some(m) = self.mining {
                let state = self.world.block_state(m.pos[0], m.pos[1], m.pos[2]);
                if state == 0 {
                    self.mining = None;
                } else if !m.stop_sent && m.started.elapsed() >= Duration::from_millis(650) {
                    let seq = self.sequence;
                    self.sequence += 1;
                    self.send_player_action(ACTION_STOP_DESTROY_BLOCK, m.pos, m.face, seq)?;
                    self.conn.send_packet(SB_PLAY_PUNCH, &[])?;
                    if let Some(mm) = self.mining.as_mut() { mm.stop_sent = true; }
                }
            }
        } else if let Some(m) = self.mining.take() {
            let seq = self.sequence;
            self.sequence += 1;
            self.send_player_action(ACTION_ABORT_DESTROY_BLOCK, m.pos, m.face, seq)?;
        }
        Ok(())
    }

    /// Solid-flag table indexed by global block-state id (built from the model
    /// registry). Empty means "state id != 0 is solid".
    pub fn set_solid_states(&mut self, table: Vec<bool>) { self.solid_states = table; }

    /// Fluid-kind table indexed by block-state id (0 none, 1 water, 2 lava).
    pub fn set_fluid_states(&mut self, table: Vec<u8>) { self.fluid_states = table; }

    /// Fluid kind at a block position according to the fluid table: 0 none, 1 water, 2 lava.
    pub fn fluid_at(&self, x: i32, y: i32, z: i32) -> u8 {
        let s = self.world.block_state(x, y, z);
        self.fluid_states.get(s as usize).copied().unwrap_or(0)
    }

    fn block_is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        let state = self.world.block_state(x, y, z);
        match self.solid_states.get(state as usize) {
            Some(solid) => *solid,
            None => state != 0,
        }
    }

    fn tick_player(&mut self) -> Result<()> {
        if self.respawn_pending {
            return Ok(());
        }
        let flying = self.abilities.can_fly && self.abilities.flying;
        let jump_pressed = self.input.jump && !self.last_input.jump;
        if !self.abilities.can_fly && !self.fall_flying && !self.player.on_ground && !self.player.in_water && self.elytra_glidable() {
            if jump_pressed {
                let now = Instant::now();
                if self.last_elytra_tap.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(300)) {
                    self.player_command(6, 0)?;
                    self.fall_flying = true;
                    self.last_elytra_tap = None;
                } else {
                    self.last_elytra_tap = Some(now);
                }
            } else if self.last_elytra_tap.is_some_and(|t| t.elapsed() > Duration::from_millis(300)) {
                self.last_elytra_tap = None;
            }
        } else {
            self.last_elytra_tap = None;
        }
        let world = &self.world;
        let table = &self.solid_states;
        let solid = |x: i32, y: i32, z: i32| -> bool {
            let state = world.block_state(x, y, z);
            match table.get(state as usize) {
                Some(flag) => *flag,
                None => state != 0,
            }
        };
        let fluids = &self.fluid_states;
        let liquid = |x: i32, y: i32, z: i32| -> u8 {
            let state = world.block_state(x, y, z);
            fluids.get(state as usize).copied().unwrap_or(0)
        };
        let dt = TICK_INTERVAL.as_secs_f64();
        if self.fall_flying {
            if self.firework_boost_ticks > 0.0 {
                let yaw = self.player.yaw.to_radians() as f64;
                let pitch = self.player.pitch.to_radians() as f64;
                let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
                for i in 0..3 { self.player.velocity[i] = (self.player.velocity[i] + look[i] * 34.0) * 0.5; }
                self.firework_boost_ticks -= 1.0;
            }
            self.player.tick_gliding(dt, &solid, &liquid);
        } else {
            self.player.tick_with_fluid_and_flight(dt, &self.input, &solid, &liquid, flying);
        }
        if self.fall_flying && (self.player.on_ground || self.player.in_water || flying || !self.elytra_glidable() || self.respawn_pending) {
            self.fall_flying = false;
            self.firework_boost_ticks = 0.0;
        }
        if self.input != self.last_input {
            let sprint_started = self.input.sprint && !self.last_input.sprint;
            let sprint_stopped = !self.input.sprint && self.last_input.sprint;
            self.conn.send_packet(SB_PLAY_PLAYER_INPUT, &[self.input.flags()])?;
            self.last_input = self.input;
            if sprint_started || sprint_stopped {
                self.player_command(if sprint_started { 1 } else { 2 }, 0)?;
            }
        }
        let p = &self.player;
        let current = (p.position, p.yaw, p.pitch, p.on_ground, p.horizontal_collision);
        let changed = match self.last_sent {
            None => true,
            Some(prev) => {
                let dpos = (prev.0[0] - current.0[0]).abs().max((prev.0[1] - current.0[1]).abs()).max((prev.0[2] - current.0[2]).abs());
                dpos > 1e-4 || (prev.1 - current.1).abs() > 1e-3 || (prev.2 - current.2).abs() > 1e-3 || prev.3 != current.3 || prev.4 != current.4
            }
        };
        if changed {
            let mut w = Writer::new();
            w.f64(current.0[0]); w.f64(current.0[1]); w.f64(current.0[2]);
            w.f32(current.1); w.f32(current.2);
            let mut flags = 0u8;
            if current.3 { flags |= 1; }
            if current.4 { flags |= 2; }
            w.u8(flags);
            self.conn.send_packet(SB_PLAY_MOVE_PLAYER_POS_ROT, &w.into_vec())?;
            self.last_sent = Some(current);
        }
        self.position = Some(self.player.position);
        self.tick_action()?;
        Ok(())
    }

    fn log(&self, msg: &str) { if self.verbose { eprintln!("[xycl-game] {msg}"); } }

    /// Handshake intention packet: protocol version, host, port, next state = LOGIN (2).
    fn send_handshake(&mut self, host: &str, port: u16) -> Result<()> {
        let mut w = Writer::new();
        w.varint(crate::crypto::PROTOCOL_VERSION);
        w.utf(host);
        w.u16(port);
        w.varint(2);
        self.conn.send_packet(0, &w.into_vec())
    }

    fn send_login_hello(&mut self) -> Result<()> {
        let mut w = Writer::new();
        w.utf(&self.username);
        w.uuid(&offline_uuid_bytes(&self.username));
        self.conn.send_packet(SB_LOGIN_HELLO, &w.into_vec())
    }

    /// Pump network packets for up to `duration` (sending client ticks while in play).
    pub fn run_for(&mut self, duration: Duration) -> Result<()> {
        let deadline = Instant::now() + duration;
        self.pump(deadline, &|_| false, true)
    }

    fn pump(&mut self, deadline: Instant, stop: &dyn Fn(&Self) -> bool, timeout_ok: bool) -> Result<()> {
        loop {
            if stop(self) { return Ok(()); }
            if Instant::now() >= deadline {
                if timeout_ok { return Ok(()); }
                return Err(Error::Protocol("timed out waiting for game server".into()));
            }
            match self.conn.try_read_packet()? {
                Some((id, body)) => self.handle_packet(id, &body)?,
                None => {
                    if self.state == State::Play && self.last_tick.elapsed() >= TICK_INTERVAL {
                        // When the server freezes ticking, world animations pause; we still keep
                        // the client tick-end handshake alive so the connection does not time out.
                        if !self.tick_frozen {
                            if !self.is_dead() {
                                self.tick_player()?;
                            }
                            self.particles.tick(TICK_INTERVAL.as_secs_f32());
                            self.entities.tick();
                            let targets = std::mem::take(&mut self.chest_targets);
                            for (pos, target) in &targets {
                                let v = self.chest_open.entry(*pos).or_insert(0.0);
                                if *target { *v = (*v + 0.1).min(1.0); } else { *v = (*v - 0.1).max(0.0); }
                            }
                            let chest_open = &mut self.chest_open;
                            let targets_ref = &targets;
                            chest_open.retain(|p, v| *v > 0.0 || targets_ref.get(p).copied().unwrap_or(false));
                            self.chest_targets = targets;
                            if self.title_ticks > 0 {
                                self.title_ticks -= 1;
                                if self.title_ticks == 0 { self.title = None; self.subtitle = None; }
                            }
                            if self.action_bar_ticks > 0 {
                                self.action_bar_ticks -= 1;
                                if self.action_bar_ticks == 0 { self.action_bar = None; }
                            }
                            for e in &mut self.effects { if e.2 > 0 { e.2 -= 1; } }
                            self.effects.retain(|e| e.2 > 0);
                            for c in &mut self.cooldowns { c.1 -= 1; }
                            self.cooldowns.retain(|c| c.1 > 0);
                        }
                        self.conn.send_packet(SB_PLAY_CLIENT_TICK_END, &[])?;
                        self.last_tick = Instant::now();
                    }
                }
            }
        }
    }

    fn handle_packet(&mut self, id: i32, body: &[u8]) -> Result<()> {
        self.log(&format!("recv state={:?} id={id} len={}", self.state, body.len()));
        let mut r = Reader::new(body);
        match self.state {
            State::Login => self.handle_login(id, &mut r),
            State::Configuration => self.handle_configuration(id, &mut r),
            State::Play => self.handle_play(id, &mut r),
        }
        .map_err(|e| Error::Protocol(format!("state={:?} id={id} len={}: {e}", self.state, body.len())))
    }

    fn handle_login(&mut self, id: i32, r: &mut Reader<'_>) -> Result<()> {
        match id {
            CB_LOGIN_DISCONNECT => { let reason = r.read_utf(32767)?; Err(Error::Disconnected(reason)) }
            CB_LOGIN_KEY => {
                let salt = r.read_i64()?;
                let server_name = r.read_utf(20)?;
                let server_spki = r.read_byte_array(384)?;
                let should_authenticate = r.read_bool()?;
                self.log(&format!("key packet salt={salt} server_name={server_name} auth={should_authenticate}"));
                let kx = KeyExchange::client(&self.username, &server_name, salt, &server_spki, should_authenticate)?;
                if should_authenticate {
                    let digest = kx.join_server_digest()?;
                    match &self.join_server {
                        Some(callback) => callback(&digest).map_err(Error::Auth)?,
                        None => return Err(Error::Auth("server is online-mode, but this session has no Microsoft account token for joinServer".into())),
                    }
                }
                let signature = kx.integrity_digest()?;
                let (s2c, c2s) = iv_pair(&signature)?;
                self.iv_server_to_client = s2c;
                self.iv_client_to_server = c2s;
                let mut w = Writer::new();
                w.varint(kx.client_spki.len() as i32);
                w.bytes(&kx.client_spki);
                w.bytes(&signature);
                self.conn.send_packet(SB_LOGIN_KEY, &w.into_vec())?;
                self.pending_keys = Some(PendingKeys { a_to_b: kx.a_to_b, b_to_a: kx.b_to_a });
                Ok(())
            }
            CB_LOGIN_FINISHED => {
                let _uuid = r.read_uuid()?;
                let _name = r.read_utf(16)?;
                let prop_count = r.read_varint()?;
                if prop_count < 0 || prop_count > 64 { return Err(Error::Protocol(format!("bad profile property count {prop_count}"))); }
                for _ in 0..prop_count {
                    let _k = r.read_utf(64)?; let _v = r.read_utf(32767)?;
                    if r.read_bool()? { let _sig = r.read_utf(32767)?; }
                }
                let _session = r.read_uuid()?;
                let options = r.read_u8()?;
                self.log(&format!("login finished options={options}"));
                self.apply_inbound_options(options)?;
                self.conn.send_packet(SB_LOGIN_ACKNOWLEDGED, &[])?;
                self.apply_outbound_options(options)?;
                if options & 1 != 0 { self.pending_keys = None; }
                self.state = State::Configuration;
                self.send_configuration_start()
            }
            CB_LOGIN_SETUP_COMPRESSION => {
                self.pending_compression = r.read_varint()?;
                self.log(&format!("compression threshold={}", self.pending_compression));
                Ok(())
            }
            CB_LOGIN_CUSTOM_QUERY => {
                let tx = r.read_varint()?;
                let mut w = Writer::new(); w.varint(tx); w.bool(false);
                self.conn.send_packet(SB_LOGIN_CUSTOM_QUERY_ANSWER, &w.into_vec())
            }
            CB_LOGIN_COOKIE_REQUEST => {
                self.handle_cookie_request(r, SB_LOGIN_COOKIE_RESPONSE)
            }
            CB_LOGIN_APPLY_OPTIONS => {
                let options = r.read_u8()?;
                self.log(&format!("apply options={options}"));
                self.apply_inbound_options(options)?;
                self.conn.send_packet(SB_LOGIN_OPTIONS_APPLIED, &[])?;
                self.apply_outbound_options(options)?;
                if options & 1 != 0 { self.pending_keys = None; }
                Ok(())
            }
            other => { self.log(&format!("ignoring login packet id {other} ({} bytes)", r.remaining())); Ok(()) }
        }
    }

    fn apply_inbound_options(&mut self, options: u8) -> Result<()> {
        if options & 1 != 0 {
            let keys = self.pending_keys.as_ref().ok_or_else(|| Error::Protocol("encryption requested without key exchange".into()))?;
            self.conn.enable_inbound_encryption(keys.a_to_b, self.iv_server_to_client);
        }
        if options & 2 != 0 {
            if self.pending_compression < 0 { return Err(Error::Protocol("compression requested without threshold".into())); }
            self.conn.enable_inbound_compression(self.pending_compression);
        }
        Ok(())
    }

    fn apply_outbound_options(&mut self, options: u8) -> Result<()> {
        if options & 1 != 0 {
            let keys = self.pending_keys.as_ref().ok_or_else(|| Error::Protocol("encryption requested without key exchange".into()))?;
            self.conn.enable_outbound_encryption(keys.b_to_a, self.iv_client_to_server);
        }
        if options & 2 != 0 {
            if self.pending_compression < 0 { return Err(Error::Protocol("compression requested without threshold".into())); }
            self.conn.enable_outbound_compression(self.pending_compression);
        }
        Ok(())
    }

    fn send_configuration_start(&mut self) -> Result<()> {
        // BrandPayload
        let mut w = Writer::new(); w.utf("minecraft:brand"); w.utf("xycl");
        self.conn.send_packet(SB_CFG_CUSTOM_PAYLOAD, &w.into_vec())?;
        // ModListPayload (empty map)
        let mut w = Writer::new(); w.utf("minecraft:mod_list"); w.varint(0);
        self.conn.send_packet(SB_CFG_CUSTOM_PAYLOAD, &w.into_vec())?;
        // ClientInformation: en_us, view distance 2, FULL chat, colors, model 0, RIGHT hand, no filtering, no listing, ALL particles
        let mut w = Writer::new();
        w.utf("en_us"); w.u8(2); w.varint(0); w.bool(true); w.u8(0); w.varint(1); w.bool(false); w.bool(false); w.varint(0);
        self.conn.send_packet(SB_CFG_CLIENT_INFORMATION, &w.into_vec())
    }

    /// ClientboundTrackedWaypointPacket (142): Operation byte (0 TRACK, 1 UNTRACK, 2 UPDATE)
    /// followed by a TrackedWaypoint: Either<UUID, String> id, Waypoint.Icon
    /// (style Identifier + optional RGB int), Type enum byte, then per-type contents.
    fn handle_waypoint(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let (op, id, wp) = decode_waypoint(r)?;
        match op {
            1 => { self.waypoints.remove(&id); }
            0 | 2 => { self.waypoints.insert(id, wp); }
            other => self.log(&format!("waypoint op {other}")),
        }
        Ok(())
    }

    /// Respond to a CookieRequest with the stored payload, or an explicit absence.
    fn handle_cookie_request(&mut self, r: &mut Reader<'_>, response_id: i32) -> Result<()> {
        let key = r.read_utf(32767)?;
        let body = encode_cookie_response(&self.cookies, &key);
        self.conn.send_packet(response_id, &body)
    }

    /// ClientboundCustomPayloadPacket: channel identifier followed by the payload.
    fn handle_custom_payload(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let channel = r.read_utf(32767)?;
        if channel == "minecraft:brand" {
            let brand = r.read_utf(32767)?;
            self.server_brand = brand.clone();
            self.log(&format!("server brand: {brand}"));
        } else {
            let len = r.remaining();
            self.log(&format!("custom payload {channel} ({len} bytes)"));
            self.custom_payloads.push_back((channel, len));
            while self.custom_payloads.len() > 16 { self.custom_payloads.pop_front(); }
        }
        Ok(())
    }

    /// ClientboundPostEffectsPacket: list of post effect identifiers.
    fn handle_post_effects(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let list = decode_post_effects(r)?;
        self.log(&format!("post effects: {list:?}"));
        self.post_effects = list;
        Ok(())
    }

    /// ClientboundServerLinksPacket: (known type id or component label, url) entries.
    fn handle_server_links(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let links = decode_server_links(r)?;
        self.log(&format!("server links: {:?}", links.iter().map(|(l, u)| format!("{l} -> {u}")).collect::<Vec<_>>()));
        self.server_links = links;
        Ok(())
    }

    /// ClientboundCommandsPacket: argument/literal node tree with root wire index.
    fn handle_commands(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let tree = crate::commands::decode_commands(r)?;
        let nodes = tree.nodes.len();
        let root = tree.root;
        self.command_tree = Some(tree);
        self.log(&format!("command tree nodes={nodes} root={root}"));
        Ok(())
    }

    fn handle_configuration(&mut self, id: i32, r: &mut Reader<'_>) -> Result<()> {
        match id {
            CB_CFG_COOKIE_REQUEST => {
                self.handle_cookie_request(r, SB_CFG_COOKIE_RESPONSE)
            }
            CB_CFG_CUSTOM_PAYLOAD => self.handle_custom_payload(r),
            CB_CFG_DISCONNECT => { let reason = read_component(r)?; Err(Error::Disconnected(reason)) }
            CB_CFG_FINISH_CONFIGURATION => {
                self.conn.send_packet(SB_CFG_FINISH_CONFIGURATION, &[])?;
                self.state = State::Play;
                self.last_tick = Instant::now();
                self.log("configuration finished, switching to play");
                Ok(())
            }
            CB_CFG_KEEP_ALIVE => {
                let id = r.read_i64()?;
                let mut w = Writer::new(); w.i64(id);
                self.conn.send_packet(SB_CFG_KEEP_ALIVE, &w.into_vec())
            }
            CB_CFG_PING => {
                let id = r.read_i32()?;
                let mut w = Writer::new(); w.i32(id);
                self.conn.send_packet(SB_CFG_PONG, &w.into_vec())
            }
            CB_CFG_RESET_CHAT => { self.log("configuration reset chat state"); Ok(()) }
            CB_CFG_UPDATE_TAGS => {
                let groups = decode_update_tags(r)?;
                let count = groups.len();
                for (registry, tags) in groups {
                    self.tags.insert(registry, tags);
                }
                self.log(&format!("configuration tags received registries={count}"));
                Ok(())
            }
            CB_CFG_REGISTRY_DATA => {
                let key = self.registries.read_packet(r)?.to_string();
                self.log(&format!("registry {key} entries={}", self.registries.len(&key)));
                Ok(())
            }
            CB_CFG_SELECT_KNOWN_PACKS => {
                // We rely only on built-in 26.4 data; acknowledge with an empty selection.
                self.conn.send_packet(SB_CFG_SELECT_KNOWN_PACKS, &[0])
            }
            CB_CFG_CODE_OF_CONDUCT => {
                let _code = r.read_utf(65535)?;
                self.conn.send_packet(SB_CFG_ACCEPT_CODE_OF_CONDUCT, &[])
            }
            CB_CFG_POST_EFFECTS => self.handle_post_effects(r),
            CB_CFG_STORE_COOKIE => {
                let (key, payload) = decode_store_cookie(r)?;
                self.cookies.insert(key, payload);
                Ok(())
            }
            CB_CFG_TRANSFER => {
                let target = decode_transfer(r)?;
                self.log(&format!("server requested transfer to {}:{} ({} properties)", target.host, target.port, target.properties.len()));
                self.transfer = Some(target);
                Ok(())
            }
            CB_CFG_UPDATE_ENABLED_FEATURES => {
                let features = decode_enabled_features(r)?;
                let count = features.len();
                self.log(&format!("enabled features: {count}"));
                self.enabled_features = features;
                Ok(())
            }
            CB_CFG_CUSTOM_REPORT_DETAILS => {
                self.custom_report_details.clear();
                for (key, value) in decode_custom_report_details(r)? { self.custom_report_details.insert(key, value); }
                self.log(&format!("custom report details: {} entries", self.custom_report_details.len()));
                Ok(())
            }
            CB_CFG_SERVER_LINKS => self.handle_server_links(r),
            CB_CFG_CLEAR_DIALOG => { self.set_dialog(None); Ok(()) }
            CB_CFG_SHOW_DIALOG => {
                let nbt = read_nbt(r)?;
                self.show_dialog_source(crate::dialog::DialogRef::Inline(nbt));
                Ok(())
            }
            CB_CFG_COMMANDS => self.handle_commands(r),
            CB_CFG_RESOURCE_PACK_PUSH => self.handle_resource_pack_push(r, SB_CFG_RESOURCE_PACK),
            CB_CFG_RESOURCE_PACK_POP => self.handle_resource_pack_pop(r),
            other => { self.log(&format!("ignoring configuration packet id {other} ({} bytes)", r.remaining())); Ok(()) }
        }
    }

    /// 26.4 ResourcePackPush: UUID, url, hash(<=40), required, optional prompt component.
    /// The native client does not apply server resource packs yet; acknowledge the pack so the
    /// server does not wait for a response, and log it for diagnostics.
    fn handle_resource_pack_push(&mut self, r: &mut Reader<'_>, response_id: i32) -> Result<()> {
        let (id, url, hash, required, prompt) = parse_resource_pack_push(r)?;
        self.log(&format!("resource pack push url={url} hash={hash} required={required} prompt={prompt:?}"));
        self.pending_resource_packs.push((id, url.clone(), hash.clone()));
        let mut w = Writer::new();
        w.bytes(&id);
        w.varint(3); // ACCEPTED
        self.conn.send_packet(response_id, &w.into_vec())?;
        let mut w = Writer::new();
        w.bytes(&id);
        w.varint(0); // SUCCESSFULLY_LOADED
        self.conn.send_packet(response_id, &w.into_vec())
    }

    fn handle_resource_pack_pop(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let has_id = r.read_bool()?;
        if has_id { let _ = r.read_uuid()?; }
        if !has_id { self.pending_resource_packs.clear(); }
        self.log(&format!("resource pack pop all={}", !has_id));
        Ok(())
    }

    fn handle_level_event(&mut self, event: i32, pos: [i32; 3], data: i32) {
        let center = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        match event {
            2000 => self.particles.spawn_burst(center, [0.55, 0.55, 0.55], 12, 0.6, crate::particles::particle_texture("smoke")),
            2001 => {
                // Block break: data is the block state id; color is a neutral gray debris burst.
                self.particles.spawn_burst(center, [0.6, 0.6, 0.6], 18, 1.6, None);
            }
            2002 => self.particles.spawn_burst(center, [0.35, 0.55, 0.95], 16, 1.2, crate::particles::particle_texture("splash")),
            1009 => {
                self.sounds.push_back(SoundEvent {
                    event: "minecraft:block.fire.extinguish".into(),
                    source: 4,
                    pos: center,
                    entity: None,
                    volume: 0.5,
                    pitch: 1.0,
                    seed: 0,
                });
                while self.sounds.len() > 64 { self.sounds.pop_front(); }
            }
            _ => {
                let _ = data;
                self.log(&format!("level event {event} at {pos:?}"));
            }
        }
    }

    fn handle_play(&mut self, id: i32, r: &mut Reader<'_>) -> Result<()> {
        match id {
            CB_PLAY_LEVEL_PARTICLES => {
                if let Err(e) = self.particles.handle_particle_packet(r) {
                    self.log(&format!("ignored particle packet: {e}"));
                }
                Ok(())
            }
            CB_PLAY_SOUND => {
                let mut ev = read_sound_packet(r)?;
                self.sounds.push_back(ev);
                while self.sounds.len() > 64 { self.sounds.pop_front(); }
                Ok(())
            }
            CB_PLAY_SOUND_ENTITY => {
                let mut ev = read_sound_entity_packet(r)?;
                if let Some(entity) = ev.entity {
                    if let Some(e) = self.entities.map.get(&entity) {
                        ev.pos = e.pos;
                    } else if let Some(p) = self.position {
                        ev.pos = p;
                    } else {
                        self.sounds.push_back(ev);
                        return Ok(());
                    }
                }
                self.sounds.push_back(ev);
                while self.sounds.len() > 64 { self.sounds.pop_front(); }
                Ok(())
            }
            CB_PLAY_STOP_SOUND => {
                let stop = read_stop_sound_packet(r)?;
                if stop.event.is_none() && stop.source.is_none() {
                    self.sounds.clear();
                } else {
                    self.sounds.retain(|ev| {
                        let source_matches = stop.source.is_none_or(|s| s == ev.source);
                        let event_matches = stop.event.as_deref().is_none_or(|n| n == ev.event);
                        !(source_matches && event_matches)
                    });
                }
                self.stop_sounds.push_back(stop);
                while self.stop_sounds.len() > 16 { self.stop_sounds.pop_front(); }
                Ok(())
            }
            CB_PLAY_EXPLODE => {
                // ClientboundExplodePacket: center (3 doubles), power (f32), blockCount (i32), then
                // optional particle/sound/weighted-list payloads that only affect visuals we imitate.
                let x = r.read_f64()?;
                let y = r.read_f64()?;
                let z = r.read_f64()?;
                let power = r.read_f32()?;
                self.particles.spawn_explosion([x, y, z], power);
                self.sounds.push_back(SoundEvent {
                    event: "minecraft:entity.generic.explode".into(),
                    source: 0,
                    pos: [x, y, z],
                    entity: None,
                    volume: 4.0,
                    pitch: 0.7 + (((x + y + z).sin() * 0.5 + 0.5) as f32) * 0.14,
                    seed: 0,
                });
                while self.sounds.len() > 64 { self.sounds.pop_front(); }
                Ok(())
            }
            CB_PLAY_LEVEL_EVENT => {
                let event = r.read_i32()?;
                let packed = r.read_i64()?;
                let data = r.read_i32()?;
                let _global = r.read_bool()?;
                let p = unpack_block_pos(packed);
                self.handle_level_event(event, p, data);
                Ok(())
            }
            CB_PLAY_COOLDOWN => {
                let group = r.read_utf(32767)?;
                let duration = r.read_varint()?;
                self.cooldowns.retain(|c| c.0 != group);
                if duration > 0 { self.cooldowns.push((group, duration)); }
                Ok(())
            }
            CB_PLAY_CHANGE_DIFFICULTY => {
                self.difficulty = r.read_varint()?;
                self.difficulty_locked = r.read_bool()?;
                self.log(&format!("difficulty={} locked={}", self.difficulty, self.difficulty_locked));
                Ok(())
            }
            CB_PLAY_DELETE_CHAT => {
                // MessageSignature.Packed: id+1 (0 means a full 256-byte signature follows).
                let packed = r.read_varint()?;
                if packed == 0 { let _signature = r.read_bytes(256)?; }
                Ok(())
            }
            CB_PLAY_DISGUISED_CHAT => {
                let message = read_component(r)?;
                let _chat_type = r.read_varint()?;
                let name = read_component(r)?;
                let _target = if r.read_bool()? { Some(read_component(r)?) } else { None };
                let text = if name.is_empty() { message } else { format!("{name}: {message}") };
                self.chat.push_back(text);
                while self.chat.len() > 50 { self.chat.pop_front(); }
                Ok(())
            }
            CB_PLAY_ADD_TRANSIENT_BLOCK => {
                let packed = r.read_i64()?;
                let state = r.read_varint()? as u32;
                self.transient_blocks.insert(unpack_block_pos(packed), state);
                Ok(())
            }
            CB_PLAY_MOVE_VEHICLE => {
                let _x = r.read_f64()?; let _y = r.read_f64()?; let _z = r.read_f64()?;
                let _yaw = r.read_f32()?; let _pitch = r.read_f32()?;
                Ok(())
            }
            CB_PLAY_OPEN_BOOK => {
                self.open_book = Some(r.read_varint()?);
                self.log(&format!("open book hand={:?}", self.open_book));
                Ok(())
            }
            CB_PLAY_OPEN_SIGN_EDITOR => {
                let packed = r.read_i64()?;
                let slot = r.read_varint()?;
                let pos = unpack_block_pos(packed);
                self.sign_editor = Some((pos, slot == 1));
                self.log(&format!("open sign editor pos={pos:?} front={}", slot == 1));
                Ok(())
            }
            CB_PLAY_PONG_RESPONSE => {
                let time = r.read_i64()?;
                self.pong_time = Some(time);
                Ok(())
            }
            CB_PLAY_PLAYER_COMBAT_END => {
                let _duration = r.read_varint()?;
                self.in_combat = false;
                Ok(())
            }
            CB_PLAY_PLAYER_COMBAT_ENTER => {
                self.in_combat = true;
                Ok(())
            }
            CB_PLAY_PLAYER_LOOK_AT => {
                let _from = r.read_varint()?;
                let _x = r.read_f64()?; let _y = r.read_f64()?; let _z = r.read_f64()?;
                if r.read_bool()? {
                    let _entity = r.read_varint()?;
                    let _to = r.read_varint()?;
                }
                Ok(())
            }
            CB_PLAY_SERVER_DATA => {
                let motd = read_component(r)?;
                let icon = if r.read_bool()? { Some(r.read_byte_array(1 << 20)?) } else { None };
                self.server_motd = motd;
                self.log(&format!("server data motd={} icon_bytes={}", self.server_motd, icon.map(|b| b.len()).unwrap_or(0)));
                Ok(())
            }
            CB_PLAY_SET_CAMERA => {
                self.camera_entity = Some(r.read_varint()?);
                Ok(())
            }
            CB_PLAY_SET_DEFAULT_SPAWN_POSITION => {
                let dimension = r.read_utf(32767)?;
                let packed = r.read_i64()?;
                let yaw = r.read_f32()?;
                let pitch = r.read_f32()?;
                let pos = unpack_block_pos(packed);
                self.spawn_position = Some((pos, yaw, pitch));
                self.log(&format!("spawn position {pos:?} in {dimension} yaw={yaw} pitch={pitch}"));
                Ok(())
            }
            CB_PLAY_SET_ENTITY_LINK => {
                let source = r.read_i32()?;
                let dest = r.read_i32()?;
                self.log(&format!("entity link {source} -> {dest}"));
                Ok(())
            }
            CB_PLAY_SET_PASSENGERS => {
                let vehicle = r.read_varint()?;
                let count = r.read_varint()?.max(0);
                let mut passengers = Vec::with_capacity(count.min(64) as usize);
                for _ in 0..count { passengers.push(r.read_varint()?); }
                self.log(&format!("passengers vehicle={vehicle} ids={passengers:?}"));
                Ok(())
            }
            CB_PLAY_SET_SIMULATION_DISTANCE => {
                self.simulation_distance = r.read_varint()?;
                self.log(&format!("simulation distance={}", self.simulation_distance));
                Ok(())
            }
            CB_PLAY_SET_TITLES_ANIMATION => {
                let fade_in = r.read_i32()?;
                let stay = r.read_i32()?;
                let fade_out = r.read_i32()?;
                self.title_times = [fade_in, stay, fade_out];
                Ok(())
            }
            CB_PLAY_SWING_ANIMATION => {
                let entity = r.read_varint()?;
                let hand = r.read_varint()?;
                let _kind = r.read_varint()?;
                let duration = r.read_varint()?;
                if let Some(e) = self.entities.map.get_mut(&entity) {
                    e.swing_ticks = duration.clamp(0, 255) as u8;
                    e.swing_offhand = hand == 1;
                }
                Ok(())
            }
            CB_PLAY_PROJECTILE_POWER => {
                let id = r.read_varint()?;
                let power = r.read_f64()?;
                self.log(&format!("projectile power id={id} power={power}"));
                Ok(())
            }
            CB_PLAY_HURT_ANIMATION => {
                let id = r.read_varint()?;
                let _yaw = r.read_f32()?;
                if let Some(e) = self.entities.map.get_mut(&id) { e.hurt_ticks = 10; }
                Ok(())
            }
            CB_PLAY_PLAYER_ROTATION => {
                let y_rot = r.read_f32()?;
                let rel_y = r.read_bool()?;
                let x_rot = r.read_f32()?;
                let rel_x = r.read_bool()?;
                self.player.yaw = wrap_degrees(if rel_y { self.player.yaw + y_rot } else { y_rot });
                self.player.pitch = (if rel_x { self.player.pitch + x_rot } else { x_rot }).clamp(-90.0, 90.0);
                Ok(())
            }
            CB_PLAY_REMOVE_MOB_EFFECT => {
                let entity = r.read_varint()?;
                let effect = r.read_varint()?;
                let name = crate::builtin::mob_effect_name(effect.max(0) as u32).unwrap_or("minecraft:unknown");
                if self.player_id == Some(entity) { self.effects.retain(|e| e.0 != name); }
                Ok(())
            }
            CB_PLAY_UPDATE_ATTRIBUTES => {
                let entity = r.read_varint()?;
                self.log(&format!("attributes update for entity {entity} (ignored)"));
                Ok(())
            }
            CB_PLAY_UPDATE_MOB_EFFECT => {
                let entity = r.read_varint()?;
                let effect = r.read_varint()?;
                let amplifier = r.read_varint()?;
                let duration = r.read_varint()?;
                let flags = r.read_u8()?;
                let name = crate::builtin::mob_effect_name(effect.max(0) as u32).unwrap_or("minecraft:unknown").to_string();
                if self.player_id == Some(entity) {
                    if let Some(e) = self.effects.iter_mut().find(|e| e.0 == name) {
                        e.1 = amplifier; e.2 = duration; e.3 = flags;
                    } else {
                        self.effects.push((name, amplifier, duration, flags));
                    }
                }
                Ok(())
            }
            CB_PLAY_BLOCK_CHANGED_ACK => {
                self.acked_sequence = r.read_varint()?;
                Ok(())
            }
            CB_PLAY_BLOCK_DESTRUCTION => {
                let id = r.read_varint()?;
                let packed = r.read_i64()?;
                let progress = r.read_u8()?;
                if progress >= 10 {
                    self.block_destroying.remove(&id);
                } else {
                    self.block_destroying.insert(id, (unpack_block_pos(packed), progress));
                }
                Ok(())
            }
            CB_PLAY_BLOCK_UPDATE => {
                let packed = r.read_i64()?;
                let state = r.read_varint()? as u32;
                let pos = unpack_block_pos(packed);
                if self.world.set_block_state(pos[0], pos[1], pos[2], state) {
                    self.block_updates += 1;
                    if state == 0 {
                        if let Some(m) = self.mining {
                            if m.pos == pos { self.mining = None; self.blocks_destroyed += 1; }
                        }
                    }
                }
                Ok(())
            }
            CB_PLAY_BLOCK_EVENT => {
                let packed = r.read_i64()?;
                let action = r.read_u8()?;
                let param = r.read_u8()?;
                // BlockAction: action 1 on chests carries the number of players with the lid open.
                if action == 1 {
                    let pos = unpack_block_pos(packed);
                    self.chest_targets.insert(pos, param > 0);
                    self.log(&format!("chest event pos={pos:?} open={}", param > 0));
                }
                Ok(())
            }
            CB_PLAY_BLOCK_ENTITY_DATA => {
                let packed = r.read_i64()?;
                let kind = r.read_varint()?;
                let nbt = crate::nbt::read_nbt(r)?;
                let pos = unpack_block_pos(packed);
                self.world.set_block_entity(pos[0], pos[1], pos[2], kind, nbt);
                Ok(())
            }
            CB_PLAY_SECTION_BLOCKS_UPDATE => {
                let packed = r.read_i64()? as u64;
                let sx = sign_extend(packed >> 42, 22) as i32;
                let sy = sign_extend(packed & 0xF_FFFF, 20) as i32;
                let sz = sign_extend((packed >> 20) & 0x3F_FFFF, 22) as i32;
                let count = r.read_varint()?;
                if count < 0 || count > 4096 { return Err(Error::Protocol(format!("bad section update count {count}"))); }
                for _ in 0..count {
                    let change = read_var_long(r)? as u64;
                    let local = (change & 0xFFF) as usize;
                    let state = (change >> 12) as u32;
                    let x = sx * 16 + (local & 15) as i32;
                    let z = sz * 16 + ((local >> 4) & 15) as i32;
                    let y = sy * 16 + ((local >> 8) & 15) as i32;
                    if self.world.set_block_state(x, y, z, state) {
                        self.block_updates += 1;
                        if state == 0 {
                            if let Some(m) = self.mining {
                                if m.pos == [x, y, z] { self.mining = None; self.blocks_destroyed += 1; }
                            }
                        }
                    }
                }
                Ok(())
            }
            CB_PLAY_CHUNK_BATCH_FINISHED => {
                let batch_size = r.read_varint()?;
                let mut w = Writer::new(); w.f32(1.0);
                self.conn.send_packet(SB_PLAY_CHUNK_BATCH_RECEIVED, &w.into_vec())?;
                self.log(&format!("chunk batch finished size={batch_size}"));
                Ok(())
            }
            CB_PLAY_CHUNK_BATCH_START => Ok(()),
            CB_PLAY_CHUNKS_BIOMES => {
                let entries = decode_chunk_biomes(r)?;
                let count = entries.len();
                for (pos, data) in entries {
                    self.chunk_biomes.insert(pos, data);
                }
                self.log(&format!("chunk biomes received count={count}"));
                Ok(())
            }
            CB_PLAY_DISCONNECT => { let reason = read_component(r)?; Err(Error::Disconnected(reason)) }
            CB_PLAY_FORGET_LEVEL_CHUNK => {
                let packed = r.read_i64()? as u64;
                let x = packed as i32;
                let z = (packed >> 32) as i32;
                self.world.forget(x, z);
                Ok(())
            }
            CB_PLAY_KEEP_ALIVE => {
                let id = r.read_i64()?;
                let mut w = Writer::new(); w.i64(id);
                self.conn.send_packet(SB_PLAY_KEEP_ALIVE, &w.into_vec())
            }
            CB_PLAY_LEVEL_CHUNK_WITH_LIGHT => {
                let x = r.read_i32()?;
                let z = r.read_i32()?;
                let mut chunk = read_chunk_data(r, x, z, self.world.section_count)?;
                let light = read_light(r)?;
                if r.remaining() != 0 {
                    return Err(Error::Protocol(format!("chunk-with-light packet has {} trailing bytes", r.remaining())));
                }
                chunk.light = Some(light);
                let (sky, block) = decode_light(chunk.light.as_ref().unwrap(), chunk.sections.len());
                chunk.sky_light = sky;
                chunk.block_light = block;
                self.world.insert_chunk(chunk);
                self.chunks_received += 1;
                Ok(())
            }
            CB_PLAY_LIGHT_UPDATE => {
                let x = r.read_varint()?;
                let z = r.read_varint()?;
                let light = read_light(r)?;
                self.world.set_light(x, z, light);
                Ok(())
            }
            CB_PLAY_PING => {
                let id = r.read_i32()?;
                let mut w = Writer::new(); w.i32(id);
                self.conn.send_packet(SB_PLAY_PONG, &w.into_vec())
            }
            CB_PLAY_PLAYER_POSITION => {
                let tp_id = r.read_varint()?;
                let x = r.read_f64()?; let y = r.read_f64()?; let z = r.read_f64()?;
                let dx = r.read_f64()?; let dy = r.read_f64()?; let dz = r.read_f64()?;
                let y_rot = r.read_f32()?; let x_rot = r.read_f32()?;
                let relatives = r.read_i32()?;
                let cur = self.player.position;
                let npos = [
                    if relatives & 1 != 0 { cur[0] + x } else { x },
                    if relatives & 2 != 0 { cur[1] + y } else { y },
                    if relatives & 4 != 0 { cur[2] + z } else { z },
                ];
                let cur_v = self.player.velocity;
                self.player.velocity = [
                    if relatives & 32 != 0 { cur_v[0] + dx } else { dx },
                    if relatives & 64 != 0 { cur_v[1] + dy } else { dy },
                    if relatives & 128 != 0 { cur_v[2] + dz } else { dz },
                ];
                self.player.position = npos;
                self.player.yaw = if relatives & 8 != 0 { self.player.yaw + y_rot } else { y_rot };
                self.player.pitch = (if relatives & 16 != 0 { self.player.pitch + x_rot } else { x_rot }).clamp(-90.0, 90.0);
                self.position = Some(npos);
                self.last_sent = None;
                self.respawn_pending = false;
                let mut w = Writer::new();
                w.varint(tp_id); w.f64(npos[0]); w.f64(npos[1]); w.f64(npos[2]); w.f32(self.player.yaw); w.f32(self.player.pitch);
                self.log(&format!("teleport id={tp_id} pos=({},{},{}) rot=({},{}) rel={relatives}", npos[0], npos[1], npos[2], self.player.yaw, self.player.pitch));
                self.conn.send_packet(SB_PLAY_ACCEPT_TELEPORTATION, &w.into_vec())
            }
            CB_PLAY_PLAYER_CHAT => {
                let _global_index = r.read_varint()?;
                let _sender = r.read_uuid()?;
                let _index = r.read_varint()?;
                if r.read_bool()? {
                    let _signature = r.read_bytes(256)?;
                }
                let content = r.read_utf(256)?;
                let _timestamp = r.read_i64()?;
                let _salt = r.read_i64()?;
                let last_seen = r.read_varint()?;
                if last_seen < 0 || last_seen > 20 {
                    return Err(Error::Protocol(format!("bad last-seen count {last_seen}")));
                }
                for _ in 0..last_seen {
                    let packed_id = r.read_varint()?;
                    if packed_id == 0 {
                        let _signature = r.read_bytes(256)?;
                    }
                }
                let unsigned_content = if r.read_bool()? { Some(read_component(r)?) } else { None };
                let filter_type = r.read_varint()?;
                if filter_type == 2 {
                    let _mask = r.read_byte_array(1 << 20)?;
                }
                let _chat_type = r.read_varint()?;
                let name = read_component(r)?;
                let _target_name = if r.read_bool()? { Some(read_component(r)?) } else { None };
                let body = unsigned_content.unwrap_or(content);
                let text = if name.is_empty() { body } else { format!("{name}: {body}") };
                self.log(&format!("player chat: {text}"));
                self.chat.push_back(text);
                while self.chat.len() > 50 { self.chat.pop_front(); }
                Ok(())
            }
            CB_PLAY_SET_HEALTH => {
                self.health = r.read_f32()?;
                self.food = r.read_varint()?;
                self.saturation = r.read_f32()?;
                self.log(&format!("health={} food={} saturation={}", self.health, self.food, self.saturation));
                Ok(())
            }
            CB_PLAY_SET_HELD_SLOT => {
                self.held_slot = r.read_varint()?;
                Ok(())
            }
            CB_PLAY_PLAYER_ABILITIES => {
                let flags = r.read_u8()?;
                let flying_speed = r.read_f32()?;
                let walking_speed = r.read_f32()?;
                self.abilities = Abilities {
                    invulnerable: flags & 1 != 0,
                    flying: flags & 2 != 0,
                    can_fly: flags & 4 != 0,
                    instabuild: flags & 8 != 0,
                    flying_speed,
                    walking_speed,
                };
                Ok(())
            }
            CB_PLAY_PLAYER_COMBAT_KILL => {
                let _player_id = r.read_varint()?;
                let message = read_component(r)?;
                self.log(&format!("death message: {message}"));
                if !message.trim().is_empty() {
                    self.chat.push_back(message.clone());
                    while self.chat.len() > 50 { self.chat.pop_front(); }
                }
                self.death_message = Some(message);
                self.health = 0.0;
                self.mining = None;
                self.fall_flying = false;
                self.firework_boost_ticks = 0.0;
                Ok(())
            }
            CB_PLAY_RESPAWN => {
                let (dimension, game_type) = read_spawn_info(r)?;
                let _data_kept = r.read_u8()?;
                self.log(&format!("respawn dimension={dimension} game_mode={game_type}"));
                self.dimension = Some(dimension);
                self.game_mode = game_type;
                self.death_message = None;
                self.health = 20.0;
                self.food = 20;
                self.world = World::default();
                self.entities = Entities::default();
                self.block_destroying.clear();
                self.mining = None;
                self.last_hit = None;
                self.last_sent = None;
                self.respawn_pending = true;
                self.fall_flying = false;
                self.firework_boost_ticks = 0.0;
                self.last_elytra_tap = None;
                Ok(())
            }
            CB_PLAY_GAME_EVENT => {
                let event = r.read_u8()?;
                let param = r.read_f32()?;
                self.log(&format!("game event {event} param={param}"));
                match event {
                    1 => self.is_raining = true,
                    2 => { self.is_raining = false; self.rain_level = 0.0; self.thunder_level = 0.0; }
                    3 => self.game_mode = param as i32,
                    7 => self.rain_level = param.clamp(0.0, 1.0),
                    8 => self.thunder_level = param.clamp(0.0, 1.0),
                    _ => {}
                }
                Ok(())
            }
            CB_PLAY_DAMAGE_EVENT => {
                let entity_id = r.read_varint()?;
                let _damage_type = r.read_varint()?;
                let source_cause = r.read_varint()? - 1;
                let source_direct = r.read_varint()? - 1;
                let position = if r.read_bool()? { Some([r.read_f64()?, r.read_f64()?, r.read_f64()?]) } else { None };
                if let Some(e) = self.entities.map.get_mut(&entity_id) { e.hurt_ticks = 10; }
                self.log(&format!("damage event entity={entity_id} cause={source_cause} direct={source_direct} pos={position:?}"));
                Ok(())
            }
            CB_PLAY_TAKE_ITEM_ENTITY => {
                let item_entity = r.read_varint()?;
                let collector = r.read_varint()?;
                let _amount = r.read_varint()?;
                let target = self.entities.map.get(&collector).map(|c| [c.pos[0], c.pos[1] + 1.0, c.pos[2]])
                    .or_else(|| if self.player_id == Some(collector) { Some(self.player.eye_position()) } else { None });
                match target {
                    Some(target) => self.entities.start_pickup(item_entity, target),
                    None => { if self.entities.map.remove(&item_entity).is_none() {
                        self.log(&format!("take item entity {item_entity} by {collector} (not tracked)"));
                    } }
                }
                Ok(())
            }
            CB_PLAY_SET_PLAYER_TEAM => {
                let name = r.read_utf(32767)?;
                let method = r.read_u8()?;
                let params = if method == 0 || method == 2 {
                    let display_name = read_component(r)?;
                    let prefix = read_component(r)?;
                    let suffix = read_component(r)?;
                    let _visibility = r.read_varint()?;
                    let _collision = r.read_varint()?;
                    let color = if r.read_bool()? { Some(r.read_varint()?) } else { None };
                    let options = r.read_u8()?;
                    Some((display_name, prefix, suffix, color, options))
                } else { None };
                let players = if method == 0 || method == 3 || method == 4 {
                    let count = r.read_varint()?.clamp(0, 65536) as usize;
                    let mut list = Vec::with_capacity(count.min(1024));
                    for _ in 0..count { list.push(r.read_utf(32767)?); }
                    list
                } else { Vec::new() };
                match method {
                    0 => {
                        let (display_name, prefix, suffix, color, options) = params.unwrap_or_default();
                        let team = TeamInfo { name: name.clone(), display_name, prefix, suffix, color, options, players };
                        self.log(&format!("team add {name} color={color:?} players={:?}", team.players));
                        self.teams.insert(name, team);
                    }
                    1 => { self.teams.remove(&name); self.log(&format!("team remove {name}")); }
                    2 => if let Some((display_name, prefix, suffix, color, options)) = params {
                        if let Some(team) = self.teams.get_mut(&name) {
                            team.display_name = display_name; team.prefix = prefix; team.suffix = suffix;
                            team.color = color; team.options = options;
                        }
                    },
                    3 => if let Some(team) = self.teams.get_mut(&name) { team.players.extend(players); },
                    4 => if let Some(team) = self.teams.get_mut(&name) { team.players.retain(|p| !players.contains(p)); },
                    _ => self.log(&format!("unknown team method {method} for {name}")),
                }
                Ok(())
            }
            CB_PLAY_POST_EFFECTS => self.handle_post_effects(r),
            CB_PLAY_TICKING_STATE => {
                let rate = r.read_f32()?;
                let frozen = r.read_bool()?;
                self.tick_rate = rate;
                self.tick_frozen = frozen;
                self.log(&format!("ticking state rate={rate} frozen={frozen}"));
                Ok(())
            }
            CB_PLAY_TICKING_STEP => {
                let steps = r.read_varint()?;
                self.tick_steps = steps;
                self.log(&format!("ticking step {steps}"));
                Ok(())
            }
            CB_PLAY_SERVER_LINKS => self.handle_server_links(r),
            CB_PLAY_MERCHANT_OFFERS => {
                let offers = crate::trading::decode_merchant_offers(r)?;
                self.log(&format!(
                    "merchant offers container={} offers={} level={} xp={} restock={}",
                    offers.container_id, offers.offers.len(), offers.villager_level, offers.villager_xp, offers.can_restock
                ));
                self.set_merchant_offers(Some(offers));
                Ok(())
            }
            CB_PLAY_ADD_ENTITY => self.entities.add(r),
            CB_PLAY_ADD_ENTITY_MOTION | CB_PLAY_SET_ENTITY_MOTION => self.entities.set_motion(r),
            CB_PLAY_ENTITY_POSITION_SYNC => self.entities.position_sync(r),
            CB_PLAY_REMOVE_ENTITIES => self.entities.remove_all(r),
            CB_PLAY_MOVE_MINECART_ALONG_TRACK => self.entities.move_minecart(r),
            CB_PLAY_WAYPOINT => self.handle_waypoint(r),
            CB_PLAY_INITIALIZE_BORDER => {
                let cx = r.read_f64()?; let cz = r.read_f64()?;
                let old_size = r.read_f64()?; let new_size = r.read_f64()?;
                let lerp_time = r.read_varlong()?;
                let absolute_max = r.read_varint()?; let warning_blocks = r.read_varint()?; let warning_time = r.read_varint()?;
                let b = &mut self.world_border;
                b.center_x = cx; b.center_z = cz; b.absolute_max = absolute_max;
                b.warning_blocks = warning_blocks; b.warning_time = warning_time;
                if lerp_time > 0 { b.set_lerp(old_size, new_size, lerp_time.saturating_mul(50)); }
                else { b.size = old_size; b.to_size = old_size; b.lerp_start = None; b.lerp_duration_ms = 0; }
                self.log(&format!("border init center=({cx},{cz}) size={old_size}->{new_size} lerp={lerp_time} max={absolute_max} warn={warning_blocks}/{warning_time}"));
                Ok(())
            }
            CB_PLAY_SET_BORDER_CENTER => { self.world_border.center_x = r.read_f64()?; self.world_border.center_z = r.read_f64()?; Ok(()) }
            CB_PLAY_SET_BORDER_LERP_SIZE => {
                let old_size = r.read_f64()?; let new_size = r.read_f64()?; let lerp_time = r.read_varlong()?;
                if lerp_time > 0 { self.world_border.set_lerp(old_size, new_size, lerp_time.saturating_mul(50)); }
                else { self.world_border.size = new_size; self.world_border.to_size = new_size; self.world_border.lerp_start = None; }
                Ok(())
            }
            CB_PLAY_SET_BORDER_SIZE => {
                let size = r.read_f64()?;
                self.world_border.size = size; self.world_border.to_size = size; self.world_border.lerp_start = None; self.world_border.lerp_duration_ms = 0;
                Ok(())
            }
            CB_PLAY_SET_BORDER_WARNING_DELAY => { self.world_border.warning_time = r.read_varint()?; Ok(()) }
            CB_PLAY_SET_BORDER_WARNING_DISTANCE => { self.world_border.warning_blocks = r.read_varint()?; Ok(()) }
            CB_PLAY_TRANSFER => {
                let target = decode_transfer(r)?;
                self.log(&format!("server requested transfer to {}:{} ({} properties)", target.host, target.port, target.properties.len()));
                self.transfer = Some(target);
                Ok(())
            }
            CB_PLAY_COOKIE_REQUEST => {
                self.handle_cookie_request(r, SB_PLAY_COOKIE_RESPONSE)
            }
            CB_PLAY_SET_PLAYER_INVENTORY => {
                let slot = r.read_varint()?;
                match read_item_stack(r) {
                    Ok(stack) => {
                        if stack.is_empty() { self.inventory.remove(&slot); } else { self.inventory.insert(slot, stack); }
                        Ok(())
                    }
                    Err(e) if e.to_string().contains("unsupported item component") => {
                        self.log(&format!("skipping inventory item: {e}"));
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            CB_PLAY_CONTAINER_SET_SLOT => {
                let container = r.read_varint()?;
                let state = r.read_varint()?;
                let slot = r.read_i16()? as i32;
                let stack = match read_item_stack(r) {
                    Ok(stack) => stack,
                    Err(e) if e.to_string().contains("unsupported item component") => {
                        self.log(&format!("skipping inventory item: {e}"));
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                };
                if container == 0 {
                    self.inventory_state_id = state;
                    if slot == -1 {
                        self.cursor_item = stack;
                    } else if let Some(inv_slot) = container_slot_to_inventory(slot) {
                        if stack.is_empty() { self.inventory.remove(&inv_slot); } else { self.inventory.insert(inv_slot, stack); }
                    }
                } else if let Some(open) = &mut self.open_container {
                    if open.id == container {
                        open.state_id = state;
                        if slot == -1 {
                            self.cursor_item = stack;
                        } else if slot >= 0 && (slot as usize) < open.slots.len() {
                            let index = slot as usize;
                            open.slots[index] = stack.clone();
                            if let Some(inv_slot) = menu_slot_to_inventory(open.menu_type, open.slots.len(), index) {
                                if stack.is_empty() { self.inventory.remove(&inv_slot); } else { self.inventory.insert(inv_slot, stack); }
                            }
                        }
                    }
                }
                Ok(())
            }
            CB_PLAY_CONTAINER_SET_CONTENT => {
                let container = r.read_varint()?;
                let state = r.read_varint()?;
                let count = r.read_varint()?;
                if count < 0 || count > 256 { return Err(Error::Protocol(format!("bad container size {count}"))); }
                let mut stacks = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    match read_item_stack(r) {
                        Ok(stack) => stacks.push(stack),
                        Err(e) if e.to_string().contains("unsupported item component") => {
                            self.log(&format!("skipping container content: {e}"));
                            return Ok(());
                        }
                        Err(e) => return Err(e),
                    }
                }
                let carried = match read_item_stack(r) {
                    Ok(stack) => stack,
                    Err(_) => return Ok(()),
                };
                self.cursor_item = carried;
                if container == 0 {
                    self.inventory_state_id = state;
                    let mut fresh = std::collections::HashMap::new();
                    for (i, stack) in stacks.iter().enumerate() {
                        if !stack.is_empty() {
                            if let Some(inv_slot) = container_slot_to_inventory(i as i32) { fresh.insert(inv_slot, stack.clone()); }
                        }
                    }
                    self.inventory = fresh;
                } else if let Some(open) = &mut self.open_container {
                    if open.id == container {
                        open.state_id = state;
                        open.slots = stacks;
                        sync_player_inventory_from_menu(&mut self.inventory, open.menu_type, &open.slots);
                    }
                }
                Ok(())
            }
            CB_PLAY_OPEN_SCREEN => {
                let id = r.read_varint()?;
                let menu_type = r.read_varint()?;
                let title = read_component(r)?;
                self.log(&format!("open screen id={id} type={menu_type} title={title}"));
                self.set_merchant_offers(None);
                self.open_container = if id == 0 {
                    None
                } else {
                    Some(OpenContainer { id, menu_type, title, slots: Vec::new(), state_id: 0, properties: std::collections::HashMap::new(), columns: 0 })
                };
                Ok(())
            }
            CB_PLAY_CONTAINER_CLOSE => {
                let id = r.read_varint()?;
                if self.merchant_offers.as_ref().map(|m| m.container_id) == Some(id) {
                    self.set_merchant_offers(None);
                }
                if self.open_container.as_ref().map(|c| c.id) == Some(id) {
                    if let Some(open) = &self.open_container {
                        sync_player_inventory_from_menu(&mut self.inventory, open.menu_type, &open.slots);
                    }
                    self.open_container = None;
                    self.cursor_item = ItemStack::default();
                }
                Ok(())
            }
            CB_PLAY_CONTAINER_SET_DATA => {
                let container = r.read_varint()?;
                let id = r.read_i16()?;
                let value = r.read_i16()?;
                if let Some(open) = self.open_container.as_mut() {
                    if open.id == container {
                        open.properties.insert(id, value);
                    }
                }
                Ok(())
            }
            CB_PLAY_SET_CURSOR_ITEM => match read_item_stack(r) {
                Ok(stack) => { self.cursor_item = stack; Ok(()) }
                Err(e) if e.to_string().contains("unsupported item component") => {
                    self.log(&format!("skipping cursor item: {e}"));
                    Ok(())
                }
                Err(e) => Err(e),
            },
            CB_PLAY_MOVE_ENTITY_POS => self.entities.move_pos(r, false),
            CB_PLAY_MOVE_ENTITY_POS_ROT => self.entities.move_pos(r, true),
            CB_PLAY_MOVE_ENTITY_ROT => self.entities.move_rot(r),
        CB_PLAY_ROTATE_HEAD => self.entities.head_rot(r),
        CB_PLAY_ENTITY_EVENT => self.entities.event(r),
            CB_PLAY_SET_ENTITY_DATA => self.entities.set_entity_data(r),
CB_PLAY_SET_EQUIPMENT => self.entities.set_equipment(r),
            CB_PLAY_ANIMATE => self.entities.animate(r),
            CB_PLAY_TELEPORT_ENTITY => self.entities.teleport(r),
            CB_PLAY_SET_EXPERIENCE => {
                self.exp_progress = r.read_f32()?;
                self.exp_level = r.read_varint()?;
                let _total = r.read_varint()?;
                Ok(())
            }
            CB_PLAY_SYSTEM_CHAT => {
                let text = read_component(r)?;
                let overlay = r.read_bool()?;
                if !overlay && !text.trim().is_empty() {
                    self.log(&format!("chat: {text}"));
                    self.chat.push_back(text);
                    while self.chat.len() > 50 { self.chat.pop_front(); }
                }
                Ok(())
            }
            CB_PLAY_SET_TITLE_TEXT => {
                self.title = Some(read_component(r)?);
                self.title_ticks = 80;
                Ok(())
            }
            CB_PLAY_SET_SUBTITLE_TEXT => {
                self.subtitle = Some(read_component(r)?);
                Ok(())
            }
            CB_PLAY_CLEAR_TITLES => {
                let _reset_times = r.read_bool()?;
                self.title = None;
                self.subtitle = None;
                self.title_ticks = 0;
                Ok(())
            }
            CB_PLAY_SET_ACTION_BAR_TEXT => {
                self.action_bar = Some(read_component(r)?);
                self.action_bar_ticks = 60;
                Ok(())
            }
            CB_PLAY_BOSS_EVENT => {
                let id = r.read_uuid()?;
                let op = r.read_varint()?;
                match op {
                    0 => {
                        let name = read_component(r)?;
                        let progress = r.read_f32()?;
                        let color = r.read_varint()?;
                        let overlay = r.read_varint()?;
                        let _flags = r.read_u8()?;
                        self.boss_bars.retain(|b| b.id != id);
                        self.boss_bars.push(BossBar { id, name, progress, color, overlay });
                        while self.boss_bars.len() > 4 { self.boss_bars.remove(0); }
                    }
                    1 => self.boss_bars.retain(|b| b.id != id),
                    2 => {
                        let progress = r.read_f32()?;
                        if let Some(b) = self.boss_bars.iter_mut().find(|b| b.id == id) { b.progress = progress; }
                    }
                    3 => {
                        let name = read_component(r)?;
                        if let Some(b) = self.boss_bars.iter_mut().find(|b| b.id == id) { b.name = name; }
                    }
                    4 => {
                        let color = r.read_varint()?;
                        let overlay = r.read_varint()?;
                        if let Some(b) = self.boss_bars.iter_mut().find(|b| b.id == id) { b.color = color; b.overlay = overlay; }
                    }
                    5 => { let _flags = r.read_u8()?; }
                    _ => return Err(Error::Protocol(format!("bad boss event op {op}"))),
                }
                Ok(())
            }
            CB_PLAY_SET_CHUNK_CACHE_CENTER => {
                let x = r.read_varint()?;
                let z = r.read_varint()?;
                self.world.center = Some((x, z));
                Ok(())
            }
            CB_PLAY_SET_CHUNK_CACHE_RADIUS => {
                let radius = r.read_varint()?;
                self.world.radius = Some(radius);
                Ok(())
            }
            CB_PLAY_SET_TIME => {
                self.game_time = r.read_i64()?;
                let count = r.read_varint()?;
                if count < 0 || count > 64 { return Err(Error::Protocol(format!("bad clock count {count}"))); }
                for _ in 0..count {
                    let clock_id = r.read_varint()?;
                    let total_ticks = r.read_varlong()?;
                    let _partial = r.read_f32()?;
                    let _rate = r.read_f32()?;
                    if clock_id == 0 {
                        self.day_time = total_ticks;
                    }
                }
                Ok(())
            }
            CB_PLAY_LOGIN => {
                let player_id = r.read_i32()?;
                let _hardcore = r.read_bool()?;
                let level_count = r.read_varint()?;
                if level_count < 0 || level_count > 1024 { return Err(Error::Protocol(format!("bad level count {level_count}"))); }
                for _ in 0..level_count { let _level = r.read_utf(32767)?; }
                let _max_players = r.read_varint()?;
                let chunk_radius = r.read_varint()?;
                let _simulation_distance = r.read_varint()?;
                let _reduced_debug = r.read_bool()?;
                let _show_death_screen = r.read_bool()?;
                let _limited_crafting = r.read_bool()?;
                let (dimension, _game_type) = read_spawn_info(r)?;
                let _online_mode = r.read_bool()?;
                let _enforces_secure_chat = r.read_bool()?;
                self.player_id = Some(player_id);
                self.world.radius = Some(chunk_radius);
                self.dimension = Some(dimension);
                self.joined = true;
                self.log(&format!("play login player_id={player_id} dimension={:?} trailing={} bytes", self.dimension, r.remaining()));
                self.conn.send_packet(SB_PLAY_PLAYER_LOADED, &[])
            }
            CB_PLAY_START_CONFIGURATION => {
                self.conn.send_packet(SB_PLAY_CONFIGURATION_ACKNOWLEDGED, &[])?;
                self.state = State::Configuration;
                self.log("server started reconfiguration");
                Ok(())
            }
            CB_PLAY_PLAYER_INFO_UPDATE => self.tab.handle_update(r),
            CB_PLAY_PLAYER_INFO_REMOVE => self.tab.handle_remove(r),
            CB_PLAY_TAB_LIST => self.tab.handle_tab_list(r),
            CB_PLAY_SET_OBJECTIVE => self.scoreboard.handle_set_objective(r),
            CB_PLAY_SET_DISPLAY_OBJECTIVE => self.scoreboard.handle_display_objective(r),
            CB_PLAY_SET_SCORE => self.scoreboard.handle_set_score(r),
            CB_PLAY_RESET_SCORE => self.scoreboard.handle_reset_score(r),
            CB_PLAY_RESOURCE_PACK_PUSH => self.handle_resource_pack_push(r, SB_PLAY_RESOURCE_PACK),
            CB_PLAY_RESOURCE_PACK_POP => self.handle_resource_pack_pop(r),
            CB_PLAY_CUSTOM_PAYLOAD => self.handle_custom_payload(r),
            CB_PLAY_STORE_COOKIE => {
                let (key, payload) = decode_store_cookie(r)?;
                self.cookies.insert(key, payload);
                Ok(())
            }
            CB_PLAY_GAME_RULE_VALUES => {
                for (name, value) in decode_game_rules(r)? { self.game_rules.insert(name, value); }
                Ok(())
            }
            CB_PLAY_LOW_DISK_SPACE_WARNING => {
                self.low_disk_space = true;
                self.log("low disk space warning");
                Ok(())
            }
            CB_PLAY_GAME_TEST_HIGHLIGHT_POS => {
                let absolute = unpack_block_pos(r.read_i64()?);
                let relative = unpack_block_pos(r.read_i64()?);
                self.game_test_highlight = Some((absolute, relative));
                Ok(())
            }
            CB_PLAY_MOUNT_SCREEN_OPEN => {
                let (id, columns, entity) = decode_mount_open(r)?;
                self.log(&format!("mount screen id={id} columns={columns} entity={entity}"));
                let kind = self.entities.map.get(&entity).map(|e| e.kind);
                let name = kind.and_then(|kind| {
                    self.entity_type_name(kind as u32)
                        .map(str::to_string)
                        .or_else(|| crate::builtin::entity_type_name(kind as u32).map(str::to_string))
                });
                match name.as_deref().and_then(mount_menu_for_entity) {
                    Some(menu_type) => {
                        self.set_merchant_offers(None);
                        self.open_container = if id == 0 {
                            None
                        } else {
                            Some(OpenContainer {
                                id,
                                menu_type,
                                title: "骑乘".to_string(),
                                slots: Vec::new(),
                                state_id: 0,
                                properties: std::collections::HashMap::new(),
                                columns: if menu_type == MOUNT_MENU_HORSE { columns.clamp(0, 5) } else { 0 },
                            })
                        };
                    }
                    None => self.log(&format!("ignoring mount screen for unsupported entity {entity}")),
                }
                Ok(())
            }
            CB_PLAY_DEBUG_SAMPLE => {
                self.debug_sample = Some(decode_debug_sample(r)?);
                Ok(())
            }
            CB_PLAY_DEBUG_BLOCK_VALUE => {
                let value = crate::debug::decode_block_value(r)?;
                if value.update.value.is_some() {
                    self.debug_blocks.insert(value.pos, value.update);
                } else {
                    self.debug_blocks.remove(&value.pos);
                }
                self.debug_update_count = self.debug_update_count.wrapping_add(1);
                Ok(())
            }
            CB_PLAY_DEBUG_CHUNK_VALUE => {
                let value = crate::debug::decode_chunk_value(r)?;
                let key = (value.chunk_x, value.chunk_z);
                if value.update.value.is_some() {
                    self.debug_chunks.insert(key, value.update);
                } else {
                    self.debug_chunks.remove(&key);
                }
                self.debug_update_count = self.debug_update_count.wrapping_add(1);
                Ok(())
            }
            CB_PLAY_DEBUG_ENTITY_VALUE => {
                let value = crate::debug::decode_entity_value(r)?;
                if value.update.value.is_some() {
                    self.debug_entities.insert(value.entity_id, value.update);
                } else {
                    self.debug_entities.remove(&value.entity_id);
                }
                self.debug_update_count = self.debug_update_count.wrapping_add(1);
                Ok(())
            }
            CB_PLAY_DEBUG_EVENT => {
                let event = crate::debug::decode_event(r)?;
                self.debug_event_count = self.debug_event_count.wrapping_add(1);
                self.log(&format!("debug event subscription={} total={}", event.subscription, self.debug_event_count));
                if self.debug_events.len() >= 64 {
                    self.debug_events.pop_front();
                }
                self.debug_events.push_back(event);
                Ok(())
            }
            CB_PLAY_CUSTOM_CHAT_COMPLETIONS => {
                let (action, names) = decode_chat_completions(r)?;
                match action {
                    0 => { for name in names { if !self.chat_completions.contains(&name) { self.chat_completions.push(name); } } }
                    1 => self.chat_completions.retain(|name| !names.contains(name)),
                    2 => self.chat_completions = names,
                    _ => {}
                }
                while self.chat_completions.len() > 4096 { self.chat_completions.remove(0); }
                Ok(())
            }
            CB_PLAY_SELECT_ADVANCEMENTS_TAB => {
                self.selected_advancement_tab = if r.read_bool()? { Some(r.read_utf(32767)?) } else { None };
                Ok(())
            }
            CB_PLAY_RECIPE_BOOK_REMOVE => {
                // list of RecipeDisplayId (VarInt)
                let count = r.read_varint()?;
                if !(0..=4096).contains(&count) { return Err(Error::Protocol(format!("bad recipe count {count}"))); }
                let mut removed = 0;
                for _ in 0..count {
                    let id = r.read_varint()?;
                    if self.recipe_book_entries.remove(&id).is_some() { removed += 1; }
                }
                if removed > 0 { self.recipe_book_revision = self.recipe_book_revision.wrapping_add(1); }
                self.log(&format!("recipe book removed entries: {count} (dropped {removed})"));
                Ok(())
            }
            CB_PLAY_RECIPE_BOOK_ADD => {
                let (entries, replace) = crate::recipe::decode_recipe_book_add(r)?;
                let count = entries.len();
                if replace { self.recipe_book_entries.clear(); }
                for entry in entries {
                    self.recipe_book_entries.insert(entry.display.id, entry);
                }
                self.recipe_book_revision = self.recipe_book_revision.wrapping_add(1);
                self.log(&format!("recipe book add entries={count} replace={replace} total={}", self.recipe_book_entries.len()));
                Ok(())
            }
            CB_PLAY_UPDATE_RECIPES => {
                let update = crate::recipe::decode_update_recipes(r)?;
                let set_count = update.item_sets.len();
                let cutter_count = update.stonecutter_recipes.len();
                self.recipe_property_sets = update.item_sets.into_iter().collect();
                self.stonecutter_recipes = update.stonecutter_recipes;
                self.stonecutter_revision = self.stonecutter_revision.wrapping_add(1);
                self.log(&format!("recipes updated property sets={set_count} stonecutter={cutter_count}"));
                Ok(())
            }
            CB_PLAY_PLACE_GHOST_RECIPE => {
                self.ghost_recipe = Some(crate::recipe::decode_place_ghost_recipe(r)?);
                Ok(())
            }
            CB_PLAY_COMMAND_SUGGESTIONS => {
                self.command_suggestions = Some(decode_command_suggestions(r)?);
                self.command_suggestions_revision = self.command_suggestions_revision.wrapping_add(1);
                Ok(())
            }
            CB_PLAY_COMMANDS => self.handle_commands(r),
            CB_PLAY_RECIPE_BOOK_SETTINGS => {
                let mut categories = [(false, false); 4];
                for slot in categories.iter_mut() {
                    let open = r.read_bool()?;
                    let filtering = r.read_bool()?;
                    *slot = (open, filtering);
                }
                self.recipe_book = RecipeBookSettings { categories };
                Ok(())
            }
            CB_PLAY_UPDATE_TAGS => {
                let groups = decode_update_tags(r)?;
                let count = groups.len();
                for (registry, tags) in groups {
                    self.tags.insert(registry, tags);
                }
                self.log(&format!("tags updated registries={count}"));
                Ok(())
            }
            CB_PLAY_TAG_QUERY => {
                let id = r.read_varint()?;
                let tag = read_nbt(r)?;
                let tag = if matches!(tag, Nbt::End) { None } else { Some(tag) };
                self.tag_query = Some((id, tag));
                Ok(())
            }
            CB_PLAY_TEST_INSTANCE_BLOCK_STATUS => {
                self.test_instance_status = Some(decode_test_instance_status(r)?);
                Ok(())
            }
            CB_PLAY_CUSTOM_REPORT_DETAILS => {
                self.custom_report_details.clear();
                for (key, value) in decode_custom_report_details(r)? { self.custom_report_details.insert(key, value); }
                Ok(())
            }
            CB_PLAY_CLEAR_DIALOG => {
                self.set_dialog(None);
                Ok(())
            }
            CB_PLAY_AWARD_STATS => {
                let entries = crate::stats::decode_award_stats(r)?;
                let count = entries.len();
                for entry in entries {
                    self.stats.insert((entry.stat_type, entry.value_id), entry.value);
                }
                self.log(&format!("award stats entries={count} total={}", self.stats.len()));
                Ok(())
            }
            CB_PLAY_MAP_ITEM_DATA => {
                let data = crate::map::decode_map_item_data(r)?;
                let map_id = data.map_id;
                self.maps.entry(map_id).or_default().apply(&data);
                self.map_revision = self.map_revision.wrapping_add(1);
                Ok(())
            }
            CB_PLAY_SHOW_DIALOG => {
                let source = crate::dialog::decode_show_dialog(r)?;
                self.show_dialog_source(source);
                Ok(())
            }
            CB_PLAY_UPDATE_ADVANCEMENTS => {
                let update = crate::advancements::decode_update_advancements(r)?;
                let reset = update.reset;
                let show = update.show_advancements;
                if reset {
                    self.advancements.clear();
                    self.advancement_progress.clear();
                }
                let added = update.added.len();
                for entry in update.added {
                    self.advancements.insert(entry.id.clone(), entry);
                }
                let removed = update.removed.len();
                for id in &update.removed {
                    self.advancements.remove(id);
                    self.advancement_progress.remove(id);
                }
                let progress = update.progress.len();
                for (id, entry) in update.progress {
                    self.advancement_progress.insert(id, entry);
                }
                self.show_advancements = show;
                self.advancement_revision = self.advancement_revision.wrapping_add(1);
                self.log(&format!("advancements reset={reset} added={added} removed={removed} progress={progress} total={} show={show}", self.advancements.len()));
                Ok(())
            }
            other => { self.log(&format!("ignoring play packet id {other} ({} bytes)", r.remaining())); Ok(()) }
        }
    }
}

/// ClientboundResourcePackPushPacket (26.4 common): UUID, URL, SHA-1 hash (<=40 chars),
/// required flag and an optional prompt component.
fn parse_resource_pack_push(r: &mut Reader<'_>) -> Result<([u8; 16], String, String, bool, Option<String>)> {
    let id = r.read_uuid()?;
    let url = r.read_utf(32767)?;
    let hash = r.read_utf(40)?;
    let required = r.read_bool()?;
    let prompt = if r.read_bool()? { Some(read_component(r)?) } else { None };
    Ok((id, url, hash, required, prompt))
}

/// CommonPlayerSpawnInfo (26.4): dimension type holder id, dimension id,
/// game mode, optional previous game mode, flat flag, optional last death
/// location, portal cooldown and sea level. Returns (dimension, game_mode).
fn read_spawn_info(r: &mut Reader<'_>) -> Result<(String, i32)> {
    let _dimension_type = r.read_varint()?;
    let dimension = r.read_utf(32767)?;
    let game_type = r.read_varint()?;
    let previous_game_type = r.read_varint()?;
    let _previous_game_type = if previous_game_type == 0 { None } else { Some(previous_game_type - 1) };
    let _is_flat = r.read_bool()?;
    if r.read_bool()? {
        let _death_dimension = r.read_utf(32767)?;
        let _death_pos = r.read_i64()?;
    }
    let _portal_cooldown = r.read_varint()?;
    let _sea_level = r.read_varint()?;
    Ok((dimension, game_type))
}

/// Maps a slot index inside container 0 (the player inventory menu) to the
/// normalized inventory slot layout: 0..8 hotbar, 9..35 main, 36..39 armor,
/// 40 offhand. Crafting-grid and result slots return None.
fn container_slot_to_inventory(slot: i32) -> Option<i32> {
    match slot {
        0..=4 => None,
        5..=8 => Some(39 - (slot - 5)),
        9..=35 => Some(slot),
        36..=44 => Some(slot - 36),
        45 => Some(40),
        _ => None,
    }
}

/// 26.4 MenuType id of the crafter menu, the one non-player menu that appends
/// its result slot after the standard 36-slot player inventory part.
const MENU_TYPE_CRAFTER_3X3: i32 = 7;

/// Index of the first player-inventory slot (27 main slots followed by the 9
/// hotbar slots) inside a non-player menu whose server-side slot list has
/// `total_slots` entries. Menus without a player part (for example the lectern
/// screen) return None.
fn menu_player_inventory_base(menu_type: i32, total_slots: usize) -> Option<usize> {
    if menu_type == MENU_TYPE_CRAFTER_3X3 {
        if total_slots >= 46 { Some(total_slots - 37) } else { None }
    } else if total_slots >= 36 {
        Some(total_slots - 36)
    } else {
        None
    }
}

/// Maps a slot index of a non-player menu to the normalized player inventory
/// layout (0..8 hotbar, 9..35 main, 36..39 armor, 40 offhand).
fn menu_slot_to_inventory(menu_type: i32, total_slots: usize, slot: usize) -> Option<i32> {
    let base = menu_player_inventory_base(menu_type, total_slots)?;
    if slot < base { return None; }
    let j = slot - base;
    if j < 27 {
        Some((j + 9) as i32)
    } else if j < 36 {
        Some((j - 27) as i32)
    } else {
        None
    }
}

/// Mirrors the player-inventory part of an open non-player menu into the
/// normalized inventory cache, because moving items inside that menu also
/// changes the player's inventory and a closed menu's last state is the only
/// authoritative copy left on the client.
fn sync_player_inventory_from_menu(
    inventory: &mut std::collections::HashMap<i32, ItemStack>,
    menu_type: i32,
    slots: &[ItemStack],
) {
    for (slot, stack) in slots.iter().enumerate() {
        if let Some(inv_slot) = menu_slot_to_inventory(menu_type, slots.len(), slot) {
            if stack.is_empty() { inventory.remove(&inv_slot); } else { inventory.insert(inv_slot, stack.clone()); }
        }
    }
}

fn split_host_port(addr: &str) -> (String, u16) {
    if let Some(rest) = addr.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once("]:") {
            if let Ok(port) = tail.parse::<u16>() { return (host.to_string(), port); }
        }
    } else if let Some((host, port)) = addr.rsplit_once(':') {
        if let Ok(port) = port.parse::<u16>() { return (host.to_string(), port); }
    }
    (addr.to_string(), 25565)
}

fn wrap_degrees(angle: f32) -> f32 {
    let mut a = angle;
    while a > 180.0 { a -= 360.0; }
    while a < -180.0 { a += 360.0; }
    a
}

/// Minecraft's packed BlockPos: x in bits 38.., z in bits 12..37, y in bits 0..11 (signed).
fn block_pos_long(pos: [i32; 3]) -> i64 {
    ((((pos[0] as i64) & 0x3FF_FFFF) << 38) | (((pos[2] as i64) & 0x3FF_FFFF) << 12) | ((pos[1] as i64) & 0xFFF))
}

fn unpack_block_pos(packed: i64) -> [i32; 3] {
    [
        (packed >> 38) as i32,
        (packed << 52 >> 52) as i32,
        (packed << 26 >> 38) as i32,
    ]
}

fn sign_extend(value: u64, bits: u32) -> i64 {
    let shift = 64 - bits;
    ((value << shift) as i64) >> shift
}

fn read_var_long(r: &mut Reader<'_>) -> Result<i64> {
    let mut value = 0i64;
    for i in 0..10 {
        let b = r.read_u8()?;
        value |= ((b & 0x7F) as i64) << (7 * i);
        if b & 0x80 == 0 { return Ok(value); }
    }
    Err(Error::Protocol("varlong too long".into()))
}

/// Convenience: connect and wait until the play-state Login packet arrives.
pub fn connect(addr: &str, username: &str, timeout: Duration) -> Result<GameClient> {
    GameClient::connect(addr, username, timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_slots_map_to_normalized_inventory() {
        assert_eq!(container_slot_to_inventory(0), None);
        assert_eq!(container_slot_to_inventory(5), Some(39));
        assert_eq!(container_slot_to_inventory(8), Some(36));
        assert_eq!(container_slot_to_inventory(9), Some(9));
        assert_eq!(container_slot_to_inventory(35), Some(35));
        assert_eq!(container_slot_to_inventory(36), Some(0));
        assert_eq!(container_slot_to_inventory(44), Some(8));
        assert_eq!(container_slot_to_inventory(45), Some(40));
        assert_eq!(container_slot_to_inventory(46), None);
        for slot in 0..=45 {
            if let Some(inv) = container_slot_to_inventory(slot) {
                assert_eq!(GameClient::inventory_to_container_slot(inv), Some(slot));
            }
        }
    }

    #[test]
    fn non_player_menu_slots_map_to_player_inventory() {
        // Merchant menu: 3 trade slots followed by the standard 36-slot player part.
        assert_eq!(menu_slot_to_inventory(20, 39, 2), None);
        assert_eq!(menu_slot_to_inventory(20, 39, 3), Some(9));
        assert_eq!(menu_slot_to_inventory(20, 39, 29), Some(35));
        assert_eq!(menu_slot_to_inventory(20, 39, 30), Some(0));
        assert_eq!(menu_slot_to_inventory(20, 39, 38), Some(8));
        assert_eq!(menu_slot_to_inventory(20, 39, 39), None);
        // Crafter menu: 9 crafting slots, then the player part, then a result slot.
        assert_eq!(menu_slot_to_inventory(7, 46, 8), None);
        assert_eq!(menu_slot_to_inventory(7, 46, 9), Some(9));
        assert_eq!(menu_slot_to_inventory(7, 46, 35), Some(35));
        assert_eq!(menu_slot_to_inventory(7, 46, 36), Some(0));
        assert_eq!(menu_slot_to_inventory(7, 46, 44), Some(8));
        assert_eq!(menu_slot_to_inventory(7, 46, 45), None);
        // Menus without a player inventory part.
        assert_eq!(menu_slot_to_inventory(18, 1, 0), None);
    }

    #[test]
    fn menu_sync_overwrites_player_inventory_cache() {
        let mut inventory = std::collections::HashMap::new();
        inventory.insert(0, ItemStack { item_id: 1, count: 5, ..ItemStack::default() });
        let mut slots = vec![ItemStack::default(); 39];
        slots[0] = ItemStack { item_id: 1036, count: 7, ..ItemStack::default() };
        slots[3] = ItemStack { item_id: 75, count: 16, ..ItemStack::default() };
        slots[30] = ItemStack { item_id: 1420, count: 1, ..ItemStack::default() };
        sync_player_inventory_from_menu(&mut inventory, 20, &slots);
        assert_eq!(inventory.get(&9).map(|s| s.item_id), Some(75));
        assert_eq!(inventory.get(&0).map(|s| s.item_id), Some(1420));
        assert!(!inventory.contains_key(&10));
        // Container slots never leak into the player inventory cache.
        assert!(inventory.values().all(|s| s.item_id != 1036));
    }
    #[test]
    fn offline_uuid_matches_known_value() {
        let b = offline_uuid_bytes("Steve");
        let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(hex, "5627dd98e6be3c21b8a8e92344183641");
    }

    #[test]
    fn spawn_info_reads_dimension_and_game_mode() {
        let mut w = Writer::new();
        w.varint(0);
        w.utf("minecraft:overworld");
        w.varint(1);
        w.varint(0);
        w.bool(false);
        w.bool(false);
        w.varint(0);
        w.varint(63);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let (dim, mode) = read_spawn_info(&mut r).unwrap();
        assert_eq!(dim, "minecraft:overworld");
        assert_eq!(mode, 1);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn resource_pack_push_reads_url_hash_and_prompt() {
        let mut w = Writer::new();
        w.bytes(&[7u8; 16]);
        w.utf("https://example.invalid/pack.zip");
        w.utf("0123456789abcdef");
        w.bool(true);
        w.bool(true);
        // Network component NBT: compound { text: "Pack" }
        w.u8(10); w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(4); w.bytes(b"Pack"); w.u8(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let (id, url, hash, required, prompt) = parse_resource_pack_push(&mut r).unwrap();
        assert_eq!(id, [7u8; 16]);
        assert_eq!(url, "https://example.invalid/pack.zip");
        assert_eq!(hash, "0123456789abcdef");
        assert!(required);
        assert_eq!(prompt.as_deref(), Some("Pack"));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn update_tags_packet_decodes_registry_tag_map() {
        let mut w = Writer::new();
        w.varint(2);
        w.utf("minecraft:block");
        w.varint(2);
        w.utf("minecraft:logs");
        w.varint(3); w.varint(10); w.varint(20); w.varint(30);
        w.utf("minecraft:empty");
        w.varint(0);
        w.utf("minecraft:item");
        w.varint(1);
        w.utf("minecraft:planks");
        w.varint(2); w.varint(5); w.varint(7);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let groups = decode_update_tags(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].1["minecraft:logs"], vec![10, 20, 30]);
        assert!(groups[0].1["minecraft:empty"].is_empty());
        assert_eq!(groups[1].0, "minecraft:item");
        assert_eq!(groups[1].1["minecraft:planks"], vec![5, 7]);
    }

    #[test]
    fn update_tags_rejects_absurd_registry_count() {
        let mut w = Writer::new();
        w.varint(100_000);
        let buf = w.into_vec();
        let err = decode_update_tags(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("bad tag registry count"), "{err}");
    }

    #[test]
    fn recipe_book_settings_decodes_four_categories() {
        let mut w = Writer::new();
        w.bool(true); w.bool(false);
        w.bool(true); w.bool(true);
        w.bool(false); w.bool(false);
        w.bool(false); w.bool(true);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let mut categories = [(false, false); 4];
        for slot in categories.iter_mut() {
            let open = r.read_bool().unwrap();
            let filtering = r.read_bool().unwrap();
            *slot = (open, filtering);
        }
        assert_eq!(categories, [(true, false), (true, true), (false, false), (false, true)]);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn chunks_biomes_packet_decodes_chunk_buffers() {
        let mut w = Writer::new();
        w.varint(2);
        w.i64(0x0000_0002_0000_0001);
        w.varint(3); w.bytes(&[1, 2, 3]);
        w.i64(0x0000_0005_0000_0004);
        w.varint(0);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let entries = decode_chunk_biomes(&mut r).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, 0x0000_0002_0000_0001);
        assert_eq!(entries[0].1, vec![1, 2, 3]);
        assert!(entries[1].1.is_empty());
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn chunks_biomes_rejects_absurd_count() {
        let mut w = Writer::new();
        w.varint(100_000);
        let buf = w.into_vec();
        let err = decode_chunk_biomes(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("bad chunk biome count"), "{err}");
    }

    #[test]
    fn transfer_packet_decodes_host_port_and_properties() {
        let mut w = Writer::new();
        w.utf("lobby.example.net");
        w.varint(25577);
        w.varint(2);
        w.utf("key");
        w.utf("value");
        w.utf("bungeecord");
        w.utf("true");
        let buf = w.into_vec();
        let target = decode_transfer(&mut Reader::new(&buf)).unwrap();
        assert_eq!(target.host, "lobby.example.net");
        assert_eq!(target.port, 25577);
        assert_eq!(target.properties, vec![("key".to_string(), "value".to_string()), ("bungeecord".to_string(), "true".to_string())]);
    }

    #[test]
    fn transfer_packet_rejects_absurd_property_count() {
        let mut w = Writer::new();
        w.utf("h");
        w.varint(1);
        w.varint(100000);
        let buf = w.into_vec();
        assert!(decode_transfer(&mut Reader::new(&buf)).is_err());
    }

    #[test]
    fn waypoint_packet_decodes_vec3i_and_azimuth() {
        let mut w = Writer::new();
        w.u8(0); w.bool(false); w.utf("home"); w.utf("minecraft:default"); w.bool(true); w.i32(0xff112233u32 as i32);
        w.u8(1); w.varint(100); w.varint(-64); w.varint(200);
        let buf = w.into_vec();
        let (op, id, wp) = decode_waypoint(&mut Reader::new(&buf)).unwrap();
        assert_eq!(op, 0);
        assert_eq!(id, "id:home");
        assert_eq!(wp.style, "minecraft:default");
        assert_eq!(wp.color, Some(0xff112233u32 as i32));
        assert_eq!(wp.kind, 1);
        assert_eq!(wp.pos, [100, -64, 200]);
        let mut w2 = Writer::new();
        w2.u8(2); w2.bool(true); w2.uuid(&[7; 16]); w2.utf("minecraft:bowtie"); w2.bool(false); w2.u8(3); w2.f32(45.5);
        let buf2 = w2.into_vec();
        let (op2, id2, wp2) = decode_waypoint(&mut Reader::new(&buf2)).unwrap();
        assert_eq!(op2, 2);
        assert!(id2.starts_with("uuid:07070707"));
        assert_eq!(wp2.color, None);
        assert_eq!(wp2.kind, 3);
        assert_eq!(wp2.angle, 45.5);
    }
}

/// Slab ray/AABB intersection; returns the entry distance (>= 0) if hit.
fn ray_aabb(origin: [f64; 3], dir: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f64> {
    let mut tmin = 0.0f64;
    let mut tmax = f64::INFINITY;
    for a in 0..3 {
        if dir[a].abs() < 1e-12 {
            if origin[a] < min[a] || origin[a] > max[a] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[a];
            let mut t1 = (min[a] - origin[a]) * inv;
            let mut t2 = (max[a] - origin[a]) * inv;
            if t1 > t2 { std::mem::swap(&mut t1, &mut t2); }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax { return None; }
        }
    }
    Some(tmin)
}

#[cfg(test)]
mod ray_tests {
    use super::ray_aabb;

    #[test]
    fn ray_hits_box_ahead() {
        let t = ray_aabb([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-0.5, 0.0, 4.0], [0.5, 2.0, 5.0]).unwrap();
        assert!((t - 4.0).abs() < 1e-9);
        assert!(ray_aabb([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [-0.5, 0.0, 4.0], [0.5, 2.0, 5.0]).is_none());
    }
}

#[cfg(test)]
mod packet_decoder_tests {
    use super::*;

    #[test]
    fn store_cookie_decodes_key_and_payload() {
        let mut w = Writer::new();
        w.utf("minecraft:foo");
        w.varint(3);
        w.bytes(&[1, 2, 3]);
        let buf = w.into_vec();
        let (key, payload) = decode_store_cookie(&mut Reader::new(&buf)).unwrap();
        assert_eq!(key, "minecraft:foo");
        assert_eq!(payload, vec![1, 2, 3]);
    }

    #[test]
    fn game_rules_decode_map_entries() {
        let mut w = Writer::new();
        w.varint(2);
        w.utf("minecraft:do_daylight_cycle"); w.utf("false");
        w.utf("minecraft:random_tick_speed"); w.utf("3");
        let buf = w.into_vec();
        let rules = decode_game_rules(&mut Reader::new(&buf)).unwrap();
        assert_eq!(rules, vec![
            ("minecraft:do_daylight_cycle".to_string(), "false".to_string()),
            ("minecraft:random_tick_speed".to_string(), "3".to_string()),
        ]);
    }

    #[test]
    fn mount_screen_open_reads_container_columns_and_entity() {
        let mut w = Writer::new();
        w.varint(7); w.varint(5); w.i32(42);
        let buf = w.into_vec();
        assert_eq!(decode_mount_open(&mut Reader::new(&buf)).unwrap(), (7, 5, 42));
    }

    #[test]
    fn mount_menu_kinds_match_vanilla_horse_and_nautilus_families() {
        for name in [
            "minecraft:camel",
            "minecraft:camel_husk",
            "minecraft:donkey",
            "minecraft:horse",
            "minecraft:llama",
            "minecraft:trader_llama",
            "minecraft:mule",
            "minecraft:skeleton_horse",
            "minecraft:zombie_horse",
        ] {
            assert_eq!(mount_menu_for_entity(name), Some(MOUNT_MENU_HORSE), "{name}");
        }
        assert_eq!(mount_menu_for_entity("minecraft:nautilus"), Some(MOUNT_MENU_NAUTILUS));
        assert_eq!(mount_menu_for_entity("minecraft:zombie_nautilus"), Some(MOUNT_MENU_NAUTILUS));
        assert_eq!(mount_menu_for_entity("minecraft:llama_spit"), None);
        assert_eq!(mount_menu_for_entity("minecraft:pig"), None);
    }

    #[test]
    fn debug_sample_reads_long_array_and_type() {
        let mut w = Writer::new();
        w.varint(3); w.i64(10); w.i64(20); w.i64(30); w.varint(1);
        let buf = w.into_vec();
        assert_eq!(decode_debug_sample(&mut Reader::new(&buf)).unwrap(), (1, vec![10, 20, 30]));
    }

    #[test]
    fn chat_completions_decode_action_and_names() {
        let mut w = Writer::new();
        w.varint(2); w.varint(2); w.utf("Steve"); w.utf("Alex");
        let buf = w.into_vec();
        let (action, names) = decode_chat_completions(&mut Reader::new(&buf)).unwrap();
        assert_eq!(action, 2);
        assert_eq!(names, vec!["Steve".to_string(), "Alex".to_string()]);
    }

    #[test]
    fn test_instance_status_reads_component_and_optional_size() {
        let mut w = Writer::new();
        // component NBT: compound { text: "ok" }
        w.u8(10); w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(2); w.bytes(b"ok"); w.u8(0);
        w.bool(true); w.varint(4); w.varint(5); w.varint(6);
        let buf = w.into_vec();
        let (status, size) = decode_test_instance_status(&mut Reader::new(&buf)).unwrap();
        assert_eq!(status, "ok");
        assert_eq!(size, Some([4, 5, 6]));
    }

    #[test]
    fn custom_report_details_decode_pairs() {
        let mut w = Writer::new();
        w.varint(1); w.utf("note"); w.utf("value");
        let buf = w.into_vec();
        assert_eq!(decode_custom_report_details(&mut Reader::new(&buf)).unwrap(), vec![("note".to_string(), "value".to_string())]);
    }

    #[test]
    fn command_suggestions_decode_entries() {
        let mut w = Writer::new();
        w.varint(7); w.varint(2); w.varint(3); w.varint(2);
        w.utf("give"); w.bool(false);
        w.utf("gamemode"); w.bool(false);
        let buf = w.into_vec();
        let s = decode_command_suggestions(&mut Reader::new(&buf)).unwrap();
        assert_eq!((s.id, s.start, s.length), (7, 2, 3));
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.entries[0].0, "give");
        assert_eq!(s.entries[1].0, "gamemode");
        assert!(s.entries[0].1.is_none());
    }

    #[test]
    fn common_configuration_packets_decode_lists() {
        let mut w = Writer::new();
        w.varint(2); w.utf("minecraft:water"); w.utf("minecraft:spider");
        let buf = w.into_vec();
        assert_eq!(decode_post_effects(&mut Reader::new(&buf)).unwrap(), vec!["minecraft:water".to_string(), "minecraft:spider".to_string()]);

        let mut w = Writer::new();
        w.varint(2); w.utf("minecraft:vanilla"); w.utf("minecraft:redstone");
        let buf = w.into_vec();
        assert_eq!(decode_enabled_features(&mut Reader::new(&buf)).unwrap(), vec!["minecraft:vanilla".to_string(), "minecraft:redstone".to_string()]);

        let mut w = Writer::new();
        w.varint(5000);
        let buf = w.into_vec();
        assert!(decode_enabled_features(&mut Reader::new(&buf)).is_err());
    }

    #[test]
    fn server_links_decode_known_and_component_labels() {
        let mut w = Writer::new();
        w.varint(2);
        w.bool(true); w.varint(5); w.utf("https://example.com/community");
        w.bool(false);
        // component NBT: compound { text: "support" }
        w.u8(10); w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(7); w.bytes(b"support"); w.u8(0);
        w.utf("https://example.com/support");
        let buf = w.into_vec();
        let links = decode_server_links(&mut Reader::new(&buf)).unwrap();
        assert_eq!(links, vec![
            ("community".to_string(), "https://example.com/community".to_string()),
            ("support".to_string(), "https://example.com/support".to_string()),
        ]);
        let mut w = Writer::new();
        w.varint(300);
        let buf = w.into_vec();
        assert!(decode_server_links(&mut Reader::new(&buf)).is_err());
    }

    #[test]
    fn cookie_response_echoes_stored_payload_and_rejects_oversized() {
        let mut cookies = std::collections::HashMap::new();
        let body = encode_cookie_response(&cookies, "xycl:missing");
        let mut r = Reader::new(&body);
        assert_eq!(r.read_utf(32767).unwrap(), "xycl:missing");
        assert!(!r.read_bool().unwrap());
        assert_eq!(r.remaining(), 0);
        cookies.insert("xycl:token".to_string(), vec![1, 2, 3]);
        let body = encode_cookie_response(&cookies, "xycl:token");
        let mut r = Reader::new(&body);
        assert_eq!(r.read_utf(32767).unwrap(), "xycl:token");
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_byte_array(5120).unwrap(), vec![1, 2, 3]);
        assert_eq!(r.remaining(), 0);
        cookies.insert("xycl:big".to_string(), vec![9; 5121]);
        let body = encode_cookie_response(&cookies, "xycl:big");
        let mut r = Reader::new(&body);
        assert_eq!(r.read_utf(32767).unwrap(), "xycl:big");
        assert!(!r.read_bool().unwrap());
    }
}
