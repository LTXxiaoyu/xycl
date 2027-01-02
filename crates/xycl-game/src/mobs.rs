//! Lightweight single-player neutral mobs that wander on the generated terrain.
use crate::entities::Entity;
use crate::local::{height_at, SEA_LEVEL};
use crate::world::World;
use std::collections::HashMap;

pub const MOB_IDS: &[&str] = &[
    "minecraft:pig",
    "minecraft:cow",
    "minecraft:sheep",
    "minecraft:chicken",
    "minecraft:rabbit",
    "minecraft:horse",
    "minecraft:donkey",
    "minecraft:fox",
    "minecraft:wolf",
    "minecraft:cat",
    "minecraft:parrot",
    "minecraft:llama",
    "minecraft:goat",
    "minecraft:panda",
    "minecraft:polar_bear",
];
/// Hostile mob kinds spawned after dusk in single-player worlds.
pub const HOSTILE_IDS: &[&str] = &[
    "minecraft:zombie",
    "minecraft:skeleton",
    "minecraft:spider",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:creeper",
];

/// Simplified 26.4 max health per entity type, used by single-player melee combat.
pub fn mob_max_health(kind: i32) -> f32 {
    let name = crate::builtin::entity_type_name(kind as u32).unwrap_or("");
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "chicken" => 4.0,
        "rabbit" => 3.0,
        "parrot" => 6.0,
        "sheep" | "wolf" => 8.0,
        "pig" | "cow" | "fox" | "cat" | "ocelot" | "goat" => 10.0,
        "spider" | "cave_spider" => 16.0,
        "horse" | "donkey" | "mule" | "llama" | "trader_llama" | "camel" => 20.0,
        "zombie" | "husk" | "drowned" | "skeleton" | "creeper" | "panda" => 20.0,
        "polar_bear" => 30.0,
        "copper_golem" => 12.0,
        "iron_golem" => 100.0,
        _ => 20.0,
    }
}

/// True for locally simulated mob kinds that chase and hit the player at night.
/// Approximate single-player entity hitbox (width, height) in blocks for local mob kinds.
pub fn mob_size(kind: i32) -> (f64, f64) {
    let name = crate::builtin::entity_type_name(kind as u32).unwrap_or("");
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "chicken" => (0.4, 0.7),
        "rabbit" => (0.4, 0.5),
        "parrot" => (0.5, 0.9),
        "sheep" => (0.9, 1.3),
        "wolf" => (0.6, 0.85),
        "pig" | "cow" => (0.9, 0.9 + if name.ends_with("cow") { 0.5 } else { 0.0 }),
        "fox" | "cat" | "ocelot" => (0.6, 0.7),
        "horse" | "donkey" | "mule" | "llama" | "trader_llama" | "camel" => (0.9, 1.6),
        "goat" => (0.9, 1.3),
        "panda" | "polar_bear" => (1.3, 1.4),
        "spider" | "cave_spider" => (1.4, 0.9),
        "iron_golem" => (1.4, 2.7),
        "copper_golem" => (0.49, 0.98),
        _ => (0.6, 1.8),
    }
}

pub fn is_hostile_kind(kind: i32) -> bool {
    matches!(
        crate::builtin::entity_type_name(kind as u32),
        Some("minecraft:zombie") | Some("minecraft:husk") | Some("minecraft:drowned") | Some("minecraft:skeleton") | Some("minecraft:spider") | Some("minecraft:creeper")
    )
}

/// 26.4 `minecraft:burn_in_daylight` entity type tag: undead that catch fire in sunlight.
/// Parched and husk are intentionally absent (26.4 tag lists 11 types including
/// drowned, zombie_nautilus and frostbite).
pub fn burns_in_daylight(kind: i32) -> bool {
    matches!(
        crate::builtin::entity_type_name(kind as u32),
        Some("minecraft:skeleton")
            | Some("minecraft:stray")
            | Some("minecraft:wither_skeleton")
            | Some("minecraft:bogged")
            | Some("minecraft:zombie")
            | Some("minecraft:zombie_horse")
            | Some("minecraft:zombie_villager")
            | Some("minecraft:drowned")
            | Some("minecraft:zombie_nautilus")
            | Some("minecraft:frostbite")
            | Some("minecraft:phantom")
    )
}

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
    /// Remaining health per mob id; mobs are removed from `entities` when this reaches zero.
    pub health: HashMap<i32, f32>,
    timers: HashMap<i32, f32>,
    attack_timers: HashMap<i32, f32>,
    /// Explosion/knockback impulse per mob id (26.4 wind charge push), decayed each tick.
    knockback: HashMap<i32, [f64; 3]>,
    rng: u64,
    origin: [f64; 3],
}

impl LocalMobs {
    /// Spawn up to `count` mobs of the given entity type ids within 6..=26 blocks of `origin`.
    /// Attempts landing in water or on unloaded-height columns are skipped.
    pub fn spawn(origin: [f64; 3], kinds: &[i32], count: usize, seed: u64) -> Self {
        let mut rng = seed;
        let mut entities = HashMap::new();
        let mut health = HashMap::new();
        let mut timers = HashMap::new();
        let mut spawned = 0usize;
        if kinds.is_empty() {
            return Self { entities, health: HashMap::new(), timers, attack_timers: HashMap::new(), knockback: HashMap::new(), rng, origin };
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
                yaw, goal_yaw: yaw, pitch: 0.0, goal_pitch: 0.0, head_yaw: yaw, goal_head_yaw: yaw, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default()
            });
            timers.insert(id, (xorshift(&mut rng) % 30) as f32 / 10.0);
            health.insert(id, mob_max_health(kind));
            spawned += 1;
        }
        Self { entities, health, timers, attack_timers: HashMap::new(), knockback: HashMap::new(), rng, origin }
    }

    /// Spawn hostile mobs (zombies by default) that chase the player at night.
    pub fn spawn_hostile(origin: [f64; 3], kinds: &[i32], count: usize, seed: u64) -> Self {
        let mut mobs = Self::spawn(origin, kinds, count, seed);
        // Spawn slightly closer than animals so night encounters happen within sight.
        for m in mobs.entities.values_mut() {
            let dx = m.pos[0] - origin[0];
            let dz = m.pos[2] - origin[2];
            let dist = (dx * dx + dz * dz).sqrt().max(1e-6);
            let want = 8.0 + (m.uuid[0] as f64 / 255.0) * 8.0;
            let nx = origin[0] + dx / dist * want;
            let nz = origin[2] + dz / dist * want;
            let h = height_at(nx.floor() as i32, nz.floor() as i32);
            if h > SEA_LEVEL && h <= 110 {
                m.pos = [nx, h as f64 + 1.0, nz];
                m.goal_pos = m.pos;
            }
        }
        mobs
    }

    /// Spawn a single mob at an exact position (used by the single-player `/summon` command).
    /// The id is chosen above every existing id so it never overwrites a wandering or night mob.
    /// The steering origin moves to the summon position so the new mob can wander around it.
    pub fn spawn_at(&mut self, kind: i32, pos: [f64; 3]) -> i32 {
        let id = self.entities.keys().copied().max().unwrap_or(9_999).max(9_999) + 1;
        let yaw = (xorshift(&mut self.rng) % 360) as f32;
        self.origin = pos;
        self.entities.insert(id, Entity {
            id, uuid: [id as u8; 16], kind, pos, goal_pos: pos, velocity: [0.0; 3],
            yaw, goal_yaw: yaw, pitch: 0.0, goal_pitch: 0.0, head_yaw: yaw, goal_head_yaw: yaw,
            on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0,
            swing_offhand: false, item: None, equipment: [None; 6], ..Default::default()
        });
        self.health.insert(id, mob_max_health(kind));
        self.timers.insert(id, 1.0);
        self.attack_timers.remove(&id);
        id
    }

    /// Apply melee damage to a mob, returning true when its health drops to zero.
    pub fn damage(&mut self, id: i32, amount: f32) -> bool {
        if !amount.is_finite() || amount <= 0.0 { return false; }
        let Some(entity) = self.entities.get_mut(&id) else { return false; };
        let max = mob_max_health(entity.kind);
        let hp = self.health.entry(id).or_insert(max);
        *hp = (*hp - amount).max(0.0);
        entity.hurt_ticks = 10;
        *hp <= 0.0
    }

    /// Restore mob health (instant health effects), clamped to its maximum health.
    pub fn heal(&mut self, id: i32, amount: f32) {
        if !amount.is_finite() || amount <= 0.0 { return; }
        let Some(entity) = self.entities.get(&id) else { return; };
        let max = mob_max_health(entity.kind);
        let hp = self.health.entry(id).or_insert(max);
        *hp = (*hp + amount).min(max);
    }

    /// Adds an impulse (blocks/tick) to a mob, e.g. from a wind charge burst.
    pub fn push(&mut self, id: i32, impulse: [f64; 3]) {
        if !impulse.iter().all(|v| v.is_finite()) || !self.entities.contains_key(&id) { return; }
        let slot = self.knockback.entry(id).or_insert([0.0; 3]);
        slot[0] += impulse[0];
        slot[1] += impulse[1];
        slot[2] += impulse[2];
    }

    /// Advance steering and movement by `dt` seconds. Mobs turn around when the next step
    /// would enter water, climb/drop more than half a block, leave the 40-block area or hit blocks.
    pub fn tick(&mut self, dt: f64, world: &World) {
        let _ = self.tick_with_target(dt, world, None);
    }

    /// Like `tick`, but hostile mobs steer toward `target` (player feet position) and return the
    /// ids that landed an attack during this tick, at most once per second per mob.
    pub fn tick_with_target(&mut self, dt: f64, world: &World, target: Option<[f64; 3]>) -> Vec<i32> {
        let mut attacks: Vec<i32> = Vec::new();
        for (id, m) in self.entities.iter_mut() {
            let kb = self.knockback.remove(id).unwrap_or([0.0; 3]);
            let t = self.timers.entry(*id).or_insert(0.0);
            *t -= dt as f32;
            let mut chasing = false;
            if is_hostile_kind(m.kind) {
                if let Some(tp) = target {
                    let dx = tp[0] - m.pos[0];
                    let dz = tp[2] - m.pos[2];
                    let dist = (dx * dx + dz * dz).sqrt();
                    if dist < 20.0 && dist > 1e-3 {
                        let kind_name = crate::builtin::entity_type_name(m.kind as u32);
                        // 骷髅家族用弓远程攻击，保持约 9 格距离（26.4 RangedBowAttackGoal 20 格索敌、进入 9 格停下）；
                        // 它们不进行近战攻击，由引擎侧的骷髅弓 AI 负责射箭。
                        let is_skeleton = matches!(kind_name, Some("minecraft:skeleton" | "minecraft:stray" | "minecraft:wither_skeleton" | "minecraft:bogged" | "minecraft:parched"));
                        let keep_distance = if is_skeleton { 9.0 } else { 1.5 };
                        if dist > keep_distance {
                            m.velocity = [dx / dist * 1.9, 0.0, dz / dist * 1.9];
                        } else {
                            m.velocity = [0.0, 0.0, 0.0];
                            // 爬行者不进行近战攻击（26.4 doHurtTarget 只返回 true），由引擎侧引信膨胀/爆炸处理。
                            if kind_name != Some("minecraft:creeper") && !is_skeleton {
                                let at = self.attack_timers.entry(*id).or_insert(0.0);
                                *at -= dt as f32;
                                if *at <= 0.0 {
                                    *at = 1.0;
                                    attacks.push(*id);
                                }
                            }
                        }
                        m.yaw = (dx as f32).atan2(dz as f32).to_degrees();
                        m.goal_yaw = m.yaw;
                        m.head_yaw = m.yaw;
                        m.goal_head_yaw = m.yaw;
                        *t = 2.0;
                        chasing = true;
                    }
                }
            }
            if *t <= 0.0 {
                *t = 2.0 + (xorshift(&mut self.rng) % 300) as f32 / 100.0;
                let a = (xorshift(&mut self.rng) % 360) as f64 * std::f64::consts::PI / 180.0;
                m.velocity = [a.cos() * 1.3, 0.0, a.sin() * 1.3];
            }
            let (vx, vz) = (m.velocity[0], m.velocity[2]);
            if vx != 0.0 || vz != 0.0 {
                let nx = m.pos[0] + vx * dt;
                let nz = m.pos[2] + vz * dt;
                let bx = nx.floor() as i32;
                let bz = nz.floor() as i32;
                let h = height_at(bx, bz);
                let cur_h = m.pos[1] - 1.0;
                let outside = (nx - self.origin[0]).abs() > 40.0 || (nz - self.origin[2]).abs() > 40.0;
                let blocked = world.block_state(bx, h + 1, bz) != 0 || world.block_state(bx, h + 2, bz) != 0;
                if h <= SEA_LEVEL || (h as f64 - cur_h).abs() > 0.6 || outside || blocked {
                    if chasing {
                        // Slide around obstacles while still closing in.
                        m.velocity = [vx * 0.5 - vz * 0.8, 0.0, vx * 0.8 + vz * 0.5];
                    } else {
                        m.velocity = [-vx, 0.0, -vz];
                    }
                } else {
                    m.pos = [nx, h as f64 + 1.0, nz];
                    m.yaw = (vx as f32).atan2(vz as f32).to_degrees();
                    m.head_yaw = m.yaw;
                    m.goal_pos = m.pos;
                    m.goal_yaw = m.yaw;
                    m.goal_head_yaw = m.head_yaw;
                }
            }
            // 爆炸/风弹击退：独立于追踪速度，逐刻减半；撞到高差/障碍时只保留水平滑动。
            if kb[0].abs() > 1e-4 || kb[1].abs() > 1e-4 || kb[2].abs() > 1e-4 {
                let nx = (m.pos[0] + kb[0] * dt).clamp(self.origin[0] - 40.0, self.origin[0] + 40.0);
                let nz = (m.pos[2] + kb[2] * dt).clamp(self.origin[2] - 40.0, self.origin[2] + 40.0);
                let bx = nx.floor() as i32;
                let bz = nz.floor() as i32;
                let h = height_at(bx, bz);
                let cur_h = m.pos[1] - 1.0;
                let blocked = world.block_state(bx, h + 1, bz) != 0 || world.block_state(bx, h + 2, bz) != 0;
                if h > SEA_LEVEL && (h as f64 - cur_h).abs() <= 0.6 && !blocked {
                    m.pos[0] = nx;
                    m.pos[2] = nz;
                    m.pos[1] = (h as f64 + 1.0 + kb[1] * dt).max(h as f64 + 1.0);
                } else {
                    m.pos[0] = (m.pos[0] + kb[0] * dt).clamp(self.origin[0] - 40.0, self.origin[0] + 40.0);
                    m.pos[2] = (m.pos[2] + kb[2] * dt).clamp(self.origin[2] - 40.0, self.origin[2] + 40.0);
                }
                m.goal_pos = m.pos;
                let decayed = [kb[0] * 0.5, kb[1] * 0.5, kb[2] * 0.5];
                if decayed.iter().any(|v| v.abs() > 0.01) {
                    self.knockback.insert(*id, decayed);
                }
            }
        }
        attacks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalWorld;

    #[test]
    fn hostile_zombie_chases_and_attacks_target() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let zombie = crate::builtin::entity_type_id("minecraft:zombie").expect("zombie kind") as i32;
        let mut mobs = LocalMobs::spawn_hostile(spawn, &[zombie], 1, 777);
        let id = *mobs.entities.keys().next().unwrap();
        let (tx, tz) = (spawn[0] + 3.0, spawn[2]);
        let h = height_at(tx.floor() as i32, tz.floor() as i32) as f64 + 1.0;
        {
            let e = mobs.entities.get_mut(&id).unwrap();
            e.pos = [tx, h, tz];
            e.goal_pos = e.pos;
        }
        let mut attacked = 0usize;
        for _ in 0..80 {
            attacked += mobs.tick_with_target(0.05, &local.world, Some(spawn)).len();
        }
        let e = mobs.entities.get(&id).unwrap();
        let dist = ((e.pos[0] - spawn[0]).powi(2) + (e.pos[2] - spawn[2]).powi(2)).sqrt();
        assert!(dist < 2.0, "zombie should have closed in: dist={dist}");
        assert!(attacked >= 2, "zombie should attack about once per second, got {attacked}");
        let far = [spawn[0] + 100.0, spawn[1], spawn[2]];
        let idle_before = mobs.entities.get(&id).unwrap().pos;
        let hits = mobs.tick_with_target(0.05, &local.world, Some(far));
        assert!(hits.is_empty());
        assert_eq!(mobs.entities.get(&id).unwrap().pos[0], idle_before[0]);
    }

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

    #[test]
    fn push_impulse_moves_mob_and_decays() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let zombie = crate::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let mut mobs = LocalMobs::spawn(spawn, &[], 0, 1);
        let id = mobs.spawn_at(zombie, spawn);
        let before = mobs.entities[&id].pos;
        mobs.push(id, [4.0, 0.0, 0.0]);
        let far = [spawn[0] + 100.0, spawn[1], spawn[2]];
        for _ in 0..12 {
            let _ = mobs.tick_with_target(0.05, &local.world, Some(far));
        }
        let after = mobs.entities[&id].pos;
        assert!(after[0] > before[0] + 0.1, "knockback should push the mob: {before:?} -> {after:?}");
        assert!(after[0] < before[0] + 0.6);
        assert!((after[2] - before[2]).abs() < 1e-6);
    }

    #[test]
    fn spawn_lists_resolve_to_entity_type_ids() {
        for name in MOB_IDS.iter().chain(HOSTILE_IDS.iter()) {
            let id = crate::builtin::entity_type_id(name).unwrap_or_else(|| panic!("missing entity type {name}"));
            if HOSTILE_IDS.contains(name) {
                assert!(is_hostile_kind(id as i32), "{name} should be hostile");
            } else {
                assert!(!is_hostile_kind(id as i32), "{name} should not be hostile");
            }
        }
    }

    #[test]
    fn spawn_at_adds_a_mob_at_the_exact_position_with_a_unique_id() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let pig = crate::builtin::entity_type_id("minecraft:pig").unwrap() as i32;
        let zombie = crate::builtin::entity_type_id("minecraft:zombie").unwrap() as i32;
        let mut mobs = LocalMobs::spawn(spawn, &[pig], 3, 99);
        let before: Vec<i32> = mobs.entities.keys().copied().collect();
        let pos = [spawn[0] + 2.5, spawn[1], spawn[2] - 3.5];
        let a = mobs.spawn_at(zombie, pos);
        let b = mobs.spawn_at(zombie, [pos[0] + 1.0, pos[1], pos[2]]);
        assert_ne!(a, b);
        assert!(!before.contains(&a) && !before.contains(&b));
        assert_eq!(mobs.entities[&a].kind, zombie);
        assert_eq!(mobs.entities[&a].pos, pos);
        assert_eq!(mobs.entities[&a].goal_pos, pos);
        assert_eq!(mobs.entities[&b].pos, [pos[0] + 1.0, pos[1], pos[2]]);
        assert_eq!(mobs.origin, [pos[0] + 1.0, pos[1], pos[2]]);
        mobs.tick(0.05, &local.world);
        assert!(mobs.entities.contains_key(&a) && mobs.entities.contains_key(&b));
    }

    #[test]
    fn creeper_closes_in_without_landing_melee_attacks() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let creeper = crate::builtin::entity_type_id("minecraft:creeper").expect("creeper kind") as i32;
        let mut mobs = LocalMobs::spawn_hostile(spawn, &[creeper], 1, 777);
        let id = *mobs.entities.keys().next().unwrap();
        let (tx, tz) = (spawn[0] + 3.0, spawn[2]);
        let h = height_at(tx.floor() as i32, tz.floor() as i32) as f64 + 1.0;
        {
            let e = mobs.entities.get_mut(&id).unwrap();
            e.pos = [tx, h, tz];
            e.goal_pos = e.pos;
        }
        let mut attacked = 0usize;
        for _ in 0..80 {
            attacked += mobs.tick_with_target(0.05, &local.world, Some(spawn)).len();
        }
        let e = mobs.entities.get(&id).unwrap();
        let dist = ((e.pos[0] - spawn[0]).powi(2) + (e.pos[2] - spawn[2]).powi(2)).sqrt();
        assert!(dist < 2.0, "creeper should have closed in: dist={dist}");
        assert_eq!(attacked, 0, "creeper must not land melee hits");
    }

    #[test]
    fn skeleton_holds_bow_range_and_never_lands_melee_attacks() {
        let ids = crate::local::TerrainIds {
            stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 10,
        };
        let local = LocalWorld::new(ids, 2);
        let spawn = local.spawn_point();
        let skeleton = crate::builtin::entity_type_id("minecraft:skeleton").expect("skeleton kind") as i32;
        let mut mobs = LocalMobs::spawn_hostile(spawn, &[skeleton], 1, 777);
        let id = *mobs.entities.keys().next().unwrap();
        // 放在 9 格内（8 格），骷髅进入驻足射箭距离后不应再靠近，也不应近战。
        let (tx, tz) = (spawn[0] - 8.0, spawn[2]);
        let h = height_at(tx.floor() as i32, tz.floor() as i32) as f64 + 1.0;
        {
            let e = mobs.entities.get_mut(&id).unwrap();
            e.pos = [tx, h, tz];
            e.goal_pos = e.pos;
        }
        let mut attacked = 0usize;
        for _ in 0..80 {
            attacked += mobs.tick_with_target(0.05, &local.world, Some(spawn)).len();
        }
        let e = mobs.entities.get(&id).unwrap();
        let dist = ((e.pos[0] - spawn[0]).powi(2) + (e.pos[2] - spawn[2]).powi(2)).sqrt();
        assert!((dist - 8.0).abs() < 1e-6, "skeleton should hold bow range: dist={dist}");
        assert!((e.pos[0], e.pos[2]) == (tx, tz), "skeleton should not step closer");
        assert!((e.yaw - 90.0).abs() < 1e-3, "skeleton should face the target: yaw={}", e.yaw);
        assert_eq!(attacked, 0, "skeleton must not land melee hits");
    }
}
