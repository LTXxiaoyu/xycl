use serde::{Deserialize, Serialize};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::rail;
use crate::{LocalInventory, LocalSaveStack, LocalStack};

pub const MINECART_WIDTH: f64 = 0.98;
pub const MINECART_HEIGHT: f64 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CartKind {
    Rideable,
    Chest,
    Hopper,
    Furnace,
    Tnt,
}

impl CartKind {
    pub fn from_item(item: &str) -> Option<Self> {
        match item {
            "minecraft:minecart" => Some(Self::Rideable),
            "minecraft:chest_minecart" => Some(Self::Chest),
            "minecraft:hopper_minecart" => Some(Self::Hopper),
            "minecraft:furnace_minecart" => Some(Self::Furnace),
            "minecraft:tnt_minecart" => Some(Self::Tnt),
            _ => None,
        }
    }

    pub fn item_name(self) -> &'static str {
        match self {
            Self::Rideable => "minecraft:minecart",
            Self::Chest => "minecraft:chest_minecart",
            Self::Hopper => "minecraft:hopper_minecart",
            Self::Furnace => "minecraft:furnace_minecart",
            Self::Tnt => "minecraft:tnt_minecart",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Rideable => "rideable",
            Self::Chest => "chest",
            Self::Hopper => "hopper",
            Self::Furnace => "furnace",
            Self::Tnt => "tnt",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "rideable" | "minecart" | "" => Some(Self::Rideable),
            "chest" => Some(Self::Chest),
            "hopper" => Some(Self::Hopper),
            "furnace" => Some(Self::Furnace),
            "tnt" => Some(Self::Tnt),
            _ => None,
        }
    }

    pub fn container_slots(self) -> usize {
        match self {
            Self::Chest => 27,
            Self::Hopper => 5,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalMinecart {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub velocity: [f64; 3],
    pub kind: CartKind,
    pub fuel: i32,
    pub push: [f64; 3],
    pub fuse: i32,
    pub enabled: bool,
    pub chest_items: Vec<Option<LocalStack>>,
    pub on_ground: bool,
    pub on_rails: bool,
    pub hurt: i32,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct LocalMinecartSave {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub fuel: i32,
    #[serde(default = "default_cart_fuse")]
    pub fuse: i32,
    #[serde(default = "default_cart_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub chest_items: Vec<LocalSaveStack>,
}

fn default_cart_fuse() -> i32 { -1 }
fn default_cart_enabled() -> bool { true }

impl Default for LocalMinecartSave {
    fn default() -> Self {
        Self {
            x: 0.0, y: 0.0, z: 0.0, yaw: 0.0,
            kind: String::new(), fuel: 0, fuse: -1, enabled: true, chest_items: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CartTick {
    pub explode_power: Option<f32>,
    pub eject_passenger: bool,
}

fn solid_state(world: &World, solid_states: &[bool], x: i32, y: i32, z: i32) -> bool {
    let state = world.block_state(x, y, z);
    state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
}

fn aabb_solid(world: &World, solid_states: &[bool], min: [f64; 3], max: [f64; 3]) -> bool {
    let x0 = (min[0] + 0.001).floor() as i32;
    let x1 = (max[0] - 0.001).floor() as i32;
    let y0 = (min[1] + 0.001).floor() as i32;
    let y1 = (max[1] - 0.001).floor() as i32;
    let z0 = (min[2] + 0.001).floor() as i32;
    let z1 = (max[2] - 0.001).floor() as i32;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if solid_state(world, solid_states, x, y, z) { return true; }
            }
        }
    }
    false
}

fn prop_bool(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn water_at(world: &World, table: &BlockStateTable, x: i32, y: i32, z: i32) -> bool {
    let state = world.block_state(x, y, z);
    table.block_name(state) == Some("minecraft:water")
}

fn cart_explosion_power(horizontal_speed: f64, random: f64) -> f32 {
    (4.0 + random * 1.5 * horizontal_speed.min(5.0)) as f32
}

fn cart_random(seed: u64) -> f64 {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / ((1u64 << 53) as f64)
}

impl LocalMinecart {
    pub fn new(kind: CartKind, x: f64, y: f64, z: f64) -> Self {
        let slots = kind.container_slots();
        Self {
            x, y, z, yaw: 0.0, velocity: [0.0; 3], kind, fuel: 0, push: [0.0; 3],
            fuse: -1, enabled: true,
            chest_items: if slots > 0 { vec![None; slots] } else { Vec::new() },
            on_ground: false, on_rails: false, hurt: 0,
        }
    }

    pub fn from_save(save: &LocalMinecartSave, state_of: &dyn Fn(&str) -> u32) -> Option<Self> {
        if !(save.x.is_finite() && save.y.is_finite() && save.z.is_finite()) { return None; }
        let kind = CartKind::from_key(&save.kind)?;
        let slots = kind.container_slots();
        let mut chest_items = if slots > 0 { vec![None; slots] } else { Vec::new() };
        for s in &save.chest_items {
            if s.slot >= 0 && (s.slot as usize) < slots && s.count > 0 && !s.item.is_empty() {
                chest_items[s.slot as usize] = Some(LocalStack {
                    item: s.item.clone(), state: state_of(&s.item), count: s.count as i32,
                    damage: s.damage.clamp(0, i32::MAX as i64) as i32,
                    components: s.components.clone(), ..Default::default()
                });
            }
        }
        Some(Self {
            x: save.x, y: save.y, z: save.z, yaw: save.yaw, velocity: [0.0; 3], kind,
            fuel: save.fuel.max(0), push: [0.0; 3], fuse: if save.fuse < 0 { -1 } else { save.fuse },
            enabled: save.enabled, chest_items, on_ground: false, on_rails: false, hurt: 0,
        })
    }

    pub fn to_save(&self, chest_override: Option<&[Option<LocalStack>]>) -> LocalMinecartSave {
        let slots = self.kind.container_slots();
        let mut chest_items = Vec::new();
        if slots > 0 {
            let contents = chest_override.unwrap_or(&self.chest_items);
            for (i, s) in contents.iter().take(slots).enumerate() {
                if let Some(st) = s {
                    if st.count > 0 && !st.item.is_empty() {
                        chest_items.push(LocalSaveStack {
                            slot: i as i64, item: st.item.clone(), state: st.state as i64,
                            count: st.count as i64, damage: st.damage as i64,
                            components: st.components.clone(), ..Default::default()
                        });
                    }
                }
            }
        }
        LocalMinecartSave {
            x: self.x, y: self.y, z: self.z, yaw: self.yaw, kind: self.kind.key().to_string(),
            fuel: self.fuel, fuse: self.fuse, enabled: self.enabled, chest_items,
        }
    }

    pub fn aabb_min(&self) -> [f64; 3] {
        [self.x - MINECART_WIDTH / 2.0, self.y, self.z - MINECART_WIDTH / 2.0]
    }

    pub fn aabb_max(&self) -> [f64; 3] {
        [self.x + MINECART_WIDTH / 2.0, self.y + MINECART_HEIGHT, self.z + MINECART_WIDTH / 2.0]
    }

    fn move_colliding(&mut self, dx: f64, dy: f64, dz: f64, world: &World, solid_states: &[bool]) -> bool {
        let mut collided = false;
        if dx != 0.0 {
            let nx = self.x + dx;
            let min = [nx - MINECART_WIDTH / 2.0, self.y, self.z - MINECART_WIDTH / 2.0];
            let max = [nx + MINECART_WIDTH / 2.0, self.y + MINECART_HEIGHT, self.z + MINECART_WIDTH / 2.0];
            if !aabb_solid(world, solid_states, min, max) {
                self.x = nx;
            } else {
                self.velocity[0] = 0.0;
                collided = true;
            }
        }
        if dz != 0.0 {
            let nz = self.z + dz;
            let min = [self.x - MINECART_WIDTH / 2.0, self.y, nz - MINECART_WIDTH / 2.0];
            let max = [self.x + MINECART_WIDTH / 2.0, self.y + MINECART_HEIGHT, nz + MINECART_WIDTH / 2.0];
            if !aabb_solid(world, solid_states, min, max) {
                self.z = nz;
            } else {
                self.velocity[2] = 0.0;
                collided = true;
            }
        }
        if dy != 0.0 {
            let ny = self.y + dy;
            let min = [self.x - MINECART_WIDTH / 2.0, ny, self.z - MINECART_WIDTH / 2.0];
            let max = [self.x + MINECART_WIDTH / 2.0, ny + MINECART_HEIGHT, self.z + MINECART_WIDTH / 2.0];
            if !aabb_solid(world, solid_states, min, max) {
                self.y = ny;
                self.on_ground = false;
            } else {
                if dy < 0.0 {
                    let candidate = (ny.floor() + 1.0).max(self.y.floor());
                    let min = [self.x - MINECART_WIDTH / 2.0, candidate, self.z - MINECART_WIDTH / 2.0];
                    let max = [self.x + MINECART_WIDTH / 2.0, candidate + MINECART_HEIGHT, self.z + MINECART_WIDTH / 2.0];
                    if !aabb_solid(world, solid_states, min, max) {
                        self.y = candidate;
                    }
                    self.on_ground = true;
                }
                self.velocity[1] = 0.0;
            }
        }
        collided
    }

    fn slide_slowdown(&mut self, fraction: f64, actual: f64, in_water: bool) {
        let f = fraction.powf(actual);
        self.velocity[0] *= f;
        self.velocity[2] *= f;
        if in_water {
            let w = 0.95f64.powf(actual);
            self.velocity[0] *= w;
            self.velocity[2] *= w;
        }
    }

    fn furnace_slowdown(&mut self, actual: f64, in_water: bool) {
        let push_sq = self.push[0] * self.push[0] + self.push[2] * self.push[2];
        if push_sq > 1e-7 {
            let mut push = self.push;
            let delta_sq = self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2];
            if push_sq > 1e-4 && delta_sq > 0.001 {
                let dot = push[0] * self.velocity[0] + push[2] * self.velocity[2];
                let px = self.velocity[0] * dot / delta_sq;
                let pz = self.velocity[2] * dot / delta_sq;
                let pl = (px * px + pz * pz).sqrt();
                if pl > 1e-9 {
                    let len = push_sq.sqrt();
                    push = [px / pl * len, 0.0, pz / pl * len];
                }
            }
            self.velocity[0] = self.velocity[0] * 0.8 + push[0];
            self.velocity[2] = self.velocity[2] * 0.8 + push[2];
            if in_water {
                self.velocity[0] *= 0.1;
                self.velocity[2] *= 0.1;
            } else {
                let f = 0.98f64.powf(actual);
                self.velocity[0] *= f;
                self.velocity[2] *= f;
            }
            self.push = push;
        }
    }

    fn activator_effect(&mut self, table: &BlockStateTable, world: &World, pos: [i32; 3]) -> bool {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        if table.block_name(state) != Some("minecraft:activator_rail") || !prop_bool(table, state, "powered") {
            return false;
        }
        match self.kind {
            CartKind::Rideable => true,
            CartKind::Hopper => {
                self.enabled = false;
                false
            }
            CartKind::Tnt => {
                if self.fuse < 0 { self.fuse = 80; }
                false
            }
            _ => false,
        }
    }

    fn move_along_track(
        &mut self, actual: f64, rider: Option<[f64; 2]>, table: &BlockStateTable, world: &World,
        solid_states: &[bool], rail_pos: [i32; 3], shape: &str, activator_eject: &mut bool,
    ) -> Option<f32> {
        let state = world.block_state(rail_pos[0], rail_pos[1], rail_pos[2]);
        let name = table.block_name(state).unwrap_or("");
        let is_powered_rail = name == "minecraft:powered_rail";
        let powered_rail = is_powered_rail && prop_bool(table, state, "powered");
        let mut halt = is_powered_rail && !powered_rail;
        let in_water = water_at(world, table, rail_pos[0], rail_pos[1], rail_pos[2])
            || water_at(world, table, rail_pos[0], self.y.floor() as i32, rail_pos[2]);
        let slide = 0.0078125 * if in_water { 0.2 } else { 1.0 } * actual;
        let mut rail_y = rail_pos[1] as f64;
        match shape {
            "ascending_east" => self.velocity[0] -= slide,
            "ascending_west" => self.velocity[0] += slide,
            "ascending_north" => self.velocity[2] += slide,
            "ascending_south" => self.velocity[2] -= slide,
            _ => {}
        }
        if rail::is_ascending(shape) {
            rail_y += 1.0;
        }
        if let Some(r) = rider {
            let len = (r[0] * r[0] + r[1] * r[1]).sqrt();
            if len > 1e-9 {
                let mv = [r[0] / len, r[1] / len];
                let sq = self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2];
                if sq < 0.01 {
                    self.velocity[0] += mv[0] * 0.001;
                    self.velocity[2] += mv[1] * 0.001;
                    halt = false;
                }
            }
        }
        let (e0, e1) = rail::exits(shape);
        let mut xd = (e1[0] - e0[0]) as f64;
        let mut zd = (e1[2] - e0[2]) as f64;
        let len = (xd * xd + zd * zd).sqrt();
        if len < 1e-9 {
            return None;
        }
        let flip = self.velocity[0] * xd + self.velocity[2] * zd;
        if flip < 0.0 {
            xd = -xd;
            zd = -zd;
        }
        let speed = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt().min(2.0);
        let mut velocity = self.velocity;
        velocity[0] = speed * xd / len;
        velocity[2] = speed * zd / len;
        if halt {
            let sp = (velocity[0] * velocity[0] + velocity[2] * velocity[2]).sqrt();
            if sp < 0.03 {
                velocity[0] = 0.0;
                velocity[2] = 0.0;
            } else {
                velocity[0] *= 0.5;
                velocity[2] *= 0.5;
            }
        }
        let x0 = rail_pos[0] as f64 + 0.5 + e0[0] as f64 * 0.5;
        let z0 = rail_pos[2] as f64 + 0.5 + e0[2] as f64 * 0.5;
        let x1 = rail_pos[0] as f64 + 0.5 + e1[0] as f64 * 0.5;
        let z1 = rail_pos[2] as f64 + 0.5 + e1[2] as f64 * 0.5;
        let xd2 = x1 - x0;
        let zd2 = z1 - z0;
        let progress = if xd2.abs() < 1e-9 {
            self.z - z0
        } else if zd2.abs() < 1e-9 {
            self.x - x0
        } else {
            ((self.x - x0) * xd2 + (self.z - z0) * zd2) * 2.0
        };
        let progress = progress.clamp(0.0, 1.0);
        let nx = x0 + xd2 * progress;
        let nz = z0 + zd2 * progress;
        self.x = nx;
        self.z = nz;
        self.y = rail_y;
        let is_vehicle = rider.is_some();
        let scale = if is_vehicle { 0.75 } else { 1.0 };
        let max_speed = if in_water { 0.2 } else { 0.4 };
        let mx = (velocity[0] * scale).clamp(-max_speed, max_speed) * actual;
        let mz = (velocity[2] * scale).clamp(-max_speed, max_speed) * actual;
        let old_y = self.y;
        let _ = old_y;
        let _ = self.move_colliding(mx, 0.0, mz, world, solid_states);
        let fx = self.x.floor() as i32 - rail_pos[0];
        let fz = self.z.floor() as i32 - rail_pos[2];
        if e0[1] != 0 && fx == e0[0] && fz == e0[2] {
            self.y += e0[1] as f64;
        } else if e1[1] != 0 && fx == e1[0] && fz == e1[2] {
            self.y += e1[1] as f64;
        }
        self.velocity[0] = velocity[0];
        self.velocity[1] = velocity[1] * 0.0;
        self.velocity[2] = velocity[2];
        if self.kind == CartKind::Furnace {
            self.furnace_slowdown(actual, in_water);
        }
        let fraction = if is_vehicle { 0.997 } else { 0.96 };
        self.slide_slowdown(fraction, actual, in_water);
        if powered_rail {
            let sp = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
            if sp > 0.01 {
                self.velocity[0] += self.velocity[0] / sp * 0.06 * actual;
                self.velocity[2] += self.velocity[2] / sp * 0.06 * actual;
            } else {
                let axis = rail::shape_axis(shape);
                if axis == 1 {
                    if crate::redstone::neighbor_signal(world, table, [rail_pos[0] - 1, rail_pos[1], rail_pos[2]]) {
                        self.velocity[0] += 0.02;
                    } else if crate::redstone::neighbor_signal(world, table, [rail_pos[0] + 1, rail_pos[1], rail_pos[2]]) {
                        self.velocity[0] -= 0.02;
                    }
                } else if shape == "north_south" {
                    if crate::redstone::neighbor_signal(world, table, [rail_pos[0], rail_pos[1], rail_pos[2] - 1]) {
                        self.velocity[2] += 0.02;
                    } else if crate::redstone::neighbor_signal(world, table, [rail_pos[0], rail_pos[1], rail_pos[2] + 1]) {
                        self.velocity[2] -= 0.02;
                    }
                }
            }
        }
        if self.activator_effect(table, world, rail_pos) {
            *activator_eject = true;
        }
        self.on_rails = true;
        None
    }

    pub fn tick(&mut self, dt: f64, rider: Option<[f64; 2]>, table: &BlockStateTable, world: &World, solid_states: &[bool]) -> CartTick {
        let ticks = (dt.max(0.0) * 20.0).min(20.0);
        let mut remaining = ticks;
        let mut result = CartTick::default();
        while remaining > 0.0 {
            let actual = remaining.min(1.0);
            remaining -= actual;
            if self.kind == CartKind::Furnace && self.fuel > 0 {
                self.fuel -= 1;
                if self.fuel <= 0 {
                    self.fuel = 0;
                    self.push = [0.0; 3];
                }
            }
            if self.kind == CartKind::Tnt && self.fuse > 0 {
                self.fuse -= 1;
                if self.fuse == 0 {
                    let speed = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
                    let r = cart_random(((self.x * 31.0) as u64) ^ ((self.z * 17.0) as u64) ^ world.game_time);
                    result.explode_power = Some(cart_explosion_power(speed, r));
                    self.fuse = -1;
                    return result;
                }
            }
            if self.hurt > 0 { self.hurt -= 1; }
            self.velocity[1] -= 0.04 * actual;
            let floor_x = self.x.floor() as i32;
            let floor_y = self.y.floor() as i32;
            let floor_z = self.z.floor() as i32;
            let state = world.block_state(floor_x, floor_y, floor_z);
            let mut rail_pos = None;
            let mut shape = "";
            let mut cart_y = floor_y;
            if rail::is_rail(table, state) {
                rail_pos = Some([floor_x, floor_y, floor_z]);
                shape = rail::shape_of(table, state);
            } else {
                let below = world.block_state(floor_x, floor_y - 1, floor_z);
                if rail::is_rail(table, below) {
                    rail_pos = Some([floor_x, floor_y - 1, floor_z]);
                    shape = rail::shape_of(table, below);
                    cart_y = floor_y - 1;
                }
            }
            let mut collided = false;
            if let Some(rp) = rail_pos {
                let _ = cart_y;
                let mut eject = false;
                let _ = self.move_along_track(actual, rider, table, world, solid_states, rp, shape, &mut eject);
                if eject { result.eject_passenger = true; }
            } else {
                self.on_rails = false;
                let in_water = water_at(world, table, floor_x, floor_y, floor_z);
                let mut max_speed = if in_water { 0.2 } else { 0.4 };
                if self.kind == CartKind::Furnace {
                    max_speed *= if in_water { 0.75 } else { 0.5 };
                }
                self.velocity[0] = self.velocity[0].clamp(-max_speed, max_speed);
                self.velocity[2] = self.velocity[2].clamp(-max_speed, max_speed);
                if self.on_ground {
                    self.velocity[0] *= 0.5;
                    self.velocity[2] *= 0.5;
                }
                self.y += self.velocity[1] * actual;
                self.x += self.velocity[0] * actual;
                self.z += self.velocity[2] * actual;
                if self.kind == CartKind::Furnace {
                    self.furnace_slowdown(actual, in_water);
                }
                collided = self.move_colliding(0.0, 0.0, 0.0, world, solid_states);
                if !self.on_ground {
                    let f = 0.95f64.powf(actual);
                    self.velocity[0] *= f;
                    self.velocity[2] *= f;
                }
            }
            let hsq = self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2];
            if hsq > 1e-4 {
                self.yaw = (-self.velocity[2]).atan2(-self.velocity[0]).to_degrees() as f32;
            }
            if self.kind == CartKind::Tnt && collided && hsq >= 0.01 {
                result.explode_power = Some(4.0);
                self.fuse = -1;
                return result;
            }
        }
        result
    }
}

pub fn raycast(carts: &[LocalMinecart], origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, c) in carts.iter().enumerate() {
        let mut tmin = 0.0f64;
        let mut tmax = max_dist;
        let min = c.aabb_min();
        let max = c.aabb_max();
        let mut hit = true;
        for axis in 0..3 {
            if dir[axis].abs() < 1e-12 {
                if origin[axis] < min[axis] || origin[axis] > max[axis] { hit = false; break; }
            } else {
                let inv = 1.0 / dir[axis];
                let mut t1 = (min[axis] - origin[axis]) * inv;
                let mut t2 = (max[axis] - origin[axis]) * inv;
                if t1 > t2 { std::mem::swap(&mut t1, &mut t2); }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax { hit = false; break; }
            }
        }
        if !hit { continue; }
        let t = tmin.max(0.0);
        if best.map_or(true, |(_, bt)| t < bt) { best = Some((i, t)); }
    }
    best.map(|(i, _)| i)
}

pub fn dismount_position(cart: &LocalMinecart, width: f64, world: &World, solid_states: &[bool]) -> [f64; 3] {
    let radius = (MINECART_WIDTH + width) * 0.6;
    let candidates: [(f64, f64); 8] = [
        (0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0),
        (0.7071, 0.7071), (-0.7071, 0.7071), (0.7071, -0.7071), (-0.7071, -0.7071),
    ];
    let base_y = cart.y + MINECART_HEIGHT;
    for (dx, dz) in candidates {
        let x = cart.x + dx * radius;
        let z = cart.z + dz * radius;
        let min = [x - width / 2.0, base_y, z - width / 2.0];
        let max = [x + width / 2.0, base_y + 1.8, z + width / 2.0];
        if aabb_solid(world, solid_states, min, max) { continue; }
        let below_min = [x - width / 2.0, base_y - 0.05, z - width / 2.0];
        let below_max = [x + width / 2.0, base_y, z + width / 2.0];
        if aabb_solid(world, solid_states, below_min, below_max) {
            return [x, base_y, z];
        }
    }
    let x = cart.x + radius;
    let mut y = base_y;
    for _ in 0..8 {
        let min = [x - width / 2.0, y, cart.z - width / 2.0];
        let max = [x + width / 2.0, y + 1.8, cart.z + width / 2.0];
        if !aabb_solid(world, solid_states, min, max) { break; }
        y += 0.5;
    }
    [x, y, cart.z]
}

pub fn open_cart_container(inventory: &mut LocalInventory, cart: &LocalMinecart, recipes: &crate::craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> bool {
    let slots = cart.kind.container_slots();
    if slots == 0 || inventory.chest_open() { return false; }
    let mut contents = cart.chest_items.clone();
    contents.truncate(slots);
    while contents.len() < slots { contents.push(None); }
    match cart.kind {
        CartKind::Chest => {
            inventory.open_chest(contents, recipes, state_of);
            if inventory.chest_open() { inventory.chest_title = "container.chestMinecart".to_string(); }
        }
        CartKind::Hopper => {
            inventory.open_hopper(contents, recipes, state_of);
        }
        _ => return false,
    }
    inventory.chest_open()
}

pub fn furnace_fuel(item: &str) -> i32 {
    match item {
        "minecraft:coal" | "minecraft:charcoal" => 3600,
        "minecraft:coal_block" => 3600,
        "minecraft:blaze_powder" => 3600,
        "minecraft:lava_bucket" => 3600,
        "minecraft:oak_planks" | "minecraft:spruce_planks" | "minecraft:birch_planks"
        | "minecraft:jungle_planks" | "minecraft:acacia_planks" | "minecraft:dark_oak_planks"
        | "minecraft:mangrove_planks" | "minecraft:cherry_planks" | "minecraft:pale_oak_planks"
        | "minecraft:bamboo_planks" | "minecraft:oak_log" | "minecraft:spruce_log"
        | "minecraft:birch_log" | "minecraft:jungle_log" | "minecraft:acacia_log"
        | "minecraft:dark_oak_log" | "minecraft:mangrove_log" | "minecraft:cherry_log"
        | "minecraft:pale_oak_log" | "minecraft:bamboo" | "minecraft:stick" => 300,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer, World};

    fn test_table() -> &'static BlockStateTable { BlockStateTable::load() }

    fn test_world() -> (World, Vec<bool>) {
        let table = test_table();
        let mut world = World::default();
        let mut solid = vec![false; table.len()];
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        solid[stone as usize] = true;
        let sections = (0..24).map(|_| ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: PalettedContainer::from_values(&[0; 4096]),
            biomes: PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        for x in -8..=8 {
            for z in -8..=8 {
                world.set_block_state(x, 60, z, stone);
            }
        }
        (world, solid)
    }

    #[test]
    fn minecart_items_map_to_cart_kinds() {
        for (item, kind) in [
            ("minecraft:minecart", CartKind::Rideable),
            ("minecraft:chest_minecart", CartKind::Chest),
            ("minecraft:hopper_minecart", CartKind::Hopper),
            ("minecraft:furnace_minecart", CartKind::Furnace),
            ("minecraft:tnt_minecart", CartKind::Tnt),
        ] {
            assert_eq!(CartKind::from_item(item), Some(kind));
            assert_eq!(kind.item_name(), item);
        }
        assert_eq!(CartKind::from_item("minecraft:boat"), None);
        assert_eq!(CartKind::Chest.container_slots(), 27);
        assert_eq!(CartKind::Hopper.container_slots(), 5);
    }

    #[test]
    fn minecart_save_roundtrip_keeps_kind_fuel_fuse_and_items() {
        let table = test_table();
        let state_of = |_name: &str| table.find_state("minecraft:air", &[]).unwrap_or(0);
        let mut cart = LocalMinecart::new(CartKind::Chest, 1.5, 62.0, -2.0);
        cart.yaw = 45.0;
        cart.chest_items[2] = Some(LocalStack { item: "minecraft:gold_ingot".to_string(), state: 0, count: 7, ..Default::default() });
        let save = cart.to_save(None);
        let loaded = LocalMinecart::from_save(&save, &state_of).unwrap();
        assert_eq!(loaded.kind, CartKind::Chest);
        assert_eq!(loaded.chest_items[2].as_ref().unwrap().item, "minecraft:gold_ingot");
        assert_eq!(loaded.chest_items[2].as_ref().unwrap().count, 7);
        assert_eq!(loaded.yaw, 45.0);
        let mut furnace = LocalMinecart::new(CartKind::Furnace, 0.0, 61.0, 0.0);
        furnace.fuel = 1234;
        let loaded = LocalMinecart::from_save(&furnace.to_save(None), &state_of).unwrap();
        assert_eq!(loaded.fuel, 1234);
        let mut tnt = LocalMinecart::new(CartKind::Tnt, 0.0, 61.0, 0.0);
        tnt.fuse = 42;
        let loaded = LocalMinecart::from_save(&tnt.to_save(None), &state_of).unwrap();
        assert_eq!(loaded.fuse, 42);
        let mut bad = save.clone();
        bad.kind = "unknown".to_string();
        assert!(LocalMinecart::from_save(&bad, &state_of).is_none());
    }

    #[test]
    fn minecart_rides_rails_and_moves_along_track() {
        let (mut world, solid) = test_world();
        let table = test_table();
        let rail = table.find_state("minecraft:rail", &[("shape", "north_south")]).unwrap();
        for z in -4..=12 {
            world.set_block_state(0, 61, z, rail);
        }
        let mut cart = LocalMinecart::new(CartKind::Rideable, 0.5, 61.0, 0.0);
        for _ in 0..40 {
            cart.tick(0.05, Some([0.0, 1.0]), table, &world, &solid);
        }
        assert!(cart.on_rails, "cart should be on rails");
        assert!(cart.z > 0.5, "cart should move along rail: z={}", cart.z);
        assert!(cart.velocity[0].abs() < 1e-9);
        assert!((cart.x - 0.5).abs() < 1e-6);
    }

    #[test]
    fn tnt_minecart_explodes_when_fuse_reaches_zero() {
        let (world, solid) = test_world();
        let table = test_table();
        let mut cart = LocalMinecart::new(CartKind::Tnt, 0.5, 61.0, 0.0);
        cart.fuse = 2;
        let tick = cart.tick(0.05, None, table, &world, &solid);
        assert!(tick.explode_power.is_none());
        let tick = cart.tick(0.05, None, table, &world, &solid);
        assert!(tick.explode_power.unwrap() >= 4.0);
    }
}
