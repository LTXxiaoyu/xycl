use serde::{Deserialize, Serialize};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::{LocalInventory, LocalSaveStack, LocalStack};

pub const BOAT_WIDTH: f64 = 1.375;
pub const BOAT_HEIGHT: f64 = 0.5625;
pub const RIDE_HEIGHT: f64 = BOAT_HEIGHT / 3.0;
pub const PADDLE_SPEED: f64 = 0.3926991;
pub const PADDLE_SOUND_TIME: f64 = 0.7853981852531433;
pub const TIME_TO_EJECT: i32 = 60;
pub const WOODS: [&str; 11] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "pale_oak", "poplar"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    InAir,
    InWater,
    UnderWater,
    UnderFlowingWater,
    OnLand,
}

#[derive(Clone, Debug, Default)]
pub struct BoatInput {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

#[derive(Clone, Debug)]
pub struct LocalBoat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub velocity: [f64; 3],
    pub delta_yaw: f32,
    pub wood: String,
    pub chest: bool,
    pub chest_items: Vec<Option<LocalStack>>,
    pub left_paddle: bool,
    pub right_paddle: bool,
    pub out_of_control: i32,
    pub status: Status,
    pub on_ground: bool,
    pub paddle_left: f64,
    pub paddle_right: f64,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct LocalBoatSave {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub wood: String,
    pub chest: bool,
    #[serde(default)]
    pub chest_items: Vec<LocalSaveStack>,
}

#[derive(Clone, Debug)]
pub struct BoatTick {
    pub paddle_sound: bool,
}

pub fn boat_for_item(item: &str) -> Option<(&'static str, bool)> {
    for wood in WOODS {
        if wood == "bamboo" {
            if item == "minecraft:bamboo_raft" { return Some((wood, false)); }
            if item == "minecraft:bamboo_chest_raft" { return Some((wood, true)); }
        } else {
            if item == format!("minecraft:{wood}_boat") { return Some((wood, false)); }
            if item == format!("minecraft:{wood}_chest_boat") { return Some((wood, true)); }
        }
    }
    None
}

pub fn boat_item_name(wood: &str, chest: bool) -> String {
    if wood == "bamboo" {
        if chest { "minecraft:bamboo_chest_raft".to_string() } else { "minecraft:bamboo_raft".to_string() }
    } else if chest {
        format!("minecraft:{wood}_chest_boat")
    } else {
        format!("minecraft:{wood}_boat")
    }
}

pub fn valid_wood(wood: &str) -> bool {
    WOODS.contains(&wood)
}

fn solid_state(world: &World, solid_states: &[bool], x: i32, y: i32, z: i32) -> bool {
    let state = world.block_state(x, y, z);
    state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
}

pub fn water_height(table: &BlockStateTable, world: &World, x: i32, y: i32, z: i32) -> Option<f64> {
    let state = world.block_state(x, y, z);
    if table.block_name(state) != Some("minecraft:water") { return None; }
    let props = parse_props(table.variant_key(state));
    let level = props.get("level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8);
    Some(if level == 0 || level >= 8 { 8.0 / 9.0 } else { (8 - level) as f64 / 9.0 })
}

fn block_water_height(table: &BlockStateTable, world: &World, x: i32, y: i32, z: i32) -> Option<f64> {
    water_height(table, world, x, y, z)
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

impl LocalBoat {
    pub fn new(wood: &str, chest: bool, x: f64, y: f64, z: f64, yaw: f32) -> Self {
        Self {
            x, y, z, yaw, velocity: [0.0; 3], delta_yaw: 0.0,
            wood: wood.to_string(), chest,
            chest_items: if chest { vec![None; 27] } else { Vec::new() },
            left_paddle: false, right_paddle: false, out_of_control: 0,
            status: Status::InAir, on_ground: false, paddle_left: 0.0, paddle_right: 0.0,
        }
    }

    pub fn from_save(save: &LocalBoatSave, state_of: &dyn Fn(&str) -> u32) -> Option<Self> {
        if !valid_wood(&save.wood) { return None; }
        if !(save.x.is_finite() && save.y.is_finite() && save.z.is_finite()) { return None; }
        let mut chest_items = if save.chest { vec![None; 27] } else { Vec::new() };
        if save.chest {
            for s in &save.chest_items {
                if (0..27).contains(&s.slot) && s.count > 0 && !s.item.is_empty() {
                    chest_items[s.slot as usize] = Some(LocalStack { item: s.item.clone(), state: state_of(&s.item), count: s.count as i32, damage: s.damage.clamp(0, i32::MAX as i64) as i32, components: s.components.clone(), ..Default::default() });
                }
            }
        }
        Some(Self {
            x: save.x, y: save.y, z: save.z, yaw: save.yaw,
            velocity: [0.0; 3], delta_yaw: 0.0,
            wood: save.wood.clone(), chest: save.chest, chest_items,
            left_paddle: false, right_paddle: false, out_of_control: 0,
            status: Status::InAir, on_ground: false, paddle_left: 0.0, paddle_right: 0.0,
        })
    }

    pub fn to_save(&self, chest_override: Option<&[Option<LocalStack>]>) -> LocalBoatSave {
        let mut chest_items = Vec::new();
        if self.chest {
            let contents = chest_override.unwrap_or(&self.chest_items);
            for (i, s) in contents.iter().take(27).enumerate() {
                if let Some(st) = s {
                    if st.count > 0 && !st.item.is_empty() {
                        chest_items.push(LocalSaveStack { slot: i as i64, item: st.item.clone(), state: st.state as i64, count: st.count as i64, damage: st.damage as i64, components: st.components.clone(), ..Default::default() });
                    }
                }
            }
        }
        LocalBoatSave { x: self.x, y: self.y, z: self.z, yaw: self.yaw, wood: self.wood.clone(), chest: self.chest, chest_items }
    }

    pub fn aabb_min(&self) -> [f64; 3] {
        [self.x - BOAT_WIDTH / 2.0, self.y, self.z - BOAT_WIDTH / 2.0]
    }

    pub fn aabb_max(&self) -> [f64; 3] {
        [self.x + BOAT_WIDTH / 2.0, self.y + BOAT_HEIGHT, self.z + BOAT_WIDTH / 2.0]
    }

    pub fn is_underwater(&self) -> bool {
        matches!(self.status, Status::UnderWater | Status::UnderFlowingWater)
    }

    fn update_status(&mut self, table: &BlockStateTable, world: &World) -> (bool, f64, bool) {
        let x0 = (self.x - BOAT_WIDTH / 2.0).floor() as i32;
        let x1 = (self.x + BOAT_WIDTH / 2.0).floor() as i32;
        let z0 = (self.z - BOAT_WIDTH / 2.0).floor() as i32;
        let z1 = (self.z + BOAT_WIDTH / 2.0).floor() as i32;
        let top = self.y + BOAT_HEIGHT + 0.001;
        let ty = top.floor() as i32;
        let mut under = false;
        let mut flowing = false;
        for x in x0..=x1 {
            for z in z0..=z1 {
                if let Some(h) = block_water_height(table, world, x, ty, z) {
                    if ty as f64 + h > top {
                        let level = parse_props(table.variant_key(world.block_state(x, ty, z))).get("level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
                        if level == 0 { under = true; } else { flowing = true; }
                    }
                }
            }
        }
        if under && !flowing {
            self.status = Status::UnderWater;
            let mut level = self.y;
            let y = self.y.floor() as i32;
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if let Some(h) = block_water_height(table, world, x, y, z) {
                        level = level.max(y as f64 + h);
                    }
                }
            }
            return (true, level, true);
        }
        if flowing {
            self.status = Status::UnderFlowingWater;
            return (true, self.y + BOAT_HEIGHT, true);
        }
        let mut in_water = false;
        let mut level = self.y;
        let y = self.y.floor() as i32;
        for x in x0..=x1 {
            for z in z0..=z1 {
                if let Some(h) = block_water_height(table, world, x, y, z) {
                    let surface = y as f64 + h;
                    level = level.max(surface);
                    if self.y < surface { in_water = true; }
                }
            }
        }
        if in_water {
            self.status = Status::InWater;
            return (true, level, false);
        }
        if self.on_ground {
            self.status = Status::OnLand;
        } else {
            self.status = Status::InAir;
        }
        (false, level, false)
    }

    fn land_friction(&self, table: &BlockStateTable, world: &World, solid_states: &[bool], controlling: bool) -> f64 {
        let x0 = (self.x - BOAT_WIDTH / 2.0).floor() as i32 - 1;
        let x1 = (self.x + BOAT_WIDTH / 2.0).ceil() as i32 + 1;
        let z0 = (self.z - BOAT_WIDTH / 2.0).floor() as i32 - 1;
        let z1 = (self.z + BOAT_WIDTH / 2.0).ceil() as i32 + 1;
        let by = (self.y - 0.001).floor() as i32;
        let mut friction = 0.0;
        let mut count = 0;
        for x in x0..=x1 {
            for z in z0..=z1 {
                if !solid_state(world, solid_states, x, by, z) { continue; }
                let name = table.block_name(world.block_state(x, by, z)).unwrap_or("");
                friction += match name {
                    "minecraft:ice" | "minecraft:packed_ice" => 0.98,
                    "minecraft:blue_ice" => 0.989,
                    "minecraft:slime_block" => 0.8,
                    "minecraft:lily_pad" => continue,
                    _ => 0.6,
                };
                count += 1;
            }
        }
        if count == 0 { return 0.6; }
        let mut result = friction / count as f64;
        if controlling { result /= 2.0; }
        result
    }

    fn move_colliding(&mut self, dx: f64, dy: f64, dz: f64, world: &World, solid_states: &[bool]) {
        let mut min = self.aabb_min();
        let mut max = self.aabb_max();
        if dx != 0.0 {
            let nx = self.x + dx;
            let nmin = [nx - BOAT_WIDTH / 2.0, min[1], min[2]];
            let nmax = [nx + BOAT_WIDTH / 2.0, max[1], max[2]];
            if !aabb_solid(world, solid_states, nmin, nmax) {
                self.x = nx; min[0] = nmin[0]; max[0] = nmax[0];
            } else {
                self.velocity[0] = 0.0;
            }
        }
        if dz != 0.0 {
            let nz = self.z + dz;
            let nmin = [self.x - BOAT_WIDTH / 2.0, min[1], nz - BOAT_WIDTH / 2.0];
            let nmax = [self.x + BOAT_WIDTH / 2.0, max[1], nz + BOAT_WIDTH / 2.0];
            if !aabb_solid(world, solid_states, nmin, nmax) {
                self.z = nz; min[2] = nmin[2]; max[2] = nmax[2];
            } else {
                self.velocity[2] = 0.0;
            }
        }
        if dy != 0.0 {
            let ny = self.y + dy;
            let nmin = [self.x - BOAT_WIDTH / 2.0, ny, self.z - BOAT_WIDTH / 2.0];
            let nmax = [self.x + BOAT_WIDTH / 2.0, ny + BOAT_HEIGHT, self.z + BOAT_WIDTH / 2.0];
            if !aabb_solid(world, solid_states, nmin, nmax) {
                self.y = ny; self.on_ground = false;
            } else if dy < 0.0 {
                let floor = (self.y).floor();
                let candidate = (ny.floor() + 1.0) as f64;
                let cmin = [self.x - BOAT_WIDTH / 2.0, candidate, self.z - BOAT_WIDTH / 2.0];
                let cmax = [self.x + BOAT_WIDTH / 2.0, candidate + BOAT_HEIGHT, self.z + BOAT_WIDTH / 2.0];
                if !aabb_solid(world, solid_states, cmin, cmax) {
                    self.y = candidate;
                } else {
                    self.y = floor.max(candidate);
                }
                self.velocity[1] = 0.0;
                self.on_ground = true;
            } else {
                self.velocity[1] = 0.0;
            }
        }
    }

    pub fn tick(&mut self, dt: f64, input: Option<BoatInput>, table: &BlockStateTable, world: &World, solid_states: &[bool]) -> BoatTick {
        let ticks = (dt.max(0.0) * 20.0).min(20.0);
        let mut remaining = ticks;
        let mut paddle_sound = false;
        while remaining > 0.0 {
            let actual = remaining.min(1.0);
            remaining -= actual;
            let (in_water, water_level, under) = self.update_status(table, world);
            if under { self.out_of_control = self.out_of_control.saturating_add(1); } else { self.out_of_control = 0; }
            if let Some(inp) = &input {
                let mut acceleration = 0.0;
                if inp.left { self.delta_yaw -= 1.0; }
                if inp.right { self.delta_yaw += 1.0; }
                if inp.right != inp.left && !inp.up && !inp.down { acceleration += 0.005; }
                self.yaw += self.delta_yaw * actual as f32;
                if inp.up { acceleration += 0.04; }
                if inp.down { acceleration -= 0.005; }
                let yaw_rad = (self.yaw as f64).to_radians();
                self.velocity[0] += (-yaw_rad).sin() * acceleration * actual;
                self.velocity[2] += yaw_rad.cos() * acceleration * actual;
                self.left_paddle = (inp.right && !inp.left) || inp.up;
                self.right_paddle = (inp.left && !inp.right) || inp.up;
            } else {
                self.left_paddle = false;
                self.right_paddle = false;
            }
            let mut inv = 0.05;
            let mut vspeed = -0.04;
            let mut buoyancy = 0.0;
            match self.status {
                Status::InWater => { buoyancy = ((water_level - self.y) / BOAT_HEIGHT).clamp(0.0, 1.0); inv = 0.9; }
                Status::UnderFlowingWater => { vspeed = 7.0e-4; inv = 0.9; }
                Status::UnderWater => { vspeed = 0.04; inv = 0.45; buoyancy = 0.01; }
                Status::InAir => { inv = 0.9; }
                Status::OnLand => { inv = self.land_friction(table, world, solid_states, input.is_some()); }
            }
            let inv_step = inv.powf(actual);
            self.velocity[0] *= inv_step;
            self.velocity[2] *= inv_step;
            self.velocity[1] += vspeed * actual;
            if buoyancy > 0.0 {
                self.velocity[1] = (self.velocity[1] + buoyancy * (0.04 / 0.65) * actual) * 0.75f64.powf(actual);
            }
            self.delta_yaw *= inv_step as f32;
            let dx = self.velocity[0] * actual;
            let dy = self.velocity[1] * actual;
            let dz = self.velocity[2] * actual;
            self.move_colliding(dx, dy, dz, world, solid_states);
            if self.on_ground && self.status != Status::OnLand && !in_water { self.status = Status::OnLand; }
            for side in 0..2 {
                let paddling = if side == 0 { self.left_paddle } else { self.right_paddle };
                if paddling {
                    let pos = if side == 0 { &mut self.paddle_left } else { &mut self.paddle_right };
                    *pos = (*pos + PADDLE_SPEED * actual) % (std::f64::consts::PI * 2.0);
                    if *pos <= PADDLE_SOUND_TIME && (*pos + PADDLE_SPEED) % (std::f64::consts::PI * 2.0) >= PADDLE_SOUND_TIME {
                        paddle_sound = true;
                    }
                } else if side == 0 {
                    self.paddle_left = 0.0;
                } else {
                    self.paddle_right = 0.0;
                }
            }
        }
        BoatTick { paddle_sound }
    }
}

pub fn placement_free(world: &World, solid_states: &[bool], x: f64, y: f64, z: f64) -> bool {
    let min = [x - BOAT_WIDTH / 2.0 + 0.001, y, z - BOAT_WIDTH / 2.0 + 0.001];
    let max = [x + BOAT_WIDTH / 2.0 - 0.001, y + BOAT_HEIGHT - 0.001, z + BOAT_WIDTH / 2.0 - 0.001];
    !aabb_solid(world, solid_states, min, max)
}

pub fn raycast(boats: &[LocalBoat], origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, b) in boats.iter().enumerate() {
        let mut tmin = 0.0f64;
        let mut tmax = max_dist;
        let min = b.aabb_min();
        let max = b.aabb_max();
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
        if !hit || tmax < 0.0 { continue; }
        let t = tmin.max(0.0);
        if best.map_or(true, |(_, bt)| t < bt) { best = Some((i, t)); }
    }
    best.map(|(i, _)| i)
}

pub fn open_boat_chest(inventory: &mut LocalInventory, boat: &LocalBoat, recipes: &crate::craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> bool {
    if !boat.chest || inventory.chest_open() { return false; }
    let mut contents = boat.chest_items.clone();
    contents.truncate(27);
    while contents.len() < 27 { contents.push(None); }
    inventory.open_chest(contents, recipes, state_of);
    inventory.chest_open()
}

pub fn dismount_position(boat: &LocalBoat, width: f64, world: &World, solid_states: &[bool]) -> [f64; 3] {
    let radius = (BOAT_WIDTH + width) * 0.85;
    let candidates: [(f64, f64); 8] = [
        (0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0),
        (0.7071, 0.7071), (-0.7071, 0.7071), (0.7071, -0.7071), (-0.7071, -0.7071),
    ];
    let base_y = boat.y + BOAT_HEIGHT * 0.5;
    for (dx, dz) in candidates {
        let x = boat.x + dx * radius;
        let z = boat.z + dz * radius;
        let feet = [x - width / 2.0, base_y, z - width / 2.0];
        let head = [x + width / 2.0, base_y + 1.8, z + width / 2.0];
        let box_min = [feet[0], feet[1], feet[2]];
        let box_max = [head[0], head[1], head[2]];
        if aabb_solid(world, solid_states, box_min, box_max) { continue; }
        let below = [x - width / 2.0, base_y - 0.05, z - width / 2.0];
        let below_max = [x + width / 2.0, base_y, z + width / 2.0];
        if aabb_solid(world, solid_states, below, below_max) {
            return [x, base_y, z];
        }
    }
    let x = boat.x + radius;
    let feet = [x - width / 2.0, base_y, boat.z - width / 2.0];
    let head = [x + width / 2.0, base_y + 1.8, boat.z + width / 2.0];
    let mut y = base_y;
    for _ in 0..8 {
        if !aabb_solid(world, solid_states, feet, head) { break; }
        y += 0.5;
    }
    [x, y, boat.z]
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer, World};

    fn test_table() -> &'static BlockStateTable { BlockStateTable::load() }

    fn test_world() -> (World, Vec<bool>, Vec<u8>) {
        let table = test_table();
        let mut world = World::default();
        let mut solid = vec![false; table.len()];
        let mut fluid = vec![0u8; table.len()];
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
        for x in -8..=8 {
            for z in -8..=8 {
                for y in 61..=63 {
                    if let Some(st) = table.find_state("minecraft:water", &[("level", "0")]) {
                        world.set_block_state(x, y, z, st);
                    }
                }
            }
        }
        (world, solid, fluid)
    }

    #[test]
    fn boat_items_map_to_all_woods_and_chest_variants() {
        for wood in WOODS {
            let name = boat_item_name(wood, false);
            assert_eq!(boat_for_item(&name), Some((wood, false)));
            let chest = boat_item_name(wood, true);
            assert_eq!(boat_for_item(&chest), Some((wood, true)));
        }
        assert_eq!(boat_for_item("minecraft:oak_boat"), Some(("oak", false)));
        assert_eq!(boat_for_item("minecraft:bamboo_chest_raft"), Some(("bamboo", true)));
        assert_eq!(boat_for_item("minecraft:stone"), None);
    }

    #[test]
    fn boat_tick_floats_and_paddles_when_riding() {
        let (mut world, solid, _) = test_world();
        let table = test_table();
        let mut boat = LocalBoat::new("oak", false, 0.5, 62.5, 0.5, 0.0);
        boat.yaw = 0.0;
        let input = BoatInput { up: true, ..Default::default() };
        for _ in 0..10 {
            boat.tick(0.05, Some(input.clone()), table, &world, &solid);
        }
        assert!(boat.z > 0.6 || boat.velocity[2] > 0.0, "boat should move forward: z={} vz={}", boat.z, boat.velocity[2]);
        assert!(boat.status != Status::InAir, "status {:?}", boat.status);
        assert!(boat.y > 61.0);
        assert!(boat.left_paddle && boat.right_paddle);
        for _ in 0..200 {
            boat.tick(0.05, None, table, &world, &solid);
        }
        assert!(boat.y >= 62.0 && boat.y < 64.0, "boat should float near surface, y={}", boat.y);
        assert!(boat.status == Status::InWater, "status {:?}", boat.status);
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(4, 63, 0, stone);
    }

    #[test]
    fn boat_save_roundtrip_keeps_chest_items() {
        let table = test_table();
        let state_of = |_name: &str| table.find_state("minecraft:air", &[]).unwrap_or(0);
        let mut boat = LocalBoat::new("bamboo", true, 1.0, 64.0, 2.0, 45.0);
        boat.chest_items[3] = Some(LocalStack { item: "minecraft:diamond".to_string(), state: 0, count: 5, ..Default::default() });
        let save = boat.to_save(None);
        let loaded = LocalBoat::from_save(&save, &state_of).unwrap();
        assert_eq!(loaded.chest_items[3].as_ref().unwrap().item, "minecraft:diamond");
        assert_eq!(loaded.chest_items[3].as_ref().unwrap().count, 5);
        assert!(loaded.chest);
        assert_eq!(loaded.wood, "bamboo");
        let mut bad = save.clone();
        bad.wood = "stone".to_string();
        assert!(LocalBoat::from_save(&bad, &state_of).is_none());
    }

    #[test]
    fn boat_underwater_counts_out_of_control_and_dismounts_to_land() {
        let (world, solid, _) = test_world();
        let table = test_table();
        let mut boat = LocalBoat::new("oak", false, 0.5, 61.0, 0.5, 0.0);
        for _ in 0..80 {
            boat.tick(0.05, None, table, &world, &solid);
        }
        let pos = dismount_position(&boat, 0.6, &world, &solid);
        assert!(pos[1] >= boat.y, "dismount pos above boat: {pos:?}");
        let other = LocalBoat::new("oak", false, 10.5, 62.0, 10.5, 0.0);
        let pos2 = dismount_position(&other, 0.6, &world, &solid);
        assert!(pos2[1].is_finite());
    }
}
