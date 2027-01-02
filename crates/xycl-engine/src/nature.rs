//! Single-player random ticks: leaf decay, grass spreading and farmland moisture.
//!
//! Every game tick three random positions are visited in each 16x16x16 section
//! around the player (matching the vanilla three random ticks per section). Leaves
//! without a log within six leaf steps decay (the `persistent` state keeps them
//! alive), grass spreads onto nearby dirt when the light above it is at least 9 and
//! turns back to dirt below light 4, and farmland moisture rises while water is
//! within four horizontal blocks (same level or one above) and drops otherwise,
//! turning into dirt at moisture 0 without water. The leaf `distance` property is
//! not recomputed; logs within six steps are searched directly.

use std::collections::HashSet;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const RANDOM_TICKS_PER_SECTION: u32 = 3;
const LEAF_LOG_DISTANCE: i32 = 6;

/// Small deterministic xorshift generator so tests can reproduce outcomes.
#[derive(Clone, Debug)]
pub struct NatureRng {
    state: u64,
}

impl NatureRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed ^ 0x9E3779B97F4A7C15 | 1 }
    }

    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next() >> 32) as u32
    }

    /// Uniform float in [0, 1) with 24 bits of precision.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    pub fn chance(&mut self, n: u32) -> bool {
        n > 0 && self.next_u32() % n == 0
    }
}

/// Changes and item drops produced by random ticks. Drop items are resolved by the
/// engine (spawned as item entities at the given block position).
#[derive(Default, Debug)]
pub struct NatureOutcome {
    pub changes: Vec<(i32, i32, i32, u32)>,
    pub drops: Vec<(i32, i32, i32, String, i32)>,
}

fn is_log(name: &str) -> bool {
    name.contains("_log") || name.contains("_wood") || name.contains("_stem") || name.contains("_hyphae")
}

fn is_leaves(name: &str) -> bool {
    name.ends_with("_leaves")
}

fn leaf_persistent(table: &BlockStateTable, state: u32) -> bool {
    parse_props(table.variant_key(state)).get("persistent").copied() == Some("true")
}

/// Searches logs through connected leaf blocks up to `distance` steps from the leaf.
fn log_within(world: &World, table: &BlockStateTable, start: [i32; 3], distance: i32) -> bool {
    let mut frontier: Vec<[i32; 3]> = vec![start];
    let mut visited: HashSet<[i32; 3]> = HashSet::new();
    visited.insert(start);
    for _ in 0..distance {
        let mut next: Vec<[i32; 3]> = Vec::new();
        for p in frontier {
            for d in DIRECTIONS {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if !visited.insert(q) { continue; }
                let state = world.block_state(q[0], q[1], q[2]);
                let Some(name) = table.block_name(state) else { continue; };
                if is_log(name) { return true; }
                if is_leaves(name) { next.push(q); }
            }
        }
        if next.is_empty() { break; }
        frontier = next;
    }
    false
}

/// Maps a leaf block to the sapling it can drop (checked against the item registry).
pub fn leaf_sapling(leaf: &str) -> Option<String> {
    let short = leaf.strip_prefix("minecraft:").unwrap_or(leaf);
    let stem = short.strip_suffix("_leaves")?;
    let candidate = match stem {
        "mangrove" => "minecraft:mangrove_propagule".to_string(),
        "azalea" | "flowering_azalea" => "minecraft:azalea".to_string(),
        "pale_oak" => "minecraft:pale_oak_sapling".to_string(),
        other => format!("minecraft:{other}_sapling"),
    };
    if xycl_game::builtin::item_id(&candidate).is_some() { Some(candidate) } else { None }
}

fn water_within(world: &World, table: &BlockStateTable, x: i32, y: i32, z: i32) -> bool {
    for dx in -4..=4i32 {
        for dz in -4..=4i32 {
            for dy in 0..=1i32 {
                let state = world.block_state(x + dx, y + dy, z + dz);
                if table.block_name(state) == Some("minecraft:water") {
                    return true;
                }
            }
        }
    }
    false
}

fn bright(world: &World, x: i32, y: i32, z: i32) -> u8 {
    let (sky, block) = world.light_at(x, y, z);
    sky.max(block)
}

/// Applies the random-tick rules to one block position.
pub fn tick_block(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
) {
    tick_block_inner(world, table, pos, rng, out, None, None);
}

/// Random tick with the current precipitation, used for cauldron filling.
pub fn tick_block_with_weather(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
    precipitation: Option<crate::cauldron::Precipitation>,
    solids: Option<&[bool]>,
) {
    tick_block_inner(world, table, pos, rng, out, precipitation, solids);
}

fn tick_block_inner(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
    precipitation: Option<crate::cauldron::Precipitation>,
    solids: Option<&[bool]>,
) {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let Some(name) = table.block_name(state) else { return; };
    if let Some(solids) = solids {
        if crate::speleothem::random_tick(world, table, solids, pos, rng, out) {
            return;
        }
        if crate::plant::random_tick(world, table, solids, pos, rng, out) {
            return;
        }
    }
    if crate::berry::random_tick(world, table, pos, rng, out) {
        return;
    }
    if crate::cocoa::random_tick(world, table, pos, rng, out) {
        return;
    }
    if crate::amethyst::random_tick(world, table, pos, rng, out) {
        return;
    }
    if crate::copper::random_tick(world, table, pos, rng, out) {
        return;
    }
    if crate::cauldron::is_cauldron(name) {
        if let Some(precip) = precipitation {
            if let Some(next) = crate::cauldron::precipitation_tick(table, state, precip, rng) {
                if world.set_block_state(x, y, z, next) {
                    out.changes.push((x, y, z, next));
                }
            }
        }
        return;
    }
    if crate::crops::is_crop(name) {
        if !crate::crops::on_farmland(world, table, pos) {
            if world.set_block_state(x, y, z, 0) {
                out.changes.push((x, y, z, 0));
                out.drops.push((x, y, z, crate::crops::seed_for_crop(name).to_string(), 1));
            }
        } else if let Some(next) = crate::crops::random_tick(world, table, pos, rng) {
            out.changes.push((x, y, z, next));
        }
        return;
    }
    if crate::crops::is_stem(name) {
        for (cx, cy, cz, next) in crate::crops::stem_random_tick(world, table, pos, rng) {
            out.changes.push((cx, cy, cz, next));
        }
        return;
    }
    if crate::crops::is_attached_stem(name) {
        if let Some((p, next)) = crate::crops::attached_stem_revert(world, table, pos) {
            if world.set_block_state(p[0], p[1], p[2], next) {
                out.changes.push((p[0], p[1], p[2], next));
            }
        }
        return;
    }
    if crate::saplings::is_sapling(name) {
        // Vanilla: light above >= 9 and a 1/7 chance; stage 0 becomes stage 1
        // without growing, stage 1 grows the tree (2x2 for dark/pale oak).
        if bright(world, x, y + 1, z) >= 9 && rng.chance(7) {
            if let Some(changes) = crate::saplings::advance(world, table, pos, rng) {
                for change in changes {
                    out.changes.push(change);
                }
            }
        }
        return;
    }
    if is_leaves(name) {
        if leaf_persistent(table, state) || log_within(world, table, pos, LEAF_LOG_DISTANCE) {
            return;
        }
        if world.set_block_state(x, y, z, 0) {
            out.changes.push((x, y, z, 0));
            let roll = rng.next_u32() % 100;
            if roll < 5 {
                if let Some(sapling) = leaf_sapling(name) {
                    out.drops.push((x, y, z, sapling, 1));
                }
            } else if roll >= 98 {
                out.drops.push((x, y, z, "minecraft:stick".to_string(), 1));
            }
        }
        return;
    }
    if name == "minecraft:grass_block" {
        let light = bright(world, x, y + 1, z);
        if light < 4 {
            if let Some(dirt) = table.find_state("minecraft:dirt", &[]) {
                if world.set_block_state(x, y, z, dirt) {
                    out.changes.push((x, y, z, dirt));
                }
            }
            return;
        }
        if light >= 9 {
            let Some(dirt) = table.find_state("minecraft:dirt", &[]) else { return; };
            let Some(grass) = table.find_state("minecraft:grass_block", &[("snowy", "false")]) else { return; };
            for _ in 0..4 {
                let dx = (rng.next_u32() % 3) as i32 - 1;
                let dy = (rng.next_u32() % 5) as i32 - 3;
                let dz = (rng.next_u32() % 3) as i32 - 1;
                if dx == 0 && dy == 0 && dz == 0 { continue; }
                let (tx, ty, tz) = (x + dx, y + dy, z + dz);
                if ty < -64 || ty > 318 { continue; }
                if world.block_state(tx, ty, tz) != dirt { continue; }
                if world.block_state(tx, ty + 1, tz) != 0 { continue; }
                if bright(world, tx, ty + 1, tz) < 4 { continue; }
                if world.set_block_state(tx, ty, tz, grass) {
                    out.changes.push((tx, ty, tz, grass));
                    break;
                }
            }
        }
        return;
    }
    if name == "minecraft:farmland" {
        let moisture: i32 = parse_props(table.variant_key(state))
            .get("moisture")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let wet = water_within(world, table, x, y, z);
        let next = if wet { (moisture + 1).min(7) } else { moisture - 1 };
        if next <= 0 && !wet {
            if let Some(dirt) = table.find_state("minecraft:dirt", &[]) {
                if world.set_block_state(x, y, z, dirt) {
                    out.changes.push((x, y, z, dirt));
                }
            }
        } else if next != moisture {
            let value = next.max(0).to_string();
            if let Some(state) = table.state_with(state, &[("moisture", value.as_str())]) {
                if world.set_block_state(x, y, z, state) {
                    out.changes.push((x, y, z, state));
                }
            }
        }
    }
}

/// Runs three random ticks in one 16x16x16 section (`section_y` is the world section
/// index, 0 for y -64..-49).
pub fn section_tick(
    world: &mut World,
    table: &BlockStateTable,
    chunk_x: i32,
    chunk_z: i32,
    section_y: i32,
    rng: &mut NatureRng,
) -> NatureOutcome {
    section_tick_with_weather(world, table, chunk_x, chunk_z, section_y, rng, None, None)
}

pub fn section_tick_with_weather(
    world: &mut World,
    table: &BlockStateTable,
    chunk_x: i32,
    chunk_z: i32,
    section_y: i32,
    rng: &mut NatureRng,
    precipitation: Option<crate::cauldron::Precipitation>,
    solids: Option<&[bool]>,
) -> NatureOutcome {
    let mut out = NatureOutcome::default();
    if !(0..24).contains(&section_y) { return out; }
    for _ in 0..RANDOM_TICKS_PER_SECTION {
        let x = chunk_x * 16 + (rng.next_u32() & 15) as i32;
        let z = chunk_z * 16 + (rng.next_u32() & 15) as i32;
        let y = section_y * 16 - 64 + (rng.next_u32() & 15) as i32;
        tick_block_with_weather(world, table, [x, y, z], rng, &mut out, precipitation, solids);
    }
    out
}

/// Runs random ticks for the 3x3 chunks and the five sections around the player's
/// section (player height +/- 40 blocks).
pub fn tick_near(
    world: &mut World,
    table: &BlockStateTable,
    center: [i32; 3],
    rng: &mut NatureRng,
) -> NatureOutcome {
    tick_near_with_weather(world, table, center, rng, None, &[])
}

pub fn tick_near_with_weather(
    world: &mut World,
    table: &BlockStateTable,
    center: [i32; 3],
    rng: &mut NatureRng,
    precipitation: Option<crate::cauldron::Precipitation>,
    solids: &[bool],
) -> NatureOutcome {
    let mut out = NatureOutcome::default();
    let chunk_x = center[0].div_euclid(16);
    let chunk_z = center[2].div_euclid(16);
    let section = ((center[1] + 64) >> 4).clamp(0, 23);
    for cx in chunk_x - 1..=chunk_x + 1 {
        for cz in chunk_z - 1..=chunk_z + 1 {
            for sy in (section - 2).max(0)..=(section + 2).min(23) {
                let part = section_tick_with_weather(world, table, cx, cz, sy, rng, precipitation, Some(solids));
                out.changes.extend(part.changes);
                out.drops.extend(part.drops);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_render::blockstate::BlockStateTable;

    fn flat_world(table: &BlockStateTable) -> World {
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

    fn leaf_state(table: &BlockStateTable, name: &str, persistent: bool) -> u32 {
        table
            .find_state(name, &[("persistent", if persistent { "true" } else { "false" }), ("distance", "1"), ("waterlogged", "false")])
            .or_else(|| table.find_state(name, &[]))
            .unwrap_or_else(|| panic!("missing state for {name}"))
    }

    #[test]
    fn leaves_without_a_log_decay_but_persistent_and_nearby_logs_survive() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let oak_log = table.find_state("minecraft:oak_log", &[]).unwrap();
        let leaves = leaf_state(&table, "minecraft:oak_leaves", false);
        // A leaf six steps from a log survives; removing the log makes it decay.
        let mut rng = NatureRng::new(7);
        let mut out = NatureOutcome::default();
        assert!(world.set_block_state(6, 70, 0, oak_log));
        for x in 0..=5 {
            assert!(world.set_block_state(x, 70, 0, leaves));
        }
        tick_block(&mut world, &table, [0, 70, 0], &mut rng, &mut out);
        assert!(out.changes.is_empty(), "leaf six steps from a log survives");
        assert!(world.set_block_state(6, 70, 0, 0));
        let before = out.changes.len();
        tick_block(&mut world, &table, [0, 70, 0], &mut rng, &mut out);
        assert_eq!(out.changes.len(), before + 1);
        assert_eq!(world.block_state(0, 70, 0), 0);
        // A persistent leaf without any log stays.
        let persistent = leaf_state(&table, "minecraft:oak_leaves", true);
        assert!(world.set_block_state(2, 72, 2, persistent));
        tick_block(&mut world, &table, [2, 72, 2], &mut rng, &mut out);
        assert_eq!(world.block_state(2, 72, 2), persistent);
    }

    #[test]
    fn decayed_leaves_drop_saplings_and_sticks_over_many_ticks() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let leaves = leaf_state(&table, "minecraft:oak_leaves", false);
        let mut saplings = 0;
        let mut sticks = 0;
        let mut rng = NatureRng::new(11);
        for i in 0..4000 {
            let x = (i % 12) as i32 + 2;
            let z = ((i / 12) % 12) as i32 + 2;
            let y = 70 + (i % 3) as i32;
            assert!(world.set_block_state(x, y, z, leaves));
            let mut out = NatureOutcome::default();
            tick_block(&mut world, &table, [x, y, z], &mut rng, &mut out);
            for (_, _, _, item, _) in &out.drops {
                if item == "minecraft:oak_sapling" { saplings += 1; }
                if item == "minecraft:stick" { sticks += 1; }
            }
        }
        assert!(saplings > 0, "expected some sapling drops");
        assert!(sticks > 0, "expected some stick drops");
        assert_eq!(leaf_sapling("minecraft:mangrove_leaves").as_deref(), Some("minecraft:mangrove_propagule"));
        assert_eq!(leaf_sapling("minecraft:azalea_leaves").as_deref(), Some("minecraft:azalea"));
    }

    #[test]
    fn grass_spreads_onto_nearby_dirt_and_farmland_tracks_water() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let dirt = table.find_state("minecraft:dirt", &[]).unwrap();
        let grass = table.find_state("minecraft:grass_block", &[("snowy", "false")]).unwrap();
        for x in 3..=5 {
            for z in 3..=5 {
                assert!(world.set_block_state(x, 70, z, dirt));
            }
        }
        assert!(world.set_block_state(4, 70, 4, grass));
        let mut rng = NatureRng::new(3);
        let mut out = NatureOutcome::default();
        for _ in 0..200 {
            tick_block(&mut world, &table, [4, 70, 4], &mut rng, &mut out);
        }
        let mut spread = 0;
        for x in 3..=5 {
            for z in 3..=5 {
                if (x, z) != (4, 4) && world.block_state(x, 70, z) == grass { spread += 1; }
            }
        }
        assert!(spread >= 1, "grass should spread to adjacent dirt");
        // Farmland hydrates near water and dries back to dirt at moisture 0.
        let farmland = table.find_state("minecraft:farmland", &[("moisture", "0")]).unwrap();
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        assert!(world.set_block_state(8, 70, 8, farmland));
        assert!(world.set_block_state(11, 70, 8, water));
        for _ in 0..3 {
            tick_block(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
        }
        let moisture = |world: &World| {
            parse_props(table.variant_key(world.block_state(8, 70, 8))).get("moisture").and_then(|v| v.parse::<i32>().ok()).unwrap_or(-1)
        };
        assert_eq!(moisture(&world), 3);
        assert!(world.set_block_state(11, 70, 8, 0));
        for _ in 0..10 {
            if world.block_state(8, 70, 8) == dirt { break; }
            tick_block(&mut world, &table, [8, 70, 8], &mut rng, &mut out);
        }
        assert_eq!(world.block_state(8, 70, 8), dirt, "dry farmland turns to dirt");
    }

    #[test]
    fn section_ticks_only_touch_their_own_section() {
        let table = BlockStateTable::load();
        let mut world = flat_world(&table);
        let leaves = leaf_state(&table, "minecraft:oak_leaves", false);
        for x in 0..16 {
            for z in 0..16 {
                assert!(world.set_block_state(x, 64, z, leaves));
            }
        }
        let mut rng = NatureRng::new(5);
        let mut changes = 0;
        for _ in 0..400 {
            let out = section_tick(&mut world, &table, 0, 0, 8, &mut rng);
            for (x, y, z, _) in out.changes {
                assert!((0..16).contains(&x) && (0..16).contains(&z) && (64..80).contains(&y));
                changes += 1;
            }
        }
        assert!(changes > 0, "random ticks in the section should decay leaves");
        let out = tick_near(&mut world, &table, [8, 70, 8], &mut rng);
        for (x, y, z, _) in out.changes {
            assert!((-8..24).contains(&x) && (-8..24).contains(&z) && (22..118).contains(&y));
        }
    }
}
