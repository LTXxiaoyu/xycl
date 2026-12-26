//! Single-player hand-openable doors, trapdoors and fence gates.
//!
//! Mirrors the 26.4 interactions: wooden and copper doors/trapdoors and all
//! fence gates toggle their `open` state when used by hand, iron doors and
//! trapdoors ignore the hand, and toggling one half of a door copies the
//! `open` state to the matching half (DoorBlock.updateShape). Powering these
//! blocks from redstone is handled by the redstone module; fence gate facing
//! adjustment and sound pitch are not simulated here.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

/// Result of a hand interaction with an openable block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toggled {
    pub open: bool,
    /// Every block position whose state changed (a door changes both halves).
    pub changed: Vec<[i32; 3]>,
}

fn prop_true(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn is_hand_door(name: &str) -> bool {
    name.ends_with("_door") && name != "minecraft:iron_door"
}

fn is_hand_trapdoor(name: &str) -> bool {
    name.ends_with("_trapdoor") && name != "minecraft:iron_trapdoor"
}

fn is_fence_gate(name: &str) -> bool {
    name.ends_with("_fence_gate")
}

/// Whether a use-click by hand toggles this block. Iron doors and iron
/// trapdoors can only be opened by redstone, so they are not openable here.
pub fn is_openable(name: &str) -> bool {
    is_hand_door(name) || is_hand_trapdoor(name) || is_fence_gate(name)
}

/// For a door block item state, returns the lower and upper states to place.
/// The engine only derives the first variant of a block item, so doors need
/// both halves created explicitly; None for non-door or unknown states.
pub fn door_placement(table: &BlockStateTable, state: u32) -> Option<(u32, u32)> {
    let name = table.block_name(state)?;
    if !name.ends_with("_door") {
        return None;
    }
    let lower = table.state_with(state, &[("half", "lower"), ("open", "false")]).unwrap_or(state);
    let upper = table.state_with(lower, &[("half", "upper")])?;
    Some((lower, upper))
}

/// Toggle the open state of the door, trapdoor or fence gate at `pos`.
/// Returns `None` for other blocks or when the world write fails.
pub fn toggle(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<Toggled> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?;
    if !is_openable(name) {
        return None;
    }
    let open = !prop_true(table, state, "open");
    let value = if open { "true" } else { "false" };
    let next = table.state_with(state, &[("open", value)])?;
    if !world.set_block_state(pos[0], pos[1], pos[2], next) {
        return None;
    }
    let mut changed = vec![pos];
    if is_hand_door(name) {
        // DoorBlock.updateShape only copies OPEN from the other half when that
        // half is the same door block; different blocks are not synchronized.
        let half = parse_props(table.variant_key(state));
        let other_y = if half.get("half").copied() == Some("upper") { pos[1] - 1 } else { pos[1] + 1 };
        let other = world.block_state(pos[0], other_y, pos[2]);
        if table.block_name(other) == Some(name) {
            if let Some(other_next) = table.state_with(other, &[("open", value)]) {
                if world.set_block_state(pos[0], other_y, pos[2], other_next) {
                    changed.push([pos[0], other_y, pos[2]]);
                }
            }
        }
    }
    Some(Toggled { open, changed })
}

/// Sound event id played when `name` opens or closes, matching the 26.4
/// block set sounds (wooden, cherry/nether/bamboo wood, copper, and the
/// default fence gate set).
pub fn sound_event(name: &str, open: bool) -> String {
    let action = if open { "open" } else { "close" };
    if is_fence_gate(name) {
        let family = if name.contains("cherry") {
            Some("cherry_wood")
        } else if name.contains("crimson") || name.contains("warped") {
            Some("nether_wood")
        } else if name.contains("bamboo") {
            Some("bamboo_wood")
        } else {
            None
        };
        return match family {
            Some(family) => format!("minecraft:block.{family}_fence_gate.{action}"),
            None => format!("minecraft:block.fence_gate.{action}"),
        };
    }
    let kind = if is_hand_trapdoor(name) || name == "minecraft:iron_trapdoor" { "trapdoor" } else { "door" };
    let set = if name.contains("copper") {
        "copper"
    } else if name.contains("cherry") {
        "cherry_wood"
    } else if name.contains("crimson") || name.contains("warped") {
        "nether_wood"
    } else if name.contains("bamboo") {
        "bamboo_wood"
    } else if name == "minecraft:iron_door" || name == "minecraft:iron_trapdoor" {
        "iron"
    } else {
        "wooden"
    };
    format!("minecraft:block.{set}_{kind}.{action}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::default();
        let sections = (0..24)
            .map(|_| xycl_game::world::ChunkSection {
                non_empty_blocks: 0,
                fluid_count: 0,
                states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
                biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
            })
            .collect();
        world.insert_chunk(xycl_game::world::Chunk {
            x: 0,
            z: 0,
            heightmaps: std::collections::HashMap::new(),
            sections,
            block_entities: Vec::new(),
            light: None,
            sky_light: vec![None; 24],
            block_light: vec![None; 24],
        });
        world
    }

    fn state(table: &BlockStateTable, block: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(block, props).unwrap_or_else(|| panic!("missing state {block} {props:?}"))
    }

    #[test]
    fn doors_toggle_both_halves_and_iron_stays_closed() {
        let table = BlockStateTable::load();
        let mut world = world();
        let lower = state(&table, "minecraft:oak_door", &[("half", "lower"), ("open", "false")]);
        let upper = state(&table, "minecraft:oak_door", &[("half", "upper"), ("open", "false")]);
        assert!(world.set_block_state(3, 64, 4, lower));
        assert!(world.set_block_state(3, 65, 4, upper));
        let result = toggle(&mut world, &table, [3, 64, 4]).expect("door toggles");
        assert!(result.open);
        assert_eq!(result.changed.len(), 2);
        assert_eq!(world.block_state(3, 64, 4), state(&table, "minecraft:oak_door", &[("half", "lower"), ("open", "true")]));
        assert_eq!(world.block_state(3, 65, 4), state(&table, "minecraft:oak_door", &[("half", "upper"), ("open", "true")]));
        // Clicking the upper half closes both halves again.
        let result = toggle(&mut world, &table, [3, 65, 4]).expect("upper half toggles");
        assert!(!result.open);
        assert_eq!(world.block_state(3, 64, 4), lower);
        assert_eq!(world.block_state(3, 65, 4), upper);

        let iron = state(&table, "minecraft:iron_door", &[("half", "lower"), ("open", "false")]);
        assert!(world.set_block_state(5, 64, 4, iron));
        assert!(!is_openable("minecraft:iron_door"));
        assert!(toggle(&mut world, &table, [5, 64, 4]).is_none());
        assert_eq!(world.block_state(5, 64, 4), iron);
        assert!(is_openable("minecraft:copper_door"));
        assert!(is_openable("minecraft:waxed_exposed_copper_door"));
    }

    #[test]
    fn trapdoors_and_fence_gates_toggle_and_iron_trapdoor_is_locked() {
        let table = BlockStateTable::load();
        let mut world = world();
        let trapdoor = state(&table, "minecraft:spruce_trapdoor", &[("open", "false")]);
        assert!(world.set_block_state(2, 64, 2, trapdoor));
        let result = toggle(&mut world, &table, [2, 64, 2]).expect("trapdoor toggles");
        assert!(result.open);
        assert_eq!(world.block_state(2, 64, 2), state(&table, "minecraft:spruce_trapdoor", &[("open", "true")]));
        assert_eq!(result.changed, vec![[2, 64, 2]]);
        assert!(toggle(&mut world, &table, [2, 64, 2]).map(|t| t.open) == Some(false));
        assert_eq!(world.block_state(2, 64, 2), trapdoor);

        let gate = state(&table, "minecraft:oak_fence_gate", &[("open", "false")]);
        assert!(world.set_block_state(4, 64, 2, gate));
        assert!(toggle(&mut world, &table, [4, 64, 2]).map(|t| t.open) == Some(true));
        assert_eq!(world.block_state(4, 64, 2), state(&table, "minecraft:oak_fence_gate", &[("open", "true")]));

        let iron_trapdoor = state(&table, "minecraft:iron_trapdoor", &[("open", "false")]);
        assert!(world.set_block_state(6, 64, 2, iron_trapdoor));
        assert!(!is_openable("minecraft:iron_trapdoor"));
        assert!(toggle(&mut world, &table, [6, 64, 2]).is_none());
        assert_eq!(world.block_state(6, 64, 2), iron_trapdoor);
    }

    #[test]
    fn door_and_gate_sounds_follow_block_sets() {
        assert_eq!(sound_event("minecraft:oak_door", true), "minecraft:block.wooden_door.open");
        assert_eq!(sound_event("minecraft:cherry_door", false), "minecraft:block.cherry_wood_door.close");
        assert_eq!(sound_event("minecraft:crimson_door", true), "minecraft:block.nether_wood_door.open");
        assert_eq!(sound_event("minecraft:bamboo_door", true), "minecraft:block.bamboo_wood_door.open");
        assert_eq!(sound_event("minecraft:copper_door", false), "minecraft:block.copper_door.close");
        assert_eq!(sound_event("minecraft:oak_trapdoor", true), "minecraft:block.wooden_trapdoor.open");
        assert_eq!(sound_event("minecraft:iron_trapdoor", false), "minecraft:block.iron_trapdoor.close");
        assert_eq!(sound_event("minecraft:oak_fence_gate", true), "minecraft:block.fence_gate.open");
        assert_eq!(sound_event("minecraft:cherry_fence_gate", false), "minecraft:block.cherry_wood_fence_gate.close");
        assert_eq!(sound_event("minecraft:warped_fence_gate", true), "minecraft:block.nether_wood_fence_gate.open");
    }

    #[test]
    fn door_item_states_place_both_halves_with_the_same_facing() {
        let table = BlockStateTable::load();
        let item_state = table.find_state("minecraft:oak_door", &[]).unwrap();
        let (lower, upper) = door_placement(&table, item_state).expect("oak door pair");
        let lower_props = parse_props(table.variant_key(lower));
        let upper_props = parse_props(table.variant_key(upper));
        assert_eq!(lower_props.get("half").copied(), Some("lower"));
        assert_eq!(upper_props.get("half").copied(), Some("upper"));
        assert_eq!(lower_props.get("facing"), upper_props.get("facing"));
        assert_eq!(lower_props.get("hinge"), upper_props.get("hinge"));
        assert_eq!(lower_props.get("open").copied(), Some("false"));
        assert_eq!(upper_props.get("open").copied(), Some("false"));
        assert!(door_placement(&table, table.find_state("minecraft:oak_planks", &[]).unwrap()).is_none());
    }
}
