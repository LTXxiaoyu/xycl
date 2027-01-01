//! Player physics and movement input for the 26.4 client.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

impl PlayerInput {
    /// Wire flags for ServerboundPlayerInputPacket.
    pub fn flags(&self) -> u8 {
        let mut f = 0u8;
        if self.forward { f |= 1; }
        if self.backward { f |= 2; }
        if self.left { f |= 4; }
        if self.right { f |= 8; }
        if self.jump { f |= 16; }
        if self.sneak { f |= 32; }
        if self.sprint { f |= 64; }
        f
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerMovementEffects {
    pub slow_falling: bool,
    pub levitation: Option<i32>,
    pub dolphins_grace: bool,
}

pub const PLAYER_WIDTH: f64 = 0.6;
pub const PLAYER_HEIGHT: f64 = 1.8;
pub const EYE_HEIGHT: f64 = 1.62;
const WALK_SPEED: f64 = 4.317;
const SPRINT_SPEED: f64 = 5.612;
const SNEAK_SPEED: f64 = 1.3;
const GRAVITY: f64 = 32.0;
const JUMP_VELOCITY: f64 = 8.6;
const STEP_HEIGHT: f64 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    /// Feet position in world coordinates.
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    /// Degrees. yaw 0 looks toward +Z.
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    /// True while the player's body is inside water/kelp/seagrass or lava.
    pub in_water: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self { position: [0.0; 3], velocity: [0.0; 3], yaw: 0.0, pitch: 0.0, on_ground: false, horizontal_collision: false, in_water: false }
    }
}

impl Player {
    pub fn new(position: [f64; 3], yaw: f32, pitch: f32) -> Self {
        Self { position, yaw, pitch, ..Default::default() }
    }

    pub fn eye_position(&self) -> [f64; 3] {
        [self.position[0], self.position[1] + EYE_HEIGHT, self.position[2]]
    }

    fn collides(&self, pos: [f64; 3], solid: &dyn Fn(i32, i32, i32) -> bool) -> bool {
        let eps = 1e-6;
        let half = PLAYER_WIDTH / 2.0;
        let min_x = (pos[0] - half + eps).floor() as i32;
        let max_x = (pos[0] + half - eps).floor() as i32;
        let min_y = (pos[1] + eps).floor() as i32;
        let max_y = (pos[1] + PLAYER_HEIGHT - eps).floor() as i32;
        let min_z = (pos[2] - half + eps).floor() as i32;
        let max_z = (pos[2] + half - eps).floor() as i32;
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                for bx in min_x..=max_x {
                    if solid(bx, by, bz) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Advances physics by `dt` seconds. `solid` reports whether the block at
    /// integer coordinates blocks movement (missing chunks count as air).
    pub fn tick(&mut self, dt: f64, input: &PlayerInput, solid: &dyn Fn(i32, i32, i32) -> bool) {
        self.tick_with_fluid(dt, input, solid, &|_, _, _| 0);
    }

    /// Like [`Player::tick`], but with a fluid query returning 0 (none), 1 (water) or 2 (lava).
    /// Inside fluids the player sinks slowly, moves at reduced speed and swims upward while jump is held.
    pub fn tick_with_fluid(
        &mut self,
        dt: f64,
        input: &PlayerInput,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
    ) {
        self.tick_with_fluid_and_flight(dt, input, solid, fluid, false);
    }

    /// Like [`Player::tick_with_fluid`], but `flying` enables creative flight: gravity is ignored,
    /// jump ascends, sneak descends, and horizontal speed is faster.
    pub fn tick_with_fluid_and_flight(
        &mut self,
        dt: f64,
        input: &PlayerInput,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
        flying: bool,
    ) {
        self.tick_with_fluid_flight_and_effects(dt, input, solid, fluid, flying, 1.0, 1.0);
    }

    /// Same as [`Player::tick_with_fluid_and_flight`], with potion-driven speed and jump multipliers.
    pub fn tick_with_fluid_flight_and_effects(
        &mut self,
        dt: f64,
        input: &PlayerInput,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
        flying: bool,
        speed_multiplier: f64,
        jump_multiplier: f64,
    ) {
        self.tick_with_fluid_flight_and_effects_water(dt, input, solid, fluid, flying, speed_multiplier, jump_multiplier, 1.0);
    }

    pub fn tick_with_fluid_flight_and_effects_water(
        &mut self,
        dt: f64,
        input: &PlayerInput,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
        flying: bool,
        speed_multiplier: f64,
        jump_multiplier: f64,
        water_multiplier: f64,
    ) {
        self.tick_with_fluid_flight_and_effects_movement(dt, input, solid, fluid, flying, speed_multiplier, jump_multiplier, water_multiplier, PlayerMovementEffects::default());
    }

    pub fn tick_with_fluid_flight_and_effects_movement(
        &mut self,
        dt: f64,
        input: &PlayerInput,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
        flying: bool,
        speed_multiplier: f64,
        jump_multiplier: f64,
        water_multiplier: f64,
        movement_effects: PlayerMovementEffects,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        let body_fluid = self.body_fluid(fluid);
        self.in_water = body_fluid != 0;
        let fwd = (input.forward as i32 - input.backward as i32) as f64;
        let strafe = (input.right as i32 - input.left as i32) as f64;
        let (sin_y, cos_y) = self.yaw.to_radians().sin_cos();
        let sin_y = sin_y as f64;
        let cos_y = cos_y as f64;
        let mut dir_x = -sin_y * fwd - cos_y * strafe;
        let mut dir_z = cos_y * fwd - sin_y * strafe;
        let len = (dir_x * dir_x + dir_z * dir_z).sqrt();
        if len > 0.0 {
            dir_x /= len;
            dir_z /= len;
        }
        let sprinting = input.sprint && input.forward;
        let speed = (if flying {
            if sprinting { 21.84 } else { 10.92 }
        } else if input.sneak {
            SNEAK_SPEED
        } else if sprinting {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        }) * speed_multiplier;
        if flying {
            self.velocity[0] += (dir_x * speed - self.velocity[0]) * 0.35;
            self.velocity[2] += (dir_z * speed - self.velocity[2]) * 0.35;
            let vertical = (input.jump as i32 - input.sneak as i32) as f64 * 7.5;
            self.velocity[1] += (vertical - self.velocity[1]) * 0.35;
        } else if self.in_water {
            let grace = if movement_effects.dolphins_grace {
                if sprinting { 0.96 / 0.9 } else { 0.96 / 0.8 }
            } else {
                1.0
            };
            let swim_speed = speed * 0.55 * water_multiplier * grace;
            self.velocity[0] += (dir_x * swim_speed - self.velocity[0]) * 0.22;
            self.velocity[2] += (dir_z * swim_speed - self.velocity[2]) * 0.22;
            let mut gravity = if body_fluid == 2 { 22.0 } else { 9.0 };
            if movement_effects.slow_falling && self.velocity[1] <= 0.0 {
                gravity *= 0.125;
            }
            self.velocity[1] -= gravity * dt;
            if input.jump {
                self.velocity[1] += 30.0 * dt;
            }
            self.velocity[1] *= (1.0 - 3.0 * dt).max(0.0);
            self.velocity[1] = self.velocity[1].clamp(-4.0, 4.5);
        } else {
            let accel = if self.on_ground { 0.35 } else { 0.08 };
            self.velocity[0] += (dir_x * speed - self.velocity[0]) * accel;
            self.velocity[2] += (dir_z * speed - self.velocity[2]) * accel;
            if input.jump && self.on_ground {
                self.velocity[1] = JUMP_VELOCITY * jump_multiplier;
                self.on_ground = false;
            }
            if let Some(amplifier) = movement_effects.levitation {
                let ticks = dt * 20.0;
                let target = 0.05 * (amplifier as f64 + 1.0);
                let vertical = self.velocity[1] / 20.0;
                self.velocity[1] = 20.0 * 0.98f64.powf(ticks) * (target + 0.8f64.powf(ticks) * (vertical - target));
            } else {
                let gravity = self.effective_gravity(movement_effects.slow_falling);
                self.velocity[1] = (self.velocity[1] - gravity * dt).max(-60.0);
            }
        }

        self.move_colliding(dt, solid);
    }

    fn body_fluid(&self, fluid: &dyn Fn(i32, i32, i32) -> u8) -> u8 {
        let eps = 1e-6;
        let half = PLAYER_WIDTH / 2.0 - 0.05;
        let min_x = (self.position[0] - half).floor() as i32;
        let max_x = (self.position[0] + half).floor() as i32;
        let min_y = (self.position[1] + 0.01).floor() as i32;
        let max_y = (self.position[1] + PLAYER_HEIGHT - eps).floor() as i32;
        let min_z = (self.position[2] - half).floor() as i32;
        let max_z = (self.position[2] + half).floor() as i32;
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                for bx in min_x..=max_x {
                    let f = fluid(bx, by, bz);
                    if f != 0 {
                        return f;
                    }
                }
            }
        }
        0
    }

    fn move_colliding(&mut self, dt: f64, solid: &dyn Fn(i32, i32, i32) -> bool) {
        self.horizontal_collision = false;
        let mut next = self.position;
        next[0] += self.velocity[0] * dt;
        if self.collides(next, solid) {
            if self.on_ground && !self.collides([next[0], self.position[1] + STEP_HEIGHT, self.position[2]], solid) {
                self.position[1] += STEP_HEIGHT;
                next[1] = self.position[1];
                self.position[0] = next[0];
            } else {
                next[0] = self.position[0];
                self.velocity[0] = 0.0;
                self.horizontal_collision = true;
            }
        } else {
            self.position[0] = next[0];
        }
        let mut next = self.position;
        next[2] += self.velocity[2] * dt;
        if self.collides(next, solid) {
            if self.on_ground && !self.collides([self.position[0], self.position[1] + STEP_HEIGHT, next[2]], solid) {
                self.position[1] += STEP_HEIGHT;
                next[1] = self.position[1];
                self.position[2] = next[2];
            } else {
                next[2] = self.position[2];
                self.velocity[2] = 0.0;
                self.horizontal_collision = true;
            }
        } else {
            self.position[2] = next[2];
        }
        let mut next = self.position;
        next[1] += self.velocity[1] * dt;
        if self.collides(next, solid) {
            if self.velocity[1] < 0.0 {
                self.on_ground = true;
            }
            self.velocity[1] = 0.0;
            let mut probe = self.position;
            probe[1] -= 0.001;
            while self.collides(probe, solid) && probe[1] > self.position[1] - 0.01 {
                probe[1] -= 0.001;
            }
            if !self.collides(probe, solid) && (probe[1] - self.position[1]).abs() < 0.02 {
                self.position[1] = probe[1];
            }
        } else {
            self.position[1] = next[1];
            self.on_ground = false;
        }
    }

    pub fn effective_gravity(&self, slow_falling: bool) -> f64 {
        if slow_falling && self.velocity[1] <= 0.0 { GRAVITY * 0.125 } else { GRAVITY }
    }

    pub fn tick_gliding(&mut self, dt: f64, solid: &dyn Fn(i32, i32, i32) -> bool, fluid: &dyn Fn(i32, i32, i32) -> u8) -> f32 {
        self.tick_gliding_with_gravity(dt, solid, fluid, GRAVITY)
    }

    pub fn tick_gliding_with_gravity(&mut self, dt: f64, solid: &dyn Fn(i32, i32, i32) -> bool, fluid: &dyn Fn(i32, i32, i32) -> u8, gravity: f64) -> f32 {
        let dt = dt.clamp(0.0, 0.1);
        let body_fluid = self.body_fluid(fluid);
        self.in_water = body_fluid != 0;
        if dt <= 0.0 || self.in_water || self.on_ground {
            return 0.0;
        }
        let ticks = dt * 20.0;
        let (sin_y, cos_y) = self.yaw.to_radians().sin_cos();
        let (sin_p, cos_p) = self.pitch.to_radians().sin_cos();
        let look = [-(sin_y as f64) * (cos_p as f64), -(sin_p as f64), (cos_y as f64) * (cos_p as f64)];
        let look_h = (look[0] * look[0] + look[2] * look[2]).sqrt();
        let last_speed = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
        let move_h = last_speed;
        let lean = self.pitch.to_radians();
        let lift = (cos_p as f64).powi(2);
        self.velocity[1] += gravity * (-1.0 + lift * 0.75) * dt;
        if self.velocity[1] < 0.0 && look_h > 0.0 {
            let convert = self.velocity[1] * -0.1 * lift * ticks;
            self.velocity[0] += look[0] * convert / look_h;
            self.velocity[1] += convert;
            self.velocity[2] += look[2] * convert / look_h;
        }
        if lean < 0.0 && look_h > 0.0 {
            let convert = move_h * (-(lean as f64).sin()) * 0.04 * ticks;
            self.velocity[0] -= look[0] * convert / look_h;
            self.velocity[1] += convert * 3.2;
            self.velocity[2] -= look[2] * convert / look_h;
        }
        if look_h > 0.0 {
            let blend = 1.0 - 0.9f64.powf(ticks);
            self.velocity[0] += (look[0] / look_h * move_h - self.velocity[0]) * blend;
            self.velocity[2] += (look[2] / look_h * move_h - self.velocity[2]) * blend;
        }
        self.velocity[0] *= 0.99f64.powf(ticks);
        self.velocity[1] *= 0.98f64.powf(ticks);
        self.velocity[2] *= 0.99f64.powf(ticks);
        self.move_colliding(dt, solid);
        if self.horizontal_collision {
            let new_speed = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2]).sqrt();
            let damage = ((last_speed - new_speed) * 0.5 - 3.0) as f32;
            if damage > 0.0 {
                return damage;
            }
        }
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_flags_match_protocol_bits() {
        let input = PlayerInput { forward: true, jump: true, sprint: true, ..Default::default() };
        assert_eq!(input.flags(), 1 | 16 | 64);
    }

    #[test]
    fn falls_onto_flat_ground() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 63;
        let mut p = Player::new([0.5, 70.0, 0.5], 0.0, 0.0);
        for _ in 0..100 {
            p.tick(0.05, &PlayerInput::default(), &solid);
        }
        assert!(p.on_ground);
        assert!((p.position[1] - 64.0).abs() < 0.01, "y={}", p.position[1]);
    }

    #[test]
    fn forward_moves_toward_positive_z() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 63;
        let mut p = Player::new([0.5, 64.0, 0.5], 0.0, 0.0);
        let input = PlayerInput { forward: true, ..Default::default() };
        for _ in 0..20 {
            p.tick(0.05, &input, &solid);
        }
        assert!(p.position[2] > 1.0, "z={}", p.position[2]);
        assert!((p.position[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn wall_blocks_horizontal_movement() {
        let solid = |_x: i32, y: i32, z: i32| y <= 63 || z == 2;
        let mut p = Player::new([0.5, 64.0, 0.5], 0.0, 0.0);
        let input = PlayerInput { forward: true, ..Default::default() };
        for _ in 0..100 {
            p.tick(0.05, &input, &solid);
        }
        assert!(p.position[2] < 1.7, "z={}", p.position[2]);
        assert!(p.horizontal_collision);
    }

    #[test]
    fn water_slows_falling_and_jump_swims_up() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 60;
        let water = |_x: i32, y: i32, _z: i32| if (61..=70).contains(&y) { 1 } else { 0 };
        let mut sink = Player::new([0.5, 69.0, 0.5], 0.0, 0.0);
        for _ in 0..20 {
            sink.tick_with_fluid(0.05, &PlayerInput::default(), &solid, &water);
        }
        assert!(sink.in_water);
        let sunk = 69.0 - sink.position[1];
        assert!(sunk > 0.05 && sunk < 6.0, "sunk={sunk}");
        let mut swim = Player::new([0.5, 66.0, 0.5], 0.0, 0.0);
        let up = PlayerInput { jump: true, ..Default::default() };
        for _ in 0..40 {
            swim.tick_with_fluid(0.05, &up, &solid, &water);
        }
        assert!(swim.position[1] > 66.5, "y={}", swim.position[1]);
    }

    #[test]
    fn creative_flight_ignores_gravity_and_uses_jump_sneak() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 63;
        let fluid = |_x: i32, _y: i32, _z: i32| 0u8;
        let idle = PlayerInput::default();
        let mut p = Player::new([0.5, 70.0, 0.5], 0.0, 0.0);
        for _ in 0..40 {
            p.tick_with_fluid_and_flight(0.05, &idle, &solid, &fluid, true);
        }
        assert!((p.position[1] - 70.0).abs() < 0.05, "y={}", p.position[1]);
        let up = PlayerInput { jump: true, ..Default::default() };
        for _ in 0..40 {
            p.tick_with_fluid_and_flight(0.05, &up, &solid, &fluid, true);
        }
        let top = p.position[1];
        assert!(top > 80.0, "y={top}");
        let down = PlayerInput { sneak: true, ..Default::default() };
        for _ in 0..40 {
            p.tick_with_fluid_and_flight(0.05, &down, &solid, &fluid, true);
        }
        assert!(p.position[1] < top - 8.0, "y={}", p.position[1]);
        assert!(p.position[1] > 64.0, "descended into the ground: y={}", p.position[1]);
        for _ in 0..40 {
            p.tick_with_fluid(0.05, &idle, &solid, &fluid);
        }
        assert!((p.position[1] - 64.0).abs() < 0.05, "y={}", p.position[1]);
    }

    #[test]
    fn gliding_converts_descent_into_forward_speed() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 0;
        let fluid = |_x: i32, _y: i32, _z: i32| 0u8;
        let mut glider = Player::new([0.5, 200.0, 0.5], 0.0, 25.0);
        glider.velocity = [0.0, 0.0, 2.0];
        let mut faller = Player::new([0.5, 200.0, 0.5], 0.0, 0.0);
        for _ in 0..100 {
            assert_eq!(glider.tick_gliding(0.05, &solid, &fluid), 0.0);
            faller.tick(0.05, &PlayerInput::default(), &solid);
        }
        assert!(glider.position[2] > 15.0, "z={}", glider.position[2]);
        assert!(glider.position[1] > faller.position[1] + 30.0, "glide y={} fall y={}", glider.position[1], faller.position[1]);
        assert!(glider.velocity[1] > -40.0, "vy={}", glider.velocity[1]);
    }

    #[test]
    fn gliding_into_a_wall_returns_collision_damage() {
        let solid = |_x: i32, y: i32, z: i32| y <= 0 || z == 10;
        let fluid = |_x: i32, _y: i32, _z: i32| 0u8;
        let mut p = Player::new([0.5, 80.0, 2.5], 0.0, 30.0);
        p.velocity = [0.0, -2.0, 15.0];
        let mut collision = 0.0f32;
        for _ in 0..40 {
            collision = collision.max(p.tick_gliding(0.05, &solid, &fluid));
        }
        assert!(p.horizontal_collision);
        assert!(p.position[2] < 10.0, "z={}", p.position[2]);
        assert!(collision > 0.0, "collision={collision}");
    }

    #[test]
    fn slow_falling_reduces_falling_gravity_but_not_rising_or_creative_flight() {
        let solid = |_x: i32, _y: i32, _z: i32| false;
        let air = |_x: i32, _y: i32, _z: i32| 0u8;
        let idle = PlayerInput::default();
        let slow = PlayerMovementEffects { slow_falling: true, levitation: None, dolphins_grace: false };
        let mut falling = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        let mut normal = falling;
        falling.velocity[1] = -1.0;
        normal.velocity[1] = -1.0;
        falling.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, slow);
        normal.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
        assert!((falling.velocity[1] + 1.2).abs() < 1e-6, "vy={}", falling.velocity[1]);
        assert!((normal.velocity[1] + 2.6).abs() < 1e-6, "vy={}", normal.velocity[1]);
        let mut rising_slow = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        let mut rising_normal = rising_slow;
        rising_slow.velocity[1] = 8.0;
        rising_normal.velocity[1] = 8.0;
        rising_slow.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, slow);
        rising_normal.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
        assert!((rising_slow.velocity[1] - rising_normal.velocity[1]).abs() < 1e-9);
        assert!((rising_slow.velocity[1] - 6.4).abs() < 1e-6);
        let water = |_x: i32, y: i32, _z: i32| if (90..=100).contains(&y) { 1u8 } else { 0 };
        let mut sinking_slow = Player::new([0.5, 98.0, 0.5], 0.0, 0.0);
        let mut sinking_normal = sinking_slow;
        sinking_slow.velocity[1] = -1.0;
        sinking_normal.velocity[1] = -1.0;
        sinking_slow.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &water, false, 1.0, 1.0, 1.0, slow);
        sinking_normal.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &water, false, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
        assert!(sinking_slow.velocity[1] > sinking_normal.velocity[1]);
        assert!(sinking_slow.position[1] > sinking_normal.position[1]);
        let mut fly_slow = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        let down = PlayerInput { sneak: true, ..Default::default() };
        let mut fly_normal = fly_slow;
        for _ in 0..20 {
            fly_slow.tick_with_fluid_flight_and_effects_movement(0.05, &down, &solid, &air, true, 1.0, 1.0, 1.0, slow);
            fly_normal.tick_with_fluid_flight_and_effects_movement(0.05, &down, &solid, &air, true, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
        }
        assert!((fly_slow.position[1] - fly_normal.position[1]).abs() < 1e-9);
        let mut gauge = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        assert!((gauge.effective_gravity(true) - 4.0).abs() < 1e-9);
        gauge.velocity[1] = 1.0;
        assert!((gauge.effective_gravity(true) - 32.0).abs() < 1e-9);
    }

    #[test]
    fn levitation_uses_26_4_vertical_blend_and_scales_with_amplifier() {
        let solid = |_x: i32, _y: i32, _z: i32| false;
        let air = |_x: i32, _y: i32, _z: i32| 0u8;
        let idle = PlayerInput::default();
        let mut low = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        let mut high = low;
        let low_fx = PlayerMovementEffects { slow_falling: false, levitation: Some(0), dolphins_grace: false };
        let high_fx = PlayerMovementEffects { slow_falling: false, levitation: Some(1), dolphins_grace: false };
        for _ in 0..100 {
            low.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, low_fx);
            high.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, false, 1.0, 1.0, 1.0, high_fx);
        }
        let terminal = 20.0 * 0.05 * 0.98 * 0.2 / (1.0 - 0.98 * 0.8);
        assert!((low.velocity[1] - terminal).abs() < 0.01, "vy={}", low.velocity[1]);
        assert!((high.velocity[1] - terminal * 2.0).abs() < 0.02, "vy={}", high.velocity[1]);
        assert!((low.position[1] - 100.0 - 4.372).abs() < 0.01, "y={}", low.position[1]);
        let water = |_x: i32, y: i32, _z: i32| if (90..=100).contains(&y) { 1u8 } else { 0 };
        let mut submerged = Player::new([0.5, 98.0, 0.5], 0.0, 0.0);
        submerged.velocity[1] = 0.0;
        submerged.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &water, false, 1.0, 1.0, 1.0, low_fx);
        assert!(submerged.velocity[1] <= 0.0, "vy={}", submerged.velocity[1]);
        let mut flying = Player::new([0.5, 100.0, 0.5], 0.0, 0.0);
        for _ in 0..20 {
            flying.tick_with_fluid_flight_and_effects_movement(0.05, &idle, &solid, &air, true, 1.0, 1.0, 1.0, low_fx);
        }
        assert!(flying.velocity[1].abs() < 1e-9, "vy={}", flying.velocity[1]);
    }

    #[test]
    fn gliding_gravity_scales_with_slow_falling() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 0;
        let air = |_x: i32, _y: i32, _z: i32| 0u8;
        let mut normal = Player::new([0.5, 200.0, 0.5], 0.0, 20.0);
        let mut slow = normal;
        normal.velocity = [0.0, 0.0, 2.0];
        slow.velocity = [0.0, 0.0, 2.0];
        for _ in 0..40 {
            let gravity = normal.effective_gravity(false);
            normal.tick_gliding_with_gravity(0.05, &solid, &air, gravity);
            slow.tick_gliding_with_gravity(0.05, &solid, &air, 4.0);
        }
        assert!(slow.position[1] > normal.position[1] + 3.0, "slow={} normal={}", slow.position[1], normal.position[1]);
    }

    #[test]
    fn dolphins_grace_increases_water_swim_speed() {
        let solid = |_x: i32, _y: i32, _z: i32| false;
        let water = |_x: i32, y: i32, _z: i32| if y >= 0 { 1u8 } else { 0 };
        let walk = PlayerInput { forward: true, ..Default::default() };
        let sprint = PlayerInput { forward: true, sprint: true, ..Default::default() };
        let grace = PlayerMovementEffects { dolphins_grace: true, ..Default::default() };
        let mut normal = Player::new([0.5, 200.0, 0.5], 0.0, 0.0);
        let mut swift = normal;
        for _ in 0..200 {
            normal.tick_with_fluid_flight_and_effects_movement(0.05, &walk, &solid, &water, false, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
            swift.tick_with_fluid_flight_and_effects_movement(0.05, &walk, &solid, &water, false, 1.0, 1.0, 1.0, grace);
        }
        assert!((swift.velocity[2] / normal.velocity[2] - 1.2).abs() < 1e-3, "normal={} swift={}", normal.velocity[2], swift.velocity[2]);
        let mut normal = Player::new([0.5, 200.0, 0.5], 0.0, 0.0);
        let mut swift = normal;
        for _ in 0..200 {
            normal.tick_with_fluid_flight_and_effects_movement(0.05, &sprint, &solid, &water, false, 1.0, 1.0, 1.0, PlayerMovementEffects::default());
            swift.tick_with_fluid_flight_and_effects_movement(0.05, &sprint, &solid, &water, false, 1.0, 1.0, 1.0, grace);
        }
        assert!((swift.velocity[2] / normal.velocity[2] - 0.96 / 0.9).abs() < 1e-3, "normal={} swift={}", normal.velocity[2], swift.velocity[2]);
    }
}
