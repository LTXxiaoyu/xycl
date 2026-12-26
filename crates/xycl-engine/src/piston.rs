//! Single-player pistons (normal and sticky).
//!
//! A piston extends when any neighbour other than the one it faces powers it,
//! pushing up to 12 blocks along its facing direction (instantly, without the
//! moving-piston animation) and placing a `piston_head` in front of itself.
//! Blocks that vanilla pops (plants, torches, redstone wire, ...) are destroyed
//! instead, and block entities, fluids, extended pistons and highly resistant
//! blocks stop the push. Sticky pistons pull the block two cells in front back
//! when they retract. Slime/honey block adhesion, block drop items and piston
//! sounds are not simulated.

use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const MAX_PUSH: usize = 12;

fn prop_true(table: &BlockStateTable, state: u32, key: &str) -> bool {
    parse_props(table.variant_key(state)).get(key).copied() == Some("true")
}

fn facing_name(table: &BlockStateTable, state: u32) -> &'static str {
    match parse_props(table.variant_key(state)).get("facing").copied().unwrap_or("north") {
        "south" => "south",
        "west" => "west",
        "east" => "east",
        "up" => "up",
        "down" => "down",
        _ => "north",
    }
}

fn facing_vec(table: &BlockStateTable, state: u32) -> [i32; 3] {
    match facing_name(table, state) {
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => [0, 0, -1],
    }
}

pub fn is_piston_name(name: &str) -> bool {
    matches!(name, "minecraft:piston" | "minecraft:sticky_piston")
}

/// Piston facing when placed by a player looking along `yaw_degrees`: the piston
/// faces away from the player (vanilla placement rule). Other blocks keep `state`.
pub fn orient_placement(table: &BlockStateTable, state: u32, yaw_degrees: f32) -> u32 {
    let Some(name) = table.block_name(state) else { return state; };
    if !is_piston_name(name) {
        return state;
    }
    let rad = yaw_degrees.to_radians();
    let forward = [-rad.sin(), rad.cos()];
    let facing = if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    };
    table.state_with(state, &[("facing", facing)]).unwrap_or(state)
}

fn loaded(world: &World, p: [i32; 3]) -> bool {
    world.get(p[0].div_euclid(16), p[2].div_euclid(16)).is_some()
}

fn in_y(p: [i32; 3]) -> bool {
    (-64..=319).contains(&p[1])
}

fn is_block_entity_name(short: &str) -> bool {
    matches!(
        short,
        "chest" | "trapped_chest" | "barrel" | "furnace" | "blast_furnace" | "smoker"
            | "dispenser" | "dropper" | "hopper" | "brewing_stand" | "beacon" | "anvil"
            | "chipped_anvil" | "damaged_anvil" | "stonecutter" | "smithing_table"
            | "grindstone" | "loom" | "cartography_table" | "crafter" | "lectern"
            | "jukebox" | "spawner" | "decorated_pot" | "chiseled_bookshelf" | "conduit"
            | "bell" | "campfire" | "soul_campfire" | "calibrated_sculk_sensor"
            | "sculk_sensor" | "sculk_shrieker" | "sculk_catalyst" | "trial_spawner"
            | "vault" | "beehive" | "bee_nest" | "end_gateway" | "command_block"
            | "repeating_command_block" | "chain_command_block" | "structure_block"
            | "jigsaw" | "suspicious_sand" | "suspicious_gravel"
    ) || short.ends_with("_chest")
        || short.ends_with("_shulker_box")
        || short.ends_with("_sign")
        || short.ends_with("_banner")
        || short.ends_with("_bed")
        || short.ends_with("_head")
        || short.ends_with("_skull")
        || short.ends_with("_candle")
        || short.ends_with("_candle_cake")
        || short.ends_with("_hanging_sign")
}

/// Blocks a piston cannot push or pull.
fn immovable(table: &BlockStateTable, state: u32) -> bool {
    let Some(name) = table.block_name(state) else { return true; };
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    if matches!(
        short,
        "bedrock" | "barrier" | "structure_void" | "jigsaw" | "structure_block"
            | "command_block" | "repeating_command_block" | "chain_command_block"
            | "obsidian" | "crying_obsidian" | "respawn_anchor" | "enchanting_table"
            | "ender_chest" | "end_portal" | "end_portal_frame" | "end_gateway"
            | "nether_portal" | "reinforced_deepslate" | "light" | "water" | "lava"
            | "moving_piston" | "piston_head"
    ) {
        return true;
    }
    if is_block_entity_name(short) {
        return true;
    }
    is_piston_name(name) && prop_true(table, state, "extended")
}

/// Blocks that break (instead of being pushed) when a piston reaches them.
fn destroyable(table: &BlockStateTable, state: u32) -> bool {
    let Some(name) = table.block_name(state) else { return false; };
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short == "redstone_wire"
        || short.ends_with("torch")
        || short.ends_with("_sapling")
        || short.ends_with("_button")
        || short.ends_with("_pressure_plate")
        || short.ends_with("_tulip")
        || matches!(
            short,
            "short_grass" | "tall_grass" | "fern" | "large_fern" | "dead_bush"
                | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet"
                | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip"
                | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "wither_rose"
                | "sunflower" | "lilac" | "rose_bush" | "peony" | "sugar_cane"
                | "wheat" | "carrots" | "potatoes" | "beetroots" | "melon_stem"
                | "pumpkin_stem" | "attached_melon_stem" | "attached_pumpkin_stem"
                | "snow" | "tripwire" | "tripwire_hook" | "vine" | "glow_lichen"
                | "brown_mushroom" | "red_mushroom" | "sweet_berry_bush"
                | "nether_wart" | "crimson_fungus" | "warped_fungus" | "crimson_roots"
                | "warped_roots" | "nether_sprouts" | "cobweb" | "sculk_vein"
        )
}

fn piston_head_state(table: &BlockStateTable, facing: &str, sticky: bool) -> Option<u32> {
    table.find_state(
        "minecraft:piston_head",
        &[
            ("facing", facing),
            ("type", if sticky { "sticky" } else { "normal" }),
            ("short", "false"),
        ],
    )
}

fn set(world: &mut World, table: &BlockStateTable, p: [i32; 3], next: u32, changes: &mut Vec<(i32, i32, i32, u32)>) -> bool {
    if world.block_state(p[0], p[1], p[2]) == next {
        return true;
    }
    if world.set_block_state(p[0], p[1], p[2], next) {
        if table.block_name(next).is_some() || next == 0 {
            changes.push((p[0], p[1], p[2], next));
        }
        true
    } else {
        false
    }
}

/// Extends or retracts the piston at `pos` to match `powered`. Returns the
/// changed block states `(x, y, z, state)`; empty when nothing changed or the
/// push is blocked.
pub fn update(world: &mut World, table: &BlockStateTable, pos: [i32; 3], powered: bool) -> Vec<(i32, i32, i32, u32)> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return Vec::new(); };
    if !is_piston_name(name) {
        return Vec::new();
    }
    let extended = prop_true(table, state, "extended");
    if extended == powered {
        return Vec::new();
    }
    let f = facing_vec(table, state);
    let sticky = name == "minecraft:sticky_piston";
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    if powered {
        let head_pos = [pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]];
        let mut to_push: Vec<([i32; 3], u32)> = Vec::new();
        let mut to_destroy: Vec<[i32; 3]> = Vec::new();
        let mut p = head_pos;
        loop {
            if !in_y(p) || !loaded(world, p) {
                return Vec::new();
            }
            let s = world.block_state(p[0], p[1], p[2]);
            if s == 0 {
                break;
            }
            let Some(bn) = table.block_name(s) else { return Vec::new(); };
            if destroyable(table, s) {
                if p != head_pos {
                    to_destroy.push(p);
                }
                break;
            }
            if immovable(table, s) {
                return Vec::new();
            }
            if to_push.len() >= MAX_PUSH {
                return Vec::new();
            }
            to_push.push((p, s));
            p = [p[0] + f[0], p[1] + f[1], p[2] + f[2]];
            let _ = bn;
        }
        for &p in &to_destroy {
            let _ = set(world, table, p, 0, &mut changes);
        }
        for &(p, s) in to_push.iter().rev() {
            let target = [p[0] + f[0], p[1] + f[1], p[2] + f[2]];
            if !set(world, table, target, s, &mut changes) {
                return Vec::new();
            }
        }
        let Some(head) = piston_head_state(table, facing_name(table, state), sticky) else {
            return Vec::new();
        };
        if !set(world, table, head_pos, head, &mut changes) {
            return Vec::new();
        }
        if let Some(ext) = table.state_with(state, &[("extended", "true")]) {
            let _ = set(world, table, pos, ext, &mut changes);
        }
        changes
    } else {
        let head_pos = [pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]];
        let head_state = world.block_state(head_pos[0], head_pos[1], head_pos[2]);
        let has_head = table.block_name(head_state) == Some("minecraft:piston_head");
        if has_head {
            let back = [pos[0] + 2 * f[0], pos[1] + 2 * f[1], pos[2] + 2 * f[2]];
            let mut pulled: Option<u32> = None;
            if sticky && in_y(back) && loaded(world, back) {
                let s = world.block_state(back[0], back[1], back[2]);
                if s != 0 && !immovable(table, s) && !destroyable(table, s) {
                    pulled = Some(s);
                }
            }
            if let Some(s) = pulled {
                let _ = set(world, table, head_pos, s, &mut changes);
                let _ = set(world, table, back, 0, &mut changes);
            } else {
                let _ = set(world, table, head_pos, 0, &mut changes);
            }
        }
        if let Some(off) = table.state_with(state, &[("extended", "false")]) {
            let _ = set(world, table, pos, off, &mut changes);
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piston_orientation_faces_away_from_the_player() {
        let table = BlockStateTable::load();
        let piston = table.find_state("minecraft:piston", &[]).unwrap();
        assert_eq!(facing_vec(&table, orient_placement(&table, piston, 0.0)), [0, 0, 1]);
        let turned = orient_placement(&table, piston, 90.0);
        assert_eq!(facing_vec(&table, turned), [-1, 0, 0]);
    }
}
