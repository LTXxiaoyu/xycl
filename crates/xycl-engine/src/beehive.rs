//! Single-player beehives and bee nests (26.4 `BeehiveBlock`).
//!
//! The block has `facing` (default north) and `honey_level` 0..=5. A comparator
//! reads `honey_level`. At level 5, shears harvest three honeycombs (and lose one
//! durability) or a glass bottle is filled into a honey bottle; either harvest
//! resets the honey level to zero. Bees themselves are not simulated, so the
//! level never rises on its own. `beehive` always drops itself, while `bee_nest`
//! only drops itself with Silk Touch.

use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const MAX_HONEY_LEVEL: i32 = 5;
pub const HONEYCOMB_PER_SHEAR: i32 = 3;

pub fn is_beehive(name: &str) -> bool {
    matches!(name, "minecraft:beehive" | "minecraft:bee_nest")
}

pub fn is_bee_nest(name: &str) -> bool {
    name == "minecraft:bee_nest"
}

/// Current `honey_level` of a beehive/bee_nest state (0..=5).
pub fn honey_level(table: &BlockStateTable, state: u32) -> Option<i32> {
    if !is_beehive(table.block_name(state)?) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let level = props.get("honey_level").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    Some(level.clamp(0, MAX_HONEY_LEVEL))
}

/// State with the given `honey_level` (clamped to 0..=5), preserving `facing`.
pub fn state_with_level(table: &BlockStateTable, state: u32, level: i32) -> Option<u32> {
    if !is_beehive(table.block_name(state)?) {
        return None;
    }
    let text = level.clamp(0, MAX_HONEY_LEVEL).to_string();
    table.state_with(state, &[("honey_level", text.as_str())])
}

/// 26.4 `BeehiveBlock.getAnalogOutputSignal`: the comparator reads `honey_level`.
pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    honey_level(table, state).unwrap_or(0).clamp(0, 15)
}

/// 26.4 `BeehiveBlock.getStateForPlacement`: `facing` is the opposite of the
/// player's horizontal look direction (engine yaw 0 looks south, so north).
pub fn placement_state(table: &BlockStateTable, block: &str, yaw_degrees: f32) -> Option<u32> {
    if !is_beehive(block) {
        return None;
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
    table.find_state(block, &[("facing", facing), ("honey_level", "0")])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Harvest {
    Shears,
    Bottle,
}

/// 26.4 `BeehiveBlock.useItemOn`: only a full hive (level 5) can be harvested,
/// with shears (honeycomb) or a glass bottle (honey bottle). Other items PASS.
pub fn harvest_kind(level: i32, held_item: Option<&str>) -> Option<Harvest> {
    if level < MAX_HONEY_LEVEL {
        return None;
    }
    match held_item {
        Some("minecraft:shears") => Some(Harvest::Shears),
        Some("minecraft:glass_bottle") => Some(Harvest::Bottle),
        _ => None,
    }
}

/// 26.4 loot tables: `beehive` always drops itself; `bee_nest` only with Silk Touch.
pub fn block_drops(name: &str, silk_touch: bool) -> bool {
    name == "minecraft:beehive" || (is_bee_nest(name) && silk_touch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beehive_states_placement_and_signal_follow_26_4() {
        let table = BlockStateTable::load();
        let north = placement_state(&table, "minecraft:beehive", 0.0).expect("north state");
        let props = parse_props(table.variant_key(north));
        assert_eq!(props.get("facing"), Some(&"north"));
        assert_eq!(props.get("honey_level"), Some(&"0"));
        assert_eq!(honey_level(&table, north), Some(0));
        assert_eq!(analog_signal(&table, north), 0);
        for (yaw, facing) in [(90.0, "east"), (180.0, "south"), (-90.0, "west")] {
            let state = placement_state(&table, "minecraft:bee_nest", yaw).expect("state");
            assert_eq!(parse_props(table.variant_key(state)).get("facing").copied(), Some(facing));
        }
        let mut state = north;
        for level in 1..=MAX_HONEY_LEVEL {
            state = state_with_level(&table, state, level).expect("level state");
            assert_eq!(honey_level(&table, state), Some(level));
            assert_eq!(analog_signal(&table, state), level);
            assert_eq!(parse_props(table.variant_key(state)).get("facing").copied(), Some("north"));
        }
        assert_eq!(state_with_level(&table, state, 99).and_then(|s| honey_level(&table, s)), Some(MAX_HONEY_LEVEL));
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        assert_eq!(honey_level(&table, stone), None);
        assert_eq!(analog_signal(&table, stone), 0);
        assert!(placement_state(&table, "minecraft:stone", 0.0).is_none());
    }

    #[test]
    fn harvest_rules_shears_and_bottle_only_at_honey_level_five() {
        assert_eq!(harvest_kind(4, Some("minecraft:shears")), None);
        assert_eq!(harvest_kind(4, Some("minecraft:glass_bottle")), None);
        assert_eq!(harvest_kind(5, Some("minecraft:shears")), Some(Harvest::Shears));
        assert_eq!(harvest_kind(5, Some("minecraft:glass_bottle")), Some(Harvest::Bottle));
        assert_eq!(harvest_kind(5, None), None);
        assert_eq!(harvest_kind(5, Some("minecraft:bucket")), None);
        assert_eq!(HONEYCOMB_PER_SHEAR, 3);
    }

    #[test]
    fn break_drops_follow_silk_touch_rules() {
        assert!(block_drops("minecraft:beehive", false));
        assert!(block_drops("minecraft:beehive", true));
        assert!(!block_drops("minecraft:bee_nest", false));
        assert!(block_drops("minecraft:bee_nest", true));
        assert!(!block_drops("minecraft:stone", true));
        assert!(is_beehive("minecraft:bee_nest") && is_beehive("minecraft:beehive"));
        assert!(is_bee_nest("minecraft:bee_nest") && !is_bee_nest("minecraft:beehive"));
    }
}
