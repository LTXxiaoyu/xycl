//! Single-player signs (26.4 standing and wall signs).
//!
//! Text, colour, glowing and waxed state live in block-entity style side data
//! (the client blockstate only carries `rotation`, `facing` and `waterlogged`).
//! Metal hanging signs are not implemented yet.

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
    is_standing_sign(name) || is_wall_sign(name)
}

pub fn is_hanging_sign(name: &str) -> bool {
    name.contains("hanging_sign")
}

/// Sign item for a standing/wall sign block (wall signs drop their standing item);
/// hanging signs return None.
pub fn drop_item(block: &str) -> Option<String> {
    if is_wall_sign(block) {
        Some(block.replacen("_wall_sign", "_sign", 1))
    } else if is_standing_sign(block) {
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
    if is_wall_sign(name) {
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
        assert!(!is_sign("minecraft:oak_hanging_sign"));
        assert!(!is_sign("minecraft:oak_wall_hanging_sign"));
        assert!(is_hanging_sign("minecraft:oak_hanging_sign"));
        assert!(is_sign_item("minecraft:oak_sign"));
        assert!(!is_sign_item("minecraft:oak_hanging_sign"));
        assert_eq!(drop_item("minecraft:spruce_wall_sign"), Some("minecraft:spruce_sign".to_string()));
        assert_eq!(drop_item("minecraft:pale_oak_sign"), Some("minecraft:pale_oak_sign".to_string()));
        assert_eq!(drop_item("minecraft:oak_hanging_sign"), None);
        assert_eq!(wall_block_for("minecraft:oak_sign"), Some("minecraft:oak_wall_sign".to_string()));
        for wood in SIGN_WOODS {
            let standing = format!("minecraft:{wood}_sign");
            let wall = format!("minecraft:{wood}_wall_sign");
            let s = standing_state_for(&table, &standing, 0, false).unwrap();
            assert!(table.variant_key(s).contains("rotation=0"), "{wood}");
            let w = wall_state_for(&table, &wall, "north", false).unwrap();
            assert!(table.variant_key(w).contains("facing=north"), "{wood}");
        }
        assert!(standing_state(&table, 8).is_some());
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
