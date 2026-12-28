//! Single-player cocoa (26.4 `CocoaBlock`).
//!
//! Cocoa has `age` 0..=2 and a horizontal `facing` that points from the
//! pod toward its supporting jungle log. Age < 2 grows by one on a random
//! tick with probability 1/5 (or via bone meal), and turns into air when the
//! block in the facing direction is no longer in `#minecraft:supports_cocoa`.
//! Breaking drops 1 cocoa bean (3 at age 2); 26.4's loot table has no Fortune
//! modifier (the count is fixed by a match_block/set_count modifier).

use crate::nature::{NatureOutcome, NatureRng};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const MAX_AGE: i32 = 2;
pub const SUPPORTS_COCOA: [&str; 4] = [
    "minecraft:jungle_log", "minecraft:jungle_wood",
    "minecraft:stripped_jungle_log", "minecraft:stripped_jungle_wood",
];

pub fn is_cocoa(name: &str) -> bool {
    name == "minecraft:cocoa"
}

pub fn support_ok(table: &BlockStateTable, state: u32) -> bool {
    table.block_name(state).map(|name| SUPPORTS_COCOA.contains(&name)).unwrap_or(false)
}

/// Current `age` of a cocoa state (0..=2).
pub fn age(table: &BlockStateTable, state: u32) -> Option<i32> {
    if !is_cocoa(table.block_name(state).unwrap_or("")) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let age = props.get("age").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    Some(age.clamp(0, MAX_AGE))
}

/// Horizontal `facing` property (direction toward the supporting log).
pub fn facing(table: &BlockStateTable, state: u32) -> Option<&'static str> {
    if !is_cocoa(table.block_name(state).unwrap_or("")) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    match props.get("facing").copied() {
        Some("north") => Some("north"),
        Some("south") => Some("south"),
        Some("west") => Some("west"),
        Some("east") => Some("east"),
        Some(_) => None,
        None => Some("north"),
    }
}

pub fn facing_offset(table: &BlockStateTable, state: u32) -> Option<[i32; 3]> {
    match facing(table, state)? {
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "west" => Some([-1, 0, 0]),
        "east" => Some([1, 0, 0]),
        _ => None,
    }
}

pub fn state_with_age(table: &BlockStateTable, state: u32, age: i32) -> Option<u32> {
    self::age(table, state)?;
    let text = age.clamp(0, MAX_AGE).to_string();
    table.state_with(state, &[("age", text.as_str())])
}

/// 26.4 `CocoaBlock.canSurvive`: `pos.relative(FACING)` is in `#supports_cocoa`.
pub fn can_survive(table: &BlockStateTable, world: &World, pos: [i32; 3], state: u32) -> bool {
    let Some(offset) = facing_offset(table, state) else { return false; };
    let support = world.block_state(pos[0] + offset[0], pos[1], pos[2] + offset[2]);
    support_ok(table, support)
}

/// 26.4 `CocoaBlock.getStateForPlacement`: walks the nearest looking
/// directions, skipping non-horizontal ones, and returns the first state
/// whose facing support is in `#supports_cocoa` (age 0).
pub fn placement_state(
    table: &BlockStateTable,
    world: &World,
    pos: [i32; 3],
    look: [f64; 3],
) -> Option<u32> {
    let dirs: [(&str, [i32; 3], [f64; 3]); 4] = [
        ("north", [0, 0, -1], [0.0, 0.0, -1.0]),
        ("south", [0, 0, 1], [0.0, 0.0, 1.0]),
        ("west", [-1, 0, 0], [-1.0, 0.0, 0.0]),
        ("east", [1, 0, 0], [1.0, 0.0, 0.0]),
    ];
    let mut order: Vec<(&str, [i32; 3], [f64; 3])> = dirs.to_vec();
    order.sort_by(|a, b| {
        let da = a.2[0] * look[0] + a.2[2] * look[2];
        let db = b.2[0] * look[0] + b.2[2] * look[2];
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });
    for (face, off, _) in order {
        let support = world.block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]);
        if support_ok(table, support) {
            return table.find_state("minecraft:cocoa", &[("age", "0"), ("facing", face)]);
        }
    }
    None
}

/// 26.4 `loot_table blocks/cocoa`: 3 beans at age 2, otherwise 1.
pub fn break_count(age: i32) -> i32 {
    if age >= MAX_AGE { 3 } else { 1 }
}

/// 26.4 `CocoaBlock.performBonemeal`: age + 1 (cap 2).
pub fn bone_meal(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let current = age(table, state)?;
    if current >= MAX_AGE {
        return None;
    }
    let next = state_with_age(table, state, current + 1)?;
    if world.set_block_state(pos[0], pos[1], pos[2], next) {
        Some(vec![(pos[0], pos[1], pos[2], next)])
    } else {
        None
    }
}

/// One random tick for cocoa; returns true when the block is cocoa.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
) -> bool {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    if !is_cocoa(table.block_name(state).unwrap_or("")) {
        return false;
    }
    if let Some(current) = age(table, state) {
        if current < MAX_AGE && rng.chance(5) {
            if let Some(next) = state_with_age(table, state, current + 1) {
                if world.set_block_state(x, y, z, next) {
                    out.changes.push((x, y, z, next));
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> World {
        let mut world = World::default();
        let sections = (0..24)
            .map(|_| ChunkSection {
                non_empty_blocks: 0,
                fluid_count: 0,
                states: PalettedContainer::from_values(&[0; 4096]),
                biomes: PalettedContainer::from_values(&[0]),
            })
            .collect();
        world.insert_chunk(Chunk {
            x: 0,
            z: 0,
            heightmaps: Default::default(),
            sections,
            block_entities: Vec::new(),
            light: None,
            sky_light: vec![None; 24],
            block_light: vec![None; 24],
        });
        world
    }

    #[test]
    fn cocoa_states_placement_support_and_drops_follow_26_4() {
        let table = BlockStateTable::load();
        let mut state = table.find_state("minecraft:cocoa", &[]).expect("cocoa state");
        assert_eq!(age(&table, state), Some(0));
        assert_eq!(facing(&table, state), Some("north"));
        for expected in 1..=MAX_AGE {
            state = state_with_age(&table, state, expected).expect("cocoa age state");
            assert_eq!(age(&table, state), Some(expected));
        }
        assert_eq!(state_with_age(&table, state, 99).and_then(|s| age(&table, s)), Some(MAX_AGE));
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        assert_eq!(age(&table, stone), None);
        assert_eq!(break_count(0), 1);
        assert_eq!(break_count(1), 1);
        assert_eq!(break_count(2), 3);
        for name in SUPPORTS_COCOA {
            let s = table.find_state(name, &[]).unwrap_or_else(|| panic!("missing {name}"));
            assert!(support_ok(&table, s), "{name} should support cocoa");
        }
        assert!(!support_ok(&table, table.find_state("minecraft:oak_log", &[]).unwrap()));
        assert!(!support_ok(&table, stone));
        let mut world = test_world();
        let jungle_log = table.find_state("minecraft:jungle_log", &[]).unwrap();
        assert!(world.set_block_state(8, 70, 7, jungle_log));
        let placed = placement_state(&table, &world, [8, 70, 8], [0.0, 0.0, -1.0]).expect("north placement");
        assert_eq!(facing(&table, placed), Some("north"));
        assert_eq!(age(&table, placed), Some(0));
        assert!(can_survive(&table, &world, [8, 70, 8], placed));
        assert_eq!(placement_state(&table, &world, [8, 70, 8], [0.0, 0.0, 1.0]), Some(placed));
        assert_eq!(placement_state(&table, &world, [7, 70, 8], [0.0, 0.0, -1.0]), None);
        assert!(world.set_block_state(8, 70, 7, 0));
        assert!(!can_survive(&table, &world, [8, 70, 8], placed));
        // East-facing placement on a log to the east.
        assert!(world.set_block_state(9, 70, 8, jungle_log));
        let east = placement_state(&table, &world, [8, 70, 8], [1.0, 0.0, 0.0]).expect("east placement");
        assert_eq!(facing(&table, east), Some("east"));
        // Bone meal advances 0 -> 1 -> 2 and then stops.
        assert!(world.set_block_state(8, 70, 8, placed));
        let changes = bone_meal(&mut world, &table, [8, 70, 8]).expect("bonemeal 0 -> 1");
        assert_eq!(age(&table, changes[0].3), Some(1));
        let changes = bone_meal(&mut world, &table, [8, 70, 8]).expect("bonemeal 1 -> 2");
        assert_eq!(age(&table, changes[0].3), Some(2));
        assert!(bone_meal(&mut world, &table, [8, 70, 8]).is_none());
    }

    #[test]
    fn cocoa_random_tick_grows_and_nature_dispatches_cocoa() {
        let table = BlockStateTable::load();
        let mut world = test_world();
        let mut state = table.find_state("minecraft:cocoa", &[]).unwrap();
        assert!(world.set_block_state(8, 70, 8, state));
        let mut rng = NatureRng::new(7);
        let mut changed = false;
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            assert!(random_tick(&mut world, &table, [8, 70, 8], &mut rng, &mut out));
            if let Some(&(_, _, _, next)) = out.changes.first() {
                state = next;
                changed = true;
                break;
            }
        }
        assert!(changed, "expected cocoa growth within 100 random ticks");
        assert_eq!(age(&table, state), Some(1));
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            crate::nature::tick_block_with_weather(&mut world, &table, [8, 70, 8], &mut rng, &mut out, None, None);
            if let Some(&(_, _, _, next)) = out.changes.first() {
                state = next;
                break;
            }
        }
        assert_eq!(age(&table, state), Some(2));
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            random_tick(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
            assert!(out.changes.is_empty());
        }
    }
}
