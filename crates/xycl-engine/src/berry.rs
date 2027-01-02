//! Single-player sweet berry bushes (26.4 `SweetBerryBushBlock`).
//!
//! Bushes have `age` 0..=3. Age < 3 grows on a random tick when the block
//! above has raw brightness >= 9 and `nextInt(5) == 0`. Right-clicking a bush
//! with age > 1 harvests berries (2..=3 at age 3, 1..=2 at age 2) and resets
//! the age to 1. Breaking a bush drops the same counts at age 2/3, with the
//! Fortune bonus `nextInt(level + 1)` (`uniform_bonus_count` multiplier 1).
//! Bushes need `#minecraft:supports_vegetation` below and turn into air when
//! the support disappears.

use crate::nature::{NatureOutcome, NatureRng};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const MAX_AGE: i32 = 3;

/// `#minecraft:supports_vegetation` = #substrate_overworld + farmland.
pub const SUPPORTS_VEGETATION: [&str; 11] = [
    "minecraft:dirt", "minecraft:coarse_dirt", "minecraft:rooted_dirt",
    "minecraft:mud", "minecraft:muddy_mangrove_roots", "minecraft:moss_block",
    "minecraft:pale_moss_block", "minecraft:grass_block", "minecraft:podzol",
    "minecraft:mycelium", "minecraft:farmland",
];

pub fn is_bush(name: &str) -> bool {
    name == "minecraft:sweet_berry_bush"
}

/// Current `age` of a sweet berry bush state (0..=3).
pub fn age(table: &BlockStateTable, state: u32) -> Option<i32> {
    if table.block_name(state) != Some("minecraft:sweet_berry_bush") {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let age = props.get("age").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    Some(age.clamp(0, MAX_AGE))
}

/// Bush state with the given `age` value (clamped to 0..=3).
pub fn state_with_age(table: &BlockStateTable, state: u32, age: i32) -> Option<u32> {
    self::age(table, state)?;
    let text = age.clamp(0, MAX_AGE).to_string();
    table.state_with(state, &[("age", text.as_str())])
}

/// `VegetationBlock.canSurvive`: the block below must be in the tag.
pub fn support_ok(table: &BlockStateTable, below_state: u32) -> bool {
    table.block_name(below_state).map(|name| SUPPORTS_VEGETATION.contains(&name)).unwrap_or(false)
}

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

pub fn shape(table: &BlockStateTable, state: u32) -> Option<([f64; 3], [f64; 3])> {
    let current = age(table, state)?;
    let (width, height) = match current {
        0 => (10.0, 8.0),
        3 => (16.0, 16.0),
        _ => (14.0, 16.0),
    };
    let half = width / 32.0;
    Some(([0.5 - half, 0.0, 0.5 - half], [0.5 + half, height / 16.0, 0.5 + half]))
}

/// Harvest/bush-break base count table (no Fortune): 0 below age 2,
/// 1 + nextInt(2) at age 2 and 2 + nextInt(2) at age 3. `roll` is nextInt(2).
pub fn harvest_count(age: i32, roll: u32) -> i32 {
    match age {
        3 => 2 + (roll % 2) as i32,
        2 => 1 + (roll % 2) as i32,
        _ => 0,
    }
}

/// 26.4 `ApplyBonusCount$UniformBonusCount(1)`: `count + nextInt(level + 1)`.
pub fn break_count(age: i32, fortune: i32, roll: u32, bonus_roll: u32) -> i32 {
    let base = harvest_count(age, roll);
    if base == 0 || fortune <= 0 {
        return base;
    }
    base + (bonus_roll % (fortune as u32 + 1)) as i32
}

/// One random tick for a sweet berry bush; returns true when the block is a bush.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
) -> bool {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    if !is_bush(table.block_name(state).unwrap_or("")) {
        return false;
    }
    if let Some(current) = age(table, state) {
        if current < MAX_AGE && rng.chance(5) {
            let (sky, block) = world.light_at(x, y + 1, z);
            if sky.max(block) >= 9 {
                if let Some(next) = state_with_age(table, state, current + 1) {
                    if world.set_block_state(x, y, z, next) {
                        out.changes.push((x, y, z, next));
                    }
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

    fn test_world(table: &BlockStateTable) -> World {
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
        let _ = table;
        world
    }

    #[test]
    fn sweet_berry_bush_states_support_and_counts_follow_26_4() {
        let table = BlockStateTable::load();
        let mut state = table.find_state("minecraft:sweet_berry_bush", &[]).expect("bush state");
        assert_eq!(age(&table, state), Some(0));
        for expected in 1..=MAX_AGE {
            state = state_with_age(&table, state, expected).expect("age state");
            assert_eq!(age(&table, state), Some(expected));
        }
        assert_eq!(state_with_age(&table, state, 99).and_then(|s| age(&table, s)), Some(MAX_AGE));
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        assert_eq!(age(&table, stone), None);
        assert!(is_bush("minecraft:sweet_berry_bush"));
        assert!(!is_bush("minecraft:fern"));
        for name in SUPPORTS_VEGETATION {
            let s = table.find_state(name, &[]).unwrap_or_else(|| panic!("missing {name}"));
            assert!(support_ok(&table, s), "{name} should support vegetation");
        }
        assert!(!support_ok(&table, stone));
        assert_eq!(SUPPORTS_VEGETATION.len(), 11);
        assert_eq!(harvest_count(0, 0), 0);
        assert_eq!(harvest_count(1, 1), 0);
        assert_eq!(harvest_count(2, 0), 1);
        assert_eq!(harvest_count(2, 1), 2);
        assert_eq!(harvest_count(3, 0), 2);
        assert_eq!(harvest_count(3, 1), 3);
        assert_eq!(break_count(3, 0, 0, 7), 2);
        assert_eq!(break_count(3, 3, 0, 5), 2 + 5 % 4);
        assert_eq!(break_count(2, 2, 1, 1), 2 + 1);
        assert_eq!(break_count(1, 3, 0, 3), 0);
    }

    #[test]
    fn berry_random_tick_grows_with_light_luck_and_stops_at_age_three() {
        let table = BlockStateTable::load();
        let mut world = test_world(&table);
        let mut rng = NatureRng::new(7);
        let mut state = state_with_age(&table, table.find_state("minecraft:sweet_berry_bush", &[]).unwrap(), 0).unwrap();
        assert!(world.set_block_state(8, 70, 8, state));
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
        assert!(changed, "expected growth within 100 random ticks");
        assert_eq!(age(&table, state), Some(1));
        // Grow through age 2 to the cap; age 3 never changes again.
        while age(&table, state).unwrap() < MAX_AGE {
            let current = age(&table, state).unwrap();
            for _ in 0..100 {
                let mut out = NatureOutcome::default();
                random_tick(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
                if let Some(&(_, _, _, next)) = out.changes.first() {
                    state = next;
                    break;
                }
            }
            assert_eq!(age(&table, state), Some(current + 1));
        }
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            random_tick(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
            assert!(out.changes.is_empty());
        }
        // Without sky/block light the bush does not grow.
        let dim = state_with_age(&table, state, 0).unwrap();
        assert!(world.set_block_state(8, 70, 8, dim));
        let section = (70 + 64) >> 4;
        if let Some(chunk) = world.chunks.get_mut(&(0, 0)) {
            chunk.sky_light[section] = Some(vec![0u8; 2048]);
        }
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            random_tick(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
            assert!(out.changes.is_empty());
        }
        assert_eq!(age(&table, world.block_state(8, 70, 8)), Some(0));
    }

    #[test]
    fn nature_random_ticks_dispatch_sweet_berry_bushes() {
        let table = BlockStateTable::load();
        let mut world = test_world(&table);
        let bush = state_with_age(&table, table.find_state("minecraft:sweet_berry_bush", &[]).unwrap(), 0).unwrap();
        assert!(world.set_block_state(8, 70, 8, bush));
        let mut rng = NatureRng::new(99);
        let mut grown = false;
        for _ in 0..100 {
            let mut out = NatureOutcome::default();
            crate::nature::tick_block_with_weather(&mut world, &table, [8, 70, 8], &mut rng, &mut out, None, None);
            if !out.changes.is_empty() {
                grown = true;
                break;
            }
        }
        assert!(grown);
        assert_eq!(age(&table, world.block_state(8, 70, 8)), Some(1));
    }

    #[test]
    fn sweet_berry_bush_bone_meal_and_entity_shape_follow_26_4() {
        let table = BlockStateTable::load();
        let mut world = test_world(&table);
        let base = table.find_state("minecraft:sweet_berry_bush", &[]).unwrap();
        for age_value in 0..=MAX_AGE {
            let state = state_with_age(&table, base, age_value).unwrap();
            let (min, max) = shape(&table, state).unwrap();
            match age_value {
                0 => {
                    assert_eq!(min, [0.1875, 0.0, 0.1875]);
                    assert_eq!(max, [0.8125, 0.5, 0.8125]);
                }
                3 => {
                    assert_eq!(min, [0.0, 0.0, 0.0]);
                    assert_eq!(max, [1.0, 1.0, 1.0]);
                }
                _ => {
                    assert_eq!(min, [0.0625, 0.0, 0.0625]);
                    assert_eq!(max, [0.9375, 1.0, 0.9375]);
                }
            }
        }
        assert!(shape(&table, table.find_state("minecraft:dirt", &[]).unwrap()).is_none());
        assert!(world.set_block_state(8, 70, 8, base));
        let first = bone_meal(&mut world, &table, [8, 70, 8]).expect("bone meal grows");
        assert_eq!(first.len(), 1);
        assert_eq!(age(&table, first[0].3), Some(1));
        let second = bone_meal(&mut world, &table, [8, 70, 8]).expect("second growth");
        assert_eq!(age(&table, second[0].3), Some(2));
        let third = bone_meal(&mut world, &table, [8, 70, 8]).expect("third growth");
        assert_eq!(age(&table, third[0].3), Some(3));
        assert!(bone_meal(&mut world, &table, [8, 70, 8]).is_none());
        assert!(bone_meal(&mut world, &table, [7, 70, 8]).is_none());
    }
}
