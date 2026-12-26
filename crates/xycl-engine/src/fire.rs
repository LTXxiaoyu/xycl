//! Simplified single-player fire: a scheduled tick every 30-39 game ticks,
//! ages 0..=15, 26.4 ignite/burn odds for flammable blocks, spreading into
//! nearby empty cells, rain extinguishing, soul fire support, and TNT
//! neighbour priming (returned to the engine so it can spawn the primed TNT).
//! Not simulated: dimensions/portal creation, increased fire burnout
//! attributes, waterlogged blocks and entity burning damage.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::nature::NatureRng;

const AROUND: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
const AGE_STR: [&str; 16] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15"];
const COLORS: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
const WOODS: [&str; 12] = ["oak", "spruce", "birch", "jungle", "acacia", "cherry", "dark_oak", "pale_oak", "poplar", "mangrove", "bamboo", "bamboo_mosaic"];

pub fn is_fire(name: &str) -> bool {
    matches!(name, "minecraft:fire" | "minecraft:soul_fire")
}

/// Returns `(ignite odds, burn odds)` from 26.4's FireBlock.bootStrap table, or `None` when not flammable.
pub fn flammable(name: &str) -> Option<(u32, u32)> {
    let n = name.trim_start_matches("minecraft:");
    match n {
        "composter" | "beehive" | "mangrove_roots" => return Some((5, 20)),
        "coal_block" => return Some((5, 5)),
        "pale_moss_block" | "pale_moss_carpet" | "pale_hanging_moss" => return Some((5, 100)),
        "target" => return Some((15, 20)),
        "cave_vines" | "cave_vines_plant" => return Some((15, 60)),
        "tnt" | "vine" | "glow_lichen" => return Some((15, 100)),
        "bookshelf" | "lectern" | "bee_nest" => return Some((30, 20)),
        "azalea" | "flowering_azalea" | "dried_kelp_block" | "hanging_roots" | "straw_bed" => return Some((30, 60)),
        "bamboo" | "scaffolding" => return Some((60, 60)),
        "hay_block" => return Some((60, 20)),
        "short_grass" | "fern" | "dead_bush" | "short_dry_grass" | "tall_dry_grass" | "sunflower"
        | "lilac" | "rose_bush" | "peony" | "red_shrub" | "tall_grass" | "large_fern" | "dandelion"
        | "golden_dandelion" | "poppy" | "open_eyeblossom" | "closed_eyeblossom" | "blue_orchid"
        | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip"
        | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "torchflower" | "pitcher_plant"
        | "wither_rose" | "pink_petals" | "wildflowers" | "leaf_litter" | "cactus_flower"
        | "sweet_berry_bush" | "spore_blossom" | "big_dripleaf" | "big_dripleaf_stem" | "small_dripleaf"
        | "firefly_bush" | "bush" => return Some((60, 100)),
        _ => {}
    }
    if n.ends_with("_leaves") { return Some((30, 60)); }
    if let Some(base) = n.strip_suffix("_shelf") {
        if WOODS.contains(&base) { return Some((30, 20)); }
    }
    if let Some(base) = n.strip_suffix("_log").or_else(|| n.strip_suffix("_wood")).or_else(|| n.strip_suffix("_hyphae"))
        .or_else(|| n.strip_suffix("_stem")).or_else(|| n.strip_suffix("_block"))
    {
        let base = base.strip_prefix("stripped_").unwrap_or(base);
        if WOODS.contains(&base) { return Some((5, 5)); }
    }
    for suffix in ["_planks", "_slab", "_stairs", "_fence_gate", "_fence"] {
        if let Some(base) = n.strip_suffix(suffix) {
            if WOODS.contains(&base) { return Some((5, 20)); }
        }
    }
    if let Some(base) = n.strip_suffix("_wool") {
        if COLORS.contains(&base) { return Some((30, 60)); }
    }
    if let Some(base) = n.strip_suffix("_wool_stairs").or_else(|| n.strip_suffix("_wool_slab")) {
        if COLORS.contains(&base) { return Some((30, 60)); }
    }
    if let Some(base) = n.strip_suffix("_carpet") {
        if COLORS.contains(&base) { return Some((60, 20)); }
    }
    None
}

pub fn can_burn(name: &str) -> bool { flammable(name).is_some() }

/// Fire state at `pos` according to 26.4 FireBlock.getStateForPlacement / BaseFireBlock.getState:
/// soul fire over soul sand/soil, otherwise fire with side flags for flammable neighbours.
/// Returns `None` when the fire could not survive there.
pub fn placement_state(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3]) -> Option<u32> {
    let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
    let below_name = table.block_name(below).unwrap_or("minecraft:air");
    if below_name == "minecraft:soul_sand" || below_name == "minecraft:soul_soil" {
        return table.find_state("minecraft:soul_fire", &[]);
    }
    let base = table.find_state("minecraft:fire", &[("age", "0"), ("north", "false"), ("east", "false"), ("south", "false"), ("west", "false"), ("up", "false")])?;
    let below_solid = solids.get(below as usize).copied().unwrap_or(false);
    let east = can_burn(table.block_name(world.block_state(pos[0] + 1, pos[1], pos[2])).unwrap_or("minecraft:air"));
    let west = can_burn(table.block_name(world.block_state(pos[0] - 1, pos[1], pos[2])).unwrap_or("minecraft:air"));
    let south = can_burn(table.block_name(world.block_state(pos[0], pos[1], pos[2] + 1)).unwrap_or("minecraft:air"));
    let north = can_burn(table.block_name(world.block_state(pos[0], pos[1], pos[2] - 1)).unwrap_or("minecraft:air"));
    let up = can_burn(table.block_name(world.block_state(pos[0], pos[1] + 1, pos[2])).unwrap_or("minecraft:air"));
    let supported = below_solid || can_burn(below_name);
    if !supported && !(east || west || south || north || up) { return None; }
    if supported { return Some(base); }
    table.find_state("minecraft:fire", &[
        ("age", "0"),
        ("east", if east { "true" } else { "false" }),
        ("west", if west { "true" } else { "false" }),
        ("south", if south { "true" } else { "false" }),
        ("north", if north { "true" } else { "false" }),
        ("up", if up { "true" } else { "false" }),
    ])
}

fn state_with_age(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], age: u8) -> Option<u32> {
    let base = placement_state(world, table, solids, pos)?;
    if table.block_name(base) == Some("minecraft:fire") {
        table.state_with(base, &[("age", AGE_STR[age.min(15) as usize])])
    } else {
        Some(base)
    }
}

/// Schedules a fire tick. Positions that already have a pending tick keep their existing one.
pub fn schedule(world: &mut World, pos: [i32; 3], delay: u64) {
    if world.scheduled_ticks.iter().any(|&(_, p)| p == pos) { return; }
    world.scheduled_ticks.push((world.game_time.saturating_add(delay), pos));
}

#[derive(Default)]
pub struct FireOutcome {
    pub changes: Vec<(i32, i32, i32, u32)>,
    /// TNT blocks removed by burning, in the order they were reached; the caller primes them.
    pub tnt: Vec<[i32; 3]>,
}

fn set(world: &mut World, pos: [i32; 3], state: u32, out: &mut FireOutcome) -> bool {
    if world.block_state(pos[0], pos[1], pos[2]) == state { return false; }
    if world.set_block_state(pos[0], pos[1], pos[2], state) {
        out.changes.push((pos[0], pos[1], pos[2], state));
        true
    } else {
        false
    }
}

/// Runs the scheduled fire ticks collected by the redstone scheduler. `raining` is global
/// (single-player weather), and `difficulty` uses vanilla ids (0..=3).
pub fn tick_fired(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    fired: &[[i32; 3]],
    rng: &mut NatureRng,
    raining: bool,
    difficulty: i32,
) -> FireOutcome {
    let mut out = FireOutcome::default();
    let mut seen: Vec<[i32; 3]> = Vec::new();
    for &pos in fired {
        if seen.contains(&pos) { continue; }
        seen.push(pos);
        let state0 = world.block_state(pos[0], pos[1], pos[2]);
        let Some(name) = table.block_name(state0) else { continue; };
        if name == "minecraft:soul_fire" {
            let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
            let below_name = table.block_name(below).unwrap_or("minecraft:air");
            if below_name != "minecraft:soul_sand" && below_name != "minecraft:soul_soil" {
                set(world, pos, 0, &mut out);
            }
            continue;
        }
        if name != "minecraft:fire" { continue; }
        schedule(world, pos, 30 + (rng.next_u32() % 10) as u64);
        let below = world.block_state(pos[0], pos[1] - 1, pos[2]);
        let below_name = table.block_name(below).unwrap_or("minecraft:air");
        let below_solid = solids.get(below as usize).copied().unwrap_or(false);
        let valid_location = AROUND.iter().any(|d| {
            let other = world.block_state(pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]);
            can_burn(table.block_name(other).unwrap_or("minecraft:air"))
        });
        if !(below_solid || valid_location) { set(world, pos, 0, &mut out); continue; }
        let infini = below_name == "minecraft:netherrack" || below_name == "minecraft:magma_block";
        let age = parse_props(table.variant_key(state0)).get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15);
        if !infini && raining && ((rng.next_u32() % 1000) as f32 / 1000.0) < 0.2f32 + age as f32 * 0.03f32 {
            set(world, pos, 0, &mut out);
            continue;
        }
        let new_age = (age + ((rng.next_u32() % 3) / 2) as u8).min(15);
        let Some(normalized) = state_with_age(world, table, solids, pos, new_age) else { set(world, pos, 0, &mut out); continue; };
        if normalized != state0 { set(world, pos, normalized, &mut out); }
        let current_name = table.block_name(normalized).unwrap_or("minecraft:fire");
        if current_name == "minecraft:soul_fire" { continue; }
        if !infini {
            if !valid_location {
                if !below_solid || age > 3 { set(world, pos, 0, &mut out); }
                continue;
            }
            if age == 15 && (rng.next_u32() % 4) == 0 && !can_burn(below_name) {
                set(world, pos, 0, &mut out);
                continue;
            }
        }
        const BURN_CHANCES: [([i32; 3], u32); 6] = [
            ([1, 0, 0], 300), ([-1, 0, 0], 300), ([0, -1, 0], 250),
            ([0, 1, 0], 250), ([0, 0, 1], 300), ([0, 0, -1], 300),
        ];
        for (d, chance) in BURN_CHANCES {
            let np = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            let ns = world.block_state(np[0], np[1], np[2]);
            let nn = table.block_name(ns).unwrap_or("minecraft:air");
            let Some((_, burn)) = flammable(nn) else { continue; };
            if (rng.next_u32() % chance) >= burn { continue; }
            if !raining && (rng.next_u32() % (age as u32 + 10)) < 5 {
                let spread_age = (age + ((rng.next_u32() % 5) / 4) as u8).min(15);
                if let Some(fire) = state_with_age(world, table, solids, np, spread_age) {
                    if fire != ns && world.set_block_state(np[0], np[1], np[2], fire) {
                        out.changes.push((np[0], np[1], np[2], fire));
                        schedule(world, np, 30 + (rng.next_u32() % 10) as u64);
                    }
                }
            } else if set(world, np, 0, &mut out) {
                if nn == "minecraft:tnt" { out.tnt.push(np); }
            }
        }
        for dx in -1..=1i32 {
            for dz in -1..=1i32 {
                for dy in -1..=4i32 {
                    if dx == 0 && dy == 0 && dz == 0 { continue; }
                    let rate: u32 = 100 + if dy > 1 { ((dy - 1) * 100) as u32 } else { 0 };
                    let tp = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                    if world.block_state(tp[0], tp[1], tp[2]) != 0 { continue; }
                    let mut ignite = 0u32;
                    for d in AROUND {
                        let nn = table.block_name(world.block_state(tp[0] + d[0], tp[1] + d[1], tp[2] + d[2])).unwrap_or("minecraft:air");
                        if let Some((ig, _)) = flammable(nn) { if ig > ignite { ignite = ig; } }
                    }
                    if ignite == 0 { continue; }
                    let odds = (ignite as i32 + 40 + difficulty * 7) / (age as i32 + 30);
                    if odds <= 0 || (rng.next_u32() % rate) > odds as u32 { continue; }
                    if raining { continue; }
                    let spread_age = (age + ((rng.next_u32() % 5) / 4) as u8).min(15);
                    if let Some(fire) = state_with_age(world, table, solids, tp, spread_age) {
                        if fire != 0 && world.set_block_state(tp[0], tp[1], tp[2], fire) {
                            out.changes.push((tp[0], tp[1], tp[2], fire));
                            schedule(world, tp, 30 + (rng.next_u32() % 10) as u64);
                        }
                    }
                }
            }
        }
    }
    out
}
