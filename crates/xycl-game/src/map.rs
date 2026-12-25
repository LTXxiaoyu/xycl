//! ClientboundMapItemDataPacket (26.4): filled map colors, scale, lock state and decorations.
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::read_component;

/// Side length of a filled map in pixels.
pub const MAP_SIZE: usize = 128;
const MAP_PIXELS: usize = MAP_SIZE * MAP_SIZE;
const MAX_DECORATIONS: i32 = 4096;

/// One decoration marker on a filled map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapDecoration {
    /// Holder id in the map_decoration_type registry.
    pub type_id: i32,
    /// Pixel position, signed (values outside the map are not drawn).
    pub x: i8,
    pub y: i8,
    /// Rotation byte as sent by the server (low nibble).
    pub rotation: i8,
    /// Optional display name component.
    pub name: Option<String>,
}

/// A rectangle of packed map colors (`(base_color << 2) | shade`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapColorPatch {
    pub start_x: u8,
    pub start_y: u8,
    pub width: u8,
    pub height: u8,
    /// Row-major, `x + y * width`.
    pub colors: Vec<u8>,
}

/// Decoded ClientboundMapItemDataPacket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapItemData {
    pub map_id: i32,
    pub scale: i8,
    pub locked: bool,
    /// `Some` replaces the tracked decorations; `None` leaves them unchanged.
    pub decorations: Option<Vec<MapDecoration>>,
    /// `None` means the packet carried no color patch.
    pub color_patch: Option<MapColorPatch>,
}

/// Decode ClientboundMapItemDataPacket: map id, scale, locked, optional decorations
/// and the MapPatch stream codec (a width byte of 0 means no patch).
pub fn decode_map_item_data(r: &mut Reader<'_>) -> Result<MapItemData> {
    let map_id = r.read_varint()?;
    let scale = r.read_u8()? as i8;
    let locked = r.read_bool()?;
    let decorations = if r.read_bool()? {
        let count = r.read_varint()?;
        if !(0..=MAX_DECORATIONS).contains(&count) {
            return Err(Error::Protocol(format!("bad map decoration count {count}")));
        }
        let mut out = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let type_id = r.read_varint()?;
            let x = r.read_u8()? as i8;
            let y = r.read_u8()? as i8;
            let rotation = (r.read_u8()? & 0x0f) as i8;
            let name = if r.read_bool()? { Some(read_component(r)?) } else { None };
            out.push(MapDecoration { type_id, x, y, rotation, name });
        }
        Some(out)
    } else {
        None
    };
    let width = r.read_u8()?;
    let color_patch = if width == 0 {
        None
    } else {
        let height = r.read_u8()?;
        if height == 0 { return Err(Error::Protocol("map patch height 0".into())); }
        let start_x = r.read_u8()?;
        let start_y = r.read_u8()?;
        let expected = width as usize * height as usize;
        let colors = r.read_byte_array(expected)?;
        if colors.len() != expected {
            return Err(Error::Protocol(format!("map patch has {} colors, expected {expected}", colors.len())));
        }
        Some(MapColorPatch { start_x, start_y, width, height, colors })
    };
    Ok(MapItemData { map_id, scale, locked, decorations, color_patch })
}

/// Client-side tracked state of one filled map.
#[derive(Clone, Debug)]
pub struct TrackedMap {
    pub scale: i8,
    pub locked: bool,
    pub decorations: Vec<MapDecoration>,
    /// Packed colors, row-major, `x + y * MAP_SIZE`.
    pub colors: Vec<u8>,
}

impl Default for TrackedMap {
    fn default() -> Self {
        Self { scale: 0, locked: false, decorations: Vec::new(), colors: vec![0; MAP_PIXELS] }
    }
}

impl TrackedMap {
    /// Apply an update packet: scale and lock always refresh, decorations are replaced only
    /// when the packet carried them, and patch pixels outside the map are ignored.
    pub fn apply(&mut self, data: &MapItemData) {
        self.scale = data.scale;
        self.locked = data.locked;
        if let Some(decorations) = &data.decorations { self.decorations = decorations.clone(); }
        if self.colors.len() != MAP_PIXELS { self.colors = vec![0; MAP_PIXELS]; }
        if let Some(patch) = &data.color_patch {
            let width = patch.width as usize;
            let height = patch.height as usize;
            for row in 0..height {
                let y = patch.start_y as usize + row;
                if y >= MAP_SIZE { continue; }
                for col in 0..width {
                    let x = patch.start_x as usize + col;
                    if x >= MAP_SIZE { continue; }
                    let value = patch.colors[row * width + col];
                    self.colors[y * MAP_SIZE + x] = value;
                }
            }
        }
    }

    /// Packed color at (x, y), if in range.
    pub fn color_at(&self, x: usize, y: usize) -> Option<u8> {
        if x >= MAP_SIZE || y >= MAP_SIZE { return None; }
        self.colors.get(y * MAP_SIZE + x).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn decoration_packet() -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(7);
        w.u8(2);
        w.bool(true);
        w.bool(true);
        w.varint(2);
        // decoration 1: holder id 3, x=4, y=-2, rotation 0x10 -> 0, name present
        w.varint(3); w.u8(4); w.u8((-2i8) as u8); w.u8(0x10);
        w.bool(true); w.u8(8); w.u16(6); w.bytes(b"Player");
        // decoration 2: holder id 1, no name
        w.varint(1); w.u8(120); w.u8(127); w.u8(3); w.bool(false);
        // color patch: width 2, height 2, start (127,127), 4 colors
        w.u8(2); w.u8(2); w.u8(127); w.u8(127);
        w.varint(4); w.bytes(&[1, 2, 3, 4]);
        w.into_vec()
    }

    #[test]
    fn decode_map_item_data_with_decorations_and_patch() {
        let bytes = decoration_packet();
        let mut r = Reader::new(&bytes);
        let data = decode_map_item_data(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(data.map_id, 7);
        assert_eq!(data.scale, 2);
        assert!(data.locked);
        let decorations = data.decorations.as_ref().unwrap();
        assert_eq!(decorations.len(), 2);
        assert_eq!(decorations[0], MapDecoration { type_id: 3, x: 4, y: -2, rotation: 0, name: Some("Player".into()) });
        assert_eq!(decorations[1], MapDecoration { type_id: 1, x: 120, y: 127, rotation: 3, name: None });
        let patch = data.color_patch.as_ref().unwrap();
        assert_eq!((patch.start_x, patch.start_y, patch.width, patch.height), (127, 127, 2, 2));
        assert_eq!(patch.colors, vec![1, 2, 3, 4]);
    }

    #[test]
    fn apply_map_patch_clips_to_map_and_replaces_decorations() {
        let bytes = decoration_packet();
        let data = decode_map_item_data(&mut Reader::new(&bytes)).unwrap();
        let mut map = TrackedMap::default();
        map.apply(&data);
        assert_eq!(map.scale, 2);
        assert!(map.locked);
        assert_eq!(map.decorations.len(), 2);
        // Only the top-left pixel (127, 127) falls inside the 128x128 map.
        assert_eq!(map.color_at(127, 127), Some(1));
        // The other three patch pixels land outside the map and are clipped, not wrapped.
        assert_eq!(map.color_at(0, 0), Some(0));
        assert_eq!(map.color_at(0, 127), Some(0));
        assert_eq!(map.color_at(127, 0), Some(0));
        assert_eq!(map.color_at(128, 0), None);
    }

    #[test]
    fn apply_without_decorations_keeps_existing_markers() {
        let first = decode_map_item_data(&mut Reader::new(&decoration_packet())).unwrap();
        let mut map = TrackedMap::default();
        map.apply(&first);
        let mut w = Writer::new();
        w.varint(7); w.u8(3); w.bool(false); w.bool(false); w.u8(0);
        let update = decode_map_item_data(&mut Reader::new(&w.into_vec())).unwrap();
        assert!(update.decorations.is_none());
        assert!(update.color_patch.is_none());
        map.apply(&update);
        assert_eq!(map.scale, 3);
        assert!(!map.locked);
        assert_eq!(map.decorations.len(), 2);
        assert_eq!(map.color_at(127, 127), Some(1));
    }

    #[test]
    fn reject_bad_map_packets() {
        // too many decorations
        let mut w = Writer::new();
        w.varint(1); w.u8(0); w.bool(false); w.bool(true); w.varint(MAX_DECORATIONS + 1);
        assert!(decode_map_item_data(&mut Reader::new(&w.into_vec())).is_err());
        // zero-height patch
        let mut w = Writer::new();
        w.varint(1); w.u8(0); w.bool(false); w.bool(false); w.u8(4); w.u8(0);
        assert!(decode_map_item_data(&mut Reader::new(&w.into_vec())).is_err());
        // truncated color bytes
        let mut w = Writer::new();
        w.varint(1); w.u8(0); w.bool(false); w.bool(false); w.u8(2); w.u8(2); w.u8(0); w.u8(0); w.varint(4); w.bytes(&[1, 2]);
        assert!(decode_map_item_data(&mut Reader::new(&w.into_vec())).is_err());
        // color array longer than width*height
        let mut w = Writer::new();
        w.varint(1); w.u8(0); w.bool(false); w.bool(false); w.u8(1); w.u8(1); w.u8(0); w.u8(0); w.varint(2); w.bytes(&[1, 2]);
        assert!(decode_map_item_data(&mut Reader::new(&w.into_vec())).is_err());
    }
}
