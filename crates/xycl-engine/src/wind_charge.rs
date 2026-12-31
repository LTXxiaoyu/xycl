//! Single-player wind charges (26.4 `WindCharge`): flight, burst knockback and
//! block triggering. The burst never breaks blocks and never damages entities;
//! it pushes mobs/players away from the center and acts on buttons, levers,
//! doors, trapdoors, fence gates, lit candles, bells, buttons and similar
//! blocks the vanilla `onExplosionHit` hook covers.

use crate::{candle, doors, redstone};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

/// 26.4 `WindChargeProjectile` explosion radius.
pub const RADIUS: f64 = 1.2;
/// `ExplosionDamageCalculator` knockback multiplier for wind charges.
pub const KNOCKBACK_MULTIPLIER: f64 = 1.22;
/// Noise deviation of `Projectile.getMovementToShoot` for uncertainty 1.0.
const UNCERTAINTY_DEVIATION: f64 = 0.0172275;

pub fn is_wind_charge(item: &str) -> bool {
    item == "minecraft:wind_charge"
}

/// 26.4 `WindChargeItem`: shoot from rotation with power 1.5 and uncertainty 1.0.
/// Returns the initial velocity of the projectile.
pub fn launch_velocity(yaw: f32, pitch: f32, rolls: &[f32; 6]) -> [f64; 3] {
    let yr = (yaw as f64).to_radians();
    let pr = (pitch as f64).to_radians();
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    let mut out = [0.0f64; 3];
    for i in 0..3 {
        let noise = (rolls[i * 2] + rolls[i * 2 + 1] - 1.0) as f64 * UNCERTAINTY_DEVIATION;
        out[i] = (dir[i] + noise) * 1.5;
    }
    out
}

fn prop_state(table: &BlockStateTable, state: u32, key: &str) -> Option<String> {
    parse_props(table.variant_key(state)).get(key).map(|v| v.to_string())
}

/// Whether the block's AABB is within `RADIUS` of `center`.
pub fn within_burst(center: [f64; 3], block: [i32; 3]) -> bool {
    within_burst_radius(center, block, RADIUS)
}

pub fn within_burst_radius(center: [f64; 3], block: [i32; 3], radius: f64) -> bool {
    let mut dist_sq = 0.0f64;
    for axis in 0..3 {
        let lo = block[axis] as f64;
        let hi = lo + 1.0;
        let d = if center[axis] < lo { lo - center[axis] } else if center[axis] > hi { center[axis] - hi } else { 0.0 };
        dist_sq += d * d;
    }
    dist_sq <= radius * radius
}

/// Outcome of the wind burst's block-trigger pass.
#[derive(Default)]
pub struct WindExplosion {
    /// Positions whose block state changed (old value is the new state).
    pub changed: Vec<([i32; 3], u32)>,
    /// Buttons that should start their release timer (position, ticks, wooden).
    pub buttons: Vec<([i32; 3], i32, bool)>,
}

fn changed_state(world: &World, out: &mut WindExplosion, pos: [i32; 3]) {
    out.changed.push((pos, world.block_state(pos[0], pos[1], pos[2])));
}

/// Triggers the vanilla wind-charge block reactions for every block within
/// `RADIUS` of `center`. Mirrors 26.4 `onExplosionHit` for buttons, levers,
/// doors (lower half only, unpowered, non-iron), trapdoors (non-iron),
/// fence gates, lit candles/candle cakes and bells. Beehives and creaking
/// hearts are not simulated (no bees/creaking in the local engine).
pub fn trigger_blocks(world: &mut World, table: &BlockStateTable, center: [f64; 3]) -> WindExplosion {
    trigger_blocks_radius(world, table, center, RADIUS)
}

pub fn trigger_blocks_radius(world: &mut World, table: &BlockStateTable, center: [f64; 3], radius: f64) -> WindExplosion {
    let mut out = WindExplosion::default();
    let min = [
        (center[0] - radius).floor() as i32,
        (center[1] - radius).floor() as i32,
        (center[2] - radius).floor() as i32,
    ];
    let max = [
        (center[0] + radius).floor() as i32,
        (center[1] + radius).floor() as i32,
        (center[2] + radius).floor() as i32,
    ];
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let pos = [x, y, z];
                if !within_burst_radius(center, pos, radius) { continue; }
                let state = world.block_state(x, y, z);
                let Some(name) = table.block_name(state) else { continue; };
                if name.ends_with("_door") {
                    if name == "minecraft:iron_door" { continue; }
                    if prop_state(table, state, "powered").as_deref() == Some("true") { continue; }
                    if prop_state(table, state, "half").as_deref() != Some("lower") { continue; }
                    if let Some(toggled) = doors::toggle(world, table, pos) {
                        for p in toggled.changed { changed_state(world, &mut out, p); }
                    }
                } else if name.ends_with("_trapdoor") {
                    if name == "minecraft:iron_trapdoor" { continue; }
                    if prop_state(table, state, "powered").as_deref() == Some("true") { continue; }
                    if let Some(toggled) = doors::toggle(world, table, pos) {
                        for p in toggled.changed { changed_state(world, &mut out, p); }
                    }
                } else if name.ends_with("_fence_gate") {
                    if prop_state(table, state, "powered").as_deref() == Some("true") { continue; }
                    if let Some(toggled) = doors::toggle(world, table, pos) {
                        for p in toggled.changed { changed_state(world, &mut out, p); }
                    }
                } else if name == "minecraft:lever" {
                    if matches!(redstone::click(world, table, pos), Some(redstone::Click::Lever { .. })) {
                        changed_state(world, &mut out, pos);
                    }
                } else if name.ends_with("_button") {
                    if prop_state(table, state, "powered").as_deref() == Some("true") { continue; }
                    if let Some(redstone::Click::Button { ticks, wooden }) = redstone::click(world, table, pos) {
                        out.buttons.push((pos, ticks, wooden));
                        changed_state(world, &mut out, pos);
                    }
                } else if candle::is_candle(name) || candle::is_candle_cake(name) {
                    if candle::lit(table, state) != Some(true) { continue; }
                    let Some(next) = candle::extinguish_state(table, state) else { continue; };
                    if world.set_block_state(x, y, z, next) {
                        changed_state(world, &mut out, pos);
                    }
                } else if name == "minecraft:bell" {
                    world.bell_ring.push((pos, None));
                }
            }
        }
    }
    out
}

/// ServerExplosion knockback for one entity. `feet` is the entity feet
/// position, `eye_y` its eye height coordinate, `exposure` the seen-percent
/// (0..=1), `flying` true for a flying creative player (immune).
pub fn knockback(
    center: [f64; 3],
    feet: [f64; 3],
    eye_y: f64,
    exposure: f64,
    flying: bool,
) -> Option<[f64; 3]> {
    explosion_knockback(center, RADIUS, feet, eye_y, exposure, KNOCKBACK_MULTIPLIER, flying)
}

pub fn explosion_knockback(
    center: [f64; 3],
    radius: f64,
    feet: [f64; 3],
    eye_y: f64,
    exposure: f64,
    multiplier: f64,
    flying: bool,
) -> Option<[f64; 3]> {
    if flying { return None; }
    let dx = feet[0] - center[0];
    let dy = eye_y - center[1];
    let dz = feet[2] - center[2];
    let dist_sq = (feet[0] - center[0]).powi(2) + (feet[1] - center[1]).powi(2) + (feet[2] - center[2]).powi(2);
    let dist = dist_sq.sqrt() / (radius * 2.0);
    if dist > 1.0 { return None; }
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if len < 1e-9 { return None; }
    let power = (1.0 - dist) * exposure.clamp(0.0, 1.0) * multiplier;
    Some([dx / len * power, dy / len * power, dz / len * power])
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
            x: 0, z: 0, heightmaps: Default::default(), sections, block_entities: Vec::new(),
            light: None, sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        (table, world)
    }

    fn state(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    #[test]
    fn wind_charge_launch_uses_rotation_power_and_triangle_noise() {
        let straight = launch_velocity(0.0, 0.0, &[0.5; 6]);
        assert!((straight[0]).abs() < 1e-6);
        assert!((straight[1]).abs() < 1e-6);
        assert!((straight[2] - 1.5).abs() < 1e-6);
        // yaw 90 looks toward -X, pitch 90 looks straight down.
        let west = launch_velocity(90.0, 0.0, &[0.5; 6]);
        assert!((west[0] + 1.5).abs() < 1e-6 && west[2].abs() < 1e-6);
        let down = launch_velocity(0.0, 90.0, &[0.5; 6]);
        assert!((down[1] + 1.5).abs() < 1e-6);
        let noisy = launch_velocity(0.0, 0.0, &[1.0; 6]);
        assert!(noisy[0] > 0.0 && (noisy[2] - 1.5).abs() > 0.01);
    }

    #[test]
    fn wind_burst_triggers_doors_levers_buttons_candles_and_bells() {
        let (table, mut world) = test_world();
        let door_lower = state(&table, "minecraft:oak_door", &[("facing", "north"), ("half", "lower"), ("hinge", "left"), ("open", "false"), ("powered", "false")]);
        let door_upper = table.state_with(door_lower, &[("half", "upper")]).unwrap();
        let iron_lower = state(&table, "minecraft:iron_door", &[("facing", "north"), ("half", "lower"), ("hinge", "left"), ("open", "false"), ("powered", "false")]);
        let iron_upper = table.state_with(iron_lower, &[("half", "upper")]).unwrap();
        let trapdoor = state(&table, "minecraft:oak_trapdoor", &[("facing", "north"), ("half", "bottom"), ("open", "false"), ("powered", "false"), ("waterlogged", "false")]);
        let lever = state(&table, "minecraft:lever", &[("face", "floor"), ("facing", "north"), ("powered", "false")]);
        let button = state(&table, "minecraft:stone_button", &[("face", "floor"), ("facing", "north"), ("powered", "false")]);
        let candle = state(&table, "minecraft:candle", &[("candles", "1"), ("lit", "true"), ("waterlogged", "false")]);
        let bell = state(&table, "minecraft:bell", &[("facing", "north"), ("attachment", "floor"), ("powered", "false")]);
        world.set_block_state(5, 70, 5, door_lower);
        world.set_block_state(5, 71, 5, door_upper);
        world.set_block_state(6, 70, 5, iron_lower);
        world.set_block_state(6, 71, 5, iron_upper);
        world.set_block_state(5, 70, 6, trapdoor);
        world.set_block_state(4, 70, 5, lever);
        world.set_block_state(5, 69, 5, button);
        world.set_block_state(6, 70, 6, candle);
        world.set_block_state(4, 70, 6, bell);
        let out = trigger_blocks(&mut world, &table, [5.5, 70.5, 5.5]);
        assert!(prop_state(&table, world.block_state(5, 70, 5), "open").as_deref() == Some("true"));
        assert!(prop_state(&table, world.block_state(5, 71, 5), "open").as_deref() == Some("true"));
        assert_eq!(world.block_state(6, 70, 5), iron_lower, "iron doors ignore wind charges");
        assert_eq!(world.block_state(6, 71, 5), iron_upper);
        assert!(prop_state(&table, world.block_state(5, 70, 6), "open").as_deref() == Some("true"));
        assert!(prop_state(&table, world.block_state(4, 70, 5), "powered").as_deref() == Some("true"));
        assert!(prop_state(&table, world.block_state(5, 69, 5), "powered").as_deref() == Some("true"));
        assert_eq!(out.buttons, vec![([5, 69, 5], 20, false)]);
        assert!(candle::lit(&table, world.block_state(6, 70, 6)) == Some(false));
        assert_eq!(world.bell_ring, vec![([4, 70, 6], None)]);
        assert!(out.changed.iter().any(|(p, _)| *p == [5, 71, 5]));
    }

    #[test]
    fn wind_burst_only_reaches_blocks_inside_radius() {
        assert!(within_burst([5.0, 70.0, 5.0], [5, 70, 5]));
        assert!(within_burst([5.0, 70.0, 5.0], [6, 70, 5]));
        assert!(!within_burst([5.0, 70.0, 5.0], [7, 70, 5]));
        assert!(!within_burst([5.0, 70.0, 5.0], [5, 72, 5]));
    }

    #[test]
    fn wind_knockback_scales_with_distance_and_ignores_flying_players() {
        let center = [5.0, 70.0, 5.0];
        let near = knockback(center, [5.3, 70.0, 5.0], 71.62, 1.0, false).unwrap();
        assert!(near[0] > 0.0 && near[1] > 0.0);
        let far = knockback(center, [6.3, 70.0, 5.0], 71.62, 1.0, false).unwrap();
        let near_len = (near[0] * near[0] + near[1] * near[1] + near[2] * near[2]).sqrt();
        let far_len = (far[0] * far[0] + far[1] * far[1] + far[2] * far[2]).sqrt();
        assert!(far[0] > 0.0 && far_len < near_len, "2*radius reach scales with distance");
        assert!(knockback(center, [7.6, 70.0, 5.0], 71.62, 1.0, false).is_none(), "2.6 blocks is outside the 2.4 reach");
        let edge = knockback(center, [6.0, 70.0, 5.0], 70.0, 1.0, false);
        assert!(edge.is_some());
        assert!(knockback(center, [5.3, 70.0, 5.0], 71.62, 1.0, true).is_none());
        let exposed = knockback(center, [5.3, 70.0, 5.0], 71.62, 0.5, false).unwrap();
        assert!((exposed[0] - near[0] * 0.5).abs() < 1e-9);
    }
}
