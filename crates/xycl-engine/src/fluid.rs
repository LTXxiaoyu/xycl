//! Simplified single-player water and lava flow modelled on 26.4 semantics.
//!
//! Rules implemented (legacy level 0 source, 1..=7 flowing, 8 falling):
//! * flowing cells relax toward the highest horizontal supply minus the fluid's
//!   drop-off (water 1, lava 2), or fall when the cell above holds the same fluid;
//! * two horizontally adjacent water sources over a solid block (or water source)
//!   turn an empty cell into a new source;
//! * water above or beside lava turns the lava into obsidian (source) or cobblestone;
//! * lava above water turns that water into stone.
//!
//! Deliberately not modelled: slope look-ahead, washing away plants, waterlogged
//! blocks, bubble columns, lava fire and infinite lava sources. Lava updates on the
//! same cadence as water instead of the slower 30 tick cadence.

use std::collections::HashSet;
use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FluidKind {
    Water,
    Lava,
}

#[derive(Clone, Copy, Debug)]
pub struct FluidIds {
    pub water: [u32; 9],
    pub lava: [u32; 9],
    pub stone: u32,
    pub cobblestone: u32,
    pub obsidian: u32,
}

impl FluidIds {
    pub fn new(table: &BlockStateTable) -> Option<Self> {
        fn states(table: &BlockStateTable, name: &str) -> Option<[u32; 9]> {
            let mut out = [0u32; 9];
            for (level, slot) in out.iter_mut().enumerate() {
                let text = level.to_string();
                *slot = table.find_state(name, &[("level", text.as_str())])?;
            }
            Some(out)
        }
        Some(Self {
            water: states(table, "minecraft:water")?,
            lava: states(table, "minecraft:lava")?,
            stone: table.find_state("minecraft:stone", &[])?,
            cobblestone: table.find_state("minecraft:cobblestone", &[])?,
            obsidian: table.find_state("minecraft:obsidian", &[])?,
        })
    }

    /// Returns the fluid kind and clamped legacy level (0 source, 1..=7 flowing, 8+ falling).
    pub fn kind_level(&self, table: &BlockStateTable, state: u32) -> Option<(FluidKind, u8)> {
        for level in 0..=8usize {
            if state == self.water[level] {
                return Some((FluidKind::Water, level as u8));
            }
            if state == self.lava[level] {
                return Some((FluidKind::Lava, level as u8));
            }
        }
        let kind = match table.block_name(state)? {
            "minecraft:water" => FluidKind::Water,
            "minecraft:lava" => FluidKind::Lava,
            _ => return None,
        };
        let level = parse_props(table.variant_key(state))
            .get("level")
            .and_then(|value| value.parse::<u8>().ok())
            .unwrap_or(0)
            .min(8);
        Some((kind, level))
    }

    fn state(&self, kind: FluidKind, level: u8) -> u32 {
        let level = level.min(8) as usize;
        match kind {
            FluidKind::Water => self.water[level],
            FluidKind::Lava => self.lava[level],
        }
    }
}

/// Fluid amount for a legacy level: source and falling carry 8, flowing cells 8-level.
fn amount(level: u8) -> i32 {
    if level == 0 || level >= 8 { 8 } else { 8 - level as i32 }
}

fn drop_off(kind: FluidKind) -> i32 {
    match kind {
        FluidKind::Water => 1,
        FluidKind::Lava => 2,
    }
}

fn is_solid(solids: &[bool], state: u32) -> bool {
    *solids.get(state as usize).unwrap_or(&false)
}

const HORIZONTAL: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const AROUND: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

/// Evaluates the level an empty or flowing cell should take for `kind`, or None for air.
/// Source cells are handled by the caller and never pass through here.
fn target_level(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    ids: &FluidIds,
    kind: FluidKind,
    x: i32,
    y: i32,
    z: i32,
) -> Option<u8> {
    let mut highest = 0i32;
    let mut sources = 0i32;
    for (dx, dz) in HORIZONTAL {
        if let Some((neighbor_kind, level)) = ids.kind_level(table, world.block_state(x + dx, y, z + dz)) {
            if neighbor_kind == kind {
                highest = highest.max(amount(level));
                if level == 0 {
                    sources += 1;
                }
            }
        }
    }
    if kind == FluidKind::Water && sources >= 2 {
        let below = world.block_state(x, y - 1, z);
        let below_source = matches!(ids.kind_level(table, below), Some((FluidKind::Water, 0)));
        if is_solid(solids, below) || below_source {
            return Some(0);
        }
    }
    let above = world.block_state(x, y + 1, z);
    if let Some((above_kind, _)) = ids.kind_level(table, above) {
        if above_kind == kind {
            return Some(8);
        }
    }
    let flow = highest - drop_off(kind);
    if flow <= 0 {
        None
    } else {
        Some((8 - flow) as u8)
    }
}


/// Number of horizontal same-kind source neighbours of a cell.
fn source_neighbors_horizontal(world: &World, table: &BlockStateTable, ids: &FluidIds, kind: FluidKind, x: i32, y: i32, z: i32) -> i32 {
    let mut count = 0;
    for (dx, dz) in HORIZONTAL {
        if matches!(ids.kind_level(table, world.block_state(x + dx, y, z + dz)), Some((neighbor, 0)) if neighbor == kind) {
            count += 1;
        }
    }
    count
}

/// Whether a fluid cell calls spreadToSides, mirroring vanilla's spread() gating:
/// * with air below, only a source with at least three horizontal sources spreads sideways;
/// * otherwise every source spreads sideways;
/// * a flowing cell spreads sideways unless it sits directly on the same fluid.
fn offers_side_spread(world: &World, table: &BlockStateTable, ids: &FluidIds, kind: FluidKind, level: u8, x: i32, y: i32, z: i32) -> bool {
    let below = world.block_state(x, y - 1, z);
    if below == 0 {
        return source_neighbors_horizontal(world, table, ids, kind, x, y, z) >= 3;
    }
    if level == 0 {
        return true;
    }
    !matches!(ids.kind_level(table, below), Some((below_kind, _)) if below_kind == kind)
}

/// An air cell gets filled when the cell above holds the fluid (falling) or a horizontal
/// neighbour actually spreads to sides.
fn air_cell_receives(world: &World, table: &BlockStateTable, ids: &FluidIds, kind: FluidKind, x: i32, y: i32, z: i32) -> bool {
    if matches!(ids.kind_level(table, world.block_state(x, y + 1, z)), Some((above_kind, _)) if above_kind == kind) {
        return true;
    }
    for (dx, dz) in HORIZONTAL {
        let (nx, nz) = (x + dx, z + dz);
        if let Some((neighbor_kind, level)) = ids.kind_level(table, world.block_state(nx, y, nz)) {
            if neighbor_kind == kind && offers_side_spread(world, table, ids, kind, level, nx, y, nz) {
                return true;
            }
        }
    }
    false
}

fn has_water_neighbor(world: &World, table: &BlockStateTable, ids: &FluidIds, x: i32, y: i32, z: i32) -> bool {
    if matches!(ids.kind_level(table, world.block_state(x, y + 1, z)), Some((FluidKind::Water, _))) {
        return true;
    }
    for (dx, dz) in HORIZONTAL {
        if matches!(ids.kind_level(table, world.block_state(x + dx, y, z + dz)), Some((FluidKind::Water, _))) {
            return true;
        }
    }
    false
}

/// Advances fluid flow inside the inclusive box [min, max]. Returns every changed cell
/// as (x, y, z, new_state); cells may repeat if changed in several passes.
pub fn tick(
    world: &mut World,
    table: &BlockStateTable,
    solids: &[bool],
    ids: &FluidIds,
    min: [i32; 3],
    max: [i32; 3],
    max_passes: usize,
) -> Vec<(i32, i32, i32, u32)> {
    let in_box = |x: i32, y: i32, z: i32| {
        x >= min[0] && x <= max[0] && y >= min[1] && y <= max[1] && z >= min[2] && z <= max[2]
    };
    let mut active: HashSet<[i32; 3]> = HashSet::new();
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let state = world.block_state(x, y, z);
                if state != 0 && ids.kind_level(table, state).is_some() {
                    active.insert([x, y, z]);
                    for (dx, dy, dz) in AROUND {
                        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                        if in_box(nx, ny, nz) {
                            active.insert([nx, ny, nz]);
                        }
                    }
                }
            }
        }
    }
    if active.is_empty() {
        return Vec::new();
    }
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    for _ in 0..max_passes {
        let mut next: Vec<[i32; 3]> = Vec::new();
        let mut changed = false;
        let coords: Vec<[i32; 3]> = active.iter().copied().collect();
        for [x, y, z] in coords {
            let state = world.block_state(x, y, z);
            let mut new_state = state;
            if let Some((kind, level)) = ids.kind_level(table, state) {
                if kind == FluidKind::Lava {
                    if has_water_neighbor(world, table, ids, x, y, z) {
                        new_state = if level == 0 { ids.obsidian } else { ids.cobblestone };
                    } else {
                        let mut remains_lava = level == 0;
                        let mut recomputed = state;
                        if level != 0 {
                            recomputed = match target_level(world, table, solids, ids, kind, x, y, z) {
                                Some(next_level) => ids.state(kind, next_level),
                                None => 0,
                            };
                            remains_lava = recomputed != 0;
                        }
                        new_state = recomputed;
                        if remains_lava {
                            let below = world.block_state(x, y - 1, z);
                            if matches!(ids.kind_level(table, below), Some((FluidKind::Water, _))) && world.set_block_state(x, y - 1, z, ids.stone) {
                                changes.push((x, y - 1, z, ids.stone));
                                next.push([x, y - 1, z]);
                                for (dx, dy, dz) in AROUND {
                                    let candidate = [x + dx, y - 1 + dy, z + dz];
                                    if in_box(candidate[0], candidate[1], candidate[2]) {
                                        next.push(candidate);
                                    }
                                }
                            }
                        }
                    }
                } else if level != 0 {
                    new_state = match target_level(world, table, solids, ids, kind, x, y, z) {
                        Some(next_level) => ids.state(kind, next_level),
                        None => 0,
                    };
                }
            } else if state == 0 {
                for kind in [FluidKind::Water, FluidKind::Lava] {
                    if air_cell_receives(world, table, ids, kind, x, y, z) {
                        if let Some(next_level) = target_level(world, table, solids, ids, kind, x, y, z) {
                            new_state = ids.state(kind, next_level);
                            break;
                        }
                    }
                }
            }
            if new_state != state && world.set_block_state(x, y, z, new_state) {
                changes.push((x, y, z, new_state));
                changed = true;
                next.push([x, y, z]);
                for (dx, dy, dz) in AROUND {
                    let candidate = [x + dx, y + dy, z + dz];
                    if in_box(candidate[0], candidate[1], candidate[2]) {
                        next.push(candidate);
                    }
                }
            }
        }
        if !changed {
            break;
        }
        for position in next {
            active.insert(position);
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_world(table: &BlockStateTable) -> (World, Vec<bool>, FluidIds) {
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
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for x in -12..=12 {
            for z in -12..=12 {
                assert!(world.set_block_state(x, 63, z, stone));
            }
        }
        let mut solids = vec![false; table.len()];
        solids[stone as usize] = true;
        let ids = FluidIds::new(table).unwrap();
        (world, solids, ids)
    }

    #[test]
    fn water_source_spreads_seven_blocks_and_stops() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(0, 64, 0, ids.water[0]));
        let changes = tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 12);
        assert!(!changes.is_empty());
        assert_eq!(world.block_state(0, 64, 0), ids.water[0]);
        for level in 1..=7u8 {
            assert_eq!(world.block_state(level as i32, 64, 0), ids.water[level as usize], "level {level}");
        }
        assert_eq!(world.block_state(8, 64, 0), 0);
    }

    #[test]
    fn lava_spreads_three_blocks_with_drop_off_two() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(0, 64, 0, ids.lava[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 12);
        assert_eq!(world.block_state(1, 64, 0), ids.lava[2]);
        assert_eq!(world.block_state(2, 64, 0), ids.lava[4]);
        assert_eq!(world.block_state(3, 64, 0), ids.lava[6]);
        assert_eq!(world.block_state(4, 64, 0), 0);
    }

    #[test]
    fn falling_water_column_spreads_at_the_bottom() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert!(world.set_block_state(x, 67, z, stone));
        }
        assert!(world.set_block_state(0, 67, 0, ids.water[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 62, -12], [12, 68, 12], 12);
        for y in 64..=66 {
            assert_eq!(world.block_state(0, y, 0), ids.water[8], "falling at {y}");
        }
        assert_eq!(world.block_state(0, 67, 0), ids.water[0]);
        for level in 1..=7u8 {
            assert_eq!(world.block_state(level as i32, 64, 0), ids.water[level as usize], "bottom level {level}");
        }
        assert_eq!(world.block_state(8, 64, 0), 0);
    }

    #[test]
    fn removing_source_drains_flowing_water() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(0, 64, 0, ids.water[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 12);
        assert_eq!(world.block_state(7, 64, 0), ids.water[7]);
        assert!(world.set_block_state(0, 64, 0, 0));
        for _ in 0..6 {
            tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 12);
        }
        for x in 0..=8 {
            assert_eq!(world.block_state(x, 64, 0), 0, "drained at {x}");
        }
    }

    #[test]
    fn two_sources_make_a_new_source_between_them() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(-1, 64, 0, ids.water[0]));
        assert!(world.set_block_state(1, 64, 0, ids.water[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 12);
        assert_eq!(world.block_state(0, 64, 0), ids.water[0]);
    }

    #[test]
    fn water_and_lava_interactions_follow_26_4() {
        let table = BlockStateTable::load();
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(0, 64, 0, ids.lava[0]));
        assert!(world.set_block_state(1, 64, 0, ids.water[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 4);
        assert_eq!(world.block_state(0, 64, 0), ids.obsidian);
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(0, 64, 0, ids.lava[0]));
        assert!(world.set_block_state(0, 64, 1, ids.lava[2]));
        assert!(world.set_block_state(0, 65, 1, ids.water[0]));
        tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 2);
        assert_eq!(world.block_state(0, 64, 1), ids.cobblestone);
        let (mut world, solids, ids) = flat_world(&table);
        assert!(world.set_block_state(5, 64, 0, ids.water[0]));
        assert!(world.set_block_state(5, 65, 0, ids.lava[0]));
        let state = tick(&mut world, &table, &solids, &ids, [-12, 63, -12], [12, 67, 12], 2);
        assert_eq!(world.block_state(5, 64, 0), ids.stone);
        assert!(state.contains(&(5, 64, 0, ids.stone)));
        assert_eq!(world.block_state(5, 65, 0), ids.lava[0]);
    }
}