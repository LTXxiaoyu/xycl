//! Single-player cauldron interactions (26.4 `CauldronInteractions`).
//!
//! The blockstate table only carries `level` for water/powder snow cauldrons;
//! buckets, water bottles, glass bottles, banners and dyed shulker boxes follow
//! the vanilla dispatcher rules. Dye removal is not implemented because the
//! engine's local item components do not yet track `dyed_color`. Rain fills an
//! empty cauldron with water and a water cauldron up to level 3 (5% chance per
//! random tick); snow does the same for powder snow (10%).

use crate::LocalStack;
use xycl_game::drops::LocalItemComponents;
use xycl_render::blockstate::{parse_props, BlockStateTable};

/// Resulting change to the held item.
pub enum HeldChange {
    /// Keep the held stack (creative bucket use, or a consumed click with no effect).
    Keep,
    /// Replace the whole held stack with this item (vanilla `createFilledResult` with
    /// `limitCreativeStackSize = true`, survival path).
    Replace(LocalStack),
    /// Decrement the held stack by one; at zero replace it (vanilla
    /// `createFilledResult(..., false)` or `consumeAndReturn`).
    ConsumeOne(LocalStack),
}

pub struct Interaction {
    pub new_state: u32,
    pub held: HeldChange,
    pub sound: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation { Rain, Snow }

pub fn is_cauldron(name: &str) -> bool {
    matches!(name, "minecraft:cauldron" | "minecraft:water_cauldron" | "minecraft:lava_cauldron" | "minecraft:powder_snow_cauldron")
}

fn kind_level(table: &BlockStateTable, state: u32) -> Option<(&'static str, u8)> {
    Some(match table.block_name(state)? {
        "minecraft:cauldron" => ("empty", 0),
        "minecraft:water_cauldron" => ("water", parse_props(table.variant_key(state)).get("level").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 3)),
        "minecraft:lava_cauldron" => ("lava", 3),
        "minecraft:powder_snow_cauldron" => ("powder_snow", parse_props(table.variant_key(state)).get("level").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 3)),
        _ => return None,
    })
}

/// Comparator output of a cauldron: level for water/powder snow, 3 for lava, 0 when empty.
pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    match kind_level(table, state) {
        Some(("water", level)) | Some(("powder_snow", level)) => level as i32,
        Some(("lava", _)) => 3,
        _ => 0,
    }
}

fn state_at(table: &BlockStateTable, kind: &str, level: u8) -> Option<u32> {
    match kind {
        "empty" => table.find_state("minecraft:cauldron", &[]),
        "water" => { let text = level.to_string(); table.find_state("minecraft:water_cauldron", &[("level", text.as_str())]) }
        "lava" => table.find_state("minecraft:lava_cauldron", &[]),
        "powder_snow" => { let text = level.to_string(); table.find_state("minecraft:powder_snow_cauldron", &[("level", text.as_str())]) }
        _ => None,
    }
}

fn lower(table: &BlockStateTable, kind: &str, level: u8) -> Option<u32> {
    if level <= 1 { state_at(table, "empty", 0) } else { state_at(table, kind, level - 1) }
}

fn item_state(table: &BlockStateTable, item: &str) -> u32 {
    table.find_state(item, &[]).unwrap_or(0)
}

fn fresh(table: &BlockStateTable, item: &str, components: LocalItemComponents) -> LocalStack {
    LocalStack { item: item.to_string(), state: item_state(table, item), count: 1, damage: 0, components }
}

fn creative_or_replace(table: &BlockStateTable, creative: bool, item: &str) -> HeldChange {
    if creative { HeldChange::Keep } else { HeldChange::Replace(fresh(table, item, LocalItemComponents::default())) }
}

/// Applies the 26.4 cauldron interaction table to one right-click with `held`.
/// Returns `None` when the vanilla dispatcher would pass/TRY_WITH_EMPTY_HAND.
pub fn interact(
    table: &BlockStateTable,
    state: u32,
    held: Option<&LocalStack>,
    creative: bool,
    above_is_water: bool,
) -> Option<Interaction> {
    let (kind, level) = kind_level(table, state)?;
    let item = held.map(|s| s.item.as_str()).unwrap_or("");
    let empty_bucket = |sound: &'static str, target: &str, target_level: u8, bucket: &str| -> Option<Interaction> {
        Some(Interaction {
            new_state: state_at(table, target, target_level)?,
            held: creative_or_replace(table, creative, bucket),
            sound: Some(sound),
        })
    };
    // Default interactions registered on every dispatcher.
    match item {
        "minecraft:water_bucket" => return empty_bucket("minecraft:item.bucket.empty", "water", 3, "minecraft:bucket"),
        "minecraft:lava_bucket" => {
            if above_is_water {
                return Some(Interaction { new_state: state, held: HeldChange::Keep, sound: None });
            }
            return empty_bucket("minecraft:item.bucket.empty_lava", "lava", 3, "minecraft:bucket");
        }
        "minecraft:powder_snow_bucket" => {
            if above_is_water {
                return Some(Interaction { new_state: state, held: HeldChange::Keep, sound: None });
            }
            return empty_bucket("minecraft:item.bucket.empty_powder_snow", "powder_snow", 3, "minecraft:bucket");
        }
        _ => {}
    }
    match kind {
        "empty" => {
            if item == "minecraft:potion" && held.and_then(|s| s.components.potion.as_deref()) == Some("minecraft:water") {
                return Some(Interaction {
                    new_state: state_at(table, "water", 1)?,
                    held: creative_or_replace(table, creative, "minecraft:glass_bottle"),
                    sound: Some("minecraft:item.bottle.empty"),
                });
            }
            None
        }
        "water" => match item {
            "minecraft:bucket" => {
                if level == 3 {
                    Some(Interaction {
                        new_state: state_at(table, "empty", 0)?,
                        held: creative_or_replace(table, creative, "minecraft:water_bucket"),
                        sound: Some("minecraft:item.bucket.fill"),
                    })
                } else { None }
            }
            "minecraft:glass_bottle" => Some(Interaction {
                new_state: lower(table, kind, level)?,
                held: {
                    let mut stack = fresh(table, "minecraft:potion", LocalItemComponents::default());
                    stack.components.potion = Some("minecraft:water".to_string());
                    if creative { HeldChange::Keep } else { HeldChange::Replace(stack) }
                },
                sound: Some("minecraft:item.bottle.fill"),
            }),
            "minecraft:potion" => {
                if level >= 3 || held.and_then(|s| s.components.potion.as_deref()) != Some("minecraft:water") {
                    return None;
                }
                Some(Interaction {
                    new_state: state_at(table, kind, level + 1)?,
                    held: creative_or_replace(table, creative, "minecraft:glass_bottle"),
                    sound: Some("minecraft:item.bottle.empty"),
                })
            }
            _ if item.ends_with("banner") && item != "minecraft:banner" => {
                let stack = held?;
                if stack.components.banner_patterns.is_empty() { return None; }
                if item == "minecraft:white_banner" && stack.components.banner_patterns.is_empty() { return None; }
                let mut cleaned = stack.clone();
                cleaned.components.banner_patterns.pop();
                cleaned.count = 1;
                let mut new_stack = fresh(table, item, cleaned.components);
                new_stack.damage = stack.damage;
                Some(Interaction {
                    new_state: lower(table, kind, level)?,
                    held: HeldChange::ConsumeOne(new_stack),
                    sound: None,
                })
            }
            _ if item.ends_with("_shulker_box") && item != "minecraft:shulker_box" => {
                let stack = held?;
                let mut new_stack = fresh(table, "minecraft:shulker_box", stack.components.clone());
                new_stack.damage = stack.damage;
                Some(Interaction {
                    new_state: lower(table, kind, level)?,
                    held: HeldChange::ConsumeOne(new_stack),
                    sound: None,
                })
            }
            _ => None,
        },
        "lava" => {
            if item == "minecraft:bucket" {
                Some(Interaction {
                    new_state: state_at(table, "empty", 0)?,
                    held: creative_or_replace(table, creative, "minecraft:lava_bucket"),
                    sound: Some("minecraft:item.bucket.fill_lava"),
                })
            } else {
                None
            }
        }
        "powder_snow" => {
            if item == "minecraft:bucket" && level == 3 {
                Some(Interaction {
                    new_state: state_at(table, "empty", 0)?,
                    held: creative_or_replace(table, creative, "minecraft:powder_snow_bucket"),
                    sound: Some("minecraft:item.bucket.fill_powder_snow"),
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Precipitation fills a cauldron during a random tick. `rng` supplies the
/// vanilla 5% (rain) / 10% (snow) chance check.
pub fn precipitation_tick(
    table: &BlockStateTable,
    state: u32,
    precipitation: Precipitation,
    rng: &mut crate::nature::NatureRng,
) -> Option<u32> {
    let (kind, level) = kind_level(table, state)?;
    let chance = match precipitation { Precipitation::Rain => 50, Precipitation::Snow => 100 };
    if rng.next_u32() % 1000 >= chance { return None; }
    match (kind, precipitation) {
        ("empty", Precipitation::Rain) => state_at(table, "water", 1),
        ("empty", Precipitation::Snow) => state_at(table, "powder_snow", 1),
        ("water", Precipitation::Rain) if level < 3 => state_at(table, kind, level + 1),
        ("powder_snow", Precipitation::Snow) if level < 3 => state_at(table, kind, level + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_table() -> &'static BlockStateTable { BlockStateTable::load() }

    fn stack(table: &BlockStateTable, item: &str, count: i32) -> LocalStack {
        let mut s = fresh(table, item, LocalItemComponents::default());
        s.count = count;
        s
    }

    #[test]
    fn empty_cauldron_takes_water_bottles_and_buckets() {
        let table = test_table();
        let empty = state_at(&table, "empty", 0).unwrap();
        let water_level1 = state_at(&table, "water", 1).unwrap();
        let water_level3 = state_at(&table, "water", 3).unwrap();
        assert!(is_cauldron("minecraft:water_cauldron") && is_cauldron("minecraft:cauldron"));
        assert!(!is_cauldron("minecraft:pickle"));
        let mut potion = stack(&table, "minecraft:potion", 1);
        potion.components.potion = Some("minecraft:water".to_string());
        let result = interact(&table, empty, Some(&potion), false, false).unwrap();
        assert_eq!(result.new_state, water_level1);
        assert_eq!(result.sound, Some("minecraft:item.bottle.empty"));
        match result.held { HeldChange::Replace(s) => assert_eq!(s.item, "minecraft:glass_bottle"), _ => panic!("expected glass bottle") }
        let result = interact(&table, empty, Some(&stack(&table, "minecraft:water_bucket", 1)), false, false).unwrap();
        assert_eq!(result.new_state, water_level3);
        assert_eq!(result.sound, Some("minecraft:item.bucket.empty"));
        match result.held { HeldChange::Replace(s) => assert_eq!(s.item, "minecraft:bucket"), _ => panic!("expected bucket") }
        let result = interact(&table, empty, Some(&stack(&table, "minecraft:water_bucket", 1)), true, false).unwrap();
        assert!(matches!(result.held, HeldChange::Keep));
        let mut bad = stack(&table, "minecraft:potion", 1);
        bad.components.potion = Some("minecraft:strength".to_string());
        assert!(interact(&table, empty, Some(&bad), false, false).is_none());
        let lava = interact(&table, empty, Some(&stack(&table, "minecraft:lava_bucket", 1)), false, true).unwrap();
        assert_eq!(lava.new_state, empty);
        assert!(lava.sound.is_none());
        let lava = interact(&table, empty, Some(&stack(&table, "minecraft:lava_bucket", 1)), false, false).unwrap();
        assert_eq!(table.block_name(lava.new_state), Some("minecraft:lava_cauldron"));
    }

    #[test]
    fn water_cauldron_bottles_buckets_banners_and_shulkers() {
        let table = test_table();
        let water3 = state_at(&table, "water", 3).unwrap();
        let water2 = state_at(&table, "water", 2).unwrap();
        let water1 = state_at(&table, "water", 1).unwrap();
        let empty = state_at(&table, "empty", 0).unwrap();
        let result = interact(&table, water3, Some(&stack(&table, "minecraft:bucket", 1)), false, false).unwrap();
        assert_eq!(result.new_state, empty);
        assert_eq!(result.sound, Some("minecraft:item.bucket.fill"));
        assert!(interact(&table, water2, Some(&stack(&table, "minecraft:bucket", 1)), false, false).is_none());
        let result = interact(&table, water2, Some(&stack(&table, "minecraft:glass_bottle", 1)), false, false).unwrap();
        assert_eq!(result.new_state, water1);
        assert_eq!(result.sound, Some("minecraft:item.bottle.fill"));
        match result.held { HeldChange::Replace(s) => { assert_eq!(s.item, "minecraft:potion"); assert_eq!(s.components.potion.as_deref(), Some("minecraft:water")); }, _ => panic!("expected water bottle") }
        let mut potion = stack(&table, "minecraft:potion", 1);
        potion.components.potion = Some("minecraft:water".to_string());
        let result = interact(&table, water2, Some(&potion), false, false).unwrap();
        assert_eq!(result.new_state, water3);
        assert_eq!(result.sound, Some("minecraft:item.bottle.empty"));
        assert!(interact(&table, water3, Some(&potion), false, false).is_none());
        let mut banner = stack(&table, "minecraft:white_banner", 4);
        banner.components.banner_patterns = vec![("minecraft:stripe_top".to_string(), 1), ("minecraft:stripe_bottom".to_string(), 2)];
        let result = interact(&table, water1, Some(&banner), false, false).unwrap();
        assert_eq!(result.new_state, empty);
        match result.held { HeldChange::ConsumeOne(s) => { assert_eq!(s.item, "minecraft:white_banner"); assert_eq!(s.count, 1); assert_eq!(s.components.banner_patterns.len(), 1); }, _ => panic!("expected cleaned banner") }
        let result = interact(&table, water2, Some(&banner), true, false).unwrap();
        match result.held { HeldChange::ConsumeOne(s) => assert_eq!(s.count, 1), _ => panic!("creative banner still consumes one") }
        let mut plain = stack(&table, "minecraft:white_banner", 1);
        assert!(interact(&table, water2, Some(&plain), false, false).is_none());
        plain.components.banner_patterns.push(("minecraft:stripe_top".to_string(), 1));
        assert!(interact(&table, water2, Some(&plain), false, false).is_some());
        let mut shulker = stack(&table, "minecraft:red_shulker_box", 2);
        shulker.components.name = Some("Named".to_string());
        let result = interact(&table, water2, Some(&shulker), false, false).unwrap();
        assert_eq!(result.new_state, water1);
        match result.held { HeldChange::ConsumeOne(s) => { assert_eq!(s.item, "minecraft:shulker_box"); assert_eq!(s.count, 1); assert_eq!(s.components.name.as_deref(), Some("Named")); }, _ => panic!("expected undyed shulker") }
    }

    #[test]
    fn lava_and_powder_snow_cauldrons_follow_level_rules() {
        let table = test_table();
        let lava = state_at(&table, "lava", 3).unwrap();
        let snow3 = state_at(&table, "powder_snow", 3).unwrap();
        let snow2 = state_at(&table, "powder_snow", 2).unwrap();
        let empty = state_at(&table, "empty", 0).unwrap();
        assert_eq!(analog_signal(&table, lava), 3);
        assert_eq!(analog_signal(&table, snow2), 2);
        assert_eq!(analog_signal(&table, empty), 0);
        let result = interact(&table, lava, Some(&stack(&table, "minecraft:bucket", 1)), false, false).unwrap();
        assert_eq!(result.new_state, empty);
        assert_eq!(result.sound, Some("minecraft:item.bucket.fill_lava"));
        assert!(interact(&table, snow2, Some(&stack(&table, "minecraft:bucket", 1)), false, false).is_none());
        let result = interact(&table, snow3, Some(&stack(&table, "minecraft:bucket", 1)), false, false).unwrap();
        assert_eq!(result.new_state, empty);
        assert_eq!(result.sound, Some("minecraft:item.bucket.fill_powder_snow"));
        let result = interact(&table, lava, Some(&stack(&table, "minecraft:water_bucket", 1)), false, false).unwrap();
        assert_eq!(table.block_name(result.new_state), Some("minecraft:water_cauldron"));
        let result = interact(&table, snow2, Some(&stack(&table, "minecraft:lava_bucket", 1)), false, false).unwrap();
        assert_eq!(table.block_name(result.new_state), Some("minecraft:lava_cauldron"));
    }

    #[test]
    fn precipitation_fills_empty_and_matching_cauldrons() {
        let table = test_table();
        let empty = state_at(&table, "empty", 0).unwrap();
        let water2 = state_at(&table, "water", 2).unwrap();
        let snow1 = state_at(&table, "powder_snow", 1).unwrap();
        let snow3 = state_at(&table, "powder_snow", 3).unwrap();
        let mut rain = crate::nature::NatureRng::new(7);
        let mut saw_water = false;
        let mut saw_snow = false;
        for _ in 0..2000 {
            if let Some(state) = precipitation_tick(&table, empty, Precipitation::Rain, &mut rain) {
                assert_eq!(state, state_at(&table, "water", 1).unwrap());
                saw_water = true;
            }
            if let Some(state) = precipitation_tick(&table, empty, Precipitation::Snow, &mut rain) {
                assert_eq!(state, snow1);
                saw_snow = true;
            }
        }
        assert!(saw_water && saw_snow);
        let mut filled = false;
        for _ in 0..2000 {
            if precipitation_tick(&table, water2, Precipitation::Rain, &mut rain) == Some(state_at(&table, "water", 3).unwrap()) { filled = true; }
            assert!(precipitation_tick(&table, water2, Precipitation::Snow, &mut rain).is_none());
            assert!(precipitation_tick(&table, snow3, Precipitation::Snow, &mut rain).is_none());
        }
        assert!(filled);
    }
}
