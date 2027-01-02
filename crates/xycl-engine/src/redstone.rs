//! Single-player redstone: a simplified adjacent-power model.
//!
//! Supported parts: levers, buttons, redstone torches (their current `lit` state),
//! redstone blocks, redstone wire (power 0..=15 with a one-per-wire decay),
//! redstone lamps, doors, trapdoors and fence gates (open while adjacent to power;
//! iron doors/trapdoors can only be opened this way), repeaters (1..=4 tick delays
//! of 2..=8 game ticks, locked while a side diode points at them) and comparators
//! (compare/subtract modes selected by clicking, two-tick delay). Repeater output
//! is a boolean 15 signal; comparators read analog container strength from
//! `World::container_signals` (filled by the engine), a composter's level, a
//! cauldron's level or a playing jukebox's record strength from
//! `World::jukebox_signals` or a lectern's page strength from `World::lectern_signals`,
//! and emit `World::comparator_outputs`. Held item frames and comparator block-entity
//! output are not modelled, and diodes do not power the block they are placed on.
//! Redstone torches sit out-of-band in the 26.4 client blockstate table: they
//! invert power received by their supporting block and burn out after eight
//! toggles within 60 ticks, relighting 160 ticks after a burnout. Delayed ticks
//! are kept in `World::scheduled_ticks` and are not saved to disk. Wires only
//! connect horizontally except along a diode's axis; pistons extend
//! and retract instantly (see `crate::piston`); observers face the direction the
//! player was looking when placed (detecting side), pulse for two ticks when the
//! block on that side changes and output 15 towards the opposite side (wires
//! only connect on the output side). Dispensers and droppers latch a rising
//! power edge and trigger four ticks later; hoppers keep their `enabled` blockstate in
//! sync with adjacent power (moving items is done by the engine loop). Delayed
//! ticks are kept in `World::scheduled_ticks` and are not saved to disk.
//! Note blocks trigger on the rising edge of adjacent power (out-of-band state,
//! because the 26.4 client blockstate table has no note_block properties) and
//! push their positions to `World::note_fired` for the engine to play.

use std::collections::{HashMap, HashSet, VecDeque};
use crate::piston;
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
    /// A repeater was rotated to the next delay (1..=4).
    Repeater { delay: u8 },
    /// A comparator was toggled; `subtract` is true when it now subtracts.
    Comparator { subtract: bool },
    /// A daylight detector was toggled; `inverted` is its new inverted state.
    Daylight { inverted: bool },
}

fn prop_true(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn prop_i32(table: &BlockStateTable, state: u32, key: &str) -> i32 {
    parse_props(table.variant_key(state)).get(key).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn facing_vec(table: &BlockStateTable, state: u32) -> [i32; 3] {
    match parse_props(table.variant_key(state)).get("facing").copied().unwrap_or("north") {
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => [0, 0, -1],
    }
}

/// Repeaters and comparators.
pub fn is_diode_name(name: &str) -> bool {
    matches!(name, "minecraft:repeater" | "minecraft:comparator")
}

/// Floor and wall redstone torches.
pub fn is_redstone_torch(name: &str) -> bool {
    matches!(name, "minecraft:redstone_torch" | "minecraft:redstone_wall_torch")
}

/// Position of the block a redstone torch is attached to.
fn torch_support_pos(table: &BlockStateTable, state: u32, pos: [i32; 3]) -> Option<[i32; 3]> {
    let name = table.block_name(state)?;
    if name == "minecraft:redstone_torch" {
        Some([pos[0], pos[1] - 1, pos[2]])
    } else if name == "minecraft:redstone_wall_torch" {
        let f = facing_vec(table, state);
        Some([pos[0] - f[0], pos[1] - f[1], pos[2] - f[2]])
    } else {
        None
    }
}

pub fn torch_can_survive(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    pos: [i32; 3],
    state: u32,
) -> bool {
    let Some(support) = torch_support_pos(table, state, pos) else { return false; };
    let support_state = world.block_state(support[0], support[1], support[2]);
    solids.get(support_state as usize).copied().unwrap_or(true)
}

/// Whether a redstone torch's supporting block receives power from any
/// neighbour other than the torch itself. Floor torches look at the block
/// below; wall torches look at the block on their facing-opposite side.
fn torch_neighbor_signal(
    world: &World,
    table: &BlockStateTable,
    pos: [i32; 3],
    state: u32,
    power: Option<&HashMap<[i32; 3], i32>>,
) -> bool {
    let Some(support) = torch_support_pos(table, state, pos) else { return false; };
    DIRECTIONS.iter().any(|d| {
        let q = [support[0] + d[0], support[1] + d[1], support[2] + d[2]];
        if q == pos {
            return false;
        }
        let s = world.block_state(q[0], q[1], q[2]);
        if is_wire(s, table) {
            power.and_then(|p| p.get(&q).copied())
                .unwrap_or_else(|| prop_i32(table, s, "power")) > 0
        } else {
            emitted_now(world, table, q, [-d[0], -d[1], -d[2]]) > 0
        }
    })
}

/// Observers pulse on changes in front of their `facing` side.
pub fn is_observer_name(name: &str) -> bool {
    name == "minecraft:observer"
}

/// Dispensers and droppers, which trigger four ticks after a rising power edge.
pub fn is_dispenser_name(name: &str) -> bool {
    matches!(name, "minecraft:dispenser" | "minecraft:dropper")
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
        || crate::plates::is_plate(name)
        || matches!(
            name,
            "minecraft:redstone_block"
                | "minecraft:redstone_torch"
                | "minecraft:redstone_wall_torch"
                | "minecraft:lever"
                | "minecraft:repeater"
                | "minecraft:comparator"
                | "minecraft:target"
                | "minecraft:daylight_detector"
                | "minecraft:note_block"
                | "minecraft:tripwire_hook"
                | "minecraft:bell"
                | "minecraft:detector_rail"
        )
        || crate::lightning::is_rod(name)
}

/// Power emitted by a source block (0 for non-sources or unpowered sources).
pub fn source_power(table: &BlockStateTable, state: u32) -> i32 {
    let Some(name) = table.block_name(state) else { return 0; };
    match name {
        "minecraft:redstone_block" => 15,
        "minecraft:redstone_torch" | "minecraft:redstone_wall_torch" => {
            if prop_true(table, state, "lit") { 15 } else { 0 }
        }
        "minecraft:lever" => if prop_true(table, state, "powered") { 15 } else { 0 },
        "minecraft:tripwire_hook" => if prop_true(table, state, "powered") { 15 } else { 0 },
        "minecraft:detector_rail" => if prop_true(table, state, "powered") { 15 } else { 0 },
        "minecraft:target" => prop_i32(table, state, "power").clamp(0, 15),
        _ if crate::lightning::is_rod(name) => if prop_true(table, state, "powered") { 15 } else { 0 },
        _ if is_button_name(name) => if prop_true(table, state, "powered") { 15 } else { 0 },
        _ if crate::plates::is_plate(name) => crate::plates::state_signal(table, state),
        _ => 0,
    }
}

/// Placement state for a block item: levers, buttons and diodes start unpowered,
/// lamps unlit.
pub fn default_placement(table: &BlockStateTable, state: u32) -> u32 {
    let Some(name) = table.block_name(state) else { return state; };
    if crate::plates::is_plate(name) {
        crate::plates::default_state(table, state)
    } else if name == "minecraft:lever" || is_button_name(name) || is_diode_name(name) || is_observer_name(name) {
        table.state_with(state, &[("powered", "false")]).unwrap_or(state)
    } else if is_redstone_torch(name) {
        table.state_with(state, &[("lit", "true")]).unwrap_or(state)
    } else if name == "minecraft:powered_rail" || name == "minecraft:detector_rail" || name == "minecraft:activator_rail" {
        table.state_with(state, &[("powered", "false")]).unwrap_or(state)
    } else if name == "minecraft:redstone_lamp" {
        table.state_with(state, &[("lit", "false")]).unwrap_or(state)
    } else if name == "minecraft:target" {
        table.state_with(state, &[("power", "0")]).unwrap_or(state)
    } else {
        state
    }
}

/// Diode facing when placed by a player looking along `yaw_degrees` (the diode
/// faces the player, like the vanilla placement rule). Other blocks keep `state`.
pub fn orient_placement(table: &BlockStateTable, state: u32, yaw_degrees: f32) -> u32 {
    let Some(name) = table.block_name(state) else { return state; };
    if piston::is_piston_name(name) || is_dispenser_name(name) {
        return piston::orient_placement(table, state, yaw_degrees);
    }
    if is_observer_name(name) {
        let rad = yaw_degrees.to_radians();
        let forward = [-rad.sin(), rad.cos()];
        let facing = if forward[0].abs() > forward[1].abs() {
            if forward[0] > 0.0 { "east" } else { "west" }
        } else if forward[1] > 0.0 {
            "south"
        } else {
            "north"
        };
        return table.state_with(state, &[("facing", facing)]).unwrap_or(state);
    }
    if !is_diode_name(name) {
        return state;
    }
    let rad = yaw_degrees.to_radians();
    let forward = [rad.sin(), -rad.cos()];
    let facing = if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    };
    table.state_with(state, &[("facing", facing)]).unwrap_or(state)
}

/// Handles a use-click on a lever, button, repeater or comparator.
/// Returns `None` when the block is none of those or the change failed.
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
    if name == "minecraft:repeater" {
        let delay = prop_i32(table, state, "delay").clamp(1, 4) as u8;
        let next_delay = if delay >= 4 { 1 } else { delay + 1 };
        let text = next_delay.to_string();
        let next = table.state_with(state, &[("delay", text.as_str())])?;
        if world.set_block_state(pos[0], pos[1], pos[2], next) {
            return Some(Click::Repeater { delay: next_delay });
        }
        return None;
    }
    if name == "minecraft:comparator" {
        let subtract = parse_props(table.variant_key(state)).get("mode").copied() == Some("subtract");
        let next = table.state_with(state, &[("mode", if subtract { "compare" } else { "subtract" })])?;
        if world.set_block_state(pos[0], pos[1], pos[2], next) {
            return Some(Click::Comparator { subtract: !subtract });
        }
        return None;
    }
    if name == "minecraft:daylight_detector" {
        let inverted = !prop_true(table, state, "inverted");
        let next = table.state_with(state, &[("inverted", if inverted { "true" } else { "false" })])?;
        if world.set_block_state(pos[0], pos[1], pos[2], next) {
            return Some(Click::Daylight { inverted });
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

/// Whether a wire next to `state` (direction `toward`) connects to it. Repeaters
/// and comparators only connect along their facing axis; observers only connect
/// on their output side.
fn wire_connects_to(table: &BlockStateTable, state: u32, toward: [i32; 3]) -> bool {
    let Some(name) = table.block_name(state) else { return false; };
    if is_observer_name(name) {
        let f = facing_vec(table, state);
        return toward[0] == f[0] && toward[1] == f[1] && toward[2] == f[2];
    }
    if is_diode_name(name) {
        let f = facing_vec(table, state);
        return (toward[0] == f[0] && toward[2] == f[2]) || (toward[0] == -f[0] && toward[2] == -f[2]);
    }
    is_connector(name)
}

/// Vanilla wire emission: never upwards, always downwards, and horizontally only
/// through a side that is connected.
fn wire_emits_to(table: &BlockStateTable, state: u32, toward: [i32; 3]) -> bool {
    if toward == [0, 1, 0] {
        return false;
    }
    if toward == [0, -1, 0] {
        return true;
    }
    let key = match (toward[0], toward[2]) {
        (0, -1) => "north",
        (0, 1) => "south",
        (-1, 0) => "west",
        (1, 0) => "east",
        _ => return false,
    };
    parse_props(table.variant_key(state)).get(key).copied() == Some("side")
}

/// Signal emitted by the block at `src` toward a neighbour at `src + toward`.
fn emitted_now(world: &World, table: &BlockStateTable, src: [i32; 3], toward: [i32; 3]) -> i32 {
    let state = world.block_state(src[0], src[1], src[2]);
    let Some(name) = table.block_name(state) else { return 0; };
    if name == "minecraft:redstone_wire" {
        if wire_emits_to(table, state, toward) {
            prop_i32(table, state, "power")
        } else {
            0
        }
    } else if is_diode_name(name) || is_observer_name(name) {
        if !prop_true(table, state, "powered") {
            return 0;
        }
        let f = facing_vec(table, state);
        if toward[0] == -f[0] && toward[1] == -f[1] && toward[2] == -f[2] {
            if name == "minecraft:comparator" {
                world.comparator_outputs.get(&src).copied().unwrap_or(15).clamp(0, 15)
            } else {
                15
            }
        } else {
            0
        }
    } else if name == "minecraft:redstone_torch" {
        // 26.4 RedstoneTorchBlock.getSignal: everything except UP.
        if toward == [0, 1, 0] || !prop_true(table, state, "lit") {
            0
        } else {
            15
        }
    } else if name == "minecraft:redstone_wall_torch" {
        // 26.4 RedstoneWallTorchBlock.getSignal: everything except FACING.
        let f = facing_vec(table, state);
        if toward == f || !prop_true(table, state, "lit") {
            0
        } else {
            15
        }
    } else if name == "minecraft:jukebox" {
        // 26.4 JukeboxBlock.ownSignal: a playing jukebox is a 15 signal source on every side.
        if world.jukebox_signals.contains_key(&src) { 15 } else { 0 }
    } else if name == "minecraft:lectern" {
        // 26.4 LecternBlock.ownSignal: the two-tick page-change pulse is a 15 source on every side.
        if world.lectern_powered.contains(&src) { 15 } else { 0 }
    } else if name == "minecraft:daylight_detector" {
        // 26.4 DaylightDetectorBlock.ownSignal: POWER on every side, stored out of band.
        world.daylight_power.get(&src).copied().unwrap_or(0) as i32
    } else {
        source_power(table, state)
    }
}

/// Signal arriving at a diode from its facing side (its input).
fn input_signal(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32) -> i32 {
    let f = facing_vec(table, state);
    let src = [pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]];
    if table.block_name(state) == Some("minecraft:comparator") {
        let src_state = world.block_state(src[0], src[1], src[2]);
        if table.block_name(src_state) == Some("minecraft:respawn_anchor") {
            return crate::anchor::analog_signal(table, src_state);
        }
        if table.block_name(src_state).map(crate::statue::is_statue).unwrap_or(false) {
            return crate::statue::analog_signal(table, src_state);
        }
        if table.block_name(src_state).map(crate::shelf::is_wooden_shelf).unwrap_or(false) {
            let Some(shelf_facing) = crate::shelf::facing_of(table, src_state) else { return 0; };
            let Some(shelf_vec) = crate::shelf::facing_vector(shelf_facing) else { return 0; };
            if f == [-shelf_vec[0], -shelf_vec[1], -shelf_vec[2]] {
                return world.container_signals.get(&src).copied().unwrap_or(0).clamp(0, 15);
            }
            return 0;
        }
        if table.block_name(src_state) == Some("minecraft:composter") {
            return crate::composter::level(table, src_state).unwrap_or(0).min(15) as i32;
        }
        if table.block_name(src_state).map(crate::cauldron::is_cauldron).unwrap_or(false) {
            return crate::cauldron::analog_signal(table, src_state);
        }
        if crate::cake::is_cake(table.block_name(src_state).unwrap_or("")) {
            return crate::cake::analog_signal(table, src_state);
        }
        if crate::candle::is_candle_cake(table.block_name(src_state).unwrap_or("")) {
            return crate::candle::analog_signal(table, src_state);
        }
        if crate::beehive::is_beehive(table.block_name(src_state).unwrap_or("")) {
            return crate::beehive::analog_signal(table, src_state);
        }
        if let Some(&signal) = world.container_signals.get(&src) {
            return signal.clamp(0, 15);
        }
        if let Some(&signal) = world.jukebox_signals.get(&src) {
            return signal.clamp(0, 15);
        }
        if table.block_name(src_state) == Some("minecraft:jukebox") {
            return 0;
        }
        if let Some(&signal) = world.lectern_signals.get(&src) {
            return signal.clamp(0, 15);
        }
        if table.block_name(src_state) == Some("minecraft:lectern") {
            return 0;
        }
        if crate::copper::is_copper_bulb(table.block_name(src_state).unwrap_or("")) {
            return if prop_true(table, src_state, "lit") { 15 } else { 0 };
        }
        let next = [src[0] + f[0], src[1] + f[1], src[2] + f[2]];
        if let Some(&(count, signal)) = world.item_frame_signals.get(&(next, f)) {
            return if count == 1 { signal.clamp(0, 15) as i32 } else { 0 };
        }
    }
    emitted_now(world, table, src, [-f[0], -f[1], -f[2]])
}

fn control_input(world: &World, table: &BlockStateTable, neighbor: [i32; 3], away: [i32; 3], only_diodes: bool) -> i32 {
    let toward_diode = [-away[0], -away[1], -away[2]];
    let state = world.block_state(neighbor[0], neighbor[1], neighbor[2]);
    let Some(name) = table.block_name(state) else { return 0; };
    if only_diodes && !is_diode_name(name) {
        return 0;
    }
    emitted_now(world, table, neighbor, toward_diode)
}

/// Strongest signal from a side diode or (for comparators) any side signal source.
fn side_signal(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32, only_diodes: bool) -> i32 {
    let f = facing_vec(table, state);
    let cw = [-f[2], 0, f[0]];
    let ccw = [f[2], 0, -f[0]];
    let a = control_input(world, table, [pos[0] + cw[0], pos[1] + cw[1], pos[2] + cw[2]], cw, only_diodes);
    let b = control_input(world, table, [pos[0] + ccw[0], pos[1] + ccw[1], pos[2] + ccw[2]], ccw, only_diodes);
    a.max(b)
}

fn should_turn_on(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32) -> bool {
    let input = input_signal(world, table, pos, state);
    if input == 0 {
        return false;
    }
    if table.block_name(state) == Some("minecraft:repeater") {
        return true;
    }
    let side = side_signal(world, table, pos, state, false);
    let subtract = parse_props(table.variant_key(state)).get("mode").copied() == Some("subtract");
    input > side || (input == side && !subtract)
}

fn diode_delay(table: &BlockStateTable, state: u32) -> u64 {
    if table.block_name(state) == Some("minecraft:repeater") {
        (prop_i32(table, state, "delay").clamp(1, 4) * 2) as u64
    } else {
        2
    }
}

/// Analog output strength a comparator would emit for its current inputs.
fn comparator_strength(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32) -> i32 {
    if table.block_name(state) != Some("minecraft:comparator") {
        return 0;
    }
    let input = input_signal(world, table, pos, state);
    if input == 0 {
        return 0;
    }
    let side = side_signal(world, table, pos, state, false);
    let subtract = parse_props(table.variant_key(state)).get("mode").copied() == Some("subtract");
    let strength = if subtract {
        (input - side).max(0)
    } else if input >= side {
        input
    } else {
        0
    };
    strength.clamp(0, 15)
}

pub(crate) fn schedule(world: &mut World, pos: [i32; 3], delay: u64) {
    if world.scheduled_ticks.iter().any(|&(_, p)| p == pos) {
        return;
    }
    let due = world.game_time.saturating_add(delay);
    world.scheduled_ticks.push((due, pos));
}

pub(crate) fn neighbor_signal(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    DIRECTIONS.iter().any(|d| {
        let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        let s = world.block_state(q[0], q[1], q[2]);
        if is_wire(s, table) {
            prop_i32(table, s, "power") > 0
        } else {
            emitted_now(world, table, q, [-d[0], -d[1], -d[2]]) > 0
        }
    })
}

/// Processes due scheduled diode ticks around `seeds` and recomputes wires,
/// diodes, lamps, doors, trapdoors and fence gates. Returns every changed state
/// (`(x, y, z, state)`), including wire shape updates with unchanged power.
pub fn update(world: &mut World, table: &BlockStateTable, seeds: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, u32)> {
    update_inner(world, table, seeds, 0)
}

fn update_inner(world: &mut World, table: &BlockStateTable, seeds: &[(i32, i32, i32)], depth: u32) -> Vec<(i32, i32, i32, u32)> {
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut fired: Vec<[i32; 3]> = Vec::new();
    let now = world.game_time;
    let expired_crafters: Vec<[i32; 3]> = world.crafter_crafting_until.iter().filter(|(_, &until)| until <= now).map(|(&p, _)| p).collect();
    for p in expired_crafters {
        world.crafter_crafting_until.remove(&p);
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:crafter") || !prop_true(table, state, "crafting") {
            continue;
        }
        if let Some(next) = table.state_with(state, &[("crafting", "false")]) {
            if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                changes.push((p[0], p[1], p[2], next));
            }
        }
    }
    // Tripwire hooks and wires change state out-of-band; replay their changed
    // positions as seeds so wires/consumers around them update.
    let mut tripwire_seeds = std::mem::take(&mut world.tripwire_changed);
    tripwire_seeds.sort_unstable();
    tripwire_seeds.dedup();
    for &p in &tripwire_seeds {
        let state = world.block_state(p[0], p[1], p[2]);
        changes.push((p[0], p[1], p[2], state));
    }
    let pending = std::mem::take(&mut world.scheduled_ticks);
    let mut due: Vec<[i32; 3]> = Vec::new();
    for (at, pos) in pending {
        if at <= now {
            due.push(pos);
        } else {
            world.scheduled_ticks.push((at, pos));
        }
    }
    due.sort_unstable();
    due.dedup();
    for p in due {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if is_observer_name(name) {
            let on = prop_true(table, state, "powered");
            if let Some(next) = table.state_with(state, &[("powered", if on { "false" } else { "true" })]) {
                if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                    fired.push(p);
                    if !on {
                        schedule(world, p, 2);
                    }
                }
            }
            continue;
        }
        if is_dispenser_name(name) {
            world.dispenser_fired.push(p);
            continue;
        }
        if name == "minecraft:crafter" {
            world.crafter_fired.push(p);
            continue;
        }
        if crate::fire::is_fire(name) {
            world.fire_fired.push(p);
            continue;
        }
        if name == "minecraft:composter" {
            if let Some(next) = crate::composter::tick_ready(world, table, p) {
                changes.push((p[0], p[1], p[2], next));
                fired.push(p);
                world.composter_ready.push(p);
            }
            continue;
        }
        if name == "minecraft:lectern" {
            // 26.4 LecternBlock.tick: the page-change pulse clears two ticks later.
            if world.lectern_powered.remove(&p) {
                fired.push(p);
            }
            continue;
        }
        if is_redstone_torch(name) {
            // 26.4 RedstoneTorchBlock.tick: invert the supporting block's power;
            // eight toggles within 60 ticks burn the torch out for 160 ticks.
            let lit = prop_true(table, state, "lit");
            let powered = torch_neighbor_signal(world, table, p, state, None);
            let mut toggles = world.torch_toggles.remove(&p).unwrap_or_default();
            toggles.retain(|&t| now.saturating_sub(t) <= 60);
            let mut desired = lit;
            let mut restart = false;
            if lit {
                if powered {
                    toggles.push(now);
                    desired = false;
                    if toggles.len() >= 8 {
                        world.torch_burned_until.insert(p, now.saturating_add(160));
                        world.torch_burnout_events.push(p);
                        restart = true;
                    }
                }
            } else if !powered {
                let burned = world.torch_burned_until.get(&p).copied().unwrap_or(0) > now;
                if !burned {
                    toggles.push(now);
                    if toggles.len() < 8 {
                        desired = true;
                    }
                }
            }
            if toggles.is_empty() {
                world.torch_toggles.remove(&p);
            } else {
                world.torch_toggles.insert(p, toggles);
            }
            if desired != lit {
                if let Some(next) = table.state_with(state, &[("lit", if desired { "true" } else { "false" })]) {
                    if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                        changes.push((p[0], p[1], p[2], next));
                        fired.push(p);
                    }
                }
            }
            if restart {
                schedule(world, p, 160);
            }
            continue;
        }
        if crate::lightning::is_rod(name) {
            // 26.4 LightningRodBlock.tick: eight game ticks after a strike,
            // POWERED returns to false and neighbours update.
            if prop_true(table, state, "powered") {
                if let Some(next) = table.state_with(state, &[("powered", "false")]) {
                    if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                        changes.push((p[0], p[1], p[2], next));
                        fired.push(p);
                    }
                }
            }
            continue;
        }
        if name == "minecraft:target" {
            // 26.4 TargetBlock.tick: a powered target clears POWER and lets the
            // ordinary neighbour update propagate the change.
            if prop_i32(table, state, "power") != 0 {
                if let Some(next) = table.state_with(state, &[("power", "0")]) {
                    if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                        changes.push((p[0], p[1], p[2], next));
                        fired.push(p);
                    }
                }
            }
            continue;
        }
        if name == "minecraft:scaffolding" {
            // 26.4 ScaffoldingBlock.tick performs getDistance/isBottom work; the
            // engine owns the block update and drop/fall behaviour.
            world.scaffolding_due.push(p);
            continue;
        }
        if crate::speleothem::is_speleothem(name) {
            world.speleothem_due.push(p);
            continue;
        }
        if crate::cauldron::is_cauldron(name) {
            world.cauldron_due.push(p);
            continue;
        }
        if !is_diode_name(name) {
            continue;
        }
        if name == "minecraft:repeater" && prop_true(table, state, "locked") {
            continue;
        }
        let on = prop_true(table, state, "powered");
        let should = should_turn_on(world, table, p, state);
        if on && !should {
            if let Some(next) = table.state_with(state, &[("powered", "false")]) {
                if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                    fired.push(p);
                    world.comparator_outputs.remove(&p);
                }
            }
        } else if !on {
            if let Some(next) = table.state_with(state, &[("powered", "true")]) {
                if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                    fired.push(p);
                    if name == "minecraft:comparator" {
                        let strength = comparator_strength(world, table, p, next);
                        if strength > 0 {
                            world.comparator_outputs.insert(p, strength);
                        } else {
                            world.comparator_outputs.remove(&p);
                        }
                    }
                    if !should {
                        schedule(world, p, diode_delay(table, state));
                    }
                }
            }
        } else if name == "minecraft:comparator" {
            let strength = comparator_strength(world, table, p, state);
            let stored = world.comparator_outputs.get(&p).copied().unwrap_or(0);
            if strength != stored {
                if strength > 0 {
                    world.comparator_outputs.insert(p, strength);
                } else {
                    world.comparator_outputs.remove(&p);
                }
                fired.push(p);
            }
        }
    }
    let mut seed_positions: Vec<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    seed_positions.extend(tripwire_seeds.iter().copied());
    for &p in &fired {
        seed_positions.push(p);
        for d in DIRECTIONS {
            seed_positions.push([p[0] + d[0], p[1] + d[1], p[2] + d[2]]);
        }
    }
    seed_positions.sort_unstable();
    seed_positions.dedup();
    {
        // 26.4 ScaffoldingBlock.updateShape schedules a 1-tick tick whenever a
        // neighbour changes, so refresh nearby scaffolding on any seed.
        let mut scaffolding_candidates = Vec::new();
        for &p in &seed_positions {
            if table.block_name(world.block_state(p[0], p[1], p[2])) == Some("minecraft:scaffolding") {
                scaffolding_candidates.push(p);
            }
            for d in DIRECTIONS {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if table.block_name(world.block_state(q[0], q[1], q[2])) == Some("minecraft:scaffolding") {
                    scaffolding_candidates.push(q);
                }
            }
        }
        for q in scaffolding_candidates {
            schedule(world, q, 1);
        }
    }
    if seed_positions.is_empty() {
        return changes;
    }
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
                    best = best.max(emitted_now(world, table, q, [-d[0], -d[1], -d[2]]));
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
    let mut wire_positions: Vec<[i32; 3]> = wires.iter().copied().collect();
    wire_positions.sort_unstable();
    for p in &wire_positions {
        let current = world.block_state(p[0], p[1], p[2]);
        let mut props: Vec<(String, String)> = Vec::with_capacity(5);
        for (dir, d) in SIDES {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            let s = world.block_state(q[0], q[1], q[2]);
            let connect = wire_connects_to(table, s, d);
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
    let mut diodes: Vec<[i32; 3]> = consumers.iter().copied().collect();
    diodes.sort_unstable();
    diodes.dedup();
    // A torch reacts to power reaching its support block, so check torches in
    // the consumer set plus torches attached to any consumer (for example a
    // lever next to a stone block with a torch on top).
    let mut torch_positions: Vec<[i32; 3]> = Vec::new();
    for &c in &consumers {
        if is_redstone_torch(table.block_name(world.block_state(c[0], c[1], c[2])).unwrap_or("")) {
            torch_positions.push(c);
        }
        for d in DIRECTIONS {
            let q = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            if is_redstone_torch(table.block_name(world.block_state(q[0], q[1], q[2])).unwrap_or("")) {
                torch_positions.push(q);
            }
        }
    }
    torch_positions.sort_unstable();
    torch_positions.dedup();
    for &p in &torch_positions {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !is_redstone_torch(name) {
            continue;
        }
        let powered = torch_neighbor_signal(world, table, p, state, Some(&power));
        if prop_true(table, state, "lit") == powered {
            schedule(world, p, 2);
        }
    }
    for p in diodes {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !is_diode_name(name) {
            continue;
        }
        if name == "minecraft:repeater" {
            let locked = side_signal(world, table, p, state, true) > 0;
            if locked != prop_true(table, state, "locked") {
                if let Some(next) = table.state_with(state, &[("locked", if locked { "true" } else { "false" })]) {
                    if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                        changes.push((p[0], p[1], p[2], next));
                    }
                }
            }
        }
        let state = world.block_state(p[0], p[1], p[2]);
        if !is_diode_name(table.block_name(state).unwrap_or("")) {
            continue;
        }
        if name == "minecraft:repeater" && prop_true(table, state, "locked") {
            continue;
        }
        let on = prop_true(table, state, "powered");
        let should = should_turn_on(world, table, p, state);
        if on != should {
            schedule(world, p, diode_delay(table, state));
        } else if name == "minecraft:comparator" && on {
            let strength = comparator_strength(world, table, p, state);
            let stored = world.comparator_outputs.get(&p).copied().unwrap_or(0);
            if strength != stored {
                schedule(world, p, diode_delay(table, state));
            }
        }
    }
    // Pistons follow adjacent power (any neighbour except the one they face) and
    // move their block chain immediately.
    let piston_powered = |world: &World, pos: [i32; 3], state: u32| -> bool {
        let f = facing_vec(table, state);
        DIRECTIONS.iter().filter(|d| **d != f).any(|d| {
            let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            let s = world.block_state(q[0], q[1], q[2]);
            if is_wire(s, table) {
                power.get(&q).copied().unwrap_or_else(|| prop_i32(table, s, "power")) > 0
            } else {
                emitted_now(world, table, q, [-d[0], -d[1], -d[2]]) > 0
            }
        })
    };
    let mut piston_positions: Vec<[i32; 3]> = consumers.iter().copied().collect();
    piston_positions.sort_unstable();
    piston_positions.dedup();
    let mut piston_changed: Vec<[i32; 3]> = Vec::new();
    let mut copper_changed: Vec<[i32; 3]> = Vec::new();
    for p in piston_positions {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !piston::is_piston_name(name) {
            continue;
        }
        let powered = piston_powered(world, p, state);
        for (x, y, z, s) in piston::update(world, table, p, powered) {
            piston_changed.push([x, y, z]);
            changes.push((x, y, z, s));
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
                power.get(&q).copied().unwrap_or_else(|| prop_i32(table, s, "power")) > 0
            } else {
                emitted_now(world, table, q, [-d[0], -d[1], -d[2]]) > 0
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
    // Dispensers and droppers trigger on the rising edge of adjacent power
    // (the block itself or the block above it) and fire four ticks later.
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !is_dispenser_name(name) {
            world.dispenser_powered.remove(&p);
            continue;
        }
        let above = [p[0], p[1] + 1, p[2]];
        let powered = signal(world, p) || signal(world, above);
        let was = world.dispenser_powered.contains(&p);
        if powered && !was {
            world.dispenser_powered.insert(p);
            schedule(world, p, 4);
        } else if !powered && was {
            world.dispenser_powered.remove(&p);
        }
    }
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:crafter") {
            continue;
        }
        let powered = signal(world, p);
        let triggered = prop_true(table, state, "triggered");
        if powered && !triggered {
            if let Some(next) = table.state_with(state, &[("triggered", "true")]) {
                if world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                }
            }
            schedule(world, p, 4);
        } else if !powered && triggered {
            if let Some(next) = table.state_with(state, &[("triggered", "false"), ("crafting", "false")]) {
                if world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                }
            }
            world.crafter_crafting_until.remove(&p);
        }
    }
    // Hoppers are disabled while any neighbour provides power (the block
    // itself or a neighbour, including the block below/above, per
    // hasNeighborSignal). Their FACING/ENABLED blockstate updates mirror
    // HopperBlock.checkPoweredState.
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:hopper") {
            continue;
        }
        let enabled = !signal(world, p);
        if prop_true(table, state, "enabled") != enabled {
            let desired = if enabled { "true" } else { "false" };
            if let Some(next) = table.state_with(state, &[("enabled", desired)]) {
                if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                }
            }
        }
    }
    // Note blocks trigger once on the rising edge of adjacent power; the engine
    // plays their out-of-band instrument/note when it drains `note_fired`.
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:note_block") {
            world.note_powered.remove(&p);
            continue;
        }
        let powered = signal(world, p);
        let was = world.note_powered.contains(&p);
        if powered && !was {
            world.note_powered.insert(p);
            world.note_fired.push(p);
        } else if !powered && was {
            world.note_powered.remove(&p);
        }
    }
    // Bells ring on the rising edge of adjacent power; their blockstate is
    // updated immediately and the engine plays the sound/animation when it
    // drains `bell_ring`.
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        if table.block_name(state) != Some("minecraft:bell") {
            continue;
        }
        let powered = signal(world, p);
        let was = prop_true(table, state, "powered");
        if powered != was {
            if powered {
                world.bell_ring.push((p, None));
            }
            let desired = if powered { "true" } else { "false" };
            if let Some(next) = table.state_with(state, &[("powered", desired)]) {
                if world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                }
            }
        }
    }
    // Copper bulbs toggle their lit state whenever their powered state changes;
    // the engine plays the recorded turn-on/turn-off sound when it drains
    // `copper_bulb_sounds`.
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !crate::copper::is_copper_bulb(name) {
            continue;
        }
        let powered = signal(world, p);
        let was = prop_true(table, state, "powered");
        if powered == was {
            continue;
        }
        let mut next = state;
        let mut lit_flip = None;
        if !was {
            let lit = !prop_true(table, state, "lit");
            let desired = if lit { "true" } else { "false" };
            if let Some(s) = table.state_with(next, &[("lit", desired)]) {
                next = s;
                lit_flip = Some(lit);
            } else {
                continue;
            }
        }
        let desired = if powered { "true" } else { "false" };
        if let Some(s) = table.state_with(next, &[("powered", desired)]) {
            if world.set_block_state(p[0], p[1], p[2], s) {
                if let Some(lit) = lit_flip {
                    world.copper_bulb_sounds.push((p, lit));
                }
                copper_changed.push(p);
                changes.push((p[0], p[1], p[2], s));
            }
        }
    }
    for &p in &consumers {
        let current = world.block_state(p[0], p[1], p[2]);
        if table.block_name(current) != Some("minecraft:redstone_lamp") {
            continue;
        }
        let powered = signal(world, p);
        let desired = if powered { "true" } else { "false" };
        if prop_true(table, current, "lit") != powered {
            if let Some(state) = table.state_with(current, &[("lit", desired)]) {
                if world.set_block_state(p[0], p[1], p[2], state) {
                    changes.push((p[0], p[1], p[2], state));
                }
            }
        }
    }
    // 26.4 AbstractSkullBlock.neighborChanged: mirror adjacent power into
    // POWERED (the dragon head / piglin head animation flag).
    for &p in &consumers {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !crate::skulls::is_skull(name) {
            continue;
        }
        let powered = signal(world, p);
        if powered != prop_true(table, state, "powered") {
            if let Some(next) = crate::skulls::state_with_powered(table, state, powered) {
                if world.set_block_state(p[0], p[1], p[2], next) {
                    changes.push((p[0], p[1], p[2], next));
                }
            }
        }
    }
    let mut shelf_positions: Vec<[i32; 3]> = consumers.iter().copied().collect();
    shelf_positions.sort_unstable();
    shelf_positions.dedup();
    for p in shelf_positions {
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !crate::shelf::is_wooden_shelf(name) {
            continue;
        }
        let powered = signal(world, p);
        if powered == prop_true(table, state, "powered") {
            continue;
        }
        let Some(mut next) = table.state_with(state, &[("powered", if powered { "true" } else { "false" })]) else { continue; };
        if !powered {
            if let Some(unconnected) = table.state_with(next, &[("side_chain", "unconnected")]) {
                next = unconnected;
            }
        }
        if next != state && world.set_block_state(p[0], p[1], p[2], next) {
            changes.push((p[0], p[1], p[2], next));
            world.shelf_sounds.push((p, powered));
            let mut extra = Vec::new();
            if powered {
                crate::shelf::power_up(world, table, p, next, state, &mut extra);
            } else {
                crate::shelf::power_down(world, table, p, next, &mut extra);
            }
            changes.extend(extra);
        }
    }
    // Observers schedule a two-tick pulse when the block on their facing side
    // changes. `changes` already holds every block state written by this update,
    // and `seeds` are the caller's changed positions.
    let mut touched: HashSet<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    for &(x, y, z, _) in &changes {
        touched.insert([x, y, z]);
    }
    let mut touched_positions: Vec<[i32; 3]> = touched.into_iter().collect();
    touched_positions.sort_unstable();
    for c in touched_positions {
        for d in DIRECTIONS {
            let o = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            let s = world.block_state(o[0], o[1], o[2]);
            let Some(on) = table.block_name(s) else { continue; };
            if !is_observer_name(on) {
                continue;
            }
            let f = facing_vec(table, s);
            if f[0] == -d[0] && f[1] == -d[1] && f[2] == -d[2] && !prop_true(table, s, "powered") {
                schedule(world, o, 2);
            }
        }
    }
    if depth < 2 && (!piston_changed.is_empty() || !copper_changed.is_empty()) {
        piston_changed.extend(copper_changed);
        piston_changed.sort_unstable();
        piston_changed.dedup();
        let extra: Vec<(i32, i32, i32)> = piston_changed.iter().map(|p| (p[0], p[1], p[2])).collect();
        changes.extend(update_inner(world, table, &extra, depth + 1));
    }
    changes
}
