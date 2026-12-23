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
    /// Ticks of red hurt flash remaining (from ClientboundEntityEvent 2).
    pub hurt_ticks: u8,
    /// Ticks of death animation remaining (from ClientboundEntityEvent 3).
    pub death_ticks: u8,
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
        self.map.insert(id, Entity { id, uuid, kind, pos: [x, y, z], velocity, yaw, pitch, head_yaw, on_ground: false, hurt_ticks: 0, death_ticks: 0 });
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

    /// ClientboundTeleportEntityPacket: absolute/relative position, velocity and rotation.
    /// Relative mask bits: X=0, Y=1, Z=2, Y_ROT=3, X_ROT=4, DELTA_X=5, DELTA_Y=6, DELTA_Z=7, ROTATE_DELTA=8.
    pub fn teleport(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let x = r.read_f64()?;
        let y = r.read_f64()?;
        let z = r.read_f64()?;
        let dx = r.read_f64()?;
        let dy = r.read_f64()?;
        let dz = r.read_f64()?;
        let y_rot = r.read_f32()?;
        let x_rot = r.read_f32()?;
        let mask = r.read_i32()? as u32;
        let on_ground = r.read_bool()?;
        if let Some(e) = self.map.get_mut(&id) {
            let rel = |bit: u32| mask & (1 << bit) != 0;
            e.pos = [
                if rel(0) { e.pos[0] + x } else { x },
                if rel(1) { e.pos[1] + y } else { y },
                if rel(2) { e.pos[2] + z } else { z },
            ];
            e.velocity = [
                if rel(5) { e.velocity[0] + dx } else { dx },
                if rel(6) { e.velocity[1] + dy } else { dy },
                if rel(7) { e.velocity[2] + dz } else { dz },
            ];
            e.yaw = if rel(3) { e.yaw + y_rot } else { y_rot };
            e.pitch = if rel(4) { e.pitch + x_rot } else { x_rot };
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

    /// ClientboundEntityEventPacket: int entityId, byte eventId. 2 = hurt flash, 3 = death.
    pub fn event(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_i32()?;
        let ev = r.read_u8()? as i8;
        if let Some(e) = self.map.get_mut(&id) {
            match ev {
                2 => e.hurt_ticks = 10,
                3 => e.death_ticks = 20,
                _ => {}
            }
        }
        Ok(())
    }

    /// Advance per-entity animation timers by one server tick.
    pub fn tick(&mut self) {
        for e in self.map.values_mut() {
            e.hurt_ticks = e.hurt_ticks.saturating_sub(1);
            e.death_ticks = e.death_ticks.saturating_sub(1);
        }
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
    fn teleport_absolute_and_relative() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // absolute teleport to (10, 11, 12), velocity (0, -1, 0), yaw 45, pitch 0, onGround=true
        let mut p = vec![1u8];
        for v in [10.0f64, 11.0, 12.0, 0.0, -1.0, 0.0] { p.extend_from_slice(&v.to_be_bytes()); }
        p.extend_from_slice(&45.0f32.to_be_bytes());
        p.extend_from_slice(&0.0f32.to_be_bytes());
        p.extend_from_slice(&0i32.to_be_bytes());
        p.push(1);
        ents.teleport(&mut Reader::new(&p)).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert_eq!(e.pos, [10.0, 11.0, 12.0]);
        assert_eq!(e.velocity, [0.0, -1.0, 0.0]);
        assert!((e.yaw - 45.0).abs() < 1e-6);
        assert!(e.on_ground);
        // relative X only: mask bit0 = 1, y/yaw absolute
        let mut q = vec![1u8];
        for v in [2.0f64, 0.0, 0.0, 0.0, 0.0, 0.0] { q.extend_from_slice(&v.to_be_bytes()); }
        q.extend_from_slice(&(-90.0f64 as f32).to_be_bytes());
        q.extend_from_slice(&0.0f32.to_be_bytes());
        q.extend_from_slice(&1i32.to_be_bytes());
        q.push(0);
        ents.teleport(&mut Reader::new(&q)).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert_eq!(e.pos, [12.0, 0.0, 0.0]);
        assert!((e.yaw + 90.0).abs() < 1e-6);
        assert!(!e.on_ground);
    }

    #[test]
    fn lp_vec3_zero_and_linear() {
        assert_eq!(lp_vec3(&mut Reader::new(&[0u8])).unwrap(), [0.0, 0.0, 0.0]);
        // lowest=1 (scale 1), middle=0, highest=0 -> x component of buffer >> 3 is 0 -> -1
        assert_eq!(lp_vec3(&mut Reader::new(&[1u8, 0, 0, 0, 0, 0])).unwrap()[0], -1.0);
    }

    #[test]
    fn entity_event_sets_hurt_and_death_timers() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // int entityId=1, byte event=2 (hurt)
        ents.event(&mut Reader::new(&[0, 0, 0, 1, 2])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().hurt_ticks, 10);
        for _ in 0..3 { ents.tick(); }
        assert_eq!(ents.map.get(&1).unwrap().hurt_ticks, 7);
        ents.event(&mut Reader::new(&[0, 0, 0, 1, 3])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().death_ticks, 20);
        for _ in 0..25 { ents.tick(); }
        assert_eq!(ents.map.get(&1).unwrap().death_ticks, 0);
        // unknown id is ignored
        ents.event(&mut Reader::new(&[0, 0, 0, 9, 2])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().hurt_ticks, 0);
    }
}
