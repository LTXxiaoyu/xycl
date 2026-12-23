//! 26.4 sound packets: played sound events and stop-sound requests.
use crate::builtin::sound_event_name;
use crate::error::Result;
use crate::io::Reader;

/// A sound the server asked the client to play.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundEvent {
    /// Registry name of the sound event, e.g. `minecraft:block.grass.break`.
    pub event: String,
    /// `SoundSource` enum ordinal (master, music, record, weather, block, hostile, neutral, player, ambient, voice, ui).
    pub source: i32,
    /// World position of the sound source (block sounds use fixed-point 1/8 block units).
    pub pos: [f64; 3],
    /// Entity id for entity sounds, `None` for fixed-position sounds.
    pub entity: Option<i32>,
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

/// A stop-sound request; fields that are `None` act as wildcards.
#[derive(Clone, Debug, PartialEq)]
pub struct StopSound {
    pub source: Option<i32>,
    pub event: Option<String>,
}

/// Decode `ClientboundSoundPacket` (fixed position).
pub fn read_sound_packet(r: &mut Reader<'_>) -> Result<SoundEvent> {
    let event = sound_name(r.read_varint()?);
    let source = r.read_varint()?;
    let x = r.read_i32()?;
    let y = r.read_i32()?;
    let z = r.read_i32()?;
    let volume = r.read_f32()?;
    let pitch = r.read_f32()?;
    let seed = r.read_i64()?;
    Ok(SoundEvent {
        event,
        source,
        pos: [x as f64 / 8.0, y as f64 / 8.0, z as f64 / 8.0],
        entity: None,
        volume,
        pitch,
        seed,
    })
}

/// Decode `ClientboundSoundEntityPacket` (position filled in by the caller from the entity).
pub fn read_sound_entity_packet(r: &mut Reader<'_>) -> Result<SoundEvent> {
    let event = sound_name(r.read_varint()?);
    let source = r.read_varint()?;
    let entity = r.read_varint()?;
    let volume = r.read_f32()?;
    let pitch = r.read_f32()?;
    let seed = r.read_i64()?;
    Ok(SoundEvent { event, source, pos: [0.0; 3], entity: Some(entity), volume, pitch, seed })
}

/// Decode `ClientboundStopSoundPacket`.
pub fn read_stop_sound_packet(r: &mut Reader<'_>) -> Result<StopSound> {
    let flags = r.read_u8()?;
    let source = if flags & 1 != 0 { Some(r.read_varint()?) } else { None };
    let event = if flags & 2 != 0 { Some(r.read_utf(32767)?) } else { None };
    Ok(StopSound { source, event })
}

fn sound_name(id: i32) -> String {
    sound_event_name(id.max(0) as u32).map(str::to_string).unwrap_or_else(|| format!("minecraft:unknown_{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    #[test]
    fn fixed_position_sound_scales_coordinates() {
        let mut w = Writer::new();
        // pick any known sound event id
        let id = crate::builtin::SOUND_EVENT_NAMES.iter().position(|n| *n == "minecraft:block.grass.break").unwrap() as i32;
        w.varint(id);
        w.varint(4); // blocks
        w.i32(80); // x = 10.0 blocks
        w.i32(-16); // y = -2.0
        w.i32(0);
        w.f32(1.0);
        w.f32(0.8);
        w.i64(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_sound_packet(&mut r).unwrap();
        assert_eq!(s.event, "minecraft:block.grass.break");
        assert_eq!(s.source, 4);
        assert_eq!(s.pos, [10.0, -2.0, 0.0]);
        assert_eq!(s.entity, None);
        assert!((s.volume - 1.0).abs() < 1e-6);
        assert!((s.pitch - 0.8).abs() < 1e-6);
    }

    #[test]
    fn stop_sound_flags_are_optional() {
        let mut w = Writer::new();
        w.u8(3);
        w.varint(5);
        w.utf("minecraft:block.grass.break");
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_stop_sound_packet(&mut r).unwrap();
        assert_eq!(s.source, Some(5));
        assert_eq!(s.event.as_deref(), Some("minecraft:block.grass.break"));
        let mut w = Writer::new();
        w.u8(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_stop_sound_packet(&mut r).unwrap();
        assert_eq!(s.source, None);
        assert_eq!(s.event, None);
    }
}