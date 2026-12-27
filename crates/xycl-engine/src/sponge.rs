//! Single-player sponge water absorption modelled on 26.4 SpongeBlock.
//!
//! * a dry sponge absorbs water when placed and whenever a neighbour changes:
//!   water is cleared breadth-first from the sponge up to depth 6 and at most
//!   64 water cells (the start sponge itself is the 65th visited node);
//! * water plants are removed as well: kelp and kelp_plant drop one kelp item,
//!   seagrass and tall_seagrass drop nothing without shears;
//! * the caller turns the sponge into a wet sponge and plays the absorb sound.
//!
//! Not modelled: waterlogged blocks (the local fluid simulation has no
//! waterlogged state), wet sponge drying in nether-like dimensions, dripping
//! particles, and BucketPickup blocks.

use std::collections::{HashSet, VecDeque};
use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

pub const MAX_DEPTH: i32 = 6;
/// SpongeBlock.MAX_COUNT; the breadth-first traversal is called with 65.
pub const MAX_COUNT: i32 = 64;

/// Directions in vanilla `Direction.values()` order (DOWN, UP, NORTH, SOUTH, WEST, EAST).
const DIRECTIONS: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

pub fn is_sponge(name: &str) -> bool {
    name == "minecraft:sponge"
}

pub fn is_wet_sponge(name: &str) -> bool {
    name == "minecraft:wet_sponge"
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Absorbed {
    /// Cells set to air, in breadth-first visit order.
    pub cleared: Vec<[i32; 3]>,
    /// (position, item, count) for water plants that drop without a tool.
    pub drops: Vec<([i32; 3], &'static str, i32)>,
}

/// Drop item for a water plant cleared by a sponge, or None when it needs shears.
fn plant_drop(name: &str) -> Option<Option<&'static str>> {
    match name {
        "minecraft:kelp" | "minecraft:kelp_plant" => Some(Some("minecraft:kelp")),
        "minecraft:seagrass" | "minecraft:tall_seagrass" => Some(None),
        _ => None,
    }
}

/// Removes the water reachable from `pos` like `SpongeBlock.removeWaterBreadthFirstSearch`.
/// Returns None when only the sponge cell itself was visited (nothing absorbed).
pub fn absorb(world: &mut World, table: &BlockStateTable, pos: [i32; 3]) -> Option<Absorbed> {
    let mut queue: VecDeque<([i32; 3], i32)> = VecDeque::new();
    queue.push_back((pos, 0));
    let mut visited: HashSet<[i32; 3]> = HashSet::new();
    let mut count = 0i32;
    let mut cleared = Vec::new();
    let mut drops = Vec::new();
    while let Some((q, depth)) = queue.pop_front() {
        if !visited.insert(q) {
            continue;
        }
        if q != pos {
            let Some(name) = table.block_name(world.block_state(q[0], q[1], q[2])) else {
                continue;
            };
            if name == "minecraft:water" {
                world.set_block_state(q[0], q[1], q[2], 0);
                cleared.push(q);
            } else if let Some(drop) = plant_drop(name) {
                world.set_block_state(q[0], q[1], q[2], 0);
                cleared.push(q);
                if let Some(item) = drop {
                    drops.push((q, item, 1));
                }
            } else {
                continue;
            }
        }
        count += 1;
        // The traversal is called with maxCount 65 and returns as soon as the
        // count reaches it, so at most 64 water cells are removed.
        if count >= MAX_COUNT + 1 {
            break;
        }
        if depth >= MAX_DEPTH {
            continue;
        }
        for (dx, dy, dz) in DIRECTIONS {
            queue.push_back(([q[0] + dx, q[1] + dy, q[2] + dz], depth + 1));
        }
    }
    if count > 1 {
        Some(Absorbed { cleared, drops })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World) {
        let table = BlockStateTable::load();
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
        (table, world)
    }

    fn state(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    #[test]
    fn sponge_absorbs_water_to_depth_six() {
        let (table, mut world) = test_world();
        let sponge = state(&table, "minecraft:sponge", &[]);
        let water = state(&table, "minecraft:water", &[("level", "0")]);
        assert!(is_sponge("minecraft:sponge") && is_wet_sponge("minecraft:wet_sponge"));
        assert!(!is_sponge("minecraft:wet_sponge") && !is_wet_sponge("minecraft:sponge"));
        world.set_block_state(8, 70, 8, sponge);
        for x in 9..=15 {
            world.set_block_state(x, 70, 8, water);
        }
        let absorbed = absorb(&mut world, &table, [8, 70, 8]).expect("water absorbed");
        assert_eq!(absorbed.cleared, (9..=14).map(|x| [x, 70, 8]).collect::<Vec<_>>());
        assert!(absorbed.drops.is_empty());
        for x in 9..=14 {
            assert_eq!(world.block_state(x, 70, 8), 0);
        }
        assert_eq!(world.block_state(15, 70, 8), water, "depth 7 is out of reach");
        // The module leaves the sponge block itself to the caller.
        assert_eq!(world.block_state(8, 70, 8), sponge);
    }

    #[test]
    fn sponge_stops_after_sixty_four_water_cells() {
        let (table, mut world) = test_world();
        let sponge = state(&table, "minecraft:sponge", &[]);
        let water = state(&table, "minecraft:water", &[("level", "0")]);
        world.set_block_state(8, 70, 8, sponge);
        let mut total = 0;
        for x in 6..=12 {
            for y in 68..=72 {
                for z in 6..=12 {
                    if (x, y, z) != (8, 70, 8) {
                        world.set_block_state(x, y, z, water);
                        total += 1;
                    }
                }
            }
        }
        let absorbed = absorb(&mut world, &table, [8, 70, 8]).expect("water absorbed");
        assert_eq!(absorbed.cleared.len(), 64);
        let mut remaining = 0usize;
        for chunk in world.chunks.values() {
            for section in &chunk.sections {
                for i in 0..4096 {
                    if section.states.value(i) as u32 == water {
                        remaining += 1;
                    }
                }
            }
        }
        assert_eq!(remaining, total - 64);
    }

    #[test]
    fn sponge_removes_water_plants_and_drops_only_kelp() {
        let (table, mut world) = test_world();
        let sponge = state(&table, "minecraft:sponge", &[]);
        let kelp = state(&table, "minecraft:kelp", &[("age", "5")]);
        let kelp_plant = state(&table, "minecraft:kelp_plant", &[]);
        let seagrass = state(&table, "minecraft:seagrass", &[]);
        let tall_lower = state(&table, "minecraft:tall_seagrass", &[("half", "lower")]);
        let tall_upper = state(&table, "minecraft:tall_seagrass", &[("half", "upper")]);
        world.set_block_state(8, 70, 8, sponge);
        world.set_block_state(9, 70, 8, kelp);
        world.set_block_state(8, 70, 9, kelp_plant);
        world.set_block_state(8, 71, 8, seagrass);
        world.set_block_state(7, 70, 8, tall_lower);
        world.set_block_state(7, 71, 8, tall_upper);
        let absorbed = absorb(&mut world, &table, [8, 70, 8]).expect("plants absorbed");
        for pos in [[9, 70, 8], [8, 70, 9], [8, 71, 8], [7, 70, 8], [7, 71, 8]] {
            assert_eq!(world.block_state(pos[0], pos[1], pos[2]), 0, "{pos:?} removed");
        }
        assert_eq!(
            absorbed.drops,
            vec![([8, 70, 9], "minecraft:kelp", 1), ([9, 70, 8], "minecraft:kelp", 1)]
        );
        assert_eq!(absorbed.cleared.len(), 5);
    }

    #[test]
    fn dry_sponge_without_reachable_water_absorbs_nothing() {
        let (table, mut world) = test_world();
        let sponge = state(&table, "minecraft:sponge", &[]);
        let wet = state(&table, "minecraft:wet_sponge", &[]);
        let water = state(&table, "minecraft:water", &[("level", "0")]);
        world.set_block_state(8, 70, 8, sponge);
        world.set_block_state(8, 69, 8, state(&table, "minecraft:stone", &[]));
        assert_eq!(absorb(&mut world, &table, [8, 70, 8]), None);
        assert_eq!(world.block_state(8, 70, 8), sponge);
        assert!(is_wet_sponge(table.block_name(wet).unwrap()));
        // Water further than six blocks away is not reached.
        world.set_block_state(15, 70, 8, water);
        assert_eq!(absorb(&mut world, &table, [8, 70, 8]), None);
        assert_eq!(world.block_state(15, 70, 8), water);
    }
}
