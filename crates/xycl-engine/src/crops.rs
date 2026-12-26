//! Single-player crops: wheat, carrots, potatoes and beetroots.
//!
//! Crops grow only on farmland, require raw brightness of at least 9 for random
//! growth, age from 0 to 7 (beetroots 0 to 3) and use the 26.4 growth speed formula
//! (hydrated farmland triples its contribution, nearby farmland contributes a
//! quarter, crops of the same kind in rows halve the speed). The random growth roll
//! is `25 / speed + 1` and bone meal adds 2..=4 ages. Drops follow the 26.4 loot
//! tables including Fortune seed/crop bonuses. There is no neighbour-update pass for
//! vegetation, so crops whose farmland is removed are popped on their next random
//! tick (dropping a seed) rather than immediately.

use crate::nature::NatureRng;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub fn is_crop(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "wheat" | "carrots" | "potatoes" | "beetroots"
    )
}

pub fn max_age(name: &str) -> u8 {
    if name.strip_prefix("minecraft:").unwrap_or(name) == "beetroots" { 3 } else { 7 }
}

pub fn age(table: &BlockStateTable, state: u32) -> u8 {
    parse_props(table.variant_key(state))
        .get("age")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0)
}

/// Maps a plantable item to its crop block name.
pub fn seed_crop(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:wheat_seeds" => Some("minecraft:wheat"),
        "minecraft:carrot" => Some("minecraft:carrots"),
        "minecraft:potato" => Some("minecraft:potatoes"),
        "minecraft:beetroot_seeds" => Some("minecraft:beetroots"),
        _ => None,
    }
}

/// The item a crop pops when it cannot survive (clone item stack of the seed).
pub fn seed_for_crop(name: &str) -> &'static str {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "carrots" => "minecraft:carrot",
        "potatoes" => "minecraft:potato",
        "beetroots" => "minecraft:beetroot_seeds",
        _ => "minecraft:wheat_seeds",
    }
}

/// Block state placed by using a seed item on farmland.
pub fn plant_state(table: &BlockStateTable, item: &str) -> Option<u32> {
    let crop = seed_crop(item)?;
    table.find_state(crop, &[("age", "0")])
}

pub fn on_farmland(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    table.block_name(world.block_state(pos[0], pos[1] - 1, pos[2])) == Some("minecraft:farmland")
}

/// 26.4 `CropBlock.getGrowthSpeed`: hydrated farmland counts 3, dry farmland 1,
/// non-centre columns count a quarter, and same-kind crops in rows halve the speed.
pub fn growth_speed(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> f32 {
    let [x, y, z] = pos;
    let name = table.block_name(world.block_state(x, y, z));
    let mut speed = 1.0f32;
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            let below = world.block_state(x + dx, y - 1, z + dz);
            let mut block_speed = 0.0f32;
            if table.block_name(below) == Some("minecraft:farmland") {
                block_speed = 1.0;
                let moisture = parse_props(table.variant_key(below))
                    .get("moisture")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(0);
                if moisture > 0 { block_speed = 3.0; }
            }
            if dx != 0 || dz != 0 { block_speed /= 4.0; }
            speed += block_speed;
        }
    }
    let same = |dx: i32, dz: i32| {
        name.is_some() && table.block_name(world.block_state(x + dx, y, z + dz)) == name
    };
    let horizontal = same(-1, 0) || same(1, 0);
    let vertical = same(0, -1) || same(0, 1);
    if horizontal && vertical {
        speed /= 2.0;
    } else if same(-1, -1) || same(1, -1) || same(1, 1) || same(-1, 1) {
        speed /= 2.0;
    }
    speed
}

/// One random tick of a crop block: returns the new state when it grew.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<u32> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if !is_crop(name) { return None; }
    let current = age(table, state);
    if current >= max_age(name) { return None; }
    let (sky, block) = world.light_at(x, y, z);
    if sky.max(block) < 9 { return None; }
    let speed = growth_speed(world, table, pos).max(0.01);
    let bound = (25.0 / speed) as u32 + 1;
    if rng.next_u32() % bound != 0 { return None; }
    let next_age = (current + 1).to_string();
    let next = table.state_with(state, &[("age", next_age.as_str())])?;
    if world.set_block_state(x, y, z, next) { Some(next) } else { None }
}

/// Bone meal on a crop: adds 2..=4 ages (capped at max age). None when unchanged.
pub fn bonemeal(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<u32> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if !is_crop(name) { return None; }
    let current = age(table, state);
    if current >= max_age(name) { return None; }
    let add = 2 + (rng.next_u32() % 3) as u8;
    let next_age = (current + add).min(max_age(name)).to_string();
    let next = table.state_with(state, &[("age", next_age.as_str())])?;
    if world.set_block_state(x, y, z, next) { Some(next) } else { None }
}

/// Fortune `apply_bonus` with `binomial_with_bonus_count`: each of
/// `fortune + extra` rounds adds one item with the given probability (no bonus
/// without Fortune, matching `ApplyBonusCount`).
fn binomial_extra(rng: &mut NatureRng, extra: i32, probability: f32, fortune: i32) -> i32 {
    if fortune <= 0 { return 0; }
    let mut bonus = 0;
    let threshold = (probability * 4294967296.0) as u32;
    for _ in 0..(fortune + extra) {
        if rng.next_u32() < threshold { bonus += 1; }
    }
    bonus
}

/// Drops of a harvested crop, following the 26.4 loot tables:
/// wheat (mature: wheat + seeds + Fortune seeds; young: seeds), carrots/potatoes
/// (mature: two plus Fortune bonus; potatoes also 2% poisonous), beetroots
/// (mature: beetroot + seeds + Fortune seeds; young: seeds).
pub fn drops(name: &str, crop_age: u8, fortune: i32, rng: &mut NatureRng) -> Vec<(&'static str, i32)> {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let mature = crop_age >= max_age(name);
    match short {
        "wheat" => {
            if mature {
                vec![
                    ("minecraft:wheat", 1),
                    ("minecraft:wheat_seeds", 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune)),
                ]
            } else {
                vec![("minecraft:wheat_seeds", 1)]
            }
        }
        "carrots" => {
            let count = 1 + if mature { 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune) } else { 0 };
            vec![("minecraft:carrot", count)]
        }
        "potatoes" => {
            let count = 1 + if mature { 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune) } else { 0 };
            let mut out = vec![("minecraft:potato", count)];
            if mature && rng.next_u32() % 50 == 0 {
                out.push(("minecraft:poisonous_potato", 1));
            }
            out
        }
        "beetroots" => {
            if mature {
                vec![
                    ("minecraft:beetroot", 1),
                    ("minecraft:beetroot_seeds", 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune)),
                ]
            } else {
                vec![("minecraft:beetroot_seeds", 1)]
            }
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nature::{tick_block, NatureOutcome};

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

    fn farmland(table: &BlockStateTable, moisture: u8) -> u32 {
        let value = moisture.to_string();
        table.find_state("minecraft:farmland", &[("moisture", value.as_str())]).unwrap()
    }

    #[test]
    fn crops_grow_on_farmland_with_light_and_bone_meal() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 64, 4, wheat));
        let mut rng = NatureRng::new(5);
        let mut grew = 0;
        for _ in 0..800 {
            if random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_some() { grew += 1; }
        }
        assert!(grew > 0, "wheat should grow over many random ticks");
        assert_eq!(age(&table, world.block_state(4, 64, 4)), 7);
        assert!(random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_none(), "mature crops stop growing");
        // Bone meal adds 2..=4 ages and is capped at the maximum.
        assert!(world.set_block_state(6, 63, 4, farmland(&table, 0)));
        let mut saw_jump = false;
        for _ in 0..50 {
            assert!(world.set_block_state(6, 64, 4, wheat));
            let next = bonemeal(&mut world, &table, [6, 64, 4], &mut rng).unwrap();
            let new_age = age(&table, next);
            assert!((2..=4).contains(&new_age), "bone meal age {new_age}");
            if new_age == 4 { saw_jump = true; }
        }
        assert!(saw_jump);
        // Beetroots stop at age 3; mature crops reject bone meal.
        let beet = plant_state(&table, "minecraft:beetroot_seeds").unwrap();
        assert!(world.set_block_state(8, 63, 8, farmland(&table, 0)));
        assert!(world.set_block_state(8, 64, 8, beet));
        let next = bonemeal(&mut world, &table, [8, 64, 8], &mut rng).unwrap();
        assert_eq!(age(&table, next), max_age("minecraft:beetroots"));
        assert!(bonemeal(&mut world, &table, [8, 64, 8], &mut rng).is_none());
    }

    #[test]
    fn crops_need_light_and_pop_without_farmland() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        assert!(world.set_block_state(4, 64, 4, wheat));
        // Darken the section containing y=64: sky light zero, no block light.
        world.chunks.get_mut(&(0, 0)).unwrap().sky_light[8] = Some(vec![0u8; 2048]);
        let mut rng = NatureRng::new(9);
        for _ in 0..400 {
            assert!(random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_none(), "crops need light 9");
        }
        // Remove the farmland: the next random tick pops the crop and drops a seed.
        assert!(world.set_block_state(4, 63, 4, 0));
        let mut out = NatureOutcome::default();
        tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
        assert_eq!(world.block_state(4, 64, 4), 0);
        assert!(out.drops.iter().any(|(_, _, _, item)| item == "minecraft:wheat_seeds"));
    }

    #[test]
    fn crops_use_hydrated_farmland_speed_and_random_tick_integration() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        assert!(world.set_block_state(4, 64, 4, wheat));
        let dry = growth_speed(&world, &table, [4, 64, 4]);
        assert!((dry - 2.0).abs() < 1e-4, "dry single farmland speed {dry}");
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 7)));
        let wet = growth_speed(&world, &table, [4, 64, 4]);
        assert!((wet - 4.0).abs() < 1e-4, "hydrated single farmland speed {wet}");
        // Same crops on both sides stay at 5.5; rows in both axes halve it to 3.5.
        assert!(world.set_block_state(3, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(5, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(3, 64, 4, wheat));
        assert!(world.set_block_state(5, 64, 4, wheat));
        let row = growth_speed(&world, &table, [4, 64, 4]);
        assert!((row - 5.5).abs() < 1e-4, "hydrated single-row speed {row}");
        assert!(world.set_block_state(4, 63, 3, farmland(&table, 7)));
        assert!(world.set_block_state(4, 63, 5, farmland(&table, 7)));
        assert!(world.set_block_state(4, 64, 3, wheat));
        assert!(world.set_block_state(4, 64, 5, wheat));
        let crossed = growth_speed(&world, &table, [4, 64, 4]);
        assert!((crossed - 3.5).abs() < 1e-4, "hydrated crossed-row speed {crossed}");
        // The nature random-tick dispatcher grows crops too.
        let mut rng = NatureRng::new(17);
        let mut grew = false;
        for _ in 0..2000 {
            let mut out = NatureOutcome::default();
            if age(&table, world.block_state(4, 64, 4)) >= 7 { break; }
            tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
            if !out.changes.is_empty() { grew = true; }
        }
        assert!(grew);
        assert!(age(&table, world.block_state(4, 64, 4)) >= 1);
    }

    #[test]
    fn crop_drops_follow_26_4_loot_tables_with_fortune_bonus() {
        let mut rng = NatureRng::new(23);
        let w = drops("minecraft:wheat", 3, 0, &mut rng);
        assert_eq!(w, vec![("minecraft:wheat_seeds", 1)]);
        let w = drops("minecraft:wheat", 7, 0, &mut rng);
        assert_eq!(w, vec![("minecraft:wheat", 1), ("minecraft:wheat_seeds", 1)]);
        let mut extra_wheat = false;
        for _ in 0..200 {
            if drops("minecraft:wheat", 7, 3, &mut rng).iter().any(|(item, count)| *item == "minecraft:wheat_seeds" && *count > 1) { extra_wheat = true; break; }
        }
        assert!(extra_wheat, "fortune adds seed bonuses");
        assert_eq!(drops("minecraft:carrot", 0, 0, &mut rng), Vec::<(&str, i32)>::new());
        assert_eq!(drops("minecraft:carrots", 2, 0, &mut rng), vec![("minecraft:carrot", 1)]);
        let c = drops("minecraft:carrots", 7, 0, &mut rng);
        assert_eq!(c, vec![("minecraft:carrot", 2)]);
        let mut bonus_carrot = false;
        for _ in 0..200 {
            if drops("minecraft:carrots", 7, 3, &mut rng)[0].1 > 2 { bonus_carrot = true; break; }
        }
        assert!(bonus_carrot);
        let p = drops("minecraft:potatoes", 7, 0, &mut rng);
        assert_eq!(p[0], ("minecraft:potato", 2));
        let mut poison = 0;
        let mut bonus_potato = false;
        for _ in 0..3000 {
            let p = drops("minecraft:potatoes", 7, 0, &mut rng);
            if p.iter().any(|(item, _)| *item == "minecraft:poisonous_potato") { poison += 1; }
            if drops("minecraft:potatoes", 7, 3, &mut rng)[0].1 > 2 { bonus_potato = true; }
        }
        assert!(poison > 0 && poison < 150, "poisonous potatoes about 2%: {poison}");
        assert!(bonus_potato);
        let b = drops("minecraft:beetroots", 1, 0, &mut rng);
        assert_eq!(b, vec![("minecraft:beetroot_seeds", 1)]);
        let b = drops("minecraft:beetroots", 3, 0, &mut rng);
        assert_eq!(b, vec![("minecraft:beetroot", 1), ("minecraft:beetroot_seeds", 1)]);
        let mut bonus_beet = false;
        for _ in 0..200 {
            if drops("minecraft:beetroots", 3, 3, &mut rng).iter().any(|(item, count)| *item == "minecraft:beetroot_seeds" && *count > 1) { bonus_beet = true; break; }
        }
        assert!(bonus_beet);
        assert_eq!(seed_crop("minecraft:wheat_seeds"), Some("minecraft:wheat"));
        assert_eq!(seed_crop("minecraft:carrot"), Some("minecraft:carrots"));
        assert_eq!(seed_crop("minecraft:potato"), Some("minecraft:potatoes"));
        assert_eq!(seed_crop("minecraft:beetroot_seeds"), Some("minecraft:beetroots"));
        assert!(is_crop("minecraft:wheat") && !is_crop("minecraft:pumpkin_stem"));
    }
}
