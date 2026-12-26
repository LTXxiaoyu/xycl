//! Local single-player world generation and block interaction (no network).
use crate::world::{Chunk, ChunkSection, PalettedContainer, World, DEFAULT_SECTIONS};
use crate::worldgen::Biome;
use std::collections::HashMap;

pub use crate::worldgen::{biome_at, height_at, SEA_LEVEL};

/// Global state ids chosen by the host for the blocks used by terrain.
#[derive(Debug, Clone, Copy)]
pub struct TerrainIds {
    pub stone: u32,
    pub dirt: u32,
    pub grass: u32,
    pub sand: u32,
    pub log: u32,
    pub leaves: u32,
    pub water: u32,
    pub snow: u32,
    pub gravel: u32,
}

/// Block state ids for ore veins placed inside generated terrain (0 disables that ore).
#[derive(Debug, Clone, Copy, Default)]
pub struct OreIds {
    pub coal: u32,
    pub iron: u32,
    pub copper: u32,
    pub gold: u32,
    pub lapis: u32,
    pub diamond: u32,
    pub redstone: u32,
}

fn hash(a: i64, b: i64) -> u64 {
    let mut x = (a as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (b as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51AFD7ED558CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CEB9FE1A85EC53);
    x ^ (x >> 33)
}

/// (top, sub-surface) block state ids for a biome and column height.
fn surface_blocks(biome: Biome, h: i32, ids: &TerrainIds) -> (i32, i32) {
    match biome {
        Biome::Ocean => {
            let floor = if hash(h as i64, 11) % 5 == 0 { ids.gravel } else { ids.sand };
            (floor as i32, ids.sand as i32)
        }
        Biome::Beach | Biome::Desert => (ids.sand as i32, ids.sand as i32),
        Biome::SnowyPlains => (ids.snow as i32, ids.dirt as i32),
        Biome::Mountains => {
            if h >= 112 { (ids.snow as i32, ids.stone as i32) }
            else if h >= 100 { (ids.stone as i32, ids.stone as i32) }
            else { (ids.grass as i32, ids.dirt as i32) }
        }
        Biome::Taiga | Biome::Forest | Biome::Plains => (ids.grass as i32, ids.dirt as i32),
    }
}

fn put_block(vals: &mut [Vec<i32>], x: i32, y: i32, z: i32, state: i32, only_air: bool) {
    if !(-64..320).contains(&y) || !(0..16).contains(&x) || !(0..16).contains(&z) { return; }
    let sy = (y + 64) as usize;
    let idx = ((sy & 15) << 8) | ((z as usize) << 4) | x as usize;
    let slot = &mut vals[sy >> 4][idx];
    if only_air && *slot != 0 { return; }
    *slot = state;
}

/// Trilinear value noise in [0, 1) with smoothstep interpolation over integer lattice.
fn value_noise(x: f64, y: f64, z: f64, seed: i64) -> f64 {
    let (x0, y0, z0) = (x.floor() as i64, y.floor() as i64, z.floor() as i64);
    let (fx, fy, fz) = (x - x0 as f64, y - y0 as f64, z - z0 as f64);
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy, sz) = (smooth(fx), smooth(fy), smooth(fz));
    let corner = |dx: i64, dy: i64, dz: i64| -> f64 {
        let a = (x0 + dx).wrapping_mul(374761393).wrapping_add(seed.wrapping_mul(668265263));
        let b = (y0 + dy).wrapping_mul(1274126177).wrapping_add((z0 + dz).wrapping_mul(982451653));
        (hash(a, b) >> 11) as f64 / (1u64 << 53) as f64
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let c00 = lerp(corner(0, 0, 0), corner(1, 0, 0), sx);
    let c10 = lerp(corner(0, 1, 0), corner(1, 1, 0), sx);
    let c01 = lerp(corner(0, 0, 1), corner(1, 0, 1), sx);
    let c11 = lerp(corner(0, 1, 1), corner(1, 1, 1), sx);
    lerp(lerp(c00, c10, sy), lerp(c01, c11, sy), sz)
}

/// Deterministic worm-like cave test: carve stone where two smooth noise fields cross zero.
pub fn is_cave(x: i32, y: i32, z: i32) -> bool {
    if !(-48..=56).contains(&y) { return false; }
    let fx = x as f64 * 0.045;
    let fy = y as f64 * 0.075;
    let fz = z as f64 * 0.045;
    let n1 = value_noise(fx, fy, fz, 101) - 0.5;
    let n2 = value_noise(fx + 37.1, fy + 11.3, fz + 5.7, 202) - 0.5;
    n1 * n1 + n2 * n2 < 0.006
}

/// Place one tree whose trunk base sits on top of the block at (wy, tx, tz).
fn place_tree(vals: &mut [Vec<i32>], ids: &TerrainIds, tx: i32, tz: i32, wy: i32, cold: bool, rnd: u64) {
    let log = ids.log as i32;
    let leaves = ids.leaves as i32;
    let trunk = if cold { 6 + ((rnd >> 20) % 3) as i32 } else { 4 + ((rnd >> 20) % 3) as i32 };
    for i in 1..=trunk { put_block(vals, tx, wy + i, tz, log, false); }
    let top = wy + trunk;
    if cold {
        put_block(vals, tx, top + 1, tz, leaves, true);
        let mut y = top;
        let mut radius = 3i32;
        let mut layer = 0;
        while y > wy + 2 && radius >= 1 {
            let r = if layer % 2 == 0 { radius } else { radius - 1 };
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() + dz.abs() > r + 1 { continue; }
                    put_block(vals, tx + dx, y, tz + dz, leaves, true);
                }
            }
            y -= 2;
            radius -= 1;
            layer += 1;
        }
    } else {
        for (dy, radius) in [(-1i32, 2i32), (0, 2), (1, 1)] {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius == 2 && dx.abs() == 2 && dz.abs() == 2 { continue; }
                    if dy == -1 && dx == 0 && dz == 0 { continue; }
                    put_block(vals, tx + dx, top + dy, tz + dz, leaves, true);
                }
            }
        }
        put_block(vals, tx, top + 2, tz, leaves, true);
    }
}

/// Generate one terrain chunk with noise-based terrain, biomes, water and trees.
pub fn generate_chunk(cx: i32, cz: i32, ids: &TerrainIds) -> Chunk {
    generate_chunk_with_ores(cx, cz, ids, None)
}

/// Generate a chunk that additionally contains ore veins (coal, iron, copper, gold, lapis,
/// diamond, redstone) replacing stone below the surface layers.
pub fn generate_chunk_ores(cx: i32, cz: i32, ids: &TerrainIds, ores: &OreIds) -> Chunk {
    generate_chunk_with_ores(cx, cz, ids, Some(ores))
}

fn generate_chunk_with_ores(cx: i32, cz: i32, ids: &TerrainIds, ores: Option<&OreIds>) -> Chunk {
    let air = 0i32;
    let mut values = vec![vec![air; 4096]; DEFAULT_SECTIONS];
    // Topmost non-air, non-leaf block per column: sky light reaches everything above it.
    let mut opaque_top = vec![vec![-65i32; 16]; 16];
    for lz in 0..16 {
        for lx in 0..16 {
            let wx = cx * 16 + lx;
            let wz = cz * 16 + lz;
            let h = height_at(wx, wz);
            let biome = biome_at(wx, wz);
            let (top, sub) = surface_blocks(biome, h, ids);
            for y in -64..=h {
                let state = if y == -64 {
                    ids.stone as i32
                } else if y == h {
                    top
                } else if y >= h - 3 {
                    sub
                } else if y <= h - 6 && is_cave(wx, y, wz) {
                    air
                } else {
                    ids.stone as i32
                };
                let sy = (y + 64) as usize;
                let si = sy >> 4;
                let ly = sy & 15;
                values[si][(ly << 8) | ((lz as usize) << 4) | lx as usize] = state;
            }
            for y in (h + 1)..=SEA_LEVEL {
                if y < -64 { continue; }
                let sy = (y + 64) as usize;
                let si = sy >> 4;
                let ly = sy & 15;
                values[si][(ly << 8) | ((lz as usize) << 4) | lx as usize] = ids.water as i32;
            }
        }
    }
    // Ore veins: deterministic blobs replacing stone below the surface layers.
    if let Some(ores) = ores {
        // (state id, tries per chunk, max blob size, highest vein y, deepest vein y)
        let veins = [
            (ores.coal, 14u64, 8u64, 96i32, -48i32),
            (ores.iron, 12, 7, 64, -48),
            (ores.copper, 9, 7, 64, -40),
            (ores.gold, 4, 6, 32, -48),
            (ores.lapis, 3, 6, 32, -40),
            (ores.diamond, 2, 5, 16, -56),
            (ores.redstone, 6, 6, 16, -56),
        ];
        for (slot, &(state, tries, size, top_y, bottom_y)) in veins.iter().enumerate() {
            if state == 0 { continue; }
            for attempt in 0..tries {
                let mut seed = hash(cx as i64 * 131 + attempt as i64 * 17 + slot as i64 * 7919, cz as i64 * 71 + slot as i64 * 104729);
                let ox = (seed & 15) as i32;
                let oz = ((seed >> 4) & 15) as i32;
                let mut vx = ox;
                let mut vz = oz;
                let col_h = height_at(cx * 16 + ox, cz * 16 + oz);
                let hi = top_y.min(col_h - 5);
                if hi <= bottom_y { continue; }
                let span = (hi - bottom_y).max(1) as u64;
                let mut vy = bottom_y + (((seed >> 8) % span) as i32);
                let mut count = 1 + (((seed >> 20) % size) as i32);
                while count > 0 {
                    count -= 1;
                    if (0..16).contains(&vx) && (0..16).contains(&vz) && vy > -60 && vy < hi {
                        let sy = (vy + 64) as usize;
                        let idx = ((sy & 15) << 8) | ((vz as usize) << 4) | vx as usize;
                        if values[sy >> 4][idx] == ids.stone as i32 {
                            values[sy >> 4][idx] = state as i32;
                        }
                    }
                    seed = hash(seed as i64, 0x5EED_0000 + slot as i64);
                    match seed & 3 {
                        0 => vx += if seed & 4 != 0 { 1 } else { -1 },
                        1 => vz += if seed & 4 != 0 { 1 } else { -1 },
                        2 => vy += if seed & 4 != 0 { 1 } else { -1 },
                        _ => {},
                    }
                }
            }
        }
    }
    // Trees: one deterministic candidate per 4x4 cell, density depending on biome.
    for gz in 0..4 {
        for gx in 0..4 {
            let base_x = cx * 16 + gx * 4;
            let base_z = cz * 16 + gz * 4;
            let jitter = hash(base_x as i64 * 31 + 7, base_z as i64 * 17 + 3);
            let tx = base_x + (jitter % 4) as i32;
            let tz = base_z + ((jitter >> 8) % 4) as i32;
            let biome = biome_at(tx, tz);
            let h = height_at(tx, tz);
            if h <= SEA_LEVEL + 1 || h > 100 { continue; }
            let chance = match biome {
                Biome::Forest => 0.55,
                Biome::Taiga => 0.50,
                Biome::Plains => 0.10,
                Biome::SnowyPlains => 0.06,
                Biome::Mountains => 0.10,
                Biome::Desert | Biome::Beach | Biome::Ocean => 0.0,
            };
            let roll = (hash(tx as i64 + 0x1234, tz as i64 - 0x5678) & 0xFFFF) as f32 / 65535.0;
            if roll < chance {
                let cold = biome.is_cold() || biome == Biome::Mountains;
                place_tree(&mut values, ids, tx - cx * 16, tz - cz * 16, h, cold, jitter);
            }
        }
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
                        let idx = (ly << 8) | (lz << 4) | lx;
                        if wy > opaque_top[lz][lx] {
                            data[idx >> 1] |= 0x0F << ((idx & 1) * 4);
                        } else if values[si][idx] == 0 && is_cave(cx * 16 + lx as i32, wy, cz * 16 + lz as i32) {
                            // Carved cave air stays faintly visible even without torches.
                            data[idx >> 1] |= 0x04 << ((idx & 1) * 4);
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
        Self::new_with_ores(ids, OreIds::default(), radius)
    }

    /// Like `new`, but chunks also contain ore veins from `ores`.
    pub fn new_with_ores(ids: TerrainIds, ores: OreIds, radius: i32) -> Self {
        let mut world = World::default();
        world.section_count = DEFAULT_SECTIONS;
        world.center = Some((0, 0));
        world.radius = Some(radius);
        let mut local = Self { world, ids, radius };
        for cz in -radius..=radius {
            for cx in -radius..=radius {
                local.world.chunks.insert((cx, cz), generate_chunk_ores(cx, cz, &ids, &ores));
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
    ensure_around_inner(world, ids, None, center, radius)
}

/// Like `ensure_around`, but newly generated chunks include ore veins from `ores`.
pub fn ensure_around_ores(world: &mut World, ids: &TerrainIds, ores: &OreIds, center: (i32, i32), radius: i32) -> bool {
    ensure_around_inner(world, ids, Some(ores), center, radius)
}

fn ensure_around_inner(world: &mut World, ids: &TerrainIds, ores: Option<&OreIds>, center: (i32, i32), radius: i32) -> bool {
    let mut changed = false;
    for cz in (center.1 - radius)..=(center.1 + radius) {
        for cx in (center.0 - radius)..=(center.0 + radius) {
            if !world.chunks.contains_key(&(cx, cz)) {
                let chunk = match ores {
                    Some(ores) => generate_chunk_ores(cx, cz, ids, ores),
                    None => generate_chunk(cx, cz, ids),
                };
                world.chunks.insert((cx, cz), chunk);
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
    raycast_hit(world, origin, dir, max_dist).map(|(x, y, z, face, _)| (x, y, z, face))
}

/// Like `raycast`, but also returns the hit point on the block face
/// (`origin + dir * t`), needed for face-relative slot selection such as the
/// chiseled bookshelf's six book slots.
pub fn raycast_hit(world: &World, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<(i32, i32, i32, i32, [f64; 3])> {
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
        let t = t_max[axis];
        pos[axis] += step[axis];
        t_max[axis] += t_delta[axis];
        let face = match axis {
            0 => if step[0] > 0 { 4 } else { 5 },
            1 => if step[1] > 0 { 0 } else { 1 },
            _ => if step[2] > 0 { 2 } else { 3 },
        };
        if world.block_state(pos[0], pos[1], pos[2]) != 0 {
            return Some((pos[0], pos[1], pos[2], face, [origin[0] + d[0] * t, origin[1] + d[1] * t, origin[2] + d[2] * t]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ids() -> TerrainIds { TerrainIds { stone: 1, dirt: 2, grass: 3, sand: 4, log: 5, leaves: 6, water: 7, snow: 8, gravel: 9 } }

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
    fn ore_veins_replace_stone_below_the_surface() {
        let ids = test_ids();
        let ores = OreIds { coal: 10, iron: 11, copper: 12, gold: 13, lapis: 14, diamond: 15, redstone: 16 };
        let ore_ids = [10i32, 11, 12, 13, 14, 15, 16];
        let mut counts = [0usize; 7];
        for cx in -1..=1 {
            for cz in -1..=1 {
                let chunk = generate_chunk_ores(cx, cz, &ids, &ores);
                let plain = generate_chunk(cx, cz, &ids);
                for y in -60..100 {
                    for z in 0..16 {
                        for x in 0..16 {
                            let a = world_block(&chunk, x, y, z);
                            let b = world_block(&plain, x, y, z);
                            if a != b {
                                assert_eq!(b, ids.stone as i32, "only stone may be replaced at ({x},{y},{z})");
                                let pos = ore_ids.iter().position(|&id| id == a).unwrap_or_else(|| panic!("unexpected block {a}"));
                                counts[pos] += 1;
                            }
                        }
                    }
                }
                // Surface layers must stay untouched by ore placement.
                for z in 0..16 {
                    for x in 0..16 {
                        let wx = cx * 16 + x;
                        let wz = cz * 16 + z;
                        let h = height_at(wx, wz);
                        assert_eq!(world_block(&chunk, x, h, z), world_block(&plain, x, h, z));
                        assert_eq!(world_block(&chunk, x, h - 1, z), world_block(&plain, x, h - 1, z));
                    }
                }
            }
        }
        for (i, n) in counts.iter().enumerate() {
            assert!(*n > 0, "ore {i} never generated");
        }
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

    #[test]
    fn generated_chunks_contain_caves_below_the_surface() {
        let ids = test_ids();
        let mut carved = 0usize;
        for cx in -1..=1 {
            for cz in -1..=1 {
                let chunk = generate_chunk(cx, cz, &ids);
                for lz in 0..16 {
                    for lx in 0..16 {
                        let h = height_at(cx * 16 + lx, cz * 16 + lz);
                        // Surface layers stay intact so trees, water and raycast tests are unaffected.
                        assert_ne!(world_block(&chunk, lx, h, lz), 0);
                        assert_ne!(world_block(&chunk, lx, h - 1, lz), 0);
                        for y in -40..=(h - 8).min(40) {
                            if world_block(&chunk, lx, y, lz) == 0 { carved += 1; }
                        }
                    }
                }
            }
        }
        assert!(carved > 200, "expected caves in nearby chunks, carved={carved}");
    }
}
