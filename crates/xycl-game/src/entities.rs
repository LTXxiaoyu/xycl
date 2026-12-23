//! Tracking of remote entities (players/mobs) from 26.4 play packets.
use crate::error::Result;
use crate::io::Reader;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: i32,
    pub uuid: [u8; 16],
    pub kind: i32,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
}

#[derive(Default)]
pub struct Entities {
    pub map: HashMap<i32, Entity>,
}

fn angle(b: u8) -> f32 {
    (b as i8 as f32) * 360.0 / 256.0
}

/// LpVec3 (net.minecraft.network.LpVec3): compact lossy vector used for entity motion.
fn lp_vec3(r: &mut Reader<'_>) -> Result<[f64; 3]> {
    let lowest = r.read_u8()?;
    if lowest == 0 {
        return Ok([0.0; 3]);
    }
    let middle = r.read_u8()? as u64;
    let highest = r.read_i32()? as u32 as u64;
    let buffer = (highest << 16) | (middle << 8) | lowest as u64;
    let mut scale = (lowest & 3) as u64;
    if lowest & 4 != 0 {
        scale |= (r.read_varint()? as u32 as u64) << 2;
    }
    let unpack = |v: u64| -> f64 { ((v & 0x7FFF).min(32766)) as f64 * 2.0 / 32766.0 - 1.0 };
    let s = scale as f64;
    Ok([unpack(buffer >> 3) * s, unpack(buffer >> 18) * s, unpack(buffer >> 33) * s])
}

/// VecDelta quantized entity movement (1/4096 block units).
fn vec_delta(r: &mut Reader<'_>, steps: i32) -> Result<[f64; 3]> {
    if steps > 0 {
        let _start_immediately = r.read_bool()?;
        let mut acc = [0i32; 3];
        for _ in 0..steps.min(256) {
            let _ticks = r.read_varint()?;
            acc[0] += r.read_i16()? as i32;
            acc[1] += r.read_i16()? as i32;
            acc[2] += r.read_i16()? as i32;
        }
        Ok([acc[0] as f64 / 4096.0, acc[1] as f64 / 4096.0, acc[2] as f64 / 4096.0])
    } else {
        Ok([
            r.read_i16()? as f64 / 4096.0,
            r.read_i16()? as f64 / 4096.0,
            r.read_i16()? as f64 / 4096.0,
        ])
    }
}

impl Entities {
    pub fn add(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let uuid = r.read_uuid()?;
        let kind = r.read_varint()?;
        let x = r.read_f64()?;
        let y = r.read_f64()?;
        let z = r.read_f64()?;
        let velocity = lp_vec3(r)?;
        let pitch = angle(r.read_u8()?);
        let yaw = angle(r.read_u8()?);
        let head_yaw = angle(r.read_u8()?);
        let _data = r.read_varint()?;
        self.map.insert(id, Entity { id, uuid, kind, pos: [x, y, z], velocity, yaw, pitch, head_yaw, on_ground: false });
        Ok(())
    }

    pub fn remove_all(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let count = r.read_varint()?;
        for _ in 0..count.clamp(0, 4096) {
            let id = r.read_varint()?;
            self.map.remove(&id);
        }
        Ok(())
    }

    pub fn move_pos(&mut self, r: &mut Reader<'_>, has_rot: bool) -> Result<()> {
        let id = r.read_varint()?;
        let props = r.read_varint()?;
        let delta = vec_delta(r, props >> 1)?;
        let on_ground = props & 1 != 0;
        let (yaw, pitch) = if has_rot { (Some(angle(r.read_u8()?)), Some(angle(r.read_u8()?))) } else { (None, None) };
        if let Some(e) = self.map.get_mut(&id) {
            for i in 0..3 { e.pos[i] += delta[i]; }
            if let Some(y) = yaw { e.yaw = y; }
            if let Some(p) = pitch { e.pitch = p; }
            e.on_ground = on_ground;
        }
        Ok(())
    }

    pub fn move_rot(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let on_ground = r.read_bool()?;
        let yaw = angle(r.read_u8()?);
        let pitch = angle(r.read_u8()?);
        if let Some(e) = self.map.get_mut(&id) {
            e.yaw = yaw;
            e.pitch = pitch;
            e.on_ground = on_ground;
        }
        Ok(())
    }

    pub fn head_rot(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let head_yaw = angle(r.read_u8()?);
        if let Some(e) = self.map.get_mut(&id) {
            e.head_yaw = head_yaw;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn add_packet() -> Vec<u8> {
        let mut b = vec![1u8]; // entity id varint
        b.extend_from_slice(&[7u8; 16]); // uuid
        b.push(10); // kind
        b.extend_from_slice(&1.0f64.to_be_bytes());
        b.extend_from_slice(&2.0f64.to_be_bytes());
        b.extend_from_slice(&3.0f64.to_be_bytes());
        b.push(0); // zero LpVec3
        b.push(64); // pitch 90
        b.push(64); // yaw 90
        b.push(0xC0); // head yaw -90
        b.push(0); // data
        b
    }

    #[test]
    fn add_and_move_entity() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert_eq!(e.pos, [1.0, 2.0, 3.0]);
        assert_eq!(e.kind, 10);
        assert!((e.yaw - 90.0).abs() < 1e-3);
        assert!((e.head_yaw + 90.0).abs() < 1e-3);
        // id=1, properties=1 (on ground, linear delta of 4096 units = 1 block)
        let mv = [1u8, 1u8, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        ents.move_pos(&mut Reader::new(&mv), false).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert!((e.pos[0] - 2.0).abs() < 1e-6);
        assert!(e.on_ground);
        // remove id 1
        ents.remove_all(&mut Reader::new(&[1u8, 1u8])).unwrap();
        assert!(ents.map.is_empty());
    }

    #[test]
    fn lp_vec3_zero_and_linear() {
        assert_eq!(lp_vec3(&mut Reader::new(&[0u8])).unwrap(), [0.0, 0.0, 0.0]);
        // lowest=1 (scale 1), middle=0, highest=0 -> x component of buffer >> 3 is 0 -> -1
        assert_eq!(lp_vec3(&mut Reader::new(&[1u8, 0, 0, 0, 0, 0])).unwrap()[0], -1.0);
    }
}

