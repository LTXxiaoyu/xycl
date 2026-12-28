//! Single-player crops: wheat, carrots, potatoes and beetroots.
//!
//! Crops grow only on farmland, require raw brightness of at least 9 for random
//! growth, age from 0 to 7 (beetroots 0 to 3) and use the 26.4 growth speed formula
//! (hydrated farmland triples its contribution, nearby farmland contributes a
//! quarter, crops of the same kind in rows halve the speed). The random growth roll
//! is `25 / speed + 1` and bone meal adds 2..=4 ages. Drops follow the 26.4 loot
//! tables including Fortune seed/crop bonuses. There is no neighbour-update pass for
//! vegetation, so crops whose farmland is removed are popped on their next random
//! tick (dropping a seed) rather than immediately.

use crate::nature::NatureRng;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub fn is_crop(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "wheat" | "carrots" | "potatoes" | "beetroots"
    )
}

pub fn is_stem(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "pumpkin_stem" | "melon_stem"
    )
}

pub fn is_attached_stem(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "attached_pumpkin_stem" | "attached_melon_stem"
    )
}

/// Fruit block grown by a stem or attached stem (pumpkin/melon).
pub fn stem_fruit(name: &str) -> Option<&'static str> {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "pumpkin_stem" | "attached_pumpkin_stem" => Some("minecraft:pumpkin"),
        "melon_stem" | "attached_melon_stem" => Some("minecraft:melon"),
        _ => None,
    }
}

/// The plain stem block a fruit grows back to (age 7) when its fruit is gone.
pub fn stem_block(name: &str) -> Option<&'static str> {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "pumpkin_stem" | "attached_pumpkin_stem" => Some("minecraft:pumpkin_stem"),
        "melon_stem" | "attached_melon_stem" => Some("minecraft:melon_stem"),
        _ => None,
    }
}

pub fn stem_seed(name: &str) -> Option<&'static str> {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "pumpkin_stem" | "attached_pumpkin_stem" => Some("minecraft:pumpkin_seeds"),
        "melon_stem" | "attached_melon_stem" => Some("minecraft:melon_seeds"),
        _ => None,
    }
}

/// 26.4 `#minecraft:supports_vegetation` (#substrate_overworld + farmland):
/// dirt family, mud family, moss, grass/mycelium/podzol, farmland.
pub fn supports_vegetation(name: &str) -> bool {
    matches!(
        name.strip_prefix("minecraft:").unwrap_or(name),
        "coarse_dirt" | "dirt" | "rooted_dirt" | "mud" | "muddy_mangrove_roots"
            | "moss_block" | "pale_moss_block" | "grass_block" | "mycelium" | "podzol" | "farmland"
    )
}

pub fn max_age(name: &str) -> u8 {
    if name.strip_prefix("minecraft:").unwrap_or(name) == "beetroots" { 3 } else { 7 }
}

pub fn age(table: &BlockStateTable, state: u32) -> u8 {
    parse_props(table.variant_key(state))
        .get("age")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0)
}

/// Maps a plantable item to its crop block name.
pub fn seed_crop(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:wheat_seeds" => Some("minecraft:wheat"),
        "minecraft:carrot" => Some("minecraft:carrots"),
        "minecraft:potato" => Some("minecraft:potatoes"),
        "minecraft:beetroot_seeds" => Some("minecraft:beetroots"),
        "minecraft:pumpkin_seeds" => Some("minecraft:pumpkin_stem"),
        "minecraft:melon_seeds" => Some("minecraft:melon_stem"),
        _ => None,
    }
}

/// The item a crop pops when it cannot survive (clone item stack of the seed).
pub fn seed_for_crop(name: &str) -> &'static str {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "carrots" => "minecraft:carrot",
        "potatoes" => "minecraft:potato",
        "beetroots" => "minecraft:beetroot_seeds",
        _ => "minecraft:wheat_seeds",
    }
}

/// Block state placed by using a seed item on farmland.
pub fn plant_state(table: &BlockStateTable, item: &str) -> Option<u32> {
    let crop = seed_crop(item)?;
    table.find_state(crop, &[("age", "0")])
}

pub fn on_farmland(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    table.block_name(world.block_state(pos[0], pos[1] - 1, pos[2])) == Some("minecraft:farmland")
}

/// 26.4 `CropBlock.getGrowthSpeed`: hydrated farmland counts 3, dry farmland 1,
/// non-centre columns count a quarter, and same-kind crops in rows halve the speed.
pub fn growth_speed(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> f32 {
    let [x, y, z] = pos;
    let name = table.block_name(world.block_state(x, y, z));
    let mut speed = 1.0f32;
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            let below = world.block_state(x + dx, y - 1, z + dz);
            let mut block_speed = 0.0f32;
            if table.block_name(below) == Some("minecraft:farmland") {
                block_speed = 1.0;
                let moisture = parse_props(table.variant_key(below))
                    .get("moisture")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(0);
                if moisture > 0 { block_speed = 3.0; }
            }
            if dx != 0 || dz != 0 { block_speed /= 4.0; }
            speed += block_speed;
        }
    }
    let same = |dx: i32, dz: i32| {
        name.is_some() && table.block_name(world.block_state(x + dx, y, z + dz)) == name
    };
    let horizontal = same(-1, 0) || same(1, 0);
    let vertical = same(0, -1) || same(0, 1);
    if horizontal && vertical {
        speed /= 2.0;
    } else if same(-1, -1) || same(1, -1) || same(1, 1) || same(-1, 1) {
        speed /= 2.0;
    }
    speed
}

/// One random tick of a crop block: returns the new state when it grew.
pub fn random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<u32> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if !is_crop(name) { return None; }
    let current = age(table, state);
    if current >= max_age(name) { return None; }
    let (sky, block) = world.light_at(x, y, z);
    if sky.max(block) < 9 { return None; }
    let speed = growth_speed(world, table, pos).max(0.01);
    let bound = (25.0 / speed) as u32 + 1;
    if rng.next_u32() % bound != 0 { return None; }
    let next_age = (current + 1).to_string();
    let next = table.state_with(state, &[("age", next_age.as_str())])?;
    if world.set_block_state(x, y, z, next) { Some(next) } else { None }
}

/// Bone meal on a crop: adds 2..=4 ages (capped at max age). None when unchanged.
pub fn bonemeal(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<u32> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if !is_crop(name) { return None; }
    let current = age(table, state);
    if current >= max_age(name) { return None; }
    let add = 2 + (rng.next_u32() % 3) as u8;
    let next_age = (current + add).min(max_age(name)).to_string();
    let next = table.state_with(state, &[("age", next_age.as_str())])?;
    if world.set_block_state(x, y, z, next) { Some(next) } else { None }
}

/// Fortune `apply_bonus` with `binomial_with_bonus_count`: each of
/// `fortune + extra` rounds adds one item with the given probability (no bonus
/// without Fortune, matching `ApplyBonusCount`).
fn binomial_extra(rng: &mut NatureRng, extra: i32, probability: f32, fortune: i32) -> i32 {
    if fortune <= 0 { return 0; }
    let mut bonus = 0;
    let threshold = (probability * 4294967296.0) as u32;
    for _ in 0..(fortune + extra) {
        if rng.next_u32() < threshold { bonus += 1; }
    }
    bonus
}

/// Drops of a harvested crop, following the 26.4 loot tables:
/// wheat (mature: wheat + seeds + Fortune seeds; young: seeds), carrots/potatoes
/// (mature: two plus Fortune bonus; potatoes also 2% poisonous), beetroots
/// (mature: beetroot + seeds + Fortune seeds; young: seeds).
pub fn drops(name: &str, crop_age: u8, fortune: i32, rng: &mut NatureRng) -> Vec<(&'static str, i32)> {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let mature = crop_age >= max_age(name);
    match short {
        "wheat" => {
            if mature {
                vec![
                    ("minecraft:wheat", 1),
                    ("minecraft:wheat_seeds", 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune)),
                ]
            } else {
                vec![("minecraft:wheat_seeds", 1)]
            }
        }
        "carrots" => {
            let count = 1 + if mature { 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune) } else { 0 };
            vec![("minecraft:carrot", count)]
        }
        "potatoes" => {
            let count = 1 + if mature { 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune) } else { 0 };
            let mut out = vec![("minecraft:potato", count)];
            if mature && rng.next_u32() % 50 == 0 {
                out.push(("minecraft:poisonous_potato", 1));
            }
            out
        }
        "beetroots" => {
            if mature {
                vec![
                    ("minecraft:beetroot", 1),
                    ("minecraft:beetroot_seeds", 1 + binomial_extra(rng, 3, 4.0 / 7.0, fortune)),
                ]
            } else {
                vec![("minecraft:beetroot_seeds", 1)]
            }
        }
        _ => Vec::new(),
    }
}

const HORIZONTAL: [([i32; 3], &str); 4] = [
    ([0, 0, -1], "north"),
    ([0, 0, 1], "south"),
    ([-1, 0, 0], "west"),
    ([1, 0, 0], "east"),
];

/// One random tick of a stem: grows its age, or at age 7 tries to place the
/// fruit on a random horizontal side with vegetation support below it and turns
/// into the attached stem facing the fruit.
pub fn stem_random_tick(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Vec<(i32, i32, i32, u32)> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let Some(name) = table.block_name(state) else { return Vec::new(); };
    if !is_stem(name) { return Vec::new(); }
    let (sky, block) = world.light_at(x, y, z);
    if sky.max(block) < 9 { return Vec::new(); }
    let speed = growth_speed(world, table, pos).max(0.01);
    let bound = (25.0 / speed) as u32 + 1;
    let roll = rng.next_u32();
    if roll % bound != 0 { return Vec::new(); }
    let current = age(table, state);
    if current < 7 {
        let next = (current + 1).to_string();
        if let Some(next_state) = table.state_with(state, &[("age", next.as_str())]) {
            if world.set_block_state(x, y, z, next_state) {
                return vec![(x, y, z, next_state)];
            }
        }
        return Vec::new();
    }
    let Some(fruit) = stem_fruit(name) else { return Vec::new(); };
    let attached_name = if fruit == "minecraft:pumpkin" { "minecraft:attached_pumpkin_stem" } else { "minecraft:attached_melon_stem" };
    let pick = (rng.next_u32() % 4) as usize;
    let (dir, facing) = HORIZONTAL[pick];
    let target = [x + dir[0], y, z + dir[2]];
    if world.block_state(target[0], target[1], target[2]) != 0 { return Vec::new(); }
    let below = table.block_name(world.block_state(target[0], target[1] - 1, target[2])).unwrap_or("");
    if !supports_vegetation(below) { return Vec::new(); }
    let Some(fruit_state) = table.find_state(fruit, &[]) else { return Vec::new(); };
    let Some(attached) = table.find_state(attached_name, &[("facing", facing)]) else { return Vec::new(); };
    let mut changes = Vec::new();
    if world.set_block_state(target[0], target[1], target[2], fruit_state) {
        changes.push((target[0], target[1], target[2], fruit_state));
    }
    if world.set_block_state(x, y, z, attached) {
        changes.push((x, y, z, attached));
    }
    changes
}

/// Attached stems revert to their plain age-7 stem when the fruit in front is gone.
pub fn attached_stem_revert(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> Option<([i32; 3], u32)> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if !is_attached_stem(name) { return None; }
    let props = parse_props(table.variant_key(state));
    let facing = props.get("facing").copied().unwrap_or("north");
    let dir = HORIZONTAL.iter().find(|(_, f)| *f == facing).map(|(d, _)| *d).unwrap_or([0, 0, -1]);
    let fruit = stem_fruit(name)?;
    if table.block_name(world.block_state(x + dir[0], y, z + dir[2])) == Some(fruit) {
        return None;
    }
    let stem = stem_block(name)?;
    let state = table.find_state(stem, &[("age", "7")])?;
    Some(([x, y, z], state))
}

/// Finds attached stems whose fruit block at `broken` was just removed; returns
/// (stem position, age-7 stem state) pairs to restore.
pub fn attached_stems_pointing_at(world: &World, table: &BlockStateTable, broken: [i32; 3], broken_name: &str) -> Vec<([i32; 3], u32)> {
    let mut out = Vec::new();
    for (dir, facing) in HORIZONTAL {
        // An attached stem faces its fruit, so it sits on the opposite side of
        // the broken fruit block from the direction it faces.
        let p = [broken[0] - dir[0], broken[1], broken[2] - dir[2]];
        let state = world.block_state(p[0], p[1], p[2]);
        let Some(name) = table.block_name(state) else { continue; };
        if !is_attached_stem(name) { continue; }
        if stem_fruit(name) != Some(broken_name) { continue; }
        if parse_props(table.variant_key(state)).get("facing").copied() != Some(facing) { continue; }
        if let Some(stem) = stem_block(name).and_then(|n| table.find_state(n, &[("age", "7")])) {
            out.push((p, stem));
        }
    }
    out
}

/// Bone meal on a crop or stem. For stems reaching age 7 it behaves like
/// `StemBlock.performBonemeal`: the new state gets one full random tick, which
/// checks light and the growth roll before placing the fruit.
pub fn bonemeal_any(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    if is_crop(name) {
        return bonemeal(world, table, pos, rng).map(|s| vec![(x, y, z, s)]);
    }
    if is_stem(name) {
        let current = age(table, state);
        if current >= 7 { return None; }
        let add = 2 + (rng.next_u32() % 3) as u8;
        let next_age = (current + add).min(7);
        let next = table.state_with(state, &[("age", next_age.to_string().as_str())])?;
        if !world.set_block_state(x, y, z, next) { return None; }
        let mut changes = vec![(x, y, z, next)];
        if next_age == 7 {
            let after = stem_random_tick(world, table, pos, rng);
            if !after.is_empty() {
                changes = after;
            }
        }
        return Some(changes);
    }
    None
}

/// Tall variant produced by bone meal on short grass / fern.
pub fn tall_grass_pair(name: &str) -> Option<&'static str> {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "short_grass" => Some("minecraft:tall_grass"),
        "fern" => Some("minecraft:large_fern"),
        _ => None,
    }
}

fn rand_range(rng: &mut NatureRng, min: i32, max: i32) -> i32 {
    let span = (max - min + 1).max(1) as u32;
    min + (rng.next_u32() % span) as i32
}

fn roll_01(rng: &mut NatureRng) -> f64 {
    rng.next_u32() as f64 / 4294967296.0
}

/// Simplified biome flower table for bone meal. `flower_default` in the 26.4
/// data is poppy weight 2 and dandelion weight 1; the local world has no
/// biome features, so common plains flowers are folded in with weight 1.
fn grass_flower(table: &BlockStateTable, rng: &mut NatureRng) -> Option<u32> {
    const FLOWERS: [(&str, u32); 10] = [
        ("poppy", 2),
        ("dandelion", 1),
        ("oxeye_daisy", 1),
        ("cornflower", 1),
        ("azure_bluet", 1),
        ("allium", 1),
        ("red_tulip", 1),
        ("orange_tulip", 1),
        ("white_tulip", 1),
        ("pink_tulip", 1),
    ];
    let total: u32 = FLOWERS.iter().map(|(_, w)| *w).sum();
    let mut pick = rng.next_u32() % total;
    for (name, weight) in FLOWERS {
        if pick < weight {
            return table.find_state(&format!("minecraft:{name}"), &[]);
        }
        pick -= weight;
    }
    table.find_state("minecraft:poppy", &[])
}

/// Bone meal on short_grass/fern: replace it with the two-block tall plant.
/// Mirrors TallGrassBlock.performBonemeal (needs air above and floor support).
pub fn bonemeal_tall_grass(
    world: &mut World,
    table: &BlockStateTable,
    pos: [i32; 3],
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let [x, y, z] = pos;
    let state = world.block_state(x, y, z);
    let name = table.block_name(state)?;
    let tall = tall_grass_pair(name)?;
    if world.block_state(x, y + 1, z) != 0 {
        return None;
    }
    let below = table.block_name(world.block_state(x, y - 1, z)).unwrap_or("");
    if !supports_vegetation(below) {
        return None;
    }
    let lower = table.find_state(tall, &[("half", "lower")])?;
    let upper = table.find_state(tall, &[("half", "upper")])?;
    if !world.set_block_state(x, y, z, lower) {
        return None;
    }
    let mut changes = vec![(x, y, z, lower)];
    if world.set_block_state(x, y + 1, z, upper) {
        changes.push((x, y + 1, z, upper));
    } else {
        world.set_block_state(x, y, z, state);
        return None;
    }
    Some(changes)
}

/// The other half of a two-block grass/fern, for removing companions when one
/// half is broken. Returns None for other blocks.
pub fn double_plant_other(
    world: &World,
    table: &BlockStateTable,
    pos: [i32; 3],
    broken: u32,
) -> Option<[i32; 3]> {
    let name = table.block_name(broken)?;
    if !matches!(name, "minecraft:tall_grass" | "minecraft:large_fern") {
        return None;
    }
    let props = parse_props(table.variant_key(broken));
    let half = props.get("half").copied()?;
    let other_y = if half == "upper" { pos[1] - 1 } else { pos[1] + 1 };
    if table.block_name(world.block_state(pos[0], other_y, pos[2])) != Some(name) {
        return None;
    }
    Some([pos[0], other_y, pos[2]])
}

/// Simplified 26.4 GrassBlock.performBonemeal: 128 attempts starting above the
/// grass block, each walking `attempt / 16` random offsets. A stopped walk
/// (below no longer grass, or a full collision block) skips its attempt. Air
/// becomes short grass, with a 12.5% flower chance; short grass grows into
/// tall grass with 10% odds. The 26.4 biome flower features are replaced by
/// the fixed table in `grass_flower`.
pub fn grass_bonemeal(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    pos: [i32; 3],
    rng: &mut NatureRng,
) -> Option<Vec<(i32, i32, i32, u32)>> {
    let [x, y, z] = pos;
    if table.block_name(world.block_state(x, y, z)) != Some("minecraft:grass_block") {
        return None;
    }
    let above = [x, y + 1, z];
    if above[1] < -64 || above[1] >= 320 || world.block_state(above[0], above[1], above[2]) != 0 {
        return None;
    }
    let short_grass = table.find_state("minecraft:short_grass", &[]);
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    for attempt in 0..128u32 {
        let mut test = above;
        let count = attempt / 16;
        let mut blocked = false;
        for _ in 0..count {
            let dx = rand_range(rng, -1, 1);
            let dy = rand_range(rng, -1, 1) * rand_range(rng, 0, 2) / 2;
            let dz = rand_range(rng, -1, 1);
            test[0] += dx;
            test[1] += dy;
            test[2] += dz;
            if test[1] < -64 || test[1] >= 320
                || table.block_name(world.block_state(test[0], test[1] - 1, test[2]))
                    != Some("minecraft:grass_block")
            {
                blocked = true;
                break;
            }
            let state = world.block_state(test[0], test[1], test[2]);
            if state != 0 && *solids.get(state as usize).unwrap_or(&false) {
                blocked = true;
                break;
            }
        }
        if blocked {
            continue;
        }
        let current = world.block_state(test[0], test[1], test[2]);
        if table.block_name(current) == Some("minecraft:short_grass") && roll_01(rng) < 0.1 {
            if let Some(pair) = bonemeal_tall_grass(world, table, test) {
                for change in pair {
                    if !changes.iter().any(|e| e.0 == change.0 && e.1 == change.1 && e.2 == change.2) {
                        changes.push(change);
                    }
                }
            }
        }
        if current != 0 {
            continue;
        }
        let placed = if roll_01(rng) < 0.125 {
            grass_flower(table, rng)
        } else {
            short_grass
        };
        let Some(state) = placed else {
            continue;
        };
        if world.set_block_state(test[0], test[1], test[2], state) {
            changes.push((test[0], test[1], test[2], state));
        }
    }
    Some(changes)
}

/// Vanilla melon loot: 3..=7 slices plus a uniform 0..=fortune bonus.
pub fn melon_drops(fortune: i32, rng: &mut NatureRng) -> Vec<(&'static str, i32)> {
    let mut count = 3 + (rng.next_u32() % 5) as i32;
    if fortune > 0 {
        count += (rng.next_u32() % (fortune as u32 + 1)) as i32;
    }
    vec![("minecraft:melon_slice", count)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nature::{tick_block, NatureOutcome};

    fn flat_world() -> World {
        let mut world = World::default();
        for cx in -1..=1 {
            for cz in -1..=1 {
                let sections = (0..24)
                    .map(|_| xycl_game::world::ChunkSection {
                        non_empty_blocks: 0,
                        fluid_count: 0,
                        states: xycl_game::world::PalettedContainer::from_values(&[0; 4096]),
                        biomes: xycl_game::world::PalettedContainer::from_values(&[0]),
                    })
                    .collect();
                world.insert_chunk(xycl_game::world::Chunk {
                    x: cx,
                    z: cz,
                    heightmaps: std::collections::HashMap::new(),
                    sections,
                    block_entities: Vec::new(),
                    light: None,
                    sky_light: vec![None; 24],
                    block_light: vec![None; 24],
                });
            }
        }
        world
    }

    fn farmland(table: &BlockStateTable, moisture: u8) -> u32 {
        let value = moisture.to_string();
        table.find_state("minecraft:farmland", &[("moisture", value.as_str())]).unwrap()
    }

    #[test]
    fn crops_grow_on_farmland_with_light_and_bone_meal() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 64, 4, wheat));
        let mut rng = NatureRng::new(5);
        let mut grew = 0;
        for _ in 0..800 {
            if random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_some() { grew += 1; }
        }
        assert!(grew > 0, "wheat should grow over many random ticks");
        assert_eq!(age(&table, world.block_state(4, 64, 4)), 7);
        assert!(random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_none(), "mature crops stop growing");
        // Bone meal adds 2..=4 ages and is capped at the maximum.
        assert!(world.set_block_state(6, 63, 4, farmland(&table, 0)));
        let mut saw_jump = false;
        for _ in 0..50 {
            assert!(world.set_block_state(6, 64, 4, wheat));
            let next = bonemeal(&mut world, &table, [6, 64, 4], &mut rng).unwrap();
            let new_age = age(&table, next);
            assert!((2..=4).contains(&new_age), "bone meal age {new_age}");
            if new_age == 4 { saw_jump = true; }
        }
        assert!(saw_jump);
        // Beetroots stop at age 3; mature crops reject bone meal.
        let beet = plant_state(&table, "minecraft:beetroot_seeds").unwrap();
        assert!(world.set_block_state(8, 63, 8, farmland(&table, 0)));
        assert!(world.set_block_state(8, 64, 8, beet));
        let next = bonemeal(&mut world, &table, [8, 64, 8], &mut rng).unwrap();
        assert_eq!(age(&table, next), max_age("minecraft:beetroots"));
        assert!(bonemeal(&mut world, &table, [8, 64, 8], &mut rng).is_none());
    }

    #[test]
    fn crops_need_light_and_pop_without_farmland() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        assert!(world.set_block_state(4, 64, 4, wheat));
        // Darken the section containing y=64: sky light zero, no block light.
        world.chunks.get_mut(&(0, 0)).unwrap().sky_light[8] = Some(vec![0u8; 2048]);
        let mut rng = NatureRng::new(9);
        for _ in 0..400 {
            assert!(random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_none(), "crops need light 9");
        }
        // Remove the farmland: the next random tick pops the crop and drops a seed.
        assert!(world.set_block_state(4, 63, 4, 0));
        let mut out = NatureOutcome::default();
        tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
        assert_eq!(world.block_state(4, 64, 4), 0);
        assert!(out.drops.iter().any(|(_, _, _, item, _)| item == "minecraft:wheat_seeds"));
    }

    #[test]
    fn crops_use_hydrated_farmland_speed_and_random_tick_integration() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let wheat = plant_state(&table, "minecraft:wheat_seeds").unwrap();
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        assert!(world.set_block_state(4, 64, 4, wheat));
        let dry = growth_speed(&world, &table, [4, 64, 4]);
        assert!((dry - 2.0).abs() < 1e-4, "dry single farmland speed {dry}");
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 7)));
        let wet = growth_speed(&world, &table, [4, 64, 4]);
        assert!((wet - 4.0).abs() < 1e-4, "hydrated single farmland speed {wet}");
        // Same crops on both sides stay at 5.5; rows in both axes halve it to 3.5.
        assert!(world.set_block_state(3, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(5, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(3, 64, 4, wheat));
        assert!(world.set_block_state(5, 64, 4, wheat));
        let row = growth_speed(&world, &table, [4, 64, 4]);
        assert!((row - 5.5).abs() < 1e-4, "hydrated single-row speed {row}");
        assert!(world.set_block_state(4, 63, 3, farmland(&table, 7)));
        assert!(world.set_block_state(4, 63, 5, farmland(&table, 7)));
        assert!(world.set_block_state(4, 64, 3, wheat));
        assert!(world.set_block_state(4, 64, 5, wheat));
        let crossed = growth_speed(&world, &table, [4, 64, 4]);
        assert!((crossed - 3.5).abs() < 1e-4, "hydrated crossed-row speed {crossed}");
        // The nature random-tick dispatcher grows crops too.
        let mut rng = NatureRng::new(17);
        let mut grew = false;
        for _ in 0..2000 {
            let mut out = NatureOutcome::default();
            if age(&table, world.block_state(4, 64, 4)) >= 7 { break; }
            tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
            if !out.changes.is_empty() { grew = true; }
        }
        assert!(grew);
        assert!(age(&table, world.block_state(4, 64, 4)) >= 1);
    }

    #[test]
    fn crop_drops_follow_26_4_loot_tables_with_fortune_bonus() {
        let mut rng = NatureRng::new(23);
        let w = drops("minecraft:wheat", 3, 0, &mut rng);
        assert_eq!(w, vec![("minecraft:wheat_seeds", 1)]);
        let w = drops("minecraft:wheat", 7, 0, &mut rng);
        assert_eq!(w, vec![("minecraft:wheat", 1), ("minecraft:wheat_seeds", 1)]);
        let mut extra_wheat = false;
        for _ in 0..200 {
            if drops("minecraft:wheat", 7, 3, &mut rng).iter().any(|(item, count)| *item == "minecraft:wheat_seeds" && *count > 1) { extra_wheat = true; break; }
        }
        assert!(extra_wheat, "fortune adds seed bonuses");
        assert_eq!(drops("minecraft:carrot", 0, 0, &mut rng), Vec::<(&str, i32)>::new());
        assert_eq!(drops("minecraft:carrots", 2, 0, &mut rng), vec![("minecraft:carrot", 1)]);
        let c = drops("minecraft:carrots", 7, 0, &mut rng);
        assert_eq!(c, vec![("minecraft:carrot", 2)]);
        let mut bonus_carrot = false;
        for _ in 0..200 {
            if drops("minecraft:carrots", 7, 3, &mut rng)[0].1 > 2 { bonus_carrot = true; break; }
        }
        assert!(bonus_carrot);
        let p = drops("minecraft:potatoes", 7, 0, &mut rng);
        assert_eq!(p[0], ("minecraft:potato", 2));
        let mut poison = 0;
        let mut bonus_potato = false;
        for _ in 0..3000 {
            let p = drops("minecraft:potatoes", 7, 0, &mut rng);
            if p.iter().any(|(item, _)| *item == "minecraft:poisonous_potato") { poison += 1; }
            if drops("minecraft:potatoes", 7, 3, &mut rng)[0].1 > 2 { bonus_potato = true; }
        }
        assert!(poison > 0 && poison < 150, "poisonous potatoes about 2%: {poison}");
        assert!(bonus_potato);
        let b = drops("minecraft:beetroots", 1, 0, &mut rng);
        assert_eq!(b, vec![("minecraft:beetroot_seeds", 1)]);
        let b = drops("minecraft:beetroots", 3, 0, &mut rng);
        assert_eq!(b, vec![("minecraft:beetroot", 1), ("minecraft:beetroot_seeds", 1)]);
        let mut bonus_beet = false;
        for _ in 0..200 {
            if drops("minecraft:beetroots", 3, 3, &mut rng).iter().any(|(item, count)| *item == "minecraft:beetroot_seeds" && *count > 1) { bonus_beet = true; break; }
        }
        assert!(bonus_beet);
        assert_eq!(seed_crop("minecraft:wheat_seeds"), Some("minecraft:wheat"));
        assert_eq!(seed_crop("minecraft:carrot"), Some("minecraft:carrots"));
        assert_eq!(seed_crop("minecraft:potato"), Some("minecraft:potatoes"));
        assert_eq!(seed_crop("minecraft:beetroot_seeds"), Some("minecraft:beetroots"));
        assert_eq!(seed_crop("minecraft:pumpkin_seeds"), Some("minecraft:pumpkin_stem"));
        assert_eq!(seed_crop("minecraft:melon_seeds"), Some("minecraft:melon_stem"));
        assert_eq!(seed_for_crop("minecraft:wheat"), "minecraft:wheat_seeds");
        assert_eq!(stem_seed("minecraft:attached_melon_stem"), Some("minecraft:melon_seeds"));
        assert_eq!(stem_fruit("minecraft:attached_pumpkin_stem"), Some("minecraft:pumpkin"));
        assert_eq!(stem_block("minecraft:attached_pumpkin_stem"), Some("minecraft:pumpkin_stem"));
        assert!(supports_vegetation("minecraft:mud") && supports_vegetation("minecraft:farmland"));
        assert!(supports_vegetation("minecraft:pale_moss_block") && !supports_vegetation("minecraft:stone"));
        assert!(is_crop("minecraft:wheat") && !is_crop("minecraft:pumpkin_stem"));
        assert!(is_stem("minecraft:pumpkin_stem") && is_attached_stem("minecraft:attached_melon_stem"));
    }

    fn support_row(world: &mut World, table: &BlockStateTable, y: i32) {
        let dirt = table.find_state("minecraft:dirt", &[]).unwrap();
        for x in 2..=7 {
            for z in 2..=7 {
                assert!(world.set_block_state(x, y, z, dirt));
            }
        }
    }

    #[test]
    fn stems_grow_and_place_fruit_on_vegetation_support() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        support_row(&mut world, &table, 63);
        let stem = table.find_state("minecraft:pumpkin_stem", &[("age", "0")]).unwrap();
        assert!(world.set_block_state(4, 64, 4, stem));
        let mut rng = NatureRng::new(41);
        let mut grew = false;
        let mut fruited = false;
        for _ in 0..8000 {
            let changes = stem_random_tick(&mut world, &table, [4, 64, 4], &mut rng);
            if changes.is_empty() { continue; }
            grew = true;
            if changes.iter().any(|(x, y, z, _)| (*x, *y, *z) != (4, 64, 4)) { fruited = true; break; }
        }
        assert!(grew, "stem should age under random ticks");
        assert!(fruited, "mature stem should grow a pumpkin on a random side");
        let stem_state = world.block_state(4, 64, 4);
        assert_eq!(table.block_name(stem_state), Some("minecraft:attached_pumpkin_stem"));
        let props = parse_props(table.variant_key(stem_state));
        let facing = props.get("facing").copied().unwrap();
        let dir = HORIZONTAL.iter().find(|(_, f)| *f == facing).unwrap().0;
        let fruit_pos = [4 + dir[0], 64, 4 + dir[2]];
        assert_eq!(table.block_name(world.block_state(fruit_pos[0], fruit_pos[1], fruit_pos[2])), Some("minecraft:pumpkin"));
        assert!(attached_stem_revert(&world, &table, [4, 64, 4]).is_none(), "fruit still present");
        // Breaking the fruit restores the age-7 stem via the neighbour helper.
        assert!(world.set_block_state(fruit_pos[0], fruit_pos[1], fruit_pos[2], 0));
        let refs = attached_stems_pointing_at(&world, &table, fruit_pos, "minecraft:pumpkin");
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].0, [4, 64, 4]);
        assert_eq!(table.block_name(refs[0].1), Some("minecraft:pumpkin_stem"));
        assert_eq!(age(&table, refs[0].1), 7);
        assert!(world.set_block_state(4, 64, 4, refs[0].1));
        assert!(attached_stem_revert(&world, &table, [4, 64, 4]).is_none(), "plain stems never revert");
        // A stem refuses to fruit when the target below is not vegetation.
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert!(world.set_block_state(4 + dx, 63, 4 + dz, stone));
        }
        let mature = table.find_state("minecraft:melon_stem", &[("age", "7")]).unwrap();
        assert!(world.set_block_state(4, 64, 4, mature));
        for _ in 0..500 {
            assert!(stem_random_tick(&mut world, &table, [4, 64, 4], &mut rng).is_empty(), "no vegetation support under the fruit");
        }
    }

    #[test]
    fn stem_bonemeal_needs_light_and_growth_speed_matches_crops() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        support_row(&mut world, &table, 63);
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 0)));
        let stem = table.find_state("minecraft:melon_stem", &[("age", "0")]).unwrap();
        assert!(world.set_block_state(4, 64, 4, stem));
        let mut rng = NatureRng::new(53);
        let dry = growth_speed(&world, &table, [4, 64, 4]);
        assert!((dry - 2.0).abs() < 1e-4, "dry dirt stem speed {dry}");
        assert!(world.set_block_state(4, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(3, 63, 4, farmland(&table, 7)));
        assert!(world.set_block_state(5, 63, 4, farmland(&table, 7)));
        let wet = growth_speed(&world, &table, [4, 64, 4]);
        assert!((wet - 5.5).abs() < 1e-4, "three hydrated columns speed {wet}");
        let stem2 = table.find_state("minecraft:melon_stem", &[("age", "0")]).unwrap();
        assert!(world.set_block_state(3, 64, 4, stem2));
        assert!(world.set_block_state(5, 64, 4, stem2));
        let row = growth_speed(&world, &table, [4, 64, 4]);
        assert!((row - 5.5).abs() < 1e-4, "hydrated single-row stem speed {row}");
        // Rows in both axes halve the speed; a different stem kind does not
        // count as the same crop so mixing them removes the penalty.
        assert!(world.set_block_state(4, 63, 3, farmland(&table, 7)));
        assert!(world.set_block_state(4, 63, 5, farmland(&table, 7)));
        assert!(world.set_block_state(4, 64, 3, stem2));
        assert!(world.set_block_state(4, 64, 5, stem2));
        let crossed = growth_speed(&world, &table, [4, 64, 4]);
        assert!((crossed - 3.5).abs() < 1e-4, "crossed-row stem speed {crossed}");
        let other = table.find_state("minecraft:pumpkin_stem", &[("age", "0")]).unwrap();
        assert!(world.set_block_state(3, 64, 4, other));
        assert!(world.set_block_state(5, 64, 4, other));
        let mixed = growth_speed(&world, &table, [4, 64, 4]);
        assert!((mixed - 7.0).abs() < 1e-4, "mixed stems speed {mixed}");
        // Bone meal raises the age by 2..=4 and caps at 7.
        let mut ages = Vec::new();
        for _ in 0..40 {
            if world.block_state(4, 64, 4) != stem {
                assert!(world.set_block_state(4, 64, 4, stem));
            }
            let changes = bonemeal_any(&mut world, &table, [4, 64, 4], &mut rng).unwrap();
            if changes.len() == 1 && changes[0].0 == 4 {
                ages.push(age(&table, changes[0].3));
            }
        }
        assert!(ages.contains(&2) && ages.contains(&3) && ages.contains(&4), "bone meal ages {ages:?}");
        // In the dark bone meal still reaches age 7 but never places fruit.
        world.chunks.get_mut(&(0, 0)).unwrap().sky_light[8] = Some(vec![0u8; 2048]);
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            world.set_block_state(4 + dx, 64, 4 + dz, 0);
        }
        let mature = table.find_state("minecraft:melon_stem", &[("age", "5")]).unwrap();
        for _ in 0..20 {
            assert!(world.set_block_state(4, 64, 4, mature));
            let changes = bonemeal_any(&mut world, &table, [4, 64, 4], &mut rng).unwrap();
            assert_eq!(changes.len(), 1);
            assert_eq!(table.block_name(world.block_state(4, 64, 4)), Some("minecraft:melon_stem"));
            assert_eq!(age(&table, world.block_state(4, 64, 4)), 7);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                assert_ne!(table.block_name(world.block_state(4 + dx, 64, 4 + dz)), Some("minecraft:melon"));
            }
        }
        assert!(bonemeal_any(&mut world, &table, [4, 64, 4], &mut rng).is_none(), "mature stems reject bone meal");
    }

    #[test]
    fn melon_drops_use_three_to_seven_slices_plus_fortune() {
        let mut rng = NatureRng::new(61);
        let mut low = i32::MAX;
        let mut high = 0;
        for _ in 0..400 {
            let d = melon_drops(0, &mut rng);
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].0, "minecraft:melon_slice");
            low = low.min(d[0].1);
            high = high.max(d[0].1);
        }
        assert_eq!((low, high), (3, 7));
        let mut bonus = 0;
        let mut max = 0;
        for _ in 0..400 {
            let d = melon_drops(3, &mut rng);
            if d[0].1 > 7 { bonus += 1; }
            max = max.max(d[0].1);
        }
        assert!(bonus > 0 && max <= 10, "fortune melon slices bonus={bonus} max={max}");
    }

    #[test]
    fn nature_random_ticks_grow_stems_place_fruit_and_revert_attached_stems() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        support_row(&mut world, &table, 63);
        let mature = table.find_state("minecraft:melon_stem", &[("age", "7")]).unwrap();
        assert!(world.set_block_state(4, 64, 4, mature));
        let mut rng = NatureRng::new(71);
        let mut fruit = None;
        for _ in 0..4000 {
            let mut out = NatureOutcome::default();
            tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
            if let Some((x, y, z, state)) = out.changes.iter().find(|(x, y, z, _)| (*x, *y, *z) != (4, 64, 4)) {
                if table.block_name(*state) == Some("minecraft:melon") {
                    fruit = Some([*x, *y, *z]);
                    break;
                }
            }
        }
        let fruit = fruit.expect("melon should grow through the nature random tick");
        assert_eq!(table.block_name(world.block_state(4, 64, 4)), Some("minecraft:attached_melon_stem"));
        // Removing the fruit lets the attached stem revert on its next random tick.
        assert!(world.set_block_state(fruit[0], fruit[1], fruit[2], 0));
        let mut out = NatureOutcome::default();
        tick_block(&mut world, &table, [4, 64, 4], &mut rng, &mut out);
        assert_eq!(out.changes.len(), 1);
        assert_eq!(table.block_name(world.block_state(4, 64, 4)), Some("minecraft:melon_stem"));
        assert_eq!(age(&table, world.block_state(4, 64, 4)), 7);
    }

    #[test]
    fn grass_bonemeal_scatters_short_grass_and_flowers_only_on_grass() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let grass = table.find_state("minecraft:grass_block", &[("snowy", "false")]).unwrap();
        for x in 3..=11 {
            for z in 3..=11 {
                assert!(world.set_block_state(x, 63, z, grass));
            }
        }
        let solids = vec![false; table.len()];
        let mut rng = NatureRng::new(83);
        let mut flowers = 0;
        let mut short = 0;
        let mut total_changes = 0;
        for _ in 0..30 {
            for x in 0..=15 {
                for z in 0..=15 {
                    for y in 64..=72 {
                        if world.block_state(x, y, z) != 0 {
                            assert!(world.set_block_state(x, y, z, 0));
                        }
                    }
                }
            }
            let changes = grass_bonemeal(&mut world, &table, &solids, [7, 63, 7], &mut rng)
                .expect("grass block with air above accepts bone meal");
            total_changes += changes.len();
            for (x, y, z, state) in changes {
                let name = table.block_name(state).unwrap();
                let upper_half = name == "minecraft:tall_grass"
                    && parse_props(table.variant_key(state)).get("half") == Some(&"upper");
                if upper_half {
                    assert_eq!(table.block_name(world.block_state(x, y - 1, z)), Some("minecraft:tall_grass"));
                } else {
                    assert_eq!(
                        table.block_name(world.block_state(x, y - 1, z)),
                        Some("minecraft:grass_block"),
                        "plant at {x},{y},{z} must have grass below"
                    );
                }
                if name == "minecraft:short_grass" {
                    short += 1;
                } else if name == "minecraft:tall_grass" {
                    if !upper_half {
                        assert_eq!(table.block_name(world.block_state(x, y + 1, z)), Some("minecraft:tall_grass"));
                    }
                } else {
                    flowers += 1;
                    assert!(
                        matches!(
                            name,
                            "minecraft:poppy" | "minecraft:dandelion" | "minecraft:oxeye_daisy"
                                | "minecraft:cornflower" | "minecraft:azure_bluet" | "minecraft:allium"
                                | "minecraft:red_tulip" | "minecraft:orange_tulip"
                                | "minecraft:white_tulip" | "minecraft:pink_tulip"
                        ),
                        "unexpected flower {name}"
                    );
                }
            }
        }
        assert!(total_changes > 0, "bone meal should place plants");
        assert!(short > 0, "bone meal should place short grass");
        assert!(flowers > 0, "bone meal should place flowers sometimes");
        // Needs air directly above the clicked grass block.
        assert!(world.set_block_state(7, 64, 7, table.find_state("minecraft:stone", &[]).unwrap()));
        assert!(grass_bonemeal(&mut world, &table, &solids, [7, 63, 7], &mut rng).is_none());
        assert!(world.set_block_state(7, 64, 7, 0));
        assert!(world.set_block_state(7, 63, 7, table.find_state("minecraft:stone", &[]).unwrap()));
        assert!(grass_bonemeal(&mut world, &table, &solids, [7, 63, 7], &mut rng).is_none());
    }

    #[test]
    fn short_grass_and_fern_grow_into_tall_plants_with_air_above() {
        let table = BlockStateTable::load();
        let mut world = flat_world();
        let grass = table.find_state("minecraft:grass_block", &[("snowy", "false")]).unwrap();
        for x in 0..=10 {
            for z in 0..=10 {
                assert!(world.set_block_state(x, 63, z, grass));
            }
        }
        let short = table.find_state("minecraft:short_grass", &[]).unwrap();
        assert!(world.set_block_state(4, 64, 4, short));
        let changes = bonemeal_tall_grass(&mut world, &table, [4, 64, 4]).unwrap();
        assert_eq!(changes.len(), 2);
        let lower = world.block_state(4, 64, 4);
        let upper = world.block_state(4, 65, 4);
        assert_eq!(table.block_name(lower), Some("minecraft:tall_grass"));
        assert_eq!(parse_props(table.variant_key(lower)).get("half"), Some(&"lower"));
        assert_eq!(table.block_name(upper), Some("minecraft:tall_grass"));
        assert_eq!(parse_props(table.variant_key(upper)).get("half"), Some(&"upper"));
        assert_eq!(double_plant_other(&world, &table, [4, 64, 4], lower), Some([4, 65, 4]));
        assert_eq!(double_plant_other(&world, &table, [4, 65, 4], upper), Some([4, 64, 4]));
        // A blocked upper cell keeps the short grass unchanged.
        assert!(world.set_block_state(5, 64, 4, short));
        assert!(world.set_block_state(5, 65, 4, table.find_state("minecraft:stone", &[]).unwrap()));
        assert!(bonemeal_tall_grass(&mut world, &table, [5, 64, 4]).is_none());
        assert_eq!(world.block_state(5, 64, 4), short);
        // Fern grows into large_fern.
        let fern = table.find_state("minecraft:fern", &[]).unwrap();
        assert!(world.set_block_state(6, 64, 4, fern));
        assert!(bonemeal_tall_grass(&mut world, &table, [6, 64, 4]).is_some());
        assert_eq!(table.block_name(world.block_state(6, 65, 4)), Some("minecraft:large_fern"));
        assert!(bonemeal_tall_grass(&mut world, &table, [3, 63, 3]).is_none());
    }
}
