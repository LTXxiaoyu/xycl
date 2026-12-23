//! Textured humanoid entity models: a small 64x64-cell skin atlas and box models.
use crate::assets::Assets;
use crate::atlas::decode_png;
use crate::mesh::Vertex;
use xycl_game::world::World;
use xycl_game::Entity;
use std::collections::HashMap;

pub const CELL: u32 = 64;
const COLS: u32 = 16;
const ROWS: u32 = 16;

/// Entity kinds with a standard 64x64 humanoid skin layout.
pub fn supported_texture(kind: &str) -> Option<&'static str> {
    match kind {
        "minecraft:player" => Some("entity/player/wide/steve"),
        "minecraft:zombie" => Some("entity/zombie/zombie"),
        "minecraft:zombie_villager" => Some("entity/zombie_villager/zombie_villager"),
        "minecraft:husk" => Some("entity/zombie/husk"),
        "minecraft:drowned" => Some("entity/zombie/drowned"),
        "minecraft:skeleton" => Some("entity/skeleton/skeleton"),
        "minecraft:stray" => Some("entity/skeleton/stray"),
        "minecraft:wither_skeleton" => Some("entity/skeleton/wither_skeleton"),
        "minecraft:bogged" => Some("entity/skeleton/bogged"),
        _ => None,
    }
}

/// Atlas of 64x64 entity skins built from the client jar; one cell per kind.
pub struct EntityAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    cells: HashMap<String, (u32, u32)>,
}

fn fit_skin(width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (CELL * CELL * 4) as usize];
    if width == 0 || height == 0 { return out; }
    for y in 0..CELL {
        for x in 0..CELL {
            let sx = ((x as u64 * width as u64) / CELL as u64) as u32;
            let sy = ((y as u64 * height as u64) / CELL as u64) as u32;
            let si = ((sy * width + sx) * 4) as usize;
            let di = ((y * CELL + x) * 4) as usize;
            if si + 4 <= data.len() {
                out[di..di + 4].copy_from_slice(&data[si..si + 4]);
            }
        }
    }
    out
}

impl EntityAtlas {
    pub fn build(assets: &Assets) -> Self {
        let width = COLS * CELL;
        let height = ROWS * CELL;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut cells = HashMap::new();
        let mut next_cell = 0u32;
        let place = |key: &str, cells: &mut HashMap<String, (u32, u32)>, next: &mut u32| {
            let (cx, cy) = ((*next % COLS) * CELL, (*next / COLS) * CELL);
            *next += 1;
            cells.insert(key.to_string(), (cx, cy));
            (cx, cy)
        };
        let kinds = [
            "minecraft:player", "minecraft:zombie", "minecraft:zombie_villager", "minecraft:husk",
            "minecraft:drowned", "minecraft:skeleton", "minecraft:stray", "minecraft:wither_skeleton",
            "minecraft:bogged",
        ];
        for kind in kinds {
            if let Some(path) = supported_texture(kind) {
                if let Some(bytes) = assets.read(&format!("assets/minecraft/textures/{path}.png")) {
                    if let Some((w, h, rgba)) = decode_png(&bytes) {
                        let (cx, cy) = place(kind, &mut cells, &mut next_cell);
                        let skin = fit_skin(w, h, &rgba);
                        for y in 0..CELL {
                            let dst = (((cy + y) * width + cx) * 4) as usize;
                            let src_row = (y * CELL * 4) as usize;
                            pixels[dst..dst + (CELL * 4) as usize].copy_from_slice(&skin[src_row..src_row + (CELL * 4) as usize]);
                        }
                    }
                }
            }
        }
        // Solid white cell for tinted fallback boxes.
        let (wx, wy) = place("white", &mut cells, &mut next_cell);
        for y in 0..CELL {
            for x in 0..CELL {
                let i = (((wy + y) * width + wx + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        Self { width, height, pixels, cells }
    }

    pub fn has(&self, key: &str) -> bool { self.cells.contains_key(key) }

    /// Convert skin pixel coordinates (0..64) of a kind into atlas UVs.
    pub fn skin_uv(&self, key: &str, u: f32, v: f32) -> [f32; 2] {
        let (cx, cy) = self.cells.get(key).copied().unwrap_or((0, 0));
        [
            (cx as f32 + u.clamp(0.0, CELL as f32)) / self.width as f32,
            (cy as f32 + v.clamp(0.0, CELL as f32)) / self.height as f32,
        ]
    }
}

struct BoxDef {
    x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32,
    ou: f32, ov: f32,
}

fn humanoid_boxes() -> Vec<BoxDef> {
    vec![
        // head 8x8x8 at y 24..32
        BoxDef { x0: -4.0, y0: 24.0, z0: -4.0, x1: 4.0, y1: 32.0, z1: 4.0, ou: 0.0, ov: 0.0 },
        // body 8x12x4 at y 12..24
        BoxDef { x0: -4.0, y0: 12.0, z0: -2.0, x1: 4.0, y1: 24.0, z1: 2.0, ou: 16.0, ov: 16.0 },
        // right arm 4x12x4 at x -8..-4
        BoxDef { x0: -8.0, y0: 12.0, z0: -2.0, x1: -4.0, y1: 24.0, z1: 2.0, ou: 40.0, ov: 16.0 },
        // left arm 4x12x4 at x 4..8
        BoxDef { x0: 4.0, y0: 12.0, z0: -2.0, x1: 8.0, y1: 24.0, z1: 2.0, ou: 32.0, ov: 48.0 },
        // right leg 4x12x4 at x -4..0
        BoxDef { x0: -4.0, y0: 0.0, z0: -2.0, x1: 0.0, y1: 12.0, z1: 2.0, ou: 0.0, ov: 16.0 },
        // left leg 4x12x4 at x 0..4
        BoxDef { x0: 0.0, y0: 0.0, z0: -2.0, x1: 4.0, y1: 12.0, z1: 2.0, ou: 16.0, ov: 48.0 },
    ]
}

fn push_quad(out: &mut Vec<Vertex>, pts: [[f32; 3]; 4], uvs: [[f32; 2]; 4], key: &str, atlas: &EntityAtlas,
             xf: &dyn Fn([f32; 3]) -> [f32; 3], color: [f32; 3], light: [f32; 2]) {
    let to_uv = |uv: [f32; 2]| atlas.skin_uv(key, uv[0], uv[1]);
    for idx in [[0usize, 1, 2], [0, 2, 3]] {
        for &i in &idx {
            out.push(Vertex { pos: xf(pts[i]), uv: to_uv(uvs[i]), color, light });
        }
    }
}

fn push_box(out: &mut Vec<Vertex>, b: &BoxDef, key: &str, atlas: &EntityAtlas,
            xf: &dyn Fn([f32; 3]) -> [f32; 3], color: [f32; 3], light: [f32; 2]) {
    let w = b.x1 - b.x0;
    let h = b.y1 - b.y0;
    let d = b.z1 - b.z0;
    let (x0, x1, y0, y1, z0, z1) = (b.x0, b.x1, b.y0, b.y1, b.z0, b.z1);
    // front (+Z)
    let u = b.ou + d; let v = b.ov + d;
    push_quad(out, [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], [[u, v], [u + w, v], [u + w, v + h], [u, v + h]], key, atlas, xf, color, light);
    // back (-Z)
    let u = b.ou + d + w + d; let v = b.ov + d;
    push_quad(out, [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], [[u, v], [u + w, v], [u + w, v + h], [u, v + h]], key, atlas, xf, color, light);
    // right (-X)
    let u = b.ou; let v = b.ov + d;
    push_quad(out, [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], [[u, v], [u + d, v], [u + d, v + h], [u, v + h]], key, atlas, xf, color, light);
    // left (+X)
    let u = b.ou + d + w; let v = b.ov + d;
    push_quad(out, [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], [[u, v], [u + d, v], [u + d, v + h], [u, v + h]], key, atlas, xf, color, light);
    // top (+Y)
    let u = b.ou + d; let v = b.ov;
    push_quad(out, [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [[u, v], [u, v + d], [u + w, v + d], [u + w, v]], key, atlas, xf, color, light);
    // bottom (-Y)
    let u = b.ou + d + w; let v = b.ov;
    push_quad(out, [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]], [[u, v], [u, v + d], [u + w, v + d], [u + w, v]], key, atlas, xf, color, light);
}

fn world_light(world: &World, pos: [f64; 3]) -> [f32; 2] {
    let (sl, bl) = world.light_at(pos[0].floor() as i32, (pos[1] + 1.0).floor() as i32, pos[2].floor() as i32);
    [sl as f32 / 15.0, bl as f32 / 15.0]
}

fn rot_x_at(p: [f32; 3], pivot: [f32; 3], angle: f32) -> [f32; 3] {
    if angle == 0.0 { return p; }
    let (s, c) = (angle.sin(), angle.cos());
    let (dy, dz) = (p[1] - pivot[1], p[2] - pivot[2]);
    [p[0], pivot[1] + dy * c - dz * s, pivot[2] + dy * s + dz * c]
}

fn rot_y_at(p: [f32; 3], pivot: [f32; 3], angle: f32) -> [f32; 3] {
    if angle == 0.0 { return p; }
    let (s, c) = (angle.sin(), angle.cos());
    let (dx, dz) = (p[0] - pivot[0], p[2] - pivot[2]);
    [pivot[0] + dx * c - dz * s, p[1], pivot[2] + dx * s + dz * c]
}

/// Build vertex data for all tracked entities. Supported humanoid kinds use textured skins,
/// everything else keeps the previous uuid-coloured 0.6x1.8 box. `time` (seconds) drives the
/// walk cycle; horizontal velocity scales the swing amplitude.
pub fn build_entity_mesh(
    entities: &HashMap<i32, Entity>,
    kind_name: &dyn Fn(i32) -> Option<String>,
    atlas: &EntityAtlas,
    world: &World,
    time: f32,
) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(entities.len() * 216);
    for e in entities.values() {
        let kind = kind_name(e.kind);
        let key = kind.as_deref().filter(|k| atlas.has(k) && supported_texture(k).is_some());
        let light = world_light(world, e.pos);
        let (x, y, z) = (e.pos[0] as f32, e.pos[1] as f32, e.pos[2] as f32);
        let yaw = e.yaw.to_radians();
        let (c, s) = (yaw.cos(), yaw.sin());
        if let Some(key) = key {
            let speed = ((e.velocity[0] * e.velocity[0] + e.velocity[2] * e.velocity[2]) as f32).sqrt();
            let amp = (speed * 1.4).min(0.8);
            let swing = (time * 7.0 * speed.max(0.15)).sin() * amp;
            let boxes = humanoid_boxes();
            for (bi, b) in boxes.iter().enumerate() {
                let (pivot, ax, ay) = match bi {
                    0 => ([0.0f32, 24.0, 0.0], e.pitch.to_radians(), (e.head_yaw - e.yaw).to_radians()),
                    2 => ([-6.0, 22.0, 0.0], -swing, 0.0),
                    3 => ([6.0, 22.0, 0.0], swing, 0.0),
                    4 => ([-2.0, 12.0, 0.0], swing, 0.0),
                    5 => ([2.0, 12.0, 0.0], -swing, 0.0),
                    _ => ([0.0, 0.0, 0.0], 0.0, 0.0),
                };
                let rot = |p: [f32; 3]| -> [f32; 3] {
                    let mut q = rot_x_at(p, pivot, ax);
                    q = rot_y_at(q, pivot, ay);
                    let px = q[0] / 16.0;
                    let py = q[1] / 16.0;
                    let pz = q[2] / 16.0;
                    [x + px * c - pz * s, y + py, z + px * s + pz * c]
                };
                push_box(&mut out, b, key, atlas, &rot, [1.0, 1.0, 1.0], light);
            }
        } else {
            let h = (e.uuid[0] as u32) << 16 | (e.uuid[1] as u32) << 8 | e.uuid[2] as u32;
            let color = [0.35 + ((h >> 16) & 0xFF) as f32 / 255.0 * 0.6, 0.35 + ((h >> 8) & 0xFF) as f32 / 255.0 * 0.6, 0.35 + (h & 0xFF) as f32 / 255.0 * 0.6];
            let b = BoxDef { x0: -4.8, y0: 0.0, z0: -4.8, x1: 4.8, y1: 28.8, z1: 4.8, ou: 0.0, ov: 0.0 };
            let rot = |p: [f32; 3]| -> [f32; 3] { [x + p[0] / 16.0, y + p[1] / 16.0, z + p[2] / 16.0] };
            // white cell: a 16x16 uv block centered in the cell (all white)
            push_box_white(&mut out, &b, atlas, &rot, color, light);
        }
    }
    out
}

fn push_box_white(out: &mut Vec<Vertex>, b: &BoxDef, atlas: &EntityAtlas,
                  xf: &dyn Fn([f32; 3]) -> [f32; 3], color: [f32; 3], light: [f32; 2]) {
    let uv = atlas.skin_uv("white", 32.0, 32.0);
    let (x0, x1, y0, y1, z0, z1) = (b.x0, b.x1, b.y0, b.y1, b.z0, b.z1);
    let faces: [[[f32; 3]; 4]; 6] = [
        [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
        [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
        [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
        [[x0, y0, z1], [x0, y1, z1], [x1, y1, z1], [x1, y0, z1]],
        [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]],
        [[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]],
    ];
    for f in faces.iter() {
        for idx in [[0usize, 1, 2], [0, 2, 3]] {
            for &i in &idx {
                out.push(Vertex { pos: xf(f[i]), uv, color, light });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanoid_skin_atlas_layout() {
        // Head top region (8..16, 0..8) and face (8..16, 8..16) exist within the 64x64 skin.
        let kind = "minecraft:zombie";
        assert!(supported_texture(kind).is_some());
        assert!(supported_texture("minecraft:pig").is_none());
        let atlas = EntityAtlas {
            width: 64, height: 64, pixels: vec![0; 64 * 64 * 4],
            cells: [("minecraft:zombie".to_string(), (0, 0)), ("white".to_string(), (0, 0))].into_iter().collect(),
        };
        let a = atlas.skin_uv(kind, 8.0, 0.0);
        let b = atlas.skin_uv(kind, 16.0, 8.0);
        assert!((a[0] - 8.0 / 64.0).abs() < 1e-6 && (a[1] - 0.0).abs() < 1e-6);
        assert!((b[0] - 16.0 / 64.0).abs() < 1e-6 && (b[1] - 8.0 / 64.0).abs() < 1e-6);
    }
}
