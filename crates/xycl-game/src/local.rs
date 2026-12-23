//! Local single-player world generation and block interaction (no network).
use crate::world::{Chunk, ChunkSection, PalettedContainer, World, DEFAULT_SECTIONS};
use std::collections::HashMap;

/// Global state ids chosen by the host for the handful of blocks used by terrain.
#[derive(Debug, Clone, Copy)]
pub struct TerrainIds {
    pub stone: u32,
    pub dirt: u32,
    pub grass: u32,
    pub sand: u32,
    pub log: u32,
    pub leaves: u32,
    pub water: u32,
}

/// Sea level used by the single-player terrain generator.
pub const SEA_LEVEL: i32 = 66;

fn hash(a: i64, b: i64) -> u64 {
    let mut x = (a as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (b as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51AFD7ED558CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CEB9FE1A85EC53);
    x ^ (x >> 33)
}

/// Deterministic rolling-hill height (top solid block y) at world x,z.
pub fn height_at(x: i32, z: i32) -> i32 {
    let wx = x as f32;
    let wz = z as f32;
    let a = (wx * 0.045).sin() * 4.0 + (wz * 0.05).cos() * 4.0;
    let b = ((wx * 0.13 + wz * 0.07).sin() + (wz * 0.11 - wx * 0.06).cos()) * 2.0;
    let c = (wx * 0.31 + wz * 0.27).sin() * 0.8;
    (68.0 + a + b + c).round().clamp(64.0, 96.0) as i32
}

/// Generate one terrain chunk with hills, grass/dirt/stone layers and occasional oak trees.
pub fn generate_chunk(cx: i32, cz: i32, ids: &TerrainIds) -> Chunk {
    let air = 0i32;
    let mut values = vec![vec![air; 4096]; DEFAULT_SECTIONS];
    // Topmost non-air, non-leaf block per column: sky light reaches everything above it.
    let mut opaque_top = vec![vec![-65i32; 16]; 16];
    for lz in 0..16 {
        for lx in 0..16 {
            let wx = cx * 16 + lx;
            let wz = cz * 16 + lz;
            let h = height_at(wx, wz);
            for y in -64..=h {
                let state = if y == -64 {
                    ids.stone
                } else if y == h {
                    if h <= 66 { ids.sand } else { ids.grass }
                } else if y >= h - 2 {
                    ids.dirt
                } else {
                    ids.stone
                };
                let sy = (y + 64) as usize;
                let si = sy >> 4;
                let ly = sy & 15;
                values[si][(ly << 8) | ((lz as usize) << 4) | lx as usize] = state as i32;
            }
            for y in (h + 1)..=SEA_LEVEL {
                let sy = (y + 64) as usize;
                let si = sy >> 4;
                let ly = sy & 15;
                values[si][(ly << 8) | ((lz as usize) << 4) | lx as usize] = ids.water as i32;
            }
        }
    }
    let hv = hash(cx as i64, cz as i64);
    if hv % 7 == 0 && height_at(cx * 16 + 4 + ((hv >> 8) % 8) as i32, cz * 16 + 4 + ((hv >> 16) % 8) as i32) > SEA_LEVEL {
        let tx = 4 + ((hv >> 8) % 8) as i32;
        let tz = 4 + ((hv >> 16) % 8) as i32;
        let wy = height_at(cx * 16 + tx, cz * 16 + tz);
        let trunk = 4 + ((hv >> 24) % 3) as i32;
        let put = |vals: &mut Vec<Vec<i32>>, x: i32, y: i32, z: i32, state: i32, only_air: bool| {
            if y < -64 || y >= 320 || x < 0 || x > 15 || z < 0 || z > 15 { return; }
            let sy = (y + 64) as usize;
            let idx = ((sy & 15) << 8) | ((z as usize) << 4) | x as usize;
            let slot = &mut vals[sy >> 4][idx];
            if only_air && *slot != 0 { return; }
            *slot = state;
        };
        for i in 1..=trunk { put(&mut values, tx, wy + i, tz, ids.log as i32, false); }
        let top = wy + trunk;
        for (dy, radius) in [(-1i32, 2i32), (0, 2), (1, 1)] {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius == 2 && dx.abs() == 2 && dz.abs() == 2 { continue; }
                    if dy == -1 && dx == 0 && dz == 0 { continue; }
                    put(&mut values, tx + dx, top + dy, tz + dz, ids.leaves as i32, true);
                }
            }
        }
        put(&mut values, tx, top + 2, tz, ids.leaves as i32, true);
    }
    // Simple column sky light: 15 above the opaque top, 0 below (decayed shadows are not simulated).
    for lz in 0..16usize {
        for lx in 0..16usize {
            let mut y = 319i32;
            while y >= -64 {
                let sy = (y + 64) as usize;
                let v = values[sy >> 4][((sy & 15) << 8) | (lz << 4) | lx];
                if v != 0 && v != ids.leaves as i32 && v != ids.water as i32 { break; }
                y -= 1;
            }
            opaque_top[lz][lx] = y;
        }
    }
    let mut sky_light = Vec::with_capacity(DEFAULT_SECTIONS);
    let mut block_light = Vec::with_capacity(DEFAULT_SECTIONS);
    for si in 0..DEFAULT_SECTIONS {
        let base_y = -64 + (si as i32) * 16;
        let max_top = opaque_top.iter().flatten().copied().max().unwrap_or(-65);
        if base_y > max_top {
            sky_light.push(None);
        } else {
            let mut data = vec![0u8; 2048];
            for ly in 0..16usize {
                let wy = base_y + ly as i32;
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        if wy > opaque_top[lz][lx] {
                            let idx = (ly << 8) | (lz << 4) | lx;
                            data[idx >> 1] |= 0x0F << ((idx & 1) * 4);
                        }
                    }
                }
            }
            sky_light.push(Some(data));
        }
        block_light.push(None);
    }
    let mut sections = Vec::with_capacity(DEFAULT_SECTIONS);
    for vals in &values {
        let non_empty = vals.iter().filter(|v| **v != 0).count() as u16;
        let fluid = vals.iter().filter(|v| **v == ids.water as i32).count() as u16;
        sections.push(ChunkSection {
            non_empty_blocks: non_empty,
            fluid_count: fluid,
            states: PalettedContainer::from_values(vals),
            biomes: PalettedContainer { bits: 0, palette: vec![0], data: Vec::new() },
        });
    }
    Chunk { x: cx, z: cz, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light, block_light }
}

/// Local (integrated) world holding generated chunks around spawn.
pub struct LocalWorld {
    pub world: World,
    pub ids: TerrainIds,
    pub radius: i32,
}

impl LocalWorld {
    pub fn new(ids: TerrainIds, radius: i32) -> Self {
        let mut world = World::default();
        world.section_count = DEFAULT_SECTIONS;
        world.center = Some((0, 0));
        world.radius = Some(radius);
        let mut local = Self { world, ids, radius };
        for cz in -radius..=radius {
            for cx in -radius..=radius {
                local.world.chunks.insert((cx, cz), generate_chunk(cx, cz, &ids));
            }
        }
        local.world.dirty.extend(local.world.chunks.keys().copied());
        local
    }

    /// Feet position on the surface at spawn (0.5, terrain top + 1, 0.5).
    pub fn spawn_point(&self) -> [f64; 3] {
        [0.5, height_at(0, 0) as f64 + 1.0, 0.5]
    }
}

/// Generate missing chunks in a (2*radius+1)^2 window around the center chunk and
/// drop chunks farther away. Returns true when the set of chunks changed.
pub fn ensure_around(world: &mut World, ids: &TerrainIds, center: (i32, i32), radius: i32) -> bool {
    let mut changed = false;
    for cz in (center.1 - radius)..=(center.1 + radius) {
        for cx in (center.0 - radius)..=(center.0 + radius) {
            if !world.chunks.contains_key(&(cx, cz)) {
                world.chunks.insert((cx, cz), generate_chunk(cx, cz, ids));
                world.mark_chunk_dirty(cx, cz);
                changed = true;
            }
        }
    }
    let before = world.chunks.len();
    let far: Vec<(i32, i32)> = world
        .chunks
        .keys()
        .copied()
        .filter(|(cx, cz)| (*cx - center.0).abs() > radius + 1 || (*cz - center.1).abs() > radius + 1)
        .collect();
    for (cx, cz) in far { world.forget(cx, cz); }
    if world.chunks.len() != before { changed = true; }
    world.center = Some(center);
    changed
}

/// Voxel DDA raycast against non-air blocks. Returns (x, y, z, face) where face uses the
/// protocol order DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4, EAST=5.
pub fn raycast(world: &World, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<(i32, i32, i32, i32)> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-9 { return None; }
    let d = [dir[0] / len, dir[1] / len, dir[2] / len];
    let mut pos = [origin[0].floor() as i32, origin[1].floor() as i32, origin[2].floor() as i32];
    let step = [if d[0] >= 0.0 { 1 } else { -1 }, if d[1] >= 0.0 { 1 } else { -1 }, if d[2] >= 0.0 { 1 } else { -1 }];
    let mut t_max = [f64::INFINITY; 3];
    let mut t_delta = [f64::INFINITY; 3];
    for axis in 0..3 {
        if d[axis].abs() > 1e-12 {
            t_delta[axis] = 1.0 / d[axis].abs();
            t_max[axis] = if d[axis] > 0.0 {
                ((pos[axis] + 1) as f64 - origin[axis]) / d[axis]
            } else {
                (origin[axis] - pos[axis] as f64) / -d[axis]
            };
        }
    }
    for _ in 0..512 {
        let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] { 0 } else if t_max[1] <= t_max[2] { 1 } else { 2 };
        if t_max[axis] > max_dist { return None; }
        pos[axis] += step[axis];
        t_max[axis] += t_delta[axis];
        let face = match axis {
            0 => if step[0] > 0 { 4 } else { 5 },
            1 => if step[1] > 0 { 0 } else { 1 },
            _ => if step[2] > 0 { 2 } else { 3 },
        };
        if world.block_state(pos[0], pos[1], pos[2]) != 0 {
            return Some((pos[0], pos[1], pos[2], face));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ids() -> TerrainIds { TerrainIds { stone: 1, dirt: 2, grass: 3, sand: 4, log: 5, leaves: 6, water: 7 } }

    #[test]
    fn generated_chunk_has_surface_layers() {
        let ids = test_ids();
        let chunk = generate_chunk(0, 0, &ids);
        let h = height_at(3, 5);
        let si = ((h + 64) >> 4) as usize;
        let ly = ((h + 64) & 15) as usize;
        let idx = (ly << 8) | (5 << 4) | 3;
        let top = chunk.sections[si].states.value(idx);
        assert!(top == ids.grass as i32 || top == ids.sand as i32);
        let above = world_block(&chunk, 3, h + 1, 5);
        assert_eq!(above, 0);
        let below = world_block(&chunk, 3, h - 1, 5);
        assert_eq!(below, ids.dirt as i32);
    }

    #[test]
    fn generated_low_columns_fill_with_water_up_to_sea_level() {
        let ids = test_ids();
        // find a column below sea level by scanning a bounded area
        let mut found = None;
        'outer: for cx in -2..=2 {
            for cz in -2..=2 {
                for lz in 0..16 {
                    for lx in 0..16 {
                        let h = height_at(cx * 16 + lx, cz * 16 + lz);
                        if h < SEA_LEVEL {
                            let chunk = generate_chunk(cx, cz, &ids);
                            assert_eq!(world_block(&chunk, lx, h + 1, lz), ids.water as i32);
                            assert_eq!(world_block(&chunk, lx, SEA_LEVEL, lz), ids.water as i32);
                            assert_eq!(world_block(&chunk, lx, SEA_LEVEL + 1, lz), 0);
                            found = Some((cx, cz));
                            break 'outer;
                        }
                    }
                }
            }
        }
        assert!(found.is_some(), "no column below sea level in scanned area");
    }

    fn world_block(chunk: &Chunk, x: i32, y: i32, z: i32) -> i32 {
        let sy = (y + 64) as usize;
        chunk.sections[sy >> 4].states.value(((sy & 15) << 8) | ((z as usize) << 4) | x as usize)
    }

    #[test]
    fn raycast_down_hits_top_face() {
        let local = LocalWorld::new(test_ids(), 1);
        let spawn = local.spawn_point();
        let hit = raycast(&local.world, [spawn[0], spawn[1] + 1.62, spawn[2]], [0.0, -1.0, 0.0], 10.0).expect("hit ground");
        assert_eq!(hit.3, 1);
        assert_eq!(hit.1, height_at(0, 0));
    }

    #[test]
    fn set_block_updates_world() {
        let mut local = LocalWorld::new(test_ids(), 1);
        let y = height_at(0, 0) + 1;
        assert_eq!(local.world.block_state(0, y, 0), 0);
        assert!(local.world.set_block_state(0, y, 0, 1));
        assert_eq!(local.world.block_state(0, y, 0), 1);
        assert!(local.world.set_block_state(0, y, 0, 0));
        assert_eq!(local.world.block_state(0, y, 0), 0);
    }

    #[test]
    fn dirty_chunks_track_edits_and_streaming() {
        let ids = test_ids();
        let mut local = LocalWorld::new(ids, 0);
        let first = local.world.take_dirty();
        assert!(first.contains(&(0, 0)));
        assert!(local.world.take_dirty().is_empty());
        let y = height_at(3, 3) + 1;
        assert!(local.world.set_block_state(3, y, 3, ids.stone));
        let dirty = local.world.take_dirty();
        assert_eq!(dirty, vec![(0, 0)]);
        assert!(local.world.set_block_state(0, y, 0, ids.stone));
        let dirty = local.world.take_dirty();
        assert!(dirty.contains(&(0, 0)) && dirty.contains(&(-1, 0)) && dirty.contains(&(0, -1)));
        assert!(ensure_around(&mut local.world, &ids, (1, 0), 0));
        let dirty = local.world.take_dirty();
        assert!(dirty.contains(&(1, 0)), "new chunk should be dirty: {dirty:?}");
    }
}
