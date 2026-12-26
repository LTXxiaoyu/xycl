//! Single-player filled maps and cartography table state.
//!
//! Mirrors the 26.4 `MapItem.update` colour pass in a simplified form: one pixel strip
//! every tick (`imgX & 0xF == step & 0xF`), top-down surface scan, MapColor base ids and
//! brightness packed as `(id << 2) | brightness`, player marker decorations and the
//! create-fresh / scale / lock helpers used by empty maps and the cartography table.

use serde::{Deserialize, Serialize};
use xycl_game::map::{MapDecoration, TrackedMap, MAP_SIZE};
use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

pub const MAP_PIXELS: usize = MAP_SIZE * MAP_SIZE;
pub const WORLD_MIN_Y: i32 = -64;
pub const WORLD_MAX_Y: i32 = 319;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMapDecoration {
    #[serde(rename = "type")]
    pub type_id: i32,
    pub x: i8,
    pub y: i8,
    pub rotation: i8,
}

impl LocalMapDecoration {
    fn tracked(&self) -> MapDecoration {
        MapDecoration { type_id: self.type_id, x: self.x, y: self.y, rotation: self.rotation, name: None }
    }
}

/// Saved state of one map id; colours are row-major packed bytes (x + y * 128).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMap {
    pub id: i32,
    pub scale: i8,
    pub locked: bool,
    pub center_x: i32,
    pub center_z: i32,
    #[serde(default)]
    pub colors: Vec<u8>,
    #[serde(default)]
    pub decorations: Vec<LocalMapDecoration>,
    /// Per-map sample step; increments every held-map tick to pick the next pixel strip.
    #[serde(default)]
    pub step: u32,
}

pub fn next_map_id(maps: &[LocalMap]) -> i32 {
    maps.iter().map(|m| m.id).max().map(|m| m + 1).unwrap_or(0)
}

fn normalize_scale(scale: i8) -> i8 { scale.clamp(0, 4) }

impl LocalMap {
    /// Fresh map covering `origin` with the vanilla area alignment (`createFresh`).
    pub fn fresh(id: i32, origin_x: i32, origin_z: i32, scale: i8) -> Self {
        let scale = normalize_scale(scale);
        let size = 128i32 << scale;
        let area_x = (origin_x + 64).div_euclid(size);
        let area_z = (origin_z + 64).div_euclid(size);
        LocalMap {
            id,
            scale,
            locked: false,
            center_x: area_x * size + size / 2 - 64,
            center_z: area_z * size + size / 2 - 64,
            colors: vec![0; MAP_PIXELS],
            decorations: Vec::new(),
            step: 0,
        }
    }

    /// A locked copy at a fresh id: keeps centre, scale, colours and decorations.
    pub fn locked_copy(&self, id: i32) -> Self {
        let mut copy = self.clone();
        copy.id = id;
        copy.locked = true;
        copy.step = 0;
        copy
    }

    /// A blank map one scale step coarser at a fresh id (`MapItemSavedData.scaled`).
    pub fn scaled_copy(&self, id: i32) -> Self {
        Self::fresh(id, self.center_x, self.center_z, self.scale + 1)
    }

    pub fn tracked(&self) -> TrackedMap {
        let mut colors = self.colors.clone();
        colors.resize(MAP_PIXELS, 0);
        TrackedMap {
            scale: self.scale,
            locked: self.locked,
            decorations: self.decorations.iter().map(LocalMapDecoration::tracked).collect(),
            colors,
        }
    }

    /// Tick a held map: the player marker moves even when locked, colour sampling only when
    /// unlocked. One pixel strip is sampled per call (16 calls cover the whole map).
    pub fn update(&mut self, world: &World, table: &BlockStateTable, player_x: f64, player_z: f64, yaw: f32, unlimited_tracking: bool) {
        let scale = 1i32 << self.scale.clamp(0, 4);
        let radius = 128 / scale;
        let player_img_x = ((player_x - self.center_x as f64).floor() as i32) / scale + 64;
        let player_img_y = ((player_z - self.center_z as f64).floor() as i32) / scale + 64;
        self.update_player_marker(player_x, player_z, yaw, unlimited_tracking);
        if self.locked { return; }
        if self.colors.len() != MAP_PIXELS { self.colors = vec![0; MAP_PIXELS]; }
        self.step = self.step.wrapping_add(1);
        for img_x in (player_img_x - radius + 1)..(player_img_x + radius) {
            if (img_x & 0xF) != (self.step as i32 & 0xF) { continue; }
            if img_x < 0 || img_x >= MAP_SIZE as i32 { continue; }
            let mut previous_avg = 0.0f64;
            for img_y in (player_img_y - radius - 1)..(player_img_y + radius) {
                if img_y < -1 || img_y >= MAP_SIZE as i32 { continue; }
                let dist2 = (img_x - player_img_x).pow(2) + (img_y - player_img_y).pow(2);
                let dither_black = dist2 > (radius - 2) * (radius - 2);
                let min_x = (self.center_x / scale + img_x - 64) * scale;
                let min_z = (self.center_z / scale + img_y - 64) * scale;
                let Some(pixel) = sample_pixel(world, table, min_x, min_z, scale) else { continue; };
                let parity = ((img_x + img_y) & 1) as f64;
                let brightness = if pixel.color == 12 {
                    let depth = pixel.water_depth / (scale * scale);
                    let diff = depth as f64 * 0.1 + parity * 0.2;
                    if diff < 0.5 { 2 } else if diff > 0.9 { 0 } else { 1 }
                } else {
                    let diff = (pixel.average_height - previous_avg) * 4.0 / (scale as f64 + 4.0) + (parity - 0.5) * 0.4;
                    if diff > 0.6 { 2 } else if diff < -0.6 { 0 } else { 1 }
                };
                previous_avg = pixel.average_height;
                if img_y < 0 || dist2 >= radius * radius || (dither_black && ((img_x + img_y) & 1) == 0) { continue; }
                self.colors[(img_x + img_y * 128) as usize] = (pixel.color << 2) | brightness;
            }
        }
    }

    fn update_player_marker(&mut self, player_x: f64, player_z: f64, yaw: f32, unlimited_tracking: bool) {
        let scaling = 1i32 << self.scale.clamp(0, 4);
        let dx = (player_x - self.center_x as f64) as f32 / scaling as f32;
        let dz = (player_z - self.center_z as f64) as f32 / scaling as f32;
        self.decorations.retain(|d| !matches!(d.type_id, 0 | 6 | 7));
        let type_id = if dx >= -63.0 && dx <= 63.0 && dz >= -63.0 && dz <= 63.0 {
            0
        } else if dx.abs() < 320.0 && dz.abs() < 320.0 {
            6
        } else if unlimited_tracking {
            7
        } else {
            return;
        };
        let rotation = decoration_rotation(yaw);
        self.decorations.push(LocalMapDecoration { type_id, x: clamp_map_coordinate(dx), y: clamp_map_coordinate(dz), rotation });
    }
}

/// Result of sampling one map pixel (scale x scale block columns).
struct PixelSample {
    color: u8,
    water_depth: i32,
    average_height: f64,
}

fn sample_pixel(world: &World, table: &BlockStateTable, min_x: i32, min_z: i32, scale: i32) -> Option<PixelSample> {
    let mut counts = [0i32; 62];
    let mut water_depth = 0i32;
    let mut height_sum = 0.0f64;
    for dx in 0..scale {
        for dz in 0..scale {
            let x = min_x + dx;
            let z = min_z + dz;
            if world.get(x >> 4, z >> 4).is_none() { return None; }
            let mut column_y = WORLD_MIN_Y;
            let mut base = 11u8;
            for y in (WORLD_MIN_Y..=WORLD_MAX_Y).rev() {
                let name = table.block_name(world.block_state(x, y, z)).unwrap_or("minecraft:air");
                if let Some(color) = block_map_color(name) {
                    column_y = y;
                    base = color;
                    break;
                }
            }
            if base == 12 {
                let mut depth = 1;
                let mut y = column_y - 1;
                while y >= WORLD_MIN_Y {
                    let name = table.block_name(world.block_state(x, y, z)).unwrap_or("minecraft:air");
                    if name == "minecraft:water" || name == "minecraft:lava" { depth += 1; y -= 1; } else { break; }
                }
                water_depth += depth;
            }
            height_sum += column_y as f64;
            counts[base as usize] += 1;
        }
    }
    let mut color = 0u8;
    let mut best = 0i32;
    for (id, count) in counts.iter().enumerate() {
        if *count > best { best = *count; color = id as u8; }
    }
    Some(PixelSample { color, water_depth, average_height: height_sum / (scale * scale) as f64 })
}

fn decoration_rotation(yaw: f32) -> i8 {
    let adjusted = if yaw < 0.0 { yaw - 8.0 } else { yaw + 8.0 };
    (adjusted * 16.0 / 360.0) as i8
}

fn clamp_map_coordinate(delta: f32) -> i8 {
    if delta <= -63.0 { -128 } else if delta >= 63.0 { 127 } else { (delta * 2.0 + 0.5) as i8 }
}

const DYE_PREFIXES: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];

fn dye_color(name: &str) -> Option<u8> {
    for (index, prefix) in DYE_PREFIXES.iter().enumerate() {
        if !name.starts_with(&format!("{prefix}_")) { continue; }
        let suffix = &name[prefix.len() + 1..];
        let terracotta = suffix == "terracotta" || suffix == "glazed_terracotta";
        let dyed = matches!(suffix, "wool" | "carpet" | "concrete" | "concrete_powder" | "stained_glass" | "stained_glass_pane" | "candle" | "shulker_box" | "banner" | "bed");
        if terracotta { return Some(36 + index as u8); }
        if dyed { return Some(if index == 0 { 8 } else { 14 + index as u8 }); }
    }
    None
}

fn wood_type(name: &str) -> bool {
    const WOODS: [&str; 12] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo", "crimson", "warped"];
    let Some((prefix, _)) = name.split_once('_') else { return name == "bamboo"; };
    if !WOODS.contains(&prefix) || prefix == "crimson" || prefix == "warped" { return false; }
    name.contains("planks") || name.ends_with("log") || name.ends_with("wood") || name.ends_with("stem") || name.ends_with("hyphae") || name.ends_with("fence") || name.ends_with("fence_gate") || name.ends_with("door") || name.ends_with("trapdoor") || name.ends_with("slab") || name.ends_with("stairs") || name.ends_with("pressure_plate") || name.ends_with("button") || name.ends_with("sign") || name.ends_with("hanging_sign") || name.ends_with("mosaic") || name.ends_with("shelf")
}

/// MapColor base id (0..=61) for a block name, or `None` when the block does not colour
/// the map (air, glass, and blocks with `MapColor.NONE`).
pub fn block_map_color(name: &str) -> Option<u8> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    if let Some(color) = dye_color(n) { return Some(color); }
    if n.contains("deepslate") { return Some(59); }
    if n.contains("terracotta") && !n.contains("glazed") { return Some(36); }
    if n.contains("_ore") { return Some(11); }
    if n.ends_with("_leaves") { return Some(7); }
    if n.starts_with("crimson_") { return Some(if n.ends_with("hyphae") { 54 } else { 52 }); }
    if n.starts_with("warped_") { return Some(if n.ends_with("hyphae") { 58 } else { 55 }); }
    if wood_type(n) { return Some(13); }
    let color = match n {
        "grass_block" => 1,
        "sand" | "red_sand" | "suspicious_sand" | "sandstone" | "cut_sandstone" | "chiseled_sandstone" | "smooth_sandstone" | "red_sandstone" | "cut_red_sandstone" | "chiseled_red_sandstone" | "smooth_red_sandstone" | "end_stone" | "end_stone_bricks" => 2,
        "lava" | "fire" | "soul_fire" | "magma_block" | "campfire" | "soul_campfire" => 4,
        "ice" | "packed_ice" | "blue_ice" | "frosted_ice" => 5,
        "iron_block" | "raw_iron_block_smooth" | "copper_block" | "exposed_copper" | "weathered_copper" | "oxidized_copper" | "cut_copper" | "exposed_cut_copper" | "weathered_cut_copper" | "oxidized_cut_copper" | "waxed_copper_block" | "anvil" | "chipped_anvil" | "damaged_anvil" | "hopper" | "cauldron" | "iron_bars" | "chain" | "beacon" | "heavy_weighted_pressure_plate" => 6,
        "short_grass" | "tall_grass" | "fern" | "large_fern" | "vine" | "lily_pad" | "cactus" | "bamboo" | "sugar_cane" | "moss_block" | "moss_carpet" | "pink_petals" | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "sunflower" | "lilac" | "rose_bush" | "peony" | "brown_mushroom" | "red_mushroom" | "big_dripleaf" | "small_dripleaf" | "spore_blossom" => 7,
        "snow" | "snow_block" | "powder_snow" => 8,
        "clay" => 9,
        "dirt" | "coarse_dirt" | "rooted_dirt" | "farmland" | "dirt_path" | "muddy_mangrove_roots" => 10,
        "stone" | "cobblestone" | "mossy_cobblestone" | "granite" | "diorite" | "andesite" | "polished_granite" | "polished_diorite" | "polished_andesite" | "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks" | "chiseled_stone_bricks" | "smooth_stone" | "gravel" | "tuff" | "polished_tuff" | "tuff_bricks" | "chiseled_tuff" | "chiseled_tuff_bricks" | "dripstone_block" | "pointed_dripstone" | "bricks" | "mud_bricks" | "blackstone" | "polished_blackstone" | "polished_blackstone_bricks" | "cracked_polished_blackstone_bricks" | "chiseled_polished_blackstone" | "basalt" | "smooth_basalt" | "polished_basalt" | "grindstone" | "stonecutter" | "lever" | "furnace" | "blast_furnace" | "smoker" | "dispenser" | "dropper" | "observer" | "piston" | "sticky_piston" | "sticky_piston_head" | "piston_head" => 11,
        "water" | "bubble_column" => 12,
        "quartz_block" | "smooth_quartz" | "quartz_pillar" | "chiseled_quartz_block" | "quartz_bricks" | "diorite_smooth" => 14,
        "soul_sand" | "soul_soil" | "mud" | "packed_mud" | "brown_mushroom_block" | "mushroom_stem" => 26,
        "obsidian" | "crying_obsidian" | "coal_block" | "wither_rose" | "respawn_anchor" => 29,
        "gold_block" | "glowstone" | "shroomlight" | "bell" => 30,
        "diamond_block" => 31,
        "lapis_block" => 32,
        "emerald_block" => 33,
        "podzol" | "mycelium" => 34,
        "netherrack" | "nether_bricks" | "cracked_nether_bricks" | "chiseled_nether_bricks" | "red_nether_bricks" | "nether_wart_block" | "nether_portal" => 35,
        "terracotta" => 36,
        "glow_lichen" => 61,
        _ => {
            if n.contains("copper") { return Some(6); }
            if n.contains("gold") { return Some(30); }
            if n.contains("emerald") { return Some(33); }
            if n.contains("diamond") { return Some(31); }
            if n.contains("lapis") { return Some(32); }
            if n.contains("quartz") { return Some(14); }
            if n.contains("iron") || n.contains("rail") || n.contains("trial_spawner") || n.contains("crafter") || n.contains("smithing") || n.contains("crafting") || n.contains("fletching") || n.contains("cartography") || n.contains("loom") || n.contains("chest") || n.contains("barrel") || n.contains("bookshelf") || n.contains("lectern") || n.contains("composter") || n.contains("note_block") || n.contains("jukebox") { return Some(if n.contains("crafting") || n.contains("fletching") || n.contains("cartography") || n.contains("loom") || n.contains("chest") || n.contains("barrel") || n.contains("bookshelf") || n.contains("lectern") || n.contains("composter") || n.contains("note_block") || n.contains("jukebox") { 13 } else { 6 }); }
            return None;
        }
    };
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn flat_world(table: &BlockStateTable) -> World {
        let mut world = World::default();
        for cx in -5..=5 {
            for cz in -5..=5 {
                let sections = (0..24).map(|_| ChunkSection {
                    non_empty_blocks: 0,
                    fluid_count: 0,
                    states: PalettedContainer::from_values(&[0; 4096]),
                    biomes: PalettedContainer::from_values(&[0]),
                }).collect();
                world.insert_chunk(Chunk { x: cx, z: cz, heightmaps: std::collections::HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 24], block_light: vec![None; 24] });
            }
        }
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for x in -72..=72 {
            for z in -72..=72 {
                assert!(world.set_block_state(x, 63, z, stone));
            }
        }
        world
    }

    fn sample_all(map: &mut LocalMap, world: &World, table: &BlockStateTable, px: f64, pz: f64) {
        for _ in 0..16 { map.update(world, table, px, pz, 0.0, false); }
    }

    #[test]
    fn dyed_blocks_and_terracotta_use_material_colors() {
        assert_eq!(block_map_color("minecraft:white_wool"), Some(8));
        assert_eq!(block_map_color("minecraft:red_wool"), Some(28));
        assert_eq!(block_map_color("minecraft:lime_concrete"), Some(19));
        assert_eq!(block_map_color("minecraft:orange_terracotta"), Some(37));
        assert_eq!(block_map_color("minecraft:terracotta"), Some(36));
        assert_eq!(block_map_color("minecraft:grass_block"), Some(1));
        assert_eq!(block_map_color("minecraft:oak_planks"), Some(13));
        assert_eq!(block_map_color("minecraft:deepslate"), Some(59));
        assert_eq!(block_map_color("minecraft:air"), None);
        assert_eq!(block_map_color("minecraft:glass"), None);
    }

    #[test]
    fn fresh_maps_align_to_areas_and_scale_and_lock_keep_identity() {
        let map = LocalMap::fresh(0, 0, 0, 0);
        assert_eq!((map.center_x, map.center_z), (0, 0));
        assert_eq!(map.colors.len(), MAP_PIXELS);
        let far = LocalMap::fresh(1, 100, -100, 1);
        assert_eq!(far.center_x % 256, 64);
        let mut painted = map.clone();
        painted.colors[0] = 7;
        painted.decorations.push(LocalMapDecoration { type_id: 0, x: 1, y: 2, rotation: 3 });
        let locked = painted.locked_copy(9);
        assert!(locked.locked && locked.id == 9 && locked.colors[0] == 7 && locked.decorations.len() == 1);
        assert!(!painted.locked);
        let scaled = painted.scaled_copy(10);
        assert_eq!(scaled.scale, 1);
        assert_eq!((scaled.center_x, scaled.center_z), (64, 64));
        assert!(scaled.colors.iter().all(|&c| c == 0));
        assert_eq!(next_map_id(&[LocalMap::fresh(2, 0, 0, 0), LocalMap::fresh(5, 0, 0, 0)]), 6);
    }

    #[test]
    fn held_map_samples_grass_and_water_with_brightness() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let grass = table.find_state("minecraft:grass_block", &[]).unwrap();
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        for x in -8..=8 { for z in -8..=8 { assert!(world.set_block_state(x, 64, z, grass)); } }
        assert!(world.set_block_state(1, 64, 0, water));
        let mut map = LocalMap::fresh(0, 0, 0, 0);
        sample_all(&mut map, &world, &table, 0.5, 0.5);
        let grass_pixel = map.colors[64 + 64 * 128];
        assert_eq!(grass_pixel >> 2, 1, "grass base color");
        let water_pixel = map.colors[65 + 64 * 128];
        assert_eq!(water_pixel >> 2, 12, "water base color");
        assert_eq!(water_pixel & 3, 2, "shallow water is bright");
        assert!(map.decorations.iter().any(|d| d.type_id == 0));
    }

    #[test]
    fn locked_maps_only_move_the_player_marker() {
        let table = BlockStateTable::load();
        let world = flat_world(&table);
        let mut map = LocalMap::fresh(0, 0, 0, 0);
        map.locked = true;
        map.update(&world, &table, 0.5, 0.5, 90.0, false);
        assert!(map.colors.iter().all(|&c| c == 0));
        assert_eq!(map.decorations.len(), 1);
        let marker = &map.decorations[0];
        assert_eq!(marker.type_id, 0);
        assert_eq!(marker.rotation, 4);
        assert_eq!((marker.x, marker.y), (1, 1));
        let mut off = LocalMap::fresh(1, 0, 0, 0);
        off.update(&world, &table, 200.5, 0.5, 0.0, false);
        assert_eq!(off.decorations[0].type_id, 6);
        assert_eq!(off.decorations[0].x, 127);
        off.update(&world, &table, 500.0, 0.5, 0.0, false);
        assert!(off.decorations.iter().all(|d| d.type_id != 0 && d.type_id != 6));
    }
}
