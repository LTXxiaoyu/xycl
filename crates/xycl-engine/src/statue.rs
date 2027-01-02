use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const POSES: [&str; 4] = ["standing", "sitting", "running", "star"];

pub fn is_statue(name: &str) -> bool {
    matches!(crate::copper::decompose(name), Some((_, base, _)) if crate::copper::BASES[base] == "copper_golem_statue")
}

pub fn pose(table: &BlockStateTable, state: u32) -> Option<usize> {
    let name = table.block_name(state)?;
    if !is_statue(name) {
        return None;
    }
    let value = parse_props(table.variant_key(state)).get("copper_golem_pose")?;
    let props = parse_props(table.variant_key(state));
    let value = props.get("copper_golem_pose")?;
    POSES.iter().position(|p| p == value)
}

pub fn state_with_pose(table: &BlockStateTable, state: u32, value: usize) -> Option<u32> {
    pose(table, state)?;
    let value = POSES.get(value)?;
    table.state_with(state, &[("copper_golem_pose", value)])
}

pub fn next_pose_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    let current = pose(table, state)?;
    state_with_pose(table, state, (current + 1) % POSES.len())
}

pub fn analog_signal(table: &BlockStateTable, state: u32) -> i32 {
    pose(table, state).map_or(0, |p| p as i32 + 1)
}

pub fn placement_state(table: &BlockStateTable, item: &str, yaw_degrees: f32, previous_state: u32, water: bool) -> Option<u32> {
    let rad = yaw_degrees.to_radians();
    let forward = [rad.sin(), -rad.cos()];
    let facing = if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    };
    let pose_name = pose(table, previous_state).and_then(|p| POSES.get(p)).copied().unwrap_or("standing");
    table.find_state(item, &[("facing", facing), ("copper_golem_pose", pose_name), ("waterlogged", if water { "true" } else { "false" })])
}
