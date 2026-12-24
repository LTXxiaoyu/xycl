//! Client-side particle decoding, simulation and bookkeeping (26.4 protocol 778).
use crate::builtin;
use crate::error::Result;
use crate::io::Reader;

/// One live client particle. Units are world blocks; velocity is blocks per second.
#[derive(Debug, Clone, Copy)]
pub struct Particle {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub color: [f32; 3],
    pub size: f32,
    pub age: f32,
    pub lifetime: f32,
    /// Atlas texture path (e.g. `particle/flame`) when a real sprite exists.
    pub texture: Option<&'static str>,
}

const MAX_PARTICLES: usize = 2048;
const MAX_PER_PACKET: usize = 256;

/// Client-side particle simulation driven by server particle packets.
#[derive(Debug, Clone)]
pub struct ParticleSystem {
    particles: Vec<Particle>,
    rng: u64,
}

impl Default for ParticleSystem {
    fn default() -> Self { Self::new() }
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self { particles: Vec::new(), rng: 0x9E37_79B9_7F4A_7C15 }
    }

    pub fn clear(&mut self) { self.particles.clear(); }

    pub fn particles(&self) -> &[Particle] { &self.particles }

    pub fn len(&self) -> usize { self.particles.len() }

    pub fn is_empty(&self) -> bool { self.particles.is_empty() }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in [0, 1).
    fn uniform(&mut self) -> f64 { (self.next_u64() >> 11) as f64 / 9_007_199_254_740_992.0 }

    /// Standard normal via Box-Muller.
    fn gaussian(&mut self) -> f64 {
        let u1 = self.uniform().max(1e-12);
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    /// Advance all particles by `dt` seconds, applying gravity and drag.
    pub fn tick(&mut self, dt: f32) {
        if dt <= 0.0 { return; }
        let dt64 = dt as f64;
        for p in &mut self.particles {
            p.age += dt;
            p.vel[1] -= 9.0 * dt64;
            let drag = (1.0 - 1.8 * dt64).max(0.0);
            p.vel[0] *= drag;
            p.vel[1] *= drag;
            p.vel[2] *= drag;
            p.pos[0] += p.vel[0] * dt64;
            p.pos[1] += p.vel[1] * dt64;
            p.pos[2] += p.vel[2] * dt64;
        }
        self.particles.retain(|p| p.age < p.lifetime);
    }

    /// Spawn a burst of small debris particles around a world position (used for local block
    /// break/place feedback in single-player).
    pub fn spawn_burst(&mut self, center: [f64; 3], color: [f32; 3], count: usize, speed: f64, texture: Option<&'static str>) {
        for _ in 0..count.min(MAX_PER_PACKET) {
            let ox = (self.uniform() - 0.5) * 0.6;
            let oy = (self.uniform() - 0.5) * 0.6;
            let oz = (self.uniform() - 0.5) * 0.6;
            let vx = (self.uniform() - 0.5) * speed * 2.0;
            let vy = self.uniform() * speed;
            let vz = (self.uniform() - 0.5) * speed * 2.0;
            self.spawn(center[0] + ox, center[1] + oy, center[2] + oz, vx, vy, vz, color, 0.12, 0.5, texture);
        }
    }

    /// Spawn the visual shockwave of a server explosion at `center` with the given power.
    pub fn spawn_explosion(&mut self, center: [f64; 3], power: f32) {
        let power = power.clamp(0.5, 8.0);
        let flashes = 3usize;
        for _ in 0..flashes {
            let ox = (self.uniform() - 0.5) * 0.8;
            let oy = (self.uniform() - 0.5) * 0.5;
            let oz = (self.uniform() - 0.5) * 0.8;
            self.spawn(center[0] + ox, center[1] + oy, center[2] + oz, 0.0, 0.0, 0.0, [0.98, 0.94, 0.86], power * 1.4, 0.5, particle_texture("explosion"));
        }
        let puffs = ((power * 8.0) as usize).clamp(8, 48);
        for _ in 0..puffs {
            let angle = self.uniform() * std::f64::consts::TAU;
            let speed = power as f64 * (0.5 + self.uniform());
            let vx = angle.cos() * speed;
            let vz = angle.sin() * speed;
            let vy = (self.uniform() - 0.15) * speed * 0.9;
            let lifetime = (0.6 + self.uniform() * 0.8) as f32;
            self.spawn(center[0] + vx * 0.2, center[1] + vy * 0.2, center[2] + vz * 0.2, vx, vy, vz, [0.42, 0.42, 0.42], 0.9 + power * 0.25, lifetime, particle_texture("smoke"));
        }
        if self.particles.len() > MAX_PARTICLES {
            let drop = self.particles.len() - MAX_PARTICLES;
            self.particles.drain(0..drop);
        }
    }

    /// Decode a ClientboundLevelParticlesPacket body and spawn particles.
    /// Unsupported particle payloads make the packet a no-op (no stream desync, since
    /// the whole packet body is already buffered).
    pub fn handle_particle_packet(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let type_id = r.read_varint()?;
        let name = match builtin::particle_type_name(type_id as u32) {
            Some(n) => n,
            None => return Ok(()),
        };
        let short = name.strip_prefix("minecraft:").unwrap_or(name);
        let payload = match read_payload(r, short) {
            Some(p) => p,
            None => return Ok(()),
        };
        let _override_limiter = r.read_bool()?;
        let _always_show = r.read_bool()?;
        let x = r.read_f64()?;
        let y = r.read_f64()?;
        let z = r.read_f64()?;
        let x_dist = r.read_f32()? as f64;
        let y_dist = r.read_f32()? as f64;
        let z_dist = r.read_f32()? as f64;
        let x_speed = r.read_f32()? as f64;
        let y_speed = r.read_f32()? as f64;
        let z_speed = r.read_f32()? as f64;
        let count = r.read_varint()?;
        let randomization = r.read_varint()?;
        let (color, size, lifetime) = payload;
        let texture = particle_texture(short);
        let mut spawned = 0usize;
        if count == 0 {
            self.spawn(x, y, z, x_speed * x_dist, y_speed * y_dist, z_speed * z_dist, color, size, lifetime, texture);
            spawned = 1;
        } else {
            let n = (count.max(0) as usize).min(MAX_PER_PACKET);
            for _ in 0..n {
                let (px, py, pz, vx, vy, vz) = match randomization {
                    1 => (
                        x + self.uniform() * x_dist,
                        y + self.uniform() * y_dist,
                        z + self.uniform() * z_dist,
                        x_speed, y_speed, z_speed,
                    ),
                    2 => (
                        x + self.uniform() * x_dist,
                        y + self.uniform() * y_dist,
                        z + self.uniform() * z_dist,
                        x_speed * self.uniform(),
                        y_speed * self.uniform(),
                        z_speed * self.uniform(),
                    ),
                    _ => (
                        x + self.gaussian() * x_dist,
                        y + self.gaussian() * y_dist,
                        z + self.gaussian() * z_dist,
                        self.gaussian() * x_speed,
                        self.gaussian() * y_speed,
                        self.gaussian() * z_speed,
                    ),
                };
                self.spawn(px, py, pz, vx, vy, vz, color, size, lifetime, texture);
                spawned += 1;
            }
        }
        let _ = spawned;
        if self.particles.len() > MAX_PARTICLES {
            let drop = self.particles.len() - MAX_PARTICLES;
            self.particles.drain(0..drop);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn spawn(&mut self, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, color: [f32; 3], size: f32, lifetime: f32, texture: Option<&'static str>) {
        let jitter = 0.85 + self.uniform() * 0.3;
        let life_jitter = 0.8 + self.uniform() as f32 * 0.4;
        self.particles.push(Particle {
            pos: [x, y, z],
            vel: [vx, vy, vz],
            color: [color[0] * jitter as f32, color[1] * jitter as f32, color[2] * jitter as f32],
            size,
            age: 0.0,
            lifetime: lifetime * life_jitter,
            texture,
        });
    }
}

/// Decode the per-type payload of a particle option. Returns None if unsupported.
fn read_payload(r: &mut Reader<'_>, name: &str) -> Option<([f32; 3], f32, f32)> {
    let simple = |color: [f32; 3], size: f32, life: f32| Some((color, size, life));
    match name {
        "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" => {
            let _state = r.read_varint().ok()?;
            simple([0.62, 0.62, 0.62], 0.12, 0.7)
        }
        "geyser" | "geyser_plume" => {
            let _water = r.read_i32().ok()?;
            simple([0.55, 0.72, 0.95], 0.16, 1.1)
        }
        "geyser_base" | "geyser_poof" => {
            let _water = r.read_i32().ok()?;
            let _impulse = r.read_f32().ok()?;
            simple([0.85, 0.92, 1.0], 0.18, 1.1)
        }
        "dragon_breath" => {
            let _power = r.read_f32().ok()?;
            simple([0.75, 0.3, 0.95], 0.14, 0.8)
        }
        "dust" => {
            let color = r.read_i32().ok()?;
            let scale = r.read_f32().ok()?;
            simple(rgb(color), (0.28 * scale).clamp(0.05, 1.5), 0.8)
        }
        "dust_color_transition" => {
            let from = r.read_i32().ok()?;
            let to = r.read_i32().ok()?;
            let scale = r.read_f32().ok()?;
            let a = rgb(from);
            let b = rgb(to);
            simple([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5], (0.28 * scale).clamp(0.05, 1.5), 0.8)
        }
        "effect" | "instant_effect" => {
            let color = r.read_i32().ok()?;
            let _power = r.read_f32().ok()?;
            simple(rgb(color), 0.15, 0.7)
        }
        "entity_effect" | "tinted_leaves" | "flash" => {
            let color = r.read_i32().ok()?;
            simple(rgb(color), 0.14, 0.7)
        }
        "sculk_charge" => {
            let _roll = r.read_f32().ok()?;
            simple([0.15, 0.5, 0.6], 0.16, 0.9)
        }
        "item" => {
            crate::items::read_stack_template(r, 0).ok()?;
            simple([0.85, 0.85, 0.85], 0.12, 0.6)
        }
        "trail" => {
            let _tx = r.read_f64().ok()?;
            let _ty = r.read_f64().ok()?;
            let _tz = r.read_f64().ok()?;
            let color = r.read_i32().ok()?;
            let _duration = r.read_varint().ok()?;
            simple(rgb(color), 0.16, 0.9)
        }
        "current_down" | "bubble_column_up" => {
            let _chance = r.read_f32().ok()?;
            simple([0.45, 0.65, 0.95], 0.14, 0.8)
        }
        "shriek" => {
            let _delay = r.read_varint().ok()?;
            simple([0.1, 0.1, 0.15], 0.2, 1.0)
        }
        "vibration" => None,
        simple if !is_special(simple) => {
            let (color, size) = default_particle(simple);
            Some((color, size, 0.75))
        }
        _ => None,
    }
}

fn is_special(name: &str) -> bool {
    matches!(
        name,
        "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" | "geyser" | "geyser_base"
            | "geyser_poof" | "geyser_plume" | "dragon_breath" | "dust" | "dust_color_transition" | "effect"
            | "instant_effect" | "entity_effect" | "tinted_leaves" | "flash" | "sculk_charge" | "item" | "trail"
            | "current_down" | "bubble_column_up" | "shriek" | "vibration"
    )
}

/// Convert an ARGB/RGB packed integer into linear-ish channel floats.
fn rgb(color: i32) -> [f32; 3] {
    let r = ((color >> 16) & 0xff) as f32 / 255.0;
    let g = ((color >> 8) & 0xff) as f32 / 255.0;
    let b = (color & 0xff) as f32 / 255.0;
    [r, g, b]
}

/// Atlas sprite path (below `minecraft:`) for a payload-free particle, when the 26.4
/// client jar ships a matching texture under `textures/particle/`.
pub fn particle_texture(name: &str) -> Option<&'static str> {
    Some(match name {
        "flame" | "small_flame" => "particle/flame",
        "soul_fire_flame" => "particle/soul_fire_flame",
        "smoke" | "campfire_cosy_smoke" | "campfire_signal_smoke" => "particle/generic_0",
        "large_smoke" | "sneeze" => "particle/big_smoke_0",
        "cloud" => "particle/generic_1",
        "poof" => "particle/generic_2",
        "ash" | "white_smoke" | "white_ash" => "particle/generic_3",
        "crit" => "particle/critical_hit",
        "enchanted_hit" => "particle/enchanted_hit",
        "effect" | "instant_effect" | "entity_effect" => "particle/effect_0",
        "explosion" | "explosion_emitter" => "particle/explosion_0",
        "happy_villager" => "particle/generic_4",
        "angry_villager" | "witch" => "particle/angry",
        "heart" => "particle/heart",
        "bubble" => "particle/bubble",
        "bubble_pop" => "particle/bubble_pop_0",
        "splash" | "fishing" => "particle/splash_0",
        "dripping_water" => "particle/drip_hang",
        "falling_water" => "particle/drip_fall",
        "dripping_lava" | "falling_lava" | "landing_lava" | "lava" => "particle/lava",
        "portal" | "reverse_portal" => "particle/generic_5",
        "dripping_honey" | "falling_honey" | "landing_honey" | "falling_nectar" => "particle/drip_fall",
        "enchant" => "particle/glint",
        "nautilus" => "particle/nautilus",
        "note" => "particle/note",
        "spell" => "particle/spell_0",
        "cherry_leaves" => "particle/cherry_0",
        "pale_oak_leaves" => "particle/pale_oak_0",
        "red_poplar_leaves" => "particle/red_poplar_1",
        "orange_poplar_leaves" => "particle/orange_poplar_1",
        "yellow_poplar_leaves" => "particle/yellow_poplar_1",
        "sculk_soul" => "particle/sculk_soul_0",
        "sculk_charge_pop" => "particle/sculk_charge_pop_0",
        "sculk_charge" => "particle/sculk_charge_0",
        "sonic_boom" => "particle/sonic_boom_0",
        "sweep_attack" => "particle/sweep_0",
        "glow" | "end_rod" | "glow_squid_ink" | "electric_spark" => "particle/glow",
        "freezing" => "particle/freezing_0",
        "infested" => "particle/infested",
        "spore_blossom_air" | "falling_spore_blossom" => "particle/generic_6",
        "gust" => "particle/gust_0",
        "small_gust" => "particle/small_gust_0",
        "geyser" | "geyser_plume" => "particle/geyser_plume_01",
        "geyser_base" | "geyser_poof" => "particle/geyser_poof_01",
        "dragon_breath" => "particle/effect_0",
        "spore" => "particle/generic_7",
        _ => return None,
    })
}
/// Approximate colors for the common payload-free 26.4 particle types.
pub fn default_particle(name: &str) -> ([f32; 3], f32) {
    match name {
        "flame" | "small_flame" => ([1.0, 0.55, 0.15], 0.14),
        "soul_fire_flame" => ([0.35, 0.85, 0.95], 0.14),
        "smoke" | "large_smoke" | "campfire_cosy_smoke" | "campfire_signal_smoke" | "sneeze" => ([0.35, 0.35, 0.35], 0.2),
        "white_smoke" | "white_ash" | "cloud" | "gust" | "small_gust" | "poof" => ([0.92, 0.92, 0.92], 0.18),
        "ash" | "crimson_spore" | "warped_spore" => ([0.45, 0.42, 0.4], 0.12),
        "crit" | "enchanted_hit" | "effect_instant" => ([1.0, 0.9, 0.35], 0.14),
        "explosion" | "explosion_emitter" => ([0.95, 0.92, 0.85], 0.3),
        "end_rod" | "firework" | "totem_of_undying" => ([0.95, 0.92, 0.7], 0.14),
        "happy_villager" | "heart" => ([0.3, 0.95, 0.35], 0.14),
        "angry_villager" | "witch" => ([0.25, 0.2, 0.35], 0.14),
        "bubble" | "bubble_pop" | "splash" | "dripping_water" | "falling_water" | "fishing" => ([0.55, 0.75, 1.0], 0.12),
        "dripping_lava" | "falling_lava" | "landing_lava" | "lava" => ([1.0, 0.45, 0.05], 0.14),
        "portal" | "reverse_portal" | "dragon_breath" => ([0.55, 0.3, 0.9], 0.14),
        "dripping_honey" | "falling_honey" | "landing_honey" | "falling_nectar" => ([1.0, 0.75, 0.25], 0.14),
        "enchant" | "nautilus" | "glow" | "sculk_soul" | "sculk_charge_pop" => ([0.7, 0.55, 1.0], 0.14),
        "note" | "spell" => ([1.0, 0.95, 1.0], 0.12),
        "underwater" | "current_down" | "squid_ink" => ([0.35, 0.5, 0.85], 0.12),
        "cherry_leaves" | "red_poplar_leaves" => ([0.95, 0.65, 0.78], 0.12),
        "pale_oak_leaves" => ([0.78, 0.8, 0.72], 0.12),
        "snowflake" | "freezing" => ([0.9, 0.95, 1.0], 0.11),
        "spore_blossom_air" | "falling_spore_blossom" => ([0.95, 0.55, 0.75], 0.12),
        "glow_squid_ink" | "electric_spark" | "wax_on" | "wax_off" => ([0.45, 0.95, 0.75], 0.12),
        "sweep_attack" => ([0.95, 0.95, 0.95], 0.18),
        "sonic_boom" => ([0.2, 0.4, 0.55], 0.3),
        _ => ([0.9, 0.9, 0.9], 0.12),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn particle_packet(type_id: i32, payload: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(type_id);
        w.bytes(payload);
        w.bool(false);
        w.bool(false);
        w.f64(1.0);
        w.f64(2.0);
        w.f64(3.0);
        w.f32(0.5);
        w.f32(0.5);
        w.f32(0.5);
        w.f32(0.1);
        w.f32(0.2);
        w.f32(0.3);
        w.varint(4);
        w.varint(0);
        w.into_vec()
    }

    #[test]
    fn explosion_spawns_flash_and_smoke() {
        let mut ps = ParticleSystem::new();
        let before = ps.particles.len();
        ps.spawn_explosion([0.0, 64.0, 0.0], 4.0);
        assert!(ps.particles.len() > before + 20, "expected explosion particles, got {}", ps.particles.len());
        assert!(ps.particles.iter().any(|p| p.texture == Some("particle/explosion_0")));
        assert!(ps.particles.iter().any(|p| p.texture == Some("particle/generic_0")));
        assert!(ps.particles.len() <= MAX_PARTICLES);
    }

    #[test]
    fn simple_particle_packet_spawns_count_particles() {
        let id = builtin::PARTICLE_TYPE_NAMES.iter().position(|n| *n == "minecraft:flame").unwrap() as i32;
        let body = particle_packet(id, &[]);
        let mut bytes = body.as_slice();
        let mut reader = Reader::new(&mut bytes);
        let mut sys = ParticleSystem::new();
        sys.handle_particle_packet(&mut reader).unwrap();
        assert_eq!(sys.particles().len(), 4);
        sys.tick(5.0);
        assert!(sys.particles().is_empty());
    }

    #[test]
    fn dust_particle_decodes_color_and_scale() {
        let id = builtin::PARTICLE_TYPE_NAMES.iter().position(|n| *n == "minecraft:dust").unwrap() as i32;
        let mut payload = Writer::new();
        payload.i32(0x00ff0000);
        payload.f32(1.0);
        let body = particle_packet(id, &payload.into_vec());
        let mut reader = Reader::new(&body);
        let mut sys = ParticleSystem::new();
        sys.handle_particle_packet(&mut reader).unwrap();
        assert_eq!(sys.particles().len(), 4);
        let p = sys.particles()[0];
        assert!(p.color[0] > 0.7 && p.color[1] < 0.2 && p.color[2] < 0.2);
    }

    #[test]
    fn zero_count_particle_uses_scaled_velocity() {
        let id = builtin::PARTICLE_TYPE_NAMES.iter().position(|n| *n == "minecraft:flame").unwrap() as i32;
        let mut w = Writer::new();
        w.varint(id);
        w.bool(false); w.bool(false);
        w.f64(1.0); w.f64(2.0); w.f64(3.0);
        w.f32(0.5); w.f32(0.5); w.f32(0.5);
        w.f32(2.0); w.f32(4.0); w.f32(6.0);
        w.varint(0);
        w.varint(0);
        let body = w.into_vec();
        let mut reader = Reader::new(&body);
        let mut sys = ParticleSystem::new();
        sys.handle_particle_packet(&mut reader).unwrap();
        let p = sys.particles()[0];
        assert!((p.vel[0] - 1.0).abs() < 1e-9);
        assert!((p.vel[1] - 2.0).abs() < 1e-9);
        assert!((p.vel[2] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn flame_particles_carry_sprite_and_dust_does_not() {
        assert_eq!(particle_texture("flame"), Some("particle/flame"));
        assert_eq!(particle_texture("dust"), None);
        let id = builtin::PARTICLE_TYPE_NAMES.iter().position(|n| *n == "minecraft:flame").unwrap() as i32;
        let body = particle_packet(id, &[]);
        let mut bytes = body.as_slice();
        let mut reader = Reader::new(&mut bytes);
        let mut sys = ParticleSystem::new();
        sys.handle_particle_packet(&mut reader).unwrap();
        assert!(!sys.particles().is_empty());
        assert!(sys.particles().iter().all(|p| p.texture == Some("particle/flame")));
    }
    #[test]
    fn spawn_burst_emits_particles_that_tick_away() {
        let mut sys = ParticleSystem::new();
        sys.spawn_burst([1.0, 2.0, 3.0], [0.5, 0.5, 0.5], 10, 1.5, Some("particle/poof"));
        assert_eq!(sys.len(), 10);
        assert!(sys.particles().iter().all(|p| p.texture == Some("particle/poof") && (p.pos[0] - 1.0).abs() <= 0.3));
        for _ in 0..30 { sys.tick(0.05); }
        assert!(sys.is_empty(), "burst particles should expire after a second and a half");
    }
}
