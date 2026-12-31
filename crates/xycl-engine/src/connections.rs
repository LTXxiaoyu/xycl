//! Single-player shape updates for fences, panes/bars, walls and fence gates.
//!
//! Mirrors 26.4 FenceBlock / IronBarsBlock / WallBlock / FenceGateBlock state
//! placement and neighbour updates. Face-solidity is approximated from the
//! baked model geometry (`full_cube` and the collision table) instead of the
//! per-face shape union, which is exact for full cubes and the exception list
//! but does not reproduce partial-height shapes (slabs, stairs, honey etc.).

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const WOODEN_FENCES: [&str; 13] = [
    "oak_fence", "acacia_fence", "dark_oak_fence", "pale_oak_fence",
    "spruce_fence", "birch_fence", "jungle_fence", "crimson_fence",
    "warped_fence", "mangrove_fence", "bamboo_fence", "cherry_fence",
    "poplar_fence",
];

pub const WALLS: [&str; 37] = [
    "cobblestone_wall", "mossy_cobblestone_wall", "brick_wall", "prismarine_wall",
    "red_sandstone_wall", "mossy_stone_brick_wall", "granite_wall", "stone_brick_wall",
    "nether_brick_wall", "andesite_wall", "red_nether_brick_wall", "sandstone_wall",
    "end_stone_brick_wall", "diorite_wall", "blackstone_wall",
    "polished_blackstone_brick_wall", "polished_blackstone_wall", "cobbled_deepslate_wall",
    "polished_deepslate_wall", "deepslate_tile_wall", "deepslate_brick_wall",
    "mud_brick_wall", "tuff_wall", "polished_tuff_wall", "tuff_brick_wall",
    "resin_brick_wall", "cinnabar_wall", "polished_cinnabar_wall", "cinnabar_brick_wall",
    "sulfur_wall", "polished_sulfur_wall", "sulfur_brick_wall", "packed_ice_brick_wall",
    "snow_brick_wall", "calcite_wall", "polished_calcite_wall",
    "polished_calcite_brick_wall",
];

/// (property, offset, direction from neighbour toward self)
const HOFF: [(&str, [i32; 3], &str); 4] = [
    ("north", [0, 0, -1], "south"),
    ("east", [1, 0, 0], "west"),
    ("south", [0, 0, 1], "north"),
    ("west", [-1, 0, 0], "east"),
];

fn short(name: &str) -> &str { name.strip_prefix("minecraft:").unwrap_or(name) }

fn full_id(item: &str) -> String {
    if item.starts_with("minecraft:") { item.to_string() } else { format!("minecraft:{item}") }
}

fn fence_short(s: &str) -> bool { WOODEN_FENCES.contains(&s) || s == "nether_brick_fence" }
fn wooden_fence_short(s: &str) -> bool { WOODEN_FENCES.contains(&s) }
fn pane_short(s: &str) -> bool { s == "glass_pane" || s.ends_with("_glass_pane") || s.ends_with("_bars") }
fn wall_short(s: &str) -> bool { WALLS.contains(&s) }
fn fence_gate_short(s: &str) -> bool { s.ends_with("_fence_gate") }

pub fn is_fence(name: &str) -> bool { fence_short(short(name)) }
pub fn is_pane(name: &str) -> bool { pane_short(short(name)) }
pub fn is_wall(name: &str) -> bool { wall_short(short(name)) }
pub fn is_fence_gate(name: &str) -> bool { fence_gate_short(short(name)) }
pub fn is_connectable(name: &str) -> bool {
    let s = short(name);
    fence_short(s) || pane_short(s) || wall_short(s) || fence_gate_short(s)
}

fn is_exception(s: &str) -> bool {
    s.ends_with("_leaves")
        || matches!(s, "barrier" | "carved_pumpkin" | "jack_o_lantern" | "melon" | "pumpkin" | "shulker_box")
        || s.ends_with("_shulker_box")
}

fn is_post_override(s: &str) -> bool {
    matches!(s,
        "torch" | "soul_torch" | "redstone_torch" | "copper_torch" | "tripwire"
            | "cactus_flower" | "brown_mushroom" | "red_mushroom"
    ) || (s.ends_with("_sign") && !s.ends_with("_hanging_sign"))
        || s.ends_with("_banner")
        || s.ends_with("_pressure_plate")
}

fn fallback_non_full(s: &str) -> bool {
    let connectable = fence_short(s) || pane_short(s) || wall_short(s) || fence_gate_short(s);
    connectable
        || s.ends_with("_door")
        || s.ends_with("_trapdoor")
        || s.ends_with("_slab")
        || s.ends_with("_stairs")
        || s.ends_with("_sign")
        || s.ends_with("_banner")
        || s.ends_with("_button")
        || s.ends_with("_pressure_plate")
        || matches!(s,
            "soul_sand" | "farmland" | "dirt_path" | "mud" | "cactus" | "chest"
                | "trapped_chest" | "ender_chest" | "enchanting_table" | "brewing_stand"
                | "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron"
                | "anvil" | "chipped_anvil" | "damaged_anvil" | "grindstone"
                | "stonecutter" | "bell" | "conduit" | "decorated_pot" | "flower_pot"
                | "campfire" | "soul_campfire" | "cocoa" | "cake" | "candle"
                | "candle_cake" | "turtle_egg" | "sniffer_egg" | "hopper"
                | "composter" | "lectern" | "jukebox" | "note_block"
                | "daylight_detector" | "scaffolding" | "ladder" | "vine" | "snow"
                | "moss_carpet" | "tripwire" | "tripwire_hook" | "light"
                | "structure_void"
        )
}

pub(crate) fn sturdy(world: &World, solids: &[bool], table: &BlockStateTable, state: u32) -> bool {
    let idx = state as usize;
    if !solids.get(idx).copied().unwrap_or(false) {
        return false;
    }
    if !world.full_cube_states.is_empty() && world.full_cube_states.len() == solids.len() {
        return world.full_cube_states.get(idx).copied().unwrap_or(false);
    }
    let name = table.block_name(state).map(short).unwrap_or("");
    !fallback_non_full(name)
}

fn face_solid(world: &World, solids: &[bool], table: &BlockStateTable, neighbor_state: u32) -> bool {
    if !sturdy(world, solids, table, neighbor_state) {
        return false;
    }
    table.block_name(neighbor_state).map(|n| !is_exception(short(n))).unwrap_or(false)
}

fn prop<'a>(table: &'a BlockStateTable, state: u32, key: &str) -> &'a str {
    let key_str = table.variant_key(state);
    parse_props(key_str).get(key).copied().unwrap_or("")
}

fn bool_str(value: bool) -> &'static str { if value { "true" } else { "false" } }

fn axis_of(direction: &str) -> Option<char> {
    match direction {
        "north" | "south" => Some('z'),
        "east" | "west" => Some('x'),
        _ => None,
    }
}

fn clockwise(direction: &str) -> Option<&'static str> {
    match direction {
        "north" => Some("east"),
        "east" => Some("south"),
        "south" => Some("west"),
        "west" => Some("north"),
        _ => None,
    }
}

/// FenceGateBlock.connectsToDirection: `FACING.getAxis() == direction.getClockWise().getAxis()`.
fn gate_connects(facing: &str, toward_self: &str) -> bool {
    let Some(clockwise) = clockwise(toward_self) else { return false; };
    match (axis_of(facing), axis_of(clockwise)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Fence / IronBars / Wall connection test for one neighbour. `self_short` is the
/// short block name of the block whose property is being computed.
fn connects(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    self_short: &str,
    neighbor_state: u32,
    toward_self: &str,
) -> bool {
    let Some(neighbor_name) = table.block_name(neighbor_state) else { return false; };
    let n = short(neighbor_name);
    let face = face_solid(world, solids, table, neighbor_state);
    if fence_short(self_short) {
        let same_fence = fence_short(n) && (wooden_fence_short(self_short) == wooden_fence_short(n));
        let gate = fence_gate_short(n) && gate_connects(prop(table, neighbor_state, "facing"), toward_self);
        face || same_fence || gate
    } else if pane_short(self_short) {
        face || pane_short(n) || wall_short(n)
    } else if wall_short(self_short) {
        let gate = fence_gate_short(n) && gate_connects(prop(table, neighbor_state, "facing"), toward_self);
        wall_short(n) || face || pane_short(n) || gate
    } else {
        false
    }
}

fn is_wall_at(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    table
        .block_name(world.block_state(pos[0], pos[1], pos[2]))
        .map(|n| wall_short(short(n)))
        .unwrap_or(false)
}

fn gate_in_wall(world: &World, table: &BlockStateTable, pos: [i32; 3], facing: &str) -> bool {
    let (a, b) = match facing {
        "north" | "south" => ([pos[0] + 1, pos[1], pos[2]], [pos[0] - 1, pos[1], pos[2]]),
        "east" | "west" => ([pos[0], pos[1], pos[2] + 1], [pos[0], pos[1], pos[2] - 1]),
        _ => return false,
    };
    is_wall_at(world, table, a) || is_wall_at(world, table, b)
}

fn should_raise_post(
    table: &BlockStateTable,
    world: &World,
    solids: &[bool],
    above_state: u32,
    north: &str,
    east: &str,
    south: &str,
    west: &str,
) -> bool {
    let above_name = table.block_name(above_state).map(short).unwrap_or("");
    if wall_short(above_name) && prop(table, above_state, "up") == "true" {
        return true;
    }
    let has_corner = (north == "none" && east == "none" && south == "none" && west == "none")
        || ((north == "none") != (south == "none"))
        || ((west == "none") != (east == "none"));
    if has_corner {
        return true;
    }
    let has_high_wall = (north == "tall" && south == "tall") || (east == "tall" && west == "tall");
    if has_high_wall {
        return false;
    }
    is_post_override(above_name) || sturdy(world, solids, table, above_state)
}

fn wall_sides_and_post(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    self_short: &str,
    pos: [i32; 3],
    above_state: u32,
) -> ([&'static str; 4], bool) {
    let tall = sturdy(world, solids, table, above_state);
    let mut sides = ["none"; 4];
    for (i, (_dir, off, toward)) in HOFF.iter().enumerate() {
        let ns = world.block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]);
        if connects(world, table, solids, self_short, ns, toward) {
            sides[i] = if tall { "tall" } else { "low" };
        }
    }
    let up = should_raise_post(table, world, solids, above_state, sides[0], sides[1], sides[2], sides[3]);
    (sides, up)
}

fn recompute(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    pos: [i32; 3],
    state: u32,
) -> Option<u32> {
    let name = table.block_name(state)?;
    let s = short(name);
    if fence_short(s) || pane_short(s) {
        let mut props: Vec<(&str, &'static str)> = Vec::with_capacity(4);
        for (dir, off, toward) in HOFF {
            let ns = world.block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]);
            let connected = connects(world, table, solids, s, ns, toward);
            props.push((dir, bool_str(connected)));
        }
        return table.state_with(state, &props);
    }
    if wall_short(s) {
        let above = world.block_state(pos[0], pos[1] + 1, pos[2]);
        let (sides, up) = wall_sides_and_post(world, table, solids, s, pos, above);
        let props = [
            ("north", sides[0]),
            ("east", sides[1]),
            ("south", sides[2]),
            ("west", sides[3]),
            ("up", bool_str(up)),
        ];
        return table.state_with(state, &props);
    }
    if fence_gate_short(s) {
        let facing = prop(table, state, "facing");
        let in_wall = gate_in_wall(world, table, pos, facing);
        if (prop(table, state, "in_wall") == "true") != in_wall {
            return table.state_with(state, &[("in_wall", bool_str(in_wall))]);
        }
        return Some(state);
    }
    None
}

/// Recompute connection shapes for every connectable block touched by `seeds`
/// (the changed blocks and their six neighbours). Returns the states written.
pub fn neighbor_update(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    seeds: &[(i32, i32, i32)],
) -> Vec<(i32, i32, i32, u32)> {
    const AROUND: [[i32; 3]; 7] = [
        [0, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0],
    ];
    let mut candidates: Vec<[i32; 3]> = Vec::new();
    for &(x, y, z) in seeds {
        for off in AROUND {
            candidates.push([x + off[0], y + off[1], z + off[2]]);
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    let mut changed: std::collections::BTreeMap<[i32; 3], u32> = std::collections::BTreeMap::new();
    // A couple of passes propagate wall post/side dependencies within a single refresh.
    for _ in 0..4 {
        let mut moved = false;
        for &p in &candidates {
            let state = world.block_state(p[0], p[1], p[2]);
            let Some(next) = recompute(world, table, solids, p, state) else { continue; };
            if next != state && world.set_block_state(p[0], p[1], p[2], next) {
                changed.insert(p, next);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    changed.into_iter().map(|(p, s)| (p[0], p[1], p[2], s)).collect()
}

/// 26.4 placement state for a fence, pane/bar, wall or fence gate. `item` may be
/// a full or short block id; `yaw` is the player yaw in degrees (engine convention).
pub fn placement_state(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    item: &str,
    pos: [i32; 3],
    yaw: f32,
    waterlogged: bool,
) -> Option<u32> {
    let id = full_id(item);
    if !is_connectable(&id) {
        return None;
    }
    let block = short(&id);
    let base = table.find_state(&id, &[])?;
    if fence_gate_short(block) {
        let facing = crate::bell::facing_from_yaw(yaw);
        let in_wall = gate_in_wall(world, table, pos, facing);
        let props = [
            ("facing", facing),
            ("in_wall", bool_str(in_wall)),
            ("open", "false"),
            ("powered", "false"),
        ];
        return table.state_with(base, &props);
    }
    if wall_short(block) {
        let above = world.block_state(pos[0], pos[1] + 1, pos[2]);
        let (sides, up) = wall_sides_and_post(world, table, solids, block, pos, above);
        let props = [
            ("north", sides[0]),
            ("east", sides[1]),
            ("south", sides[2]),
            ("west", sides[3]),
            ("up", bool_str(up)),
            ("waterlogged", bool_str(waterlogged)),
        ];
        return table.state_with(base, &props);
    }
    let mut props: Vec<(&str, &'static str)> = Vec::with_capacity(5);
    for (dir, off, toward) in HOFF {
        let ns = world.block_state(pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]);
        let connected = connects(world, table, solids, block, ns, toward);
        props.push((dir, bool_str(connected)));
    }
    props.push(("waterlogged", bool_str(waterlogged)));
    table.state_with(base, &props)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer};

    fn test_world() -> (&'static BlockStateTable, World, Vec<bool>) {
        let table = BlockStateTable::load();
        let mut solids = vec![false; table.len()];
        let mut full = vec![false; table.len()];
        for id in 0..table.len() as u32 {
            let name = table.block_name(id).map(short).unwrap_or("");
            if matches!(name,
                "stone" | "glass" | "oak_planks" | "iron_block" | "oak_log" | "bricks"
                    | "dirt" | "oak_leaves" | "white_shulker_box" | "barrier" | "honey_block"
                    | "melon" | "pumpkin" | "carved_pumpkin" | "gold_block" | "diamond_block"
                    | "grass_block"
            ) {
                solids[id as usize] = true;
                full[id as usize] = true;
            }
        }
        let mut world = World::default();
        world.full_cube_states = full;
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

    fn set(
        table: &BlockStateTable,
        world: &mut World,
        x: i32, y: i32, z: i32,
        name: &str,
        props: &[(&str, &str)],
    ) -> u32 {
        let state = table.find_state(name, props).unwrap_or_else(|| panic!("missing {name} {props:?}"));
        world.set_block_state(x, y, z, state);
        state
    }

    fn value(table: &BlockStateTable, state: u32, key: &str) -> String {
        prop(table, state, key).to_string()
    }

    #[test]
    fn fences_connect_to_solid_fences_and_gates_but_not_panes_or_leaves() {
        let (table, mut world, solids) = test_world();
        let fence = set(&table, &mut world, 5, 70, 5, "minecraft:oak_fence", &[
            ("north", "false"), ("east", "false"), ("south", "false"), ("west", "false"),
            ("waterlogged", "false"),
        ]);
        set(&table, &mut world, 5, 70, 4, "minecraft:stone", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "north"), "true");
        assert_eq!(value(table, next, "east"), "false");
        set(&table, &mut world, 6, 70, 5, "minecraft:oak_fence", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "east"), "true");
        set(&table, &mut world, 5, 70, 6, "minecraft:nether_brick_fence", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "south"), "false");
        set(&table, &mut world, 6, 70, 5, "minecraft:glass_pane", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "east"), "false");
        set(&table, &mut world, 4, 70, 5, "minecraft:oak_leaves", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "west"), "false");
        set(&table, &mut world, 4, 70, 5, "minecraft:oak_fence_gate", &[
            ("facing", "south"), ("open", "false"), ("powered", "false"), ("in_wall", "false"),
        ]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "west"), "true");
        set(&table, &mut world, 4, 70, 5, "minecraft:oak_fence_gate", &[
            ("facing", "east"), ("open", "false"), ("powered", "false"), ("in_wall", "false"),
        ]);
        let next = recompute(&world, table, &solids, [5, 70, 5], fence).unwrap();
        assert_eq!(value(table, next, "west"), "false");
    }

    #[test]
    fn panes_connect_to_panes_walls_and_solid_faces_only() {
        let (table, mut world, solids) = test_world();
        let pane = set(&table, &mut world, 5, 70, 5, "minecraft:glass_pane", &[
            ("north", "false"), ("east", "false"), ("south", "false"), ("west", "false"),
            ("waterlogged", "false"),
        ]);
        set(&table, &mut world, 5, 70, 4, "minecraft:stone", &[]);
        set(&table, &mut world, 6, 70, 5, "minecraft:iron_bars", &[]);
        set(&table, &mut world, 5, 70, 6, "minecraft:cobblestone_wall", &[]);
        set(&table, &mut world, 4, 70, 5, "minecraft:oak_fence", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], pane).unwrap();
        assert_eq!(value(table, next, "north"), "true");
        assert_eq!(value(table, next, "east"), "true");
        assert_eq!(value(table, next, "south"), "true");
        assert_eq!(value(table, next, "west"), "false");
        set(&table, &mut world, 5, 70, 4, "minecraft:oak_leaves", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], pane).unwrap();
        assert_eq!(value(table, next, "north"), "false");
    }

    #[test]
    fn walls_choose_low_tall_sides_and_post_rules() {
        let (table, mut world, solids) = test_world();
        let wall = set(&table, &mut world, 5, 70, 5, "minecraft:cobblestone_wall", &[
            ("up", "false"), ("north", "none"), ("east", "none"), ("south", "none"),
            ("west", "none"), ("waterlogged", "false"),
        ]);
        let stone = set(&table, &mut world, 5, 70, 4, "minecraft:stone", &[]);
        set(&table, &mut world, 5, 70, 6, "minecraft:stone", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "low");
        assert_eq!(value(table, next, "south"), "low");
        assert_eq!(value(table, next, "up"), "false");
        set(&table, &mut world, 5, 71, 5, "minecraft:stone", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "tall");
        assert_eq!(value(table, next, "south"), "tall");
        assert_eq!(value(table, next, "up"), "false", "high wall has no wall post");
        world.set_block_state(5, 70, 6, 0);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "tall");
        assert_eq!(value(table, next, "south"), "none");
        assert_eq!(value(table, next, "up"), "true", "corner raises the post");
        world.set_block_state(5, 71, 5, 0);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "low");
        assert_eq!(value(table, next, "up"), "true");
        world.set_block_state(5, 70, 6, stone);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "low");
        assert_eq!(value(table, next, "up"), "false");
        set(&table, &mut world, 5, 71, 5, "minecraft:oak_fence", &[]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "up"), "false");
        set(&table, &mut world, 5, 71, 5, "minecraft:redstone_torch", &[("lit", "true")]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "up"), "true");
        set(&table, &mut world, 5, 71, 5, "minecraft:cobblestone_wall", &[("up", "true")]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "up"), "true");
        set(&table, &mut world, 5, 70, 4, "minecraft:glass_pane", &[]);
        set(&table, &mut world, 6, 70, 5, "minecraft:oak_fence", &[]);
        set(&table, &mut world, 4, 70, 5, "minecraft:oak_fence_gate", &[
            ("facing", "south"), ("open", "false"), ("powered", "false"), ("in_wall", "false"),
        ]);
        let next = recompute(&world, table, &solids, [5, 70, 5], wall).unwrap();
        assert_eq!(value(table, next, "north"), "low");
        assert_eq!(value(table, next, "east"), "none");
        assert_eq!(value(table, next, "west"), "low");
    }

    #[test]
    fn fence_gates_place_with_player_facing_and_track_adjacent_walls() {
        let (table, mut world, solids) = test_world();
        let mut gate = set(&table, &mut world, 5, 70, 5, "minecraft:oak_fence_gate", &[
            ("facing", "north"), ("open", "false"), ("powered", "false"), ("in_wall", "false"),
        ]);
        let next = recompute(&world, table, &solids, [5, 70, 5], gate).unwrap();
        assert_eq!(value(table, next, "in_wall"), "false");
        set(&table, &mut world, 4, 70, 5, "minecraft:cobblestone_wall", &[]);
        gate = recompute(&world, table, &solids, [5, 70, 5], gate).unwrap();
        assert_eq!(value(table, gate, "in_wall"), "true");
        world.set_block_state(4, 70, 5, 0);
        gate = recompute(&world, table, &solids, [5, 70, 5], gate).unwrap();
        assert_eq!(value(table, gate, "in_wall"), "false");
        set(&table, &mut world, 9, 70, 8, "minecraft:cobblestone_wall", &[]);
        let placed = placement_state(&world, table, &solids, "minecraft:oak_fence_gate", [8, 70, 8], 0.0, false).unwrap();
        assert_eq!(value(table, placed, "facing"), "south");
        assert_eq!(value(table, placed, "in_wall"), "true");
        assert_eq!(value(table, placed, "open"), "false");
        assert_eq!(value(table, placed, "powered"), "false");
        let placed = placement_state(&world, table, &solids, "minecraft:oak_fence_gate", [8, 70, 8], 90.0, false).unwrap();
        assert_eq!(value(table, placed, "facing"), "west");
        assert_eq!(value(table, placed, "in_wall"), "false");
    }

    #[test]
    fn fence_pane_and_wall_placements_include_neighbour_connections() {
        let (table, mut world, solids) = test_world();
        set(&table, &mut world, 5, 70, 4, "minecraft:stone", &[]);
        let fence = placement_state(&world, table, &solids, "minecraft:oak_fence", [5, 70, 5], 0.0, true).unwrap();
        assert_eq!(value(table, fence, "north"), "true");
        assert_eq!(value(table, fence, "east"), "false");
        assert_eq!(value(table, fence, "waterlogged"), "true");
        set(&table, &mut world, 6, 70, 5, "minecraft:cobblestone_wall", &[]);
        let pane = placement_state(&world, table, &solids, "minecraft:glass_pane", [5, 70, 5], 0.0, false).unwrap();
        assert_eq!(value(table, pane, "north"), "true");
        assert_eq!(value(table, pane, "east"), "true");
        world.set_block_state(6, 70, 5, 0);
        set(&table, &mut world, 5, 71, 5, "minecraft:stone", &[]);
        let wall = placement_state(&world, table, &solids, "minecraft:cobblestone_wall", [5, 70, 5], 0.0, false).unwrap();
        assert_eq!(value(table, wall, "north"), "tall");
        assert_eq!(value(table, wall, "up"), "true");
        set(&table, &mut world, 5, 70, 6, "minecraft:stone", &[]);
        let wall = placement_state(&world, table, &solids, "minecraft:cobblestone_wall", [5, 70, 5], 0.0, false).unwrap();
        assert_eq!(value(table, wall, "north"), "tall");
        assert_eq!(value(table, wall, "south"), "tall");
        assert_eq!(value(table, wall, "up"), "false");
        let placed = placement_state(&world, table, &solids, "minecraft:oak_fence", [5, 70, 5], 0.0, false).unwrap();
        assert_eq!(value(table, placed, "north"), "true");
    }

    #[test]
    fn neighbor_updates_recompute_stale_shapes() {
        let (table, mut world, solids) = test_world();
        let _ = set(&table, &mut world, 5, 70, 5, "minecraft:oak_fence", &[
            ("north", "false"), ("east", "false"), ("south", "false"), ("west", "false"),
            ("waterlogged", "false"),
        ]);
        set(&table, &mut world, 5, 70, 4, "minecraft:stone", &[]);
        let changed = neighbor_update(&mut world, table, &solids, &[(5, 70, 4)]);
        assert!(changed.iter().any(|&(x, y, z, s)| (x, y, z) == (5, 70, 5) && prop(table, s, "north") == "true"));
        assert_eq!(prop(table, world.block_state(5, 70, 5), "north"), "true");
        world.set_block_state(5, 70, 4, 0);
        let changed = neighbor_update(&mut world, table, &solids, &[(5, 70, 4)]);
        assert!(changed.iter().any(|&(x, y, z, s)| (x, y, z) == (5, 70, 5) && prop(table, s, "north") == "false"));
        assert_eq!(prop(table, world.block_state(5, 70, 5), "north"), "false");
        let _ = set(&table, &mut world, 8, 70, 8, "minecraft:cobblestone_wall", &[
            ("up", "false"), ("north", "none"), ("east", "none"), ("south", "none"),
            ("west", "none"), ("waterlogged", "false"),
        ]);
        set(&table, &mut world, 8, 70, 7, "minecraft:stone", &[]);
        set(&table, &mut world, 8, 70, 9, "minecraft:stone", &[]);
        neighbor_update(&mut world, table, &solids, &[(8, 70, 8)]);
        assert_eq!(prop(table, world.block_state(8, 70, 8), "north"), "low");
        assert_eq!(prop(table, world.block_state(8, 70, 8), "up"), "false");
        set(&table, &mut world, 8, 71, 8, "minecraft:stone", &[]);
        neighbor_update(&mut world, table, &solids, &[(8, 71, 8)]);
        assert_eq!(prop(table, world.block_state(8, 70, 8), "north"), "tall");
        assert_eq!(prop(table, world.block_state(8, 70, 8), "south"), "tall");
        assert_eq!(prop(table, world.block_state(8, 70, 8), "up"), "false");
        let _ = set(&table, &mut world, 11, 70, 8, "minecraft:oak_fence_gate", &[
            ("facing", "north"), ("open", "false"), ("powered", "false"), ("in_wall", "false"),
        ]);
        set(&table, &mut world, 10, 70, 8, "minecraft:cobblestone_wall", &[]);
        neighbor_update(&mut world, table, &solids, &[(10, 70, 8)]);
        assert_eq!(prop(table, world.block_state(11, 70, 8), "in_wall"), "true");
    }
}
