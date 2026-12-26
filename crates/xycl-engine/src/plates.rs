//! Single-player pressure plates (wood/stone and light/heavy weighted).
//!
//! A plate emits redstone power while its touch box (14x14 columns, 0.25 high)
//! contains a matching entity. Regular plates emit 15: stone and polished
//! blackstone plates count only living entities, wooden plates count every
//! entity (including dropped items). Light weighted (gold, max weight 15) and
//! heavy weighted (iron, max weight 150) plates count every entity and emit
//! `ceil(min(count, max) / max * 15)`. A plate re-checks its signal 20 ticks
//! after being pressed (10 ticks for weighted plates) and reschedules while
//! pressed, so releasing an entity updates the signal on the next check.
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlateKind {
    Wooden,
    Stone,
    LightWeighted,
    HeavyWeighted,
}

impl PlateKind {
    pub fn pressed_ticks(self) -> u64 {
        match self {
            PlateKind::LightWeighted | PlateKind::HeavyWeighted => 10,
            _ => 20,
        }
    }

    pub fn max_weight(self) -> i32 {
        match self {
            PlateKind::LightWeighted => 15,
            PlateKind::HeavyWeighted => 150,
            _ => 0,
        }
    }

    pub fn is_weighted(self) -> bool {
        matches!(self, PlateKind::LightWeighted | PlateKind::HeavyWeighted)
    }
}

/// An entity candidate for pressure-plate detection. `bbox` is [minX, minY, minZ, maxX, maxY, maxZ].
#[derive(Clone, Copy, Debug)]
pub struct PlateEntity {
    pub bbox: [f64; 6],
    pub living: bool,
    pub item: bool,
}

pub fn is_plate(name: &str) -> bool {
    name.ends_with("_pressure_plate")
}

/// Classify a pressure plate block name. Unknown names return None.
pub fn kind(name: &str) -> Option<PlateKind> {
    match name {
        "minecraft:light_weighted_pressure_plate" => Some(PlateKind::LightWeighted),
        "minecraft:heavy_weighted_pressure_plate" => Some(PlateKind::HeavyWeighted),
        "minecraft:stone_pressure_plate" | "minecraft:polished_blackstone_pressure_plate" => Some(PlateKind::Stone),
        _ if name.ends_with("_pressure_plate") => Some(PlateKind::Wooden),
        _ => None,
    }
}

/// Click sound when the plate changes pressed state.
pub fn click_sound(name: &str, on: bool) -> &'static str {
    let prefix = if matches!(name, "minecraft:light_weighted_pressure_plate" | "minecraft:heavy_weighted_pressure_plate") {
        "metal"
    } else if matches!(name, "minecraft:stone_pressure_plate" | "minecraft:polished_blackstone_pressure_plate") {
        "stone"
    } else if name == "minecraft:cherry_pressure_plate" {
        "cherry_wood"
    } else if matches!(name, "minecraft:crimson_pressure_plate" | "minecraft:warped_pressure_plate") {
        "nether_wood"
    } else if name == "minecraft:bamboo_pressure_plate" {
        "bamboo_wood"
    } else {
        "wooden"
    };
    match (prefix, on) {
        ("metal", true) => "minecraft:block.metal_pressure_plate.click_on",
        ("metal", false) => "minecraft:block.metal_pressure_plate.click_off",
        ("stone", true) => "minecraft:block.stone_pressure_plate.click_on",
        ("stone", false) => "minecraft:block.stone_pressure_plate.click_off",
        ("cherry_wood", true) => "minecraft:block.cherry_wood_pressure_plate.click_on",
        ("cherry_wood", false) => "minecraft:block.cherry_wood_pressure_plate.click_off",
        ("nether_wood", true) => "minecraft:block.nether_wood_pressure_plate.click_on",
        ("nether_wood", false) => "minecraft:block.nether_wood_pressure_plate.click_off",
        ("bamboo_wood", true) => "minecraft:block.bamboo_wood_pressure_plate.click_on",
        ("bamboo_wood", false) => "minecraft:block.bamboo_wood_pressure_plate.click_off",
        (_, true) => "minecraft:block.wooden_pressure_plate.click_on",
        (_, false) => "minecraft:block.wooden_pressure_plate.click_off",
    }
}

/// Touch box of a plate at `pos`: Block.column(14, 0, 4) moved to the block.
pub fn touch_box(pos: [i32; 3]) -> [f64; 6] {
    let one = 1.0 / 16.0;
    [pos[0] as f64 + one, pos[1] as f64, pos[2] as f64 + one, pos[0] as f64 + 1.0 - one, pos[1] as f64 + 0.25, pos[2] as f64 + 1.0 - one]
}

fn intersects(a: [f64; 6], b: [f64; 6]) -> bool {
    a[0] < b[3] && b[0] < a[3] && a[1] < b[4] && b[1] < a[4] && a[2] < b[5] && b[2] < a[5]
}

/// Signal strength produced by a plate at `pos` for the given entities.
pub fn signal(kind: PlateKind, pos: [i32; 3], entities: &[PlateEntity]) -> i32 {
    let touch = touch_box(pos);
    let mut count = 0i32;
    for entity in entities {
        if !intersects(touch, entity.bbox) {
            continue;
        }
        if kind == PlateKind::Stone && !entity.living {
            continue;
        }
        let _ = entity.item;
        count += 1;
    }
    if kind.is_weighted() {
        let max = kind.max_weight();
        let clamped = count.min(max);
        if clamped <= 0 { 0 } else { ((clamped * 15 + max - 1) / max).clamp(0, 15) }
    } else if count > 0 {
        15
    } else {
        0
    }
}

/// Blockstate signal of a pressure plate (0 when not a plate).
pub fn state_signal(table: &BlockStateTable, state: u32) -> i32 {
    let Some(name) = table.block_name(state) else { return 0; };
    let Some(kind) = kind(name) else { return 0; };
    let props = parse_props(table.variant_key(state));
    if kind.is_weighted() {
        props.get("power").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(0, 15)
    } else if props.get("powered").copied() == Some("true") {
        15
    } else {
        0
    }
}

/// Blockstate for a plate signal strength; None if `state` is not a plate.
pub fn state_for_signal(table: &BlockStateTable, state: u32, signal: i32) -> Option<u32> {
    let name = table.block_name(state)?;
    let kind = kind(name)?;
    if kind.is_weighted() {
        let power = signal.clamp(0, 15).to_string();
        table.state_with(state, &[("power", power.as_str())])
    } else {
        table.state_with(state, &[("powered", if signal > 0 { "true" } else { "false" })])
    }
}

/// Unpressed placement state (powered=false or power=0).
pub fn default_state(table: &BlockStateTable, state: u32) -> u32 {
    state_for_signal(table, state, 0).unwrap_or(state)
}

/// Held plate state for a placed block with optional saves (not persisted; callers use world state).
pub fn drop_on_support_loss(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<(String, u32)> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?.to_string();
    if !is_plate(&name) {
        return None;
    }
    if world.set_block_state(pos[0], pos[1], pos[2], 0) {
        Some((name, state))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(x: f64, y: f64, z: f64, w: f64, h: f64) -> PlateEntity {
        PlateEntity { bbox: [x - w / 2.0, y, z - w / 2.0, x + w / 2.0, y + h, z + w / 2.0], living: true, item: false }
    }

    fn item(x: f64, y: f64, z: f64) -> PlateEntity {
        PlateEntity { bbox: [x - 0.125, y, z - 0.125, x + 0.125, y + 0.25, z + 0.125], living: false, item: true }
    }

    #[test]
    fn plate_kinds_and_click_sounds_follow_block_sets() {
        assert_eq!(kind("minecraft:oak_pressure_plate"), Some(PlateKind::Wooden));
        assert_eq!(kind("minecraft:poplar_pressure_plate"), Some(PlateKind::Wooden));
        assert_eq!(kind("minecraft:stone_pressure_plate"), Some(PlateKind::Stone));
        assert_eq!(kind("minecraft:polished_blackstone_pressure_plate"), Some(PlateKind::Stone));
        assert_eq!(kind("minecraft:light_weighted_pressure_plate"), Some(PlateKind::LightWeighted));
        assert_eq!(kind("minecraft:heavy_weighted_pressure_plate"), Some(PlateKind::HeavyWeighted));
        assert_eq!(kind("minecraft:stone"), None);
        assert_eq!(click_sound("minecraft:oak_pressure_plate", true), "minecraft:block.wooden_pressure_plate.click_on");
        assert_eq!(click_sound("minecraft:cherry_pressure_plate", false), "minecraft:block.cherry_wood_pressure_plate.click_off");
        assert_eq!(click_sound("minecraft:crimson_pressure_plate", true), "minecraft:block.nether_wood_pressure_plate.click_on");
        assert_eq!(click_sound("minecraft:bamboo_pressure_plate", true), "minecraft:block.bamboo_wood_pressure_plate.click_on");
        assert_eq!(click_sound("minecraft:stone_pressure_plate", false), "minecraft:block.stone_pressure_plate.click_off");
        assert_eq!(click_sound("minecraft:heavy_weighted_pressure_plate", true), "minecraft:block.metal_pressure_plate.click_on");
    }

    #[test]
    fn plates_count_living_entities_and_items_by_kind() {
        let pos = [4, 70, 4];
        let player = entity(4.5, 70.0, 4.5, 0.6, 1.8);
        let dropped = item(4.5, 70.0, 4.5);
        assert_eq!(signal(PlateKind::Wooden, pos, &[player]), 15);
        assert_eq!(signal(PlateKind::Wooden, pos, &[dropped]), 15);
        assert_eq!(signal(PlateKind::Stone, pos, &[dropped]), 0);
        assert_eq!(signal(PlateKind::Stone, pos, &[player]), 15);
        let items: Vec<PlateEntity> = (0..15).map(|_| item(4.5, 70.0, 4.5)).collect();
        assert_eq!(signal(PlateKind::LightWeighted, pos, &items), 15);
        assert_eq!(signal(PlateKind::HeavyWeighted, pos, &items), 2);
        assert_eq!(signal(PlateKind::LightWeighted, pos, &[]), 0);
        let far = entity(4.5, 70.3, 4.5, 0.6, 1.8);
        assert_eq!(signal(PlateKind::Wooden, pos, &[far]), 0);
    }

    #[test]
    fn plate_states_round_trip_through_signal_properties() {
        let table = BlockStateTable::load();
        let wooden = table.find_state("minecraft:oak_pressure_plate", &[]).unwrap();
        let pressed = state_for_signal(&table, wooden, 15).unwrap();
        assert_eq!(state_signal(&table, pressed), 15);
        let off = state_for_signal(&table, pressed, 0).unwrap();
        assert_eq!(state_signal(&table, off), 0);
        assert_eq!(state_signal(&table, default_state(&table, pressed)), 0);
        let heavy = table.find_state("minecraft:heavy_weighted_pressure_plate", &[]).unwrap();
        let eight = state_for_signal(&table, heavy, 8).unwrap();
        assert_eq!(state_signal(&table, eight), 8);
        assert_eq!(state_signal(&table, default_state(&table, eight)), 0);
    }
}
