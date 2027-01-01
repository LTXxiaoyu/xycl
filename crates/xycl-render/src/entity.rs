//! Textured entity models: a 64x64-cell skin atlas, small box models per mob kind and
//! per-vertex mesh building with walk/head animation.
use crate::assets::Assets;
use crate::atlas::decode_png;
use crate::mesh::Vertex;
use std::collections::HashMap;
use std::f32::consts::PI;
use xycl_game::world::World;
use xycl_game::Entity;

pub const CELL: u32 = 64;
const COLS: u32 = 16;
const ROWS: u32 = 16;

#[derive(Clone, Copy)]
struct Cell { cx: u32, cy: u32, tw: u32, th: u32 }

/// Atlas of 64x64 entity skin cells built from the client jar.
pub struct EntityAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    cells: HashMap<String, Cell>,
    next_cell: u32,
    /// Player uuid -> atlas cell key holding that player's downloaded skin.
    player_skins: HashMap<[u8; 16], String>,
}

fn fit_skin(width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (CELL * CELL * 4) as usize];
    if width == 0 || height == 0 { return out; }
    for y in 0..CELL {
        for x in 0..CELL {
            let sx = ((x as u64 * width as u64) / CELL as u64) as u32;
            let sy = ((y as u64 * height as u64) / CELL as u64) as u32;
            let si = ((sy * width + sx) * 4) as usize;
            let di = ((y * CELL + x) * 4) as usize;
            if si + 4 <= data.len() {
                out[di..di + 4].copy_from_slice(&data[si..si + 4]);
            }
        }
    }
    out
}

impl EntityAtlas {
    pub fn build(assets: &Assets) -> Self {
        let width = COLS * CELL;
        let height = ROWS * CELL;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut cells: HashMap<String, Cell> = HashMap::new();
        let mut next_cell = 0u32;
        for kind in MODEL_KINDS {
            let Some(def) = model_for(kind) else { continue };
            let Some(bytes) = assets.read(&format!("assets/minecraft/textures/{}.png", def.texture)) else { continue };
            let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
            if next_cell >= COLS * ROWS { break; }
            let cx = (next_cell % COLS) * CELL;
            let cy = (next_cell / COLS) * CELL;
            next_cell += 1;
            let skin = fit_skin(w, h, &rgba);
            for y in 0..CELL {
                let dst = (((cy + y) * width + cx) * 4) as usize;
                let src_row = (y * CELL * 4) as usize;
                pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
            }
            cells.insert(kind.to_string(), Cell { cx, cy, tw: w, th: h });
        }
        // Sheep variants: baby body, adult wool and baby wool.
        for (key, file) in [
            ("sheep:baby", "entity/sheep/sheep_baby.png"),
            ("sheep:wool", "entity/sheep/sheep_wool.png"),
            ("sheep:wool_baby", "entity/sheep/sheep_wool_baby.png"),
        ] {
            let Some(bytes) = assets.read(&format!("assets/minecraft/textures/{file}")) else { continue };
            let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
            if next_cell >= COLS * ROWS { break; }
            let cx = (next_cell % COLS) * CELL;
            let cy = (next_cell / COLS) * CELL;
            next_cell += 1;
            let skin = fit_skin(w, h, &rgba);
            for y in 0..CELL {
                let dst = (((cy + y) * width + cx) * 4) as usize;
                let src_row = (y * CELL * 4) as usize;
                pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
            }
            cells.insert(key.to_string(), Cell { cx, cy, tw: w, th: h });
        }
        // Solid white cell for tinted fallback boxes.
        let (wx, wy) = ((next_cell % COLS) * CELL, (next_cell / COLS) * CELL);
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((wy + y) * width + wx + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        cells.insert("white".to_string(), Cell { cx: wx, cy: wy, tw: CELL, th: CELL });
        // Block entity textures (64x64 box layouts).
        for (key, file) in [
            ("chest:normal", "entity/chest/normal.png"),
            ("chest:trapped", "entity/chest/trapped.png"),
            ("chest:ender", "entity/chest/ender.png"),
            ("chest:christmas", "entity/chest/christmas.png"),
            ("chest:copper", "entity/chest/copper.png"),
            ("chest:copper_exposed", "entity/chest/copper_exposed.png"),
            ("chest:copper_weathered", "entity/chest/copper_weathered.png"),
            ("chest:copper_oxidized", "entity/chest/copper_oxidized.png"),
            ("chest:normal_left", "entity/chest/normal_left.png"),
            ("chest:normal_right", "entity/chest/normal_right.png"),
            ("chest:trapped_left", "entity/chest/trapped_left.png"),
            ("chest:trapped_right", "entity/chest/trapped_right.png"),
            ("chest:christmas_left", "entity/chest/christmas_left.png"),
            ("chest:christmas_right", "entity/chest/christmas_right.png"),
            ("chest:copper_left", "entity/chest/copper_left.png"),
            ("chest:copper_right", "entity/chest/copper_right.png"),
            ("chest:copper_exposed_left", "entity/chest/copper_exposed_left.png"),
            ("chest:copper_exposed_right", "entity/chest/copper_exposed_right.png"),
            ("chest:copper_weathered_left", "entity/chest/copper_weathered_left.png"),
            ("chest:copper_weathered_right", "entity/chest/copper_weathered_right.png"),
            ("chest:copper_oxidized_left", "entity/chest/copper_oxidized_left.png"),
            ("chest:copper_oxidized_right", "entity/chest/copper_oxidized_right.png"),
            ("shulker:default", "entity/shulker/shulker.png"),
            ("shulker:white", "entity/shulker/shulker_white.png"),
            ("shulker:orange", "entity/shulker/shulker_orange.png"),
            ("shulker:magenta", "entity/shulker/shulker_magenta.png"),
            ("shulker:light_blue", "entity/shulker/shulker_light_blue.png"),
            ("shulker:yellow", "entity/shulker/shulker_yellow.png"),
            ("shulker:lime", "entity/shulker/shulker_lime.png"),
            ("shulker:pink", "entity/shulker/shulker_pink.png"),
            ("shulker:gray", "entity/shulker/shulker_gray.png"),
            ("shulker:light_gray", "entity/shulker/shulker_light_gray.png"),
            ("shulker:cyan", "entity/shulker/shulker_cyan.png"),
            ("shulker:purple", "entity/shulker/shulker_purple.png"),
            ("shulker:blue", "entity/shulker/shulker_blue.png"),
            ("shulker:brown", "entity/shulker/shulker_brown.png"),
            ("shulker:green", "entity/shulker/shulker_green.png"),
            ("shulker:red", "entity/shulker/shulker_red.png"),
            ("shulker:black", "entity/shulker/shulker_black.png"),
            ("skull:skeleton", "entity/skeleton/skeleton.png"),
            ("skull:wither_skeleton", "entity/skeleton/wither_skeleton.png"),
            ("skull:zombie", "entity/zombie/zombie.png"),
            ("skull:creeper", "entity/creeper/creeper.png"),
            ("skull:player", "entity/player/wide/steve.png"),
            ("pot:base", "entity/decorated_pot/decorated_pot_base.png"),
            ("pot:side", "entity/decorated_pot/decorated_pot_side.png"),
            ("pot:angler_pottery_pattern", "entity/decorated_pot/angler_pottery_pattern.png"),
            ("pot:archer_pottery_pattern", "entity/decorated_pot/archer_pottery_pattern.png"),
            ("pot:arms_up_pottery_pattern", "entity/decorated_pot/arms_up_pottery_pattern.png"),
            ("pot:blade_pottery_pattern", "entity/decorated_pot/blade_pottery_pattern.png"),
            ("pot:brewer_pottery_pattern", "entity/decorated_pot/brewer_pottery_pattern.png"),
            ("pot:burn_pottery_pattern", "entity/decorated_pot/burn_pottery_pattern.png"),
            ("pot:danger_pottery_pattern", "entity/decorated_pot/danger_pottery_pattern.png"),
            ("pot:explorer_pottery_pattern", "entity/decorated_pot/explorer_pottery_pattern.png"),
            ("pot:flow_pottery_pattern", "entity/decorated_pot/flow_pottery_pattern.png"),
            ("pot:friend_pottery_pattern", "entity/decorated_pot/friend_pottery_pattern.png"),
            ("pot:guster_pottery_pattern", "entity/decorated_pot/guster_pottery_pattern.png"),
            ("pot:heart_pottery_pattern", "entity/decorated_pot/heart_pottery_pattern.png"),
            ("pot:heartbreak_pottery_pattern", "entity/decorated_pot/heartbreak_pottery_pattern.png"),
            ("pot:howl_pottery_pattern", "entity/decorated_pot/howl_pottery_pattern.png"),
            ("pot:miner_pottery_pattern", "entity/decorated_pot/miner_pottery_pattern.png"),
            ("pot:mourner_pottery_pattern", "entity/decorated_pot/mourner_pottery_pattern.png"),
            ("pot:plenty_pottery_pattern", "entity/decorated_pot/plenty_pottery_pattern.png"),
            ("pot:prize_pottery_pattern", "entity/decorated_pot/prize_pottery_pattern.png"),
            ("pot:scrape_pottery_pattern", "entity/decorated_pot/scrape_pottery_pattern.png"),
            ("pot:sheaf_pottery_pattern", "entity/decorated_pot/sheaf_pottery_pattern.png"),
            ("pot:shelter_pottery_pattern", "entity/decorated_pot/shelter_pottery_pattern.png"),
            ("pot:skull_pottery_pattern", "entity/decorated_pot/skull_pottery_pattern.png"),
            ("pot:snort_pottery_pattern", "entity/decorated_pot/snort_pottery_pattern.png"),
            ("skull:dragon", "entity/enderdragon/dragon.png"),
            ("skull:piglin", "entity/piglin/piglin.png"),
            ("banner:base", "entity/banner/banner_base.png"),
            ("conduit:base", "entity/conduit/base.png"),
            ("conduit:cage", "entity/conduit/cage.png"),
            ("conduit:wind", "entity/conduit/wind.png"),
            ("conduit:wind_vertical", "entity/conduit/wind_vertical.png"),
            ("conduit:eye_open", "entity/conduit/open_eye.png"),
            ("conduit:eye_closed", "entity/conduit/closed_eye.png"),
        ] {
            let Some(bytes) = assets.read(&format!("assets/minecraft/textures/{file}")) else { continue };
            let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
            // Animated wind strips: keep only the first frame (64x32) instead of squashing the strip.
            let (w, h, rgba) = if file.starts_with("entity/conduit/wind") && h > w {
                let frame_h = w / 2;
                (w, frame_h, rgba[..(w * frame_h * 4) as usize].to_vec())
            } else { (w, h, rgba) };
            if next_cell >= COLS * ROWS { break; }
            let cx = (next_cell % COLS) * CELL;
            let cy = (next_cell / COLS) * CELL;
            next_cell += 1;
            let skin = fit_skin(w, h, &rgba);
            for y in 0..CELL {
                let dst = (((cy + y) * width + cx) * 4) as usize;
                let src_row = (y * CELL * 4) as usize;
                pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
            }
            cells.insert(key.to_string(), Cell { cx, cy, tw: w, th: h });
        }
        for wood in ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "pale_oak", "poplar"] {
            for (prefix, folder) in [("boat", "boat"), ("chest_boat", "chest_boat")] {
                let key = format!("{prefix}:{wood}");
                let Some(bytes) = assets.read(&format!("assets/minecraft/textures/entity/{folder}/{wood}.png")) else { continue };
                let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
                if next_cell >= COLS * ROWS { break; }
                let cx = (next_cell % COLS) * CELL;
                let cy = (next_cell / COLS) * CELL;
                next_cell += 1;
                let skin = fit_skin(w, h, &rgba);
                for y in 0..CELL {
                    let dst = (((cy + y) * width + cx) * 4) as usize;
                    let src_row = (y * CELL * 4) as usize;
                    pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
                }
                cells.insert(key, Cell { cx, cy, tw: w, th: h });
            }
        }
        if let Some(bytes) = assets.read("assets/minecraft/textures/entity/minecart/minecart.png") {
            if let Some((w, h, rgba)) = decode_png(&bytes) {
                if next_cell < COLS * ROWS {
                    let cx = (next_cell % COLS) * CELL;
                    let cy = (next_cell / COLS) * CELL;
                    next_cell += 1;
                    let skin = fit_skin(w, h, &rgba);
                    for y in 0..CELL {
                        let dst = (((cy + y) * width + cx) * 4) as usize;
                        let src_row = (y * CELL * 4) as usize;
                        pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
                    }
                    cells.insert("minecart".to_string(), Cell { cx, cy, tw: w, th: h });
                }
            }
        }
        Self { width, height, pixels, cells, next_cell, player_skins: HashMap::new() }
    }

    pub fn has(&self, key: &str) -> bool { self.cells.contains_key(key) }

    /// Compose a banner flag texture (base color + pattern layers) into a free atlas cell.
    /// Returns true when a new cell was written (the GPU texture then needs re-uploading).
    pub fn ensure_banner(&mut self, key: &str, banner: &BannerAtlas, base: usize, layers: &[(String, u8)]) -> bool {
        if self.cells.contains_key(key) || self.next_cell >= COLS * ROWS || banner.base.len() < 64 * 64 * 4 {
            return false;
        }
        let mut img = vec![0u8; 64 * 64 * 4];
        let bc = DYE_COLORS[base.min(15)];
        for i in 0..4096 {
            let sa = banner.base[i * 4 + 3];
            if sa == 0 { continue; }
            for k in 0..3 {
                img[i * 4 + k] = ((banner.base[i * 4 + k] as u16 * bc[k] as u16) / 255) as u8;
            }
            img[i * 4 + 3] = sa;
        }
        for (name, color) in layers {
            let Some(tex) = banner.patterns.get(name) else { continue };
            if tex.len() < 64 * 64 * 4 { continue; }
            let c = DYE_COLORS[(*color as usize) % 16];
            for i in 0..4096 {
                let sa = tex[i * 4 + 3];
                if sa == 0 { continue; }
                let a = sa as f32 / 255.0;
                for k in 0..3 {
                    let src = tex[i * 4 + k] as f32 * c[k] as f32 / 255.0;
                    img[i * 4 + k] = (src * a + img[i * 4 + k] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                }
                img[i * 4 + 3] = sa.max(img[i * 4 + 3]);
            }
        }
        // Thin box edges (and any transparent gaps) get the plain base color.
        for i in 0..4096 {
            if img[i * 4 + 3] == 0 {
                img[i * 4..i * 4 + 4].copy_from_slice(&[bc[0], bc[1], bc[2], 255]);
            }
        }
        let idx = self.next_cell;
        self.next_cell += 1;
        let cx = (idx % COLS) * CELL;
        let cy = (idx / COLS) * CELL;
        for y in 0..CELL as usize {
            let dst = (((cy as usize + y) * self.width as usize + cx as usize) * 4) as usize;
            let src_row = y * 64 * 4;
            self.pixels[dst..dst + 64 * 4].copy_from_slice(&img[src_row..src_row + 64 * 4]);
        }
        self.cells.insert(key.to_string(), Cell { cx, cy, tw: 64, th: 64 });
        true
    }

    /// Convert a downloaded player skin to the modern 64x64 layout. Legacy 64x32 skins have
    /// their left limbs mirrored from the right ones exactly like the vanilla skin loader.
    fn modern_skin(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
        if rgba.len() < (width * height * 4) as usize || width == 0 || height == 0 { return None; }
        let mut out = vec![0u8; 64 * 64 * 4];
        if width == 64 && height == 64 {
            out.copy_from_slice(&rgba[..64 * 64 * 4]);
            return Some(out);
        }
        if width == 64 && height == 32 {
            out[..64 * 32 * 4].copy_from_slice(&rgba[..64 * 32 * 4]);
            let copy = |out: &mut Vec<u8>, sx: usize, sy: usize, w: usize, h: usize, dx: i32, dy: i32| {
                for yy in 0..h {
                    for xx in 0..w {
                        let s = ((sy + yy) * 64 + (sx + (w - 1 - xx))) * 4;
                        let tx = (sx as i32 + dx + xx as i32) as usize;
                        let ty = (sy as i32 + dy + yy as i32) as usize;
                        let d = (ty * 64 + tx) * 4;
                        out[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
                    }
                }
            };
            for (sx, sy, w, h, dx, dy) in [
                (4, 16, 4, 4, 16, 32), (8, 16, 4, 4, 16, 32),
                (0, 20, 8, 8, 24, 32), (4, 20, 4, 12, 16, 32),
                (8, 20, 4, 4, 8, 32), (12, 20, 4, 12, 4, 32),
                (44, 16, 4, 4, -8, 32), (48, 16, 4, 4, -8, 32),
                (40, 20, 8, 8, 0, 32), (44, 20, 4, 12, -8, 32),
                (48, 20, 4, 4, -4, 32), (52, 20, 4, 12, -12, 32),
            ] {
                copy(&mut out, sx, sy, w, h, dx, dy);
            }
            return Some(out);
        }
        None
    }

    /// Copy a downloaded skin PNG into a free atlas cell and remember it for this player uuid.
    pub fn add_player_skin(&mut self, uuid: [u8; 16], width: u32, height: u32, rgba: &[u8], slim: bool) -> bool {
        if self.player_skins.contains_key(&uuid) || self.next_cell >= COLS * ROWS { return false; }
        let Some(img) = Self::modern_skin(width, height, rgba) else { return false; };
        let idx = self.next_cell;
        self.next_cell += 1;
        let cx = (idx % COLS) * CELL;
        let cy = (idx / COLS) * CELL;
        for y in 0..CELL as usize {
            let dst = (((cy as usize + y) * self.width as usize + cx as usize) * 4) as usize;
            let src_row = y * 64 * 4;
            self.pixels[dst..dst + 64 * 4].copy_from_slice(&img[src_row..src_row + 64 * 4]);
        }
        let prefix = if slim { "player_slim:" } else { "player_skin:" };
        let key = format!("{prefix}{}", uuid.iter().map(|b| format!("{b:02x}")).collect::<String>());
        self.cells.insert(key.clone(), Cell { cx, cy, tw: 64, th: 64 });
        self.player_skins.insert(uuid, key);
        true
    }

    pub fn player_skin_key(&self, uuid: [u8; 16]) -> Option<&str> {
        self.player_skins.get(&uuid).map(|s| s.as_str())
    }
    /// Convert skin pixel coordinates (in the source texture's texels) to atlas UVs.
    pub fn skin_uv(&self, key: &str, u: f32, v: f32) -> [f32; 2] {
        let Some(c) = self.cells.get(key) else { return [0.0, 0.0]; };
        [
            (c.cx as f32 + u * CELL as f32 / c.tw as f32) / self.width as f32,
            (c.cy as f32 + v * CELL as f32 / c.th as f32) / self.height as f32,
        ]
    }
}

#[derive(Clone, Copy)]
enum Anim {
    None,
    Head,
    Limb { phase: f32 },
    Spider { side: f32, phase: f32 },
}

#[derive(Clone)]
struct PartBox {
    u: f32, v: f32,
    ox: f32, oy: f32, oz: f32,
    w: f32, h: f32, d: f32,
    mirror: bool,
}

fn bx(u: f32, v: f32, ox: f32, oy: f32, oz: f32, w: f32, h: f32, d: f32) -> PartBox {
    PartBox { u, v, ox, oy, oz, w, h, d, mirror: false }
}
fn bxm(u: f32, v: f32, ox: f32, oy: f32, oz: f32, w: f32, h: f32, d: f32) -> PartBox {
    PartBox { u, v, ox, oy, oz, w, h, d, mirror: true }
}

struct Part {
    pivot: [f32; 3],
    rot: [f32; 3],
    boxes: Vec<PartBox>,
    anim: Anim,
    /// 0 = not an arm, 1 = main (right) arm, 2 = offhand (left) arm.
    arm: u8,
    scale: f32,
}

fn part(pivot: [f32; 3], boxes: Vec<PartBox>, anim: Anim) -> Part {
    Part { pivot, rot: [0.0; 3], boxes, anim, arm: 0, scale: 1.0 }
}
fn part_rot(pivot: [f32; 3], rot: [f32; 3], boxes: Vec<PartBox>, anim: Anim) -> Part {
    Part { pivot, rot, boxes, anim, arm: 0, scale: 1.0 }
}
fn part_arm(pivot: [f32; 3], boxes: Vec<PartBox>, anim: Anim, arm: u8) -> Part {
    Part { pivot, rot: [0.0; 3], boxes, anim, arm, scale: 1.0 }
}
fn part_scale(pivot: [f32; 3], scale: f32, boxes: Vec<PartBox>, anim: Anim) -> Part {
    Part { pivot, rot: [0.0; 3], boxes, anim, arm: 0, scale }
}

pub struct ModelDef {
    pub texture: &'static str,
    pub parts: Vec<Part>,
}

/// Kinds with a model; also the list preloaded into the entity atlas.
const MODEL_KINDS: &[&str] = &[
    "minecraft:player", "minecraft:zombie", "minecraft:zombie_villager", "minecraft:husk",
    "minecraft:drowned", "minecraft:skeleton", "minecraft:stray", "minecraft:wither_skeleton",
    "minecraft:bogged", "minecraft:creeper", "minecraft:pig", "minecraft:cow",
    "minecraft:mooshroom", "minecraft:sheep", "minecraft:chicken", "minecraft:spider",
    "minecraft:cave_spider", "minecraft:slime", "minecraft:magma_cube", "minecraft:ghast",
    "minecraft:villager", "minecraft:iron_golem", "minecraft:snow_golem", "minecraft:squid",
    "minecraft:enderman", "minecraft:bee", "minecraft:wolf", "minecraft:fox",
    "minecraft:endermite", "minecraft:silverfish", "minecraft:bat", "minecraft:vex",
    "minecraft:piglin", "minecraft:pillager", "minecraft:vindicator", "minecraft:evoker", "minecraft:illusioner",
    "minecraft:shulker", "minecraft:allay", "minecraft:axolotl", "minecraft:goat", "minecraft:panda", "minecraft:polar_bear",
    "minecraft:camel", "minecraft:armor_stand", "minecraft:strider", "minecraft:warden", "minecraft:breeze", "minecraft:ravager",
    "minecraft:blaze", "minecraft:zombified_piglin", "minecraft:piglin_brute", "minecraft:witch",
    "minecraft:guardian", "minecraft:elder_guardian",
    "minecraft:rabbit", "minecraft:dolphin", "minecraft:hoglin", "minecraft:zoglin", "minecraft:phantom",
    "minecraft:cod", "minecraft:salmon", "minecraft:turtle",
    "minecraft:frog", "minecraft:tadpole", "minecraft:pufferfish", "minecraft:tropical_fish",
    "minecraft:cat", "minecraft:llama", "minecraft:sniffer",
    "minecraft:horse", "minecraft:donkey", "minecraft:mule",
    "minecraft:parrot", "minecraft:armadillo",
    "minecraft:glow_squid", "minecraft:skeleton_horse", "minecraft:zombie_horse",
    "minecraft:trader_llama", "minecraft:wandering_trader", "minecraft:ocelot",
];

/// Blaze: floating head with twelve orbiting rods (static creation angles).
/// Guardian / elder guardian: body head box, 12 spikes, eye and 3-segment tail.
fn guardian_parts(scale: f32) -> Vec<Part> {
    let s = scale;
    let b = |u: f32, v: f32, ox: f32, oy: f32, oz: f32, w: f32, h: f32, d: f32| bx(u, v, ox * s, oy * s, oz * s, w * s, h * s, d * s);
    let m = |u: f32, v: f32, ox: f32, oy: f32, oz: f32, w: f32, h: f32, d: f32| bxm(u, v, ox * s, oy * s, oz * s, w * s, h * s, d * s);
    let mut boxes = vec![
        b(0.0, 0.0, -6.0, -22.0, -8.0, 12.0, 12.0, 16.0),
        b(0.0, 28.0, -8.0, -22.0, -6.0, 2.0, 12.0, 12.0),
        m(0.0, 28.0, 6.0, -22.0, -6.0, 2.0, 12.0, 12.0),
        b(16.0, 40.0, -6.0, -10.0, -6.0, 12.0, 2.0, 12.0),
        b(16.0, 40.0, -6.0, -24.0, -6.0, 12.0, 2.0, 12.0),
    ];
    let mut parts = vec![part([0.0, 24.0 * s, 0.0], std::mem::take(&mut boxes), Anim::None)];
    // Eye (offset vanilla z -8.25 -> our +8.25).
    parts.push(part([0.0, 24.0 * s, 8.25 * s], vec![b(8.0, 0.0, -1.0, -17.0, -1.0, 2.0, 2.0, 1.0)], Anim::None));
    const SX: [f32; 12] = [0.0, 0.0, 8.0, -8.0, -8.0, 8.0, 8.0, -8.0, 0.0, 0.0, 8.0, -8.0];
    const SY: [f32; 12] = [-8.0, -8.0, -8.0, -8.0, 0.0, 0.0, 0.0, 0.0, 8.0, 8.0, 8.0, 8.0];
    const SZ: [f32; 12] = [8.0, -8.0, 0.0, 0.0, -8.0, -8.0, 8.0, 8.0, 8.0, -8.0, 0.0, 0.0];
    const XR: [f32; 12] = [1.75, 0.25, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5, 1.25, 0.75, 0.0, 0.0];
    const YR: [f32; 12] = [0.0, 0.0, 0.0, 0.0, 0.25, 1.75, 1.25, 0.75, 0.0, 0.0, 0.0, 0.0];
    const ZR: [f32; 12] = [0.0, 0.0, 0.25, 1.75, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.75, 1.25];
    for i in 0..12 {
        let off = 1.0 + (i as f32).cos() * 0.01;
        let p = part_rot(
            [SX[i] * off * s, (24.0 - (16.0 + SY[i] * off)) * s, -(SZ[i] * off) * s],
            [PI * XR[i], PI * YR[i], -PI * ZR[i]],
            vec![b(0.0, 0.0, -1.0, -4.5, -1.0, 2.0, 9.0, 2.0)],
            Anim::None,
        );
        parts.push(p);
    }
    // Tail: tail0 at origin, tail1 offset (-1.5,0.5,14), tail2 at its end.
    parts.push(part([0.0, 24.0 * s, 0.0], vec![b(40.0, 0.0, -2.0, -18.0, -15.0, 4.0, 4.0, 8.0)], Anim::None));
    parts.push(part([-1.5 * s, 23.5 * s, -14.0 * s], vec![b(0.0, 54.0, 0.0, -17.0, -7.0, 3.0, 3.0, 7.0)], Anim::None));
    parts.push(part([-1.0 * s, 23.0 * s, -20.0 * s], vec![
        b(41.0, 32.0, 0.0, -16.0, -6.0, 2.0, 2.0, 6.0),
        b(25.0, 19.0, 1.0, -19.5, -12.0, 1.0, 9.0, 9.0),
    ], Anim::None));
    parts
}
fn blaze_parts() -> Vec<Part> {
    let rod = || PartBox { u: 0.0, v: 16.0, ox: 0.0, oy: -8.0, oz: 0.0, w: 2.0, h: 8.0, d: 2.0, mirror: false };
    let mut parts = vec![part([0.0, 24.0, 0.0], vec![bx(0.0, 0.0, -4.0, -4.0, -4.0, 8.0, 8.0, 8.0)], Anim::None)];
    for i in 0..12 {
        let (angle, radius, y) = if i < 4 {
            (i as f32 * PI / 2.0, 9.0, -2.0 + ((i * 2) as f32 * 0.25).cos())
        } else if i < 8 {
            (PI / 4.0 + (i - 4) as f32 * PI / 2.0, 7.0, 2.0 + ((i * 2) as f32 * 0.25).cos())
        } else {
            (0.47123894 + (i - 8) as f32 * PI / 2.0, 5.0, 11.0 + (i as f32 * 1.5 * 0.5).cos())
        };
        let x = angle.cos() * radius;
        let z = angle.sin() * radius;
        parts.push(part([x, 24.0 - y, z], vec![rod()], Anim::None));
    }
    parts
}
fn humanoid_parts() -> Vec<Part> {
    vec![
        part([0.0, 24.0, 0.0], vec![bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0)], Anim::Head),
        part([0.0, 24.0, 0.0], vec![bx(16.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part_arm([-6.0, 22.0, 0.0], vec![bx(40.0, 16.0, -2.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }, 1),
        part_arm([6.0, 22.0, 0.0], vec![bx(32.0, 48.0, -2.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }, 2),
        part([-2.0, 12.0, 0.0], vec![bx(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 12.0, 0.0], vec![bx(16.0, 48.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }),
    ]
}

/// Slim (3px arms) player model used for skins whose metadata says "slim".
fn humanoid_parts_slim() -> Vec<Part> {
    vec![
        part([0.0, 24.0, 0.0], vec![bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0)], Anim::Head),
        part([0.0, 24.0, 0.0], vec![bx(16.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part_arm([-6.0, 22.0, 0.0], vec![bx(40.0, 16.0, -1.0, -10.0, -2.0, 3.0, 12.0, 4.0)], Anim::Limb { phase: PI }, 1),
        part_arm([6.0, 22.0, 0.0], vec![bx(32.0, 48.0, -2.0, -10.0, -2.0, 3.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }, 2),
        part([-2.0, 12.0, 0.0], vec![bx(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 12.0, 0.0], vec![bx(16.0, 48.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }),
    ]
}

fn skeleton_parts() -> Vec<Part> {
    vec![
        part([0.0, 24.0, 0.0], vec![bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0)], Anim::Head),
        part([0.0, 24.0, 0.0], vec![bx(16.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part_arm([-5.0, 22.0, 0.0], vec![bx(40.0, 16.0, -1.0, -10.0, -1.0, 2.0, 12.0, 2.0)], Anim::Limb { phase: PI }, 1),
        part_arm([5.0, 22.0, 0.0], vec![bxm(40.0, 16.0, -1.0, -10.0, -1.0, 2.0, 12.0, 2.0)], Anim::Limb { phase: 0.0 }, 2),
        part([-2.0, 12.0, 0.0], vec![bx(0.0, 16.0, -1.0, -12.0, -1.0, 2.0, 12.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 12.0, 0.0], vec![bxm(0.0, 16.0, -1.0, -12.0, -1.0, 2.0, 12.0, 2.0)], Anim::Limb { phase: PI }),
    ]
}

fn creeper_parts() -> Vec<Part> {
    vec![
        part([0.0, 18.0, 0.0], vec![bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0)], Anim::Head),
        part([0.0, 18.0, 0.0], vec![bx(16.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part([-2.0, 6.0, -4.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 6.0, -4.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: PI }),
        part([-2.0, 6.0, 4.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: PI }),
        part([2.0, 6.0, 4.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn pig_parts() -> Vec<Part> {
    vec![
        part([0.0, 12.0, 6.0], vec![bx(0.0, 0.0, -4.0, -4.0, 0.0, 8.0, 8.0, 8.0), bx(16.0, 16.0, -2.0, -3.0, 8.0, 4.0, 3.0, 1.0)], Anim::Head),
        part_rot([0.0, 13.0, -2.0], [PI / 2.0, 0.0, 0.0], vec![bx(28.0, 8.0, -5.0, -6.0, -1.0, 10.0, 16.0, 8.0)], Anim::None),
        part([-3.0, 6.0, -7.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([3.0, 6.0, -7.0], vec![bxm(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: PI }),
        part([-3.0, 6.0, 5.0], vec![bx(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: PI }),
        part([3.0, 6.0, 5.0], vec![bxm(0.0, 16.0, -2.0, -6.0, -2.0, 4.0, 6.0, 4.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn cow_parts() -> Vec<Part> {
    let leg = |mirror: bool| {
        if mirror { bxm(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0) } else { bx(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0) }
    };
    vec![
        part([0.0, 20.0, 8.0], vec![
            bx(0.0, 0.0, -4.0, -4.0, 0.0, 8.0, 8.0, 6.0),
            bx(1.0, 33.0, -3.0, -4.0, 6.0, 6.0, 3.0, 1.0),
            bx(22.0, 0.0, -5.0, 2.0, 4.0, 1.0, 3.0, 1.0),
            bx(22.0, 0.0, 4.0, 2.0, 4.0, 1.0, 3.0, 1.0),
        ], Anim::Head),
        part_rot([0.0, 19.0, -2.0], [PI / 2.0, 0.0, 0.0], vec![
            bx(18.0, 4.0, -6.0, -8.0, -3.0, 12.0, 18.0, 10.0),
            bx(52.0, 0.0, -2.0, -8.0, 7.0, 4.0, 6.0, 1.0),
        ], Anim::None),
        part([-4.0, 12.0, -7.0], vec![leg(false)], Anim::Limb { phase: 0.0 }),
        part([4.0, 12.0, -7.0], vec![leg(true)], Anim::Limb { phase: PI }),
        part([-4.0, 12.0, 5.0], vec![leg(false)], Anim::Limb { phase: PI }),
        part([4.0, 12.0, 5.0], vec![leg(true)], Anim::Limb { phase: 0.0 }),
    ]
}

fn sheep_parts() -> Vec<Part> {
    let leg = |mirror: bool| {
        if mirror { bxm(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0) } else { bx(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0) }
    };
    vec![
        part([0.0, 18.0, 8.0], vec![bx(0.0, 0.0, -3.0, -2.0, -2.0, 6.0, 6.0, 8.0)], Anim::Head),
        part_rot([0.0, 19.0, -2.0], [PI / 2.0, 0.0, 0.0], vec![bx(28.0, 8.0, -4.0, -6.0, 1.0, 8.0, 16.0, 6.0)], Anim::None),
        part([-3.0, 12.0, -7.0], vec![leg(true)], Anim::Limb { phase: 0.0 }),
        part([3.0, 12.0, -7.0], vec![leg(false)], Anim::Limb { phase: PI }),
        part([-3.0, 12.0, 5.0], vec![leg(true)], Anim::Limb { phase: PI }),
        part([3.0, 12.0, 5.0], vec![leg(false)], Anim::Limb { phase: 0.0 }),
    ]
}

/// Adult sheep wool layer (SheepFurModel with the 0.6/1.75/0.5 cube deformations).
fn sheep_wool_parts() -> Vec<Part> {
    let leg = |mirror: bool| {
        if mirror { bxm(0.0, 16.0, -2.5, -6.5, -2.5, 5.0, 7.0, 5.0) } else { bx(0.0, 16.0, -2.5, -6.5, -2.5, 5.0, 7.0, 5.0) }
    };
    vec![
        part([0.0, 18.0, 8.0], vec![bx(0.0, 0.0, -3.6, -2.6, -2.6, 7.2, 7.2, 7.2)], Anim::Head),
        part_rot([0.0, 19.0, -2.0], [PI / 2.0, 0.0, 0.0], vec![bx(28.0, 8.0, -5.75, -7.75, -0.75, 11.5, 19.5, 9.5)], Anim::None),
        part([-3.0, 12.0, -7.0], vec![leg(true)], Anim::Limb { phase: 0.0 }),
        part([3.0, 12.0, -7.0], vec![leg(false)], Anim::Limb { phase: PI }),
        part([-3.0, 12.0, 5.0], vec![leg(true)], Anim::Limb { phase: PI }),
        part([3.0, 12.0, 5.0], vec![leg(false)], Anim::Limb { phase: 0.0 }),
    ]
}

/// Baby sheep body; the baby wool layer reuses this geometry with sheep_wool_baby.
fn baby_sheep_parts() -> Vec<Part> {
    vec![
        part([0.0, 7.0, -0.5], vec![bx(0.0, 10.0, -3.0, -2.0, -4.5, 6.0, 4.0, 9.0)], Anim::None),
        part([0.0, 8.5, 2.5], vec![bx(0.0, 0.0, -2.5, -0.5, -1.5, 5.0, 5.0, 5.0)], Anim::Head),
        part([-2.0, 5.0, -3.0], vec![bx(0.0, 23.0, -1.0, -5.0, -1.0, 2.0, 5.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 5.0, -3.0], vec![bx(24.0, 12.0, -1.0, -5.0, -1.0, 2.0, 5.0, 2.0)], Anim::Limb { phase: PI }),
        part([-2.0, 5.0, 2.0], vec![bx(8.0, 23.0, -1.0, -5.0, -1.0, 2.0, 5.0, 2.0)], Anim::Limb { phase: PI }),
        part([2.0, 5.0, 2.0], vec![bx(24.0, 5.0, -1.0, -5.0, -1.0, 2.0, 5.0, 2.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn chicken_parts() -> Vec<Part> {
    vec![
        part([0.0, 9.0, 4.0], vec![
            bx(0.0, 0.0, -2.0, 0.0, -1.0, 4.0, 6.0, 3.0),
            bx(14.0, 0.0, -2.0, 2.0, 2.0, 4.0, 2.0, 2.0),
            bx(14.0, 4.0, -1.0, 0.0, 1.0, 2.0, 2.0, 2.0),
        ], Anim::Head),
        part_rot([0.0, 8.0, 0.0], [PI / 2.0, 0.0, 0.0], vec![bx(0.0, 9.0, -3.0, -3.0, -3.0, 6.0, 8.0, 6.0)], Anim::None),
        part([-2.0, 5.0, -1.0], vec![bx(26.0, 0.0, -1.0, -5.0, 0.0, 3.0, 5.0, 3.0)], Anim::Limb { phase: 0.0 }),
        part([1.0, 5.0, -1.0], vec![bx(26.0, 0.0, -1.0, -5.0, 0.0, 3.0, 5.0, 3.0)], Anim::Limb { phase: PI }),
        part([-4.0, 11.0, 0.0], vec![bx(24.0, 13.0, 0.0, -4.0, -3.0, 1.0, 4.0, 6.0)], Anim::None),
        part([4.0, 11.0, 0.0], vec![bx(24.0, 13.0, -1.0, -4.0, -3.0, 1.0, 4.0, 6.0)], Anim::None),
    ]
}

fn spider_parts() -> Vec<Part> {
    let right = |side: f32, phase: f32, y: f32| -> Part {
        let _ = y;
        part_rot([-4.0, 9.0, 0.0], [0.0, 0.0, 0.0], vec![bx(18.0, 0.0, -15.0, -1.0, -1.0, 16.0, 2.0, 2.0)], Anim::Spider { side, phase })
    };
    let left = |side: f32, phase: f32| -> Part {
        part_rot([4.0, 9.0, 0.0], [0.0, 0.0, 0.0], vec![bxm(18.0, 0.0, -1.0, -1.0, -1.0, 16.0, 2.0, 2.0)], Anim::Spider { side, phase })
    };
    let mut legs = Vec::new();
    // (z, mc yRot, mc zRot) pairs for hind, middle hind, middle front, front.
    let right_legs = [(-2.0f32, 0.7853982f32, -0.7853982f32), (-1.0, 0.3926991, -0.58119464), (0.0, -0.3926991, -0.58119464), (1.0, -0.7853982, -0.7853982)];
    let left_legs = [(-2.0f32, -0.7853982f32, 0.7853982f32), (-1.0, -0.3926991, 0.58119464), (0.0, 0.3926991, 0.58119464), (1.0, 0.7853982, 0.7853982)];
    for (i, (z, yr, zr)) in right_legs.iter().enumerate() {
        let mut p = right(1.0, i as f32 * PI / 2.0, 0.0);
        p.pivot = [-4.0, 9.0, *z];
        p.rot = [0.0, *yr, -*zr];
        legs.push(p);
    }
    for (i, (z, yr, zr)) in left_legs.iter().enumerate() {
        let mut p = left(-1.0, i as f32 * PI / 2.0);
        p.pivot = [4.0, 9.0, *z];
        p.rot = [0.0, *yr, -*zr];
        legs.push(p);
    }
    let mut parts = vec![
        part([0.0, 9.0, 3.0], vec![bx(32.0, 4.0, -4.0, -4.0, 0.0, 8.0, 8.0, 8.0)], Anim::Head),
        part([0.0, 9.0, 0.0], vec![bx(0.0, 0.0, -3.0, -3.0, -3.0, 6.0, 6.0, 6.0)], Anim::None),
        part([0.0, 9.0, -9.0], vec![bx(0.0, 12.0, -5.0, -4.0, -6.0, 10.0, 8.0, 12.0)], Anim::None),
    ];
    parts.extend(legs);
    parts
}

fn slime_parts() -> Vec<Part> {
    // SlimeModel inner cube at size 1; the renderer scales the whole model by the slime size.
    vec![part_scale([0.0, 24.0, 0.0], 1.0, vec![
        bx(0.0, 16.0, -3.0, -23.0, -3.0, 6.0, 6.0, 6.0),
        bx(32.0, 0.0, -3.25, -20.0, 1.5, 2.0, 2.0, 2.0),
        bx(32.0, 4.0, 1.25, -20.0, 1.5, 2.0, 2.0, 2.0),
        bx(32.0, 8.0, 0.0, -22.0, 2.5, 1.0, 1.0, 1.0),
    ], Anim::None)]
}

fn ghast_parts() -> Vec<Part> {
    let mut parts = vec![part_scale([0.0, 46.0, 0.0], 4.5, vec![
        bx(0.0, 0.0, -8.0, -8.0, -8.0, 16.0, 16.0, 16.0),
    ], Anim::None)];
    // Tentacle lengths come from vanilla's RandomSource seed 1660.
    let lengths = [8.0f32, 13.0, 9.0, 11.0, 11.0, 10.0, 12.0, 9.0, 12.0];
    for (i, len) in lengths.iter().enumerate() {
        let i = i as f32;
        let xo = ((i % 3.0 - (i / 3.0 % 2.0) * 0.5 + 0.25) / 2.0 * 2.0 - 1.0) * 5.0;
        let yo = ((i / 3.0) / 2.0 * 2.0 - 1.0) * 5.0;
        parts.push(part_scale([xo * 4.5, 14.0, -yo * 4.5], 4.5, vec![
            bx(0.0, 0.0, -1.0, -*len, -1.0, 2.0, *len, 2.0),
        ], Anim::None));
    }
    parts
}

/// Rabbit: body, tail, head, ears, front legs and haunches chained through vanilla part offsets.
fn rabbit_parts() -> Vec<Part> {
    let body = root_pose([0.0, 23.0, 4.0], [-0.3927, 0.0, 0.0]);
    let tail = child_pose(body, [0.0, -4.9916, 0.0125], [0.0, 0.0, 0.0]);
    let head = child_pose(body, [0.0, -5.2929, -8.1213], [0.3927, 0.0, 0.0]);
    let left_ear = child_pose(head, [1.5, -3.7071, -0.8787], [0.0, 0.0, 0.0]);
    let right_ear = child_pose(head, [-1.5, -3.7071, -0.8787], [0.0, 0.0, 0.0]);
    let front_legs = child_pose(body, [0.0, -1.5349, -6.3108], [0.0, 0.0, 0.0]);
    let right_front = child_pose(front_legs, [-2.0, 1.9239, 0.3827], [0.3927, 0.0, 0.0]);
    let left_front = child_pose(front_legs, [2.0, 1.9239, 0.4827], [0.3927, 0.0, 0.0]);
    let back_legs = root_pose([0.0, 23.0, 4.0], [0.0, 0.0, 0.0]);
    let right_hind = child_pose(back_legs, [-3.0, 0.5, 0.0], [0.0, 0.0, 0.0]);
    let right_haunch = child_pose(right_hind, [0.0, -0.5, 0.0], [0.0, 0.3927, 0.0]);
    let left_hind = child_pose(back_legs, [3.0, 0.5, 0.0], [0.0, 0.0, 0.0]);
    let left_haunch = child_pose(left_hind, [0.0, -0.5, 0.0], [0.0, -0.3927, 0.0]);
    vec![
        posed_part(body, vec![vbox(0.0, 0.0, -4.0, -6.0, -9.0, 8.0, 6.0, 10.0)], Anim::None),
        posed_part(tail, vec![vbox(20.0, 16.0, -2.0, -3.0084, -1.0125, 4.0, 4.0, 4.0)], Anim::None),
        posed_part(head, vec![vbox(0.0, 16.0, -2.5, -3.0, -4.0, 5.0, 5.0, 5.0)], Anim::Head),
        posed_part(left_ear, vec![vbox(32.0, 0.0, -1.0, -4.2929, -0.1213, 2.0, 5.0, 1.0)], Anim::None),
        posed_part(right_ear, vec![vbox(26.0, 0.0, -1.0, -4.2929, -0.1213, 2.0, 5.0, 1.0)], Anim::None),
        posed_part(right_front, vec![vbox(36.0, 18.0, -0.9, -1.0, -0.9, 2.0, 4.0, 2.0)], Anim::None),
        posed_part(left_front, vec![vbox(44.0, 18.0, -1.0, -1.0, -1.0, 2.0, 4.0, 2.0)], Anim::None),
        posed_part(right_haunch, vec![vbox(20.0, 24.0, -1.0, 0.0, -5.0, 2.0, 1.0, 6.0)], Anim::None),
        posed_part(left_haunch, vec![vbox(36.0, 24.0, -1.0, 0.0, -5.0, 2.0, 1.0, 6.0)], Anim::None),
    ]
}

fn dolphin_parts() -> Vec<Part> {
    let body = root_pose([0.0, 22.0, -5.0], [0.0, 0.0, 0.0]);
    let back_fin = child_pose(body, [0.0, 0.0, 0.0], [1.0471976, 0.0, 0.0]);
    let left_fin = child_pose(body, [2.0, -2.0, 4.0], [1.0471976, 0.0, 2.0943952]);
    let right_fin = child_pose(body, [-2.0, -2.0, 4.0], [1.0471976, 0.0, -2.0943952]);
    let tail = child_pose(body, [0.0, -2.5, 11.0], [-0.10471976, 0.0, 0.0]);
    let tail_fin = child_pose(tail, [0.0, 0.0, 9.0], [0.0, 0.0, 0.0]);
    let head = child_pose(body, [0.0, -4.0, -3.0], [0.0, 0.0, 0.0]);
    let nose = child_pose(head, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    vec![
        posed_part(body, vec![vbox(22.0, 0.0, -4.0, -7.0, 0.0, 8.0, 7.0, 13.0)], Anim::None),
        posed_part(back_fin, vec![vbox(51.0, 0.0, -0.5, 0.0, 8.0, 1.0, 4.0, 5.0)], Anim::None),
        posed_part(left_fin, vec![vboxm(48.0, 20.0, -0.5, -4.0, 0.0, 1.0, 4.0, 7.0)], Anim::None),
        posed_part(right_fin, vec![vbox(48.0, 20.0, -0.5, -4.0, 0.0, 1.0, 4.0, 7.0)], Anim::None),
        posed_part(tail, vec![vbox(0.0, 19.0, -2.0, -2.5, 0.0, 4.0, 5.0, 11.0)], Anim::None),
        posed_part(tail_fin, vec![vbox(19.0, 20.0, -5.0, -0.5, 0.0, 10.0, 1.0, 6.0)], Anim::None),
        posed_part(head, vec![vbox(0.0, 0.0, -4.0, -3.0, -3.0, 8.0, 7.0, 6.0)], Anim::None),
        posed_part(nose, vec![vbox(0.0, 13.0, -1.0, 2.0, -7.0, 2.0, 2.0, 4.0)], Anim::None),
    ]
}

fn hoglin_parts() -> Vec<Part> {
    let body = root_pose([0.0, 7.0, 0.0], [0.0, 0.0, 0.0]);
    let mane = child_pose(body, [0.0, -14.0, -7.0], [0.0, 0.0, 0.0]);
    let head = root_pose([0.0, 2.0, -12.0], [0.87266463, 0.0, 0.0]);
    let right_ear = child_pose(head, [-6.0, -2.0, -3.0], [0.0, 0.0, -0.6981317]);
    let left_ear = child_pose(head, [6.0, -2.0, -3.0], [0.0, 0.0, 0.6981317]);
    let right_horn = child_pose(head, [-7.0, 2.0, -12.0], [0.0, 0.0, 0.0]);
    let left_horn = child_pose(head, [7.0, 2.0, -12.0], [0.0, 0.0, 0.0]);
    let rfl = root_pose([-4.0, 10.0, -8.5], [0.0, 0.0, 0.0]);
    let lfl = root_pose([4.0, 10.0, -8.5], [0.0, 0.0, 0.0]);
    let rhl = root_pose([-5.0, 13.0, 10.0], [0.0, 0.0, 0.0]);
    let lhl = root_pose([5.0, 13.0, 10.0], [0.0, 0.0, 0.0]);
    vec![
        posed_part(body, vec![vbox(1.0, 1.0, -8.0, -7.0, -13.0, 16.0, 14.0, 26.0)], Anim::None),
        // mane: zero-width plane inflated by 0.001
        posed_part(mane, vec![vbox(90.0, 33.0, -0.001, -0.001, -9.001, 0.002, 10.002, 19.002)], Anim::None),
        posed_part(head, vec![vbox(61.0, 1.0, -7.0, -3.0, -19.0, 14.0, 6.0, 19.0)], Anim::Head),
        posed_part(right_ear, vec![vbox(1.0, 1.0, -6.0, -1.0, -2.0, 6.0, 1.0, 4.0)], Anim::None),
        posed_part(left_ear, vec![vbox(1.0, 6.0, 0.0, -1.0, -2.0, 6.0, 1.0, 4.0)], Anim::None),
        posed_part(right_horn, vec![vbox(10.0, 13.0, -1.0, -11.0, -1.0, 2.0, 11.0, 2.0)], Anim::None),
        posed_part(left_horn, vec![vbox(1.0, 13.0, -1.0, -11.0, -1.0, 2.0, 11.0, 2.0)], Anim::None),
        posed_part(rfl, vec![vbox(66.0, 42.0, -3.0, 0.0, -3.0, 6.0, 14.0, 6.0)], Anim::Limb { phase: 0.0 }),
        posed_part(lfl, vec![vbox(41.0, 42.0, -3.0, 0.0, -3.0, 6.0, 14.0, 6.0)], Anim::Limb { phase: PI }),
        posed_part(rhl, vec![vbox(21.0, 45.0, -2.5, 0.0, -2.5, 5.0, 11.0, 5.0)], Anim::Limb { phase: PI }),
        posed_part(lhl, vec![vbox(0.0, 45.0, -2.5, 0.0, -2.5, 5.0, 11.0, 5.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn phantom_parts() -> Vec<Part> {
    let body = root_pose([0.0, 0.0, 0.0], [-0.1, 0.0, 0.0]);
    let tail_base = child_pose(body, [0.0, -2.0, 1.0], [0.0, 0.0, 0.0]);
    let tail_tip = child_pose(tail_base, [0.0, 0.5, 6.0], [0.0, 0.0, 0.0]);
    let lwb = child_pose(body, [2.0, -2.0, -8.0], [0.0, 0.0, 0.1]);
    let lwt = child_pose(lwb, [6.0, 0.0, 0.0], [0.0, 0.0, 0.1]);
    let rwb = child_pose(body, [-3.0, -2.0, -8.0], [0.0, 0.0, -0.1]);
    let rwt = child_pose(rwb, [-6.0, 0.0, 0.0], [0.0, 0.0, -0.1]);
    let head = child_pose(body, [0.0, 1.0, -7.0], [0.2, 0.0, 0.0]);
    vec![
        posed_part(body, vec![vbox(0.0, 8.0, -3.0, -2.0, -8.0, 5.0, 3.0, 9.0)], Anim::None),
        posed_part(tail_base, vec![vbox(3.0, 20.0, -2.0, 0.0, 0.0, 3.0, 2.0, 6.0)], Anim::None),
        posed_part(tail_tip, vec![vbox(4.0, 29.0, -1.0, 0.0, 0.0, 1.0, 1.0, 6.0)], Anim::None),
        posed_part(lwb, vec![vbox(23.0, 12.0, 0.0, 0.0, 0.0, 6.0, 2.0, 9.0)], Anim::None),
        posed_part(lwt, vec![vbox(16.0, 24.0, 0.0, 0.0, 0.0, 13.0, 1.0, 9.0)], Anim::None),
        posed_part(rwb, vec![vboxm(23.0, 12.0, -6.0, 0.0, 0.0, 6.0, 2.0, 9.0)], Anim::None),
        posed_part(rwt, vec![vboxm(16.0, 24.0, -13.0, 0.0, 0.0, 13.0, 1.0, 9.0)], Anim::None),
        posed_part(head, vec![vbox(0.0, 0.0, -4.0, -2.0, -5.0, 7.0, 3.0, 5.0)], Anim::Head),
    ]
}

fn cod_parts() -> Vec<Part> {
    let b = |p: [f32; 3], r: [f32; 3], boxes: Vec<PartBox>| posed_part(root_pose(p, r), boxes, Anim::None);
    vec![
        b([0.0, 22.0, 0.0], [0.0; 3], vec![vbox(0.0, 0.0, -1.0, -2.0, 0.0, 2.0, 4.0, 7.0)]),
        b([0.0, 22.0, 0.0], [0.0; 3], vec![vbox(11.0, 0.0, -1.0, -2.0, -3.0, 2.0, 4.0, 3.0)]),
        b([0.0, 22.0, -3.0], [0.0; 3], vec![vbox(0.0, 0.0, -1.0, -2.0, -1.0, 2.0, 3.0, 1.0)]),
        b([-1.0, 23.0, 0.0], [0.0, 0.0, -0.7853982], vec![vbox(22.0, 1.0, -2.0, 0.0, -1.0, 2.0, 0.0, 2.0)]),
        b([1.0, 23.0, 0.0], [0.0, 0.0, 0.7853982], vec![vbox(22.0, 4.0, 0.0, 0.0, -1.0, 2.0, 0.0, 2.0)]),
        b([0.0, 22.0, 7.0], [0.0; 3], vec![vbox(22.0, 3.0, 0.0, -2.0, 0.0, 0.0, 4.0, 4.0)]),
        b([0.0, 20.0, 0.0], [0.0; 3], vec![vbox(20.0, -6.0, 0.0, -1.0, -1.0, 0.0, 1.0, 6.0)]),
    ]
}

fn salmon_parts() -> Vec<Part> {
    let front = root_pose([0.0, 20.0, -7.2], [0.0; 3]);
    let back = root_pose([0.0, 20.0, 0.8], [0.0; 3]);
    let back_fin = child_pose(back, [0.0, 0.0, 8.0], [0.0; 3]);
    let top_front = child_pose(front, [0.0, -4.5, 5.0], [0.0; 3]);
    let top_back = child_pose(back, [0.0, -4.5, -1.0], [0.0; 3]);
    vec![
        posed_part(front, vec![vbox(0.0, 0.0, -1.5, -2.5, 0.0, 3.0, 5.0, 8.0)], Anim::None),
        posed_part(back, vec![vbox(0.0, 13.0, -1.5, -2.5, 0.0, 3.0, 5.0, 8.0)], Anim::None),
        posed_part(root_pose([0.0, 20.0, -7.2], [0.0; 3]), vec![vbox(22.0, 0.0, -1.0, -2.0, -3.0, 2.0, 4.0, 3.0)], Anim::Head),
        posed_part(back_fin, vec![vbox(20.0, 10.0, 0.0, -2.5, 0.0, 0.0, 5.0, 6.0)], Anim::None),
        posed_part(top_front, vec![vbox(2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 3.0)], Anim::None),
        posed_part(top_back, vec![vbox(0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.0)], Anim::None),
        posed_part(root_pose([-1.5, 21.5, -7.2], [0.0, 0.0, -0.7853982]), vec![vbox(-4.0, 0.0, -2.0, 0.0, 0.0, 2.0, 0.0, 2.0)], Anim::None),
        posed_part(root_pose([1.5, 21.5, -7.2], [0.0, 0.0, 0.7853982]), vec![vbox(0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 2.0)], Anim::None),
    ]
}

fn turtle_parts() -> Vec<Part> {
    let body = root_pose([0.0, 11.0, -10.0], [1.5707964, 0.0, 0.0]);
    vec![
        posed_part(root_pose([0.0, 19.0, -10.0], [0.0; 3]), vec![vbox(3.0, 0.0, -3.0, -1.0, -3.0, 6.0, 5.0, 6.0)], Anim::Head),
        posed_part(body, vec![
            vbox(7.0, 37.0, -9.5, 3.0, -10.0, 19.0, 20.0, 6.0),
            vbox(31.0, 1.0, -5.5, 3.0, -13.0, 11.0, 18.0, 3.0),
        ], Anim::None),
        posed_part(body, vec![vbox(70.0, 33.0, -4.5, 3.0, -14.0, 9.0, 18.0, 1.0)], Anim::None),
        posed_part(root_pose([-3.5, 22.0, 11.0], [0.0; 3]), vec![vbox(1.0, 23.0, -2.0, 0.0, 0.0, 4.0, 1.0, 10.0)], Anim::None),
        posed_part(root_pose([3.5, 22.0, 11.0], [0.0; 3]), vec![vbox(1.0, 12.0, -2.0, 0.0, 0.0, 4.0, 1.0, 10.0)], Anim::None),
        posed_part(root_pose([-5.0, 21.0, -4.0], [0.0; 3]), vec![vbox(27.0, 30.0, -13.0, 0.0, -2.0, 13.0, 1.0, 5.0)], Anim::None),
        posed_part(root_pose([5.0, 21.0, -4.0], [0.0; 3]), vec![vbox(27.0, 24.0, 0.0, 0.0, -2.0, 13.0, 1.0, 5.0)], Anim::None),
    ]
}

fn frog_parts() -> Vec<Part> {
    let root = root_pose([0.0, 24.0, 0.0], [0.0; 3]);
    let body = child_pose(root, [0.0, -2.0, 4.0], [0.0; 3]);
    let head = child_pose(body, [0.0, -2.0, -1.0], [0.0; 3]);
    let eyes = child_pose(head, [-0.5, 0.0, 2.0], [0.0; 3]);
    let right_eye = child_pose(eyes, [-1.5, -3.0, -6.5], [0.0; 3]);
    let left_eye = child_pose(eyes, [2.5, -3.0, -6.5], [0.0; 3]);
    let left_arm = child_pose(body, [4.0, -1.0, -6.5], [0.0; 3]);
    let left_hand = child_pose(left_arm, [0.0, 3.0, -1.0], [0.0; 3]);
    let right_arm = child_pose(body, [-4.0, -1.0, -6.5], [0.0; 3]);
    let right_hand = child_pose(right_arm, [0.0, 3.0, 0.0], [0.0; 3]);
    let left_leg = child_pose(root, [3.5, -3.0, 4.0], [0.0; 3]);
    let left_foot = child_pose(left_leg, [2.0, 3.0, 0.0], [0.0; 3]);
    let right_leg = child_pose(root, [-3.5, -3.0, 4.0], [0.0; 3]);
    let right_foot = child_pose(right_leg, [-2.0, 3.0, 0.0], [0.0; 3]);
    vec![
        posed_part(body, vec![vbox(3.0, 1.0, -3.5, -2.0, -8.0, 7.0, 3.0, 9.0), vbox(23.0, 22.0, -3.5, -1.0, -8.0, 7.0, 0.0, 9.0)], Anim::None),
        posed_part(head, vec![vbox(23.0, 13.0, -3.5, -1.0, -7.0, 7.0, 0.0, 9.0), vbox(0.0, 13.0, -3.5, -2.0, -7.0, 7.0, 3.0, 9.0)], Anim::Head),
        posed_part(right_eye, vec![vbox(0.0, 0.0, -1.5, -1.0, -1.5, 3.0, 2.0, 3.0)], Anim::None),
        posed_part(left_eye, vec![vbox(0.0, 5.0, -1.5, -1.0, -1.5, 3.0, 2.0, 3.0)], Anim::None),
        posed_part(left_arm, vec![vbox(0.0, 32.0, -1.0, 0.0, -1.0, 2.0, 3.0, 3.0)], Anim::None),
        posed_part(left_hand, vec![vbox(18.0, 40.0, -4.0, 0.01, -4.0, 8.0, 0.0, 8.0)], Anim::None),
        posed_part(right_arm, vec![vbox(0.0, 38.0, -1.0, 0.0, -1.0, 2.0, 3.0, 3.0)], Anim::None),
        posed_part(right_hand, vec![vbox(2.0, 40.0, -4.0, 0.01, -5.0, 8.0, 0.0, 8.0)], Anim::None),
        posed_part(left_leg, vec![vbox(14.0, 25.0, -1.0, 0.0, -2.0, 3.0, 3.0, 4.0)], Anim::None),
        posed_part(left_foot, vec![vbox(2.0, 32.0, -4.0, 0.01, -4.0, 8.0, 0.0, 8.0)], Anim::None),
        posed_part(right_leg, vec![vbox(0.0, 25.0, -2.0, 0.0, -2.0, 3.0, 3.0, 4.0)], Anim::None),
        posed_part(right_foot, vec![vbox(18.0, 32.0, -4.0, 0.01, -4.0, 8.0, 0.0, 8.0)], Anim::None),
    ]
}

fn tadpole_parts() -> Vec<Part> {
    vec![
        posed_part(root_pose([0.0, 22.0, -3.0], [0.0; 3]), vec![vbox(0.0, 0.0, -1.5, -1.0, 0.0, 3.0, 2.0, 3.0)], Anim::None),
        posed_part(root_pose([0.0, 22.0, 0.0], [0.0; 3]), vec![vbox(0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 2.0, 7.0)], Anim::None),
    ]
}

fn pufferfish_small_parts() -> Vec<Part> {
    vec![
        posed_part(root_pose([0.0, 23.0, 0.0], [0.0; 3]), vec![vbox(0.0, 27.0, -1.5, -2.0, -1.5, 3.0, 2.0, 3.0)], Anim::None),
        posed_part(root_pose([0.0, 20.0, 0.0], [0.0; 3]), vec![vbox(24.0, 6.0, -1.5, 0.0, -1.5, 1.0, 1.0, 1.0)], Anim::None),
        posed_part(root_pose([0.0, 20.0, 0.0], [0.0; 3]), vec![vbox(28.0, 6.0, 0.5, 0.0, -1.5, 1.0, 1.0, 1.0)], Anim::None),
        posed_part(root_pose([0.0, 22.0, 1.5], [0.0; 3]), vec![vbox(-3.0, 0.0, -1.5, 0.0, 0.0, 3.0, 0.0, 3.0)], Anim::None),
        posed_part(root_pose([-1.5, 22.0, -1.5], [0.0; 3]), vec![vbox(25.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 2.0)], Anim::None),
        posed_part(root_pose([1.5, 22.0, -1.5], [0.0; 3]), vec![vbox(25.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 2.0)], Anim::None),
    ]
}

fn pufferfish_mid_parts() -> Vec<Part> {
    vec![
        posed_part(root_pose([0.0, 22.0, 0.0], [0.0; 3]), vec![vbox(12.0, 22.0, -2.5, -5.0, -2.5, 5.0, 5.0, 5.0)], Anim::None),
        posed_part(root_pose([-2.5, 18.0, -1.5], [0.0; 3]), vec![vbox(24.0, 0.0, -2.0, 0.0, 0.0, 2.0, 0.0, 2.0)], Anim::None),
        posed_part(root_pose([2.5, 18.0, -1.5], [0.0; 3]), vec![vbox(24.0, 3.0, 0.0, 0.0, 0.0, 2.0, 0.0, 2.0)], Anim::None),
        posed_part(root_pose([0.0, 17.0, -2.5], [0.7853982, 0.0, 0.0]), vec![vbox(19.0, 17.0, -2.5, -1.0, 0.0, 5.0, 1.0, 0.0)], Anim::None),
        posed_part(root_pose([0.0, 17.0, 2.5], [-0.7853982, 0.0, 0.0]), vec![vbox(11.0, 17.0, -2.5, -1.0, 0.0, 5.0, 1.0, 0.0)], Anim::None),
        posed_part(root_pose([-2.5, 22.0, -2.5], [0.0, -0.7853982, 0.0]), vec![vbox(5.0, 17.0, -1.0, -5.0, 0.0, 1.0, 5.0, 0.0)], Anim::None),
        posed_part(root_pose([-2.5, 22.0, 2.5], [0.0, 0.7853982, 0.0]), vec![vbox(9.0, 17.0, -1.0, -5.0, 0.0, 1.0, 5.0, 0.0)], Anim::None),
        posed_part(root_pose([2.5, 22.0, 2.5], [0.0, -0.7853982, 0.0]), vec![vbox(1.0, 17.0, 0.0, -5.0, 0.0, 1.0, 5.0, 0.0)], Anim::None),
        posed_part(root_pose([2.5, 22.0, -2.5], [0.0, 0.7853982, 0.0]), vec![vbox(1.0, 17.0, 0.0, -5.0, 0.0, 1.0, 5.0, 0.0)], Anim::None),
        posed_part(root_pose([-2.5, 22.0, 2.5], [0.7853982, 0.0, 0.0]), vec![vbox(18.0, 20.0, 0.0, 0.0, 0.0, 5.0, 1.0, 0.0)], Anim::None),
        posed_part(root_pose([0.0, 22.0, -2.5], [-0.7853982, 0.0, 0.0]), vec![vbox(17.0, 19.0, -2.5, 0.0, 0.0, 5.0, 1.0, 1.0)], Anim::None),
    ]
}

fn pufferfish_big_parts() -> Vec<Part> {
    let b = |p: [f32; 3], r: [f32; 3], vb: [f32; 8]| posed_part(root_pose(p, r), vec![vbox(vb[0], vb[1], vb[2], vb[3], vb[4], vb[5], vb[6], vb[7])], Anim::None);
    vec![
        b([0.0, 22.0, 0.0], [0.0; 3], [0.0, 0.0, -4.0, -8.0, -4.0, 8.0, 8.0, 8.0]),
        b([-4.0, 15.0, -2.0], [0.0; 3], [24.0, 0.0, -2.0, 0.0, -1.0, 2.0, 1.0, 2.0]),
        b([4.0, 15.0, -2.0], [0.0; 3], [24.0, 3.0, 0.0, 0.0, -1.0, 2.0, 1.0, 2.0]),
        b([0.0, 14.0, -4.0], [0.7853982, 0.0, 0.0], [15.0, 17.0, -4.0, -1.0, 0.0, 8.0, 1.0, 0.0]),
        b([0.0, 14.0, 0.0], [0.0; 3], [14.0, 16.0, -4.0, -1.0, 0.0, 8.0, 1.0, 1.0]),
        b([0.0, 14.0, 4.0], [-0.7853982, 0.0, 0.0], [23.0, 18.0, -4.0, -1.0, 0.0, 8.0, 1.0, 0.0]),
        b([-4.0, 22.0, -4.0], [0.0, -0.7853982, 0.0], [5.0, 17.0, -1.0, -8.0, 0.0, 1.0, 8.0, 0.0]),
        b([4.0, 22.0, -4.0], [0.0, 0.7853982, 0.0], [1.0, 17.0, 0.0, -8.0, 0.0, 1.0, 8.0, 0.0]),
        b([0.0, 22.0, -4.0], [-0.7853982, 0.0, 0.0], [15.0, 20.0, -4.0, 0.0, 0.0, 8.0, 1.0, 0.0]),
        b([0.0, 22.0, 0.0], [0.0; 3], [15.0, 20.0, -4.0, 0.0, 0.0, 8.0, 1.0, 0.0]),
        b([0.0, 22.0, 4.0], [0.7853982, 0.0, 0.0], [15.0, 20.0, -4.0, 0.0, 0.0, 8.0, 1.0, 0.0]),
        b([-4.0, 22.0, 4.0], [0.0, 0.7853982, 0.0], [9.0, 17.0, -1.0, -8.0, 0.0, 1.0, 8.0, 0.0]),
        b([4.0, 22.0, 4.0], [0.0, -0.7853982, 0.0], [9.0, 17.0, 0.0, -8.0, 0.0, 1.0, 8.0, 0.0]),
    ]
}

fn tropical_fish_parts() -> Vec<Part> {
    let b = |p: [f32; 3], r: [f32; 3], vb: [f32; 8]| posed_part(root_pose(p, r), vec![vbox(vb[0], vb[1], vb[2], vb[3], vb[4], vb[5], vb[6], vb[7])], Anim::None);
    vec![
        b([0.0, 19.0, 0.0], [0.0; 3], [0.0, 20.0, -1.0, -3.0, -3.0, 2.0, 6.0, 6.0]),
        b([0.0, 19.0, 3.0], [0.0; 3], [21.0, 16.0, 0.0, -3.0, 0.0, 0.0, 6.0, 5.0]),
        b([-1.0, 20.0, 0.0], [0.0, 0.7853982, 0.0], [2.0, 16.0, -2.0, 0.0, 0.0, 2.0, 2.0, 0.0]),
        b([1.0, 20.0, 0.0], [0.0, -0.7853982, 0.0], [2.0, 12.0, 0.0, 0.0, 0.0, 2.0, 2.0, 0.0]),
        b([0.0, 16.0, -3.0], [0.0; 3], [20.0, 11.0, 0.0, -4.0, 0.0, 0.0, 4.0, 6.0]),
        b([0.0, 22.0, -3.0], [0.0; 3], [20.0, 21.0, 0.0, 0.0, 0.0, 0.0, 4.0, 6.0]),
    ]
}

fn llama_parts() -> Vec<Part> {
    let head = root_pose([0.0, 7.0, -6.0], [0.0; 3]);
    let body = root_pose([0.0, 5.0, 2.0], [PI / 2.0, 0.0, 0.0]);
    let right_hind = root_pose([-3.5, 10.0, 6.0], [0.0; 3]);
    let left_hind = root_pose([3.5, 10.0, 6.0], [0.0; 3]);
    let right_front = root_pose([-3.5, 10.0, -5.0], [0.0; 3]);
    let left_front = root_pose([3.5, 10.0, -5.0], [0.0; 3]);
    vec![
        posed_part(head, vec![
            vbox(0.0, 0.0, -2.0, -14.0, -10.0, 4.0, 4.0, 9.0),
            vbox(0.0, 14.0, -4.0, -16.0, -6.0, 8.0, 18.0, 6.0),
            vbox(17.0, 0.0, -4.0, -19.0, -4.0, 3.0, 3.0, 2.0),
            vbox(17.0, 0.0, 1.0, -19.0, -4.0, 3.0, 3.0, 2.0),
        ], Anim::Head),
        posed_part(body, vec![vbox(29.0, 0.0, -6.0, -10.0, -7.0, 12.0, 18.0, 10.0)], Anim::None),
        posed_part(right_hind, vec![vbox(29.0, 29.0, -2.0, 0.0, -2.0, 4.0, 14.0, 4.0)], Anim::Limb { phase: 0.0 }),
        posed_part(left_hind, vec![vbox(29.0, 29.0, -2.0, 0.0, -2.0, 4.0, 14.0, 4.0)], Anim::Limb { phase: PI }),
        posed_part(right_front, vec![vbox(29.0, 29.0, -2.0, 0.0, -2.0, 4.0, 14.0, 4.0)], Anim::Limb { phase: PI }),
        posed_part(left_front, vec![vbox(29.0, 29.0, -2.0, 0.0, -2.0, 4.0, 14.0, 4.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn sniffer_parts() -> Vec<Part> {
    let bone = root_pose([0.0, 5.0, 0.0], [0.0; 3]);
    let body = child_pose(bone, [0.0, 0.0, 0.0], [0.0; 3]);
    let head = child_pose(body, [0.0, 6.5, -19.48], [0.0; 3]);
    let left_ear = child_pose(head, [6.51, -7.5, -4.51], [0.0; 3]);
    let right_ear = child_pose(head, [-6.51, -7.5, -4.51], [0.0; 3]);
    let nose = child_pose(head, [0.0, -4.5, -11.5], [0.0; 3]);
    let lower_beak = child_pose(head, [0.0, 2.5, -12.5], [0.0; 3]);
    let mut parts = vec![
        posed_part(body, vec![
            vbox(62.0, 68.0, -12.5, -14.0, -20.0, 25.0, 29.0, 40.0),
            vbox(62.0, 0.0, -13.0, -14.5, -20.5, 26.0, 25.0, 41.0),
        ], Anim::None),
        posed_part(left_ear, vec![vbox(2.0, 0.0, 0.0, 0.0, -3.0, 1.0, 19.0, 7.0)], Anim::None),
        posed_part(right_ear, vec![vbox(48.0, 0.0, -1.0, 0.0, -3.0, 1.0, 19.0, 7.0)], Anim::None),
        posed_part(nose, vec![vbox(10.0, 45.0, -6.5, -2.0, -9.0, 13.0, 2.0, 9.0)], Anim::None),
        posed_part(lower_beak, vec![vbox(10.0, 57.0, -6.5, -7.0, -8.0, 13.0, 12.0, 9.0)], Anim::None),
    ];
    let leg_defs: [(f32, f32, f32, f32, f32, f32); 6] = [
        (-7.5, 10.0, -15.0, 32.0, 87.0, 0.0),
        (-7.5, 10.0, 0.0, 32.0, 105.0, PI),
        (-7.5, 10.0, 15.0, 32.0, 123.0, 0.0),
        (7.5, 10.0, -15.0, 0.0, 87.0, PI),
        (7.5, 10.0, 0.0, 0.0, 105.0, 0.0),
        (7.5, 10.0, 15.0, 0.0, 123.0, PI),
    ];
    for (x, y, z, u, v, phase) in leg_defs {
        let leg = child_pose(bone, [x, y, z], [0.0; 3]);
        parts.push(posed_part(leg, vec![vbox(u, v, -3.5, -1.0, -4.0, 7.0, 10.0, 8.0)], Anim::Limb { phase }));
    }
    let _ = head;
    parts
}

fn parrot_parts() -> Vec<Part> {
    let body = root_pose([0.0, 16.5, -3.0], [0.4937, 0.0, 0.0]);
    let tail = root_pose([0.0, 21.07, 1.16], [1.015, 0.0, 0.0]);
    let left_wing = root_pose([1.5, 16.94, -2.76], [-0.6981, -PI, 0.0]);
    let right_wing = root_pose([-1.5, 16.94, -2.76], [-0.6981, -PI, 0.0]);
    let head = root_pose([0.0, 15.69, -2.76], [0.0; 3]);
    let head2 = child_pose(head, [0.0, -2.0, -1.0], [0.0; 3]);
    let beak1 = child_pose(head, [0.0, -0.5, -1.5], [0.0; 3]);
    let beak2 = child_pose(head, [0.0, -1.75, -2.45], [0.0; 3]);
    let feather = child_pose(head, [0.0, -2.15, 0.15], [-0.2214, 0.0, 0.0]);
    let left_leg = root_pose([1.0, 22.0, -1.05], [-0.0299, 0.0, 0.0]);
    let right_leg = root_pose([-1.0, 22.0, -1.05], [-0.0299, 0.0, 0.0]);
    vec![
        posed_part(body, vec![vbox(2.0, 8.0, -1.5, 0.0, -1.5, 3.0, 6.0, 3.0)], Anim::None),
        posed_part(tail, vec![vbox(22.0, 1.0, -1.5, -1.0, -1.0, 3.0, 4.0, 1.0)], Anim::None),
        posed_part(left_wing, vec![vbox(19.0, 8.0, -0.5, 0.0, -1.5, 1.0, 5.0, 3.0)], Anim::None),
        posed_part(right_wing, vec![vbox(19.0, 8.0, -0.5, 0.0, -1.5, 1.0, 5.0, 3.0)], Anim::None),
        posed_part(head, vec![vbox(2.0, 2.0, -1.0, -1.5, -1.0, 2.0, 3.0, 2.0)], Anim::Head),
        posed_part(head2, vec![vbox(10.0, 0.0, -1.0, -0.5, -2.0, 2.0, 1.0, 4.0)], Anim::None),
        posed_part(beak1, vec![vbox(11.0, 7.0, -0.5, -1.0, -0.5, 1.0, 2.0, 1.0)], Anim::None),
        posed_part(beak2, vec![vbox(16.0, 7.0, -0.5, 0.0, -0.5, 1.0, 2.0, 1.0)], Anim::None),
        posed_part(feather, vec![vbox(2.0, 18.0, 0.0, -4.0, -2.0, 0.0, 5.0, 4.0)], Anim::None),
        posed_part(left_leg, vec![vbox(14.0, 18.0, -0.5, 0.0, -0.5, 1.0, 2.0, 1.0)], Anim::None),
        posed_part(right_leg, vec![vbox(14.0, 18.0, -0.5, 0.0, -0.5, 1.0, 2.0, 1.0)], Anim::None),
    ]
}

fn armadillo_parts() -> Vec<Part> {
    let body = root_pose([0.0, 21.0, 4.0], [0.0; 3]);
    let tail = child_pose(body, [0.0, -3.0, 1.0], [0.5061, 0.0, 0.0]);
    let head = child_pose(body, [0.0, -2.0, -11.0], [0.0; 3]);
    let head_cube = child_pose(head, [0.0, 0.0, 0.0], [-0.3927, 0.0, 0.0]);
    let right_ear = child_pose(head, [-1.0, -1.0, 0.0], [0.0; 3]);
    let right_ear_cube = child_pose(right_ear, [-0.5, 0.0, -0.6], [0.1886, -0.3864, -0.0718]);
    let left_ear = child_pose(head, [1.0, -2.0, 0.0], [0.0; 3]);
    let left_ear_cube = child_pose(left_ear, [0.5, 1.0, -0.6], [0.1886, 0.3864, 0.0718]);
    let mut parts = vec![
        posed_part(body, vec![
            vbox(0.0, 20.0, -4.3, -7.3, -10.3, 8.6, 8.6, 12.6),
            vbox(0.0, 40.0, -4.0, -7.0, -10.0, 8.0, 8.0, 12.0),
        ], Anim::None),
        posed_part(tail, vec![vbox(44.0, 53.0, -0.5, -0.0865, 0.0933, 1.0, 6.0, 1.0)], Anim::None),
        posed_part(head_cube, vec![vbox(43.0, 15.0, -1.5, -1.0, -1.0, 3.0, 5.0, 2.0)], Anim::None),
        posed_part(right_ear_cube, vec![vbox(43.0, 10.0, -2.0, -3.0, 0.0, 2.0, 5.0, 0.0)], Anim::None),
        posed_part(left_ear_cube, vec![vbox(47.0, 10.0, 0.0, -3.0, 0.0, 2.0, 5.0, 0.0)], Anim::None),
        posed_part(root_pose([2.0, 21.0, -4.0], [0.0; 3]), vec![vbox(42.0, 43.0, -1.0, 0.0, -1.0, 2.0, 3.0, 2.0)], Anim::Limb { phase: 0.0 }),
        posed_part(root_pose([-2.0, 21.0, -4.0], [0.0; 3]), vec![vbox(51.0, 43.0, -1.0, 0.0, -1.0, 2.0, 3.0, 2.0)], Anim::Limb { phase: PI }),
        posed_part(root_pose([2.0, 21.0, 4.0], [0.0; 3]), vec![vbox(42.0, 31.0, -1.0, 0.0, -1.0, 2.0, 3.0, 2.0)], Anim::Limb { phase: PI }),
        posed_part(root_pose([-2.0, 21.0, 4.0], [0.0; 3]), vec![vbox(51.0, 31.0, -1.0, 0.0, -1.0, 2.0, 3.0, 2.0)], Anim::Limb { phase: 0.0 }),
    ];
    let _ = (head, right_ear, left_ear, left_ear_cube);
    parts.push(posed_part(head_cube, vec![], Anim::None));
    parts.pop();
    parts
}

fn equine_parts(donkey: bool, scale: f32) -> Vec<Part> {
    let k = scale;
    let sc_pose = |p: ([f32; 3], Mat3)| -> ([f32; 3], Mat3) { ([p.0[0] * k, p.0[1] * k, p.0[2] * k], p.1) };
    let v = |u: f32, v: f32, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32| vbox(u, v, x * k, y * k, z * k, w * k, h * k, d * k);
    let body = sc_pose(root_pose([0.0, 11.0, 5.0], [0.0; 3]));
    let head_parts = sc_pose(root_pose([0.0, 4.0, -12.0], [0.5235988, 0.0, 0.0]));
    let head = child_pose(head_parts, [0.0, 0.0, 0.0], [0.0; 3]);
    let mane = child_pose(head_parts, [0.0, 0.0, 0.0], [0.0; 3]);
    let upper_mouth = child_pose(head_parts, [0.0, 0.0, 0.0], [0.0; 3]);
    let (left_ear, right_ear) = if donkey {
        (child_pose(head, [1.25, -10.0, 4.0], [0.2617994, 0.0, 0.2617994]), child_pose(head, [-1.25, -10.0, 4.0], [0.2617994, 0.0, -0.2617994]))
    } else {
        (child_pose(head, [0.0, 0.0, 0.0], [0.0; 3]), child_pose(head, [0.0, 0.0, 0.0], [0.0; 3]))
    };
    let left_hind = sc_pose(root_pose([4.0, 14.0, 7.0], [0.0; 3]));
    let right_hind = sc_pose(root_pose([-4.0, 14.0, 7.0], [0.0; 3]));
    let left_front = sc_pose(root_pose([4.0, 14.0, -10.0], [0.0; 3]));
    let right_front = sc_pose(root_pose([-4.0, 14.0, -10.0], [0.0; 3]));
    let tail = child_pose(body, [0.0, -5.0, 2.0], [0.5235988, 0.0, 0.0]);
    let ear_boxes = |p: &([f32; 3], Mat3)| if donkey {
        posed_part(*p, vec![v(0.0, 12.0, -1.0, -7.0, 0.0, 2.0, 7.0, 1.0)], Anim::None)
    } else { panic!("unused") };
    let _ = ear_boxes;
    let mut parts = vec![
        posed_part(body, vec![v(0.0, 32.0, -5.05, -8.05, -17.05, 10.1, 10.1, 22.1)], Anim::None),
        posed_part(tail, vec![v(42.0, 36.0, -1.5, 0.0, 0.0, 3.0, 14.0, 4.0)], Anim::None),
        posed_part(head_parts, vec![v(0.0, 35.0, -2.05, -6.0, -2.0, 4.0, 12.0, 7.0)], Anim::Head),
        posed_part(head, vec![v(0.0, 13.0, -3.0, -11.0, -2.0, 6.0, 5.0, 7.0)], Anim::None),
        posed_part(mane, vec![v(56.0, 36.0, -1.0, -11.0, 5.01, 2.0, 16.0, 2.0)], Anim::None),
        posed_part(upper_mouth, vec![v(0.0, 25.0, -2.0, -11.0, -7.0, 4.0, 5.0, 5.0)], Anim::None),
        posed_part(left_hind, vec![v(48.0, 21.0, -3.0, -1.01, -1.0, 4.0, 11.0, 4.0)], Anim::Limb { phase: 0.0 }),
        posed_part(right_hind, vec![v(48.0, 21.0, -1.0, -1.01, -1.0, 4.0, 11.0, 4.0)], Anim::Limb { phase: PI }),
        posed_part(left_front, vec![v(48.0, 21.0, -3.0, -1.01, -1.9, 4.0, 11.0, 4.0)], Anim::Limb { phase: PI }),
        posed_part(right_front, vec![v(48.0, 21.0, -1.0, -1.01, -1.9, 4.0, 11.0, 4.0)], Anim::Limb { phase: 0.0 }),
    ];
    if donkey {
        parts.push(posed_part(left_ear, vec![v(0.0, 12.0, -1.0, -7.0, 0.0, 2.0, 7.0, 1.0)], Anim::None));
        parts.push(posed_part(right_ear, vec![v(0.0, 12.0, -1.0, -7.0, 0.0, 2.0, 7.0, 1.0)], Anim::None));
    } else {
        parts.push(posed_part(left_ear, vec![v(19.0, 16.0, 0.55, -13.0, 4.0, 2.0, 3.0, 1.0)], Anim::None));
        parts.push(posed_part(right_ear, vec![v(19.0, 16.0, -2.55, -13.0, 4.0, 2.0, 3.0, 1.0)], Anim::None));
    }
    parts
}

fn cat_parts() -> Vec<Part> {
    let k = 0.8f32;
    let pose = |p: [f32; 3], r: [f32; 3]| -> ([f32; 3], Mat3) {
        let (pp, m) = root_pose(p, r);
        ([pp[0] * k, pp[1] * k, pp[2] * k], m)
    };
    let v = |u: f32, v: f32, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32| vbox(u, v, x * k, y * k, z * k, w * k, h * k, d * k);
    let head = pose([0.0, 15.0, -9.0], [0.0; 3]);
    let body = pose([0.0, 12.0, -10.0], [PI / 2.0, 0.0, 0.0]);
    let tail1 = pose([0.0, 15.0, 8.0], [0.9, 0.0, 0.0]);
    let tail2 = pose([0.0, 20.0, 14.0], [1.7278761, 0.0, 0.0]);
    let left_hind = pose([1.1, 18.0, 5.0], [0.0; 3]);
    let right_hind = pose([-1.1, 18.0, 5.0], [0.0; 3]);
    let left_front = pose([1.2, 14.1, -5.0], [0.0; 3]);
    let right_front = pose([-1.2, 14.1, -5.0], [0.0; 3]);
    vec![
        posed_part(head, vec![
            v(0.0, 0.0, -2.5, -2.0, -3.0, 5.0, 4.0, 5.0),
            v(0.0, 24.0, -1.5, -0.001, -4.0, 3.0, 2.0, 2.0),
            v(0.0, 10.0, -2.0, -3.0, 0.0, 1.0, 1.0, 2.0),
            v(6.0, 10.0, 1.0, -3.0, 0.0, 1.0, 1.0, 2.0),
        ], Anim::Head),
        posed_part(body, vec![v(20.0, 0.0, -2.0, 3.0, -8.0, 4.0, 16.0, 6.0)], Anim::None),
        posed_part(tail1, vec![v(0.0, 15.0, -0.5, 0.0, 0.0, 1.0, 8.0, 1.0)], Anim::None),
        posed_part(tail2, vec![v(4.0, 15.0, -0.5, 0.0, 0.0, 1.0, 8.0, 1.0)], Anim::None),
        posed_part(left_hind, vec![v(8.0, 13.0, -1.0, 0.0, 1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: 0.0 }),
        posed_part(right_hind, vec![v(8.0, 13.0, -1.0, 0.0, 1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: PI }),
        posed_part(left_front, vec![v(40.0, 0.0, -1.0, 0.0, 0.0, 2.0, 10.0, 2.0)], Anim::Limb { phase: PI }),
        posed_part(right_front, vec![v(40.0, 0.0, -1.0, 0.0, 0.0, 2.0, 10.0, 2.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn camel_parts() -> Vec<Part> {
    vec![
        part([0.0, 20.0, -9.5], vec![bx(0.0, 25.0, -7.5, 0.0, -3.5, 15.0, 12.0, 27.0)], Anim::None),
        part([0.0, 32.0, 0.5], vec![bx(74.0, 0.0, -4.5, 0.0, -5.5, 9.0, 5.0, 11.0)], Anim::None),
        part([0.0, 29.0, -13.0], vec![bx(122.0, 0.0, -1.5, -14.0, 0.0, 3.0, 14.0, 0.0)], Anim::None),
        part([0.0, 23.0, 10.0], vec![
            bx(60.0, 24.0, -3.5, -1.0, -4.0, 7.0, 8.0, 19.0),
            bx(21.0, 0.0, -3.5, 7.0, 8.0, 7.0, 14.0, 7.0),
            bx(50.0, 0.0, -2.5, 16.0, 15.0, 5.0, 5.0, 6.0),
        ], Anim::Head),
        part([2.5, 44.0, 19.5], vec![bx(45.0, 0.0, -0.5, -1.5, -1.0, 3.0, 1.0, 2.0)], Anim::Head),
        part([-2.5, 44.0, 19.5], vec![bx(67.0, 0.0, -2.5, -1.5, -1.0, 3.0, 1.0, 2.0)], Anim::Head),
        part([4.9, 23.0, -9.5], vec![bx(58.0, 16.0, -2.5, -23.0, -2.5, 5.0, 21.0, 5.0)], Anim::Limb { phase: 0.0 }),
        part([-4.9, 23.0, -9.5], vec![bx(94.0, 16.0, -2.5, -23.0, -2.5, 5.0, 21.0, 5.0)], Anim::Limb { phase: PI }),
        part([4.9, 23.0, 10.5], vec![bx(0.0, 0.0, -2.5, -23.0, -2.5, 5.0, 21.0, 5.0)], Anim::Limb { phase: PI }),
        part([-4.9, 23.0, 10.5], vec![bx(0.0, 26.0, -2.5, -23.0, -2.5, 5.0, 21.0, 5.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn armor_stand_parts() -> Vec<Part> {
    vec![
        part([0.0, 23.0, 0.0], vec![bx(0.0, 0.0, -1.0, 0.0, -1.0, 2.0, 7.0, 2.0)], Anim::Head),
        part([0.0, 24.0, 0.0], vec![bx(0.0, 26.0, -6.0, -3.0, -1.5, 12.0, 3.0, 3.0)], Anim::None),
        part([-5.0, 22.0, 0.0], vec![bx(24.0, 0.0, -2.0, -10.0, -1.0, 2.0, 12.0, 2.0)], Anim::None),
        part([5.0, 22.0, 0.0], vec![bxm(32.0, 16.0, 0.0, -10.0, -1.0, 2.0, 12.0, 2.0)], Anim::None),
        part([-1.9, 12.0, 0.0], vec![bx(8.0, 0.0, -1.0, -11.0, -1.0, 2.0, 11.0, 2.0)], Anim::None),
        part([1.9, 12.0, 0.0], vec![bxm(40.0, 16.0, -1.0, -11.0, -1.0, 2.0, 11.0, 2.0)], Anim::None),
        part([0.0, 24.0, 0.0], vec![bx(16.0, 0.0, -3.0, -10.0, -1.0, 2.0, 7.0, 2.0)], Anim::None),
        part([0.0, 24.0, 0.0], vec![bx(48.0, 16.0, 1.0, -10.0, -1.0, 2.0, 7.0, 2.0)], Anim::None),
        part([0.0, 24.0, 0.0], vec![bx(0.0, 48.0, -4.0, -12.0, -1.0, 8.0, 2.0, 2.0)], Anim::None),
        part([0.0, 12.0, 0.0], vec![bx(0.0, 32.0, -6.0, -12.0, -6.0, 12.0, 1.0, 12.0)], Anim::None),
    ]
}

fn strider_parts() -> Vec<Part> {
    vec![
        part([-4.0, 16.0, 0.0], vec![bx(0.0, 32.0, -2.0, -16.0, -2.0, 4.0, 16.0, 4.0)], Anim::Limb { phase: PI }),
        part([4.0, 16.0, 0.0], vec![bx(0.0, 55.0, -2.0, -16.0, -2.0, 4.0, 16.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([0.0, 23.0, 0.0], vec![bx(0.0, 0.0, -8.0, -8.0, -8.0, 16.0, 14.0, 16.0)], Anim::None),
        part_rot([-8.0, 19.0, 8.0], [0.0, 0.0, 1.2217305], vec![bxm(16.0, 65.0, -12.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
        part_rot([-8.0, 24.0, 8.0], [0.0, 0.0, 1.134464], vec![bxm(16.0, 49.0, -12.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
        part_rot([-8.0, 28.0, 8.0], [0.0, 0.0, 0.87266463], vec![bxm(16.0, 33.0, -12.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
        part_rot([8.0, 29.0, 8.0], [0.0, 0.0, -0.87266463], vec![bx(16.0, 33.0, 0.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
        part_rot([8.0, 25.0, 8.0], [0.0, 0.0, -1.134464], vec![bx(16.0, 49.0, 0.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
        part_rot([8.0, 20.0, 8.0], [0.0, 0.0, -1.2217305], vec![bx(16.0, 65.0, 0.0, 0.0, -16.0, 12.0, 0.0, 16.0)], Anim::None),
    ]
}

fn warden_parts() -> Vec<Part> {
    vec![
        part([0.0, 21.0, 0.0], vec![bx(0.0, 0.0, -9.0, -8.0, -7.0, 18.0, 21.0, 11.0)], Anim::None),
        part([-7.0, 23.0, 4.0], vec![bx(90.0, 11.0, -2.0, -10.0, 0.1, 9.0, 21.0, 0.0)], Anim::None),
        part([7.0, 23.0, 4.0], vec![bx(90.0, 11.0, -7.0, -10.0, 0.1, 9.0, 21.0, 0.0)], Anim::None),
        part([0.0, 34.0, 0.0], vec![bx(0.0, 32.0, -8.0, 0.0, -5.0, 16.0, 16.0, 10.0)], Anim::Head),
        part([-8.0, 46.0, 0.0], vec![bx(52.0, 32.0, -16.0, -3.0, 0.0, 16.0, 16.0, 0.0)], Anim::Head),
        part([8.0, 46.0, 0.0], vec![bx(58.0, 0.0, 0.0, -3.0, 0.0, 16.0, 16.0, 0.0)], Anim::Head),
        part([-13.0, 34.0, -1.0], vec![bx(44.0, 50.0, -4.0, -28.0, -4.0, 8.0, 28.0, 8.0)], Anim::None),
        part([13.0, 34.0, -1.0], vec![bx(0.0, 58.0, -4.0, -28.0, -4.0, 8.0, 28.0, 8.0)], Anim::None),
        part([-5.9, 13.0, 0.0], vec![bx(76.0, 48.0, -3.1, -13.0, -3.0, 6.0, 13.0, 6.0)], Anim::Limb { phase: PI }),
        part([5.9, 13.0, 0.0], vec![bx(76.0, 76.0, -2.9, -13.0, -3.0, 6.0, 13.0, 6.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn breeze_parts() -> Vec<Part> {
    vec![
        part_rot([2.5981, 19.0, -1.5], [-2.7489, -1.0472, -3.1416], vec![bx(0.0, 17.0, -1.0, -8.0, 1.0, 2.0, 8.0, 2.0)], Anim::None),
        part_rot([-2.5981, 19.0, -1.5], [-2.7489, 1.0472, -3.1416], vec![bx(0.0, 17.0, -1.0, -8.0, 1.0, 2.0, 8.0, 2.0)], Anim::None),
        part_rot([0.0, 19.0, 3.0], [0.3927, 0.0, 0.0], vec![bx(0.0, 17.0, -1.0, -8.0, 1.0, 2.0, 8.0, 2.0)], Anim::None),
        part([0.0, 20.0, 0.0], vec![
            bx(4.0, 24.0, -5.0, 2.0, -0.2, 10.0, 3.0, 4.0),
            bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0),
        ], Anim::Head),
    ]
}

fn ravager_parts() -> Vec<Part> {
    vec![
        part([0.0, 31.0, -5.5], vec![bx(68.0, 73.0, -5.0, -9.0, 0.0, 10.0, 10.0, 18.0)], Anim::Head),
        part([0.0, 15.0, 11.5], vec![
            bx(0.0, 0.0, -8.0, 0.0, -2.0, 16.0, 20.0, 16.0),
            bx(0.0, 0.0, -2.0, -2.0, 14.0, 4.0, 8.0, 4.0),
        ], Anim::Head),
        part_rot([-10.0, 29.0, 19.5], [1.0995574, 0.0, 0.0], vec![bx(74.0, 55.0, 0.0, 0.0, -2.0, 2.0, 14.0, 4.0)], Anim::Head),
        part_rot([8.0, 29.0, 19.5], [1.0995574, 0.0, 0.0], vec![bxm(74.0, 55.0, 0.0, 0.0, -2.0, 2.0, 14.0, 4.0)], Anim::Head),
        part([0.0, 17.0, 9.5], vec![bx(0.0, 36.0, -8.0, -3.0, 0.0, 16.0, 3.0, 16.0)], Anim::Head),
        part_rot([0.0, 23.0, -2.0], [1.5707964, 0.0, 0.0], vec![
            bx(0.0, 55.0, -7.0, -6.0, -13.0, 14.0, 16.0, 20.0),
            bx(0.0, 91.0, -6.0, -19.0, -11.0, 12.0, 13.0, 18.0),
        ], Anim::None),
        part([-8.0, 37.0, -18.0], vec![bx(96.0, 0.0, -4.0, -37.0, -4.0, 8.0, 37.0, 8.0)], Anim::Limb { phase: PI }),
        part([8.0, 37.0, -18.0], vec![bxm(96.0, 0.0, -4.0, -37.0, -4.0, 8.0, 37.0, 8.0)], Anim::Limb { phase: 0.0 }),
        part([-8.0, 37.0, 5.0], vec![bx(64.0, 0.0, -4.0, -37.0, -4.0, 8.0, 37.0, 8.0)], Anim::Limb { phase: 0.0 }),
        part([8.0, 37.0, 5.0], vec![bxm(64.0, 0.0, -4.0, -37.0, -4.0, 8.0, 37.0, 8.0)], Anim::Limb { phase: PI }),
    ]
}

fn shulker_entity_parts() -> Vec<Part> {
    vec![
        part([0.0, 0.0, 0.0], vec![bx(0.0, 0.0, -8.0, 4.0, -8.0, 16.0, 12.0, 16.0)], Anim::None),
        part([0.0, 0.0, 0.0], vec![bx(0.0, 28.0, -8.0, 0.0, -8.0, 16.0, 8.0, 16.0)], Anim::None),
        part([0.0, 12.0, 0.0], vec![bx(0.0, 52.0, -3.0, -6.0, -3.0, 6.0, 6.0, 6.0)], Anim::Head),
    ]
}

fn allay_parts() -> Vec<Part> {
    vec![
        part([0.0, 4.49, 0.0], vec![bx(0.0, 0.0, -2.5, 0.0, -2.5, 5.0, 5.0, 5.0)], Anim::Head),
        part([0.0, 4.5, 0.0], vec![
            bx(0.0, 10.0, -1.5, -4.0, -1.0, 3.0, 4.0, 2.0),
            bx(0.0, 16.0, -1.3, -4.8, -0.8, 2.6, 4.6, 1.6),
        ], Anim::None),
        part([-1.75, 4.0, 0.0], vec![bx(23.0, 0.0, -0.74, -3.49, -0.99, 0.98, 3.98, 1.98)], Anim::None),
        part([1.75, 4.0, 0.0], vec![bx(23.0, 6.0, -0.24, -3.49, -0.99, 0.98, 3.98, 1.98)], Anim::None),
        part([-0.5, 4.5, -0.6], vec![bx(16.0, 14.0, 0.0, -6.0, -8.0, 0.0, 5.0, 8.0)], Anim::None),
        part([0.5, 4.5, -0.6], vec![bx(16.0, 14.0, 0.0, -6.0, -8.0, 0.0, 5.0, 8.0)], Anim::None),
    ]
}

fn axolotl_parts() -> Vec<Part> {
    vec![
        part([0.0, 4.5, -5.0], vec![
            bx(0.0, 11.0, -4.001, -2.001, -1.001, 8.002, 4.002, 10.002),
            bx(2.0, 17.0, -0.001, -2.001, -1.001, 0.002, 5.002, 9.002),
        ], Anim::None),
        part([0.0, 4.5, 4.0], vec![bx(0.0, 1.0, -4.001, -2.001, -0.001, 8.002, 5.002, 5.002)], Anim::Head),
        part([0.0, 7.5, 5.0], vec![bx(3.0, 37.0, -4.001, -0.001, -0.001, 8.002, 3.002, 0.002)], Anim::Head),
        part([-4.0, 4.5, 5.0], vec![bx(0.0, 40.0, -3.001, -2.001, -0.001, 3.002, 7.002, 0.002)], Anim::Head),
        part([4.0, 4.5, 5.0], vec![bx(11.0, 40.0, -0.001, -2.001, -0.001, 3.002, 7.002, 0.002)], Anim::Head),
        part([-3.5, 3.5, -4.0], vec![bx(2.0, 13.0, -2.001, -5.001, -0.001, 3.002, 5.002, 0.002)], Anim::None),
        part([3.5, 3.5, -4.0], vec![bx(2.0, 13.0, -1.001, -5.001, -0.001, 3.002, 5.002, 0.002)], Anim::None),
        part([-3.5, 3.5, 3.0], vec![bx(2.0, 13.0, -2.001, -5.001, -0.001, 3.002, 5.002, 0.002)], Anim::None),
        part([3.5, 3.5, 3.0], vec![bx(2.0, 13.0, -1.001, -5.001, -0.001, 3.002, 5.002, 0.002)], Anim::None),
        part([0.0, 4.5, -6.0], vec![bx(2.0, 19.0, -0.001, -2.001, -0.001, 0.002, 5.002, 12.002)], Anim::None),
    ]
}

fn goat_parts() -> Vec<Part> {
    vec![
        part([1.0, 10.0, 0.0], vec![
            bx(2.0, 61.0, -6.0, 9.0, 9.0, 3.0, 2.0, 1.0),
            bxm(2.0, 61.0, 2.0, 9.0, 9.0, 3.0, 2.0, 1.0),
            bx(23.0, 52.0, -0.5, -4.0, 9.0, 0.0, 7.0, 5.0),
            bx(12.0, 55.0, -0.01, 9.0, 8.0, 2.0, 7.0, 2.0),
            bx(12.0, 55.0, -2.99, 9.0, 8.0, 2.0, 7.0, 2.0),
        ], Anim::Head),
        part_rot([1.0, 18.0, 8.0], [0.9599, 0.0, 0.0], vec![bx(34.0, 46.0, -3.0, -3.0, -2.0, 5.0, 7.0, 10.0)], Anim::Head),
        part([0.0, 0.0, 0.0], vec![
            bx(1.0, 1.0, -4.0, 6.0, -9.0, 9.0, 11.0, 16.0),
            bx(0.0, 28.0, -5.0, 4.0, -3.0, 11.0, 14.0, 11.0),
        ], Anim::None),
        part([1.0, 10.0, -4.0], vec![bx(36.0, 29.0, 0.0, -10.0, -3.0, 3.0, 6.0, 3.0)], Anim::Limb { phase: PI }),
        part([-3.0, 10.0, -4.0], vec![bx(49.0, 29.0, 0.0, -10.0, -3.0, 3.0, 6.0, 3.0)], Anim::Limb { phase: 0.0 }),
        part([1.0, 10.0, 6.0], vec![bx(49.0, 2.0, 0.0, -10.0, -3.0, 3.0, 10.0, 3.0)], Anim::Limb { phase: 0.0 }),
        part([-3.0, 10.0, 6.0], vec![bx(35.0, 2.0, 0.0, -10.0, -3.0, 3.0, 10.0, 3.0)], Anim::Limb { phase: PI }),
    ]
}

fn panda_parts() -> Vec<Part> {
    vec![
        part([0.0, 12.5, 17.0], vec![
            bx(0.0, 6.0, -6.5, -5.0, -5.0, 13.0, 10.0, 9.0),
            bx(45.0, 16.0, -3.5, -5.0, 4.0, 7.0, 5.0, 2.0),
            bx(52.0, 25.0, 3.5, 4.0, 0.0, 5.0, 4.0, 1.0),
            bx(52.0, 25.0, -8.5, 4.0, 0.0, 5.0, 4.0, 1.0),
        ], Anim::Head),
        part_rot([0.0, 14.0, 0.0], [1.5707964, 0.0, 0.0], vec![bx(0.0, 25.0, -9.5, -13.0, -6.5, 19.0, 26.0, 13.0)], Anim::None),
        part([-5.5, 9.0, -9.0], vec![bx(40.0, 0.0, -3.0, -9.0, -3.0, 6.0, 9.0, 6.0)], Anim::Limb { phase: PI }),
        part([5.5, 9.0, -9.0], vec![bx(40.0, 0.0, -3.0, -9.0, -3.0, 6.0, 9.0, 6.0)], Anim::Limb { phase: 0.0 }),
        part([-5.5, 9.0, 9.0], vec![bx(40.0, 0.0, -3.0, -9.0, -3.0, 6.0, 9.0, 6.0)], Anim::Limb { phase: 0.0 }),
        part([5.5, 9.0, 9.0], vec![bx(40.0, 0.0, -3.0, -9.0, -3.0, 6.0, 9.0, 6.0)], Anim::Limb { phase: PI }),
    ]
}

fn polar_bear_parts() -> Vec<Part> {
    vec![
        part([0.0, 14.0, 16.0], vec![
            bx(0.0, 0.0, -3.5, -4.0, -4.0, 7.0, 7.0, 7.0),
            bx(0.0, 44.0, -2.5, -4.0, 3.0, 5.0, 3.0, 3.0),
            bx(26.0, 0.0, -4.5, 2.0, 0.0, 2.0, 2.0, 1.0),
            bxm(26.0, 0.0, 2.5, 2.0, 0.0, 2.0, 2.0, 1.0),
        ], Anim::Head),
        part_rot([-2.0, 15.0, -12.0], [1.5707964, 0.0, 0.0], vec![
            bx(0.0, 19.0, -5.0, -1.0, -4.0, 14.0, 14.0, 11.0),
            bx(39.0, 0.0, -4.0, 13.0, -3.0, 12.0, 12.0, 10.0),
        ], Anim::None),
        part([-4.5, 10.0, -6.0], vec![bx(50.0, 22.0, -2.0, -10.0, -6.0, 4.0, 10.0, 8.0)], Anim::Limb { phase: PI }),
        part([4.5, 10.0, -6.0], vec![bx(50.0, 22.0, -2.0, -10.0, -6.0, 4.0, 10.0, 8.0)], Anim::Limb { phase: 0.0 }),
        part([-3.5, 10.0, 8.0], vec![bx(50.0, 40.0, -2.0, -10.0, -4.0, 4.0, 10.0, 6.0)], Anim::Limb { phase: 0.0 }),
        part([3.5, 10.0, 8.0], vec![bx(50.0, 40.0, -2.0, -10.0, -4.0, 4.0, 10.0, 6.0)], Anim::Limb { phase: PI }),
    ]
}

fn villager_parts() -> Vec<Part> {
    // Villager models are rendered at 0.9375 scale; the box values below are pre-scaled.
    let s = 0.9375f32;
    vec![
        part([0.0, 24.0 * s, 0.0], vec![bx(0.0, 0.0, -4.0 * s, 0.0, -4.0 * s, 8.0 * s, 10.0 * s, 8.0 * s)], Anim::Head),
        part([0.0, 24.0 * s, 0.0], vec![bx(32.0, 0.0, -4.51 * s, -0.51 * s, -4.51 * s, 9.02 * s, 11.02 * s, 9.02 * s)], Anim::Head),
        part_rot([0.0, 24.0 * s, 0.0], [-PI / 2.0, 0.0, 0.0], vec![bx(30.0, 47.0, -8.0 * s, -8.0 * s, 5.0 * s, 16.0 * s, 16.0 * s, 1.0 * s)], Anim::Head),
        part([0.0, 26.0 * s, 0.0], vec![bx(24.0, 0.0, -1.0 * s, -3.0 * s, 4.0 * s, 2.0 * s, 4.0 * s, 2.0 * s)], Anim::Head),
        part([0.0, 24.0 * s, 0.0], vec![bx(16.0, 20.0, -4.0 * s, -12.0 * s, -3.0 * s, 8.0 * s, 12.0 * s, 6.0 * s)], Anim::None),
        part([0.0, 24.0 * s, 0.0], vec![bx(0.0, 38.0, -4.5 * s, -20.5 * s, -3.5 * s, 9.0 * s, 21.0 * s, 7.0 * s)], Anim::None),
        part_rot([0.0, 21.0 * s, 1.0 * s], [-0.75, 0.0, 0.0], vec![
            bx(44.0, 22.0, -8.0 * s, -6.0 * s, -2.0 * s, 4.0 * s, 8.0 * s, 4.0 * s),
            bxm(44.0, 22.0, 4.0 * s, -6.0 * s, -2.0 * s, 4.0 * s, 8.0 * s, 4.0 * s),
            bx(40.0, 38.0, -4.0 * s, -6.0 * s, -2.0 * s, 8.0 * s, 4.0 * s, 4.0 * s),
        ], Anim::None),
        part([-2.0 * s, 12.0 * s, 0.0], vec![bx(0.0, 22.0, -2.0 * s, -12.0 * s, -2.0 * s, 4.0 * s, 12.0 * s, 4.0 * s)], Anim::Limb { phase: 0.0 }),
        part([2.0 * s, 12.0 * s, 0.0], vec![bxm(0.0, 22.0, -2.0 * s, -12.0 * s, -2.0 * s, 4.0 * s, 12.0 * s, 4.0 * s)], Anim::Limb { phase: PI }),
    ]
}

fn iron_golem_parts() -> Vec<Part> {
    vec![
        part([0.0, 31.0, 2.0], vec![
            bx(0.0, 0.0, -4.0, 2.0, -2.5, 8.0, 10.0, 8.0),
            bx(24.0, 0.0, -1.0, 1.0, 5.5, 2.0, 4.0, 2.0),
        ], Anim::Head),
        part([0.0, 31.0, 0.0], vec![
            bx(0.0, 40.0, -9.0, -10.0, -5.0, 18.0, 12.0, 11.0),
            bx(0.0, 70.0, -5.0, -15.5, -3.5, 10.0, 6.0, 7.0),
        ], Anim::None),
        part_arm([0.0, 31.0, 0.0], vec![bx(60.0, 21.0, -13.0, -27.5, -3.0, 4.0, 30.0, 6.0)], Anim::Limb { phase: 0.0 }, 1),
        part_arm([0.0, 31.0, 0.0], vec![bx(60.0, 58.0, 9.0, -27.5, -3.0, 4.0, 30.0, 6.0)], Anim::Limb { phase: PI }, 2),
        part([-4.0, 13.0, 0.0], vec![bx(37.0, 0.0, -3.5, -13.0, -2.0, 6.0, 16.0, 5.0)], Anim::Limb { phase: PI }),
        part([5.0, 13.0, 0.0], vec![bxm(60.0, 0.0, -3.5, -13.0, -2.0, 6.0, 16.0, 5.0)], Anim::Limb { phase: 0.0 }),
    ]
}

fn snow_golem_parts() -> Vec<Part> {
    let arm = || vec![bx(32.0, 0.0, -1.5, -1.5, 0.5, 11.0, 1.0, 1.0)];
    vec![
        part([0.0, 20.0, 0.0], vec![bx(0.0, 0.0, -3.5, 1.5, -3.5, 7.0, 7.0, 7.0)], Anim::Head),
        part_rot([5.0, 18.0, -1.0], [0.0, 0.0, 1.0], arm(), Anim::None),
        part_rot([-5.0, 18.0, 1.0], [0.0, PI, -1.0], arm(), Anim::None),
        part([0.0, 11.0, 0.0], vec![bx(0.0, 16.0, -5.5, 1.5, -3.5, 9.0, 9.0, 9.0)], Anim::None),
        part([0.0, 0.0, 0.0], vec![bx(0.0, 36.0, -6.5, 1.5, -4.5, 11.0, 11.0, 11.0)], Anim::None),
    ]
}

fn squid_parts() -> Vec<Part> {
    let mut parts = vec![part([0.0, 16.0, 0.0], vec![
        bx(0.0, 0.0, -6.02, -8.02, -6.02, 12.04, 16.04, 12.04),
    ], Anim::None)];
    for i in 0..8 {
        let angle = i as f32 * 2.0 * PI / 8.0;
        let x = angle.cos() * 5.0;
        let z = angle.sin() * 5.0;
        let y_rot = i as f32 * -2.0 * PI / 8.0 + PI / 2.0;
        let mut p = part([x, 9.0, -z], vec![bx(48.0, 0.0, -1.0, -18.0, -1.0, 2.0, 18.0, 2.0)], Anim::None);
        p.rot = [0.0, y_rot, 0.0];
        parts.push(p);
    }
    parts
}

/// Enderman: humanoid-derived with raised parts (vanilla yOffset -14).
fn enderman_parts() -> Vec<Part> {
    vec![
        part([0.0, 37.0, 0.0], vec![
            bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 8.0, 8.0),
            bx(0.0, 16.0, -3.5, 0.5, -3.5, 7.0, 7.0, 7.0),
        ], Anim::Head),
        part([0.0, 38.0, 0.0], vec![bx(32.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part_arm([-5.0, 36.0, 0.0], vec![bx(56.0, 0.0, -1.0, -28.0, -1.0, 2.0, 30.0, 2.0)], Anim::Limb { phase: PI }, 1),
        part_arm([5.0, 36.0, 0.0], vec![bxm(56.0, 0.0, -1.0, -28.0, -1.0, 2.0, 30.0, 2.0)], Anim::Limb { phase: 0.0 }, 2),
        part([-2.0, 29.0, 0.0], vec![bx(56.0, 0.0, -1.0, -30.0, -1.0, 2.0, 30.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 29.0, 0.0], vec![bxm(56.0, 0.0, -1.0, -30.0, -1.0, 2.0, 30.0, 2.0)], Anim::Limb { phase: PI }),
    ]
}

/// Bee: body, stinger, antennae, wings and flat leg stripes (AdultBeeModel).
fn bee_parts() -> Vec<Part> {
    vec![
        part([0.0, 5.0, 0.0], vec![bx(0.0, 0.0, -3.5, -3.0, -5.0, 7.0, 7.0, 10.0)], Anim::None),
        part([0.0, 5.0, 0.0], vec![bx(26.0, 7.0, 0.0, 0.0, -7.0, 0.0, 1.0, 2.0)], Anim::None),
        part([0.0, 7.0, 5.0], vec![bx(2.0, 0.0, 1.5, 0.0, 0.0, 1.0, 2.0, 3.0)], Anim::Head),
        part([0.0, 7.0, 5.0], vec![bx(2.0, 3.0, -2.5, 0.0, 0.0, 1.0, 2.0, 3.0)], Anim::Head),
        part_rot([-1.5, 9.0, 3.0], [0.0, -0.2618, 0.0], vec![bx(0.0, 18.0, -9.0, 0.0, -6.0, 9.0, 0.002, 6.0)], Anim::None),
        part_rot([1.5, 9.0, 3.0], [0.0, 0.2618, 0.0], vec![bxm(0.0, 18.0, 0.0, 0.0, -6.0, 9.0, 0.002, 6.0)], Anim::None),
        part([1.5, 2.0, 2.0], vec![bx(26.0, 1.0, -5.0, -2.0, 0.0, 7.0, 2.0, 0.0)], Anim::None),
        part([1.5, 2.0, 0.0], vec![bx(26.0, 3.0, -5.0, -2.0, 0.0, 7.0, 2.0, 0.0)], Anim::None),
        part([1.5, 2.0, -2.0], vec![bx(26.0, 5.0, -5.0, -2.0, 0.0, 7.0, 2.0, 0.0)], Anim::None),
    ]
}

/// Adult wolf: head (with muzzle, ears), tilted body and upper torso, four legs and tail.
fn wolf_parts() -> Vec<Part> {
    vec![
        part([-1.0, 10.5, 7.0], vec![
            bx(0.0, 0.0, -2.0, -3.0, -2.0, 6.0, 6.0, 4.0),
            bx(16.0, 14.0, -2.0, -3.0, -1.0, 2.0, 2.0, 1.0),
            bx(16.0, 14.0, 2.0, -3.0, -1.0, 2.0, 2.0, 1.0),
            bx(0.0, 10.0, -0.5, -2.999, 1.0, 3.0, 3.0, 4.0),
        ], Anim::Head),
        part_rot([0.0, 10.0, -2.0], [PI / 2.0, 0.0, 0.0], vec![bx(18.0, 14.0, -3.0, -7.0, -3.0, 6.0, 9.0, 6.0)], Anim::None),
        part_rot([-1.0, 10.0, 3.0], [PI / 2.0, 0.0, 0.0], vec![bx(21.0, 0.0, -3.0, -3.0, -3.0, 8.0, 6.0, 7.0)], Anim::None),
        part([-2.5, 8.0, -7.0], vec![bxm(0.0, 18.0, 0.0, -8.0, -1.0, 2.0, 8.0, 2.0)], Anim::Limb { phase: PI }),
        part([0.5, 8.0, -7.0], vec![bx(0.0, 18.0, 0.0, -8.0, -1.0, 2.0, 8.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([-2.5, 8.0, 4.0], vec![bxm(0.0, 18.0, 0.0, -8.0, -1.0, 2.0, 8.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([0.5, 8.0, 4.0], vec![bx(0.0, 18.0, 0.0, -8.0, -1.0, 2.0, 8.0, 2.0)], Anim::Limb { phase: PI }),
        part_rot([-1.0, 12.0, -8.0], [0.6283, 0.0, 0.0], vec![bx(9.0, 18.0, 0.0, -8.0, -1.0, 2.0, 8.0, 2.0)], Anim::None),
    ]
}

/// Adult fox: head with ears and snout, tilted body, four legs and a body-attached tail.
fn fox_parts() -> Vec<Part> {
    vec![
        part([-1.0, 7.5, 3.0], vec![
            bx(1.0, 5.0, -3.0, -4.0, 1.0, 8.0, 6.0, 6.0),
            bx(8.0, 1.0, -3.0, 2.0, 3.0, 2.0, 2.0, 1.0),
            bx(15.0, 1.0, 3.0, 2.0, 3.0, 2.0, 2.0, 1.0),
            bx(6.0, 18.0, -1.0, -4.01, 5.0, 4.0, 2.0, 3.0),
        ], Anim::Head),
        part_rot([0.0, 8.0, 6.0], [PI / 2.0, 0.0, 0.0], vec![bx(24.0, 15.0, -3.0, -14.999, -2.5, 6.0, 11.0, 6.0)], Anim::None),
        part_rot([-4.0, 7.0, -9.0], [1.51844, 0.0, 0.0], vec![bx(30.0, 0.0, 2.0, -9.0, -4.0, 4.0, 9.0, 5.0)], Anim::None),
        part([-5.0, 6.5, -7.0], vec![bx(13.0, 24.0, 2.0, -6.5, -1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: PI }),
        part([-1.0, 6.5, -7.0], vec![bx(4.0, 24.0, 2.0, -6.5, -1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([-5.0, 6.5, 0.0], vec![bx(13.0, 24.0, 2.0, -6.5, -1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: 0.0 }),
        part([-1.0, 6.5, 0.0], vec![bx(4.0, 24.0, 2.0, -6.5, -1.0, 2.0, 6.0, 2.0)], Anim::Limb { phase: PI }),
    ]
}

/// Endermite: four body segments chained along z (EndermiteModel).
fn endermite_parts() -> Vec<Part> {
    vec![
        part([0.0, 3.0, 3.5], vec![bx(0.0, 0.0, -2.0, -3.0, -1.0, 4.0, 3.0, 2.0)], Anim::None),
        part([0.0, 4.0, 0.0], vec![bx(0.0, 5.0, -3.0, -4.0, -2.5, 6.0, 4.0, 5.0)], Anim::None),
        part([0.0, 3.0, -3.0], vec![bx(0.0, 14.0, -1.5, -3.0, -0.5, 3.0, 3.0, 1.0)], Anim::None),
        part([0.0, 2.0, -4.0], vec![bx(0.0, 18.0, -0.5, -2.0, -0.5, 1.0, 2.0, 1.0)], Anim::None),
    ]
}

/// Silverfish: seven body segments plus three fuzzy layer boxes (SilverfishModel).
fn silverfish_parts() -> Vec<Part> {
    vec![
        part([0.0, 2.0, 3.5], vec![bx(0.0, 0.0, -1.5, -2.0, -1.0, 3.0, 2.0, 2.0)], Anim::None),
        part([0.0, 3.0, 1.5], vec![bx(0.0, 4.0, -2.0, -3.0, -1.0, 4.0, 3.0, 2.0)], Anim::None),
        part([0.0, 4.0, -1.0], vec![bx(0.0, 9.0, -3.0, -4.0, -1.5, 6.0, 4.0, 3.0)], Anim::None),
        part([0.0, 3.0, -4.0], vec![bx(0.0, 16.0, -1.5, -3.0, -1.5, 3.0, 3.0, 3.0)], Anim::None),
        part([0.0, 2.0, -7.0], vec![bx(0.0, 22.0, -1.0, -2.0, -1.5, 2.0, 2.0, 3.0)], Anim::None),
        part([0.0, 1.0, -9.5], vec![bx(11.0, 0.0, -1.0, -1.0, -1.0, 2.0, 1.0, 2.0)], Anim::None),
        part([0.0, 1.0, -11.5], vec![bx(13.0, 4.0, -0.5, -1.0, -1.0, 1.0, 1.0, 2.0)], Anim::None),
        part([0.0, 8.0, -1.0], vec![bx(20.0, 0.0, -5.0, -8.0, -1.5, 10.0, 8.0, 3.0)], Anim::None),
        part([0.0, 4.0, -7.0], vec![bx(20.0, 11.0, -3.0, -4.0, -1.5, 6.0, 4.0, 3.0)], Anim::None),
        part([0.0, 5.0, 1.5], vec![bx(20.0, 18.0, -3.0, -5.0, -1.5, 6.0, 5.0, 2.0)], Anim::None),
    ]
}

/// Bat: body, head with ears, two-part wings and feet (BatModel).
fn bat_parts() -> Vec<Part> {
    vec![
        part([0.0, 7.0, 0.0], vec![bx(0.0, 0.0, -1.5, -5.0, -1.0, 3.0, 5.0, 2.0)], Anim::None),
        part([0.0, 7.0, 0.0], vec![bx(0.0, 7.0, -2.0, 0.0, -1.0, 4.0, 3.0, 2.0)], Anim::Head),
        part([-1.5, 9.0, 0.0], vec![bx(1.0, 15.0, -2.5, 1.0, 0.0, 3.0, 5.0, 0.0)], Anim::None),
        part([1.1, 10.0, 0.0], vec![bx(8.0, 15.0, -0.1, 0.0, 0.0, 3.0, 5.0, 0.0)], Anim::None),
        part([-1.5, 7.0, 0.0], vec![bx(12.0, 0.0, -2.0, 2.0, 0.0, 2.0, 7.0, 0.0)], Anim::None),
        part([-3.5, 7.0, 0.0], vec![bx(16.0, 0.0, -6.0, 2.0, 0.0, 6.0, 8.0, 0.0)], Anim::None),
        part([1.5, 7.0, 0.0], vec![bx(12.0, 7.0, 0.0, 2.0, 0.0, 2.0, 7.0, 0.0)], Anim::None),
        part([3.5, 7.0, 0.0], vec![bx(16.0, 8.0, 0.0, 2.0, 0.0, 6.0, 8.0, 0.0)], Anim::None),
        part([0.0, 2.0, 0.0], vec![bx(16.0, 16.0, -1.5, -2.0, 0.0, 3.0, 2.0, 0.0)], Anim::None),
    ]
}

/// Vex: small floating humanoid with thin wings (VexModel, root offset -2.5).
fn vex_parts() -> Vec<Part> {
    vec![
        part([0.0, 6.5, 0.0], vec![bx(0.0, 0.0, -2.5, 0.0, -2.5, 5.0, 5.0, 5.0)], Anim::Head),
        part([0.0, 6.5, 0.0], vec![
            bx(0.0, 10.0, -1.5, -4.0, -1.0, 3.0, 4.0, 2.0),
            bx(0.0, 16.0, -1.3, -5.8, -0.8, 2.6, 4.6, 1.6),
        ], Anim::None),
        part([-1.75, 3.75, 0.0], vec![bx(23.0, 0.0, -1.15, -3.4, -0.9, 1.8, 3.8, 1.8)], Anim::Limb { phase: PI }),
        part([1.75, 3.75, 0.0], vec![bx(23.0, 6.0, -0.65, -3.4, -0.9, 1.8, 3.8, 1.8)], Anim::Limb { phase: 0.0 }),
        part([0.5, 3.0, -1.0], vec![bxm(16.0, 14.0, 0.0, -5.0, -8.0, 0.0, 5.0, 8.0)], Anim::None),
        part([-0.5, 3.0, -1.0], vec![bx(16.0, 14.0, 0.0, -5.0, -8.0, 0.0, 5.0, 8.0)], Anim::None),
    ]
}

/// Piglin: standard player limbs/body with a wider piglin head, snout, tusks and ears.
fn piglin_parts() -> Vec<Part> {
    vec![
        part([0.0, 24.0, 0.0], vec![
            bx(0.0, 0.0, -5.0, 0.0, -4.0, 10.0, 8.0, 8.0),
            bx(31.0, 1.0, -2.0, 0.0, 4.0, 4.0, 4.0, 1.0),
            bx(2.0, 4.0, 2.0, 0.0, 4.0, 1.0, 2.0, 1.0),
            bx(2.0, 0.0, -3.0, 0.0, 4.0, 1.0, 2.0, 1.0),
        ], Anim::Head),
        part_rot([4.5, 30.0, 0.0], [0.0, 0.0, 0.5236], vec![bx(51.0, 6.0, 0.0, -5.0, -2.0, 1.0, 5.0, 4.0)], Anim::None),
        part_rot([-4.5, 30.0, 0.0], [0.0, 0.0, -0.5236], vec![bx(39.0, 6.0, -1.0, -5.0, -2.0, 1.0, 5.0, 4.0)], Anim::None),
        part([0.0, 24.0, 0.0], vec![bx(16.0, 16.0, -4.0, -12.0, -2.0, 8.0, 12.0, 4.0)], Anim::None),
        part_arm([-6.0, 22.0, 0.0], vec![bx(40.0, 16.0, -2.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }, 1),
        part_arm([6.0, 22.0, 0.0], vec![bx(32.0, 48.0, -2.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }, 2),
        part([-2.0, 12.0, 0.0], vec![bx(0.0, 16.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 12.0, 0.0], vec![bx(16.0, 48.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }),
    ]
}

/// Illagers (pillager/vindicator/evoker/illusioner): tall robe, big head with hat and nose, crossed arms.
fn illager_parts() -> Vec<Part> {
    vec![
        part([0.0, 24.0, 0.0], vec![
            bx(0.0, 0.0, -4.0, 0.0, -4.0, 8.0, 10.0, 8.0),
            bx(32.0, 0.0, -4.45, -2.45, -4.45, 8.9, 12.9, 8.9),
        ], Anim::Head),
        part([0.0, 26.0, 0.0], vec![bx(24.0, 0.0, -1.0, -3.0, 4.0, 2.0, 4.0, 2.0)], Anim::None),
        part([0.0, 24.0, 0.0], vec![
            bx(16.0, 20.0, -4.0, -12.0, -3.0, 8.0, 12.0, 6.0),
            bx(0.0, 38.0, -4.5, -20.5, -3.5, 9.0, 20.0, 7.0),
        ], Anim::None),
        part_rot([0.0, 21.0, 1.0], [-0.75, 0.0, 0.0], vec![
            bx(44.0, 22.0, -8.0, -6.0, -2.0, 4.0, 8.0, 4.0),
            bx(40.0, 38.0, -4.0, -6.0, -2.0, 8.0, 4.0, 4.0),
        ], Anim::None),
        part_rot([0.0, 21.0, 1.0], [-0.75, 0.0, 0.0], vec![bxm(44.0, 22.0, 4.0, -6.0, -2.0, 4.0, 8.0, 4.0)], Anim::None),
        part([-2.0, 12.0, 0.0], vec![bx(0.0, 22.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }),
        part([2.0, 12.0, 0.0], vec![bxm(0.0, 22.0, -2.0, -12.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }),
        part_arm([-5.0, 22.0, 0.0], vec![bx(40.0, 46.0, -3.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: PI }, 1),
        part_arm([5.0, 22.0, 0.0], vec![bxm(40.0, 46.0, -1.0, -10.0, -2.0, 4.0, 12.0, 4.0)], Anim::Limb { phase: 0.0 }, 2),
    ]
}

/// Model definition for an entity kind, or None if it uses the fallback box.
pub fn model_for(kind: &str) -> Option<ModelDef> {
    let (texture, parts): (&'static str, Vec<Part>) = match kind {
        "minecraft:player" => ("entity/player/wide/steve", humanoid_parts()),
        "minecraft:zombie" => ("entity/zombie/zombie", humanoid_parts()),
        "minecraft:zombie_villager" => ("entity/zombie_villager/zombie_villager", humanoid_parts()),
        "minecraft:husk" => ("entity/zombie/husk", humanoid_parts()),
        "minecraft:drowned" => ("entity/zombie/drowned", humanoid_parts()),
        "minecraft:skeleton" => ("entity/skeleton/skeleton", skeleton_parts()),
        "minecraft:stray" => ("entity/skeleton/stray", skeleton_parts()),
        "minecraft:wither_skeleton" => ("entity/skeleton/wither_skeleton", skeleton_parts()),
        "minecraft:bogged" => ("entity/skeleton/bogged", skeleton_parts()),
        "minecraft:creeper" => ("entity/creeper/creeper", creeper_parts()),
        "minecraft:pig" => ("entity/pig/pig_temperate", pig_parts()),
        "minecraft:cow" => ("entity/cow/cow_temperate", cow_parts()),
        "minecraft:mooshroom" => ("entity/cow/mooshroom_red", cow_parts()),
        "minecraft:sheep" => ("entity/sheep/sheep", sheep_parts()),
        "minecraft:chicken" => ("entity/chicken/chicken_temperate", chicken_parts()),
        "minecraft:spider" => ("entity/spider/spider", spider_parts()),
        "minecraft:cave_spider" => ("entity/spider/cave_spider", spider_parts()),
        "minecraft:slime" => ("entity/slime/slime", slime_parts()),
        "minecraft:magma_cube" => ("entity/slime/magmacube", slime_parts()),
        "minecraft:ghast" => ("entity/ghast/ghast", ghast_parts()),
        "minecraft:villager" => ("entity/villager/villager", villager_parts()),
        "minecraft:iron_golem" => ("entity/iron_golem/iron_golem", iron_golem_parts()),
        "minecraft:snow_golem" => ("entity/snow_golem/snow_golem", snow_golem_parts()),
        "minecraft:squid" => ("entity/squid/squid", squid_parts()),
        "minecraft:enderman" => ("entity/enderman/enderman", enderman_parts()),
        "minecraft:bee" => ("entity/bee/bee", bee_parts()),
        "minecraft:wolf" => ("entity/wolf/wolf", wolf_parts()),
        "minecraft:fox" => ("entity/fox/fox", fox_parts()),
        "minecraft:endermite" => ("entity/endermite/endermite", endermite_parts()),
        "minecraft:silverfish" => ("entity/silverfish/silverfish", silverfish_parts()),
        "minecraft:bat" => ("entity/bat/bat", bat_parts()),
        "minecraft:vex" => ("entity/illager/vex", vex_parts()),
        "minecraft:piglin" => ("entity/piglin/piglin", piglin_parts()),
        "minecraft:pillager" => ("entity/illager/pillager", illager_parts()),
        "minecraft:vindicator" => ("entity/illager/vindicator", illager_parts()),
        "minecraft:evoker" => ("entity/illager/evoker", illager_parts()),
        "minecraft:illusioner" => ("entity/illager/illusioner", illager_parts()),
        "minecraft:blaze" => ("entity/blaze/blaze", blaze_parts()),
        "minecraft:zombified_piglin" => ("entity/piglin/zombified_piglin", piglin_parts()),
        "minecraft:piglin_brute" => ("entity/piglin/piglin_brute", piglin_parts()),
        "minecraft:witch" => ("entity/witch/witch", villager_parts()),
        "minecraft:guardian" => ("entity/guardian/guardian", guardian_parts(1.0)),
        "minecraft:elder_guardian" => ("entity/guardian/guardian_elder", guardian_parts(2.35)),
        "minecraft:shulker" => ("entity/shulker/shulker", shulker_entity_parts()),
        "minecraft:allay" => ("entity/allay/allay", allay_parts()),
        "minecraft:axolotl" => ("entity/axolotl/axolotl_lucy", axolotl_parts()),
        "minecraft:goat" => ("entity/goat/goat", goat_parts()),
        "minecraft:panda" => ("entity/panda/panda", panda_parts()),
        "minecraft:polar_bear" => ("entity/bear/polarbear", polar_bear_parts()),
        "minecraft:camel" => ("entity/camel/camel", camel_parts()),
        "minecraft:armor_stand" => ("entity/armorstand/armorstand", armor_stand_parts()),
        "minecraft:strider" => ("entity/strider/strider", strider_parts()),
        "minecraft:warden" => ("entity/warden/warden", warden_parts()),
        "minecraft:breeze" => ("entity/breeze/breeze", breeze_parts()),
        "minecraft:ravager" => ("entity/illager/ravager", ravager_parts()),
        "minecraft:rabbit" => ("entity/rabbit/rabbit_white", rabbit_parts()),
        "minecraft:dolphin" => ("entity/dolphin/dolphin", dolphin_parts()),
        "minecraft:hoglin" => ("entity/hoglin/hoglin", hoglin_parts()),
        "minecraft:zoglin" => ("entity/hoglin/zoglin", hoglin_parts()),
        "minecraft:phantom" => ("entity/phantom/phantom", phantom_parts()),
        "minecraft:cod" => ("entity/fish/cod", cod_parts()),
        "minecraft:salmon" => ("entity/fish/salmon", salmon_parts()),
        "minecraft:turtle" => ("entity/turtle/turtle", turtle_parts()),
        "minecraft:frog" => ("entity/frog/frog_temperate", frog_parts()),
        "minecraft:tadpole" => ("entity/tadpole/tadpole", tadpole_parts()),
        "minecraft:pufferfish" => ("entity/fish/pufferfish", pufferfish_mid_parts()),
        "minecraft:tropical_fish" => ("entity/fish/tropical_a", tropical_fish_parts()),
        "minecraft:cat" => ("entity/cat/cat_tabby", cat_parts()),
        "minecraft:llama" => ("entity/llama/llama_white", llama_parts()),
        "minecraft:sniffer" => ("entity/sniffer/sniffer", sniffer_parts()),
        "minecraft:horse" => ("entity/horse/horse_brown", equine_parts(false, 1.0)),
        "minecraft:donkey" => ("entity/horse/donkey", equine_parts(true, 0.87)),
        "minecraft:mule" => ("entity/horse/mule", equine_parts(true, 0.92)),
        "minecraft:parrot" => ("entity/parrot/parrot_red_blue", parrot_parts()),
        "minecraft:armadillo" => ("entity/armadillo/armadillo", armadillo_parts()),
        "minecraft:glow_squid" => ("entity/squid/glow_squid", squid_parts()),
        "minecraft:skeleton_horse" => ("entity/horse/horse_skeleton", equine_parts(false, 1.0)),
        "minecraft:zombie_horse" => ("entity/horse/horse_zombie", equine_parts(false, 1.0)),
        "minecraft:trader_llama" => ("entity/llama/llama_brown", llama_parts()),
        "minecraft:wandering_trader" => ("entity/wandering_trader/wandering_trader", villager_parts()),
        "minecraft:ocelot" => ("entity/cat/ocelot", cat_parts()),
        _ => return None,
    };
    Some(ModelDef { texture, parts })
}

/// Entity kinds with a model (kept for callers that only need the texture list).
pub fn supported_texture(kind: &str) -> Option<&'static str> { model_for(kind).map(|d| d.texture) }

fn chest_texture(block: &str) -> Option<&'static str> {
    match block {
        "minecraft:chest" => Some("chest:normal"),
        "minecraft:trapped_chest" => Some("chest:trapped"),
        "minecraft:ender_chest" => Some("chest:ender"),
        "minecraft:copper_chest" | "minecraft:waxed_copper_chest" => Some("chest:copper"),
        "minecraft:exposed_copper_chest" | "minecraft:waxed_exposed_copper_chest" => Some("chest:copper_exposed"),
        "minecraft:weathered_copper_chest" | "minecraft:waxed_weathered_copper_chest" => Some("chest:copper_weathered"),
        "minecraft:oxidized_copper_chest" | "minecraft:waxed_oxidized_copper_chest" => Some("chest:copper_oxidized"),
        _ => None,
    }
}

fn shulker_texture(block: &str) -> Option<&'static str> {
    match block {
        "minecraft:shulker_box" => Some("shulker:default"),
        "minecraft:white_shulker_box" => Some("shulker:white"),
        "minecraft:orange_shulker_box" => Some("shulker:orange"),
        "minecraft:magenta_shulker_box" => Some("shulker:magenta"),
        "minecraft:light_blue_shulker_box" => Some("shulker:light_blue"),
        "minecraft:yellow_shulker_box" => Some("shulker:yellow"),
        "minecraft:lime_shulker_box" => Some("shulker:lime"),
        "minecraft:pink_shulker_box" => Some("shulker:pink"),
        "minecraft:gray_shulker_box" => Some("shulker:gray"),
        "minecraft:light_gray_shulker_box" => Some("shulker:light_gray"),
        "minecraft:cyan_shulker_box" => Some("shulker:cyan"),
        "minecraft:purple_shulker_box" => Some("shulker:purple"),
        "minecraft:blue_shulker_box" => Some("shulker:blue"),
        "minecraft:brown_shulker_box" => Some("shulker:brown"),
        "minecraft:green_shulker_box" => Some("shulker:green"),
        "minecraft:red_shulker_box" => Some("shulker:red"),
        "minecraft:black_shulker_box" => Some("shulker:black"),
        _ => None,
    }
}

/// Vanilla TEXTURE_TINT_COLORS (DyeColor ordinal order: white .. black).
pub const DYE_COLORS: [[u8; 3]; 16] = [
    [249, 255, 254], [249, 128, 29], [199, 78, 189], [58, 179, 218],
    [254, 216, 61], [128, 199, 31], [243, 139, 170], [71, 79, 82],
    [157, 157, 151], [22, 156, 156], [137, 50, 184], [60, 68, 170],
    [131, 84, 50], [94, 124, 22], [176, 46, 38], [29, 29, 33],
];
const BANNER_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// Decoded 64x64 banner base template and pattern masks from the client jar.
pub struct BannerAtlas {
    base: Vec<u8>,
    patterns: HashMap<String, Vec<u8>>,
}

impl BannerAtlas {
    pub fn load(assets: &Assets) -> Self {
        let mut patterns = HashMap::new();
        for name in assets.names() {
            let s: &str = name;
            let Some(rest) = s.strip_prefix("assets/minecraft/textures/entity/banner/") else { continue };
            let Some(stem) = rest.strip_suffix(".png") else { continue };
            if stem == "banner_base" { continue; }
            let Some(bytes) = assets.read(s) else { continue };
            let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
            patterns.insert(stem.to_string(), fit_skin(w, h, &rgba));
        }
        let base = assets.read("assets/minecraft/textures/entity/banner/base.png")
            .and_then(|b| decode_png(&b))
            .map(|(w, h, rgba)| fit_skin(w, h, &rgba))
            .unwrap_or_default();
        Self { base, patterns }
    }
}

fn banner_color(block: &str) -> Option<usize> {
    let name = block.strip_prefix("minecraft:")?;
    let name = name.strip_suffix("_wall_banner").or_else(|| name.strip_suffix("_banner"))?;
    BANNER_COLORS.iter().position(|c| *c == name)
}

fn banner_layers(nbt: Option<&xycl_game::nbt::Nbt>) -> Vec<(String, u8)> {
    use xycl_game::nbt::Nbt;
    let mut out = Vec::new();
    let Some(Nbt::Compound(root)) = nbt else { return out };
    let Some(Nbt::List(list)) = root.iter().find(|(k, _)| k == "patterns").map(|(_, v)| v) else { return out };
    for entry in list {
        let Nbt::Compound(fields) = entry else { continue };
        let pat = fields.iter().find(|(k, _)| k == "pattern").and_then(|(_, v)| match v { Nbt::String(s) => Some(s.clone()), _ => None });
        let col = fields.iter().find(|(k, _)| k == "color").and_then(|(_, v)| match v { Nbt::Int(c) => Some(*c), _ => None });
        if let Some(pat) = pat {
            let name = pat.strip_prefix("minecraft:").unwrap_or(&pat).to_string();
            out.push((name, col.unwrap_or(0).rem_euclid(16) as u8));
        }
    }
    out
}

fn banner_key(base: usize, layers: &[(String, u8)]) -> String {
    let mut key = format!("banner:{base}");
    for (name, color) in layers {
        key.push(':');
        key.push_str(name);
        key.push('-');
        key.push_str(&color.to_string());
    }
    key
}

/// Compose any banner flag textures not yet in the atlas; returns true when the atlas changed.
pub fn prepare_banners(world: &World, atlas: &mut EntityAtlas, banner: &BannerAtlas,
                       table: &crate::blockstate::BlockStateTable) -> bool {
    let mut changed = false;
    for (x, y, z, be) in world.iter_block_entities() {
        let state = world.block_state(x, y, z);
        let Some(block) = table.block_name(state) else { continue };
        let Some(base) = banner_color(block) else { continue };
        let layers = banner_layers(Some(&be.nbt));
        let key = banner_key(base, &layers);
        if atlas.ensure_banner(&key, banner, base, &layers) { changed = true; }
    }
    changed
}

/// Build vertex data for block entities that need custom models (chests and shulker boxes).
/// `open_amount` returns the lid openness (0..1) for a block position.
pub fn build_block_entity_mesh(world: &World, atlas: &EntityAtlas, table: &crate::blockstate::BlockStateTable,
                               open_amount: &dyn Fn(i32, i32, i32) -> f32) -> Vec<Vertex> {
    let mut out = Vec::new();
    for (x, y, z, _be) in world.iter_block_entities() {
        let state = world.block_state(x, y, z);
        let Some(block) = table.block_name(state) else { continue };
        let props = crate::blockstate::parse_props(table.variant_key(state));
        if let Some(base_color) = banner_color(block) {
            let wall = block.ends_with("_wall_banner");
            let angle = if wall {
                match props.get("facing").copied().unwrap_or("north") {
                    "south" => 0.0, "west" => 90.0, "east" => 270.0, _ => 180.0,
                }
            } else {
                let seg: i32 = props.get("rotation").and_then(|s| s.parse().ok()).unwrap_or(0);
                let mut deg = seg as f32 * 22.5;
                if deg >= 180.0 { deg -= 360.0; }
                deg
            };
            let layers = banner_layers(Some(&_be.nbt));
            let key = banner_key(base_color, &layers);
            let base_key = if atlas.has("banner:base") { "banner:base" } else { continue };
            let flag_key = if atlas.has(&key) { key.as_str() } else { base_key };
            let rad = angle.to_radians();
            let (s, c) = (rad.sin(), rad.cos());
            let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
            let color = [1.0, 1.0, 1.0];
            let k = 2.0 / 3.0 / 16.0;
            let xf = |q: [f32; 3]| -> [f32; 3] {
                let (px, py, pz) = (q[0] * k, q[1] * k, q[2] * k);
                [x as f32 + 0.5 + px * c - pz * s, y as f32 + py, z as f32 + 0.5 + px * s + pz * c]
            };
            if !wall {
                let pole = PartBox { u: 44.0, v: 0.0, ox: -1.0, oy: 0.0, oz: -1.0, w: 2.0, h: 42.0, d: 2.0, mirror: false };
                push_box(&mut out, &pole, base_key, atlas, color, light, &xf);
            }
            let bar = if wall {
                PartBox { u: 0.0, v: 42.0, ox: -10.0, oy: 18.5, oz: -11.5, w: 20.0, h: 2.0, d: 2.0, mirror: false }
            } else {
                PartBox { u: 0.0, v: 42.0, ox: -10.0, oy: 42.0, oz: -1.0, w: 20.0, h: 2.0, d: 2.0, mirror: false }
            };
            push_box(&mut out, &bar, base_key, atlas, color, light, &xf);
            let flag = if wall {
                PartBox { u: 0.0, v: 0.0, ox: -10.0, oy: -19.5, oz: -9.5, w: 20.0, h: 40.0, d: 1.0, mirror: false }
            } else {
                PartBox { u: 0.0, v: 0.0, ox: -10.0, oy: 4.0, oz: 1.0, w: 20.0, h: 40.0, d: 1.0, mirror: false }
            };
            push_box(&mut out, &flag, flag_key, atlas, color, light, &xf);
            continue;
        }
        if block == "minecraft:conduit" {
            // Active state comes from the surrounding prismarine/sea-lantern frame.
            let mut frame = 0;
            for dx in -2..=2 { for dy in -2..=2 { for dz in -2..=2 {
                if dx == 0 && dy == 0 && dz == 0 { continue; }
                if let Some(n) = table.block_name(world.block_state(x + dx, y + dy, z + dz)) {
                    if n.contains("prismarine") || n.ends_with("sea_lantern") { frame += 1; }
                }
            }}}
            let active = frame >= 16;
            let hunting = frame >= 40;
            let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
            let color = [1.0, 1.0, 1.0];
            let px = 1.0 / 16.0;
            let (cx, cy, cz) = (x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
            if !active {
                let key = "conduit:base";
                if !atlas.has(key) { continue; }
                let xf = |q: [f32; 3]| [cx + q[0] * px, cy + q[1] * px, cz + q[2] * px];
                push_box(&mut out, &PartBox { u: 0.0, v: 0.0, ox: -3.0, oy: -3.0, oz: -3.0, w: 6.0, h: 6.0, d: 6.0, mirror: false }, key, atlas, color, light, &xf);
            } else {
                // hh = sin(animTime * 0.1)/2 + 0.5 -> hh*hh + hh; static pose uses animTime = 0 (hh = 0.75).
                let bob = 0.3 + 0.75 * 0.2;
                let cage_key = "conduit:cage";
                if atlas.has(cage_key) {
                    let xf = |q: [f32; 3]| [cx + q[0] * px, y as f32 + bob + q[1] * px, cz + q[2] * px];
                    push_box(&mut out, &PartBox { u: 0.0, v: 0.0, ox: -4.0, oy: -4.0, oz: -4.0, w: 8.0, h: 8.0, d: 8.0, mirror: false }, cage_key, atlas, color, light, &xf);
                }
                let wind_key = "conduit:wind";
                if atlas.has(wind_key) {
                    let cube = PartBox { u: 0.0, v: 0.0, ox: -8.0, oy: -8.0, oz: -8.0, w: 16.0, h: 16.0, d: 16.0, mirror: false };
                    let xf = |q: [f32; 3]| [cx + q[0] * px, cy + q[1] * px, cz + q[2] * px];
                    push_box(&mut out, &cube, wind_key, atlas, color, light, &xf);
                    let xf2 = |q: [f32; 3]| {
                        let r = rotate_joml([q[0] * 0.875, q[1] * 0.875, q[2] * 0.875], [PI, 0.0, PI]);
                        [cx + r[0] * px, cy + r[1] * px, cz + r[2] * px]
                    };
                    push_box(&mut out, &cube, wind_key, atlas, color, light, &xf2);
                }
                let eye_key = if hunting { "conduit:eye_open" } else { "conduit:eye_closed" };
                if atlas.has(eye_key) {
                    let hs = 8.0 * 0.5 * 1.3333334 * px * 0.5;
                    let yy = y as f32 + bob;
                    let zf = cz - 0.02;
                    let pts = [[cx + hs, yy + hs, zf], [cx - hs, yy + hs, zf], [cx - hs, yy - hs, zf], [cx + hs, yy - hs, zf]];
                    let uvs = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]];
                    push_face_quad(&mut out, pts, uvs, eye_key, atlas, color, light, &|p| p);
                }
            }
            continue;
        }
        if let Some(base_key) = chest_texture(block) {
        let chest_type = props.get("type").copied().unwrap_or("single");
        let split_key = match chest_type {
            "left" => format!("{base_key}_left"),
            "right" => format!("{base_key}_right"),
            _ => base_key.to_string(),
        };
        // Double chests use the split textures when present; fall back to the single texture.
        let key = if atlas.has(&split_key) { split_key.as_str() } else if atlas.has(base_key) { base_key } else { continue };
        let facing = props.get("facing").copied().unwrap_or("north");
        let yaw = match facing {
            "north" => PI,
            "east" => -PI / 2.0,
            "west" => PI / 2.0,
            _ => 0.0,
        };
        let (c, s) = (yaw.cos(), yaw.sin());
        let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
        let xf = |q: [f32; 3]| -> [f32; 3] {
            let (px, py, pz) = (q[0] / 16.0, q[1] / 16.0, q[2] / 16.0);
            [x as f32 + 0.5 + px * c - pz * s, y as f32 + py, z as f32 + 0.5 + px * s + pz * c]
        };
        let color = [1.0, 1.0, 1.0];
        // Vanilla ChestModel geometry (centered model pixels): halves are 15 wide and hide the
        // side that faces the other half; locks sit on the outer edge of each half.
        let (ox, w, lock_ox, lock_w, hide) = match chest_type {
            "left" => (-8.0, 15.0, -8.0, 1.0, HIDE_NEG_X),
            "right" => (-7.0, 15.0, 7.0, 1.0, HIDE_POS_X),
            _ => (-7.0, 14.0, -1.0, 2.0, 0),
        };
        let body = PartBox { u: 0.0, v: 19.0, ox, oy: 0.0, oz: -7.0, w, h: 10.0, d: 14.0, mirror: false };
        let lid = PartBox { u: 0.0, v: 0.0, ox, oy: 9.0, oz: -7.0, w, h: 5.0, d: 14.0, mirror: false };
        let lock = PartBox { u: 0.0, v: 0.0, ox: lock_ox, oy: 7.0, oz: 7.0, w: lock_w, h: 4.0, d: 1.0, mirror: false };
        let raw_open = open_amount(x, y, z).clamp(0.0, 1.0);
        let open = 1.0 - (1.0 - raw_open).powi(3);
        let lid_angle = -open * std::f32::consts::FRAC_PI_2;
        // Hinge at the top back edge of the body: model point (0, 9, -7).
        let lid_xf = |q: [f32; 3]| -> [f32; 3] {
            let p = [q[0], q[1] - 9.0, q[2] + 7.0];
            let r = rotate_local(p, [lid_angle, 0.0, 0.0]);
            xf([r[0], r[1] + 9.0, r[2] - 7.0])
        };
        push_box_masked(&mut out, &body, key, atlas, color, light, &xf, hide);
        push_box_masked(&mut out, &lid, key, atlas, color, light, &lid_xf, hide);
        push_box_masked(&mut out, &lock, key, atlas, color, light, &lid_xf, hide);
            continue;
        }
        if let Some(key) = shulker_texture(block) {
        if !atlas.has(key) { continue; }
        // Vanilla ShulkerBoxRenderer: model built in y-down pixels, rotated per facing via
        // Direction.getRotation(), with a 0.9995 scale around the block centre.
        let facing = props.get("facing").copied().unwrap_or("up");
        let angles = match facing {
            "down" => [PI, 0.0, 0.0],
            "north" => [PI / 2.0, 0.0, PI],
            "south" => [PI / 2.0, 0.0, 0.0],
            "west" => [PI / 2.0, 0.0, PI / 2.0],
            "east" => [PI / 2.0, 0.0, -PI / 2.0],
            _ => [0.0, 0.0, 0.0],
        };
        let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
        let open = open_amount(x, y, z).clamp(0.0, 1.0);
        // Model points are block-centred in x/z and measured upward from the block-centre plane
        // in pixels (base -8..0, closed lid -4..8), matching vanilla's flipped model space.
        let xf = |q: [f32; 3]| -> [f32; 3] {
            let local = [q[0] / 16.0, q[1] / 16.0, -q[2] / 16.0];
            let r = rotate_joml(local, angles);
            [x as f32 + 0.5 + r[0] * 0.9995, y as f32 + 0.5 + r[1] * 0.9995, z as f32 + 0.5 + r[2] * 0.9995]
        };
        let yaw_open = 1.5 * PI * open;
        let lid_xf = |q: [f32; 3]| -> [f32; 3] {
            let (s, c) = yaw_open.sin_cos();
            let rx = q[0] * c + q[2] * s;
            let rz = -q[0] * s + q[2] * c;
            xf([rx, q[1] + 8.0 * open, rz])
        };
        let color = [1.0, 1.0, 1.0];
        let base = PartBox { u: 0.0, v: 28.0, ox: -8.0, oy: -8.0, oz: -8.0, w: 16.0, h: 8.0, d: 16.0, mirror: false };
        let lid = PartBox { u: 0.0, v: 0.0, ox: -8.0, oy: -4.0, oz: -8.0, w: 16.0, h: 12.0, d: 16.0, mirror: false };
        push_box(&mut out, &base, key, atlas, color, light, &xf);
        push_box(&mut out, &lid, key, atlas, color, light, &lid_xf);
        continue;
        }
    if block == "minecraft:decorated_pot" {
        if !atlas.has("pot:base") { continue; }
        let facing = props.get("facing").copied().unwrap_or("north");
        let to_yrot = match facing {
            "north" => 180.0f32, "south" => 0.0, "west" => 90.0, "east" => 270.0, _ => 0.0,
        };
        let angle = (180.0 - to_yrot).to_radians();
        let (ca, sa) = (angle.cos(), angle.sin());
        let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
        let color = [1.0, 1.0, 1.0];
        let (ox0, oy0, oz0) = (x as f32, y as f32, z as f32);
        // Vanilla DecoratedPotRenderer: model is in y-down pixels, rotated around (0.5,0.5) by
        // 180 - facing.toYRot(). Our box coordinates are y-up, so map (bx,by,bz) -> (bx,-by,bz).
        let map = move |p: [f32; 3]| -> [f32; 3] {
            let lx = p[0] / 16.0 - 0.5;
            let lz = p[2] / 16.0 - 0.5;
            [ox0 + 0.5 + lx * ca + lz * sa, oy0 + p[1] / 16.0, oz0 + 0.5 - lx * sa + lz * ca]
        };
        // Neck boxes: pose offset (0,37,16), rotation PI about X -> (qx, 37-qy, 16-qz).
        let neck_xf = move |b: [f32; 3]| map([b[0], 37.0 + b[1], 16.0 - b[2]]);
        let neck_a = PartBox { u: 0.0, v: 0.0, ox: 4.0, oy: -20.0, oz: 4.0, w: 8.0, h: 3.0, d: 8.0, mirror: false };
        let neck_b = PartBox { u: 0.0, v: 5.0, ox: 5.0, oy: -21.0, oz: 5.0, w: 6.0, h: 1.0, d: 6.0, mirror: false };
        push_box(&mut out, &neck_a, "pot:base", atlas, color, light, &neck_xf);
        push_box(&mut out, &neck_b, "pot:base", atlas, color, light, &neck_xf);
        // Top (y=16) and bottom (y=0) 14x14 planes, textured from the base sheet.
        let top_xf = move |q: [f32; 3]| map([1.0 + q[0], 16.0, 1.0 + q[2]]);
        push_face_quad(&mut out,
            [[0.0, 0.0, 0.0], [14.0, 0.0, 0.0], [14.0, 0.0, 14.0], [0.0, 0.0, 14.0]],
            [[0.0, 13.0], [14.0, 13.0], [14.0, 27.0], [0.0, 27.0]],
            "pot:base", atlas, color, light, &top_xf);
        let bottom_xf = move |q: [f32; 3]| map([1.0 + q[0], 0.0, 1.0 + q[2]]);
        push_face_quad(&mut out,
            [[0.0, 0.0, 0.0], [0.0, 0.0, 14.0], [14.0, 0.0, 14.0], [14.0, 0.0, 0.0]],
            [[14.0, 13.0], [28.0, 13.0], [28.0, 27.0], [14.0, 27.0]],
            "pot:base", atlas, color, light, &bottom_xf);
        // Four 14x16 side planes with the decorator's part poses from createSidesLayer.
        let side_pts = [[0.0, 0.0, 0.0], [14.0, 0.0, 0.0], [14.0, 16.0, 0.0], [0.0, 16.0, 0.0]];
        let side_uv = [[15.0, 0.0], [1.0, 0.0], [1.0, 16.0], [15.0, 16.0]];
        let front_xf = |q: [f32; 3]| map([1.0 + q[0], 16.0 - q[1], 15.0 - q[2]]);
        let back_xf = |q: [f32; 3]| map([15.0 - q[0], 16.0 - q[1], 1.0 + q[2]]);
        let left_xf = |q: [f32; 3]| map([1.0 - q[2], 16.0 - q[1], 1.0 + q[0]]);
        let right_xf = |q: [f32; 3]| map([15.0 + q[2], 16.0 - q[1], 15.0 - q[0]]);
        let nbt = world.block_entity_at(x, y, z).map(|be| &be.nbt);
        let sides = [("front", &front_xf as &dyn Fn([f32; 3]) -> [f32; 3]), ("back", &back_xf), ("left", &left_xf), ("right", &right_xf)];
        for (side, xf) in sides {
            let key = pot_side_key(nbt, side);
            let key = if atlas.has(&key) { key.as_str() } else { "pot:side" };
            push_face_quad(&mut out, side_pts, side_uv, key, atlas, color, light, xf);
        }
        continue;
    }
    let Some((key, wall)) = skull_texture(block) else { continue };
    if !atlas.has(key) { continue; }
    // Vanilla SkullBlockRenderer: 8x8x8 head cube (texOffs 0,0) in y-down model pixels, scaled
    // (-1,-1,1), then placed on the floor (rotation segment) or a wall (facing offset).
    let facing = props.get("facing").copied().unwrap_or("north");
    let rotation = props.get("rotation").and_then(|r| r.parse::<i32>().ok()).unwrap_or(0);
    let (yaw_deg, tx, ty, tz) = if wall {
        let (sx, sz, yaw) = match facing {
            "north" => (0.0, -1.0, 0.0),
            "south" => (0.0, 1.0, 180.0),
            "west" => (-1.0, 0.0, 270.0),
            "east" => (1.0, 0.0, 90.0),
            _ => (0.0, 0.0, 0.0),
        };
        (yaw, 0.5 - sx * 0.25, 0.25, 0.5 - sz * 0.25)
    } else {
        (rotation as f32 * 22.5, 0.5, 0.0, 0.5)
    };
    let (c, s) = (yaw_deg.to_radians().cos(), yaw_deg.to_radians().sin());
    let light = world_light(world, [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5]);
    let xf = |q: [f32; 3]| -> [f32; 3] {
        // Our box keeps the face texture on +Z; vanilla skulls keep it on -Z, so mirror z here.
        let lx = -q[0] / 16.0;
        let ly = -q[1] / 16.0;
        let lz = -q[2] / 16.0;
        [x as f32 + tx + lx * c - lz * s, y as f32 + ty + ly, z as f32 + tz + lx * s + lz * c]
    };
    let color = [1.0, 1.0, 1.0];
    if key == "skull:dragon" {
        // DragonHeadModel: head is offset (0,-7.986666,0) and scaled 0.75; jaw is a child part
        // at (0,4,-8) rotated by xRot = (sin(0)+1)*0.2 for the static animation frame.
        let head_xf = |q: [f32; 3]| xf([q[0] * 0.75, q[1] * 0.75 - 7.986666, q[2] * 0.75]);
        let jaw_xf = |q: [f32; 3]| {
            let r = rotate_local(q, [0.2, 0.0, 0.0]);
            xf([(r[0]) * 0.75, (r[1] + 4.0) * 0.75 - 7.986666, (r[2] - 8.0) * 0.75])
        };
        let boxes: [(f32, f32, f32, f32, f32, f32, f32, f32, f32, bool); 5] = [
            (176.0, 44.0, -6.0, -1.0, -24.0, 12.0, 5.0, 16.0, 0.0, false),
            (112.0, 30.0, -8.0, -8.0, -10.0, 16.0, 16.0, 16.0, 0.0, true),
            (0.0, 0.0, -5.0, -12.0, -4.0, 2.0, 4.0, 6.0, 0.0, false),
            (112.0, 0.0, -5.0, -3.0, -22.0, 2.0, 2.0, 4.0, 0.0, false),
            (0.0, 0.0, 3.0, -12.0, -4.0, 2.0, 4.0, 6.0, 0.0, false),
        ];
        for (u, v, ox, oy, oz, w, h, d, _, mirror) in boxes {
            let b = PartBox { u, v, ox, oy, oz, w, h, d, mirror };
            push_box(&mut out, &b, key, atlas, color, light, &head_xf);
        }
        let boxes2: [(f32, f32, f32, f32, f32, f32, f32, f32, f32, bool); 1] = [
            (112.0, 0.0, 3.0, -3.0, -22.0, 2.0, 2.0, 4.0, 0.0, false),
        ];
        for (u, v, ox, oy, oz, w, h, d, _, mirror) in boxes2 {
            let b = PartBox { u, v, ox, oy, oz, w, h, d, mirror };
            push_box(&mut out, &b, key, atlas, color, light, &head_xf);
        }
        let jaw = PartBox { u: 176.0, v: 65.0, ox: -6.0, oy: 0.0, oz: -16.0, w: 12.0, h: 4.0, d: 16.0, mirror: false };
        push_box(&mut out, &jaw, key, atlas, color, light, &jaw_xf);
        continue;
    }
    if key == "skull:piglin" {
        let head_boxes: [(f32, f32, f32, f32, f32, f32, f32, f32, bool); 4] = [
            (0.0, 0.0, -5.0, -8.0, -4.0, 10.0, 8.0, 8.0, false),
            (31.0, 1.0, -2.0, -4.0, -5.0, 4.0, 4.0, 1.0, false),
            (2.0, 4.0, 2.0, -2.0, -5.0, 1.0, 2.0, 1.0, false),
            (2.0, 0.0, -3.0, -2.0, -5.0, 1.0, 2.0, 1.0, false),
        ];
        for (u, v, ox, oy, oz, w, h, d, mirror) in head_boxes {
            let b = PartBox { u, v, ox, oy, oz, w, h, d, mirror };
            push_box(&mut out, &b, key, atlas, color, light, &xf);
        }
        let left_ear_xf = |q: [f32; 3]| {
            let r = rotate_local(q, [0.0, 0.0, -0.5235988]);
            xf([r[0] + 4.5, r[1] - 6.0, r[2]])
        };
        let right_ear_xf = |q: [f32; 3]| {
            let r = rotate_local(q, [0.0, 0.0, 0.5235988]);
            xf([r[0] - 4.5, r[1] - 6.0, r[2]])
        };
        let left_ear = PartBox { u: 51.0, v: 6.0, ox: 0.0, oy: 0.0, oz: -2.0, w: 1.0, h: 5.0, d: 4.0, mirror: false };
        let right_ear = PartBox { u: 39.0, v: 6.0, ox: -1.0, oy: 0.0, oz: -2.0, w: 1.0, h: 5.0, d: 4.0, mirror: false };
        push_box(&mut out, &left_ear, key, atlas, color, light, &left_ear_xf);
        push_box(&mut out, &right_ear, key, atlas, color, light, &right_ear_xf);
        continue;
    }
    let head = PartBox { u: 0.0, v: 0.0, ox: -4.0, oy: -8.0, oz: -4.0, w: 8.0, h: 8.0, d: 8.0, mirror: false };
    push_box(&mut out, &head, key, atlas, color, light, &xf);
    if key == "skull:player" {
        let hat = PartBox { u: 32.0, v: 0.0, ox: -4.25, oy: -8.25, oz: -4.25, w: 8.5, h: 8.5, d: 8.5, mirror: false };
        push_box(&mut out, &hat, key, atlas, color, light, &xf);
    }
    }
    out
}

/// Decorated pot side -> pattern atlas key derived from the block entity's sherd item.
fn pot_side_key(nbt: Option<&xycl_game::nbt::Nbt>, side: &str) -> String {
    use xycl_game::nbt::Nbt;
    let Some(Nbt::Compound(entries)) = nbt else { return "pot:side".to_string(); };
    let Some(Nbt::Compound(sherds)) = entries.iter().find(|(k, _)| k == "sherds").map(|(_, v)| v) else {
        return "pot:side".to_string();
    };
    let Some(Nbt::Compound(item)) = sherds.iter().find(|(k, _)| k == side).map(|(_, v)| v) else {
        return "pot:side".to_string();
    };
    let id = item.iter().find_map(|(k, v)| {
        if k == "item" || k == "id" {
            if let Nbt::String(s) = v { Some(s.as_str()) } else { None }
        } else {
            None
        }
    });
    let Some(id) = id else { return "pot:side".to_string(); };
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    match short.strip_suffix("_pottery_sherd") {
        Some(name) => format!("pot:{name}_pottery_pattern"),
        None => "pot:side".to_string(),
    }
}

/// Head/skull block name -> (atlas texture key, is wall variant).
fn skull_texture(block: &str) -> Option<(&'static str, bool)> {
    match block {
        "minecraft:skeleton_skull" => Some(("skull:skeleton", false)),
        "minecraft:skeleton_wall_skull" => Some(("skull:skeleton", true)),
        "minecraft:wither_skeleton_skull" => Some(("skull:wither_skeleton", false)),
        "minecraft:wither_skeleton_wall_skull" => Some(("skull:wither_skeleton", true)),
        "minecraft:zombie_head" => Some(("skull:zombie", false)),
        "minecraft:zombie_wall_head" => Some(("skull:zombie", true)),
        "minecraft:creeper_head" => Some(("skull:creeper", false)),
        "minecraft:creeper_wall_head" => Some(("skull:creeper", true)),
        "minecraft:player_head" => Some(("skull:player", false)),
        "minecraft:player_wall_head" => Some(("skull:player", true)),
        "minecraft:dragon_head" => Some(("skull:dragon", false)),
        "minecraft:dragon_wall_head" => Some(("skull:dragon", true)),
        "minecraft:piglin_head" => Some(("skull:piglin", false)),
        "minecraft:piglin_wall_head" => Some(("skull:piglin", true)),
        _ => None,
    }
}

fn push_face_quad(out: &mut Vec<Vertex>, pts: [[f32; 3]; 4], uvs: [[f32; 2]; 4], key: &str, atlas: &EntityAtlas,
                  color: [f32; 3], light: [f32; 2], xf: &dyn Fn([f32; 3]) -> [f32; 3]) {
    for idx in [[0usize, 1, 2], [0, 2, 3]] {
        for &i in &idx {
            out.push(Vertex { pos: xf(pts[i]), uv: atlas.skin_uv(key, uvs[i][0], uvs[i][1]), color, light });
        }
    }
}

fn push_box(out: &mut Vec<Vertex>, b: &PartBox, key: &str, atlas: &EntityAtlas,
            color: [f32; 3], light: [f32; 2], xf: &dyn Fn([f32; 3]) -> [f32; 3]) {
    push_box_masked(out, b, key, atlas, color, light, xf, 0);
}

/// Hidden face bits for `push_box_masked`.
const HIDE_POS_X: u8 = 1;
const HIDE_NEG_X: u8 = 2;

fn push_box_masked(out: &mut Vec<Vertex>, b: &PartBox, key: &str, atlas: &EntityAtlas,
                   color: [f32; 3], light: [f32; 2], xf: &dyn Fn([f32; 3]) -> [f32; 3], hide: u8) {
    let (x0, y0, z0) = (b.ox, b.oy, b.oz);
    let (x1, y1, z1) = (b.ox + b.w, b.oy + b.h, b.oz + b.d);
    let (w, h, d) = (b.w, b.h, b.d);
    let (ou, ov) = (b.u, b.v);
    let mir = |u: f32| if b.mirror { 2.0 * (ou + d + w) - u } else { u };
    // front (+Z)
    let (u, v) = (mir(ou + d), ov + d);
    push_face_quad(out, [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]],
        [[u, v], [mir(ou + d + w), v], [mir(ou + d + w), v + h], [u, v + h]], key, atlas, color, light, xf);
    // back (-Z)
    let (u, v) = (mir(ou + d + w + d), ov + d);
    push_face_quad(out, [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]],
        [[u, v], [mir(ou + d + w + d + w), v], [mir(ou + d + w + d + w), v + h], [u, v + h]], key, atlas, color, light, xf);
    // right (-X)
    if hide & HIDE_NEG_X == 0 {
        let (u, v) = (mir(ou), ov + d);
        push_face_quad(out, [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
            [[u, v], [mir(ou + d), v], [mir(ou + d), v + h], [u, v + h]], key, atlas, color, light, xf);
    }
    // left (+X)
    if hide & HIDE_POS_X == 0 {
        let (u, v) = (mir(ou + d + w), ov + d);
        push_face_quad(out, [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]],
            [[u, v], [mir(ou + d + w + d), v], [mir(ou + d + w + d), v + h], [u, v + h]], key, atlas, color, light, xf);
    }
    // top (+Y)
    let (u, v) = (mir(ou + d), ov);
    push_face_quad(out, [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        [[u, v], [mir(ou + d), v + d], [mir(ou + d + w), v + d], [mir(ou + d + w), v]], key, atlas, color, light, xf);
    // bottom (-Y)
    let (u, v) = (mir(ou + d + w), ov);
    push_face_quad(out, [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
        [[u, v], [mir(ou + d + w), v + d], [mir(ou + d + w + w), v + d], [mir(ou + d + w + w), v]], key, atlas, color, light, xf);
}

fn rotate_local(p: [f32; 3], rot: [f32; 3]) -> [f32; 3] {
    let (mut x, mut y, mut z) = (p[0], p[1], p[2]);
    // X
    let (s, c) = rot[0].sin_cos();
    let (ny, nz) = (y * c - z * s, y * s + z * c); y = ny; z = nz;
    // Y
    let (s, c) = rot[1].sin_cos();
    let (nx, nz) = (x * c - z * s, x * s + z * c); x = nx; z = nz;
    // Z
    let (s, c) = rot[2].sin_cos();
    let (nx, ny) = (x * c - y * s, x * s + y * c); x = nx; y = ny;
    [x, y, z]
}

type Mat3 = [[f32; 3]; 3];

fn mat_mul(a: Mat3, b: Mat3) -> Mat3 {
    let mut m = [[0.0f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            m[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    m
}

fn mat_vec(m: Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Rotation matrix matching `rotate_local` (X, then Y, then Z in model space).
fn rot_matrix(rot: [f32; 3]) -> Mat3 {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();
    [
        [cz * cy, -cz * sy * sx - sz * cx, -cz * sy * cx + sz * sx],
        [sz * cy, -sz * sy * sx + cz * cx, -sz * sy * cx - cz * sx],
        [sy, cy * sx, cy * cx],
    ]
}

fn euler_from_matrix(m: Mat3) -> [f32; 3] {
    let b = m[2][0].clamp(-1.0, 1.0).asin();
    let a = m[2][1].atan2(m[2][2]);
    let c = m[1][0].atan2(m[0][0]);
    [a, b, c]
}

/// Root pose from vanilla y-down model coordinates: pivot (van_x, 24 - van_y, -van_z).
fn root_pose(pivot_van: [f32; 3], rot_van: [f32; 3]) -> ([f32; 3], Mat3) {
    ([pivot_van[0], 24.0 - pivot_van[1], -pivot_van[2]], rot_matrix([rot_van[0], rot_van[1], -rot_van[2]]))
}

/// Child pose: rotate the vanilla offset by the parent's rotation and compose rotations.
fn child_pose(parent: ([f32; 3], Mat3), offset_van: [f32; 3], rot_van: [f32; 3]) -> ([f32; 3], Mat3) {
    let off = [offset_van[0], -offset_van[1], -offset_van[2]];
    let d = mat_vec(parent.1, off);
    let pivot = [parent.0[0] + d[0], parent.0[1] + d[1], parent.0[2] + d[2]];
    let rot = mat_mul(parent.1, rot_matrix([rot_van[0], rot_van[1], -rot_van[2]]));
    (pivot, rot)
}

/// Vanilla `addBox(bx, by, bz, w, h, d)` relative to a part pivot, in vanilla y-down coordinates.
fn vbox(u: f32, v: f32, bx_: f32, by: f32, bz: f32, w: f32, h: f32, d: f32) -> PartBox {
    bx(u, v, bx_, -(by + h), -(bz + d), w, h, d)
}
fn vboxm(u: f32, v: f32, bx_: f32, by: f32, bz: f32, w: f32, h: f32, d: f32) -> PartBox {
    PartBox { mirror: true, ..vbox(u, v, bx_, by, bz, w, h, d) }
}

fn posed_part(pose: ([f32; 3], Mat3), boxes: Vec<PartBox>, anim: Anim) -> Part {
    part_rot(pose.0, euler_from_matrix(pose.1), boxes, anim)
}

/// Rotation in JOML's right-handed convention (X, then Y, then Z applied as Rx*Ry*Rz).
fn rotate_joml(mut p: [f32; 3], angles: [f32; 3]) -> [f32; 3] {
    let (s, c) = angles[2].sin_cos();
    let (x, y) = (p[0] * c - p[1] * s, p[0] * s + p[1] * c);
    p = [x, y, p[2]];
    let (s, c) = angles[1].sin_cos();
    let (x, z) = (p[0] * c + p[2] * s, -p[0] * s + p[2] * c);
    p = [x, p[1], z];
    let (s, c) = angles[0].sin_cos();
    let (y, z) = (p[1] * c - p[2] * s, p[1] * s + p[2] * c);
    [p[0], y, z]
}

fn world_light(world: &World, pos: [f64; 3]) -> [f32; 2] {
    let (sl, bl) = world.light_at(pos[0].floor() as i32, (pos[1] + 1.0).floor() as i32, pos[2].floor() as i32);
    [sl as f32 / 15.0, bl as f32 / 15.0]
}

/// Build vertex data for all tracked entities. Kinds in `model_for` use textured box models
/// (walk cycle driven by horizontal speed, head turn/pitch applied); others use a
/// uuid-coloured 0.6x1.8 box.
pub fn build_entity_mesh(
    entities: &HashMap<i32, Entity>,
    kind_name: &dyn Fn(i32) -> Option<String>,
    atlas: &EntityAtlas,
    world: &World,
    time: f32,
) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(entities.len() * 216);
    for e in entities.values() {
        if e.shared_flags & 0x10 != 0 { continue; }
        let kind = kind_name(e.kind);
        // Dropped items are drawn as icon billboards by the engine, not as box models.
        if kind.as_deref() == Some("minecraft:item") { continue; }
        let key = kind.as_deref().filter(|k| atlas.has(k) && model_for(k).is_some());
        let light = world_light(world, e.pos);
        let (x, y, z) = (e.pos[0] as f32, e.pos[1] as f32, e.pos[2] as f32);
        let yaw = e.yaw.to_radians();
        let (c, s) = (yaw.cos(), yaw.sin());
        // Red hurt flash and sideways death fall (20 ticks).
        let flash = if e.hurt_ticks > 0 { 0.55 } else { 0.0 };
        let base_color: [f32; 3] = if e.shared_flags & 0x01 != 0 {
            [1.0, (0.72f32 - flash * 0.4).max(0.2), (0.42f32 - flash * 0.25).max(0.12)]
        } else {
            [1.0, 1.0 - flash, 1.0 - flash]
        };
        let tilt = if e.death_ticks > 0 {
            std::f32::consts::FRAC_PI_2 * (1.0 - e.death_ticks as f32 / 20.0)
        } else {
            0.0
        };
        let (ts, tc) = tilt.sin_cos();
        let tilt_xy = move |dx: f32, dy: f32| -> (f32, f32) {
            if tilt == 0.0 { (dx, dy) } else { (dx * tc - dy * ts, dx * ts + dy * tc) }
        };
        if let Some(key) = key {
            let speed = ((e.velocity[0] * e.velocity[0] + e.velocity[2] * e.velocity[2]) as f32).sqrt();
            let amp = (speed * 1.4).min(0.8);
            let walk = time * 7.0 * speed.max(0.15);
            let def = model_for(key).unwrap();
            let kind_key = kind.as_deref().unwrap_or("");
            let player = kind_key == "minecraft:player";
            let mut uv_key = if player {
                atlas.player_skin_key(e.uuid).unwrap_or(key)
            } else {
                key
            };
            let baby_sheep = if kind_key == "minecraft:sheep" && e.baby { Some(baby_sheep_parts()) } else { None };
            if baby_sheep.is_some() && atlas.has("sheep:baby") { uv_key = "sheep:baby"; }
            let slim_parts = if player && uv_key.starts_with("player_slim:") { Some(humanoid_parts_slim()) } else { None };
            let parts: &[Part] = if let Some(p) = &slim_parts {
                p
            } else if let Some(p) = &baby_sheep {
                p
            } else {
                &def.parts
            };
            let is_cube = matches!(kind_key, "minecraft:slime" | "minecraft:magma_cube");
            let model_scale = if is_cube {
                e.slime_size.unwrap_or(1).clamp(1, 127) as f32
            } else if e.baby && kind_key != "minecraft:sheep" {
                0.5
            } else {
                1.0
            };
            let draw_layer = |out: &mut Vec<Vertex>, parts: &[Part], uv_key: &str, color: [f32; 3], model_scale: f32| {
                for p in parts {
                    let mut rot = p.rot;
                    match p.anim {
                        Anim::None => {}
                        Anim::Head => {
                            rot[0] += e.pitch.to_radians();
                            rot[1] += (e.head_yaw - e.yaw).to_radians();
                        }
                        Anim::Limb { phase } => { rot[0] += (walk + phase).cos() * amp; }
                        Anim::Spider { side, phase } => {
                            rot[1] += side * (walk * 2.0 + phase).cos() * 0.25 * amp;
                            rot[2] += side * (walk * 2.0 + phase).sin().abs() * 0.35 * amp;
                        }
                    }
                    if e.swing_ticks > 0
                        && ((p.arm == 1 && !e.swing_offhand) || (p.arm == 2 && e.swing_offhand))
                    {
                        let p0 = 1.0 - e.swing_ticks as f32 / 6.0;
                        rot[0] -= (p0 * std::f32::consts::PI).sin() * 1.1;
                    }
                    let pivot = p.pivot;
                    let scale = p.scale;
                    let xf = |q: [f32; 3]| -> [f32; 3] {
                        let r = rotate_local(q, rot);
                        let px = (r[0] * scale + pivot[0]) * model_scale / 16.0;
                        let py = (r[1] * scale + pivot[1]) * model_scale / 16.0;
                        let pz = (r[2] * scale + pivot[2]) * model_scale / 16.0;
                        let dx = px * c - pz * s;
                        let dz = px * s + pz * c;
                        let (tx, ty) = tilt_xy(dx, py);
                        [x + tx, y + ty, z + dz]
                    };
                    for b in &p.boxes {
                        push_box(out, b, uv_key, atlas, color, light, &xf);
                    }
                }
            };
            draw_layer(&mut out, parts, uv_key, base_color, model_scale);
            if kind_key == "minecraft:sheep" {
                if let Some(wool) = e.sheep_wool {
                    if wool & 0x10 == 0 {
                        let dye = DYE_COLORS[(wool & 0x0F) as usize];
                        let color = [
                            dye[0] as f32 / 255.0 * base_color[0],
                            dye[1] as f32 / 255.0 * base_color[1],
                            dye[2] as f32 / 255.0 * base_color[2],
                        ];
                        if e.baby {
                            if atlas.has("sheep:wool_baby") {
                                if let Some(p) = &baby_sheep {
                                    draw_layer(&mut out, p, "sheep:wool_baby", color, 1.0);
                                }
                            }
                        } else if atlas.has("sheep:wool") {
                            let wool_parts = sheep_wool_parts();
                            draw_layer(&mut out, &wool_parts, "sheep:wool", color, 1.0);
                        }
                    }
                }
            }
        } else {
            let h = (e.uuid[0] as u32) << 16 | (e.uuid[1] as u32) << 8 | e.uuid[2] as u32;
            let color = [
                (0.35 + ((h >> 16) & 0xFF) as f32 / 255.0 * 0.6) * base_color[0],
                (0.35 + ((h >> 8) & 0xFF) as f32 / 255.0 * 0.6) * base_color[1],
                (0.35 + (h & 0xFF) as f32 / 255.0 * 0.6) * base_color[2],
            ];
            let uv = atlas.skin_uv("white", 32.0, 32.0);
            let (hw, ph) = (4.8f32, 28.8f32);
            let xf = |q: [f32; 3]| -> [f32; 3] {
                let (tx, ty) = tilt_xy(q[0] / 16.0, q[1] / 16.0);
                [x + tx, y + ty, z + q[2] / 16.0]
            };
            let faces: [[[f32; 3]; 4]; 6] = [
                [[-hw, 0.0, -hw], [-hw, 0.0, hw], [hw, 0.0, hw], [hw, 0.0, -hw]],
                [[-hw, ph, -hw], [hw, ph, -hw], [hw, ph, hw], [-hw, ph, hw]],
                [[-hw, 0.0, -hw], [hw, 0.0, -hw], [hw, ph, -hw], [-hw, ph, -hw]],
                [[-hw, 0.0, hw], [-hw, ph, hw], [hw, ph, hw], [hw, 0.0, hw]],
                [[-hw, 0.0, -hw], [-hw, ph, -hw], [-hw, ph, hw], [-hw, 0.0, hw]],
                [[hw, 0.0, -hw], [hw, 0.0, hw], [hw, ph, hw], [hw, ph, -hw]],
            ];
            for f in faces.iter() {
                for idx in [[0usize, 1, 2], [0, 2, 3]] {
                    for &i in &idx {
                        out.push(Vertex { pos: xf(f[i]), uv, color, light });
                    }
                }
            }
        }
    }
    out
}

pub struct BoatMeshState {
    pub position: [f64; 3],
    pub yaw: f32,
    pub wood: String,
    pub chest: bool,
    pub left_paddle: bool,
    pub right_paddle: bool,
}

pub fn build_boat_mesh(boats: &[BoatMeshState], atlas: &EntityAtlas, world: &World) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(boats.len() * 240);
    for boat in boats {
        let key = if boat.chest { format!("chest_boat:{}", boat.wood) } else { format!("boat:{}", boat.wood) };
        let light = world_light(world, boat.position);
        let color = [1.0, 1.0, 1.0];
        let (x, y, z) = (boat.position[0] as f32, boat.position[1] as f32, boat.position[2] as f32);
        let yaw = boat.yaw.to_radians();
        let (c, s) = (yaw.cos(), yaw.sin());
        let fallback = !atlas.has(&key);
        let uv_key = if fallback { "white".to_string() } else { key.clone() };
        let fallback_color = if fallback {
            match boat.wood.as_str() {
                "spruce" => [0.4, 0.28, 0.16],
                "birch" => [0.85, 0.8, 0.62],
                "jungle" => [0.62, 0.44, 0.28],
                "acacia" => [0.7, 0.4, 0.22],
                "dark_oak" => [0.25, 0.17, 0.08],
                "mangrove" => [0.47, 0.14, 0.12],
                "cherry" => [0.85, 0.58, 0.62],
                "bamboo" => [0.45, 0.65, 0.25],
                "pale_oak" => [0.78, 0.76, 0.7],
                "poplar" => [0.65, 0.62, 0.35],
                _ => [0.65, 0.5, 0.3],
            }
        } else {
            color
        };
        let xf = |q: [f32; 3]| -> [f32; 3] {
            let (px, py, pz) = (q[0] / 16.0, q[1] / 16.0, q[2] / 16.0);
            [x + px * c - pz * s, y + py, z + px * s + pz * c]
        };
        let boxes: [(f32, f32, f32, f32, f32, f32, f32, f32); 7] = [
            (0.0, 0.0, -14.0, 0.0, -10.0, 28.0, 3.0, 20.0),
            (0.0, 19.0, -14.0, 3.0, -11.0, 28.0, 6.0, 2.0),
            (0.0, 27.0, -14.0, 3.0, 9.0, 28.0, 6.0, 2.0),
            (0.0, 35.0, -15.0, 3.0, -10.0, 2.0, 6.0, 20.0),
            (0.0, 43.0, 13.0, 3.0, -10.0, 2.0, 6.0, 20.0),
            (62.0, 0.0, -12.0, 4.0, -5.0, 2.0, 2.0, 16.0),
            (62.0, 20.0, 10.0, 4.0, -5.0, 2.0, 2.0, 16.0),
        ];
        for (i, (u, v, ox, oy, oz, w, h, d)) in boxes.iter().enumerate() {
            if i >= 5 && ((i == 5 && !boat.left_paddle) || (i == 6 && !boat.right_paddle)) { continue; }
            let b = PartBox { u: *u, v: *v, ox: *ox, oy: *oy, oz: *oz, w: *w, h: *h, d: *d, mirror: false };
            push_box(&mut out, &b, &uv_key, atlas, fallback_color, light, &xf);
        }
        if boat.chest && !fallback {
            let bottom = PartBox { u: 0.0, v: 76.0, ox: -6.0, oy: 3.0, oz: -5.0, w: 12.0, h: 8.0, d: 11.0, mirror: false };
            let lid = PartBox { u: 0.0, v: 59.0, ox: -6.0, oy: 11.0, oz: -5.0, w: 12.0, h: 4.0, d: 11.0, mirror: false };
            push_box(&mut out, &bottom, &key, atlas, color, light, &xf);
            push_box(&mut out, &lid, &key, atlas, color, light, &xf);
        }
    }
    out
}

pub struct MinecartMeshState {
    pub position: [f64; 3],
    pub yaw: f32,
    pub kind: u8,
    pub fuel_on: bool,
}

pub fn build_minecart_mesh(carts: &[MinecartMeshState], atlas: &EntityAtlas, world: &World) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(carts.len() * 120);
    for cart in carts {
        let light = world_light(world, cart.position);
        let (x, y, z) = (cart.position[0] as f32, cart.position[1] as f32, cart.position[2] as f32);
        let yaw = cart.yaw.to_radians();
        let (c, s) = (yaw.cos(), yaw.sin());
        let xf = |q: [f32; 3]| -> [f32; 3] {
            let (px, py, pz) = (q[0] / 16.0, q[1] / 16.0, q[2] / 16.0);
            [x + px * c - pz * s, y + py, z + px * s + pz * c]
        };
        let body_key = if atlas.has("minecart") { "minecart" } else { "white" };
        let body_color = if atlas.has("minecart") { [1.0, 1.0, 1.0] } else { [0.55, 0.55, 0.58] };
        let body = PartBox { u: 0.0, v: 0.0, ox: -8.0, oy: 0.0, oz: -8.0, w: 16.0, h: 8.0, d: 16.0, mirror: false };
        push_box(&mut out, &body, body_key, atlas, body_color, light, &xf);
        let display = match cart.kind {
            1 => Some(([0.65, 0.42, 0.2], 5.0)),
            2 => Some(([0.4, 0.4, 0.42], 3.0)),
            3 => Some((if cart.fuel_on { [0.85, 0.4, 0.1] } else { [0.28, 0.28, 0.3] }, 6.0)),
            4 => Some(([0.75, 0.18, 0.15], 6.0)),
            _ => None,
        };
        if let Some((color, h)) = display {
            let b = PartBox { u: 0.0, v: 0.0, ox: -6.0, oy: 8.0, oz: -6.0, w: 12.0, h, d: 12.0, mirror: false };
            push_box(&mut out, &b, "white", atlas, color, light, &xf);
        }
    }
    out
}

pub struct ArmorStandMeshState {
    pub position: [f64; 3],
    pub yaw: f32,
    pub small: bool,
    pub show_arms: bool,
    pub no_base_plate: bool,
    pub marker: bool,
    pub invisible: bool,
}

pub fn build_armor_stand_mesh(stands: &[ArmorStandMeshState], atlas: &EntityAtlas, world: &World) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(stands.len() * 360);
    let Some(def) = model_for("minecraft:armor_stand") else { return out; };
    let textured = atlas.has("minecraft:armor_stand");
    let key = if textured { "minecraft:armor_stand" } else { "white" };
    let color = if textured { [1.0, 1.0, 1.0] } else { [0.8, 0.65, 0.45] };
    for stand in stands {
        if stand.marker || stand.invisible { continue; }
        let light = world_light(world, stand.position);
        let (x, y, z) = (stand.position[0] as f32, stand.position[1] as f32, stand.position[2] as f32);
        let scale = if stand.small { 0.5 } else { 1.0 };
        let yaw = stand.yaw.to_radians();
        let (c, s) = (yaw.cos(), yaw.sin());
        for (i, part) in def.parts.iter().enumerate() {
            if !stand.show_arms && (i == 2 || i == 3) { continue; }
            if stand.no_base_plate && i == 9 { continue; }
            let pivot = part.pivot;
            let part_scale = part.scale;
            let xf = |q: [f32; 3]| -> [f32; 3] {
                let r = rotate_local(q, part.rot);
                let px = (r[0] * part_scale + pivot[0]) * scale / 16.0;
                let py = (r[1] * part_scale + pivot[1]) * scale / 16.0;
                let pz = (r[2] * part_scale + pivot[2]) * scale / 16.0;
                [x + px * c - pz * s, y + py, z + px * s + pz * c]
            };
            for b in &part.boxes {
                push_box(&mut out, b, key, atlas, color, light, &xf);
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_cover_common_mobs() {
        for kind in ["minecraft:player", "minecraft:zombie", "minecraft:skeleton", "minecraft:creeper", "minecraft:pig", "minecraft:cow", "minecraft:sheep", "minecraft:chicken", "minecraft:spider"] {
            let def = model_for(kind).unwrap_or_else(|| panic!("missing model for {kind}"));
            assert!(!def.parts.is_empty());
        }
        for kind in ["minecraft:slime", "minecraft:magma_cube", "minecraft:ghast", "minecraft:villager"] {
            let def = model_for(kind).unwrap_or_else(|| panic!("missing model for {kind}"));
            assert!(!def.parts.is_empty());
        }
    }

    #[test]
    fn chest_block_entity_mesh_uses_chest_texture() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let chest = table.find_state("minecraft:chest", &[("facing", "north"), ("type", "single"), ("waterlogged", "false")]).expect("chest state");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        assert!(world.set_block_state(0, 0, 0, chest));
        assert_eq!(world.block_state(0, 0, 0), chest);
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4], cells: [("chest:normal".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect() };
        assert!(build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0).is_empty());
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:chest".into()))]));
        let closed = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        let opened = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 1.0);
        assert_eq!(closed.len(), 3 * 36);
        assert_eq!(opened.len(), closed.len());
        // Body vertices stay put, lid/lock vertices move when the lid opens.
        assert!(closed[..36].iter().zip(&opened[..36]).all(|(a, b)| a.pos == b.pos));
        assert!(closed[36..72].iter().zip(&opened[36..72]).any(|(a, b)| a.pos != b.pos));
    }

    #[test]
    fn conduit_mesh_switches_between_shell_and_active() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let conduit = table.find_state("minecraft:conduit", &[("waterlogged", "false")]).expect("conduit state");
        let prismarine = table.find_state("minecraft:prismarine", &[]).expect("prismarine state");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..24 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 24], block_light: vec![None; 24] });
        assert!(world.set_block_state(8, 0, 8, conduit));
        world.set_block_entity(8, 0, 8, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:conduit".into()))]));
        let mut cells = HashMap::new();
        for (i, key) in ["conduit:base", "conduit:cage", "conduit:wind", "conduit:eye_open", "conduit:eye_closed"].iter().enumerate() {
            cells.insert(key.to_string(), Cell { cx: i as u32 * 64, cy: 0, tw: 32, th: 16 });
        }
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 320, height: 64, pixels: vec![0; 320 * 64 * 4], cells };
        let inactive = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        assert_eq!(inactive.len(), 36);
        for dx in -2..=2 { for dy in -2..=2 {
            if dx == 0 && dy == 0 { continue; }
            assert!(world.set_block_state(8 + dx, dy, 8, prismarine));
        }}
        let active = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // Cage (36) + two wind cubes (72) + eye quad (6).
        assert_eq!(active.len(), 36 + 72 + 6);
    }

    #[test]
    fn double_chest_halves_hide_their_inner_face() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let left = table.find_state("minecraft:chest", &[("facing", "north"), ("type", "left"), ("waterlogged", "false")]).expect("left chest state");
        let right = table.find_state("minecraft:chest", &[("facing", "north"), ("type", "right"), ("waterlogged", "false")]).expect("right chest state");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        assert!(world.set_block_state(0, 0, 0, left));
        assert!(world.set_block_state(1, 0, 0, right));
        for x in [0, 1] {
            world.set_block_entity(x, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:chest".into()))]));
        }
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 128, height: 64, pixels: vec![0; 128 * 64 * 4], cells: [
            ("chest:normal_left".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
            ("chest:normal_right".to_string(), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
        ].into_iter().collect() };
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // Each half: body, lid, lock with the inner side face removed => 5 faces * 6 verts * 3 boxes.
        assert_eq!(verts.len(), 2 * 3 * 5 * 6);
        // The left half samples the left texture cell; the right half the right cell.
        assert!(verts.iter().any(|v| v.uv[0] < 0.5));
        assert!(verts.iter().any(|v| v.uv[0] >= 0.5));
    }

    #[test]
    fn shulker_box_mesh_opens_and_rotates_with_facing() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let up = table.find_state("minecraft:red_shulker_box", &[("facing", "up")]).expect("shulker up");
        let north = table.find_state("minecraft:red_shulker_box", &[("facing", "north")]).expect("shulker north");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        assert!(world.set_block_state(0, 0, 0, up));
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:red_shulker_box".into()))]));
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4], cells: [("shulker:red".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect() };
        let closed = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        let opened = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.8);
        assert_eq!(closed.len(), 2 * 36);
        assert_eq!(opened.len(), closed.len());
        // Base stays put; the lid moves up and rotates when opening.
        assert!(closed[..36].iter().zip(&opened[..36]).all(|(a, b)| a.pos == b.pos));
        assert!(closed[36..].iter().zip(&opened[36..]).any(|(a, b)| a.pos != b.pos));
        // Upright box base spans the block footprint 0..1 in x/z and y within 0..1.
        assert!(closed[..36].iter().all(|v| v.pos[1] >= -0.01 && v.pos[1] <= 1.01));
        // Facing north lays the box against the north side: lid (closed) should extend towards -Z.
        assert!(world.set_block_state(0, 0, 0, north));
        let laid = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        assert_eq!(laid.len(), 2 * 36);
        assert!(laid.iter().all(|v| v.pos[1] >= -0.01 && v.pos[1] <= 1.01 && v.pos[2] >= -0.01 && v.pos[2] <= 1.01));
        // Facing north: the base sits on the south half and the lid reaches over the north half.
        assert!(laid[..36].iter().all(|v| v.pos[2] >= 0.49));
        assert!(laid[36..].iter().all(|v| v.pos[2] <= 0.76));
    }

    #[test]
    fn skull_mesh_places_ground_and_wall_heads() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let ground = table.find_state("minecraft:skeleton_skull", &[("rotation", "0")]).expect("ground skull");
        let wall = table.find_state("minecraft:zombie_wall_head", &[("facing", "east")]).expect("wall head");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        assert!(world.set_block_state(0, 0, 0, ground));
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:skeleton_skull".into()))]));
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 128, height: 64, pixels: vec![0; 128 * 64 * 4], cells: [
            ("skull:skeleton".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
            ("skull:zombie".to_string(), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
        ].into_iter().collect() };
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        assert_eq!(verts.len(), 36);
        // Floor head at rotation 0 faces north: the 8x8x8 cube sits in the lower half-block
        // and its face (+Z model face mirrored to -Z) ends up at z=0.25.
        assert!(verts.iter().all(|v| v.pos[1] >= -0.01 && v.pos[1] <= 0.51));
        let min_z = verts.iter().map(|v| v.pos[2]).fold(f32::INFINITY, f32::min);
        let max_z = verts.iter().map(|v| v.pos[2]).fold(f32::NEG_INFINITY, f32::max);
        assert!((min_z - 0.25).abs() < 1e-4 && (max_z - 0.75).abs() < 1e-4);
        assert!(verts.iter().all(|v| v.pos[0] >= -0.01 && v.pos[0] <= 1.01));
        // Wall head facing east shifts to the east wall (x centre 0.25) at head height.
        assert!(world.set_block_state(0, 0, 0, wall));
        let wall_verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        assert_eq!(wall_verts.len(), 36);
        assert!(wall_verts.iter().all(|v| v.pos[0] >= -0.01 && v.pos[0] <= 0.51));
        assert!(wall_verts.iter().all(|v| v.pos[1] >= 0.24 && v.pos[1] <= 0.76));
    }

    #[test]
    fn dragon_and_piglin_skulls_render_all_parts() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 128, height: 64, pixels: vec![0; 128 * 64 * 4], cells: [
            ("skull:dragon".to_string(), Cell { cx: 0, cy: 0, tw: 256, th: 256 }),
            ("skull:piglin".to_string(), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
        ].into_iter().collect() };
        let dragon = table.find_state("minecraft:dragon_head", &[]).expect("dragon head");
        assert!(world.set_block_state(0, 0, 0, dragon));
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:dragon_head".into()))]));
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // Head, upper lip, two scales, two nostrils and the jaw.
        assert_eq!(verts.len(), 7 * 36);
        let piglin = table.find_state("minecraft:piglin_head", &[]).expect("piglin head");
        assert!(world.set_block_state(0, 0, 0, piglin));
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:piglin_head".into()))]));
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // Head + snout + two tusks + two ears.
        assert_eq!(verts.len(), 6 * 36);
    }

    #[test]
    fn decorated_pot_mesh_places_neck_planes_and_sherd_sides() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        let pot = table.find_state("minecraft:decorated_pot", &[("facing", "south"), ("waterlogged", "false"), ("cracked", "false")]).expect("pot");
        assert!(world.set_block_state(0, 0, 0, pot));
        let sherd = |name: &str| xycl_game::nbt::Nbt::Compound(vec![("item".into(), xycl_game::nbt::Nbt::String(format!("minecraft:{name}_pottery_sherd")))]);
        let sherds = xycl_game::nbt::Nbt::Compound(vec![("front".into(), sherd("heart")), ("left".into(), sherd("angler"))]);
        world.set_block_entity(0, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:decorated_pot".into())), ("sherds".into(), sherds)]));
        let mut cells = [
            ("pot:base".to_string(), Cell { cx: 0, cy: 0, tw: 32, th: 32 }),
            ("pot:side".to_string(), Cell { cx: 64, cy: 0, tw: 16, th: 16 }),
            ("pot:heart_pottery_pattern".to_string(), Cell { cx: 0, cy: 64, tw: 16, th: 16 }),
            ("pot:angler_pottery_pattern".to_string(), Cell { cx: 64, cy: 64, tw: 16, th: 16 }),
        ].into_iter().collect::<HashMap<_, _>>();
        cells.insert("pot:heart_pottery_pattern".to_string(), Cell { cx: 0, cy: 64, tw: 16, th: 16 });
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 128, height: 128, pixels: vec![0; 128 * 128 * 4], cells };
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // 2 neck boxes (72) + top/bottom planes (12) + 4 side planes (24).
        assert_eq!(verts.len(), 108);
        // Body planes span 0..16px; the neck reaches 20px (1.25 blocks), matching the vanilla model.
        assert!(verts.iter().all(|v| v.pos[1] >= -0.01 && v.pos[1] <= 1.26));
        assert!(verts.iter().any(|v| v.uv[1] >= 64.0 / 128.0 && v.uv[1] <= 128.0 / 128.0));
    }

    #[test]
    fn player_skin_cells_convert_legacy_and_override_humanoid_texture() {
        let mut rgba = vec![0u8; 64 * 32 * 4];
        for px in rgba.chunks_mut(4) { px[3] = 255; }
        let idx = (20 * 64 + 0) * 4;
        rgba[idx..idx + 4].copy_from_slice(&[255, 0, 0, 255]);
        let mut atlas = EntityAtlas {
            player_skins: HashMap::new(),
            next_cell: 1,
            width: 128, height: 64, pixels: vec![0; 128 * 64 * 4],
            cells: [
                ("minecraft:player".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
                ("white".to_string(), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
            ].into_iter().collect(),
        };
        let uuid = [7u8; 16];
        assert!(atlas.add_player_skin(uuid, 64, 32, &rgba, false));
        assert!(!atlas.add_player_skin(uuid, 64, 32, &rgba, false));
        let key = atlas.player_skin_key(uuid).unwrap().to_string();
        // Legacy right-leg pixel (0,20) is mirrored into the left leg region (cell column 64 + 31, row 52).
        assert_eq!(&atlas.pixels[(52 * 128 + 95) * 4..][..4], &[255, 0, 0, 255]);
        assert_ne!(atlas.skin_uv(&key, 8.0, 8.0), atlas.skin_uv("minecraft:player", 8.0, 8.0));
        let mut entities = HashMap::new();
        entities.insert(1, Entity { id: 1, uuid, kind: 0, pos: [0.5, 64.0, 0.5], goal_pos: [0.5, 64.0, 0.5], velocity: [0.0; 3], yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
        let verts = build_entity_mesh(&entities, &|_| Some("minecraft:player".to_string()), &atlas, &World::default(), 0.0);
        assert!(!verts.is_empty());
        assert!(verts.iter().all(|v| v.uv[0] >= 64.0 / 128.0 && v.uv[0] <= 128.0 / 128.0), "all player vertices sample the skin cell");
        // Slim model: arms are 3px wide so the body is 1px narrower on each outer side.
        let mut slim_atlas = EntityAtlas {
            player_skins: HashMap::new(),
            next_cell: 1,
            width: 128, height: 64, pixels: vec![0; 128 * 64 * 4],
            cells: [
                ("minecraft:player".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
                ("white".to_string(), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
            ].into_iter().collect(),
        };
        let slim_uuid = [8u8; 16];
        assert!(slim_atlas.add_player_skin(slim_uuid, 64, 64, &vec![255u8; 64 * 64 * 4], true));
        assert!(slim_atlas.player_skin_key(slim_uuid).unwrap().starts_with("player_slim:"));
        let mut slim_entities = HashMap::new();
        slim_entities.insert(1, Entity { id: 1, uuid: slim_uuid, kind: 0, pos: [0.5, 64.0, 0.5], goal_pos: [0.5, 64.0, 0.5], velocity: [0.0; 3], yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
        let slim_verts = build_entity_mesh(&slim_entities, &|_| Some("minecraft:player".to_string()), &slim_atlas, &World::default(), 0.0);
        let span = |vs: &[Vertex]| -> f32 { vs.iter().map(|v| v.pos[0]).fold(0.0f32, f32::max) - vs.iter().map(|v| v.pos[0]).fold(1.0f32, f32::min) };
        assert!(span(&slim_verts) < span(&verts), "slim arms are narrower than wide arms");
    }
    #[test]
    fn skin_uv_scales_by_source_texture_size() {
        let atlas = EntityAtlas {
                player_skins: HashMap::new(),
                next_cell: 0,
            width: 64, height: 64, pixels: vec![0; 64 * 64 * 4],
            cells: [
                ("minecraft:creeper".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 32 }),
                ("white".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
            ].into_iter().collect(),
        };
        let a = atlas.skin_uv("minecraft:creeper", 8.0, 8.0);
        assert!((a[0] - 8.0 / 64.0).abs() < 1e-6);
        assert!((a[1] - 16.0 / 64.0).abs() < 1e-6);
    }

    #[test]
    fn build_entity_mesh_produces_faces() {
        let mut entities = HashMap::new();
        entities.insert(1, Entity { id: 1, uuid: [1; 16], kind: 0, pos: [0.5, 64.0, 0.5], goal_pos: [0.5, 64.0, 0.5], velocity: [0.0; 3], yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
        let world = World::default();
        let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4], cells: [("minecraft:zombie".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect() };
        let verts = build_entity_mesh(&entities, &|_| Some("minecraft:zombie".to_string()), &atlas, &world, 0.0);
        let boxes: usize = humanoid_parts().iter().map(|p| p.boxes.len()).sum();
        assert_eq!(verts.len(), boxes * 36);
    }

    #[test]
    fn enderman_bee_wolf_and_fox_models_build() {
        for (kind, boxes) in [("minecraft:enderman", 7), ("minecraft:bee", 9), ("minecraft:wolf", 11), ("minecraft:fox", 10), ("minecraft:endermite", 4), ("minecraft:silverfish", 10), ("minecraft:bat", 9), ("minecraft:vex", 7), ("minecraft:piglin", 11), ("minecraft:pillager", 12), ("minecraft:blaze", 13), ("minecraft:guardian", 22), ("minecraft:elder_guardian", 22), ("minecraft:zombified_piglin", 11), ("minecraft:piglin_brute", 11), ("minecraft:witch", 11), ("minecraft:shulker", 3), ("minecraft:allay", 7), ("minecraft:axolotl", 11), ("minecraft:goat", 12), ("minecraft:panda", 9), ("minecraft:polar_bear", 10), ("minecraft:camel", 12), ("minecraft:armor_stand", 10), ("minecraft:strider", 9), ("minecraft:warden", 10), ("minecraft:breeze", 5), ("minecraft:ravager", 12), ("minecraft:rabbit", 9), ("minecraft:dolphin", 8), ("minecraft:hoglin", 11), ("minecraft:zoglin", 11), ("minecraft:phantom", 8), ("minecraft:cod", 7), ("minecraft:salmon", 8), ("minecraft:turtle", 8), ("minecraft:frog", 14), ("minecraft:tadpole", 2), ("minecraft:pufferfish", 11), ("minecraft:tropical_fish", 6), ("minecraft:cat", 11), ("minecraft:llama", 9), ("minecraft:sniffer", 12), ("minecraft:horse", 12), ("minecraft:donkey", 12), ("minecraft:mule", 12), ("minecraft:parrot", 11), ("minecraft:armadillo", 10), ("minecraft:glow_squid", 9), ("minecraft:skeleton_horse", 12), ("minecraft:zombie_horse", 12), ("minecraft:trader_llama", 9), ("minecraft:wandering_trader", 11), ("minecraft:ocelot", 11)] {
            let def = model_for(kind).unwrap_or_else(|| panic!("no model for {kind}"));
            let count: usize = def.parts.iter().map(|p| p.boxes.len()).sum();
            assert_eq!(count, boxes, "{kind} box count");
            let atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4], cells: [(kind.to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect() };
            let mut entities = HashMap::new();
            entities.insert(1, Entity { id: 1, uuid: [1; 16], kind: 0, pos: [0.5, 64.0, 0.5], goal_pos: [0.5, 64.0, 0.5], velocity: [0.0; 3], yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
            let verts = build_entity_mesh(&entities, &|_| Some(kind.to_string()), &atlas, &World::default(), 0.0);
            assert_eq!(verts.len(), boxes * 36, "{kind} verts");
        }
    }

    #[test]
    fn single_player_spawn_lists_all_have_models() {
        for name in xycl_game::mobs::MOB_IDS.iter().chain(xycl_game::mobs::HOSTILE_IDS.iter()) {
            let def = model_for(name).unwrap_or_else(|| panic!("no model for {name}"));
            let count: usize = def.parts.iter().map(|p| p.boxes.len()).sum();
            assert!(count > 0, "{name} has no boxes");
        }
    }

    #[test]
    fn banner_layers_compose_colors_and_patterns() {
        let white = vec![236u8; 64 * 64 * 3];
        let mut base = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..64 * 64 { base.extend_from_slice(&[236, 236, 236, 255]); }
        let mut pattern = vec![0u8; 64 * 64 * 4];
        for i in 0..64 { pattern[(i * 64 + 5) * 4..(i * 64 + 5) * 4 + 4].copy_from_slice(&[255, 255, 255, 255]); }
        let banner = BannerAtlas { base: base.clone(), patterns: [("border".to_string(), pattern)].into_iter().collect() };
        let mut atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4], cells: [(String::from("banner:base"), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect() };
        assert!(atlas.ensure_banner("banner:0:border-14", &banner, 0, &[("border".to_string(), 14)]));
        assert!(!atlas.ensure_banner("banner:0:border-14", &banner, 0, &[("border".to_string(), 14)]));
        let px = |o: &EntityAtlas, x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4; [o.pixels[i], o.pixels[i + 1], o.pixels[i + 2], o.pixels[i + 3]]
        };
        // Plain area is white base color; the pattern column is tinted red.
        let plain = px(&atlas, 2, 2);
        assert!(plain[0] > 200 && plain[1] > 200 && plain[2] > 200 && plain[3] == 255);
        let striped = px(&atlas, 5, 2);
        assert!(striped[0] > 150 && striped[1] < 60 && striped[2] < 60, "striped={striped:?} white={white:?}");
    }

    #[test]
    fn banner_mesh_has_pole_bar_and_flag() {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = crate::blockstate::BlockStateTable::load();
        let standing = table.find_state("minecraft:red_banner", &[("rotation", "8")]).expect("banner state");
        let wall = table.find_state("minecraft:red_wall_banner", &[("facing", "north")]).expect("wall banner state");
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        assert!(world.set_block_state(0, 0, 0, standing));
        assert!(world.set_block_state(1, 0, 0, wall));
        let nbt = xycl_game::nbt::Nbt::Compound(vec![
            ("id".into(), xycl_game::nbt::Nbt::String("minecraft:red_banner".into())),
            ("patterns".into(), xycl_game::nbt::Nbt::List(vec![xycl_game::nbt::Nbt::Compound(vec![
                ("pattern".into(), xycl_game::nbt::Nbt::String("minecraft:skull".into())),
                ("color".into(), xycl_game::nbt::Nbt::Int(15)),
            ])])),
        ]);
        world.set_block_entity(0, 0, 0, 0, nbt);
        world.set_block_entity(1, 0, 0, 0, xycl_game::nbt::Nbt::Compound(vec![("id".into(), xycl_game::nbt::Nbt::String("minecraft:red_wall_banner".into()))]));
        let mut pixels = vec![0u8; 256 * 64 * 4];
        for i in 0..64 * 64 { pixels[i * 4..i * 4 + 4].copy_from_slice(&[255, 255, 255, 255]); }
        let mut banner = BannerAtlas { base: pixels.clone(), patterns: HashMap::new() };
        let mut white = vec![0u8; 64 * 64 * 4];
        for i in 0..64 * 64 { white[i * 4 + 3] = 255; }
        banner.patterns.insert("skull".to_string(), white);
        let mut atlas = EntityAtlas { player_skins: HashMap::new(), next_cell: 1, width: 256, height: 64, pixels, cells: [
            (String::from("banner:base"), Cell { cx: 0, cy: 0, tw: 64, th: 64 }),
            (String::from("banner:1"), Cell { cx: 64, cy: 0, tw: 64, th: 64 }),
        ].into_iter().collect() };
        assert!(prepare_banners(&world, &mut atlas, &banner, table));
        let verts = build_block_entity_mesh(&world, &atlas, table, &|_, _, _| 0.0);
        // Standing: pole + bar + flag; wall: bar + flag.
        assert_eq!(verts.len(), (3 + 2) * 36);
    }

    #[test]
    fn sheep_wool_and_baby_slime_variants_build_expected_meshes() {
        let cell = |key: &str, i: u32| (key.to_string(), Cell { cx: i * 64, cy: 0, tw: 64, th: 64 });
        let atlas = EntityAtlas {
            player_skins: HashMap::new(),
            next_cell: 6,
            width: 6 * 64,
            height: 64,
            pixels: vec![0; 6 * 64 * 64 * 4],
            cells: [
                cell("minecraft:sheep", 0),
                cell("sheep:baby", 1),
                cell("sheep:wool", 2),
                cell("sheep:wool_baby", 3),
                cell("minecraft:slime", 4),
                cell("minecraft:zombie", 5),
            ].into_iter().collect(),
        };
        let build = |kind: &str, baby: bool, wool: Option<u8>, size: Option<i32>| -> Vec<Vertex> {
            let mut entities = HashMap::new();
            entities.insert(1, Entity {
                id: 1, uuid: [1; 16], kind: 0, pos: [0.5, 64.0, 0.5],
                baby, sheep_wool: wool, slime_size: size, ..Default::default()
            });
            let kind = kind.to_string();
            build_entity_mesh(&entities, &|_| Some(kind.clone()), &atlas, &World::default(), 0.0)
        };
        let no_wool = build("minecraft:sheep", false, None, None);
        assert_eq!(no_wool.len(), 6 * 36);
        let blue_wool = build("minecraft:sheep", false, Some(11), None);
        assert_eq!(blue_wool.len(), 12 * 36, "adult sheep adds the wool layer");
        assert!(blue_wool.iter().any(|v| v.uv[0] >= 2.0 / 6.0 && v.uv[0] < 3.0 / 6.0), "wool samples sheep:wool");
        let sheared = build("minecraft:sheep", false, Some(0x10), None);
        assert_eq!(sheared.len(), 6 * 36, "sheared sheep skips the wool layer");
        let baby = build("minecraft:sheep", true, None, None);
        assert_eq!(baby.len(), 6 * 36);
        assert!(baby.iter().all(|v| v.uv[0] >= 1.0 / 6.0 && v.uv[0] <= 2.0 / 6.0), "baby sheep samples sheep:baby");
        let baby_red = build("minecraft:sheep", true, Some(14), None);
        assert_eq!(baby_red.len(), 12 * 36);
        let wool_verts: Vec<&Vertex> = baby_red.iter().filter(|v| v.uv[0] >= 3.0 / 6.0 && v.uv[0] <= 4.0 / 6.0).collect();
        assert!(!wool_verts.is_empty(), "baby wool samples sheep:wool_baby");
        for v in wool_verts {
            assert!((v.color[0] - 176.0 / 255.0).abs() < 1e-3 && (v.color[1] - 46.0 / 255.0).abs() < 1e-3, "red wool tint, got {:?}", v.color);
        }
        let span_y = |verts: &[Vertex]| -> f32 {
            let hi = verts.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
            let lo = verts.iter().map(|v| v.pos[1]).fold(f32::MAX, f32::min);
            hi - lo
        };
        let small = build("minecraft:slime", false, None, None);
        let big = build("minecraft:slime", false, None, Some(3));
        assert_eq!(small.len(), 4 * 36);
        assert_eq!(big.len(), small.len());
        let (s, b) = (span_y(&small), span_y(&big));
        assert!((b / s - 3.0).abs() < 1e-3, "slime size scales the mesh: {s} -> {b}");
        assert!(small.iter().all(|v| v.uv[0] >= 4.0 / 6.0 && v.uv[0] <= 5.0 / 6.0), "slime samples its own cell");
        let adult = build("minecraft:zombie", false, None, None);
        let child = build("minecraft:zombie", true, None, None);
        assert_eq!(adult.len(), child.len());
        assert!((span_y(&child) / span_y(&adult) - 0.5).abs() < 1e-3, "generic baby mobs render at half scale");
    }

    #[test]
    fn armor_stand_mesh_respects_arms_base_plate_small_and_hidden_states() {
        let atlas = EntityAtlas {
            player_skins: HashMap::new(), next_cell: 0, width: 64, height: 64, pixels: vec![0; 64 * 64 * 4],
            cells: [("minecraft:armor_stand".to_string(), Cell { cx: 0, cy: 0, tw: 64, th: 64 })].into_iter().collect(),
        };
        let make = |small: bool, show_arms: bool, no_base_plate: bool, marker: bool, invisible: bool| ArmorStandMeshState {
            position: [0.0, 0.0, 0.0], yaw: 0.0, small, show_arms, no_base_plate, marker, invisible,
        };
        let full = build_armor_stand_mesh(&[make(false, true, false, false, false)], &atlas, &World::default());
        assert_eq!(full.len(), 10 * 36);
        let no_arms = build_armor_stand_mesh(&[make(false, false, false, false, false)], &atlas, &World::default());
        assert_eq!(no_arms.len(), 8 * 36);
        let no_plate = build_armor_stand_mesh(&[make(false, true, true, false, false)], &atlas, &World::default());
        assert_eq!(no_plate.len(), 9 * 36);
        let small = build_armor_stand_mesh(&[make(true, true, false, false, false)], &atlas, &World::default());
        assert_eq!(small.len(), full.len());
        let top = |v: &[Vertex]| v.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
        assert!((top(&small) / top(&full) - 0.5).abs() < 1e-3);
        assert!(build_armor_stand_mesh(&[make(false, true, false, true, false)], &atlas, &World::default()).is_empty());
        assert!(build_armor_stand_mesh(&[make(false, true, false, false, true)], &atlas, &World::default()).is_empty());
    }
}
