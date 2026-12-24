//! Anvil (Java Edition) save reader used by the single-player world importer.
//!
//! Reads `level.dat` and `region/*.mca` files into plain Rust structures that the
//! engine converts into XYCL world chunks. Only block states are read; entities and
//! block entity payloads are ignored.

use crate::error::{Error, Result};
use crate::io::Reader;
use flate2::read::{GzDecoder, ZlibDecoder};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// A named binary tag value.
#[derive(Debug, Clone)]
pub enum Tag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn get(&self, name: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(entries) => entries.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_i32(&self) -> Option<i32> {
        match self { Tag::Byte(v) => Some(*v as i32), Tag::Short(v) => Some(*v as i32), Tag::Int(v) => Some(*v), _ => None }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self { Tag::Byte(v) => Some(*v as i64), Tag::Short(v) => Some(*v as i64), Tag::Int(v) => Some(*v as i64), Tag::Long(v) => Some(*v), _ => None }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self { Tag::String(s) => Some(s.as_str()), _ => None }
    }
    pub fn as_list(&self) -> Option<&[Tag]> {
        match self { Tag::List(v) => Some(v.as_slice()), _ => None }
    }
    pub fn as_longs(&self) -> Option<&[i64]> {
        match self { Tag::LongArray(v) => Some(v.as_slice()), _ => None }
    }
}

fn read_tag_name(r: &mut Reader<'_>) -> Result<String> {
    let len = r.read_u16()? as usize;
    let bytes = r.read_bytes(len)?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

fn read_payload(r: &mut Reader<'_>, tag: u8, depth: u32) -> Result<Tag> {
    if depth > 512 { return Err(Error::Protocol("nbt too deep".into())); }
    Ok(match tag {
        0 => Tag::End,
        1 => Tag::Byte(r.read_u8()? as i8),
        2 => Tag::Short(r.read_i16()?),
        3 => Tag::Int(r.read_i32()?),
        4 => Tag::Long(r.read_i64()?),
        5 => Tag::Float(r.read_f32()?),
        6 => Tag::Double(r.read_f64()?),
        7 => { let n = r.read_i32()?; if n < 0 || n > 64 * 1024 * 1024 { return Err(Error::Protocol(format!("bad nbt byte array {n}"))); } Tag::ByteArray(r.read_bytes(n as usize)?.to_vec()) }
        8 => { let len = r.read_u16()? as usize; Tag::String(String::from_utf8_lossy(r.read_bytes(len)?).into_owned()) }
        9 => {
            let elem = r.read_u8()?;
            let n = r.read_i32()?;
            if n < 0 || n > 4_000_000 { return Err(Error::Protocol(format!("bad nbt list length {n}"))); }
            let mut out = Vec::with_capacity(n.min(1 << 20) as usize);
            for _ in 0..n { out.push(read_payload(r, elem, depth + 1)?); }
            Tag::List(out)
        }
        10 => {
            let mut entries = Vec::new();
            loop {
                let t = r.read_u8()?;
                if t == 0 { break; }
                let name = read_tag_name(r)?;
                let value = read_payload(r, t, depth + 1)?;
                entries.push((name, value));
            }
            Tag::Compound(entries)
        }
        11 => { let n = r.read_i32()?; if n < 0 || n > 16_000_000 { return Err(Error::Protocol(format!("bad nbt int array {n}"))); } let mut out = Vec::with_capacity(n as usize); for _ in 0..n { out.push(r.read_i32()?); } Tag::IntArray(out) }
        12 => { let n = r.read_i32()?; if n < 0 || n > 16_000_000 { return Err(Error::Protocol(format!("bad nbt long array {n}"))); } let mut out = Vec::with_capacity(n as usize); for _ in 0..n { out.push(r.read_i64()?); } Tag::LongArray(out) }
        other => return Err(Error::Protocol(format!("unknown nbt tag {other}"))),
    })
}

/// Parse a named root tag (id + name + payload) from uncompressed NBT bytes.
pub fn parse_root(bytes: &[u8]) -> Result<Tag> {
    let mut r = Reader::new(bytes);
    let t = r.read_u8()?;
    if t != 10 { return Err(Error::Protocol(format!("nbt root is not a compound (tag {t})"))); }
    let _name = read_tag_name(&mut r)?;
    read_payload(&mut r, 10, 0)
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(data).read_to_end(&mut out).map_err(|e| Error::Io(e))?;
    Ok(out)
}

fn unzlib(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    ZlibDecoder::new(data).read_to_end(&mut out).map_err(|e| Error::Io(e))?;
    Ok(out)
}

/// One block state from a Java palette entry.
#[derive(Debug, Clone)]
pub struct JavaBlock {
    pub name: String,
    pub props: Vec<(String, String)>,
}

/// One 16x16x16 section in a Java chunk.
#[derive(Debug, Clone)]
pub struct JavaSection {
    /// Section Y index (world y = section_y * 16).
    pub y: i32,
    /// Palette entries referenced by `values`.
    pub palette: Vec<JavaBlock>,
    /// 4096 palette indices, indexed as (ly << 8) | (lz << 4) | lx.
    pub values: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct JavaChunk {
    pub x: i32,
    pub z: i32,
    pub sections: Vec<JavaSection>,
}

/// An entire imported Java save kept in memory.
pub struct JavaSave {
    pub dir: PathBuf,
    pub name: String,
    pub spawn: [f64; 3],
    pub chunks: HashMap<(i32, i32), JavaChunk>,
}

impl JavaSave {
    pub fn load(dir: &Path) -> Result<Self> {
        let level_path = dir.join("level.dat");
        let raw = fs::read(&level_path).map_err(Error::Io)?;
        let level = parse_root(&gunzip(&raw)?)?;
        let data = level.get("Data").unwrap_or(&level);
        let name = data.get("LevelName").and_then(Tag::as_str).unwrap_or("world").to_string();
        let sx = data.get("SpawnX").and_then(Tag::as_i32).unwrap_or(0) as f64 + 0.5;
        let sy = data.get("SpawnY").and_then(Tag::as_i32).unwrap_or(64) as f64;
        let sz = data.get("SpawnZ").and_then(Tag::as_i32).unwrap_or(0) as f64 + 0.5;
        let mut chunks = HashMap::new();
        let region_dir = dir.join("region");
        if let Ok(entries) = fs::read_dir(&region_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "mca").unwrap_or(false) {
                    match read_region(&path) {
                        Ok(list) => for c in list { chunks.insert((c.x, c.z), c); },
                        Err(_) => {}
                    }
                }
            }
        }
        if chunks.is_empty() { return Err(Error::Protocol("region 目录中没有可读取的区块".into())); }
        Ok(Self { dir: dir.to_path_buf(), name, spawn: [sx, sy, sz], chunks })
    }
}

fn read_region(path: &Path) -> Result<Vec<JavaChunk>> {
    let data = fs::read(path).map_err(Error::Io)?;
    if data.len() < 8192 { return Err(Error::Protocol("region file too small".into())); }
    let mut out = Vec::new();
    for index in 0..1024usize {
        let loc = ((data[index * 4] as u32) << 24) | ((data[index * 4 + 1] as u32) << 16) | ((data[index * 4 + 2] as u32) << 8) | data[index * 4 + 3] as u32;
        if loc == 0 { continue; }
        let offset = (loc >> 8) as usize * 4096;
        if offset + 5 > data.len() { continue; }
        let len = u32::from_be_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]]) as usize;
        if len < 1 || offset + 4 + len > data.len() { continue; }
        let compression = data[offset + 4];
        let payload = &data[offset + 5..offset + 4 + len];
        let nbt = match compression {
            1 => gunzip(payload),
            2 => unzlib(payload),
            3 => Ok(payload.to_vec()),
            _ => continue,
        };
        let Ok(nbt) = nbt else { continue };
        let Ok(root) = parse_root(&nbt) else { continue };
        if let Some(chunk) = chunk_from_nbt(&root) { out.push(chunk); }
    }
    Ok(out)
}

fn chunk_from_nbt(root: &Tag) -> Option<JavaChunk> {
    // 1.18+ stores sections at the root; older saves nest them under Level.
    let (level, sections_tag) = match (root.get("sections"), root.get("Level")) {
        (Some(s), _) => (root, s),
        (None, Some(level)) => (level, level.get("Sections")?),
        _ => return None,
    };
    let x = level.get("xPos").and_then(Tag::as_i32)?;
    let z = level.get("zPos").and_then(Tag::as_i32)?;
    let mut sections = Vec::new();
    for sec in sections_tag.as_list()? {
        let y = sec.get("Y").and_then(Tag::as_i32)?;
        let (palette_tag, data_tag) = match sec.get("block_states") {
            Some(bs) => (bs.get("palette")?, bs.get("data")),
            None => match (sec.get("Palette"), sec.get("BlockStates")) {
                (Some(p), d) => (p, d),
                _ => continue,
            },
        };
        let palette_list = palette_tag.as_list()?;
        if palette_list.is_empty() { continue; }
        let mut palette = Vec::with_capacity(palette_list.len());
        for entry in palette_list {
            let name = entry.get("Name").and_then(Tag::as_str)?.to_string();
            let mut props = Vec::new();
            if let Some(Tag::Compound(p)) = entry.get("Properties") {
                for (k, v) in p {
                    if let Some(s) = v.as_str() { props.push((k.clone(), s.to_string())); }
                }
            }
            palette.push(JavaBlock { name, props });
        }
        let mut values = vec![0u16; 4096];
        if palette.len() > 1 {
            let longs = data_tag.and_then(Tag::as_longs).unwrap_or(&[]);
            let bits = (usize::BITS - (palette.len() - 1).leading_zeros()) as usize;
            let bits = bits.max(4);
            let per_long = 64 / bits;
            for (i, slot) in values.iter_mut().enumerate() {
                let li = i / per_long;
                let shift = (i % per_long) * bits;
                let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
                let raw = longs.get(li).map(|v| ((*v as u64) >> shift) & mask).unwrap_or(0) as usize;
                *slot = raw.min(palette.len() - 1) as u16;
            }
        }
        sections.push(JavaSection { y, palette, values });
    }
    sections.sort_by_key(|s| s.y);
    Some(JavaChunk { x, z, sections })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn utf(s: &str, w: &mut Writer) { w.u16(s.len() as u16); w.bytes(s.as_bytes()); }

    #[test]
    fn parses_named_compound_and_spawn() {
        let mut data = Writer::new();
        // Data compound: { SpawnX: int 5, SpawnY: int 70, SpawnZ: int -3, LevelName: "Demo" }
        let mut data_val = Writer::new();
        for (k, v) in [("SpawnX", 5i32), ("SpawnY", 70), ("SpawnZ", -3)] {
            data_val.u8(3); utf(k, &mut data_val); data_val.i32(v);
        }
        data_val.u8(8); utf("LevelName", &mut data_val); data_val.u16(4); data_val.bytes(b"Demo");
        data_val.u8(0);
        data.u8(10); utf("", &mut data);
        data.u8(10); utf("Data", &mut data); data.bytes(&data_val.into_vec());
        data.u8(0);
        let root = parse_root(&data.into_vec()).unwrap();
        let d = root.get("Data").unwrap();
        assert_eq!(d.get("SpawnX").and_then(Tag::as_i32), Some(5));
        assert_eq!(d.get("LevelName").and_then(Tag::as_str), Some("Demo"));
    }

    #[test]
    fn unpack_chunk_sections_and_palette_indices() {
        // Build a chunk compound with one section: y=0, palette [stone, air], 2-bit padded 4-bit data where
        // index 0 and 1 are stone and the rest stone (fill all longs with 0x1111...).
        let mut sec = Writer::new();
        sec.u8(1); utf("Y", &mut sec); sec.u8(0);
        sec.u8(10); utf("block_states", &mut sec);
        sec.u8(9); utf("palette", &mut sec); sec.u8(10); sec.i32(2);
        for name in ["minecraft:stone", "minecraft:air"] {
            sec.u8(8); utf("Name", &mut sec); sec.u16(name.len() as u16); sec.bytes(name.as_bytes()); sec.u8(0);
        }
        sec.u8(12); utf("data", &mut sec); sec.i32(256);
        for _ in 0..256 { sec.i64(0x1111111111111111u64 as i64); }
        sec.u8(0); // end block_states
        sec.u8(0); // end section
        let mut root = Writer::new();
        root.u8(10); utf("", &mut root);
        root.u8(3); utf("xPos", &mut root); root.i32(1);
        root.u8(3); utf("zPos", &mut root); root.i32(2);
        root.u8(9); utf("sections", &mut root); root.u8(10); root.i32(1);
        root.bytes(&sec.into_vec());
        root.u8(0);
        let tag = parse_root(&root.into_vec()).unwrap();
        let chunk = chunk_from_nbt(&tag).unwrap();
        assert_eq!((chunk.x, chunk.z), (1, 2));
        assert_eq!(chunk.sections.len(), 1);
        let s = &chunk.sections[0];
        assert_eq!(s.y, 0);
        assert_eq!(s.palette.len(), 2);
        assert_eq!(s.palette[0].name, "minecraft:stone");
        assert_eq!(s.values[0], 1);
        assert_eq!(s.values[1], 1);
    }
}