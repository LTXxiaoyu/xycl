use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const MAX_CHARGE: i32 = 4;

pub fn is_anchor(table: &BlockStateTable, state: u32) -> bool {
    table.block_name(state) == Some("minecraft:respawn_anchor")
}

pub fn charge(table: &BlockStateTable, state: u32) -> Option<i32> {
    if !is_anchor(table, state) { return None; }
    parse_props(table.variant_key(state)).get("charges")?.parse::<i32>().ok().filter(|c| (0..=MAX_CHARGE).contains(c))
}

pub fn state_with_charge(table: &BlockStateTable, state: u32, value: i32) -> Option<u32> {
    if !is_anchor(table, state) || !(0..=MAX_CHARGE).contains(&value) { return None; }
    let text = value.to_string();
    table.state_with(state, &[("charges", text.as_str())])
}

pub fn charged_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    let current = charge(table, state)?;
    if current >= MAX_CHARGE { return None; }
    state_with_charge(table, state, current + 1)
}

pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    charge(table, state).map_or(0, |c| c * 15 / MAX_CHARGE)
}
