//! Single-player cake (26.4 `CakeBlock`).
//!
//! A cake has `bites` 0..=6. Right-clicking without a candle eats one slice:
//! two hunger points, advancing `bites` by one; eating at `bites == 6` removes
//! the block. A cake needs solid support below (it turns into air when the
//! block below stops being solid) and a comparator reads `(7 - bites) * 2`.

use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const MAX_BITES: i32 = 6;

pub fn is_cake(name: &str) -> bool {
    name == "minecraft:cake"
}

/// Current `bites` value of a cake state (0..=6).
pub fn bites(table: &BlockStateTable, state: u32) -> Option<i32> {
    if table.block_name(state) != Some("minecraft:cake") {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let bites = props.get("bites").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    Some(bites.clamp(0, MAX_BITES))
}

/// Cake state with the given `bites` value (clamped to 0..=6).
pub fn state_with_bites(table: &BlockStateTable, state: u32, bites: i32) -> Option<u32> {
    let text = bites.clamp(0, MAX_BITES).to_string();
    table.state_with(state, &[("bites", text.as_str())])
}

/// Comparator analog output: `(7 - bites) * 2`, clamped to 0..=15.
pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    match bites(table, state) {
        Some(bites) => ((7 - bites) * 2).clamp(0, 15),
        None => 0,
    }
}

/// `CakeBlock.canSurvive`: the block below must be solid.
pub fn support_ok(solids: &[bool], below_state: u32) -> bool {
    solids.get(below_state as usize).copied().unwrap_or(false)
}

/// Result of eating one slice.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CakeEat {
    /// New hunger value (capped at 20).
    pub food: i32,
    pub saturation: f32,
    /// `Some(next_bites)` to update the block, `None` when the last slice removes it.
    pub bites: Option<i32>,
}

/// `Player.canEat(false)` with the local hunger approximation (no saturation).
pub fn can_eat(food: i32, creative: bool) -> bool {
    creative || food < 20
}

/// One slice of cake: `FoodData.eat(2, 0.1f)` and the bite/remove transition.
/// Returns `None` when the player cannot eat (vanilla PASS).
pub fn eat_result(bites: i32, food: i32, saturation: f32, creative: bool) -> Option<CakeEat> {
    if !can_eat(food, creative) {
        return None;
    }
    let food = (food + 2).min(20);
    let saturation = (saturation + 0.4).min(food as f32).max(0.0);
    if bites < MAX_BITES {
        Some(CakeEat { food, saturation, bites: Some((bites + 1).clamp(0, MAX_BITES)) })
    } else {
        Some(CakeEat { food, saturation, bites: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cake_states_and_analog_signal_follow_26_4() {
        let table = BlockStateTable::load();
        let mut state = table.find_state("minecraft:cake", &[]).expect("cake state");
        assert_eq!(bites(&table, state), Some(0));
        assert_eq!(analog_signal(&table, state), 14);
        for expected in 1..=MAX_BITES {
            state = state_with_bites(&table, state, expected).expect("bites state");
            assert_eq!(bites(&table, state), Some(expected));
            assert_eq!(analog_signal(&table, state), (7 - expected) * 2);
        }
        assert_eq!(state_with_bites(&table, state, 99).and_then(|s| bites(&table, s)), Some(MAX_BITES));
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        assert_eq!(bites(&table, stone), None);
        assert_eq!(analog_signal(&table, stone), 0);
        assert!(is_cake("minecraft:cake"));
        assert!(!is_cake("minecraft:candle_cake"));
    }

    #[test]
    fn cake_eating_advances_bites_and_last_slice_removes_the_block() {
        assert!(!can_eat(20, false));
        assert!(can_eat(20, true));
        assert!(can_eat(19, false));
        assert_eq!(eat_result(0, 20, 5.0, false), None);
        let mut bites = 0;
        let mut food = 14;
        let mut saturation = 0.0f32;
        while let Some(result) = eat_result(bites, food, saturation, false) {
            food = result.food;
            saturation = result.saturation;
            match result.bites {
                Some(next) => {
                    assert_eq!(next, bites + 1);
                    bites = next;
                }
                None => {
                    assert_eq!(bites, MAX_BITES);
                    assert_eq!(food, 20);
                    break;
                }
            }
        }
        assert_eq!(food, 20);
        // Seven slices: bites 0 -> 6 then the block is removed.
        assert_eq!(eat_result(6, 18, 0.0, false), Some(CakeEat { food: 20, saturation: 0.4, bites: None }));
        let capped = eat_result(0, 19, 5.0, false).unwrap();
        assert_eq!((capped.food, capped.saturation), (20, 5.4));
        let creative = eat_result(0, 20, 5.0, true).unwrap();
        assert_eq!((creative.food, creative.saturation), (20, 5.4));
        let high = eat_result(0, 19, 19.9, false).unwrap();
        assert_eq!(high.saturation, 20.0);
        let low = eat_result(0, 1, 0.0, false).unwrap();
        assert_eq!((low.food, low.saturation), (3, 0.4));
    }

    #[test]
    fn cake_support_requires_a_solid_block_below() {
        let table = BlockStateTable::load();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let air = table.find_state("minecraft:air", &[]).unwrap_or(0);
        let mut solids = vec![false; table.len()];
        solids[stone as usize] = true;
        assert!(support_ok(&solids, stone));
        assert!(!support_ok(&solids, air));
        assert!(!support_ok(&solids, u32::MAX));
    }
}
