//! Single-player dropped item entities: gravity, bouncing, pickup delay and despawn.
use std::collections::HashMap;

use crate::builtin;
use crate::entities::Entity;

pub const ITEM_ENTITY_NAME: &str = "minecraft:item";
pub const ITEM_PICKUP_DELAY: f64 = 0.4;
pub const ITEM_LIFETIME: f64 = 300.0;
pub const ITEM_GRAVITY: f64 = 16.0;
pub const ITEM_MAX_FALL_SPEED: f64 = 40.0;
pub const ITEM_HEIGHT: f64 = 0.25;
pub const PLAYER_PICKUP_RADIUS: f64 = 1.5;

/// Single-player item components shared by inventory stacks, drops and saves.
#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalItemComponents {
    /// Custom item name (anvil rename, max 50 characters).
    #[serde(default)]
    pub name: Option<String>,
    /// (enchantment id, level) pairs kept sorted by id.
    #[serde(default)]
    pub enchantments: Vec<(String, i32)>,
    /// Potion id carried by potion items (for example `minecraft:strength`).
    #[serde(default)]
    pub potion: Option<String>,
    /// (banner pattern id, DyeColor id) layers applied with a loom.
    #[serde(default)]
    pub banner_patterns: Vec<(String, i32)>,
    /// Filled map id carried by the `filled_map` item.
    #[serde(default)]
    pub map_id: Option<i32>,
    /// Pending cartography post-processing: 0 = LOCK, 1 = SCALE.
    #[serde(default)]
    pub map_post_processing: Option<i32>,
    /// Pages of a written/writable book, used by single-player lecterns.
    #[serde(default)]
    pub book_pages: Vec<String>,
    /// Decoration items of a decorated pot item, in vanilla order
    /// back, left, right, front. `None` means the item default (all bricks).
    #[serde(default)]
    pub pot_decorations: Option<[Option<String>; 4]>,
    #[serde(default)]
    pub base_color: Option<i32>,
    #[serde(default)]
    pub book_generation: i32,
    #[serde(default)]
    pub firework_explosion: Option<LocalFireworkExplosion>,
    #[serde(default)]
    pub fireworks: Option<LocalFireworks>,
    #[serde(default)]
    pub armor_trim: Option<LocalArmorTrim>,
    #[serde(default)]
    pub container: Vec<LocalContainerStack>,
    #[serde(default)]
    pub charged_projectiles: Vec<LocalChargedProjectile>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalChargedProjectile {
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub components: LocalItemComponents,
    #[serde(default)]
    pub intangible: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalContainerStack {
    #[serde(default)]
    pub slot: i32,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub state: u32,
    #[serde(default)]
    pub count: i32,
    #[serde(default)]
    pub damage: i32,
    #[serde(default)]
    pub components: LocalItemComponents,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalArmorTrim {
    #[serde(default)]
    pub material: String,
    #[serde(default)]
    pub pattern: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalFireworkExplosion {
    #[serde(default)]
    pub shape: i32,
    #[serde(default)]
    pub colors: Vec<i32>,
    #[serde(default)]
    pub fade_colors: Vec<i32>,
    #[serde(default)]
    pub has_trail: bool,
    #[serde(default)]
    pub has_twinkle: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalFireworks {
    #[serde(default)]
    pub flight_duration: i32,
    #[serde(default)]
    pub explosions: Vec<LocalFireworkExplosion>,
}

/// Per-entity metadata that `Entity` itself does not carry (block state, age, pickup delay).
#[derive(Clone, Debug)]
pub struct DropMeta {
    /// Block state id used when the stack is picked up (for example a log axis).
    pub state: u32,
    /// Tool damage carried by the stack (0 for freshly dropped blocks/mob loot).
    pub damage: i32,
    /// Custom name / enchantments carried by the stack.
    pub components: LocalItemComponents,
    pub age: f64,
    pub pickup_delay: f64,
}

/// Dropped item entities for the single-player loop, keyed like `LocalMobs`.
pub struct LocalDrops {
    pub entities: HashMap<i32, Entity>,
    pub meta: HashMap<i32, DropMeta>,
    next_id: i32,
}

impl Default for LocalDrops {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalDrops {
    pub fn new() -> Self {
        Self { entities: HashMap::new(), meta: HashMap::new(), next_id: 1_000_000 }
    }

    /// Spawn a dropped stack at `pos` (bottom center) with initial `velocity`.
    /// Returns the entity id, or 0 if the item name is unknown or the count is empty.
    pub fn spawn(&mut self, item: &str, state: u32, count: i32, pos: [f64; 3], velocity: [f64; 3]) -> i32 {
        self.spawn_with_damage(item, state, count, 0, pos, velocity)
    }

    /// Spawn a dropped stack that keeps tool damage (single-player death drops).
    pub fn spawn_with_damage(&mut self, item: &str, state: u32, count: i32, damage: i32, pos: [f64; 3], velocity: [f64; 3]) -> i32 {
        self.spawn_with_components(item, state, count, damage, LocalItemComponents::default(), pos, velocity)
    }

    /// Spawn a dropped stack with its full single-player item components.
    pub fn spawn_with_components(&mut self, item: &str, state: u32, count: i32, damage: i32, components: LocalItemComponents, pos: [f64; 3], velocity: [f64; 3]) -> i32 {
        if count <= 0 {
            return 0;
        }
        let Some(item_id) = builtin::item_id(item) else {
            return 0;
        };
        let kind = builtin::entity_type_id(ITEM_ENTITY_NAME).map(|k| k as i32).unwrap_or(-1);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.entities.insert(id, Entity {
            id,
            uuid: [id as u8; 16],
            kind,
            pos,
            goal_pos: pos,
            velocity,
            yaw: 0.0,
            goal_yaw: 0.0,
            pitch: 0.0,
            goal_pitch: 0.0,
            head_yaw: 0.0,
            goal_head_yaw: 0.0,
            on_ground: false,
            hurt_ticks: 0,
            death_ticks: 0,
            shared_flags: 0,
            swing_ticks: 0,
            swing_offhand: false,
            item: Some((item_id, count)),
            equipment: [None; 6], ..Default::default()
        });
        self.meta.insert(id, DropMeta { state, damage: damage.max(0), components, age: 0.0, pickup_delay: ITEM_PICKUP_DELAY });
        id
    }

    pub fn remove(&mut self, id: i32) -> Option<Entity> {
        self.meta.remove(&id);
        self.entities.remove(&id)
    }

    /// True once the 0.4 second pickup delay has elapsed.
    pub fn ready_for_pickup(&self, id: i32) -> bool {
        self.meta.get(&id).map_or(false, |m| m.pickup_delay <= 0.0)
    }

    /// Advance gravity, block collision, bouncing, ground friction, age and despawn by `dt` seconds.
    pub fn tick(&mut self, dt: f64, solid: &dyn Fn(i32, i32, i32) -> bool) {
        let dt = dt.clamp(0.0, 0.1);
        let mut expired = Vec::new();
        for (id, e) in self.entities.iter_mut() {
            let Some(meta) = self.meta.get_mut(id) else {
                continue;
            };
            meta.age += dt;
            meta.pickup_delay = (meta.pickup_delay - dt).max(0.0);
            if meta.age >= ITEM_LIFETIME {
                expired.push(*id);
                continue;
            }
            let mut vx = e.velocity[0];
            let mut vy = e.velocity[1];
            let mut vz = e.velocity[2];
            // Gravity is applied even while resting so ground contact stays stable each frame.
            vy = (vy - ITEM_GRAVITY * dt).max(-ITEM_MAX_FALL_SPEED);
            let blocked = |x: f64, y: f64, z: f64| {
                let bx = x.floor() as i32;
                let bz = z.floor() as i32;
                solid(bx, y.floor() as i32, bz) || solid(bx, (y + ITEM_HEIGHT).floor() as i32, bz)
            };
            let nx = e.pos[0] + vx * dt;
            if blocked(nx, e.pos[1], e.pos[2]) {
                vx = 0.0;
            } else {
                e.pos[0] = nx;
            }
            let nz = e.pos[2] + vz * dt;
            if blocked(e.pos[0], e.pos[1], nz) {
                vz = 0.0;
            } else {
                e.pos[2] = nz;
            }
            if vy <= 0.0 {
                let ny = e.pos[1] + vy * dt;
                if blocked(e.pos[0], ny, e.pos[2]) {
                    e.pos[1] = (ny.floor() + 1.0) as f64;
                    if vy < -1.5 {
                        vy = -vy * 0.3;
                        e.on_ground = false;
                    } else {
                        vy = 0.0;
                        e.on_ground = true;
                    }
                } else {
                    e.pos[1] = ny;
                    e.on_ground = false;
                }
            } else {
                let ny = e.pos[1] + vy * dt;
                if blocked(e.pos[0], ny, e.pos[2]) {
                    vy = 0.0;
                } else {
                    e.pos[1] = ny;
                }
                e.on_ground = false;
            }
            let drag = if e.on_ground { 0.5f64.powf(dt * 20.0) } else { 0.98f64.powf(dt * 20.0) };
            vx *= drag;
            vz *= drag;
            if vx.abs() < 0.001 {
                vx = 0.0;
            }
            if vz.abs() < 0.001 {
                vz = 0.0;
            }
            e.velocity = [vx, vy, vz];
            e.goal_pos = e.pos;
        }
        for id in expired {
            self.entities.remove(&id);
            self.meta.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground(x: i32, y: i32, z: i32) -> bool {
        y <= 63 && x.abs() < 4 && z.abs() < 4
    }

    #[test]
    fn dropped_item_falls_bounces_and_settles_on_the_ground() {
        let mut drops = LocalDrops::new();
        let id = drops.spawn("minecraft:stone", 1, 3, [0.5, 70.0, 0.5], [0.0; 3]);
        assert!(id > 0);
        let mut bounced = false;
        for _ in 0..600 {
            drops.tick(1.0 / 60.0, &ground);
            if let Some(e) = drops.entities.get(&id) {
                if e.velocity[1] > 0.1 {
                    bounced = true;
                }
            }
        }
        let e = drops.entities.get(&id).expect("drop should still exist");
        assert!((e.pos[1] - 64.0).abs() < 1e-6, "y={}", e.pos[1]);
        assert!(e.on_ground);
        assert!(e.velocity[1].abs() < 1e-9);
        assert!(bounced, "drop should bounce before settling");
        assert_eq!(e.item, Some((builtin::item_id("minecraft:stone").unwrap(), 3)));
        assert_eq!(drops.meta.get(&id).unwrap().state, 1);
        assert!(drops.ready_for_pickup(id));
    }

    #[test]
    fn dropped_item_stops_against_a_wall() {
        let wall = |x: i32, y: i32, z: i32| ground(x, y, z) || (x == 2 && (64..=66).contains(&y));
        let mut drops = LocalDrops::new();
        let id = drops.spawn("minecraft:dirt", 0, 1, [0.5, 64.0, 0.5], [4.0, 0.0, 0.0]);
        for _ in 0..120 {
            drops.tick(1.0 / 60.0, &wall);
        }
        let e = drops.entities.get(&id).expect("drop should still exist");
        assert!(e.pos[0] + 0.125 <= 2.0, "x={}", e.pos[0]);
        assert!(e.velocity[0].abs() < 1e-9);
    }

    #[test]
    fn dropped_item_obeys_pickup_delay_and_despawns_after_five_minutes() {
        let mut drops = LocalDrops::new();
        let id = drops.spawn("minecraft:dirt", 0, 1, [0.5, 64.0, 0.5], [0.0; 3]);
        assert!(!drops.ready_for_pickup(id));
        drops.tick(0.2, &ground);
        assert!(!drops.ready_for_pickup(id));
        // tick clamps dt to 0.1s, so the first call only consumed 0.1 of the 0.4s delay.
        for _ in 0..4 {
            drops.tick(0.1, &ground);
        }
        assert!(drops.ready_for_pickup(id));
        for _ in 0..3000 {
            drops.tick(0.1, &ground);
        }
        assert!(!drops.entities.contains_key(&id));
        assert!(!drops.meta.contains_key(&id));
        assert_eq!(drops.spawn("minecraft:not_an_item", 0, 1, [0.5, 64.0, 0.5], [0.0; 3]), 0);
        assert_eq!(drops.spawn("minecraft:dirt", 0, 0, [0.5, 64.0, 0.5], [0.0; 3]), 0);
    }
}
