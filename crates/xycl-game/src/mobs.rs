//! Lightweight single-player neutral mobs that wander on the generated terrain.
use crate::entities::Entity;
use crate::local::{height_at, SEA_LEVEL};
use crate::world::World;
use std::collections::HashMap;

pub const MOB_IDS: &[&str] = &["minecraft:pig", "minecraft:cow", "minecraft:sheep", "minecraft:chicken"];

fn xorshift(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// Mobs plus their steering timers; positions are feet positions on top of terrain.
pub struct LocalMobs {
    pub entities: HashMap<i32, Entity>,
    timers: HashMap<i32, f32>,
    rng: u64,
    origin: [f64; 3],
}

impl LocalMobs {
    /// Spawn up to `count` mobs of the given entity type ids within 6..=26 blocks of `origin`.
    /// Attempts landing in water or on unloaded-height columns are skipped.
    pub fn spawn(origin: [f64; 3], kinds: &[i32], count: usize, seed: u64) -> Self {
        let mut rng = seed;
        let mut entities = HashMap::new();
        let mut timers = HashMap::new();
        let mut spawned = 0usize;
        if kinds.is_empty() {
            return Self { entities, timers, rng, origin };
        }
        for _ in 0..count.saturating_mul(6) {
            if spawned >= count { break; }
            let kind = kinds[(xorshift(&mut rng) as usize) % kinds.len()];
            let ang = (xorshift(&mut rng) % 360) as f64 * std::f64::consts::PI / 180.0;
            let dist = 6.0 + (xorshift(&mut rng) % 200) as f64 / 10.0;
            let (mx, mz) = (origin[0] + ang.cos() * dist, origin[2] + ang.sin() * dist);
            let h = height_at(mx.floor() as i32, mz.floor() as i32);
            if h <= SEA_LEVEL || h > 110 { continue; }
            let yaw = (xorshift(&mut rng) % 360) as f32;
            let id = 10_000 + spawned as i32;
            entities.insert(id, Entity {
                id, uuid: [spawned as u8; 16], kind, pos: [mx, h as f64 + 1.0, mz], goal_pos: [mx, h as f64 + 1.0, mz], velocity: [0.0; 3],
                yaw, goal_yaw: yaw, pitch: 0.0, goal_pitch: 0.0, head_yaw: yaw, goal_head_yaw: yaw, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6],
            });
            timers.insert(id, (xorshift(&mut rng) % 30) as f32 / 10.0);
            spawned += 1;
        }
        Self { entities, timers, rng, origin }
    }

    /// Advance steering and movement by `dt` seconds. Mobs turn around when the next step
    /// would enter water, climb/drop more than half a block, leave the 40-block area or hit blocks.
    pub fn tick(&mut self, dt: f64, world: &World) {
        for (id, m) in self.entities.iter_mut() {
            let t = self.timers.entry(*id).or_insert(0.0);
            *t -= dt as f32;
            if *t <= 0.0 {
                *t = 2.0 + (xorshift(&mut self.rng) % 300) as f32 / 100.0;
                let a = (xorshift(&mut self.rng) % 360) as f64 * std::f64::consts::PI / 180.0;
                m.velocity = [a.cos() * 1.3, 0.0, a.sin() * 1.3];
            }
            let (vx, vz) = (m.velocity[0], m.velocity[2]);
            if vx == 0.0 && vz == 0.0 { continue; }
            let nx = m.pos[0] + vx * dt;
            let nz = m.pos[2] + vz * dt;
            let bx = nx.floor() as i32;
            let bz = nz.floor() as i32;
            let h = height_at(bx, bz);
            let cur_h = m.pos[1] - 1.0;
            let outside = (nx - self.origin[0]).abs() > 40.0 || (nz - self.origin[2]).abs() > 40.0;
            let blocked = world.block_state(bx, h + 1, bz) != 0 || world.block_state(bx, h + 2, bz) != 0;
            if h <= SEA_LEVEL || (h as f64 - cur_h).abs() > 0.6 || outside || blocked {
                m.velocity = [-vx, 0.0, -vz];
            } else {
                m.pos = [nx, h as f64 + 1.0, nz];
                m.yaw = (vx as f32).atan2(vz as f32).to_degrees();
                m.head_yaw = m.yaw;
                m.goal_pos = m.pos;
                m.goal_yaw = m.yaw;
                m.goal_head_yaw = m.head_yaw;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalWorld;

    #[test]
    fn mobs_spawn_on_land_and_wander_within_bounds() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let pig = crate::builtin::entity_type_id("minecraft:pig").unwrap_or(0) as i32;
        let mut mobs = LocalMobs::spawn(spawn, &[pig], 10, 12345);
        assert!(!mobs.entities.is_empty());
        for m in mobs.entities.values() {
            assert!(m.pos[1] - 1.0 > SEA_LEVEL as f64);
        }
        for _ in 0..400 { mobs.tick(0.05, &local.world); }
        for m in mobs.entities.values() {
            assert!(m.pos.iter().all(|v| v.is_finite()));
            assert!((m.pos[0] - spawn[0]).abs() <= 40.0 && (m.pos[2] - spawn[2]).abs() <= 40.0);
            let h = height_at(m.pos[0].floor() as i32, m.pos[2].floor() as i32);
            assert!((m.pos[1] - (h as f64 + 1.0)).abs() < 1e-6);
        }
    }
}
