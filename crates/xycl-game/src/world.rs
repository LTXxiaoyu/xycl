//! World storage and chunk/light packet decoding for Minecraft 26.4.
use crate::error::{Error, Result};
use crate::io::Reader;
use std::collections::{HashMap, HashSet};

pub const DEFAULT_SECTIONS: usize = 24;

/// A paletted 4096-entry container (block states or biomes).
pub struct PalettedContainer {
    pub bits: u8,
    pub palette: Vec<i32>,
    pub data: Vec<u64>,
}

impl PalettedContainer {
    pub fn read(r: &mut Reader<'_>) -> Result<Self> {
        let bits = r.read_u8()?;
        let mut palette = Vec::new();
        let mut data = Vec::new();
        if bits == 0 {
            palette.push(r.read_varint()?);
        } else {
            if bits <= 8 {
                let size = r.read_varint()?;
                if size < 0 || size > 256 {
                    return Err(Error::Protocol(format!("bad palette size {size}")));
                }
                for _ in 0..size { palette.push(r.read_varint()?); }
            }
            let bits = bits as usize;
            if bits == 0 || bits > 64 { return Err(Error::Protocol(format!("bad palette bits {bits}"))); }
            let values_per_long = 64 / bits;
            let longs = (4096 + values_per_long - 1) / values_per_long;
            data.reserve(longs);
            for _ in 0..longs { data.push(r.read_i64()? as u64); }
        }
        Ok(Self { bits, palette, data })
    }

    #[inline]
    pub fn value(&self, index: usize) -> i32 {
        if self.bits == 0 { return self.palette[0]; }
        let bits = self.bits as usize;
        let values_per_long = 64 / bits;
        let shift = (index % values_per_long) * bits;
        let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let raw = ((self.data[index / values_per_long] >> shift) & mask) as i32;
        if self.bits <= 8 {
            self.palette.get(raw as usize).copied().unwrap_or(-1)
        } else {
            raw
        }
    }

    /// Build a 4096-entry container from raw global state ids.
    pub fn from_values(values: &[i32]) -> Self {
        let first = values.first().copied().unwrap_or(0);
        if values.iter().all(|v| *v == first) {
            return Self { bits: 0, palette: vec![first], data: Vec::new() };
        }
        let mut palette: Vec<i32> = Vec::new();
        for v in values {
            if !palette.contains(v) {
                if palette.len() >= 16 { break; }
                palette.push(*v);
            }
        }
        if palette.len() <= 16 && values.iter().all(|v| palette.contains(v)) {
            let indices: Vec<i32> = values.iter().map(|v| palette.iter().position(|p| p == v).unwrap() as i32).collect();
            return Self { bits: 4, palette, data: encode_values(&indices, 4) };
        }
        Self { bits: 16, palette: Vec::new(), data: encode_values(values, 16) }
    }

    /// Replace one entry, widening the palette (or falling back to a global
    /// 16-bit table) when the new value is not representable yet.
    pub fn set(&mut self, index: usize, value: i32) {
        if index >= 4096 { return; }
        if self.bits == 0 {
            if self.palette[0] == value { return; }
            let old = self.palette[0];
            self.bits = 4;
            self.palette = vec![old, value];
            // 4-bit storage holds palette indices, not raw state ids: 0 = old, 1 = new.
            let mut values = vec![0i32; 4096];
            values[index] = 1;
            self.data = encode_values(&values, 4);
            return;
        }
        let bits = self.bits as usize;
        let values_per_long = 64 / bits;
        let shift = (index % values_per_long) * bits;
        let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
        if bits <= 8 {
            if let Some(pos) = self.palette.iter().position(|v| *v == value) {
                let slot = &mut self.data[index / values_per_long];
                *slot = (*slot & !(mask << shift)) | ((pos as u64 & mask) << shift);
                return;
            }
            let cap = 1usize << bits;
            if self.palette.len() < cap {
                let pos = self.palette.len() as u64;
                self.palette.push(value);
                let slot = &mut self.data[index / values_per_long];
                *slot = (*slot & !(mask << shift)) | ((pos & mask) << shift);
                return;
            }
            // Palette full: convert to a 16-bit global-id table.
            let mut values = vec![0i32; 4096];
            for (i, slot) in values.iter_mut().enumerate() { *slot = self.value(i); }
            values[index] = value;
            self.bits = 16;
            self.palette.clear();
            self.data = encode_values(&values, 16);
            return;
        }
        let slot = &mut self.data[index / values_per_long];
        *slot = (*slot & !(mask << shift)) | ((value as u64 & mask) << shift);
    }
}

fn encode_values(values: &[i32], bits: usize) -> Vec<u64> {
    let values_per_long = 64 / bits;
    let longs = (values.len() + values_per_long - 1) / values_per_long;
    let mut data = vec![0u64; longs];
    let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
    for (i, v) in values.iter().enumerate() {
        let shift = (i % values_per_long) * bits;
        data[i / values_per_long] |= (*v as u64 & mask) << shift;
    }
    data
}

pub struct ChunkSection {
    pub non_empty_blocks: u16,
    pub fluid_count: u16,
    pub states: PalettedContainer,
    pub biomes: PalettedContainer,
}

impl ChunkSection {
    pub fn read(r: &mut Reader<'_>) -> Result<Self> {
        let non_empty_blocks = r.read_u16()?;
        let fluid_count = r.read_u16()?;
        let states = PalettedContainer::read(r)?;
        let biomes = PalettedContainer::read(r)?;
        Ok(Self { non_empty_blocks, fluid_count, states, biomes })
    }
}

pub struct BlockEntity {
    pub packed_xz: u8,
    pub y: i16,
    pub kind: i32,
    pub nbt: crate::nbt::Nbt,
}

pub struct LightData {
    pub sky_y_mask: Vec<u8>,
    pub block_y_mask: Vec<u8>,
    pub empty_sky_y_mask: Vec<u8>,
    pub empty_block_y_mask: Vec<u8>,
    pub sky_updates: Vec<Vec<u8>>,
    pub block_updates: Vec<Vec<u8>>,
}

pub struct Chunk {
    pub x: i32,
    pub z: i32,
    pub heightmaps: HashMap<i32, Vec<i64>>,
    pub sections: Vec<ChunkSection>,
    pub block_entities: Vec<BlockEntity>,
    pub light: Option<LightData>,
    /// Decoded sky-light nibbles per section (None = full 15 sky light everywhere).
    pub sky_light: Vec<Option<Vec<u8>>>,
    /// Decoded block-light nibbles per section (None = dark everywhere).
    pub block_light: Vec<Option<Vec<u8>>>,
}

pub struct World {
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub center: Option<(i32, i32)>,
    pub radius: Option<i32>,
    pub section_count: usize,
    /// Chunks whose geometry or lighting changed since the last `take_dirty`.
    pub dirty: HashSet<(i32, i32)>,
    /// Pending scheduled block updates: `(due game time in ticks, position)`.
    /// The local engine advances `game_time` and runs these for delayed redstone.
    pub scheduled_ticks: Vec<(u64, [i32; 3])>,
    /// Game time in ticks; advanced by the engine for scheduled block updates.
    pub game_time: u64,
    /// Dispensers/droppers that were powered on the previous update (rising-edge latch).
    pub dispenser_powered: HashSet<[i32; 3]>,
    /// Dispensers/droppers whose scheduled four-tick trigger is due; drained by the engine.
    pub dispenser_fired: Vec<[i32; 3]>,
    /// Fire blocks whose scheduled tick is due; drained by the engine's fire simulation.
    pub fire_fired: Vec<[i32; 3]>,
    /// Saplings that reached the mature stage (vanilla STAGE=1). The client
    /// blockstate table has no stage property, so this is tracked out-of-band.
    pub sapling_mature: HashSet<[i32; 3]>,
    /// Composters that reached level 7 and are due to turn into level 8; drained by the engine.
    pub composter_ready: Vec<[i32; 3]>,
    /// Analog redstone output of every container the engine currently knows
    /// about (chests, barrels, hoppers, dispensers, droppers, shulker boxes).
    /// Refreshed by the single-player loop before redstone updates.
    pub container_signals: HashMap<[i32; 3], i32>,
    /// Output strength of powered comparators, keyed by comparator position.
    pub comparator_outputs: HashMap<[i32; 3], i32>,
    /// Comparator strength of jukeboxes currently playing a record, keyed by position.
    pub jukebox_signals: HashMap<[i32; 3], i32>,
    /// Analog comparator strength of lecterns holding a book (page progress), keyed by position.
    pub lectern_signals: HashMap<[i32; 3], i32>,
    /// Lecterns whose two-tick `powered` pulse (page change) is active.
    pub lectern_powered: HashSet<[i32; 3]>,
    /// Note blocks that are currently powered (rising-edge latch).
    pub note_powered: HashSet<[i32; 3]>,
    /// Note blocks whose rising power edge played a note; drained by the engine.
    pub note_fired: Vec<[i32; 3]>,
    /// Recent redstone torch toggles (game times) used for the eight-toggle
    /// burnout window. Out-of-band because the client blockstate table has no
    /// torch scheduling state.
    pub torch_toggles: HashMap<[i32; 3], Vec<u64>>,
    /// Redstone torches that cannot relight until this game time (160-tick burnout).
    pub torch_burned_until: HashMap<[i32; 3], u64>,
    pub torch_burnout_events: Vec<[i32; 3]>,
    /// Daylight detector output strength (0..=15), keyed by position. The
    /// blockstate has no power property, so the engine tracks it out-of-band
    /// and updates it every 20 game ticks.
    pub daylight_power: HashMap<[i32; 3], u8>,
    /// Single-player tripwire wires that are powered (out-of-band; the client
    /// blockstate table has no powered/disarmed properties for tripwire).
    pub tripwire_powered: HashSet<[i32; 3]>,
    /// Tripwire wires disarmed by shears; tracked separately from powered.
    pub tripwire_disarmed: HashSet<[i32; 3]>,
    /// Tripwire wire positions known to the single-player simulation.
    pub tripwire_wires: HashSet<[i32; 3]>,
    /// Tripwire hooks known to the simulation, with their current block state.
    pub tripwire_hooks: HashMap<[i32; 3], u32>,
    /// Scheduled tripwire hook recalculation ticks (10 ticks after a wire
    /// update), keyed by hook position.
    pub tripwire_hook_due: HashMap<[i32; 3], u64>,
    /// Next tick at which each powered tripwire wire rechecks for entities.
    pub tripwire_rechecks: HashMap<[i32; 3], u64>,
    /// Tripwire positions whose state changed and must seed a redstone update.
    pub tripwire_changed: Vec<[i32; 3]>,
    /// Tripwire hook sound events: (position, kind) with 0 click_on, 1
    /// click_off, 2 attach, 3 detach; drained by the engine.
    pub tripwire_sounds: Vec<([i32; 3], u8)>,
    /// Bells that were rung: [position, clicked face (None for redstone)].
    /// Drained by the engine, which runs the block-entity animation.
    pub bell_ring: Vec<([i32; 3], Option<u8>)>,
    /// Copper bulbs that toggled: (position, lit after toggle). Drained by the
    /// engine which plays the turn-on/turn-off sound.
    pub copper_bulb_sounds: Vec<([i32; 3], bool)>,
    /// Scaffolding blocks whose scheduled tick came due. Drained by the engine,
    /// which refreshes their distance and drops or falls unstable scaffolds.
    pub scaffolding_due: Vec<[i32; 3]>,
    /// Item-frame comparator inputs keyed by (frame block position, direction
    /// vector): value is (number of frames at that position, analog signal).
    pub item_frame_signals: HashMap<([i32; 3], [i32; 3]), (u32, u8)>,
    /// Per-state baked model flag: whether the block's geometry is a full cube.
    /// Filled at runtime by clients from the model baker for face-solidity tests.
    pub full_cube_states: Vec<bool>,
    /// Crafters whose scheduled four-tick trigger is due; drained by the engine.
    pub crafter_fired: Vec<[i32; 3]>,
    /// Crafters whose crafting state stays set until this game time.
    pub crafter_crafting_until: HashMap<[i32; 3], u64>,
    /// Disabled slot masks of crafters known to the simulation.
    pub crafter_disabled: HashMap<[i32; 3], [bool; 9]>,
    pub rail_broken: Vec<([i32; 3], String)>,
    pub rail_detector_rails: HashSet<[i32; 3]>,
    pub rail_detector_due: HashMap<[i32; 3], u64>,
    pub speleothem_due: Vec<[i32; 3]>,
    pub cauldron_due: Vec<[i32; 3]>,
    pub potent_sulfur_countdown: HashMap<[i32; 3], i32>,
    pub potent_sulfur_eruption: HashMap<[i32; 3], u64>,
    pub shelf_sounds: Vec<([i32; 3], bool)>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            chunks: HashMap::new(),
            center: None,
            radius: None,
            section_count: DEFAULT_SECTIONS,
            dirty: HashSet::new(),
            scheduled_ticks: Vec::new(),
            game_time: 0,
            dispenser_powered: HashSet::new(),
            dispenser_fired: Vec::new(),
            fire_fired: Vec::new(),
            sapling_mature: HashSet::new(),
            composter_ready: Vec::new(),
            container_signals: HashMap::new(),
            comparator_outputs: HashMap::new(),
            jukebox_signals: HashMap::new(),
            lectern_signals: HashMap::new(),
            lectern_powered: HashSet::new(),
            note_powered: HashSet::new(),
            note_fired: Vec::new(),
            torch_toggles: HashMap::new(),
            torch_burned_until: HashMap::new(),
            torch_burnout_events: Vec::new(),
            daylight_power: HashMap::new(),
            tripwire_powered: HashSet::new(),
            tripwire_disarmed: HashSet::new(),
            tripwire_wires: HashSet::new(),
            tripwire_hooks: HashMap::new(),
            tripwire_hook_due: HashMap::new(),
            tripwire_rechecks: HashMap::new(),
            tripwire_changed: Vec::new(),
            tripwire_sounds: Vec::new(),
            bell_ring: Vec::new(),
            copper_bulb_sounds: Vec::new(),
            scaffolding_due: Vec::new(),
            item_frame_signals: HashMap::new(),
            full_cube_states: Vec::new(),
            crafter_fired: Vec::new(),
            crafter_crafting_until: HashMap::new(),
            crafter_disabled: HashMap::new(),
            rail_broken: Vec::new(),
            rail_detector_rails: HashSet::new(),
            rail_detector_due: HashMap::new(),
            speleothem_due: Vec::new(),
            cauldron_due: Vec::new(),
            potent_sulfur_countdown: HashMap::new(),
            potent_sulfur_eruption: HashMap::new(),
            shelf_sounds: Vec::new(),
        }
    }
}

impl World {
    pub fn get(&self, x: i32, z: i32) -> Option<&Chunk> { self.chunks.get(&(x, z)) }
    pub fn forget(&mut self, x: i32, z: i32) { self.chunks.remove(&(x, z)); self.mark_chunk_dirty(x, z); }

    /// Mark a chunk and its four neighbours dirty (face culling depends on neighbours).
    pub fn mark_chunk_dirty(&mut self, cx: i32, cz: i32) {
        for (dx, dz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            self.dirty.insert((cx + dx, cz + dz));
        }
    }

    pub fn take_dirty(&mut self) -> Vec<(i32, i32)> { self.dirty.drain().collect() }

    /// Iterate all block entities with their world coordinates.
    pub fn iter_block_entities(&self) -> impl Iterator<Item = (i32, i32, i32, &BlockEntity)> {
        self.chunks.iter().flat_map(|(&(cx, cz), chunk)| {
            chunk.block_entities.iter().map(move |be| (
                cx * 16 + (be.packed_xz >> 4) as i32,
                be.y as i32,
                cz * 16 + (be.packed_xz & 15) as i32,
                be,
            ))
        })
    }

    /// Create or replace the block entity at a position (creates it in an existing chunk).
    pub fn set_block_entity(&mut self, x: i32, y: i32, z: i32, kind: i32, nbt: crate::nbt::Nbt) -> bool {
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let Some(chunk) = self.chunks.get_mut(&(cx, cz)) else { return false; };
        let yy = y as i16;
        let packed_xz = (((x & 15) << 4) | (z & 15)) as u8;
        if let Some(be) = chunk.block_entities.iter_mut().find(|b| b.y == yy && b.packed_xz == packed_xz) {
            be.kind = kind;
            be.nbt = nbt;
        } else {
            chunk.block_entities.push(BlockEntity { packed_xz, y: yy, kind, nbt });
        }
        true
    }

    pub fn block_entity_at(&self, x: i32, y: i32, z: i32) -> Option<&BlockEntity> {
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let chunk = self.chunks.get(&(cx, cz))?;
        let packed_xz = (((x & 15) << 4) | (z & 15)) as u8;
        let yy = y as i16;
        chunk.block_entities.iter().find(|b| b.y == yy && b.packed_xz == packed_xz)
    }

    pub fn insert_chunk(&mut self, mut chunk: Chunk) {
        let (cx, cz) = (chunk.x, chunk.z);
        if chunk.light.is_none() {
            if let Some(old) = self.chunks.remove(&(chunk.x, chunk.z)) {
                chunk.light = old.light;
                chunk.sky_light = old.sky_light;
                chunk.block_light = old.block_light;
            }
        }
        self.chunks.insert((chunk.x, chunk.z), chunk);
        self.mark_chunk_dirty(cx, cz);
    }

    pub fn set_light(&mut self, x: i32, z: i32, light: LightData) {
        let mut changed = false;
        if let Some(chunk) = self.chunks.get_mut(&(x, z)) {
            let (sky, block) = decode_light(&light, chunk.sections.len());
            chunk.sky_light = sky;
            chunk.block_light = block;
            chunk.light = Some(light);
            changed = true;
        }
        if changed { self.dirty.insert((x, z)); }
    }

    /// (sky light, block light) at world coordinates, each 0..=15. Missing chunks and
    /// missing sections count as fully sky-lit.
    pub fn light_at(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        let sy = y + 64;
        if sy < 0 { return (15, 0); }
        let si = (sy >> 4) as usize;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let Some(chunk) = self.chunks.get(&(cx, cz)) else { return (15, 0) };
        if si >= chunk.sections.len() { return (15, 0); }
        let idx = (((sy & 15) as usize) << 8) | (((z & 15) as usize) << 4) | ((x & 15) as usize);
        let sky = match chunk.sky_light.get(si).and_then(|v| v.as_ref()) { None => 15, Some(data) => nibble(data, idx) };
        let block = match chunk.block_light.get(si).and_then(|v| v.as_ref()) { None => 0, Some(data) => nibble(data, idx) };
        (sky, block)
    }

    /// Global block-state id at world coordinates (MIN_Y = -64, 16-block sections).
    /// Missing chunks and empty sections read as air (state 0).
    pub fn block_state(&self, x: i32, y: i32, z: i32) -> u32 {
        let sy = y + 64;
        if sy < 0 {
            return 0;
        }
        let si = (sy >> 4) as usize;
        let ly = (sy & 15) as usize;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let Some(chunk) = self.chunks.get(&(cx, cz)) else { return 0 };
        let Some(section) = chunk.sections.get(si) else { return 0 };
        if section.non_empty_blocks == 0 {
            return 0;
        }
        let idx = (ly << 8) | (((z & 15) as usize) << 4) | ((x & 15) as usize);
        let v = section.states.value(idx);
        if v < 0 { 0 } else { v as u32 }
    }

    /// Update one block state locally (server block updates / optimistic edits).
    /// Returns true when the state actually changed.
    pub fn set_block_state(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        let sy = y + 64;
        if sy < 0 { return false; }
        let si = (sy >> 4) as usize;
        let ly = (sy & 15) as usize;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let Some(chunk) = self.chunks.get_mut(&(cx, cz)) else { return false };
        let changed = {
            let Some(section) = chunk.sections.get_mut(si) else { return false };
            let idx = (ly << 8) | (((z & 15) as usize) << 4) | ((x & 15) as usize);
            let old = section.states.value(idx);
            if old == state as i32 { return false; }
            section.states.set(idx, state as i32);
            if state != 0 && section.non_empty_blocks == 0 { section.non_empty_blocks = 1; }
            true
        };
        if changed {
            self.dirty.insert((cx, cz));
            let lx = x & 15;
            let lz = z & 15;
            if lx == 0 { self.dirty.insert((cx - 1, cz)); } else if lx == 15 { self.dirty.insert((cx + 1, cz)); }
            if lz == 0 { self.dirty.insert((cx, cz - 1)); } else if lz == 15 { self.dirty.insert((cx, cz + 1)); }
        }
        if changed && state == 0 {
            let packed_xz = (((x & 15) << 4) | (z & 15)) as u8;
            let yy = y as i16;
            if let Some(chunk) = self.chunks.get_mut(&(cx, cz)) {
                chunk.block_entities.retain(|b| !(b.y == yy && b.packed_xz == packed_xz));
            }
        }
        changed
    }
}

fn nibble(data: &[u8], idx: usize) -> u8 {
    let b = data.get(idx >> 1).copied().unwrap_or(0);
    if idx & 1 == 0 { b & 0x0F } else { b >> 4 }
}

/// Turn one light-update packet into per-section nibble arrays.
pub fn decode_light(light: &LightData, section_count: usize) -> (Vec<Option<Vec<u8>>>, Vec<Option<Vec<u8>>>) {
    let bit = |mask: &[u8], y: usize| -> bool { mask.get(y / 8).map(|b| (b >> (y % 8)) & 1 == 1).unwrap_or(false) };
    let mut sky = vec![None; section_count];
    let mut block = vec![None; section_count];
    let zero = vec![0u8; 2048];
    let mut sky_iter = light.sky_updates.iter();
    let mut block_iter = light.block_updates.iter();
    // Light sections span minSection-1 ..= maxSection+1 (one padded section on each side),
    // so list index `li` maps to world section `li - 1`.
    for li in 0..(section_count + 2) {
        let sky_data = if bit(&light.sky_y_mask, li) {
            let mut data = sky_iter.next().cloned().unwrap_or_default();
            data.resize(2048, 0);
            Some(data)
        } else if bit(&light.empty_sky_y_mask, li) {
            Some(zero.clone())
        } else {
            None
        };
        let block_data = if bit(&light.block_y_mask, li) {
            let mut data = block_iter.next().cloned().unwrap_or_default();
            data.resize(2048, 0);
            Some(data)
        } else {
            None
        };
        if li >= 1 && li - 1 < section_count {
            sky[li - 1] = sky_data;
            block[li - 1] = block_data;
        }
    }
    (sky, block)
}

pub fn read_light(r: &mut Reader<'_>) -> Result<LightData> {
    let sky_y_mask = r.read_byte_array(0x200000)?;
    let block_y_mask = r.read_byte_array(0x200000)?;
    let empty_sky_y_mask = r.read_byte_array(0x200000)?;
    let empty_block_y_mask = r.read_byte_array(0x200000)?;
    let sky_updates = read_byte_list(r, 0x200000)?;
    let block_updates = read_byte_list(r, 0x200000)?;
    Ok(LightData { sky_y_mask, block_y_mask, empty_sky_y_mask, empty_block_y_mask, sky_updates, block_updates })
}

fn read_byte_list(r: &mut Reader<'_>, max: usize) -> Result<Vec<Vec<u8>>> {
    let count = r.read_varint()?;
    if count < 0 || count > 1_000_000 { return Err(Error::Protocol(format!("bad list size {count}"))); }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count { out.push(r.read_byte_array(max)?); }
    Ok(out)
}

/// Decode `ClientboundLevelChunkPacketData` (after x/z of the outer packet).
pub fn read_chunk_data(r: &mut Reader<'_>, x: i32, z: i32, section_count: usize) -> Result<Chunk> {
    let heightmap_count = r.read_varint()?;
    if heightmap_count < 0 || heightmap_count > 64 { return Err(Error::Protocol(format!("bad heightmap count {heightmap_count}"))); }
    let mut heightmaps = HashMap::new();
    for _ in 0..heightmap_count {
        let kind = r.read_varint()?;
        let len = r.read_varint()?;
        if len < 0 || len > 1024 { return Err(Error::Protocol(format!("bad heightmap length {len}"))); }
        let mut values = Vec::with_capacity(len as usize);
        for _ in 0..len { values.push(r.read_i64()?); }
        heightmaps.insert(kind, values);
    }
    let buffer = r.read_byte_array(0x200000)?;
    let block_entity_count = r.read_varint()?;
    if block_entity_count < 0 || block_entity_count > 100_000 { return Err(Error::Protocol(format!("bad block entity count {block_entity_count}"))); }
    let mut block_entities = Vec::with_capacity(block_entity_count as usize);
    for _ in 0..block_entity_count {
        let packed_xz = r.read_u8()?;
        let y = r.read_i16()?;
        let kind = r.read_varint()?;
        let nbt = crate::nbt::read_nbt(r)?;
        block_entities.push(BlockEntity { packed_xz, y, kind, nbt });
    }
    let mut br = Reader::new(&buffer);
    let mut sections = Vec::with_capacity(section_count);
    for _ in 0..section_count { sections.push(ChunkSection::read(&mut br)?); }
    if br.remaining() != 0 {
        return Err(Error::Protocol(format!("chunk buffer not fully consumed: {} bytes left (x={x} z={z})", br.remaining())));
    }
    let count = sections.len();
    Ok(Chunk { x, z, heightmaps, sections, block_entities, light: None, sky_light: vec![None; count], block_light: vec![None; count] })
}

/// Skip one NBT value in network format (tag id + payload); id 0 means absent.
pub fn skip_nbt(r: &mut Reader<'_>) -> Result<()> {
    let tag = r.read_u8()?;
    if tag == 0 { return Ok(()); }
    skip_nbt_payload(r, tag, 0)
}

fn skip_nbt_payload(r: &mut Reader<'_>, tag: u8, depth: u32) -> Result<()> {
    if depth > 512 { return Err(Error::Protocol("nbt too deep".into())); }
    match tag {
        1 => { r.read_bytes(1)?; }
        2 => { r.read_bytes(2)?; }
        3 => { r.read_bytes(4)?; }
        4 => { r.read_bytes(8)?; }
        5 => { r.read_bytes(4)?; }
        6 => { r.read_bytes(8)?; }
        7 => { let n = r.read_i32()?; if n < 0 { return Err(Error::Protocol("negative nbt array".into())); } r.read_bytes(n as usize)?; }
        8 => { let n = r.read_u16()? as usize; r.read_bytes(n)?; }
        9 => {
            let elem = r.read_u8()?;
            let n = r.read_i32()?;
            if n < 0 || n > 2_000_000 { return Err(Error::Protocol(format!("bad nbt list length {n}"))); }
            for _ in 0..n { skip_nbt_payload(r, elem, depth + 1)?; }
        }
        10 => loop {
            let t = r.read_u8()?;
            if t == 0 { break; }
            let name_len = r.read_u16()? as usize;
            r.read_bytes(name_len)?;
            skip_nbt_payload(r, t, depth + 1)?;
        },
        11 => { let n = r.read_i32()?; if n < 0 { return Err(Error::Protocol("negative nbt int array".into())); } r.read_bytes((n as usize).checked_mul(4).ok_or_else(|| Error::Protocol("nbt array overflow".into()))?)?; }
        12 => { let n = r.read_i32()?; if n < 0 { return Err(Error::Protocol("negative nbt long array".into())); } r.read_bytes((n as usize).checked_mul(8).ok_or_else(|| Error::Protocol("nbt array overflow".into()))?)?; }
        other => return Err(Error::Protocol(format!("unknown nbt tag {other}"))),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paletted_container_widening_keeps_state_ids() {
        let mut c = PalettedContainer::from_values(&[0i32; 4096]);
        c.set(0, 5544);
        assert_eq!(c.value(0), 5544);
        assert_eq!(c.value(1), 0);
        let mut values = vec![0i32; 4096];
        values[7] = 9;
        let mut c = PalettedContainer::from_values(&values);
        c.set(7, 4321);
        c.set(8, 4321);
        assert_eq!(c.value(7), 4321);
        assert_eq!(c.value(8), 4321);
        assert_eq!(c.value(0), 0);
    }

    #[test]
    fn block_entities_store_nbt_and_clear_with_air() {
        let mut world = World::default();
        let mut sections = Vec::new();
        for _ in 0..5 {
            sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        }
        world.insert_chunk(Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections, block_entities: Vec::new(), light: None, sky_light: vec![None; 5], block_light: vec![None; 5] });
        let nbt = crate::nbt::Nbt::Compound(vec![("id".into(), crate::nbt::Nbt::String("minecraft:chest".into()))]);
        world.set_block_entity(1, 0, 2, 0, nbt.clone());
        assert!(world.set_block_entity(1, 0, 2, 0, nbt.clone()));
        assert_eq!(world.iter_block_entities().count(), 1);
        assert_eq!(world.block_entity_at(1, 0, 2).map(|b| &b.nbt), Some(&nbt));
        assert_eq!(world.block_entity_at(1, 0, 2).map(|b| (b.packed_xz, b.y)), Some(((1 << 4) | 2, 0)));
        world.set_block_state(1, 0, 2, 1);
        assert!(world.block_entity_at(1, 0, 2).is_some());
        world.set_block_state(1, 0, 2, 0);
        assert!(world.block_entity_at(1, 0, 2).is_none());
    }

    #[test]
    fn light_sections_are_offset_by_one() {
        let mut data = vec![0u8; 2048];
        data[0] = 0x7A;
        let light = LightData {
            sky_y_mask: vec![0b10], // list index 1 -> world section 0
            block_y_mask: vec![],
            empty_sky_y_mask: vec![],
            empty_block_y_mask: vec![],
            sky_updates: vec![data],
            block_updates: vec![],
        };
        let (sky, block) = decode_light(&light, 2);
        assert_eq!(nibble(sky[0].as_ref().unwrap(), 0), 0xA);
        assert_eq!(nibble(sky[0].as_ref().unwrap(), 1), 0x7);
        assert!(sky[1].is_none());
        assert!(block[0].is_none());
    }

    #[test]
    fn light_at_uses_decoded_sections() {
        let mut data = vec![0u8; 2048];
        data[0] = 0x45; // chunk-local block (0, 0, 0) = y -64
        let light = LightData {
            sky_y_mask: vec![0b10],
            block_y_mask: vec![0b10],
            empty_sky_y_mask: vec![],
            empty_block_y_mask: vec![],
            sky_updates: vec![data.clone()],
            block_updates: vec![data],
        };
        let mut world = World::default();
        let mut chunk = Chunk { x: 0, z: 0, heightmaps: HashMap::new(), sections: Vec::new(), block_entities: Vec::new(), light: None, sky_light: vec![None; 1], block_light: vec![None; 1] };
        chunk.sections.push(ChunkSection { non_empty_blocks: 0, fluid_count: 0, states: PalettedContainer::from_values(&[0; 4096]), biomes: PalettedContainer::from_values(&[0]) });
        world.insert_chunk(chunk);
        world.set_light(0, 0, light);
        assert_eq!(world.light_at(0, -64, 0), (5, 5));
        assert_eq!(world.light_at(1, -64, 0), (4, 4));
        assert_eq!(world.light_at(2, -64, 0), (0, 0));
        assert_eq!(world.light_at(0, 100, 0), (15, 0));
    }
}
