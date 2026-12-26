//! Tracking of remote entities (players/mobs) from 26.4 play packets.
use crate::error::Result;
use crate::io::Reader;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Entity {
    pub id: i32,
    pub uuid: [u8; 16],
    pub kind: i32,
    pub pos: [f64; 3],
    /// Server target position that `pos` eases toward (see `smooth`).
    pub goal_pos: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub goal_yaw: f32,
    pub pitch: f32,
    pub goal_pitch: f32,
    pub head_yaw: f32,
    pub goal_head_yaw: f32,
    pub on_ground: bool,
    /// Ticks of red hurt flash remaining (from ClientboundEntityEvent 2).
    pub hurt_ticks: u8,
    /// Ticks of death animation remaining (from ClientboundEntityEvent 3).
    pub death_ticks: u8,
    /// Entity shared flags (SynchedEntityData index 0): 0x01 on fire, 0x02 crouching,
    /// 0x04 sprinting, 0x08 swimming, 0x10 invisible, 0x20 glowing, 0x40 fall flying.
    pub shared_flags: u8,
    /// Ticks of arm swing animation remaining (from ClientboundAnimate 3).
    pub swing_ticks: u8,
    /// True when the offhand arm is the one swinging.
    pub swing_offhand: bool,
    /// For item entities (SynchedEntityData index 8): (item registry id, count).
    pub item: Option<(u32, i32)>,
    /// Equipment from ClientboundSetEquipment, indexed by EquipmentSlot ordinal:
    /// 0 mainhand, 1 offhand, 2 feet, 3 legs, 4 chest, 5 head. (item registry id, count)
    pub equipment: [Option<(u32, i32)>; 6],
    /// Index 16 serializer 8 (AgeableMob/zombie baby flag).
    pub baby: bool,
    /// AbstractCubeMob size (Slime/MagmaCube index 18, serializer 1), clamped to 1..=127.
    pub slime_size: Option<i32>,
    /// Sheep wool byte (index 18, serializer 0): low nibble is DyeColor id, 0x10 = sheared.
    pub sheep_wool: Option<u8>,
}

#[derive(Default)]
pub struct Entities {
    pub map: HashMap<i32, Entity>,
    /// Entities flying toward a collector after ClientboundTakeItemEntity: id -> (target, ticks left).
    pickup: HashMap<i32, ([f64; 3], u8)>,
}

impl Entities {
    /// Starts the pickup animation for an item entity: it eases toward `target` over 12 ticks,
    /// then is removed.
    pub fn start_pickup(&mut self, id: i32, target: [f64; 3]) {
        if self.map.contains_key(&id) {
            self.pickup.insert(id, (target, 12));
        }
    }

    /// Number of entities currently playing the pickup animation (for tests/logs).
    pub fn picking_up(&self) -> usize { self.pickup.len() }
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
        self.map.insert(id, Entity {
            id, uuid, kind, pos: [x, y, z], goal_pos: [x, y, z], velocity,
            yaw, goal_yaw: yaw, pitch, goal_pitch: pitch, head_yaw, goal_head_yaw: head_yaw,
            ..Default::default()
        });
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
            for i in 0..3 { e.goal_pos[i] += delta[i]; }
            // vec_delta accumulates `steps` server ticks, so this is the per-tick velocity.
            let steps = (props >> 1).max(1) as f64;
            e.velocity = [delta[0] / steps, delta[1] / steps, delta[2] / steps];
            if let Some(y) = yaw { e.goal_yaw = y; }
            if let Some(p) = pitch { e.goal_pitch = p; }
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
            e.goal_yaw = yaw;
            e.goal_pitch = pitch;
            e.on_ground = on_ground;
        }
        Ok(())
    }

    /// ClientboundSetEntityMotionPacket (104) and ClientboundAddEntityMotionPacket (2):
    /// entity id followed by an LpVec3 velocity/impulse.
    pub fn set_motion(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let v = lp_vec3(r)?;
        if let Some(e) = self.map.get_mut(&id) {
            e.velocity = v;
        }
        Ok(())
    }

    /// ClientboundEntityPositionSyncPacket (36): id, PositionPath, yaw, pitch, head yaw, onGround.
    /// PositionPath type 0 (Linear) is a single Vec3 end position; type 1 (Stepped) is a list of
    /// Vec3 + tick offset steps followed by a startImmediately flag.
    pub fn position_sync(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let kind = r.read_varint()?;
        let pos = match kind {
            0 => [r.read_f64()?, r.read_f64()?, r.read_f64()?],
            1 => {
                let count = r.read_varint()?.clamp(0, 256);
                let mut last = [0.0f64; 3];
                for _ in 0..count {
                    last = [r.read_f64()?, r.read_f64()?, r.read_f64()?];
                    let _tick = r.read_varint()?;
                }
                let _start = r.read_bool()?;
                last
            }
            other => return Err(crate::error::Error::Protocol(format!("unknown position path type {other}"))),
        };
        let yaw = r.read_f32()?;
        let pitch = r.read_f32()?;
        let head_yaw = r.read_f32()?;
        let on_ground = r.read_bool()?;
        if let Some(e) = self.map.get_mut(&id) {
            e.pos = pos;
            e.goal_pos = pos;
            e.velocity = [0.0; 3];
            e.yaw = yaw;
            e.goal_yaw = yaw;
            e.pitch = pitch;
            e.goal_pitch = pitch;
            e.head_yaw = head_yaw;
            e.goal_head_yaw = head_yaw;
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
                if rel(0) { e.goal_pos[0] + x } else { x },
                if rel(1) { e.goal_pos[1] + y } else { y },
                if rel(2) { e.goal_pos[2] + z } else { z },
            ];
            e.goal_pos = e.pos;
            e.velocity = [
                if rel(5) { e.velocity[0] + dx } else { dx },
                if rel(6) { e.velocity[1] + dy } else { dy },
                if rel(7) { e.velocity[2] + dz } else { dz },
            ];
            e.yaw = if rel(3) { e.yaw + y_rot } else { y_rot };
            e.pitch = if rel(4) { e.pitch + x_rot } else { x_rot };
            e.goal_yaw = e.yaw;
            e.goal_pitch = e.pitch;
            e.on_ground = on_ground;
        }
        Ok(())
    }

    pub fn head_rot(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let head_yaw = angle(r.read_u8()?);
        if let Some(e) = self.map.get_mut(&id) {
            e.goal_head_yaw = head_yaw;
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
            e.swing_ticks = e.swing_ticks.saturating_sub(1);
        }
        let mut done = Vec::new();
        for (id, (target, ticks)) in self.pickup.iter_mut() {
            *ticks = ticks.saturating_sub(1);
            if let Some(e) = self.map.get_mut(id) {
                for i in 0..3 { e.pos[i] += (target[i] - e.pos[i]) * 0.35; }
                e.goal_pos = e.pos;
                e.velocity = [0.0; 3];
            }
            if *ticks == 0 { done.push(*id); }
        }
        for id in done {
            self.pickup.remove(&id);
            self.map.remove(&id);
        }
    }

    /// ClientboundAnimate (play id 3): VarInt entity id, u8 action.
    /// 0 = swing main hand, 1 = swing offhand, 2 = wake up, 3 = crit, 4 = magic crit.
    pub fn animate(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let action = r.read_u8()?;
        if let Some(e) = self.map.get_mut(&id) {
            match action {
                0 | 3 | 4 => { e.swing_ticks = 6; e.swing_offhand = false; }
                1 => { e.swing_ticks = 6; e.swing_offhand = true; }
                _ => {}
            }
        }
        Ok(())
    }

    /// ClientboundSetEntityData (play id 102): int entity id, then entries of
    /// u8 index (0xFF terminates), VarInt serializer id and serializer value.
    /// Decodes all 44 26.4 EntityDataSerializers. Index 0 is the shared-flags byte,
    /// index 8 is the item entity's ItemStack, index 16 the baby flag, index 18 the
    /// sheep wool byte or cube mob size. Unknown serializers stop parsing the packet.
    pub fn set_entity_data(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let kind_name = self.map.get(&id)
            .and_then(|e| crate::builtin::entity_type_name(e.kind as u32));
        loop {
            let index = r.read_u8()?;
            if index == 0xFF { break; }
            let serializer = r.read_varint()?;
            match serializer {
                0 => {
                    let flags = r.read_u8()?;
                    if index == 0 {
                        if let Some(e) = self.map.get_mut(&id) { e.shared_flags = flags; }
                    } else if index == 18 && kind_name == Some("minecraft:sheep") {
                        if let Some(e) = self.map.get_mut(&id) { e.sheep_wool = Some(flags); }
                    }
                }
                1 => {
                    let value = r.read_varint()?;
                    if index == 18 && matches!(kind_name, Some("minecraft:slime") | Some("minecraft:magma_cube")) {
                        if let Some(e) = self.map.get_mut(&id) { e.slime_size = Some(value.clamp(1, 127)); }
                    }
                }
                12 | 14 | 15 | 19 | 20 | 42 | 43 => { r.read_varint()?; }
                2 => { r.read_varlong()?; }
                3 => { r.read_f32()?; }
                4 => { r.read_utf(32767)?; }
                5 => { crate::nbt::read_component(r)?; }
                6 => {
                    if r.read_bool()? { crate::nbt::read_component(r)?; }
                }
                7 => {
                    match crate::items::read_item_stack(r) {
                        Ok(stack) => {
                            if index == 8 {
                                if let Some(e) = self.map.get_mut(&id) {
                                    e.item = if stack.is_empty() { None } else { Some((stack.item_id as u32, stack.count)) };
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                8 => {
                    let value = r.read_bool()?;
                    if index == 16 {
                        if let Some(e) = self.map.get_mut(&id) { e.baby = value; }
                    }
                }
                9 => { let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?); }
                10 => { r.read_i64()?; }
                11 => { if r.read_bool()? { r.read_i64()?; } }
                13 => { if r.read_bool()? { let _ = r.read_uuid()?; } }
                16 => { if crate::items::read_particle(r, 0).is_err() { break; } }
                17 => {
                    let count = r.read_varint()?;
                    if !(0..=65536).contains(&count) { break; }
                    let mut failed = false;
                    for _ in 0..count {
                        if crate::items::read_particle(r, 0).is_err() { failed = true; break; }
                    }
                    if failed { break; }
                }
                18 => { r.read_varint()?; r.read_varint()?; r.read_varint()?; }
                21..=32 | 34..=38 => { r.read_varint()?; }
                33 => {
                    if r.read_bool()? { r.read_utf(32767)?; r.read_i64()?; }
                }
                39 => { let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?); }
                40 => { let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?); }
                41 => {
                    if crate::items::read_resolvable_profile(r).is_err() { break; }
                    if crate::items::read_player_skin_patch(r).is_err() { break; }
                }
                _ => break,
            }
        }
        Ok(())
    }


    /// ClientboundSetEquipment (play id 105): VarInt entity id, then byte
    /// (EquipmentSlot ordinal, high bit set to continue) followed by an ItemStack.
    pub fn set_equipment(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        loop {
            let slot = r.read_u8()?;
            let stack = crate::items::read_item_stack(r)?;
            if slot & 0x7F <= 5 {
                if let Some(e) = self.map.get_mut(&id) {
                    e.equipment[(slot & 0x7F) as usize] = if stack.is_empty() { None } else { Some((stack.item_id as u32, stack.count)) };
                }
            }
            if slot & 0x80 == 0 { break; }
        }
        Ok(())
    }

    /// ClientboundMoveMinecartAlongTrackPacket (play id 57): VarInt entity id, then a list of
    /// MinecartStep { position: Vec3, movement: Vec3, yRot: byte, xRot: byte, weight: f32 }.
    /// The final step becomes the entity's goal position; large jumps snap.
    pub fn move_minecart(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.read_varint()?;
        let count = r.read_varint()?.clamp(0, 512) as usize;
        let mut last: Option<([f64; 3], [f64; 3], f32, f32)> = None;
        for _ in 0..count {
            let pos = [r.read_f64()?, r.read_f64()?, r.read_f64()?];
            let mv = [r.read_f64()?, r.read_f64()?, r.read_f64()?];
            let yr = angle(r.read_u8()?);
            let xr = angle(r.read_u8()?);
            let _weight = r.read_f32()?;
            last = Some((pos, mv, yr, xr));
        }
        if let Some((pos, mv, yr, xr)) = last {
            if let Some(e) = self.map.get_mut(&id) {
                let dx = pos[0] - e.pos[0];
                let dy = pos[1] - e.pos[1];
                let dz = pos[2] - e.pos[2];
                if dx * dx + dy * dy + dz * dz > 9.0 {
                    e.pos = pos;
                }
                e.goal_pos = pos;
                e.goal_yaw = yr;
                e.goal_pitch = xr;
                e.velocity = mv;
            }
        }
        Ok(())
    }

    /// Ease render position/rotation toward server targets (exponential smoothing per frame).
    pub fn smooth(&mut self, dt: f64) {
        if dt <= 0.0 { return; }
        let k = (1.0 - (-dt * 16.0).exp()) as f32;
        let kp = k as f64;
        for e in self.map.values_mut() {
            let mut jump = 0.0f64;
            for i in 0..3 {
                let d = e.goal_pos[i] - e.pos[i];
                jump += d * d;
                e.pos[i] += d * kp;
            }
            if jump > 64.0 { e.pos = e.goal_pos; }
            e.yaw += shortest_angle(e.goal_yaw - e.yaw) * k;
            e.pitch += (e.goal_pitch - e.pitch) * k;
            e.head_yaw += shortest_angle(e.goal_head_yaw - e.head_yaw) * k;
        }
    }
}

/// Signed shortest rotation from `delta` degrees to the (-180, 180] range.
fn shortest_angle(delta: f32) -> f32 {
    let mut d = delta % 360.0;
    if d > 180.0 { d -= 360.0; }
    if d < -180.0 { d += 360.0; }
    d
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
        assert!((e.goal_pos[0] - 2.0).abs() < 1e-6);
        assert!((e.pos[0] - 1.0).abs() < 1e-6, "render position eases toward the goal");
        assert!((e.velocity[0] - 1.0).abs() < 1e-6);
        assert!(e.on_ground);
        for _ in 0..40 { ents.smooth(0.1); }
        let e = ents.map.get(&1).unwrap();
        assert!((e.pos[0] - 2.0).abs() < 1e-4);
        // remove id 1
        ents.remove_all(&mut Reader::new(&[1u8, 1u8])).unwrap();
        assert!(ents.map.is_empty());
    }

    #[test]
    fn move_minecart_along_track_updates_goal() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // id=1, two steps: (4,5,6) then (8,9,10) with yaw byte 64 (90deg), pitch byte 128 (180deg), weight 1.0
        let mut b = vec![1u8, 2u8];
        for (i, step) in [([4.0f64, 5.0, 6.0], [0.1, 0.0, 0.0]), ([8.0, 9.0, 10.0], [0.2, 0.0, 0.0])].iter().enumerate() {
            for v in [step.0[0], step.0[1], step.0[2], step.1[0], step.1[1], step.1[2]] { b.extend_from_slice(&v.to_be_bytes()); }
            b.push(if i == 0 { 0 } else { 64 });
            b.push(128);
            b.extend_from_slice(&1.0f32.to_be_bytes());
        }
        ents.move_minecart(&mut Reader::new(&b)).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert_eq!(e.goal_pos, [8.0, 9.0, 10.0]);
        assert_eq!(e.pos, [8.0, 9.0, 10.0], "large jump snaps the render position");
        assert!((e.goal_yaw - 90.0).abs() < 1e-4);
        assert!((e.goal_pitch.abs() - 180.0).abs() < 1e-4);
        assert_eq!(e.velocity, [0.2, 0.0, 0.0]);
    }

    #[test]
    fn pickup_animation_moves_and_removes_entity() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        assert!(ents.map.contains_key(&1));
        ents.start_pickup(1, [11.0, 2.0, 3.0]);
        assert_eq!(ents.picking_up(), 1);
        ents.tick();
        let e = ents.map.get(&1).unwrap();
        assert!(e.pos[0] > 1.0 && e.pos[0] < 11.0, "item eases toward collector, got {}", e.pos[0]);
        assert_eq!(e.goal_pos, e.pos);
        for _ in 0..11 { ents.tick(); }
        assert!(!ents.map.contains_key(&1), "item entity removed after pickup animation");
        assert_eq!(ents.picking_up(), 0);
        // Unknown ids are ignored safely.
        ents.start_pickup(99, [0.0; 3]);
        assert_eq!(ents.picking_up(), 0);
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
    fn set_motion_updates_velocity_and_position_sync_moves_entity() {
        let mut ents = Entities::default();
        let mut w = crate::io::Writer::new();
        w.varint(7); w.uuid(&[9; 16]); w.varint(0);
        w.f64(1.0); w.f64(2.0); w.f64(3.0);
        w.u8(0); w.u8(0); w.u8(0); w.u8(0); w.u8(0); w.u8(0); w.u8(0); w.varint(0);
        let bytes = w.into_vec();
        ents.add(&mut Reader::new(&bytes)).unwrap();
        let mut m = crate::io::Writer::new();
        m.varint(7); m.u8(1); m.u8(0); m.u8(0); m.u8(0); m.u8(0); m.u8(0);
        let mb = m.into_vec();
        ents.set_motion(&mut Reader::new(&mb)).unwrap();
        assert_eq!(ents.map[&7].velocity, [-1.0, -1.0, -1.0]);
        let mut s = crate::io::Writer::new();
        s.varint(7); s.varint(0); s.f64(10.0); s.f64(20.0); s.f64(30.0);
        s.f32(90.0); s.f32(10.0); s.f32(45.0); s.bool(true);
        let sb = s.into_vec();
        ents.position_sync(&mut Reader::new(&sb)).unwrap();
        let e = &ents.map[&7];
        assert_eq!(e.pos, [10.0, 20.0, 30.0]);
        assert_eq!(e.goal_pos, [10.0, 20.0, 30.0]);
        assert_eq!(e.yaw, 90.0);
        assert!(e.on_ground);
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

    #[test]
    fn smooth_rotates_shortest_way_and_snaps_big_jumps() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // yaw 90 -> ~99.84 degrees (one byte step), pitch 0
        ents.move_rot(&mut Reader::new(&[1u8, 1, 71, 0])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().yaw, 90.0);
        ents.smooth(0.05);
        let y = ents.map.get(&1).unwrap().yaw;
        assert!(y > 90.0 && y < 99.84, "got {y}");
        // teleport far away snaps immediately instead of dragging across the world
        let mut w = crate::io::Writer::new();
        w.varint(1);
        for v in [100.0, 64.0, 100.0, 0.0, 0.0, 0.0] { w.f64(v); }
        w.f32(0.0); w.f32(0.0); w.i32(0); w.bool(false);
        let bytes = w.into_vec();
        ents.teleport(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().pos[0], 100.0);
        assert_eq!(ents.map.get(&1).unwrap().yaw, 0.0);
        ents.smooth(0.05);
        assert_eq!(ents.map.get(&1).unwrap().pos[0], 100.0);
    }

    #[test]
    fn entity_data_reads_shared_flags() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // entity 1: index 0, serializer 0 (byte), flags 0x12, terminator
        ents.set_entity_data(&mut Reader::new(&[1u8, 0, 0, 0x12, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x12);
        // int entry (index 5, serializer 1) is skipped before the flags entry
        ents.set_entity_data(&mut Reader::new(&[1u8, 5, 1, 7, 0, 0, 0x08, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x08);
    }

    #[test]
    fn animate_sets_swing_timer_on_main_or_offhand() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        ents.animate(&mut Reader::new(&[1u8, 0])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().swing_ticks, 6);
        assert!(!ents.map.get(&1).unwrap().swing_offhand);
        ents.animate(&mut Reader::new(&[1u8, 1])).unwrap();
        assert!(ents.map.get(&1).unwrap().swing_offhand);
        for _ in 0..2 { ents.tick(); }
        assert_eq!(ents.map.get(&1).unwrap().swing_ticks, 4);
        ents.animate(&mut Reader::new(&[1u8, 2])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().swing_ticks, 4);
    }
    #[test]
    fn entity_data_reads_item_stack_at_index_8() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // entity 1: index 8, serializer 7 (item stack): count 3, item id 2, empty patch, terminator
        ents.set_entity_data(&mut Reader::new(&[1u8, 8, 7, 3, 2, 0, 0, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().item, Some((2, 3)));
        // empty stack clears the tracked item
        ents.set_entity_data(&mut Reader::new(&[1u8, 8, 7, 0, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().item, None);
    }
    #[test]
    fn set_equipment_reads_slots_and_continues() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // entity 1: feet slot (2 | 0x80) iron boots id 6 count 1; head slot (5) empty (count 0)
        ents.set_equipment(&mut Reader::new(&[1u8, 2 | 0x80, 1, 6, 0, 0, 5, 0])).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert_eq!(e.equipment[2], Some((6, 1)));
        assert_eq!(e.equipment[5], None);
        assert_eq!(e.equipment[0], None);
    }

    fn add_packet_kind(kind: u32) -> Vec<u8> {
        let mut b = vec![1u8];
        b.extend_from_slice(&[7u8; 16]);
        let mut w = crate::io::Writer::new();
        w.varint(kind as i32);
        b.extend_from_slice(&w.into_vec());
        b.extend_from_slice(&1.0f64.to_be_bytes());
        b.extend_from_slice(&2.0f64.to_be_bytes());
        b.extend_from_slice(&3.0f64.to_be_bytes());
        b.push(0);
        b.push(64);
        b.push(64);
        b.push(0xC0);
        b.push(0);
        b
    }

    #[test]
    fn entity_data_reads_sheep_wool_and_cube_mob_size() {
        let mut ents = Entities::default();
        let pkt = add_packet_kind(crate::builtin::entity_type_id("minecraft:sheep").unwrap());
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // index 18, byte serializer: color 10 with the sheared bit set
        ents.set_entity_data(&mut Reader::new(&[1u8, 18, 0, 0x1A, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().sheep_wool, Some(0x1A));
        ents.set_entity_data(&mut Reader::new(&[1u8, 18, 0, 0x03, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().sheep_wool, Some(0x03));

        // index 18 on a non-sheep entity is a plain byte and must not touch wool
        let mut bat = Entities::default();
        bat.add(&mut Reader::new(&add_packet())).unwrap();
        bat.set_entity_data(&mut Reader::new(&[1u8, 18, 0, 0x2A, 255])).unwrap();
        assert_eq!(bat.map.get(&1).unwrap().sheep_wool, None);

        let mut slime = Entities::default();
        let pkt = add_packet_kind(crate::builtin::entity_type_id("minecraft:slime").unwrap());
        slime.add(&mut Reader::new(&pkt)).unwrap();
        slime.set_entity_data(&mut Reader::new(&[1u8, 18, 1, 3, 255])).unwrap();
        assert_eq!(slime.map.get(&1).unwrap().slime_size, Some(3));
        // 200 clamps to 127, 0 clamps to the minimum size 1
        slime.set_entity_data(&mut Reader::new(&[1u8, 18, 1, 200, 1, 255])).unwrap();
        assert_eq!(slime.map.get(&1).unwrap().slime_size, Some(127));
        slime.set_entity_data(&mut Reader::new(&[1u8, 18, 1, 0, 255])).unwrap();
        assert_eq!(slime.map.get(&1).unwrap().slime_size, Some(1));

        let mut magma = Entities::default();
        let pkt = add_packet_kind(crate::builtin::entity_type_id("minecraft:magma_cube").unwrap());
        magma.add(&mut Reader::new(&pkt)).unwrap();
        magma.set_entity_data(&mut Reader::new(&[1u8, 18, 1, 2, 255])).unwrap();
        assert_eq!(magma.map.get(&1).unwrap().slime_size, Some(2));
    }

    #[test]
    fn entity_data_reads_baby_flag_and_optional_uuid() {
        let mut ents = Entities::default();
        let pkt = add_packet_kind(crate::builtin::entity_type_id("minecraft:zombie").unwrap());
        ents.add(&mut Reader::new(&pkt)).unwrap();
        let mut data = vec![1u8, 16, 8, 1, 20, 13, 1];
        data.extend_from_slice(&[0xAB; 16]);
        data.extend_from_slice(&[21, 13, 0, 0, 0, 0x21, 255]);
        ents.set_entity_data(&mut Reader::new(&data)).unwrap();
        let e = ents.map.get(&1).unwrap();
        assert!(e.baby);
        assert_eq!(e.shared_flags, 0x21);
        ents.set_entity_data(&mut Reader::new(&[1u8, 16, 8, 0, 255])).unwrap();
        assert!(!ents.map.get(&1).unwrap().baby);
    }

    #[test]
    fn entity_data_skips_particles_and_resolvable_profiles() {
        let mut ents = Entities::default();
        let pkt = add_packet();
        ents.add(&mut Reader::new(&pkt)).unwrap();
        // single particle (angry_villager id 0 has no payload) then flags
        ents.set_entity_data(&mut Reader::new(&[1u8, 20, 16, 0, 0, 0, 0x05, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x05);
        // a list of two simple particles then flags
        ents.set_entity_data(&mut Reader::new(&[1u8, 20, 17, 2, 0, 0, 0, 0, 0x77, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x77);
        // ResolvableProfile Partial (no name, no uuid, empty properties) + empty skin patch
        ents.set_entity_data(&mut Reader::new(&[
            1u8, 20, 41, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x33, 255,
        ])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x33);
        // unknown serializer stops parsing without touching the earlier entries
        ents.set_entity_data(&mut Reader::new(&[1u8, 0, 0, 0x11, 30, 99, 7, 255])).unwrap();
        assert_eq!(ents.map.get(&1).unwrap().shared_flags, 0x11);
    }
}
