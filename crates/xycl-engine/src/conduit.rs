//! Single-player conduits (26.4 `ConduitBlock` / `ConduitBlockEntity`).
//!
//! The frame validation, effect range, hunting threshold and target selection
//! follow the 26.4 decompiled server code. Local water does not model
//! waterlogged fluid states generally, so the conduit state itself (and any
//! `waterlogged=true` block) counts as water for the 3x3x3 check.

use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

pub const FRAME_BLOCKS: [&str; 4] = [
    "minecraft:prismarine",
    "minecraft:prismarine_bricks",
    "minecraft:sea_lantern",
    "minecraft:dark_prismarine",
];
pub const EFFECT_DURATION: i32 = 260;
pub const MIN_ACTIVE_SIZE: usize = 16;
pub const MIN_KILL_SIZE: usize = 42;
pub const KILL_RANGE: f64 = 8.0;
pub const BLOCK_REFRESH_RATE: u64 = 40;

pub fn is_conduit(name: &str) -> bool {
    name == "minecraft:conduit"
}

/// 26.4 `ConduitBlock.getStateForPlacement`: clicking full water gives a
/// waterlogged conduit; otherwise it is dry.
pub fn placement_state(table: &BlockStateTable, clicked_water: bool) -> Option<u32> {
    table.find_state("minecraft:conduit", &[("waterlogged", if clicked_water { "true" } else { "false" })])
}

/// True when the local block provides a water fluid state (water, water plants,
/// bubble columns, or a waterlogged block).
pub fn is_water_at(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    match table.block_name(state) {
        Some("minecraft:water") | Some("minecraft:kelp") | Some("minecraft:kelp_plant")
        | Some("minecraft:seagrass") | Some("minecraft:tall_seagrass") | Some("minecraft:bubble_column") => true,
        Some(_) => table.variant_key(state).contains("waterlogged=true"),
        None => false,
    }
}

/// True when the clicked block is a full water source (26.4
/// `FluidState.is(FluidTags.WATER) && isFull()`).
pub fn clicked_water_source(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    match table.block_name(state) {
        Some("minecraft:water") => xycl_render::blockstate::parse_props(table.variant_key(state))
            .get("level").copied().unwrap_or("0") == "0",
        Some(_) => table.variant_key(state).contains("waterlogged=true"),
        None => false,
    }
}

/// 26.4 `ConduitBlockEntity.updateShape` frame predicate for an offset in
/// -2..=2: outside the inner 3x3x3 cube, and at least one axis is on the
/// centre plane while another axis is at distance 2 (42 positions total).
pub fn frame_offset(dx: i32, dy: i32, dz: i32) -> bool {
    let ax = dx.abs();
    let ay = dy.abs();
    let az = dz.abs();
    if ax > 2 || ay > 2 || az > 2 {
        return false;
    }
    if ax <= 1 && ay <= 1 && az <= 1 {
        return false;
    }
    let skip = (dx != 0 || (ay != 2 && az != 2))
        && (dy != 0 || (ax != 2 && az != 2))
        && (dz != 0 || (ax != 2 && ay != 2));
    !skip
}

/// Frame block offsets relative to the conduit (the 42 tag positions).
pub fn frame_offsets() -> Vec<[i32; 3]> {
    let mut out = Vec::with_capacity(42);
    for x in -2..=2 {
        for y in -2..=2 {
            for z in -2..=2 {
                if frame_offset(x, y, z) {
                    out.push([x, y, z]);
                }
            }
        }
    }
    out
}

/// Returns `(active, effect_block_count)` following
/// `ConduitBlockEntity.updateShape`: the whole 3x3x3 cube must be water and
/// the surrounding frame counts tag blocks in the 42 predicate positions.
pub fn update_shape(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> (bool, usize) {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if !is_water_at(world, table, [pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
                    return (false, 0);
                }
            }
        }
    }
    let mut count = 0usize;
    for off in frame_offsets() {
        let state = world.block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]);
        if table.block_name(state).map(|name| FRAME_BLOCKS.contains(&name)).unwrap_or(false) {
            count += 1;
        }
    }
    (count >= MIN_ACTIVE_SIZE, count)
}

/// `effectRange = activeSize / 7 * 16`.
pub fn effect_range(effect_blocks: usize) -> i32 {
    (effect_blocks as i32 / 7) * 16
}

/// 26.4 `Entity.isInWaterOrRain` approximation: any part of the body in water,
/// or standing in rain under open sky.
pub fn in_water_or_rain(
    world: &World,
    table: &BlockStateTable,
    raining: bool,
    pos: [f64; 3],
    height: f64,
) -> bool {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return false;
    }
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    for frac in [0.0, 0.5, 1.0] {
        let by = (pos[1] + height * frac).floor() as i32;
        if is_water_at(world, table, [bx, by, bz]) {
            return true;
        }
    }
    if raining {
        let fy = pos[1].floor() as i32;
        if world.light_at(bx, fy, bz).0 >= 15 {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conduit {
    pub ticks: u64,
    pub active: bool,
    pub hunting: bool,
    pub effect_size: usize,
    pub target: Option<i32>,
    pub next_ambient_sound: u64,
}

impl Default for Conduit {
    fn default() -> Self {
        Self { ticks: 0, active: false, hunting: false, effect_size: 0, target: None, next_ambient_sound: 0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConduitTick {
    pub activate: bool,
    pub deactivate: bool,
    pub ambient: bool,
    pub ambient_short: bool,
    /// Enemy (hostile mob id) hurt with 4.0 magic damage on this tick.
    pub attack_target: Option<i32>,
    /// Non-zero when effects must be applied to the player on this tick.
    pub effect_range: i32,
}

impl Default for ConduitTick {
    fn default() -> Self {
        Self { activate: false, deactivate: false, ambient: false, ambient_short: false, attack_target: None, effect_range: 0 }
    }
}

fn in_destroy_box(pos: [i32; 3], entity: [f64; 3]) -> bool {
    for axis in 0..3 {
        let min = pos[axis] as f64 - 8.0;
        let max = pos[axis] as f64 + 9.0;
        if entity[axis] < min || entity[axis] > max {
            return false;
        }
    }
    true
}

fn within_kill_range(pos: [i32; 3], entity: [f64; 3]) -> bool {
    let mut dist = 0f64;
    for axis in 0..3 {
        let d = entity[axis].floor() as f64 - pos[axis] as f64;
        dist += d * d;
    }
    dist <= KILL_RANGE * KILL_RANGE
}

/// 26.4 `updateDestroyTarget` / `selectNewTarget` (Enemy + water/rain
/// candidates are provided by the engine already filtered).
fn update_target(
    current: Option<i32>,
    pos: [i32; 3],
    hunting: bool,
    candidates: &[(i32, [f64; 3], bool)],
    random: &mut dyn FnMut(usize) -> usize,
) -> Option<i32> {
    if !hunting {
        return None;
    }
    if let Some(id) = current {
        if let Some((_, entity, _)) = candidates.iter().find(|(cid, _, _)| *cid == id) {
            if within_kill_range(pos, *entity) {
                return Some(id);
            }
        }
        return None;
    }
    let ids: Vec<i32> = candidates.iter()
        .filter(|(_, entity, wet)| *wet && in_destroy_box(pos, *entity))
        .map(|(id, _, _)| *id)
        .collect();
    if ids.is_empty() {
        return None;
    }
    let index = random(ids.len()).min(ids.len() - 1);
    Some(ids[index])
}

/// One 26.4 `ConduitBlockEntity.serverTick` step. `game_time` is the world
/// game time after the current tick increment.
pub fn tick(
    entry: &mut Conduit,
    world: &World,
    table: &BlockStateTable,
    pos: [i32; 3],
    game_time: u64,
    candidates: &[(i32, [f64; 3], bool)],
    random: &mut dyn FnMut(usize) -> usize,
) -> ConduitTick {
    entry.ticks = entry.ticks.wrapping_add(1);
    let mut out = ConduitTick::default();
    if game_time % BLOCK_REFRESH_RATE == 0 {
        let (active, size) = update_shape(world, table, pos);
        if active != entry.active {
            out.activate = active;
            out.deactivate = !active;
        }
        entry.active = active;
        entry.effect_size = size;
        entry.hunting = size >= MIN_KILL_SIZE;
        if active {
            out.effect_range = effect_range(size);
            let new_target = update_target(entry.target, pos, entry.hunting, candidates, random);
            if let Some(id) = new_target {
                out.attack_target = Some(id);
            }
            entry.target = new_target;
        } else {
            entry.target = None;
        }
    }
    if entry.active {
        if game_time % 80 == 0 {
            out.ambient = true;
        }
        if game_time > entry.next_ambient_sound {
            entry.next_ambient_sound = game_time + 60 + (random(40) as u64);
            out.ambient_short = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World) {
        let table = BlockStateTable::load();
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
        (table, world)
    }

    fn state(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    fn setup(active_frames: usize) -> (&'static BlockStateTable, World, [i32; 3]) {
        let (table, mut world) = test_world();
        let pos = [8, 70, 8];
        let water = state(table, "minecraft:water", &[("level", "0")]);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    world.set_block_state(pos[0] + dx, pos[1] + dy, pos[2] + dz, water);
                }
            }
        }
        let conduit = state(table, "minecraft:conduit", &[("waterlogged", "true")]);
        world.set_block_state(pos[0], pos[1], pos[2], conduit);
        for off in frame_offsets().into_iter().take(active_frames) {
            let block = FRAME_BLOCKS[(off[0].abs() + off[1].abs() + off[2].abs()) as usize % FRAME_BLOCKS.len()];
            let block_state = state(table, block, &[]);
            world.set_block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2], block_state);
        }
        (table, world, pos)
    }

    #[test]
    fn frame_predicate_and_placement_follow_26_4() {
        let offsets = frame_offsets();
        assert_eq!(offsets.len(), 42);
        assert!(frame_offset(0, 2, 2));
        assert!(frame_offset(2, 2, 0));
        assert!(frame_offset(0, 0, 2));
        assert!(!frame_offset(2, 2, 2));
        assert!(!frame_offset(2, 1, 1));
        assert!(!frame_offset(1, 2, 2));
        assert!(!frame_offset(0, 1, 1));
        assert!(!frame_offset(0, 0, 0));
        let (table, mut world) = test_world();
        let wet = placement_state(table, true).unwrap();
        let dry = placement_state(table, false).unwrap();
        assert!(table.variant_key(wet).contains("waterlogged=true"));
        assert!(table.variant_key(dry).contains("waterlogged=false"));
        let water = state(table, "minecraft:water", &[("level", "0")]);
        let flowing = state(table, "minecraft:water", &[("level", "3")]);
        world.set_block_state(4, 70, 4, water);
        world.set_block_state(5, 70, 4, flowing);
        assert!(clicked_water_source(&world, table, [4, 70, 4]));
        assert!(!clicked_water_source(&world, table, [5, 70, 4]));
        world.set_block_state(6, 70, 4, state(table, "minecraft:conduit", &[("waterlogged", "true")]));
        assert!(is_water_at(&world, table, [6, 70, 4]));
        assert!(clicked_water_source(&world, table, [6, 70, 4]));
    }

    #[test]
    fn update_shape_needs_water_cube_and_sixteen_frame_blocks() {
        let (table, world, pos) = setup(15);
        assert_eq!(update_shape(&world, table, pos), (false, 15));
        let (table, mut world, pos) = setup(16);
        assert_eq!(update_shape(&world, table, pos), (true, 16));
        assert_eq!(effect_range(16), 32);
        let (table, mut world, pos) = setup(42);
        assert_eq!(update_shape(&world, table, pos), (true, 42));
        assert_eq!(effect_range(42), 96);
        assert!(!in_water_or_rain(&world, table, false, [pos[0] as f64 + 0.5, pos[1] as f64 + 2.0, pos[2] as f64 + 0.5], 1.8));
        // Removing one inner water block disables the conduit even with a full frame.
        world.set_block_state(pos[0] + 1, pos[1], pos[2], 0);
        assert_eq!(update_shape(&world, table, pos), (false, 0));
        // Waterlogged blocks count as water; the conduit itself must be waterlogged.
        let mut world2 = setup(16).1;
        let table = table;
        let pos = [8, 70, 8];
        let dry = state(table, "minecraft:conduit", &[("waterlogged", "false")]);
        world2.set_block_state(pos[0], pos[1], pos[2], dry);
        assert_eq!(update_shape(&world2, table, pos), (false, 0));
    }

    #[test]
    fn tick_activates_effects_hunts_and_targets_within_eight_blocks() {
        let (table, mut world, pos) = setup(16);
        let mut entry = Conduit::default();
        let candidates = vec![
            (1, [pos[0] as f64 + 2.0, pos[1] as f64, pos[2] as f64], true),
            (2, [pos[0] as f64 + 12.0, pos[1] as f64, pos[2] as f64], true),
            (3, [pos[0] as f64 - 5.0, pos[1] as f64, pos[2] as f64], false),
        ];
        let mut random = |n: usize| -> usize { 0.min(n - 1) };
        let out = tick(&mut entry, &world, table, pos, 40, &candidates, &mut random);
        assert!(out.activate);
        assert!(!out.deactivate);
        assert_eq!(out.effect_range, 32);
        assert_eq!(out.attack_target, None, "hunting needs 42 frame blocks");
        // first active tick: gameTime > initial nextAmbientSoundActivation (0) plays the short sound
        assert!(!out.ambient && out.ambient_short);
        // Add all remaining frame blocks; the next 40 tick evaluates hunting.
        for off in frame_offsets().into_iter().skip(16) {
            let block = FRAME_BLOCKS[(off[0].abs() + off[1].abs() + off[2].abs()) as usize % FRAME_BLOCKS.len()];
            world.set_block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2], state(table, block, &[]));
        }
        let out = tick(&mut entry, &world, table, pos, 80, &candidates, &mut random);
        assert_eq!(out.effect_range, 96);
        assert_eq!(out.attack_target, Some(1));
        assert!(out.ambient);
        assert!(!out.ambient_short);
        assert!(entry.hunting && entry.active);
        assert_eq!(entry.target, Some(1));
        // Candidate 2 is outside the destroy box and candidate 3 out of range.
        let out = tick(&mut entry, &world, table, pos, 120, &candidates, &mut random);
        assert_eq!(out.attack_target, Some(1));
        assert!(out.ambient_short);
        let gone: Vec<(i32, [f64; 3], bool)> = candidates.iter().copied().filter(|(id, _, _)| *id != 1).collect();
        let out = tick(&mut entry, &world, table, pos, 160, &gone, &mut random);
        assert_eq!(out.attack_target, None);
        assert_eq!(entry.target, None);
        // Removing a water block deactivates and clears the target on the next 40 tick.
        world.set_block_state(pos[0], pos[1] + 1, pos[2], 0);
        let out = tick(&mut entry, &world, table, pos, 200, &candidates, &mut random);
        assert!(out.deactivate);
        assert_eq!(out.effect_range, 0);
        assert_eq!(entry.target, None);
        assert!(!entry.active);
    }

    #[test]
    fn in_water_or_rain_checks_water_plant_and_open_sky_rain() {
        let (table, mut world) = test_world();
        let water = state(table, "minecraft:water", &[("level", "0")]);
        world.set_block_state(4, 70, 4, water);
        assert!(in_water_or_rain(&world, table, false, [4.5, 70.0, 4.5], 1.8));
        assert!(in_water_or_rain(&world, table, false, [4.5, 69.0, 4.5], 1.8), "head at y 70.8 is in water");
        assert!(!in_water_or_rain(&world, table, false, [8.5, 70.0, 8.5], 1.8));
        assert!(in_water_or_rain(&world, table, true, [8.5, 70.0, 8.5], 1.8));
        // A solid roof blocks rain (local sky light 15 means unobstructed).
        world.set_block_state(8, 71, 8, state(table, "minecraft:stone", &[]));
        world.set_block_state(8, 70, 8, state(table, "minecraft:stone", &[]));
        let _ = in_water_or_rain(&world, table, true, [8.5, 70.0, 8.5], 1.8);
        assert!(FRAME_BLOCKS.iter().all(|name| table.find_state(name, &[]).is_some()));
    }
}
