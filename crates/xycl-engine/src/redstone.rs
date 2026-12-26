//! Single-player redstone: a simplified adjacent-power model.
//!
//! Supported parts: levers, buttons, redstone torches (their current `lit` state),
//! redstone blocks, redstone wire (power 0..=15 with a one-per-wire decay), and
//! redstone lamps, doors, trapdoors and fence gates (open while adjacent to power;
//! iron doors/trapdoors can only be opened this way). Redstone torches are not
//! inverted or burned out, wires only connect horizontally (side), and directional
//! or delayed components (repeaters, comparators, pistons, observers, dispensers)
//! are not simulated.

use std::collections::{HashMap, HashSet, VecDeque};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const SIDES: [(&str, [i32; 3]); 4] = [("north", [0, 0, -1]), ("south", [0, 0, 1]), ("west", [-1, 0, 0]), ("east", [1, 0, 0])];
const MAX_WIRES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Lever { powered: bool },
    Button { ticks: i32, wooden: bool },
    Consumed,
}

fn prop_true(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

pub fn is_button_name(name: &str) -> bool {
    name.ends_with("_button")
}

fn is_stone_button(name: &str) -> bool {
    matches!(name, "minecraft:stone_button" | "minecraft:polished_blackstone_button")
}

fn is_connector(name: &str) -> bool {
    name == "minecraft:redstone_wire"
        || name == "minecraft:redstone_lamp"
        || is_button_name(name)
        || matches!(
            name,
            "minecraft:redstone_block"
                | "minecraft:redstone_torch"
                | "minecraft:lever"
                | "minecraft:repeater"
                | "minecraft:comparator"
                | "minecraft:target"
                | "minecraft:daylight_detector"
        )
}

/// Power emitted by a source block (0 for non-sources or unpowered sources).
pub fn source_power(table: &BlockStateTable, state: u32) -> i32 {
    let Some(name) = table.block_name(state) else { return 0; };
    match name {
        "minecraft:redstone_block" => 15,
        "minecraft:redstone_torch" => if prop_true(table, state, "lit") { 15 } else { 0 },
        "minecraft:lever" => if prop_true(table, state, "powered") { 15 } else { 0 },
        _ if is_button_name(name) => if prop_true(table, state, "powered") { 15 } else { 0 },
        _ => 0,
    }
}

/// Placement state for a block item: levers and buttons start unpowered, lamps unlit.
pub fn default_placement(table: &BlockStateTable, state: u32) -> u32 {
    let Some(name) = table.block_name(state) else { return state; };
    if name == "minecraft:lever" || is_button_name(name) {
        table.state_with(state, &[("powered", "false")]).unwrap_or(state)
    } else if name == "minecraft:redstone_lamp" {
        table.state_with(state, &[("lit", "false")]).unwrap_or(state)
    } else {
        state
    }
}

/// Handles a use-click on a lever or button. Returns `None` when the block is neither.
pub fn click(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<Click> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?;
    if name == "minecraft:lever" {
        let powered = !prop_true(table, state, "powered");
        let next = table.state_with(state, &[("powered", if powered { "true" } else { "false" })])?;
        if world.set_block_state(pos[0], pos[1], pos[2], next) {
            return Some(Click::Lever { powered });
        }
        return None;
    }
    if is_button_name(name) {
        if prop_true(table, state, "powered") {
            return Some(Click::Consumed);
        }
        let wooden = !is_stone_button(name);
        let next = table.state_with(state, &[("powered", "true")])?;
        if world.set_block_state(pos[0], pos[1], pos[2], next) {
            return Some(Click::Button { ticks: if wooden { 30 } else { 20 }, wooden });
        }
        return None;
    }
    None
}

/// Releases a pressed button, returning whether it is a wooden button.
pub fn release_button(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<bool> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?;
    if !is_button_name(name) || !prop_true(table, state, "powered") {
        return None;
    }
    let next = table.state_with(state, &[("powered", "false")])?;
    if world.set_block_state(pos[0], pos[1], pos[2], next) {
        Some(!is_stone_button(name))
    } else {
        None
    }
}

fn is_wire(state: u32, table: &BlockStateTable) -> bool {
    table.block_name(state) == Some("minecraft:redstone_wire")
}

/// Recomputes wires and lamps around `seeds`. Returns every changed state
/// (`(x, y, z, state)`), including wire shape updates with unchanged power.
pub fn update(world: &mut World, table: &BlockStateTable, seeds: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, u32)> {
    if seeds.is_empty() {
        return Vec::new();
    }
    let seed_positions: Vec<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    let mut wires: HashSet<[i32; 3]> = HashSet::new();
    let mut queue: VecDeque<[i32; 3]> = VecDeque::new();
    for &seed in &seed_positions {
        let mut check = vec![seed];
        for d in DIRECTIONS {
            check.push([seed[0] + d[0], seed[1] + d[1], seed[2] + d[2]]);
        }
        for p in check {
            if is_wire(world.block_state(p[0], p[1], p[2]), table) && wires.insert(p) {
                queue.push_back(p);
            }
        }
    }
    while let Some(p) = queue.pop_front() {
        if wires.len() > MAX_WIRES {
            break;
        }
        for d in DIRECTIONS {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if wires.contains(&q) {
                continue;
            }
            if is_wire(world.block_state(q[0], q[1], q[2]), table) {
                wires.insert(q);
                queue.push_back(q);
            }
        }
    }
    let mut power: HashMap<[i32; 3], i32> = wires.iter().map(|p| (*p, 0)).collect();
    for _ in 0..16 {
        let mut next = power.clone();
        let mut changed = false;
        for &p in &wires {
            let mut best = 0;
            for d in DIRECTIONS {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                let s = world.block_state(q[0], q[1], q[2]);
                if is_wire(s, table) {
                    if let Some(&wp) = power.get(&q) {
                        best = best.max(wp - 1);
                    }
                } else {
                    best = best.max(source_power(table, s));
                }
            }
            let best = best.clamp(0, 15);
            if next.get(&p).copied() != Some(best) {
                next.insert(p, best);
                changed = true;
            }
        }
        power = next;
        if !changed {
            break;
        }
    }
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut wire_positions: Vec<[i32; 3]> = wires.iter().copied().collect();
    wire_positions.sort_unstable();
    for p in &wire_positions {
        let current = world.block_state(p[0], p[1], p[2]);
        let mut props: Vec<(String, String)> = Vec::with_capacity(5);
        for (dir, d) in SIDES {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            let s = world.block_state(q[0], q[1], q[2]);
            let connect = table.block_name(s).map(is_connector).unwrap_or(false);
            props.push((dir.to_string(), if connect { "side".to_string() } else { "none".to_string() }));
        }
        props.push(("power".to_string(), power.get(p).copied().unwrap_or(0).to_string()));
        let refs: Vec<(&str, &str)> = props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let Some(state) = table.find_state("minecraft:redstone_wire", &refs) else { continue; };
        if state != current && world.set_block_state(p[0], p[1], p[2], state) {
            changes.push((p[0], p[1], p[2], state));
        }
    }
    let mut consumers: HashSet<[i32; 3]> = HashSet::new();
    for &p in &wires {
        for d in DIRECTIONS {
            consumers.insert([p[0] + d[0], p[1] + d[1], p[2] + d[2]]);
        }
    }
    for &seed in &seed_positions {
        consumers.insert(seed);
        for d in DIRECTIONS {
            consumers.insert([seed[0] + d[0], seed[1] + d[1], seed[2] + d[2]]);
        }
    }
    // Doors, trapdoors and fence gates open while a neighbour (or, for a door,
    // either half) is powered by a wire or a source. This also lets iron doors
    // and iron trapdoors, which ignore hand interaction, be opened by redstone.
    let signal = |world: &World, pos: [i32; 3]| -> bool {
        DIRECTIONS.iter().any(|d| {
            let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            let s = world.block_state(q[0], q[1], q[2]);
            if is_wire(s, table) {
                power.get(&q).copied().unwrap_or(0) > 0
            } else {
                source_power(table, s) > 0
            }
        })
    };
    let mut openables: Vec<[i32; 3]> = consumers.iter().copied().collect();
    for &p in &consumers {
        let Some(name) = table.block_name(world.block_state(p[0], p[1], p[2])) else { continue; };
        if name.ends_with("_door") {
            for dy in [-1, 1] {
                let q = [p[0], p[1] + dy, p[2]];
                if table.block_name(world.block_state(q[0], q[1], q[2])) == Some(name) {
                    openables.push(q);
                }
            }
        }
    }
    openables.sort_unstable();
    openables.dedup();
    for p in openables {
        let current = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(current) else { continue; };
        if !(name.ends_with("_door") || name.ends_with("_trapdoor") || name.ends_with("_fence_gate")) {
            continue;
        }
        let mut powered = signal(world, p);
        if name.ends_with("_door") {
            for dy in [-1, 1] {
                let q = [p[0], p[1] + dy, p[2]];
                if table.block_name(world.block_state(q[0], q[1], q[2])) == Some(name) && signal(world, q) {
                    powered = true;
                }
            }
        }
        if prop_true(table, current, "open") != powered {
            let desired = if powered { "true" } else { "false" };
            if let Some(state) = table.state_with(current, &[("open", desired)]) {
                if world.set_block_state(p[0], p[1], p[2], state) {
                    changes.push((p[0], p[1], p[2], state));
                }
            }
        }
    }
    for p in consumers {
        let current = world.block_state(p[0], p[1], p[2]);
        if table.block_name(current) != Some("minecraft:redstone_lamp") {
            continue;
        }
        let powered = DIRECTIONS.iter().any(|d| {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            let s = world.block_state(q[0], q[1], q[2]);
            if is_wire(s, table) {
                power.get(&q).copied().unwrap_or(0) > 0
            } else {
                source_power(table, s) > 0
            }
        });
        let desired = if powered { "true" } else { "false" };
        if prop_true(table, current, "lit") != powered {
            if let Some(state) = table.state_with(current, &[("lit", desired)]) {
                if world.set_block_state(p[0], p[1], p[2], state) {
                    changes.push((p[0], p[1], p[2], state));
                }
            }
        }
    }
    changes
}
