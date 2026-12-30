//! Single-player signs (26.4 standing and wall signs).
//!
//! Text, colour, glowing and waxed state live in block-entity style side data
//! (the client blockstate only carries `rotation`, `facing` and `waterlogged`).
//! Hanging signs reuse the same text state; their blockstates carry `rotation`
//! (ceiling signs) or `facing` (wall signs) plus `waterlogged`/`attached`.

use xycl_render::blockstate::BlockStateTable;

/// The 13 wood types that have standing/wall sign blocks and matching items.
pub const SIGN_WOODS: [&str; 13] = [
    "oak", "spruce", "birch", "acacia", "cherry", "jungle", "dark_oak", "pale_oak",
    "crimson", "warped", "mangrove", "poplar", "bamboo",
];

pub const DYE_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// 26.4 `SignText` replacement: four plain-text lines, DyeColor id (15 = BLACK), glow flag.
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
pub struct LocalSignText {
    #[serde(default)]
    pub lines: [String; 4],
    #[serde(default = "default_sign_color")]
    pub color: u8,
    #[serde(default)]
    pub glowing: bool,
}

pub fn default_sign_color() -> u8 { 15 }

impl Default for LocalSignText {
    fn default() -> Self {
        Self { lines: Default::default(), color: 15, glowing: false }
    }
}

impl LocalSignText {
    pub fn has_message(&self) -> bool {
        self.lines.iter().any(|line| !line.is_empty())
    }

    /// 26.4 `SignText.hasEditableText`: every line is empty or plain text.
    pub fn has_editable_text(&self) -> bool { true }

    pub fn set_lines(&mut self, lines: [String; 4]) {
        for (index, line) in lines.into_iter().enumerate() {
            self.lines[index] = line.chars().take(384).collect();
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct LocalSign {
    pub front: LocalSignText,
    pub back: LocalSignText,
    pub waxed: bool,
}

impl LocalSign {
    pub fn side_mut(&mut self, front: bool) -> &mut LocalSignText {
        if front { &mut self.front } else { &mut self.back }
    }

    pub fn side(&self, front: bool) -> &LocalSignText {
        if front { &self.front } else { &self.back }
    }
}

/// Saved sign text (position plus both sides and waxed flag).
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct LocalSignSave {
    #[serde(default)]
    pub x: i64,
    #[serde(default)]
    pub y: i64,
    #[serde(default)]
    pub z: i64,
    #[serde(default)]
    pub front: LocalSignText,
    #[serde(default)]
    pub back: LocalSignText,
    #[serde(default)]
    pub waxed: bool,
}

pub fn is_standing_sign(name: &str) -> bool {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short.ends_with("_sign") && !short.ends_with("_wall_sign") && !short.contains("hanging")
}

pub fn is_wall_sign(name: &str) -> bool {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short.ends_with("_wall_sign") && !short.contains("hanging")
}

pub fn is_sign(name: &str) -> bool {
    is_standing_sign(name) || is_wall_sign(name) || is_hanging_sign(name)
}

pub fn is_hanging_sign(name: &str) -> bool {
    is_ceiling_hanging_sign(name) || is_wall_hanging_sign(name)
}

pub fn is_ceiling_hanging_sign(name: &str) -> bool {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short.ends_with("_hanging_sign") && !short.ends_with("_wall_hanging_sign")
}

pub fn is_wall_hanging_sign(name: &str) -> bool {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short.ends_with("_wall_hanging_sign")
}

/// Sign item for a standing/wall/ceiling-hanging/wall-hanging sign block.
pub fn drop_item(block: &str) -> Option<String> {
    if is_wall_hanging_sign(block) {
        Some(block.replacen("_wall_hanging_sign", "_hanging_sign", 1))
    } else if is_wall_sign(block) {
        Some(block.replacen("_wall_sign", "_sign", 1))
    } else if is_standing_sign(block) || is_ceiling_hanging_sign(block) {
        Some(block.to_string())
    } else {
        None
    }
}

/// Whether the held item is one of the 13 standing sign items.
pub fn is_sign_item(item: &str) -> bool {
    item.strip_prefix("minecraft:")
        .and_then(|short| short.strip_suffix("_sign"))
        .map(|wood| SIGN_WOODS.contains(&wood))
        .unwrap_or(false)
}

/// Whether the held item is one of the 13 hanging sign items.
pub fn is_hanging_sign_item(item: &str) -> bool {
    item.strip_prefix("minecraft:")
        .and_then(|short| short.strip_suffix("_hanging_sign"))
        .map(|wood| SIGN_WOODS.contains(&wood))
        .unwrap_or(false)
}

pub fn wall_hanging_block_for(hanging_block: &str) -> Option<String> {
    if !is_ceiling_hanging_sign(hanging_block) { return None; }
    Some(hanging_block.replacen("_hanging_sign", "_wall_hanging_sign", 1))
}

pub fn wall_block_for(standing_block: &str) -> Option<String> {
    if !is_standing_sign(standing_block) { return None; }
    Some(standing_block.replacen("_sign", "_wall_sign", 1))
}

/// 26.4 `RotationSegment.convertToSegment(yaw + 180)` for standing signs:
/// `round((yaw + 180) * 16 / 360) & 15`. Engine yaw 0 looks south.
pub fn rotation_from_yaw(yaw_degrees: f32) -> u32 {
    let turns = ((yaw_degrees + 180.0) * (16.0 / 360.0)).round() as i32;
    turns.rem_euclid(16) as u32
}

/// `RotationSegment.convertToDegrees`: rotation * 22.5, with angles >= 180 shifted by -360.
pub fn rotation_degrees(rotation: u32) -> f32 {
    let degrees = (rotation & 15) as f32 * 22.5;
    if degrees >= 180.0 { degrees - 360.0 } else { degrees }
}

/// `Direction.toYRot` for horizontal directions (south 0, west 90, north 180, east -90).
pub fn facing_degrees(facing: &str) -> Option<f32> {
    match facing {
        "south" => Some(0.0),
        "west" => Some(90.0),
        "north" => Some(180.0),
        "east" => Some(-90.0),
        _ => None,
    }
}

/// Wall sign FACING from the clicked side offset: the sign faces away from the
/// clicked block (click its east face -> wall sign faces west).
pub fn facing_from_off(off: (i32, i32, i32)) -> Option<&'static str> {
    match off {
        (1, 0, 0) => Some("west"),
        (-1, 0, 0) => Some("east"),
        (0, 0, 1) => Some("north"),
        (0, 0, -1) => Some("south"),
        _ => None,
    }
}

pub fn standing_state(table: &BlockStateTable, rotation: u32) -> Option<u32> {
    table.find_state("minecraft:oak_sign", &[("rotation", &rotation.to_string()), ("waterlogged", "false")])
}

/// Find a standing sign state for the given block, rotation and waterlogged flag.
pub fn standing_state_for(table: &BlockStateTable, block: &str, rotation: u32, waterlogged: bool) -> Option<u32> {
    table.find_state(block, &[("rotation", &rotation.to_string()), ("waterlogged", if waterlogged { "true" } else { "false" })])
}

/// Find a wall sign state for the given block, facing and waterlogged flag.
pub fn wall_state_for(table: &BlockStateTable, block: &str, facing: &str, waterlogged: bool) -> Option<u32> {
    table.find_state(block, &[("facing", facing), ("waterlogged", if waterlogged { "true" } else { "false" })])
}

/// Ceiling hanging sign state (`rotation`, `attached`, `waterlogged`).
pub fn ceiling_hanging_state_for(table: &BlockStateTable, block: &str, rotation: u32, attached: bool, waterlogged: bool) -> Option<u32> {
    table.find_state(block, &[
        ("rotation", &rotation.to_string()),
        ("attached", if attached { "true" } else { "false" }),
        ("waterlogged", if waterlogged { "true" } else { "false" }),
    ])
}

/// 26.4 `Direction.fromYRot(yaw)`: the horizontal direction a player looks at
/// (engine yaw 0 looks south, 90 west, 180 north, -90 east).
pub fn direction_from_yaw(yaw: f32) -> &'static str {
    let index = ((yaw as f64) / 90.0 + 0.5).floor() as i32 & 3;
    match index { 0 => "south", 1 => "west", 2 => "north", _ => "east" }
}

pub fn opposite_direction(direction: &str) -> &str {
    match direction {
        "north" => "south", "south" => "north", "east" => "west", "west" => "east",
        "up" => "down", "down" => "up", _ => direction,
    }
}

/// 26.4 `Direction.getClockWise` for horizontal directions.
pub fn clockwise(direction: &str) -> &str {
    match direction {
        "north" => "east", "east" => "south", "south" => "west", "west" => "north",
        _ => direction,
    }
}

pub fn counter_clockwise(direction: &str) -> &str {
    match direction {
        "north" => "west", "west" => "south", "south" => "east", "east" => "north",
        _ => direction,
    }
}

/// `Direction.Axis` id: 0 = X, 1 = Y, 2 = Z.
pub fn axis_of(direction: &str) -> u8 {
    match direction {
        "east" | "west" => 0,
        "up" | "down" => 1,
        _ => 2,
    }
}

pub fn horizontal_offset(direction: &str) -> (i32, i32) {
    match direction {
        "north" => (0, -1), "south" => (0, 1), "west" => (-1, 0), "east" => (1, 0),
        _ => (0, 0),
    }
}

/// `RotationSegment.convertToSegment(Direction)` via SegmentedAnglePrecision
/// (`data2d << 2`: south 0, west 4, north 8, east 12).
pub fn rotation_from_direction(direction: &str) -> u32 {
    match direction {
        "south" => 0, "west" => 4, "north" => 8, "east" => 12,
        _ => 0,
    }
}

/// `RotationSegment.convertToDirection` for the four axis-aligned segments.
pub fn direction_from_rotation(rotation: u32) -> Option<&'static str> {
    match rotation & 15 {
        0 => Some("north"), 4 => Some("east"), 8 => Some("south"), 12 => Some("west"),
        _ => None,
    }
}

/// 26.4 `Direction.orderedByNearest(entity)` (yaw/pitch in degrees, pitch positive = looking down).
pub fn ordered_look_directions(yaw: f32, pitch: f32) -> [&'static str; 6] {
    let conv = std::f32::consts::PI / 180.0;
    let pitch = pitch * conv;
    let yaw = -yaw * conv;
    let pitch_sin = pitch.sin();
    let pitch_cos = pitch.cos();
    let yaw_sin = yaw.sin();
    let yaw_cos = yaw.cos();
    let x_pos = yaw_sin > 0.0;
    let y_pos = pitch_sin < 0.0;
    let z_pos = yaw_cos > 0.0;
    let x_yaw = if x_pos { yaw_sin } else { -yaw_sin };
    let y_mag = if y_pos { -pitch_sin } else { pitch_sin };
    let z_yaw = if z_pos { yaw_cos } else { -yaw_cos };
    let x_mag = x_yaw * pitch_cos;
    let z_mag = z_yaw * pitch_cos;
    let axis_x = if x_pos { "east" } else { "west" };
    let axis_y = if y_pos { "up" } else { "down" };
    let axis_z = if z_pos { "south" } else { "north" };
    let (a, b, c) = if x_yaw > z_yaw {
        if y_mag > x_mag { (axis_y, axis_x, axis_z) }
        else if z_mag > y_mag { (axis_x, axis_z, axis_y) }
        else { (axis_x, axis_y, axis_z) }
    } else if y_mag > z_mag {
        (axis_y, axis_z, axis_x)
    } else if x_mag > y_mag {
        (axis_z, axis_x, axis_y)
    } else {
        (axis_z, axis_y, axis_x)
    };
    [a, b, c, opposite_direction(c), opposite_direction(b), opposite_direction(a)]
}

/// 26.4 `CeilingHangingSignBlock.getStateForPlacement` (waterlogged false here).
pub fn ceiling_hanging_placement(table: &BlockStateTable, block: &str, above_state: u32, above_solid: bool, yaw: f32, sneaking: bool) -> Option<u32> {
    let above_name = table.block_name(above_state).unwrap_or("");
    let direction = direction_from_yaw(yaw);
    let mut attached = !above_solid || sneaking;
    if is_hanging_sign(above_name) && !sneaking {
        if let Some(above_direction) = prop(table, above_state, "facing") {
            if axis_of(above_direction) == axis_of(direction) {
                attached = false;
            }
        } else if let Some(above_rotation) = prop(table, above_state, "rotation").and_then(|v| v.parse::<u32>().ok()) {
            if let Some(above_direction) = direction_from_rotation(above_rotation) {
                if axis_of(above_direction) == axis_of(direction) {
                    attached = false;
                }
            }
        }
    }
    let rotation = if !attached {
        rotation_from_direction(opposite_direction(direction))
    } else {
        rotation_from_yaw(yaw)
    };
    ceiling_hanging_state_for(table, block, rotation, attached, false)
}

/// Whether a wall hanging sign can attach to the neighbouring block at `neighbor`.
fn wall_hanging_attach_ok(world: &xycl_game::world::World, table: &BlockStateTable, solids: &[bool], neighbor: [i32; 3], facing_axis: u8) -> bool {
    let state = world.block_state(neighbor[0], neighbor[1], neighbor[2]);
    let name = table.block_name(state).unwrap_or("");
    if is_wall_hanging_sign(name) {
        return prop(table, state, "facing").map(axis_of) == Some(facing_axis);
    }
    solids.get(state as usize).copied().unwrap_or(false)
}

/// 26.4 `WallHangingSignBlock.canPlace`: supported from either side along the
/// axis perpendicular to the facing.
pub fn wall_hanging_can_place(world: &xycl_game::world::World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], facing: &str) -> bool {
    let cw = clockwise(facing);
    let ccw = counter_clockwise(facing);
    let (cx, cz) = horizontal_offset(cw);
    let (nx, nz) = horizontal_offset(ccw);
    let axis = axis_of(facing);
    wall_hanging_attach_ok(world, table, solids, [pos[0] + cx, pos[1], pos[2] + cz], axis)
        || wall_hanging_attach_ok(world, table, solids, [pos[0] + nx, pos[1], pos[2] + nz], axis)
}

/// 26.4 `WallHangingSignBlock.getStateForPlacement` given the clicked face offset.
pub fn wall_hanging_placement(table: &BlockStateTable, block: &str, pos: [i32; 3], world: &xycl_game::world::World, solids: &[bool], off: (i32, i32, i32), yaw: f32, pitch: f32) -> Option<u32> {
    let face_dir = if off.1 == 1 { "up" } else if off.1 == -1 { "down" } else if off.0 == 1 { "east" } else if off.0 == -1 { "west" } else if off.2 == 1 { "south" } else if off.2 == -1 { "north" } else { "" };
    let face_axis = axis_of(face_dir);
    for direction in ordered_look_directions(yaw, pitch) {
        if axis_of(direction) == 1 || axis_of(direction) == face_axis { continue; }
        let facing = opposite_direction(direction);
        if wall_hanging_can_place(world, table, solids, pos, facing) {
            return wall_state_for(table, block, facing, false);
        }
    }
    None
}

/// 26.4 `StandingAndWallBlockItem.getPlacementState` for hanging sign items.
pub fn hanging_placement_state(table: &BlockStateTable, item: &str, pos: [i32; 3], world: &xycl_game::world::World, solids: &[bool], off: (i32, i32, i32), yaw: f32, pitch: f32, sneaking: bool) -> Option<u32> {
    let hanging_block = format!("minecraft:{}_hanging_sign", item.strip_prefix("minecraft:")?.strip_suffix("_hanging_sign")?);
    let wall_block = wall_hanging_block_for(&hanging_block)?;
    let wall_state = wall_hanging_placement(table, &wall_block, pos, world, solids, off, yaw, pitch);
    let above = world.block_state(pos[0], pos[1] + 1, pos[2]);
    let above_solid = solids.get(above as usize).copied().unwrap_or(false);
    let above_name = table.block_name(above).unwrap_or("");
    // CeilingHangingSignBlock.canSurvive uses isFaceSturdy(DOWN, CENTER); a
    // hanging sign above also counts as support (signs can be chained).
    let above_support = above_solid || is_hanging_sign(above_name);
    let ceiling_state = ceiling_hanging_placement(table, &hanging_block, above, above_solid, yaw, sneaking);
    for direction in ordered_look_directions(yaw, pitch) {
        if direction == "down" { continue; }
        if direction == "up" {
            if above_support {
                if let Some(state) = ceiling_state { return Some(state); }
            }
        } else if let Some(state) = wall_state {
            return Some(state);
        }
    }
    None
}

pub fn prop<'a>(table: &'a BlockStateTable, state: u32, name: &str) -> Option<&'a str> {
    let key = table.variant_key(state);
    for pair in key.split(',') {
        if let Some(value) = pair.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')) {
            return Some(value);
        }
    }
    None
}

/// 26.4 `SignBlockEntity.getYRotationDegrees` from the blockstate.
pub fn block_yaw_degrees(table: &BlockStateTable, state: u32) -> f32 {
    let name = table.block_name(state).unwrap_or("");
    if is_wall_sign(name) || is_wall_hanging_sign(name) {
        prop(table, state, "facing").and_then(facing_degrees).unwrap_or(0.0)
    } else {
        prop(table, state, "rotation").and_then(|v| v.parse::<u32>().ok()).map(rotation_degrees).unwrap_or(0.0)
    }
}

/// 26.4 `SignBlock.getSlotPlayerIsFacing`: true when the player sees the front side.
/// Uses the center of the sign block as the offset (26.4 wall signs use the shape center).
pub fn front_side(table: &BlockStateTable, state: u32, pos: [i32; 3], player: [f64; 3]) -> bool {
    let sign_yaw = block_yaw_degrees(table, state);
    let xd = player[0] - (pos[0] as f64 + 0.5);
    let zd = player[2] - (pos[2] as f64 + 0.5);
    let player_yaw = zd.atan2(xd).to_degrees() as f32 - 90.0;
    let mut diff = sign_yaw - player_yaw;
    diff = (diff + 180.0).rem_euclid(360.0) - 180.0;
    diff.abs() <= 90.0
}

/// Dye item `minecraft:<color>_dye` -> DyeColor id (0..=15).
pub fn dye_id(item: &str) -> Option<u8> {
    let short = item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    DYE_COLORS.iter().position(|c| *c == short).map(|i| i as u8)
}

/// 26.4 applicator items: dye, glow ink sac and honeycomb. Returns the sound kind
/// (0 dye, 1 glow ink, 2 honeycomb) when the application succeeds.
pub fn apply_item(sign: &mut LocalSign, front: bool, item: &str) -> Option<u8> {
    if sign.waxed { return None; }
    if let Some(color) = dye_id(item) {
        let text = sign.side_mut(front);
        if !text.has_message() { return None; }
        text.color = color;
        return Some(0);
    }
    match item {
        "minecraft:glow_ink_sac" => {
            let text = sign.side_mut(front);
            if !text.has_message() { return None; }
            text.glowing = true;
            Some(1)
        }
        "minecraft:honeycomb" => {
            sign.waxed = true;
            Some(2)
        }
        _ => None,
    }
}

pub fn apply_sound(kind: u8) -> &'static str {
    match kind {
        0 => "minecraft:item.dye.use",
        1 => "minecraft:item.glow_ink_sac.use",
        _ => "minecraft:item.honeycomb.wax_on",
    }
}

pub const WAXED_INTERACT_FAIL: &str = "minecraft:block.sign.waxed_interact_fail";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_and_facing_follow_26_4() {
        assert_eq!(rotation_from_yaw(0.0), 8);
        assert_eq!(rotation_from_yaw(90.0), 12);
        assert_eq!(rotation_from_yaw(-90.0), 4);
        assert_eq!(rotation_from_yaw(180.0), 0);
        assert_eq!(rotation_from_yaw(-180.0), 0);
        assert_eq!(rotation_from_yaw(22.5), 9);
        assert_eq!(rotation_degrees(8), -180.0);
        assert_eq!(rotation_degrees(4), 90.0);
        assert_eq!(rotation_degrees(0), 0.0);
        assert_eq!(facing_degrees("south"), Some(0.0));
        assert_eq!(facing_degrees("west"), Some(90.0));
        assert_eq!(facing_degrees("north"), Some(180.0));
        assert_eq!(facing_degrees("east"), Some(-90.0));
        assert_eq!(facing_from_off((1, 0, 0)), Some("west"));
        assert_eq!(facing_from_off((-1, 0, 0)), Some("east"));
        assert_eq!(facing_from_off((0, 0, 1)), Some("north"));
        assert_eq!(facing_from_off((0, 0, -1)), Some("south"));
        assert_eq!(facing_from_off((0, 1, 0)), None);
    }

    #[test]
    fn states_and_names_match_26_4() {
        let table = BlockStateTable::load();
        assert!(is_sign("minecraft:oak_sign"));
        assert!(is_sign("minecraft:oak_wall_sign"));
        assert!(is_sign("minecraft:bamboo_sign"));
        assert!(is_sign("minecraft:oak_hanging_sign"));
        assert!(is_sign("minecraft:oak_wall_hanging_sign"));
        assert!(is_hanging_sign("minecraft:oak_hanging_sign"));
        assert!(is_ceiling_hanging_sign("minecraft:oak_hanging_sign"));
        assert!(!is_ceiling_hanging_sign("minecraft:oak_wall_hanging_sign"));
        assert!(is_wall_hanging_sign("minecraft:oak_wall_hanging_sign"));
        assert!(is_sign_item("minecraft:oak_sign"));
        assert!(!is_sign_item("minecraft:oak_hanging_sign"));
        assert!(is_hanging_sign_item("minecraft:oak_hanging_sign"));
        assert!(is_hanging_sign_item("minecraft:bamboo_hanging_sign"));
        assert!(!is_hanging_sign_item("minecraft:oak_sign"));
        assert_eq!(drop_item("minecraft:spruce_wall_sign"), Some("minecraft:spruce_sign".to_string()));
        assert_eq!(drop_item("minecraft:pale_oak_sign"), Some("minecraft:pale_oak_sign".to_string()));
        assert_eq!(drop_item("minecraft:oak_hanging_sign"), Some("minecraft:oak_hanging_sign".to_string()));
        assert_eq!(drop_item("minecraft:oak_wall_hanging_sign"), Some("minecraft:oak_hanging_sign".to_string()));
        assert_eq!(drop_item("minecraft:oak_wall_sign"), Some("minecraft:oak_sign".to_string()));
        assert_eq!(wall_block_for("minecraft:oak_sign"), Some("minecraft:oak_wall_sign".to_string()));
        assert_eq!(wall_hanging_block_for("minecraft:oak_hanging_sign"), Some("minecraft:oak_wall_hanging_sign".to_string()));
        assert_eq!(wall_hanging_block_for("minecraft:oak_wall_hanging_sign"), None);
        for wood in SIGN_WOODS {
            let standing = format!("minecraft:{wood}_sign");
            let wall = format!("minecraft:{wood}_wall_sign");
            let s = standing_state_for(&table, &standing, 0, false).unwrap();
            assert!(table.variant_key(s).contains("rotation=0"), "{wood}");
            let w = wall_state_for(&table, &wall, "north", false).unwrap();
            assert!(table.variant_key(w).contains("facing=north"), "{wood}");
            let hanging = format!("minecraft:{wood}_hanging_sign");
            let wall_hanging = format!("minecraft:{wood}_wall_hanging_sign");
            for rotation in [0u32, 4, 8, 12] {
                for attached in [false, true] {
                    let h = ceiling_hanging_state_for(&table, &hanging, rotation, attached, false).unwrap();
                    assert!(table.variant_key(h).contains(&format!("rotation={rotation}")), "{wood}");
                    assert!(table.variant_key(h).contains(&format!("attached={attached}")), "{wood}");
                }
            }
            let wh = wall_state_for(&table, &wall_hanging, "east", false).unwrap();
            assert!(table.variant_key(wh).contains("facing=east"), "{wood}");
            assert_eq!(drop_item(&wall_hanging), Some(hanging.clone()));
        }
        assert!(standing_state(&table, 8).is_some());
    }

    #[test]
    fn hanging_sign_look_order_and_rotation_mappings_follow_26_4() {
        assert_eq!(ordered_look_directions(0.0, 0.0), ["south", "down", "west", "east", "up", "north"]);
        assert_eq!(ordered_look_directions(90.0, 0.0), ["west", "north", "down", "up", "south", "east"]);
        assert_eq!(ordered_look_directions(0.0, -90.0)[0], "up");
        assert_eq!(ordered_look_directions(0.0, 90.0)[0], "down");
        assert_eq!(direction_from_yaw(0.0), "south");
        assert_eq!(direction_from_yaw(90.0), "west");
        assert_eq!(direction_from_yaw(180.0), "north");
        assert_eq!(direction_from_yaw(-90.0), "east");
        assert_eq!(direction_from_yaw(45.0), "west");
        assert_eq!(opposite_direction("south"), "north");
        assert_eq!(clockwise("north"), "east");
        assert_eq!(counter_clockwise("north"), "west");
        assert_eq!(axis_of("east"), 0);
        assert_eq!(axis_of("up"), 1);
        assert_eq!(axis_of("north"), 2);
        assert_eq!(rotation_from_direction("south"), 0);
        assert_eq!(rotation_from_direction("west"), 4);
        assert_eq!(rotation_from_direction("north"), 8);
        assert_eq!(rotation_from_direction("east"), 12);
        assert_eq!(direction_from_rotation(0), Some("north"));
        assert_eq!(direction_from_rotation(4), Some("east"));
        assert_eq!(direction_from_rotation(8), Some("south"));
        assert_eq!(direction_from_rotation(12), Some("west"));
        assert_eq!(direction_from_rotation(2), None);
        assert_eq!(horizontal_offset("north"), (0, -1));
        assert_eq!(horizontal_offset("east"), (1, 0));
        assert_eq!(horizontal_offset("up"), (0, 0));
    }

    fn hanging_test_world() -> (&'static BlockStateTable, xycl_game::world::World, Vec<bool>) {
        use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        solids[table.find_state("minecraft:stone", &[]).unwrap() as usize] = true;
        let mut world = xycl_game::world::World::default();
        let sections = (0..24).map(|_| ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: PalettedContainer::from_values(&[0; 4096]),
            biomes: PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        (table, world, solids)
    }

    #[test]
    fn hanging_sign_placement_uses_ceiling_support_and_wall_supports() {
        let (table, mut world, solids) = hanging_test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        // Solid ceiling above (8, 71, 8): attached=false (not attached to a middle block),
        // rotation = convertToSegment(direction.getOpposite()).
        world.set_block_state(8, 72, 8, stone);
        let s = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 71, 8], &world, &solids, (0, -1, 0), 0.0, -90.0, false).unwrap();
        assert_eq!(prop(&table, s, "rotation"), Some("8"));
        assert_eq!(prop(&table, s, "attached"), Some("false"));
        let s = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 71, 8], &world, &solids, (0, -1, 0), 45.0, -90.0, false).unwrap();
        assert_eq!(prop(&table, s, "rotation"), Some("12"));
        assert_eq!(prop(&table, s, "attached"), Some("false"));
        // Sneaking keeps the sign attached to the middle and rotates by yaw+180.
        let s = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 71, 8], &world, &solids, (0, -1, 0), 45.0, -90.0, true).unwrap();
        assert_eq!(prop(&table, s, "rotation"), Some("10"));
        assert_eq!(prop(&table, s, "attached"), Some("true"));
        // A ceiling hanging sign above (same axis as the player's direction) makes the
        // new sign attach to the middle even without sneaking.
        let above = ceiling_hanging_state_for(&table, "minecraft:oak_hanging_sign", 0, true, false).unwrap();
        world.set_block_state(8, 72, 8, above);
        let s = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 71, 8], &world, &solids, (0, -1, 0), 0.0, -90.0, false).unwrap();
        assert_eq!(prop(&table, s, "attached"), Some("false"));
        let s = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 71, 8], &world, &solids, (0, -1, 0), 90.0, -90.0, false).unwrap();
        assert_eq!(prop(&table, s, "attached"), Some("true"));
        assert_eq!(prop(&table, s, "rotation"), Some("12"));
        world.set_block_state(8, 72, 8, 0);
        // Wall hanging sign: player looking west and clicking the south face of (8,72,8)?
        // Place under (8,72,9) support: target (8,72,8), support east at (8,72,9).
        world.set_block_state(8, 72, 9, stone);
        let w = hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 72, 8], &world, &solids, (0, 0, 1), 90.0, 0.0, false).unwrap();
        assert_eq!(table.block_name(w), Some("minecraft:oak_wall_hanging_sign"));
        assert_eq!(prop(&table, w, "facing"), Some("east"));
        assert_eq!(prop(&table, w, "waterlogged"), Some("false"));
        // No side support: wall hanging sign cannot be placed and no ceiling exists.
        world.set_block_state(8, 72, 9, 0);
        assert_eq!(hanging_placement_state(&table, "minecraft:oak_hanging_sign", [8, 72, 8], &world, &solids, (0, 0, 1), 90.0, 0.0, false), None);
    }

    #[test]
    fn front_side_matches_26_4_facing_rules() {
        let table = BlockStateTable::load();
        let pos = [0, 64, 0];
        // Player facing south (yaw 0) at the origin places a sign rotation 8;
        // the front is the north side, toward the player standing north of it.
        let north_player = standing_state_for(&table, "minecraft:oak_sign", 8, false).unwrap();
        assert!(front_side(&table, north_player, pos, [0.5, 64.0, -1.0]));
        assert!(!front_side(&table, north_player, pos, [0.5, 64.0, 2.0]));
        assert!(front_side(&table, north_player, pos, [0.0, 64.0, -0.5]));
        let wall = wall_state_for(&table, "minecraft:oak_wall_sign", "south", false).unwrap();
        assert!(front_side(&table, wall, pos, [0.5, 64.0, 2.0]));
        assert!(!front_side(&table, wall, pos, [0.5, 64.0, -2.0]));
        let wall = wall_state_for(&table, "minecraft:oak_wall_sign", "east", false).unwrap();
        assert!(front_side(&table, wall, pos, [2.0, 64.0, 0.5]));
        assert!(!front_side(&table, wall, pos, [-2.0, 64.0, 0.5]));
    }

    #[test]
    fn applicators_colour_glow_and_wax_signs() {
        assert_eq!(dye_id("minecraft:white_dye"), Some(0));
        assert_eq!(dye_id("minecraft:red_dye"), Some(14));
        assert_eq!(dye_id("minecraft:black_dye"), Some(15));
        assert_eq!(dye_id("minecraft:lime_concrete"), None);
        let mut sign = LocalSign::default();
        assert_eq!(sign.front.color, 15);
        // Empty text cannot be dyed or made to glow, but honeycomb still waxes it.
        assert_eq!(apply_item(&mut sign, true, "minecraft:red_dye"), None);
        assert_eq!(apply_item(&mut sign, true, "minecraft:glow_ink_sac"), None);
        sign.front.set_lines(["hello".into(), "world".into(), "".into(), "".into()]);
        assert_eq!(apply_item(&mut sign, true, "minecraft:red_dye"), Some(0));
        assert_eq!(sign.front.color, 14);
        assert_eq!(sign.back.color, 15);
        assert_eq!(apply_item(&mut sign, true, "minecraft:glow_ink_sac"), Some(1));
        assert!(sign.front.glowing);
        assert!(!sign.back.glowing);
        assert_eq!(apply_item(&mut sign, false, "minecraft:red_dye"), None);
        assert_eq!(apply_item(&mut sign, false, "minecraft:honeycomb"), Some(2));
        assert!(sign.waxed);
        assert_eq!(apply_item(&mut sign, true, "minecraft:blue_dye"), None);
        assert_eq!(apply_sound(0), "minecraft:item.dye.use");
        assert_eq!(apply_sound(1), "minecraft:item.glow_ink_sac.use");
        assert_eq!(apply_sound(2), "minecraft:item.honeycomb.wax_on");
        assert_eq!(WAXED_INTERACT_FAIL, "minecraft:block.sign.waxed_interact_fail");
    }
}
