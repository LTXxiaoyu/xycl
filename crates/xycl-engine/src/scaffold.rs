//! Single-player scaffolding (26.4 ScaffoldingBlock / ScaffoldingBlockItem).
//!
//! `distance` is the distance to the nearest sturdy ground or scaffold support
//! (0 on sturdy ground, 1..=6 through neighbours, 7 when unsupported); `bottom`
//! marks a scaffold whose block below is not scaffolding while distance > 0.
//! A scheduled tick recomputes those two properties; an unsupported scaffold
//! (distance 7) falls when it was already at 7, or drops as an item otherwise.
//! Clicking an existing scaffold while holding scaffolding extends the line in the
//! 26.4 placement direction (up by default, horizontal while sneaking, or the
//! opposite direction when the player's bounding box is inside the clicked cell).
//! Exact 0.875 collision/descending behaviour, waterlogged fluid ticks and the
//! client model are not modelled here.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const NAME: &str = "minecraft:scaffolding";
const MAX_DISTANCE: i32 = 7;
const UP: [i32; 3] = [0, 1, 0];
const DOWN: [i32; 3] = [0, -1, 0];
const NORTH: [i32; 3] = [0, 0, -1];
const SOUTH: [i32; 3] = [0, 0, 1];
const WEST: [i32; 3] = [-1, 0, 0];
const EAST: [i32; 3] = [1, 0, 0];
const HORIZONTAL: [[i32; 3]; 4] = [NORTH, EAST, SOUTH, WEST];

/// Result of a scheduled scaffolding tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaffoldTick {
    /// Nothing changes.
    None,
    /// Replace the scaffold with this refreshed state.
    Update(u32),
    /// The scaffold lost stability and breaks, dropping itself.
    Drop,
    /// The scaffold falls with this state and should be moved down.
    Fall(u32),
}

pub fn is_scaffolding(name: &str) -> bool { name == NAME }

fn prop<'a>(table: &'a BlockStateTable, state: u32, key: &str) -> &'a str {
    parse_props(table.variant_key(state)).get(key).copied().unwrap_or("")
}

/// Stored DISTANCE property clamped to 0..=7.
pub fn distance_of(table: &BlockStateTable, state: u32) -> i32 {
    prop(table, state, "distance").parse::<i32>().unwrap_or(MAX_DISTANCE).clamp(0, MAX_DISTANCE)
}

/// 26.4 ScaffoldingBlock.getDistance: below scaffold uses its DISTANCE, a sturdy
/// block below gives 0, horizontal neighbours give their DISTANCE + 1; otherwise
/// the default is 7.
pub fn get_distance(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3]) -> i32 {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let below_state = world.block_state(below[0], below[1], below[2]);
    let below_name = table.block_name(below_state).unwrap_or("");
    let mut distance = if is_scaffolding(below_name) {
        distance_of(table, below_state)
    } else if solids.get(below_state as usize).copied().unwrap_or(false) {
        return 0;
    } else {
        MAX_DISTANCE
    };
    for d in HORIZONTAL {
        let n = world.block_state(pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]);
        if is_scaffolding(table.block_name(n).unwrap_or("")) {
            distance = distance.min(distance_of(table, n) + 1);
            if distance == 1 {
                break;
            }
        }
    }
    distance.min(MAX_DISTANCE)
}

fn is_bottom(world: &World, table: &BlockStateTable, pos: [i32; 3], distance: i32) -> bool {
    distance > 0
        && !is_scaffolding(table.block_name(world.block_state(pos[0], pos[1] - 1, pos[2])).unwrap_or(""))
}

/// State for a newly placed scaffold at `pos`, using the distance computed from
/// the current world and the given WATERLOGGED flag.
pub fn placement_state(
    world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], waterlogged: bool,
) -> Option<u32> {
    let distance = get_distance(world, table, solids, pos);
    let bottom = is_bottom(world, table, pos, distance);
    let d = distance.to_string();
    table.find_state(NAME, &[
        ("distance", d.as_str()),
        ("bottom", if bottom { "true" } else { "false" }),
        ("waterlogged", if waterlogged { "true" } else { "false" }),
    ])
}

/// 26.4 ScaffoldingBlock.tick: refresh DISTANCE/BOTTOM. Distance 7 breaks the
/// block when it was not already at 7 and otherwise starts falling.
pub fn tick(
    world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], state: u32,
) -> ScaffoldTick {
    if !is_scaffolding(table.block_name(state).unwrap_or("")) {
        return ScaffoldTick::None;
    }
    let distance = get_distance(world, table, solids, pos);
    let bottom = is_bottom(world, table, pos, distance);
    let d = distance.to_string();
    let new_state = table.state_with(state, &[
        ("distance", d.as_str()),
        ("bottom", if bottom { "true" } else { "false" }),
    ]).unwrap_or(state);
    let old_distance = distance_of(table, state);
    if distance == MAX_DISTANCE {
        if old_distance == MAX_DISTANCE {
            return ScaffoldTick::Fall(new_state);
        }
        return ScaffoldTick::Drop;
    }
    if new_state != state {
        ScaffoldTick::Update(new_state)
    } else {
        ScaffoldTick::None
    }
}

/// Blocks that a placement context may replace when scanning a scaffolding line.
/// (Air, liquids and common non-solid plant-like blocks; a close approximation of
/// `BlockState.canBeReplaced(BlockPlaceContext)` for local placement.)
pub fn is_replaceable(table: &BlockStateTable, state: u32) -> bool {
    let Some(name) = table.block_name(state) else { return false; };
    matches!(
        name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            | "minecraft:water" | "minecraft:lava"
            | "minecraft:short_grass" | "minecraft:tall_grass" | "minecraft:fern"
            | "minecraft:large_fern" | "minecraft:dead_bush"
            | "minecraft:seagrass" | "minecraft:tall_seagrass" | "minecraft:vine"
            | "minecraft:glow_lichen" | "minecraft:snow" | "minecraft:light"
            | "minecraft:fire" | "minecraft:soul_fire" | "minecraft:structure_void"
    )
}

/// Horizontal direction (unit offset) for a player yaw in degrees, matching
/// `Direction.fromYaw`: 0 → south, 90 → west, 180 → north, -90 → east.
pub fn horizontal_from_yaw(yaw_degrees: f32) -> [i32; 3] {
    match ((yaw_degrees / 90.0 + 0.5).floor() as i32).rem_euclid(4) {
        0 => SOUTH,
        1 => WEST,
        2 => NORTH,
        _ => EAST,
    }
}

fn face_offset(face: i32) -> [i32; 3] {
    match face {
        0 => DOWN,
        1 => UP,
        2 => NORTH,
        3 => SOUTH,
        4 => WEST,
        _ => EAST,
    }
}

/// 26.4 ScaffoldingBlockItem.updatePlacementContext for clicking an existing
/// scaffold while holding scaffolding. Returns the first placeable cell along the
/// direction, or None when the scan leaves the world / exceeds the horizontal
/// limit / hits a non-replaceable block. `inside` is whether the player's bounding
/// box intersects the clicked scaffold cell; `yaw` is the player's yaw in degrees.
pub fn placement_target(
    world: &World, table: &BlockStateTable, clicked: [i32; 3], face: i32,
    sneak: bool, inside: bool, yaw: f32,
) -> Option<[i32; 3]> {
    if !is_scaffolding(table.block_name(world.block_state(clicked[0], clicked[1], clicked[2])).unwrap_or("")) {
        return None;
    }
    let face_vec = face_offset(face);
    let direction = if sneak {
        if inside { [-face_vec[0], -face_vec[1], -face_vec[2]] } else { face_vec }
    } else if face == 1 {
        horizontal_from_yaw(yaw)
    } else {
        UP
    };
    let mut placement = [clicked[0] + direction[0], clicked[1] + direction[1], clicked[2] + direction[2]];
    let mut horizontal_distance = 0;
    while horizontal_distance < 7 {
        if !(-64..=319).contains(&placement[1]) {
            return None;
        }
        let state = world.block_state(placement[0], placement[1], placement[2]);
        let name = table.block_name(state).unwrap_or("");
        if !is_scaffolding(name) {
            if !is_replaceable(table, state) {
                return None;
            }
            return Some(placement);
        }
        placement[0] += direction[0];
        placement[1] += direction[1];
        placement[2] += direction[2];
        if direction[0] != 0 || direction[2] != 0 {
            horizontal_distance += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World, Vec<bool>) {
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        solids[table.find_state("minecraft:stone", &[]).unwrap() as usize] = true;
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
        (table, world, solids)
    }

    fn put_scaffold(table: &BlockStateTable, world: &mut World, pos: [i32; 3], distance: i32, bottom: bool) {
        let d = distance.to_string();
        let state = table.find_state(NAME, &[
            ("distance", d.as_str()),
            ("bottom", if bottom { "true" } else { "false" }),
            ("waterlogged", "false"),
        ]).unwrap();
        world.set_block_state(pos[0], pos[1], pos[2], state);
    }

    #[test]
    fn scaffold_distance_follows_ground_and_neighbours() {
        let (table, mut world, solids) = test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(5, 69, 4, stone);
        let ground = placement_state(&world, table, &solids, [5, 70, 4], false).unwrap();
        assert_eq!(distance_of(table, ground), 0);
        assert_eq!(prop(table, ground, "bottom"), "false");
        world.set_block_state(5, 70, 4, ground);
        for (x, expected) in [(6, 1), (7, 2), (8, 3)] {
            let state = placement_state(&world, table, &solids, [x, 70, 4], false).unwrap();
            assert_eq!(distance_of(table, state), expected);
            assert_eq!(prop(table, state, "bottom"), "true");
            world.set_block_state(x, 70, 4, state);
        }
        let stacked = placement_state(&world, table, &solids, [5, 71, 4], false).unwrap();
        assert_eq!(distance_of(table, stacked), 0);
        assert_eq!(prop(table, stacked, "bottom"), "false");
        let far = placement_state(&world, table, &solids, [12, 70, 4], false).unwrap();
        assert_eq!(distance_of(table, far), 7);
    }

    #[test]
    fn scaffold_placement_extends_in_direction_with_limit_and_waterlogging() {
        let (table, mut world, solids) = test_world();
        put_scaffold(table, &mut world, [5, 70, 4], 0, false);
        // Clicking the top face extends horizontally in the player's facing direction.
        assert_eq!(placement_target(&world, table, [5, 70, 4], 1, false, false, 0.0), Some([5, 70, 5]));
        // Clicking a side face without sneaking extends upward.
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, false, false, 0.0), Some([5, 71, 4]));
        // Sneaking places against the clicked face; inside uses the opposite face.
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, true, false, 0.0), Some([5, 70, 5]));
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, true, true, 0.0), Some([5, 70, 3]));
        // Six scaffolds may be passed before a replaceable air cell is found.
        for z in 5..=10 { put_scaffold(table, &mut world, [5, 70, z], 0, false); }
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, true, false, 0.0), Some([5, 70, 11]));
        // A seventh scaffold exhausts the horizontal scan.
        put_scaffold(table, &mut world, [5, 70, 11], 0, false);
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, true, false, 0.0), None);
        // Non-replaceable stops the scan; water is replaceable and sets WATERLOGGED.
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(5, 70, 11, stone);
        assert_eq!(placement_target(&world, table, [5, 70, 4], 3, true, false, 0.0), None);
        let water = table.find_state("minecraft:water", &[("level", "0")]).unwrap();
        world.set_block_state(6, 70, 4, water);
        assert_eq!(placement_target(&world, table, [5, 70, 4], 5, true, false, 0.0), Some([6, 70, 4]));
        let wet = placement_state(&world, table, &solids, [6, 70, 4], true).unwrap();
        assert_eq!(prop(table, wet, "waterlogged"), "true");
        assert_eq!(horizontal_from_yaw(0.0), SOUTH);
        assert_eq!(horizontal_from_yaw(90.0), WEST);
        assert_eq!(horizontal_from_yaw(180.0), NORTH);
        assert_eq!(horizontal_from_yaw(-90.0), EAST);
    }

    #[test]
    fn scaffold_tick_updates_drops_and_falls() {
        let (table, mut world, solids) = test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(5, 69, 4, stone);
        put_scaffold(table, &mut world, [5, 70, 4], 5, true);
        let state = world.block_state(5, 70, 4);
        match tick(&world, table, &solids, [5, 70, 4], state) {
            ScaffoldTick::Update(next) => {
                assert_eq!(distance_of(table, next), 0);
                assert_eq!(prop(table, next, "bottom"), "false");
                world.set_block_state(5, 70, 4, next);
            }
            other => panic!("expected update, got {:?}", other),
        }
        assert_eq!(tick(&world, table, &solids, [5, 70, 4], world.block_state(5, 70, 4)), ScaffoldTick::None);
        // A neighbour at distance 7 makes this scaffold unstable: old distance 5 drops.
        put_scaffold(table, &mut world, [10, 70, 10], 5, true);
        put_scaffold(table, &mut world, [11, 70, 10], 7, true);
        let s = world.block_state(10, 70, 10);
        assert_eq!(tick(&world, table, &solids, [10, 70, 10], s), ScaffoldTick::Drop);
        // Already at distance 7: the scaffold falls with the refreshed state.
        put_scaffold(table, &mut world, [8, 70, 8], 7, true);
        let s = world.block_state(8, 70, 8);
        match tick(&world, table, &solids, [8, 70, 8], s) {
            ScaffoldTick::Fall(next) => assert_eq!(distance_of(table, next), 7),
            other => panic!("expected fall, got {:?}", other),
        }
    }
}
