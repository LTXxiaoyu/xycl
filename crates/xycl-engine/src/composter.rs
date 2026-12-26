//! Single-player composter behavior following Minecraft 26.4.
//!
//! Compostable items are listed with their 26.4 context-int-provider odds (30/50/65/85 or 100).
//! Level 0 always adds one layer; levels 1..=6 roll the item's chance (a failed roll still
//! consumes the item); level 7 accepts compostable items without consuming them and becomes
//! level 8 (ready) after a 20-tick scheduled tick. Using a ready composter extracts one bone
//! meal and resets the level to 0. Hoppers and comparator signal strength are not simulated.
use crate::nature::NatureRng;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const READY_LEVEL: u32 = 8;
pub const MAX_LEVEL: u32 = 7;
pub const READY_DELAY: u64 = 20;
const COMPOSTER: &str = "minecraft:composter";

pub const COMPOSTABLES: [(&str, u32); 122] = [
    ("minecraft:acacia_leaves", 30),
    ("minecraft:acacia_sapling", 30),
    ("minecraft:allium", 65),
    ("minecraft:apple", 65),
    ("minecraft:azalea", 65),
    ("minecraft:azalea_leaves", 30),
    ("minecraft:azure_bluet", 65),
    ("minecraft:baked_potato", 85),
    ("minecraft:beetroot", 65),
    ("minecraft:beetroot_seeds", 30),
    ("minecraft:big_dripleaf", 65),
    ("minecraft:birch_leaves", 30),
    ("minecraft:birch_sapling", 30),
    ("minecraft:blue_orchid", 65),
    ("minecraft:bread", 85),
    ("minecraft:brown_mushroom", 65),
    ("minecraft:brown_mushroom_block", 85),
    ("minecraft:bush", 30),
    ("minecraft:cactus", 50),
    ("minecraft:cactus_flower", 30),
    ("minecraft:cake", 100),
    ("minecraft:carrot", 65),
    ("minecraft:carved_pumpkin", 65),
    ("minecraft:cherry_leaves", 30),
    ("minecraft:cherry_sapling", 30),
    ("minecraft:closed_eyeblossom", 65),
    ("minecraft:cocoa_beans", 65),
    ("minecraft:cookie", 85),
    ("minecraft:cornflower", 65),
    ("minecraft:crimson_fungus", 65),
    ("minecraft:crimson_roots", 65),
    ("minecraft:dandelion", 65),
    ("minecraft:dark_oak_leaves", 30),
    ("minecraft:dark_oak_sapling", 30),
    ("minecraft:dried_kelp", 30),
    ("minecraft:dried_kelp_block", 50),
    ("minecraft:dry_short_grass", 30),
    ("minecraft:dry_tall_grass", 30),
    ("minecraft:fern", 65),
    ("minecraft:firefly_bush", 30),
    ("minecraft:flowering_azalea", 85),
    ("minecraft:flowering_azalea_leaves", 50),
    ("minecraft:glow_berries", 30),
    ("minecraft:glow_lichen", 50),
    ("minecraft:hanging_roots", 30),
    ("minecraft:hay_block", 85),
    ("minecraft:jungle_leaves", 30),
    ("minecraft:jungle_sapling", 30),
    ("minecraft:kelp", 30),
    ("minecraft:large_fern", 65),
    ("minecraft:leaf_litter", 30),
    ("minecraft:lilac", 65),
    ("minecraft:lily_of_the_valley", 65),
    ("minecraft:lily_pad", 65),
    ("minecraft:mangrove_leaves", 30),
    ("minecraft:mangrove_propagule", 30),
    ("minecraft:mangrove_roots", 30),
    ("minecraft:melon", 65),
    ("minecraft:melon_seeds", 30),
    ("minecraft:melon_slice", 50),
    ("minecraft:moss_block", 65),
    ("minecraft:moss_carpet", 30),
    ("minecraft:mushroom_stem", 65),
    ("minecraft:nether_sprouts", 50),
    ("minecraft:nether_wart", 65),
    ("minecraft:nether_wart_block", 85),
    ("minecraft:oak_leaves", 30),
    ("minecraft:oak_sapling", 30),
    ("minecraft:open_eyeblossom", 65),
    ("minecraft:orange_poplar_leaves", 30),
    ("minecraft:orange_tulip", 65),
    ("minecraft:oxeye_daisy", 65),
    ("minecraft:pale_hanging_moss", 30),
    ("minecraft:pale_moss_block", 65),
    ("minecraft:pale_moss_carpet", 30),
    ("minecraft:pale_oak_leaves", 30),
    ("minecraft:pale_oak_sapling", 30),
    ("minecraft:peony", 65),
    ("minecraft:pink_petals", 30),
    ("minecraft:pink_tulip", 65),
    ("minecraft:pitcher_plant", 85),
    ("minecraft:pitcher_pod", 30),
    ("minecraft:poplar_sapling", 30),
    ("minecraft:poppy", 65),
    ("minecraft:potato", 65),
    ("minecraft:pumpkin", 65),
    ("minecraft:pumpkin_pie", 100),
    ("minecraft:pumpkin_seeds", 30),
    ("minecraft:red_mushroom", 65),
    ("minecraft:red_mushroom_block", 85),
    ("minecraft:red_poplar_leaves", 30),
    ("minecraft:red_shrub", 30),
    ("minecraft:red_tulip", 65),
    ("minecraft:rose_bush", 65),
    ("minecraft:sea_pickle", 65),
    ("minecraft:seagrass", 30),
    ("minecraft:shelf_mushroom", 65),
    ("minecraft:short_grass", 30),
    ("minecraft:shroomlight", 65),
    ("minecraft:small_dripleaf", 30),
    ("minecraft:spore_blossom", 65),
    ("minecraft:spruce_leaves", 30),
    ("minecraft:spruce_sapling", 30),
    ("minecraft:straw_bed", 85),
    ("minecraft:sugar_cane", 50),
    ("minecraft:sunflower", 65),
    ("minecraft:sweet_berries", 30),
    ("minecraft:tall_grass", 50),
    ("minecraft:torchflower", 85),
    ("minecraft:torchflower_seeds", 30),
    ("minecraft:twisting_vines", 50),
    ("minecraft:vine", 50),
    ("minecraft:warped_fungus", 65),
    ("minecraft:warped_roots", 65),
    ("minecraft:warped_wart_block", 85),
    ("minecraft:weeping_vines", 50),
    ("minecraft:wheat", 65),
    ("minecraft:wheat_seeds", 30),
    ("minecraft:white_tulip", 65),
    ("minecraft:wildflowers", 30),
    ("minecraft:wither_rose", 65),
    ("minecraft:yellow_poplar_leaves", 30),
];

pub fn compost_chance(item: &str) -> Option<u32> {
    COMPOSTABLES.iter().find(|(name, _)| *name == item).map(|(_, chance)| *chance)
}

pub fn level(table: &BlockStateTable, state: u32) -> Option<u32> {
    if table.block_name(state) != Some(COMPOSTER) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    props
        .get("level")
        .and_then(|value| value.parse::<u32>().ok())
        .map(|value| value.min(READY_LEVEL))
}

pub fn level_state(table: &BlockStateTable, level: u32) -> Option<u32> {
    let level = level.min(READY_LEVEL).to_string();
    table.find_state(COMPOSTER, &[("level", level.as_str())])
}

fn set_level(world: &mut World, table: &BlockStateTable, pos: [i32; 3], next: u32, changes: &mut Vec<(i32, i32, i32, u32)>) -> bool {
    let Some(state) = level_state(table, next) else { return false; };
    if world.block_state(pos[0], pos[1], pos[2]) == state {
        return false;
    }
    if world.set_block_state(pos[0], pos[1], pos[2], state) {
        changes.push((pos[0], pos[1], pos[2], state));
        true
    } else {
        false
    }
}

/// Adds one layer for a compostable item. Returns `None` when the clicked block is not a
/// composter, is already ready, or the item is not compostable. `Some(false)` means a
/// compostable item was used at level 7 or the chance roll for levels 1..=6 failed.
pub fn fill(world: &mut World, table: &BlockStateTable, pos: [i32; 3], item: &str, rng: &mut NatureRng, changes: &mut Vec<(i32, i32, i32, u32)>) -> Option<bool> {
    let current = level(table, world.block_state(pos[0], pos[1], pos[2]))?;
    if current >= READY_LEVEL {
        return None;
    }
    let chance = compost_chance(item)?;
    if current >= MAX_LEVEL {
        return Some(false);
    }
    if current != 0 && (rng.next_u32() % 100) >= chance {
        return Some(false);
    }
    let next = (current + 1).min(MAX_LEVEL);
    if !set_level(world, table, pos, next, changes) {
        return Some(false);
    }
    if next == MAX_LEVEL {
        crate::redstone::schedule(world, pos, READY_DELAY);
    }
    Some(true)
}

/// Schedules the ready tick when `/setblock` or `/fill` placed a level-7 composter.
pub fn schedule_if_level_seven(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) {
    if level(table, world.block_state(pos[0], pos[1], pos[2])) == Some(MAX_LEVEL) {
        crate::redstone::schedule(world, pos, READY_DELAY);
    }
}

pub fn tick_ready(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<u32> {
    if level(table, world.block_state(pos[0], pos[1], pos[2])) != Some(MAX_LEVEL) {
        return None;
    }
    let state = level_state(table, READY_LEVEL)?;
    if world.set_block_state(pos[0], pos[1], pos[2], state) {
        Some(state)
    } else {
        None
    }
}

/// Empties a ready composter back to level 0.
pub fn extract(world: &mut World, table: &BlockStateTable, pos: [i32; 3], changes: &mut Vec<(i32, i32, i32, u32)>) -> bool {
    if level(table, world.block_state(pos[0], pos[1], pos[2])) != Some(READY_LEVEL) {
        return false;
    }
    set_level(world, table, pos, 0, changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_render::blockstate::BlockStateTable;

    fn flat_world() -> World {
        let mut world = World::default();
        for cx in -1..=1 {
            for cz in -1..=1 {
                let sections = (0..24)
                    .map(|_| xycl_game::world::ChunkSection {
                        non_empty_blocks: 0,
                        fluid_count: 0,
                        states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
                        biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
                    })
                    .collect();
                world.insert_chunk(xycl_game::world::Chunk {
                    x: cx,
                    z: cz,
                    heightmaps: std::collections::HashMap::new(),
                    sections,
                    block_entities: Vec::new(),
                    light: None,
                    sky_light: vec![None; 24],
                    block_light: vec![None; 24],
                });
            }
        }
        world
    }

    #[test]
    fn compostables_cover_26_4_items() {
        assert_eq!(COMPOSTABLES.len(), 122);
        assert_eq!(compost_chance("minecraft:oak_sapling"), Some(30));
        assert_eq!(compost_chance("minecraft:wheat_seeds"), Some(30));
        assert_eq!(compost_chance("minecraft:apple"), Some(65));
        assert_eq!(compost_chance("minecraft:baked_potato"), Some(85));
        assert_eq!(compost_chance("minecraft:pumpkin_pie"), Some(100));
        assert_eq!(compost_chance("minecraft:shroomlight"), Some(65));
        assert_eq!(compost_chance("minecraft:stone"), None);
    }

    #[test]
    fn composters_fill_by_chance_and_extract_bone_meal() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let pos = [4, 64, 4];
        let start = level_state(&table, 0).unwrap();
        assert!(world.set_block_state(pos[0], pos[1], pos[2], start));
        let mut rng = NatureRng::new(1);
        let mut changes = Vec::new();
        assert_eq!(fill(&mut world, &table, pos, "minecraft:stone", &mut rng, &mut changes), None);
        assert_eq!(level(&table, world.block_state(4, 64, 4)), Some(0));
        let mut changes = Vec::new();
        assert_eq!(fill(&mut world, &table, pos, "minecraft:oak_sapling", &mut rng, &mut changes), Some(true));
        assert_eq!(level(&table, world.block_state(4, 64, 4)), Some(1));
        assert_eq!(changes.len(), 1);
        let mut saw_success = false;
        let mut saw_failure = false;
        for seed in 1..=300u64 {
            let one = level_state(&table, 1).unwrap();
            let _ = world.set_block_state(4, 64, 4, one);
            let mut roll = NatureRng::new(seed);
            let mut list = Vec::new();
            match fill(&mut world, &table, pos, "minecraft:oak_sapling", &mut roll, &mut list) {
                Some(true) => saw_success = true,
                Some(false) => saw_failure = true,
                None => panic!("expected compostable item to be accepted"),
            }
        }
        assert!(saw_success && saw_failure);
        let seven = level_state(&table, 7).unwrap();
        let _ = world.set_block_state(4, 64, 4, seven);
        let mut list = Vec::new();
        assert_eq!(fill(&mut world, &table, pos, "minecraft:oak_sapling", &mut rng, &mut list), Some(false));
        assert!(list.is_empty());
        let ready = level_state(&table, 8).unwrap();
        let _ = world.set_block_state(4, 64, 4, ready);
        assert_eq!(fill(&mut world, &table, pos, "minecraft:oak_sapling", &mut rng, &mut list), None);
        let mut list = Vec::new();
        assert!(extract(&mut world, &table, pos, &mut list));
        assert_eq!(level(&table, world.block_state(4, 64, 4)), Some(0));
        assert!(!extract(&mut world, &table, pos, &mut list));
    }

    #[test]
    fn level_seven_composters_become_ready_after_twenty_ticks() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let pos = [2, 64, 6];
        schedule_if_level_seven(&mut world, &table, pos);
        assert!(world.scheduled_ticks.is_empty());
        let seven = level_state(&table, 7).unwrap();
        assert!(world.set_block_state(pos[0], pos[1], pos[2], seven));
        schedule_if_level_seven(&mut world, &table, pos);
        assert_eq!(world.scheduled_ticks.len(), 1);
        assert_eq!(world.scheduled_ticks[0].0, 20);
        for step in 1..=19 {
            world.game_time = step;
            crate::redstone::update(&mut world, &table, &[]);
            assert_eq!(level(&table, world.block_state(2, 64, 6)), Some(7));
            assert!(world.composter_ready.is_empty());
        }
        world.game_time = 20;
        crate::redstone::update(&mut world, &table, &[]);
        assert_eq!(level(&table, world.block_state(2, 64, 6)), Some(8));
        assert_eq!(world.composter_ready, vec![pos]);
        assert!(world.scheduled_ticks.is_empty());
    }
}
