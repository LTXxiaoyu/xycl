//! Single-player campfires (campfire / soul campfire).
//!
//! A campfire block only stores `facing` and `lit` in the 26.4 client blockstate
//! table. Food is placed on one of four slots, cooks while the campfire is lit
//! (600 ticks per recipe) and pops out as a dropped item at the block position;
//! an unlit campfire cools each slot by two ticks per tick. Shovels douse a lit
//! campfire and flint and steel / fire charges light it again. Signal fires
//! (hay below), waterlogging, campfire damage to entities and smoke particles
//! are not simulated.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const SLOTS: usize = 4;

pub fn is_campfire(name: &str) -> bool {
    matches!(name, "minecraft:campfire" | "minecraft:soul_campfire")
}

/// Block name of a campfire item.
pub fn block_for_item(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:campfire" => Some("minecraft:campfire"),
        "minecraft:soul_campfire" => Some("minecraft:soul_campfire"),
        _ => None,
    }
}

pub fn is_shovel(item: &str) -> bool {
    item.ends_with("_shovel")
}

pub fn is_lit(table: &BlockStateTable, state: u32) -> bool {
    parse_props(table.variant_key(state)).get("lit").copied() == Some("true")
}

/// Change `lit` on a campfire block state. Returns true when the state changed.
pub fn set_lit(world: &mut World, table: &BlockStateTable, pos: [i32; 3], lit: bool) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return false; };
    if !is_campfire(name) {
        return false;
    }
    let Some(next) = table.state_with(state, &[("lit", if lit { "true" } else { "false" })]) else {
        return false;
    };
    if next != state && world.set_block_state(pos[0], pos[1], pos[2], next) {
        true
    } else {
        false
    }
}

/// Campfire placement state: `facing` is the player's look direction (engine yaw
/// 0 looks south), lit campfires start with `lit=true`.
pub fn placement_state(table: &BlockStateTable, item: &str, yaw_degrees: f32) -> Option<u32> {
    let name = block_for_item(item)?;
    let rad = yaw_degrees.to_radians();
    let forward = [-rad.sin(), rad.cos()];
    let facing = if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    };
    table.find_state(name, &[("facing", facing), ("lit", "true")])
}

/// One campfire tick. Lit campfires advance occupied slots and return the slots
/// that finished cooking; unlit campfires cool every slot by two ticks.
pub fn tick(
    progress: &mut [i32; SLOTS],
    total: &[i32; SLOTS],
    occupied: [bool; SLOTS],
    lit: bool,
) -> Vec<usize> {
    let mut done = Vec::new();
    for slot in 0..SLOTS {
        if lit {
            if !occupied[slot] {
                continue;
            }
            progress[slot] = progress[slot].saturating_add(1);
            if progress[slot] >= total[slot].max(1) {
                done.push(slot);
            }
        } else if progress[slot] > 0 {
            progress[slot] = (progress[slot] - 2).clamp(0, total[slot].max(0));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campfire_blocks_and_shovels_are_recognised() {
        assert!(is_campfire("minecraft:campfire"));
        assert!(is_campfire("minecraft:soul_campfire"));
        assert!(!is_campfire("minecraft:torch"));
        assert_eq!(block_for_item("minecraft:campfire"), Some("minecraft:campfire"));
        assert_eq!(block_for_item("minecraft:soul_campfire"), Some("minecraft:soul_campfire"));
        assert_eq!(block_for_item("minecraft:oak_planks"), None);
        assert!(is_shovel("minecraft:wooden_shovel"));
        assert!(is_shovel("minecraft:netherite_shovel"));
        assert!(!is_shovel("minecraft:iron_pickaxe"));
    }

    #[test]
    fn cooking_advances_only_while_lit_and_cooling_runs_twice_as_fast() {
        let mut progress = [0, 0, 0, 5];
        let total = [3, 3, 3, 3];
        let occupied = [true, true, true, false];
        let done = tick(&mut progress, &total, occupied, true);
        assert!(done.is_empty());
        assert_eq!(progress, [1, 1, 1, 5]);
        tick(&mut progress, &total, occupied, true);
        assert_eq!(progress, [2, 2, 2, 5]);
        let done = tick(&mut progress, &total, occupied, true);
        assert_eq!(done, vec![0, 1, 2]);
        assert_eq!(progress, [3, 3, 3, 5]);
        let long_total = [600; SLOTS];
        let mut cold = [10, 1, 0, 0];
        let done = tick(&mut cold, &long_total, [false; SLOTS], false);
        assert!(done.is_empty());
        assert_eq!(cold, [8, 0, 0, 0]);
        tick(&mut cold, &long_total, [false; SLOTS], false);
        assert_eq!(cold, [6, 0, 0, 0]);
    }

    #[test]
    fn placement_state_uses_look_direction_and_lit_true() {
        let table = BlockStateTable::load();
        let south = placement_state(&table, "minecraft:campfire", 0.0).unwrap();
        assert_eq!(parse_props(table.variant_key(south)).get("facing"), Some(&"south"));
        assert!(is_lit(&table, south));
        let north = placement_state(&table, "minecraft:soul_campfire", 180.0).unwrap();
        assert_eq!(table.block_name(north), Some("minecraft:soul_campfire"));
        assert_eq!(parse_props(table.variant_key(north)).get("facing"), Some(&"north"));
        let west = placement_state(&table, "minecraft:campfire", 90.0).unwrap();
        assert_eq!(parse_props(table.variant_key(west)).get("facing"), Some(&"west"));
        assert!(placement_state(&table, "minecraft:stone", 0.0).is_none());
    }
}