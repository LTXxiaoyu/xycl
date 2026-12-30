//! Single-player target blocks (26.4 `TargetBlock`).
//!
//! A projectile hitting the block face sets the blockstate `power` to a value
//! from 1 to 15 based on how close the hit point is to the face centre, then
//! resets to 0 after 20 ticks for arrows and 8 ticks for every other projectile.
//! The output is the blockstate's own signal strength; it is not saved in the
//! local save beyond the blockstate itself (a power value at save time is kept).

use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

pub fn is_target(name: &str) -> bool {
    name == "minecraft:target"
}

/// Axis of a face normal: 0 = X, 1 = Y, 2 = Z.
pub fn face_axis(normal: [f64; 3]) -> Option<u8> {
    if normal[0] != 0.0 { Some(0) } else if normal[1] != 0.0 { Some(1) } else if normal[2] != 0.0 { Some(2) } else { None }
}

/// 26.4 `TargetBlock.getRedstoneStrength`: maximum distance from the face
/// centre on the two axes perpendicular to the hit face drives the power.
pub fn hit_power(axis: u8, hit: [f64; 3]) -> u8 {
    let fx = (hit[0] - hit[0].floor() - 0.5).abs();
    let fy = (hit[1] - hit[1].floor() - 0.5).abs();
    let fz = (hit[2] - hit[2].floor() - 0.5).abs();
    let distance = match axis {
        1 => fx.max(fz),
        2 => fx.max(fy),
        _ => fy.max(fz),
    };
    let strength = (15.0 * ((0.5 - distance) / 0.5).clamp(0.0, 1.0)).ceil().max(1.0);
    strength.clamp(1.0, 15.0) as u8
}

/// Arrows keep the target powered for 20 ticks; other projectiles for 8.
pub fn duration_for_kind(kind: u8) -> u64 {
    if kind == 5 { 20 } else { 8 }
}

pub fn has_scheduled_tick(world: &World, pos: [i32; 3]) -> bool {
    world.scheduled_ticks.iter().any(|&(_, p)| p == pos)
}

/// `TargetBlock.updateRedstoneOutput`: stores the new power and schedules the
/// reset unless the block already has a pending tick, in which case the hit is
/// ignored. Returns the new state when it changed.
pub fn hit_target(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    state: u32,
    hit: [f64; 3],
    axis: u8,
    kind: u8,
) -> Option<u32> {
    if !table.block_name(state).map(is_target).unwrap_or(false) {
        return None;
    }
    if has_scheduled_tick(world, pos) {
        return None;
    }
    let power = hit_power(axis, hit).to_string();
    let next = table.state_with(state, &[("power", power.as_str())])?;
    if next != state && world.set_block_state(pos[0], pos[1], pos[2], next) {
        crate::redstone::schedule(world, pos, duration_for_kind(kind));
        Some(next)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_render::blockstate::parse_props;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer, World};

    fn test_table() -> &'static BlockStateTable {
        BlockStateTable::load()
    }

    fn test_world() -> World {
        let mut world = World::default();
        let sections = (0..24)
            .map(|_| ChunkSection {
                non_empty_blocks: 0,
                fluid_count: 0,
                states: PalettedContainer::from_values(&[0; 4096]),
                biomes: PalettedContainer::from_values(&[0]),
            })
            .collect();
        world.insert_chunk(Chunk {
            x: 0,
            z: 0,
            heightmaps: Default::default(),
            sections,
            block_entities: Vec::new(),
            light: None,
            sky_light: vec![None; 24],
            block_light: vec![None; 24],
        });
        world
    }

    #[test]
    fn target_center_and_edges_follow_26_4() {
        assert_eq!(hit_power(1, [0.5, 70.0, 0.5]), 15);
        assert_eq!(hit_power(1, [0.5, 70.0, 0.0]), 1);
        assert_eq!(hit_power(1, [0.0, 70.0, 0.0]), 1);
        assert_eq!(hit_power(1, [0.25, 70.0, 0.5]), 8);
        assert_eq!(hit_power(2, [0.5, 70.5, 0.5]), 15);
        assert_eq!(hit_power(2, [0.5, 70.25, 0.5]), 8);
        assert_eq!(hit_power(0, [0.0, 70.5, 0.5]), 15);
        assert_eq!(hit_power(0, [0.0, 70.75, 0.5]), 8);
        assert_eq!(face_axis([-1.0, 0.0, 0.0]), Some(0));
        assert_eq!(face_axis([0.0, 1.0, 0.0]), Some(1));
        assert_eq!(face_axis([0.0, 0.0, 1.0]), Some(2));
        assert_eq!(face_axis([0.0, 0.0, 0.0]), None);
        assert_eq!(duration_for_kind(5), 20);
        for kind in [0u8, 1, 2, 3, 4, 6] {
            assert_eq!(duration_for_kind(kind), 8);
        }
    }

    #[test]
    fn target_hit_sets_power_and_ignores_hits_while_ticking() {
        let table = test_table();
        let mut world = test_world();
        let target = table.find_state("minecraft:target", &[]).expect("target state");
        assert!(world.set_block_state(4, 70, 4, target));
        let hit = hit_target(&mut world, table, [4, 70, 4], target, [4.5, 70.0, 4.5], 1, 0).unwrap();
        assert_eq!(parse_props(table.variant_key(hit)).get("power").copied(), Some("15"));
        assert_eq!(crate::redstone::source_power(table, hit), 15);
        assert!(has_scheduled_tick(&world, [4, 70, 4]));
        // A hit while the block already has a pending reset tick is ignored.
        assert!(hit_target(&mut world, table, [4, 70, 4], hit, [4.0, 70.0, 4.0], 1, 5).is_none());
        assert_eq!(parse_props(table.variant_key(world.block_state(4, 70, 4))).get("power").copied(), Some("15"));
        // Once the schedule fires the power resets to zero.
        world.game_time = 8;
        let _ = crate::redstone::update(&mut world, table, &[(4, 70, 4)]);
        let after = world.block_state(4, 70, 4);
        assert_eq!(parse_props(table.variant_key(after)).get("power").copied(), Some("0"));
        assert_eq!(crate::redstone::source_power(table, after), 0);
    }
}
