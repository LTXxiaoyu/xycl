//! Single-player flower pots (26.4 `FlowerPotBlock`).
//!
//! In 26.4 an empty `minecraft:flower_pot` and 39 separate `potted_*`
//! blocks represent the pot contents in the block state (there is no block
//! entity). Right-clicking an empty pot with a pottable plant consumes one
//! item and swaps the block; right-clicking an occupied pot without a
//! pottable item returns the plant to the player and restores the empty pot.

use xycl_render::blockstate::BlockStateTable;

/// `(content item, potted block)` for the 39 entries of 26.4
/// `FlowerPotBlock.POTTED_BY_CONTENT` (full block ids).
pub const POTTED: [(&str, &str); 39] = [
    ("torchflower", "minecraft:potted_torchflower"),
    ("oak_sapling", "minecraft:potted_oak_sapling"),
    ("spruce_sapling", "minecraft:potted_spruce_sapling"),
    ("birch_sapling", "minecraft:potted_birch_sapling"),
    ("jungle_sapling", "minecraft:potted_jungle_sapling"),
    ("acacia_sapling", "minecraft:potted_acacia_sapling"),
    ("cherry_sapling", "minecraft:potted_cherry_sapling"),
    ("dark_oak_sapling", "minecraft:potted_dark_oak_sapling"),
    ("pale_oak_sapling", "minecraft:potted_pale_oak_sapling"),
    ("poplar_sapling", "minecraft:potted_poplar_sapling"),
    ("mangrove_propagule", "minecraft:potted_mangrove_propagule"),
    ("fern", "minecraft:potted_fern"),
    ("dandelion", "minecraft:potted_dandelion"),
    ("golden_dandelion", "minecraft:potted_golden_dandelion"),
    ("poppy", "minecraft:potted_poppy"),
    ("blue_orchid", "minecraft:potted_blue_orchid"),
    ("allium", "minecraft:potted_allium"),
    ("azure_bluet", "minecraft:potted_azure_bluet"),
    ("red_tulip", "minecraft:potted_red_tulip"),
    ("orange_tulip", "minecraft:potted_orange_tulip"),
    ("white_tulip", "minecraft:potted_white_tulip"),
    ("pink_tulip", "minecraft:potted_pink_tulip"),
    ("oxeye_daisy", "minecraft:potted_oxeye_daisy"),
    ("cornflower", "minecraft:potted_cornflower"),
    ("lily_of_the_valley", "minecraft:potted_lily_of_the_valley"),
    ("wither_rose", "minecraft:potted_wither_rose"),
    ("red_mushroom", "minecraft:potted_red_mushroom"),
    ("brown_mushroom", "minecraft:potted_brown_mushroom"),
    ("dead_bush", "minecraft:potted_dead_bush"),
    ("cactus", "minecraft:potted_cactus"),
    ("bamboo", "minecraft:potted_bamboo"),
    ("crimson_fungus", "minecraft:potted_crimson_fungus"),
    ("warped_fungus", "minecraft:potted_warped_fungus"),
    ("crimson_roots", "minecraft:potted_crimson_roots"),
    ("warped_roots", "minecraft:potted_warped_roots"),
    ("azalea", "minecraft:potted_azalea_bush"),
    ("flowering_azalea", "minecraft:potted_flowering_azalea_bush"),
    ("open_eyeblossom", "minecraft:potted_open_eyeblossom"),
    ("closed_eyeblossom", "minecraft:potted_closed_eyeblossom"),
];

pub fn is_pot(name: &str) -> bool {
    name == "minecraft:flower_pot"
}

pub fn is_potted(name: &str) -> bool {
    POTTED.iter().any(|(_, block)| *block == name)
}

pub fn is_pot_or_potted(name: &str) -> bool {
    is_pot(name) || is_potted(name)
}

/// Potted block for a held content item (`minecraft:poppy` -> `minecraft:potted_poppy`).
pub fn potted_block(item: &str) -> Option<&'static str> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    POTTED.iter().find(|(content, _)| *content == short).map(|(_, block)| *block)
}

/// Content item restored when an occupied pot is emptied.
pub fn content_item(potted: &str) -> Option<String> {
    POTTED.iter()
        .find(|(_, block)| *block == potted)
        .map(|(content, _)| format!("minecraft:{content}"))
}

pub fn potted_state(table: &BlockStateTable, item: &str) -> Option<u32> {
    potted_block(item).and_then(|block| table.find_state(block, &[]))
}

pub fn empty_state(table: &BlockStateTable) -> Option<u32> {
    table.find_state("minecraft:flower_pot", &[])
}

/// Outcome of right-clicking a flower pot block (26.4 `useItemOn` + the
/// `TRY_WITH_EMPTY_HAND` fallback to `useWithoutItem` in `ServerPlayerGameMode`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PotUse {
    /// Put the held pottable plant into an empty pot.
    Insert,
    /// Take the plant out of an occupied pot.
    Empty,
    /// The interaction consumes the click but changes nothing.
    Nothing,
}

pub fn use_result(block: &str, held_item: Option<&str>) -> PotUse {
    let pottable = held_item.map(|item| potted_block(item).is_some()).unwrap_or(false);
    if is_pot(block) {
        if pottable { PotUse::Insert } else { PotUse::Nothing }
    } else if is_potted(block) {
        if pottable { PotUse::Nothing } else { PotUse::Empty }
    } else {
        PotUse::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potted_table_has_39_blocks_present_in_26_4_states() {
        let table = BlockStateTable::load();
        assert_eq!(POTTED.len(), 39);
        let empty = empty_state(&table).expect("flower_pot state");
        assert_eq!(table.block_name(empty), Some("minecraft:flower_pot"));
        for (item, block) in POTTED {
            let held = format!("minecraft:{item}");
            assert_eq!(potted_block(&held), Some(block));
            assert!(is_potted(block), "{block}");
            let state = potted_state(&table, &held).unwrap_or_else(|| panic!("{block} missing"));
            assert_eq!(table.block_name(state), Some(block));
            assert!(table.variant_key(state).is_empty(), "{}", table.variant_key(state));
            assert_eq!(content_item(block), Some(held.clone()));
        }
        assert_eq!(potted_block("minecraft:dirt"), None);
        assert_eq!(content_item("minecraft:flower_pot"), None);
        assert!(is_pot("minecraft:flower_pot"));
        assert!(!is_potted("minecraft:flower_pot"));
        assert!(is_pot_or_potted("minecraft:potted_azalea_bush"));
    }

    #[test]
    fn use_results_follow_flower_pot_interaction_rules() {
        let pot = "minecraft:flower_pot";
        let potted = "minecraft:potted_poppy";
        assert_eq!(use_result(pot, Some("minecraft:poppy")), PotUse::Insert);
        assert_eq!(use_result(pot, Some("minecraft:flowering_azalea")), PotUse::Insert);
        assert_eq!(use_result(pot, Some("minecraft:dirt")), PotUse::Nothing);
        assert_eq!(use_result(pot, None), PotUse::Nothing);
        assert_eq!(use_result(potted, Some("minecraft:poppy")), PotUse::Nothing);
        assert_eq!(use_result(potted, Some("minecraft:dirt")), PotUse::Empty);
        assert_eq!(use_result(potted, None), PotUse::Empty);
        assert_eq!(use_result("minecraft:stone", Some("minecraft:poppy")), PotUse::Nothing);
        assert_eq!(content_item(potted).as_deref(), Some("minecraft:poppy"));
    }
}
