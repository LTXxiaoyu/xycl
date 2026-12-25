//! Chunk meshing from decoded 26.4 chunk sections and baked block models.
use crate::atlas::{Atlas, ATLAS_SIZE};
use crate::models::{BlockModels, StateGeometry};
use std::collections::HashMap;
use std::rc::Rc;
use xycl_game::world::World;

/// Overworld minimum build height in 26.4 (sections are 24 * 16 = 384 blocks).
pub const MIN_Y: i32 = -64;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 3],
    pub light: [f32; 2],
}

#[derive(Default, Clone, Debug)]
pub struct ChunkMesh {
    pub opaque: Vec<Vertex>,
    pub translucent: Vec<Vertex>,
}

impl ChunkMesh {
    pub fn vertex_count(&self) -> usize {
        self.opaque.len() + self.translucent.len()
    }
}

fn shade(normal: [f32; 3]) -> f32 {
    let ay = normal[1].abs();
    let ax = normal[0].abs();
    let az = normal[2].abs();
    if ay >= ax && ay >= az {
        if normal[1] >= 0.0 { 1.0 } else { 0.55 }
    } else if ax >= az {
        0.65
    } else {
        0.82
    }
}

fn tint_color(tint: i32) -> [f32; 3] {
    match tint {
        0 => [0.55, 0.74, 0.33],
        1 => [0.40, 0.68, 0.22],
        2 => [0.25, 0.46, 0.89],
        _ => [1.0, 1.0, 1.0],
    }
}

/// Normalized (sky, block) light at one block position, each 0..1.
pub fn light_sample(world: &World, x: i32, y: i32, z: i32) -> [f32; 2] {
    let (sky, block) = world.light_at(x, y, z);
    [sky as f32 / 15.0, block as f32 / 15.0]
}

/// Whether the block at a position is a full cube that hides its neighbours.
fn is_occluder(world: &World, models: &mut BlockModels, cache: &mut HashMap<u32, Rc<StateGeometry>>, x: i32, y: i32, z: i32) -> bool {
    let state = block_state_at(world, x, y, z);
    if state == 0 {
        return false;
    }
    cache.entry(state).or_insert_with(|| models.state_geometry(state)).occluder
}

pub fn block_state_at(world: &World, x: i32, y: i32, z: i32) -> u32 {
    let sy = y - MIN_Y;
    if sy < 0 {
        return 0;
    }
    let si = (sy >> 4) as usize;
    let ly = (sy & 15) as usize;
    let cx = x.div_euclid(16);
    let cz = z.div_euclid(16);
    let Some(chunk) = world.chunks.get(&(cx, cz)) else { return 0 };
    let Some(section) = chunk.sections.get(si) else { return 0 };
    if section.non_empty_blocks == 0 {
        return 0;
    }
    let idx = (ly << 8) | (((z & 15) as usize) << 4) | ((x & 15) as usize);
    let v = section.states.value(idx);
    if v < 0 { 0 } else { v as u32 }
}

pub fn build_chunk_mesh(
    world: &World,
    cx: i32,
    cz: i32,
    models: &mut BlockModels,
    atlas: &Atlas,
    cache: &mut HashMap<u32, Rc<crate::models::StateGeometry>>,
) -> ChunkMesh {
    let mut mesh = ChunkMesh::default();
    let Some(chunk) = world.chunks.get(&(cx, cz)) else { return mesh };
    for (si, section) in chunk.sections.iter().enumerate() {
        if section.non_empty_blocks == 0 {
            continue;
        }
        let base_y = MIN_Y + (si as i32) * 16;
        for ly in 0..16usize {
            for lz in 0..16usize {
                for lx in 0..16usize {
                    let idx = (ly << 8) | (lz << 4) | lx;
                    let val = section.states.value(idx);
                    if val <= 0 {
                        continue;
                    }
                    let state_id = val as u32;
                    let geom = cache
                        .entry(state_id)
                        .or_insert_with(|| models.state_geometry(state_id))
                        .clone();
                    if geom.quads.is_empty() {
                        continue;
                    }
                    let wx = cx * 16 + lx as i32;
                    let wy = base_y + ly as i32;
                    let wz = cz * 16 + lz as i32;
                    for q in &geom.quads {
                        if let Some(c) = q.cull {
                            let nb = block_state_at(world, wx + c[0], wy + c[1], wz + c[2]);
                            if nb != 0 {
                                let cur_name = models.table().block_name(state_id);
                                let nb_name = models.table().block_name(nb);
                                let same_fluid = matches!((cur_name, nb_name),
                                    (Some("minecraft:water"), Some("minecraft:water"))
                                    | (Some("minecraft:lava"), Some("minecraft:lava")));
                                if same_fluid { continue; }
                                let ngeom = cache
                                    .entry(nb)
                                    .or_insert_with(|| models.state_geometry(nb))
                                    .clone();
                                if ngeom.occluder {
                                    continue;
                                }
                            }
                        }
                        let cell = atlas.cell(&q.texture);
                        let rect = atlas.uv_rect(cell);
                        let sh = shade(q.normal);
                        let tint = tint_color(q.tint);
                        // Smooth lighting: average the four blocks around each face corner.
                        let mut corner_light = [[1.0f32, 0.0f32]; 4];
                        let mut corner_ao = [1.0f32; 4];
                        if let Some(c) = q.cull {
                            let (a1, a2) = if c[0] != 0 { (1usize, 2usize) } else if c[1] != 0 { (0usize, 2usize) } else { (0usize, 1usize) };
                            let base = [wx + c[0], wy + c[1], wz + c[2]];
                            for i in 0..4 {
                                let p = q.positions[i];
                                let s1 = if p[a1] > 0.5 { 1 } else { -1 };
                                let s2 = if p[a2] > 0.5 { 1 } else { -1 };
                                let mut sum = [0.0f32; 2];
                                for (da, db) in [(0i32, 0i32), (1, 0), (0, 1), (1, 1)] {
                                    let mut pp = base;
                                    pp[a1] += s1 * da;
                                    pp[a2] += s2 * db;
                                    let l = light_sample(world, pp[0], pp[1], pp[2]);
                                    sum[0] += l[0];
                                    sum[1] += l[1];
                                }
                                corner_light[i] = [sum[0] * 0.25, sum[1] * 0.25];
                                // Ambient occlusion from the solid blocks touching this corner.
                                let mut side1 = base;
                                side1[a1] += s1;
                                let mut side2 = base;
                                side2[a2] += s2;
                                let mut diag = base;
                                diag[a1] += s1;
                                diag[a2] += s2;
                                let o1 = is_occluder(world, models, cache, side1[0], side1[1], side1[2]);
                                let o2 = is_occluder(world, models, cache, side2[0], side2[1], side2[2]);
                                let oc = is_occluder(world, models, cache, diag[0], diag[1], diag[2]);
                                let level = if o1 && o2 { 0 } else { 3 - (o1 as usize + o2 as usize + oc as usize) };
                                corner_ao[i] = [0.5f32, 0.68, 0.84, 1.0][level];
                            }
                        } else {
                            let b = light_sample(world, wx, wy, wz);
                            corner_light = [b; 4];
                        }
                        let mut vs = [Vertex { pos: [0.0; 3], uv: [0.0; 2], color: [0.0; 3], light: [1.0, 0.0] }; 4];
                        for i in 0..4 {
                            let p = q.positions[i];
                            let u = q.uvs[i][0].clamp(0.0, 1.0);
                            let v = q.uvs[i][1].clamp(0.0, 1.0);
                            let au = (rect[0] + 0.5 + u * (rect[2] - 1.0)) / ATLAS_SIZE as f32;
                            let av = (rect[1] + 0.5 + v * (rect[3] - 1.0)) / ATLAS_SIZE as f32;
                            vs[i] = Vertex {
                                pos: [wx as f32 + p[0], wy as f32 + p[1], wz as f32 + p[2]],
                                uv: [au, av],
                                color: [tint[0] * sh * corner_ao[i], tint[1] * sh * corner_ao[i], tint[2] * sh * corner_ao[i]],
                                light: corner_light[i],
                            };
                        }
                        let target = if geom.translucent { &mut mesh.translucent } else { &mut mesh.opaque };
                        target.extend_from_slice(&[vs[0], vs[1], vs[2], vs[0], vs[2], vs[3]]);
                    }
                }
            }
        }
    }
    mesh
}

/// Crack overlay cubes for blocks currently being mined (stage 0..9).
/// Camera-facing quads for client particles, drawn with the translucent atlas pipeline.
pub fn build_particle_mesh(particles: &[xycl_game::Particle], atlas: &Atlas, yaw_deg: f32, pitch_deg: f32) -> Vec<Vertex> {
    if particles.is_empty() { return Vec::new(); }
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let forward = [-sy * cp, -sp, cy * cp];
    let right = [-cy, 0.0, -sy];
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let rect = atlas.uv_rect(atlas.cell("minecraft:block/white_wool"));
    let white_uv = [(rect[0] + 0.5 + 8.0) / ATLAS_SIZE as f32, (rect[1] + 0.5 + 8.0) / ATLAS_SIZE as f32];
    let mut sprite_cache: HashMap<&'static str, Option<[f32; 4]>> = HashMap::new();
    let mut out = Vec::with_capacity(particles.len() * 6);
    for p in particles {
        let h = (p.size * 0.5) as f64;
        let fade = (1.0 - (p.age / p.lifetime.max(0.01)).clamp(0.0, 1.0)).powf(0.5) as f32;
        let color = [p.color[0] * fade, p.color[1] * fade, p.color[2] * fade];
        // Sprite uv rect: [u0, v0, u1, v1] over the atlas cell, 128px = 4px inset.
        let sprite: Option<[f32; 4]> = match p.texture {
            Some(tex) => *sprite_cache.entry(tex).or_insert_with(|| {
                let key = format!("minecraft:{tex}");
                let missing = atlas.cell("minecraft:missingno");
                let cell = atlas.cell(&key);
                if cell == missing {
                    None
                } else {
                    let r = atlas.uv_rect(cell);
                    let (x0, y0) = (r[0] + 4.0, r[1] + 4.0);
                    let (x1, y1) = (r[0] + r[2] - 4.0, r[1] + r[3] - 4.0);
                    Some([x0 / ATLAS_SIZE as f32, y0 / ATLAS_SIZE as f32, x1 / ATLAS_SIZE as f32, y1 / ATLAS_SIZE as f32])
                }
            }),
            None => None,
        };
        let corner = |sr: f64, su: f64| -> [f32; 3] {
            [
                (p.pos[0] + right[0] as f64 * sr + up[0] as f64 * su) as f32,
                (p.pos[1] + right[1] as f64 * sr + up[1] as f64 * su) as f32,
                (p.pos[2] + right[2] as f64 * sr + up[2] as f64 * su) as f32,
            ]
        };
        let v = [corner(-h, -h), corner(h, -h), corner(h, h), corner(-h, h)];
        let uvs = match sprite {
            Some([u0, v0, u1, v1]) => [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            None => [white_uv; 4],
        };
        for i in [0usize, 1, 2, 0, 2, 3] {
            out.push(Vertex { pos: v[i], uv: uvs[i], color, light: [1.0, 1.0] });
        }
    }
    out
}

/// World-space billboard sprites for dropped item entities, sampled from the icon atlas.
pub fn build_item_sprite_mesh(
    entities: &HashMap<i32, xycl_game::Entity>,
    kinds: &dyn Fn(i32) -> Option<String>,
    icons: &crate::icons::IconAtlas,
    yaw_deg: f32,
    pitch_deg: f32,
    time: f32,
) -> Vec<Vertex> {
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let forward = [-sy * cp, -sp, cy * cp];
    let right = [-cy, 0.0, -sy];
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let mut out = Vec::new();
    let mut add_quad = |out: &mut Vec<Vertex>, center: [f64; 3], h: f64, uv: [[f32; 2]; 4]| {
        let corner = |sr: f64, su: f64| -> [f32; 3] {
            [
                (center[0] + right[0] as f64 * sr + up[0] as f64 * su) as f32,
                (center[1] + right[1] as f64 * sr + up[1] as f64 * su) as f32,
                (center[2] + right[2] as f64 * sr + up[2] as f64 * su) as f32,
            ]
        };
        let v = [corner(-h, -h), corner(h, -h), corner(h, h), corner(-h, h)];
        for i in [0usize, 1, 2, 0, 2, 3] {
            out.push(Vertex { pos: v[i], uv: uv[i], color: [1.0, 1.0, 1.0], light: [1.0, 1.0] });
        }
    };
    let mut cell_uv = |item_id: u32| -> Option<[[f32; 2]; 4]> {
        let name = xycl_game::builtin::item_name(item_id)?;
        let [cx, cy_cell] = *icons.cells.get(name)?;
        let u0 = cx as f32 * icons.cell as f32 / icons.width.max(1) as f32;
        let v0 = cy_cell as f32 * icons.cell as f32 / icons.height.max(1) as f32;
        let u1 = (cx + 1) as f32 * icons.cell as f32 / icons.width.max(1) as f32;
        let v1 = (cy_cell + 1) as f32 * icons.cell as f32 / icons.height.max(1) as f32;
        Some([[u0, v1], [u1, v1], [u1, v0], [u0, v0]])
    };
    for e in entities.values() {
        let kind = kinds(e.kind);
        if kind.as_deref() == Some("minecraft:item") {
            let Some((item_id, count)) = e.item else { continue };
            if count <= 0 { continue; }
            let Some(uv) = cell_uv(item_id) else { continue };
            let bob = ((time * 2.5) + e.id as f32 * 0.7).sin() as f64 * 0.05;
            add_quad(&mut out, [e.pos[0], e.pos[1] + 0.18 + bob, e.pos[2]], 0.14, uv);
            continue;
        }
        // Held items on humanoid mobs: small billboards near each hand, rotated by body yaw.
        let humanoid = matches!(kind.as_deref(),
            Some("minecraft:player" | "minecraft:zombie" | "minecraft:zombie_villager" | "minecraft:husk" | "minecraft:drowned"
            | "minecraft:skeleton" | "minecraft:stray" | "minecraft:wither_skeleton" | "minecraft:bogged"));
        if !humanoid { continue; }
        let body_yaw = e.yaw.to_radians();
        let (bs, bc) = body_yaw.sin_cos();
        for (slot, local_x) in [(0usize, 0.42f64), (1usize, -0.42f64)] {
            let Some((item_id, count)) = e.equipment[slot] else { continue };
            if count <= 0 { continue; }
            let Some(uv) = cell_uv(item_id) else { continue };
            let local_z = 0.30f64;
            let rx = local_x * bc as f64 - local_z * bs as f64;
            let rz = local_x * bs as f64 + local_z * bc as f64;
            let center = [e.pos[0] + rx, e.pos[1] + 1.22, e.pos[2] + rz];
            add_quad(&mut out, center, 0.11, uv);
        }
    }
    out
}
/// Wireframe outline (12 edges) around one block, slightly expanded to avoid z-fighting.
pub fn build_block_outline(pos: [i32; 3]) -> Vec<Vertex> {
    let eps = 0.004f32;
    let x = pos[0] as f32 - eps;
    let y = pos[1] as f32 - eps;
    let z = pos[2] as f32 - eps;
    let s = 1.0 + 2.0 * eps;
    let c = [
        [x, y, z], [x + s, y, z], [x + s, y, z + s], [x, y, z + s],
        [x, y + s, z], [x + s, y + s, z], [x + s, y + s, z + s], [x, y + s, z + s],
    ];
    let edges = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
    let mut out = Vec::with_capacity(24);
    for (a, b) in edges {
        for p in [c[a], c[b]] {
            out.push(Vertex { pos: p, uv: [0.0, 0.0], color: [1.0, 1.0, 1.0], light: [1.0, 1.0] });
        }
    }
    out
}

/// Crack overlay cubes for blocks currently being mined (stage 0..9).
pub fn build_crack_mesh(blocks: &[([i32; 3], u8)], atlas: &Atlas) -> Vec<Vertex> {
    let eps = 0.002f32;
    let mut out = Vec::with_capacity(blocks.len() * 36);
    let uvs = [[0.0f32, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    for &(pos, stage) in blocks {
        let tex = format!("minecraft:block/destroy_stage_{}", stage.min(9));
        let rect = atlas.uv_rect(atlas.cell(&tex));
        let x = pos[0] as f32;
        let y = pos[1] as f32;
        let z = pos[2] as f32;
        let lo = [x - eps, y - eps, z - eps];
        let hi = [x + 1.0 + eps, y + 1.0 + eps, z + 1.0 + eps];
        let faces: [[[f32; 3]; 4]; 6] = [
            [[lo[0], hi[1], lo[2]], [lo[0], hi[1], hi[2]], [hi[0], hi[1], hi[2]], [hi[0], hi[1], lo[2]]],
            [[lo[0], lo[1], hi[2]], [lo[0], lo[1], lo[2]], [hi[0], lo[1], lo[2]], [hi[0], lo[1], hi[2]]],
            [[hi[0], lo[1], lo[2]], [lo[0], lo[1], lo[2]], [lo[0], hi[1], lo[2]], [hi[0], hi[1], lo[2]]],
            [[lo[0], lo[1], hi[2]], [hi[0], lo[1], hi[2]], [hi[0], hi[1], hi[2]], [lo[0], hi[1], hi[2]]],
            [[lo[0], lo[1], lo[2]], [lo[0], lo[1], hi[2]], [lo[0], hi[1], hi[2]], [lo[0], hi[1], lo[2]]],
            [[hi[0], lo[1], hi[2]], [hi[0], lo[1], lo[2]], [hi[0], hi[1], lo[2]], [hi[0], hi[1], hi[2]]],
        ];
        for face in faces {
            let mut vs = [Vertex { pos: [0.0; 3], uv: [0.0; 2], color: [1.0; 3], light: [1.0, 1.0] }; 4];
            for i in 0..4 {
                let au = (rect[0] + 0.5 + uvs[i][0] * (rect[2] - 1.0)) / ATLAS_SIZE as f32;
                let av = (rect[1] + 0.5 + uvs[i][1] * (rect[3] - 1.0)) / ATLAS_SIZE as f32;
                vs[i] = Vertex { pos: face[i], uv: [au, av], color: [1.0, 1.0, 1.0], light: [1.0, 1.0] };
            }
            out.extend_from_slice(&[vs[0], vs[1], vs[2], vs[0], vs[2], vs[3]]);
        }
    }
    out
}

/// Mesh a subset of chunks, reusing a caller-owned state geometry cache (for incremental rebuilds).
pub fn build_chunks_mesh(
    world: &World,
    coords: &[(i32, i32)],
    models: &mut BlockModels,
    atlas: &Atlas,
    cache: &mut HashMap<u32, Rc<StateGeometry>>,
) -> HashMap<(i32, i32), ChunkMesh> {
    let mut out = HashMap::new();
    for &(cx, cz) in coords {
        out.insert((cx, cz), build_chunk_mesh(world, cx, cz, models, atlas, cache));
    }
    out
}

/// Build a first-person held item sprite as an NDC quad in the lower-right corner.
/// `cell` is the icon atlas cell coordinate `[column, row]`.
pub fn build_hand_item_mesh(cell: [u32; 2], atlas_width: u32, atlas_height: u32, cell_px: u32) -> Vec<Vertex> {
    let u0 = cell[0] as f32 * cell_px as f32 / atlas_width.max(1) as f32;
    let v0 = cell[1] as f32 * cell_px as f32 / atlas_height.max(1) as f32;
    let u1 = (cell[0] + 1) as f32 * cell_px as f32 / atlas_width.max(1) as f32;
    let v1 = (cell[1] + 1) as f32 * cell_px as f32 / atlas_height.max(1) as f32;
    let (x0, x1, y0, y1) = (0.30f32, 0.86f32, -0.90f32, -0.34f32);
    let quad = |x: f32, y: f32, u: f32, v: f32| Vertex { pos: [x, y, 0.0], uv: [u, v], color: [1.0, 1.0, 1.0], light: [1.0, 1.0] };
    let mut out = Vec::with_capacity(6);
    out.push(quad(x0, y0, u0, v1));
    out.push(quad(x1, y0, u1, v1));
    out.push(quad(x1, y1, u1, v0));
    out.push(quad(x0, y0, u0, v1));
    out.push(quad(x1, y1, u1, v0));
    out.push(quad(x0, y1, u0, v0));
    out
}
/// Build a first-person held block mesh in view space (camera looks down -Z).
/// The block model's quads are scaled, tilted and placed at the lower right of the view.
pub fn build_hand_mesh(geom: &StateGeometry, atlas: &Atlas) -> Vec<Vertex> {
    let mut out = Vec::new();
    let scale = 0.28f32;
    let (sa, ca) = (-35f32.to_radians()).sin_cos();
    let (sb, cb) = (20f32.to_radians()).sin_cos();
    let center = [0.45f32, -0.42, -0.85];
    for q in &geom.quads {
        let cell = atlas.cell(&q.texture);
        let rect = atlas.uv_rect(cell);
        let sh = shade(q.normal);
        let tint = tint_color(q.tint);
        let mut vs = [Vertex { pos: [0.0; 3], uv: [0.0; 2], color: [0.0; 3], light: [1.0, 1.0] }; 4];
        for i in 0..4 {
            let p = q.positions[i];
            let x = (p[0] - 0.5) * scale;
            let y = (p[1] - 0.5) * scale;
            let z = (p[2] - 0.5) * scale;
            let xr = x * ca + z * sa;
            let zr = -x * sa + z * ca;
            let yr = y * cb - zr * sb;
            let zr2 = y * sb + zr * cb;
            let u = q.uvs[i][0].clamp(0.0, 1.0);
            let v = q.uvs[i][1].clamp(0.0, 1.0);
            let au = (rect[0] + 0.5 + u * (rect[2] - 1.0)) / ATLAS_SIZE as f32;
            let av = (rect[1] + 0.5 + v * (rect[3] - 1.0)) / ATLAS_SIZE as f32;
            vs[i] = Vertex {
                pos: [center[0] + xr, center[1] + yr, center[2] + zr2],
                uv: [au, av],
                color: [tint[0] * sh, tint[1] * sh, tint[2] * sh],
                light: [1.0, 1.0],
            };
        }
        for idx in [0usize, 1, 2, 0, 2, 3] { out.push(vs[idx]); }
    }
    out
}

/// Convenience: mesh every chunk currently in the world.
pub fn build_world_mesh(
    world: &World,
    models: &mut BlockModels,
    atlas: &Atlas,
) -> HashMap<(i32, i32), ChunkMesh> {
    let mut cache = HashMap::new();
    let mut out = HashMap::new();
    let coords: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
    for (cx, cz) in coords {
        out.insert((cx, cz), build_chunk_mesh(world, cx, cz, models, atlas, &mut cache));
    }
    out
}

/// Celestial quads (sun and moon) for the sky pass, in camera-relative coordinates.
/// The sun rises at +X at day_time 0 and peeks at +Y at 6000 (noon); the moon is opposite.
pub fn build_sky_mesh(day_time: i64) -> Vec<Vertex> {
    const DIST: f32 = 400.0;
    const HALF: f32 = 28.0;
    let angle = (day_time.rem_euclid(24000) as f32 / 24000.0) * std::f32::consts::TAU;
    let sun = [angle.cos(), angle.sin(), 0.0f32];
    let moon = [-sun[0], -sun[1], -sun[2]];
    let mut out = Vec::with_capacity(12);
    for (dir, u0, u1) in [(sun, 0.0f32, 0.5f32), (moon, 0.5f32, 1.0f32)] {
        let center = [dir[0] * DIST, dir[1] * DIST, dir[2] * DIST];
        let up = if dir[1].abs() > 0.99 { [0.0, 0.0, 1.0f32] } else { [0.0, 1.0, 0.0f32] };
        let r = normalize(cross(dir, up));
        let u = cross(r, dir);
        let mut corner = |sr: f32, su: f32, tu: f32, tv: f32| Vertex {
            pos: [
                center[0] + (r[0] * sr + u[0] * su) * HALF,
                center[1] + (r[1] * sr + u[1] * su) * HALF,
                center[2] + (r[2] * sr + u[2] * su) * HALF,
            ],
            uv: [tu, tv],
            color: [1.0, 1.0, 1.0],
            light: [1.0, 1.0],
        };
        // Corners: (-1,+1) top-left, (+1,+1) top-right, (+1,-1), (-1,-1).
        let a = corner(-1.0, 1.0, u0, 0.0);
        let b = corner(1.0, 1.0, u1, 0.0);
        let c = corner(1.0, -1.0, u1, 1.0);
        let d = corner(-1.0, -1.0, u0, 1.0);
        out.extend_from_slice(&[a, b, c, a, c, d]);
    }
    out
}

/// Build rain (or snow) streak line vertices around the camera eye.
/// Each streak is two vertices (top, bottom); drawn with the weather line pipeline.
pub fn build_weather_mesh(eye: [f32; 3], rain_level: f32, time: f32, snow: bool) -> Vec<Vertex> {
    let level = rain_level.clamp(0.0, 1.0);
    if level <= 0.01 { return Vec::new(); }
    let count = (level * 700.0) as usize;
    let span = 18.0f32;
    let height = 22.0f32;
    let speed = if snow { 2.5f32 } else { 16.0f32 };
    let len = if snow { 0.16f32 } else { 0.55f32 };
    let color = if snow { [0.95f32, 0.97, 1.0] } else { [0.55f32, 0.68, 0.95] };
    let top = eye[1] + 10.0;
    let mut out = Vec::with_capacity(count * 2);
    for i in 0..count {
        let h = splitmix64(i as u64 ^ 0x9E37_79B9_7F4A_7C15);
        let rx = ((h & 0xFFFF) as f32 / 65535.0 - 0.5) * 2.0;
        let rz = (((h >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * 2.0;
        let phase = ((h >> 32) & 0xFFFF) as f32 / 65535.0;
        let x = (eye[0] + rx * span).floor() + 0.5;
        let z = (eye[2] + rz * span).floor() + 0.5;
        let fall = (phase * height + time * speed) % height;
        let y = top - fall;
        out.push(Vertex { pos: [x, y, z], uv: [0.0; 2], color, light: [1.0, 1.0] });
        out.push(Vertex { pos: [x, y - len, z], uv: [0.0; 2], color, light: [1.0, 1.0] });
    }
    out
}

/// Builds the world border curtain as four vertical translucent-red walls around the square
/// centered at (cx, cz) with side length `size`. Sides farther than `view` blocks from the eye
/// along their normal are skipped, and long sides are clipped to eye +/- `view` so the mesh
/// stays small even for the default 60M-block border.
pub fn build_border_mesh(cx: f64, cz: f64, size: f64, eye: [f32; 3], view: f64) -> Vec<Vertex> {
    let half = size * 0.5;
    let color = [0.92, 0.16, 0.16];
    let min_y = -64.0f32;
    let max_y = 320.0f32;
    let ex = eye[0] as f64;
    let ez = eye[2] as f64;
    let mut out = Vec::new();
    let wall_x = |out: &mut Vec<Vertex>, x: f64, z0: f64, z1: f64| {
        let xf = x as f32;
        let (z0, z1) = (z0 as f32, z1 as f32);
        let q = [[xf, min_y, z0], [xf, min_y, z1], [xf, max_y, z1], [xf, min_y, z0], [xf, max_y, z1], [xf, max_y, z0]];
        for p in q { out.push(Vertex { pos: p, uv: [0.0; 2], color, light: [1.0, 1.0] }); }
    };
    let wall_z = |out: &mut Vec<Vertex>, z: f64, x0: f64, x1: f64| {
        let zf = z as f32;
        let (x0, x1) = (x0 as f32, x1 as f32);
        let q = [[x0, min_y, zf], [x1, min_y, zf], [x1, max_y, zf], [x0, min_y, zf], [x1, max_y, zf], [x0, max_y, zf]];
        for p in q { out.push(Vertex { pos: p, uv: [0.0; 2], color, light: [1.0, 1.0] }); }
    };
    // East and west walls (constant X).
    for x in [cx - half, cx + half] {
        if (ex - x).abs() > view { continue; }
        let z0 = (cz - half).max(ez - view);
        let z1 = (cz + half).min(ez + view);
        if z0 < z1 { wall_x(&mut out, x, z0, z1); }
    }
    // South and north walls (constant Z).
    for z in [cz - half, cz + half] {
        if (ez - z).abs() > view { continue; }
        let x0 = (cx - half).max(ex - view);
        let x1 = (cx + half).min(ex + view);
        if x0 < x1 { wall_z(&mut out, z, x0, x1); }
    }
    out
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= 1e-6 { [1.0, 0.0, 0.0] } else { [v[0] / len, v[1] / len, v[2] / len] }
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    #[test]
    fn sky_mesh_has_sun_and_moon_quads_at_noon() {
        let v = build_sky_mesh(6000);
        assert_eq!(v.len(), 12);
        // Sun quad vertices are above the horizon, moon quad below it.
        assert!(v[..6].iter().all(|p| p.pos[1] > 300.0));
        assert!(v[6..].iter().all(|p| p.pos[1] < -300.0));
        assert!(v[..6].iter().all(|p| p.uv[0] <= 0.5));
        assert!(v[6..].iter().all(|p| p.uv[0] >= 0.5));
    }
    #[test]
    fn weather_mesh_scales_with_rain_level_and_stays_near_eye() {
        assert!(build_weather_mesh([0.0, 70.0, 0.0], 0.0, 0.0, false).is_empty());
        let v = build_weather_mesh([0.0, 70.0, 0.0], 1.0, 0.5, false);
        assert_eq!(v.len(), 1400);
        assert!(v.iter().all(|p| p.pos[0].abs() <= 19.0 && p.pos[2].abs() <= 19.0));
        assert!(v.iter().all(|p| p.pos[1] <= 80.5 && p.pos[1] >= 70.0 - 22.0));
        let snow = build_weather_mesh([0.0, 70.0, 0.0], 1.0, 0.5, true);
        assert!(snow.iter().all(|p| p.color[0] > 0.9));
    }
}


/// Tiled cloud layer quad at vanilla cloud height (y = 192), following the camera.
pub fn build_cloud_mesh(eye: [f32; 3], time: f32) -> Vec<Vertex> {
    let r = 3072.0f32;
    let y = 192.0f32;
    let drift = time * 0.002;
    let cx = eye[0];
    let cz = eye[2];
    let corners: [([f32; 3], [f32; 2]); 4] = [
        ([cx - r, y, cz - r], [drift, 0.0]),
        ([cx + r, y, cz - r], [2.0 + drift, 0.0]),
        ([cx + r, y, cz + r], [2.0 + drift, 2.0]),
        ([cx - r, y, cz + r], [drift, 2.0]),
    ];
    let mut out = Vec::with_capacity(6);
    for i in [0usize, 1, 2, 0, 2, 3] {
        let (pos, uv) = corners[i];
        out.push(Vertex { pos, uv, color: [1.0, 1.0, 1.0], light: [1.0, 0.0] });
    }
    out
}

#[cfg(test)]
mod hand_item_tests {
    use super::*;

    #[test]
    fn hand_item_quad_samples_the_requested_atlas_cell() {
        let v = build_hand_item_mesh([1, 2], 64, 128, 32);
        assert_eq!(v.len(), 6);
        // u0 = 1*32/64 = 0.5, u1 = 1.0, v0 = 2*32/128 = 0.5, v1 = 0.75
        assert_eq!(v[0].uv, [0.5, 0.75]);
        assert_eq!(v[2].uv, [1.0, 0.5]);
        assert_eq!(v[5].uv, [0.5, 0.5]);
        assert!(v.iter().all(|vertex| vertex.pos[2] == 0.0 && vertex.light == [1.0, 1.0]));
    }

    #[test]
    fn cloud_layer_follows_camera_and_drifts() {
        let a = build_cloud_mesh([5.0, 80.0, -7.0], 0.0);
        let b = build_cloud_mesh([5.0, 80.0, -7.0], 100.0);
        assert_eq!(a.len(), 6);
        assert!(a.iter().all(|v| v.pos[1] == 192.0 && v.color == [1.0, 1.0, 1.0]));
        assert!(a.iter().any(|v| v.pos[0] == 5.0 - 3072.0 && v.pos[2] == -7.0 - 3072.0));
        assert_ne!(a[0].uv[0], b[0].uv[0]);
    }
}