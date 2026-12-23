//! Item icon atlas: 16x16 item textures scaled 2x into 32x32 cells and packed into one
//! PNG plus a JSON index mapping item ids to cell positions (consumed by the iOS HUD).
use crate::assets::{split_id, Assets};
use crate::atlas::decode_png;
use std::collections::HashMap;
use std::io::Cursor;
use xycl_game::builtin::ITEM_NAMES;

pub const ICON_CELL: u32 = 32;
const ICON_SRC: u32 = 16;
const COLS: u32 = 64;

pub struct IconAtlas {
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub cell: u32,
    pub pixels: Vec<u8>,
    /// item id -> [column, row] cell coordinates
    pub cells: HashMap<String, [u32; 2]>,
    /// Number of items that resolved to a non-empty texture.
    pub loaded: usize,
}

fn resolve_texture_ref(value: &str, textures: &HashMap<String, String>, depth: u32) -> Option<String> {
    if depth > 16 { return None; }
    if let Some(name) = value.strip_prefix('#') {
        let next = textures.get(name)?;
        return resolve_texture_ref(next, textures, depth + 1);
    }
    let (ns, path) = split_id(value);
    Some(format!("{ns}:{path}"))
}

/// Resolve a model id (e.g. `minecraft:item/stone`) to a texture id by following parents.
fn model_texture(assets: &Assets, model_id: &str) -> Option<String> {
    let mut textures: HashMap<String, String> = HashMap::new();
    let mut current = Some(model_id.to_string());
    let mut depth = 0;
    while let Some(id) = current.take() {
        if depth > 16 { break; }
        depth += 1;
        let (ns, path) = split_id(&id);
        let text = assets.read_text(&format!("assets/{ns}/models/{path}.json"))?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        if let Some(obj) = json.get("textures").and_then(|t| t.as_object()) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    textures.entry(k.clone()).or_insert_with(|| s.to_string());
                }
            }
        }
        current = json.get("parent").and_then(|p| p.as_str()).map(|s| s.to_string());
    }
    let pick = textures.get("layer0").or_else(|| textures.get("all")).or_else(|| {
        // Prefer the first non-particle texture.
        textures.iter().find(|(k, _)| k.as_str() != "particle").map(|(_, v)| v)
    })?;
    let tex = resolve_texture_ref(pick, &textures, 0)?;
    Some(tex)
}

/// Look up the item model in the 26.4 `items/<name>.json` definition and extract a model id.
fn item_model_id(assets: &Assets, path: &str) -> Option<String> {
    let text = assets.read_text(&format!("assets/minecraft/items/{path}.json"))?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    fn find_model(v: &serde_json::Value, depth: usize) -> Option<String> {
        if depth > 8 { return None; }
        match v {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::String(m)) = map.get("model") {
                    if m.contains('/') { return Some(m.clone()); }
                }
                for (_, child) in map {
                    if let Some(found) = find_model(child, depth + 1) { return Some(found); }
                }
                None
            }
            serde_json::Value::Array(items) => items.iter().find_map(|c| find_model(c, depth + 1)),
            _ => None,
        }
    }
    find_model(&json, 0)
}

fn texture_png(assets: &Assets, tex_id: &str) -> Option<(u32, u32, Vec<u8>)> {
    let (ns, path) = split_id(tex_id);
    let bytes = assets.read(&format!("assets/{ns}/textures/{path}.png"))?;
    decode_png(&bytes)
}

fn scale_icon(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (ICON_CELL * ICON_CELL * 4) as usize];
    if w == 0 || h == 0 { return out; }
    let side = w.min(h);
    for y in 0..ICON_CELL {
        for x in 0..ICON_CELL {
            let sx = ((x * ICON_SRC / ICON_CELL) as u64 * w as u64 / ICON_SRC as u64) as u32;
            let sy = ((y * ICON_SRC / ICON_CELL) as u64 * h as u64 / ICON_SRC as u64) as u32;
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((y * ICON_CELL + x) * 4) as usize;
            if si + 4 <= rgba.len() && sx < side && sy < h {
                out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
            }
        }
    }
    out
}

impl IconAtlas {
    pub fn build(assets: &Assets) -> Self {
        let columns = COLS;
        let rows = (ITEM_NAMES.len() as u32 + COLS - 1) / COLS;
        let (width, height) = (columns * ICON_CELL, rows * ICON_CELL);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut cells = HashMap::new();
        let mut loaded = 0usize;
        for (i, name) in ITEM_NAMES.iter().enumerate() {
            let col = i as u32 % columns;
            let row = i as u32 / columns;
            cells.insert(name.to_string(), [col, row]);
            let (_, path) = split_id(name);
            let mut icon: Option<(u32, u32, Vec<u8>)> = None;
            for candidate in [format!("minecraft:item/{path}"), format!("minecraft:block/{path}")] {
                if let Some(tex) = texture_png(assets, &candidate) { icon = Some(tex); break; }
            }
            if icon.is_none() {
                if let Some(model_id) = item_model_id(assets, path).or_else(|| Some(format!("minecraft:item/{path}"))) {
                    if let Some(tex_id) = model_texture(assets, &model_id) {
                        icon = texture_png(assets, &tex_id);
                    }
                }
            }
            if let Some((w, h, rgba)) = icon {
                loaded += 1;
                let scaled = scale_icon(w, h, &rgba);
                for y in 0..ICON_CELL {
                    let dst = (((row * ICON_CELL + y) * width + col * ICON_CELL) * 4) as usize;
                    let src = (y * ICON_CELL * 4) as usize;
                    pixels[dst..dst + (ICON_CELL * 4) as usize].copy_from_slice(&scaled[src..src + (ICON_CELL * 4) as usize]);
                }
            }
        }
        Self { width, height, columns, cell: ICON_CELL, pixels, cells, loaded }
    }

    pub fn icon_count(&self) -> usize { self.cells.len() }

    pub fn index_json(&self) -> String {
        let items: serde_json::Map<String, serde_json::Value> = self.cells.iter()
            .map(|(k, v)| (k.clone(), serde_json::json!([v[0] * ICON_CELL, v[1] * ICON_CELL])))
            .collect();
        serde_json::json!({
            "cell": ICON_CELL,
            "width": self.width,
            "height": self.height,
            "items": items,
        })
        .to_string()
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(Cursor::new(&mut bytes), self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&self.pixels).map_err(|e| e.to_string())?;
        }
        Ok(bytes)
    }

    /// Write `xycl_item_icons.png` and `xycl_item_icons.json` into `dir`.
    pub fn write_all(&self, dir: &str) -> Result<(), String> {
        std::fs::write(std::path::Path::new(dir).join("xycl_item_icons.png"), self.encode_png()?).map_err(|e| e.to_string())?;
        std::fs::write(std::path::Path::new(dir).join("xycl_item_icons.json"), self.index_json()).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn resolves_texture_refs_and_cycles() {
        let mut t = HashMap::new();
        t.insert("all".to_string(), "block/stone".to_string());
        t.insert("layer0".to_string(), "#all".to_string());
        assert_eq!(resolve_texture_ref("#layer0", &t, 0), Some("minecraft:block/stone".to_string()));
        t.insert("loop".to_string(), "#loop".to_string());
        assert_eq!(resolve_texture_ref("#loop", &t, 0), None);
    }

    #[test]
    fn scales_icon_into_cell() {
        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255];
        let icon = scale_icon(2, 2, &rgba);
        assert_eq!(icon.len(), 32 * 32 * 4);
        assert_eq!(&icon[0..4], &[255, 0, 0, 255]);
    }
}
