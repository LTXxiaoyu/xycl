//! Single-player bells (26.4 BellBlock / BellBlockEntity semantics).
//!
//! Bells attach to the floor, ceiling, a single wall or two opposite walls.
//! Right-clicking the body on a proper side rings them, as does a rising
//! redstone signal (which also drives the blockstate `powered` flag). The
//! block entity shakes for 50 ticks, resonates after 5 ticks when a raider
//! (within 32 blocks of a raider cached within 48 blocks on the ring) is
//! nearby, and stops resonating after 40 more ticks. Animation state is not
//! saved to disk, matching the vanilla block entity.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const BELL: &str = "minecraft:bell";
pub const SHAKE_TICKS: i32 = 50;
pub const RESONATION_TICKS: i32 = 40;
pub const RESONATE_START_TICKS: i32 = 5;
pub const SEARCH_RADIUS: f64 = 48.0;
pub const HEAR_RADIUS: f64 = 32.0;
pub const RAIDER_IDS: [&str; 6] = ["evoker", "pillager", "ravager", "vindicator", "illusioner", "witch"];

pub fn is_bell(name: &str) -> bool {
    name == BELL
}

pub fn is_raider(kind: &str) -> bool {
    let short = kind.strip_prefix("minecraft:").unwrap_or(kind);
    RAIDER_IDS.contains(&short)
}

fn solid(states: &[bool], state: u32) -> bool {
    states.get(state as usize).copied().unwrap_or(false)
}

fn prop_of(table: &BlockStateTable, state: u32, key: &str) -> String {
    parse_props(table.variant_key(state)).get(key).copied().unwrap_or("").to_string()
}

/// Returns (facing, attachment) properties of a bell block state.
pub fn facing_attachment(table: &BlockStateTable, state: u32) -> (String, String) {
    (prop_of(table, state, "facing"), prop_of(table, state, "attachment"))
}

fn axis_of(direction: &str) -> &'static str {
    match direction {
        "north" | "south" => "z",
        "west" | "east" => "x",
        "up" | "down" => "y",
        _ => "",
    }
}

fn opposite_name(direction: &str) -> &'static str {
    match direction {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        "up" => "down",
        _ => "up",
    }
}

fn facing_vec(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

/// Horizontal direction a player with `yaw_degrees` faces (engine yaw 0 looks
/// south); equals vanilla `Direction.fromYRot`.
pub fn facing_from_yaw(yaw_degrees: f32) -> &'static str {
    let index = ((yaw_degrees as f64) / 90.0 + 0.5).floor();
    ["south", "west", "north", "east"][(index as i64).rem_euclid(4) as usize]
}

/// Wall bell facing for a placement adjacent to the clicked face:
/// `off` is the new block position relative to the clicked block.
pub fn wall_facing(off: (i32, i32, i32)) -> Option<&'static str> {
    match off {
        (1, 0, 0) => Some("west"),
        (-1, 0, 0) => Some("east"),
        (0, 0, 1) => Some("north"),
        (0, 0, -1) => Some("south"),
        _ => None,
    }
}

pub fn face_axis(face: i32) -> &'static str {
    match face {
        0 | 1 => "y",
        2 | 3 => "z",
        _ => "x",
    }
}

/// `BellBlock.isProperHit`: only side clicks below 0.8124 ring the bell.
pub fn is_proper_hit(attachment: &str, facing: &str, clicked_face: i32, click_y: f64) -> bool {
    let clicked = face_axis(clicked_face);
    if clicked == "y" || click_y > 0.8124 {
        return false;
    }
    match attachment {
        "floor" => axis_of(facing) == clicked,
        "single_wall" | "double_wall" => axis_of(facing) != clicked,
        "ceiling" => true,
        _ => false,
    }
}

pub fn can_survive(table: &BlockStateTable, world: &World, solid_states: &[bool], pos: [i32; 3], state: u32) -> bool {
    let attachment = prop_of(table, state, "attachment");
    let facing = prop_of(table, state, "facing");
    match attachment.as_str() {
        "floor" => solid(solid_states, world.block_state(pos[0], pos[1] - 1, pos[2])),
        "ceiling" => solid(solid_states, world.block_state(pos[0], pos[1] + 1, pos[2])),
        "single_wall" | "double_wall" => {
            let f = facing_vec(&facing);
            solid(solid_states, world.block_state(pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]))
        }
        _ => false,
    }
}

/// State for a newly placed bell (26.4 `BellBlock.getStateForPlacement`).
pub fn placement_state(table: &BlockStateTable, world: &World, solid_states: &[bool], pos: [i32; 3], off: (i32, i32, i32), yaw: f32) -> Option<u32> {
    let state_for = |facing: &str, attachment: &str| -> Option<u32> {
        table.find_state(BELL, &[("facing", facing), ("attachment", attachment), ("powered", "false")])
    };
    let below = solid(solid_states, world.block_state(pos[0], pos[1] - 1, pos[2]));
    let base_ok = |state: u32| -> bool { can_survive(table, world, solid_states, pos, state) };
    if off.1 != 0 {
        let attachment = if off.1 < 0 { "ceiling" } else { "floor" };
        let facing = facing_from_yaw(yaw);
        let state = state_for(facing, attachment)?;
        return if base_ok(state) { Some(state) } else { None };
    }
    let facing = wall_facing(off)?;
    let double = if off.0 != 0 {
        solid(solid_states, world.block_state(pos[0] - 1, pos[1], pos[2]))
            && solid(solid_states, world.block_state(pos[0] + 1, pos[1], pos[2]))
    } else {
        solid(solid_states, world.block_state(pos[0], pos[1], pos[2] - 1))
            && solid(solid_states, world.block_state(pos[0], pos[1], pos[2] + 1))
    };
    let attachment = if double { "double_wall" } else { "single_wall" };
    if let Some(state) = state_for(facing, attachment) {
        if base_ok(state) {
            return Some(state);
        }
    }
    let attachment = if below { "floor" } else { "ceiling" };
    let state = state_for(facing, attachment)?;
    if base_ok(state) { Some(state) } else { None }
}

/// Recomputes a bell's attachment after neighbors changed. Returns the new
/// state, or `None` when the bell can no longer survive (turns to air).
pub fn updated_state(table: &BlockStateTable, world: &World, solid_states: &[bool], pos: [i32; 3], state: u32) -> Option<u32> {
    if table.block_name(state) != Some(BELL) {
        return None;
    }
    let facing = prop_of(table, state, "facing");
    let attachment = prop_of(table, state, "attachment");
    let powered = if prop_of(table, state, "powered") == "true" { "true" } else { "false" };
    let find = |facing: &str, attachment: &str| -> Option<u32> {
        table.find_state(BELL, &[("facing", facing), ("attachment", attachment), ("powered", powered)])
    };
    match attachment.as_str() {
        "floor" => {
            if solid(solid_states, world.block_state(pos[0], pos[1] - 1, pos[2])) { Some(state) } else { None }
        }
        "ceiling" => {
            if solid(solid_states, world.block_state(pos[0], pos[1] + 1, pos[2])) { Some(state) } else { None }
        }
        "single_wall" => {
            let f = facing_vec(&facing);
            if !solid(solid_states, world.block_state(pos[0] + f[0], pos[1], pos[2] + f[2])) {
                return None;
            }
            let o = facing_vec(opposite_name(&facing));
            if solid(solid_states, world.block_state(pos[0] + o[0], pos[1], pos[2] + o[2])) {
                find(&facing, "double_wall")
            } else {
                Some(state)
            }
        }
        "double_wall" => {
            let f = facing_vec(&facing);
            let o = facing_vec(opposite_name(&facing));
            let connected = solid(solid_states, world.block_state(pos[0] + f[0], pos[1], pos[2] + f[2]));
            let other = solid(solid_states, world.block_state(pos[0] + o[0], pos[1], pos[2] + o[2]));
            match (connected, other) {
                (true, true) => Some(state),
                (false, true) => find(opposite_name(&facing), "single_wall"),
                (true, false) => find(&facing, "single_wall"),
                (false, false) => None,
            }
        }
        _ => None,
    }
}

/// Bell block-entity animation state (never saved, matching vanilla).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bell {
    pub ticks: i32,
    pub shaking: bool,
    pub click_face: Option<u8>,
    pub resonating: bool,
    pub resonation_ticks: i32,
    pub last_ring_time: u64,
    pub nearby_raiders: Option<Vec<i32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BellTick {
    pub resonate: bool,
    pub glow: Vec<i32>,
}

fn center_dist_sq(pos: [i32; 3], p: [f64; 3]) -> f64 {
    let dx = p[0] - (pos[0] as f64 + 0.5);
    let dy = p[1] - (pos[1] as f64 + 0.5);
    let dz = p[2] - (pos[2] as f64 + 0.5);
    dx * dx + dy * dy + dz * dz
}

fn raider_near(pos: [i32; 3], ids: &[i32], raiders: &[(i32, [f64; 3])], radius: f64) -> bool {
    ids.iter().any(|id| {
        raiders.iter().any(|(rid, p)| rid == id && center_dist_sq(pos, *p) < radius * radius)
    })
}

/// `BellBlockEntity.onHit` (event 1): restart the shake and refresh the cached
/// nearby-raider list when it is missing or older than 60 ticks.
pub fn on_ring(bell: &mut Bell, click_face: Option<u8>, game_time: u64, pos: [i32; 3], raiders: &[(i32, [f64; 3])]) {
    bell.shaking = true;
    bell.ticks = 0;
    bell.resonation_ticks = 0;
    if click_face.is_some() {
        bell.click_face = click_face;
    }
    if game_time > bell.last_ring_time.saturating_add(60) || bell.nearby_raiders.is_none() {
        bell.last_ring_time = game_time;
        bell.nearby_raiders = Some(
            raiders
                .iter()
                .filter(|(_, p)| center_dist_sq(pos, *p) < SEARCH_RADIUS * SEARCH_RADIUS)
                .map(|(id, _)| *id)
                .collect(),
        );
    }
}

/// `BellBlockEntity.tick`: shake timing, raider resonation start and the
/// 40-tick resonance ending with a glowing pulse on cached raiders within 48.
pub fn tick(bell: &mut Bell, pos: [i32; 3], raiders: &[(i32, [f64; 3])]) -> BellTick {
    let mut out = BellTick::default();
    if bell.shaking {
        bell.ticks += 1;
    }
    if bell.ticks >= SHAKE_TICKS {
        bell.shaking = false;
        bell.ticks = 0;
    }
    let cached = bell.nearby_raiders.clone().unwrap_or_default();
    if bell.ticks >= RESONATE_START_TICKS
        && bell.resonation_ticks == 0
        && raider_near(pos, &cached, raiders, HEAR_RADIUS)
    {
        bell.resonating = true;
        out.resonate = true;
    }
    if bell.resonating {
        if bell.resonation_ticks < RESONATION_TICKS {
            bell.resonation_ticks += 1;
        } else {
            out.glow = cached
                .iter()
                .copied()
                .filter(|id| raiders.iter().any(|(rid, p)| rid == id && center_dist_sq(pos, *p) < SEARCH_RADIUS * SEARCH_RADIUS))
                .collect();
            bell.resonating = false;
        }
    }
    out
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
        (table, world, solids)
    }

    fn bell_state(table: &BlockStateTable, facing: &str, attachment: &str) -> u32 {
        table
            .find_state(BELL, &[("facing", facing), ("attachment", attachment), ("powered", "false")])
            .unwrap()
    }

    #[test]
    fn proper_hits_follow_26_4_bell_axes() {
        // clicked faces: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east
        assert!(!is_proper_hit("floor", "north", 0, 0.3));
        assert!(!is_proper_hit("floor", "north", 1, 0.3));
        assert!(is_proper_hit("floor", "north", 2, 0.3));
        assert!(is_proper_hit("floor", "north", 3, 0.8124));
        assert!(!is_proper_hit("floor", "north", 3, 0.81241));
        assert!(!is_proper_hit("floor", "north", 4, 0.3));
        assert!(is_proper_hit("floor", "east", 4, 0.5));
        assert!(is_proper_hit("single_wall", "north", 4, 0.5));
        assert!(!is_proper_hit("single_wall", "north", 2, 0.5));
        assert!(!is_proper_hit("double_wall", "east", 5, 0.5));
        assert!(is_proper_hit("double_wall", "east", 2, 0.5));
        assert!(!is_proper_hit("ceiling", "south", 1, 0.2));
        assert!(is_proper_hit("ceiling", "south", 3, 0.5));
        assert!(!is_proper_hit("ceiling", "south", 3, 0.81241));
        assert!(!is_proper_hit("unknown", "south", 3, 0.3));
    }

    #[test]
    fn placement_floor_ceiling_wall_and_double_wall() {
        let (table, mut world, solids) = test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        // floor bell on stone, facing = player's horizontal direction
        world.set_block_state(4, 69, 4, stone);
        let floor = placement_state(table, &world, &solids, [4, 70, 4], (0, 1, 0), 0.0).unwrap();
        assert_eq!(prop_of(table, floor, "attachment"), "floor");
        assert_eq!(prop_of(table, floor, "facing"), "south");
        let upper = placement_state(table, &world, &solids, [4, 70, 4], (0, 1, 0), 90.0).unwrap();
        assert_eq!(prop_of(table, upper, "facing"), "west");
        assert!(placement_state(table, &world, &solids, [4, 72, 4], (0, 1, 0), 0.0).is_none());
        // ceiling bell under stone
        world.set_block_state(6, 71, 6, stone);
        let ceiling = placement_state(table, &world, &solids, [6, 70, 6], (0, -1, 0), -90.0).unwrap();
        assert_eq!(prop_of(table, ceiling, "attachment"), "ceiling");
        assert_eq!(prop_of(table, ceiling, "facing"), "east");
        assert!(placement_state(table, &world, &solids, [6, 72, 6], (0, -1, 0), 0.0).is_none());
        // wall bell on the east side of a stone block (new block at x=10, off=(1,0,0)): facing west
        world.set_block_state(8, 70, 8, stone);
        let wall = placement_state(table, &world, &solids, [9, 70, 8], (1, 0, 0), 0.0).unwrap();
        assert_eq!(prop_of(table, wall, "attachment"), "single_wall");
        assert_eq!(prop_of(table, wall, "facing"), "west");
        // both sides sturdy -> double_wall
        world.set_block_state(10, 70, 8, stone);
        let double = placement_state(table, &world, &solids, [9, 70, 8], (1, 0, 0), 0.0).unwrap();
        assert_eq!(prop_of(table, double, "attachment"), "double_wall");
        // no wall support but floor below -> fallback floor keeping wall facing
        world.set_block_state(8, 70, 8, 0);
        world.set_block_state(10, 70, 8, 0);
        world.set_block_state(9, 69, 8, stone);
        let fallback = placement_state(table, &world, &solids, [9, 70, 8], (1, 0, 0), 0.0).unwrap();
        assert_eq!(prop_of(table, fallback, "attachment"), "floor");
        assert_eq!(prop_of(table, fallback, "facing"), "west");
        // no floor either -> ceiling
        world.set_block_state(9, 69, 8, 0);
        world.set_block_state(9, 71, 8, stone);
        let hang = placement_state(table, &world, &solids, [9, 70, 8], (1, 0, 0), 0.0).unwrap();
        assert_eq!(prop_of(table, hang, "attachment"), "ceiling");
        assert_eq!(prop_of(table, hang, "facing"), "west");
        assert!(placement_state(table, &world, &solids, [9, 70, 8], (0, 0, 0), 0.0).is_none());
        assert_eq!(facing_from_yaw(0.0), "south");
        assert_eq!(facing_from_yaw(90.0), "west");
        assert_eq!(facing_from_yaw(180.0), "north");
        assert_eq!(facing_from_yaw(-90.0), "east");
    }

    #[test]
    fn updated_state_handles_wall_shapes_and_loss_of_support() {
        let (table, mut world, solids) = test_world();
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        world.set_block_state(2, 70, 2, stone);
        let single = bell_state(table, "west", "single_wall");
        assert_eq!(updated_state(table, &world, &solids, [3, 70, 2], single), Some(single));
        // add the opposite support: single -> double
        world.set_block_state(4, 70, 2, stone);
        let double = updated_state(table, &world, &solids, [3, 70, 2], single).unwrap();
        assert_eq!(prop_of(table, double, "attachment"), "double_wall");
        assert_eq!(prop_of(table, double, "facing"), "west");
        // the facing side loses its support: double -> single facing the other way
        world.set_block_state(2, 70, 2, 0);
        let flipped = updated_state(table, &world, &solids, [3, 70, 2], double).unwrap();
        assert_eq!(prop_of(table, flipped, "attachment"), "single_wall");
        assert_eq!(prop_of(table, flipped, "facing"), "east");
        // remaining support gone: air
        world.set_block_state(4, 70, 2, 0);
        assert_eq!(updated_state(table, &world, &solids, [3, 70, 2], flipped), None);
        // floor bell
        world.set_block_state(6, 69, 6, stone);
        let floor = bell_state(table, "north", "floor");
        assert_eq!(updated_state(table, &world, &solids, [6, 70, 6], floor), Some(floor));
        world.set_block_state(6, 69, 6, 0);
        assert_eq!(updated_state(table, &world, &solids, [6, 70, 6], floor), None);
        // ceiling bell
        world.set_block_state(8, 71, 8, stone);
        let ceiling = bell_state(table, "south", "ceiling");
        assert_eq!(updated_state(table, &world, &solids, [8, 70, 8], ceiling), Some(ceiling));
        world.set_block_state(8, 71, 8, 0);
        assert_eq!(updated_state(table, &world, &solids, [8, 70, 8], ceiling), None);
    }

    #[test]
    fn ring_shakes_and_raiders_cause_resonation() {
        let pos = [0, 70, 0];
        let mut bell = Bell::default();
        let raider = [(7, [0.5, 71.0, 0.5])]; // 31.5 blocks below the bell center: within 32
        on_ring(&mut bell, Some(3), 100, pos, &raider);
        assert!(bell.shaking);
        assert_eq!(bell.nearby_raiders, Some(vec![7]));
        let mut resonate_at = None;
        let mut glow_at = None;
        for t in 101..=200 {
            let out = tick(&mut bell, pos, &raider);
            if out.resonate && resonate_at.is_none() {
                resonate_at = Some(t);
            }
            if !out.glow.is_empty() && glow_at.is_none() {
                glow_at = Some((t, out.glow.clone()));
                assert_eq!(out.glow, vec![7]);
            }
        }
        assert_eq!(resonate_at, Some(105));
        assert_eq!(glow_at.map(|(t, _)| t), Some(145));
        assert!(!bell.resonating);
        assert!(!bell.shaking);
        assert_eq!(bell.ticks, 0);
        // a raider more than 32 blocks away does not resonate
        let far = [(9, [40.0, 70.5, 0.0])];
        let mut quiet = Bell::default();
        on_ring(&mut quiet, Some(3), 100, pos, &far);
        for _ in 0..60 {
            let out = tick(&mut quiet, pos, &far);
            assert!(!out.resonate);
        }
        // raider cache only refreshes after 60 ticks or when empty
        on_ring(&mut quiet, Some(3), 160, pos, &far);
        assert_eq!(quiet.last_ring_time, 100);
        on_ring(&mut quiet, Some(3), 161, pos, &far);
        assert_eq!(quiet.last_ring_time, 161);
        // cached raider that moves away before the glow pulse is skipped
        let mut moved = Bell::default();
        on_ring(&mut moved, Some(3), 0, pos, &raider);
        let far_away = [(7, [60.0, 70.5, 0.0])];
        let mut saw_resonate = false;
        let mut saw_glow = false;
        for _ in 0..120 {
            let out = tick(&mut moved, pos, &far_away);
            saw_resonate |= out.resonate;
            saw_glow |= !out.glow.is_empty();
        }
        assert!(!saw_resonate);
        assert!(!saw_glow);
    }

    #[test]
    fn raider_kinds_match_26_4_tags() {
        for kind in ["evoker", "pillager", "ravager", "vindicator", "illusioner", "witch"] {
            assert!(is_raider(&format!("minecraft:{kind}")));
        }
        for kind in ["zombie", "skeleton", "villager", "iron_golem", "creeper"] {
            assert!(!is_raider(kind));
        }
        assert!(is_bell("minecraft:bell"));
        assert!(!is_bell("minecraft:bell_block"));
    }
}
