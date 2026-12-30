//! 26.4 copper oxidation, waxing/scraping, axe stripping and copper bulbs.
//!
//! The fifteen copper collections weather through four stages (unaffected,
//! exposed, weathered, oxidized) and can be waxed with honeycomb. Axes scrape
//! one oxidation step, remove wax, or strip logs/wood/stems. Copper bulbs flip
//! `lit` when their `powered` state changes; lit bulbs emit 15/12/8/4 light and
//! a comparator reads 15 when lit, else 0.

use crate::nature::{NatureOutcome, NatureRng};
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

const STAGES: [&str; 4] = ["", "exposed_", "weathered_", "oxidized_"];
pub(crate) const BASES: [&str; 15] = [
    "copper_block", "cut_copper", "chiseled_copper", "cut_copper_slab", "cut_copper_stairs",
    "copper_door", "copper_trapdoor", "copper_bars", "copper_grate", "copper_bulb",
    "copper_lantern", "copper_chest", "copper_golem_statue", "lightning_rod", "copper_chain",
];
const BULB_LIGHT: [u8; 4] = [15, 12, 8, 4];
const STRIPPED: [(&str, &str); 25] = [
    ("minecraft:oak_wood", "minecraft:stripped_oak_wood"),
    ("minecraft:oak_log", "minecraft:stripped_oak_log"),
    ("minecraft:dark_oak_wood", "minecraft:stripped_dark_oak_wood"),
    ("minecraft:dark_oak_log", "minecraft:stripped_dark_oak_log"),
    ("minecraft:pale_oak_wood", "minecraft:stripped_pale_oak_wood"),
    ("minecraft:pale_oak_log", "minecraft:stripped_pale_oak_log"),
    ("minecraft:poplar_wood", "minecraft:stripped_poplar_wood"),
    ("minecraft:poplar_log", "minecraft:stripped_poplar_log"),
    ("minecraft:acacia_wood", "minecraft:stripped_acacia_wood"),
    ("minecraft:acacia_log", "minecraft:stripped_acacia_log"),
    ("minecraft:cherry_wood", "minecraft:stripped_cherry_wood"),
    ("minecraft:cherry_log", "minecraft:stripped_cherry_log"),
    ("minecraft:birch_wood", "minecraft:stripped_birch_wood"),
    ("minecraft:birch_log", "minecraft:stripped_birch_log"),
    ("minecraft:jungle_wood", "minecraft:stripped_jungle_wood"),
    ("minecraft:jungle_log", "minecraft:stripped_jungle_log"),
    ("minecraft:spruce_wood", "minecraft:stripped_spruce_wood"),
    ("minecraft:spruce_log", "minecraft:stripped_spruce_log"),
    ("minecraft:warped_stem", "minecraft:stripped_warped_stem"),
    ("minecraft:warped_hyphae", "minecraft:stripped_warped_hyphae"),
    ("minecraft:crimson_stem", "minecraft:stripped_crimson_stem"),
    ("minecraft:crimson_hyphae", "minecraft:stripped_crimson_hyphae"),
    ("minecraft:mangrove_wood", "minecraft:stripped_mangrove_wood"),
    ("minecraft:mangrove_log", "minecraft:stripped_mangrove_log"),
    ("minecraft:bamboo_block", "minecraft:stripped_bamboo_block"),
];

fn short(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn stage_name(base: usize, stage: u8) -> &'static str {
    if stage == 0 {
        BASES[base]
    } else if base == 0 {
        // copper_block -> exposed_copper / weathered_copper / oxidized_copper
        "copper"
    } else {
        BASES[base]
    }
}

fn base_from_stage(short_name: &str) -> Option<(usize, u8)> {
    for stage in 0..4u8 {
        for (base, _) in BASES.iter().enumerate() {
            let candidate = format!("{}{}", STAGES[stage as usize], stage_name(base, stage));
            if short_name == candidate {
                return Some((base, stage));
            }
        }
    }
    None
}

/// (waxed, base index, oxidation stage) for any copper collection block.
pub fn decompose(name: &str) -> Option<(bool, usize, u8)> {
    let s = short(name);
    if let Some(rest) = s.strip_prefix("waxed_") {
        base_from_stage(rest).map(|(base, stage)| (true, base, stage))
    } else {
        base_from_stage(s).map(|(base, stage)| (false, base, stage))
    }
}

pub fn name_for(waxed: bool, base: usize, stage: u8) -> String {
    format!("minecraft:{}{}{}", if waxed { "waxed_" } else { "" }, STAGES[stage as usize], stage_name(base, stage))
}

pub fn is_copper_bulb(name: &str) -> bool {
    matches!(decompose(name), Some((_, base, _)) if BASES[base] == "copper_bulb")
}

/// Light props for a copper bulb state (block light, emission); None if not a bulb.
pub fn bulb_light_props(table: &BlockStateTable, state: u32) -> Option<(u8, u8)> {
    let name = table.block_name(state)?;
    let (_, base, stage) = decompose(name)?;
    if BASES[base] != "copper_bulb" {
        return None;
    }
    let lit = parse_props(table.variant_key(state)).get("lit").copied() == Some("true");
    Some((15, if lit { BULB_LIGHT[stage as usize] } else { 0 }))
}

pub fn waxed_of(name: &str) -> Option<String> {
    let (waxed, base, stage) = decompose(name)?;
    if waxed { None } else { Some(name_for(true, base, stage)) }
}

pub fn wax_off(name: &str) -> Option<String> {
    let (waxed, base, stage) = decompose(name)?;
    if waxed { Some(name_for(false, base, stage)) } else { None }
}

pub fn previous_oxidation(name: &str) -> Option<String> {
    let (waxed, base, stage) = decompose(name)?;
    if !waxed && stage > 0 { Some(name_for(false, base, stage - 1)) } else { None }
}

/// First (unoxidized) state of a non-waxed copper block, keeping all shared
/// properties. 26.4 `WeatheringCopper.getFirst` used by lightning strikes.
pub fn first_oxidation_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    let name = table.block_name(state)?;
    let (waxed, base, _) = decompose(name)?;
    if waxed { return None; }
    copy_properties(table, state, &name_for(false, base, 0))
}

/// One oxidation stage less for a non-waxed copper block, keeping properties.
pub fn previous_oxidation_state(table: &BlockStateTable, state: u32) -> Option<u32> {
    let name = table.block_name(state)?;
    let (waxed, base, stage) = decompose(name)?;
    if waxed || stage == 0 { return None; }
    copy_properties(table, state, &name_for(false, base, stage - 1))
}

pub fn next_oxidation(name: &str) -> Option<String> {
    let (waxed, base, stage) = decompose(name)?;
    if !waxed && stage < 3 { Some(name_for(false, base, stage + 1)) } else { None }
}

pub fn stripped_of(clicked: &str) -> Option<&'static str> {
    STRIPPED.iter().find(|(from, _)| *from == clicked).map(|(_, to)| *to)
}

/// Target block state with all properties shared with the source state copied.
fn copy_properties(table: &BlockStateTable, from: u32, target: &str) -> Option<u32> {
    let target_default = table.find_state(target, &[])?;
    let src_key = table.variant_key(from);
    let target_key = table.variant_key(target_default);
    let src = parse_props(src_key);
    let tgt = parse_props(target_key);
    let mut common: Vec<(&str, &str)> = Vec::new();
    for (key, value) in src {
        if tgt.contains_key(key) {
            common.push((key, value));
        }
    }
    table.state_with(target_default, &common)
}

/// Apply an axe (strip/scrape/wax off) or honeycomb (wax on) transform.
pub fn transform_state(table: &BlockStateTable, kind: &str, clicked: &str, state: u32) -> Option<(u32, &'static str)> {
    let (target, sound) = match kind {
        "axe" => {
            if let Some(target) = wax_off(clicked) {
                (target, "minecraft:item.axe.wax_off")
            } else if let Some(target) = previous_oxidation(clicked) {
                (target, "minecraft:item.axe.scrape")
            } else if let Some(target) = stripped_of(clicked) {
                (target.to_string(), "minecraft:item.axe.strip")
            } else {
                return None;
            }
        }
        "honeycomb" => {
            let target = waxed_of(clicked)?;
            (target, "minecraft:item.honeycomb.wax_on")
        }
        _ => return None,
    };
    let next = copy_properties(table, state, &target)?;
    Some((next, sound))
}

/// 26.4 useItemOn: doors, trapdoors and chests consume the click, so waxing or
/// scraping them needs sneak. Statues consume everything but axes.
pub fn requires_sneak(kind: &str, clicked: &str) -> bool {
    let Some((_, base, _)) = decompose(clicked) else { return false; };
    match BASES[base] {
        "copper_door" | "copper_trapdoor" | "copper_chest" => true,
        "copper_golem_statue" => kind == "honeycomb",
        _ => false,
    }
}

/// Random tick for non-waxed copper blocks; returns true for any copper block.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
    out: &mut NatureOutcome,
) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(name) = table.block_name(state) else { return false; };
    let Some((waxed, _, own_age)) = decompose(name) else { return false; };
    if waxed {
        return true;
    }
    if rng.next_f32() >= 0.05688889 {
        return true;
    }
    let mut same_age_count = 0i32;
    let mut older_count = 0i32;
    let mut aborted = false;
    'scan: for dx in -4i32..=4 {
        for dy in -4i32..=4 {
            for dz in -4i32..=4 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                if dx.abs() + dy.abs() + dz.abs() > 4 {
                    continue;
                }
                let s = world.block_state(pos[0] + dx, pos[1] + dy, pos[2] + dz);
                let Some(neighbor_name) = table.block_name(s) else { continue; };
                let Some((neighbor_waxed, _, found_age)) = decompose(neighbor_name) else { continue; };
                if neighbor_waxed {
                    continue;
                }
                if found_age < own_age {
                    aborted = true;
                    break 'scan;
                }
                if found_age > own_age {
                    older_count += 1;
                } else {
                    same_age_count += 1;
                }
            }
        }
    }
    if aborted {
        return true;
    }
    let chance = (older_count + 1) as f32 / (older_count + same_age_count + 1) as f32;
    let modifier = if own_age == 0 { 0.75 } else { 1.0 };
    let actual_chance = chance * chance * modifier;
    if rng.next_f32() >= actual_chance {
        return true;
    }
    if let Some(next_name) = next_oxidation(name) {
        if let Some(next) = copy_properties(table, state, &next_name) {
            if world.set_block_state(pos[0], pos[1], pos[2], next) {
                out.changes.push((pos[0], pos[1], pos[2], next));
            }
        }
    }
    true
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

    fn st(table: &BlockStateTable, name: &str, props: &[(&str, &str)]) -> u32 {
        table.find_state(name, props).unwrap_or_else(|| panic!("missing state {name} {props:?}"))
    }

    fn prop(table: &BlockStateTable, state: u32, key: &str) -> String {
        parse_props(table.variant_key(state)).get(key).map(|s| s.to_string()).unwrap_or_default()
    }

    fn rolls(seed: u64) -> (f32, f32) {
        let mut rng = NatureRng::new(seed);
        (rng.next_f32(), rng.next_f32())
    }

    fn find_seed(mut ok: impl FnMut((f32, f32)) -> bool) -> u64 {
        for seed in 1..200_000u64 {
            if ok(rolls(seed)) {
                return seed;
            }
        }
        panic!("no seed found");
    }

    fn tick(world: &mut World, table: &BlockStateTable, pos: [i32; 3], seed: u64) -> NatureOutcome {
        let mut rng = NatureRng::new(seed);
        let mut out = NatureOutcome::default();
        assert!(random_tick(world, table, pos, &mut rng, &mut out));
        out
    }

    #[test]
    fn copper_collections_cover_four_stages_and_waxed_variants() {
        let (table, _world) = test_world();
        for base in 0..BASES.len() {
            for stage in 0..4u8 {
                for waxed in [false, true] {
                    let name = name_for(waxed, base, stage);
                    assert_eq!(decompose(&name), Some((waxed, base, stage)), "{name}");
                    assert!(table.find_state(&name, &[]).is_some(), "missing block {name}");
                }
            }
        }
        let bulb = |props: &[(&str, &str)]| st(table, "minecraft:exposed_copper_bulb", props);
        assert_eq!(bulb_light_props(table, bulb(&[("lit", "true"), ("powered", "true")])), Some((15, 12)));
        assert_eq!(bulb_light_props(table, bulb(&[("lit", "false"), ("powered", "false")])), Some((15, 0)));
        assert_eq!(bulb_light_props(table, st(table, "minecraft:oxidized_copper_bulb", &[("lit", "true")])), Some((15, 4)));
        assert_eq!(bulb_light_props(table, st(table, "minecraft:waxed_copper_bulb", &[("lit", "true")])), Some((15, 15)));
        assert_eq!(bulb_light_props(table, st(table, "minecraft:stone", &[])), None);
    }

    #[test]
    fn waxing_scraping_and_stripping_copy_block_properties() {
        let (table, _world) = test_world();
        // Logs keep their axis when stripped.
        let log = st(table, "minecraft:oak_log", &[("axis", "x")]);
        let (stripped, sound) = transform_state(table, "axe", "minecraft:oak_log", log).unwrap();
        assert_eq!(table.block_name(stripped), Some("minecraft:stripped_oak_log"));
        assert_eq!(prop(table, stripped, "axis"), "x");
        assert_eq!(sound, "minecraft:item.axe.strip");
        assert_eq!(transform_state(table, "axe", "minecraft:oak_log", log).map(|v| v.1), Some("minecraft:item.axe.strip"));
        assert!(transform_state(table, "honeycomb", "minecraft:oak_log", log).is_none());
        assert_eq!(stripped_of("minecraft:bamboo_block"), Some("minecraft:stripped_bamboo_block"));
        assert_eq!(stripped_of("minecraft:poplar_log"), Some("minecraft:stripped_poplar_log"));
        assert!(stripped_of("minecraft:stripped_oak_log").is_none());

        // Doors carry facing/half/hinge/open/powered across wax and scrape.
        let door = st(table, "minecraft:exposed_copper_door", &[
            ("facing", "west"), ("half", "upper"), ("hinge", "right"), ("open", "true"), ("powered", "true"),
        ]);
        let (waxed, sound) = transform_state(table, "honeycomb", "minecraft:exposed_copper_door", door).unwrap();
        assert_eq!(table.block_name(waxed), Some("minecraft:waxed_exposed_copper_door"));
        assert_eq!(sound, "minecraft:item.honeycomb.wax_on");
        for (k, v) in [("facing", "west"), ("half", "upper"), ("hinge", "right"), ("open", "true"), ("powered", "true")] {
            assert_eq!(prop(table, waxed, k), v);
        }
        let (unwaxed, sound) = transform_state(table, "axe", "minecraft:waxed_exposed_copper_door", waxed).unwrap();
        assert_eq!(table.block_name(unwaxed), Some("minecraft:exposed_copper_door"));
        assert_eq!(sound, "minecraft:item.axe.wax_off");
        assert_eq!(prop(table, unwaxed, "half"), "upper");
        let (scraped, sound) = transform_state(table, "axe", "minecraft:exposed_copper_door", unwaxed).unwrap();
        assert_eq!(table.block_name(scraped), Some("minecraft:copper_door"));
        assert_eq!(sound, "minecraft:item.axe.scrape");
        assert!(transform_state(table, "axe", "minecraft:copper_door", scraped).is_none());

        // Waterlogged grates and lit bulbs keep their state through waxing.
        let grate = st(table, "minecraft:copper_grate", &[("waterlogged", "true")]);
        let (waxed_grate, _) = transform_state(table, "honeycomb", "minecraft:copper_grate", grate).unwrap();
        assert_eq!(prop(table, waxed_grate, "waterlogged"), "true");
        let bulb = st(table, "minecraft:copper_bulb", &[("lit", "true"), ("powered", "true")]);
        let (waxed_bulb, _) = transform_state(table, "honeycomb", "minecraft:copper_bulb", bulb).unwrap();
        assert_eq!(table.block_name(waxed_bulb), Some("minecraft:waxed_copper_bulb"));
        assert_eq!(prop(table, waxed_bulb, "lit"), "true");
        assert_eq!(prop(table, waxed_bulb, "powered"), "true");
        assert!(transform_state(table, "axe", "minecraft:iron_block", st(table, "minecraft:iron_block", &[])).is_none());

        assert!(requires_sneak("axe", "minecraft:copper_door"));
        assert!(requires_sneak("honeycomb", "minecraft:waxed_copper_trapdoor"));
        assert!(!requires_sneak("axe", "minecraft:copper_golem_statue"));
        assert!(requires_sneak("honeycomb", "minecraft:copper_golem_statue"));
        assert!(!requires_sneak("axe", "minecraft:copper_block"));
        assert!(!requires_sneak("honeycomb", "minecraft:exposed_chiseled_copper"));
    }

    #[test]
    fn oxidation_uses_manhattan_neighbors_and_age_chance() {
        // First roll below 0.05688889 and second roll in [0.75, 1.0): an isolated
        // unaffected block (chance 0.75) stays unaffected, an exposed block (1.0) oxidizes.
        let seed = find_seed(|(a, b)| a < 0.05688889 && (0.75..1.0).contains(&b));
        let (table, mut world) = test_world();
        let copper = st(table, "minecraft:copper_block", &[]);
        let exposed = st(table, "minecraft:exposed_copper", &[]);
        world.set_block_state(8, 70, 8, copper);
        let out = tick(&mut world, table, [8, 70, 8], seed);
        assert!(out.changes.is_empty());
        assert_eq!(world.block_state(8, 70, 8), copper);
        world.set_block_state(8, 70, 8, exposed);
        let out = tick(&mut world, table, [8, 70, 8], seed);
        assert_eq!(table.block_name(world.block_state(8, 70, 8)), Some("minecraft:weathered_copper"));
        assert_eq!(out.changes, vec![(8, 70, 8, st(table, "minecraft:weathered_copper", &[]))]);

        // A younger block within Manhattan distance 4 aborts oxidation entirely.
        world.set_block_state(8, 70, 8, exposed);
        world.set_block_state(12, 70, 8, copper); // distance 4
        let passing = find_seed(|(a, _)| a < 0.05688889);
        let out = tick(&mut world, table, [8, 70, 8], passing);
        assert!(out.changes.is_empty());
        assert_eq!(world.block_state(8, 70, 8), exposed);
        // Waxed blocks neither abort nor oxidize.
        world.set_block_state(12, 70, 8, st(table, "minecraft:waxed_copper_block", &[]));
        let out = tick(&mut world, table, [8, 70, 8], passing);
        assert_eq!(table.block_name(world.block_state(8, 70, 8)), Some("minecraft:weathered_copper"));
        assert_eq!(out.changes.len(), 1);

        // Four same-age neighbors give chance 1/5; 0.2*0.2*0.75 = 0.03.
        let (table2, mut world2) = test_world();
        for p in [[8, 70, 8], [7, 70, 8], [9, 70, 8], [8, 70, 7], [8, 70, 9]] {
            world2.set_block_state(p[0], p[1], p[2], copper);
        }
        let below = find_seed(|(a, b)| a < 0.05688889 && b < 0.03);
        let above = find_seed(|(a, b)| a < 0.05688889 && b >= 0.03);
        assert!(tick(&mut world2, table2, [8, 70, 8], above).changes.is_empty());
        assert_eq!(tick(&mut world2, table2, [8, 70, 8], below).changes.len(), 1);
        assert_eq!(table2.block_name(world2.block_state(8, 70, 8)), Some("minecraft:exposed_copper"));
    }

    #[test]
    fn waxed_and_oxidized_copper_do_not_change() {
        let (table, mut world) = test_world();
        world.set_block_state(8, 70, 8, st(table, "minecraft:waxed_exposed_copper", &[]));
        let passing = find_seed(|(a, _)| a < 0.05688889);
        for seed in [1, 2, 3, passing] {
            assert!(tick(&mut world, table, [8, 70, 8], seed).changes.is_empty());
        }
        world.set_block_state(8, 70, 8, st(table, "minecraft:oxidized_cut_copper", &[]));
        let out = tick(&mut world, table, [8, 70, 8], passing);
        assert!(out.changes.is_empty());
        assert_eq!(table.block_name(world.block_state(8, 70, 8)), Some("minecraft:oxidized_cut_copper"));
        // Non-copper blocks are not handled.
        let mut rng = NatureRng::new(1);
        let mut out = NatureOutcome::default();
        world.set_block_state(8, 70, 8, st(table, "minecraft:stone", &[]));
        assert!(!random_tick(&mut world, table, [8, 70, 8], &mut rng, &mut out));
    }
}
