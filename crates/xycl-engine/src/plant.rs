//! Single-player random ticks for sugar cane, cactus, bamboo and kelp.
//!
//! Rules follow Minecraft 26.4: sugar cane and cactus increment `age` (0..15)
//! and grow a new block above at age 15 (up to height 3); cactus at age 8 may
//! grow a cactus flower (10% below height 3, 25% at height 3). Bamboo saplings
//! and stalks (stage 0) grow on a 1/3 random tick with light >= 9, up to height
//! 16, painting leaf states on the two blocks below; kelp heads (age < 25) grow
//! into water with 14% chance and turn the old head into kelp_plant.
//!
//! Neighbour updates are approximated on random ticks: unsupported plants are
//! destroyed and drop their item.

use crate::nature::{NatureOutcome, NatureRng};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const HORIZONTAL: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

pub const SUPPORTS_SUGAR_CANE: [&str; 13] = [
    "minecraft:coarse_dirt", "minecraft:dirt", "minecraft:grass_block", "minecraft:moss_block",
    "minecraft:mud", "minecraft:muddy_mangrove_roots", "minecraft:mycelium", "minecraft:pale_moss_block",
    "minecraft:podzol", "minecraft:rooted_dirt", "minecraft:red_sand", "minecraft:sand",
    "minecraft:suspicious_sand",
];
pub const SUPPORTS_CACTUS: [&str; 3] = ["minecraft:red_sand", "minecraft:sand", "minecraft:suspicious_sand"];
pub const SUPPORTS_BAMBOO: [&str; 17] = [
    "minecraft:bamboo", "minecraft:bamboo_sapling", "minecraft:coarse_dirt", "minecraft:dirt",
    "minecraft:grass_block", "minecraft:gravel", "minecraft:moss_block", "minecraft:mud",
    "minecraft:muddy_mangrove_roots", "minecraft:mycelium", "minecraft:pale_moss_block",
    "minecraft:podzol", "minecraft:red_sand", "minecraft:rooted_dirt", "minecraft:sand",
    "minecraft:suspicious_gravel", "minecraft:suspicious_sand",
];

pub fn is_plant(name: &str) -> bool {
    matches!(name, "minecraft:sugar_cane" | "minecraft:cactus" | "minecraft:bamboo" | "minecraft:bamboo_sapling" | "minecraft:kelp" | "minecraft:kelp_plant")
}

fn age_of(table: &BlockStateTable, state: u32) -> i32 {
    parse_props(table.variant_key(state)).get("age").and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn is_liquid(name: &str) -> bool {
    matches!(name, "minecraft:water" | "minecraft:lava")
}

pub fn sugar_cane_can_survive(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    let below = world.block_state(x, y - 1, z);
    let below_name = table.block_name(below).unwrap_or("");
    if below_name == "minecraft:sugar_cane" {
        return true;
    }
    if !SUPPORTS_SUGAR_CANE.contains(&below_name) {
        return false;
    }
    for [dx, dz] in HORIZONTAL {
        let side = world.block_state(x + dx, y - 1, z + dz);
        let side_name = table.block_name(side).unwrap_or("");
        if side_name == "minecraft:water" || side_name == "minecraft:frosted_ice" {
            return true;
        }
    }
    false
}

pub fn cactus_can_survive(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    for [dx, dz] in HORIZONTAL {
        let side = world.block_state(x + dx, y, z + dz);
        let is_solid = solids.get(side as usize).copied().unwrap_or(false);
        if is_solid || table.block_name(side) == Some("minecraft:lava") {
            return false;
        }
    }
    let below = world.block_state(x, y - 1, z);
    let below_name = table.block_name(below).unwrap_or("");
    let attached = below_name == "minecraft:cactus" || SUPPORTS_CACTUS.contains(&below_name);
    let above_name = table.block_name(world.block_state(x, y + 1, z)).unwrap_or("");
    attached && !is_liquid(above_name)
}

pub fn bamboo_can_survive(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let below_name = table.block_name(world.block_state(pos[0], pos[1] - 1, pos[2])).unwrap_or("");
    SUPPORTS_BAMBOO.contains(&below_name)
}

/// 26.4 BambooStalkBlock.getStateForPlacement (also used by the bamboo item).
pub fn bamboo_placement(table: &BlockStateTable, world: &World, pos: [i32; 3]) -> Option<u32> {
    let [x, y, z] = pos;
    let below = world.block_state(x, y - 1, z);
    let below_name = table.block_name(below)?;
    if !SUPPORTS_BAMBOO.contains(&below_name) {
        return None;
    }
    let bamboo = |age: &str, leaves: &str, stage: &str| {
        table.find_state("minecraft:bamboo", &[("age", age), ("leaves", leaves), ("stage", stage)])
    };
    if below_name == "minecraft:bamboo_sapling" {
        return bamboo("0", "none", "0");
    }
    if below_name == "minecraft:bamboo" {
        let age = if age_of(table, below) > 0 { "1" } else { "0" };
        return bamboo(age, "none", "0");
    }
    let above = world.block_state(x, y + 1, z);
    if table.block_name(above) == Some("minecraft:bamboo") {
        let age = if age_of(table, above) > 0 { "1" } else { "0" };
        return bamboo(age, "none", "0");
    }
    table.find_state("minecraft:bamboo_sapling", &[])
}

fn destroy(world: &mut World, out: &mut NatureOutcome, pos: [i32; 3], item: &str) -> bool {
    if world.set_block_state(pos[0], pos[1], pos[2], 0) {
        out.changes.push((pos[0], pos[1], pos[2], 0));
    out.drops.push((pos[0], pos[1], pos[2], item.to_string(), 1));
        true
    } else {
        false
    }
}

fn set_with(world: &mut World, table: &BlockStateTable, pos: [i32; 3], state: u32, overrides: &[(&str, &str)], out: &mut NatureOutcome) -> bool {
    let Some(next) = table.state_with(state, overrides) else { return false; };
    if world.set_block_state(pos[0], pos[1], pos[2], next) {
        out.changes.push((pos[0], pos[1], pos[2], next));
        true
    } else {
        false
    }
}

fn sugar_cane_tick(world: &mut World, table: &BlockStateTable, pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) {
    let [x, y, z] = pos;
    if !sugar_cane_can_survive(world, table, pos) {
        destroy(world, out, pos, "minecraft:sugar_cane");
        return;
    }
    if world.block_state(x, y + 1, z) != 0 {
        return;
    }
    let mut height = 1;
    while table.block_name(world.block_state(x, y - height, z)) == Some("minecraft:sugar_cane") {
        height += 1;
    }
    if height >= 3 {
        return;
    }
    let state = world.block_state(x, y, z);
    let age = age_of(table, state);
    if age == 15 {
        let Some(fresh) = table.find_state("minecraft:sugar_cane", &[("age", "0")]) else { return; };
        if world.set_block_state(x, y + 1, z, fresh) {
            out.changes.push((x, y + 1, z, fresh));
            set_with(world, table, pos, state, &[("age", "0")], out);
        }
    } else {
        let next = (age + 1).to_string();
        set_with(world, table, pos, state, &[("age", next.as_str())], out);
    }
    let _ = rng;
}

fn cactus_tick(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) {
    let [x, y, z] = pos;
    if !cactus_can_survive(world, table, solids, pos) {
        destroy(world, out, pos, "minecraft:cactus");
        return;
    }
    if world.block_state(x, y + 1, z) != 0 {
        return;
    }
    let state = world.block_state(x, y, z);
    let age = age_of(table, state);
    let mut height = 1;
    let mut stop = false;
    while table.block_name(world.block_state(x, y - height, z)) == Some("minecraft:cactus") {
        height += 1;
        if height == 3 && age == 15 {
            stop = true;
            break;
        }
    }
    if stop {
        return;
    }
    if age == 8 && cactus_can_survive(world, table, solids, [x, y + 1, z]) {
        let chance = if height >= 3 { 0.25f32 } else { 0.1f32 };
        if rng.next_f32() <= chance {
            if let Some(flower) = table.find_state("minecraft:cactus_flower", &[]) {
                if world.set_block_state(x, y + 1, z, flower) {
                    out.changes.push((x, y + 1, z, flower));
                }
            }
        }
    } else if age == 15 && height < 3 {
        let Some(fresh) = table.find_state("minecraft:cactus", &[("age", "0")]) else { return; };
        if world.set_block_state(x, y + 1, z, fresh) {
            out.changes.push((x, y + 1, z, fresh));
            set_with(world, table, pos, state, &[("age", "0")], out);
        }
    }
    if age < 15 {
        let next = (age + 1).to_string();
        set_with(world, table, pos, state, &[("age", next.as_str())], out);
    }
}

fn bamboo_count_below(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> i32 {
    let mut height = 0;
    while height < 16 && table.block_name(world.block_state(pos[0], pos[1] - height - 1, pos[2])) == Some("minecraft:bamboo") {
        height += 1;
    }
    height
}

fn grow_bamboo(world: &mut World, table: &BlockStateTable, pos: [i32; 3], state: u32, height: i32, rng: &mut NatureRng, out: &mut NatureOutcome) {
    let [x, y, z] = pos;
    let below_state = world.block_state(x, y - 1, z);
    let two_state = world.block_state(x, y - 2, z);
    let below_bamboo = table.block_name(below_state) == Some("minecraft:bamboo");
    let two_bamboo = table.block_name(two_state) == Some("minecraft:bamboo");
    let below_leaves = parse_props(table.variant_key(below_state)).get("leaves").copied().unwrap_or("none");
    let mut leaves = "none";
    if height >= 1 {
        if !below_bamboo || below_leaves == "none" {
            leaves = "small";
        } else {
            leaves = "large";
            if two_bamboo {
                set_with(world, table, [x, y - 1, z], below_state, &[("leaves", "small")], out);
                set_with(world, table, [x, y - 2, z], two_state, &[("leaves", "none")], out);
            }
        }
    }
    let age = if age_of(table, state) == 1 || two_bamboo { "1" } else { "0" };
    let stage = if (height >= 11 && rng.next_f32() < 0.25f32) || height == 15 { "1" } else { "0" };
    let Some(next) = table.find_state("minecraft:bamboo", &[("age", age), ("leaves", leaves), ("stage", stage)]) else { return; };
    if world.set_block_state(x, y + 1, z, next) {
        out.changes.push((x, y + 1, z, next));
    }
}

fn bamboo_tick(world: &mut World, table: &BlockStateTable, pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) {
    let [x, y, z] = pos;
    if !bamboo_can_survive(world, table, pos) {
        destroy(world, out, pos, "minecraft:bamboo");
        return;
    }
    let state = world.block_state(x, y, z);
    if rng.chance(3) && world.block_state(x, y + 1, z) == 0 && bright_above(world, pos) >= 9 {
        if table.block_name(state) == Some("minecraft:bamboo_sapling") {
            let Some(base) = table.find_state("minecraft:bamboo", &[("age", "0"), ("leaves", "none"), ("stage", "0")]) else { return; };
            let Some(top) = table.find_state("minecraft:bamboo", &[("age", "0"), ("leaves", "small"), ("stage", "0")]) else { return; };
            if world.set_block_state(x, y, z, base) {
                out.changes.push((x, y, z, base));
                if world.set_block_state(x, y + 1, z, top) {
                    out.changes.push((x, y + 1, z, top));
                }
            }
        } else if parse_props(table.variant_key(state)).get("stage").copied().unwrap_or("0") == "0" {
            let height = bamboo_count_below(world, table, pos) + 1;
            if height < 16 {
                grow_bamboo(world, table, pos, state, height, rng, out);
            }
        }
    }
}

fn bright_above(world: &World, pos: [i32; 3]) -> u8 {
    let (sky, block) = world.light_at(pos[0], pos[1] + 1, pos[2]);
    sky.max(block)
}

fn kelp_tick(world: &mut World, table: &BlockStateTable, pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let age = age_of(table, state);
    if age >= 25 || rng.next_f32() >= 0.14f32 {
        return;
    }
    if table.block_name(world.block_state(x, y + 1, z)) != Some("minecraft:water") {
        return;
    }
    let next_age = (age + 1).to_string();
    let Some(next) = table.state_with(state, &[("age", next_age.as_str())]) else { return; };
    let Some(body) = table.find_state("minecraft:kelp_plant", &[]) else { return; };
    if world.set_block_state(x, y + 1, z, next) {
        out.changes.push((x, y + 1, z, next));
        if world.set_block_state(x, y, z, body) {
            out.changes.push((x, y, z, body));
        }
    }
}

/// Handles one random tick for a plant block. Returns true when the block was
/// one of the plants handled here.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
) -> bool {
    let name = table.block_name(world.block_state(pos[0], pos[1], pos[2])).unwrap_or("");
    match name {
        "minecraft:sugar_cane" => sugar_cane_tick(world, table, pos, rng, out),
        "minecraft:cactus" => cactus_tick(world, table, solids, pos, rng, out),
        "minecraft:bamboo" | "minecraft:bamboo_sapling" => bamboo_tick(world, table, pos, rng, out),
        "minecraft:kelp" => kelp_tick(world, table, pos, rng, out),
        "minecraft:kelp_plant" => {}
        _ => return false,
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World, Vec<bool>) {
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        for name in ["minecraft:stone", "minecraft:dirt", "minecraft:sand", "minecraft:water"] {
            if let Some(state) = table.find_state(name, &[]) {
                solids[state as usize] = true;
            }
        }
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
        (table, world, solids)
    }

    fn state(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    fn prop(table: &BlockStateTable, state: u32, key: &str) -> String {
        parse_props(table.variant_key(state)).get(key).map(|s| s.to_string()).unwrap_or_default()
    }

    fn find_seed(mut ok: impl FnMut(&mut NatureRng) -> bool) -> u64 {
        for seed in 1..200_000u64 {
            let mut rng = NatureRng::new(seed);
            if ok(&mut rng) {
                return seed;
            }
        }
        panic!("no seed found");
    }

    fn tick(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], seed: u64) -> NatureOutcome {
        let mut rng = NatureRng::new(seed);
        let mut out = NatureOutcome::default();
        assert!(random_tick(world, table, solids, pos, &mut rng, &mut out));
        out
    }

    #[test]
    fn sugar_cane_grows_to_three_blocks_and_breaks_without_support() {
        let (table, mut world, solids) = test_world();
        let cane15 = state(table, "minecraft:sugar_cane", &[("age", "15")]);
        let sand = state(table, "minecraft:sand", &[]);
        let water = state(table, "minecraft:water", &[("level", "0")]);
        world.set_block_state(8, 69, 8, sand);
        world.set_block_state(9, 69, 8, water);
        world.set_block_state(8, 70, 8, cane15);
        let out = tick(&mut world, &table, &solids, [8, 70, 8], 7);
        let top = world.block_state(8, 71, 8);
        assert_eq!(table.block_name(top), Some("minecraft:sugar_cane"));
        assert_eq!(prop(&table, top, "age"), "0");
        assert_eq!(prop(&table, world.block_state(8, 70, 8), "age"), "0");
        assert!(out.changes.iter().any(|c| (c.0, c.1, c.2, c.3) == (8, 71, 8, top)));

        // Second block up counts the cane below: height 2 still grows.
        world.set_block_state(8, 70, 8, state(table, "minecraft:sugar_cane", &[("age", "15")]));
        world.set_block_state(8, 71, 8, cane15);
        tick(&mut world, &table, &solids, [8, 71, 8], 11);
        assert_eq!(table.block_name(world.block_state(8, 72, 8)), Some("minecraft:sugar_cane"));
        assert_eq!(prop(&table, world.block_state(8, 71, 8), "age"), "0");

        // Height 3: age 15 no longer grows and stays at 15.
        world.set_block_state(8, 72, 8, cane15);
        let out = tick(&mut world, &table, &solids, [8, 72, 8], 13);
        assert_eq!(world.block_state(8, 73, 8), 0);
        assert_eq!(prop(&table, world.block_state(8, 72, 8), "age"), "15");
        assert!(out.changes.is_empty());

        // Remove the sand and water support: the bottom cane is destroyed and drops itself.
        world.set_block_state(8, 69, 8, 0);
        world.set_block_state(9, 69, 8, 0);
        world.set_block_state(8, 70, 8, state(table, "minecraft:sugar_cane", &[("age", "0")]));
        let out = tick(&mut world, &table, &solids, [8, 70, 8], 17);
        assert_eq!(world.block_state(8, 70, 8), 0);
        assert!(out.drops.contains(&(8, 70, 8, "minecraft:sugar_cane".to_string(), 1)));
    }

    #[test]
    fn cactus_grows_flowers_and_new_blocks_at_age_boundaries() {
        let (table, mut world, solids) = test_world();
        let sand = state(table, "minecraft:sand", &[]);
        let cactus8 = state(table, "minecraft:cactus", &[("age", "8")]);
        let cactus15 = state(table, "minecraft:cactus", &[("age", "15")]);
        world.set_block_state(8, 69, 8, sand);
        world.set_block_state(8, 70, 8, cactus8);
        // A lucky roll at age 8 grows a cactus flower and still increments age.
        let lucky = find_seed(|rng| rng.next_f32() <= 0.1);
        tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert_eq!(table.block_name(world.block_state(8, 71, 8)), Some("minecraft:cactus_flower"));
        assert_eq!(prop(&table, world.block_state(8, 70, 8), "age"), "9");
        // An unlucky roll leaves the space empty and only increments age.
        world.set_block_state(8, 71, 8, 0);
        world.set_block_state(8, 70, 8, cactus8);
        let unlucky = find_seed(|rng| rng.next_f32() > 0.1);
        tick(&mut world, &table, &solids, [8, 70, 8], unlucky);
        assert_eq!(world.block_state(8, 71, 8), 0);
        assert_eq!(prop(&table, world.block_state(8, 70, 8), "age"), "9");

        // Age 15 at height 1 grows a fresh age 0 cactus above and resets itself.
        world.set_block_state(8, 70, 8, cactus15);
        tick(&mut world, &table, &solids, [8, 70, 8], 23);
        let top = world.block_state(8, 71, 8);
        assert_eq!(table.block_name(top), Some("minecraft:cactus"));
        assert_eq!(prop(&table, top, "age"), "0");
        assert_eq!(prop(&table, world.block_state(8, 70, 8), "age"), "0");

        // A three-tall column: age 15 does nothing, even with an empty block above.
        world.set_block_state(8, 70, 8, state(table, "minecraft:cactus", &[("age", "0")]));
        world.set_block_state(8, 71, 8, state(table, "minecraft:cactus", &[("age", "0")]));
        world.set_block_state(8, 72, 8, cactus15);
        let out = tick(&mut world, &table, &solids, [8, 72, 8], 29);
        assert_eq!(world.block_state(8, 73, 8), 0);
        assert_eq!(prop(&table, world.block_state(8, 72, 8), "age"), "15");
        assert!(out.changes.is_empty());

        // Solid side blocks and liquids above prevent survival.
        world.set_block_state(9, 70, 8, sand);
        assert!(!cactus_can_survive(&world, &table, &solids, [8, 70, 8]));
        world.set_block_state(9, 70, 8, 0);
        world.set_block_state(8, 73, 8, state(table, "minecraft:water", &[("level", "0")]));
        assert!(!cactus_can_survive(&world, &table, &solids, [8, 72, 8]));
    }

    #[test]
    fn bamboo_placement_sapling_growth_and_leaf_stage_rules() {
        let (table, mut world, solids) = test_world();
        let dirt = state(table, "minecraft:dirt", &[]);
        let sapling = state(table, "minecraft:bamboo_sapling", &[]);
        let base = state(table, "minecraft:bamboo", &[("age", "0"), ("leaves", "none"), ("stage", "0")]);
        let top_small = state(table, "minecraft:bamboo", &[("age", "0"), ("leaves", "small"), ("stage", "0")]);
        let age1 = state(table, "minecraft:bamboo", &[("age", "1"), ("leaves", "none"), ("stage", "0")]);
        assert_eq!(bamboo_placement(&table, &world, [8, 70, 8]), None);
        world.set_block_state(8, 69, 8, dirt);
        assert_eq!(bamboo_placement(&table, &world, [8, 70, 8]), Some(sapling));
        world.set_block_state(8, 70, 8, sapling);
        assert_eq!(bamboo_placement(&table, &world, [8, 71, 8]), Some(base));
        world.set_block_state(8, 70, 8, age1);
        assert_eq!(bamboo_placement(&table, &world, [8, 71, 8]), Some(age1));
        world.set_block_state(8, 70, 8, 0);
        world.set_block_state(8, 70, 8, age1);
        assert_eq!(bamboo_placement(&table, &world, [8, 69, 8]), None);
        world.set_block_state(8, 70, 8, dirt);
        world.set_block_state(8, 71, 8, age1);
        assert_eq!(bamboo_placement(&table, &world, [8, 70, 8]), Some(age1));

        // Bamboo sapling: 1/3 roll grows into a stalk with a small-leaf top.
        world.set_block_state(8, 71, 8, 0);
        world.set_block_state(8, 70, 8, sapling);
        let lucky = find_seed(|rng| rng.chance(3));
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert_eq!(world.block_state(8, 70, 8), base);
        assert_eq!(world.block_state(8, 71, 8), top_small);
        assert_eq!(out.changes.len(), 2);

        // Stage 1 stalks are not randomly ticked; stage 0 grows height 1 -> 2.
        world.set_block_state(8, 71, 8, 0);
        world.set_block_state(8, 70, 8, state(table, "minecraft:bamboo", &[("age", "0"), ("leaves", "none"), ("stage", "1")]));
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert!(out.changes.is_empty());
        world.set_block_state(8, 70, 8, base);
        tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert_eq!(world.block_state(8, 71, 8), top_small);

        // A failed 1/3 roll or an occupied block above does not grow.
        world.set_block_state(8, 71, 8, 0);
        let unlucky = find_seed(|rng| !rng.chance(3));
        let out = tick(&mut world, &table, &solids, [8, 70, 8], unlucky);
        assert!(out.changes.is_empty());
        world.set_block_state(8, 71, 8, dirt);
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert!(out.changes.is_empty());
    }

    #[test]
    fn tall_bamboo_sets_leaves_age_and_stage_at_height_boundaries() {
        let (table, mut world, solids) = test_world();
        let dirt = state(table, "minecraft:dirt", &[]);
        let base = state(table, "minecraft:bamboo", &[("age", "0"), ("leaves", "none"), ("stage", "0")]);
        let lucky = find_seed(|rng| rng.chance(3));
        // 10 blocks below -> height 11. The block below has leaves none, so the new top is small
        // and the two blocks below are left untouched.
        world.set_block_state(8, 58, 8, dirt);
        for y in 59..=68 {
            world.set_block_state(8, y, 8, base);
        }
        world.set_block_state(8, 69, 8, base);
        tick(&mut world, &table, &solids, [8, 69, 8], lucky);
        let top = world.block_state(8, 70, 8);
        assert_eq!(table.block_name(top), Some("minecraft:bamboo"));
        assert_eq!(prop(&table, top, "leaves"), "small");
        assert_eq!(prop(&table, top, "age"), "1");
        assert_eq!(prop(&table, world.block_state(8, 68, 8), "leaves"), "none");
        assert_eq!(prop(&table, world.block_state(8, 67, 8), "leaves"), "none");

        // Below has leaves small: the new top gets leaves large and the two blocks below
        // keep/are set to small and none.
        world.set_block_state(8, 70, 8, 0);
        world.set_block_state(8, 69, 8, base);
        let small = state(table, "minecraft:bamboo", &[("age", "0"), ("leaves", "small"), ("stage", "0")]);
        world.set_block_state(8, 68, 8, small);
        world.set_block_state(8, 67, 8, small);
        tick(&mut world, &table, &solids, [8, 69, 8], lucky);
        let top = world.block_state(8, 70, 8);
        assert_eq!(prop(&table, top, "leaves"), "large");
        assert_eq!(prop(&table, world.block_state(8, 68, 8), "leaves"), "small");
        assert_eq!(prop(&table, world.block_state(8, 67, 8), "leaves"), "none");

        // Height 15 always sets stage=1.
        world.set_block_state(8, 70, 8, 0);
        world.set_block_state(8, 54, 8, dirt);
        for y in 55..=69 {
            world.set_block_state(8, y, 8, base);
        }
        tick(&mut world, &table, &solids, [8, 69, 8], lucky);
        let top = world.block_state(8, 70, 8);
        assert_eq!(prop(&table, top, "stage"), "1");
    }

    #[test]
    fn kelp_head_grows_into_water_and_old_head_becomes_plant() {
        let (table, mut world, solids) = test_world();
        let water = state(table, "minecraft:water", &[("level", "0")]);
        let head0 = state(table, "minecraft:kelp", &[("age", "0")]);
        let head25 = state(table, "minecraft:kelp", &[("age", "25")]);
        world.set_block_state(8, 71, 8, water);
        world.set_block_state(8, 70, 8, head0);
        let lucky = find_seed(|rng| rng.next_f32() < 0.14);
        tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert_eq!(table.block_name(world.block_state(8, 71, 8)), Some("minecraft:kelp"));
        assert_eq!(prop(&table, world.block_state(8, 71, 8), "age"), "1");
        assert_eq!(table.block_name(world.block_state(8, 70, 8)), Some("minecraft:kelp_plant"));

        // An unlucky roll leaves everything untouched.
        world.set_block_state(8, 71, 8, water);
        world.set_block_state(8, 70, 8, head0);
        let unlucky = find_seed(|rng| rng.next_f32() >= 0.14);
        let out = tick(&mut world, &table, &solids, [8, 70, 8], unlucky);
        assert!(out.changes.is_empty());
        assert_eq!(world.block_state(8, 70, 8), head0);

        // Age 25 is fully grown and not randomly ticked; non-water above blocks growth.
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        world.set_block_state(8, 70, 8, head25);
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert!(out.changes.is_empty());
        world.set_block_state(8, 70, 8, head0);
        world.set_block_state(8, 71, 8, 0);
        let out = tick(&mut world, &table, &solids, [8, 70, 8], lucky);
        assert!(out.changes.is_empty());
    }

    #[test]
    fn nature_random_ticks_dispatch_plants_with_collision_solids() {
        let (table, mut world, solids) = test_world();
        let cactus = state(table, "minecraft:cactus", &[("age", "0")]);
        world.set_block_state(8, 70, 8, cactus);
        let mut rng = NatureRng::new(5);
        let mut out = NatureOutcome::default();
        crate::nature::tick_block_with_weather(&mut world, &table, [8, 70, 8], &mut rng, &mut out, None, Some(&solids));
        assert_eq!(world.block_state(8, 70, 8), 0);
        assert!(out.drops.contains(&(8, 70, 8, "minecraft:cactus".to_string(), 1)));
    }
}
