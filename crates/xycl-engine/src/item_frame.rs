//! Single-player item frames and glow item frames (26.4 translation).
//!
//! A frame is a hanging entity attached to a solid/diode block: the entity sits
//! in an air block, its `direction` is the clicked face and its support is the
//! block one step in the opposite direction. The frame holds a single item,
//! rotates it in 8 steps and exposes a comparator signal (`rotation % 8 + 1`).

use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

use crate::LocalStack;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemFrame {
    pub glow: bool,
    pub item: Option<LocalStack>,
    pub rotation: u8,
}

#[derive(Clone, PartialEq, Debug)]
pub enum FrameInteract {
    Pass,
    Inserted,
    Rotated,
}

pub enum FrameAttack {
    TakeItem(Option<LocalStack>),
    Break,
}

pub fn is_frame_item(name: &str) -> bool {
    matches!(name, "minecraft:item_frame" | "minecraft:glow_item_frame")
}

pub fn frame_item(glow: bool) -> &'static str {
    if glow { "minecraft:glow_item_frame" } else { "minecraft:item_frame" }
}

/// 26.4 Direction 3D data values: down, up, north, south, west, east.
pub fn dir_vec(dir: u8) -> [i32; 3] {
    match dir {
        0 => [0, -1, 0],
        1 => [0, 1, 0],
        2 => [0, 0, -1],
        3 => [0, 0, 1],
        4 => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

pub fn face_dir(face: i32) -> Option<u8> {
    if (0..=5).contains(&face) { Some(face as u8) } else { None }
}

pub fn is_horizontal(dir: u8) -> bool {
    matches!(dir, 2 | 3 | 4 | 5)
}

pub fn has_framed_map(frame: &ItemFrame) -> bool {
    frame.item.as_ref().and_then(|s| s.components.map_id).is_some()
}

/// 26.4 `ItemFrame.createBoundingBox` (entity block position = frame cell).
pub fn bounds(pos: [i32; 3], dir: u8, framed_map: bool) -> ([f64; 3], [f64; 3]) {
    let d = dir_vec(dir);
    let center = [
        pos[0] as f64 + 0.5 - d[0] as f64 * 0.46875,
        pos[1] as f64 + 0.5 - d[1] as f64 * 0.46875,
        pos[2] as f64 + 0.5 - d[2] as f64 * 0.46875,
    ];
    let width = if framed_map { 1.0 } else { 0.75 };
    let x_size = if d[0] != 0 { 0.0625 } else { width };
    let y_size = if d[1] != 0 { 0.0625 } else { width };
    let z_size = if d[2] != 0 { 0.0625 } else { width };
    let min = [center[0] - x_size / 2.0, center[1] - y_size / 2.0, center[2] - z_size / 2.0];
    let max = [center[0] + x_size / 2.0, center[1] + y_size / 2.0, center[2] + z_size / 2.0];
    (min, max)
}

fn ray_box(origin: [f64; 3], dir: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f64> {
    let mut tmin = 0.0_f64;
    let mut tmax = f64::INFINITY;
    for axis in 0..3 {
        if dir[axis].abs() < 1e-9 {
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let mut t1 = (min[axis] - origin[axis]) / dir[axis];
        let mut t2 = (max[axis] - origin[axis]) / dir[axis];
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    Some(tmin)
}

/// Closest frame hit by a ray within `max_dist`.
pub fn raycast(frames: &std::collections::HashMap<([i32; 3], u8), ItemFrame>, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<(([i32; 3], u8), f64)> {
    raycast_ignoring(frames, origin, dir, max_dist, |_| false)
}

pub fn raycast_ignoring<F: Fn(([i32; 3], u8)) -> bool>(frames: &std::collections::HashMap<([i32; 3], u8), ItemFrame>, origin: [f64; 3], dir: [f64; 3], max_dist: f64, ignore: F) -> Option<(([i32; 3], u8), f64)> {
    let mut best: Option<(([i32; 3], u8), f64)> = None;
    for (key, frame) in frames {
        if ignore(*key) {
            continue;
        }
        let (min, max) = bounds(key.0, key.1, has_framed_map(frame));
        if let Some(t) = ray_box(origin, dir, min, max) {
            if t <= max_dist && best.map_or(true, |(_, best_t)| t < best_t) {
                best = Some((*key, t));
            }
        }
    }
    best
}

/// 26.4 `ItemFrame.survives`: supported by a solid block (or a horizontal diode)
/// and the frame's own block cell has no colliding block.
pub fn survives(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], dir: u8) -> bool {
    let d = dir_vec(dir);
    let support = [pos[0] - d[0], pos[1] - d[1], pos[2] - d[2]];
    let support_state = world.block_state(support[0], support[1], support[2]);
    let support_solid = solids.get(support_state as usize).copied().unwrap_or(false)
        || (is_horizontal(dir) && matches!(table.block_name(support_state), Some("minecraft:repeater") | Some("minecraft:comparator")));
    let own = world.block_state(pos[0], pos[1], pos[2]);
    let own_blocked = solids.get(own as usize).copied().unwrap_or(false);
    support_solid && !own_blocked
}

pub fn can_place(world: &World, table: &BlockStateTable, solids: &[bool], frames: &std::collections::HashMap<([i32; 3], u8), ItemFrame>, pos: [i32; 3], dir: u8) -> bool {
    if !(-64..320).contains(&pos[1]) {
        return false;
    }
    if frames.keys().any(|(p, _)| *p == pos) {
        return false;
    }
    survives(world, table, solids, pos, dir)
}

/// 26.4 `ItemFrame.interact` (server side): an occupied frame always rotates; an
/// empty frame accepts one held item; an empty hand on an empty frame is PASS.
pub fn interact(frame: &mut ItemFrame, held: Option<&LocalStack>) -> FrameInteract {
    if frame.item.is_some() {
        frame.rotation = (frame.rotation.wrapping_add(1)) % 8;
        FrameInteract::Rotated
    } else if let Some(stack) = held.filter(|s| s.count > 0) {
        let mut inserted = stack.clone();
        inserted.count = 1;
        frame.item = Some(inserted);
        FrameInteract::Inserted
    } else {
        FrameInteract::Pass
    }
}

/// 26.4 `ItemFrame.hurtServer`: an occupied frame drops only its item; an empty
/// frame is destroyed (drops the frame item).
pub fn attack(frame: &mut ItemFrame) -> FrameAttack {
    if let Some(stack) = frame.item.take() {
        FrameAttack::TakeItem(Some(stack))
    } else {
        FrameAttack::Break
    }
}

pub fn analog_output(frame: &ItemFrame) -> u8 {
    if frame.item.as_ref().map(|s| s.count > 0).unwrap_or(false) {
        frame.rotation % 8 + 1
    } else {
        0
    }
}

pub fn play_event(glow: bool, kind: &str) -> String {
    let prefix = if glow { "minecraft:entity.glow_item_frame" } else { "minecraft:entity.item_frame" };
    format!("{}.{}", prefix, kind)
}

pub fn drop_pos(pos: [i32; 3], dir: u8) -> [f64; 3] {
    let d = dir_vec(dir);
    [
        pos[0] as f64 + 0.5 - d[0] as f64 * 0.46875 + d[0] as f64 * 0.15,
        pos[1] as f64 + 0.5 - d[1] as f64 * 0.46875 + if dir == 0 { -0.25 } else { 0.0 },
        pos[2] as f64 + 0.5 - d[2] as f64 * 0.46875 + d[2] as f64 * 0.15,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_render::blockstate::BlockStateTable;

    fn stack(item: &str) -> LocalStack {
        LocalStack { item: item.to_string(), state: 0, count: 1, damage: 0, components: Default::default() }
    }

    fn test_world() -> World {
        let mut world = World::default();
        let sections = (0..24)
            .map(|_| xycl_game::world::ChunkSection {
                non_empty_blocks: 0,
                fluid_count: 0,
                states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
                biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
            })
            .collect();
        world.insert_chunk(xycl_game::world::Chunk {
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
    fn item_frame_placement_directions_and_bounds_follow_26_4() {
        assert_eq!(dir_vec(0), [0, -1, 0]);
        assert_eq!(dir_vec(3), [0, 0, 1]);
        assert_eq!(face_dir(5), Some(5));
        assert_eq!(face_dir(6), None);
        let (min, max) = bounds([4, 70, 5], 3, false);
        assert!((min[2] - (5.5 - 0.46875 - 0.03125)).abs() < 1e-6);
        assert!((max[2] - (5.5 - 0.46875 + 0.03125)).abs() < 1e-6);
        assert!(((max[0] - min[0]) - 0.75).abs() < 1e-6);
        let (min, max) = bounds([4, 70, 5], 3, true);
        assert!(((max[0] - min[0]) - 1.0).abs() < 1e-6 && ((max[1] - min[1]) - 1.0).abs() < 1e-6);
        let (min, max) = bounds([4, 70, 5], 1, false);
        assert!(((max[1] - min[1]) - 0.0625).abs() < 1e-6);
    }

    #[test]
    fn item_frame_raycast_hits_its_box() {
        let mut frames = std::collections::HashMap::new();
        frames.insert(([4, 70, 5], 3), ItemFrame::default());
        // facing south entity sits almost against its north support (z = 5.03 in the cell).
        let hit = raycast(&frames, [4.5, 70.5, 4.0], [0.0, 0.0, 1.0], 5.0);
        assert!(hit.is_some());
        let (key, t) = hit.unwrap();
        assert_eq!(key, ([4, 70, 5], 3));
        assert!(t > 0.4 && t < 1.1);
        assert!(raycast(&frames, [4.5, 70.5, 6.0], [0.0, 0.0, 1.0], 5.0).is_none());
    }

    #[test]
    fn item_frame_interact_rotates_after_insert_and_attack_takes_item() {
        let mut frame = ItemFrame::default();
        assert_eq!(interact(&mut frame, None), FrameInteract::Pass);
        let diamond = stack("minecraft:diamond");
        assert_eq!(interact(&mut frame, Some(&diamond)), FrameInteract::Inserted);
        assert_eq!(frame.item.as_ref().unwrap().count, 1);
        assert_eq!(analog_output(&frame), 1);
        assert_eq!(interact(&mut frame, Some(&diamond)), FrameInteract::Rotated);
        assert_eq!(analog_output(&frame), 2);
        for _ in 0..7 {
            assert_eq!(interact(&mut frame, Some(&diamond)), FrameInteract::Rotated);
        }
        assert_eq!(analog_output(&frame), 1);
        match attack(&mut frame) {
            FrameAttack::TakeItem(Some(taken)) => assert_eq!(taken.item, "minecraft:diamond"),
            _ => panic!("occupied frame must drop its item"),
        }
        assert_eq!(analog_output(&frame), 0);
        assert!(matches!(attack(&mut frame), FrameAttack::Break));
    }

    #[test]
    fn item_frame_support_requires_solid_or_horizontal_diode() {
        let table = BlockStateTable::load();
        let mut world = test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        let repeater = table.find_state("minecraft:repeater", &[]).unwrap();
        let mut solids = vec![false; table.len()];
        solids[stone as usize] = true;
        world.set_block_state(4, 69, 5, stone);
        assert!(survives(&world, table, &solids, [4, 70, 5], 1));
        world.set_block_state(4, 69, 5, 0);
        assert!(!survives(&world, table, &solids, [4, 70, 5], 1));
        world.set_block_state(4, 69, 5, repeater);
        assert!(!survives(&world, table, &solids, [4, 70, 5], 1));
        world.set_block_state(4, 70, 4, repeater);
        assert!(survives(&world, table, &solids, [4, 70, 5], 3));
        world.set_block_state(4, 70, 5, stone);
        assert!(!can_place(&world, table, &solids, &Default::default(), [4, 70, 5], 3));
    }
}
