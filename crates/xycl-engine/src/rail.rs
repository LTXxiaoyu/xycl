use std::collections::{HashMap, HashSet};

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const RAIL_NAMES: [&str; 4] = [
    "minecraft:rail",
    "minecraft:powered_rail",
    "minecraft:detector_rail",
    "minecraft:activator_rail",
];

pub fn is_rail_name(name: &str) -> bool {
    RAIL_NAMES.contains(&name)
}

pub fn is_rail(table: &BlockStateTable, state: u32) -> bool {
    table.block_name(state).map_or(false, is_rail_name)
}

pub fn shape_of(table: &BlockStateTable, state: u32) -> &'static str {
    let props = parse_props(table.variant_key(state));
    match props.get("shape").copied().unwrap_or("north_south") {
        "east_west" => "east_west",
        "ascending_east" => "ascending_east",
        "ascending_west" => "ascending_west",
        "ascending_north" => "ascending_north",
        "ascending_south" => "ascending_south",
        "north_east" => "north_east",
        "north_west" => "north_west",
        "south_east" => "south_east",
        "south_west" => "south_west",
        _ => "north_south",
    }
}

pub fn exits(shape: &str) -> ([i32; 3], [i32; 3]) {
    match shape {
        "east_west" => ([-1, 0, 0], [1, 0, 0]),
        "ascending_east" => ([-1, -1, 0], [1, 0, 0]),
        "ascending_west" => ([-1, 0, 0], [1, -1, 0]),
        "ascending_north" => ([0, 0, -1], [0, -1, 1]),
        "ascending_south" => ([0, -1, -1], [0, 0, 1]),
        "south_east" => ([0, 0, 1], [1, 0, 0]),
        "south_west" => ([0, 0, 1], [-1, 0, 0]),
        "north_west" => ([0, 0, -1], [-1, 0, 0]),
        "north_east" => ([0, 0, -1], [1, 0, 0]),
        _ => ([0, 0, -1], [0, 0, 1]),
    }
}

pub fn is_ascending(shape: &str) -> bool {
    shape.starts_with("ascending_")
}

pub fn shape_axis(shape: &str) -> u8 {
    match shape {
        "east_west" | "ascending_east" | "ascending_west" => 1,
        _ => 0,
    }
}

pub fn placement_shape(yaw_degrees: f32) -> &'static str {
    let rad = yaw_degrees.to_radians();
    if rad.sin().abs() > rad.cos().abs() { "east_west" } else { "north_south" }
}

fn prop_bool(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn solid_at(world: &World, solid_states: &[bool], pos: [i32; 3]) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
}

fn rail_at(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    is_rail(table, world.block_state(pos[0], pos[1], pos[2]))
}

fn has_neighbor_rail(world: &World, table: &BlockStateTable, pos: [i32; 3], dir: [i32; 3]) -> bool {
    for dy in [0, 1, -1] {
        let q = [pos[0] + dir[0], pos[1] + dy, pos[2] + dir[2]];
        if rail_at(world, table, q) {
            return true;
        }
    }
    false
}

pub fn can_survive(world: &World, table: &BlockStateTable, solid_states: &[bool], pos: [i32; 3], shape: &str) -> bool {
    if !solid_at(world, solid_states, [pos[0], pos[1] - 1, pos[2]]) {
        return false;
    }
    let support = match shape {
        "ascending_east" => Some([1, 0, 0]),
        "ascending_west" => Some([-1, 0, 0]),
        "ascending_north" => Some([0, 0, -1]),
        "ascending_south" => Some([0, 0, 1]),
        _ => None,
    };
    match support {
        Some(d) => solid_at(world, solid_states, [pos[0] + d[0], pos[1], pos[2] + d[2]]),
        None => true,
    }
}

fn desired_shape(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32, preferred: Option<&'static str>) -> &'static str {
    let current = shape_of(table, state);
    let curved = table.block_name(state) == Some("minecraft:rail");
    let n = has_neighbor_rail(world, table, pos, [0, 0, -1]);
    let s = has_neighbor_rail(world, table, pos, [0, 0, 1]);
    let w = has_neighbor_rail(world, table, pos, [-1, 0, 0]);
    let e = has_neighbor_rail(world, table, pos, [1, 0, 0]);
    let ns = n || s;
    let ew = w || e;
    let mut base: Option<&'static str> = None;
    if curved {
        if s && e && !n && !w {
            base = Some("south_east");
        } else if s && w && !n && !e {
            base = Some("south_west");
        } else if n && w && !s && !e {
            base = Some("north_west");
        } else if n && e && !s && !w {
            base = Some("north_east");
        }
    }
    if base.is_none() {
        if ns && !ew {
            base = Some("north_south");
        } else if ew && !ns {
            base = Some("east_west");
        } else if ns && ew {
            let axis = shape_axis(current).min(2);
            let preferred_axis = preferred.map(shape_axis);
            if preferred_axis == Some(1) && ew {
                base = Some("east_west");
            } else if preferred_axis == Some(0) && ns {
                base = Some("north_south");
            } else if axis == 1 {
                base = Some("east_west");
            } else {
                base = Some("north_south");
            }
        } else if let Some(p) = preferred {
            base = Some(if shape_axis(p) == 1 { "east_west" } else { "north_south" });
        } else {
            base = Some(if shape_axis(current) == 1 { "east_west" } else { "north_south" });
        }
    }
    let base = base.unwrap_or("north_south");
    if base == "north_south" {
        if rail_at(world, table, [pos[0], pos[1] + 1, pos[2] - 1]) {
            return "ascending_north";
        }
        if rail_at(world, table, [pos[0], pos[1] + 1, pos[2] + 1]) {
            return "ascending_south";
        }
    } else if base == "east_west" {
        if rail_at(world, table, [pos[0] + 1, pos[1] + 1, pos[2]]) {
            return "ascending_east";
        }
        if rail_at(world, table, [pos[0] - 1, pos[1] + 1, pos[2]]) {
            return "ascending_west";
        }
    }
    base
}

fn signal_from(world: &World, table: &BlockStateTable, q: [i32; 3], toward_rail: [i32; 3]) -> bool {
    let state = world.block_state(q[0], q[1], q[2]);
    let Some(name) = table.block_name(state) else { return false; };
    if name == "minecraft:redstone_wire" {
        parse_props(table.variant_key(state)).get("power").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0) > 0
    } else {
        let _ = toward_rail;
        crate::redstone::source_power(table, state) > 0
    }
}

fn neighbor_signal(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let dirs = [[0, 1, 0], [0, -1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
    dirs.iter().any(|d| signal_from(world, table, [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]], [-d[0], -d[1], -d[2]]))
}

fn same_rail_with_power(world: &World, table: &BlockStateTable, pos: [i32; 3], forward: bool, depth: u32, axis_x: bool) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if table.block_name(state) != Some("minecraft:powered_rail") {
        return false;
    }
    let next_shape = shape_of(table, state);
    let next_axis = shape_axis(next_shape);
    if axis_x && next_axis != 1 {
        return false;
    }
    if !axis_x && next_axis != 0 {
        return false;
    }
    if !prop_bool(table, state, "powered") {
        return false;
    }
    if neighbor_signal(world, table, pos) {
        return true;
    }
    find_powered(world, table, pos, state, forward, depth + 1)
}

fn find_powered(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32, forward: bool, depth: u32) -> bool {
    if depth >= 8 {
        return false;
    }
    let shape = shape_of(table, state);
    let (mut dx, mut dy, mut dz) = (0, 0, 0);
    let mut check_below = true;
    let axis_x;
    match shape {
        "north_south" => {
            dz = if forward { 1 } else { -1 };
            axis_x = false;
        }
        "east_west" => {
            dx = if forward { -1 } else { 1 };
            axis_x = true;
        }
        "ascending_east" => {
            if forward { dx = -1; dy = 1; check_below = false; } else { dx = 1; }
            axis_x = true;
        }
        "ascending_west" => {
            if forward { dx = -1; } else { dx = 1; dy = 1; check_below = false; }
            axis_x = true;
        }
        "ascending_north" => {
            if forward { dz = 1; } else { dz = -1; dy = 1; check_below = false; }
            axis_x = false;
        }
        "ascending_south" => {
            if forward { dz = 1; dy = 1; check_below = false; } else { dz = -1; }
            axis_x = false;
        }
        _ => return false,
    }
    let next = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
    if same_rail_with_power(world, table, next, forward, depth, axis_x) {
        return true;
    }
    if check_below {
        let below = [next[0], next[1] - 1, next[2]];
        if same_rail_with_power(world, table, below, forward, depth, axis_x) {
            return true;
        }
    }
    false
}

pub fn powered_rail_should_power(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32) -> bool {
    if table.block_name(state) != Some("minecraft:powered_rail") {
        return false;
    }
    if neighbor_signal(world, table, pos) {
        return true;
    }
    find_powered(world, table, pos, state, true, 0) || find_powered(world, table, pos, state, false, 0)
}

fn add_nearby_rails(candidates: &mut HashSet<[i32; 3]>, world: &World, table: &BlockStateTable, pos: [i32; 3]) {
    let dirs = [[0, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
    for d in dirs {
        let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        if rail_at(world, table, q) {
            candidates.insert(q);
        }
    }
}

pub fn neighbor_update(world: &mut World, table: &BlockStateTable, solid_states: &[bool], seeds: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, u32)> {
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut candidates: HashSet<[i32; 3]> = HashSet::new();
    let seed_positions: Vec<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    for &s in &seed_positions {
        let state = world.block_state(s[0], s[1], s[2]);
        if table.block_name(state) == Some("minecraft:detector_rail") {
            world.rail_detector_rails.insert(s);
        }
        add_nearby_rails(&mut candidates, world, table, s);
    }
    let mut processed: HashSet<[i32; 3]> = HashSet::new();
    for _pass in 0..16 {
        let mut positions: Vec<[i32; 3]> = candidates.iter().copied().collect();
        positions.sort_unstable();
        let mut next: HashSet<[i32; 3]> = HashSet::new();
        let mut any = false;
        for p in positions {
            let state = world.block_state(p[0], p[1], p[2]);
            let Some(name) = table.block_name(state) else { continue; };
            if !is_rail_name(name) {
                world.rail_detector_rails.remove(&p);
                continue;
            }
            let current_shape = shape_of(table, state);
            if !can_survive(world, table, solid_states, p, current_shape) {
                if world.set_block_state(p[0], p[1], p[2], 0) {
                    changes.push((p[0], p[1], p[2], 0));
                    world.rail_broken.push((p, name.to_string()));
                    world.rail_detector_rails.remove(&p);
                    world.rail_detector_due.remove(&p);
                    processed.insert(p);
                    add_nearby_rails(&mut next, world, table, p);
                    any = true;
                }
                continue;
            }
            let preferred = if processed.contains(&p) { Some(current_shape) } else { Some(current_shape) };
            let shape = desired_shape(world, table, p, state, preferred);
            let mut next_state = table.state_with(state, &[("shape", shape)]).unwrap_or(state);
            if name == "minecraft:powered_rail" {
                let powered = powered_rail_should_power(world, table, p, next_state);
                if let Some(s) = table.state_with(next_state, &[("powered", if powered { "true" } else { "false" })]) {
                    next_state = s;
                }
            }
            if name == "minecraft:detector_rail" {
                world.rail_detector_rails.insert(p);
            }
            if next_state != state && world.set_block_state(p[0], p[1], p[2], next_state) {
                changes.push((p[0], p[1], p[2], next_state));
                processed.insert(p);
                add_nearby_rails(&mut next, world, table, p);
                any = true;
            }
        }
        if !any {
            break;
        }
        candidates = next;
        if candidates.is_empty() {
            break;
        }
    }
    changes
}

pub fn detector_tick(world: &mut World, table: &BlockStateTable, carts: &[([f64; 3], [f64; 3])], now: u64) -> Vec<(i32, i32, i32, u32)> {
    let mut positions: Vec<[i32; 3]> = world.rail_detector_rails.iter().copied().collect();
    positions.sort_unstable();
    let mut changes = Vec::new();
    for p in positions {
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:detector_rail") {
            world.rail_detector_rails.remove(&p);
            world.rail_detector_due.remove(&p);
            continue;
        }
        let pressed_now = carts.iter().any(|&(min, max)| {
            min[0] < p[0] as f64 + 0.8 && max[0] > p[0] as f64 + 0.2
                && min[1] < p[1] as f64 + 0.8 && max[1] > p[1] as f64
                && min[2] < p[2] as f64 + 0.8 && max[2] > p[2] as f64 + 0.2
        });
        let powered = prop_bool(table, state, "powered");
        if pressed_now && !powered {
            if let Some(next) = table.state_with(state, &[("powered", "true")]) {
                if world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                    world.rail_detector_due.insert(p, now.saturating_add(20));
                }
            }
        } else if powered {
            let due = world.rail_detector_due.get(&p).copied().unwrap_or(0);
            if pressed_now {
                if due <= now {
                    world.rail_detector_due.insert(p, now.saturating_add(20));
                }
            } else if due <= now {
                if let Some(next) = table.state_with(state, &[("powered", "false")]) {
                    if world.set_block_state(p[0], p[1], p[2], next) {
                        changes.push((p[0], p[1], p[2], next));
                        world.rail_detector_due.remove(&p);
                    }
                }
            }
        }
    }
    changes
}

pub fn reset_world_state(world: &mut World) {
    world.rail_broken.clear();
    world.rail_detector_due.clear();
    world.rail_detector_rails.clear();
}

pub fn rebuild_detector_registry(world: &mut World, table: &BlockStateTable, edits: &[[i64; 4]]) {
    world.rail_detector_rails.clear();
    world.rail_detector_due.clear();
    for e in edits {
        if table.block_name(e[3] as u32) == Some("minecraft:detector_rail") {
            world.rail_detector_rails.insert([e[0] as i32, e[1] as i32, e[2] as i32]);
        }
    }
}

pub fn rail_prop_shape(table: &BlockStateTable, state: u32) -> HashMap<&'static str, &'static str> {
    let shape = shape_of(table, state);
    let mut m = HashMap::new();
    m.insert("shape", shape);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_render::blockstate::BlockStateTable;

    #[test]
    fn rail_shapes_and_powered_chain_follow_26_4() {
        let table = BlockStateTable::load();
        let mut world = World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        let solid = table.find_state("minecraft:stone", &[]).unwrap();
        let rail = table.find_state("minecraft:rail", &[("shape", "north_south")]).unwrap();
        let powered = table.find_state("minecraft:powered_rail", &[("shape", "north_south"), ("powered", "false")]).unwrap();
        for z in 0..8 {
            world.set_block_state(4, 60, z, solid);
            world.set_block_state(4, 61, z, if z == 0 { powered } else { rail });
        }
        let solids = vec![true; table.len() as usize];
        let state0 = world.block_state(4, 61, 0);
        assert!(!prop_bool(&table, state0, "powered"));
        let lever = table.find_state("minecraft:lever", &[("powered", "true")]).unwrap();
        world.set_block_state(5, 61, 0, lever);
        let _ = neighbor_update(&mut world, &table, &solids, &[(5, 61, 0)]);
        let s0 = world.block_state(4, 61, 0);
        assert!(prop_bool(&table, s0, "powered"));
        assert_eq!(shape_of(&table, s0), "north_south");
        assert_eq!(shape_of(&table, rail), "north_south");
    }

    #[test]
    fn rail_update_curves_corners_and_breaks_without_support() {
        let table = BlockStateTable::load();
        let mut world = World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        let solid = table.find_state("minecraft:stone", &[]).unwrap();
        let rail = table.find_state("minecraft:rail", &[("shape", "north_south")]).unwrap();
        for (x, z) in [(4, 4), (4, 5), (5, 5)] {
            world.set_block_state(x, 60, z, solid);
            world.set_block_state(x, 61, z, rail);
        }
        let solids = vec![true; table.len() as usize];
        let changes = neighbor_update(&mut world, &table, &solids, &[(5, 61, 5)]);
        assert!(!changes.is_empty());
        assert_eq!(shape_of(&table, world.block_state(4, 61, 5)), "north_east");
        world.set_block_state(4, 60, 5, 0);
        let changes = neighbor_update(&mut world, &table, &solids, &[(4, 60, 5)]);
        assert_eq!(world.block_state(4, 61, 5), 0);
        assert!(changes.iter().any(|c| c.0 == 4 && c.1 == 61 && c.2 == 5 && c.3 == 0));
        assert!(world.rail_broken.iter().any(|(p, n)| *p == [4, 61, 5] && n == "minecraft:rail"));
    }

    #[test]
    fn detector_rail_presses_for_cart_and_releases_after_delay() {
        let table = BlockStateTable::load();
        let mut world = World::default();
        let sections = (0..24).map(|_| xycl_game::world::ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
            biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        let solid = table.find_state("minecraft:stone", &[]).unwrap();
        let detector = table.find_state("minecraft:detector_rail", &[("shape", "north_south"), ("powered", "false")]).unwrap();
        world.set_block_state(4, 60, 4, solid);
        world.set_block_state(4, 61, 4, detector);
        world.rail_detector_rails.insert([4, 61, 4]);
        let cart = ([3.6, 61.0, 3.6], [4.4, 61.7, 4.4]);
        let changes = detector_tick(&mut world, &table, &[cart], 100);
        assert_eq!(changes.len(), 1);
        assert!(prop_bool(&table, world.block_state(4, 61, 4), "powered"));
        let changes = detector_tick(&mut world, &table, &[], 110);
        assert!(changes.is_empty());
        assert!(prop_bool(&table, world.block_state(4, 61, 4), "powered"));
        let changes = detector_tick(&mut world, &table, &[], 120);
        assert_eq!(changes.len(), 1);
        assert!(!prop_bool(&table, world.block_state(4, 61, 4), "powered"));
        assert_eq!(crate::redstone::source_power(&table, table.find_state("minecraft:detector_rail", &[("shape", "north_south"), ("powered", "true")]).unwrap()), 15);
    }
}
