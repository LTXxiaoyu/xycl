//! Single-player tripwire wires and tripwire hooks (26.4 semantics).
//!
//! A hook attaches to a line of up to 40 tripwire blocks running in its
//! `facing` direction and ends at a second hook facing back. Powering any
//! armed (not disarmed) wire on the line emits 15 from both attached hooks.
//! Wires use the client blockstate's `north/east/south/west/attached` shape;
//! their `powered` and `disarmed` flags are out-of-band in `World` because the
//! 26.4 client blockstate table omits them. A wire is pressed while an entity
//! overlaps its collision box (0.5 high, or 0.15625 when attached to a hook)
//! and rechecks every 10 ticks. Shears disarm a wire instead of toggling it.
//! Hook scheduling (a 10-tick recalculation after a wire update) is kept in
//! `World::tripwire_hook_due` and is not saved to disk.

use crate::plates::PlateEntity;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const WIRE: &str = "minecraft:tripwire";
const HOOK: &str = "minecraft:tripwire_hook";

const NORTH: [i32; 3] = [0, 0, -1];
const EAST: [i32; 3] = [1, 0, 0];
const SOUTH: [i32; 3] = [0, 0, 1];
const WEST: [i32; 3] = [-1, 0, 0];
const FULL: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const HORIZONTAL: [(&str, [i32; 3]); 4] = [("north", NORTH), ("east", EAST), ("south", SOUTH), ("west", WEST)];

/// Wire `powered`/`disarmed` flags, supplied when a wire is being removed or
/// has just been pressed and the world sets do not yet reflect that state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireOverride {
    pub powered: bool,
    pub disarmed: bool,
}

pub fn is_wire_name(name: &str) -> bool { name == WIRE }
pub fn is_hook_name(name: &str) -> bool { name == HOOK }
pub fn is_tripwire_name(name: &str) -> bool { is_wire_name(name) || is_hook_name(name) }

fn opposite(v: [i32; 3]) -> [i32; 3] { [-v[0], -v[1], -v[2]] }

fn dir_name(v: [i32; 3]) -> &'static str {
    match (v[0], v[2]) {
        (0, -1) => "north",
        (1, 0) => "east",
        (0, 1) => "south",
        _ => "west",
    }
}

fn prop_bool(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn hook_facing(table: &BlockStateTable, state: u32) -> [i32; 3] {
    match parse_props(table.variant_key(state)).get("facing").copied().unwrap_or("north") {
        "east" => EAST,
        "south" => SOUTH,
        "west" => WEST,
        _ => NORTH,
    }
}

fn should_connect(table: &BlockStateTable, neighbor_state: u32, direction: [i32; 3]) -> bool {
    match table.block_name(neighbor_state) {
        Some(name) if is_hook_name(name) => hook_facing(table, neighbor_state) == opposite(direction),
        Some(name) if is_wire_name(name) => true,
        _ => false,
    }
}

fn wire_state(table: &BlockStateTable, world: &World, pos: [i32; 3], attached: bool) -> Option<u32> {
    let mut props: Vec<(&str, &str)> = Vec::with_capacity(5);
    for (name, direction) in HORIZONTAL {
        let q = [pos[0] + direction[0], pos[1], pos[2] + direction[2]];
        let neighbor = world.block_state(q[0], q[1], q[2]);
        props.push((name, if should_connect(table, neighbor, direction) { "true" } else { "false" }));
    }
    props.push(("attached", if attached { "true" } else { "false" }));
    table.find_state(WIRE, &props)
}

/// Initial state for a placed wire: unattached with connections to adjacent
/// hooks and wires.
pub fn wire_placement_state(table: &BlockStateTable, world: &World, pos: [i32; 3]) -> Option<u32> {
    wire_state(table, world, pos, false)
}

/// State for a placed hook given the clicked face offset. Hooks only attach to
/// a horizontal face: `off` is the new block position relative to the clicked
/// support block, and the hook faces away from that support.
pub fn hook_placement_state(table: &BlockStateTable, off: [i32; 3]) -> Option<u32> {
    if off[1] != 0 || (off[0] == 0 && off[2] == 0) { return None; }
    table.find_state(HOOK, &[("facing", dir_name(opposite(off))), ("powered", "false"), ("attached", "false")])
}

fn world_override(world: &World, pos: [i32; 3]) -> WireOverride {
    WireOverride {
        powered: world.tripwire_powered.contains(&pos),
        disarmed: world.tripwire_disarmed.contains(&pos),
    }
}

fn set_and_record(world: &mut World, table: &BlockStateTable, pos: [i32; 3], next: u32) -> bool {
    let current = world.block_state(pos[0], pos[1], pos[2]);
    if current == next { return false; }
    if !world.set_block_state(pos[0], pos[1], pos[2], next) { return false; }
    if is_hook_name(table.block_name(next).unwrap_or("")) {
        world.tripwire_hooks.insert(pos, next);
    } else {
        world.tripwire_hooks.remove(&pos);
    }
    world.tripwire_changed.push(pos);
    true
}

fn schedule_hook_tick(world: &mut World, pos: [i32; 3], delay: u64) {
    let now = world.game_time;
    let due = now.saturating_add(delay);
    match world.tripwire_hook_due.get(&pos) {
        Some(&existing) if existing > now => {}
        _ => { world.tripwire_hook_due.insert(pos, due); }
    }
}

fn emit_state(world: &mut World, pos: [i32; 3], attached: bool, powered: bool, was_attached: bool, was_powered: bool) {
    if powered && !was_powered {
        world.tripwire_sounds.push((pos, 0));
    } else if !powered && was_powered {
        world.tripwire_sounds.push((pos, 1));
    } else if attached && !was_attached {
        world.tripwire_sounds.push((pos, 2));
    } else if !attached && was_attached {
        world.tripwire_sounds.push((pos, 3));
    }
}

/// Recompute a hook and (when a matching hook is found) its receiver, mirroring
/// `TripWireHookBlock.calculateState`. `state` is the hook's current state (or
/// the removed state while destroying); `wire_source` is the distance and
/// override of a wire that triggered this calculation from the hook's own
/// `updateSource` scan.
pub fn calculate_state(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    state: u32,
    is_destroyed: bool,
    can_update: bool,
    wire_source: Option<(usize, WireOverride)>,
) {
    let direction = hook_facing(table, state);
    let was_attached = prop_bool(table, state, "attached");
    let was_powered = prop_bool(table, state, "powered");
    let mut attached = !is_destroyed;
    let mut powered = false;
    let mut receiver_pos = 0usize;
    let mut wire_states: Vec<Option<[i32; 3]>> = vec![None; 42];
    for i in 1..42usize {
        let q = [pos[0] + direction[0] * i as i32, pos[1], pos[2] + direction[2] * i as i32];
        let s = world.block_state(q[0], q[1], q[2]);
        let name = table.block_name(s).unwrap_or("");
        if is_hook_name(name) {
            if hook_facing(table, s) != opposite(direction) { break; }
            receiver_pos = i;
            break;
        }
        if is_wire_name(name) || wire_source.map(|(idx, _)| idx == i).unwrap_or(false) {
            let current = if wire_source.map(|(idx, _)| idx == i).unwrap_or(false) {
                wire_source.unwrap().1
            } else {
                world_override(world, q)
            };
            let armed = !current.disarmed;
            powered |= armed && current.powered;
            wire_states[i] = Some(q);
            if wire_source.map(|(idx, _)| idx == i).unwrap_or(false) {
                schedule_hook_tick(world, pos, 10);
                attached &= armed;
            }
            continue;
        }
        attached = false;
    }
    attached &= receiver_pos > 1;
    powered &= attached;
    let facing_dir = dir_name(direction);
    let own_state = table.find_state(HOOK, &[("facing", facing_dir), ("powered", if powered { "true" } else { "false" }), ("attached", if attached { "true" } else { "false" })]).unwrap_or(state);
    if receiver_pos > 0 {
        let rq = [pos[0] + direction[0] * receiver_pos as i32, pos[1], pos[2] + direction[2] * receiver_pos as i32];
        let receiver_facing = dir_name(opposite(direction));
        if let Some(receiver_state) = table.find_state(HOOK, &[("facing", receiver_facing), ("powered", if powered { "true" } else { "false" }), ("attached", if attached { "true" } else { "false" })]) {
            set_and_record(world, table, rq, receiver_state);
        }
        emit_state(world, rq, attached, powered, was_attached, was_powered);
        let current_here = world.block_state(pos[0], pos[1], pos[2]);
        if !is_hook_name(table.block_name(current_here).unwrap_or("")) {
            on_removed(world, table, pos, own_state);
            return;
        }
    }
    emit_state(world, pos, attached, powered, was_attached, was_powered);
    if !is_destroyed {
        set_and_record(world, table, pos, own_state);
        let _ = can_update;
    }
    if was_attached != attached {
        for i in 1..receiver_pos {
            let Some(q) = wire_states[i] else { continue; };
            let current = world.block_state(q[0], q[1], q[2]);
            let name = table.block_name(current).unwrap_or("");
            if is_wire_name(name) || is_hook_name(name) {
                if let Some(next) = table.state_with(current, &[("attached", if attached { "true" } else { "false" })]) {
                    set_and_record(world, table, q, next);
                }
            }
        }
    }
}

fn on_removed(world: &mut World, table: &BlockStateTable, pos: [i32; 3], old_state: u32) {
    let attached = prop_bool(table, old_state, "attached");
    let powered = prop_bool(table, old_state, "powered");
    if attached || powered {
        calculate_state(world, table, pos, old_state, true, false, None);
    }
    if powered {
        world.tripwire_changed.push(pos);
    }
    world.tripwire_hooks.remove(&pos);
    world.tripwire_hook_due.remove(&pos);
}

fn update_source(world: &mut World, table: &BlockStateTable, pos: [i32; 3], state: WireOverride) {
    for direction in [SOUTH, WEST] {
        'scan: for i in 1..42usize {
            let q = [pos[0] + direction[0] * i as i32, pos[1], pos[2] + direction[2] * i as i32];
            let s = world.block_state(q[0], q[1], q[2]);
            let name = table.block_name(s).unwrap_or("");
            if is_hook_name(name) {
                if hook_facing(table, s) == opposite(direction) {
                    calculate_state(world, table, q, s, false, true, Some((i, state)));
                }
                break 'scan;
            }
            if !is_wire_name(name) { break 'scan; }
        }
    }
}

/// Called right after a wire or hook is placed (or a saved wire/hook is
/// registered at load time) to mirror `onPlace` / `setPlacedBy`.
pub fn on_placed(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return; };
    if is_wire_name(name) {
        let inserted = world.tripwire_wires.insert(pos);
        world.tripwire_powered.remove(&pos);
        world.tripwire_rechecks.remove(&pos);
        if inserted { world.tripwire_disarmed.remove(&pos); }
        if inserted {
            let state_override = world_override(world, pos);
            update_source(world, table, pos, state_override);
        }
    } else if is_hook_name(name) {
        world.tripwire_hooks.insert(pos, state);
        calculate_state(world, table, pos, state, false, false, None);
    }
}

/// Neighbour-driven maintenance: register/remove wires and hooks, drop hooks
/// whose support disappeared and refresh wire connection shapes.
pub fn neighbor_update(world: &mut World, table: &BlockStateTable, solid_states: &[bool], seeds: &[(i32, i32, i32)]) {
    let mut candidates: Vec<[i32; 3]> = Vec::new();
    let mut seed_set: Vec<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    for &p in &seed_set {
        candidates.push(p);
        for d in FULL { candidates.push([p[0] + d[0], p[1] + d[1], p[2] + d[2]]); }
    }
    candidates.sort_unstable();
    candidates.dedup();
    seed_set.sort_unstable();
    seed_set.dedup();
    for &p in &candidates {
        let state = world.block_state(p[0], p[1], p[2]);
        let name = table.block_name(state).unwrap_or("");
        let wire = is_wire_name(name);
        let hook = is_hook_name(name);
        let known_wire = world.tripwire_wires.contains(&p);
        let known_hook = world.tripwire_hooks.contains_key(&p);
        if known_wire && !wire {
            world.tripwire_wires.remove(&p);
            world.tripwire_powered.remove(&p);
            world.tripwire_rechecks.remove(&p);
            let disarmed = world.tripwire_disarmed.remove(&p);
            update_source(world, table, p, WireOverride { powered: true, disarmed });
            world.tripwire_changed.push(p);
        } else if !known_wire && wire {
            world.tripwire_hooks.remove(&p);
            on_placed(world, table, p);
        }
        if known_hook && !hook {
            let old = world.tripwire_hooks.remove(&p).unwrap_or(0);
            on_removed(world, table, p, old);
        } else if !known_hook && hook {
            world.tripwire_hooks.insert(p, state);
            calculate_state(world, table, p, state, false, true, None);
        }
    }
    let hooks: Vec<[i32; 3]> = candidates.iter().copied()
        .filter(|p| world.tripwire_hooks.contains_key(p) && !seed_set.contains(p))
        .collect();
    for p in hooks {
        let s = world.block_state(p[0], p[1], p[2]);
        if !is_hook_name(table.block_name(s).unwrap_or("")) { continue; }
        let facing = hook_facing(table, s);
        let support = [p[0] - facing[0], p[1], p[2] - facing[2]];
        let support_state = world.block_state(support[0], support[1], support[2]);
        if !solid_states.get(support_state as usize).copied().unwrap_or(false) {
            if world.set_block_state(p[0], p[1], p[2], 0) {
                world.tripwire_hooks.remove(&p);
                world.tripwire_hook_due.remove(&p);
                world.tripwire_changed.push(p);
                on_removed(world, table, p, s);
            }
        }
    }
    let wires: Vec<[i32; 3]> = candidates.iter().copied().filter(|p| world.tripwire_wires.contains(p)).collect();
    for p in wires {
        let s = world.block_state(p[0], p[1], p[2]);
        if !is_wire_name(table.block_name(s).unwrap_or("")) { continue; }
        let attached = prop_bool(table, s, "attached");
        if let Some(next) = wire_state(table, world, p, attached) {
            if next != s {
                if world.set_block_state(p[0], p[1], p[2], next) { world.tripwire_changed.push(p); }
            }
        }
    }
}

/// Advance tripwire hooks and wires for the single-player tick loop. `entities`
/// are the same player/mob/drop candidates used by pressure plates.
pub fn tick(world: &mut World, table: &BlockStateTable, entities: &[PlateEntity], now: u64) {
    let mut due_hooks: Vec<[i32; 3]> = world.tripwire_hook_due.iter()
        .filter(|(_, t)| **t <= now)
        .map(|(p, _)| *p)
        .collect();
    due_hooks.sort_unstable();
    for p in due_hooks {
        world.tripwire_hook_due.remove(&p);
        let s = world.block_state(p[0], p[1], p[2]);
        if is_hook_name(table.block_name(s).unwrap_or("")) {
            calculate_state(world, table, p, s, false, true, None);
        }
    }
    let mut wires: Vec<[i32; 3]> = world.tripwire_wires.iter().copied().collect();
    wires.sort_unstable();
    for p in wires {
        let s = world.block_state(p[0], p[1], p[2]);
        let name = table.block_name(s).unwrap_or("");
        if !is_wire_name(name) {
            world.tripwire_wires.remove(&p);
            world.tripwire_powered.remove(&p);
            world.tripwire_rechecks.remove(&p);
            continue;
        }
        let powered = world.tripwire_powered.contains(&p);
        let attached = prop_bool(table, s, "attached");
        let height = if attached { 0.15625 } else { 0.5 };
        let min_x = p[0] as f64;
        let min_y = p[1] as f64;
        let min_z = p[2] as f64;
        let pressed = entities.iter().any(|e| {
            let b = e.bbox;
            b[3] > min_x && b[0] < min_x + 1.0
                && b[4] > min_y && b[1] < min_y + height
                && b[5] > min_z && b[2] < min_z + 1.0
        });
        if pressed {
            if !powered {
                world.tripwire_powered.insert(p);
                world.tripwire_rechecks.insert(p, now.saturating_add(10));
                world.tripwire_changed.push(p);
                update_source(world, table, p, WireOverride { powered: true, disarmed: world.tripwire_disarmed.contains(&p) });
            } else {
                let due = world.tripwire_rechecks.get(&p).copied().unwrap_or(now);
                if due <= now {
                    world.tripwire_rechecks.insert(p, now.saturating_add(10));
                }
            }
        } else if powered {
            let due = world.tripwire_rechecks.get(&p).copied().unwrap_or(now);
            if due <= now {
                world.tripwire_powered.remove(&p);
                world.tripwire_rechecks.remove(&p);
                world.tripwire_changed.push(p);
                update_source(world, table, p, WireOverride { powered: false, disarmed: false });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redstone;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World, Vec<bool>) {
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        solids[table.find_state("minecraft:stone", &[]).unwrap() as usize] = true;
        let mut world = World::default();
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
        (table, world, solids)
    }

    fn build_line(table: &BlockStateTable, world: &mut World) {
        let left = table.find_state(HOOK, &[("facing", "east"), ("powered", "false"), ("attached", "false")]).unwrap();
        let right = table.find_state(HOOK, &[("facing", "west"), ("powered", "false"), ("attached", "false")]).unwrap();
        world.set_block_state(2, 70, 2, left);
        world.set_block_state(6, 70, 2, right);
        for x in 3..=5 {
            let s = wire_placement_state(table, world, [x, 70, 2]).unwrap();
            world.set_block_state(x, 70, 2, s);
        }
        for x in 3..=5 { on_placed(world, table, [x, 70, 2]); }
        on_placed(world, table, [2, 70, 2]);
        on_placed(world, table, [6, 70, 2]);
    }

    fn bool_prop(table: &BlockStateTable, world: &World, p: [i32; 3], key: &str) -> bool {
        parse_props(table.variant_key(world.block_state(p[0], p[1], p[2]))).get(key).copied() == Some("true")
    }

    fn stand(pos: [i32; 3]) -> PlateEntity {
        PlateEntity {
            bbox: [pos[0] as f64 + 0.2, pos[1] as f64 + 0.05, pos[2] as f64 + 0.2,
                   pos[0] as f64 + 0.6, pos[1] as f64 + 0.1, pos[2] as f64 + 0.6],
            living: true, item: false,
        }
    }

    #[test]
    fn tripwire_line_powers_hooks_and_releases_after_recheck() {
        let (table, mut world, _solid) = test_world();
        build_line(table, &mut world);
        assert!(bool_prop(table, &world, [2, 70, 2], "attached"));
        assert!(bool_prop(table, &world, [6, 70, 2], "attached"));
        assert!(!bool_prop(table, &world, [2, 70, 2], "powered"));
        world.game_time = 100;
        tick(&mut world, table, &[stand([4, 70, 2])], 100);
        assert!(world.tripwire_powered.contains(&[4, 70, 2]));
        assert!(bool_prop(table, &world, [2, 70, 2], "powered"));
        assert!(bool_prop(table, &world, [6, 70, 2], "powered"));
        // Still held while the entity stays within the 10-tick recheck period.
        tick(&mut world, table, &[stand([4, 70, 2])], 109);
        assert!(bool_prop(table, &world, [2, 70, 2], "powered"));
        // Released at the next recheck.
        tick(&mut world, table, &[], 110);
        assert!(!world.tripwire_powered.contains(&[4, 70, 2]));
        assert!(!bool_prop(table, &world, [2, 70, 2], "powered"));
        assert!(!bool_prop(table, &world, [6, 70, 2], "powered"));
        assert!(bool_prop(table, &world, [2, 70, 2], "attached"));
    }

    #[test]
    fn disarmed_tripwire_never_powers_hooks() {
        let (table, mut world, _solid) = test_world();
        build_line(table, &mut world);
        world.tripwire_disarmed.insert([4, 70, 2]);
        world.game_time = 100;
        tick(&mut world, table, &[stand([4, 70, 2])], 100);
        assert!(world.tripwire_powered.contains(&[4, 70, 2]));
        assert!(!bool_prop(table, &world, [2, 70, 2], "powered"));
        assert!(!bool_prop(table, &world, [6, 70, 2], "powered"));
        assert!(!bool_prop(table, &world, [2, 70, 2], "attached"));
    }

    #[test]
    fn unconnected_tripwire_stays_detached_and_single_hook_does_not_attach() {
        let (table, mut world, _solid) = test_world();
        let hook = table.find_state(HOOK, &[("facing", "east"), ("powered", "false"), ("attached", "false")]).unwrap();
        world.set_block_state(2, 70, 2, hook);
        let wire = wire_placement_state(table, &world, [3, 70, 2]).unwrap();
        world.set_block_state(3, 70, 2, wire);
        on_placed(&mut world, table, [3, 70, 2]);
        on_placed(&mut world, table, [2, 70, 2]);
        assert!(!bool_prop(table, &world, [2, 70, 2], "attached"));
        world.game_time = 100;
        tick(&mut world, table, &[stand([3, 70, 2])], 100);
        assert!(!bool_prop(table, &world, [2, 70, 2], "powered"));
        // Removing the single hook drops the wire's shape connection.
        world.set_block_state(2, 70, 2, 0);
        let seeds = [(2, 70, 2)];
        neighbor_update(&mut world, table, &[false; 1], &seeds);
        assert_eq!(parse_props(table.variant_key(world.block_state(3, 70, 2))).get("west").copied(), Some("false"));
    }

    #[test]
    fn powered_hook_emits_fifteen_to_adjacent_lamp() {
        let (table, mut world, _solid) = test_world();
        build_line(table, &mut world);
        let lamp_off = table.find_state("minecraft:redstone_lamp", &[("lit", "false")]).unwrap();
        let lamp_on = table.find_state("minecraft:redstone_lamp", &[("lit", "true")]).unwrap();
        world.set_block_state(1, 70, 2, lamp_off);
        let _ = redstone::update(&mut world, table, &[(1, 70, 2)]);
        assert_eq!(world.block_state(1, 70, 2), lamp_off);
        world.game_time = 100;
        tick(&mut world, table, &[stand([4, 70, 2])], 100);
        let _ = redstone::update(&mut world, table, &[(2, 70, 2)]);
        assert_eq!(world.block_state(1, 70, 2), lamp_on);
        tick(&mut world, table, &[], 110);
        let _ = redstone::update(&mut world, table, &[]);
        assert_eq!(world.block_state(1, 70, 2), lamp_off);
        assert_eq!(crate::local_block_drop("minecraft:tripwire"), Some("minecraft:string"));
        assert_eq!(crate::local_block_hardness("minecraft:tripwire"), 0.0);
        assert_eq!(crate::local_block_hardness("minecraft:tripwire_hook"), 0.0);
    }
}
