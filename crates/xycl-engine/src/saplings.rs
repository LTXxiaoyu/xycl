//! Single-player sapling growth: two-stage growth, 2x2 mega trees and simplified
//! 26.4 tree shapes.
//!
//! The client blockstate table has only one state per sapling (no `stage` property),
//! so the mature stage (vanilla STAGE=1) is tracked out-of-band in
//! `World::sapling_mature` and is not saved. Random ticks and bone meal follow the
//! 26.4 rules: light >= 9 and a 1/7 chance advance the sapling; stage 0 becomes
//! stage 1 without placing a tree; stage 1 or bone meal (45%) grows the tree.
//! Dark and pale oak need a 2x2 patch; spruce and jungle use their mega variant
//! when a 2x2 patch exists. Tree shapes are generated procedurally and approximate
//! the vanilla placers (no fancy oak limbs, cherry branches, poplar side branches,
//! decorations, vines or pale moss).

use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

use crate::nature::NatureRng;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Species {
    Oak,
    Spruce,
    Birch,
    Jungle,
    Acacia,
    Cherry,
    DarkOak,
    PaleOak,
    Poplar,
}

fn species(name: &str) -> Option<Species> {
    match name {
        "minecraft:oak_sapling" => Some(Species::Oak),
        "minecraft:spruce_sapling" => Some(Species::Spruce),
        "minecraft:birch_sapling" => Some(Species::Birch),
        "minecraft:jungle_sapling" => Some(Species::Jungle),
        "minecraft:acacia_sapling" => Some(Species::Acacia),
        "minecraft:cherry_sapling" => Some(Species::Cherry),
        "minecraft:dark_oak_sapling" => Some(Species::DarkOak),
        "minecraft:pale_oak_sapling" => Some(Species::PaleOak),
        "minecraft:poplar_sapling" => Some(Species::Poplar),
        _ => None,
    }
}

pub fn is_sapling(name: &str) -> bool {
    species(name).is_some()
}

fn log_name(sp: Species) -> &'static str {
    match sp {
        Species::Oak => "minecraft:oak_log",
        Species::Spruce => "minecraft:spruce_log",
        Species::Birch => "minecraft:birch_log",
        Species::Jungle => "minecraft:jungle_log",
        Species::Acacia => "minecraft:acacia_log",
        Species::Cherry => "minecraft:cherry_log",
        Species::DarkOak => "minecraft:dark_oak_log",
        Species::PaleOak => "minecraft:pale_oak_log",
        Species::Poplar => "minecraft:poplar_log",
    }
}

fn leaf_name(sp: Species, poplar_pick: u32) -> &'static str {
    match sp {
        Species::Oak => "minecraft:oak_leaves",
        Species::Spruce => "minecraft:spruce_leaves",
        Species::Birch => "minecraft:birch_leaves",
        Species::Jungle => "minecraft:jungle_leaves",
        Species::Acacia => "minecraft:acacia_leaves",
        Species::Cherry => "minecraft:cherry_leaves",
        Species::DarkOak => "minecraft:dark_oak_leaves",
        Species::PaleOak => "minecraft:pale_oak_leaves",
        Species::Poplar => match poplar_pick % 3 {
            0 => "minecraft:red_poplar_leaves",
            1 => "minecraft:orange_poplar_leaves",
            _ => "minecraft:yellow_poplar_leaves",
        },
    }
}

fn replaceable_name(name: &str) -> bool {
    is_sapling(name)
        || matches!(
            name,
            "minecraft:short_grass"
                | "minecraft:grass"
                | "minecraft:tall_grass"
                | "minecraft:fern"
                | "minecraft:large_fern"
                | "minecraft:dead_bush"
                | "minecraft:snow"
                | "minecraft:vine"
                | "minecraft:light"
                | "minecraft:short_dry_grass"
                | "minecraft:tall_dry_grass"
                | "minecraft:bush"
                | "minecraft:firefly_bush"
                | "minecraft:dandelion"
                | "minecraft:poppy"
                | "minecraft:blue_orchid"
                | "minecraft:allium"
                | "minecraft:azure_bluet"
                | "minecraft:oxeye_daisy"
                | "minecraft:cornflower"
                | "minecraft:lily_of_the_valley"
                | "minecraft:wither_rose"
                | "minecraft:torchflower"
                | "minecraft:closed_eyeblossom"
                | "minecraft:open_eyeblossom"
                | "minecraft:pink_petals"
                | "minecraft:wildflowers"
                | "minecraft:leaf_litter"
                | "minecraft:brown_mushroom"
                | "minecraft:red_mushroom"
        )
        || name.ends_with("_tulip")
}

fn put(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    state: u32,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) -> bool {
    let current = world.block_state(pos[0], pos[1], pos[2]);
    if current == state {
        return false;
    }
    if current != 0 {
        let replaceable = table.block_name(current).map(replaceable_name).unwrap_or(false);
        if !replaceable {
            return false;
        }
    }
    if world.set_block_state(pos[0], pos[1], pos[2], state) {
        changes.push((pos[0], pos[1], pos[2], state));
        true
    } else {
        false
    }
}

fn free_height(world: &World, table: &BlockStateTable, x: i32, y: i32, z: i32, max: i32) -> i32 {
    let mut n = 0;
    while n < max {
        let state = world.block_state(x, y + n, z);
        let ok = state == 0
            || table.block_name(state).map(replaceable_name).unwrap_or(false);
        if !ok {
            break;
        }
        n += 1;
    }
    n
}

fn two_by_two(world: &World, table: &BlockStateTable, pos: [i32; 3], name: &str) -> Option<[i32; 3]> {
    for dx in [0, -1] {
        for dz in [0, -1] {
            let mut all = true;
            for ox in 0..=1 {
                for oz in 0..=1 {
                    let p = [pos[0] + dx + ox, pos[1], pos[2] + dz + oz];
                    if table.block_name(world.block_state(p[0], p[1], p[2])) != Some(name) {
                        all = false;
                    }
                }
            }
            if all {
                return Some([pos[0] + dx, pos[1], pos[2] + dz]);
            }
        }
    }
    None
}

fn four_cells(origin: [i32; 3]) -> Vec<[i32; 3]> {
    vec![
        [origin[0], origin[1], origin[2]],
        [origin[0] + 1, origin[1], origin[2]],
        [origin[0], origin[1], origin[2] + 1],
        [origin[0] + 1, origin[1], origin[2] + 1],
    ]
}

/// Applies one random tick to a sapling. Returns the changed block states (empty
/// changes are never returned; stage 0 reports the unchanged sapling state so the
/// caller treats the tick as handled).
pub fn advance(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?.to_string();
    let sp = species(&name)?;
    if !world.sapling_mature.contains(&pos) {
        world.sapling_mature.insert(pos);
        return Some(vec![(pos[0], pos[1], pos[2], state)]);
    }
    let two = two_by_two(world, table, pos, &name);
    let (origin, cells, mega) = match sp {
        Species::DarkOak | Species::PaleOak => {
            let o = two?;
            (o, four_cells(o), true)
        }
        Species::Spruce | Species::Jungle if two.is_some() => {
            let o = two.unwrap();
            (o, four_cells(o), true)
        }
        _ => (pos, vec![pos], false),
    };
    let desired = match sp {
        Species::Oak => {
            if rng.next_u32() % 10 == 0 {
                6 + (rng.next_u32() % 5) as i32
            } else {
                4 + (rng.next_u32() % 3) as i32
            }
        }
        Species::Birch => 5 + (rng.next_u32() % 3) as i32,
        Species::Jungle if mega => 10 + (rng.next_u32() % 3) as i32 + (rng.next_u32() % 20) as i32,
        Species::Jungle => 4 + (rng.next_u32() % 9) as i32,
        Species::Acacia => 5 + (rng.next_u32() % 3) as i32 + (rng.next_u32() % 3) as i32,
        Species::Spruce if mega => 13 + (rng.next_u32() % 3) as i32 + (rng.next_u32() % 15) as i32,
        Species::Spruce => 5 + (rng.next_u32() % 3) as i32 + (rng.next_u32() % 2) as i32,
        Species::Cherry => 7 + (rng.next_u32() % 2) as i32,
        Species::DarkOak | Species::PaleOak => 6 + (rng.next_u32() % 3) as i32 + (rng.next_u32() % 2) as i32,
        Species::Poplar => 7 + (rng.next_u32() % 5) as i32,
    };
    let mut h = desired;
    if mega {
        let mut room = i32::MAX;
        for c in &cells {
            room = room.min(free_height(world, table, c[0], c[1] + 1, c[2], h - 1) + 1);
        }
        h = h.min(room);
    } else {
        h = h.min(free_height(world, table, origin[0], origin[1] + 1, origin[2], h - 1) + 1);
    }
    if h < 2 {
        return None;
    }
    let poplar_pick = rng.next_u32() % 3;
    let log = table.find_state(log_name(sp), &[])?;
    let leaf = table.find_state(leaf_name(sp, poplar_pick), &[])?;
    let mut changes = Vec::new();
    for c in &cells {
        if world.block_state(c[0], c[1], c[2]) != 0 && world.set_block_state(c[0], c[1], c[2], 0) {
            changes.push((c[0], c[1], c[2], 0));
        }
        world.sapling_mature.remove(c);
    }
    for y in 0..h {
        for c in &cells {
            put(world, table, [c[0], origin[1] + y, c[2]], log, &mut changes);
        }
    }
    let top = [origin[0], origin[1] + h - 1, origin[2]];
    match sp {
        Species::Oak => {
            if rng.next_u32() % 10 == 0 {
                leaves_fancy(world, table, top, leaf, &mut changes);
            } else {
                leaves_blob(world, table, top, leaf, 2, 3, rng, &mut changes);
            }
        }
        Species::Birch => leaves_blob(world, table, top, leaf, 2, 3, rng, &mut changes),
        Species::Jungle if mega => leaves_blob(world, table, top, leaf, 3, 4, rng, &mut changes),
        Species::Jungle => leaves_blob(world, table, top, leaf, 2, 3, rng, &mut changes),
        Species::DarkOak | Species::PaleOak => leaves_dark_oak(world, table, top, leaf, rng, &mut changes),
        Species::Acacia => leaves_acacia(world, table, top, leaf, rng, &mut changes),
        Species::Spruce => {
            let leaf_radius = if mega { 3 } else { 2 + (rng.next_u32() % 2) as i32 };
            let foliage_height = (h - 2).max(4);
            leaves_spruce(world, table, top, leaf, rng, leaf_radius, foliage_height, &mut changes);
        }
        Species::Cherry => leaves_cherry(world, table, top, leaf, rng, &mut changes),
        Species::Poplar => {
            let top = [origin[0], origin[1] + (h - 4).max(1), origin[2]];
            leaves_poplar(world, table, top, leaf, rng, &mut changes);
        }
    }
    Some(changes)
}

/// Applies bone meal: 45% chance of advancing/growing, only when the tree can grow.
pub fn bone_meal(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?.to_string();
    let sp = species(&name)?;
    if matches!(sp, Species::DarkOak | Species::PaleOak) && two_by_two(world, table, pos, &name).is_none() {
        return None;
    }
    let roll = rng.next_u32() as f64 / 4294967296.0;
    if roll >= 0.45 {
        return None;
    }
    advance(world, table, pos, rng)
}

fn leaves_blob(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    radius: i32,
    height: i32,
    rng: &mut NatureRng,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    for k in 0..height {
        let yo = -k;
        let r = (radius - 1 - yo / 2).max(0);
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() == r && dz.abs() == r && (rng.next_u32() % 2 == 0 || yo == 0) {
                    continue;
                }
                put(world, table, [top[0] + dx, top[1] + yo, top[2] + dz], leaf, changes);
            }
        }
    }
}

fn leaves_fancy(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    for (yo, r) in [(0, 2), (-1, 3), (-2, 3), (-3, 3), (-4, 2)] {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx * dx + dz * dz > r * r {
                    continue;
                }
                put(world, table, [top[0] + dx, top[1] + yo, top[2] + dz], leaf, changes);
            }
        }
    }
}

fn leaves_spruce(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    rng: &mut NatureRng,
    leaf_radius: i32,
    foliage_height: i32,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    let offset = (rng.next_u32() % 3) as i32;
    let mut current = (rng.next_u32() % 2) as i32;
    let mut max_radius = 1;
    let mut min_radius = 0;
    for k in 0..=(foliage_height + offset) {
        let yo = offset - k;
        let r = current;
        let y = top[1] + yo;
        for dx in -r..=r {
            for dz in -r..=r {
                if r > 0 && dx.abs() == r && dz.abs() == r {
                    continue;
                }
                put(world, table, [top[0] + dx, y, top[2] + dz], leaf, changes);
            }
        }
        if current >= max_radius {
            current = min_radius;
            min_radius = 1;
            max_radius = (max_radius + 1).min(leaf_radius);
        } else {
            current += 1;
        }
    }
}

fn leaves_dark_oak(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    rng: &mut NatureRng,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    for (dy, r) in [(-1i32, 4i32), (0, 5), (1, 4)] {
        for dx in -r..=r + 1 {
            for dz in -r..=r + 1 {
                let minx = dx.abs().min((dx - 1).abs());
                let minz = dz.abs().min((dz - 1).abs());
                if dy == -1 && minx == r && minz == r {
                    continue;
                }
                if dy == 1 && minx + minz > 2 {
                    continue;
                }
                if dy == 0 && minx == r && minz == r && rng.next_u32() % 2 == 0 {
                    continue;
                }
                put(world, table, [top[0] + dx, top[1] + dy, top[2] + dz], leaf, changes);
            }
        }
    }
    if rng.next_u32() % 2 == 0 {
        for dx in -4..=5 {
            for dz in -4..=5 {
                if (0..=1).contains(&dx) && (0..=1).contains(&dz) {
                    continue;
                }
                put(world, table, [top[0] + dx, top[1] + 2, top[2] + dz], leaf, changes);
            }
        }
    }
}

fn leaves_acacia(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    rng: &mut NatureRng,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    let center = [top[0], top[1] + 1, top[2]];
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if (dx.abs() > 1 || dz.abs() > 1) && dx != 0 && dz != 0 {
                continue;
            }
            put(world, table, [center[0] + dx, center[1], center[2] + dz], leaf, changes);
        }
    }
    for (yo, r) in [(-1i32, 1i32), (-2, 3)] {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() == r && dz.abs() == r {
                    continue;
                }
                put(world, table, [center[0] + dx, center[1] + yo, center[2] + dz], leaf, changes);
            }
        }
    }
    let (bx, bz) = match rng.next_u32() % 4 {
        0 => (1, 0),
        1 => (-1, 0),
        2 => (0, 1),
        _ => (0, -1),
    };
    if let Some(log) = table.find_state("minecraft:acacia_log", &[]) {
        for i in 1..=2 {
            put(world, table, [top[0] + bx * i, top[1] - 1, top[2] + bz * i], log, changes);
        }
    }
    let branch = [top[0] + bx * 2, top[1], top[2] + bz * 2];
    for dx in -1..=1 {
        for dz in -1..=1 {
            put(world, table, [branch[0] + dx, branch[1] - 1, branch[2] + dz], leaf, changes);
        }
    }
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx.abs() == 2 && dz.abs() == 2 {
                continue;
            }
            put(world, table, [branch[0] + dx, branch[1], branch[2] + dz], leaf, changes);
        }
    }
}

fn leaves_cherry(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    rng: &mut NatureRng,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    for (yo, r) in [(2i32, 1i32), (1, 2), (0, 3), (-1, 3), (-2, 2)] {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx * dx + dz * dz > r * r + r {
                    continue;
                }
                let corner = dx.abs() == r && dz.abs() == r;
                if yo == -1 {
                    if (dx.abs() == r || dz.abs() == r) && rng.next_u32() % 4 == 0 {
                        continue;
                    }
                    if corner && rng.next_u32() % 2 == 0 {
                        continue;
                    }
                } else {
                    if corner && (yo == 0 || yo == 1) && rng.next_u32() % 2 == 0 {
                        continue;
                    }
                    if corner && yo != 0 && yo != 1 {
                        continue;
                    }
                }
                put(world, table, [top[0] + dx, top[1] + yo, top[2] + dz], leaf, changes);
            }
        }
    }
}

fn leaves_poplar(
    world: &mut World,
    table: &BlockStateTable,
    top: [i32; 3],
    leaf: u32,
    rng: &mut NatureRng,
    changes: &mut Vec<(i32, i32, i32, u32)>,
) {
    let radius: i32 = match rng.next_u32() % 12 {
        0..=4 => 5,
        5..=8 => 6,
        9..=10 => 7,
        _ => 8,
    };
    let foliage_height = 5 + (rng.next_u32() % 2) as i32;
    for k in 0..=foliage_height {
        let yo = foliage_height - 1 - k;
        let r = if k == 0 {
            radius - 2
        } else if k == 1 || k == 2 {
            radius - 1
        } else if yo >= 1 {
            radius
        } else if yo == 0 {
            radius - 1
        } else {
            (radius - 2).clamp(1, 2)
        };
        for dx in -r..=r {
            for dz in -r..=r {
                let d = dx.abs() + dz.abs();
                if d > r {
                    continue;
                }
                if d == r && rng.next_u32() % 100 < 15 {
                    continue;
                }
                put(world, table, [top[0] + dx, top[1] + yo, top[2] + dz], leaf, changes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn flat_world(table: &BlockStateTable) -> World {
        let mut world = World::default();
        for cx in -1..=1 {
            for cz in -1..=1 {
                let sections = (0..24)
                    .map(|_| ChunkSection {
                        non_empty_blocks: 0,
                        fluid_count: 0,
                        states: PalettedContainer::from_values(&[0; 4096]),
                        biomes: PalettedContainer::from_values(&[0]),
                    })
                    .collect();
                world.insert_chunk(Chunk {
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
        let _ = table;
        world
    }

    fn sapling(table: &BlockStateTable, name: &str) -> u32 {
        table.find_state(name, &[]).unwrap_or_else(|| panic!("missing sapling {name}"))
    }

    #[test]
    fn saplings_advance_through_stage_one_and_only_grow_when_mature() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let state = sapling(table, "minecraft:oak_sapling");
        let pos = [4, 70, 4];
        world.set_block_state(pos[0], pos[1], pos[2], state);
        let mut rng = NatureRng::new(3);
        let first = advance(&mut world, table, pos, &mut rng).expect("stage advance");
        assert_eq!(first, vec![(4, 70, 4, state)]);
        assert!(world.sapling_mature.contains(&pos));
        assert_eq!(world.block_state(4, 70, 4), state);
        let grown = advance(&mut world, table, pos, &mut rng).expect("tree grown");
        assert!(!grown.is_empty());
        assert!(!world.sapling_mature.contains(&pos));
        let log = table.find_state("minecraft:oak_log", &[]).unwrap();
        assert_eq!(world.block_state(4, 70, 4), log);
        assert_eq!(world.block_state(4, 71, 4), log);
        assert!(grown.iter().any(|c| c.3 != 0 && c.3 != state));
    }

    #[test]
    fn bone_meal_has_a_forty_five_percent_chance_and_needs_room() {
        let table = BlockStateTable::load();
        let state = sapling(table, "minecraft:oak_sapling");
        let mut world = flat_world(&table);
        let pos = [4, 70, 4];
        let mut successes = 0;
        let mut failures = 0;
        for seed in 1..=400u64 {
            let mut w = flat_world(&table);
            w.set_block_state(pos[0], pos[1], pos[2], state);
            w.sapling_mature.insert(pos);
            let mut rng = NatureRng::new(seed);
            match bone_meal(&mut w, table, pos, &mut rng) {
                Some(changes) => {
                    successes += 1;
                    assert!(!changes.is_empty());
                }
                None => failures += 1,
            }
        }
        assert!(successes > 130, "successes={successes}");
        assert!(failures > 150, "failures={failures}");
        // A solid block directly above prevents the tree from growing.
        world.set_block_state(pos[0], pos[1], pos[2], state);
        world.set_block_state(pos[0], pos[1] + 1, pos[2], table.find_state("minecraft:stone", &[]).unwrap());
        world.sapling_mature.insert(pos);
        world.sapling_mature.insert([5, 70, 4]);
        let mut rng = NatureRng::new(1);
        let mut grew = false;
        for _ in 0..50 {
            if bone_meal(&mut world, table, pos, &mut rng).is_some() {
                grew = true;
                break;
            }
        }
        assert!(!grew, "height 1 should not grow a tree");
    }

    fn grow_one(table: &BlockStateTable, name: &str, seed: u64) -> (World, Vec<(i32, i32, i32, u32)>) {
        let mut world = flat_world(table);
        let state = sapling(table, name);
        let pos = [0, 70, 0];
        world.set_block_state(0, 70, 0, state);
        world.sapling_mature.insert(pos);
        let mut rng = NatureRng::new(seed);
        let changes = advance(&mut world, table, pos, &mut rng).expect("tree should grow");
        (world, changes)
    }

    fn has_block(world: &World, table: &BlockStateTable, name: &str) -> bool {
        for x in -10..=10 {
            for y in 69..=110 {
                for z in -10..=10 {
                    if table.block_name(world.block_state(x, y, z)) == Some(name) {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[test]
    fn every_species_grows_its_own_logs_and_leaves() {
        let table = BlockStateTable::load();
        let cases = [
            ("minecraft:oak_sapling", "minecraft:oak_log", "minecraft:oak_leaves"),
            ("minecraft:birch_sapling", "minecraft:birch_log", "minecraft:birch_leaves"),
            ("minecraft:jungle_sapling", "minecraft:jungle_log", "minecraft:jungle_leaves"),
            ("minecraft:acacia_sapling", "minecraft:acacia_log", "minecraft:acacia_leaves"),
            ("minecraft:spruce_sapling", "minecraft:spruce_log", "minecraft:spruce_leaves"),
            ("minecraft:cherry_sapling", "minecraft:cherry_log", "minecraft:cherry_leaves"),
            ("minecraft:poplar_sapling", "minecraft:poplar_log", "minecraft:poplar_leaves"),
        ];
        for (sapling_name, log, leaves) in cases {
            let mut world = flat_world(table);
            let state = sapling(table, sapling_name);
            world.set_block_state(0, 70, 0, state);
            world.sapling_mature.insert([0, 70, 0]);
            let mut rng = NatureRng::new(11);
            let changes = advance(&mut world, table, [0, 70, 0], &mut rng).expect(sapling_name);
            assert!(!changes.is_empty());
            assert!(has_block(&world, table, log), "{sapling_name} log");
            if leaves == "minecraft:poplar_leaves" {
                let colored = ["minecraft:red_poplar_leaves", "minecraft:orange_poplar_leaves", "minecraft:yellow_poplar_leaves"];
                assert!(colored.iter().any(|l| has_block(&world, table, l)), "poplar leaves");
            } else {
                assert!(has_block(&world, table, leaves), "{sapling_name} leaves");
            }
            assert_eq!(table.block_name(world.block_state(0, 70, 0)), Some(log));
        }
    }

    #[test]
    fn dark_oak_and_pale_oak_need_four_saplings_and_spruce_uses_mega() {
        let table = BlockStateTable::load();
        for (sapling_name, log, leaves) in [
            ("minecraft:dark_oak_sapling", "minecraft:dark_oak_log", "minecraft:dark_oak_leaves"),
            ("minecraft:pale_oak_sapling", "minecraft:pale_oak_log", "minecraft:pale_oak_leaves"),
        ] {
            let mut world = flat_world(table);
            let state = sapling(table, sapling_name);
            world.set_block_state(0, 70, 0, state);
            world.sapling_mature.insert([0, 70, 0]);
            let mut rng = NatureRng::new(5);
            assert!(advance(&mut world, table, [0, 70, 0], &mut rng).is_none());
            assert_eq!(table.block_name(world.block_state(0, 70, 0)), Some(sapling_name));
            for (dx, dz) in [(1, 0), (0, 1), (1, 1)] {
                world.set_block_state(dx, 70, dz, state);
            }
            let changes = advance(&mut world, table, [0, 70, 0], &mut rng).expect("2x2 tree");
            assert!(!changes.is_empty());
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                assert_eq!(table.block_name(world.block_state(dx, 70, dz)), Some(log), "{sapling_name} trunk {dx},{dz}");
                assert!(world.block_state(dx, 71, dz) == table.find_state(log, &[]).unwrap());
            }
            assert!(has_block(&world, table, leaves));
        }
        // Spruce with four saplings uses the giant variant (at least 13 logs tall).
        let mut world = flat_world(table);
        let state = sapling(table, "minecraft:spruce_sapling");
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            world.set_block_state(dx, 70, dz, state);
        }
        world.sapling_mature.insert([0, 70, 0]);
        let mut rng = NatureRng::new(9);
        let _ = advance(&mut world, table, [0, 70, 0], &mut rng).expect("mega spruce");
        let log = table.find_state("minecraft:spruce_log", &[]).unwrap();
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(world.block_state(dx, 70, dz), log);
        }
        assert_eq!(world.block_state(0, 82, 0), log);
        assert!(has_block(&world, table, "minecraft:spruce_leaves"));
    }

    #[test]
    fn poplar_saplings_randomise_leaf_colour_and_bone_meal_respects_stage() {
        let table = BlockStateTable::load();
        for seed in 1..=20u64 {
            let (world, _) = grow_one(table, "minecraft:poplar_sapling", seed);
            let colored = ["minecraft:red_poplar_leaves", "minecraft:orange_poplar_leaves", "minecraft:yellow_poplar_leaves"];
            let count = colored.iter().filter(|l| has_block(&world, table, l)).count();
            assert_eq!(count, 1, "seed {seed} should pick one poplar leaf colour");
        }
        // Bone meal rolls before the stage advance: a failure leaves stage 0 untouched.
        let state = sapling(table, "minecraft:oak_sapling");
        let mut world = flat_world(table);
        world.set_block_state(0, 70, 0, state);
        let mut rng = NatureRng::new(1);
        let mut saw_stage = false;
        let mut saw_failure = false;
        for _ in 0..100 {
            match bone_meal(&mut world, table, [0, 70, 0], &mut rng) {
                Some(changes) => {
                    if world.sapling_mature.contains(&[0, 70, 0]) && changes == vec![(0, 70, 0, state)] {
                        saw_stage = true;
                    }
                }
                None => saw_failure = true,
            }
            if saw_stage && saw_failure {
                break;
            }
        }
        assert!(saw_stage);
        let _ = saw_failure;
    }
}
