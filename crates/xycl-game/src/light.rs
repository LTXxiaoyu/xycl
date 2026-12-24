//! Local (single-player) light propagation: sky light and block light flood fill.
//!
//! The world is expected to contain only loaded chunks; light outside the relit region is
//! read from the existing chunk light arrays and used as boundary seeds, so relighting a
//! small region stays cheap after a block edit.

use std::collections::HashSet;
use std::collections::VecDeque;

use crate::world::World;

const MIN_Y: i32 = -64;

fn light_index(dx: usize, dz: usize, dy: usize, w: usize, d: usize) -> usize { (dy * d + dz) * w + dx }

fn set_nibble(data: &mut [u8], idx: usize, value: u8) {
    let shift = (idx & 1) * 4;
    let b = data[idx >> 1];
    data[idx >> 1] = (b & !(0x0F << shift)) | ((value & 0x0F) << shift);
}

/// Recompute sky light and block light for all loaded chunks within `radius` chunks of
/// `(center_x, center_z)` (Chebyshev distance). `props(state)` returns `(light_block, emission)`
/// where `light_block` is the amount of light a block absorbs (15 = opaque, 0 = transparent) and
/// `emission` is the block light level it produces. Chunks in the region and their neighbours are
/// marked dirty. Returns the number of chunks that were relit.
pub fn relight_region(
    world: &mut World,
    center_x: i32,
    center_z: i32,
    radius: i32,
    props: &dyn Fn(u32) -> (u8, u8),
) -> usize {
    let radius = radius.max(0);
    let mut coords: Vec<(i32, i32)> = Vec::new();
    for cx in (center_x - radius)..=(center_x + radius) {
        for cz in (center_z - radius)..=(center_z + radius) {
            if world.chunks.contains_key(&(cx, cz)) { coords.push((cx, cz)); }
        }
    }
    if coords.is_empty() { return 0; }
    let min_cx = coords.iter().map(|c| c.0).min().unwrap();
    let max_cx = coords.iter().map(|c| c.0).max().unwrap();
    let min_cz = coords.iter().map(|c| c.1).min().unwrap();
    let max_cz = coords.iter().map(|c| c.1).max().unwrap();
    let wx0 = min_cx * 16;
    let wz0 = min_cz * 16;
    let w = ((max_cx - min_cx + 1) * 16) as usize;
    let d = ((max_cz - min_cz + 1) * 16) as usize;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for &(cx, cz) in &coords {
        let Some(chunk) = world.chunks.get(&(cx, cz)) else { continue };
        for (si, section) in chunk.sections.iter().enumerate() {
            if section.non_empty_blocks == 0 { continue; }
            let base = MIN_Y + si as i32 * 16;
            for ly in 0..16i32 {
                let wy = base + ly;
                for lz in 0..16i32 {
                    for lx in 0..16i32 {
                        let li = ((ly as usize) << 8) | ((lz as usize) << 4) | lx as usize;
                        if section.states.value(li) != 0 {
                            min_y = min_y.min(wy);
                            max_y = max_y.max(wy);
                        }
                    }
                }
            }
        }
    }
    let mut touched: HashSet<(i32, i32)> = HashSet::new();
    for &(cx, cz) in &coords { for (dx, dz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] { touched.insert((cx + dx, cz + dz)); } }
    if min_y > max_y {
        for &(cx, cz) in &coords {
            if let Some(chunk) = world.chunks.get_mut(&(cx, cz)) {
                chunk.sky_light = vec![None; chunk.sections.len()];
                chunk.block_light = vec![None; chunk.sections.len()];
                chunk.light = None;
            }
        }
        for (cx, cz) in touched { world.mark_chunk_dirty(cx, cz); }
        return coords.len();
    }
    let base_y = min_y.min(-1);
    let top_y = max_y + 2;
    let h = (top_y - base_y + 1) as usize;
    let total = w * d * h;
    let mut light_block = vec![0u8; total];
    let mut emission = vec![0u8; total];
    for &(cx, cz) in &coords {
        let Some(chunk) = world.chunks.get(&(cx, cz)) else { continue };
        for (si, section) in chunk.sections.iter().enumerate() {
            if section.non_empty_blocks == 0 { continue; }
            let base = MIN_Y + si as i32 * 16;
            if base > top_y || base + 15 < base_y { continue; }
            for ly in 0..16i32 {
                let wy = base + ly;
                if wy < base_y || wy > top_y { continue; }
                for lz in 0..16i32 {
                    for lx in 0..16i32 {
                        let state = section.states.value(((ly as usize) << 8) | ((lz as usize) << 4) | lx as usize);
                        if state <= 0 { continue; }
                        let (lb, em) = props(state as u32);
                        if lb == 0 && em == 0 { continue; }
                        let dx = (cx * 16 + lx - wx0) as usize;
                        let dz = (cz * 16 + lz - wz0) as usize;
                        let i = light_index(dx, dz, (wy - base_y) as usize, w, d);
                        light_block[i] = lb;
                        emission[i] = em;
                    }
                }
            }
        }
    }
    let mut sky_seeds: Vec<(usize, u8)> = Vec::new();
    let mut block_seeds: Vec<(usize, u8)> = Vec::new();
    for dz in 0..d {
        for (wx, dx) in [(wx0 - 1, 0usize), (wx0 + w as i32, w - 1)] {
            let wz = wz0 + dz as i32;
            if !world.chunks.contains_key(&(wx.div_euclid(16), wz.div_euclid(16))) { continue; }
            for dy in 0..h {
                let wy = base_y + dy as i32;
                let (s, b) = world.light_at(wx, wy, wz);
                let i = light_index(dx, dz, dy, w, d);
                if s > 0 { sky_seeds.push((i, s)); }
                if b > 0 { block_seeds.push((i, b)); }
            }
        }
    }
    for dx in 0..w {
        for (wz, dz) in [(wz0 - 1, 0usize), (wz0 + d as i32, d - 1)] {
            let wx = wx0 + dx as i32;
            if !world.chunks.contains_key(&(wx.div_euclid(16), wz.div_euclid(16))) { continue; }
            for dy in 0..h {
                let wy = base_y + dy as i32;
                let (s, b) = world.light_at(wx, wy, wz);
                let i = light_index(dx, dz, dy, w, d);
                if s > 0 { sky_seeds.push((i, s)); }
                if b > 0 { block_seeds.push((i, b)); }
            }
        }
    }
    let mut sky = vec![0u8; total];
    for dz in 0..d {
        for dx in 0..w {
            let mut light = 15u8;
            for dy in (0..h).rev() {
                let i = light_index(dx, dz, dy, w, d);
                let lb = light_block[i];
                if lb == 0 {
                    sky[i] = light;
                } else {
                    light = light.saturating_sub(lb.max(1));
                    sky[i] = light;
                }
            }
        }
    }
    let stride_y = w * d;
    let flood = |grid: &mut [u8], seeds: &[(usize, u8)], init: &mut VecDeque<usize>| {
        let mut q = std::mem::take(init);
        for &(i, value) in seeds {
            let t = value.saturating_sub(light_block[i].max(1));
            if t > grid[i] { grid[i] = t; if t >= 2 { q.push_back(i); } }
        }
        while let Some(i) = q.pop_front() {
            let cur = grid[i];
            if cur < 2 { continue; }
            let dx = i % w;
            let dz = (i / w) % d;
            let dy = i / stride_y;
            let mut visit = |ni: usize| {
                let t = cur.saturating_sub(light_block[ni].max(1));
                if t > grid[ni] {
                    grid[ni] = t;
                    if t >= 2 { q.push_back(ni); }
                }
            };
            if dx > 0 { visit(i - 1); }
            if dx + 1 < w { visit(i + 1); }
            if dz > 0 { visit(i - w); }
            if dz + 1 < d { visit(i + w); }
            if dy > 0 { visit(i - stride_y); }
            if dy + 1 < h { visit(i + stride_y); }
        }
    };
    let mut sky_queue: VecDeque<usize> = VecDeque::new();
    for (i, v) in sky.iter().enumerate() { if *v >= 2 { sky_queue.push_back(i); } }
    flood(&mut sky, &sky_seeds, &mut sky_queue);
    let mut block = emission;
    let mut block_queue: VecDeque<usize> = VecDeque::new();
    for (i, v) in block.iter().enumerate() { if *v >= 2 { block_queue.push_back(i); } }
    flood(&mut block, &block_seeds, &mut block_queue);
    for &(cx, cz) in &coords {
        let Some(chunk) = world.chunks.get_mut(&(cx, cz)) else { continue };
        let section_count = chunk.sections.len();
        let mut sky_sections: Vec<Option<Vec<u8>>> = vec![None; section_count];
        let mut block_sections: Vec<Option<Vec<u8>>> = vec![None; section_count];
        for si in 0..section_count {
            let base = MIN_Y + si as i32 * 16;
            if base > top_y || base + 15 < base_y { continue; }
            let mut sky_data = vec![0xFFu8; 2048];
            let mut block_data = vec![0x00u8; 2048];
            let mut any_dark = false;
            let mut any_block = false;
            for ly in 0..16usize {
                let wy = base + ly as i32;
                if wy < base_y || wy > top_y { continue; }
                let dy = (wy - base_y) as usize;
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        let dx = (cx * 16 + lx as i32 - wx0) as usize;
                        let dz = (cz * 16 + lz as i32 - wz0) as usize;
                        let i = light_index(dx, dz, dy, w, d);
                        let s = sky[i];
                        let b = block[i];
                        if s < 15 { any_dark = true; }
                        if b > 0 { any_block = true; }
                        let idx = (ly << 8) | (lz << 4) | lx;
                        if s < 15 { set_nibble(&mut sky_data, idx, s); }
                        if b > 0 { set_nibble(&mut block_data, idx, b); }
                    }
                }
            }
            if any_dark { sky_sections[si] = Some(sky_data); }
            if any_block { block_sections[si] = Some(block_data); }
        }
        chunk.sky_light = sky_sections;
        chunk.block_light = block_sections;
        chunk.light = None;
    }
    for (cx, cz) in touched { world.mark_chunk_dirty(cx, cz); }
    coords.len()
}


/// Default (light_block, emission) for a block by its namespaced name. `solid` is the block's
/// collision flag; opaque colliding blocks absorb all light unless known to be transparent.
pub fn block_light_props(name: &str, solid: bool) -> (u8, u8) {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let emission = match short {
        "torch" | "wall_torch" => 14,
        "redstone_torch" | "redstone_wall_torch" => 7,
        "soul_torch" | "soul_wall_torch" => 10,
        "lantern" | "jack_o_lantern" => 15,
        "soul_lantern" => 10,
        "glowstone" | "sea_lantern" | "shroomlight" | "lava" | "fire" | "campfire" | "beacon" => 15,
        "soul_fire" | "soul_campfire" | "crying_obsidian" | "respawn_anchor" => 10,
        "end_rod" => 14,
        "glow_lichen" => 7,
        "amethyst_cluster" => 5,
        "magma_block" => 3,
        "brewing_stand" => 1,
        _ => 0,
    };
    let light_block = if matches!(short, "air" | "cave_air" | "void_air") { 0 }
        else if short == "water" || short.ends_with("_leaves") { 1 }
        else if short.contains("glass") { 0 }
        else if short == "lava" { 15 }
        else if solid { 15 }
        else { 0 };
    (light_block, emission)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Chunk, ChunkSection, PalettedContainer};

    fn chunk_with_ground() -> Chunk {
        let mut sections = Vec::new();
        for si in 0..24usize {
            let mut values = vec![0i32; 4096];
            let mut non_empty = 0u16;
            if si == 4 {
                for i in 0..256usize { values[i] = 1; }
                non_empty = 256;
            }
            sections.push(ChunkSection { non_empty_blocks: non_empty, fluid_count: 0, states: PalettedContainer::from_values(&values), biomes: PalettedContainer::from_values(&[-1]) });
        }
        Chunk { x: 0, z: 0, heightmaps: Default::default(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 24], block_light: vec![None; 24] }
    }

    #[test]
    fn sky_light_spreads_under_a_roof_and_torch_emits_block_light() {
        let mut world = World::default();
        world.insert_chunk(chunk_with_ground());
        world.take_dirty();
        let props = |state: u32| match state { 1 => (15u8, 0u8), 2 => (0u8, 12u8), _ => (0u8, 0u8) };
        relight_region(&mut world, 0, 0, 0, &props);
        assert_eq!(world.light_at(8, 5, 8).0, 15);
        assert_eq!(world.light_at(8, -1, 8).0, 0);
        for lz in 6..=8i32 { for lx in 6..=8i32 { world.set_block_state(lx, 5, lz, 1); } }
        world.set_block_state(7, 2, 7, 2);
        relight_region(&mut world, 0, 0, 0, &props);
        let (sky_under, _) = world.light_at(7, 4, 7);
        assert!(sky_under < 15 && sky_under >= 8, "roof should shade the space below, got {sky_under}");
        assert_eq!(world.light_at(7, 6, 7).0, 15);
        let (_, b0) = world.light_at(7, 2, 7);
        let (_, b1) = world.light_at(7, 2, 8);
        let (_, b2) = world.light_at(7, 2, 9);
        assert_eq!(b0, 12);
        assert_eq!(b1, 11);
        assert_eq!(b2, 10);
        // The stone roof itself absorbs both sky and torch light.
        assert_eq!(world.light_at(7, 5, 7), (0, 0));
    }
}