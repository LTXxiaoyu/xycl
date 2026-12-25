//! Texture atlas built from the official client jar PNG textures.
use crate::assets::{normalize_id, split_id, Assets};
use std::collections::HashMap;
use std::io::Cursor;

pub const ATLAS_SIZE: u32 = 2048;
pub const CELL: u32 = 32;
pub const GRID: u32 = ATLAS_SIZE / CELL;
pub const TILE: u32 = 16;

/// One `.png.mcmeta`-animated texture placed in a single atlas cell.
pub struct AnimatedTile {
    pub cell: u16,
    /// 16x16 RGBA tiles for each animation frame, in playback order.
    pub frames: Vec<Vec<u8>>,
    /// Ticks this frame stays on screen (JSON `time`/`frametime`).
    pub times: Vec<u32>,
    pub total_ticks: u32,
}

impl AnimatedTile {
    /// Frame displayed at `tick` (in game ticks); wraps around the animation loop.
    pub fn frame_at(&self, tick: u32) -> usize {
        if self.frames.is_empty() || self.total_ticks == 0 {
            return 0;
        }
        let mut t = tick % self.total_ticks;
        for (i, time) in self.times.iter().enumerate() {
            if t < *time {
                return i;
            }
            t -= *time;
        }
        self.frames.len() - 1
    }
}

pub struct Atlas {
    pub pixels: Vec<u8>,
    /// Every animated texture in the atlas (water, lava, fire, portal, ...).
    pub animations: Vec<AnimatedTile>,
    cells: HashMap<String, u16>,
    missing: u16,
}

impl Atlas {
    pub fn build(assets: &Assets) -> Self {
        let mut keys: Vec<String> = Vec::new();
        for name in assets.names() {
            let Some(rest) = name.strip_prefix("assets/") else { continue };
            let Some((ns, rest2)) = rest.split_once("/textures/") else { continue };
            let Some(path) = rest2.strip_suffix(".png") else { continue };
            keys.push(format!("{ns}:{path}"));
        }
        keys.sort();
        keys.dedup();

        let mut atlas = Atlas {
            pixels: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            animations: Vec::new(),
            cells: HashMap::new(),
            missing: 0,
        };
        atlas.put_cell(0, &missing_texture());
        let mut next: u32 = 1;
        for key in &keys {
            if next >= GRID * GRID {
                break;
            }
            let (ns, path) = split_id(key);
            let file = format!("assets/{ns}/textures/{path}.png");
            let Some(bytes) = assets.read(&file) else { continue };
            let Some((w, h, rgba)) = decode_png(&bytes) else { continue };
            let tile = tile_16(&rgba, w, h);
            atlas.put_cell(next, &tile);
            atlas.cells.insert(key.clone(), next as u16);
            let meta_file = format!("assets/{ns}/textures/{path}.png.mcmeta");
            if let Some(anim) = assets.read(&meta_file).and_then(|b| parse_animation(&b, w, h, &rgba)) {
                if anim.frames.len() > 1 {
                    atlas.animations.push(AnimatedTile { cell: next as u16, ..anim });
                }
            }
            next += 1;
        }
        atlas
    }

    fn put_cell(&mut self, cell: u32, tile: &[u8]) {
        let col = cell % GRID;
        let row = cell / GRID;
        let x0 = (col * CELL) as usize;
        let y0 = (row * CELL) as usize;
        for ty in 0..16usize {
            for tx in 0..16usize {
                let si = (ty * 16 + tx) * 4;
                let rgba = &tile[si..si + 4];
                if rgba[3] == 0 {
                    continue;
                }
                for dy in 0..2usize {
                    for dx in 0..2usize {
                        let px = x0 + tx * 2 + dx;
                        let py = y0 + ty * 2 + dy;
                        let di = (py * ATLAS_SIZE as usize + px) * 4;
                        self.pixels[di..di + 4].copy_from_slice(rgba);
                    }
                }
            }
        }
    }

    pub fn cell(&self, texture: &str) -> u16 {
        *self.cells.get(&normalize_id(texture)).unwrap_or(&self.missing)
    }

    /// Pixel rect [x0, y0, w, h] of an atlas cell.
    pub fn uv_rect(&self, cell: u16) -> [f32; 4] {
        let c = cell as u32;
        let col = (c % GRID) as f32;
        let row = (c / GRID) as f32;
        [col * CELL as f32, row * CELL as f32, CELL as f32, CELL as f32]
    }

    pub fn texture_count(&self) -> usize {
        self.cells.len()
    }
}

pub fn missing_texture() -> Vec<u8> {
    let mut out = vec![0u8; 16 * 16 * 4];
    for y in 0..16usize {
        for x in 0..16usize {
            let magenta = ((x / 4) + (y / 4)) % 2 == 0;
            let di = (y * 16 + x) * 4;
            if magenta {
                out[di] = 248;
                out[di + 1] = 0;
                out[di + 2] = 248;
                out[di + 3] = 255;
            } else {
                out[di + 3] = 255;
            }
        }
    }
    out
}

/// Expand a 16x16 RGBA tile (2x nearest) into a 32x32 atlas cell pixel block.
pub fn cell_pixels(tile16: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (CELL * CELL * 4) as usize];
    for ty in 0..16usize {
        for tx in 0..16usize {
            let si = (ty * 16 + tx) * 4;
            if si + 4 > tile16.len() {
                continue;
            }
            let rgba = &tile16[si..si + 4];
            if rgba[3] == 0 {
                continue;
            }
            for dy in 0..2usize {
                for dx in 0..2usize {
                    let px = tx * 2 + dx;
                    let py = ty * 2 + dy;
                    let di = (py * CELL as usize + px) * 4;
                    out[di..di + 4].copy_from_slice(rgba);
                }
            }
        }
    }
    out
}

/// Parse a `.png.mcmeta` file into animation frames. Frames are stacked vertically in the PNG
/// (each `width` pixels tall); `frames`/`frametime` follow the Minecraft animation format.
fn parse_animation(meta: &[u8], w: u32, h: u32, rgba: &[u8]) -> Option<AnimatedTile> {
    let json: serde_json::Value = serde_json::from_slice(meta).ok()?;
    let anim = json.get("animation")?;
    if w == 0 || h < w || h % w != 0 {
        return None;
    }
    let frame_count = (h / w) as usize;
    let default_time = anim.get("frametime").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as u32;
    let mut specs: Vec<(usize, u32)> = Vec::new();
    if let Some(list) = anim.get("frames").and_then(|v| v.as_array()) {
        for item in list {
            match item {
                serde_json::Value::Number(n) => {
                    specs.push((n.as_u64().unwrap_or(0) as usize, default_time));
                }
                serde_json::Value::Object(o) => {
                    let idx = o.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let t = o.get("time").and_then(|v| v.as_u64()).unwrap_or(default_time as u64).max(1) as u32;
                    specs.push((idx, t));
                }
                _ => {}
            }
        }
    } else {
        for f in 0..frame_count {
            specs.push((f, default_time));
        }
    }
    specs.retain(|(idx, _)| *idx < frame_count);
    if specs.is_empty() {
        return None;
    }
    let frame_bytes = (w * w * 4) as usize;
    let mut frames = Vec::with_capacity(specs.len());
    let mut times = Vec::with_capacity(specs.len());
    for (idx, time) in specs {
        let start = idx * frame_bytes;
        let frame = rgba.get(start..start + frame_bytes)?;
        frames.push(tile_16(frame, w, w));
        times.push(time);
    }
    let total_ticks = times.iter().sum();
    Some(AnimatedTile { cell: 0, frames, times, total_ticks })
}

pub fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width;
    let h = info.height;
    let n = (w as usize) * (h as usize);
    let src = &buf[..info.buffer_size()];
    let mut out = vec![0u8; n * 4];
    match info.color_type {
        png::ColorType::Rgba => {
            if src.len() < n * 4 {
                return None;
            }
            out.copy_from_slice(&src[..n * 4]);
        }
        png::ColorType::Rgb => {
            if src.len() < n * 3 {
                return None;
            }
            for i in 0..n {
                out[i * 4] = src[i * 3];
                out[i * 4 + 1] = src[i * 3 + 1];
                out[i * 4 + 2] = src[i * 3 + 2];
                out[i * 4 + 3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if src.len() < n * 2 {
                return None;
            }
            for i in 0..n {
                let g = src[i * 2];
                out[i * 4] = g;
                out[i * 4 + 1] = g;
                out[i * 4 + 2] = g;
                out[i * 4 + 3] = src[i * 2 + 1];
            }
        }
        png::ColorType::Grayscale => {
            if src.len() < n {
                return None;
            }
            for i in 0..n {
                let g = src[i];
                out[i * 4] = g;
                out[i * 4 + 1] = g;
                out[i * 4 + 2] = g;
                out[i * 4 + 3] = 255;
            }
        }
        png::ColorType::Indexed => return None,
    }
    Some((w, h, out))
}

/// Nearest-sample the first animation frame into a 16x16 RGBA tile.
pub fn tile_16(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    if w == 0 || h == 0 {
        return missing_texture();
    }
    let fw = w;
    let fh = if h % w == 0 { w } else { h };
    let mut out = vec![0u8; 16 * 16 * 4];
    for y in 0..16u32 {
        for x in 0..16u32 {
            let sx = ((x * fw) / 16).min(fw - 1);
            let sy = ((y * fh) / 16).min(fh - 1);
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((y * 16 + x) * 4) as usize;
            if si + 4 <= rgba.len() {
                out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stacked_rgba(frames: &[[u8; 4]]) -> Vec<u8> {
        let mut out = Vec::new();
        for f in frames {
            for _ in 0..256 {
                out.extend_from_slice(f);
            }
        }
        out
    }

    #[test]
    fn mcmeta_frametime_drives_frame_selection() {
        let rgba = stacked_rgba(&[[255, 0, 0, 255], [0, 0, 255, 255]]);
        let anim = parse_animation(br#"{"animation":{"frametime":2}}"#, 16, 32, &rgba).expect("animation");
        assert_eq!(anim.frames.len(), 2);
        assert_eq!(anim.total_ticks, 4);
        assert_eq!(anim.frame_at(0), 0);
        assert_eq!(anim.frame_at(1), 0);
        assert_eq!(anim.frame_at(2), 1);
        assert_eq!(anim.frame_at(4), 0);
        assert_eq!(&anim.frames[0][..4], &[255, 0, 0, 255]);
        assert_eq!(&anim.frames[1][..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn mcmeta_explicit_frames_override_order_and_time() {
        let rgba = stacked_rgba(&[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]]);
        let meta = br#"{"animation":{"frametime":5,"frames":[{"index":2,"time":3},1]}}"#;
        let anim = parse_animation(meta, 16, 48, &rgba).expect("animation");
        assert_eq!(anim.frames.len(), 2);
        assert_eq!(anim.times, vec![3, 5]);
        assert_eq!(anim.frame_at(2), 0);
        assert_eq!(anim.frame_at(3), 1);
        assert_eq!(&anim.frames[0][..4], &[0, 0, 255, 255]);
        assert_eq!(&anim.frames[1][..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn cell_pixels_upscales_2x_nearest() {
        let mut tile = vec![0u8; 16 * 16 * 4];
        for i in 0..256 { tile[i * 4 + 3] = 255; }
        tile[0] = 200;
        let px = cell_pixels(&tile);
        assert_eq!(px.len(), 32 * 32 * 4);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(px[(dy * 32 + dx) * 4], 200);
        }
        assert_eq!(px[(2 * 4)], 0);
    }
}