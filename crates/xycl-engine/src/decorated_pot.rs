//! Single-player decorated pots (26.4 `DecoratedPotBlock` / `DecoratedPotBlockEntity`).
//!
//! A pot stores four optional decoration items (back, left, right, front) and a
//! single item slot that accepts stacks of one matching item. Comparator output
//! follows `Mth.lerpDiscrete(count / 64, 0, 15)`. Breaking with a tool in
//! `#breaks_decorated_pots` (and without Silk Touch) shatters the pot into its
//! four decoration items; otherwise the pot item keeps its decorations.

use xycl_game::drops::LocalItemComponents;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::LocalStack;

pub const BRICK: &str = "minecraft:brick";

/// Decoration items in vanilla order: back, left, right, front.
pub type Decorations = [Option<String>; 4];

/// Which face of the pot each decoration sits on, for the default all-brick pot.
pub const DECORATION_NAMES: [&str; 4] = ["back", "left", "right", "front"];

pub fn is_decorated_pot(name: &str) -> bool {
    name == "minecraft:decorated_pot"
}

pub fn default_decorations() -> Decorations {
    [Some(BRICK.to_string()), Some(BRICK.to_string()), Some(BRICK.to_string()), Some(BRICK.to_string())]
}

/// Effective decorations of a pot item: `None` means the item default (all bricks).
pub fn effective_decorations(components: &LocalItemComponents) -> Decorations {
    components.pot_decorations.clone().unwrap_or_else(default_decorations)
}

fn prop<'a>(table: &'a BlockStateTable, state: u32, key: &str) -> Option<&'a str> {
    parse_props(table.variant_key(state)).get(key).copied()
}

/// `DecoratedPotBlock.getStateForPlacement`: facing is the player's horizontal
/// look direction (`bell::facing_from_yaw`), cracked is false and waterlogged
/// mirrors the clicked fluid being a water source.
pub fn placement_state(table: &BlockStateTable, yaw_degrees: f32, waterlogged: bool) -> Option<u32> {
    table.find_state("minecraft:decorated_pot", &[
        ("facing", crate::bell::facing_from_yaw(yaw_degrees)),
        ("cracked", "false"),
        ("waterlogged", if waterlogged { "true" } else { "false" }),
    ])
}

pub fn state_is_cracked(table: &BlockStateTable, state: u32) -> bool {
    prop(table, state, "cracked") == Some("true")
}

pub fn cracked_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    table.state_with(state, &[("cracked", "true")])
}

/// Block-entity style side data owned by the engine.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pot {
    pub decorations: Decorations,
    pub item: Option<LocalStack>,
}

impl Pot {
    pub fn new(decorations: Decorations) -> Self {
        Self { decorations, item: None }
    }
}

/// `DecoratedPotBlock.useItemOn`: a held stack fits when the pot is empty, or
/// when it is the same item with the same components and the stored count is
/// below the max stack size (64 for every local stack).
pub fn can_insert(pot: &Pot, held: &LocalStack) -> bool {
    if held.count <= 0 || held.item.is_empty() { return false; }
    match &pot.item {
        None => true,
        Some(current) => current.count > 0 && LocalStack::same_kind(current, held) && current.count < 64,
    }
}

/// Insert one item from `held` (the caller consumes the held stack in survival).
/// Returns the insertion pitch `0.7 + 0.5 * (stored count / max stack size)`.
pub fn insert(pot: &mut Pot, held: &LocalStack) -> Option<f32> {
    if !can_insert(pot, held) { return None; }
    let count = match &mut pot.item {
        Some(current) => { current.count += 1; current.count }
        slot => {
            *slot = Some(LocalStack { item: held.item.clone(), state: held.state, count: 1, damage: held.damage, components: held.components.clone() });
            1
        }
    };
    Some(0.7 + 0.5 * (count as f32 / 64.0))
}

/// `Mth.lerpDiscrete(count / maxStackSize, 0.0, 15.0)` for the single slot.
pub fn comparator_signal(pot: &Pot) -> i32 {
    match &pot.item {
        Some(stack) if stack.count > 0 => ((14 * stack.count.clamp(0, 64)) / 64 + 1).clamp(0, 15),
        _ => 0,
    }
}

fn is_breaking_tool(item: &str) -> bool {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    matches!(name, "trident" | "mace")
        || ["_sword", "_axe", "_pickaxe", "_shovel", "_hoe"].iter().any(|suffix| name.ends_with(suffix))
}

/// `DecoratedPotBlock.playerWillDestroy`: tools in `#breaks_decorated_pots`
/// without `#prevents_decorated_pot_shattering` (Silk Touch) crack the pot.
pub fn break_shatters(held_tool: Option<&str>, silk_touch: bool) -> bool {
    if silk_touch { return false; }
    held_tool.map(is_breaking_tool).unwrap_or(false)
}

/// `DecoratedPotBlock.getDrops` dynamic drop order: left, back, front, right.
pub fn decoration_drops(decorations: &Decorations) -> Vec<String> {
    [1usize, 0, 3, 2].iter().filter_map(|&i| decorations[i].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(item: &str, components: LocalItemComponents) -> LocalStack {
        LocalStack { item: item.to_string(), state: 0, count: 1, damage: 0, components }
    }

    #[test]
    fn placement_and_cracked_states_follow_26_4() {
        let table = BlockStateTable::load();
        let placed = placement_state(&table, 0.0, false).expect("decorated pot state");
        assert_eq!(table.block_name(placed), Some("minecraft:decorated_pot"));
        assert_eq!(prop(&table, placed, "facing"), Some("south"));
        assert_eq!(prop(&table, placed, "cracked"), Some("false"));
        assert_eq!(prop(&table, placed, "waterlogged"), Some("false"));
        assert!(!state_is_cracked(&table, placed));
        let cracked = cracked_state(&table, placed).expect("cracked state");
        assert!(state_is_cracked(&table, cracked));
        assert_eq!(prop(&table, cracked, "facing"), Some("south"));
        let wet = placement_state(&table, 90.0, true).expect("waterlogged state");
        assert_eq!(prop(&table, wet, "waterlogged"), Some("true"));
        assert_eq!(prop(&table, wet, "facing"), Some("west"));
        assert_eq!(placement_state(&table, -90.0, false).and_then(|s| prop(&table, s, "facing")), Some("east"));
    }

    #[test]
    fn insertion_rules_match_item_and_components_and_stack_limit() {
        let mut pot = Pot::default();
        let mut stone = stack("minecraft:stone", LocalItemComponents::default());
        let pitch = insert(&mut pot, &stone).expect("empty pot accepts item");
        assert_eq!(pot.item.as_ref().map(|s| s.count), Some(1));
        assert!((pitch - (0.7 + 0.5 / 64.0)).abs() < 1e-6);
        stone.components.name = Some("Other".to_string());
        assert!(!can_insert(&pot, &stone));
        assert!(insert(&mut pot, &stone).is_none());
        assert_eq!(pot.item.as_ref().map(|s| s.count), Some(1));
        let mut same = stack("minecraft:stone", LocalItemComponents::default());
        for _ in 0..63 { assert!(insert(&mut pot, &same).is_some()); }
        assert_eq!(pot.item.as_ref().map(|s| s.count), Some(64));
        same.count = 1;
        assert!(!can_insert(&pot, &same));
        assert!(insert(&mut pot, &same).is_none());
        let dirt = stack("minecraft:dirt", LocalItemComponents::default());
        assert!(!can_insert(&pot, &dirt));
        let empty = LocalStack::default();
        assert!(!can_insert(&Pot::default(), &empty));
    }

    #[test]
    fn comparator_signal_uses_lerp_discrete() {
        let mut pot = Pot::default();
        assert_eq!(comparator_signal(&pot), 0);
        let stone = stack("minecraft:stone", LocalItemComponents::default());
        for (count, expected) in [(1, 1), (4, 1), (5, 2), (32, 8), (33, 8), (63, 14), (64, 15)] {
            pot.item = Some(LocalStack { count, ..stone.clone() });
            assert_eq!(comparator_signal(&pot), expected, "count {count}");
        }
    }

    #[test]
    fn shattering_tools_and_decoration_drop_order() {
        for tool in ["minecraft:iron_sword", "minecraft:netherite_axe", "minecraft:diamond_pickaxe", "minecraft:stone_shovel", "minecraft:wooden_hoe", "minecraft:trident", "minecraft:mace"] {
            assert!(break_shatters(Some(tool), false), "{tool}");
            assert!(!break_shatters(Some(tool), true), "{tool} silk");
        }
        for tool in ["minecraft:bow", "minecraft:stick", "minecraft:shears"] {
            assert!(!break_shatters(Some(tool), false), "{tool}");
        }
        assert!(!break_shatters(None, false));
        assert!(!break_shatters(Some("minecraft:iron_sword"), true));
        let decorations: Decorations = [
            Some("minecraft:brick".into()),
            Some("minecraft:heart_pottery_sherd".into()),
            None,
            Some("minecraft:skull_pottery_sherd".into()),
        ];
        assert_eq!(decoration_drops(&decorations), vec![
            "minecraft:heart_pottery_sherd".to_string(),
            "minecraft:brick".to_string(),
            "minecraft:skull_pottery_sherd".to_string(),
        ]);
        assert_eq!(decoration_drops(&default_decorations()), vec!["minecraft:brick"; 4]);
    }

    #[test]
    fn effective_decorations_defaults_to_all_brick() {
        let empty = LocalItemComponents::default();
        assert_eq!(effective_decorations(&empty), default_decorations());
        let custom = LocalItemComponents { pot_decorations: Some([Some("minecraft:flow_pottery_sherd".into()), None, Some(BRICK.into()), None]), ..Default::default() };
        let dec = effective_decorations(&custom);
        assert_eq!(dec[0].as_deref(), Some("minecraft:flow_pottery_sherd"));
        assert_eq!(dec[1], None);
        assert_eq!(dec[2].as_deref(), Some(BRICK));
        assert_eq!(dec[3], None);
    }
}
