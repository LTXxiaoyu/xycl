//! Server sound events: resolve sounds.json definitions from the asset index, decode Vorbis
//! from the official asset objects with lewton and cache WAV files for the iOS audio host.
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use xycl_game::SoundEvent;

fn fnv1a64_hex(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("pack{h:016x}")
}

/// Index over `assets/indexes/<id>.json` that can read asset objects by resource path.
/// Resource packs layered on top keep their own `assets/...` entries in memory and take priority.
pub struct AssetObjects {
    index: HashMap<String, String>,
    objects_dir: PathBuf,
    packs: Vec<HashMap<String, Vec<u8>>>,
}

impl AssetObjects {
    pub fn open(game_dir: &Path, version: &str) -> Option<Self> {
        Self::open_with_packs(game_dir, version, &[])
    }

    pub fn open_with_packs(game_dir: &Path, version: &str, packs: &[PathBuf]) -> Option<Self> {
        let dir = game_dir.join("assets");
        let index_id = asset_index_id(game_dir, version)?;
        let raw = std::fs::read_to_string(dir.join("indexes").join(format!("{index_id}.json"))).ok()?;
        let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let objects = value.get("objects")?.as_object()?;
        let mut index = HashMap::new();
        for (name, entry) in objects {
            if let Some(hash) = entry.get("hash").and_then(|h| h.as_str()) {
                if hash.len() >= 3 {
                    index.insert(name.clone(), hash.to_string());
                }
            }
        }
        let mut pack_maps = Vec::new();
        for pack in packs {
            let Ok(file) = std::fs::File::open(pack) else { continue };
            let Ok(mut zip) = zip::ZipArchive::new(file) else { continue };
            let mut map = HashMap::new();
            for i in 0..zip.len() {
                let Ok(mut entry) = zip.by_index(i) else { continue };
                let Some(rel) = entry.name().strip_prefix("assets/") else { continue };
                let rel = rel.to_string();
                if entry.is_dir() || entry.size() > 64 * 1024 * 1024 { continue; }
                let mut data = Vec::with_capacity(entry.size() as usize);
                if entry.read_to_end(&mut data).is_ok() {
                    map.insert(rel, data);
                }
            }
            pack_maps.push(map);
        }
        if index.is_empty() && pack_maps.iter().all(|m| m.is_empty()) { return None; }
        Some(Self { index, objects_dir: dir.join("objects"), packs: pack_maps })
    }

    fn pack_entry(&self, name: &str) -> Option<&Vec<u8>> {
        for map in self.packs.iter().rev() {
            if let Some(data) = map.get(name) { return Some(data); }
        }
        None
    }

    fn read_object(&self, name: &str) -> Option<Vec<u8>> {
        let hash = self.index.get(name)?;
        let path = self.objects_dir.join(&hash[0..2]).join(hash);
        std::fs::read(path).ok()
    }

    /// Read a resource (sound objects included), preferring overlayed resource packs.
    pub fn read(&self, name: &str) -> Option<(String, Vec<u8>)> {
        if let Some(data) = self.pack_entry(name) {
            return Some((fnv1a64_hex(data), data.clone()));
        }
        let hash = self.index.get(name)?;
        let path = self.objects_dir.join(&hash[0..2]).join(hash);
        let bytes = std::fs::read(path).ok()?;
        Some((hash.clone(), bytes))
    }

    pub fn has(&self, name: &str) -> bool { self.index.contains_key(name) || self.pack_entry(name).is_some() }
}

fn asset_index_id(game_dir: &Path, version: &str) -> Option<String> {
    let version_json = game_dir.join("versions").join(version).join(format!("{version}.json"));
    if let Ok(text) = std::fs::read_to_string(&version_json) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(id) = v.get("assetIndex").and_then(|a| a.get("id")).and_then(|i| i.as_str()) {
                if !id.is_empty() { return Some(id.to_string()); }
            }
            if let Some(id) = v.get("assets").and_then(|a| a.as_str()) {
                if !id.is_empty() { return Some(id.to_string()); }
            }
        }
    }
    let dir = game_dir.join("assets").join("indexes");
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    entries.sort();
    entries.first()?.file_stem().map(|s| s.to_string_lossy().to_string())
}

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    volume: f32,
    pitch: f32,
    weight: f32,
    attenuation: f32,
    /// `type: "event"` entries reference another sound event instead of a file.
    event: bool,
}

#[derive(Clone, Debug)]
pub struct Playback {
    pub event: String,
    pub path: String,
    pub volume: f32,
    pub pitch: f32,
    pub source: i32,
    pub pos: [f64; 3],
}

pub struct SoundRegistry {
    events: HashMap<String, Vec<Entry>>,
    objects: AssetObjects,
    cache_dir: PathBuf,
    rng: u64,
}

fn parse_sounds(events: &mut HashMap<String, Vec<Entry>>, value: &serde_json::Value) {
    let Some(map) = value.as_object() else { return };
    for (key, def) in map {
        let mut list = Vec::new();
        if let Some(sounds) = def.get("sounds").and_then(|s| s.as_array()) {
            for s in sounds {
                match s {
                    serde_json::Value::String(name) => list.push(Entry {
                        name: name.clone(), volume: 1.0, pitch: 1.0, weight: 1.0, attenuation: 16.0, event: false,
                    }),
                    serde_json::Value::Object(o) => {
                        let Some(name) = o.get("name").and_then(|n| n.as_str()) else { continue };
                        let kind = o.get("type").and_then(|t| t.as_str()).unwrap_or("file");
                        let num = |k: &str, d: f32| o.get(k).and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(d);
                        list.push(Entry {
                            name: name.to_string(),
                            volume: num("volume", 1.0),
                            pitch: num("pitch", 1.0),
                            weight: num("weight", 1.0).max(0.0001),
                            attenuation: num("attenuation_distance", 16.0).max(1.0),
                            event: kind == "event",
                        });
                    }
                    _ => {}
                }
            }
        }
        if !list.is_empty() { events.insert(key.clone(), list); }
    }
}

impl SoundRegistry {
    /// Load `minecraft/sounds.json` from the asset objects; returns `None` when assets are missing.
    pub fn open(game_dir: &Path, version: &str) -> Option<Self> {
        Self::open_with_packs(game_dir, version, &[])
    }

    /// Load sounds, layering each resource pack's `assets/minecraft/sounds.json` over the base one.
    pub fn open_with_packs(game_dir: &Path, version: &str, packs: &[PathBuf]) -> Option<Self> {
        let objects = AssetObjects::open_with_packs(game_dir, version, packs)?;
        let mut events = HashMap::new();
        if let Some(bytes) = objects.read_object("minecraft/sounds.json") {
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                parse_sounds(&mut events, &value);
            }
        }
        // Packs are layered last-over-first: a pack's event definition replaces the previous one.
        for pack in objects.packs.iter() {
            if let Some(bytes) = pack.get("minecraft/sounds.json") {
                if let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) {
                    parse_sounds(&mut events, &value);
                }
            }
        }
        if events.is_empty() { return None; }
        let cache_dir = game_dir.join("sounds_cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        Some(Self { events, objects, cache_dir, rng: 0x9E37_79B9_7F4A_7C15 })
    }

    fn next_unit(&mut self) -> f32 {
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((v >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Pick a weighted variant for `key`, resolving nested event references.
    fn select(&mut self, key: &str, depth: u32) -> Option<(String, f32, f32, f32)> {
        if depth > 4 { return None; }
        let roll = self.next_unit();
        let list = self.events.get(key)?;
        let total: f32 = list.iter().map(|e| e.weight).sum();
        let mut t = roll * total.max(0.0001);
        let mut chosen = &list[list.len() - 1];
        for e in list {
            if t < e.weight { chosen = e; break; }
            t -= e.weight;
        }
        let Entry { name, volume, pitch, attenuation, event, .. } = chosen.clone();
        if event {
            let next_key = name.strip_prefix("minecraft:").unwrap_or(&name).to_string();
            let (file, v, p, a) = self.select(&next_key, depth + 1)?;
            return Some((file, volume * v, pitch * p, attenuation.max(a)));
        }
        Some((name, volume, pitch, attenuation))
    }

    fn sound_object_name(&self, name: &str) -> Option<String> {
        let (ns, path) = match name.split_once(':') {
            Some((ns, p)) => (ns, p),
            None => ("minecraft", name),
        };
        let base = format!("{ns}/sounds/{path}");
        if self.objects.has(&format!("{base}.ogg")) { return Some(format!("{base}.ogg")); }
        if self.objects.has(&base) { return Some(base); }
        None
    }

    /// Turn a server sound event into a playable WAV file for the host audio player.
    pub fn playback(&mut self, ev: &SoundEvent, listener: [f64; 3]) -> Option<Playback> {
        let key = ev.event.strip_prefix("minecraft:").unwrap_or(&ev.event);
        let (name, def_volume, def_pitch, attenuation) = self.select(key, 0)?;
        let object = self.sound_object_name(&name)?;
        let (hash, ogg) = self.objects.read(&object)?;
        let wav_path = self.cache_dir.join(format!("{hash}.wav"));
        if !wav_path.is_file() {
            let (rate, channels, pcm) = decode_ogg(&ogg)?;
            write_wav_atomic(&wav_path, rate, channels, &pcm).ok()?;
        }
        let mut volume = ev.volume.max(0.0) * def_volume;
        // Music and UI sounds are not attenuated by distance.
        if ev.source != 1 && ev.source != 10 {
            let distance = ((ev.pos[0] - listener[0]).powi(2)
                + (ev.pos[1] - listener[1]).powi(2)
                + (ev.pos[2] - listener[2]).powi(2)).sqrt();
            let range = attenuation as f64 * volume.max(1.0) as f64 * 2.0;
            volume *= (1.0 - distance / range).clamp(0.0, 1.0).powi(2) as f32;
        }
        if volume < 0.01 { return None; }
        let pitch = (ev.pitch * def_pitch).clamp(0.5, 2.0);
        Some(Playback {
            event: ev.event.clone(),
            path: wav_path.to_string_lossy().to_string(),
            volume: volume.min(1.0),
            pitch,
            source: ev.source,
            pos: ev.pos,
        })
    }

    pub fn event_count(&self) -> usize { self.events.len() }
}

/// Decode an Ogg Vorbis stream to interleaved 16-bit PCM.
pub fn decode_ogg(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).ok()?;
    let rate = reader.ident_hdr.audio_sample_rate;
    let channels = reader.ident_hdr.audio_channels as u16;
    if channels == 0 { return None; }
    let mut pcm = Vec::new();
    while let Some(packet) = reader.read_dec_packet_itl().ok()? {
        pcm.extend_from_slice(&packet);
    }
    if pcm.is_empty() { return None; }
    Some((rate, channels, pcm))
}

/// Write a 16-bit PCM RIFF/WAVE file atomically (temp file + rename).
pub fn write_wav_atomic(path: &Path, rate: u32, channels: u16, pcm: &[i16]) -> std::io::Result<()> {
    let bytes = wav_bytes(rate, channels, pcm);
    let tmp = path.with_extension("wav.part");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, path)
}

pub fn wav_bytes(rate: u32, channels: u16, pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm { out.extend_from_slice(&s.to_le_bytes()); }
    out
}

#[cfg(test)]
mod tests {
    use super::wav_bytes;

    #[test]
    fn resource_pack_sounds_json_and_objects_are_layered() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("xycl_sound_pack_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("versions").join("26.4")).unwrap();
        std::fs::create_dir_all(dir.join("assets").join("indexes")).unwrap();
        std::fs::write(dir.join("versions").join("26.4").join("26.4.json"), r#"{"assetIndex":{"id":"17"}}"#).unwrap();
        std::fs::write(dir.join("assets").join("indexes").join("17.json"), r#"{"objects":{}}"#).unwrap();
        let pack_path = dir.join("pack.zip");
        {
            let file = std::fs::File::create(&pack_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("assets/minecraft/sounds.json", opts).unwrap();
            zip.write_all(br#"{"xycl.custom":{"sounds":[{"name":"minecraft:custom/pack_sound"}]}}"#).unwrap();
            zip.start_file("assets/minecraft/sounds/custom/pack_sound.ogg", opts).unwrap();
            zip.write_all(b"OggS-fake").unwrap();
            zip.finish().unwrap();
        }
        let registry = super::SoundRegistry::open_with_packs(&dir, "26.4", &[pack_path]).expect("registry");
        assert!(registry.events.contains_key("xycl.custom"));
        let (hash, data) = registry.objects.read("minecraft/sounds/custom/pack_sound.ogg").expect("pack object");
        assert!(hash.starts_with("pack"), "pack objects use content hashes");
        assert_eq!(data, b"OggS-fake");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wav_header_is_well_formed() {
        let bytes = wav_bytes(44100, 2, &[1, -1, 32767]);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]), 6);
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([bytes[44], bytes[45]]), 1);
    }
}
