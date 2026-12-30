//! Single-player beds (26.4 AbstractBedBlock / BedBlock / StrawBedBlock).
//!
//! Beds are two-block placements: the foot sits in the clicked cell and the head
//! in the player's horizontal facing direction. Both halves share facing and an
//! occupied flag; removing either half removes the other without a second item
//! drop. Right-clicking an empty bed sleeps through the night (12542..=23460).
//! Straw beds additionally break when the player leaves the bed. Real player
//! pose, respawn points, explosions for bad respawns and villager kicking are
//! not modelled.

use std::collections::HashSet;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const BED_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// All 26.4 bed blocks (16 dye colours plus straw beds).
pub fn is_bed(name: &str) -> bool {
    let Some(short) = name.strip_prefix("minecraft:").or(Some(name)) else { return false; };
    if short == "straw_bed" {
        return true;
    }
    BED_COLORS
        .iter()
        .any(|color| short.strip_prefix(color).and_then(|rest| rest.strip_prefix('_')).map(|rest| rest == "bed").unwrap_or(false))
}

fn prop<'a>(table: &'a BlockStateTable, state: u32, key: &str) -> &'a str {
    parse_props(table.variant_key(state)).get(key).copied().unwrap_or("")
}

fn facing_offset(facing: &str) -> Option<[i32; 3]> {
    match facing {
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "west" => Some([-1, 0, 0]),
        "east" => Some([1, 0, 0]),
        _ => None,
    }
}

pub fn is_occupied(table: &BlockStateTable, state: u32) -> bool {
    prop(table, state, "occupied") == "true"
}

/// The matching other half (foot ↔ head) of the same bed block, if present.
pub fn other_part(
    world: &World,
    table: &BlockStateTable,
    pos: [i32; 3],
) -> Option<([i32; 3], u32)> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state)?;
    if !is_bed(name) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    let facing = *props.get("facing")?;
    let part = *props.get("part")?;
    if part != "head" && part != "foot" {
        return None;
    }
    let offset = facing_offset(facing)?;
    let (dx, dz) = if part == "foot" { (offset[0], offset[2]) } else { (-offset[0], -offset[2]) };
    let other_pos = [pos[0] + dx, pos[1], pos[2] + dz];
    let other_state = world.block_state(other_pos[0], other_pos[1], other_pos[2]);
    let other_name = table.block_name(other_state)?;
    if other_name != name {
        return None;
    }
    let other_part = prop(table, other_state, "part");
    if other_part == part || (other_part != "head" && other_part != "foot") {
        return None;
    }
    Some((other_pos, other_state))
}

/// Result of a 26.4 AbstractBedBlock.getStateForPlacement + setPlacedBy pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedPlacement {
    pub foot: u32,
    pub head_pos: [i32; 3],
    pub head: u32,
}

/// Placement of a bed item: foot at pos and head one cell in the player's
/// horizontal facing direction (yaw direction), if the head cell is replaceable.
pub fn placement(
    world: &World,
    table: &BlockStateTable,
    item: &str,
    pos: [i32; 3],
    yaw: f32,
) -> Option<BedPlacement> {
    if !is_bed(item) {
        return None;
    }
    let facing = crate::bell::facing_from_yaw(yaw);
    let offset = facing_offset(facing)?;
    let head_pos = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    let head_now = world.block_state(head_pos[0], head_pos[1], head_pos[2]);
    if !crate::scaffold::is_replaceable(table, head_now) {
        return None;
    }
    let foot = table.find_state(item, &[("facing", facing), ("part", "foot"), ("occupied", "false")])?;
    let head = table.find_state(item, &[("facing", facing), ("part", "head"), ("occupied", "false")])?;
    if foot == 0 || head == 0 {
        return None;
    }
    Some(BedPlacement { foot, head_pos, head })
}

/// Outcome of right-clicking a bed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SleepOutcome {
    /// Chat/overlay message; None for an incomplete bed (26.4 returns CONSUME silently).
    pub message: Option<&'static str>,
    pub slept: bool,
    /// Blocks removed after waking (straw beds break on leave).
    pub clear: Vec<[i32; 3]>,
    pub sound: Option<&'static str>,
}

/// 26.4 AbstractBedBlock.useWithoutItem/onStopSleeping local simplification.
pub fn sleep(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    day_time: &mut f64,
) -> SleepOutcome {
    let empty = SleepOutcome { message: None, slept: false, clear: Vec::new(), sound: None };
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return empty; };
    if !is_bed(name) {
        return empty;
    }
    let Some((other, _)) = other_part(world, table, pos) else { return empty; };
    let part = prop(table, state, "part");
    let head_pos = if part == "head" { pos } else { other };
    let head_state = world.block_state(head_pos[0], head_pos[1], head_pos[2]);
    if is_occupied(table, head_state) {
        return SleepOutcome { message: Some("这张床已被占用"), ..empty };
    }
    if !crate::local_sleep(day_time) {
        return SleepOutcome { message: Some("只能在夜晚睡觉"), ..empty };
    }
    let mut clear = Vec::new();
    let mut sound = None;
    if name == "minecraft:straw_bed" {
        clear.push(pos);
        if other != pos {
            clear.push(other);
        }
        sound = Some("minecraft:block.straw_bed.break_leave");
    }
    SleepOutcome { message: Some("已睡到天亮"), slept: true, clear, sound }
}

/// Single-player orphan cleanup: a bed half whose partner vanished is removed
/// (26.4 updateShape returns AIR). Returns true if pos was cleared.
pub fn clear_orphan(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    beds: &mut HashSet<[i32; 3]>,
) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    if !table.block_name(state).map(is_bed).unwrap_or(false) {
        beds.remove(&pos);
        return false;
    }
    if other_part(world, table, pos).is_some() {
        return false;
    }
    beds.remove(&pos);
    world.set_block_state(pos[0], pos[1], pos[2], 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World) {
        let table = BlockStateTable::load();
        let mut world = World::default();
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
        (table, world)
    }

    fn put_bed(table: &BlockStateTable, world: &mut World, pos: [i32; 3], color: &str, placement: BedPlacement) {
        let name = format!("minecraft:{color}_bed");
        let foot = table.find_state(&name, &[("facing", prop(table, placement.foot, "facing")), ("part", "foot"), ("occupied", "false")]).unwrap();
        world.set_block_state(pos[0], pos[1], pos[2], foot);
        world.set_block_state(placement.head_pos[0], placement.head_pos[1], placement.head_pos[2], placement.head);
    }

    #[test]
    fn bed_placement_follows_yaw_and_checks_head_space() {
        let (table, mut world) = test_world();
        let placed = placement(&world, table, "minecraft:red_bed", [5, 70, 5], 0.0).unwrap();
        assert_eq!(prop(table, placed.foot, "facing"), "south");
        assert_eq!(prop(table, placed.foot, "part"), "foot");
        assert_eq!(prop(table, placed.foot, "occupied"), "false");
        assert_eq!(placed.head_pos, [5, 70, 6]);
        assert_eq!(prop(table, placed.head, "part"), "head");
        assert_eq!(prop(table, placed.head, "facing"), "south");
        let west = placement(&world, table, "minecraft:blue_bed", [5, 70, 5], 90.0).unwrap();
        assert_eq!(prop(table, west.foot, "facing"), "west");
        assert_eq!(west.head_pos, [4, 70, 5]);
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(5, 70, 6, stone);
        assert!(placement(&world, table, "minecraft:red_bed", [5, 70, 5], 0.0).is_none());
        assert!(placement(&world, table, "minecraft:stone", [5, 70, 5], 0.0).is_none());
        assert!(is_bed("minecraft:straw_bed"));
        assert!(is_bed("minecraft:light_gray_bed"));
        assert!(!is_bed("minecraft:bedrock"));
        assert!(!is_bed("minecraft:flower_bed"));
    }

    #[test]
    fn bed_parts_link_and_broken_half_has_no_partner() {
        let (table, mut world) = test_world();
        let placed = placement(&world, table, "minecraft:red_bed", [5, 70, 5], 0.0).unwrap();
        put_bed(table, &mut world, [5, 70, 5], "red", placed);
        let (other, other_state) = other_part(&world, table, [5, 70, 5]).unwrap();
        assert_eq!(other, [5, 70, 6]);
        assert_eq!(other_state, placed.head);
        let (back, back_state) = other_part(&world, table, [5, 70, 6]).unwrap();
        assert_eq!(back, [5, 70, 5]);
        assert_eq!(back_state, placed.foot);
        world.set_block_state(5, 70, 6, 0);
        assert!(other_part(&world, table, [5, 70, 5]).is_none());
        let mut beds = HashSet::from([[5, 70, 5]]);
        assert!(clear_orphan(&mut world, table, [5, 70, 5], &mut beds));
        assert_eq!(world.block_state(5, 70, 5), 0);
        assert!(beds.is_empty());
    }

    #[test]
    fn sleeping_checks_occupancy_and_night_and_breaks_straw_beds() {
        let (table, mut world) = test_world();
        let placed = placement(&world, table, "minecraft:red_bed", [5, 70, 5], 0.0).unwrap();
        put_bed(table, &mut world, [5, 70, 5], "red", placed);
        let mut day_time = 6000.0;
        let refused = sleep(&mut world, table, [5, 70, 5], &mut day_time);
        assert!(!refused.slept);
        assert_eq!(refused.message, Some("只能在夜晚睡觉"));
        assert_eq!(day_time, 6000.0);
        day_time = 18000.0;
        let head_occupied = table.find_state("minecraft:red_bed", &[("facing", "south"), ("part", "head"), ("occupied", "true")]).unwrap();
        world.set_block_state(5, 70, 6, head_occupied);
        let busy = sleep(&mut world, table, [5, 70, 5], &mut day_time);
        assert!(!busy.slept);
        assert_eq!(busy.message, Some("这张床已被占用"));
        assert_eq!(day_time, 18000.0);
        world.set_block_state(5, 70, 6, placed.head);
        let ok = sleep(&mut world, table, [5, 70, 6], &mut day_time);
        assert!(ok.slept);
        assert_eq!(ok.message, Some("已睡到天亮"));
        assert_eq!(day_time, 24000.0);
        assert!(ok.clear.is_empty());
        // mismatched colour is not a valid bed pair
        let mut day = 18000.0;
        let blue = placement(&world, table, "minecraft:blue_bed", [8, 70, 5], 0.0).unwrap();
        world.set_block_state(8, 70, 5, blue.foot);
        let red_head = table.find_state("minecraft:red_bed", &[("facing", "south"), ("part", "head"), ("occupied", "false")]).unwrap();
        world.set_block_state(8, 70, 6, red_head);
        let invalid = sleep(&mut world, table, [8, 70, 5], &mut day);
        assert!(!invalid.slept);
        assert_eq!(invalid.message, None);
        assert_eq!(day, 18000.0);
        // straw beds disappear on waking, with their leave sound
        let straw = placement(&world, table, "minecraft:straw_bed", [10, 70, 5], 0.0).unwrap();
        let straw_foot = table.find_state("minecraft:straw_bed", &[("facing", "south"), ("part", "foot"), ("occupied", "false")]).unwrap();
        let straw_head = table.find_state("minecraft:straw_bed", &[("facing", "south"), ("part", "head"), ("occupied", "false")]).unwrap();
        world.set_block_state(10, 70, 5, straw_foot);
        world.set_block_state(10, 70, 6, straw_head);
        let mut day = 18000.0;
        let straw_out = sleep(&mut world, table, [10, 70, 5], &mut day);
        assert!(straw_out.slept);
        assert_eq!(straw_out.clear, vec![[10, 70, 5], [10, 70, 6]]);
        assert_eq!(straw_out.sound, Some("minecraft:block.straw_bed.break_leave"));
        assert_ne!(straw.head, 0);
    }
}
