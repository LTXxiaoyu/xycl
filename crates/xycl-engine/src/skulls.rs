//! Single-player skulls and heads (26.4 `SkullBlock` / `WallSkullBlock`).
//!
//! Skulls have no placement support requirement (`canSurvive` is the default
//! `true`), store their orientation in the block state (`rotation` on the
//! floor, `facing` on a wall) and mirror adjacent redstone power into the
//! `powered` property. They do not emit redstone signal themselves.

use xycl_render::blockstate::BlockStateTable;

/// `(standing block / item, wall block)` for the seven 26.4 skull types.
pub const SKULLS: [(&str, &str); 7] = [
    ("minecraft:skeleton_skull", "minecraft:skeleton_wall_skull"),
    ("minecraft:wither_skeleton_skull", "minecraft:wither_skeleton_wall_skull"),
    ("minecraft:player_head", "minecraft:player_wall_head"),
    ("minecraft:zombie_head", "minecraft:zombie_wall_head"),
    ("minecraft:creeper_head", "minecraft:creeper_wall_head"),
    ("minecraft:piglin_head", "minecraft:piglin_wall_head"),
    ("minecraft:dragon_head", "minecraft:dragon_wall_head"),
];

pub fn is_skull(name: &str) -> bool {
    SKULLS.iter().any(|(standing, wall)| *standing == name || *wall == name)
}

pub fn is_skull_item(item: &str) -> bool {
    SKULLS.iter().any(|(standing, _)| *standing == item)
}

pub fn wall_block_for(item: &str) -> Option<&'static str> {
    SKULLS.iter().find(|(standing, _)| *standing == item).map(|(_, wall)| *wall)
}

/// Both standing and wall skull blocks drop the standing skull item
/// (26.4 loot tables do not require a tool).
pub fn drop_item(block: &str) -> Option<&'static str> {
    SKULLS.iter().find(|(standing, wall)| *standing == block || *wall == block).map(|(standing, _)| *standing)
}

/// `RotationSegment.convertToSegment(player yaw)` in 26.4:
/// `SegmentedAnglePrecision(4).fromDegrees` = round(yaw * 16 / 360) & 15.
/// Note the renderer angles the skull directly with this segment (0 faces
/// north, so a skull placed while looking south faces the player).
pub fn rotation_from_yaw(yaw: f32) -> u32 {
    ((yaw * 16.0 / 360.0 + 0.5).floor() as i32 & 15) as u32
}

/// `WallSkullBlock.getStateForPlacement` sets FACING to the outward normal of
/// the clicked face (`direction.getOpposite()`), unlike wall signs.
pub fn facing_from_off(off: (i32, i32, i32)) -> Option<&'static str> {
    match off {
        (1, 0, 0) => Some("east"),
        (-1, 0, 0) => Some("west"),
        (0, 0, 1) => Some("south"),
        (0, 0, -1) => Some("north"),
        _ => None,
    }
}

/// Placement state for a skull item clicked on a block face (`off` is the
/// clicked face offset: top = (0,1,0), horizontal = wall placement, bottom
/// unsupported). Returns 0 when no state applies.
pub fn placement_state(table: &BlockStateTable, item: &str, off: (i32, i32, i32), yaw: f32) -> u32 {
    if !is_skull_item(item) {
        return 0;
    }
    if off == (0, 1, 0) {
        let rotation = rotation_from_yaw(yaw).to_string();
        table.find_state(item, &[("rotation", &rotation), ("powered", "false")]).unwrap_or(0)
    } else if let Some(facing) = facing_from_off(off) {
        wall_block_for(item)
            .and_then(|wall| table.find_state(wall, &[("facing", facing), ("powered", "false")]))
            .unwrap_or(0)
    } else {
        0
    }
}

/// `AbstractSkullBlock.neighborChanged`: mirror adjacent power into POWERED.
pub fn state_with_powered(table: &BlockStateTable, state: u32, powered: bool) -> Option<u32> {
    table.state_with(state, &[("powered", if powered { "true" } else { "false" })])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skull_items_map_to_standing_blocks_and_wall_drops() {
        for (standing, wall) in SKULLS {
            assert!(is_skull(standing) && is_skull(wall));
            assert!(is_skull_item(standing) && !is_skull_item(wall));
            assert_eq!(wall_block_for(standing), Some(wall));
            assert_eq!(drop_item(standing), Some(standing));
            assert_eq!(drop_item(wall), Some(standing));
        }
        assert!(!is_skull("minecraft:skeleton_skull_banner_pattern"));
        assert_eq!(drop_item("minecraft:stone"), None);
    }

    #[test]
    fn skull_placement_rotation_and_facing_follow_26_4() {
        let table = BlockStateTable::load();
        for (standing, wall) in SKULLS {
            let top = placement_state(&table, standing, (0, 1, 0), 0.0);
            assert_eq!(table.block_name(top), Some(standing));
            assert_eq!(table.find_state(standing, &[("rotation", "0"), ("powered", "false")]).unwrap(), top);
            // yaw 0 looks south: segment 0 (north); yaw 90 -> 4, 180 -> 8, -90 -> 12.
            assert_eq!(table.block_name(placement_state(&table, standing, (0, 1, 0), 90.0)), Some(standing));
            assert_eq!(placement_state(&table, standing, (0, 1, 0), 90.0), table.find_state(standing, &[("rotation", "4"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, 1, 0), 180.0), table.find_state(standing, &[("rotation", "8"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, 1, 0), -90.0), table.find_state(standing, &[("rotation", "12"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, 1, 0), 360.0), top);
            // Side placement uses the clicked face normal as FACING.
            let east = placement_state(&table, standing, (1, 0, 0), 0.0);
            assert_eq!(table.block_name(east), Some(wall));
            assert_eq!(east, table.find_state(wall, &[("facing", "east"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (-1, 0, 0), 0.0), table.find_state(wall, &[("facing", "west"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, 0, 1), 0.0), table.find_state(wall, &[("facing", "south"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, 0, -1), 0.0), table.find_state(wall, &[("facing", "north"), ("powered", "false")]).unwrap());
            assert_eq!(placement_state(&table, standing, (0, -1, 0), 0.0), 0);
        }
        assert_eq!(placement_state(&table, "minecraft:stone", (0, 1, 0), 0.0), 0);
    }

    #[test]
    fn skull_powered_state_toggles_both_orientations() {
        let table = BlockStateTable::load();
        let standing = placement_state(&table, "minecraft:dragon_head", (0, 1, 0), 0.0);
        let on = state_with_powered(&table, standing, true).unwrap();
        assert_eq!(on, table.find_state("minecraft:dragon_head", &[("rotation", "0"), ("powered", "true")]).unwrap());
        let wall = placement_state(&table, "minecraft:player_head", (0, 0, -1), 0.0);
        let wall_on = state_with_powered(&table, wall, true).unwrap();
        assert_eq!(wall_on, table.find_state("minecraft:player_wall_head", &[("facing", "north"), ("powered", "true")]).unwrap());
    }
}
