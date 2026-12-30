//! Simplified single-player lightning and lightning rods (26.4):
//! thunderstorm strikes pick the nearest lightning rod within 128 blocks
//! (a rod at the top of its world-surface column) or an exposed living
//! entity near the chosen column, otherwise the column top.  A strike sets
//! nearby fire, powers a struck rod for 8 game ticks with a 15 redstone
//! signal, resets struck copper to its first oxidation stage and randomly
//! scrapes nearby unwaxed copper.  Bolts live for two ticks and re-flash a
//! few times; entities within 3 blocks horizontally / -3..+9 vertically take
//! 5 lightning damage and 8 seconds of fire.
//! Not simulated: dimensions, lightning-spawned skeleton traps, mob
//! transformations (pig->zombified_piglin, villager->witch, creeper charge),
//! client particles/flash and the exact copper random-walk sampling.

use std::collections::HashSet;

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::copper;

pub const ROD_RANGE: i32 = 128;
pub const ATTACK_DAMAGE: f32 = 5.0;
pub const FIRE_SECONDS: i32 = 8;
pub const BOLT_DAMAGE_RADIUS: f64 = 3.0;
pub const ROD_POWER_TICKS: u64 = 8;

/// Lightning rod block names (all eight oxidation/waxed variants).
pub fn is_rod(name: &str) -> bool {
    matches!(copper::decompose(name), Some((_, base, _)) if copper::BASES[base] == "lightning_rod")
}

pub fn face_name(face: i32) -> &'static str {
    match face {
        0 => "down",
        1 => "up",
        2 => "north",
        3 => "south",
        4 => "west",
        _ => "east",
    }
}

/// 26.4 LightningRodBlock.getStateForPlacement: FACING is the clicked face,
/// WATERLOGGED follows a water source at the clicked block.
pub fn rod_state(table: &BlockStateTable, item: &str, face: &str, waterlogged: bool) -> Option<u32> {
    table.find_state(item, &[
        ("facing", face),
        ("waterlogged", if waterlogged { "true" } else { "false" }),
        ("powered", "false"),
    ])
}

/// First air block above the topmost non-air block in a loaded column
/// (Heightmap.MOTION_BLOCKING approximation). None when the chunk is unloaded.
pub fn top_y(world: &World, table: &BlockStateTable, x: i32, z: i32) -> Option<i32> {
    if !world.chunks.contains_key(&(x.div_euclid(16), z.div_euclid(16))) { return None; }
    for y in (-64..=319).rev() {
        let state = world.block_state(x, y, z);
        if state == 0 { continue; }
        let name = table.block_name(state).unwrap_or("minecraft:air");
        if matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") { continue; }
        return Some(y + 1);
    }
    Some(-64)
}

/// Nearest lightning rod within 128 blocks whose y is one below the column's
/// world-surface height. Returns the air block above the rod (strike target).
pub fn find_rod(world: &World, table: &BlockStateTable, center: [i32; 3], rods: &[[i32; 3]]) -> Option<[i32; 3]> {
    let limit = ROD_RANGE as i64 * ROD_RANGE as i64;
    let mut best: Option<(i64, [i32; 3])> = None;
    for &rod in rods {
        if !is_rod(table.block_name(world.block_state(rod[0], rod[1], rod[2])).unwrap_or("")) { continue; }
        let Some(height) = top_y(world, table, rod[0], rod[2]) else { continue; };
        if rod[1] != height - 1 { continue; }
        let dx = (rod[0] as i64) - (center[0] as i64);
        let dy = (rod[1] as i64) - (center[1] as i64);
        let dz = (rod[2] as i64) - (center[2] as i64);
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 > limit { continue; }
        if best.map_or(true, |(bd, _)| d2 < bd) { best = Some((d2, rod)); }
    }
    best.map(|(_, rod)| [rod[0], rod[1] + 1, rod[2]])
}

/// 26.4 ServerLevel.findLightningTargetAround. `entities` are block positions
/// of living entities (mobs and the player); `index` chooses one uniformly.
pub fn choose_target(
    world: &World,
    table: &BlockStateTable,
    x: i32,
    z: i32,
    rods: &[[i32; 3]],
    entities: &[[i32; 3]],
    index: usize,
) -> Option<[i32; 3]> {
    let center = [x, top_y(world, table, x, z)?, z];
    if let Some(rod) = find_rod(world, table, center, rods) { return Some(rod); }
    let candidates: Vec<[i32; 3]> = entities.iter().copied().filter(|p| {
        p[0] >= x - 3 && p[0] <= x + 3
            && p[2] >= z - 3 && p[2] <= z + 3
            && p[1] >= center[1] - 3
            && top_y(world, table, p[0], p[2]).map_or(false, |h| h <= p[1] + 1)
    }).collect();
    if !candidates.is_empty() { return Some(candidates[index % candidates.len()]); }
    Some(center)
}

/// 26.4 weather levels: rain > 0.2 and thunder > 0.9 turn lightning on.
pub fn is_thundering(rain: f32, thunder: f32) -> bool {
    rain > 0.2 && thunder > 0.9
}

/// Per-chunk per-tick strike chance: random.nextInt(100000) == 0.
pub fn strike_roll(roll: u32) -> bool {
    roll % 100_000 == 0
}

/// Small LCG for lightning flashes/copper walks (Java Random-style nextInt
/// ranges are approximated by modulo of the top bits).
pub struct LightningRng {
    state: u64,
}

impl LightningRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed ^ 0x9E37_79B9_7F4A_7C15 }
    }

    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.state >> 33) as u32
    }

    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    fn next_range(&mut self, bound: u32) -> u32 {
        if bound <= 1 { 0 } else { self.next_u32() % bound }
    }

    fn next_u64(&mut self) -> u64 {
        ((self.next_u32() as u64) << 32) | self.next_u32() as u64
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoltStep {
    /// First tick of this bolt: fire, rod powering, copper clearing.
    pub first: bool,
    /// Apply lightning damage/fire to entities this tick (once per flash).
    pub damage: bool,
    /// A re-flash happened this tick: spawn extra fire (no extra sources).
    pub refire: bool,
    /// No flashes left: remove the bolt.
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bolt {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub life: i32,
    pub flashes: i32,
    pub seed: u64,
    pub visual_only: bool,
}

impl Bolt {
    /// 26.4 LightningBolt: life starts at 2, flashes = nextInt(3) + 1.
    pub fn spawn(x: f64, y: f64, z: f64, rng: &mut LightningRng) -> Self {
        let flashes = 1 + rng.next_range(3) as i32;
        let seed = rng.next_u64();
        Self::with_flashes(x, y, z, flashes, seed)
    }

    pub fn with_flashes(x: f64, y: f64, z: f64, flashes: i32, seed: u64) -> Self {
        Self { x, y, z, life: 2, flashes: flashes.clamp(1, 3), seed, visual_only: false }
    }

    /// Strike block: BlockPos.containing(x, y - 1e-6, z).
    pub fn strike_position(&self) -> [i32; 3] {
        [self.x.floor() as i32, (self.y - 1.0e-6).floor() as i32, self.z.floor() as i32]
    }

    /// AABB check for lightning damage: horizontal +-3, vertical -3..+9.
    pub fn hits(&self, feet: [f64; 3], height: f64) -> bool {
        (feet[0] - self.x).abs() <= BOLT_DAMAGE_RADIUS
            && (feet[2] - self.z).abs() <= BOLT_DAMAGE_RADIUS
            && feet[1] + height >= self.y - BOLT_DAMAGE_RADIUS
            && feet[1] <= self.y + 6.0 + BOLT_DAMAGE_RADIUS
    }

    /// Advances one tick following 26.4 LightningBolt.tick. Effective damage
    /// is reported only on the first tick (vanilla hurt cooldown ignores the
    /// repeated thunderHit calls on the second tick and after re-flashes).
    pub fn tick(&mut self, rng: &mut LightningRng) -> BoltStep {
        let mut step = BoltStep::default();
        if self.life == 2 {
            step.first = true;
        }
        self.life -= 1;
        if self.life < 0 {
            if self.flashes == 0 {
                step.done = true;
                return step;
            }
            let delay = rng.next_range(10) as i32;
            if self.life < -delay {
                self.flashes -= 1;
                self.life = 1;
                self.seed = rng.next_u64();
                step.refire = true;
            }
        }
        if self.life >= 0 && !self.visual_only {
            // life is 1 on the first strike tick (2 -> 1); further ticks are
            // suppressed by the vanilla 20-tick hurt invulnerability window.
            step.damage = step.first;
        }
        step
    }
}

/// 26.4 LightningBolt.spawnFire: base cell plus `additional_sources` random
/// cells within +-1. Only air cells where fire can survive are lit, and each
/// new fire block gets a 30..39-tick first schedule. Returns changed positions.
pub fn spawn_fire(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    bolt: &Bolt,
    additional_sources: i32,
    rng: &mut LightningRng,
) -> Vec<[i32; 3]> {
    let mut changed = Vec::new();
    if bolt.visual_only { return changed; }
    let base = [bolt.x.floor() as i32, bolt.y.floor() as i32, bolt.z.floor() as i32];
    place_fire_cell(world, table, solids, base, rng, &mut changed);
    for _ in 0..additional_sources {
        let dx = rng.next_range(3) as i32 - 1;
        let dy = rng.next_range(3) as i32 - 1;
        let dz = rng.next_range(3) as i32 - 1;
        place_fire_cell(world, table, solids, [base[0] + dx, base[1] + dy, base[2] + dz], rng, &mut changed);
    }
    changed
}

fn place_fire_cell(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], rng: &mut LightningRng, changed: &mut Vec<[i32; 3]>) {
    if world.block_state(pos[0], pos[1], pos[2]) != 0 { return; }
    if let Some(state) = crate::fire::placement_state(world, table, solids, pos) {
        if world.set_block_state(pos[0], pos[1], pos[2], state) {
            crate::fire::schedule(world, pos, 30 + rng.next_range(10) as u64);
            changed.push(pos);
        }
    }
}

/// 26.4 LightningRodBlock.onLightningStrike: POWERED=true, schedule the
/// 8-tick reset tick. Neighbour updates are handled by the engine's redstone
/// refresh seeded with the rod position.
pub fn power_rod(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<u32> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if !is_rod(table.block_name(state)?) { return None; }
    let next = table.state_with(state, &[("powered", "true")])?;
    if next != state && world.set_block_state(pos[0], pos[1], pos[2], next) {
        crate::redstone::schedule(world, pos, ROD_POWER_TICKS);
        Some(next)
    } else {
        None
    }
}

/// 26.4 LightningBolt.clearCopperOnLightningStrike: a struck unwaxed copper
/// block becomes its first oxidation stage (properties preserved); then 3-5
/// random walks of 1-8 steps each scrape one non-waxed copper block in a
/// 21x3x21 cube around the walk position one stage. Approximates
/// BlockPos.randomInCube by shuffling all candidate cells.
pub fn clear_copper(
    world: &mut World,
    table: &BlockStateTable,
    struck: [i32; 3],
    rng: &mut LightningRng,
) -> Vec<([i32; 3], u32)> {
    let mut changed = Vec::new();
    let struck_state = world.block_state(struck[0], struck[1], struck[2]);
    let Some(struck_name) = table.block_name(struck_state) else { return changed; };
    if copper::decompose(struck_name).is_none() { return changed; }
    if let Some(first) = copper::first_oxidation_state(table, struck_state) {
        if first != struck_state && world.set_block_state(struck[0], struck[1], struck[2], first) {
            changed.push((struck, first));
        }
    }
    let walks = 3 + rng.next_range(3);
    let mut cells: Vec<[i32; 3]> = Vec::with_capacity(21 * 3 * 21);
    for dx in -10..=10i32 {
        for dy in -1..=1i32 {
            for dz in -10..=10i32 {
                cells.push([dx, dy, dz]);
            }
        }
    }
    for _ in 0..walks {
        let steps = 1 + rng.next_range(8);
        let mut work = struck;
        for _ in 0..steps {
            let mut found = None;
            // Sample candidates in random order (partial Fisher-Yates).
            for i in 0..cells.len() {
                let j = i + rng.next_range((cells.len() - i) as u32) as usize;
                cells.swap(i, j);
                let p = [work[0] + cells[i][0], work[1] + cells[i][1], work[2] + cells[i][2]];
                let state = world.block_state(p[0], p[1], p[2]);
                if let Some(prev) = copper::previous_oxidation_state(table, state) {
                    if world.set_block_state(p[0], p[1], p[2], prev) {
                        changed.push((p, prev));
                    }
                    found = Some(p);
                    break;
                }
            }
            match found {
                Some(p) => work = p,
                None => break,
            }
        }
    }
    let mut seen = HashSet::new();
    changed.retain(|(p, _)| seen.insert(*p));
    changed
}

/// 26.4 Entity.thunderHit: fire ticks go to 160 on the first hit, otherwise
/// increment by one. Returns the new remaining fire ticks.
pub fn ignite_remaining(current: i32) -> i32 {
    if current <= 0 { FIRE_SECONDS * 20 } else { current + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_table() -> &'static BlockStateTable {
        BlockStateTable::load()
    }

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

    fn set(world: &mut World, table: &BlockStateTable, x: i32, y: i32, z: i32, name: &str, props: &[(&str, &str)]) -> u32 {
        let st = table.find_state(name, props).unwrap_or_else(|| panic!("missing {name} {props:?}"));
        world.set_block_state(x, y, z, st);
        st
    }

    #[test]
    fn lightning_rod_names_and_properties_follow_26_4() {
        let table = test_table();
        for name in [
            "minecraft:lightning_rod", "minecraft:exposed_lightning_rod", "minecraft:weathered_lightning_rod",
            "minecraft:oxidized_lightning_rod", "minecraft:waxed_lightning_rod", "minecraft:waxed_exposed_lightning_rod",
            "minecraft:waxed_weathered_lightning_rod", "minecraft:waxed_oxidized_lightning_rod",
        ] {
            assert!(is_rod(name), "{name}");
            assert!(!is_rod("minecraft:copper_block"));
        }
        let state = rod_state(&table, "minecraft:lightning_rod", "north", true).unwrap();
        let key = table.variant_key(state);
        assert!(key.contains("facing=north"), "{key}");
        assert!(key.contains("powered=false"), "{key}");
        assert!(key.contains("waterlogged=true"), "{key}");
        assert_eq!(face_name(0), "down");
        assert_eq!(face_name(5), "east");
        assert!(is_thundering(0.3, 0.95));
        assert!(!is_thundering(0.2, 1.0));
        assert!(!is_thundering(0.5, 0.9));
        assert!(strike_roll(0));
        assert!(strike_roll(100_000));
        assert!(!strike_roll(99_999));
        assert_eq!(ignite_remaining(0), 160);
        assert_eq!(ignite_remaining(40), 41);
    }

    #[test]
    fn lightning_target_prefers_top_rod_then_exposed_entities() {
        let table = test_table();
        let mut world = test_world();
        set(&mut world, &table, 5, 70, 5, "minecraft:stone", &[]);
        let rod = set(&mut world, &table, 8, 71, 5, "minecraft:lightning_rod", &[("facing", "up"), ("powered", "false"), ("waterlogged", "false")]);
        // Rod must be the top non-air block of its column; anything above disqualifies it.
        set(&mut world, &table, 8, 72, 5, "minecraft:stone", &[]);
        assert_eq!(find_rod(&world, &table, [5, 71, 5], &[[8, 71, 5]]), None);
        set(&mut world, &table, 8, 72, 5, "minecraft:air", &[]);
        assert_eq!(table.block_name(rod), Some("minecraft:lightning_rod"));
        assert_eq!(top_y(&world, &table, 8, 5), Some(72));
        assert_eq!(find_rod(&world, &table, [5, 71, 5], &[[8, 71, 5]]), Some([8, 72, 5]));
        // Blocks far above the column top do not attract lightning.
        set(&mut world, &table, 5, 71, 5, "minecraft:stone", &[]);
        set(&mut world, &table, 6, 71, 5, "minecraft:stone", &[]);
        assert_eq!(choose_target(&world, &table, 5, 5, &[], &[], 0), Some([5, 72, 5]));
        assert_eq!(choose_target(&world, &table, 5, 5, &[[8, 71, 5]], &[[9, 72, 5]], 0), Some([8, 72, 5]));
        // Entity target requires being within +-3 of the chosen column and seeing sky.
        set(&mut world, &table, 5, 72, 5, "minecraft:air", &[]);
        set(&mut world, &table, 5, 73, 5, "minecraft:stone", &[]);
        // An entity with a block overhead cannot see the sky, so the column top is used.
        assert_eq!(choose_target(&world, &table, 5, 5, &[], &[[5, 71, 5]], 0), Some([5, 74, 5]));
        assert_eq!(choose_target(&world, &table, 5, 5, &[], &[[5, 70, 5]], 0), Some([5, 74, 5]));
        set(&mut world, &table, 5, 73, 5, "minecraft:air", &[]);
        set(&mut world, &table, 5, 71, 5, "minecraft:air", &[]);
        set(&mut world, &table, 6, 71, 5, "minecraft:air", &[]);
        assert_eq!(choose_target(&world, &table, 5, 5, &[], &[[5, 70, 5]], 0), Some([5, 70, 5]));
    }

    #[test]
    fn lightning_bolt_ticks_flashes_and_hits_entities() {
        let mut rng = LightningRng::new(7);
        let mut bolt = Bolt::with_flashes(8.5, 72.0, 5.5, 1, 1);
        assert_eq!(bolt.strike_position(), [8, 71, 5]);
        assert!(bolt.hits([8.5, 72.0, 5.5], 1.8));
        assert!(bolt.hits([11.5, 72.0, 5.5], 1.8));
        assert!(!bolt.hits([11.6, 72.0, 5.5], 1.8));
        assert!(!bolt.hits([8.5, 67.1, 5.5], 1.8));
        assert!(!bolt.hits([8.5, 81.1, 5.5], 1.8));
        let first = bolt.tick(&mut rng);
        assert!(first.first && first.damage && !first.refire && !first.done);
        let second = bolt.tick(&mut rng);
        assert!(!second.first && !second.damage && !second.done);
        // Flashes eventually run out.
        let mut steps = 0;
        let mut done = false;
        while steps < 200 {
            let s = bolt.tick(&mut rng);
            assert!(!s.damage);
            steps += 1;
            if s.done { done = true; break; }
            if s.refire { assert!(s.refire); }
        }
        assert!(done, "bolt should finish its flashes");
        assert_eq!(bolt.flashes, 0);
    }

    #[test]
    fn lightning_strike_powers_rods_and_scrapes_copper() {
        let table = test_table();
        let mut world = test_world();
        set(&mut world, &table, 5, 70, 5, "minecraft:stone", &[]);
        set(&mut world, &table, 8, 71, 5, "minecraft:lightning_rod", &[("facing", "up"), ("powered", "false"), ("waterlogged", "false")]);
        let powered = power_rod(&mut world, &table, [8, 71, 5]).expect("rod powered");
        assert!(table.variant_key(powered).contains("powered=true"));
        assert!(world.scheduled_ticks.iter().any(|&(at, p)| p == [8, 71, 5] && at == 8));
        // Copper blocks: struck unwaxed copper resets to the first stage; waxed copper blocks stay untouched.
        let exposed = set(&mut world, &table, 2, 70, 2, "minecraft:exposed_copper", &[]);
        assert_eq!(table.block_name(exposed), Some("minecraft:exposed_copper"));
        let mut rng = LightningRng::new(99);
        let changed = clear_copper(&mut world, &table, [2, 70, 2], &mut rng);
        assert!(changed.iter().any(|&(p, st)| p == [2, 70, 2] && table.block_name(st) == Some("minecraft:copper_block")));
        // Waxed copper is not cleared (not a WeatheringCopper); the strike
        // still runs the random copper walk around it.
        let waxed_old = set(&mut world, &table, 3, 70, 3, "minecraft:waxed_oxidized_copper", &[]);
        let changed = clear_copper(&mut world, &table, [3, 70, 3], &mut rng);
        assert_eq!(world.block_state(3, 70, 3), waxed_old);
        assert!(changed.iter().all(|&(p, st)| p != [3, 70, 3] && table.block_name(st).is_some()));
        // Unwaxed oxidized copper struck directly goes back to plain copper.
        set(&mut world, &table, 4, 70, 4, "minecraft:oxidized_copper", &[]);
        let changed = clear_copper(&mut world, &table, [4, 70, 4], &mut rng);
        assert!(changed.iter().any(|&(p, st)| p == [4, 70, 4] && table.block_name(st) == Some("minecraft:copper_block")));
    }

    #[test]
    fn lightning_spawns_fire_only_in_air_and_schedules_ticks() {
        let table = test_table();
        let mut world = test_world();
        let grass = set(&mut world, &table, 5, 70, 5, "minecraft:grass_block", &[]);
        let mut solids = vec![false; 40000];
        solids[grass as usize] = true;
        let mut rng = LightningRng::new(3);
        let bolt = Bolt::with_flashes(5.5, 71.0, 5.5, 1, 1);
        let changed = spawn_fire(&mut world, &table, &solids, &bolt, 0, &mut rng);
        assert_eq!(changed, vec![[5, 71, 5]]);
        assert_eq!(table.block_name(world.block_state(5, 71, 5)), Some("minecraft:fire"));
        assert!(world.scheduled_ticks.iter().any(|&(_, p)| p == [5, 71, 5]));
        let mut visual = bolt.clone();
        visual.visual_only = true;
        let mut world2 = test_world();
        set(&mut world2, &table, 5, 70, 5, "minecraft:grass_block", &[]);
        assert!(spawn_fire(&mut world2, &table, &solids, &visual, 4, &mut rng).is_empty());
    }
}
