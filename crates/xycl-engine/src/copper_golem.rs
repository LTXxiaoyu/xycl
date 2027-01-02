use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use xycl_game::world::World;
use xycl_game::Entity;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const GOLEM_NAME: &str = "minecraft:copper_golem";
pub const UNSET_WEATHERING: i64 = -1;
pub const WAXED_IGNORE: i64 = -2;
const WEATHERING_FROM: i64 = 504000;
const WEATHERING_TO: i64 = 552000;
const TURN_TO_STATUE_CHANCE: f32 = 0.0058;
const STATUE_BASE: usize = 12;
const FACINGS: [&str; 4] = ["south", "west", "north", "east"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GolemState {
    #[serde(default)]
    pub oxidation: u8,
    #[serde(default = "default_next_tick")]
    pub next_tick: i64,
    #[serde(default)]
    pub antenna: bool,
}

fn default_next_tick() -> i64 {
    UNSET_WEATHERING
}

impl Default for GolemState {
    fn default() -> Self {
        Self { oxidation: 0, next_tick: UNSET_WEATHERING, antenna: false }
    }
}

impl GolemState {
    pub fn is_waxed(&self) -> bool {
        self.next_tick == WAXED_IGNORE
    }

    pub fn set_waxed(&mut self, waxed: bool) {
        if waxed != self.is_waxed() {
            self.next_tick = if waxed { WAXED_IGNORE } else { UNSET_WEATHERING };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interact {
    Honeycomb,
    AxeWaxOff,
    AxeScrape,
    Shears,
    None,
}

pub struct Conversion {
    pub id: i32,
    pub pos: [i32; 3],
    pub state: u32,
    pub copper: i32,
    pub poppy: bool,
}

fn next_rand(rng: &mut u64) -> u64 {
    let mut x = *rng;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *rng = x;
    x
}

fn rand_range(rng: &mut u64, lo: i64, hi: i64) -> i64 {
    lo + (next_rand(rng) % (hi - lo + 1) as u64) as i64
}

fn rand_f32(rng: &mut u64) -> f32 {
    (next_rand(rng) >> 40) as f32 / 16_777_216.0
}

pub fn facing_from_yaw(yaw: f32) -> &'static str {
    let index = (((yaw as f64) / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    FACINGS[index as usize]
}

pub fn yaw_from_facing(facing: &str) -> Option<f32> {
    FACINGS.iter().position(|f| *f == facing).map(|i| i as f32 * 90.0)
}

pub fn statue_yaw(table: &BlockStateTable, state: u32) -> f32 {
    parse_props(table.variant_key(state)).get("facing").and_then(|f| yaw_from_facing(f)).unwrap_or(0.0)
}

pub fn oxidized_statue_state(table: &BlockStateTable, facing: &str, pose: &str) -> Option<u32> {
    let name = crate::copper::name_for(false, STATUE_BASE, 3);
    table.find_state(&name, &[("facing", facing), ("copper_golem_pose", pose), ("waterlogged", "false")])
}

pub fn interact(state: &mut GolemState, held: &str) -> Interact {
    if held == "minecraft:honeycomb" && !state.is_waxed() {
        state.set_waxed(true);
        return Interact::Honeycomb;
    }
    if held.ends_with("_axe") {
        if state.is_waxed() {
            state.set_waxed(false);
            return Interact::AxeWaxOff;
        }
        if state.oxidation > 0 {
            state.oxidation -= 1;
            state.next_tick = UNSET_WEATHERING;
            return Interact::AxeScrape;
        }
    }
    if held == "minecraft:shears" && state.antenna {
        state.antenna = false;
        return Interact::Shears;
    }
    Interact::None
}

pub fn tick(
    entities: &mut HashMap<i32, Entity>,
    states: &mut HashMap<i32, GolemState>,
    world: &World,
    table: &BlockStateTable,
    now: u64,
    rng: &mut u64,
) -> Vec<Conversion> {
    let Some(kind) = xycl_game::builtin::entity_type_id(GOLEM_NAME) else {
        return Vec::new();
    };
    let kind = kind as i32;
    let ids: Vec<i32> = entities.iter().filter(|(_, e)| e.kind == kind).map(|(id, _)| *id).collect();
    states.retain(|id, _| ids.contains(id));
    let mut out = Vec::new();
    for id in ids {
        let (ready, antenna) = {
            let state = states.entry(id).or_default();
            if state.is_waxed() {
                continue;
            }
            if state.next_tick == UNSET_WEATHERING {
                state.next_tick = now as i64 + rand_range(rng, WEATHERING_FROM, WEATHERING_TO);
                continue;
            }
            let was_oxidized = state.oxidation == 3;
            if now as i64 >= state.next_tick && !was_oxidized {
                state.oxidation = (state.oxidation + 1).min(3);
                state.next_tick = if state.oxidation == 3 {
                    0
                } else {
                    state.next_tick.saturating_add(rand_range(rng, WEATHERING_FROM, WEATHERING_TO))
                };
            }
            (was_oxidized, state.antenna)
        };
        if !ready {
            continue;
        }
        let Some(entity) = entities.get(&id) else {
            continue;
        };
        let pos = [
            entity.pos[0].floor() as i32,
            entity.pos[1].floor() as i32,
            entity.pos[2].floor() as i32,
        ];
        if world.block_state(pos[0], pos[1], pos[2]) != 0 {
            continue;
        }
        if rand_f32(rng) > TURN_TO_STATUE_CHANCE {
            continue;
        }
        let facing = facing_from_yaw(entity.yaw);
        let pose = crate::statue::POSES[(next_rand(rng) & 3) as usize];
        let Some(block_state) = oxidized_statue_state(table, facing, pose) else {
            continue;
        };
        let copper = 1 + (next_rand(rng) % 3) as i32;
        entities.remove(&id);
        states.remove(&id);
        out.push(Conversion { id, pos, state: block_state, copper, poppy: antenna });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golem_weathering_matches_vanilla_intervals_and_waxing() {
        let mut state = GolemState::default();
        assert!(!state.is_waxed());
        state.next_tick = 1000;
        state.set_waxed(true);
        assert_eq!(state.next_tick, WAXED_IGNORE);
        state.set_waxed(true);
        assert_eq!(state.next_tick, WAXED_IGNORE);
        state.set_waxed(false);
        assert_eq!(state.next_tick, UNSET_WEATHERING);
        assert_eq!(interact(&mut state, "minecraft:poppy"), Interact::None);
        state.antenna = true;
        assert_eq!(interact(&mut state, "minecraft:shears"), Interact::Shears);
        assert!(!state.antenna);
        assert_eq!(interact(&mut state, "minecraft:shears"), Interact::None);
    }

    #[test]
    fn golem_facing_round_trips_yaw() {
        assert_eq!(facing_from_yaw(0.0), "south");
        assert_eq!(facing_from_yaw(90.0), "west");
        assert_eq!(facing_from_yaw(180.0), "north");
        assert_eq!(facing_from_yaw(-90.0), "east");
        assert_eq!(facing_from_yaw(359.0), "south");
        for (i, f) in FACINGS.iter().enumerate() {
            assert_eq!(yaw_from_facing(f), Some(i as f32 * 90.0));
        }
    }
}
