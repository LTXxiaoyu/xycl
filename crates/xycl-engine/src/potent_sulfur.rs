use std::collections::HashSet;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const BLOCK: &str = "minecraft:potent_sulfur";
pub const PROPERTY: &str = "potent_sulfur_state";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Potent {
    Dry,
    Wet,
    Dormant,
    Erupting,
    Continuous,
}

impl Potent {
    pub fn name(self) -> &'static str {
        match self {
            Potent::Dry => "dry",
            Potent::Wet => "wet",
            Potent::Dormant => "dormant",
            Potent::Erupting => "erupting",
            Potent::Continuous => "continuous",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "dry" => Some(Potent::Dry),
            "wet" => Some(Potent::Wet),
            "dormant" => Some(Potent::Dormant),
            "erupting" => Some(Potent::Erupting),
            "continuous" => Some(Potent::Continuous),
            _ => None,
        }
    }

    pub fn is_geyser(self) -> bool {
        matches!(self, Potent::Dormant | Potent::Erupting | Potent::Continuous)
    }

    pub fn erupts(self) -> bool {
        matches!(self, Potent::Erupting | Potent::Continuous)
    }
}

pub fn is_potent_sulfur(name: &str) -> bool {
    name == BLOCK
}

pub fn state_of(table: &BlockStateTable, state: u32) -> Option<Potent> {
    if table.block_name(state) != Some(BLOCK) {
        return None;
    }
    let props = parse_props(table.variant_key(state));
    Potent::from_name(props.get(PROPERTY)?)
}

pub fn state_for(table: &BlockStateTable, kind: Potent) -> Option<u32> {
    table.find_state(BLOCK, &[(PROPERTY, kind.name())])
}

fn is_air(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

pub fn passable(solids: &[bool], table: &BlockStateTable, state: u32) -> bool {
    let name = table.block_name(state).unwrap_or("");
    if is_air(name) || name == "minecraft:water" {
        return true;
    }
    !solids.get(state as usize).copied().unwrap_or(false)
}

pub fn water_source_at(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let name = table.block_name(state).unwrap_or("");
    let key = table.variant_key(state);
    let props = parse_props(key);
    if name == "minecraft:water" {
        return props.get("level").map(|v| *v == "0").unwrap_or(false);
    }
    props.get("waterlogged").map(|v| *v == "true").unwrap_or(false)
}

fn lava_source(state: u32, table: &BlockStateTable) -> bool {
    if table.block_name(state) != Some("minecraft:lava") {
        return false;
    }
    let key = table.variant_key(state);
    let props = parse_props(key);
    props.get("level").map(|v| *v == "0").unwrap_or(false)
}

pub fn classify(world: &World, table: &BlockStateTable, pos: [i32; 3], current: Potent) -> (Potent, bool) {
    if !water_source_at(world, table, [pos[0], pos[1] + 1, pos[2]]) {
        return (Potent::Dry, false);
    }
    let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
    if lava_source(below, table) {
        return (Potent::Continuous, false);
    }
    if table.block_name(below) == Some("minecraft:magma_block") {
        if current == Potent::Erupting {
            return (Potent::Erupting, false);
        }
        return (Potent::Dormant, current != Potent::Dormant);
    }
    (Potent::Wet, false)
}

pub fn placement_state(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> Option<u32> {
    let (kind, _) = classify(world, table, pos, Potent::Dry);
    state_for(table, kind)
}

pub fn find_gas_source(world: &World, table: &BlockStateTable, solids: &[bool], origin: [i32; 3]) -> Option<[i32; 3]> {
    let max_y = origin[1] + 5;
    let mut y = origin[1] + 1;
    while y <= max_y {
        let pos = [origin[0], y, origin[2]];
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let name = table.block_name(state).unwrap_or("");
        let water_source = water_source_at(world, table, pos);
        let open = passable(solids, table, state);
        if !water_source || (name != "minecraft:water" && !open) {
            if !is_air(name) && !open {
                return None;
            }
            return Some(pos);
        }
        y += 1;
    }
    None
}

pub fn launch_threshold(water_blocks: i32) -> f64 {
    0.3 + water_blocks.max(0) as f64 * 0.1
}

fn look_clear(world: &World, table: &BlockStateTable, solids: &[bool], from: [f64; 3], to: [f64; 3]) -> bool {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 1e-9 {
        return true;
    }
    let steps = (dist / 0.05).ceil() as i32;
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let x = (from[0] + dx * t).floor() as i32;
        let y = (from[1] + dy * t).floor() as i32;
        let z = (from[2] + dz * t).floor() as i32;
        let state = world.block_state(x, y, z);
        if !passable(solids, table, state) {
            return false;
        }
    }
    true
}

pub fn can_be_reached(world: &World, table: &BlockStateTable, solids: &[bool], source: [i32; 3], eye: [f64; 3]) -> bool {
    let block_pos = [eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32];
    let inside = world.block_state(block_pos[0], block_pos[1], block_pos[2]);
    if !passable(solids, table, inside) {
        return false;
    }
    let center = [source[0] as f64 + 0.5, source[1] as f64 + 0.5, source[2] as f64 + 0.5];
    let d2 = (eye[0] - center[0]).powi(2) + (eye[1] - center[1]).powi(2) + (eye[2] - center[2]).powi(2);
    if d2 > 9.0 {
        return false;
    }
    let below = [eye[0], eye[1] - 1.0, eye[2]];
    let below_block = [below[0].floor() as i32, below[1].floor() as i32, below[2].floor() as i32];
    if !water_source_at(world, table, below_block) {
        return false;
    }
    let from = [source[0] as f64 + 0.5, source[1] as f64, source[2] as f64 + 0.5];
    look_clear(world, table, solids, from, below)
}

pub fn find_tip_source(world: &World, table: &BlockStateTable, solids: &[bool], origin: [i32; 3], water_blocks: i32) -> i32 {
    let max_scan = 6 * water_blocks.max(0);
    for i in 0..max_scan {
        let state = world.block_state(origin[0], origin[1] + 1 + i, origin[2]);
        if !passable(solids, table, state) {
            return i;
        }
    }
    max_scan
}

#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub water_blocks: i32,
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub changes: Vec<([i32; 3], u32)>,
    pub sounds: Vec<([i32; 3], &'static str)>,
    pub launches: Vec<Launch>,
    pub gas_sources: Vec<[i32; 3]>,
}

struct PosRng {
    state: u64,
}

impl PosRng {
    fn new(seed: u64, pos: [i32; 3]) -> Self {
        let mut s = seed ^ 0xFFFF_FFFF_CA1D_E12A;
        s ^= (pos[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        s ^= (pos[1] as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s ^= (pos[2] as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
        let mut r = Self { state: s };
        let _ = r.next_u32();
        r
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next_u32() % (hi - lo + 1) as u32) as i32
    }
}

fn start_sound(state: Potent) -> &'static str {
    match state {
        Potent::Continuous => "minecraft:block.potent_sulfur.geyser_continuous_eruption",
        _ => "minecraft:block.potent_sulfur.geyser_eruption",
    }
}

fn active_sound(state: Potent) -> &'static str {
    match state {
        Potent::Continuous => "minecraft:block.potent_sulfur.geyser_continuous_eruption_active",
        _ => "minecraft:block.potent_sulfur.geyser_eruption_active",
    }
}

pub fn tick(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    positions: &mut HashSet<[i32; 3]>,
    now: u64,
    seed: u64,
) -> Outcome {
    let mut outcome = Outcome::default();
    let mut ordered: Vec<[i32; 3]> = positions.iter().copied().collect();
    ordered.sort_unstable();
    let mut removed: Vec<[i32; 3]> = Vec::new();
    for pos in ordered {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let Some(mut current) = state_of(table, state) else {
            removed.push(pos);
            continue;
        };
        let (desired, reset) = classify(world, table, pos, current);
        if desired != current {
            if let Some(new_state) = state_for(table, desired) {
                if world.set_block_state(pos[0], pos[1], pos[2], new_state) {
                    outcome.changes.push((pos, new_state));
                }
            }
            current = desired;
        }
        if reset {
            world.potent_sulfur_countdown.remove(&pos);
        }
        if current.erupts() {
            if !world.potent_sulfur_eruption.contains_key(&pos) {
                world.potent_sulfur_eruption.insert(pos, now);
                outcome.sounds.push((pos, start_sound(current)));
            }
        } else {
            world.potent_sulfur_eruption.remove(&pos);
        }
        let source = find_gas_source(world, table, solids, pos);
        if matches!(current, Potent::Wet | Potent::Dormant) && now % 10 == 0 {
            if let Some(src) = source {
                outcome.gas_sources.push(src);
            }
        }
        if matches!(current, Potent::Dormant | Potent::Erupting) && now % 20 == 0 {
            if let Some(src) = source {
                let water_blocks = (src[1] - pos[1] - 1).max(0);
                let mut countdown = world.potent_sulfur_countdown.get(&pos).copied().unwrap_or(-1);
                if countdown <= 0 {
                    let mut rng = PosRng::new(seed, pos);
                    countdown = if current == Potent::Dormant {
                        10 * (water_blocks - 1) + rng.range(15, 30)
                    } else {
                        let _ = rng.next_u32();
                        water_blocks - 1 + rng.range(1, 2)
                    };
                }
                if countdown > 0 {
                    countdown -= 1;
                }
                if countdown == 0 {
                    let next = if current == Potent::Dormant { Potent::Erupting } else { Potent::Dormant };
                    if let Some(new_state) = state_for(table, next) {
                        if world.set_block_state(pos[0], pos[1], pos[2], new_state) {
                            outcome.changes.push((pos, new_state));
                        }
                    }
                    current = next;
                    if next.erupts() {
                        world.potent_sulfur_eruption.insert(pos, now);
                        outcome.sounds.push((pos, start_sound(next)));
                    } else {
                        world.potent_sulfur_eruption.remove(&pos);
                    }
                }
                world.potent_sulfur_countdown.insert(pos, countdown);
            }
        }
        if current.erupts() {
            if let Some(src) = source {
                let water_blocks = (src[1] - pos[1] - 1).max(0);
                let force = find_tip_source(world, table, solids, pos, water_blocks);
                if force > 0 {
                    outcome.launches.push(Launch {
                        min: [pos[0] as f64, pos[1] as f64 + 1.0, pos[2] as f64],
                        max: [pos[0] as f64 + 1.0, pos[1] as f64 + 1.0 + force as f64, pos[2] as f64 + 1.0],
                        water_blocks,
                    });
                }
                if let Some(&erupted) = world.potent_sulfur_eruption.get(&pos) {
                    if now.saturating_sub(erupted) % 40 == 0 {
                        outcome.sounds.push((src, active_sound(current)));
                    }
                }
            }
        }
    }
    for pos in removed {
        positions.remove(&pos);
        world.potent_sulfur_countdown.remove(&pos);
        world.potent_sulfur_eruption.remove(&pos);
    }
    outcome
}

pub fn tick_supported(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    positions: &mut HashSet<[i32; 3]>,
    now: u64,
    seed: u64,
) -> Outcome {
    tick(world, table, solids, positions, now, seed)
}

pub fn item_state_is_block(item: &str) -> bool {
    item == BLOCK
}
