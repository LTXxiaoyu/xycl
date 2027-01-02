use std::collections::{HashMap, VecDeque};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};
use crate::{LocalSaveStack, LocalStack};

pub const WOODEN_SHELVES: [&str; 13] = [
    "minecraft:acacia_shelf",
    "minecraft:bamboo_shelf",
    "minecraft:birch_shelf",
    "minecraft:cherry_shelf",
    "minecraft:crimson_shelf",
    "minecraft:dark_oak_shelf",
    "minecraft:jungle_shelf",
    "minecraft:mangrove_shelf",
    "minecraft:oak_shelf",
    "minecraft:pale_oak_shelf",
    "minecraft:poplar_shelf",
    "minecraft:spruce_shelf",
    "minecraft:warped_shelf",
];

pub const MAX_CHAIN: i32 = 3;
pub const ACTIVATE: &str = "minecraft:block.shelf.activate";
pub const DEACTIVATE: &str = "minecraft:block.shelf.deactivate";
pub const TAKE_ITEM: &str = "minecraft:block.shelf.take_item";
pub const PLACE_ITEM: &str = "minecraft:block.shelf.place_item";
pub const SINGLE_SWAP: &str = "minecraft:block.shelf.single_swap";
pub const MULTI_SWAP: &str = "minecraft:block.shelf.multi_swap";

pub fn is_wooden_shelf(name: &str) -> bool {
    WOODEN_SHELVES.contains(&name)
}

pub fn facing_of(table: &BlockStateTable, state: u32) -> Option<&'static str> {
    let key = table.variant_key(state);
    let props = parse_props(key);
    match *props.get("facing")? {
        "north" => Some("north"),
        "south" => Some("south"),
        "west" => Some("west"),
        "east" => Some("east"),
        _ => None,
    }
}

pub fn facing_vector(facing: &str) -> Option<[i32; 3]> {
    match facing {
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "west" => Some([-1, 0, 0]),
        "east" => Some([1, 0, 0]),
        _ => None,
    }
}

pub fn clock_wise(vec: [i32; 3]) -> [i32; 3] {
    [-vec[2], 0, vec[0]]
}

pub fn counter_clock_wise(vec: [i32; 3]) -> [i32; 3] {
    [vec[2], 0, -vec[0]]
}

pub fn facing_from_yaw(yaw_degrees: f32) -> &'static str {
    let rad = yaw_degrees.to_radians();
    let forward = [rad.sin(), -rad.cos()];
    if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    }
}

pub fn placement_state(
    table: &BlockStateTable,
    block: &str,
    yaw_degrees: f32,
    powered: bool,
    waterlogged: bool,
) -> Option<u32> {
    table.find_state(
        block,
        &[
            ("facing", facing_from_yaw(yaw_degrees)),
            ("powered", if powered { "true" } else { "false" }),
            ("side_chain", "unconnected"),
            ("waterlogged", if waterlogged { "true" } else { "false" }),
        ],
    )
}

fn section(coordinate: f64, sections: i32) -> i32 {
    let clamped = coordinate.clamp(0.0, 1.0);
    ((clamped * sections as f64).floor() as i32).clamp(0, sections - 1)
}

pub fn hit_slot(table: &BlockStateTable, state: u32, pos: [i32; 3], hit: [f64; 3], face: i32) -> Option<usize> {
    let face_name = match face {
        0 => "down",
        1 => "up",
        2 => "north",
        3 => "south",
        4 => "west",
        5 => "east",
        _ => return None,
    };
    let facing = facing_of(table, state)?;
    if facing != face_name || matches!(face, 0 | 1) {
        return None;
    }
    let rx = (hit[0] - pos[0] as f64).clamp(0.0, 1.0);
    let ry = (hit[1] - pos[1] as f64).clamp(0.0, 1.0);
    let rz = (hit[2] - pos[2] as f64).clamp(0.0, 1.0);
    let (x, y) = match facing {
        "north" => (1.0 - rx, ry),
        "south" => (rx, ry),
        "west" => (rz, ry),
        "east" => (1.0 - rz, ry),
        _ => return None,
    };
    let row = section(1.0 - y, 1);
    let column = section(x, 3);
    Some((column + row * 3) as usize)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Unconnected,
    Right,
    Center,
    Left,
}

impl Part {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "unconnected" => Some(Part::Unconnected),
            "right" => Some(Part::Right),
            "center" => Some(Part::Center),
            "left" => Some(Part::Left),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::Unconnected => "unconnected",
            Part::Right => "right",
            Part::Center => "center",
            Part::Left => "left",
        }
    }

    pub fn is_connected(self) -> bool {
        self != Part::Unconnected
    }

    pub fn is_connection_towards(self, end: Part) -> bool {
        self == Part::Center || self == end
    }

    pub fn is_chain_end(self) -> bool {
        self != Part::Center
    }

    pub fn when_connected_to_right(self) -> Self {
        match self {
            Part::Unconnected | Part::Left => Part::Left,
            Part::Right | Part::Center => Part::Center,
        }
    }

    pub fn when_connected_to_left(self) -> Self {
        match self {
            Part::Unconnected | Part::Right => Part::Right,
            Part::Center | Part::Left => Part::Center,
        }
    }

    pub fn when_disconnected_from_right(self) -> Self {
        match self {
            Part::Unconnected | Part::Left => Part::Unconnected,
            Part::Right | Part::Center => Part::Right,
        }
    }

    pub fn when_disconnected_from_left(self) -> Self {
        match self {
            Part::Unconnected | Part::Right => Part::Unconnected,
            Part::Center | Part::Left => Part::Left,
        }
    }
}

pub fn part_of(table: &BlockStateTable, state: u32) -> Option<Part> {
    let key = table.variant_key(state);
    let props = parse_props(key);
    Part::from_name(props.get("side_chain").copied()?)
}

pub fn powered(table: &BlockStateTable, state: u32) -> bool {
    let key = table.variant_key(state);
    let props = parse_props(key);
    props.get("powered").copied() == Some("true")
}

pub fn waterlogged(table: &BlockStateTable, state: u32) -> bool {
    let key = table.variant_key(state);
    let props = parse_props(key);
    props.get("waterlogged").copied() == Some("true")
}

pub fn is_connectable(table: &BlockStateTable, state: u32) -> bool {
    table.block_name(state).map(is_wooden_shelf).unwrap_or(false) && powered(table, state)
}

fn neighbor_part(world: &World, table: &BlockStateTable, pos: [i32; 3], facing: &str) -> Option<Part> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if !is_connectable(table, state) {
        return None;
    }
    if facing_of(table, state) != Some(facing) {
        return None;
    }
    part_of(table, state)
}

pub fn connected(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if !is_connectable(table, state) {
        return Vec::new();
    }
    let Some(facing) = facing_of(table, state) else { return Vec::new(); };
    let Some(vec) = facing_vector(facing) else { return Vec::new(); };
    let left = clock_wise(vec);
    let right = counter_clock_wise(vec);
    let mut out: VecDeque<[i32; 3]> = VecDeque::new();
    out.push_back(pos);
    for steps in 1..MAX_CHAIN {
        let q = [pos[0] + left[0] * steps, pos[1], pos[2] + left[2] * steps];
        let Some(part) = neighbor_part(world, table, q, facing) else { break; };
        if part.is_connection_towards(Part::Left) {
            out.push_front(q);
        }
        if part.is_chain_end() {
            break;
        }
    }
    for steps in 1..MAX_CHAIN {
        let q = [pos[0] + right[0] * steps, pos[1], pos[2] + right[2] * steps];
        let Some(part) = neighbor_part(world, table, q, facing) else { break; };
        if part.is_connection_towards(Part::Right) {
            out.push_back(q);
        }
        if part.is_chain_end() {
            break;
        }
    }
    out.into_iter().collect()
}

fn set_part(world: &mut World, table: &BlockStateTable, pos: [i32; 3], part: Part, changes: &mut Vec<(i32, i32, i32, u32)>) {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if part_of(table, state) == Some(part) {
        return;
    }
    if let Some(next) = table.state_with(state, &[("side_chain", part.name())]) {
        if next != state && world.set_block_state(pos[0], pos[1], pos[2], next) {
            changes.push((pos[0], pos[1], pos[2], next));
        }
    }
}

pub fn power_down(world: &mut World, table: &BlockStateTable, pos: [i32; 3], facing_state: u32, changes: &mut Vec<(i32, i32, i32, u32)>) {
    let Some(facing) = facing_of(table, facing_state) else { return; };
    let Some(vec) = facing_vector(facing) else { return; };
    let left = clock_wise(vec);
    let right = counter_clock_wise(vec);
    let left_pos = [pos[0] + left[0], pos[1], pos[2] + left[2]];
    let right_pos = [pos[0] + right[0], pos[1], pos[2] + right[2]];
    if let Some(part) = neighbor_part(world, table, left_pos, facing) {
        set_part(world, table, left_pos, part.when_disconnected_from_right(), changes);
    }
    if let Some(part) = neighbor_part(world, table, right_pos, facing) {
        set_part(world, table, right_pos, part.when_disconnected_from_left(), changes);
    }
}

pub fn power_up(world: &mut World, table: &BlockStateTable, pos: [i32; 3], state: u32, old_state: u32, changes: &mut Vec<(i32, i32, i32, u32)>) {
    if !is_connectable(table, state) {
        return;
    }
    let part = part_of(table, state).unwrap_or(Part::Unconnected);
    let old_connected = is_connectable(table, old_state)
        && part_of(table, old_state).map(|p| p.is_connected()).unwrap_or(false);
    if part.is_connected() || old_connected {
        return;
    }
    let Some(facing) = facing_of(table, state) else { return; };
    let Some(vec) = facing_vector(facing) else { return; };
    let left = clock_wise(vec);
    let right = counter_clock_wise(vec);
    let left_pos = [pos[0] + left[0], pos[1], pos[2] + left[2]];
    let right_pos = [pos[0] + right[0], pos[1], pos[2] + right[2]];
    let left_part = neighbor_part(world, table, left_pos, facing);
    let right_part = neighbor_part(world, table, right_pos, facing);
    let left_len = if left_part.is_some() { connected(world, table, left_pos).len() as i32 } else { 0 };
    let right_len = if right_part.is_some() { connected(world, table, right_pos).len() as i32 } else { 0 };
    let mut current = 1;
    let mut new_part = Part::Unconnected;
    if left_len > 0 && current + left_len <= MAX_CHAIN {
        new_part = new_part.when_connected_to_left();
        if let Some(p) = left_part {
            set_part(world, table, left_pos, p.when_connected_to_right(), changes);
        }
        current += left_len;
    }
    if right_len > 0 && current + right_len <= MAX_CHAIN {
        new_part = new_part.when_connected_to_right();
        if let Some(p) = right_part {
            set_part(world, table, right_pos, p.when_connected_to_left(), changes);
        }
    }
    set_part(world, table, pos, new_part, changes);
}

#[derive(Clone, Debug)]
pub struct Shelf {
    pub slots: Vec<Option<LocalStack>>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self { slots: vec![None; 3] }
    }
}

fn occupied(slot: &Option<LocalStack>) -> bool {
    slot.as_ref().map(|s| s.count > 0 && !s.item.is_empty()).unwrap_or(false)
}

impl Shelf {
    pub fn new() -> Self { Self::default() }

    pub fn ensure_len(&mut self) {
        if self.slots.len() < 3 { self.slots.resize(3, None); }
    }

    pub fn has_items(&self) -> bool {
        self.slots.iter().take(3).any(occupied)
    }

    pub fn analog_signal(&self) -> i32 {
        let mut signal = 0;
        for (slot, stack) in self.slots.iter().take(3).enumerate() {
            if occupied(stack) { signal |= 1 << slot; }
        }
        signal
    }

    pub fn slots_from_save(stacks: &[LocalSaveStack]) -> Vec<Option<LocalStack>> {
        let mut slots = vec![None; 3];
        for s in stacks {
            if (0..3).contains(&s.slot) && s.count > 0 && !s.item.is_empty() {
                slots[s.slot as usize] = Some(LocalStack {
                    item: s.item.clone(),
                    state: s.state as u32,
                    count: s.count.clamp(1, i32::MAX as i64) as i32,
                    damage: s.damage.clamp(0, i32::MAX as i64) as i32,
                    components: s.components.clone(),
                });
            }
        }
        slots
    }

    pub fn swap_single(&mut self, slot: usize, held: &mut Option<LocalStack>, creative: bool) -> Option<&'static str> {
        self.ensure_len();
        if slot >= 3 { return None; }
        let removed = self.slots[slot].take();
        let held_occupied = occupied(held);
        let placed = held.take().filter(|s| s.count > 0 && !s.item.is_empty());
        self.slots[slot] = placed;
        if removed.is_none() && !held_occupied {
            return None;
        }
        let sound = if removed.is_some() {
            if held_occupied { SINGLE_SWAP } else { TAKE_ITEM }
        } else {
            PLACE_ITEM
        };
        *held = if creative && removed.is_none() {
            self.slots[slot].clone()
        } else {
            removed
        };
        Some(sound)
    }

    pub fn swap_hotbar(slots: &mut [Option<LocalStack>], map: &mut HashMap<[i32; 3], Shelf>, connected: &[[i32; 3]]) -> bool {
        if connected.is_empty() { return false; }
        let count = connected.len() as i32;
        let mut any = false;
        for (index, pos) in connected.iter().enumerate() {
            let mut shelf = map.remove(pos).unwrap_or_default();
            shelf.ensure_len();
            for slot in 0..3 {
                let inv_slot = 9 - (count - index as i32) * 3 + slot as i32;
                if !(0..9).contains(&inv_slot) { continue; }
                let idx = 36 + inv_slot as usize;
                if idx >= slots.len() { continue; }
                let placed = slots[idx].take();
                let removed = shelf.slots[slot].take();
                if placed.is_none() && removed.is_none() { continue; }
                shelf.slots[slot] = placed;
                slots[idx] = removed;
                any = true;
            }
            if shelf.has_items() {
                map.insert(*pos, shelf);
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(item: &str, count: i32) -> LocalStack {
        LocalStack { item: item.to_string(), count, ..Default::default() }
    }

    #[test]
    fn shelf_placement_and_hit_slots_follow_26_4() {
        let table = BlockStateTable::load();
        let state = placement_state(&table, "minecraft:oak_shelf", 90.0, true, true).unwrap();
        let key = table.variant_key(state);
        assert!(key.contains("facing=east"), "{key}");
        assert!(key.contains("powered=true"), "{key}");
        assert!(key.contains("side_chain=unconnected"), "{key}");
        assert!(key.contains("waterlogged=true"), "{key}");
        let pos = [4, 70, 9];
        let north = placement_state(&table, "minecraft:oak_shelf", 0.0, false, false).unwrap();
        assert_eq!(hit_slot(&table, north, pos, [4.1, 70.5, 9.0], 2), Some(2));
        assert_eq!(hit_slot(&table, north, pos, [4.8, 70.5, 9.0], 2), Some(0));
        assert_eq!(hit_slot(&table, north, pos, [4.5, 70.5, 9.0], 2), Some(1));
        assert_eq!(hit_slot(&table, north, pos, [4.5, 71.0, 9.5], 1), None);
        assert_eq!(hit_slot(&table, north, pos, [4.5, 70.5, 9.0], 3), None);
        let west = placement_state(&table, "minecraft:oak_shelf", 180.0, false, false).unwrap();
        assert!(table.variant_key(west).contains("facing=south"));
        assert_eq!(hit_slot(&table, west, pos, [4.8, 70.5, 9.0], 3), Some(2));
    }

    #[test]
    fn shelf_single_swaps_keep_creative_copies() {
        let mut shelf = Shelf::new();
        let mut held = Some(stack("minecraft:oak_planks", 4));
        assert_eq!(shelf.swap_single(1, &mut held, false), Some(PLACE_ITEM));
        assert!(held.is_none());
        assert_eq!(shelf.slots[1].as_ref().unwrap().count, 4);
        let mut held = Some(stack("minecraft:stone", 2));
        assert_eq!(shelf.swap_single(1, &mut held, false), Some(SINGLE_SWAP));
        assert_eq!(held.as_ref().unwrap().item, "minecraft:oak_planks");
        assert_eq!(held.as_ref().unwrap().count, 4);
        assert_eq!(shelf.slots[1].as_ref().unwrap().item, "minecraft:stone");
        let mut held = None;
        assert_eq!(shelf.swap_single(1, &mut held, false), Some(TAKE_ITEM));
        assert_eq!(held.as_ref().unwrap().item, "minecraft:stone");
        held = None;
        assert_eq!(shelf.swap_single(1, &mut held, false), None);
        let mut held = Some(stack("minecraft:dirt", 1));
        assert_eq!(shelf.swap_single(0, &mut held, true), Some(PLACE_ITEM));
        assert_eq!(held.as_ref().unwrap().item, "minecraft:dirt");
        assert_eq!(shelf.slots[0].as_ref().unwrap().item, "minecraft:dirt");
    }

    #[test]
    fn shelf_chain_parts_and_comparator_signals_follow_26_4() {
        let table = BlockStateTable::load();
        let mut shelf = Shelf::new();
        assert_eq!(shelf.analog_signal(), 0);
        shelf.slots[0] = Some(stack("minecraft:stone", 1));
        assert_eq!(shelf.analog_signal(), 1);
        shelf.slots[1] = Some(stack("minecraft:stone", 64));
        shelf.slots[2] = Some(stack("minecraft:oak_planks", 2));
        assert_eq!(shelf.analog_signal(), 7);
        shelf.slots[1] = None;
        assert_eq!(shelf.analog_signal(), 5);
        let left = placement_state(&table, "minecraft:oak_shelf", 0.0, true, false).unwrap();
        assert_eq!(part_of(&table, left), Some(Part::Unconnected));
        let center = table.state_with(left, &[("side_chain", "center")]).unwrap();
        assert_eq!(part_of(&table, center), Some(Part::Center));
        assert!(Part::Unconnected.when_connected_to_right() == Part::Left);
        assert!(Part::Right.when_disconnected_from_left() == Part::Unconnected);
        assert!(Part::Center.when_disconnected_from_right() == Part::Right);
        assert!(Part::Unconnected.when_connected_to_left() == Part::Right);
        assert!(!part_of(&table, left).unwrap().is_connected());
        assert!(part_of(&table, center).unwrap().is_connection_towards(Part::Left));
        assert!(!part_of(&table, center).unwrap().is_chain_end());
    }
}
