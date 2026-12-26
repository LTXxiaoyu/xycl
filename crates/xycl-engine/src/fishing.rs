//! 26.4 单机钓鱼竿、浮漂物理、咬钩计时与战利品表（FishingRodItem / FishingHook）。

use xycl_game::drops::LocalItemComponents;
use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

pub const MAX_LIFE: i32 = 1200;

/// 浮漂状态：0 = 飞行，1 = 浮在水面（咬钩/等待）。
#[derive(Clone, Debug)]
pub struct FishingBobber {
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub state: u8,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub life: i32,
    pub nibble: i32,
    pub time_until_lured: i32,
    pub time_until_hooked: i32,
    pub out_of_water: i32,
    pub open_water: bool,
    pub luck: i32,
    pub lure_speed: i32,
    pub rng: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FishingTick {
    /// 入水或鱼咬钩时播放 splashing 音效。
    pub splash: bool,
    /// 本次 tick 开始咬钩（nibble > 0）。
    pub bite: bool,
    /// 浮漂已消失（超时/落水太久）。
    pub discard: bool,
}

/// 26.4 钓鱼战利品条目。state 用于附魔书（2），其余走调用方的 item_state。
#[derive(Clone, Debug, PartialEq)]
pub struct FishingLoot {
    pub item: String,
    pub state: u32,
    pub count: i32,
    pub damage: i32,
    pub components: LocalItemComponents,
}

// ---- Java Random 48 位 LCG（与 enchant.rs 的 EnchantRng 同算法）。----

fn next_bits(rng: &mut u64) -> i32 {
    *rng = (rng.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1u64 << 48) - 1);
    (*rng >> 16) as u32 as i32
}

fn next_int(rng: &mut u64, bound: i32) -> i32 {
    if bound <= 0 { return 0; }
    if (bound & (bound - 1)) == 0 {
        return (((bound as i64) * (next_bits(rng) as i64)) >> 31) as i32;
    }
    loop {
        let bits = next_bits(rng);
        let val = bits % bound;
        if (bits as i64) - (val as i64) + (bound as i64 - 1) >= 0 { return val; }
    }
}

fn next_float(rng: &mut u64) -> f32 {
    ((next_bits(rng) as u32) >> 8) as f32 / 16777216.0
}

fn next_double(rng: &mut u64) -> f64 {
    let hi = (next_bits(rng) as u32) as u64;
    let lo = (next_bits(rng) as u32) as u64;
    (((hi << 27) + (lo >> 5)) as f64) / 9007199254740992.0
}

fn triangle(rng: &mut u64, mean: f64, spread: f64) -> f64 {
    (next_double(rng) - next_double(rng)) * spread + mean
}

/// 26.4 FishingHook 构造：位于玩家身后 0.3 格，速度 = 视线方向 * 0.6 + 三角分布扰动。
pub fn cast(eye: [f64; 3], dir: [f64; 3], yaw: f32, luck: i32, lure_speed: i32, rng: &mut u64) -> FishingBobber {
    let rad = (yaw as f64).to_radians();
    let pos = [eye[0] - rad.sin() * 0.3, eye[1], eye[2] - rad.cos() * 0.3];
    let velocity = [
        dir[0] * 0.6 + triangle(rng, 0.5, 0.0103365),
        dir[1] * 0.6 + triangle(rng, 0.5, 0.0103365),
        dir[2] * 0.6 + triangle(rng, 0.5, 0.0103365),
    ];
    FishingBobber {
        pos, velocity, state: 0, on_ground: false, horizontal_collision: false, life: 0,
        nibble: 0, time_until_lured: 0, time_until_hooked: 0, out_of_water: 0, open_water: true,
        luck: luck.max(0), lure_speed: lure_speed.max(0), rng: *rng,
    }
}

impl FishingBobber {
    /// 单个服务端刻度。open_water_fn 用于在需要时检查浮漂所在 5x5x4 区域是否开阔水面。
    pub fn tick(
        &mut self,
        solid: &dyn Fn(i32, i32, i32) -> bool,
        fluid: &dyn Fn(i32, i32, i32) -> u8,
        open_water_fn: &dyn Fn(i32, i32, i32) -> bool,
        raining: bool,
        can_see_sky_fn: &dyn Fn(i32, i32, i32) -> bool,
    ) -> FishingTick {
        let mut out = FishingTick::default();
        if self.on_ground {
            self.life += 1;
            if self.life >= MAX_LIFE { out.discard = true; return out; }
        } else {
            self.life = 0;
        }
        let bx = self.pos[0].floor() as i32;
        let by = self.pos[1].floor() as i32;
        let bz = self.pos[2].floor() as i32;
        let water = fluid(bx, by, bz) == 1;
        if self.state == 0 && water {
            self.velocity[0] *= 0.3;
            self.velocity[1] *= 0.2;
            self.velocity[2] *= 0.3;
            self.state = 1;
            out.splash = true;
        }
        if self.state == 1 {
            let mut force = self.pos[1] + self.velocity[1] - by as f64 - 1.0;
            if force.abs() < 0.01 { force += force.signum() * 0.1; }
            self.velocity[0] *= 0.9;
            self.velocity[2] *= 0.9;
            let r = next_double(&mut self.rng);
            self.velocity[1] -= force * (r * 0.2);
            if self.nibble > 0 || self.time_until_hooked > 0 {
                self.open_water = self.open_water && self.out_of_water < 10 && open_water_fn(bx, by, bz);
            } else {
                self.open_water = true;
            }
            if water {
                self.out_of_water = (self.out_of_water - 1).max(0);
                if self.nibble > 0 {
                    let r = next_double(&mut self.rng);
                    self.velocity[1] -= 0.1 * r * r;
                }
                if self.catching_fish(raining, can_see_sky_fn(bx, by + 1, bz)) {
                    out.bite = true;
                    out.splash = true;
                }
            } else {
                self.out_of_water = (self.out_of_water + 1).min(10);
            }
        }
        if !water && !self.on_ground {
            self.velocity[1] -= 0.03;
        }
        self.move_with_collision(solid);
        if self.state == 0 && (self.on_ground || self.horizontal_collision) {
            self.velocity = [0.0; 3];
        }
        self.velocity[0] *= 0.92;
        self.velocity[1] *= 0.92;
        self.velocity[2] *= 0.92;
        out
    }

    /// FishingHook.catchingFish：鱼饵附魔缩短等待，雨天/遮挡天空加速，入水后 100..600 刻上钩，20..80 刻咬钩，20..40 刻后重新等待。
    fn catching_fish(&mut self, raining: bool, can_see_sky: bool) -> bool {
        let mut speed = 1;
        if next_float(&mut self.rng) < 0.25 && raining { speed += 1; }
        if next_float(&mut self.rng) < 0.5 && !can_see_sky { speed -= 1; }
        if self.nibble > 0 {
            self.nibble -= 1;
            if self.nibble <= 0 {
                self.time_until_lured = 0;
                self.time_until_hooked = 0;
            }
            false
        } else if self.time_until_hooked > 0 {
            self.time_until_hooked -= speed;
            if self.time_until_hooked <= 0 {
                self.nibble = next_int(&mut self.rng, 40 - 20 + 1) + 20;
                true
            } else {
                false
            }
        } else if self.time_until_lured > 0 {
            self.time_until_lured -= speed;
            if self.time_until_lured <= 0 {
                self.time_until_hooked = next_int(&mut self.rng, 80 - 20 + 1) + 20;
            }
            false
        } else {
            self.time_until_lured = next_int(&mut self.rng, 600 - 100 + 1) + 100 - self.lure_speed;
            false
        }
    }

    /// 分轴碰撞移动；浮漂碰撞盒简化为 0.5 宽、1 高的点盒。
    fn move_with_collision(&mut self, solid: &dyn Fn(i32, i32, i32) -> bool) {
        const HALF: f64 = 0.25;
        self.horizontal_collision = false;
        let dx = self.velocity[0];
        if dx != 0.0 {
            let nx = self.pos[0] + dx;
            let edge = (nx + dx.signum() * HALF).floor() as i32;
            if solid(edge, self.pos[1].floor() as i32, self.pos[2].floor() as i32) {
                self.velocity[0] = 0.0;
                self.horizontal_collision = true;
            } else {
                self.pos[0] = nx;
            }
        }
        let dz = self.velocity[2];
        if dz != 0.0 {
            let nz = self.pos[2] + dz;
            let edge = (nz + dz.signum() * HALF).floor() as i32;
            if solid(self.pos[0].floor() as i32, self.pos[1].floor() as i32, edge) {
                self.velocity[2] = 0.0;
                self.horizontal_collision = true;
            } else {
                self.pos[2] = nz;
            }
        }
        let dy = self.velocity[1];
        if dy < 0.0 {
            let ny = self.pos[1] + dy;
            let feet = (ny - 0.0001).floor() as i32;
            if solid(self.pos[0].floor() as i32, feet, self.pos[2].floor() as i32) {
                self.pos[1] = (feet + 1) as f64;
                self.velocity[1] = 0.0;
                self.on_ground = true;
            } else {
                self.pos[1] = ny;
                self.on_ground = false;
            }
        } else if dy > 0.0 {
            let ny = self.pos[1] + dy;
            let head = (ny + 0.25).floor() as i32;
            if solid(self.pos[0].floor() as i32, head, self.pos[2].floor() as i32) {
                self.velocity[1] = 0.0;
            } else {
                self.pos[1] = ny;
            }
            self.on_ground = false;
        }
    }

    /// 收竿时是否已咬钩。
    pub fn biting(&self) -> bool {
        self.nibble > 0
    }
}

/// 26.4 FishingHook.calculateOpenWater：5x5x4（y=-1..=2）每层必须全为水或全为上方空气；
/// 最底层（y=-1）必须是水，之后允许水→空气，但空气层之上不能再出现水层。
pub fn open_water(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> bool {
    const ABOVE: u8 = 0;
    const INSIDE: u8 = 1;
    let mut previous: Option<u8> = None;
    for dy in -1..=2 {
        let mut layer: Option<u8> = None;
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                let state = world.block_state(pos[0] + dx, pos[1] + dy, pos[2] + dz);
                let name = table.block_name(state).unwrap_or("");
                let kind = match name {
                    "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:lily_pad" => ABOVE,
                    "minecraft:water" => INSIDE,
                    _ => return false,
                };
                match layer {
                    None => layer = Some(kind),
                    Some(l) if l != kind => return false,
                    _ => {}
                }
            }
        }
        let l = layer.unwrap_or(2);
        if l == 2 { return false; }
        match (previous, l) {
            (None, ABOVE) => return false,
            (Some(ABOVE), INSIDE) => return false,
            _ => {}
        }
        previous = Some(l);
    }
    true
}

// 26.4 loot_table/gameplay/fishing*.json（weight, quality）。
const FISH: &[(&str, i32, i32)] = &[
    ("minecraft:cod", 60, -1),
    ("minecraft:salmon", 25, -1),
    ("minecraft:tropical_fish", 2, -1),
    ("minecraft:pufferfish", 13, -1),
];
const JUNK: &[(&str, i32, i32)] = &[
    ("minecraft:lily_pad", 17, -2),
    ("minecraft:leather_boots", 10, -2),
    ("minecraft:leather", 10, -2),
    ("minecraft:bone", 10, -2),
    ("minecraft:potion", 10, -2),
    ("minecraft:string", 5, -2),
    ("minecraft:fishing_rod", 2, -2),
    ("minecraft:bowl", 10, -2),
    ("minecraft:stick", 5, -2),
    ("minecraft:ink_sac", 1, -2),
    ("minecraft:tripwire_hook", 10, -2),
    ("minecraft:rotten_flesh", 10, -2),
];
const TREASURE: &[(&str, i32, i32)] = &[
    ("minecraft:name_tag", 1, 2),
    ("minecraft:saddle", 1, 2),
    ("minecraft:bow", 1, 2),
    ("minecraft:fishing_rod", 1, 2),
    ("minecraft:book", 1, 2),
    ("minecraft:nautilus_shell", 1, 2),
];

fn adjusted_weight(weight: i32, quality: i32, luck: i32) -> i32 {
    (weight + quality * luck).max(0)
}

fn pick(rng: &mut u64, entries: &'static [(&'static str, i32, i32)], luck: i32) -> &'static str {
    let total: i32 = entries.iter().map(|(_, w, q)| adjusted_weight(*w, *q, luck)).sum();
    let mut roll = next_int(rng, total.max(1));
    for (id, w, q) in entries {
        let weight = adjusted_weight(*w, *q, luck);
        if roll < weight { return id; }
        roll -= weight;
    }
    entries[0].0
}

/// 26.4 钓鱼主战利品表：鱼 85（quality -1）、杂物 10（quality -2）、宝藏 5（quality +2，仅开阔水面）。
pub fn loot(luck: i32, open_water: bool, rng: &mut u64) -> FishingLoot {
    let luck = luck.max(0);
    let fish_w = adjusted_weight(85, -1, luck);
    let junk_w = adjusted_weight(10, -2, luck);
    let treasure_w = if open_water { adjusted_weight(5, 2, luck) } else { 0 };
    let total = fish_w + junk_w + treasure_w;
    let roll = next_int(rng, total.max(1));
    let id = if roll < fish_w {
        pick(rng, FISH, luck)
    } else if roll < fish_w + junk_w {
        pick(rng, JUNK, luck)
    } else {
        pick(rng, TREASURE, luck)
    };
    let item = if id == "minecraft:book" { "minecraft:enchanted_book" } else { id };
    let mut out = FishingLoot { item: item.to_string(), state: 0, count: 1, damage: 0, components: LocalItemComponents::default() };
    match id {
        "minecraft:leather_boots" => out.damage = (next_float(rng) * 0.9 * 55.0) as i32,
        "minecraft:fishing_rod" => out.damage = (next_float(rng) * 0.9 * 64.0) as i32,
        "minecraft:bow" => out.damage = (next_float(rng) * 0.25 * 384.0) as i32,
        "minecraft:ink_sac" => out.count = 10,
        "minecraft:potion" => out.components.potion = Some("minecraft:water".to_string()),
        "minecraft:book" => {
            out.state = 2;
            out.damage = 0;
            out.components.enchantments = random_enchantments(rng, "minecraft:book");
        }
        _ => {}
    }
    if matches!(id, "minecraft:bow" | "minecraft:fishing_rod") {
        out.components.enchantments = random_enchantments(rng, id);
    }
    out
}

/// 26.4 enchant_with_levels(30) 的简化：用 enchant.rs 的附魔台算法生成随机附魔（未过滤 #on_random_loot）。
fn random_enchantments(rng: &mut u64, item: &str) -> Vec<(String, i32)> {
    let hi = (next_bits(rng) as u32) as u64;
    let lo = (next_bits(rng) as u32) as u64;
    let seed = (hi << 32) | lo;
    crate::enchant::enchant_list(seed, item, 0, 30)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn no_solid(_: i32, _: i32, _: i32) -> bool { false }
    fn water_below_64(_: i32, y: i32, _: i32) -> u8 { if y < 64 { 1 } else { 0 } }
    fn open_always(_: i32, _: i32, _: i32) -> bool { true }
    fn sky_always(_: i32, _: i32, _: i32) -> bool { true }

    #[test]
    fn fishing_bobber_enters_water_bobs_and_lure_shortens_wait() {
        let mut rng = 0x94D0_49BB_1331_11EBu64;
        let mut bobber = cast([0.0, 66.0, 0.0], [0.0, 0.0, 1.0], 0.0, -2, 200, &mut rng);
        assert_eq!(bobber.luck, 0);
        assert_eq!(bobber.lure_speed, 200);
        assert!((bobber.pos[2] + 0.3).abs() < 1e-9);
        assert!((bobber.velocity[2] - 0.6).abs() < 0.02);
        let mut entered = false;
        for _ in 0..200 {
            let t = bobber.tick(&no_solid, &water_below_64, &open_always, false, &sky_always);
            assert!(!t.discard);
            if t.splash { entered = true; }
            if bobber.state == 1 { break; }
        }
        assert!(entered && bobber.state == 1);
        bobber.time_until_lured = 0;
        let _ = bobber.tick(&no_solid, &water_below_64, &open_always, false, &sky_always);
        assert!(bobber.time_until_lured <= 500, "lure should shorten the 100..600 wait, got {}", bobber.time_until_lured);
        let mut reached_bite = false;
        for _ in 0..700 {
            let t = bobber.tick(&no_solid, &water_below_64, &open_always, false, &sky_always);
            assert!(!t.discard);
            if t.bite { reached_bite = true; break; }
        }
        assert!(reached_bite);
        assert!(bobber.biting());
        assert!((20..=40).contains(&bobber.nibble));
    }

    #[test]
    fn fishing_loot_uses_26_4_weights_and_needs_open_water_for_treasure() {
        let mut rng = 7u64;
        let fish: HashSet<&str> = FISH.iter().map(|e| e.0).collect();
        let junk: HashSet<&str> = JUNK.iter().map(|e| e.0).collect();
        let treasure: HashSet<&str> = TREASURE.iter().map(|e| {
            if e.0 == "minecraft:book" { "minecraft:enchanted_book" } else { e.0 }
        }).collect();
        let mut saw_junk = false;
        for _ in 0..2000 {
            let l = loot(0, false, &mut rng);
            assert!(fish.contains(l.item.as_str()) || junk.contains(l.item.as_str()), "unexpected {}", l.item);
            if junk.contains(l.item.as_str()) { saw_junk = true; }
            assert_eq!(l.count, if l.item == "minecraft:ink_sac" { 10 } else { 1 });
            assert!(l.damage >= 0);
        }
        assert!(saw_junk);
        let mut saw_treasure = false;
        for _ in 0..4000 {
            let l = loot(0, true, &mut rng);
            if treasure.contains(l.item.as_str()) {
                saw_treasure = true;
                match l.item.as_str() {
                    "minecraft:bow" => assert!(l.damage >= 0 && l.damage < 384 && !l.components.enchantments.is_empty()),
                    "minecraft:fishing_rod" => assert!(l.damage >= 0 && l.damage < 64 && !l.components.enchantments.is_empty()),
                    "minecraft:enchanted_book" => {
                        assert_eq!(l.state, 2);
                        assert!(!l.components.enchantments.is_empty());
                    }
                    _ => {}
                }
            }
        }
        assert!(saw_treasure);
        let mut potion_seen = false;
        for _ in 0..4000 {
            let l = loot(0, false, &mut rng);
            if l.item == "minecraft:potion" {
                assert_eq!(l.components.potion.as_deref(), Some("minecraft:water"));
                potion_seen = true;
            }
        }
        assert!(potion_seen);
    }
}
