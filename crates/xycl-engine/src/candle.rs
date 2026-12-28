//! Single-player candles and candle cakes (26.4 `CandleBlock`, `CandleCakeBlock`).
//!
//! Candles have `candles` 1..=4, `lit` and `waterlogged`. A candle item placed
//! on the same candle block with fewer than four candles merges in place.
//! Empty-hand clicks extinguish lit candles (and lit candle cakes when the hit
//! is above half the block); flint and steel / fire charges light unlit ones.
//! A candle with zero bites on a cake turns the cake into a candle cake, and
//! eating a candle cake restores `cake[bites=1]` and drops the candle item.
//! Candle cakes always read comparator signal 14 and both blocks need solid
//! support below.

use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const COLOR_PREFIXES: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime",
    "pink", "gray", "light_gray", "cyan", "purple", "blue",
    "brown", "green", "red", "black",
];

fn stripped(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

pub fn is_candle(name: &str) -> bool {
    let base = stripped(name);
    if base == "candle" {
        return true;
    }
    match base.strip_suffix("_candle") {
        Some(prefix) => COLOR_PREFIXES.contains(&prefix),
        None => false,
    }
}

pub fn is_candle_cake(name: &str) -> bool {
    let base = stripped(name);
    if base == "candle_cake" {
        return true;
    }
    match base.strip_suffix("_candle_cake") {
        Some(prefix) => COLOR_PREFIXES.contains(&prefix),
        None => false,
    }
}

/// Candle items use the same names as their placeable blocks.
pub fn is_candle_item(item: &str) -> bool {
    is_candle(item)
}

/// `minecraft:white_candle` -> `minecraft:white_candle_cake`.
pub fn candle_cake_for_candle(block: &str) -> Option<String> {
    if !is_candle(block) {
        return None;
    }
    Some(format!("minecraft:{}_cake", stripped(block)))
}

/// `minecraft:white_candle_cake` -> `minecraft:white_candle`.
pub fn candle_item_for_cake(block: &str) -> Option<String> {
    if !is_candle_cake(block) {
        return None;
    }
    let base = stripped(block).strip_suffix("_cake")?;
    Some(format!("minecraft:{base}"))
}

/// Item dropped when a candle or candle cake is broken.
pub fn drop_item(name: &str) -> Option<String> {
    if is_candle(name) {
        Some(format!("minecraft:{}", stripped(name)))
    } else {
        candle_item_for_cake(name)
    }
}

/// Current `candles` value of a candle state (1..=4).
pub fn candle_count(table: &BlockStateTable, state: u32) -> Option<i32> {
    if !is_candle(table.block_name(state)?) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let count = props.get("candles").and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
    Some(count.clamp(1, 4))
}

/// `lit` of a candle or candle cake state.
pub fn lit(table: &BlockStateTable, state: u32) -> Option<bool> {
    let name = table.block_name(state)?;
    if !is_candle(name) && !is_candle_cake(name) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    Some(props.get("lit").map(|v| *v == "true").unwrap_or(false))
}

/// `waterlogged` of a candle state.
pub fn waterlogged(table: &BlockStateTable, state: u32) -> Option<bool> {
    if !is_candle(table.block_name(state)?) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    Some(props.get("waterlogged").map(|v| *v == "true").unwrap_or(false))
}

/// Candle state with the given properties.
pub fn state_with(table: &BlockStateTable, state: u32, candles: i32, lit: bool, waterlogged: bool) -> Option<u32> {
    if !is_candle(table.block_name(state)?) {
        return None;
    }
    let candles = candles.clamp(1, 4).to_string();
    let lit = if lit { "true" } else { "false" };
    let waterlogged = if waterlogged { "true" } else { "false" };
    table.state_with(state, &[("candles", candles.as_str()), ("lit", lit), ("waterlogged", waterlogged)])
}

/// `CandleBlock.canLight`: unlit and not waterlogged.
pub fn can_light(table: &BlockStateTable, state: u32) -> bool {
    match (is_candle(table.block_name(state).unwrap_or("")), lit(table, state), waterlogged(table, state)) {
        (true, Some(false), Some(false)) => true,
        (false, Some(false), _) if is_candle_cake(table.block_name(state).unwrap_or("")) => true,
        _ => false,
    }
}

/// State after lighting: waterlogged candles cannot be lit.
pub fn light_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    if !can_light(table, state) {
        return None;
    }
    if is_candle(table.block_name(state)?) {
        let candles = candle_count(table, state)?;
        state_with(table, state, candles, true, false)
    } else {
        table.state_with(state, &[("lit", "true")])
    }
}

/// State after extinguishing a lit candle or candle cake.
pub fn extinguish_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    if !lit(table, state)? {
        return None;
    }
    if is_candle(table.block_name(state)?) {
        let candles = candle_count(table, state)?;
        let wl = waterlogged(table, state)?;
        state_with(table, state, candles, false, wl)
    } else {
        table.state_with(state, &[("lit", "false")])
    }
}

/// `CandleBlock.canBeReplaced`: same candle item and fewer than four candles.
pub fn merge_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    let count = candle_count(table, state)?;
    if count >= 4 {
        return None;
    }
    state_with(table, state, count + 1, lit(table, state)?, waterlogged(table, state)?)
}

/// Fresh candle state for a placement (`candles=1`, unlit).
pub fn placement_state(table: &BlockStateTable, item: &str, waterlogged: bool) -> Option<u32> {
    if !is_candle_item(item) {
        return None;
    }
    let wl = if waterlogged { "true" } else { "false" };
    table.find_state(item, &[("candles", "1"), ("lit", "false"), ("waterlogged", wl)])
}

/// `CandleCakeBlock.canSurvive`: solid support below (shared with cakes).
pub fn support_ok(solids: &[bool], below_state: u32) -> bool {
    solids.get(below_state as usize).copied().unwrap_or(false)
}

/// Candle cakes always output comparator signal 14 (`FULL_CAKE_SIGNAL`).
pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    if is_candle_cake(table.block_name(state).unwrap_or("")) {
        14
    } else {
        0
    }
}

/// Item count dropped when broken: candles drop their candle count, cakes one.
pub fn drop_count(table: &BlockStateTable, state: u32) -> Option<i32> {
    let name = table.block_name(state)?;
    if is_candle(name) {
        candle_count(table, state)
    } else if is_candle_cake(name) {
        Some(1)
    } else {
        None
    }
}

/// `CandleCakeBlock.useItemOn`: empty-hand extinguish needs a hit above half.
pub fn cake_hit_extinguish(hit_y_relative: f64) -> bool {
    hit_y_relative > 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candle_states_colors_merging_and_lighting_follow_26_4() {
        let table = BlockStateTable::load();
        let mut blocks = vec!["minecraft:candle".to_string()];
        for prefix in COLOR_PREFIXES {
            blocks.push(format!("minecraft:{prefix}_candle"));
        }
        for block in &blocks {
            assert!(is_candle(block));
            let state = placement_state(&table, block, false).expect("candle state");
            assert_eq!(candle_count(&table, state), Some(1));
            assert_eq!(lit(&table, state), Some(false));
            assert_eq!(waterlogged(&table, state), Some(false));
            assert!(can_light(&table, state));
            assert_eq!(light_state(&table, state), state_with(&table, state, 1, true, false));
            let mut merged = state;
            for expected in 2..=4 {
                merged = merge_state(&table, merged).expect("merge");
                assert_eq!(candle_count(&table, merged), Some(expected));
                assert_eq!(lit(&table, merged), Some(false));
            }
            assert_eq!(merge_state(&table, merged), None);
            let lit_state = state_with(&table, merged, 4, true, false).unwrap();
            assert_eq!(drop_count(&table, lit_state), Some(4));
            assert_eq!(extinguish_state(&table, lit_state), state_with(&table, merged, 4, false, false));
            assert_eq!(extinguish_state(&table, state), None);
            let wet = state_with(&table, state, 3, false, true).unwrap();
            assert!(!can_light(&table, wet));
            assert_eq!(light_state(&table, wet), None);
            assert_eq!(analog_signal(&table, state), 0);
            let cake = candle_cake_for_candle(block).unwrap();
            assert!(is_candle_cake(&cake));
            assert_eq!(candle_item_for_cake(&cake).as_deref(), Some(block.as_str()));
            assert_eq!(drop_item(&cake).as_deref(), Some(block.as_str()));
            let cake_state = table.find_state(&cake, &[("lit", "false")]).expect("cake state");
            assert_eq!(analog_signal(&table, cake_state), 14);
            assert_eq!(drop_count(&table, cake_state), Some(1));
            assert!(can_light(&table, cake_state));
            let lit_cake = light_state(&table, cake_state).unwrap();
            assert_eq!(extinguish_state(&table, lit_cake), Some(cake_state));
            assert!(!is_candle(&cake));
        }
        assert!(!is_candle("minecraft:candle_cake"));
        assert!(is_candle_cake("minecraft:candle_cake"));
        assert_eq!(candle_item_for_cake("minecraft:candle_cake").as_deref(), Some("minecraft:candle"));
        assert_eq!(candle_cake_for_candle("minecraft:white_candle").as_deref(), Some("minecraft:white_candle_cake"));
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let mut solids = vec![false; table.len()];
        assert!(!support_ok(&solids, stone));
        solids[stone as usize] = true;
        assert!(support_ok(&solids, stone));
        assert!(cake_hit_extinguish(0.51));
        assert!(!cake_hit_extinguish(0.5));
    }
}
