//! Single-player amethyst (26.4 `BuddingAmethystBlock` and crystal clusters).
//!
//! A budding amethyst block has a 1/5 chance per random tick to grow in one
//! of the six directions: air or a full water source becomes a small bud; an
//! existing bud whose `facing` equals the growth direction advances to the
//! next stage (small -> medium -> large -> cluster). Clusters and buds keep
//! their `facing` toward the supporting block (the clicked face when placed)
//! and break when that block is no longer sturdy. `isFaceSturdy` is
//! approximated with the local collision-solid table.

use crate::nature::{NatureOutcome, NatureRng};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

/// 26.4 `Direction.values()` order: down, up, north, south, west, east.
pub const DIRECTIONS: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
pub const DIRECTION_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
pub const CLUSTER_HARVEST_PICKAXES: [&str; 7] = [
    "minecraft:wooden_pickaxe",
    "minecraft:stone_pickaxe",
    "minecraft:copper_pickaxe",
    "minecraft:iron_pickaxe",
    "minecraft:diamond_pickaxe",
    "minecraft:golden_pickaxe",
    "minecraft:netherite_pickaxe",
];

pub fn short_name(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

pub fn is_bud(name: &str) -> bool {
    matches!(short_name(name), "small_amethyst_bud" | "medium_amethyst_bud" | "large_amethyst_bud")
}

pub fn is_cluster(name: &str) -> bool {
    short_name(name) == "amethyst_cluster"
}

pub fn is_crystal(name: &str) -> bool {
    is_bud(name) || is_cluster(name)
}

pub fn is_amethyst(name: &str) -> bool {
    matches!(short_name(name), "amethyst_block" | "budding_amethyst")
}

pub fn next_growth(name: &str) -> Option<&'static str> {
    match short_name(name) {
        "small_amethyst_bud" => Some("minecraft:medium_amethyst_bud"),
        "medium_amethyst_bud" => Some("minecraft:large_amethyst_bud"),
        "large_amethyst_bud" => Some("minecraft:amethyst_cluster"),
        _ => None,
    }
}

/// Maps the raycast face id (down, up, north, south, west, east) to a name.
pub fn facing_from_face(face: i32) -> Option<&'static str> {
    DIRECTION_NAMES.get(face as usize).copied()
}

/// Maps the face offset returned by raycast (`off` points from the clicked
/// block toward the placement position) to a direction name.
pub fn facing_from_offset(off: (i32, i32, i32)) -> Option<&'static str> {
    match off {
        (0, -1, 0) => Some("down"),
        (0, 1, 0) => Some("up"),
        (0, 0, -1) => Some("north"),
        (0, 0, 1) => Some("south"),
        (-1, 0, 0) => Some("west"),
        (1, 0, 0) => Some("east"),
        _ => None,
    }
}

pub fn facing_offset(facing: &str) -> Option<[i32; 3]> {
    match facing {
        "down" => Some([0, -1, 0]),
        "up" => Some([0, 1, 0]),
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "west" => Some([-1, 0, 0]),
        "east" => Some([1, 0, 0]),
        _ => None,
    }
}

/// `AbstractCrystalClusterBlock` facing (defaults to `up`).
pub fn facing_of(table: &BlockStateTable, state: u32) -> Option<&'static str> {
    let props = parse_props(table.variant_key(state));
    match props.get("facing").copied() {
        Some("down") => Some("down"),
        Some("up") => Some("up"),
        Some("north") => Some("north"),
        Some("south") => Some("south"),
        Some("west") => Some("west"),
        Some("east") => Some("east"),
        Some(_) => None,
        None => Some("up"),
    }
}

fn waterlogged(table: &BlockStateTable, state: u32) -> bool {
    parse_props(table.variant_key(state)).get("waterlogged").copied() == Some("true")
}

fn is_air(name: &str) -> bool {
    matches!(short_name(name), "air" | "cave_air" | "void_air")
}

fn is_full_water(table: &BlockStateTable, state: u32) -> bool {
    if table.block_name(state) != Some("minecraft:water") {
        return false;
    }
    parse_props(table.variant_key(state)).get("level").copied().unwrap_or("0") == "0"
}

fn is_water_source(table: &BlockStateTable, state: u32) -> bool {
    is_full_water(table, state) || waterlogged(table, state)
}

/// 26.4 `BlockBehaviour.getStateForPlacement` for crystal clusters: the
/// `facing` is the clicked face and `waterlogged` is true when the placement
/// position holds a water source.
pub fn placement_state(table: &BlockStateTable, item: &str, facing: &str, water: bool) -> Option<u32> {
    table.find_state(item, &[("facing", facing), ("waterlogged", if water { "true" } else { "false" })])
}

/// 26.4 `AbstractCrystalClusterBlock.canSurvive`: the block opposite to
/// `facing` must be sturdy (`isFaceSturdy`, approximated by the collision-solid
/// table).
pub fn can_survive(table: &BlockStateTable, solids: &[bool], world: &World, pos: [i32; 3], state: u32) -> bool {
    if !is_crystal(table.block_name(state).unwrap_or("")) {
        return false;
    }
    let Some(facing) = facing_of(table, state) else { return false; };
    let Some(off) = facing_offset(facing) else { return false; };
    let support = world.block_state(pos[0] - off[0], pos[1] - off[1], pos[2] - off[2]);
    solids.get(support as usize).copied().unwrap_or(false)
}

/// State that would be placed in the target position (adjacent to a budding
/// amethyst along `grow_dir`), or `None` when the block there does not accept
/// growth. Implements `BuddingAmethystBlock.grow` for one direction.
pub fn growth_state(table: &BlockStateTable, relative: u32, grow_dir: &str) -> Option<u32> {
    let name = table.block_name(relative)?;
    if is_air(name) {
        return placement_state(table, "minecraft:small_amethyst_bud", grow_dir, false);
    }
    if is_full_water(table, relative) {
        return placement_state(table, "minecraft:small_amethyst_bud", grow_dir, true);
    }
    if is_bud(name) && facing_of(table, relative) == Some(grow_dir) {
        let next = next_growth(name)?;
        return placement_state(table, next, grow_dir, waterlogged(table, relative));
    }
    None
}

/// Grow a crystal from the budding block at `pos` in direction `grow_dir`,
/// returning whether the adjacent block changed.
pub fn grow_in_direction(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    grow_dir: [i32; 3],
    out: &mut NatureOutcome,
) -> bool {
    if table.block_name(world.block_state(pos[0], pos[1], pos[2])) != Some("minecraft:budding_amethyst") {
        return false;
    }
    let Some(dir_name) = DIRECTION_NAMES.iter().position(|&d| {
        facing_offset(d) == Some(grow_dir)
    }).map(|i| DIRECTION_NAMES[i]) else { return false; };
    let target = [pos[0] + grow_dir[0], pos[1] + grow_dir[1], pos[2] + grow_dir[2]];
    let relative = world.block_state(target[0], target[1], target[2]);
    let Some(next) = growth_state(table, relative, dir_name) else { return false; };
    if world.set_block_state(target[0], target[1], target[2], next) {
        out.changes.push((target[0], target[1], target[2], next));
        true
    } else {
        false
    }
}

/// 26.4 `BuddingAmethystBlock.randomTick`. Returns true when `pos` is a
/// budding amethyst (whether or not this tick grew).
pub fn random_tick(world: &mut World, table: &BlockStateTable, pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return false; };
    if short_name(name) != "budding_amethyst" {
        return false;
    }
    if rng.next_u32() % 5 != 0 {
        return true;
    }
    let dir = DIRECTIONS[(rng.next_u32() % 6) as usize];
    let _ = grow_in_direction(world, table, pos, [dir.0, dir.1, dir.2], out);
    true
}

/// 26.4 `cluster_max_harvestables` (pickaxes) check for the cluster loot
/// table.
pub fn is_harvest_pickaxe(tool: &str) -> bool {
    CLUSTER_HARVEST_PICKAXES.contains(&tool)
}

/// 26.4 `ApplyBonusCount$OreDrops` with base count 4 (amethyst cluster).
/// `roll` is a uniform random integer source; `fortune` 0 leaves the count
/// unchanged (the loot table only adds the bonus function when fortune > 0, but
/// the formula also returns `count` for level <= 0).
pub fn cluster_shard_count(fortune: i32, roll: u32) -> i32 {
    if fortune <= 0 {
        return 4;
    }
    let mut bonus = (roll % (fortune as u32 + 2)) as i32 - 1;
    if bonus < 0 {
        bonus = 0;
    }
    4 * (bonus + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World, Vec<bool>) {
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        for name in ["minecraft:stone", "minecraft:amethyst_block"] {
            solids[table.find_state(name, &[]).unwrap() as usize] = true;
        }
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
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        (table, world, solids)
    }

    fn state(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    #[test]
    fn budding_grows_buds_to_cluster_and_sets_facing_and_waterlogged() {
        let (table, mut world, _) = test_world();
        let budding = state(&table, "minecraft:budding_amethyst", &[]);
        let water = state(&table, "minecraft:water", &[("level", "0")]);
        world.set_block_state(8, 70, 8, budding);
        let mut out = NatureOutcome::default();
        assert!(grow_in_direction(&mut world, &table, [8, 70, 8], [0, 1, 0], &mut out));
        let small = state(&table, "minecraft:small_amethyst_bud", &[("facing", "up"), ("waterlogged", "false")]);
        assert_eq!(world.block_state(8, 71, 8), small);
        for expected in [
            state(&table, "minecraft:medium_amethyst_bud", &[("facing", "up"), ("waterlogged", "false")]),
            state(&table, "minecraft:large_amethyst_bud", &[("facing", "up"), ("waterlogged", "false")]),
            state(&table, "minecraft:amethyst_cluster", &[("facing", "up"), ("waterlogged", "false")]),
        ] {
            out = NatureOutcome::default();
            assert!(grow_in_direction(&mut world, &table, [8, 70, 8], [0, 1, 0], &mut out));
            assert_eq!(world.block_state(8, 71, 8), expected);
        }
        assert!(!grow_in_direction(&mut world, &table, [8, 70, 8], [0, 1, 0], &mut NatureOutcome::default()));
        assert_eq!(world.block_state(8, 71, 8), state(&table, "minecraft:amethyst_cluster", &[("facing", "up"), ("waterlogged", "false")]));
        // A full water source next to the budding block grows a waterlogged bud.
        world.set_block_state(8, 69, 8, water);
        assert!(grow_in_direction(&mut world, &table, [8, 70, 8], [0, -1, 0], &mut NatureOutcome::default()));
        assert_eq!(world.block_state(8, 69, 8), state(&table, "minecraft:small_amethyst_bud", &[("facing", "down"), ("waterlogged", "true")]));
        out = NatureOutcome::default();
        assert!(grow_in_direction(&mut world, &table, [8, 70, 8], [0, -1, 0], &mut out));
        assert_eq!(world.block_state(8, 69, 8), state(&table, "minecraft:medium_amethyst_bud", &[("facing", "down"), ("waterlogged", "true")]));
    }

    #[test]
    fn budding_random_tick_requires_one_in_five_and_picks_six_directions() {
        let (table, mut world, _) = test_world();
        let budding = state(&table, "minecraft:budding_amethyst", &[]);
        world.set_block_state(8, 70, 8, budding);
        // Find a seed that fails the 1/5 roll and one that passes and picks up.
        let mut fail_seed = None;
        let mut up_seed = None;
        for seed in 1..500u64 {
            let mut rng = NatureRng::new(seed);
            if rng.next_u32() % 5 != 0 {
                fail_seed = Some(seed);
                break;
            }
        }
        for seed in 1..5000u64 {
            let mut rng = NatureRng::new(seed);
            if rng.next_u32() % 5 == 0 && rng.next_u32() % 6 == 1 {
                up_seed = Some(seed);
                break;
            }
        }
        let fail_seed = fail_seed.expect("seed failing 1/5");
        let up_seed = up_seed.expect("seed choosing up");
        let mut out = NatureOutcome::default();
        assert!(random_tick(&mut world, &table, [8, 70, 8], &mut NatureRng::new(fail_seed), &mut out));
        assert_eq!(world.block_state(8, 71, 8), 0);
        assert!(out.changes.is_empty());
        assert!(random_tick(&mut world, &table, [8, 70, 8], &mut NatureRng::new(up_seed), &mut out));
        assert_eq!(world.block_state(8, 71, 8), state(&table, "minecraft:small_amethyst_bud", &[("facing", "up"), ("waterlogged", "false")]));
        assert_eq!(out.changes, vec![(8, 71, 8, world.block_state(8, 71, 8))]);
        assert!(!random_tick(&mut world, &table, [8, 71, 8], &mut NatureRng::new(up_seed), &mut out));
    }

    #[test]
    fn clusters_survive_on_the_block_opposite_their_facing() {
        let (table, mut world, solids) = test_world();
        let stone = state(&table, "minecraft:stone", &[]);
        world.set_block_state(8, 70, 8, stone);
        let on_top = state(&table, "minecraft:amethyst_cluster", &[("facing", "up"), ("waterlogged", "false")]);
        world.set_block_state(8, 71, 8, on_top);
        assert!(can_survive(&table, &solids, &world, [8, 71, 8], on_top));
        // Facing down on top of stone checks the block above instead.
        let facing_down = state(&table, "minecraft:amethyst_cluster", &[("facing", "down"), ("waterlogged", "false")]);
        assert!(!can_survive(&table, &solids, &world, [8, 71, 8], facing_down));
        // A wall attachment: clicked east face of a stone at x=8 -> bud at x=9 facing east.
        let facing_east = state(&table, "minecraft:small_amethyst_bud", &[("facing", "east"), ("waterlogged", "false")]);
        world.set_block_state(8, 70, 9, stone);
        world.set_block_state(9, 70, 9, facing_east);
        assert!(can_survive(&table, &solids, &world, [9, 70, 9], facing_east));
        world.set_block_state(8, 70, 9, 0);
        assert!(!can_survive(&table, &solids, &world, [9, 70, 9], facing_east));
        // Placement facing from the raycast face/off.
        assert_eq!(facing_from_face(1), Some("up"));
        assert_eq!(facing_from_face(5), Some("east"));
        assert_eq!(facing_from_offset((0, 1, 0)), Some("up"));
        assert_eq!(facing_from_offset((-1, 0, 0)), Some("west"));
        assert_eq!(placement_state(&table, "minecraft:amethyst_cluster", "east", true), Some(state(&table, "minecraft:amethyst_cluster", &[("facing", "east"), ("waterlogged", "true")])));
        assert!(is_crystal("minecraft:amethyst_cluster") && is_bud("minecraft:large_amethyst_bud"));
        assert!(!is_crystal("minecraft:amethyst_block") && is_amethyst("minecraft:budding_amethyst"));
    }

    #[test]
    fn cluster_shard_drops_follow_ore_drops_with_fortune() {
        assert_eq!(cluster_shard_count(0, 0), 4);
        assert_eq!(cluster_shard_count(1, 0), 4);  // roll%3=0 -> bonus -1 -> 0
        assert_eq!(cluster_shard_count(1, 1), 4);  // bonus 0
        assert_eq!(cluster_shard_count(1, 2), 8);  // bonus 1
        assert_eq!(cluster_shard_count(1, 3), 4);  // roll%3=0 again
        assert_eq!(cluster_shard_count(3, 0), 4);
        assert_eq!(cluster_shard_count(3, 4), 16); // roll%5=4 -> bonus 3
        assert!(is_harvest_pickaxe("minecraft:copper_pickaxe"));
        assert!(!is_harvest_pickaxe("minecraft:shears"));
        assert!(!is_harvest_pickaxe("minecraft:wooden_axe"));
    }
}
